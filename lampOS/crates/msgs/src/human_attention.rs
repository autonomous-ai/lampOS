//! The eyes' small, local observation for the shared world state (#9157).
use crate::{Invalid, invalid};
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// A passing face, never a person's name or persistent identity. `id` is
/// scoped to the publisher's boot, as on `humans/faces/tracked`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceAttention {
    pub id: String,
    /// The existing head-pose verdict. None means it could not be measured.
    pub facing_lamp: Option<bool>,
    /// The existing mouth-motion verdict. None is unknown, not silence;
    /// motion alone does not prove speech or whom it addresses.
    pub mouth_moving: Option<bool>,
    /// A recent full-bar match of this same continuously observed track.
    /// False includes not checked; no held name or lower-bar rematch counts.
    pub known: bool,
}

/// Latest local attention evidence. An observed empty list means the camera
/// looked and found nobody. `observed:false` means unavailable (including
/// privacy closure); a missing, expired or foreign-source value is unknown.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HumanAttention {
    pub observed: bool,
    pub faces: Vec<FaceAttention>,
}

impl HumanAttention {
    pub const TYPE: &str = "lamp_msgs/HumanAttention";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "humans/attention";
    pub const SOURCE: &str = "eyes";
    pub const EVERY: Duration = Duration::from_millis(500);
    pub const LASTS: Duration = Duration::from_secs(2);
    pub const MOST_FACES: usize = 16;

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Self::EVERY)
            .lasting(Self::LASTS)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        if self.faces.len() > Self::MOST_FACES || (!self.observed && !self.faces.is_empty()) {
            return invalid(
                "attention has at most 16 observed faces, none when unavailable".into(),
            );
        }
        for (index, face) in self.faces.iter().enumerate() {
            let number = face
                .id
                .strip_prefix('f')
                .and_then(|n| n.parse::<u32>().ok());
            if !number.is_some_and(|n| n > 0 && face.id == format!("f{n}"))
                || self.faces[..index].iter().any(|seen| seen.id == face.id)
            {
                return invalid("attention needs distinct passing face ids".into());
            }
        }
        Ok(())
    }
}

pub fn human_attention_topics() -> Vec<(&'static str, Declaration)> {
    vec![(HumanAttention::TOPIC, HumanAttention::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_closed_shape_preserves_unknown_and_has_no_content_fields() {
        let json = r#"{"observed":true,"faces":[{"id":"f1","facing_lamp":true,"mouth_moving":null,"known":false}]}"#;
        let value: HumanAttention = serde_json::from_str(json).unwrap();
        value.check().unwrap();
        assert_eq!(serde_json::to_string(&value).unwrap(), json);
        for field in ["name", "embedding", "pixels", "person_id", "score"] {
            let extra = json.replace(
                "\"id\":\"f1\"",
                &format!("\"{field}\":\"private\",\"id\":\"f1\""),
            );
            assert!(serde_json::from_str::<HumanAttention>(&extra).is_err());
        }
        let missing = HumanAttention::default();
        missing.check().unwrap();
        assert_ne!(
            missing,
            HumanAttention {
                observed: true,
                faces: vec![]
            }
        );
    }

    #[test]
    fn track_ids_are_bounded_distinct_and_never_person_identifiers() {
        let mut value = HumanAttention {
            observed: true,
            faces: vec![FaceAttention {
                id: "f4294967295".into(),
                facing_lamp: None,
                mouth_moving: None,
                known: false,
            }],
        };
        value.check().unwrap();
        for id in ["f0", "f01", "f4294967296", "person", "f1/name", "f+1", ""] {
            value.faces[0].id = id.into();
            assert!(value.check().is_err(), "{id}");
        }
        value.faces[0].id = "f1".into();
        value.faces.push(value.faces[0].clone());
        assert!(value.check().is_err());
        value.faces.pop();
        value.observed = false;
        assert!(value.check().is_err());
        value.observed = true;
        value.faces = (1..=17)
            .map(|id| FaceAttention {
                id: format!("f{id}"),
                ..value.faces[0].clone()
            })
            .collect();
        assert!(value.check().is_err());
    }

    #[test]
    fn attention_is_a_declared_short_lived_latest_value() {
        let d = HumanAttention::declaration();
        assert_eq!(d.kind, Kind::Latest);
        assert_eq!(d.period_ms, Some(500));
        assert_eq!(d.lifespan_ms, Some(2000));
        assert_eq!(crate::declaration_of(HumanAttention::TOPIC), Some(d));
    }
}
