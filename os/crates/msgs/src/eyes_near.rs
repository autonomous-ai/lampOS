//! How large the near face is (`eyes/near`): the eyes say it after each look
//! that finds a face, and the voice reads it to know someone has come to sit
//! in front of the lamp (`speak_up`, a reminder or news that waits for a
//! person). No picture, no place, no identity: one number. It was the file
//! `present` in the eyes' runtime folder until it moved onto the bus (#10152,
//! "everything talks over topics").
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// The near face's height as a share of the picture's, 0 to 1. Past its
/// lifespan, or none at all, is nobody seen: the camera shut, no face, or the
/// eyes not running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EyesNear {
    /// Height of the near face divided by image height, from 0 to 1.
    pub size: f32,
}

impl EyesNear {
    pub const TYPE: &str = "pai_msgs/EyesNear";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "eyes/near";

    /// The newest replaces the last. After each look with a face (four times
    /// a second while there is one, less often while it sits still), and it
    /// means nothing after a second and a half, as the file it replaced.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
            .every(Duration::from_millis(600))
            .lasting(Duration::from_millis(1_500))
    }

    /// The size `message`, `eyes/near`'s latest, says: an unexpired message
    /// with a finite size; anything else, none.
    pub fn size_in(message: Option<&pai_bus::Message>) -> Option<f32> {
        message
            .filter(|message| !message.expired)
            .and_then(|message| message.parse::<Self>().ok())
            .map(|near| near.size)
            .filter(|size| size.is_finite())
    }
}

/// The eyes' near-face topic.
pub fn eyes_near_topics() -> Vec<(&'static str, Declaration)> {
    vec![(EyesNear::TOPIC, EyesNear::declaration())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_reads_and_is_declared_and_found() {
        assert_eq!(
            serde_json::from_str::<EyesNear>(r#"{"size":0.25}"#).unwrap(),
            EyesNear { size: 0.25 }
        );
        assert!(crate::declaration_of(EyesNear::TOPIC).is_some());
        assert_eq!(EyesNear::size_in(None), None);
    }
}
