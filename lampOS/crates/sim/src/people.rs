//! The eyes' stand-in for who is in view (`humans/faces/tracked`). No face
//! model runs in v1: the count is the number in `DIR/people` (a viewer's
//! button, a test, or a person editing it), one if the file is absent, said
//! several times a second as the eyes do, so that the room counts as seen.
//!
//! It also says `room/presence` as lamp-eyes does on a lamp (#7301,
//! docs/presence.md, `eyes/src/away.rs`): someone while the file says one or
//! more, or a line was heard on `voice/heard` (each counted from when the
//! voice heard it, as the eyes count it), and for
//! `RoomPresence::SOMEONE_WITHIN_S` after. Heard lines are events: a voice that
//! has stopped renews nothing (the Reviewer's P2 on #9288).
//!
//! It also keeps the eyes' presence file (`DIR/present`, [`PRESENT`]) as
//! `lamp-eyes --presence-file` does on a lamp (`eyes/src/kept.rs` `Presence`):
//! one line, the near face's height as a share of the picture's, rewritten
//! while someone is in view and removed when nobody is. The real voice reads it
//! (`LAMP_EYES_PRESENCE_FILE`, as the product's lamp-voice.service sets it) to
//! know someone is at the lamp, so news held for a person is told once one
//! is there (`voice/src/task_news.rs` `someone_there`).
use crate::faces::Eyes;
use lamp_bus::{Bus, Publisher, Subscriber};
use lamp_msgs::{Face, Faces, HumanSeems, RoomPresence, SeenBy, Speech};
use std::{io, path::Path, time::Duration};

/// The eyes' presence file in the lamp's folder (`LAMP_EYES_PRESENCE_FILE` for the real voice).
pub const PRESENT: &str = "present";
/// The size the stand-in's face is said at: its height in the picture (`Face` `ymin` 0.2 to `ymax` 0.8), near by the voice's
/// rule (`speak_up.rs` `NEAR`, 0.14).
const FACE_SIZE: f32 = 0.6;

pub struct People {
    faces: Publisher,
    file: std::path::PathBuf,
    presence: Publisher,
    heard: Subscriber,
    /// When the stand-in began looking, and when someone was last there and by what, by this boot's monotonic clock (us).
    began_us: u64,
    last: Option<(u64, SeenBy)>,
    said: Option<(u64, bool)>,
    /// The presence file, and whether it is there now.
    present: std::path::PathBuf,
    kept: bool,
    /// With `--faces` (faces.rs): the real eyes, and the `humans/seems` publisher and the last look it said. Without it the stand-in says what it always did.
    real: Option<Real>,
}

struct Real {
    eyes: Eyes,
    seems: Option<Publisher>,
    said_seq: u64,
    /// Whether there is a camera's picture now: without one the stand-in says who is there.
    live: fn() -> bool,
}

impl People {
    pub fn on(bus: &Bus, dir: &Path) -> io::Result<People> {
        let mut presence =
            bus.publisher_declared(RoomPresence::TOPIC, &RoomPresence::declaration(), "eyes")?;
        presence.expires_after(Some(RoomPresence::LASTS));
        Ok(People {
            faces: bus.publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")?,
            file: dir.join("people"),
            presence,
            heard: bus.subscribe_typed(Speech::TOPICS[0], "sim_presence", Speech::TYPE)?,
            began_us: lamp_ipc::monotonic_us(),
            last: None,
            said: None,
            present: dir.join(PRESENT),
            kept: false,
            real: None,
        })
    }

    /// Faces from the real eyes in place of the fixed stand-in (`--faces`, `--full`) while `live` says there is a picture;
    /// `seems` says whether `humans/seems` is said.
    pub fn seeing(
        mut self,
        bus: &Bus,
        eyes: Eyes,
        seems: bool,
        live: fn() -> bool,
    ) -> io::Result<People> {
        let seems = if seems {
            Some(bus.publisher_declared(HumanSeems::TOPIC, &HumanSeems::declaration(), "eyes")?)
        } else {
            None
        };
        self.real = Some(Real {
            eyes,
            seems,
            said_seq: 0,
            live,
        });
        Ok(self)
    }

