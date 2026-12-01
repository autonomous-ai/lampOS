//! A bounded projection of judgments the eyes already made. No inference,
//! pixels, identity strings, disk I/O or model calls enter this component.
use lamp_msgs::{FaceAttention, Faces, HumanAttention, SpeakingState};

pub const ENVIRONMENT: &str = "LAMP_EYES_ATTENTION";
/// Recognition normally runs every two seconds. Only a full-bar positive
/// match of a continuously present passing id lasts across that interval.
pub const KNOWN_US: u64 = 2_500_000;
const EVERY_US: u64 = 500_000;
const FRESH_US: u64 = 2_000_000;

pub fn enabled(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Closing and quickly reopening permission still retires the old camera.
/// A new permission cannot authorize frames from its predecessor's port.
pub fn same_camera_grant(captured: Option<u64>, held: Option<u64>) -> bool {
    captured.is_some() && captured == held
}

#[derive(Default)]
pub struct Attention {
    pending: Option<HumanAttention>,
    known: Vec<(String, u64, u64)>,
    last: Option<HumanAttention>,
    sent_us: Option<u64>,
    frame_us: Option<u64>,
}

impl Attention {
    /// One completed detector/mouth look, before recognition. An overfull
    /// or invalid list is unknown, never a silently truncated room count.
    pub fn observe(&mut self, seen: &Faces) {
        let faces = seen
            .faces
            .iter()
            .take(HumanAttention::MOST_FACES + 1)
            .map(|face| FaceAttention {
                id: face.id.clone(),
                facing_lamp: face.facing,
                mouth_moving: face.speaking.and_then(|mouth| match mouth.state {
                    SpeakingState::Yes => Some(true),
                    SpeakingState::No => Some(false),
                    SpeakingState::Unknown => None,
                }),
                known: false,
            })
            .collect();
        let next = HumanAttention {
            observed: true,
            faces,
        };
        self.known
            .retain(|(id, ..)| next.faces.iter().any(|f| f.id == *id));
        self.pending = Some(if next.check().is_ok() {
            next
        } else {
            HumanAttention::default()
        });
    }

    /// The existing recognizer's full-bar result for this look, before any
    /// sticky hold, follows link, lower-bar rematch or takeover fallback.
    pub fn matched(&mut self, id: &str, matched: bool, frame_us: u64, captured: Option<u64>) {
        self.known.retain(|(known, ..)| known != id);
        if let Some(hold) = captured
            && matched
            && self.pending.as_ref().is_some_and(|pending| {
                pending.observed && pending.faces.iter().any(|face| face.id == id)
            })
        {
            self.known.push((id.into(), frame_us, hold));
        }
    }

    /// Publish only the captured look's evidence, after all slow work and a
    /// fresh check of the same camera grant. No timer replays an old look.
    /// The returned time is the capture time, so work cannot renew its age.
    pub fn finish(
        &mut self,
        frame_us: u64,
        now_us: u64,
        captured: Option<u64>,
        held: Option<u64>,
    ) -> Option<(u64, HumanAttention)> {
        let mut next = self.pending.take()?;
        let fresh = same_camera_grant(captured, held)
            && frame_us > 0
            && frame_us <= now_us
            && now_us - frame_us < FRESH_US
            && self.frame_us.is_none_or(|previous| frame_us > previous);
        if frame_us <= now_us {
            self.frame_us = Some(self.frame_us.unwrap_or(0).max(frame_us));
        }
        if !fresh || !next.observed {
            return self.unavailable(now_us);
        }
        self.known.retain(|(_, at, hold)| {
            Some(*hold) == captured && *at <= frame_us && frame_us - *at < KNOWN_US
        });
        for face in &mut next.faces {
            face.known = self.known.iter().any(|(id, ..)| face.id == *id);
        }
        // Losing evidence is immediate; positive updates use the next 2 Hz
        // slot. Empty/unknown states are said once, not kept fresh forever.
        let lost = self.last.as_ref().is_some_and(|last| {
            last.faces.iter().any(|was| {
                next.faces
                    .iter()
                    .find(|face| face.id == was.id)
                    .is_none_or(|face| {
                        (was.known && !face.known)
                            || (was.facing_lamp == Some(true) && face.facing_lamp != Some(true))
                            || (was.mouth_moving == Some(true) && face.mouth_moving != Some(true))
                    })
            })
        });
        let due = self
            .sent_us
            .is_none_or(|at| now_us.saturating_sub(at) >= EVERY_US);
        if self.last.is_none()
            || lost
            || (due && (!next.faces.is_empty() || self.last.as_ref() != Some(&next)))
        {
            self.sent_us = Some(now_us);
            self.last = Some(next.clone());
            Some((frame_us, next))
        } else {
            None
        }
    }

    /// Privacy, camera loss or forgetting drops every pending match. This
    /// says unknown, not that a closed camera observed an empty room.
    pub fn unavailable(&mut self, now_us: u64) -> Option<(u64, HumanAttention)> {
        self.pending = None;
        self.known.clear();
        let next = HumanAttention::default();
        if self.last.as_ref() == Some(&next) {
            return None;
        }
        self.last = Some(next.clone());
        self.sent_us = Some(now_us);
        Some((now_us, next))
    }
}

#[cfg(test)]
mod tests;
