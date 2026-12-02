//! The eyes' stand-in for who is in view (`humans/faces/tracked`). No face
//! model runs in v1: the count is the number in `DIR/people` (a viewer's
//! button, a test, or a person editing it), one if the file is absent, said
//! several times a second as the eyes do, so that the room counts as seen.
//!
//! It also keeps the eyes' presence file (`DIR/present`, [`PRESENT`]) as
//! `lamp-eyes --presence-file` does on a lamp (`eyes/src/kept.rs` `Presence`):
//! one line, the near face's height as a share of the picture's, rewritten
//! while someone is in view and removed when nobody is. The real voice reads it
//! (`LAMP_EYES_PRESENCE_FILE`, as the product's lamp-voice.service sets it) to
//! know someone is at the lamp, so news held for a person is told once one
//! is there (`voice/src/task_news.rs` `someone_there`).
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{Face, Faces};
use std::{io, path::Path};

/// The eyes' presence file in the lamp's folder (`LAMP_EYES_PRESENCE_FILE` for the real voice).
pub const PRESENT: &str = "present";
/// The size the stand-in's face is said at: its height in the picture (`Face` `ymin` 0.2 to `ymax` 0.8), near by the voice's
/// rule (`speak_up.rs` `NEAR`, 0.14).
const FACE_SIZE: f32 = 0.6;

pub struct People {
    faces: Publisher,
    file: std::path::PathBuf,
    /// The presence file, and whether it is there now.
    present: std::path::PathBuf,
    kept: bool,
}

impl People {
    pub fn on(bus: &Bus, dir: &Path) -> io::Result<People> {
        Ok(People {
            faces: bus.publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")?,
            file: dir.join("people"),
            present: dir.join(PRESENT),
            kept: false,
        })
    }

    /// The count now, from the file.
    pub fn count(&self) -> usize {
        std::fs::read_to_string(&self.file)
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(1)
            .min(8)
    }

    /// Says who is in view, once, and keeps the presence file to match: fresh while someone is in view (the voice takes a file
    /// older than 1.5 s as nobody), gone when nobody is.
    pub fn say(&mut self) -> io::Result<()> {
        let count = self.count();
        if count > 0 {
            // Whole or not at all, as the eyes write it.
            let mut writing = self.present.clone().into_os_string();
            writing.push(".new");
            std::fs::write(&writing, format!("{FACE_SIZE:.3}\n"))?;
            std::fs::rename(&writing, &self.present)?;
            self.kept = true;
        } else if self.kept {
            let _ = std::fs::remove_file(&self.present);
            self.kept = false;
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

impl Drop for People {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.present);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
