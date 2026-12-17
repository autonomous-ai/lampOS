//! How the person at the lamp seems, from their face (#1671, step 1): a
//! read for measuring, which nothing acts on yet.
//!
//! The near face the eyes already cut out upright for recognition
//! ([`crate::who::align`]) is turned grey and 64 by 64, and the FER+
//! expression model (the ONNX model zoo's `emotion-ferplus-8`, MIT) scores
//! eight expressions. They are reduced, as V1 did, to `positive`
//! (happiness), `negative` (sadness, anger, disgust, fear and contempt) or
//! `unsure`, with a confidence ([`judge`]). No picture, print or name is
//! kept or said: only the kind and the confidence.
use crate::who::SIDE as ALIGNED;
use pai_msgs::{HumanSeems, SeemsKind, SeemsReader};
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path, sync::Arc, time::Duration};
use tract_onnx::prelude::*;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// The exact model file. Fetched separately and never committed here.
pub const MODEL_FILE: &str = "emotion-ferplus-8.onnx";
pub const MODEL_BYTES: u64 = 35_040_571;
pub const MODEL_SHA256: &str = "a2a2ba6a335a3b29c21acb6272f962bd3d47f84952aaffa03b60986e04efa61c";
/// The model's input: one grey face, square.
pub const SIDE: usize = 64;
/// The model's eight expressions, in its order.
pub const EXPRESSIONS: [&str; 8] = [
    "neutral",
    "happiness",
    "surprise",
    "sadness",
    "anger",
    "disgust",
    "fear",
    "contempt",
];
/// A face is read at most this often.
pub const READ_EVERY: Duration = Duration::from_secs(2);

/// The eyes' subscriber's name on `consent/state` (`pai_msgs::ConsentState`):
/// the lamp's yes to having faces' expressions read, covering everyone it
/// sees (privacy-switch.md, "Face reads stay off without a yes"), taken from
/// the voice's service alone (`pai_msgs::ConsentFollow`), never from the
/// consent folder.
pub const CONSENT_SUBSCRIBER: &str = "eyes_consent";

/// Whether a reader reads the near face now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// Less than [`READ_EVERY`] since its last read, or its last ask.
    NotYet,
    /// Due, but no yes holds on `consent/state` (none heard, the last run
    /// out, or a no): no read, asked again after [`READ_EVERY`].
    NoYes,
    /// Due, with the yes: read.
    Now,
}

/// [`Due`] for a reader last read (or last asked) at `read_at`; `yes`, the
/// face expressions yes as `consent/state` holds it now
/// (`pai_msgs::ConsentFollow::allowed`, one atomic read), is asked only
/// once the time has come.
pub fn due(read_at: Option<std::time::Instant>, yes: impl FnOnce() -> bool) -> Due {
    if read_at.is_some_and(|at| at.elapsed() < READ_EVERY) {
        Due::NotYet
    } else if yes() {
        Due::Now
    } else {
        Due::NoYes
    }
}

/// The reads a reader's own thread has done since the last look, kept only
/// while `yes` (the face expressions yes as `consent/state` holds it now)
/// still holds: a read begun before a no and done after it is dropped, so
/// nothing is said once the yes is gone. The yes is asked only for reads
/// there are.
pub fn done_while_yes<T>(done: impl IntoIterator<Item = T>, yes: impl FnOnce() -> bool) -> Vec<T> {
    let reads: Vec<T> = done.into_iter().collect();
    if reads.is_empty() || yes() {
        reads
    } else {
        Vec::new()
    }
}

/// A face is read only with its eyes at least this far apart, in the look's
/// pixels: under it, a read says nothing but `unsure` (Ten on #2602, 22 Oct
/// 02:4x: a smile Blendshape V2 reads 0.87 with the eyes 9.9 px apart reads
/// 0.18 at 7.0), and an `unsure` would break Mood's run of reads. A far
/// face gets no read instead.
pub const READ_EYES_PX: f32 = 10.0;

