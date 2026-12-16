//! Before the eyes are asked to remember someone: wait until one clear face
//! sits still in the recording's own looks (`docs/vision-eval.md`,
//! "Remembering a person"). On 4 December the runner asked 2.7 s after the
//! seat's Enter, while the person was still walking in, and the eyes kept
//! prints of a face cut by the picture's left edge (detector score 0.77 to
//! 0.91) under the seated person's id.
//!
//! The eyes take a remembered face's prints only while exactly one face is
//! at least [`NEAR_HEIGHT`] of the picture high (`who::Taking`), so that is
//! the face judged here, by the same rule, from `looks.jsonl` as the eyes
//! write it beside the session's timeline.

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

use crate::looks::{FaceBox, Look, NEAR_HEIGHT};

/// The least time from the remember step's start before the eyes are asked:
/// the person has sat down and stopped moving.
pub const SETTLE_MS: u64 = 5_000;
/// How long the one clear face must stay where it is, on the looks' clock.
pub const STEADY_MS: u64 = 2_000;
/// The least detector score of a clear face: the score the mismatch switch
/// counts a print clear at (`LAMP_FACE_MISMATCH_LETS_GO`).
pub const CLEAR_SCORE: f32 = 0.80;
/// How near the picture's edge a clear face's box may come, as a share of
/// the picture: a box touching an edge is a face cut by it.
pub const EDGE: f32 = 0.02;
/// Another face at least this high is someone else in view (a face in the
/// background, across the room, is smaller).
pub const OTHER_HEIGHT: f32 = 0.06;
/// How far the face's centre may move from where the still run began, as a
/// share of the picture, and its height change, as a share of its height.
pub const MOVE: f32 = 0.05;
pub const GROW: f32 = 0.15;
/// The wait when the recording's looks cannot be read, counted down from
/// the step's start.
pub const FIXED_S: u32 = 8;
/// With no look read this long after the step's start, the looks are taken
/// as not readable and the fixed wait is used.
pub const NO_LOOKS_MS: u64 = 3_000;
/// How long to wait for a clear face before the operator is asked.
pub const ASK_AFTER_MS: u64 = 60_000;

/// What one look shows of the seat, for remembering.
#[derive(Clone, Debug, PartialEq)]
pub enum Shows {
    /// No face found.
    NoFace,
    /// Faces found, none at least [`NEAR_HEIGHT`] high: the largest's height.
    TooSmall(f32),
    /// More than one face at least [`OTHER_HEIGHT`] high: how many.
    Others(usize),
    /// The one face touches the picture's edge.
    Cut,
    /// The one face's detector score is under [`CLEAR_SCORE`].
    Unclear(f32),
    /// One clear face, whole, alone.
    Clear(FaceBox),
}

impl Shows {
    pub fn of(look: &Look) -> Self {
        let largest = look
            .faces
            .iter()
            .max_by(|a, b| a.height.total_cmp(&b.height));
        let Some(face) = largest else {
            return Self::NoFace;
        };
        if face.height < NEAR_HEIGHT {
            return Self::TooSmall(face.height);
        }
        let others = look
            .faces
            .iter()
            .filter(|each| each.height >= OTHER_HEIGHT)
            .count();
        if others > 1 {
            return Self::Others(others);
        }
        if face.x < EDGE
            || face.y < EDGE
            || face.x + face.width > 1.0 - EDGE
            || face.y + face.height > 1.0 - EDGE
        {
            return Self::Cut;
        }
        if face.score < CLEAR_SCORE {
            return Self::Unclear(face.score);
        }
        Self::Clear(face.clone())
    }

    /// What the person is told while the face is not clear.
    pub fn say(&self) -> String {
        match self {
            Self::NoFace => "no face: sit down and face the lamp".to_owned(),
            Self::TooSmall(height) => format!(
                "the face is too small ({:.0} % of the picture high): sit closer",
                height * 100.0
            ),
            Self::Others(count) => {
                format!("{count} faces in view: the other person out of view")
            }
            Self::Cut => "the face is cut by the picture's edge: sit in the middle".to_owned(),
            Self::Unclear(score) => {
                format!("the face is not clear (score {score:.2}): face the lamp")
            }
            Self::Clear(_) => "clear: hold still".to_owned(),
        }
    }
}

