//! How light the camera's picture is (`eyes/light`): the eyes say it while
//! they look, once each second of the clock and at once when it changes
//! much, so the lamp knows the room's light without anyone reading a
//! picture. One number: the mean luma of the picture each look is made
//! from; no picture, no place, no person. The eyes use it themselves: after a miss in a dark picture the
//! next look is made from it lifted (docs/eyes.md, "A dark picture").
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// The mean luma of the eyes' picture (BT.601, 0 black to 255 white). In
/// office light the camera's own exposure holds it near 120; under about 15
/// is an evening room the camera can no longer brighten. Past its lifespan,
/// or none at all, is no light known: the camera shut or the eyes not
/// looking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EyesLight {
    pub luma: f32,
}

impl EyesLight {
    pub const TYPE: &str = "lamp_msgs/EyesLight";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "eyes/light";

    /// The newest replaces the last: once each second of the clock while the
    /// eyes look, and at once when the light changes much; nothing while the camera is
    /// shut, so the last runs out in 3 s.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_secs(1))
            .lasting(Duration::from_secs(3))
    }

    /// The luma `message`, `eyes/light`'s latest, says: an unexpired message
    /// with a luma from 0 to 255; anything else, none.
    pub fn luma_in(message: Option<&pai_bus::Message>) -> Option<f32> {
        message
            .filter(|message| !message.expired)
            .and_then(|message| message.parse::<Self>().ok())
            .map(|light| light.luma)
            .filter(|luma| (0.0..=255.0).contains(luma))
    }
}

/// The eyes' light topic.
pub fn eyes_light_topics() -> Vec<(&'static str, Declaration)> {
    vec![(EyesLight::TOPIC, EyesLight::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_luma_reads_and_is_declared_and_found() {
        assert_eq!(
            serde_json::from_str::<EyesLight>(r#"{"luma":23.5}"#).unwrap(),
            EyesLight { luma: 23.5 }
        );
        assert!(crate::declaration_of(EyesLight::TOPIC).is_some());
        assert_eq!(EyesLight::luma_in(None), None);
    }
}