/// The face to read: the largest at or over [`crate::who::NEAR_ENOUGH`] of
/// the picture's height `tall`, with its eyes at least [`READ_EYES_PX`]
/// apart; none if there is none.
pub fn near_face(faces: &[crate::faces::Face], tall: f32) -> Option<(usize, &crate::faces::Face)> {
    faces
        .iter()
        .enumerate()
        .filter(|(_, face)| {
            let ((left_x, left_y), (right_x, right_y)) = (face.marks[0], face.marks[1]);
            face.height / tall.max(1.0) >= crate::who::NEAR_ENOUGH
                && (right_x - left_x).hypot(right_y - left_y) >= READ_EYES_PX
        })
        .max_by(|a, b| a.1.height.total_cmp(&b.1.height))
}

/// The face a look reads for how it seems ([`near_face`]), or none from a
/// lifted look (`dark::Looked::Lifted`). A lifted look's faces were found in
/// the dark picture lifted, but both readers take the face from the look's
/// plain picture, near black there: FER+ its aligned crop as raw grey 0 to
/// 255 ([`grey`]), Blendshape V2 the mesh's points of it. A read of that
/// would say what the dark does, not the face. As a lifted look gives no
/// print (`dark.rs`), it gives no read: the next plain look with the face
/// does, and until then nothing goes on `humans/seems`.
pub fn face_to_read(
    faces: &[crate::faces::Face],
    tall: f32,
    lifted: bool,
) -> Option<(usize, &crate::faces::Face)> {
    if lifted {
        return None;
    }
    near_face(faces, tall)
}
/// A kind is named only at or over this share of the eight; under it, the
/// read is `unsure`. Authored, to be set from the week's measure (#1671).
pub const NAMED_FROM: f32 = 0.6;

/// The face as the model takes it: grey, 64 by 64, each value 0 to 255,
/// from the aligned face's red, green and blue planes (112 by 112).
/// `None` for a face of the wrong size.
pub fn grey(aligned: &[f32]) -> Option<Vec<f32>> {
    let plane = ALIGNED * ALIGNED;
    if aligned.len() != 3 * plane {
        return None;
    }
    let at = |row: usize, column: usize| {
        let i = row * ALIGNED + column;
        0.299 * aligned[i] + 0.587 * aligned[plane + i] + 0.114 * aligned[2 * plane + i]
    };
    let scale = ALIGNED as f32 / SIDE as f32;
    let mut out = Vec::with_capacity(SIDE * SIDE);
    for row in 0..SIDE {
        let v = ((row as f32 + 0.5) * scale - 0.5).clamp(0.0, (ALIGNED - 1) as f32);
        let (v0, dv) = (v.floor() as usize, v - v.floor());
        let v1 = (v0 + 1).min(ALIGNED - 1);
        for column in 0..SIDE {
            let u = ((column as f32 + 0.5) * scale - 0.5).clamp(0.0, (ALIGNED - 1) as f32);
            let (u0, du) = (u.floor() as usize, u - u.floor());
            let u1 = (u0 + 1).min(ALIGNED - 1);
            out.push(
                at(v0, u0) * (1.0 - du) * (1.0 - dv)
                    + at(v0, u1) * du * (1.0 - dv)
                    + at(v1, u0) * (1.0 - du) * dv
                    + at(v1, u1) * du * dv,
            );
        }
    }
    Some(out)
}

/// The eight scores as shares that add to one.
pub fn shares(scores: &[f32]) -> Option<[f32; 8]> {
    if scores.len() != 8 || scores.iter().any(|score| !score.is_finite()) {
        return None;
    }
    let most = scores.iter().copied().fold(f32::MIN, f32::max);
    let mut out = [0.0f32; 8];
    for (to, score) in out.iter_mut().zip(scores) {
        *to = (score - most).exp();
    }
    let sum: f32 = out.iter().sum();
    out.iter_mut().for_each(|share| *share /= sum);
    Some(out)
}