/// The wait for one clear face sitting still.
#[derive(Clone, Debug)]
pub struct Settle {
    /// When the step began, on the wall clock (Unix ms).
    started_ms: u64,
    /// The still run: its first look's time and box, and its last look's
    /// time.
    run: Option<(u64, FaceBox, u64)>,
    /// What the last look showed.
    last: Option<Shows>,
}

impl Settle {
    pub fn new(started_ms: u64) -> Self {
        Self {
            started_ms,
            run: None,
            last: None,
        }
    }

    /// One look, in the order the eyes wrote them.
    pub fn look(&mut self, look: &Look) {
        let seen = Shows::of(look);
        self.run = match (&seen, self.run.take()) {
            (Shows::Clear(face), Some((first_ms, first, _))) if still(&first, face) => {
                Some((first_ms, first, look.at_unix_ms))
            }
            (Shows::Clear(face), _) => Some((look.at_unix_ms, face.clone(), look.at_unix_ms)),
            _ => None,
        };
        self.last = Some(seen);
    }

    /// What the last look showed; none before the first.
    pub fn last(&self) -> Option<&Shows> {
        self.last.as_ref()
    }

    /// Milliseconds left before the eyes may be asked, at `now_ms` on the
    /// wall clock: none while no clear face sits still, 0 once it may.
    pub fn left_ms(&self, now_ms: u64) -> Option<u64> {
        let (first_ms, _, last_ms) = self.run.as_ref()?;
        let settle = SETTLE_MS.saturating_sub(now_ms.saturating_sub(self.started_ms));
        let steady = STEADY_MS.saturating_sub(last_ms.saturating_sub(*first_ms));
        Some(settle.max(steady))
    }
}

/// Whether `now` is where `first` was: its centre moved less than [`MOVE`]
/// of the picture, its height changed less than [`GROW`] of itself.
fn still(first: &FaceBox, now: &FaceBox) -> bool {
    let centre = |face: &FaceBox| (face.x + face.width / 2.0, face.y + face.height / 2.0);
    let ((x0, y0), (x1, y1)) = (centre(first), centre(now));
    (x1 - x0).hypot(y1 - y0) < MOVE && (now.height - first.height).abs() < GROW * first.height
}

/// The looks the eyes write from now on: `looks.jsonl` read from its end as
/// it grows, whole lines only.
pub struct Tail {
    file: File,
    partial: Vec<u8>,
}

impl Tail {
    /// Open `path` at its end: only looks written from now on are read.
    pub fn at_end(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        file.seek(SeekFrom::End(0))?;
        Ok(Self {
            file,
            partial: Vec::new(),
        })
    }

