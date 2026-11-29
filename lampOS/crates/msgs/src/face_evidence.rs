//! Capture-dated face evidence for the optional, single-turn face search.
use crate::{ClockStamp, Invalid};
use lamp_bus::{Declaration, Kind};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceEvidenceFace {
    /// Centre in the image, from left/top zero to right/bottom one.
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceEvidence {
    /// Driver start-of-exposure time on the named host boot's CLOCK_MONOTONIC.
    pub capture: ClockStamp,
    /// Camera open completed, separately from capture and inference.
    pub epoch_started_us: u64,
    /// Actual detector completion, never substituted for capture.
    pub ready_us: u64,
    /// This topic's publisher boot, slash, nonzero camera-open generation.
    pub eyes_epoch: String,
    /// Every detection before still-face or largest-face selection.
    pub face_count: u32,
    /// Present only for exactly one valid detection; no largest-face shortcut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceEvidenceFace>,
}

impl FaceEvidence {
    pub const TYPE: &str = "lamp_msgs/FaceEvidence";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "humans/faces/evidence";
    pub const SOURCE: &str = "eyes";
    pub const LASTS: Duration = Duration::from_millis(500);

    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest).lasting(Self::LASTS)
    }

    pub fn check(&self) -> Result<(), Invalid> {
        self.capture.check()?;
        if self.capture.at_us == 0
            || self.capture.sequence == 0
            || self.epoch_started_us == 0
            || self.epoch_started_us > self.capture.at_us
            || self.capture.at_us > self.ready_us
            || !valid_epoch(&self.eyes_epoch)
            || self.face.is_some() && self.face_count != 1
            || self.face.as_ref().is_some_and(|face| {
                ![face.x, face.y]
                    .into_iter()
                    .all(|n| n.is_finite() && (0.0..=1.0).contains(&n))
            })
        {
            return Err(Invalid("invalid face capture evidence".into()));
        }
        Ok(())
    }

    /// Validate content and its producing stream. Freshness is measured from
    /// capture, never from the bus publication; callers also fence admission,
    /// camera-close edges and generations already retired.
    pub fn current_at(
        &self,
        source: &str,
        publisher_boot: &str,
        clock_id: &str,
        now_us: u64,
    ) -> bool {
        self.check().is_ok()
            && source == Self::SOURCE
            && self
                .eyes_epoch
                .rsplit_once('/')
                .is_some_and(|(boot, _)| boot == publisher_boot)
            && self.capture.clock_id == clock_id
            && self.ready_us <= now_us
            && now_us - self.capture.at_us <= Self::LASTS.as_micros() as u64
    }
}

/// Camera lifecycle, independent of captured frames. Closing or replacing a
/// stream invalidates its evidence even when no new SOE frame can be produced.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaceEpoch {
    /// Lifecycle publication on the host boot clock; never a capture stamp.
    pub stamp: ClockStamp,
    /// The evidence publisher's boot and camera generation, not this topic's boot.
    pub eyes_epoch: String,
    /// Verified USB camera, physical port and negotiated image size.
    pub camera_binding: String,
    /// Evidence eligibility. False invalidates immediately; only CameraClosed
    /// can acknowledge that the driver has actually released the camera.
    pub open: bool,
    /// For a camera lease renewal, the opening it witnessed. The stamp is
    /// the driver's actual recent exposure, independent of detector cadence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_us: Option<u64>,
}
impl FaceEpoch {
    pub const TYPE: &str = "lamp_msgs/FaceEpoch";
    pub const VERSION: u32 = 1;
    pub const TOPIC: &str = "eyes/face_epoch";
    pub const SOURCE: &str = "eyes";
    /// A lifecycle state has no invented periodic capture promise. Consumers
    /// additionally require fresh captured evidence and current privacy.
    pub fn declaration() -> Declaration {
        Declaration::new(Self::TYPE, Self::VERSION, Kind::Latest)
    }
    pub fn check(&self) -> Result<(), Invalid> {
        self.stamp.check()?;
        if self.stamp.at_us == 0
            || self.stamp.sequence == 0
            || !valid_epoch(&self.eyes_epoch)
            || self.camera_binding.trim().is_empty()
            || self.camera_binding.len() > 256
            || self
                .opened_us
                .is_some_and(|at| !self.open || at == 0 || at > self.stamp.at_us)
        {
            return Err(Invalid("invalid face camera lifecycle".into()));
        }
        Ok(())
    }
}

fn valid_epoch(value: &str) -> bool {
    value.rsplit_once('/').is_some_and(|(boot, epoch)| {
        !boot.is_empty()
            && boot.len() <= 128
            && boot
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            && epoch
                .parse::<u64>()
                .is_ok_and(|n| n > 0 && n.to_string() == epoch)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CallAdmission, declaration_of};

    #[test]
    fn the_caller_gaze_topics_have_their_declared_types_and_lifetimes() {
        for (topic, declaration) in [
            (CallAdmission::TOPIC, CallAdmission::declaration()),
            (FaceEpoch::TOPIC, FaceEpoch::declaration()),
            (FaceEvidence::TOPIC, FaceEvidence::declaration()),
        ] {
            assert_eq!(declaration_of(topic), Some(declaration));
        }
    }
}
