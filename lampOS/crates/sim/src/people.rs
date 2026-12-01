//! The eyes' stand-in for who is in view (`humans/faces/tracked`). No face
//! model runs in v1: the count is the number in `DIR/people` (a viewer's
//! button, a test, or a person editing it), one if the file is absent, said
//! several times a second as the eyes do, so that the room counts as seen.
//!
//! It also says `room/presence` as lamp-eyes does on a lamp (#7301,
//! docs/presence.md), so the real lamp-body's own idle runs: someone is there
//! while the file says one or more, or the voice is in a turn, and for
//! `RoomPresence::SOMEONE_WITHIN_S` after.
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{Face, Faces, RoomPresence, SeenBy, Voice, VoiceState};
use std::{
    io,
    path::Path,
    time::{Duration, Instant},
};

pub struct People {
    faces: Publisher,
    file: std::path::PathBuf,
    bus: Bus,
    presence: Publisher,
    /// Since the stand-in began looking, and when someone was last there and by what.
    began: Instant,
    last: Option<(Instant, SeenBy)>,
    said: Option<(Instant, bool)>,
}

impl People {
    pub fn on(bus: &Bus, dir: &Path) -> io::Result<People> {
        let mut presence =
            bus.publisher_declared(RoomPresence::TOPIC, &RoomPresence::declaration(), "eyes")?;
        presence.expires_after(Some(RoomPresence::LASTS));
        Ok(People {
            faces: bus.publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")?,
            file: dir.join("people"),
            bus: bus.clone(),
            presence,
            began: Instant::now(),
            last: None,
            said: None,
        })
    }

    /// Whether the voice is in a turn now (listening, thinking or speaking), from its kept `voice/state`.
    fn voice_in_a_turn(&self) -> bool {
        let Ok(Some(message)) = self.bus.latest(VoiceState::TOPIC) else {
            return false;
        };
        !message.expired
            && serde_json::from_slice::<VoiceState>(&message.payload)
                .is_ok_and(|voice| voice.state != Voice::Resting)
    }

    /// Says `room/presence` once a second, and at once when someone comes or goes.
    pub fn say_presence(&mut self) -> io::Result<()> {
        let now = Instant::now();
        if self.count() > 0 {
            self.last = Some((now, SeenBy::Face));
        } else if self.voice_in_a_turn() {
            self.last = Some((now, SeenBy::Voice));
        }
        let value = presence_at(now, self.began, self.last);
        let due = self.said.is_none_or(|(at, someone)| {
            someone != value.someone || now.duration_since(at) >= RoomPresence::EVERY
        });
        if !due {
            return Ok(());
        }
        self.presence
            .publish_json(lamp_ipc::monotonic_us(), &value)?;
        self.said = Some((now, value.someone));
        Ok(())
    }

    /// The count now, from the file.
    pub fn count(&self) -> usize {
        std::fs::read_to_string(&self.file)
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(1)
            .min(8)
    }

    /// Says who is in view, once.
    pub fn say(&mut self) -> io::Result<()> {
        let faces = (0..self.count())
            .map(|k| Face {
                pitch: None,
                looking: None,
                id: format!("sim{k}"),
                xmin: 0.3,
                ymin: 0.2,
                xmax: 0.7,
                ymax: 0.8,
                confidence: 0.99,
                yaw: Some(0.0),
                facing: Some(true),
                speaking: None,
                follows: None,
            })
            .collect();
        self.faces
            .publish_json(lamp_ipc::monotonic_us(), &Faces { faces })?;
        Ok(())
    }
}

/// `room/presence` at `now`: someone while last seen or heard within `RoomPresence::SOMEONE_WITHIN_S`, else nobody for
/// as long as since then (or since the stand-in began, with nobody yet).
pub fn presence_at(now: Instant, began: Instant, last: Option<(Instant, SeenBy)>) -> RoomPresence {
    let within = Duration::from_secs(u64::from(RoomPresence::SOMEONE_WITHIN_S));
    match last {
        Some((at, by)) if now.duration_since(at) < within => RoomPresence {
            someone: true,
            nobody_s: 0,
            by: Some(by),
        },
        _ => {
            let from = last.map_or(began, |(at, _)| at);
            RoomPresence {
                someone: false,
                nobody_s: u32::try_from(now.duration_since(from).as_secs()).unwrap_or(u32::MAX),
                by: None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn someone_seen_stays_someone_for_twenty_seconds_then_nobody_counts_from_then() {
        let began = Instant::now();
        let seen = began + Duration::from_secs(5);
        let at = |s: u64| {
            presence_at(
                began + Duration::from_secs(s),
                began,
                Some((seen, SeenBy::Voice)),
            )
        };
        assert_eq!(
            presence_at(began + Duration::from_secs(3), began, None).nobody_s,
            3
        );
        assert!(!presence_at(began + Duration::from_secs(3), began, None).someone);
        assert_eq!(
            at(6),
            RoomPresence {
                someone: true,
                nobody_s: 0,
                by: Some(SeenBy::Voice)
            }
        );
        assert!(at(24).someone);
        assert_eq!(
            at(26),
            RoomPresence {
                someone: false,
                nobody_s: 21,
                by: None
            }
        );
    }
}