    /// Says `room/presence` once a second, and at once when someone comes or goes.
    pub fn say_presence(&mut self) -> io::Result<()> {
        let now_us = lamp_ipc::monotonic_us();
        // Each line heard counts from when the voice heard it, never later than now: lines that waited are as old as
        // they are, as the eyes take them (`eyes/src/bus_out.rs`).
        while let Some(line) = self.heard.recv(Duration::ZERO)? {
            let at_us = line.header.at_us.min(now_us);
            if self.last.is_none_or(|(last, _)| at_us >= last) {
                self.last = Some((at_us, SeenBy::Voice));
            }
        }
        if self.count() > 0 {
            self.last = Some((now_us, SeenBy::Face));
        }
        let value = presence_at(now_us, self.began_us, self.last);
        let due = self.said.is_none_or(|(at_us, someone)| {
            someone != value.someone
                || now_us.saturating_sub(at_us) >= RoomPresence::EVERY.as_micros() as u64
        });
        if !due {
            return Ok(());
        }
        self.presence.publish_json(now_us, &value)?;
        self.said = Some((now_us, value.someone));
        Ok(())
    }

    /// The count now, from the file.
    pub fn count(&self) -> usize {
        if let Some(real) = self.real.as_ref().filter(|real| (real.live)()) {
            return real.eyes.latest().map_or(0, |look| look.faces.faces.len());
        }
        std::fs::read_to_string(&self.file)
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(1)
            .min(8)
    }

