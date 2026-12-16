//! How the person at the lamp seems from their face (`humans/seems`, #1671,
//! `docs/eyes.md`): a kind and a confidence, and with the expression read a
//! mood (happy, sad, stressed, tired, focused or none). No name, no face, no
//! picture; the topic stays on the lamp (`crate::STAYS_ON_THE_LAMP`).
use crate::Invalid;
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// `positive` (happy), `negative` (low, cross, afraid), or `unsure`: no
/// kind held most of the read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeemsKind {
    Positive,
    Negative,
    Unsure,
}

/// Which reader said it: FER+ (`lamp-eyes --seems`, for the measure on our
/// own lamps only), Google's Blendshape V2 (`--seems-blendshapes`, the
/// product's), or the expression read (#1671): the expression model on the
/// NPU with Blendshape V2 beside it, the product's whenever lamp-npu
/// answers it (`LAMP_EYES_NPU`'s `,expression`). Both of the first two may
/// run side by side for the measure (the first builder, 20 Oct 09:51). A
/// message without `from` was said by FER+, the only reader before this
/// field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeemsReader {
    #[default]
    FerPlus,
    Blendshapes,
    Expression,
}

/// How the near face seems as a mood (#1671): `happy`, `sad`, `stressed`
/// (angry, afraid or disgusted), `tired` (a yawn, or heavy eyes for most of
/// a minute), `focused` (steady, calm and quiet for half a minute) or `none`
/// (calm, or not sure). A read on the lamp only, never said as a label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeemsMood {
    Happy,
    Sad,
    Stressed,
    Tired,
    Focused,
    None,
}

/// One read of the near face. Said only with `lamp-eyes --seems` or
/// `--seems-blendshapes`, while a face is near. A reader treats no fresh
/// value as not known; with both readers on, a value is either's, so a
/// reader that wants one takes the stream, not `latest`, and looks at
/// `from`: on a look where both read, `latest` holds only the second.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HumanSeems {
    pub kind: SeemsKind,
    /// How sure the read is, 0 to 1: FER+'s and Blendshape V2's, the
    /// model's share for the kind (for `unsure`, the larger of the positive
    /// and negative shares); the expression read's, its named group's share
    /// (for `none`, the largest group's), and for `tired` the jaw's openness
    /// (Blendshape V2's `jawOpen`).
    pub confidence: f32,
    #[serde(default)]
    pub from: SeemsReader,
    /// The mood (#1671), said by the product's readers; absent from FER+'s
    /// and from an older eyes'. With the expression read it is what the
    /// sitting's last seconds of reads name together (the eyes' `friend`),
    /// `none` until three reads; `kind` and `confidence` stay this read's
    /// own: `positive` for happy, `negative` for sad or stressed, `unsure`
    /// for tired, focused or none, so a reader of `kind` reads on unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mood: Option<SeemsMood>,
}

impl HumanSeems {
    pub const TYPE: &str = "lamp_msgs/HumanSeems";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "humans/seems";
    /// Said at each read, at most every two seconds while a face is near.
    pub const EVERY: Duration = Duration::from_secs(2);
    /// A value means nothing this long after it was said.
    pub const LASTS: Duration = Duration::from_secs(5);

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

/// The face-read topic, apart from the first topics.
pub fn seems_topics() -> Vec<(&'static str, Declaration)> {
    vec![(HumanSeems::TOPIC, HumanSeems::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_is_a_kind_and_a_confidence_only() {
        let read = HumanSeems {
            kind: SeemsKind::Negative,
            confidence: 0.7,
            from: SeemsReader::Blendshapes,
            mood: None,
        };
        let json = serde_json::to_string(&read).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"negative","confidence":0.7,"from":"blendshapes"}"#
        );
        assert_eq!(serde_json::from_str::<HumanSeems>(&json).unwrap(), read);
        assert!(read.check().is_ok());
        for confidence in [-0.1, 1.1, f32::NAN] {
            assert!(HumanSeems { confidence, ..read }.check().is_err());
        }
    }

    /// The expression read says its mood beside its kind; a message without
    /// `mood` reads as none said, so an older eyes' read stays readable.
    #[test]
    fn an_expression_read_says_its_mood_beside_its_kind() {
        let read = HumanSeems {
            kind: SeemsKind::Negative,
            confidence: 0.8,
            from: SeemsReader::Expression,
            mood: Some(SeemsMood::Stressed),
        };
        let json = serde_json::to_string(&read).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"negative","confidence":0.8,"from":"expression","mood":"stressed"}"#
        );
        assert_eq!(serde_json::from_str::<HumanSeems>(&json).unwrap(), read);
        for (mood, word) in [
            (SeemsMood::Happy, "happy"),
            (SeemsMood::Sad, "sad"),
            (SeemsMood::Stressed, "stressed"),
            (SeemsMood::Tired, "tired"),
            (SeemsMood::Focused, "focused"),
            (SeemsMood::None, "none"),
        ] {
            assert_eq!(serde_json::to_value(mood).unwrap(), word);
        }
        let older: HumanSeems =
            serde_json::from_str(r#"{"kind":"positive","confidence":0.9,"from":"blendshapes"}"#)
                .unwrap();
        assert_eq!(older.mood, None);
        assert!(
            serde_json::from_str::<HumanSeems>(
                r#"{"kind":"positive","confidence":0.9,"mood":"angry"}"#
            )
            .is_err()
        );
    }

    /// A message from before `from` reads as FER+'s, the one reader then,
    /// so every consumer keeps working (the first builder, 09:51).
    #[test]
    fn a_read_without_from_is_fer_plus() {
        let read: HumanSeems =
            serde_json::from_str(r#"{"kind":"positive","confidence":0.9}"#).unwrap();
        assert_eq!(read.from, SeemsReader::FerPlus);
        let json = serde_json::to_string(&read).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"positive","confidence":0.9,"from":"fer_plus"}"#
        );
        assert!(
            serde_json::from_str::<HumanSeems>(
                r#"{"kind":"positive","confidence":0.9,"from":"other"}"#
            )
            .is_err()
        );
    }
}