    /// The looks written since the last read; a line that is not a look is
    /// skipped, and a line not yet ended waits for the next read.
    pub fn looks(&mut self) -> io::Result<Vec<Look>> {
        let mut read = Vec::new();
        self.file.read_to_end(&mut read)?;
        self.partial.extend_from_slice(&read);
        let Some(end) = self.partial.iter().rposition(|byte| *byte == b'\n') else {
            return Ok(Vec::new());
        };
        let whole: Vec<u8> = self.partial.drain(..=end).collect();
        Ok(whole
            .split(|byte| *byte == b'\n')
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn face(x: f32, y: f32, width: f32, height: f32, score: f32) -> FaceBox {
        FaceBox {
            x,
            y,
            width,
            height,
            score,
        }
    }

    fn look(at: u64, faces: Vec<FaceBox>) -> Look {
        Look {
            look: at,
            at_unix_ms: at,
            near: (!faces.is_empty()).then_some(0),
            faces,
            ..Look::default()
        }
    }

    #[test]
    fn one_whole_clear_face_alone_is_clear() {
        // 4 December, look 2666: the second remember, one face, centred.
        let centred = face(0.411, 0.288, 0.098, 0.162, 0.91);
        assert_eq!(
            Shows::of(&look(0, vec![centred.clone()])),
            Shows::Clear(centred.clone())
        );
        // A small face across the room does not stop it.
        let far = face(0.8, 0.3, 0.03, 0.04, 0.9);
        assert_eq!(
            Shows::of(&look(0, vec![far.clone(), centred.clone()])),
            Shows::Clear(centred)
        );
        assert_eq!(Shows::of(&look(0, vec![far])), Shows::TooSmall(0.04));
        assert_eq!(Shows::of(&look(0, vec![])), Shows::NoFace);
    }

    #[test]
    fn the_fourth_of_december_remember_was_never_clear() {
        // Looks 920 to 924: the person walking in, cut by the top or the
        // left edge, beside the seated one's smaller face; then 925, the
        // seated face alone, under a tenth of the picture high.
        let seated = face(0.55, 0.352, 0.047, 0.079, 0.92);
        let walking = [
            face(0.182, -0.007, 0.164, 0.227, 0.89),
            face(0.176, -0.002, 0.158, 0.222, 0.91),
            face(0.098, 0.001, 0.174, 0.19, 0.77),
            face(-0.001, -0.005, 0.096, 0.189, 0.92),
            face(0.002, -0.002, 0.15, 0.175, 0.8),
        ];
        for (at, cut) in (0..).zip(walking) {
            // The seated face is 0.079 high, over OTHER_HEIGHT: two people.
            assert_eq!(
                Shows::of(&look(at, vec![seated.clone(), cut.clone()])),
                Shows::Others(2)
            );
            assert_eq!(Shows::of(&look(at, vec![cut])), Shows::Cut);
        }
        let alone = face(0.558, 0.387, 0.056, 0.092, 0.89);
        assert_eq!(Shows::of(&look(0, vec![alone])), Shows::TooSmall(0.092));
        // And a whole face the detector is unsure of.
        assert_eq!(
            Shows::of(&look(0, vec![face(0.4, 0.3, 0.1, 0.16, 0.72)])),
            Shows::Unclear(0.72)
        );
    }

    #[test]
    fn it_waits_five_seconds_and_two_seconds_still() {
        let sat = face(0.41, 0.29, 0.096, 0.16, 0.92);
        let mut settle = Settle::new(10_000);
        assert_eq!(settle.left_ms(10_000), None);
        // Clear from 1 s after the step's start, a look every 250 ms.
        for at in (11_000..=13_000).step_by(250) {
            settle.look(&look(at, vec![sat.clone()]));
        }
        // Still for 2 s, but 5 s from the start are not over.
        assert_eq!(settle.left_ms(13_000), Some(2_000));
        assert_eq!(settle.left_ms(15_000), Some(0));
        // A face that moves starts the still run again.
        let moved = face(0.30, 0.29, 0.096, 0.16, 0.92);
        settle.look(&look(15_250, vec![moved.clone()]));
        assert_eq!(settle.left_ms(15_250), Some(2_000));
        settle.look(&look(16_250, vec![moved.clone()]));
        assert_eq!(settle.left_ms(16_250), Some(1_000));
        // One look that is not clear ends the run.
        settle.look(&look(16_500, vec![]));
        assert_eq!(settle.left_ms(16_500), None);
        assert_eq!(settle.last(), Some(&Shows::NoFace));
        // Leaning in (the height grows by a sixth) is not still either.
        let mut settle = Settle::new(0);
        settle.look(&look(6_000, vec![sat.clone()]));
        settle.look(&look(8_000, vec![face(0.41, 0.29, 0.112, 0.187, 0.92)]));
        assert_eq!(settle.left_ms(8_000), Some(2_000));
    }

    #[test]
    fn the_tail_reads_whole_new_lines_only() {
        let folder = std::env::temp_dir().join(format!(
            "vision-eval-settle-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("looks.jsonl");
        let mut file = File::create(&path).unwrap();
        // A look written before the step is not read.
        writeln!(file, r#"{{"look":1,"at_unix_ms":1000}}"#).unwrap();
        let mut tail = Tail::at_end(&path).unwrap();
        assert!(tail.looks().unwrap().is_empty());
        // Half a line waits for the rest; a broken line is skipped.
        write!(
            file,
            "{{\"look\":2,\"at_unix_ms\":2000}}\nnot json\n{{\"look\":3,"
        )
        .unwrap();
        let read = tail.looks().unwrap();
        assert_eq!(read.iter().map(|look| look.look).collect::<Vec<_>>(), [2]);
        writeln!(file, "\"at_unix_ms\":3000}}").unwrap();
        let read = tail.looks().unwrap();
        assert_eq!(read.iter().map(|look| look.look).collect::<Vec<_>>(), [3]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