    /// Says who is in view, once, and keeps the presence file to match: fresh while someone is in view (the voice takes a file
    /// older than 1.5 s as nobody), gone when nobody is.
    pub fn say(&mut self) -> io::Result<()> {
        // Asked once, so that one turn is the eyes' or the stand-in's throughout.
        let eyes_decide = self.real.as_ref().is_some_and(|real| (real.live)());
        let look = self
            .real
            .as_ref()
            .filter(|_| eyes_decide)
            .and_then(|real| real.eyes.latest());
        let count = if eyes_decide {
            look.as_ref().map_or(0, |look| look.faces.faces.len())
        } else {
            self.count()
        };
        if count > 0 {
            // Whole or not at all, as the eyes write it.
            let mut writing = self.present.clone().into_os_string();
            writing.push(".new");
            let size = look.as_ref().map_or(FACE_SIZE, |look| look.near);
            std::fs::write(&writing, format!("{size:.3}\n"))?;
            std::fs::rename(&writing, &self.present)?;
            self.kept = true;
        } else if self.kept {
            let _ = std::fs::remove_file(&self.present);
            self.kept = false;
        }
        if let (Some(real), Some(look)) = (self.real.as_mut(), look.as_ref()) {
            if let (Some(seems), Some(read)) = (real.seems.as_mut(), look.seems)
                && look.seq != real.said_seq
            {
                seems.publish_json(lamp_ipc::monotonic_us(), &read)?;
            }
            real.said_seq = look.seq;
            self.faces
                .publish_json(lamp_ipc::monotonic_us(), &look.faces)?;
            return Ok(());
        }
        if eyes_decide {
            // The eyes see nobody: an empty list, as the stand-in's no-one.
            self.faces
                .publish_json(lamp_ipc::monotonic_us(), &Faces { faces: Vec::new() })?;
            return Ok(());
        }
        let faces = (0..count)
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

/// `room/presence` at `now_us`: someone while last seen or heard within `RoomPresence::SOMEONE_WITHIN_S`, else nobody
/// for as long as since then (or since the stand-in began, with nobody yet). Times by this boot's monotonic clock, in us.
pub fn presence_at(now_us: u64, began_us: u64, last: Option<(u64, SeenBy)>) -> RoomPresence {
    let within_us = u64::from(RoomPresence::SOMEONE_WITHIN_S) * 1_000_000;
    match last {
        Some((at_us, by)) if now_us.saturating_sub(at_us) < within_us => RoomPresence {
            someone: true,
            nobody_s: 0,
            by: Some(by),
        },
        _ => {
            let from_us = last.map_or(began_us, |(at_us, _)| at_us);
            RoomPresence {
                someone: false,
                nobody_s: u32::try_from(now_us.saturating_sub(from_us) / 1_000_000)
                    .unwrap_or(u32::MAX),
                by: None,
            }
        }
    }
}

impl Drop for People {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.present);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_msgs::{Voice, VoiceState};

    const S: u64 = 1_000_000;

    #[test]
    fn someone_seen_stays_someone_for_twenty_seconds_then_nobody_counts_from_then() {
        let began = 1_000 * S;
        let at = |s: u64| presence_at(began + s * S, began, Some((began + 5 * S, SeenBy::Voice)));
        assert_eq!(presence_at(began + 3 * S, began, None).nobody_s, 3);
        assert!(!presence_at(began + 3 * S, began, None).someone);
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

    fn heard(text: &str) -> Speech {
        Speech {
            text: text.into(),
            finished: true,
            locale: None,
            request: None,
        }
    }

    /// The Reviewer's P2 on #9288: a voice that said it was speaking and then stopped (its publisher gone) keeps no
    /// one there: `voice/state` is not read, and a heard line counts from when it was heard, not when it was read.
    /// A line heard now is someone, by voice; once the voice stops, presence runs out 20 s after its last line.
    #[test]
    fn a_stopped_voice_renews_nothing_and_a_heard_line_counts_from_when_it_was_heard() {
        let root = crate::test_root().join(format!("lsm-presence-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("lamp");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("people"), "0\n").unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let mut people = People::on(&bus, &dir).unwrap();
        let reader = bus.clone();
        let said = || {
            let message = reader.latest(RoomPresence::TOPIC).unwrap().unwrap();
            serde_json::from_slice::<RoomPresence>(&message.payload).unwrap()
        };
        // A voice says it is speaking, once, and goes away: nobody.
        {
            let mut voice = bus
                .publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), "voice")
                .unwrap();
            voice
                .publish_json(
                    lamp_ipc::monotonic_us(),
                    &VoiceState {
                        state: Voice::Speaking,
                    },
                )
                .unwrap();
        }
        people.say_presence().unwrap();
        assert!(
            !said().someone,
            "a voice state alone, from a voice now gone"
        );
        // A line heard 30 s ago, read only now: it counts from when it was heard, so it is nobody already.
        let mut lines = bus
            .publisher_declared(Speech::TOPICS[0], &Speech::declaration(), "voice")
            .unwrap();
        let now = lamp_ipc::monotonic_us();
        lines
            .publish_json(now.saturating_sub(30 * S), &heard("an old line"))
            .unwrap();
        people.said = None;
        people.say_presence().unwrap();
        let old = said();
        assert!(!old.someone, "{old:?}");
        assert!(old.nobody_s >= 29, "{old:?}");
        // A line heard now: someone, by voice, and still with no further line until 20 s after it.
        lines
            .publish_json(lamp_ipc::monotonic_us(), &heard("hello lamp"))
            .unwrap();
        people.said = None;
        people.say_presence().unwrap();
        assert_eq!(said().by, Some(SeenBy::Voice));
        let (at_us, _) = people.last.unwrap();
        assert!(!presence_at(at_us + 21 * S, people.began_us, people.last).someone);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The eyes' presence file, as the voice reads it (`speak_up.rs`): a size of 0.14 or more while someone is in view,
    /// no file while nobody is, and none left when the stand-in ends.
    #[test]
    fn the_presence_file_says_a_near_face_while_someone_is_in_view_and_is_gone_when_nobody_is() {
        let root = crate::test_root().join(format!("lsm-present-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("lamp");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("people"), "0\n").unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let file = dir.join(PRESENT);
        {
            let mut people = People::on(&bus, &dir).unwrap();
            people.say().unwrap();
            assert!(!file.exists(), "nobody in view: no file");
            std::fs::write(dir.join("people"), "1\n").unwrap();
            people.say().unwrap();
            let size: f32 = std::fs::read_to_string(&file)
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            assert!(size >= 0.14, "a near face by the voice's rule: {size}");
            std::fs::write(dir.join("people"), "0\n").unwrap();
            people.say().unwrap();
            assert!(!file.exists(), "nobody again: the file is gone");
            std::fs::write(dir.join("people"), "2\n").unwrap();
            people.say().unwrap();
            assert!(file.exists());
        }
        assert!(!file.exists(), "the stand-in ended: no stale file left");
        let _ = std::fs::remove_dir_all(&root);
    }
}