/// The eight shares reduced to a kind and its confidence: `positive` with
/// happiness at or over [`NAMED_FROM`], `negative` with the five unhappy
/// ones together there, else `unsure` with the larger of the two.
pub fn judge(shares: &[f32; 8]) -> HumanSeems {
    let positive = shares[1];
    let negative: f32 = shares[3..].iter().sum();
    let (kind, confidence) = if positive >= NAMED_FROM {
        (SeemsKind::Positive, positive)
    } else if negative >= NAMED_FROM {
        (SeemsKind::Negative, negative)
    } else {
        (SeemsKind::Unsure, positive.max(negative))
    };
    HumanSeems {
        kind,
        confidence: confidence.clamp(0.0, 1.0),
        from: SeemsReader::FerPlus,
        mood: None,
    }
}

pub struct Reader {
    plan: Arc<TypedRunnableModel>,
}

impl Reader {
    /// Verifies the exact pinned bytes before the ONNX parser sees them.
    pub fn load(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        if file.metadata()?.len() != MODEL_BYTES {
            return Err(format!("{} has an unexpected size", path.display()).into());
        }
        let mut bytes = Vec::with_capacity(MODEL_BYTES as usize);
        file.take(MODEL_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != MODEL_BYTES {
            return Err(format!("{} changed while it was read", path.display()).into());
        }
        let digest = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        if digest != MODEL_SHA256 {
            return Err(format!("{} does not match the pinned SHA256", path.display()).into());
        }
        let plan = tract_onnx::onnx()
            .model_for_read(&mut bytes.as_slice())?
            .with_input_fact(0, f32::fact([1, 1, SIDE, SIDE]).into())?
            .into_optimized()?
            .into_runnable()?;
        Ok(Self { plan })
    }

    /// The eight shares for an aligned face (112 by 112, red, green, blue).
    pub fn shares(&self, aligned: &[f32]) -> Result<[f32; 8]> {
        let input = grey(aligned).ok_or("the face is not 112 by 112")?;
        let input = Tensor::from_shape(&[1, 1, SIDE, SIDE], &input)?;
        let outputs = self.plan.run(tvec!(input.into()))?;
        let scores = outputs
            .first()
            .ok_or("the expression model gave nothing")?
            .to_plain_array_view::<f32>()?
            .iter()
            .copied()
            .collect::<Vec<f32>>();
        shares(&scores).ok_or_else(|| "the expression model gave no eight scores".into())
    }

    /// How the face seems.
    pub fn read(&self, aligned: &[f32]) -> Result<HumanSeems> {
        Ok(judge(&self.shares(aligned)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A face this tall in a 240-high look, its eyes `eyes` px apart.
    fn face(height: f32, eyes: f32) -> crate::faces::Face {
        crate::faces::Face {
            score: 0.9,
            x: 100.0,
            y: 60.0,
            width: height * 240.0,
            height: height * 240.0,
            marks: [
                (140.0, 90.0),
                (140.0 + eyes, 90.0),
                (0.0, 0.0),
                (0.0, 0.0),
                (0.0, 0.0),
            ],
        }
    }

    /// The face read is the largest near one whose eyes are at least
    /// [`READ_EYES_PX`] apart: one just under the line gets no read, so a
    /// far face never says `unsure` to Mood.
    #[test]
    fn only_a_near_face_with_its_eyes_far_enough_apart_is_read() {
        let over = face(0.12, 10.2);
        let under = face(0.12, 9.8);
        assert_eq!(near_face(&[over], 240.0).map(|(at, _)| at), Some(0));
        assert_eq!(near_face(&[under], 240.0), None);
        // Under the line, a larger face is passed over for one that's over.
        let larger_under = face(0.2, 9.8);
        assert_eq!(
            near_face(&[larger_under, over], 240.0).map(|(at, _)| at),
            Some(1)
        );
        // Too small a share of the picture, however far apart its eyes.
        assert_eq!(near_face(&[face(0.09, 12.0)], 240.0), None);
        // A turned line between the eyes counts its length, not its width.
        let mut turned = face(0.12, 0.0);
        turned.marks[1] = (140.0 + 7.5, 90.0 + 7.5);
        assert!(near_face(&[turned], 240.0).is_some());
    }

    /// A lifted look's face is not read for how it seems: its crop would
    /// come from the plain picture, near black. The same face on a plain
    /// look is read.
    #[test]
    fn a_lifted_looks_face_is_not_read_for_how_it_seems() {
        let at_the_desk = face(0.2, 14.0);
        assert_eq!(
            face_to_read(&[at_the_desk], 240.0, false).map(|(at, _)| at),
            Some(0)
        );
        assert_eq!(face_to_read(&[at_the_desk], 240.0, true), None);
        // As without the lift, a far face gets no read on a plain look.
        assert_eq!(face_to_read(&[face(0.12, 9.8)], 240.0, false), None);
    }

    /// A Blendshape V2 read done after a no is dropped; with the yes, every
    /// read done is kept; with none done, the yes is not asked.
    #[test]
    fn a_read_done_after_a_no_is_dropped() {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(1).unwrap();
        tx.send(2).unwrap();
        assert_eq!(done_while_yes(rx.try_iter(), || false), Vec::<i32>::new());
        tx.send(3).unwrap();
        assert_eq!(done_while_yes(rx.try_iter(), || true), vec![3]);
        assert_eq!(
            done_while_yes(rx.try_iter(), || panic!("asked")),
            Vec::<i32>::new()
        );
        // As the eyes hold it: a follower that heard no yes drops the read.
        let follow = pai_msgs::ConsentFollow::default();
        tx.send(4).unwrap();
        assert!(
            done_while_yes(rx.try_iter(), || {
                follow.allowed(pai_msgs::consent::FACE_EXPRESSIONS)
            })
            .is_empty()
        );
    }

    /// The face expressions yes as `consent/state` says it, from the voice's
    /// service (here a test's publisher): no message, one said long ago (the
    /// bus hands it over to nobody), a no, and a no after a yes all leave a
    /// due reader unread; a yes reads it; before its time, the yes isn't
    /// asked.
    #[test]
    fn a_face_is_read_only_with_the_yes_on_the_topic() {
        use pai_msgs::{Consent, ConsentFollow, ConsentState, consent};
        let root = std::env::temp_dir().join(format!("seems-consent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bus = pai_bus::Bus::new(&root)
            .unwrap()
            .boot_id(Some("consent-test"));
        let follow = ConsentFollow::hear(
            bus.subscribe_typed(ConsentState::TOPIC, CONSENT_SUBSCRIBER, ConsentState::TYPE)
                .unwrap(),
        )
        .unwrap();
        let yes = || follow.allowed(consent::FACE_EXPRESSIONS);
        assert_eq!(due(None, yes), Due::NoYes, "no message");
        let mut out = bus
            .publisher_declared(ConsentState::TOPIC, &ConsentState::declaration(), "voice")
            .unwrap();
        out.stamp_monotonic_clock();
        let given = ConsentState {
            face_expressions: Consent {
                allowed: true,
                by: Some(consent::BY_APP.into()),
                at_unix_s: Some(7),
                ..Consent::default()
            },
            ..ConsentState::default()
        };
        // Said 5 s ago: run out before it is read.
        out.publish_json(pai_bus::monotonic_us().saturating_sub(5_000_000), &given)
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(due(None, yes), Due::NoYes, "a stale message");
        let until = |want: Due, state: &ConsentState, out: &mut pai_bus::Publisher| {
            let began = std::time::Instant::now();
            while due(None, yes) != want {
                out.publish_json(pai_bus::monotonic_us(), state).unwrap();
                assert!(
                    began.elapsed() < std::time::Duration::from_secs(5),
                    "{want:?}"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        until(Due::Now, &given, &mut out);
        assert_eq!(
            due(Some(std::time::Instant::now()), || panic!("asked")),
            Due::NotYet
        );
        let long_ago = std::time::Instant::now().checked_sub(READ_EVERY);
        assert_eq!(due(long_ago, yes), Due::Now);
        // A kept no, and a yes to everything else: no face read.
        let no = ConsentState {
            face_expressions: Consent {
                no: true,
                by: Some(consent::BY_VOICE.into()),
                ..Consent::default()
            },
            room_sounds: given.face_expressions.clone(),
            seen_activity: given.face_expressions.clone(),
        };
        until(Due::NoYes, &no, &mut out);
        let _ = std::fs::remove_dir_all(root);
    }

    fn even(value: f32) -> Vec<f32> {
        vec![value; 3 * ALIGNED * ALIGNED]
    }

    #[test]
    fn a_face_is_made_grey_and_64_by_64() {
        let grey_face = grey(&even(100.0)).unwrap();
        assert_eq!(grey_face.len(), SIDE * SIDE);
        assert!(grey_face.iter().all(|value| (value - 100.0).abs() < 1e-3));
        // Red alone, by its share of grey.
        let mut red = vec![0.0f32; 3 * ALIGNED * ALIGNED];
        red[..ALIGNED * ALIGNED].fill(200.0);
        assert!((grey(&red).unwrap()[0] - 59.8).abs() < 1e-3);
        // A left half dark and a right half light stays so.
        let mut halves = even(0.0);
        for plane in 0..3 {
            for row in 0..ALIGNED {
                for column in ALIGNED / 2..ALIGNED {
                    halves[plane * ALIGNED * ALIGNED + row * ALIGNED + column] = 255.0;
                }
            }
        }
        let halves = grey(&halves).unwrap();
        assert!(halves[10 * SIDE + 5] < 1.0 && halves[10 * SIDE + 60] > 254.0);
        assert!(grey(&[0.0; 10]).is_none());
    }

    #[test]
    fn the_scores_become_shares_that_add_to_one() {
        let shares = shares(&[0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).unwrap();
        assert!((shares.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        assert!(shares[1] > shares[0]);
        assert!(super::shares(&[0.0; 7]).is_none());
        assert!(super::shares(&[f32::NAN; 8]).is_none());
        // Large scores do not overflow.
        assert!(super::shares(&[1e4; 8]).unwrap()[0].is_finite());
    }

    #[test]
    fn a_read_is_named_only_when_one_kind_holds_most() {
        let read = |shares: [f32; 8]| judge(&shares);
        let happy = read([0.2, 0.7, 0.1, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(happy.kind, SeemsKind::Positive);
        assert!((happy.confidence - 0.7).abs() < 1e-6);
        assert_eq!(happy.from, SeemsReader::FerPlus);
        // The five unhappy ones together.
        let low = read([0.3, 0.05, 0.0, 0.3, 0.15, 0.1, 0.05, 0.05]);
        assert_eq!(low.kind, SeemsKind::Negative);
        assert!((low.confidence - 0.65).abs() < 1e-6);
        // Neutral or surprised: unsure, with the larger of the two.
        let calm = read([0.8, 0.1, 0.05, 0.05, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(calm.kind, SeemsKind::Unsure);
        assert!((calm.confidence - 0.1).abs() < 1e-6);
        let surprised = read([0.0, 0.3, 0.5, 0.2, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(surprised.kind, SeemsKind::Unsure);
        // Just under the line is unsure.
        let almost = read([0.41, 0.59, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(almost.kind, SeemsKind::Unsure);
    }

    #[test]
    fn a_model_that_is_not_the_pinned_one_is_refused() {
        assert!(Reader::load(Path::new("/nonexistent/emotion.onnx")).is_err());
        let path = std::env::temp_dir().join(format!("seems-{}.onnx", std::process::id()));
        std::fs::write(&path, b"not a model").unwrap();
        assert!(Reader::load(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    /// With the pinned model at `PAI_SEEMS_MODEL`: it loads, reads a face
    /// in eight shares, and an even grey face is not named.
    #[test]
    fn the_pinned_model_reads_a_face_when_present() {
        let Some(path) = pai_env::var_os("PAI_SEEMS_MODEL") else {
            return;
        };
        let reader = Reader::load(Path::new(&path)).unwrap();
        let began = std::time::Instant::now();
        let shares = reader.shares(&even(128.0)).unwrap();
        eprintln!("seems: {shares:?} in {} ms", began.elapsed().as_millis());
        assert!((shares.iter().sum::<f32>() - 1.0).abs() < 1e-4);
    }
}
