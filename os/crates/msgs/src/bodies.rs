//! The bodies in view (`humans/bodies/tracked`): one person's 17 body points
//! as MoveNet SinglePose finds them on the lamp's NPU, said by the eyes from
//! the camera's own frames while someone may be at the lamp (`docs/eyes.md`,
//! "The body in view"; lamp-npu runs the model, `docs/npu.md`). For the eyes'
//! presence (a person whose face is out of view: standing, a back turned)
//! and the gestures (a wave, a raised hand). The points only, as shares of
//! the whole frame: never a picture, never who.
use crate::Invalid;
use pai_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// One run's bodies: at most one with MoveNet SinglePose, none when the run
/// found no person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bodies {
    /// When the camera captured the frame the points are of: its
    /// `camera/image` `stamp` (the driver's monotonic timestamp taken onto
    /// the wall clock, seconds since 1970), so a reader pairs a body with
    /// that frame, or with a look made of it.
    pub stamp: f64,
    pub bodies: Vec<Body>,
    /// The model's id, as the Store names it (`movenet-lightning-i16-1`).
    pub model: String,
}

/// One person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Body {
    /// How sure the model is that this is a person: its points' mean score,
    /// at least [`Bodies::LEAST_SCORE`].
    pub score: f32,
    /// The 17 points in COCO's order ([`Bodies::KEYPOINTS`]).
    pub keypoints: Vec<Keypoint>,
}

/// One body point: `x` a share of the frame's width from its left edge, `y`
/// of its height from its top, each 0 to 1, and how sure the model is of it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keypoint {
    pub x: f32,
    pub y: f32,
    pub score: f32,
}

impl Bodies {
    pub const TYPE: &str = "lamp_msgs/Bodies";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "humans/bodies/tracked";
    /// The eyes run at most one each 100 ms, with a look (2 to 4 a second)
    /// and only while someone may be at the lamp: no period is promised, and
    /// nothing is said with nobody there. A wave, a wrist swinging at 2 to 3
    /// a second, would need 8 to 10 a second to be seen.
    pub const EVERY: Duration = Duration::from_millis(100);
    /// A run's points mean nothing a second later.
    pub const LASTS: Duration = Duration::from_secs(1);
    /// Under this, the run found no person (lamp-npu's `pose` says `null`).
    pub const LEAST_SCORE: f32 = 0.2;
    /// COCO's 17 points, in their order.
    pub const KEYPOINTS: [&str; 17] = [
        "nose",
        "left_eye",
        "right_eye",
        "left_ear",
        "right_ear",
        "left_shoulder",
        "right_shoulder",
        "left_elbow",
        "right_elbow",
        "left_wrist",
        "right_wrist",
        "left_hip",
        "right_hip",
        "left_knee",
        "right_knee",
        "left_ankle",
        "right_ankle",
    ];

    /// The newest replaces the last; every run says one, each good for a
    /// second. With the looks, and none while nobody is there: no period is
    /// promised, as for `humans/faces/tracked`. A subscriber is given each.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest).lasting(Self::LASTS)
    }

    /// A stamp, and each body a person's 17 points within the frame.
    pub fn check(&self) -> Result<(), Invalid> {
        if !self.stamp.is_finite() || self.stamp <= 0.0 {
            return Err(Invalid(format!("stamp {} is no capture time", self.stamp)));
        }
        if self.model.is_empty() {
            return Err(Invalid("no model named".into()));
        }
        let share = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
        for body in &self.bodies {
            if !share(body.score) || body.score < Self::LEAST_SCORE {
                return Err(Invalid(format!(
                    "a body's score {} is no person's",
                    body.score
                )));
            }
            if body.keypoints.len() != Self::KEYPOINTS.len() {
                return Err(Invalid(format!(
                    "a body has {} points: COCO's 17 are said",
                    body.keypoints.len()
                )));
            }
            if let Some(k) = body
                .keypoints
                .iter()
                .find(|k| !share(k.x) || !share(k.y) || !share(k.score))
            {
                return Err(Invalid(format!(
                    "a point at ({}, {}) scored {}: each is 0 to 1",
                    k.x, k.y, k.score
                )));
            }
        }
        Ok(())
    }
}

/// The bodies topic, apart from the first topics.
pub fn bodies_topics() -> Vec<(&'static str, Declaration)> {
    vec![(Bodies::TOPIC, Bodies::declaration())]
}
