//! Who a face is, for the people who asked the lamp to remember them.
//!
//! The face the detector found is cut out of the picture upright, from its
//! five marks, at the size OpenCV's SFace recogniser takes ([`align`]). The
//! recogniser turns it into 128 numbers, a print ([`Recogniser`]). Two
//! prints of one person point the same way: their cosine is at least
//! [`SAME_PERSON`]. [`People`] keeps the prints of those who said "remember
//! my face" in one private file on the lamp, and nobody else's: until
//! someone asks, nobody is recognised. No print leaves the lamp. No
//! picture is kept, except with `LAMP_FACE_ANGLES=on`: then a setup's four
//! angles keep the 112 by 112 faces their prints were read from, on this
//! lamp only, beside the file ([`crate::angles`], [`Person::angles`]).
use crate::picture::{Frame, HEIGHT, Picture, WIDTH};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tract_onnx::prelude::*;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// The exact model file, from OpenCV's model zoo (Apache-2.0). Fetched
/// separately and never committed here.
pub const MODEL_FILE: &str = "face_recognition_sface_2021dec.onnx";
pub const MODEL_BYTES: u64 = 38_696_353;
pub const MODEL_SHA256: &str = "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79";
/// The recogniser's input, square.
pub const SIDE: usize = 112;
/// How many numbers a print is.
pub const PRINT: usize = 128;
/// At or over this cosine, two prints are one person: OpenCV's own
/// threshold for this model.
pub const SAME_PERSON: f32 = 0.363;
/// At or over this cosine, a face is near enough to a known person that a
/// name within one letter of theirs is taken for a mishearing and asked
/// about (#2176 row 4). On lamp-4ace on 20 Oct a person known since 16 Oct
/// was saved again under a name one letter off theirs: the new prints came
/// to at most 0.359 against their own, 0.004 under [`SAME_PERSON`].
pub const NEAR_PERSON: f32 = 0.30;
/// People kept, and prints kept of each.
pub const MOST_PEOPLE: usize = 20;
pub const MOST_PRINTS: usize = 5;
/// The longest name kept, in characters.
const MOST_NAME_CHARS: usize = 40;
/// The kept file is never read past this.
const MOST_FILE_BYTES: u64 = 256 * 1024;
/// Beside the people file: where records it could not read are kept, never
/// dropped (#1505). The folder is 0700, each file 0600, and the product
/// reset empties it, since these are face prints.
pub const SET_ASIDE: &str = "set-aside";

/// Beside `--known-file`, while speaking is judged: the passing id
/// (`humans/faces/tracked`'s `f3`) of the known person's face, one line, and
/// no file whenever there is no name. Only an id that lasts while the face
/// stays in view: no picture, print or name.
pub fn known_face_of(known: &Path) -> PathBuf {
    let mut beside = known.as_os_str().to_owned();
    beside.push("-face");
    PathBuf::from(beside)
}

/// Strict optional-name recognition record for the isolated required-face v2
/// runtime. It is separate from the legacy name-first file; an anonymous stable
/// ID must never be substituted for a human name in that legacy format.
pub fn required_known_of(known: &Path) -> PathBuf {
    let mut beside = known.as_os_str().to_owned();
    beside.push("-required-face-v2");
    PathBuf::from(beside)
}

pub fn keep_required_known(
    path: &Path,
    known: Option<&lamp_msgs::required_face::KnownObservation>,
) {
    let beside = required_known_of(path);
    match known {
        Some(known) => {
            let frame = serde_json::json!({"required_face_known_v2":known});
            replace_line(&beside, &frame.to_string());
            keep_known(
                path,
                known.display_name.as_ref().map(|n| n.as_str()),
                Some(known.person.as_str()),
                None,
            );
        }
        None => {
            let _ = std::fs::remove_file(beside);
            keep_known(path, None, None, None);
        }
    }
}

/// Beside the known file (`--known-file`): `-unsure`, the known file's
/// words moved there (and its face to `-unsure-face`, [`known_face_of`] of
/// it) while the one known is held with no print read as theirs since a gap
/// (`LAMP_FACE_KNOWN_UNSURE=on`, [`Unprinted::Unsure`], #5738). The known
/// file is gone meanwhile, so every reader of it (the voices, memory, the
/// cloud, the skills) sees nobody known; only the second voice reads the
/// held name here, and waits for a print before it ties a line to them.
pub fn known_unsure_of(known: &Path) -> PathBuf {
    let mut beside = known.as_os_str().to_owned();
    beside.push("-unsure");
    PathBuf::from(beside)
}

/// An unsure check ([`Unprinted::Unsure`]): the known file and its face
/// move to [`known_unsure_of`], the name first, so no reader of the known
/// file sees the name held; already unsure, both renewed as
/// [`renew_known`] renews the known file and its face. No known file,
/// nothing to hold.
pub fn hold_unsure(known: &Path) {
    let unsure = known_unsure_of(known);
    if !unsure.exists() {
        if std::fs::rename(known, &unsure).is_err() {
            return;
        }
        let _ = std::fs::rename(known_face_of(known), known_face_of(&unsure));
    }
    renew_known(&unsure);
}

/// The held face's passing id while unsure ([`hold_unsure`]), for a print
/// that keeps them on it.
pub fn unsure_face(known: &Path) -> Option<String> {
    std::fs::read_to_string(known_face_of(&known_unsure_of(known)))
        .ok()
        .map(|face| face.trim().to_owned())
        .filter(|face| !face.is_empty())
}

/// A print decided: the hold is sure again, or the name is gone. Always
/// after the known file is written or removed, so the second voice, seeing
/// the mark go, reads the decision, never the file before it.
pub fn clear_unsure(known: &Path) {
    let unsure = known_unsure_of(known);
    let _ = std::fs::remove_file(known_face_of(&unsure));
    let _ = std::fs::remove_file(unsure);
}

/// The name of the one known at the lamp (`--known-file`), replaced whole,
/// or no file; and while speaking is judged, their face's passing id in
/// [`known_face_of`], which goes with the name. With
/// `LAMP_MEMORY_STABLE_ID=on` ([`People::id_of`] gives `id`), their memory
/// id on the line after the name ([`lamp_msgs::known::known_text`]);
/// without it, the name alone, as before.
pub fn keep_known(path: &Path, name: Option<&str>, id: Option<&str>, face: Option<&str>) {
    let beside = known_face_of(path);
    let Some(name) = name else {
        let _ = std::fs::remove_file(&beside);
        let _ = std::fs::remove_file(path);
        // A let-go: whatever was unsure is decided, after the remove.
        clear_unsure(path);
        clear_held(path);
        return;
    };
    // The name first, then the face (the reviewer on #2008). The voice reads
    // face, name, face; between the two writes it can only see the new name
    // beside the old face, which matches nobody and narrows a line to the
    // room. The other order could pair the old name with the new face and
    // keep a newcomer's line as the one before's.
    replace_line(path, &lamp_msgs::known::known_text(name, id));
    match face {
        Some(face) => replace_line(&beside, face),
        None => {
            let _ = std::fs::remove_file(&beside);
        }
    }
    // A match or a print's keep: whatever was unsure is decided, after the
    // write (the Reviewer-lead's P2 on #5743).
    clear_unsure(path);
    // A match: no longer held, after the write. A held write marks again
    // first ([`keep_known_held`]).
    clear_held(path);
}

/// [`keep_known`] for a name kept by a hold (`LAMP_FACE_STICKY`): the held
/// mark first ([`mark_held`]), then the write, the mark left in place.
pub fn keep_known_held(path: &Path, name: &str, id: Option<&str>, face: Option<&str>) {
    mark_held(path);
    let beside = known_face_of(path);
    replace_line(path, &lamp_msgs::known::known_text(name, id));
    match face {
        Some(face) => replace_line(&beside, face),
        None => {
            let _ = std::fs::remove_file(&beside);
        }
    }
    clear_unsure(path);
}

/// A check's named person written to the known file: a real match over
/// [`SAME_PERSON`] with [`keep_known`] (the held mark cleared), a T7
/// rematch at [`REMATCH_LIKENESS`] (`rematched`) with [`keep_known_held`],
/// the held mark, as a held check: read and kept as theirs, but never a
/// forget, correction or rule, never the owner present or alone, and no
/// `adopt` anchor (Friday's P1 on #7933, 20 Nov 03:16). Nobody: let go.
pub fn keep_found(
    path: &Path,
    name: Option<&str>,
    id: Option<&str>,
    face: Option<&str>,
    rematched: bool,
) {
    match name {
        Some(name) if rematched => keep_known_held(path, name, id, face),
        _ => keep_known(path, name, id, face),
    }
}

/// A held check (a miss within [`KNOWN_HOLD`]): the known file's words and
/// its face beside it ([`known_face_of`]) stay as they are, and only their
/// modified times are set to now, so the voice, which takes both as fresh
/// for [`lamp_msgs::known::FRESH`] after they were written, keeps naming the
/// one held, and their face, until the hold lets them go (#7146).
pub fn renew_known(path: &Path) {
    for path in [path.to_owned(), known_face_of(path)] {
        if let Ok(file) = std::fs::File::options().write(true).open(path) {
            let _ = file.set_modified(std::time::SystemTime::now());
        }
    }
}

/// The file of names Who was here may say (`lamp-skills --tellable-file`,
/// #1997): `tellable` beside the known file.
pub fn tellable_of(known: &Path) -> PathBuf {
    known.with_file_name("tellable")
}

/// The names of those who said yes to being named, one a line, replaced
/// whole (mode 0600); no file when there are none.
pub fn keep_tellable(path: &Path, names: &[String]) {
    if names.is_empty() {
        let _ = std::fs::remove_file(path);
        return;
    }
    let text = names.join("\n");
    // The same names are not written again: the file's modified time is
    // what the voice takes as a change of who said yes (#4493).
    if std::fs::read_to_string(path).is_ok_and(|kept| kept == format!("{text}\n")) {
        return;
    }
    replace_line(path, &text);
}

fn replace_line(path: &Path, line: &str) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".new");
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)
        .and_then(|mut file| writeln!(file, "{line}"));
    if written.is_ok() {
        let _ = std::fs::rename(&temporary, path);
    }
}
/// How quickly a remembered person's familiarity fades (#1670): it halves
/// in fourteen days without them.
pub const FAMILIAR_HALF_LIFE_S: u64 = 14 * 86_400;
/// A person is counted once in this long at most: about once a day, with
/// no day or time of anyone's kept (the eyes know no local day).
pub const COUNTED_EVERY_S: u64 = 16 * 3_600;
/// The familiarity at which a remembered person is `regular` (about once a
/// week, kept up) and `close` (about three days a week): authored, to be
/// tuned from real scores after a week on the office lamps (#1670).
pub const REGULAR_FROM: f32 = 2.0;
pub const CLOSE_FROM: f32 = 8.0;
/// The day's counts are written at this hour of the lamp's local day, when
/// nobody is likely near (the first builder on #1763, 13:38).
pub const SCORED_AT_HOUR: i64 = 3;

/// The last 03:00 at the lamp ([`SCORED_AT_HOUR`]) at or before `now_unix_s`,
/// for a lamp `offset_s` east of UTC, in Unix seconds.
pub fn scoring_hour(now_unix_s: u64, offset_s: i64) -> u64 {
    let local = now_unix_s as i64 + offset_s;
    let since = (local - SCORED_AT_HOUR * 3_600).rem_euclid(86_400);
    (local - since - offset_s).max(0) as u64
}

/// The forgets that wait in the set-aside folder until they can be finished
/// (#1586): each name, hashed, of someone who asked to be forgotten while a
/// set-aside file could not be searched for them, and when they asked. A
/// face of theirs kept before then that comes back, read back into the
/// people file or in a set-aside file that can be searched, is dropped at
/// once; one remembered after, at their own later word, is kept (Twelve's
/// P2 on #1767). Once nothing is left that cannot be searched, the file
/// goes. Never counted or searched as people's records, and emptied by the
/// reset with the folder.
pub const PENDING_FORGETS: &str = "forgets-pending";

/// One forget that waits: the name's hash ([`name_hash`]) and when it was
/// asked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Waiting {
    hash: String,
    at_unix_s: u64,
}

/// What a forget did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Forgot {
    /// The name was found and taken out of the file or a set-aside file.
    pub forgot: bool,
    /// Set-aside files that could not be searched for it: the forget waits
    /// for them ([`PENDING_FORGETS`]).
    pub unsearched: usize,
}

/// Where the five marks of a face sit in the recogniser's 112 by 112
/// picture: the eye on the left of the picture, the other eye, the nose and
/// the two corners of the mouth, in the detector's order.
const REFERENCE: [(f32, f32); 5] = [
    (38.2946, 51.6963),
    (73.5318, 51.5014),
    (56.0252, 71.7366),
    (41.5493, 92.3655),
    (70.7299, 92.2041),
];

/// The turn, scale and shift that best carries `from` onto `to`, as
/// `(a, b, x, y)`: a point `(u, v)` goes to `(a u - b v + x, b u + a v + y)`.
fn similarity(from: &[(f32, f32); 5], to: &[(f32, f32); 5]) -> Option<(f32, f32, f32, f32)> {
    let mean = |points: &[(f32, f32); 5]| {
        let (sx, sy) = points
            .iter()
            .fold((0.0, 0.0), |(x, y), p| (x + p.0, y + p.1));
        (sx / 5.0, sy / 5.0)
    };
    let (fx, fy) = mean(from);
    let (tx, ty) = mean(to);
    let (mut along, mut across, mut spread) = (0.0f32, 0.0f32, 0.0f32);
    for (f, t) in from.iter().zip(to) {
        let (u, v) = (f.0 - fx, f.1 - fy);
        let (p, q) = (t.0 - tx, t.1 - ty);
        along += u * p + v * q;
        across += u * q - v * p;
        spread += u * u + v * v;
    }
    if spread.is_nan() || spread <= 1e-6 {
        return None;
    }
    let (a, b) = (along / spread, across / spread);
    Some((a, b, tx - (a * fx - b * fy), ty - (b * fx + a * fy)))
}

/// The face with these marks, upright and 112 by 112: red, green and blue
/// planes, each value 0 to 255, as the recogniser takes them. Outside the
/// frame is black. `None` for marks that are all one point.
pub fn align(picture: &Picture, marks: &[(f32, f32); 5]) -> Option<Vec<f32>> {
    let plane = WIDTH * HEIGHT;
    // The picture's planes are blue, green, red; the recogniser's are red,
    // green, blue.
    align_with(marks, picture.filled, |colour, u, v| {
        picture.planes[(2 - colour) * plane + v * WIDTH + u]
    })
}

/// As [`align`], but cut from the frame at its own size (`LAMP_FACE_FULL_CROP`):
/// the marks, found in the shrunk picture, are carried back to the frame, and
/// only the 112 by 112 face is read from it, so a face 30 pixels tall in the
/// picture is cut from the 120 the camera saw, not stretched from 30.
pub fn align_full(frame: &Frame, marks: &[(f32, f32); 5]) -> Option<Vec<f32>> {
    if frame.width == 0 || frame.height == 0 || frame.rgb.len() != frame.width * frame.height * 3 {
        return None;
    }
    // A picture pixel's centre, in the frame's pixels.
    let back = |p: f32| (p + 0.5) / frame.scale - 0.5;
    let marks = marks.map(|(x, y)| (back(x), back(y)));
    align_with(&marks, (frame.width, frame.height), |colour, u, v| {
        f32::from(frame.rgb[(v * frame.width + u) * 3 + colour])
    })
}

/// The 112 by 112 face from a frame `filled` across and down, read pixel by
/// pixel through `at(colour, x, y)`, colour 0 red, 1 green, 2 blue.
fn align_with(
    marks: &[(f32, f32); 5],
    filled: (usize, usize),
    at: impl Fn(usize, usize, usize) -> f32,
) -> Option<Vec<f32>> {
    let (a, b, x, y) = similarity(marks, &REFERENCE)?;
    // Back from the recogniser's picture to the frame.
    let scale = a * a + b * b;
    let (ia, ib) = (a / scale, -b / scale);
    let (filled_x, filled_y) = (filled.0 as f32, filled.1 as f32);
    let mut out = vec![0.0f32; 3 * SIDE * SIDE];
    for row in 0..SIDE {
        for column in 0..SIDE {
            let (p, q) = (column as f32 - x, row as f32 - y);
            let u = ia * p - ib * q;
            let v = ib * p + ia * q;
            if u < 0.0 || v < 0.0 || u > filled_x - 1.0 || v > filled_y - 1.0 {
                continue;
            }
            let (u0, v0) = (u.floor() as usize, v.floor() as usize);
            let (u1, v1) = ((u0 + 1).min(filled.0 - 1), (v0 + 1).min(filled.1 - 1));
            let (du, dv) = (u - u0 as f32, v - v0 as f32);
            for colour in 0..3 {
                let value = at(colour, u0, v0) * (1.0 - du) * (1.0 - dv)
                    + at(colour, u1, v0) * du * (1.0 - dv)
                    + at(colour, u0, v1) * (1.0 - du) * dv
                    + at(colour, u1, v1) * du * dv;
                out[colour * SIDE * SIDE + row * SIDE + column] = value;
            }
        }
    }
    Some(out)
}

/// How alike two prints are: their cosine, -1 to 1.
pub fn likeness(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Every likeness a recognition check reads from its print to decide a
/// name: to each person kept ([`People::likeness_to`]) and, after a gap,
/// to the held face's last print ([`Held::gap_likeness`]). With
/// `LAMP_EYES_NPU`'s `,print` on, the CPU prints the check when any of them
/// is near a bar (`npu::print::PRINT_BORDER`). A face from a photo is read
/// against the print too (`photo::Unconfirmeds::here`), but the NPU is never
/// asked while one waits (`npu::print::may_ask`).
pub fn decision_likenesses(people: &People, held: &Held, print: &[f32]) -> Vec<f32> {
    people
        .names()
        .iter()
        .filter_map(|name| people.likeness_to(name, print))
        .chain(held.gap_likeness(print))
        .collect()
}

fn unit(values: Vec<f32>) -> Option<Vec<f32>> {
    let length = values.iter().map(|v| v * v).sum::<f32>().sqrt();
    (values.len() == PRINT && length.is_finite() && length > 1e-6)
        .then(|| values.into_iter().map(|v| v / length).collect())
}

pub struct Recogniser {
    plan: Arc<TypedRunnableModel>,
}

impl Recogniser {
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
            .with_input_fact(0, f32::fact([1, 3, SIDE, SIDE]).into())?
            .into_optimized()?
            .into_runnable()?;
        Ok(Self { plan })
    }

    /// The print of an aligned face, of length one.
    pub fn print(&self, aligned: &[f32]) -> Result<Vec<f32>> {
        let input = Tensor::from_shape(&[1, 3, SIDE, SIDE], aligned)?;
        let outputs = self.plan.run(tvec!(input.into()))?;
        let values = outputs
            .first()
            .ok_or("the recogniser gave nothing")?
            .to_plain_array_view::<f32>()?
            .iter()
            .copied()
            .collect::<Vec<f32>>();
        unit(values).ok_or_else(|| "the recogniser gave no print".into())
    }
}

/// Read one release forward (#1505): a field a later build added is not
/// this build's to refuse; the next save writes this build's fields only.
///
/// **The rule for the next field** (the reviewer on #1558, as #1512's for
/// tasks): an optional field that only adds to what is known may come
/// without a bump. A field that narrows what the lamp may do with a face
/// (an expiry, "don't greet me by name"), or any new required field, bumps
/// [`Kept`]'s `version` in the same change: this build would otherwise read
/// past it and recognise more widely, and its next save would drop it for
/// good. An older build then sets the whole file aside instead.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    pub prints: Vec<Vec<f32>>,
    pub added_unix_s: u64,
    /// How familiar they are (#1670, `--visits`): one number that rises by
    /// one each day they are seen and halves every fourteen without them,
    /// as of the file's `scored_at_unix_s`. No dates or days are kept, and
    /// it goes with their prints when they are forgotten. An optional field
    /// that only adds, so the file keeps its version (the rule above).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub familiar: Option<f32>,
    /// Their yes to being named to others in Who was here (#1997, the
    /// lead's yes 20 Oct): `Some(true)` only, absent for no. An optional
    /// field under the rule above: an older build reads past it and its next
    /// save drops it, which only ever narrows what is told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tell_visits: Option<bool>,
    /// Their memory id (#2176, `LAMP_MEMORY_STABLE_ID=on`): given when they
    /// are first remembered, and to someone remembered before it was on as
    /// `person_id` of their name, so nobody's memory moves; kept through
    /// every later remembering and a rename, never another's. An optional
    /// field under the rule above: an older build reads past it, and its
    /// next save drops it, which leaves a renamed person's memory under
    /// their old name's id until it is on again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The names this face was kept under before a rename (#5485), any
    /// case once, never its own name: kept so recall can still find what
    /// was told under an old one. An optional field that only adds, under
    /// the rule above: an older build reads past it, and its next save
    /// drops it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Their face by angle (`LAMP_FACE_ANGLES`): how many frames each of
    /// `front`, `left`, `right` and `down` kept, a summary only. The prints
    /// and the pictures they were read from are beside the pictures, in
    /// [`crate::angles::faces_folder`]`/<id>/` (`prints.json` and
    /// `<angle>-<n>.png`, mode 0600), so this file keeps its size. An
    /// optional field that only adds, under the rule above: an older build
    /// reads past it, its next save drops it, and this build's next open
    /// removes the folder no person names.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub angles: std::collections::BTreeMap<String, u8>,
    /// Every angle's prints, read from their `prints.json` at open and kept
    /// as they are written: never in this file. Recognition reads them
    /// beside `prints` ([`Person::all_prints`]).
    #[serde(skip)]
    pub angle_prints: Vec<Vec<f32>>,
}

/// One angle of a person's face (`LAMP_FACE_ANGLES`), as `prints.json`
/// keeps it beside the pictures: its prints, and the file names of the 112
/// by 112 faces they came from (`<angle>-<n>.png`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AngleKept {
    pub prints: Vec<Vec<f32>>,
    pub images: Vec<String>,
}

/// The most prints or pictures one angle keeps, read forward: this build
/// writes at most `face_angles::MOST_FRAMES`.
pub const MOST_ANGLE_PRINTS: usize = 10;

impl Person {
    /// Every print recognition compares against: `prints`, then each
    /// angle's.
    pub fn all_prints(&self) -> impl Iterator<Item = &Vec<f32>> {
        self.prints.iter().chain(self.angle_prints.iter())
    }

    /// The folder their pictures are kept in, under the faces folder: their
    /// memory id, else the id of their name, as the memory's.
    pub fn faces_key(&self) -> String {
        self.id
            .clone()
            .filter(|id| lamp_msgs::known::is_person_id(id))
            .unwrap_or_else(|| lamp_msgs::known::person_id(&self.name))
    }

    /// The files their folder holds: each angle's pictures by the summary,
    /// and `prints.json`.
    fn pictures(&self) -> Vec<String> {
        self.angles
            .iter()
            .flat_map(|(angle, count)| (1..=*count).map(move |n| format!("{angle}-{n}.png")))
            .chain(std::iter::once(crate::angles::PRINTS_FILE.to_owned()))
            .collect()
    }
}

/// What the people file names of pictures: each person with an angle, by
/// their folder, with the files in it.
fn pictures_named(people: &[Person]) -> Vec<(String, Vec<String>)> {
    let mut named: Vec<(String, Vec<String>)> = Vec::new();
    for person in people.iter().filter(|person| !person.angles.is_empty()) {
        let key = person.faces_key();
        let files = person.pictures();
        match named.iter_mut().find(|(seen, _)| *seen == key) {
            Some((_, names)) => names.extend(files),
            None => named.push((key, files)),
        }
    }
    named
}

/// Each person's angle prints read from their `prints.json`
/// ([`crate::angles::read_prints`]), for those with angles: one that can't
/// be read leaves them with their front prints alone, said in one line
/// with no name.
fn read_angle_prints(path: &Path, people: &mut [Person]) {
    for person in people.iter_mut().filter(|person| !person.angles.is_empty()) {
        match crate::angles::read_prints(path, &person.faces_key()) {
            Some(angles) => {
                person.angle_prints = angles
                    .into_values()
                    .flat_map(|angle| angle.prints)
                    .collect();
            }
            None => {
                eprintln!(
                    "lamp-eyes: a face's angle prints could not be read; known by its front prints alone"
                );
                person.angle_prints.clear();
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Kept {
    version: u32,
    /// When every person's familiarity was last brought to now: the eyes'
    /// own time of scoring, not anyone's visit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scored_at_unix_s: Option<u64>,
    people: Vec<Person>,
}

/// How familiar a remembered person at the lamp is (#1670).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Familiar {
    New,
    Regular,
    Close,
}

impl Familiar {
    fn of(score: f32) -> Self {
        if score >= CLOSE_FROM {
            Self::Close
        } else if score >= REGULAR_FROM {
            Self::Regular
        } else {
            Self::New
        }
    }
}

/// `score` as of `from_unix_s`, faded to `now_unix_s`.
fn faded(score: f32, from_unix_s: u64, now_unix_s: u64) -> f32 {
    let days = now_unix_s.saturating_sub(from_unix_s) as f64 / FAMILIAR_HALF_LIFE_S as f64;
    (f64::from(score) * 0.5f64.powf(days)) as f32
}

/// A name a person gives: letters, with spaces, hyphens and apostrophes
/// between them, at most forty characters. Its form is kept as said.
pub fn plain_name(name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = name.chars().count();
    let fine = (1..=MOST_NAME_CHARS).contains(&count)
        && name.chars().next().is_some_and(char::is_alphabetic)
        && name
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’'));
    fine.then_some(name)
}

/// Whether two names are the same person's name, as the people file
/// compares them, for the eyes' own loop (`LAMP_FACE_STICKY`'s takeover).
pub fn is_same_name(a: &str, b: &str) -> bool {
    same_name(a, b)
}

pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Lower-case letters with their accents, by the letter without: the Latin
/// ones and Vietnamese's, as the voice folds a heard name
/// (`known_faces::ACCENTED`).
const ACCENTED: &[(&str, char)] = &[
    ("àáâãäåāăąảạằắẳẵặầấẩẫậ", 'a'),
    ("çćč", 'c'),
    ("ďđ", 'd'),
    ("èéêëēėęěẻẽẹềếểễệ", 'e'),
    ("ìíîïīįỉĩị", 'i'),
    ("ľłĺ", 'l'),
    ("ñńň", 'n'),
    ("òóôõöøōőơỏọồốổỗộờớởỡợ", 'o'),
    ("ŕř", 'r'),
    ("śšşș", 's'),
    ("ťţț", 't'),
    ("ùúûüūůűưủũụừứửữự", 'u'),
    ("ýÿỳỷỹỵ", 'y'),
    ("źżž", 'z'),
];

/// A name lower-cased, with its accents and tone marks taken off, combining
/// ones too: how two spellings of one name compare.
fn folded(name: &str) -> Vec<char> {
    name.trim()
        .to_lowercase()
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| {
            ACCENTED
                .iter()
                .find(|(letters, _)| letters.contains(c))
                .map_or(c, |(_, plain)| *plain)
        })
        .collect()
}

/// Two names of three letters or more that aren't the same name but fold to
/// one, or are one letter apart (one put in, left out or changed) once
/// folded: how a name misheard once is spelt, or one written two ways.
/// Shorter names are never near, so "Al" is not asked about "Ali".
pub(crate) fn near_name(a: &str, b: &str) -> bool {
    if same_name(a, b) {
        return false;
    }
    let (a, b) = (folded(a), folded(b));
    if a.len().min(b.len()) < 3 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    if a == b {
        return true;
    }
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    let start = short
        .iter()
        .zip(long.iter())
        .take_while(|(x, y)| x == y)
        .count();
    if short.len() == long.len() {
        short[start + 1..] == long[start + 1..]
    } else {
        short[start..] == long[start + 1..]
    }
}

/// An unchanged person reserved for an explicitly approved face repair.
/// Private, non-cloneable and deliberately not Debug or serializable: the
/// snapshot contains biometric prints. It is valid only in its live store,
/// before another committed save, and is consumed by one replacement attempt.
/// This is a store precondition, not proof of account or spoken consent.
pub struct RepairTarget {
    owner: Arc<AtomicU64>,
    revision: u64,
    person: Person,
}

/// Fixed outcomes contain no name, identifier, print, or filesystem path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepairError {
    TargetChanged,
    InvalidPrints,
    KnownElsewhere,
    /// No rename completed: the old file and in-memory records remain.
    NotWritten,
    /// Rename completed and RAM follows that visible file, but directory
    /// durability is unconfirmed. Consume the approval, reload and report
    /// uncertainty; never retry it as if the old face were still installed.
    Indeterminate,
}

/// Before each actual I/O operation. The private hook lets tests fail these
/// boundaries without replacing the filesystem or changing ordinary saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RepairStep {
    Write,
    SyncFile,
    Rename,
    SyncDirectory,
}

/// The people the lamp was asked to remember, in one file of mode 0600.
pub struct People {
    path: PathBuf,
    people: Vec<Person>,
    /// When their familiarity was last brought to now ([`Kept`]).
    scored_at: Option<u64>,
    /// Who was counted, and when, since these eyes started: kept in memory
    /// only, so nothing on disk says when anyone was at the lamp. A restart
    /// may count someone twice in a day.
    counted: Vec<(String, u64)>,
    /// Who was counted since the file was last scored: added to it at the
    /// next 03:00 at the lamp ([`Self::score`]), never at a visit, so neither
    /// the file nor its time says when anyone came (the reviewer on #1763).
    /// A restart before then loses them.
    unscored: Vec<String>,
    /// With `LAMP_MEMORY_STABLE_ID=on`: each person keeps one memory id
    /// ([`Person::id`]), told beside their name in the known file.
    stable_ids: bool,
    /// Process-local store identity and save revision. Any visible write
    /// invalidates staged repairs, including a delete followed by recreation.
    /// Exhaustion disables new repairs instead of wrapping to an old revision.
    repair_revision: Arc<AtomicU64>,
}

impl People {
    /// No read, repair, cleanup or write of v1 while its source is owned by the
    /// v2 writer. Main fences every legacy mutation and uses the v2 snapshot.
    /// This object is a structural placeholder, never a recognition gallery.
    pub fn inert_for_required_face(path: PathBuf) -> Self {
        Self {
            path,
            people: Vec::new(),
            scored_at: None,
            counted: Vec::new(),
            unscored: Vec::new(),
            stable_ids: lamp_msgs::known::stable_ids(),
            repair_revision: Arc::new(AtomicU64::new(0)),
        }
    }
    /// What the file holds; none at all if there is no file yet. Read one
    /// release forward (#1505): what this build cannot read is set aside in
    /// [`SET_ASIDE`] beside it, never dropped, and the eyes start with the
    /// rest. A file it cannot read at all (too large, not JSON, a `version`
    /// above 1, no list of people) is moved there whole, and the eyes start
    /// knowing nobody. A person it cannot read (a field of the wrong type, a
    /// name or prints this build does not keep, a second of one name, a
    /// twenty-first) is written there, and the rest saved back without them,
    /// so a restart does not set them aside again. Each is said in one line,
    /// with a count and never a name. Before reading, unlink only the exact
    /// `.new` and `.repair.new` siblings left by interrupted writes; neither
    /// is a committed record. Opening requires the same exclusive writer
    /// ownership as saving. A failure to clean a temporary or set aside a
    /// record is an error, so the eyes do not start in that state.
    pub fn open(path: PathBuf) -> Result<Self> {
        discard_unfinished(&path)?;
        let mut bytes = Vec::new();
        match File::open(&path) {
            Ok(file) => {
                file.take(MOST_FILE_BYTES + 1).read_to_end(&mut bytes)?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self {
                    path,
                    people: Vec::new(),
                    scored_at: None,
                    counted: Vec::new(),
                    unscored: Vec::new(),
                    stable_ids: lamp_msgs::known::stable_ids(),
                    repair_revision: Arc::new(AtomicU64::new(0)),
                });
            }
            Err(error) => return Err(error.into()),
        }
        let whole = |why: &str| -> Result<Self> {
            let kept = set_aside_whole(&path, why, &bytes)?;
            eprintln!(
                "lamp-eyes: {} could not be read ({why}); moved whole to {}, and the eyes start knowing nobody",
                path.display(),
                kept.display()
            );
            Ok(Self {
                path: path.clone(),
                people: Vec::new(),
                scored_at: None,
                counted: Vec::new(),
                unscored: Vec::new(),
                stable_ids: lamp_msgs::known::stable_ids(),
                repair_revision: Arc::new(AtomicU64::new(0)),
            })
        };
        if bytes.len() as u64 > MOST_FILE_BYTES {
            return whole("too large");
        }
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            return whole("not JSON");
        };
        let list = match (
            value.get("version").and_then(serde_json::Value::as_u64),
            value.get("people").and_then(serde_json::Value::as_array),
        ) {
            (Some(1), Some(list)) => list,
            (Some(version), _) if version > 1 => {
                return whole(&format!("version {version}, from a newer build"));
            }
            _ => return whole("not a list of people"),
        };
        let mut people: Vec<Person> = Vec::new();
        let mut aside = Vec::new();
        for entry in list {
            match serde_json::from_value::<Person>(entry.clone()) {
                Ok(person)
                    if valid(std::slice::from_ref(&person))
                        && people.len() < MOST_PEOPLE
                        && !people
                            .iter()
                            .any(|other| same_name(&other.name, &person.name)) =>
                {
                    people.push(person);
                }
                _ => aside.push(entry.clone()),
            }
        }
        let scored_at = value
            .get("scored_at_unix_s")
            .and_then(serde_json::Value::as_u64);
        let mut opened = Self {
            path,
            people,
            scored_at,
            counted: Vec::new(),
            unscored: Vec::new(),
            stable_ids: false,
            repair_revision: Arc::new(AtomicU64::new(0)),
        };
        if !aside.is_empty() {
            let kept = write_set_aside(
                &opened.path,
                "person",
                &serde_json::to_vec(&serde_json::json!({"version": 1, "people": aside}))?,
            )?;
            opened.save(&opened.people)?;
            eprintln!(
                "lamp-eyes: {} people's records in {} could not be read; set aside in {}, and {} people are known",
                aside.len(),
                opened.path.display(),
                kept.display(),
                opened.people.len()
            );
        }
        read_angle_prints(&opened.path, &mut opened.people);
        // A forget that waited may be finished now (#1586): never a reason
        // not to start.
        if let Err(error) = opened.finish_pending() {
            eprintln!("lamp-eyes: the forgets that wait could not be finished now: {error}");
        }
        // Pictures no person names (a save cut before it named them, or an
        // older build's save that dropped `angles`) go at the start.
        match crate::angles::sweep(&opened.path, &pictures_named(&opened.people)) {
            Ok(0) => {}
            Ok(gone) => eprintln!("lamp-eyes: {gone} face pictures no person names were removed"),
            Err(error) => {
                eprintln!("lamp-eyes: face pictures no person names could not be removed: {error}")
            }
        }
        Ok(opened.with_stable_ids(lamp_msgs::known::stable_ids()))
    }

    /// The same people, each keeping one memory id or not
    /// (`LAMP_MEMORY_STABLE_ID`, read by [`Self::open`]). On, everyone
    /// without one is given `person_id` of their name now, in memory, so
    /// their memory stays where it is; it reaches the file with its next
    /// write. Ids already held go first, in file order, so a record from an
    /// older build with no id never takes the id a later record holds; of
    /// two with one id, the later is given another. Then each without one
    /// is given `person_id` of their name, or it with the lowest free `-N`.
    #[must_use]
    pub fn with_stable_ids(mut self, on: bool) -> Self {
        self.stable_ids = on;
        if on {
            let mut taken: Vec<String> = Vec::new();
            for person in &mut self.people {
                match person.id.take() {
                    Some(id) if !taken.contains(&id) => {
                        taken.push(id.clone());
                        person.id = Some(id);
                    }
                    _ => {}
                }
            }
            for person in &mut self.people {
                if person.id.is_none() {
                    let id = fresh_id(&person.name, &taken);
                    taken.push(id.clone());
                    person.id = Some(id);
                }
            }
        }
        self
    }

    /// The memory id told beside this person's name in the known file:
    /// only with `LAMP_MEMORY_STABLE_ID=on`, else `None`, as before.
    pub fn id_of(&self, name: &str) -> Option<String> {
        if !self.stable_ids {
            return None;
        }
        self.people
            .iter()
            .find(|person| same_name(&person.name, name))
            .and_then(|person| person.id.clone())
    }

    /// Whether memory's by-name id for `name` (`person_id` of it, the voice's
    /// key without the stable id) is nobody else's: false only with
    /// `LAMP_MEMORY_STABLE_ID=on` when a record not called `name` holds it,
    /// a person renamed from `name` who kept its memory (the reviewer-lead's
    /// P2 on #2330). Asked after a forget, so the app's remove never forgets
    /// a renamed person's memory with the name they no longer have.
    pub fn name_id_free(&self, name: &str) -> bool {
        if !self.stable_ids {
            return true;
        }
        let by_name = lamp_msgs::known::person_id(name);
        !self.people.iter().any(|person| {
            !same_name(&person.name, name) && person.id.as_deref() == Some(by_name.as_str())
        })
    }

    pub fn names(&self) -> Vec<String> {
        self.people
            .iter()
            .map(|person| person.name.clone())
            .collect()
    }

    /// Snapshot an existing canonical record without freeing its name or
    /// changing its ID. Missing legacy IDs stay missing; no ID is allocated.
    /// The controller must separately bind account approval, the fresh lamp
    /// capture and spoken consent, and enforce cancellation and expiry.
    pub fn repair_target(&self, name: &str) -> Option<RepairTarget> {
        let name = plain_name(name)?;
        let person = self
            .people
            .iter()
            .find(|person| same_name(&person.name, &name))?;
        let revision = self.repair_revision.load(Ordering::Relaxed);
        (revision != u64::MAX).then(|| RepairTarget {
            owner: self.repair_revision.clone(),
            revision,
            person: person.clone(),
        })
    }

    /// Conditionally replace only this person's prints. Their canonical name,
    /// stable memory ID, familiarity and added time stay; named-visit consent
    /// is cleared because new face prints cannot inherit the previous yes.
    /// No record is deleted or re-added, and no memory or rule store is called.
    ///
    /// This blocking store operation belongs off the capture path. The caller
    /// must exclusively own this People writer; this is not a cross-process
    /// transaction or an authorization API. Success follows file sync, atomic
    /// rename and parent-directory sync. A post-rename failure is explicitly
    /// indeterminate, with RAM already matching the newly visible file.
    pub fn replace_prints(
        &mut self,
        target: RepairTarget,
        prints: Vec<Vec<f32>>,
    ) -> std::result::Result<(), RepairError> {
        self.replace_prints_at(target, prints, |_| Ok(()))
    }

    pub(crate) fn replace_prints_at(
        &mut self,
        target: RepairTarget,
        prints: Vec<Vec<f32>>,
        mut before: impl FnMut(RepairStep) -> io::Result<()>,
    ) -> std::result::Result<(), RepairError> {
        if !Arc::ptr_eq(&target.owner, &self.repair_revision)
            || target.revision != self.repair_revision.load(Ordering::Relaxed)
        {
            return Err(RepairError::TargetChanged);
        }
        let Some(index) = self
            .people
            .iter()
            .position(|person| *person == target.person)
        else {
            return Err(RepairError::TargetChanged);
        };
        // Recognition uses dot products of unit prints. Refuse malformed or
        // scaled vectors rather than allowing scale to hide another match.
        if !(1..=MOST_PRINTS).contains(&prints.len())
            || prints.iter().any(|print| {
                if print.len() != PRINT {
                    return true;
                }
                let squared = print.iter().map(|value| value * value).sum::<f32>();
                !print.iter().all(|value| value.is_finite())
                    || !squared.is_finite()
                    || (squared - 1.0).abs() > 0.001
            })
        {
            return Err(RepairError::InvalidPrints);
        }
        // Check every other record, not only who()'s best match: a print
        // matching the target more strongly may still match somebody else.
        if self.people.iter().enumerate().any(|(other, person)| {
            other != index
                && person.all_prints().any(|kept| {
                    prints
                        .iter()
                        .any(|print| likeness(kept, print) >= SAME_PERSON)
                })
        }) {
            return Err(RepairError::KnownElsewhere);
        }
        let mut next = self.people.clone();
        next[index].prints = prints;
        next[index].tell_visits = None;
        // New prints are a new face's: the angles of the one before go,
        // their pictures with them (swept below).
        next[index].angles.clear();
        next[index].angle_prints.clear();
        let text = serde_json::to_vec(&Kept {
            version: 1,
            scored_at_unix_s: self.scored_at,
            people: next.clone(),
        })
        .map_err(|_| RepairError::NotWritten)?;
        if text.len() as u64 > MOST_FILE_BYTES {
            return Err(RepairError::NotWritten);
        }
        let parent = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let directory = File::open(parent).map_err(|_| RepairError::NotWritten)?;
        let (temporary, mut file) = repair_file(&self.path).map_err(|_| RepairError::NotWritten)?;
        let written = (|| -> io::Result<()> {
            before(RepairStep::Write)?;
            file.write_all(&text)?;
            before(RepairStep::SyncFile)?;
            file.sync_all()?;
            before(RepairStep::Rename)?;
            if file.metadata()?.mode() & 0o7777 != 0o600 {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "repair temporary is not private",
                ));
            }
            std::fs::rename(&temporary, &self.path)
        })();
        drop(file);
        if written.is_err() {
            let _ = std::fs::remove_file(&temporary);
            return Err(RepairError::NotWritten);
        }
        // No fallible step or callback between the visible rename and RAM.
        self.people = next;
        self.advance_repair_revision();
        if let Err(error) = crate::angles::sweep(&self.path, &pictures_named(&self.people)) {
            eprintln!("lamp-eyes: the pictures of a face repaired could not be removed: {error}");
        }
        before(RepairStep::SyncDirectory)
            .and_then(|()| directory.sync_all())
            .map_err(|_| RepairError::Indeterminate)
    }

    fn advance_repair_revision(&self) {
        let _ =
            self.repair_revision
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |revision| {
                    Some(revision.saturating_add(1))
                });
    }

    /// The names of those who said yes to being named to others in Who was
    /// here (#1997).
    pub fn tellable(&self) -> Vec<String> {
        self.people
            .iter()
            .filter(|person| person.tell_visits == Some(true))
            .map(|person| person.name.clone())
            .collect()
    }

    /// Their yes (`true`) or no to being named to others, saved; whether
    /// they are someone the lamp remembers.
    pub fn tell_visits(&mut self, name: &str, yes: bool) -> Result<bool> {
        let mut next = self.people.clone();
        let Some(person) = next.iter_mut().find(|person| same_name(&person.name, name)) else {
            return Ok(false);
        };
        person.tell_visits = yes.then_some(true);
        self.save(&next)?;
        self.people = next;
        Ok(true)
    }

    /// How alike this print is to the nearest of anyone's kept prints,
    /// whether or not it reaches [`SAME_PERSON`], and when that person's
    /// prints were added (their `added_unix_s`: the file keeps one time per
    /// person, not per print); `None` with nobody kept. For the journal's
    /// line on each check ([`recognition_line`]): numbers, never a name.
    pub fn best_likeness(&self, print: &[f32]) -> Option<(f32, u64)> {
        self.people
            .iter()
            .flat_map(|person| {
                person
                    .all_prints()
                    .map(|kept| (likeness(kept, print), person.added_unix_s))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// The second person's best likeness to this print (each person's best
    /// over their own prints), `None` with fewer than two kept: for the
    /// journal's recognition line (T0), a number, never a name.
    pub fn second_likeness(&self, print: &[f32]) -> Option<f32> {
        let mut bests: Vec<f32> = self
            .people
            .iter()
            .filter_map(|person| {
                person
                    .all_prints()
                    .map(|kept| likeness(kept, print))
                    .reduce(f32::max)
            })
            .collect();
        bests.sort_by(|a, b| b.total_cmp(a));
        bests.get(1).copied()
    }

    /// How alike this print is to `name`'s own kept prints, at best; `None`
    /// when nobody by that name is kept. What a held person's hold is
    /// judged on ([`Held::keeps_print`]).
    pub fn likeness_to(&self, name: &str, print: &[f32]) -> Option<f32> {
        self.people
            .iter()
            .find(|person| same_name(&person.name, name))?
            .all_prints()
            .map(|kept| likeness(kept, print))
            .reduce(f32::max)
    }

    /// Whose print this is, and how alike: the best match at or over
    /// [`SAME_PERSON`], or nobody.
    pub fn who(&self, print: &[f32]) -> Option<(String, f32)> {
        self.who_at(print, SAME_PERSON)
    }

    /// [`People::who`] at another bar than [`SAME_PERSON`] (the replay's
    /// tuning, `identity::Bars`).
    pub fn who_at(&self, print: &[f32], bar: f32) -> Option<(String, f32)> {
        self.people
            .iter()
            .filter_map(|person| {
                person
                    .all_prints()
                    .map(|kept| likeness(kept, print))
                    .fold(None, |best: Option<f32>, value| {
                        Some(best.map_or(value, |b| b.max(value)))
                    })
                    .map(|best| (person.name.clone(), best))
            })
            .filter(|(_, best)| *best >= bar)
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Keeps these prints for this name, in place of any kept for it, and
    /// writes the file before it answers. Refused: a name that is not a
    /// name, no prints or too many, prints of another shape, or a twenty-first
    /// person.
    pub fn remember(
        &mut self,
        name: &str,
        prints: Vec<Vec<f32>>,
        now_unix_s: u64,
    ) -> Result<String> {
        let name = plain_name(name).ok_or("that is not a name the lamp keeps")?;
        if prints.is_empty()
            || prints.len() > MOST_PRINTS
            || prints.iter().any(|p| p.len() != PRINT)
        {
            return Err("no prints, too many, or of the wrong length".into());
        }
        self.remember_as(&name, prints, now_unix_s, None, Vec::new())
    }

    /// [`Self::remember`], carrying `carried`, a renamed person's memory id
    /// (#2176), to the name: else the id the name already has, else, with
    /// the stable id on, a new one ([`fresh_id`]). The name's own aliases
    /// stay, with `aliases` (a rename's old names) added, each once and
    /// never the name itself.
    fn remember_as(
        &mut self,
        name: &str,
        prints: Vec<Vec<f32>>,
        now_unix_s: u64,
        carried: Option<String>,
        aliases: Vec<String>,
    ) -> Result<String> {
        let name = name.to_owned();
        let before = self
            .people
            .iter()
            .find(|person| same_name(&person.name, &name));
        let had = before.and_then(|person| person.id.clone());
        let mut kept_aliases: Vec<String> = Vec::new();
        for alias in before
            .map(|person| person.aliases.clone())
            .unwrap_or_default()
            .into_iter()
            .chain(aliases)
        {
            if !same_name(&alias, &name) && !kept_aliases.iter().any(|seen| same_name(seen, &alias))
            {
                kept_aliases.push(alias);
            }
        }
        let mut next = self.people.clone();
        next.retain(|person| !same_name(&person.name, &name));
        // The name is now this record's alone (#5485): it leaves any other
        // record's aliases, so no two records hold it.
        for other in &mut next {
            other.aliases.retain(|alias| !same_name(alias, &name));
        }
        if next.len() >= MOST_PEOPLE {
            return Err("the lamp already knows as many people as it keeps".into());
        }
        let id = carried.or(had).or_else(|| {
            self.stable_ids.then(|| {
                let taken: Vec<String> = next.iter().filter_map(|other| other.id.clone()).collect();
                fresh_id(&name, &taken)
            })
        });
        next.push(Person {
            name: name.clone(),
            prints,
            added_unix_s: now_unix_s,
            familiar: None,
            // A remembering starts with no yes to being named, even under a
            // name that had one: the prints are whoever is at the lamp now,
            // and the yes was another face's (the reviewer's P2 on #2098).
            // The voice asks again.
            tell_visits: None,
            id,
            aliases: kept_aliases,
            angles: std::collections::BTreeMap::new(),
            angle_prints: Vec::new(),
        });
        self.save(&next)?;
        self.people = next;
        Ok(name)
    }

    /// `name`'s prints set to `prints`, everything else of them as it was
    /// (familiarity, who-was-here's yes), written before it answers.
    fn keep_prints(&mut self, name: &str, prints: Vec<Vec<f32>>) -> Result<()> {
        let mut next = self.people.clone();
        for person in next
            .iter_mut()
            .filter(|person| same_name(&person.name, name))
        {
            person.prints = prints.clone();
        }
        self.save(&next)?;
        self.people = next;
        Ok(())
    }

    /// The same, keeping one name for one face (`LAMP_NAMES=checked`, #829's
    /// names, the first builder at 13:24 on 16 October): prints that are
    /// already someone's under another name are refused with that name, so
    /// that a name misheard never sits beside the right one with the same
    /// face. With `replace`, asked after the person said yes to the new
    /// name, that person is forgotten first. Every name the prints are
    /// known by is in the refusal, "A and B", since `replace` forgets
    /// them all (the reviewer on #1057).
    ///
    /// `apart` says the person spelled this name. Without it, prints at or
    /// over [`NEAR_PERSON`] to someone known by a name one letter from this
    /// one ([`near_name`]) are refused as [`Refused::NearTo`], naming the
    /// likeliest such person: the same person, recognised less well and
    /// misheard (#2176 row 4). A name near alone changes nothing. A face
    /// near alone does (#3739): prints whose median is at or over
    /// [`NEAR_PERSON`] to someone kept under another name, but not
    /// recognised as them, are refused as [`Refused::NearTo`] whatever the
    /// name and whatever `replace` says, so the name is spelled; only with
    /// `apart` are they kept, as a new person. A rename (`replace`) is only
    /// for a face recognised under another name, and keeps only the prints
    /// at [`SAME_PERSON`] to them.
    ///
    /// Under a name already kept, prints are never put in place of theirs by
    /// a face that isn't theirs, whatever `apart` or `replace` say (the
    /// reviewer's P1s on #2202 and #2211: a sibling's "yes", a mishearing
    /// into exactly their name, or a spelling took a known person's face and
    /// memory). At [`SAME_PERSON`] they are kept in place, as before. Near
    /// ([`NEAR_PERSON`]) they are refused as [`Refused::NearTo`] until
    /// spelled (`apart`), then added beside theirs, the newest
    /// [`MOST_PRINTS`] kept with at least one of their own. Under that,
    /// always [`Refused::NotLikeThem`].
    pub fn remember_one(
        &mut self,
        name: &str,
        prints: Vec<Vec<f32>>,
        now_unix_s: u64,
        replace: bool,
        apart: bool,
    ) -> std::result::Result<String, Refused> {
        self.remember_one_replacing(name, prints, now_unix_s, replace, apart)
            .map(|kept| kept.name)
    }

    /// [`Self::remember_one`], saying which people the remembering replaced
    /// ([`Remembered::replaced`]): the voice moves the setup owner on a rename
    /// only when this is exactly the owner (Reviewer-three's P1 on #5149).
    pub fn remember_one_replacing(
        &mut self,
        name: &str,
        prints: Vec<Vec<f32>>,
        now_unix_s: u64,
        replace: bool,
        apart: bool,
    ) -> std::result::Result<Remembered, Refused> {
        self.remember_one_checked(name, prints, now_unix_s, replace, apart, false)
    }

    /// [`Self::remember_one_replacing`] for a save the voice sent past its
    /// face question only because the eyes' known file named a face at the
    /// lamp (`known_only`, #7704): a capture recognised as nobody, under a
    /// name nobody is kept under, is refused ([`Refused::NotKnown`]).
    pub fn remember_one_known_only(
        &mut self,
        name: &str,
        prints: Vec<Vec<f32>>,
        now_unix_s: u64,
        replace: bool,
        apart: bool,
    ) -> std::result::Result<Remembered, Refused> {
        self.remember_one_checked(name, prints, now_unix_s, replace, apart, true)
    }

    fn remember_one_checked(
        &mut self,
        name: &str,
        prints: Vec<Vec<f32>>,
        now_unix_s: u64,
        replace: bool,
        apart: bool,
        known_only: bool,
    ) -> std::result::Result<Remembered, Refused> {
        // Sent past the face question only because a face was known at the
        // lamp (#7704): a face recognised as nobody, under a name nobody is
        // kept under, is no one to keep here; their own name on their own
        // face is.
        if known_only {
            let kept = plain_name(name).ok_or(Refused::NotAName)?;
            if prints.iter().all(|print| self.who(print).is_none())
                && !self
                    .people
                    .iter()
                    .any(|person| same_name(&person.name, &kept))
            {
                return Err(Refused::NotKnown);
            }
        }
        let mut replaced = Vec::new();
        let mut already = false;
        let name = self.remember_one_into(
            name,
            prints,
            now_unix_s,
            (replace, apart),
            &mut replaced,
            &mut already,
        )?;
        Ok(Remembered {
            name,
            replaced,
            already,
        })
    }

    /// A face remembered from a setup's four angles (`LAMP_FACE_ANGLES`):
    /// the front capture's prints go through the same checks as any
    /// remembering, plain (`one_face` `None`) or with one name for one face
    /// (`Some((replace, apart, known_only))`), and are the person's
    /// `prints`. Then each angle keeps the frames still theirs: the front's
    /// whose prints were kept, and of the others those no other person's
    /// prints are at [`SAME_PERSON`] to. Their pictures are written under
    /// the faces folder with their prints beside them (`prints.json`), and
    /// the file saved with a summary only, so it keeps its size.
    /// Pictures that cannot be written leave the person remembered without
    /// angles, said in the journal. How many frames each angle kept.
    pub fn remember_angles(
        &mut self,
        name: &str,
        captures: Vec<(lamp_msgs::face_angles::Angle, Vec<crate::angles::Shot>)>,
        now_unix_s: u64,
        one_face: Option<(bool, bool, bool)>,
    ) -> std::result::Result<(Remembered, Vec<(lamp_msgs::face_angles::Angle, usize)>), Refused>
    {
        use lamp_msgs::face_angles::Angle;
        let front: Vec<Vec<f32>> = captures
            .iter()
            .filter(|(angle, _)| *angle == Angle::Front)
            .flat_map(|(_, shots)| shots.iter().map(|shot| shot.print.clone()))
            .collect();
        if front.is_empty() {
            return Err(Refused::Store("no front capture".into()));
        }
        let remembered = match one_face {
            None => self
                .remember(name, front, now_unix_s)
                .map(Remembered::plain)
                .map_err(|error| Refused::Store(error.to_string()))?,
            Some((replace, apart, known_only)) => {
                self.remember_one_checked(name, front, now_unix_s, replace, apart, known_only)?
            }
        };
        let Some(index) = self
            .people
            .iter()
            .position(|person| same_name(&person.name, &remembered.name))
        else {
            return Ok((remembered, Vec::new()));
        };
        let person = self.people[index].clone();
        let others: Vec<&Person> = self
            .people
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
            .map(|(_, other)| other)
            .collect();
        let mut kept: Vec<(Angle, Vec<crate::angles::Shot>)> = Vec::new();
        for angle in Angle::ALL {
            let shots: Vec<crate::angles::Shot> = captures
                .iter()
                .filter(|(of, _)| *of == angle)
                .flat_map(|(_, shots)| shots.iter().cloned())
                .filter(|shot| match angle {
                    Angle::Front => person.prints.contains(&shot.print),
                    _ => !others.iter().any(|other| {
                        other
                            .all_prints()
                            .any(|held| likeness(held, &shot.print) >= SAME_PERSON)
                    }),
                })
                .take(lamp_msgs::face_angles::MOST_FRAMES)
                .collect();
            if !shots.is_empty() {
                kept.push((angle, shots));
            }
        }
        let key = person.faces_key();
        let mut angles = std::collections::BTreeMap::new();
        for (angle, shots) in &kept {
            let faces: Vec<Vec<u8>> = shots.iter().map(|shot| shot.face.clone()).collect();
            match crate::angles::write_images(&self.path, &key, *angle, &faces) {
                Ok(images) => {
                    angles.insert(
                        angle.name().to_owned(),
                        AngleKept {
                            prints: shots.iter().map(|shot| shot.print.clone()).collect(),
                            images,
                        },
                    );
                }
                Err(error) => {
                    eprintln!(
                        "lamp-eyes: a face's pictures could not be written ({error}); remembered without its angles"
                    );
                    let _ = crate::angles::sweep(&self.path, &pictures_named(&self.people));
                    return Ok((remembered, Vec::new()));
                }
            }
        }
        if let Err(error) = crate::angles::write_prints(&self.path, &key, &angles) {
            eprintln!(
                "lamp-eyes: a face's angle prints could not be written ({error}); remembered without its angles"
            );
            let _ = crate::angles::sweep(&self.path, &pictures_named(&self.people));
            return Ok((remembered, Vec::new()));
        }
        let counts: Vec<(Angle, usize)> = kept
            .iter()
            .map(|(angle, shots)| (*angle, shots.len()))
            .collect();
        let mut next = self.people.clone();
        next[index].angles = counts
            .iter()
            .map(|(angle, count)| (angle.name().to_owned(), *count as u8))
            .collect();
        next[index].angle_prints = angles
            .into_values()
            .flat_map(|angle| angle.prints)
            .collect();
        if let Err(error) = self.save(&next) {
            eprintln!(
                "lamp-eyes: a face's angles could not be saved ({error}); remembered without them"
            );
            let _ = crate::angles::sweep(&self.path, &pictures_named(&self.people));
            return Ok((remembered, Vec::new()));
        }
        self.people = next;
        Ok((remembered, counts))
    }

    /// [`Self::remember_one`]'s work: the people a `replace` forgets are
    /// put in `replaced` once their removal is written, and `already` says
    /// the name was kept before and this face matched as theirs as a whole
    /// ([`Remembered::already`]).
    fn remember_one_into(
        &mut self,
        name: &str,
        prints: Vec<Vec<f32>>,
        now_unix_s: u64,
        (replace, apart): (bool, bool),
        replaced: &mut Vec<String>,
        already: &mut bool,
    ) -> std::result::Result<String, Refused> {
        let kept = plain_name(name).ok_or(Refused::NotAName)?;
        // Whoever else these prints are, by the same likeness that
        // recognises a face.
        let mut known: Vec<String> = Vec::new();
        for (other, _) in prints.iter().filter_map(|print| self.who(print)) {
            if !same_name(&other, &kept) && !known.iter().any(|seen| same_name(seen, &other)) {
                known.push(other);
            }
        }
        // Each new print's likeness to a person: its best against their own.
        let each_to = |person: &Person| -> Vec<f32> {
            prints
                .iter()
                .map(|print| {
                    person
                        .all_prints()
                        .map(|held| likeness(held, print))
                        .fold(f32::MIN, f32::max)
                })
                .collect()
        };
        // The capture as a whole, judged by its median print, so one near
        // print among unrelated ones doesn't carry them (Jarvis's P1 on
        // #2235).
        let median_to = |person: &Person| {
            let mut each = each_to(person);
            each.sort_by(f32::total_cmp);
            each.get(each.len() / 2).copied().unwrap_or(f32::MIN)
        };
        let best_to = |person: &Person| each_to(person).into_iter().fold(f32::MIN, f32::max);
        // Under a name already kept, whoever asks and whatever they say yes
        // to: a face that is someone else's never takes it, and one that
        // isn't theirs never goes in place of theirs (the reviewer's P1s on
        // #2202 and #2211, Jarvis's on #2235).
        if let Some(theirs) = self
            .people
            .iter()
            .find(|person| same_name(&person.name, &kept))
        {
            if !known.is_empty() {
                return Err(Refused::NotLikeThem);
            }
            let median = median_to(theirs);
            if median < NEAR_PERSON {
                return Err(Refused::NotLikeThem);
            }
            if median < SAME_PERSON {
                // Near theirs: perhaps another person's name misheard into
                // exactly theirs, so it's spelled first, as `near_to`.
                if !apart {
                    return Err(Refused::NearTo(theirs.name.clone()));
                }
                // Spelled as theirs: only the near prints, beside theirs,
                // never all in place of them, so a full capture still leaves
                // one of their own.
                let near: Vec<Vec<f32>> = prints
                    .iter()
                    .zip(each_to(theirs))
                    .filter(|(_, alike)| *alike >= NEAR_PERSON)
                    .map(|(print, _)| print.clone())
                    .collect();
                let ours = theirs.prints.len();
                let mut beside = theirs.prints.clone();
                beside.extend(near);
                let start = beside.len().saturating_sub(MOST_PRINTS);
                let mut kept_prints = beside.split_off(start);
                if ours > 0
                    && start >= ours
                    && let (Some(first), Some(newest)) =
                        (kept_prints.first_mut(), theirs.prints.last())
                {
                    *first = newest.clone();
                }
                return self
                    .keep_prints(&kept, kept_prints)
                    .map(|()| theirs_name(&self.people, &kept))
                    .map_err(|error| Refused::Store(error.to_string()));
            }
            // Theirs as a whole: kept in place of theirs, but only the prints
            // that are themselves at `SAME_PERSON` to theirs, so up to two of
            // five that are someone else's don't go in with them, a
            // sibling's near print included (the reviewer's P1 after #2252,
            // Reviewer-lead's P3 on #2269). The median is at `SAME_PERSON`,
            // so at least three are left.
            let own: Vec<Vec<f32>> = prints
                .iter()
                .zip(each_to(theirs))
                .filter(|(_, alike)| *alike >= SAME_PERSON)
                .map(|(print, _)| print.clone())
                .collect();
            let kept_now = self
                .remember(&kept, own, now_unix_s)
                .map_err(|error| Refused::Store(error.to_string()))?;
            // Known already, and this face theirs: never a rename.
            *already = !replace;
            return Ok(kept_now);
        } else if known.is_empty() && !apart {
            let near = self
                .people
                .iter()
                .filter(|person| near_name(&person.name, &kept))
                .map(|person| (person, best_to(person)))
                .filter(|(_, best)| *best >= NEAR_PERSON)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((person, _)) = near {
                return Err(Refused::NearTo(person.name.clone()));
            }
        }
        // Not recognised, but near someone kept under another name as a
        // whole, whatever the name (#3739: one face was kept twice under a
        // name misheard far from theirs): refused, so they spell it. Their
        // own name spelled is judged against theirs, as above; another
        // name goes in only `apart`, as a new person. Never renamed: a face
        // not recognised as them may be a sibling's, and a yes would give
        // them that person's name and memory (the HOLDs on #3792).
        if known.is_empty() && !apart {
            let near = self
                .people
                .iter()
                .map(|person| (person, median_to(person)))
                .filter(|(_, median)| *median >= NEAR_PERSON)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((person, _)) = near {
                return Err(Refused::NearTo(person.name.clone()));
            }
        }
        let mut carried = None;
        let mut aliases = Vec::new();
        let mut prints = prints;
        if !known.is_empty() {
            if !replace {
                return Err(Refused::KnownAs(known.join(" and ")));
            }
            // Renamed, only the prints recognised as them go in (#3792's
            // HOLDs): one of someone else's among them doesn't take their
            // memory id with it.
            let theirs: Vec<&Person> = self
                .people
                .iter()
                .filter(|person| known.iter().any(|other| same_name(other, &person.name)))
                .collect();
            prints.retain(|print| {
                theirs.iter().any(|person| {
                    person
                        .all_prints()
                        .any(|held| likeness(held, print) >= SAME_PERSON)
                })
            });
            // A rename (#2176): the new name keeps the memory id of the
            // likeliest name it replaces, `known`'s first, so what they
            // told the lamp stays theirs. Only with the stable id on.
            carried = self
                .stable_ids
                .then(|| {
                    known.first().and_then(|first| {
                        self.people
                            .iter()
                            .find(|person| same_name(&person.name, first))
                            .and_then(|person| person.id.clone())
                    })
                })
                .flatten();
            // The names replaced, and theirs before, stay as aliases
            // (#5485): recall can still find what was told under them. Only
            // with the stable id on, as the id is carried: off, the file
            // is as before.
            if self.stable_ids {
                aliases = theirs
                    .iter()
                    .flat_map(|person| {
                        std::iter::once(person.name.clone()).chain(person.aliases.clone())
                    })
                    .collect();
            }
            let mut next = self.people.clone();
            next.retain(|person| !known.iter().any(|other| same_name(other, &person.name)));
            let gone: Vec<String> = self
                .people
                .iter()
                .filter(|person| !next.iter().any(|left| same_name(&left.name, &person.name)))
                .map(|person| person.name.clone())
                .collect();
            self.save(&next)
                .map_err(|error| Refused::Store(error.to_string()))?;
            self.people = next;
            *replaced = gone;
        }
        self.remember_as(&kept, prints, now_unix_s, carried, aliases)
            .map_err(|error| Refused::Store(error.to_string()))
    }

    /// Forgets this name's prints, and writes the file before it answers.
    /// Whether there were any.
    ///
    /// First unlink the exact uncommitted `.new` and `.repair.new` copies,
    /// which may still contain this person. A cleanup error aborts before
    /// changing the canonical store or RAM; it can never report completion.
    ///
    /// The set-aside records too (#1505, the reviewer on #1558): that name's
    /// entries leave every set-aside file with a list of people, which is
    /// rewritten 0600 or removed when nothing is left. A set-aside file that
    /// cannot be searched (no such list) might hold the face, so the answer
    /// is then an error, never "not known".
    ///
    /// Then the forget waits for them (#1586): the name, hashed, is kept in
    /// [`PENDING_FORGETS`], and the answer says how many could not be
    /// searched beside whether the name was found where it could be.
    /// The people kept under `name`, or with a print at [`SAME_PERSON`] or
    /// more to one of `front`, forgotten, for the setup walk's "face photos"
    /// step to keep this face fresh under the name just confirmed (the
    /// owner, 9 Dec: re-onboarding replaces the person's entry, with no
    /// rename question). Who was forgotten.
    pub fn forget_for_fresh(&mut self, name: &str, front: &[Vec<f32>]) -> Vec<String> {
        let names: Vec<String> = self
            .people
            .iter()
            .filter(|person| {
                same_name(&person.name, name)
                    || person.all_prints().any(|held| {
                        front
                            .iter()
                            .any(|print| likeness(held, print) >= SAME_PERSON)
                    })
            })
            .map(|person| person.name.clone())
            .collect();
        names
            .into_iter()
            .filter(|forgotten| self.forget(forgotten).is_ok())
            .collect()
    }

    pub fn forget(&mut self, name: &str) -> Result<Forgot> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        self.forget_at(name, now)
    }

    /// [`Self::forget`], asked at `now_unix_s`.
    pub fn forget_at(&mut self, name: &str, now_unix_s: u64) -> Result<Forgot> {
        discard_unfinished(&self.path)?;
        let name = name.trim();
        // Their counts not yet scored go too (#1670).
        self.unscored.retain(|counted| !same_name(counted, name));
        self.counted
            .retain(|(counted, _)| !same_name(counted, name));
        let mut next = self.people.clone();
        next.retain(|person| !same_name(&person.name, name));
        // Kept only as an alias (#5485): it leaves the alias, and the person
        // under their live name stays.
        let mut forgot = next.len() != self.people.len();
        for person in &mut next {
            let before = person.aliases.len();
            person.aliases.retain(|alias| !same_name(alias, name));
            forgot |= person.aliases.len() != before;
        }
        if forgot {
            self.save(&next)?;
            self.people = next;
        }
        let (aside, unsearched) = forget_set_aside(&self.path, |other, _| same_name(other, name))?;
        forgot |= aside;
        if unsearched > 0 {
            // Asked again, it waits from the later word.
            let hash = name_hash(name);
            let mut waiting = pending(&self.path)?;
            waiting.retain(|wait| wait.hash != hash);
            waiting.push(Waiting {
                hash,
                at_unix_s: now_unix_s,
            });
            keep_pending(&self.path, &waiting)?;
        }
        self.finish_pending()?;
        Ok(Forgot { forgot, unsearched })
    }

    /// The forgets waiting ([`PENDING_FORGETS`]) finished where they can
    /// be: a face of theirs kept before they asked and read back into the
    /// people file is dropped, and so is one in a set-aside file that can be
    /// searched now (one with no time it was kept counts as before). A face
    /// remembered after they asked is theirs to keep. Once no set-aside file
    /// is left that cannot be searched, they are done and the file goes.
    fn finish_pending(&mut self) -> Result<()> {
        let waiting = pending(&self.path)?;
        if waiting.is_empty() {
            return Ok(());
        }
        let is_waiting = |name: &str, added: Option<u64>| {
            let hash = name_hash(name);
            waiting
                .iter()
                .any(|wait| wait.hash == hash && added.is_none_or(|added| added < wait.at_unix_s))
        };
        let mut next: Vec<Person> = self
            .people
            .iter()
            .filter(|person| !is_waiting(&person.name, Some(person.added_unix_s)))
            .cloned()
            .collect();
        let mut aliases_gone = false;
        for person in &mut next {
            let before = person.aliases.len();
            let added = Some(person.added_unix_s);
            person.aliases.retain(|alias| !is_waiting(alias, added));
            aliases_gone |= person.aliases.len() != before;
        }
        if next.len() != self.people.len() || aliases_gone {
            self.save(&next)?;
            eprintln!(
                "lamp-eyes: {} people asked to be forgotten were back in {}; forgotten again",
                self.people.len() - next.len(),
                self.path.display()
            );
            self.people = next;
        }
        let (_, unsearched) = forget_set_aside(&self.path, is_waiting)?;
        if unsearched == 0 {
            keep_pending(&self.path, &[])?;
            eprintln!(
                "lamp-eyes: {} forgets that waited for set-aside files are finished",
                waiting.len()
            );
        }
        Ok(())
    }

    /// A remembered person seen at the lamp now (#1670, `--visits`): once in
    /// [`COUNTED_EVERY_S`] at most, they are counted, in memory only. Nothing
    /// is written: the count reaches the file at the next UTC day boundary
    /// ([`Self::score`]). Whether they were counted. An unknown name is
    /// nothing.
    pub fn seen(&mut self, name: &str, now_unix_s: u64) -> bool {
        if !self.people.iter().any(|person| person.name == name) {
            return false;
        }
        self.counted
            .retain(|(_, at)| now_unix_s.saturating_sub(*at) < COUNTED_EVERY_S);
        if self.counted.iter().any(|(counted, _)| counted == name) {
            return false;
        }
        self.counted.push((name.to_owned(), now_unix_s));
        self.unscored.push(name.to_owned());
        true
    }

    /// Call often, whoever is at the lamp, with the lamp's offset from UTC:
    /// once 03:00 at the lamp has passed since the file was last scored,
    /// every number is faded to that 03:00, each count since is added, and
    /// the file is written with that 03:00 as its time of scoring. So the
    /// file, and the time it was written, say only that a night passed,
    /// never when anyone came. Whether it wrote.
    pub fn score(&mut self, now_unix_s: u64, offset_s: i64) -> Result<bool> {
        let day = scoring_hour(now_unix_s, offset_s);
        // Never scored: today is where scoring begins, in memory only, so
        // the first write too waits for the next day to begin.
        let Some(scored_at) = self.scored_at else {
            self.scored_at = Some(day);
            return Ok(false);
        };
        if scored_at >= day {
            return Ok(false);
        }
        let scored = self.people.iter().any(|person| person.familiar.is_some());
        if self.unscored.is_empty() && !scored {
            return Ok(false);
        }
        let from = scored_at;
        let mut next = self.people.clone();
        for person in &mut next {
            let mut score = person.familiar.map(|score| faded(score, from, day));
            let counts = self
                .unscored
                .iter()
                .filter(|name| **name == person.name)
                .count();
            if counts > 0 {
                score = Some(score.unwrap_or(0.0) + counts as f32);
            }
            person.familiar = score;
        }
        self.save_scored(&next, Some(day))?;
        self.people = next;
        self.scored_at = Some(day);
        self.unscored.clear();
        Ok(true)
    }

    /// How familiar this remembered person is now, counts not yet scored
    /// included; `None` for a name not remembered.
    pub fn familiar(&self, name: &str, now_unix_s: u64) -> Option<Familiar> {
        let person = self.people.iter().find(|person| person.name == name)?;
        let kept = person.familiar.map_or(0.0, |score| {
            faded(score, self.scored_at.unwrap_or(now_unix_s), now_unix_s)
        });
        let pending = self
            .unscored
            .iter()
            .filter(|counted| **counted == name)
            .count();
        Some(Familiar::of(kept + pending as f32))
    }

    fn save(&self, people: &[Person]) -> Result<()> {
        self.save_scored(people, self.scored_at)
    }

    fn save_scored(&self, people: &[Person], scored_at_unix_s: Option<u64>) -> Result<()> {
        let text = serde_json::to_vec(&Kept {
            version: 1,
            scored_at_unix_s,
            people: people.to_vec(),
        })?;
        let temporary = temporary_path(&self.path, ".new");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(&text)?;
        file.sync_all()?;
        std::fs::rename(&temporary, &self.path)?;
        self.advance_repair_revision();
        // The pictures go with the prints they came from: a forget, a face
        // remembered again, a rename and a set-aside take theirs
        // (`LAMP_FACE_ANGLES`). Nothing at all without a faces folder.
        crate::angles::sweep(&self.path, &pictures_named(people))?;
        Ok(())
    }
}

fn temporary_path(path: &Path, suffix: &str) -> PathBuf {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(suffix);
    PathBuf::from(temporary)
}

/// Uncommitted copies are never adopted as records. Under the exclusive
/// writer, startup and forgetting unlink these exact entries without following
/// symlinks or traversing an unexpected directory. A failure is not completion.
fn discard_unfinished(path: &Path) -> io::Result<()> {
    for suffix in [".new", ".repair.new"] {
        match std::fs::remove_file(temporary_path(path, suffix)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// One exact sibling, included in the reset plan. The exclusive writer must
/// not overwrite a stale file or symlink; startup and forgetting unlink leftovers.
fn repair_file(path: &Path) -> io::Result<(PathBuf, File)> {
    let temporary = temporary_path(path, ".repair.new");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    Ok((temporary, file))
}

/// What the voice service asks of the eyes on their request socket: one
/// line of JSON, `{"remember":"A"}`, `{"forget":"A"}`,
/// `{"list":true}` or `{"who":true}`. With one name for one face
/// (`LAMP_NAMES=checked`), `{"remember":"A","one_face":true}`, and
/// `"replace":true` once the person said yes to the new name, or
/// `"apart":true` once they said they are not the near one, or
/// `"known_only":true` when the voice skipped its face question only
/// because a face was known at the lamp (#7704). Anything else is nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    RememberSpeaker(crate::remember_speaker::Request),
    Remember(String),
    RememberOne {
        name: String,
        replace: bool,
        apart: bool,
        /// Kept only for a face the eyes know (#7704).
        known_only: bool,
    },
    /// Add the one face in a photo in the eyes' photo folder (`--photo-dir`,
    /// [`crate::photo`]), unconfirmed until its person says yes: its file
    /// name.
    RememberPhoto {
        name: String,
        file: String,
    },
    /// Whether a face from a photo, unconfirmed, is at the lamp now, and
    /// under which name: so the voice can ask them.
    PhotoHere,
    /// The voice has asked them, in this meeting.
    PhotoAsked(String),
    /// Their yes: kept as an ordinary print. With `LAMP_PHOTO_SPEAKER=on`
    /// (#2856), `face` is the passing id, under its boot (`boot/f3`), of the
    /// face the voice heard saying it: `None` with no `face` key,
    /// `Some(None)` with `"face":null`, so the switch off can refuse any
    /// `face` key as the parser before it did (Fourth's P3 on #3257).
    PhotoYes {
        name: String,
        face: Option<Option<String>>,
    },
    /// Their no: deleted.
    PhotoNo(String),
    /// Their yes to being named to others in Who was here (#1997), taken
    /// only from the known face at the lamp now.
    VisitsYes(String),
    /// Their no: not named to others any more.
    VisitsNo(String),
    Forget(String),
    List,
    /// The names, and with `--photo-dir` the faces from photos that wait
    /// for their person's yes: only lamp-cloud asks this, for the owner's
    /// page (`face.list`, #2192). The plain list never names those.
    ListWaiting,
    Who,
    /// `LAMP_FACE_ANGLES`: take up to three frames of the one face near at
    /// this pose, for this capture id (`{"angle_capture": {"capture_id",
    /// "angle"}}`), held for the owner's choice.
    AngleCapture {
        capture_id: String,
        angle: lamp_msgs::face_angles::Angle,
        /// The other angles still missing (`"also"`), kept if seen instead.
        also: Vec<lamp_msgs::face_angles::Angle>,
    },
    /// A held capture's preview, base64 JPEG (`{"angle_preview": ID}`):
    /// only lamp-cloud's ask, for the owner's phone on the local network.
    AnglePreview(String),
    /// Whether the near face looks at the lamp now, near the person's own
    /// front (`{"angle_facing": true}`): the photos wait for it before
    /// each angle's cue, the person having looked at their phone.
    AngleFacing,
    /// A held capture let go (`{"angle_drop": ID}`): a retake, or a walk
    /// that stopped.
    AngleDrop(String),
    /// Remember the person from held captures, by angle (`{"remember_angles":
    /// {"name", "captures": {ANGLE: ID}, "one_face"?, "replace"?, "apart"?,
    /// "known_only"?}}`), as `remember` or, with `one_face`, as
    /// `RememberOne`.
    RememberAngles {
        name: String,
        captures: Vec<(lamp_msgs::face_angles::Angle, String)>,
        one_face: Option<(bool, bool, bool)>,
        /// Whoever was kept under this name or with this face is forgotten
        /// first: the setup walk's own "face photos" step, so a redo or
        /// re-onboarding replaces them ([`People::forget_for_fresh`]).
        fresh: bool,
    },
}

pub fn ask_of(line: &[u8]) -> Option<Ask> {
    if let Some(ask) = angle_ask_of(line) {
        return Some(ask);
    }
    // A distinct operation makes older Eyes refuse the guarded request,
    // rather than silently treating an unknown proof as an ordinary save.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Speaker {
        remember_speaker: crate::remember_speaker::Request,
    }
    if let Ok(Speaker { remember_speaker }) = serde_json::from_slice(line) {
        return Some(Ask::RememberSpeaker(remember_speaker));
    }
    // A face from a photo's consent (`--photo-dir`): one of these alone.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Consent {
        photo_here: Option<bool>,
        photo_asked: Option<String>,
        photo_yes: Option<String>,
        photo_no: Option<String>,
        visits_yes: Option<String>,
        visits_no: Option<String>,
        /// Absent is `None`, `null` is `Some(None)`: only a yes may carry
        /// it, even as `null`.
        #[serde(default, deserialize_with = "present")]
        face: Option<Option<String>>,
    }
    fn present<'de, D: serde::Deserializer<'de>>(
        given: D,
    ) -> std::result::Result<Option<Option<String>>, D::Error> {
        Option::<String>::deserialize(given).map(Some)
    }
    if let Ok(consent) = serde_json::from_slice::<Consent>(line) {
        return match consent {
            Consent {
                photo_here: Some(true),
                photo_asked: None,
                photo_yes: None,
                photo_no: None,
                visits_yes: None,
                visits_no: None,
                face: None,
            } => Some(Ask::PhotoHere),
            Consent {
                photo_here: None,
                photo_asked: Some(name),
                photo_yes: None,
                photo_no: None,
                visits_yes: None,
                visits_no: None,
                face: None,
            } => Some(Ask::PhotoAsked(name)),
            Consent {
                photo_here: None,
                photo_asked: None,
                photo_yes: Some(name),
                photo_no: None,
                visits_yes: None,
                visits_no: None,
                face,
            } => Some(Ask::PhotoYes { name, face }),
            Consent {
                photo_here: None,
                photo_asked: None,
                photo_yes: None,
                photo_no: Some(name),
                visits_yes: None,
                visits_no: None,
                face: None,
            } => Some(Ask::PhotoNo(name)),
            Consent {
                photo_here: None,
                photo_asked: None,
                photo_yes: None,
                photo_no: None,
                visits_yes: Some(name),
                visits_no: None,
                face: None,
            } => Some(Ask::VisitsYes(name)),
            Consent {
                photo_here: None,
                photo_asked: None,
                photo_yes: None,
                photo_no: None,
                visits_yes: None,
                visits_no: Some(name),
                face: None,
            } => Some(Ask::VisitsNo(name)),
            _ => None,
        };
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ListWaiting {
        list: bool,
        waiting: bool,
    }
    if let Ok(ListWaiting {
        list: true,
        waiting: true,
    }) = serde_json::from_slice(line)
    {
        return Some(Ask::ListWaiting);
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Line {
        remember: Option<String>,
        forget: Option<String>,
        list: Option<bool>,
        who: Option<bool>,
        one_face: Option<bool>,
        replace: Option<bool>,
        apart: Option<bool>,
        known_only: Option<bool>,
        photo: Option<String>,
    }
    let line: Line = serde_json::from_slice(line).ok()?;
    match line {
        Line {
            remember: Some(name),
            forget: None,
            list: None,
            who: None,
            one_face: None,
            replace: None,
            apart: None,
            known_only: None,
            photo: None,
        } => Some(Ask::Remember(name)),
        Line {
            remember: Some(name),
            forget: None,
            list: None,
            who: None,
            one_face: Some(true),
            replace,
            apart,
            known_only,
            photo: None,
        } => Some(Ask::RememberOne {
            name,
            replace: replace.unwrap_or(false),
            apart: apart.unwrap_or(false),
            known_only: known_only.unwrap_or(false),
        }),
        Line {
            remember: None,
            forget: Some(name),
            list: None,
            who: None,
            one_face: None,
            replace: None,
            apart: None,
            known_only: None,
            photo: None,
        } => Some(Ask::Forget(name)),
        Line {
            remember: None,
            forget: None,
            list: Some(true),
            who: None,
            one_face: None,
            replace: None,
            apart: None,
            known_only: None,
            photo: None,
        } => Some(Ask::List),
        Line {
            remember: None,
            forget: None,
            list: None,
            who: Some(true),
            one_face: None,
            replace: None,
            apart: None,
            known_only: None,
            photo: None,
        } => Some(Ask::Who),
        Line {
            remember: Some(name),
            forget: None,
            list: None,
            who: None,
            one_face: None,
            replace: None,
            apart: None,
            known_only: None,
            photo: Some(file),
        } => Some(Ask::RememberPhoto { name, file }),
        _ => None,
    }
}

/// The four-angle asks (`LAMP_FACE_ANGLES`), each alone in its line; any
/// other field, a bad id or an angle this build does not know is nothing.
fn angle_ask_of(line: &[u8]) -> Option<Ask> {
    use lamp_msgs::face_angles::{Angle, capture_id_ok};
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Capture {
        capture_id: String,
        angle: String,
        /// The other angles still missing: a frame at one of them is kept
        /// too, offered when the asked one is not seen.
        #[serde(default)]
        also: Vec<String>,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Remember {
        name: String,
        captures: std::collections::BTreeMap<String, String>,
        #[serde(default)]
        one_face: bool,
        #[serde(default)]
        replace: bool,
        #[serde(default)]
        apart: bool,
        #[serde(default)]
        known_only: bool,
        #[serde(default)]
        fresh: bool,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Line {
        angle_capture: Option<Capture>,
        angle_preview: Option<String>,
        angle_drop: Option<String>,
        remember_angles: Option<Remember>,
        angle_facing: Option<bool>,
    }
    let line: Line = serde_json::from_slice(line).ok()?;
    match line {
        Line {
            angle_capture: None,
            angle_preview: None,
            angle_drop: None,
            remember_angles: None,
            angle_facing: Some(true),
        } => Some(Ask::AngleFacing),
        Line {
            angle_capture: Some(capture),
            angle_preview: None,
            angle_drop: None,
            remember_angles: None,
            angle_facing: None,
        } => Some(Ask::AngleCapture {
            angle: Angle::of(&capture.angle)?,
            also: capture
                .also
                .iter()
                .map(|angle| Angle::of(angle))
                .collect::<Option<Vec<_>>>()?,
            capture_id: Some(capture.capture_id).filter(|id| capture_id_ok(id))?,
        }),
        Line {
            angle_capture: None,
            angle_preview: Some(id),
            angle_drop: None,
            remember_angles: None,
            angle_facing: None,
        } if capture_id_ok(&id) => Some(Ask::AnglePreview(id)),
        Line {
            angle_capture: None,
            angle_preview: None,
            angle_drop: Some(id),
            remember_angles: None,
            angle_facing: None,
        } if capture_id_ok(&id) => Some(Ask::AngleDrop(id)),
        Line {
            angle_capture: None,
            angle_preview: None,
            angle_drop: None,
            remember_angles: Some(remember),
            angle_facing: None,
        } => {
            let mut captures = Vec::new();
            for (angle, id) in remember.captures {
                captures.push((Angle::of(&angle)?, Some(id).filter(|id| capture_id_ok(id))?));
            }
            captures.sort();
            (!captures.is_empty()).then_some(Ask::RememberAngles {
                name: remember.name,
                captures,
                one_face: remember.one_face.then_some((
                    remember.replace,
                    remember.apart,
                    remember.known_only,
                )),
                fresh: remember.fresh,
            })
        }
        _ => None,
    }
}

/// A face this tall, as a share of the picture's height, is someone at the
/// lamp: people at it were 0.12 to 0.27 on lamp-4ace. Smaller faces are not
/// recognised and not remembered.
pub const NEAR_ENOUGH: f32 = 0.10;

/// The journal's line on each check (#3126): the best likeness and how many
/// seconds ago the closest person's prints were added (#7424), then of
/// `face` (the largest in a picture filled to `filled` pixels): its height
/// and width as shares of the picture's, its turn (the nose's offset from the
/// eyes' middle over the eyes' span, 0 front-on, the sign the side; `none`
/// with the eyes on one point) and its box's centre across the picture
/// (#7424), then the near gate and the threshold. Numbers only, never a
/// name or an id.
pub fn recognition_line(
    best: Option<(f32, u64)>,
    face: &crate::faces::Face,
    filled: (usize, usize),
    now_unix_s: u64,
) -> String {
    let (best, age) = best.map_or_else(
        || ("none".to_owned(), "none".to_owned()),
        |(how, added)| {
            (
                format!("{how:.3}"),
                format!("{} s", now_unix_s.saturating_sub(added)),
            )
        },
    );
    let wide = filled.0.max(1) as f32;
    let tall = filled.1.max(1) as f32;
    let [left_eye, right_eye, nose, ..] = face.marks;
    let span = right_eye.0 - left_eye.0;
    let turn = if span.abs() > f32::EPSILON {
        format!("{:.2}", (nose.0 - (left_eye.0 + right_eye.0) / 2.0) / span)
    } else {
        "none".to_owned()
    };
    format!(
        "recognition best {best} height {:.3} width {:.3} turn {turn} across {:.3} prints age {age} (near at {NEAR_ENOUGH}, same at {SAME_PERSON})",
        face.height / tall,
        face.width / wide,
        (face.x + face.width / 2.0) / wide,
    )
}

/// Whether a look found anyone at the lamp: a face at least [`NEAR_ENOUGH`]
/// of the picture's height `tall`. A far or flicker face is no one to
/// [`Held::looked`] (#5546).
pub fn any_near(faces: &[crate::faces::Face], tall: f32) -> bool {
    faces
        .iter()
        .any(|face| face.height / tall.max(1.0) >= NEAR_ENOUGH)
}
/// How long the lamp may take to remember a face, and how many prints it
/// takes of it.
pub const TAKING_FOR_US: u64 = 4_000_000;
/// With no face in view at all this long, nobody is there to remember: the
/// lamp says so at once instead of looking for four seconds. On lamp-4ace on
/// 2026-10-15 the model waited 4.2 s for "I could not see a face".
pub const NOBODY_FOR_US: u64 = 1_500_000;

/// Whose the near face is, asked at most this often
/// ([`lamp_msgs::known::RECOGNISE_EVERY`]): the voice's bound on the known
/// file and its face is twice it ([`lamp_msgs::known::FRESH`]).
pub const RECOGNISE_EVERY: Duration = lamp_msgs::known::RECOGNISE_EVERY;

/// Off unless `LAMP_FACE_FULL_CROP=on` on lamp-eyes: faces are recognised
/// and remembered from the frame at its own size ([`align_full`]), and the
/// known person is held through a short miss ([`Held`]).
pub const FULL_CROP_ENVIRONMENT: &str = "LAMP_FACE_FULL_CROP";

pub fn full_crop_on() -> bool {
    std::env::var(FULL_CROP_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// Off unless `LAMP_FACE_KNOWN_HOLD=on` on lamp-eyes: the known person is held
/// through a short miss ([`Held`]) without [`FULL_CROP_ENVIRONMENT`]'s
/// crop (#4493).
pub const KNOWN_HOLD_ENVIRONMENT: &str = "LAMP_FACE_KNOWN_HOLD";

pub fn known_hold_on() -> bool {
    std::env::var(KNOWN_HOLD_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// Off unless `LAMP_FACE_KNOWN_UNSURE=on` on lamp-eyes, and only with the
/// hold on: a check with no print, within [`KNOWN_HOLD`], keeps the one
/// known whatever face is near, but unsure ([`Unprinted::Unsure`]) unless
/// their passing id has stayed in every look and no gap has come since a
/// print read them; the voice ties no line to an unsure hold until a print
/// decides (#5738).
pub const KNOWN_UNSURE_ENVIRONMENT: &str = "LAMP_FACE_KNOWN_UNSURE";

pub fn known_unsure_on() -> bool {
    std::env::var(KNOWN_UNSURE_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// Off unless `LAMP_FACE_KNOWN_ON_ID=on` on lamp-eyes, and only with the
/// hold on: within [`KNOWN_HOLD`], a print of the near face that matched
/// nobody and is under [`HOLD_LIKENESS`] still keeps the one known while it
/// is on their passing id, unbroken in every look since the match
/// ([`Held::looked`], [`Held::printed`]), as a check with no print on that
/// id does ([`Held::keeps_unprinted`]). A seated person's print from the
/// working picture scored 0.71 then 0.12 within seconds (#7331, lamp-74ff,
/// 16 Nov), and each low one let go of a face never out of view (#7424).
pub const KNOWN_ON_ID_ENVIRONMENT: &str = "LAMP_FACE_KNOWN_ON_ID";

pub fn known_on_id_on() -> bool {
    std::env::var(KNOWN_ON_ID_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// Off unless `LAMP_FACE_REFOUND=on` on lamp-eyes: a near face whose passing
/// id has no print read for it yet is recognised at once, and again at most
/// every [`REFOUND_RETRY`] while its alignment or print fails
/// ([`recognise_due_near`], #4486).
pub const REFOUND_ENVIRONMENT: &str = "LAMP_FACE_REFOUND";

pub fn refound_on() -> bool {
    std::env::var(REFOUND_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// Off unless `LAMP_FACE_STICKY=on` on lamp-eyes (and the hold on): the
/// sticky identity plan's eyes part (`docs/face-recognition-sticky-identity-plan.md`,
/// T3, T4, T7), as the plan's owner set it on #7933 (20 Nov, 01:55,
/// overruling the 19 Nov 20:00, 21:14 and 22:14 rulings). Once someone is
/// matched, the name is hard to lose: missed prints, no face, a turned head
/// and unknown prints on the held face's own or followed passing id never
/// drop it. Only a new id, or nobody near for [`STICKY_HOLD`] (the voice's
/// `GONE_AFTER`, 30 s), clears it; each look of their face on that id
/// renews the hold ([`Held::seen_theirs`]). Another enrolled person takes
/// the name only on two looks ([`Takeover`], [`sticky_look`]); someone
/// matched in the last [`REMATCH_WITHIN`] is matched again at
/// [`REMATCH_LIKENESS`] when nobody else scores higher ([`Recent`]). While
/// the name is held and not matched, the held mark is written beside the
/// known file ([`known_held_of`]): the voice reads and keeps such a name as
/// theirs, but never for a forget, a correction, a rule, a yes, or the
/// owner present or alone.
pub const STICKY_ENVIRONMENT: &str = "LAMP_FACE_STICKY";

pub fn sticky_on() -> bool {
    std::env::var(STICKY_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// Off unless `LAMP_FACE_FOLLOW_NEAR_NEW_ID=on` on lamp-eyes (and
/// [`STICKY_ENVIRONMENT`] on): a new passing id whose box centre is within
/// [`JUMP_SHARE`] of the held face's last box width from it, the only near
/// face, while the sitter check says the sitter is not standing up, becomes
/// the followed id ([`Held::follow_near`]). Row 5 on lamp-06c1 (20 Nov):
/// the detector lost a covered face for 0.2 to 3 s at a time and each return
/// was a new id, and T3's "a new id clears" let the held name go (legs E and
/// H). On in the product by the owner's call on #7933 (20 Nov). With
/// [`SESSION_PERSON_ENVIRONMENT`] on, it follows only within [`FOLLOW_GAP`]
/// of the held face's last sighting.
pub const FOLLOW_NEAR_NEW_ID_ENVIRONMENT: &str = "LAMP_FACE_FOLLOW_NEAR_NEW_ID";

pub fn follow_near_new_id_on() -> bool {
    std::env::var(FOLLOW_NEAR_NEW_ID_ENVIRONMENT)
        .ok()
        .as_deref()
        == Some("on")
}

/// Off unless `LAMP_SESSION_PERSON=on` on lamp-eyes (the voice reads the
/// same switch for its session person): a new near id follows the held face
/// ([`Held::follow_near`]) only within [`FOLLOW_GAP`] of its last sighting,
/// so a new face sitting down in the held person's place later is not taken
/// for them (the memory owner's choice "B with 5s", 23 Nov). Off, any gap
/// within the sticky hold follows, as before.
pub const SESSION_PERSON_ENVIRONMENT: &str = "LAMP_SESSION_PERSON";

pub fn session_person_on() -> bool {
    std::env::var(SESSION_PERSON_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// With [`SESSION_PERSON_ENVIRONMENT`], the longest gap since the last look
/// that saw the held face ([`Held::saw_near_at`], or its last recognition,
/// [`Held::seen_theirs`], if later) over which a new
/// near id still follows it ([`Held::follow_near`]). Row 5 on lamp-06c1
/// (20 Nov): the detector lost a covered face for 0.2 to 3 s at a time; 5 s
/// is that and a margin (the memory owner's choice "B with 5s", 23 Nov).
pub const FOLLOW_GAP: Duration = Duration::from_secs(5);

/// Off unless `LAMP_FACE_TAKEOVER_SCORE=on` on lamp-eyes (and
/// [`STICKY_ENVIRONMENT`] on): another enrolled person's look on the held
/// face counts toward T4's two only when the near face's detector score is
/// at least [`TAKEOVER_SCORE`] ([`takeover_uncounted`]). Row 5 on lamp-06c1
/// (20 Nov): a covered face scored 0.60 to 0.81 and matched another enrolled
/// person at 0.34 to 0.50; a real swap (leg F) scored 0.85 to 0.89. A new
/// cap, off in the product until the owner rules on it.
pub const TAKEOVER_SCORE_ENVIRONMENT: &str = "LAMP_FACE_TAKEOVER_SCORE";

pub fn takeover_score_on() -> bool {
    std::env::var(TAKEOVER_SCORE_ENVIRONMENT).ok().as_deref() == Some("on")
}

/// With [`TAKEOVER_SCORE_ENVIRONMENT`], the detector score a takeover look
/// needs: `still::PERSON_SCORE` (0.8, "scored this high, is a person's"),
/// reused as a cap. The margin is thin: one covered print in row 5 scored
/// 0.81.
pub const TAKEOVER_SCORE: f32 = crate::still::PERSON_SCORE;

/// With [`STICKY_ENVIRONMENT`], how long a held name lasts with nobody near
/// since their face was last seen on its id (a match, or a look of it,
/// printed or not, [`Held::seen_theirs`]). The voice's
/// `known_faces::GONE_AFTER`, 30 s: the plan's T3.
pub const STICKY_HOLD: Duration = Duration::from_secs(30);

/// With [`STICKY_ENVIRONMENT`], another enrolled person's print on the held
/// face keeps the one held; a second within this long, each over
/// [`SAME_PERSON`] and over the held person's likeness, takes the name
/// ([`Takeover`], the plan's T4).
pub const TAKEOVER_WITHIN: Duration = Duration::from_secs(4);

/// With [`STICKY_ENVIRONMENT`], someone matched within this long is matched
/// again at [`REMATCH_LIKENESS`] ([`Recent`], the plan's T7).
pub const REMATCH_WITHIN: Duration = Duration::from_secs(10 * 60);

/// With [`STICKY_ENVIRONMENT`], the bar a print must reach to match again
/// someone matched within [`REMATCH_WITHIN`], when no other enrolled person
/// scores higher: [`HOLD_LIKENESS`] (0.30), under [`SAME_PERSON`] (0.363).
/// The plan's T7 test: 0.32 after a recent match counts. Provisional: T0's
/// recognition lines (best and second-best likeness) are to tune it.
pub const REMATCH_LIKENESS: f32 = HOLD_LIKENESS;

/// Whether the known person is held through a short miss: with either
/// switch on.
pub fn hold_on(full_crop: bool, known_hold: bool) -> bool {
    full_crop || known_hold
}

/// With the hold on ([`FULL_CROP_ENVIRONMENT`] or [`KNOWN_HOLD_ENVIRONMENT`]),
/// a known person stays known through
/// checks that find nobody for this long after they last matched: one
/// missed check (they come every [`RECOGNISE_EVERY`]) keeps them, a second
/// lets them go. On lamp-4ace the same face scored either side of
/// [`SAME_PERSON`] look to look, and each miss took their name away.
pub const KNOWN_HOLD: Duration = Duration::from_secs(4);

/// Within the hold, a printed near face that matched nobody keeps the held
/// name only if it is at least this alike to that person's own prints. The
/// reviewers on #3285: the same person's flicker sat at 0.34 to 0.36 against
/// [`SAME_PERSON`] (0.363), and a stranger scores lower; 0.30 keeps that
/// flicker with some room and lets anyone further off go. To be tuned from
/// the journal's score line.
pub const HOLD_LIKENESS: f32 = 0.30;

/// When the known person last matched, to hold them through a short miss.
/// Off, nobody is ever held: each miss lets go, as before.
#[derive(Debug)]
pub struct Held {
    on: bool,
    matched_at: Option<Instant>,
    /// The near face's passing id at that match, while speaking is judged.
    matched_id: Option<String>,
    /// A new passing id that follows the matched one carries the hold
    /// ([`Held::follow`]): with `LAMP_FACE_KNOWN_HOLD=on` and
    /// `LAMP_FACE_REFOUND=on` only (#4885).
    follows: bool,
    /// The new passing id this check found following the match's, until a
    /// print of it passes [`HOLD_LIKENESS`] ([`Held::carry`]).
    pending: Option<String>,
    /// Whether the match's passing id has been in every look since the
    /// match or its carry, but for up to [`UNBROKEN_MISSES`] looks in a row
    /// that found no face ([`Held::looked`]): only then does a check with an
    /// unprinted near face keep them ([`Held::keeps_unprinted`]; one with
    /// nobody near needs only [`KNOWN_HOLD`]). A longer gap, as when
    /// they get up and someone sits into their place and inherits the id
    /// from the box overlap, or a look with a face but not their id, ends it
    /// (the Reviewer-lead's HOLD on #5546), until a print reads their face
    /// again ([`Held::printed`]).
    unbroken: bool,
    /// Looks in a row without the match's id, none of them with a near face.
    missed: u8,
    /// Whether a look since the last check lacked the match's id: the next
    /// print must then read the same face ([`Held::printed`]).
    gapped: bool,
    /// The eyes' own print of the held face: from the check that matched
    /// them ([`Held::matched_print`]) or a later one [`Held::printed`] read
    /// as theirs, never from a print only [`HOLD_LIKENESS`] alike, so a face
    /// held once on that bar never becomes the reference (the
    /// Reviewer-lead's P2 on #5546). In memory only, gone with
    /// [`Held::let_go`].
    last_print: Option<Vec<f32>>,
    /// `LAMP_FACE_KNOWN_UNSURE=on` ([`Held::unsure_holds`]).
    unsure_on: bool,
    /// `LAMP_FACE_KNOWN_ON_ID=on` ([`Held::holds_on_id`]).
    on_id: bool,
    /// Held unsure since a check with no print ([`Unprinted::Unsure`]),
    /// until a print decides: a match, a held print, or a let-go.
    unsure: bool,
    /// `LAMP_FACE_STICKY=on` ([`Held::sticky`]).
    sticky: bool,
    /// When a print last read the held face as theirs: the last match. With
    /// [`Held::sticky`], [`STICKY_HOLD`] is counted from it.
    kept_at: Option<Instant>,
    /// `LAMP_FACE_FOLLOW_NEAR_NEW_ID=on` ([`Held::follows_near`]).
    near_follow: bool,
    /// [`Held::follows_within_gap`]: a follow only within [`FOLLOW_GAP`].
    follow_gap: bool,
    /// The held face's last box on its own or followed id: its centre across
    /// and its width, in pixels ([`Held::saw_near`]). In memory only, gone
    /// with [`Held::let_go`].
    held_box: Option<(f32, f32)>,
    /// When a look last saw the held face on its own or followed id
    /// ([`Held::saw_near_at`]): [`FOLLOW_GAP`] counts from it.
    box_seen_at: Option<Instant>,
    /// [`HOLD_LIKENESS`] and [`STICKY_HOLD`], unless the replay's tuning
    /// sets others ([`Held::holds_at`], [`Held::sticky_for`]).
    hold_likeness: f32,
    sticky_hold: Duration,
}

/// What a check with no print does with the one known ([`Held::unprinted`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unprinted {
    /// Kept, as they were.
    Sure,
    /// Kept, with no print read as theirs since a gap: the voice waits for
    /// a print before it ties a line to them (#5738).
    Unsure,
    /// Let go.
    LetGo,
}

/// The looks in a row that may find no face at all while [`Held::unbroken`]
/// lasts: a detector's flicker. On lamp-52e6 (#5546) the known person's
/// face was found in 93% of looks, one look in about 14 missing it, and each
/// such miss ended the hold, so it never covered a recognition miss. Two
/// looks (0.2 s at a look every 0.1 s) is under the 5 looks (0.5 s) of
/// nobody before someone sits into the known place in
/// `swap_into_known_place`, which still ends it.
pub const UNBROKEN_MISSES: u8 = 2;

impl Held {
    pub fn new(on: bool) -> Self {
        Self {
            on,
            matched_at: None,
            matched_id: None,
            follows: false,
            pending: None,
            unbroken: false,
            missed: 0,
            gapped: false,
            last_print: None,
            unsure_on: false,
            unsure: false,
            on_id: false,
            sticky: false,
            kept_at: None,
            near_follow: false,
            follow_gap: false,
            held_box: None,
            box_seen_at: None,
            hold_likeness: HOLD_LIKENESS,
            sticky_hold: STICKY_HOLD,
        }
    }

    /// The likeness that still keeps the one known through a miss, for the
    /// replay's tuning; [`HOLD_LIKENESS`] otherwise.
    pub fn holds_at(mut self, likeness: f32) -> Self {
        self.hold_likeness = likeness;
        self
    }

    /// How long the sticky hold lasts from the held face's last sighting,
    /// for the replay's tuning; [`STICKY_HOLD`] otherwise.
    pub fn sticky_for(mut self, hold: Duration) -> Self {
        self.sticky_hold = hold;
        self
    }

    /// With `on` (`LAMP_FACE_FOLLOW_NEAR_NEW_ID`) and [`Held::sticky`], a
    /// new id near the held face's last box may follow it
    /// ([`Held::follow_near`]).
    pub fn follows_near(mut self, on: bool) -> Self {
        self.near_follow = on;
        self
    }

    /// With `on` (`LAMP_SESSION_PERSON`), [`Held::follow_near`] follows a new
    /// id only within [`FOLLOW_GAP`] of the held face's last sighting.
    pub fn follows_within_gap(mut self, on: bool) -> Self {
        self.follow_gap = on;
        self
    }

    /// A look's near face, on passing id `id`, its box centre across `x` and
    /// width `width` in pixels: on the held face's own or followed id, kept
    /// as the held face's last box ([`Held::follow_near`]).
    pub fn saw_near(&mut self, id: Option<&str>, x: f32, width: f32) {
        if self.holding() && id.is_some() && self.on_held_face(id) {
            self.held_box = Some((x, width));
        }
    }

    /// [`Held::saw_near`] by a look at `now` (every `LOOK_EVERY`, 250 ms):
    /// a look that saw the held face on its own or followed id is also when
    /// [`FOLLOW_GAP`] counts from (El's P2 on #8401: a recognition check,
    /// every 2 s, is too seldom to count a 5 s gap from).
    pub fn saw_near_at(&mut self, now: Instant, id: Option<&str>, x: f32, width: f32) {
        if self.holding() && id.is_some() && self.on_held_face(id) {
            self.held_box = Some((x, width));
            self.box_seen_at = Some(self.box_seen_at.map_or(now, |at| at.max(now)));
        }
    }

    /// Whether a look saw the held face, on its own or followed id, within
    /// `within` of `now` ([`Held::saw_near_at`]).
    pub fn seen_within(&self, now: Instant, within: Duration) -> bool {
        self.box_seen_at
            .is_some_and(|at| now.saturating_duration_since(at) <= within)
    }

    /// When the held face was last seen: the later of its last recognition
    /// ([`Held::seen_theirs`]) and the last look that saw it
    /// ([`Held::saw_near_at`]).
    fn last_seen(&self) -> Option<Instant> {
        match (self.kept_at, self.box_seen_at) {
            (Some(kept), Some(look)) => Some(kept.max(look)),
            (kept, look) => kept.or(look),
        }
    }

    /// With [`Held::follows_near`] and [`Held::sticky`], within the sticky
    /// hold: the near face `near` (its passing id, box centre across and
    /// width), the only near face (`near_faces` one), is a new id whose
    /// centre is within [`JUMP_SHARE`] of the held face's last box width
    /// from that box's centre, and the sitter check says the sitter is not
    /// standing up (`not_standing_up`, `activity::Judge::not_standing_up`):
    /// it becomes the followed id, so T3 does not let go on it. A detector
    /// that loses a covered face and finds it again in the same place gives
    /// it a new id each time (row 5 on lamp-06c1, 20 Nov). Whether it follows.
    pub fn follow_near(
        &mut self,
        now: Instant,
        near: Option<(&str, f32, f32)>,
        near_faces: usize,
        not_standing_up: bool,
    ) -> bool {
        let Some((id, x, _)) = near else {
            return false;
        };
        let follows = self.near_follow
            && self.is_sticky()
            && self.keeps_face(now)
            && near_faces == 1
            && not_standing_up
            && !self.on_held_face(Some(id))
            && (!self.follow_gap
                || self
                    .last_seen()
                    .is_some_and(|at| now.saturating_duration_since(at) <= FOLLOW_GAP))
            && self.held_box.is_some_and(|(held_x, held_width)| {
                (x - held_x).abs() <= JUMP_SHARE * held_width.max(1.0)
            });
        if follows {
            self.pending = Some(id.to_owned());
        }
        follows
    }

    /// With `on` (`LAMP_FACE_STICKY`), the name holds through any print or
    /// none on the held face's own or followed id, and through nobody near
    /// up to [`STICKY_HOLD`] ([`Held::keeps_print`], [`Held::keeps_unprinted`]).
    pub fn sticky(mut self, on: bool) -> Self {
        self.sticky = on;
        self
    }

    /// Whether [`Held::sticky`] is on, with the hold.
    pub fn is_sticky(&self) -> bool {
        self.on && self.sticky
    }

    /// With [`Held::sticky`], whether their face was seen on its id within
    /// [`STICKY_HOLD`] ([`Held::seen_theirs`]); without it, [`Held::keeps`].
    pub fn keeps_face(&self, now: Instant) -> bool {
        if !self.is_sticky() {
            return self.keeps(now);
        }
        self.kept_at
            .is_some_and(|at| now.saturating_duration_since(at) < self.sticky_hold)
    }

    /// With [`Held::sticky`], their face was seen at `now` on its own or
    /// followed id (a print kept them, or a check with no print found it
    /// there): [`STICKY_HOLD`] counts from here. Off, nothing.
    pub fn seen_theirs(&mut self, now: Instant) {
        if self.is_sticky() && self.holding() {
            self.kept_at = Some(now);
        }
    }

    /// With [`Held::sticky`], whether the near face's passing id `id` is the
    /// held face's: the match's id, or the new id that follows it
    /// ([`Held::follow`]). With no id at the match, any face is (the eyes
    /// can't tell it from a new one). The plan's T3: only a new id clears.
    pub fn on_held_face(&self, id: Option<&str>) -> bool {
        match self.matched_id.as_deref() {
            None => true,
            Some(matched) => id == Some(matched) || (id.is_some() && id == self.pending.as_deref()),
        }
    }

    /// With `on` (`LAMP_FACE_KNOWN_ON_ID`), a print under [`HOLD_LIKENESS`]
    /// on the match's unbroken passing id keeps the hold
    /// ([`Held::keeps_print`], #7424).
    pub fn holds_on_id(mut self, on: bool) -> Self {
        self.on_id = on;
        self
    }

    /// With `on` (`LAMP_FACE_KNOWN_UNSURE`), a check with no print holds
    /// unsure where it would let go or hold with nobody near
    /// ([`Held::unprinted`]).
    pub fn unsure_holds(mut self, on: bool) -> Self {
        self.unsure_on = on;
        self
    }

    /// Whether the hold is unsure, waiting for a print ([`Unprinted::Unsure`]).
    pub fn unsure(&self) -> bool {
        self.unsure
    }

    /// A print kept the one known ([`Held::keeps_print`]): sure again.
    pub fn printed_theirs(&mut self) {
        self.unsure = false;
    }

    /// A check with no print, `near` whether a near face was seen and `id`
    /// its passing id. Off, [`Held::keeps_unprinted`]'s rule: sure or let
    /// go. On, within [`KNOWN_HOLD`]: sure only while that rule's near
    /// face holds (their id unbroken) and nothing has been unsure since the
    /// last print; nobody near, or any other near face, holds unsure, so a
    /// near face of theirs after a gap is not let go before a print reads
    /// it, and no line is theirs on the hold alone (#5738).
    pub fn unprinted(&mut self, now: Instant, near: bool, id: Option<&str>) -> Unprinted {
        if !self.unsure_on {
            return if self.keeps_unprinted(now, near, id) {
                Unprinted::Sure
            } else {
                Unprinted::LetGo
            };
        }
        if !self.keeps(now) && (!self.is_sticky() || !self.keeps_unprinted(now, near, id)) {
            return Unprinted::LetGo;
        }
        if !self.unsure && near && self.keeps_unprinted(now, near, id) {
            return Unprinted::Sure;
        }
        self.unsure = true;
        Unprinted::Unsure
    }

    /// With `follows` (`bus_out::follows_from_environment`), a followed id
    /// carries the hold ([`Held::follow`]).
    pub fn following(mut self, follows: bool) -> Self {
        self.follows = follows;
        self
    }

    /// The near face `near` is a new passing id that follows `followed`, the
    /// id the held match had (`bus_out::Ids::followed`): within the hold, and
    /// with `near_faces` one, `near` may carry the hold, but only through a
    /// print of it: [`Held::keeps_print`] then takes it as the match's id at
    /// [`HOLD_LIKENESS`], and [`Held::carry`] makes it so. Unprinted, it is
    /// another id ([`Held::keeps_unprinted`] lets go), so the one known's name
    /// never goes on an id no print has shown is theirs (the Reviewer-lead's
    /// P2 on #4917). Two near faces never follow (#4885). Whether it follows.
    pub fn follow(
        &mut self,
        now: Instant,
        near: Option<&str>,
        followed: Option<&str>,
        near_faces: usize,
    ) -> bool {
        let follows = self.follows
            && self.keeps_face(now)
            && near_faces == 1
            && followed.is_some()
            && self.matched_id.as_deref() == followed;
        self.pending = near.filter(|_| follows).map(str::to_owned);
        self.pending.is_some()
    }

    /// A held check whose print of `id` passed: if `id` is the followed id
    /// ([`Held::follow`]), it becomes the match's id, and the known face is
    /// to be rewritten to it. Whether it did.
    pub fn carry(&mut self, id: Option<&str>) -> bool {
        let carried = id.is_some() && self.pending.as_deref() == id;
        if carried {
            self.matched_id = self.pending.take();
            self.unbroken = true;
            self.missed = 0;
        }
        carried
    }

    pub fn on(&self) -> bool {
        self.on
    }

    /// A check matched someone, whose near face had this passing id and was
    /// printed `print`: the reference a gap's return is read against
    /// ([`Held::printed`]).
    pub fn matched_print(&mut self, now: Instant, id: Option<String>, print: &[f32]) {
        self.matched(now, id);
        self.last_print = Some(print.to_vec());
    }

    /// A check matched someone, whose near face had this passing id, with
    /// no print to keep as the reference.
    pub fn matched(&mut self, now: Instant, id: Option<String>) {
        self.last_print = None;
        self.matched_at = Some(now);
        self.kept_at = Some(now);
        self.unbroken = id.is_some();
        self.missed = 0;
        self.gapped = false;
        self.matched_id = id;
        self.pending = None;
        self.unsure = false;
    }

    /// One look: whether each passing id is in it (`in_view`), and whether
    /// it found any near face (`anyone`, [`NEAR_ENOUGH`] tall: a far or
    /// flicker face is no one, #5546). A look without the match's id ends
    /// [`Held::unbroken`] if it found a near face, or if it is past
    /// [`UNBROKEN_MISSES`] looks in a row that found none; either way a
    /// printed check must then read their face ([`Held::printed`]), while an
    /// unprinted one keeps them only within that face-less bound.
    pub fn looked(&mut self, in_view: impl FnOnce(&str) -> bool, anyone: bool) {
        // With no passing id at the match there is nothing to miss.
        let Some(matched) = self.matched_id.as_deref() else {
            return;
        };
        if in_view(matched) {
            self.missed = 0;
            return;
        }
        self.gapped = true;
        self.missed = self.missed.saturating_add(1);
        if anyone || self.missed > UNBROKEN_MISSES {
            self.unbroken = false;
        }
    }

    /// The likeness [`Held::printed`] reads for this print: to the last
    /// print, only after a gap; `None` otherwise ([`decision_likenesses`]).
    pub fn gap_likeness(&self, print: &[f32]) -> Option<f32> {
        self.last_print
            .as_deref()
            .filter(|_| self.gapped)
            .map(|last| likeness(last, print))
    }

    /// A check printed the near face (`print`, passing id `id`), before it
    /// is judged. After a look without the match's id ([`Held::looked`]),
    /// the face alone decides, never its box or id: at least [`SAME_PERSON`]
    /// to the print read at the last check (the eyes' own print of the held
    /// face, not the kept ones, which their face scores under at times), it
    /// is them, on their id again or on a new one, which the next held print
    /// carries ([`Held::carry`]); under it, someone else, let go at this
    /// check. With no print, the gap stays as [`Held::looked`] left it
    /// (#5546). A print read as theirs becomes the reference. After a gap,
    /// the likeness to the reference (`None` with none) and whether it was
    /// read as the same face, for the journal; else `None`.
    pub fn printed(&mut self, print: &[f32], id: Option<&str>) -> Option<(Option<f32>, bool)> {
        if !self.gapped {
            return None;
        }
        self.gapped = false;
        let alike = self.last_print.as_deref().map(|last| likeness(last, print));
        let same = alike.is_some_and(|alike| alike >= SAME_PERSON);
        match (same, self.matched_id.as_deref()) {
            (true, Some(matched)) if id == Some(matched) => {
                self.unbroken = true;
                self.missed = 0;
            }
            (true, Some(_)) => self.pending = id.map(str::to_owned),
            (true, None) => {}
            // With `LAMP_FACE_STICKY`, an unknown print on the held face's
            // own or followed id never drops them (the plan's T3): only a new
            // id does.
            (false, _) if self.is_sticky() => {}
            (false, _) => {
                self.unbroken = false;
                self.pending = None;
            }
        }
        if same {
            self.last_print = Some(print.to_vec());
        }
        Some((alike, same))
    }

    /// Whether a check that found nobody keeps the one known: only within
    /// [`KNOWN_HOLD`] of their last match.
    ///
    /// With [`Held::sticky`], counted from the last print read as theirs (the
    /// last match).
    pub fn keeps(&self, now: Instant) -> bool {
        let since = if self.sticky {
            self.kept_at
        } else {
            self.matched_at
        };
        self.on && since.is_some_and(|at| now.saturating_duration_since(at) < KNOWN_HOLD)
    }

    /// Whether a check that printed a near face matching nobody keeps the
    /// one known: within the hold, only while that face is still at least
    /// [`HOLD_LIKENESS`] to the held person's prints (`likeness`, `None` if
    /// they are no longer kept) and, when the match had a passing id, has
    /// the same one while it has been in every look since ([`Held::looked`]:
    /// a close family face sitting into their place after a gap inherits
    /// it, the Reviewer-lead's HOLD at 180cc84ebb) or a print has read the
    /// same face since ([`Held::printed`]), or the one that follows
    /// it ([`Held::follow`]). A stranger sitting down is let go at once.
    ///
    /// With [`Held::holds_on_id`], a print under [`HOLD_LIKENESS`] keeps
    /// them too while it is on the match's own id, unbroken: a poor print
    /// of a face never out of view, not a stranger, who comes on another id
    /// or after a gap (#7424). Never a followed id, never a person no longer
    /// kept.
    ///
    /// With [`Held::sticky`], any print on the held face's own or followed
    /// id keeps them, whatever its likeness, within [`STICKY_HOLD`]: an
    /// unknown print on the same followed face never drops a known person
    /// (the plan's T3, the owner's call on #7933, 20 Nov 01:55). A print on
    /// a new id lets go.
    pub fn keeps_print(&self, now: Instant, likeness: Option<f32>, id: Option<&str>) -> bool {
        if self.is_sticky() {
            return self.keeps_face(now) && self.on_held_face(id);
        }
        let on_their_id = self.on_id
            && self.unbroken
            && self
                .matched_id
                .as_deref()
                .is_some_and(|matched| id == Some(matched));
        let holds = |likeness: f32| likeness >= self.hold_likeness || on_their_id;
        self.keeps(now)
            && likeness.is_some_and(holds)
            && self.matched_id.as_deref().is_none_or(|matched| {
                (id == Some(matched) && self.unbroken)
                    || (id.is_some() && id == self.pending.as_deref())
            })
    }

    /// With [`Held::sticky`], within the sticky hold ([`Held::keeps_face`]):
    /// a print that matched nobody at the real bar (`matched` false: no
    /// match, no photo's face) on the near face `near` (its passing id and box centre across, in
    /// pixels), a new id ([`Held::on_held_face`] false) whose centre is more
    /// than [`JUMP_SHARE`] of the held face's last box width from that box's
    /// centre ([`Held::saw_near`]), counts as nobody near at the held place:
    /// the name stays, and the caller renews nothing ([`Held::seen_theirs`]
    /// is not called, so [`STICKY_HOLD`] still counts from the last sighting
    /// of the held face), follows nothing and carries nothing. On lamp-06c1
    /// (row 5, 20 Nov) a covered held face left the detector and a second
    /// small face far across the frame became the only near one, on a new
    /// id, and the name let go. A new id within [`JUMP_SHARE`] goes through
    /// [`Held::follow_near`] or lets go, as before; with no held box, no
    /// passing id, or sticky off, never. The owner's call on #7933, 20 Nov.
    pub fn keeps_away(&self, now: Instant, matched: bool, near: Option<(&str, f32)>) -> bool {
        let Some((id, x)) = near else {
            return false;
        };
        !matched
            && self.is_sticky()
            && self.holding()
            && self.keeps_face(now)
            && !self.on_held_face(Some(id))
            && self.held_box.is_some_and(|(held_x, held_width)| {
                (x - held_x).abs() > JUMP_SHARE * held_width.max(1.0)
            })
    }

    /// The journal line for [`Held::keeps_away`], the near face's box centre
    /// across `x` and the held face's last, in pixels: numbers only, never a
    /// name.
    pub fn away_told(&self, x: f32) -> String {
        let held_x = self
            .held_box
            .map_or_else(|| "none".to_owned(), |(held_x, _)| format!("{held_x:.0}"));
        format!(
            "lamp-eyes: a new unknown face away from the one held (across {x:.0} px, the one held last at {held_x} px): not at their place, the one held stays (sticky T3) until {} s from their last sighting",
            self.sticky_hold.as_secs()
        )
    }

    /// Whether a check with no print keeps the one known: within the hold,
    /// if no near face was seen (`near`), however long the looks before it
    /// found no face (a screen blank, #5546 on lamp-52e6), as no name goes
    /// on anyone; or if the near face seen but not printed (turned, too
    /// small) has the match's passing id and that id has been in every look
    /// since ([`Held::looked`]). Another face, one with no id to tell it by,
    /// or an id that left the view (someone else may have sat into it) lets
    /// them go at once, as with the hold off.
    ///
    /// With [`Held::sticky`], nobody near, or a near face on their own or
    /// followed id ([`Held::on_held_face`]), with no print, keeps them while
    /// their face was seen within [`STICKY_HOLD`] ([`Held::keeps_face`]); a
    /// new id lets go.
    pub fn keeps_unprinted(&self, now: Instant, near: bool, id: Option<&str>) -> bool {
        if self.is_sticky() {
            // Nobody near (covered, turned out of the detector's reach): the
            // name stays, marked held, up to 30 s (the plan's T3).
            return self.keeps_face(now) && (!near || self.on_held_face(id));
        }
        self.keeps(now)
            && (!near
                || (self.unbroken
                    && self
                        .matched_id
                        .as_deref()
                        .is_some_and(|matched| id == Some(matched))))
    }

    /// Let go at once: the camera closed, or the check let them go.
    pub fn let_go(&mut self) {
        self.unbroken = false;
        self.missed = 0;
        self.gapped = false;
        self.last_print = None;
        self.matched_at = None;
        self.kept_at = None;
        self.matched_id = None;
        self.pending = None;
        self.unsure = false;
        self.held_box = None;
        self.box_seen_at = None;
    }

    /// Whether anyone is held now (a match not let go since).
    pub fn holding(&self) -> bool {
        self.matched_at.is_some()
    }
}

/// With `LAMP_FACE_STICKY`, the first of two looks another enrolled person
/// needs to take the name from the one held (T4): kept in memory only, gone
/// with [`Takeover::reset`]. The first look keeps the one held
/// ([`sticky_look`]).
#[derive(Debug, Default)]
pub struct Takeover {
    first: Option<(String, Instant)>,
}

impl Takeover {
    /// A check at `now` matched `found` (over [`SAME_PERSON`], at
    /// `found_likeness`) while someone else is held, whose own likeness to
    /// this print is `held_likeness` (`None`: no longer kept). Whether
    /// `found` takes the name now: on the second such look of the same
    /// person within [`TAKEOVER_WITHIN`], each over the held person's
    /// likeness. A look not over it starts nothing. A held person no longer
    /// kept is taken at once.
    pub fn look(
        &mut self,
        now: Instant,
        found: &str,
        found_likeness: f32,
        held_likeness: Option<f32>,
    ) -> bool {
        let Some(held) = held_likeness else {
            self.first = None;
            return true;
        };
        if found_likeness <= held {
            self.first = None;
            return false;
        }
        match self.first.take() {
            Some((first, at))
                if same_name(&first, found)
                    && now.saturating_duration_since(at) <= TAKEOVER_WITHIN =>
            {
                true
            }
            _ => {
                self.first = Some((found.to_owned(), now));
                false
            }
        }
    }

    /// The held person matched again, or let go: no look is pending.
    pub fn reset(&mut self) {
        self.first = None;
    }

    /// Whether a first look is pending, for tests and the journal.
    pub fn pending(&self) -> bool {
        self.first.is_some()
    }
}

/// With `LAMP_FACE_STICKY`, what a check's match does while a name is held
/// ([`sticky_look`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StickyLook {
    /// As without the rule: the match (or nobody) is named.
    AsFound,
    /// Another enrolled person's first look on the held face: the one held
    /// stays, as a held check keeps them.
    KeepsHeld,
    /// Their second look within [`TAKEOVER_WITHIN`]: they take the name.
    SecondLook,
    /// Another enrolled person on the held face, on a look that does not
    /// count toward the two ([`takeover_uncounted`]): the one held stays and
    /// no first look is started or spent.
    NotALook(Uncounted),
}

/// Why another enrolled person's look on the held face does not count
/// toward T4's two ([`takeover_uncounted`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uncounted {
    /// A T7 rematch at the lower bar: a rematch never takes a name (row 5 on
    /// lamp-06c1, 20 Nov: a covered face rematched another enrolled person).
    Rematch,
    /// With [`TAKEOVER_SCORE_ENVIRONMENT`], the near face's detector score
    /// was under [`TAKEOVER_SCORE`].
    Score,
}

/// Whether a takeover look does not count: a T7 rematch never does
/// (`rematched`); with `score_on` (`LAMP_FACE_TAKEOVER_SCORE`), neither does
/// one whose near face's detector score is under [`TAKEOVER_SCORE`] or
/// unknown.
pub fn takeover_uncounted(
    rematched: bool,
    score: Option<f32>,
    score_on: bool,
) -> Option<Uncounted> {
    if rematched {
        Some(Uncounted::Rematch)
    } else if score_on && score.is_none_or(|score| score < TAKEOVER_SCORE) {
        Some(Uncounted::Score)
    } else {
        None
    }
}

/// What the known hold's gap line says of a check's print after a gap
/// ([`Held::printed`]): `same`, the print read the held face as theirs;
/// `held`, the check kept the name; `followed`, on a new id that now follows
/// the held face's ([`Held::carry`]). Row 5 on lamp-06c1 (20 Nov) logged
/// "kept on its id" on checks that let the name go.
///
/// `matched`, the check's print matched someone at the real bar (a match or
/// a photo's face): "matched", never "let go" (a 0.726 match to the held set
/// on lamp-06c1 at 1795163856.5 printed "let go"). `away`, held on a new
/// unknown face away from the held face's box ([`Held::keeps_away`]).
pub fn gap_told(same: bool, held: bool, followed: bool, matched: bool, away: bool) -> &'static str {
    match (same, held, followed) {
        (true, ..) => "same face",
        (false, true, _) if away => {
            "not read as theirs, a new unknown face away from the one held: the one held stays (sticky T3)"
        }
        (false, true, true) => {
            "not read as theirs, followed: the new id near the held face's box keeps the name (sticky)"
        }
        (false, true, false) => "not read as theirs, kept on its id (sticky)",
        (false, false, _) if matched => "matched",
        (false, false, _) => "let go",
    }
}

/// With `LAMP_FACE_STICKY` (the plan's T4, the owner's call on #7933, 20 Nov
/// 01:55, overruling the 22:14 ruling that dropped the held name on the
/// first look), a check's match `found` (name, likeness) at `now`, on the
/// near face's passing id `id`, while `held_name` is held. Another enrolled
/// person on the held face ([`Held::on_held_face`]) takes the name only on
/// a second look within [`TAKEOVER_WITHIN`], each over the held person's
/// likeness `held_likeness` (`None`: no longer kept, taken at once); one
/// stray print keeps the one held. On a new id the held name is cleared by
/// T3 anyway, so the match is named as found. A look that does not count
/// (`uncounted`, [`takeover_uncounted`]) keeps the one held and leaves any
/// first look as it was.
#[allow(clippy::too_many_arguments)]
pub fn sticky_look(
    held: &Held,
    takeover: &mut Takeover,
    now: Instant,
    held_name: Option<&str>,
    found: Option<(&str, f32)>,
    held_likeness: Option<f32>,
    id: Option<&str>,
    uncounted: Option<Uncounted>,
) -> StickyLook {
    let (Some((found, found_likeness)), Some(held_name)) = (found, held_name) else {
        return StickyLook::AsFound;
    };
    if !held.is_sticky() || !held.keeps_face(now) {
        return StickyLook::AsFound;
    }
    if same_name(found, held_name) || !held.on_held_face(id) {
        takeover.reset();
        return StickyLook::AsFound;
    }
    if let Some(uncounted) = uncounted {
        return StickyLook::NotALook(uncounted);
    }
    if takeover.look(now, found, found_likeness, held_likeness) {
        StickyLook::SecondLook
    } else {
        StickyLook::KeepsHeld
    }
}

/// With `LAMP_FACE_STICKY`, who was last matched over [`SAME_PERSON`] and
/// when (the plan's T7): kept in memory only, never written. A print that
/// matches nobody is matched to them again at [`REMATCH_LIKENESS`] within
/// [`REMATCH_WITHIN`], when nobody else scores higher ([`Recent::rematch`]).
#[derive(Debug, Default)]
pub struct Recent {
    last: Option<(String, Instant)>,
}

impl Recent {
    /// `name` matched over [`SAME_PERSON`] at `now`. A match again at the
    /// lower bar never renews it.
    pub fn matched(&mut self, name: &str, now: Instant) {
        self.last = Some((name.to_owned(), now));
    }

    /// Forget whoever it was.
    pub fn clear(&mut self) {
        self.last = None;
    }

    /// The person matched within [`REMATCH_WITHIN`] of `now`, and this
    /// print's likeness to them, if it reaches [`REMATCH_LIKENESS`] and the
    /// best likeness to anyone (`best`) is not higher. `likeness_to` gives a
    /// person's likeness to the print, `None` when they are no longer kept.
    pub fn rematch(
        &self,
        now: Instant,
        likeness_to: impl FnOnce(&str) -> Option<f32>,
        best: Option<f32>,
    ) -> Option<(String, f32)> {
        self.rematch_at(now, likeness_to, best, REMATCH_LIKENESS)
    }

    /// [`Recent::rematch`] at another bar than [`REMATCH_LIKENESS`] (the
    /// replay's tuning, `identity::Bars`).
    pub fn rematch_at(
        &self,
        now: Instant,
        likeness_to: impl FnOnce(&str) -> Option<f32>,
        best: Option<f32>,
        bar: f32,
    ) -> Option<(String, f32)> {
        let (name, at) = self.last.as_ref()?;
        if now.saturating_duration_since(*at) > REMATCH_WITHIN {
            return None;
        }
        let likeness = likeness_to(name)?;
        (likeness >= bar && best.is_none_or(|best| best <= likeness))
            .then(|| (name.clone(), likeness))
    }
}

/// What a T7 rematch ([`Recent::rematch`]) does while `held_name` is held
/// ([`held_rematch`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Rematch {
    /// Matched again at the lower bar, as T7 does: the one held themself, or
    /// with nobody held, whoever matched recently.
    Taken(String, f32),
    /// Another than the one held, at this likeness: not taken. Not a match,
    /// not a takeover look, and no let-go by itself; another person still
    /// needs T4's two looks at [`SAME_PERSON`] (the owner's call on #7933,
    /// 20 Nov, after leg 1b on lamp-06c1 switched the held name on a rematch).
    Refused(f32),
}

/// While someone is held (`held_name`), T7's lower bar may only match the
/// one held again: a rematch `rematch` of anyone else is
/// [`Rematch::Refused`]. With nobody held, T7 as it was.
pub fn held_rematch(rematch: Option<(String, f32)>, held_name: Option<&str>) -> Option<Rematch> {
    let (name, likeness) = rematch?;
    match held_name {
        Some(held) if !same_name(held, &name) => Some(Rematch::Refused(likeness)),
        _ => Some(Rematch::Taken(name, likeness)),
    }
}

/// The journal's line for a [`Rematch::Refused`] at `likeness`, `held`
/// whether the check kept the one held. No name.
pub fn rematch_refused_told(likeness: f32, held: bool) -> String {
    format!(
        "lamp-eyes: matched again at {likeness:.3} to another than the one held: not taken (sticky T7), {}",
        if held {
            "the one held stays"
        } else {
            "the hold lets go"
        }
    )
}

/// The recognition line's measures beyond the best likeness (T0): numbers
/// only, never a name, a print or a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RecognitionMeasures {
    /// The best likeness to anyone kept, `None` with no print or nobody.
    pub best: Option<f32>,
    /// The second person's best likeness, `None` with fewer than two kept.
    pub second: Option<f32>,
    /// The largest face's height, as a share of the picture's.
    pub tallest: f32,
    /// The near face's eye distance in the picture, in pixels.
    pub eyes_px: Option<f32>,
    /// How far the near face's head is turned, in degrees (`facing::yaw_deg`).
    pub turned_deg: Option<f32>,
    /// The detector's score for the near face.
    pub score: Option<f32>,
    /// How long the print took, in ms; `None` with none read.
    pub print_ms: Option<u128>,
    /// The way the check went (`identity::Path`), said once it has decided.
    pub path: Option<&'static str>,
}

/// The eyes' recognition line, for the journal: the measures, never a name.
pub fn recognition_told(measures: &RecognitionMeasures) -> String {
    let number = |value: Option<f32>, places: usize| {
        value.map_or_else(|| "none".to_owned(), |value| format!("{value:.places$}"))
    };
    format!(
        "lamp-eyes: recognition best {} height {:.3} (near at {NEAR_ENOUGH}, same at {SAME_PERSON}) second {} eyes {} px turned {} deg score {} print {} ms path {}",
        number(measures.best, 3),
        measures.tallest,
        number(measures.second, 3),
        number(measures.eyes_px, 1),
        number(measures.turned_deg, 0),
        number(measures.score, 2),
        measures
            .print_ms
            .map_or_else(|| "none".to_owned(), |ms| ms.to_string()),
        measures.path.unwrap_or("none"),
    )
}

/// Beside the known file (`--known-file`): `-held`, an empty mark the eyes
/// renew while the one known is kept by a hold and not matched at this
/// check (`LAMP_FACE_STICKY=on` only). Fresh for as long as the known file
/// is (3 s), written before the known file is renewed and removed after a
/// match's write ([`keep_known`]), so a reader never takes a held name for
/// a fresh match. The voice reads the name with it for memory only: no
/// forget, correction, rule or yes, and never as the owner present or
/// alone for a private read-back.
pub fn known_held_of(known: &Path) -> PathBuf {
    let mut beside = known.as_os_str().to_owned();
    beside.push("-held");
    PathBuf::from(beside)
}

/// The held mark written or renewed ([`known_held_of`]), before the known
/// file's renewal.
pub fn mark_held(known: &Path) {
    let held = known_held_of(known);
    if std::fs::File::options()
        .write(true)
        .open(&held)
        .and_then(|file| file.set_modified(std::time::SystemTime::now()))
        .is_err()
    {
        let _ = std::fs::write(&held, b"");
    }
}

/// The held mark removed: a match, or a let-go, after its write.
pub fn clear_held(known: &Path) {
    let _ = std::fs::remove_file(known_held_of(known));
}

/// Whether this look asks whose the near face is: at every look while
/// someone is being remembered, else once `RECOGNISE_EVERY` has passed.
pub fn recognise_due(looked_for: Option<Instant>, taking: bool, now: Instant) -> bool {
    taking || looked_for.is_none_or(|at| now.saturating_duration_since(at) >= RECOGNISE_EVERY)
}

/// With `LAMP_FACE_REFOUND` on, the gap a forced check keeps from the last
/// check: an id whose alignment or print fails is tried again at most this
/// often, not every look (a print is 152 ms on a lamp).
pub const REFOUND_RETRY: Duration = Duration::from_millis(500);
/// The passing ids a print was read for, newest last, at most this many.
pub const PRINTED_IDS_KEPT: usize = 16;

/// [`recognise_due`], and with `refound` on also when the near face's
/// passing id is not among `printed`, the ids a print was read for, and the
/// last check is [`REFOUND_RETRY`] ago: a re-found face is asked at once,
/// then, while its alignment or print fails, every half second, and once
/// its print is read every `RECOGNISE_EVERY`. Remembering every printed id,
/// not only the last, keeps two near faces whose largest flips look to look
/// from forcing a print each look (the reviewer-lead on #4577).
pub fn recognise_due_near(
    looked_for: Option<Instant>,
    taking: bool,
    now: Instant,
    refound: bool,
    near_id: Option<&str>,
    printed: &std::collections::VecDeque<String>,
) -> bool {
    recognise_due(looked_for, taking, now)
        || (refound
            && near_id.is_some_and(|id| !printed.iter().any(|kept| kept == id))
            && looked_for.is_none_or(|at| now.saturating_duration_since(at) >= REFOUND_RETRY))
}

/// With `LAMP_FACE_STICKY`, how far the near face's box centre may move
/// between two looks, as a share of its width, before it is a newly seen
/// face ([`NewFace`]).
pub const JUMP_SHARE: f32 = 1.0 / 3.0;

/// With `LAMP_FACE_STICKY`, while a name is held, a newly seen near face is
/// recognised at once, outside [`RECOGNISE_EVERY`] (the first builder on
/// #7933, 19 Nov 22:14: in row 4 a swapped-in face carried the held name
/// 3.35 s before its first print). Newly seen: a near face after none, a
/// new passing id, or a box whose centre moved more than [`JUMP_SHARE`] of
/// its width since the last look. Each such change asks for one print, at
/// most every [`REFOUND_RETRY`]; a steady box asks for none. Kept in memory
/// only: the box's centre and width and its passing id, never a picture.
#[derive(Debug, Default)]
pub struct NewFace {
    last: Option<(Option<String>, f32, f32)>,
    pending: bool,
}

impl NewFace {
    /// A look's near face: its passing id, its box's centre across and its
    /// width, in pixels (`None`: no near face). `holding`: a name is held
    /// under `LAMP_FACE_STICKY`; otherwise nothing is asked.
    pub fn looked(&mut self, near: Option<(Option<&str>, f32, f32)>, holding: bool) {
        let new = match (&self.last, near) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some((was_id, was_x, was_width)), Some((id, x, _))) => {
                let id_changed =
                    matches!((was_id.as_deref(), id), (Some(was), Some(now)) if was != now);
                id_changed || (x - was_x).abs() > JUMP_SHARE * was_width.max(1.0)
            }
        };
        self.last = near.map(|(id, x, width)| (id.map(str::to_owned), x, width));
        self.pending = holding && (self.pending || new);
    }

    /// Whether a check is due now for a newly seen face: one is pending and
    /// the last check was at least [`REFOUND_RETRY`] ago.
    pub fn due(&self, looked_for: Option<Instant>, now: Instant) -> bool {
        self.pending
            && looked_for.is_none_or(|at| now.saturating_duration_since(at) >= REFOUND_RETRY)
    }

    /// A check ran: whatever was pending is answered.
    pub fn checked(&mut self) {
        self.pending = false;
    }
}

/// While the hold is unsure ([`Held::unsure`]) and a near face is seen, a
/// check every [`REFOUND_RETRY`] instead of every [`RECOGNISE_EVERY`]: the
/// voice waits at most `FOLLOW_DECIDED_WITHIN` (1 s) past a line's end for
/// a print to decide (#5738).
pub fn recognise_due_unsure(
    looked_for: Option<Instant>,
    unsure: bool,
    near: bool,
    now: Instant,
) -> bool {
    unsure && near && looked_for.is_none_or(|at| now.saturating_duration_since(at) >= REFOUND_RETRY)
}

/// Keeps `id` among the printed ids, dropping the oldest past
/// [`PRINTED_IDS_KEPT`].
pub fn note_printed(printed: &mut std::collections::VecDeque<String>, id: &str) {
    if printed.iter().any(|kept| kept == id) {
        return;
    }
    if printed.len() >= PRINTED_IDS_KEPT {
        printed.pop_front();
    }
    printed.push_back(id.to_owned());
}

/// After a remembering at the lamp: kept, the next look asks at once, so the
/// known file names the person within one look, not two seconds later
/// (#3108). Refused or failed, the wait stands. A face from a photo is not
/// passed here: it is named only on its person's yes.
pub fn after_remembering(looked_for: &mut Option<Instant>, kept: bool) {
    if kept {
        *looked_for = None;
    }
}

/// Remembering someone: their prints, taken over a few looks while they are
/// the one face at the lamp.
#[derive(Debug)]
pub struct Taking {
    pub name: String,
    /// Present only for speaker-bound enrollment; checked before every
    /// accepted print and once more at the final store boundary.
    pub speaker: Option<crate::remember_speaker::Guard>,
    /// One name for one face, and whether to replace another name for it
    /// (`Ask::RememberOne`); `None`: as asked plainly.
    pub one_face: Option<bool>,
    /// Asked after the person said they are not the near one
    /// ([`Refused::NearTo`]): no near-name check.
    pub apart: bool,
    /// Kept only for a face the eyes know ([`Refused::NotKnown`], #7704).
    pub known_only: bool,
    prints: Vec<Vec<f32>>,
    started_us: u64,
    saw_any: bool,
    saw_far: bool,
    saw_two: bool,
}

/// The name as it is kept, for a name asked in another case.
fn theirs_name(people: &[Person], name: &str) -> String {
    people
        .iter()
        .find(|person| same_name(&person.name, name))
        .map_or_else(|| name.to_owned(), |person| person.name.clone())
}

/// A face remembered by [`People::remember_one_replacing`]: the name kept
/// under, and the people a `replace` forgot for it, by the names they were
/// kept under (none for a plain remembering).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remembered {
    pub name: String,
    pub replaced: Vec<String>,
    /// The name was kept before this remembering and the face matched as
    /// theirs as a whole (`SAME_PERSON`), not on a `replace`: their prints
    /// kept in place, no new person. Said as `"already": true`; a voice that
    /// doesn't read it ignores it (`LAMP_FACE_QUESTION_NOT_ASK`, lamp-74ff).
    pub already: bool,
}

impl Remembered {
    /// A remembering kept with nothing replaced.
    pub fn plain(name: String) -> Self {
        Self {
            name,
            replaced: Vec::new(),
            already: false,
        }
    }

    /// What the voice is answered: the name kept, the people replaced
    /// (`[]` when none), and, with visits counted, that they are.
    pub fn answer(&self, visits: bool) -> serde_json::Value {
        let mut answer = serde_json::json!({"remembered": self.name, "replaced": self.replaced});
        if self.already {
            answer["already"] = serde_json::Value::Bool(true);
        }
        if visits {
            answer["visits"] = serde_json::Value::Bool(true);
        }
        answer
    }
}

/// Why a face was not kept under a name, with one name for one face.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    NotAName,
    /// The face is someone the lamp knows by this other name.
    KnownAs(String),
    /// The face is near someone known by a name one letter from this one,
    /// perhaps the same person misheard ([`People::remember_one`]).
    NearTo(String),
    /// The name is someone's the lamp knows, and this face isn't near theirs:
    /// refused whatever is asked, and nobody is named.
    NotLikeThem,
    /// The store refused it: full, or the file could not be written.
    Store(String),
    /// Asked `known_only` (#7704), the face is known as nobody.
    NotKnown,
}

/// Why a face could not be remembered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotTaken {
    NoFace,
    TooFar,
    TwoFaces,
}

impl NotTaken {
    pub fn code(self) -> &'static str {
        match self {
            Self::NoFace => "no_face",
            Self::TooFar => "too_far",
            Self::TwoFaces => "two_faces",
        }
    }
}

impl Taking {
    pub fn new(name: String, now_us: u64) -> Self {
        Self {
            name,
            speaker: None,
            one_face: None,
            apart: false,
            known_only: false,
            prints: Vec::new(),
            started_us: now_us,
            saw_any: false,
            saw_far: false,
            saw_two: false,
        }
    }

    /// One look: the heights of the faces in it, as shares of the
    /// picture's, and the print of the largest when there is one near.
    /// A print counts only when that face is the one face at the lamp.
    pub fn look(&mut self, heights: &[f32], print: Option<Vec<f32>>) {
        let near = heights
            .iter()
            .filter(|height| **height >= NEAR_ENOUGH)
            .count();
        self.saw_any |= !heights.is_empty();
        self.saw_far |= !heights.is_empty() && near == 0;
        self.saw_two |= near > 1;
        if near == 1
            && let Some(print) = print
            && self.prints.len() < MOST_PRINTS
        {
            self.prints.push(print);
        }
    }

    /// The real camera path: the optional speaker guard sees every fresh
    /// capture before the legacy sample collector can accept its print.
    pub fn look_seen(
        &mut self,
        heights: &[f32],
        print: Option<Vec<f32>>,
        face: Option<&str>,
        frame_us: u64,
        now_us: u64,
        hold: Option<u64>,
    ) {
        let accepts = self.speaker.as_mut().is_none_or(|guard| {
            guard.looked(
                face,
                print.as_deref(),
                heights.iter().filter(|h| **h >= NEAR_ENOUGH).count() == 1,
                frame_us,
                now_us,
                hold,
            )
        });
        if accepts {
            self.look(heights, print);
        }
    }

    /// The prints, once there are enough.
    pub fn taken(&mut self) -> Option<Vec<Vec<f32>>> {
        (self.prints.len() >= MOST_PRINTS).then(|| std::mem::take(&mut self.prints))
    }

    /// Why not, once the time is up without enough prints.
    pub fn given_up(&self, now_us: u64) -> Option<NotTaken> {
        let why = if self.saw_two {
            NotTaken::TwoFaces
        } else if self.saw_far {
            NotTaken::TooFar
        } else {
            NotTaken::NoFace
        };
        let looked_for = now_us.saturating_sub(self.started_us);
        let enough = self.prints.len() >= MOST_PRINTS;
        let nobody = !self.saw_any && looked_for >= NOBODY_FOR_US;
        (!enough && (looked_for >= TAKING_FOR_US || nobody)).then_some(why)
    }
}

/// The set-aside folder beside the people file at `path`: made 0700, or
/// set so if it is there; a link or anything else that is no folder is
/// refused, never followed.
fn set_aside_folder(path: &Path) -> io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let folder = path.parent().unwrap_or(Path::new("/")).join(SET_ASIDE);
    match std::fs::symlink_metadata(&folder) {
        Ok(metadata) if metadata.is_dir() => {
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(_) => {
            return Err(io::Error::other(format!(
                "{} is not a folder",
                folder.display()
            )));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            std::fs::DirBuilder::new().mode(0o700).create(&folder)?;
        }
        Err(error) => return Err(error),
    }
    Ok(folder)
}

/// The name a set-aside record is kept under: `people-<why>-<sha256 of its
/// bytes, 16 hex>.json`. The same bytes set aside twice (a crash, or a
/// failed save back, before the rest were saved) are one file, so nothing
/// is counted twice.
fn set_aside_name(folder: &Path, why: &str, bytes: &[u8]) -> PathBuf {
    let why: String = why
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let digest = Sha256::digest(bytes);
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    folder.join(format!("people-{why}-{hex}.json"))
}

/// A rewrite's temporary file in the set-aside folder (`….json.new`), which a
/// crash may leave: never counted or searched, so it neither doubles the
/// count nor makes every later `forget` an error.
fn is_temporary(file: &Path) -> bool {
    file.extension().is_some_and(|extension| extension == "new")
}

/// Whether `file` in the set-aside folder is people's records: not a
/// rewrite's temporary file, nor the forgets that wait ([`PENDING_FORGETS`]).
fn is_a_record(file: &Path) -> bool {
    !is_temporary(file)
        && file
            .file_name()
            .and_then(|name| name.to_str())
            .is_none_or(|name| !name.starts_with(PENDING_FORGETS))
}

/// A name as the forgets that wait keep it: a plain SHA-256 of its lower
/// case, not the name. It hides the name from a glance at the file, not from
/// someone who tries the household's few names, and it is kept only beside
/// the set-aside files, which hold names in plain text anyway (Twelve's P3
/// on #1767).
fn name_hash(name: &str) -> String {
    let digest = Sha256::digest(name.trim().to_lowercase().as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// The forgets that wait beside the people file at `path`
/// ([`PENDING_FORGETS`]); none when there is no such file. One from a
/// later build reads past what it doesn't know (#1680). One that can't be
/// read at all is set aside beside it, kept as it is with its mode
/// (`forgets-pending.unreadable-<unix s>`), with a line that counts only:
/// every later `forget` would otherwise fail (#2052's audit). A set-aside
/// list that can be read again, by the build that wrote it, is merged back.
/// The reset empties the folder with it.
fn pending(path: &Path) -> io::Result<Vec<Waiting>> {
    let folder = path.parent().unwrap_or(Path::new("/")).join(SET_ASIDE);
    let file = folder.join(PENDING_FORGETS);
    let mut waiting = match std::fs::read(&file) {
        Ok(bytes) => match read_waits(&bytes) {
            Some(waiting) => waiting,
            None => {
                set_pending_aside(&file, bytes.len())?;
                Vec::new()
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    // A list set aside before that can be read now (the build that wrote
    // it, back after a step back): its waits come back, so a face read back
    // from a set-aside file is still forgotten (the reviewer on #2070). One
    // still unreadable stays, with no line each start.
    let mut merged = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !name
                .to_str()
                .is_some_and(|name| name.starts_with(&format!("{PENDING_FORGETS}.unreadable-")))
            {
                continue;
            }
            let Some(waits) = std::fs::read(entry.path())
                .ok()
                .and_then(|bytes| read_waits(&bytes))
            else {
                continue;
            };
            for wait in waits {
                // Asked twice, it waits from the later word.
                match waiting.iter_mut().find(|kept| kept.hash == wait.hash) {
                    Some(kept) => kept.at_unix_s = kept.at_unix_s.max(wait.at_unix_s),
                    None => waiting.push(wait),
                }
            }
            merged.push(entry.path());
        }
    }
    if !merged.is_empty() {
        keep_pending(path, &waiting)?;
        for file in &merged {
            std::fs::remove_file(file)?;
        }
        eprintln!(
            "lamp-eyes: {} set-aside lists of the forgets that wait could be read now; their forgets wait again",
            merged.len()
        );
    }
    Ok(waiting)
}

/// The forgets that wait in a file's bytes, past any field this build
/// doesn't know; `None` when they can't be read.
fn read_waits(bytes: &[u8]) -> Option<Vec<Waiting>> {
    #[derive(Deserialize)]
    struct Kept {
        forget: Vec<Waiting>,
    }
    serde_json::from_slice::<Kept>(bytes)
        .ok()
        .map(|kept| kept.forget)
}

/// The forgets file this build can't read, set aside beside it as it is,
/// with its mode, and said with a line that counts only.
fn set_pending_aside(file: &Path, bytes: usize) -> io::Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let mut aside = file.with_file_name(format!("{PENDING_FORGETS}.unreadable-{now}"));
    let mut n = 0;
    while aside.exists() {
        n += 1;
        aside = file.with_file_name(format!("{PENDING_FORGETS}.unreadable-{now}-{n}"));
    }
    std::fs::rename(file, &aside)?;
    eprintln!(
        "lamp-eyes: the forgets that wait could not be read ({bytes} bytes); set aside as {}, and forgetting goes on",
        aside.display()
    );
    Ok(())
}

/// The forgets that wait written whole, 0600, or the file removed when
/// there are none.
fn keep_pending(path: &Path, waiting: &[Waiting]) -> io::Result<()> {
    let folder = set_aside_folder(path)?;
    let file = folder.join(PENDING_FORGETS);
    if waiting.is_empty() {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => sync_folder(&folder),
        };
    }
    let temporary = folder.join(format!("{PENDING_FORGETS}.new"));
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?;
    out.write_all(&serde_json::to_vec(
        &serde_json::json!({ "forget": waiting }),
    )?)?;
    out.sync_all()?;
    std::fs::rename(&temporary, &file)?;
    sync_folder(&folder)
}

/// The folder synced, so what was set aside is there before the people
/// file is changed.
fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

/// The whole people file moved into the set-aside folder, as it was, 0600:
/// linked there and then unlinked, so nothing of that name is replaced. The
/// same bytes already set aside are not kept twice.
fn set_aside_whole(path: &Path, why: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let folder = set_aside_folder(path)?;
    let kept = set_aside_name(&folder, why, bytes);
    match std::fs::hard_link(path, &kept) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o600))?;
    sync_folder(&folder)?;
    std::fs::remove_file(path)?;
    Ok(kept)
}

/// `bytes` written whole into the set-aside folder, 0600, synced, and the
/// folder synced; nothing replaced, and the same bytes kept once.
fn write_set_aside(path: &Path, why: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let folder = set_aside_folder(path)?;
    let kept = set_aside_name(&folder, why, bytes);
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&kept)
    {
        Ok(mut file) => {
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    sync_folder(&folder)?;
    Ok(kept)
}

/// Whether a set-aside file's JSON holds nothing that could be a person:
/// `null`, a yes or no, a number, or an empty object or list (#2850). A
/// string, or an object or list with anything in it, might.
fn holds_nothing(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null | serde_json::Value::Bool(_) | serde_json::Value::Number(_) => true,
        serde_json::Value::String(_) => false,
        serde_json::Value::Array(list) => list.is_empty(),
        serde_json::Value::Object(fields) => fields.is_empty(),
    }
}

/// The entries that `matches`, by their name and when they were kept (none
/// when they say no time), taken out of every set-aside file with a list of
/// people: the file rewritten 0600, or removed once nothing is left.
/// Whether any were, and how many set-aside files could not be searched.
fn forget_set_aside(
    path: &Path,
    matches: impl Fn(&str, Option<u64>) -> bool,
) -> io::Result<(bool, usize)> {
    let folder = path.parent().unwrap_or(Path::new("/")).join(SET_ASIDE);
    match std::fs::symlink_metadata(&folder) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(io::Error::other(format!(
                "{} is not a folder",
                folder.display()
            )));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((false, 0)),
        Err(error) => return Err(error),
    }
    let entries = std::fs::read_dir(&folder)?;
    let (mut forgot, mut unsearched) = (false, 0);
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_file() || !is_a_record(&entry.path()) {
            continue;
        }
        let file = entry.path();
        let mut bytes = Vec::new();
        File::open(&file)?
            .take(MOST_FILE_BYTES + 1)
            .read_to_end(&mut bytes)?;
        let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            unsearched += 1;
            continue;
        };
        // JSON that holds nothing at all (`{}`, `[]`, a number) holds
        // nobody: searched, so it never keeps every forget waiting (#2850:
        // a 2-byte `people-not-a-list-of-people-….json` did on lamp-c0a4).
        // Anything else with no list of people might be a newer build's
        // shape, and still waits (#1586).
        if holds_nothing(&value) {
            continue;
        }
        let Some(list) = value
            .get_mut("people")
            .and_then(serde_json::Value::as_array_mut)
        else {
            unsearched += 1;
            continue;
        };
        // A record whose name is not a plain string cannot be told apart
        // by name: it might be this person (the reviewer on #1558).
        if list
            .iter()
            .any(|person| !person.get("name").is_some_and(serde_json::Value::is_string))
        {
            unsearched += 1;
        }
        let before = list.len();
        list.retain(|person| {
            !person
                .get("name")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|name| {
                    matches(
                        name,
                        person
                            .get("added_unix_s")
                            .and_then(serde_json::Value::as_u64),
                    )
                })
        });
        // A name kept only as an alias leaves the alias (#5485).
        let mut aliases_gone = false;
        for person in list.iter_mut() {
            let added = person
                .get("added_unix_s")
                .and_then(serde_json::Value::as_u64);
            let Some(aliases) = person
                .get_mut("aliases")
                .and_then(serde_json::Value::as_array_mut)
            else {
                continue;
            };
            let had = aliases.len();
            aliases.retain(|alias| !alias.as_str().is_some_and(|alias| matches(alias, added)));
            aliases_gone |= aliases.len() != had;
        }
        if list.len() == before && !aliases_gone {
            continue;
        }
        forgot = true;
        if list.is_empty() {
            std::fs::remove_file(&file)?;
        } else {
            let mut temporary = file.clone().into_os_string();
            temporary.push(".new");
            let temporary = PathBuf::from(temporary);
            let mut out = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&temporary)?;
            out.write_all(&serde_json::to_vec(&value)?)?;
            out.sync_all()?;
            std::fs::rename(&temporary, &file)?;
        }
        sync_folder(&folder)?;
    }
    Ok((forgot, unsearched))
}

/// How many people's records are in the set-aside folder beside the people
/// file at `path`: each file's list, or one for a file that is no list.
/// What the eyes' health says while it is more than none (#1505).
pub fn set_aside_count(path: &Path) -> usize {
    let folder = path.parent().unwrap_or(Path::new("/")).join(SET_ASIDE);
    match std::fs::symlink_metadata(&folder) {
        Ok(metadata) if metadata.is_dir() => {}
        // Something that is no folder where the folder should be: said, as
        // one, never followed.
        Ok(_) => return 1,
        Err(_) => return 0,
    }
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return 0;
    };
    entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter(|entry| is_a_record(&entry.path()))
        .map(|entry| {
            let mut bytes = Vec::new();
            let read = File::open(entry.path())
                .and_then(|file| file.take(MOST_FILE_BYTES + 1).read_to_end(&mut bytes));
            read.ok()
                .and_then(|_| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                .and_then(|value| {
                    value
                        .get("people")
                        .and_then(|list| list.as_array().map(Vec::len))
                })
                .unwrap_or(1)
        })
        .sum()
}

/// A new memory id for `name` (#2176): `person_id` of it, the voice's id for
/// the name before the stable id, unless another already has that (a new
/// "Minh" after the one before was renamed), then the same with the lowest
/// free `-N`.
fn fresh_id(name: &str, taken: &[String]) -> String {
    let taken: Vec<&str> = taken.iter().map(String::as_str).collect();
    lamp_msgs::known::unique_id(&lamp_msgs::known::person_id(name), &taken)
}

fn valid(people: &[Person]) -> bool {
    people.len() <= MOST_PEOPLE
        && people.iter().enumerate().all(|(index, person)| {
            plain_name(&person.name).as_deref() == Some(person.name.as_str())
                && (1..=MOST_PRINTS).contains(&person.prints.len())
                && person.prints.iter().all(|print| {
                    print.len() == PRINT && print.iter().all(|value| value.is_finite())
                })
                && person
                    .id
                    .as_deref()
                    .is_none_or(lamp_msgs::known::is_person_id)
                && person.angles.iter().all(|(angle, count)| {
                    !angle.is_empty()
                        && angle.len() <= 16
                        && angle.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                        && usize::from(*count) <= MOST_ANGLE_PRINTS
                })
                && !people[..index]
                    .iter()
                    .any(|other| same_name(&other.name, &person.name))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remember_kept_is_recognised_at_the_next_look_and_then_every_two_seconds() {
        let start = Instant::now();
        // The last look while remembering, then the reply.
        let mut looked_for = Some(start);
        after_remembering(&mut looked_for, true);
        let next = start + Duration::from_millis(350);
        assert!(recognise_due(looked_for, false, next));
        // That look asks once; the two seconds stand again after it.
        looked_for = Some(next);
        assert!(!recognise_due(
            looked_for,
            false,
            next + Duration::from_millis(350)
        ));
        assert!(recognise_due(looked_for, false, next + RECOGNISE_EVERY));
    }

    fn printed_ids(ids: &[&str]) -> std::collections::VecDeque<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    /// #4486: with `LAMP_FACE_REFOUND` on, a new near id is asked at once,
    /// inside the two seconds.
    #[test]
    fn a_refound_near_id_is_recognised_at_once() {
        let start = Instant::now();
        let soon = start + REFOUND_RETRY;
        let printed = printed_ids(&["f3"]);
        assert!(recognise_due_near(
            Some(start),
            false,
            soon,
            true,
            Some("f8"),
            &printed
        ));
        // Nobody near, or an id already printed: the two seconds stand.
        assert!(!recognise_due_near(
            Some(start),
            false,
            soon,
            true,
            None,
            &printed
        ));
        assert!(!recognise_due_near(
            Some(start),
            false,
            soon,
            true,
            Some("f3"),
            &printed
        ));
    }

    /// #4486: while no print is read for the id (its alignment or print
    /// fails), it is asked again every half second, never every look; once
    /// read, the two seconds stand again.
    #[test]
    fn a_refound_id_is_asked_every_half_second_until_its_print_is_read() {
        let start = Instant::now();
        let mut looked_for = Some(start);
        let mut printed = printed_ids(&["f3"]);
        let mut checks = 0;
        // Eight looks 250 ms apart over two seconds, the print failing.
        for look in 1..8 {
            let at = start + Duration::from_millis(250 * look);
            if recognise_due_near(looked_for, false, at, true, Some("f8"), &printed) {
                checks += 1;
                looked_for = Some(at);
            }
        }
        assert_eq!(checks, 3);
        // The print is read at the last of those checks.
        note_printed(&mut printed, "f8");
        let read = looked_for.unwrap();
        assert!(!recognise_due_near(
            looked_for,
            false,
            read + REFOUND_RETRY,
            true,
            Some("f8"),
            &printed
        ));
        assert!(recognise_due_near(
            looked_for,
            false,
            read + RECOGNISE_EVERY,
            true,
            Some("f8"),
            &printed
        ));
    }

    /// The reviewer-lead on #4577: two near faces of about one height, the
    /// largest flipping between their ids look to look, force one check
    /// each, then the two seconds stand; not a print every look.
    #[test]
    fn two_near_ids_alternating_force_one_check_each() {
        let start = Instant::now();
        let mut looked_for = Some(start);
        let mut printed = printed_ids(&["f3"]);
        let mut forced = 0;
        // Twenty looks 350 ms apart, f8 and f9 in turn; every check reads.
        for look in 1..=20u64 {
            let at = start + Duration::from_millis(350 * look);
            let id = if look % 2 == 0 { "f9" } else { "f8" };
            if recognise_due_near(looked_for, false, at, true, Some(id), &printed) {
                if !recognise_due(looked_for, false, at) {
                    forced += 1;
                }
                looked_for = Some(at);
                note_printed(&mut printed, id);
            }
        }
        assert_eq!(forced, 2);
    }

    /// Only the last [`PRINTED_IDS_KEPT`] printed ids are kept.
    #[test]
    fn printed_ids_keep_the_newest_sixteen() {
        let mut printed = printed_ids(&[]);
        for id in 0..=PRINTED_IDS_KEPT {
            note_printed(&mut printed, &format!("f{id}"));
        }
        note_printed(&mut printed, "f5");
        assert_eq!(printed.len(), PRINTED_IDS_KEPT);
        assert_eq!(printed.front().map(String::as_str), Some("f1"));
    }

    /// #4486: with `LAMP_FACE_REFOUND` off, a new near id waits the two
    /// seconds as before.
    #[test]
    fn with_refound_off_a_new_near_id_waits_the_two_seconds() {
        let start = Instant::now();
        let soon = start + REFOUND_RETRY;
        let printed = printed_ids(&["f3"]);
        assert!(!recognise_due_near(
            Some(start),
            false,
            soon,
            false,
            Some("f8"),
            &printed
        ));
        assert!(recognise_due_near(
            Some(start),
            false,
            start + RECOGNISE_EVERY,
            false,
            Some("f8"),
            &printed
        ));
        assert!(recognise_due_near(
            Some(start),
            true,
            soon,
            false,
            Some("f8"),
            &printed
        ));
    }

    #[test]
    fn a_remember_refused_waits_the_two_seconds() {
        let start = Instant::now();
        let mut looked_for = Some(start);
        after_remembering(&mut looked_for, false);
        assert!(!recognise_due(
            looked_for,
            false,
            start + Duration::from_millis(350)
        ));
        assert!(recognise_due(looked_for, false, start + RECOGNISE_EVERY));
        // While remembering, every look asks.
        assert!(recognise_due(
            looked_for,
            true,
            start + Duration::from_millis(350)
        ));
    }

    /// A picture whose red is the column, green the row, and blue zero.
    fn gradient() -> Picture {
        let mut rgb = Vec::new();
        for y in 0..240u32 {
            for x in 0..320u32 {
                rgb.extend([(x % 256) as u8, (y % 256) as u8, 0]);
            }
        }
        Picture::from_rgb(&rgb, 320, 240).unwrap()
    }

    #[test]
    fn marks_where_the_reference_has_them_cut_out_the_corner_as_it_is() {
        let aligned = align(&gradient(), &REFERENCE).unwrap();
        for (row, column) in [(0, 0), (10, 90), (60, 56), (111, 111)] {
            let at = row * SIDE + column;
            assert!(
                (aligned[at] - column as f32).abs() < 0.01,
                "red at {row},{column}"
            );
            assert!(
                (aligned[SIDE * SIDE + at] - row as f32).abs() < 0.01,
                "green"
            );
            assert_eq!(aligned[2 * SIDE * SIDE + at], 0.0, "blue");
        }
    }

    #[test]
    fn a_face_twice_the_size_and_further_on_is_brought_to_the_reference() {
        // The same face, twice as large and 40 across, 20 down.
        let marks = REFERENCE.map(|(x, y)| (2.0 * x + 40.0, 2.0 * y + 20.0));
        let aligned = align(&gradient(), &marks).unwrap();
        for (row, column) in [(0usize, 0usize), (30, 70), (100, 100)] {
            let at = row * SIDE + column;
            let (x, y) = (2.0 * column as f32 + 40.0, 2.0 * row as f32 + 20.0);
            if x <= 319.0 && y <= 239.0 {
                assert!(
                    (aligned[at] - x).abs() < 0.05,
                    "red at {row},{column}: {}",
                    aligned[at]
                );
                assert!((aligned[SIDE * SIDE + at] - y).abs() < 0.05, "green");
            }
        }
        // A face turned a quarter round is turned back: the eyes level.
        let turned = REFERENCE.map(|(x, y)| (200.0 - y, x));
        let (a, b, _, _) = similarity(&turned, &REFERENCE).unwrap();
        assert!(a.abs() < 1e-4 && (b + 1.0).abs() < 1e-4, "{a} {b}");
        // Marks that are one point are no face.
        assert!(align(&gradient(), &[(5.0, 5.0); 5]).is_none());
    }

    /// A 1280 by 960 frame, as `--full-look 1280x960` gives, with its
    /// picture, as the look decodes them.
    fn full_frame(rgb_at: impl Fn(usize, usize) -> [u8; 3]) -> (Picture, Frame) {
        let (width, height) = (1_280, 960);
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                rgb.extend(rgb_at(x, y));
            }
        }
        let picture = Picture::from_rgb(&rgb, width, height).unwrap();
        let scale = picture.filled.0 as f32 / width as f32;
        (
            picture,
            Frame {
                rgb,
                width,
                height,
                scale,
            },
        )
    }

    #[test]
    fn a_full_crop_reads_the_frame_where_the_shrunk_picture_has_the_face() {
        // Red rises across the frame and green down it, one step a 6 pixels.
        let (picture, frame) = full_frame(|x, y| [(x / 6) as u8, (y / 6) as u8, 0]);
        assert_eq!(picture.filled, (320, 240));
        // A face 28 pixels across in the picture: 112 in the frame.
        let marks = REFERENCE.map(|(x, y)| (x / 4.0 + 100.0, y / 4.0 + 80.0));
        let aligned = align_full(&frame, &marks).unwrap();
        for (row, column) in [(0usize, 0usize), (30, 70), (111, 111)] {
            let at = row * SIDE + column;
            // A picture pixel's centre, carried back to the frame.
            let (x, y) = (column as f32 + 401.5, row as f32 + 321.5);
            assert!((aligned[at] - x / 6.0).abs() < 1.0, "red at {row},{column}");
            assert!((aligned[SIDE * SIDE + at] - y / 6.0).abs() < 1.0, "green");
            assert_eq!(aligned[2 * SIDE * SIDE + at], 0.0, "blue");
        }
        // Not a frame: no face.
        let broken = Frame {
            rgb: vec![0; 10],
            ..frame
        };
        assert!(align_full(&broken, &marks).is_none());
    }

    #[test]
    fn a_full_crop_keeps_the_detail_the_shrunk_picture_drops() {
        // Stripes one pixel wide: every fourth column, which is all the
        // shrunk picture keeps, is the same, so its face is flat.
        let (picture, frame) = full_frame(|x, _| [if x % 2 == 0 { 0 } else { 255 }; 3]);
        // Placed so the face's pixels fall on the frame's, not between two.
        let marks = REFERENCE.map(|(x, y)| (x / 4.0 + 100.125, y / 4.0 + 80.0));
        let spread = |aligned: Vec<f32>| {
            let red = &aligned[..SIDE * SIDE];
            red.iter().copied().fold(f32::MIN, f32::max)
                - red.iter().copied().fold(f32::MAX, f32::min)
        };
        assert_eq!(spread(align(&picture, &marks).unwrap()), 0.0);
        assert!(spread(align_full(&frame, &marks).unwrap()) > 200.0);
    }

    #[test]
    fn a_held_person_stays_through_one_miss_and_goes_after_the_hold() {
        let start = Instant::now();
        let mut held = Held::new(true);
        // Nobody matched yet: nobody to hold.
        assert!(!held.keeps(start));
        held.matched(start, None);
        // The next check, two seconds on, finds nobody: still them.
        assert!(held.keeps(start + RECOGNISE_EVERY));
        // The check after that finds nobody: let go.
        assert!(!held.keeps(start + 2 * RECOGNISE_EVERY));
        assert!(!held.keeps(start + KNOWN_HOLD));
        // A match renews the hold.
        held.matched(start + 2 * RECOGNISE_EVERY, None);
        assert!(held.keeps(start + 3 * RECOGNISE_EVERY));
    }

    #[test]
    fn a_printed_face_keeps_the_held_name_only_if_it_still_looks_like_them() {
        let start = Instant::now();
        let then = start + RECOGNISE_EVERY;
        let mut held = Held::new(true);
        held.matched(start, Some("f3".to_owned()));
        // (a) No usable print: held.
        assert!(held.keeps(then));
        // (b) A stranger's print, far from the held person: let go, no name.
        assert!(!held.keeps_print(then, Some(0.12), Some("f3")));
        assert!(!held.keeps_print(then, Some(HOLD_LIKENESS - 0.001), Some("f3")));
        // The held person no longer kept: let go.
        assert!(!held.keeps_print(then, None, Some("f3")));
        // (c) Close to the held person, the same face: held.
        assert!(held.keeps_print(then, Some(0.35), Some("f3")));
        assert!(held.keeps_print(then, Some(HOLD_LIKENESS), Some("f3")));
        // (d) Another passing id, or none where the match had one: let go.
        assert!(!held.keeps_print(then, Some(0.35), Some("f4")));
        assert!(!held.keeps_print(then, Some(0.35), None));
        // (e) Past the hold: let go, however alike.
        assert!(!held.keeps_print(start + KNOWN_HOLD, Some(0.35), Some("f3")));
        // A match with no passing id (speaking not judged): likeness alone.
        held.matched(start, None);
        assert!(held.keeps_print(then, Some(0.35), Some("f9")));
        assert!(!held.keeps_print(then, Some(0.12), None));
    }

    /// #7424: a seated person's print flickers under `HOLD_LIKENESS` (0.12
    /// after 0.71, lamp-74ff 16 Nov) on their own unbroken passing id. With
    /// `LAMP_FACE_KNOWN_ON_ID` on, held; off, let go as before. Another id, a
    /// broken id, a person no longer kept or the hold's end still let go.
    #[test]
    fn a_low_print_on_their_unbroken_id_keeps_the_held_name_with_the_switch() {
        let start = Instant::now();
        let then = start + RECOGNISE_EVERY;
        let mut off = Held::new(true);
        off.matched(start, Some("f3".to_owned()));
        off.looked(|id| id == "f3", true);
        assert!(!off.keeps_print(then, Some(0.12), Some("f3")));
        let mut held = Held::new(true).holds_on_id(true);
        held.matched(start, Some("f3".to_owned()));
        // Their face in every look since the match.
        held.looked(|id| id == "f3", true);
        assert!(held.keeps_print(then, Some(0.12), Some("f3")));
        assert!(held.keeps_print(then, Some(0.0), Some("f3")));
        // Another id, no id, or the person no longer kept: let go.
        assert!(!held.keeps_print(then, Some(0.12), Some("f4")));
        assert!(!held.keeps_print(then, Some(0.12), None));
        assert!(!held.keeps_print(then, None, Some("f3")));
        // Past the hold from the last real match: let go.
        assert!(!held.keeps_print(start + KNOWN_HOLD, Some(0.12), Some("f3")));
        // A look with a near face and not theirs ends it unbroken.
        held.looked(|_| false, true);
        assert!(!held.keeps_print(then, Some(0.12), Some("f3")));
        // A match with no passing id: nothing to hold on, likeness alone.
        let mut no_id = Held::new(true).holds_on_id(true);
        no_id.matched(start, None);
        assert!(!no_id.keeps_print(then, Some(0.12), Some("f3")));
    }

    /// #7424: after a gap, a print of another face on their id is not read
    /// as theirs (`Held::printed`), so the switch holds nothing there: the
    /// gap's rule (the Reviewer-lead's HOLD on #5546) stands.
    #[test]
    fn a_low_print_after_a_gap_lets_go_even_with_the_switch() {
        let start = Instant::now();
        let then = start + RECOGNISE_EVERY;
        let mut theirs = vec![0.0; PRINT];
        theirs[0] = 1.0;
        let mut other = vec![0.0; PRINT];
        other[1] = 1.0;
        let mut held = Held::new(true).holds_on_id(true);
        held.matched_print(start, Some("f3".to_owned()), &theirs);
        // Past `UNBROKEN_MISSES` looks with no face.
        for _ in 0..=UNBROKEN_MISSES {
            held.looked(|_| false, false);
        }
        assert_eq!(
            held.printed(&other, Some("f3")).map(|(_, same)| same),
            Some(false)
        );
        assert!(!held.keeps_print(then, Some(0.12), Some("f3")));
    }

    /// The Reviewer-lead's P2 on #9622: with `LAMP_EYES_NPU`'s `,print` on,
    /// the border guards every likeness a check decides by: each person's,
    /// and after a gap the held face's last print's too.
    #[test]
    fn a_checks_likenesses_include_the_held_print_only_after_a_gap() {
        let start = Instant::now();
        let mut theirs = vec![0.0; PRINT];
        theirs[0] = 1.0;
        let mut kept = vec![0.0; PRINT];
        kept[1] = 1.0;
        let mut seen = vec![0.0; PRINT];
        seen[0] = 0.6;
        seen[1] = 0.8;
        let mut people = People::open(file("decision-likenesses")).unwrap();
        people.remember("Lan", vec![kept], 101).unwrap();
        let mut held = Held::new(true);
        assert_eq!(held.gap_likeness(&seen), None, "nobody held");
        held.matched_print(start, Some("f3".to_owned()), &theirs);
        assert_eq!(held.gap_likeness(&seen), None, "no gap yet");
        let close = |got: Vec<f32>, want: &[f32]| {
            assert_eq!(got.len(), want.len(), "{got:?}");
            for (got, want) in got.iter().zip(want) {
                assert!((got - want).abs() < 1e-6, "{got} != {want}");
            }
        };
        close(decision_likenesses(&people, &held, &seen), &[0.8]);
        held.looked(|_| false, false);
        let gap = held.gap_likeness(&seen).unwrap();
        assert!((gap - 0.6).abs() < 1e-6, "{gap}");
        close(decision_likenesses(&people, &held, &seen), &[0.8, 0.6]);
        // Once the gap's print is read, the hold's reference decides no more.
        held.printed(&seen, Some("f3"));
        close(decision_likenesses(&people, &held, &seen), &[0.8]);
    }

    /// #5738: their face back near after a gap, not printed (turned, too
    /// small): with `LAMP_FACE_KNOWN_UNSURE` on, held unsure, not let go,
    /// whatever its id, until a print decides; off, let go as before.
    #[test]
    fn a_near_unprinted_face_after_a_gap_holds_unsure_until_a_print() {
        let start = Instant::now();
        let then = start + RECOGNISE_EVERY;
        for id in [Some("f3"), Some("f4"), None] {
            let mut held = Held::new(true).unsure_holds(true);
            held.matched(start, Some("f3".to_owned()));
            // A look with a near face but not theirs: the gap ends unbroken.
            held.looked(|_| false, true);
            assert_eq!(held.unprinted(then, true, id), Unprinted::Unsure);
            assert!(held.unsure());
            // The bound still lets go.
            assert_eq!(
                held.unprinted(start + KNOWN_HOLD, true, id),
                Unprinted::LetGo
            );
            let mut off = Held::new(true);
            off.matched(start, Some("f3".to_owned()));
            off.looked(|_| false, true);
            assert_eq!(off.unprinted(then, true, id), Unprinted::LetGo);
        }
    }

    /// #5738, the first builder's ask: nobody near holds unsure too, and
    /// their own unbroken id seen after that stays unsure: only a print
    /// (a match, or a held print) makes it sure, or a let-go ends it.
    #[test]
    fn nobody_near_holds_unsure_and_only_a_print_makes_it_sure() {
        let start = Instant::now();
        let then = start + RECOGNISE_EVERY;
        let mut held = Held::new(true).unsure_holds(true);
        held.matched(start, Some("f3".to_owned()));
        // Their id in view, unprinted, with nothing unsure yet: sure.
        assert_eq!(held.unprinted(then, true, Some("f3")), Unprinted::Sure);
        assert_eq!(held.unprinted(then, false, None), Unprinted::Unsure);
        assert_eq!(held.unprinted(then, true, Some("f3")), Unprinted::Unsure);
        held.printed_theirs();
        assert!(!held.unsure());
        assert_eq!(held.unprinted(then, true, Some("f3")), Unprinted::Sure);
        held.unprinted(then, false, None);
        held.matched(then, Some("f3".to_owned()));
        assert!(!held.unsure());
        held.unprinted(then, false, None);
        held.let_go();
        assert!(!held.unsure());
        // Off: nobody near is a sure hold, as before.
        let mut off = Held::new(true);
        off.matched(start, Some("f3".to_owned()));
        assert_eq!(off.unprinted(then, false, None), Unprinted::Sure);
        assert!(!off.unsure());
    }

    /// #5738: an unsure hold with a near face asks every `REFOUND_RETRY`,
    /// so a print decides within the voice's 1 s wait; nobody near, or a
    /// sure hold, waits for `RECOGNISE_EVERY`.
    #[test]
    fn an_unsure_hold_with_a_near_face_is_checked_every_half_second() {
        let start = Instant::now();
        let soon = start + REFOUND_RETRY;
        assert!(recognise_due_unsure(Some(start), true, true, soon));
        assert!(!recognise_due_unsure(
            Some(start),
            true,
            true,
            start + REFOUND_RETRY / 2
        ));
        assert!(!recognise_due_unsure(Some(start), true, false, soon));
        assert!(!recognise_due_unsure(Some(start), false, true, soon));
    }

    #[test]
    fn an_unprinted_near_face_keeps_the_held_name_only_with_the_same_id() {
        let start = Instant::now();
        let then = start + RECOGNISE_EVERY;
        let mut held = Held::new(true);
        held.matched(start, Some("f3".to_owned()));
        // A near face seen but not printed, another passing id: no name.
        assert!(!held.keeps_unprinted(then, true, Some("f4")));
        assert!(!held.keeps_unprinted(then, true, None));
        // The same passing id: held.
        assert!(held.keeps_unprinted(then, true, Some("f3")));
        // No near face: held until the bound.
        assert!(held.keeps_unprinted(then, false, None));
        assert!(!held.keeps_unprinted(start + KNOWN_HOLD, false, None));
        assert!(!held.keeps_unprinted(start + KNOWN_HOLD, true, Some("f3")));
        // A match with no passing id: an unprinted near face lets go, a
        // check with nobody near keeps them within the bound.
        held.matched(start, None);
        assert!(!held.keeps_unprinted(then, true, None));
        assert!(held.keeps_unprinted(then, false, None));
    }

    /// #4885: with both switches, a near face on a new passing id that
    /// follows the held match's carries the hold at 0.32 likeness and lets
    /// go at 0.25; without them, or with two near faces, a new id lets go.
    #[test]
    fn a_followed_id_carries_the_hold_only_while_it_still_looks_like_them() {
        let start = Instant::now();
        let then = start + RECOGNISE_EVERY;
        let mut held = Held::new(true).following(true);
        held.matched(start, Some("f3".to_owned()));
        // Two near faces never follow, nor an id that follows another.
        assert!(!held.follow(then, Some("f4"), Some("f3"), 2));
        assert!(!held.follow(then, Some("f4"), Some("f2"), 1));
        assert!(!held.follow(then, Some("f4"), None, 1));
        assert!(!held.keeps_print(then, Some(0.32), Some("f4")));
        assert!(held.follow(then, Some("f4"), Some("f3"), 1));
        assert!(held.keeps_print(then, Some(0.32), Some("f4")));
        assert!(!held.keeps_print(then, Some(0.25), Some("f4")));
        // Carried by that print: the new id is theirs, the old no longer.
        assert!(!held.carry(Some("f5")));
        assert!(held.carry(Some("f4")));
        assert!(held.keeps_unprinted(then, true, Some("f4")));
        assert!(!held.keeps_print(then, Some(0.32), Some("f3")));
        // Past the hold, nothing follows.
        let mut late = Held::new(true).following(true);
        late.matched(start, Some("f3".to_owned()));
        assert!(!late.follow(start + KNOWN_HOLD, Some("f4"), Some("f3"), 1));
        // Without the switches, a followed id lets go as any new id does.
        for mut off in [Held::new(true), Held::new(false).following(true)] {
            off.matched(start, Some("f3".to_owned()));
            assert!(!off.follow(then, Some("f4"), Some("f3"), 1));
            assert!(!off.keeps_print(then, Some(0.32), Some("f4")));
        }
    }

    /// #4885, the Reviewer-lead's P2 on #4917: a followed id carries the hold
    /// only once a print of it passes the hold's bar. Followed but not
    /// printed (turned, too small), it is another id, and the one known goes,
    /// as before the followed id: their name is never kept on it unprinted.
    #[test]
    fn a_followed_id_carries_the_hold_only_once_its_print_passes() {
        let start = Instant::now();
        let then = start + RECOGNISE_EVERY;
        let mut held = Held::new(true).following(true);
        held.matched(start, Some("f3".to_owned()));
        held.follow(then, Some("f4"), Some("f3"), 1);
        assert!(!held.keeps_unprinted(then, true, Some("f4")));
        // Nor is it carried by a print of nothing.
        assert!(!held.carry(None));
        assert!(!held.keeps_unprinted(then, true, Some("f4")));
        let mut printed = Held::new(true).following(true);
        printed.matched(start, Some("f3".to_owned()));
        printed.follow(then, Some("f4"), Some("f3"), 1);
        assert!(printed.keeps_print(then, Some(0.32), Some("f4")));
        assert!(printed.carry(Some("f4")));
        assert!(printed.keeps_unprinted(then, true, Some("f4")));
    }

    /// LAMP_FACE_REFOUND on in the product beside the known hold: a followed
    /// id always comes after a look with a near face but not the match's id,
    /// so main.rs's order (`looked`, `follow`, `printed`, `keeps_print`,
    /// `carry`) has the gap's print decide first (#5546). Someone else on
    /// the followed id, 0.32 to the held person's kept prints but under
    /// `SAME_PERSON` to the eyes' own print of them, is let go; the same
    /// face carries.
    #[test]
    fn a_followed_id_after_its_gap_carries_only_a_print_read_as_theirs() {
        let print = |own: f32| -> Vec<f32> {
            let rest = (1.0 - own * own).sqrt();
            (0..PRINT)
                .map(|n| match n {
                    0 => own,
                    1 => rest,
                    _ => 0.0,
                })
                .collect()
        };
        let start = Instant::now();
        let then = start + Duration::from_millis(500);
        for (own, carries) in [(0.20, false), (0.30, false), (0.50, true)] {
            let mut held = Held::new(true).following(true);
            held.matched_print(start, Some("f3".to_owned()), &print(1.0));
            // A look: their id gone, a near face on a new id beside it.
            held.looked(|id| id == "f4", true);
            assert!(held.follow(then, Some("f4"), Some("f3"), 1));
            held.printed(&print(own), Some("f4"));
            assert_eq!(
                held.keeps_print(then, Some(0.32), Some("f4")),
                carries,
                "own print {own}"
            );
            assert_eq!(held.carry(Some("f4")), carries, "own print {own}");
        }
    }

    /// The Reviewer-lead's HOLD on #5546: looks every 0.1 s, the known
    /// person's box, nobody for `away_ms` before 1.0 s, then someone else's
    /// box over their last one (overlap above 0.2 within 1.5 s, so it
    /// inherits their passing id), never printed (turned, too small); with
    /// `away_ms` 0 it is the known person's own box going on. They match at
    /// the check at 0 s; checks follow every 2 s, as main.rs's unprinted
    /// branch takes them. Whether the known name is still out at 2.5 s and
    /// 3.5 s. With `print` the checks after 0 s print the near face at
    /// `(kept, own)`: `kept` its likeness to the known person's kept prints,
    /// matching nobody, and `own` its likeness to the print read at the 0 s
    /// match, as main.rs's printed branch takes them (a held print carries
    /// a new id, [`Held::carry`]). The face after the gap is at `back_at`:
    /// `OTHER_BOX` (inherits their id), `THEIR_BOX`, or `MOVED_BOX` (a new
    /// id, by no overlap with their last box).
    fn swap_into_known_place(
        on: bool,
        away_ms: u64,
        back_at: [f32; 4],
        print: Option<(f32, f32)>,
    ) -> (bool, bool) {
        let back = |own: f32| -> Vec<f32> {
            let rest = (1.0 - own * own).sqrt();
            (0..PRINT)
                .map(|n| match n {
                    0 => own,
                    1 => rest,
                    _ => 0.0,
                })
                .collect()
        };
        let at_match = back(1.0);
        let start = Instant::now();
        let mut ids = crate::bus_out::Ids::default();
        let mut held = Held::new(on);
        let mut named = false;
        let mut at = Vec::new();
        for ms in (0..=3500u64).step_by(100) {
            let boxes: &[[f32; 4]] = match ms {
                ms if ms < 1000 - away_ms => &[THEIR_BOX],
                ms if ms < 1000 => &[],
                _ => &[back_at],
            };
            let look: Vec<String> = ids
                .of(boxes, ms * 1000)
                .iter()
                .map(|id| format!("f{id}"))
                .collect();
            let id = look.first().cloned();
            held.looked(
                |matched| look.iter().any(|seen| seen == matched),
                !look.is_empty(),
            );
            if ms == 1000 {
                let new_id = back_at == MOVED_BOX;
                assert_eq!(
                    id.as_deref(),
                    Some(if new_id { "f2" } else { "f1" }),
                    "a box over theirs has their id, one off it a new one"
                );
            }
            if ms % RECOGNISE_EVERY.as_millis() as u64 == 0 {
                let now = start + Duration::from_millis(ms);
                if ms == 0 {
                    held.matched_print(now, id.clone(), &at_match);
                    named = true;
                } else if !(named
                    && match print {
                        Some((kept, own)) => {
                            held.printed(&back(own), id.as_deref());
                            let keeps = held.keeps_print(now, Some(kept), id.as_deref());
                            if keeps {
                                held.carry(id.as_deref());
                            }
                            keeps
                        }
                        None => held.keeps_unprinted(now, id.is_some(), id.as_deref()),
                    })
                {
                    held.let_go();
                    named = false;
                }
            }
            if ms == 2500 || ms == 3500 {
                at.push(named);
            }
        }
        (at[0], at[1])
    }

    /// The known person's box in `swap_into_known_place`.
    const THEIR_BOX: [f32; 4] = [0.40, 0.30, 0.60, 0.60];
    /// A box over theirs, overlap above 0.2: it inherits their passing id.
    const OTHER_BOX: [f32; 4] = [0.45, 0.32, 0.65, 0.62];
    /// A box off theirs, no overlap: a new passing id.
    const MOVED_BOX: [f32; 4] = [0.62, 0.30, 0.82, 0.60];

    #[test]
    fn swap_into_known_place_lets_go_at_the_base_time_with_the_hold_on() {
        // Off: the 2 s check lets go, so nobody is named at 2.5 s or 3.5 s.
        assert_eq!(
            swap_into_known_place(false, 500, OTHER_BOX, None),
            (false, false)
        );
        // On: the same. Before the fix the one who sat down kept the name
        // to the 4 s check, named at both.
        assert_eq!(
            swap_into_known_place(true, 500, OTHER_BOX, None),
            (false, false)
        );
    }

    /// The hold's purpose kept: the known person stays in place unprinted
    /// (turned) through the 2 s check; its 4 s bound is tested above.
    #[test]
    fn swap_into_known_place_none_the_known_one_stays_through_a_missed_check() {
        assert_eq!(
            swap_into_known_place(true, 0, OTHER_BOX, None),
            (true, true)
        );
        assert_eq!(
            swap_into_known_place(false, 0, OTHER_BOX, None),
            (false, false)
        );
    }

    /// The Reviewer-lead's HOLD at 180cc84ebb: the one who sits into the
    /// known person's place after a gap prints 0.35 alike to them (a close
    /// family face), above `HOLD_LIKENESS` and under `SAME_PERSON`, and 0.30
    /// to the print read at their match. The id inherited across a gap no
    /// longer keeps the name: let go at the 2 s check, as with the hold off.
    #[test]
    fn printed_swap_into_known_place_lets_go_at_the_base_time_with_the_hold_on() {
        for on in [false, true] {
            assert_eq!(
                swap_into_known_place(on, 500, OTHER_BOX, Some((0.35, 0.30))),
                (false, false)
            );
        }
    }

    /// The known person themself, printed at 0.35 (their flicker under
    /// `SAME_PERSON`), staying in place with no gap: still held.
    #[test]
    fn printed_known_one_stays_through_a_missed_check() {
        assert_eq!(
            swap_into_known_place(true, 0, OTHER_BOX, Some((0.35, 0.80))),
            (true, true)
        );
        assert_eq!(
            swap_into_known_place(false, 0, OTHER_BOX, Some((0.35, 0.80))),
            (false, false)
        );
    }

    /// #5546 on lamp-52e6: one to five looks with no box, then the known
    /// person's own face back at their box, printed at 0.35 to their kept
    /// prints and at `SAME_PERSON` or more to the print read at their match:
    /// the face is read as theirs again, so the hold goes on.
    #[test]
    fn same_face_back_after_missed_looks_keeps_the_hold_with_the_hold_on() {
        for away_ms in [100, 200, 300, 500] {
            for own in [SAME_PERSON, 0.80] {
                assert_eq!(
                    swap_into_known_place(true, away_ms, THEIR_BOX, Some((0.35, own))),
                    (true, true),
                    "{away_ms} ms away, {own} to their own print"
                );
                assert_eq!(
                    swap_into_known_place(false, away_ms, THEIR_BOX, Some((0.35, own))),
                    (false, false)
                );
            }
        }
    }

    /// The known person's own box on a new passing id (no overlap with
    /// their last box), with or without a gap: printed as theirs, the hold
    /// goes on and moves to the new id; printed as someone else's, or not
    /// printed, it lets go at the base time.
    #[test]
    fn same_face_on_a_new_id_keeps_the_hold_with_the_hold_on() {
        for away_ms in [0, 200, 500] {
            assert_eq!(
                swap_into_known_place(true, away_ms, MOVED_BOX, Some((0.35, 0.80))),
                (true, true),
                "{away_ms} ms away"
            );
            assert_eq!(
                swap_into_known_place(true, away_ms, MOVED_BOX, Some((0.35, 0.30))),
                (false, false),
                "{away_ms} ms away, someone else"
            );
            assert_eq!(
                swap_into_known_place(true, away_ms, MOVED_BOX, None),
                (false, false),
                "{away_ms} ms away, unprinted"
            );
        }
    }

    /// Another face at the known person's very box after the gap, 0.35 to
    /// their kept prints but under `SAME_PERSON` to the print read at their
    /// match: the box and its inherited id never keep the name, even after
    /// a gap short enough to be a flicker.
    #[test]
    fn different_face_at_the_same_box_after_missed_looks_lets_go_with_the_hold_on() {
        for away_ms in [100, 200, 300, 500] {
            for own in [SAME_PERSON - 0.001, 0.30, 0.0] {
                assert_eq!(
                    swap_into_known_place(true, away_ms, THEIR_BOX, Some((0.35, own))),
                    (false, false),
                    "{away_ms} ms away, {own} to their own print"
                );
            }
        }
    }

    /// Up to `UNBROKEN_MISSES` looks with no face, then their box back with
    /// their id, never printed: a detector's flicker, held. One look more
    /// and the face is unreadable, so it lets go at the base time.
    #[test]
    fn face_less_looks_within_the_bound_keep_the_hold_unprinted() {
        let bound = u64::from(UNBROKEN_MISSES) * 100;
        for away_ms in [100, bound] {
            assert_eq!(
                swap_into_known_place(true, away_ms, THEIR_BOX, None),
                (true, true),
                "{away_ms} ms away"
            );
        }
        for away_ms in [bound + 100, 500] {
            assert_eq!(
                swap_into_known_place(true, away_ms, THEIR_BOX, None),
                (false, false),
                "{away_ms} ms away"
            );
        }
    }

    /// Lamp-52e6 on #5546: the known person stays in place, their box found
    /// in about 13 looks of every 14 (one look in 14 finds no face, then
    /// their box again, with the same passing id by the box overlap). Looks
    /// every 0.1 s, matched at 0 s, unprinted (turned) checks every 2 s.
    /// Whether they are still named at the 2 s check and at 3.9 s.
    fn known_with_flicker(on: bool) -> (bool, bool) {
        let start = Instant::now();
        let mut ids = crate::bus_out::Ids::default();
        let mut held = Held::new(on);
        let mut named = false;
        let mut at = Vec::new();
        for ms in (0..=3900u64).step_by(100) {
            let boxes: &[[f32; 4]] = if (ms / 100) % 14 == 7 {
                &[]
            } else {
                &[THEIR_BOX]
            };
            let look: Vec<String> = ids
                .of(boxes, ms * 1000)
                .iter()
                .map(|id| format!("f{id}"))
                .collect();
            let id = look.first().cloned();
            held.looked(
                |matched| look.iter().any(|seen| seen == matched),
                !look.is_empty(),
            );
            if !boxes.is_empty() {
                assert_eq!(id.as_deref(), Some("f1"), "their box keeps their id");
            }
            if ms % RECOGNISE_EVERY.as_millis() as u64 == 0 {
                let now = start + Duration::from_millis(ms);
                if ms == 0 {
                    held.matched(now, id.clone());
                    named = true;
                } else if !(named && held.keeps_unprinted(now, id.is_some(), id.as_deref())) {
                    held.let_go();
                    named = false;
                }
            }
            if ms == 2000 || ms == 3900 {
                at.push(named);
            }
        }
        (at[0], at[1])
    }

    #[test]
    fn steady_known_one_with_detector_flicker_stays_held() {
        // Before: the missed look at 0.7 s ended the hold, let go at 2 s.
        assert_eq!(known_with_flicker(true), (true, true));
        assert_eq!(known_with_flicker(false), (false, false));
        // A look with another face and not theirs ends it for a near face at
        // once; a check with nobody near still keeps them within the bound.
        let start = Instant::now();
        let mut held = Held::new(true);
        held.matched(start, Some("f1".into()));
        held.looked(|_| false, true);
        assert!(!held.keeps_unprinted(start, true, Some("f1")));
        assert!(held.keeps_unprinted(start, false, None));
    }

    /// #5546 on lamp-52e6: the kit's screen blanks, 1.5 to 3 s, gave 15 to
    /// 30 looks with no face, far past `UNBROKEN_MISSES`. A check that finds
    /// nobody near keeps the one known up to `KNOWN_HOLD` however long the
    /// blank, and lets go at it.
    #[test]
    fn a_blank_past_the_face_less_bound_keeps_the_hold_while_nobody_is_near() {
        for blank in [5u64, 10, 20, 39] {
            let start = Instant::now();
            let mut held = Held::new(true);
            held.matched(start, Some("f1".into()));
            for _ in 0..blank {
                held.looked(|_| false, false);
            }
            let after = start + Duration::from_millis(blank * 100);
            assert!(held.keeps_unprinted(after, false, None), "{blank} looks");
            assert!(!held.keeps_unprinted(start + KNOWN_HOLD, false, None));
        }
    }

    /// The same blank as main.rs takes it: looks every 0.1 s, the known one
    /// matched at 0 s, 30 face-less looks from 0.5 s, then their box back,
    /// checks every 2 s unprinted. The 2 s check, in the blank, keeps them,
    /// so `known` is neither let go (deleted) nor rewritten; the 4 s one
    /// lets go at the bound.
    #[test]
    fn a_blank_of_face_less_looks_never_lets_go_or_rewrites_known_within_the_bound() {
        let start = Instant::now();
        let mut held = Held::new(true);
        let (mut named, mut let_go, mut written) = (false, Vec::new(), 0);
        for ms in (0..=4000u64).step_by(100) {
            let blank = (500..3500).contains(&ms);
            let id = (!blank).then_some("f1");
            held.looked(|matched| id == Some(matched), id.is_some());
            if ms % RECOGNISE_EVERY.as_millis() as u64 == 0 {
                let now = start + Duration::from_millis(ms);
                if ms == 0 {
                    held.matched(now, id.map(str::to_owned));
                    named = true;
                    written += 1;
                } else if named && held.keeps_unprinted(now, id.is_some(), id) {
                    // Held: `renew_known` only, no write.
                } else {
                    held.let_go();
                    named = false;
                    let_go.push(ms);
                }
            }
        }
        assert_eq!(written, 1, "known written once, at the match");
        assert_eq!(let_go, vec![4000], "let go only at the 4 s bound");
    }

    /// A far face (under `NEAR_ENOUGH`) or a flicker of one in a look that
    /// misses the known one is no one there: `any_near` is false, so their
    /// id back near and unprinted still keeps them. A near face ends it.
    #[test]
    fn a_far_or_flicker_face_does_not_cut_the_hold() {
        let face = |height: f32| crate::faces::Face {
            score: 0.9,
            x: 0.0,
            y: 0.0,
            width: height,
            height,
            marks: [(0.0, 0.0); 5],
        };
        let tall = 100.0;
        assert!(!any_near(&[], tall));
        assert!(!any_near(&[face(9.0)], tall));
        assert!(!any_near(&[face(2.0), face(9.9)], tall));
        assert!(any_near(&[face(2.0), face(10.0)], tall));
        let start = Instant::now();
        let then = start + RECOGNISE_EVERY;
        let mut held = Held::new(true);
        held.matched(start, Some("f1".into()));
        held.looked(|_| false, any_near(&[face(6.0)], tall));
        held.looked(|id| id == "f1", true);
        assert!(held.keeps_unprinted(then, true, Some("f1")));
        held.looked(|_| false, any_near(&[face(20.0)], tall));
        held.looked(|id| id == "f1", true);
        assert!(!held.keeps_unprinted(then, true, Some("f1")));
    }

    /// A near face seen but not printed after such a blank, even back on the
    /// match's id: its face cannot be read, so it lets go.
    #[test]
    fn a_near_unprinted_face_after_a_blank_lets_go() {
        for blank in [UNBROKEN_MISSES + 1, 5, 20] {
            let start = Instant::now();
            let mut held = Held::new(true);
            held.matched(start, Some("f1".into()));
            for _ in 0..blank {
                held.looked(|_| false, false);
            }
            held.looked(|id| id == "f1", true);
            let after = start + Duration::from_millis(u64::from(blank) * 100 + 100);
            assert!(!held.keeps_unprinted(after, true, Some("f1")), "{blank}");
            assert!(!held.keeps_unprinted(after, true, Some("f2")), "{blank}");
        }
    }

    /// The Reviewer-lead's P2 on #5546: checks as main.rs takes them, a look
    /// every 0.1 s, a check due by `recognise_due`, and a check look 152 ms
    /// longer for its print. The known person matches at the first check,
    /// then stays printed at 0.35 to their kept prints with no gap. The
    /// match is stamped `stamp_ms` after its look. Which checks hold them.
    fn held_checks_with_print_latency(stamp_ms: u64) -> Vec<u64> {
        const PRINT_MS: u64 = 152;
        let start = Instant::now();
        let mut held = Held::new(true);
        let mut looked_for = None;
        let mut named = false;
        let mut kept_at = Vec::new();
        let mut ms = 0u64;
        while ms <= 9000 {
            let now = start + Duration::from_millis(ms);
            held.looked(|id| id == "f1", true);
            if recognise_due(looked_for, false, now) {
                looked_for = Some(now);
                if ms == 0 {
                    held.matched(now + Duration::from_millis(stamp_ms), Some("f1".into()));
                    named = true;
                } else if named && held.keeps_print(now, Some(0.35), Some("f1")) {
                    kept_at.push(ms);
                } else {
                    held.let_go();
                    named = false;
                }
                ms += PRINT_MS;
            }
            ms += 100;
        }
        kept_at
    }

    #[test]
    fn a_recognition_blank_ends_within_four_seconds_with_the_print_latency() {
        // Stamped with the look's own time (main.rs's `checked`): one check
        // held, the next one, 4.1 s after the match's look, lets go.
        assert_eq!(held_checks_with_print_latency(0), vec![2052]);
        // Stamped after the print, as before: that check, 3.95 s after the
        // stamp, held too, the name kept past 6 s.
        assert_eq!(held_checks_with_print_latency(152), vec![2052, 4104]);
    }

    /// The Reviewer-lead's P2 on #5546: someone else sits into the known
    /// person's place with no gap, on their passing id, and is held once on
    /// the 0.30 bar alone (0.35 to the kept prints, 0.30 to the print read
    /// at the match). After one to five face-less looks they come back, on
    /// that id or a new one, printed as themself (1.0 to their own earlier
    /// print): their held print never became the reference, so they are
    /// let go.
    #[test]
    fn a_face_held_on_the_bar_alone_never_becomes_the_reference() {
        let print = |to_match: f32| -> Vec<f32> {
            let rest = (1.0 - to_match * to_match).sqrt();
            (0..PRINT)
                .map(|n| match n {
                    0 => to_match,
                    1 => rest,
                    _ => 0.0,
                })
                .collect()
        };
        let start = Instant::now();
        let then = start + RECOGNISE_EVERY;
        let back = then + Duration::from_millis(500);
        for missed in [1, 2, 3, 5] {
            for back_id in ["f1", "f2"] {
                let mut held = Held::new(true);
                held.matched_print(start, Some("f1".into()), &print(1.0));
                held.looked(|id| id == "f1", true);
                // Gapless: no decision, held on the bar.
                assert_eq!(held.printed(&print(0.30), Some("f1")), None);
                assert!(held.keeps_print(then, Some(0.35), Some("f1")));
                for _ in 0..missed {
                    held.looked(|_| false, false);
                }
                held.looked(|id| id == back_id, true);
                let read = held.printed(&print(0.30), Some(back_id));
                let (alike, same) = read.expect("a gap's return is decided");
                assert!(
                    (alike.unwrap() - 0.30).abs() < 1e-5,
                    "against the match's print"
                );
                assert!(!same, "{missed} looks, back on {back_id}");
                assert!(!held.keeps_print(back, Some(0.35), Some(back_id)));
            }
        }
    }

    #[test]
    fn a_camera_closed_lets_a_held_person_go_at_once() {
        let start = Instant::now();
        let mut held = Held::new(true);
        held.matched(start, None);
        held.let_go();
        assert!(!held.keeps(start));
        assert!(!held.keeps(start + Duration::from_millis(1)));
    }

    #[test]
    fn without_the_switch_nobody_is_held() {
        let start = Instant::now();
        let mut held = Held::new(false);
        held.matched(start, None);
        assert!(!held.on());
        assert!(!held.keeps(start));
        assert!(!held.keeps(start + RECOGNISE_EVERY));
    }

    /// #4493: `LAMP_FACE_KNOWN_HOLD=on` holds the known person through one
    /// missed check without the full crop; with neither switch, nobody.
    #[test]
    fn a_known_hold_without_full_crop_holds_one_missed_check() {
        let start = Instant::now();
        let mut held = Held::new(hold_on(false, true));
        held.matched(start, None);
        assert!(held.keeps(start + RECOGNISE_EVERY));
        assert!(!held.keeps(start + KNOWN_HOLD));
        let mut neither = Held::new(hold_on(false, false));
        neither.matched(start, None);
        assert!(!neither.keeps(start + Duration::from_millis(1)));
    }

    /// The owner, 9 Dec: the setup walk's "face photos" replace whoever was
    /// kept under the name just confirmed or with this face (a legacy save
    /// under another name on lamp-0c89 looped the rename question). Nobody
    /// else is touched.
    #[test]
    fn fresh_photos_forget_the_same_face_and_the_same_name_only() {
        let mut people = People::open(file("fresh-photos")).unwrap();
        people.remember("Old", vec![print(1.0)], 100).unwrap();
        people.remember("Minh", vec![print(5.0)], 100).unwrap();
        people.remember("Lan", vec![print(9.0)], 100).unwrap();
        let mut forgotten = people.forget_for_fresh("Minh", &[print(1.0)]);
        forgotten.sort();
        assert_eq!(forgotten, ["Minh", "Old"]);
        assert_eq!(people.names(), ["Lan"]);
    }

    fn print(seed: f32) -> Vec<f32> {
        unit(
            (0..PRINT)
                .map(|i| ((i as f32 + 1.0) * seed).sin())
                .collect(),
        )
        .unwrap()
    }

    fn file(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("lamp-eyes-who-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        directory.join("people.json")
    }

    fn shots(axis: usize, count: usize) -> Vec<crate::angles::Shot> {
        (0..count)
            .map(|n| crate::angles::Shot {
                print: repair_print(axis + n),
                face: vec![n as u8; SIDE * SIDE * 3],
            })
            .collect()
    }

    fn four(base: usize) -> Vec<(lamp_msgs::face_angles::Angle, Vec<crate::angles::Shot>)> {
        use lamp_msgs::face_angles::Angle;
        // The front a little like itself; each angle its own axes.
        vec![
            (Angle::Front, shots(base, 3)),
            (Angle::Left, shots(base + 10, 3)),
            (Angle::Right, shots(base + 20, 2)),
            (Angle::Down, shots(base + 30, 1)),
        ]
    }

    fn mode(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    /// LAMP_FACE_ANGLES: a face kept by angle keeps each angle's prints and
    /// pictures, files of mode 0600 in a folder of 0700 named by their id,
    /// and is recognised by every angle's prints.
    #[test]
    fn a_face_by_angle_keeps_prints_and_pictures_and_is_known_by_each() {
        use lamp_msgs::face_angles::Angle;
        let path = file("angles-kept");
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        let (remembered, counts) = people
            .remember_angles("Minh", four(0), 100, Some((false, false, false)))
            .unwrap();
        assert_eq!(remembered.name, "Minh");
        assert_eq!(
            counts,
            vec![
                (Angle::Front, 3),
                (Angle::Left, 3),
                (Angle::Right, 2),
                (Angle::Down, 1)
            ]
        );
        let person = people.people[0].clone();
        assert_eq!(person.prints.len(), 3);
        // people.json keeps a summary only; the prints are beside the
        // pictures, in prints.json.
        assert_eq!(
            person.angles,
            std::collections::BTreeMap::from([
                ("front".to_owned(), 3),
                ("left".to_owned(), 3),
                ("right".to_owned(), 2),
                ("down".to_owned(), 1)
            ])
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains(r#""angles":{"down":1,"front":3,"left":3,"right":2}"#),
            "{text}"
        );
        let folder = crate::angles::faces_folder(&path).join(person.faces_key());
        assert_eq!(mode(&crate::angles::faces_folder(&path)), 0o700);
        assert_eq!(mode(&folder), 0o700);
        let beside = crate::angles::read_prints(&path, &person.faces_key()).unwrap();
        assert_eq!(
            beside["left"].images,
            ["left-1.png", "left-2.png", "left-3.png"]
        );
        assert_eq!(beside["down"].prints, vec![repair_print(30)]);
        assert_eq!(mode(&folder.join(crate::angles::PRINTS_FILE)), 0o600);
        for image in beside.values().flat_map(|angle| angle.images.iter()) {
            let bytes = std::fs::read(folder.join(image)).unwrap();
            assert!(bytes.starts_with(b"\x89PNG"));
            assert_eq!(mode(&folder.join(image)), 0o600);
        }
        // Known by a down print alone, as by a front one.
        assert_eq!(people.who(&repair_print(30)).unwrap().0, "Minh");
        assert_eq!(people.who(&repair_print(11)).unwrap().0, "Minh");
        // Read back as written.
        let again = People::open(path.clone()).unwrap().with_stable_ids(true);
        assert_eq!(again.people[0].angles, person.angles);
        assert_eq!(again.people[0].angle_prints, person.angle_prints);
        assert_eq!(again.who(&repair_print(30)).unwrap().0, "Minh");
        // prints.json gone: known by the front prints alone, not refused.
        std::fs::remove_file(folder.join(crate::angles::PRINTS_FILE)).unwrap();
        let without = People::open(path.clone()).unwrap().with_stable_ids(true);
        assert!(without.who(&repair_print(30)).is_none());
        assert_eq!(without.who(&repair_print(0)).unwrap().0, "Minh");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// The pictures go with their prints: at a forget, at a remembering
    /// again, and from a folder no person names at the next start.
    #[test]
    fn a_forget_and_a_remembering_again_remove_the_pictures() {
        let path = file("angles-forget");
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        people.remember_angles("Minh", four(0), 100, None).unwrap();
        let key = people.people[0].faces_key();
        let folder = crate::angles::faces_folder(&path).join(&key);
        assert!(folder.join("down-1.png").exists());
        // Again with fewer angles: the down picture goes.
        use lamp_msgs::face_angles::Angle;
        people
            .remember_angles("Minh", vec![(Angle::Front, shots(0, 3))], 200, None)
            .unwrap();
        assert!(folder.join("front-1.png").exists());
        assert!(!folder.join("down-1.png").exists());
        assert!(!folder.join("left-1.png").exists());
        // Again by a plain remembering: no angles, no pictures.
        people.remember("Minh", vec![repair_print(0)], 300).unwrap();
        assert!(!folder.exists());
        people.remember_angles("Minh", four(0), 400, None).unwrap();
        assert!(folder.join("left-2.png").exists());
        assert!(people.forget("Minh").unwrap().forgot);
        assert!(!folder.exists());
        // A folder nobody names (a save cut before naming it) goes at start.
        let stray = crate::angles::faces_folder(&path).join("p-0000000000000000");
        std::fs::create_dir_all(&stray).unwrap();
        std::fs::write(stray.join("front-1.png"), b"x").unwrap();
        People::open(path.clone()).unwrap();
        assert!(!stray.exists());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// A people file from before angles loads and recognises as it did, and
    /// its first save writes no `angles`.
    #[test]
    fn a_people_file_without_angles_still_loads_and_works() {
        let path = file("angles-old-file");
        let old = serde_json::json!({
            "version": 1,
            "people": [{"name": "Lan", "prints": [repair_print(3)], "added_unix_s": 5}],
        });
        std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(people.names(), ["Lan"]);
        assert!(people.people[0].angles.is_empty());
        assert_eq!(people.who(&repair_print(3)).unwrap().0, "Lan");
        people.tell_visits("Lan", true).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("angles"));
        assert!(!crate::angles::faces_folder(&path).exists());
        // A later build's angle is read past.
        let later = serde_json::json!({
            "version": 1,
            "people": [{"name": "Lan", "prints": [repair_print(3)], "added_unix_s": 5,
                "angles": {"up": 2}}],
        });
        std::fs::write(&path, serde_json::to_vec(&later).unwrap()).unwrap();
        let people = People::open(path.clone()).unwrap();
        assert_eq!(people.who(&repair_print(3)).unwrap().0, "Lan");
        // An angle's name that is a path sets the person aside.
        let bad = serde_json::json!({
            "version": 1,
            "people": [{"name": "Lan", "prints": [repair_print(3)], "added_unix_s": 5,
                "angles": {"../x": 1}}],
        });
        std::fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(People::open(path.clone()).unwrap().names().is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// An angle's frame like someone else's is not kept with this face, and
    /// a capture with no front keeps nothing.
    #[test]
    fn an_angle_like_another_person_is_left_out_and_front_is_required() {
        use lamp_msgs::face_angles::Angle;
        let path = file("angles-other");
        let mut people = People::open(path.clone()).unwrap();
        people.remember("Lan", vec![repair_print(10)], 1).unwrap();
        let (_, counts) = people.remember_angles("Minh", four(0), 100, None).unwrap();
        // Left's first frame is Lan's print: two of three kept.
        assert!(counts.contains(&(Angle::Left, 2)));
        assert_eq!(people.who(&repair_print(10)).unwrap().0, "Lan");
        assert!(matches!(
            people.remember_angles("Ana", vec![(Angle::Left, shots(40, 1))], 100, None),
            Err(Refused::Store(_))
        ));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// people.json keeps its size: twenty people with all four angles stay
    /// within what an older build reads, the prints beside the pictures.
    #[test]
    fn twenty_people_by_angle_keep_the_people_file_small() {
        use lamp_msgs::face_angles::Angle;
        let path = file("angles-twenty");
        let mut people = People::open(path.clone()).unwrap();
        // Dense prints, as the recogniser's are: about 1.6 KB each in JSON.
        let dense = |person: usize, angle: usize| -> Vec<crate::angles::Shot> {
            (0..3)
                .map(|n| crate::angles::Shot {
                    print: print(
                        1.0 + person as f32 * 0.37 + angle as f32 * 0.051 + n as f32 * 0.013,
                    ),
                    face: vec![0; SIDE * SIDE * 3],
                })
                .collect()
        };
        for n in 0..MOST_PEOPLE {
            let name = format!("Person {}", char::from(b'a' + n as u8));
            let captures = Angle::ALL
                .iter()
                .enumerate()
                .map(|(at, angle)| (*angle, dense(n, at)))
                .collect();
            people.remember_angles(&name, captures, 100, None).unwrap();
        }
        let size = std::fs::metadata(&path).unwrap().len();
        assert!(size <= MOST_FILE_BYTES / 2, "{size}");
        assert_eq!(people.people.len(), MOST_PEOPLE);
        assert!(
            people
                .people
                .iter()
                .all(|person| person.angles.contains_key("front"))
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_angle_asks_are_read_alone_and_strictly() {
        use lamp_msgs::face_angles::Angle;
        assert_eq!(
            ask_of(br#"{"angle_capture":{"capture_id":"f3a9c2d4e5b60718","angle":"left"}}"#),
            Some(Ask::AngleCapture {
                capture_id: "f3a9c2d4e5b60718".into(),
                angle: Angle::Left,
                also: Vec::new(),
            })
        );
        assert_eq!(
            ask_of(br#"{"angle_capture":{"capture_id":"f3a9c2d4e5b60718","angle":"left","also":["right","down"]}}"#),
            Some(Ask::AngleCapture {
                capture_id: "f3a9c2d4e5b60718".into(),
                angle: Angle::Left,
                also: vec![Angle::Right, Angle::Down],
            })
        );
        assert_eq!(
            ask_of(br#"{"angle_capture":{"capture_id":"f3a9c2d4e5b60718","angle":"left","also":["up"]}}"#),
            None
        );
        assert_eq!(ask_of(br#"{"angle_facing":true}"#), Some(Ask::AngleFacing));
        assert_eq!(
            ask_of(br#"{"angle_preview":"f3a9c2d4e5b60718"}"#),
            Some(Ask::AnglePreview("f3a9c2d4e5b60718".into()))
        );
        assert_eq!(
            ask_of(br#"{"angle_drop":"f3a9c2d4e5b60718"}"#),
            Some(Ask::AngleDrop("f3a9c2d4e5b60718".into()))
        );
        assert_eq!(
            ask_of(
                br#"{"remember_angles":{"name":"Minh","captures":{"front":"0000000000000001","down":"0000000000000002"},"one_face":true,"replace":true}}"#
            ),
            Some(Ask::RememberAngles {
                name: "Minh".into(),
                captures: vec![
                    (Angle::Front, "0000000000000001".into()),
                    (Angle::Down, "0000000000000002".into())
                ],
                one_face: Some((true, false, false)),
                fresh: false,
            })
        );
        // The walk's "face photos" step: fresh, the person replaced.
        assert_eq!(
            ask_of(
                br#"{"remember_angles":{"name":"Minh","captures":{"front":"0000000000000001"},"one_face":true,"fresh":true}}"#
            ),
            Some(Ask::RememberAngles {
                name: "Minh".into(),
                captures: vec![(Angle::Front, "0000000000000001".into())],
                one_face: Some((false, false, false)),
                fresh: true,
            })
        );
        for refused in [
            &br#"{"angle_capture":{"capture_id":"f3a9c2d4e5b60718","angle":"up"}}"#[..],
            br#"{"angle_capture":{"capture_id":"../x","angle":"left"}}"#,
            br#"{"angle_preview":"f3a9c2d4e5b60718","angle_drop":"f3a9c2d4e5b60718"}"#,
            br#"{"angle_preview":"f3a9c2d4e5b60718","forget":"Minh"}"#,
            br#"{"remember_angles":{"name":"Minh","captures":{}}}"#,
        ] {
            assert_eq!(
                ask_of(refused),
                None,
                "{}",
                String::from_utf8_lossy(refused)
            );
        }
    }

    fn repair_print(axis: usize) -> Vec<f32> {
        let mut print = vec![0.0; PRINT];
        print[axis] = 1.0;
        print
    }

    fn repair_people(label: &str) -> People {
        let mut people = People::open(file(label)).unwrap().with_stable_ids(true);
        people
            .remember("Fixture Original", vec![repair_print(0)], 101)
            .unwrap();
        people
            .remember_one("Fixture Target", vec![repair_print(0)], 202, true, false)
            .unwrap();
        people
            .remember("Fixture Other", vec![repair_print(1)], 303)
            .unwrap();
        people.people[0].familiar = Some(4.5);
        people.people[0].tell_visits = Some(true);
        people.people[1].tell_visits = Some(true);
        people.scored_at = Some(404);
        people.counted = vec![("Fixture Target".into(), 505)];
        people.unscored = vec!["Fixture Target".into()];
        people.save(&people.people).unwrap();
        people
    }

    #[test]
    fn repair_reserves_the_whole_record_then_replaces_only_prints_and_visit_consent() {
        use std::os::unix::fs::PermissionsExt;
        let mut people = repair_people("repair-preserves");
        let before = people.people.clone();
        let bytes = std::fs::read(&people.path).unwrap();
        let counted = people.counted.clone();
        let unscored = people.unscored.clone();
        let target = people.repair_target("fixture target").unwrap();
        assert_eq!(people.people, before, "staging removes no record");
        assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
        assert_eq!(people.who(&repair_print(0)).unwrap().0, "Fixture Target");
        assert_eq!(
            people.remember_one("Fixture Target", vec![repair_print(2)], 606, true, true),
            Err(Refused::NotLikeThem),
            "the reserved name cannot be taken by ordinary remembering"
        );
        assert_eq!(
            people.id_of("Fixture Target"),
            Some(lamp_msgs::known::person_id("Fixture Original")),
            "the repair starts from a renamed person's original memory ID"
        );
        let untouched = people.path.with_file_name("unrelated-private-state");
        std::fs::write(&untouched, b"synthetic memory and rules marker").unwrap();
        let prints = vec![repair_print(2), repair_print(3)];
        people.replace_prints(target, prints.clone()).unwrap();
        let mut expected = before;
        expected[0].prints = prints;
        expected[0].tell_visits = None;
        assert_eq!(people.people, expected);
        assert_eq!(people.scored_at, Some(404));
        assert_eq!(people.counted, counted);
        assert_eq!(people.unscored, unscored);
        assert_eq!(people.tellable(), ["Fixture Other"]);
        assert_eq!(
            std::fs::read(&untouched).unwrap(),
            b"synthetic memory and rules marker"
        );
        let reopened = People::open(people.path.clone())
            .unwrap()
            .with_stable_ids(true);
        assert_eq!(reopened.people, expected);
        assert_eq!(reopened.scored_at, people.scored_at);
        assert_eq!(
            std::fs::metadata(&people.path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }

    #[test]
    fn repair_never_allocates_an_id_for_a_legacy_record() {
        let mut people = People::open(file("repair-no-id"))
            .unwrap()
            .with_stable_ids(false);
        people
            .remember("Fixture Target", vec![repair_print(0)], 101)
            .unwrap();
        let target = people.repair_target("Fixture Target").unwrap();
        people
            .replace_prints(target, vec![repair_print(2)])
            .unwrap();
        assert_eq!(people.people[0].id, None);
        let kept: Kept = serde_json::from_slice(&std::fs::read(&people.path).unwrap()).unwrap();
        assert_eq!(kept.people[0].id, None);
        assert_eq!(kept.people[0].name, "Fixture Target");
        assert_eq!(kept.people[0].added_unix_s, 101);
    }

    #[test]
    fn repair_targets_are_missing_or_bound_to_their_original_live_store() {
        let people = repair_people("repair-target-owner");
        assert!(people.repair_target("Fixture Missing").is_none());
        assert!(people.repair_target("not/a/name").is_none());
        let target = people.repair_target("Fixture Target").unwrap();
        let mut reopened = People::open(people.path.clone())
            .unwrap()
            .with_stable_ids(true);
        let bytes = std::fs::read(&people.path).unwrap();
        assert_eq!(
            reopened.replace_prints(target, vec![repair_print(2)]),
            Err(RepairError::TargetChanged)
        );
        assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
        let target = people.repair_target("Fixture Target").unwrap();
        let mut elsewhere = repair_people("repair-target-elsewhere");
        assert_eq!(
            elsewhere.replace_prints(target, vec![repair_print(2)]),
            Err(RepairError::TargetChanged)
        );
    }

    #[test]
    fn repair_refuses_every_changed_target_field() {
        for field in ["name", "id", "prints", "added", "familiar", "visits"] {
            let mut people = repair_people(&format!("repair-changed-{field}"));
            let target = people.repair_target("Fixture Target").unwrap();
            let person = &mut people.people[0];
            match field {
                "name" => person.name = "Fixture Renamed".into(),
                "id" => person.id = Some(lamp_msgs::known::person_id("Fixture Different")),
                "prints" => person.prints = vec![repair_print(4)],
                "added" => person.added_unix_s += 1,
                "familiar" => person.familiar = Some(5.0),
                "visits" => person.tell_visits = None,
                _ => unreachable!(),
            }
            // Exercise the snapshot comparison itself, independently of the
            // save revision: a future in-memory metadata change must refuse too.
            let before = people.people.clone();
            let bytes = std::fs::read(&people.path).unwrap();
            assert_eq!(
                people.replace_prints(target, vec![repair_print(2)]),
                Err(RepairError::TargetChanged),
                "{field}"
            );
            assert_eq!(people.people, before);
            assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
        }
    }

    #[test]
    fn repair_refuses_deleted_renamed_and_deleted_then_recreated_targets() {
        for change in ["deleted", "renamed", "recreated"] {
            let mut people = repair_people(&format!("repair-{change}"));
            let target = people.repair_target("Fixture Target").unwrap();
            let original = people.people.clone();
            if change == "renamed" {
                people
                    .remember_one("Fixture Renamed", vec![repair_print(0)], 606, true, false)
                    .unwrap();
            } else {
                people.forget_at("Fixture Target", 606).unwrap();
                if change == "recreated" {
                    people.people = original;
                    people.save(&people.people).unwrap();
                }
            }
            let before = people.people.clone();
            let bytes = std::fs::read(&people.path).unwrap();
            assert_eq!(
                people.replace_prints(target, vec![repair_print(2)]),
                Err(RepairError::TargetChanged),
                "{change}"
            );
            assert_eq!(people.people, before);
            assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
        }
    }

    #[test]
    fn repair_cas_rejects_a_second_snapshot_and_an_intervening_save_even_if_restored() {
        let mut people = repair_people("repair-cas");
        let first = people.repair_target("Fixture Target").unwrap();
        let second = people.repair_target("Fixture Target").unwrap();
        people.replace_prints(first, vec![repair_print(2)]).unwrap();
        let bytes = std::fs::read(&people.path).unwrap();
        assert_eq!(
            people.replace_prints(second, vec![repair_print(3)]),
            Err(RepairError::TargetChanged)
        );
        assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
        let target = people.repair_target("Fixture Target").unwrap();
        let before = people.people.clone();
        people.tell_visits("Fixture Target", true).unwrap();
        people.tell_visits("Fixture Target", false).unwrap();
        assert_eq!(people.people, before);
        assert_eq!(
            people.replace_prints(target, vec![repair_print(4)]),
            Err(RepairError::TargetChanged),
            "a change and restoration cannot revive a staged repair"
        );
    }

    #[test]
    fn repair_rejects_invalid_embeddings_without_changing_memory_or_disk() {
        let mut nan = repair_print(2);
        nan[3] = f32::NAN;
        let mut infinite = repair_print(2);
        infinite[3] = f32::INFINITY;
        let mut negative_infinite = repair_print(2);
        negative_infinite[3] = f32::NEG_INFINITY;
        let mut scaled = repair_print(2);
        scaled[2] = 0.1;
        let mut people = repair_people("repair-invalid");
        let before = people.people.clone();
        let bytes = std::fs::read(&people.path).unwrap();
        for prints in [
            vec![],
            vec![repair_print(2); MOST_PRINTS + 1],
            vec![vec![1.0; PRINT - 1]],
            vec![vec![1.0; PRINT + 1]],
            vec![nan],
            vec![infinite],
            vec![negative_infinite],
            vec![vec![0.0; PRINT]],
            vec![vec![f32::MAX; PRINT]],
            vec![scaled],
        ] {
            let target = people.repair_target("Fixture Target").unwrap();
            assert_eq!(
                people.replace_prints(target, prints),
                Err(RepairError::InvalidPrints)
            );
            assert_eq!(people.people, before);
            assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
        }
    }

    #[test]
    fn repair_rejects_any_print_matching_another_person_even_when_the_target_matches_better() {
        let mut people = repair_people("repair-other-person");
        let before = people.people.clone();
        let bytes = std::fs::read(&people.path).unwrap();
        let mut shared = vec![0.0; PRINT];
        shared[0] = 0.8;
        shared[1] = 0.6;
        assert_eq!(people.who(&shared).unwrap().0, "Fixture Target");
        for prints in [
            vec![repair_print(1)],
            vec![repair_print(2), repair_print(1)],
            vec![shared],
        ] {
            let target = people.repair_target("Fixture Target").unwrap();
            assert_eq!(
                people.replace_prints(target, prints),
                Err(RepairError::KnownElsewhere)
            );
            assert_eq!(people.people, before);
            assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
        }
    }

    #[test]
    fn repair_write_faults_leave_ram_matching_the_visible_old_or_new_file() {
        for step in [
            RepairStep::Write,
            RepairStep::SyncFile,
            RepairStep::Rename,
            RepairStep::SyncDirectory,
        ] {
            let mut people = repair_people(&format!("repair-fault-{step:?}"));
            let target = people.repair_target("Fixture Target").unwrap();
            let mut expected = people.people.clone();
            let changed = step == RepairStep::SyncDirectory;
            let prints = vec![repair_print(2)];
            if changed {
                expected[0].prints = prints.clone();
                expected[0].tell_visits = None;
            }
            let result = people.replace_prints_at(target, prints, |at| {
                if at == step {
                    Err(io::Error::other("injected repair boundary"))
                } else {
                    Ok(())
                }
            });
            assert_eq!(
                result,
                Err(if changed {
                    RepairError::Indeterminate
                } else {
                    RepairError::NotWritten
                })
            );
            assert_eq!(people.people, expected, "{step:?}");
            assert_eq!(
                std::fs::symlink_metadata(people.path.with_file_name("people.json.repair.new"))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::NotFound,
                "the exact repair temporary is gone before startup cleanup"
            );
            let reopened = People::open(people.path.clone())
                .unwrap()
                .with_stable_ids(true);
            assert_eq!(reopened.people, expected, "{step:?}");
            assert_eq!(
                reopened.id_of("Fixture Target"),
                Some(lamp_msgs::known::person_id("Fixture Original"))
            );
        }
    }

    #[test]
    fn repair_syncs_the_file_before_rename_and_the_directory_before_success() {
        let mut people = repair_people("repair-durable-order");
        let target = people.repair_target("Fixture Target").unwrap();
        let path = people.path.clone();
        let before = people.people.clone();
        let mut expected = before.clone();
        expected[0].prints = vec![repair_print(2)];
        expected[0].tell_visits = None;
        let mut reached = Vec::new();
        people
            .replace_prints_at(target, vec![repair_print(2)], |step| {
                reached.push(step);
                let visible: Kept = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                assert_eq!(
                    visible.people,
                    if step == RepairStep::SyncDirectory {
                        expected.clone()
                    } else {
                        before.clone()
                    }
                );
                Ok(())
            })
            .unwrap();
        assert_eq!(
            reached,
            [
                RepairStep::Write,
                RepairStep::SyncFile,
                RepairStep::Rename,
                RepairStep::SyncDirectory
            ]
        );
        assert_eq!(people.people, expected);
    }

    #[test]
    fn open_discards_partial_and_complete_uncommitted_people_files_only() {
        for partial in [true, false] {
            let people = repair_people(&format!("repair-open-leftovers-{partial}"));
            let bytes = std::fs::read(&people.path).unwrap();
            let expected = people.people.clone();
            let mut staged = expected.clone();
            staged[0].prints = vec![repair_print(2)];
            let staged = serde_json::to_vec(&Kept {
                version: 1,
                scored_at_unix_s: people.scored_at,
                people: staged,
            })
            .unwrap();
            let unfinished = if partial {
                &staged[..staged.len() / 2]
            } else {
                &staged[..]
            };
            let directory = people.path.parent().unwrap();
            for name in ["people.json.new", "people.json.repair.new"] {
                std::fs::write(directory.join(name), unfinished).unwrap();
            }
            let untouched = directory.join("people.json.repair.new.keep");
            std::fs::write(&untouched, b"unrelated synthetic setting").unwrap();
            let reopened = People::open(people.path.clone()).unwrap();
            assert_eq!(reopened.people, expected);
            assert_eq!(reopened.scored_at, people.scored_at);
            assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
            for name in ["people.json.new", "people.json.repair.new"] {
                assert!(std::fs::symlink_metadata(directory.join(name)).is_err());
            }
            assert_eq!(
                std::fs::read(untouched).unwrap(),
                b"unrelated synthetic setting"
            );
        }
    }

    #[test]
    fn forget_removes_complete_uncommitted_people_copies_without_reopening() {
        let mut people = repair_people("forget-uncommitted-copies");
        let bytes = std::fs::read(&people.path).unwrap();
        let other = people.people[1].clone();
        let other_id = people.id_of("Fixture Other");
        let scored_at = people.scored_at;
        let directory = people.path.parent().unwrap().to_owned();
        for name in ["people.json.new", "people.json.repair.new"] {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(directory.join(name))
                .unwrap();
            file.write_all(&bytes).unwrap();
            let copy: Kept =
                serde_json::from_slice(&std::fs::read(directory.join(name)).unwrap()).unwrap();
            assert_eq!(copy.people, people.people);
        }
        let neighbor = directory.join("people.json.repair.new.keep");
        std::fs::write(&neighbor, b"unrelated synthetic setting").unwrap();

        assert_eq!(
            people.forget_at("Fixture Target", 606).unwrap(),
            Forgot {
                forgot: true,
                unsearched: 0
            }
        );
        // Check the actual forget result before open can clean anything up.
        for name in ["people.json.new", "people.json.repair.new"] {
            assert_eq!(
                std::fs::symlink_metadata(directory.join(name))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::NotFound
            );
        }
        let canonical: Kept =
            serde_json::from_slice(&std::fs::read(&people.path).unwrap()).unwrap();
        assert_eq!(canonical.people.as_slice(), std::slice::from_ref(&other));
        assert_eq!(people.people, [other]);
        assert_eq!(canonical.scored_at_unix_s, scored_at);
        assert_eq!(people.id_of("Fixture Other"), other_id);
        assert!(people.who(&repair_print(0)).is_none());
        assert_eq!(
            std::fs::read(neighbor).unwrap(),
            b"unrelated synthetic setting"
        );
    }

    #[test]
    fn forget_refuses_unremovable_temporary_before_mutating_the_store() {
        for name in ["people.json.new", "people.json.repair.new"] {
            let mut people = repair_people(&format!("forget-unremovable-{name}"));
            let original = people.people.clone();
            let bytes = std::fs::read(&people.path).unwrap();
            let counted = people.counted.clone();
            let unscored = people.unscored.clone();
            let unexpected = people.path.with_file_name(name);
            std::fs::create_dir(&unexpected).unwrap();
            let retained = unexpected.join("uncommitted-people");
            std::fs::write(&retained, &bytes).unwrap();
            let neighbor = people.path.with_file_name("people.json.repair.new.keep");
            std::fs::write(&neighbor, b"unrelated synthetic setting").unwrap();

            assert!(people.forget_at("Fixture Target", 606).is_err());
            assert_eq!(people.people, original);
            assert_eq!(people.counted, counted);
            assert_eq!(people.unscored, unscored);
            assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
            assert_eq!(std::fs::read(retained).unwrap(), bytes);
            assert_eq!(
                std::fs::read(neighbor).unwrap(),
                b"unrelated synthetic setting"
            );
        }
    }

    #[test]
    fn forget_unlinks_temporary_symlinks_without_following_them() {
        use std::os::unix::fs::symlink;
        let mut people = repair_people("forget-uncommitted-links");
        let other = people.people[1].clone();
        let directory = people.path.parent().unwrap().to_owned();
        let neighbor = directory.join("unrelated");
        std::fs::write(&neighbor, b"unrelated synthetic setting").unwrap();
        for name in ["people.json.new", "people.json.repair.new"] {
            symlink(&neighbor, directory.join(name)).unwrap();
        }

        assert!(people.forget_at("Fixture Target", 606).unwrap().forgot);
        for name in ["people.json.new", "people.json.repair.new"] {
            assert_eq!(
                std::fs::symlink_metadata(directory.join(name))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::NotFound
            );
        }
        assert_eq!(people.people, [other]);
        assert_eq!(
            std::fs::read(neighbor).unwrap(),
            b"unrelated synthetic setting"
        );
    }

    #[test]
    fn open_discards_uncommitted_files_even_without_a_canonical_store() {
        let people = repair_people("repair-open-no-canonical");
        let bytes = std::fs::read(&people.path).unwrap();
        let directory = people.path.parent().unwrap();
        for name in ["people.json.new", "people.json.repair.new"] {
            std::fs::write(directory.join(name), &bytes).unwrap();
        }
        std::fs::remove_file(&people.path).unwrap();
        let reopened = People::open(people.path.clone()).unwrap();
        assert!(reopened.people.is_empty());
        assert!(!people.path.exists());
        for name in ["people.json.new", "people.json.repair.new"] {
            assert!(std::fs::symlink_metadata(directory.join(name)).is_err());
        }
    }

    #[test]
    fn open_unlinks_temporary_symlinks_without_following_them() {
        use std::os::unix::fs::symlink;
        for kind in ["file", "directory", "missing"] {
            let people = repair_people(&format!("repair-open-link-{kind}"));
            let directory = people.path.parent().unwrap();
            let destination = directory.join("unrelated");
            let retained = if kind == "directory" {
                std::fs::create_dir(&destination).unwrap();
                destination.join("keep")
            } else {
                destination.clone()
            };
            if kind != "missing" {
                std::fs::write(&retained, b"unrelated synthetic setting").unwrap();
            }
            for name in ["people.json.new", "people.json.repair.new"] {
                symlink(&destination, directory.join(name)).unwrap();
            }
            let reopened = People::open(people.path.clone()).unwrap();
            assert_eq!(reopened.people, people.people);
            for name in ["people.json.new", "people.json.repair.new"] {
                assert!(std::fs::symlink_metadata(directory.join(name)).is_err());
            }
            if kind == "missing" {
                assert!(!destination.exists());
            } else {
                assert_eq!(
                    std::fs::read(retained).unwrap(),
                    b"unrelated synthetic setting"
                );
            }
        }
    }

    #[test]
    fn open_refuses_a_temporary_entry_it_cannot_unlink() {
        for name in ["people.json.new", "people.json.repair.new"] {
            for canonical in [true, false] {
                let people = repair_people(&format!("repair-open-refused-{name}-{canonical}"));
                let bytes = std::fs::read(&people.path).unwrap();
                if !canonical {
                    std::fs::remove_file(&people.path).unwrap();
                }
                // A directory is not an unfinished file. Do not broaden
                // startup cleanup to recursively delete its contents.
                let unexpected = people.path.with_file_name(name);
                std::fs::create_dir(&unexpected).unwrap();
                std::fs::write(unexpected.join("keep"), b"unexpected synthetic entry").unwrap();
                assert!(People::open(people.path.clone()).is_err());
                if canonical {
                    assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
                } else {
                    assert!(!people.path.exists());
                }
                assert_eq!(
                    std::fs::read(unexpected.join("keep")).unwrap(),
                    b"unexpected synthetic entry"
                );
            }
        }
    }

    #[test]
    fn repair_refuses_an_occupied_fixed_temporary_without_overwriting_it() {
        use std::os::unix::fs::symlink;
        for kind in ["file", "link", "directory"] {
            let mut people = repair_people(&format!("repair-occupied-{kind}"));
            let expected = people.people.clone();
            let bytes = std::fs::read(&people.path).unwrap();
            let temporary = people.path.with_file_name("people.json.repair.new");
            let retained = match kind {
                "file" => temporary.clone(),
                "link" => {
                    let target = people.path.with_file_name("unrelated");
                    symlink(&target, &temporary).unwrap();
                    target
                }
                "directory" => {
                    std::fs::create_dir(&temporary).unwrap();
                    temporary.join("keep")
                }
                _ => unreachable!(),
            };
            std::fs::write(&retained, b"uncommitted synthetic prints").unwrap();
            let target = people.repair_target("Fixture Target").unwrap();
            let mut attempted_write = false;
            assert_eq!(
                people.replace_prints_at(target, vec![repair_print(2)], |_| {
                    attempted_write = true;
                    Ok(())
                }),
                Err(RepairError::NotWritten)
            );
            assert!(!attempted_write);
            assert_eq!(people.people, expected);
            assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
            assert_eq!(
                std::fs::read(retained).unwrap(),
                b"uncommitted synthetic prints"
            );
            assert!(std::fs::symlink_metadata(temporary).is_ok());
        }
    }

    #[test]
    fn repair_refuses_a_temporary_mode_changed_before_rename() {
        use std::os::unix::fs::PermissionsExt;
        let mut people = repair_people("repair-mode-before-rename");
        let expected = people.people.clone();
        let bytes = std::fs::read(&people.path).unwrap();
        let temporary = people.path.with_file_name("people.json.repair.new");
        let target = people.repair_target("Fixture Target").unwrap();
        let mut checked = false;
        assert_eq!(
            people.replace_prints_at(target, vec![repair_print(2)], |step| {
                if step == RepairStep::Rename {
                    assert_eq!(
                        std::fs::metadata(&temporary)?.permissions().mode() & 0o7777,
                        0o600
                    );
                    std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o644))?;
                    checked = true;
                }
                Ok(())
            }),
            Err(RepairError::NotWritten)
        );
        assert!(
            checked,
            "the fixed temporary was made private before the hook"
        );
        assert_eq!(people.people, expected);
        assert_eq!(std::fs::read(&people.path).unwrap(), bytes);
        assert!(std::fs::symlink_metadata(temporary).is_err());
    }

    /// #1997, the lead's yes: a remembered person's yes to being named to
    /// others is kept with their face and only theirs; a no takes it back;
    /// a new remembering under the same name starts without it; a forget
    /// takes it with them; the `tellable` file holds the yes names, 0600, and is gone with
    /// none. An older build's file, with no field, reads as no.
    #[test]
    fn a_yes_to_being_named_is_kept_with_the_face_and_goes_with_a_no_or_a_forget() {
        use std::os::unix::fs::PermissionsExt;
        let path = file("tell");
        let mut people = People::open(path.clone()).unwrap();
        people.remember("Alpha", vec![print(0.1)], 1).unwrap();
        people.remember("Beta", vec![print(0.7)], 1).unwrap();
        assert!(people.tellable().is_empty(), "nobody said yes yet");
        assert!(people.tell_visits("Alpha", true).unwrap());
        assert!(
            !people.tell_visits("Gamma", true).unwrap(),
            "not remembered"
        );
        assert_eq!(people.tellable(), ["Alpha"]);
        // Kept on disk, and only for Alpha.
        let reopened = People::open(path.clone()).unwrap();
        assert_eq!(reopened.tellable(), ["Alpha"]);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("tell_visits").count(), 1, "{text}");
        // Someone else remembered under the same name (other prints): the
        // first Alpha's yes isn't theirs (the reviewer's P2 on #2098), nor is
        // it kept for the same face asked again: the voice asks again.
        people.remember("Alpha", vec![print(0.9)], 2).unwrap();
        assert!(people.tellable().is_empty(), "a new remembering has no yes");
        people.tell_visits("Alpha", true).unwrap();
        people.remember("Alpha", vec![print(0.9)], 3).unwrap();
        assert!(
            people.tellable().is_empty(),
            "nor the same face asked again"
        );
        people.tell_visits("Alpha", true).unwrap();
        // The file beside the known one.
        let known = path.with_file_name("known");
        let tellable = tellable_of(&known);
        assert_eq!(tellable, path.with_file_name("tellable"));
        keep_tellable(&tellable, &people.tellable());
        assert_eq!(std::fs::read_to_string(&tellable).unwrap(), "Alpha\n");
        assert_eq!(
            std::fs::metadata(&tellable).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // A no takes it back, and the file goes with the last name.
        assert!(people.tell_visits("Alpha", false).unwrap());
        assert!(people.tellable().is_empty());
        keep_tellable(&tellable, &people.tellable());
        assert!(!tellable.exists());
        // A forget takes it with them.
        people.tell_visits("Beta", true).unwrap();
        people.forget("Beta").unwrap();
        assert!(people.tellable().is_empty());
        // An older build's record, with no field: no.
        std::fs::write(
            &path,
            format!(
                r#"{{"version":1,"people":[{{"name":"Delta","prints":[{:?}],"added_unix_s":1}}]}}"#,
                print(0.3)
            ),
        )
        .unwrap();
        assert!(People::open(path.clone()).unwrap().tellable().is_empty());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_yes_or_no_to_being_named_is_asked_alone() {
        assert_eq!(
            ask_of(br#"{"visits_yes":"A"}"#),
            Some(Ask::VisitsYes("A".into()))
        );
        assert_eq!(
            ask_of(br#"{"visits_no":"A"}"#),
            Some(Ask::VisitsNo("A".into()))
        );
        assert_eq!(ask_of(br#"{"visits_yes":"A","visits_no":"A"}"#), None);
        assert_eq!(ask_of(br#"{"visits_yes":"A","photo_yes":"A"}"#), None);
    }

    /// #5738, the Reviewer-lead's P2s on #5743: an unsure hold moves the
    /// known file and its face aside, so a reader of the known file sees
    /// nobody while it lasts; a print that keeps them writes it back, and
    /// any write or remove of it ends the hold only after it is done.
    #[test]
    fn an_unsure_hold_moves_the_known_file_aside_until_a_print() {
        let known = file("known-unsure").with_file_name("known");
        let unsure = known_unsure_of(&known);
        assert_eq!(unsure.file_name().unwrap(), "known-unsure");
        keep_known(&known, Some("Lan"), None, Some("f3"));
        hold_unsure(&known);
        assert!(!known.exists() && !known_face_of(&known).exists());
        assert_eq!(std::fs::read_to_string(&unsure).unwrap(), "Lan\n");
        assert_eq!(unsure_face(&known).as_deref(), Some("f3"));
        // Held unsure again: renewed where it is.
        hold_unsure(&known);
        assert!(!known.exists() && unsure.exists());
        // A print keeps them: written back, then the hold ends.
        keep_known(&known, Some("Lan"), None, unsure_face(&known).as_deref());
        assert_eq!(std::fs::read_to_string(&known).unwrap(), "Lan\n");
        assert_eq!(
            std::fs::read_to_string(known_face_of(&known)).unwrap(),
            "f3\n"
        );
        assert!(!unsure.exists() && !known_face_of(&unsure).exists());
        // A let-go while unsure: nothing left.
        hold_unsure(&known);
        keep_known(&known, None, None, None);
        assert!(!known.exists() && !unsure.exists() && !known_face_of(&unsure).exists());
        // Nothing known: nothing to hold.
        hold_unsure(&known);
        assert!(!unsure.exists());
    }

    /// The known name, and while speaking is judged its face's passing id
    /// beside it: both 0600, the face gone with no face, both gone with no
    /// name.
    #[test]
    fn the_known_face_is_kept_beside_the_known_name_and_goes_with_it() {
        use std::os::unix::fs::PermissionsExt;
        let known = file("known-face").with_file_name("known");
        let beside = known_face_of(&known);
        assert_eq!(beside.file_name().unwrap(), "known-face");
        keep_known(&known, Some("Lan"), None, Some("f3"));
        assert_eq!(std::fs::read_to_string(&known).unwrap(), "Lan\n");
        assert_eq!(std::fs::read_to_string(&beside).unwrap(), "f3\n");
        for path in [&known, &beside] {
            let mode = std::fs::metadata(path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Speaking not judged: the name only, and no older face beside it.
        keep_known(&known, Some("Minh"), None, None);
        assert_eq!(std::fs::read_to_string(&known).unwrap(), "Minh\n");
        assert!(!beside.exists());
        keep_known(&known, Some("Minh"), None, Some("f4"));
        keep_known(&known, None, None, Some("f4"));
        assert!(!known.exists() && !beside.exists());
        std::fs::remove_dir_all(known.parent().unwrap()).unwrap();
    }

    /// #4493: a held check renews the known file's time, so the voice keeps
    /// it fresh, and leaves its words and the face beside it as they were.
    #[test]
    fn a_held_check_renews_the_known_file_and_keeps_its_words_and_face() {
        let known = file("known-renew").with_file_name("known");
        let beside = known_face_of(&known);
        keep_known(&known, Some("Alpha"), Some("p-7"), Some("f3"));
        let words = std::fs::read(&known).unwrap();
        let face = std::fs::read(&beside).unwrap();
        let back = std::time::SystemTime::now() - Duration::from_millis(2_500);
        std::fs::File::options()
            .write(true)
            .open(&known)
            .unwrap()
            .set_modified(back)
            .unwrap();
        let before = std::time::SystemTime::now();
        renew_known(&known);
        assert!(std::fs::metadata(&known).unwrap().modified().unwrap() >= before);
        assert_eq!(std::fs::read(&known).unwrap(), words);
        assert_eq!(std::fs::read(&beside).unwrap(), face);
        // No file (nobody known): renewing writes none.
        keep_known(&known, None, None, None);
        renew_known(&known);
        assert!(!known.exists());
        std::fs::remove_dir_all(known.parent().unwrap()).unwrap();
    }

    /// #7146: a held check renews the known face beside the known file too,
    /// so the voice, which takes the face as fresh only as long as the
    /// name, never reads a held person's face as gone while their name is
    /// still renewed.
    #[test]
    fn a_held_check_renews_the_known_face_as_well_as_the_known_file() {
        let known = file("known-renew-face").with_file_name("known");
        let beside = known_face_of(&known);
        keep_known(&known, Some("Alpha"), None, Some("f3"));
        let back = std::time::SystemTime::now() - Duration::from_millis(2_500);
        for path in [&known, &beside] {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(back)
                .unwrap();
        }
        let before = std::time::SystemTime::now();
        renew_known(&known);
        for path in [&known, &beside] {
            assert!(
                std::fs::metadata(path).unwrap().modified().unwrap() >= before,
                "{path:?}"
            );
        }
        assert_eq!(std::fs::read_to_string(&beside).unwrap(), "f3\n");
        std::fs::remove_dir_all(known.parent().unwrap()).unwrap();
    }

    /// #4493: the same names are not written again (the voice reads the
    /// file's time as a change); other names are.
    #[test]
    fn tellable_is_not_rewritten_with_the_same_names() {
        let tellable = file("tellable-same").with_file_name("tellable");
        let set_back = || {
            let back = std::time::SystemTime::now() - Duration::from_secs(10);
            std::fs::File::options()
                .write(true)
                .open(&tellable)
                .unwrap()
                .set_modified(back)
                .unwrap();
            back
        };
        keep_tellable(&tellable, &["Alpha".to_owned()]);
        let back = set_back();
        keep_tellable(&tellable, &["Alpha".to_owned()]);
        assert_eq!(
            std::fs::metadata(&tellable).unwrap().modified().unwrap(),
            back
        );
        keep_tellable(&tellable, &["Alpha".to_owned(), "Beta".to_owned()]);
        assert_eq!(std::fs::read_to_string(&tellable).unwrap(), "Alpha\nBeta\n");
        assert!(std::fs::metadata(&tellable).unwrap().modified().unwrap() > back);
        std::fs::remove_dir_all(tellable.parent().unwrap()).unwrap();
    }

    /// #1505: the people file as a later build writes it, with a field this
    /// build doesn't know at its top and in a person, opens with everyone
    /// in it (Tests' forward-read test, made plain by `el/people-forward`).
    #[test]
    fn a_file_from_a_later_build_is_read() {
        let path = file("later");
        let mut people = People::open(path.clone()).unwrap();
        people.remember("A", vec![print(0.3)], 1).unwrap();
        assert_eq!(
            People::open(path.clone()).unwrap().names(),
            vec!["A".to_owned()]
        );
        let mut later: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        later["a_field_from_a_later_build"] = serde_json::json!(true);
        later["people"][0]["a_field_from_a_later_build"] = serde_json::json!(true);
        std::fs::write(&path, serde_json::to_vec(&later).unwrap()).unwrap();
        assert_eq!(People::open(path).unwrap().names(), vec!["A".to_owned()]);
    }

    /// The people files kept as fixtures, one for each change of the file's
    /// shape, each written by its day's build ([`write_a_people_fixture`]).
    /// Every later build opens each with everyone in it, their faces known,
    /// their yes to being named, their memory id and, where the file was
    /// scored, how familiar each is and when that was, so an update never
    /// leaves a lamp's known people behind or makes them strangers again
    /// (the build row "Updates cover the whole lamp, V3 to V5").
    #[test]
    fn each_kept_people_file_opens_with_everyone_in_it() {
        use std::os::unix::fs::PermissionsExt;
        let kept: [(&str, &str); 2] = [
            (
                "2026-10-21",
                include_str!("../tests/fixtures/stores/people-2026-10-21.json"),
            ),
            // The same day's shape with a night scored, which the first lacks.
            (
                "2026-10-21-scored",
                include_str!("../tests/fixtures/stores/people-2026-10-21-scored.json"),
            ),
        ];
        for (day, text) in kept {
            let path = file(&format!("kept-{day}"));
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
            // With memory's stable ids on, as `LAMP_MEMORY_STABLE_ID=on` has it.
            let people = People::open(path)
                .unwrap_or_else(|error| panic!("{day}: {error:?}"))
                .with_stable_ids(true);
            assert_eq!(people.names(), ["A", "B"], "{day}");
            let who = |seed: f32| people.who(&print(seed)).map(|(name, _)| name);
            assert_eq!(
                (who(0.3), who(1.7)),
                (Some("A".into()), Some("B".into())),
                "{day}"
            );
            assert_eq!(people.tellable(), ["A"], "{day}");
            assert_eq!(
                people.id_of("A").as_deref(),
                Some("p-ca978112ca1bbdca"),
                "{day}"
            );
            // Familiarity as kept, where the file has it.
            let saved: serde_json::Value = serde_json::from_str(text).unwrap();
            assert_eq!(
                people.scored_at,
                saved["scored_at_unix_s"].as_u64(),
                "{day}"
            );
            for person in &people.people {
                let kept = saved["people"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|kept| kept["name"] == person.name.as_str())
                    .unwrap();
                assert_eq!(
                    person.familiar.map(f64::from),
                    kept["familiar"].as_f64(),
                    "{day}: {}",
                    person.name
                );
            }
        }
    }

    /// Writes this build's people file, with two people (one with two
    /// prints), one's yes to being named to others, their memory ids and a
    /// day of familiarity scored, to the path in `LAMP_EYES_PEOPLE_FIXTURE`.
    /// Run by hand when the file's shape changes, keeping the ones kept.
    #[test]
    #[ignore = "writes a people fixture: run by hand with LAMP_EYES_PEOPLE_FIXTURE set"]
    fn write_a_people_fixture() {
        let target =
            std::env::var_os("LAMP_EYES_PEOPLE_FIXTURE").expect("LAMP_EYES_PEOPLE_FIXTURE");
        let path = file("fixture");
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        people
            .remember("A", vec![print(0.3), print(0.31)], 1_760_000_000)
            .unwrap();
        people
            .remember("B", vec![print(1.7)], 1_760_000_100)
            .unwrap();
        assert!(people.tell_visits("A", true).unwrap());
        people.seen("A", 1_760_086_400);
        // The first scoring only begins the day; the next night's writes.
        people.score(1_760_090_000, 0).unwrap();
        assert!(people.score(1_760_090_000 + 86_400, 0).unwrap());
        std::fs::copy(&path, target).unwrap();
    }

    #[test]
    fn the_recognition_line_says_the_face_width_turn_place_and_how_old_the_matched_prints_are() {
        // A face 40 by 48 in a 320 by 240 picture, centred 120 px across,
        // its nose 4 px right of its eyes' middle (20 px apart).
        let face = |nose: f32| crate::faces::Face {
            score: 0.9,
            x: 100.0,
            y: 50.0,
            width: 40.0,
            height: 48.0,
            marks: [
                (110.0, 60.0),
                (130.0, 60.0),
                (nose, 70.0),
                (112.0, 85.0),
                (128.0, 85.0),
            ],
        };
        let mut people = People::open(file("recognition-line")).unwrap();
        // Nobody kept: no likeness, no age.
        assert_eq!(
            recognition_line(
                people.best_likeness(&print(0.3)),
                &face(124.0),
                (320, 240),
                500
            ),
            "recognition best none height 0.200 width 0.125 turn 0.20 across 0.375 prints age none (near at 0.1, same at 0.363)"
        );
        people.remember("Bea", vec![print(0.3)], 100).unwrap();
        people.remember("Cy", vec![print(1.7)], 400).unwrap();
        // The age is of the closest person's prints (Bea's, 400 s), not
        // the newest kept (Cy's, 100 s); turned the other way, the sign
        // says so.
        let (how, _) = people.best_likeness(&print(0.3)).unwrap();
        assert_eq!(
            recognition_line(
                people.best_likeness(&print(0.3)),
                &face(116.0),
                (320, 240),
                500
            ),
            format!(
                "recognition best {how:.3} height 0.200 width 0.125 turn -0.20 across 0.375 prints age 400 s (near at 0.1, same at 0.363)"
            )
        );
    }

    #[test]
    fn nobody_is_known_until_asked_and_a_forgotten_face_is_gone_from_the_file() {
        let path = file("forget");
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(people.who(&print(0.3)), None);
        assert_eq!(people.best_likeness(&print(0.3)), None);
        let kept = people
            .remember("  A  ", vec![print(0.3), print(0.31)], 1)
            .unwrap();
        assert_eq!(kept, "A");
        let (name, how) = people.who(&print(0.3)).unwrap();
        assert_eq!(name, "A");
        assert!(how > 0.99);
        // The journal's number: the best likeness, matched or not.
        assert_eq!(people.best_likeness(&print(0.3)), Some((how, 1)));
        let (far, _) = people.best_likeness(&print(1.7)).unwrap();
        assert!(far < SAME_PERSON, "{far}");
        // Someone else is nobody.
        assert_eq!(people.who(&print(1.7)), None);
        // Kept across a restart, private.
        let again = People::open(path.clone()).unwrap();
        assert_eq!(again.names(), vec!["A".to_owned()]);
        let mode = std::fs::metadata(&path).unwrap().permissions();
        assert_eq!(
            std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777,
            0o600
        );
        // Asked again, the new prints replace the old.
        people.remember("a", vec![print(1.7)], 2).unwrap();
        assert_eq!(people.names(), vec!["a".to_owned()]);
        assert_eq!(people.who(&print(0.3)), None);
        assert!(people.forget("A").unwrap().forgot);
        assert!(!people.forget("A").unwrap().forgot);
        assert!(People::open(path).unwrap().names().is_empty());
    }

    /// #1670 (`--visits`): a remembered person is counted at most once in
    /// 16 hours, in memory; nothing is written at a visit. Once a UTC day
    /// has begun, the counts reach the file, scored as of that day's start,
    /// so neither the file nor its time of scoring says when anyone came
    /// (the reviewer on #1763). The number rises by one a counted day and
    /// halves in fourteen days without them, and the level follows it,
    /// counts not yet written included. Forgetting them takes the number
    /// and their counts.
    #[test]
    fn a_remembered_person_grows_familiar_once_a_day_and_fades_and_is_forgotten() {
        const DAY: u64 = 86_400;
        let path = file("familiar");
        let mut people = People::open(path.clone()).unwrap();
        people.remember("Ann", vec![print(0.3)], 1).unwrap();
        people.remember("Bo", vec![print(1.7)], 1).unwrap();
        let before = std::fs::read(&path).unwrap();
        // A lamp at UTC+7. Visits at 19:00 local; 03:00 local is `night`.
        const OFFSET: i64 = 7 * 3_600;
        let t = 1_000 * DAY + DAY / 2;
        let night = scoring_hour(t, OFFSET);
        assert_eq!((night as i64 + OFFSET) % DAY as i64, 3 * 3_600);
        let visit = |n: u64| t + n * DAY;
        let scoring = |n: u64| night + n * DAY + 60;
        // Never seen is new; someone not remembered is nothing.
        assert_eq!(people.familiar("Ann", t), Some(Familiar::New));
        assert_eq!(people.familiar("Cy", t), None);
        assert!(!people.seen("Cy", t));
        // Counted once, not again within 16 hours, and nothing written.
        assert!(people.seen("Ann", visit(0)));
        assert!(!people.seen("Ann", visit(0) + COUNTED_EVERY_S - 1));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // Never scored: scoring begins at the last 03:00, with no write; and
        // none before the next 03:00.
        assert!(!people.score(t + 60, OFFSET).unwrap());
        assert!(!people.score(night + DAY - 60, OFFSET).unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // Past 03:00: written once, scored as of that 03:00.
        assert!(people.score(scoring(1), OFFSET).unwrap());
        let text: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(text["scored_at_unix_s"], night + DAY);
        assert!(!people.score(scoring(1) + 60, OFFSET).unwrap());
        // Seen on two more days: regular, before the third is written.
        assert!(people.seen("Ann", visit(1)));
        assert_eq!(people.familiar("Ann", visit(1)), Some(Familiar::New));
        people.score(scoring(2), OFFSET).unwrap();
        assert!(people.seen("Ann", visit(2)));
        assert_eq!(people.familiar("Ann", visit(2)), Some(Familiar::Regular));
        // Every day for two weeks: close.
        for day in 3..=16 {
            people.score(scoring(day), OFFSET).unwrap();
            people.seen("Ann", visit(day));
        }
        people.score(scoring(17), OFFSET).unwrap();
        let after = visit(17);
        assert_eq!(people.familiar("Ann", after), Some(Familiar::Close));
        // Read back from the file, the same; its time of scoring is a
        // 03:00 at the lamp.
        let kept = People::open(path.clone()).unwrap();
        assert_eq!(kept.familiar("Ann", after), Some(Familiar::Close));
        assert_eq!(
            (kept.scored_at.unwrap() as i64 + OFFSET) % DAY as i64,
            3 * 3_600
        );
        // Away: halved in fourteen days, and so on, down to new.
        let score = |people: &People, at: u64| {
            let person = people.people.iter().find(|p| p.name == "Ann").unwrap();
            faded(person.familiar.unwrap(), people.scored_at.unwrap(), at)
        };
        let now = score(&kept, after);
        assert!((score(&kept, after + FAMILIAR_HALF_LIFE_S) - now / 2.0).abs() < 1e-4);
        assert_eq!(
            kept.familiar("Ann", after + 8 * FAMILIAR_HALF_LIFE_S),
            Some(Familiar::New)
        );
        // Only one number a person and one time of scoring are written.
        let text: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let mut keys: Vec<&str> = text
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["people", "scored_at_unix_s", "version"]);
        for person in text["people"].as_array().unwrap() {
            let mut keys: Vec<&str> = person
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            keys.sort_unstable();
            let never_seen = ["added_unix_s", "name", "prints"];
            let seen = ["added_unix_s", "familiar", "name", "prints"];
            assert!(keys == never_seen || keys == seen, "{keys:?}");
        }
        assert!(
            text["people"][1].get("familiar").is_none(),
            "Bo was never seen"
        );
        // Forgotten: the number goes with the prints, and a count not yet
        // written goes too.
        let mut people = People::open(path.clone()).unwrap();
        assert!(people.seen("Ann", after));
        assert!(people.forget("Ann").unwrap().forgot);
        assert!(!people.score(after + DAY, OFFSET).unwrap());
        assert!(!std::fs::read_to_string(&path).unwrap().contains("Ann"));
        assert_eq!(people.familiar("Ann", after), None);
    }

    /// A print whose cosine to `print(0.3)` is `cosine`.
    fn at(cosine: f32) -> Vec<f32> {
        let base = print(0.3);
        let other = print(1.7);
        let along: f32 = base.iter().zip(&other).map(|(a, b)| a * b).sum();
        let across = unit(
            base.iter()
                .zip(&other)
                .map(|(a, b)| b - along * a)
                .collect(),
        )
        .unwrap();
        let sine = (1.0 - cosine * cosine).sqrt();
        unit(
            base.iter()
                .zip(&across)
                .map(|(a, b)| cosine * a + sine * b)
                .collect(),
        )
        .unwrap()
    }

    /// #2176 row 4, lamp-4ace 20 Oct: someone known was saved again under a
    /// name one letter off theirs, the new prints at most 0.359 to their
    /// own. A face over [`NEAR_PERSON`] with a name one letter off is
    /// refused with the near name, and `apart` (spelled) keeps it apart. A
    /// known name never takes a face that isn't theirs (the reviewer's P1s
    /// on #2202 and #2211): near, it's spelled first and then added beside
    /// theirs, a full capture still leaving one of their own; far, it's
    /// refused whatever is asked. Made-up names only.
    #[test]
    fn a_near_face_with_a_near_name_is_asked_about_not_kept_beside_it() {
        assert!((likeness(&at(0.33), &print(0.3)) - 0.33).abs() < 1e-4);
        assert!(likeness(&print(2.9), &print(0.3)).abs() < 0.1);
        assert!(likeness(&print(2.9), &at(0.33)).abs() < 0.1);
        // Each case against a store knowing only "Ossa", by print(0.3).
        let known = |case: &str| {
            let mut people = People::open(file(case)).unwrap();
            people.remember("Ossa", vec![print(0.3)], 1).unwrap();
            people
        };
        let whose = |people: &People, print: &[f32]| people.who(print).map(|(name, _)| name);
        let capture = || vec![at(0.33); MOST_PRINTS];
        let mut people = known("near-name");
        assert_eq!(
            people.remember_one("Ossi", vec![at(0.2), at(0.33)], 2, false, false),
            Err(Refused::NearTo("Ossa".into()))
        );
        assert_eq!(people.names().len(), 1, "nothing kept when asked about");
        // A far face is someone new; a far name with a near face is asked
        // about too (#3739's test).
        let mut far = known("near-name-Ossb");
        assert_eq!(
            far.remember_one("Ossb", vec![at(0.2)], 2, false, false),
            Ok("Ossb".to_owned()),
            "a far face"
        );
        // Exactly their name with a near face: spelled first, then beside
        // theirs, and a full capture still leaves one of their own.
        let mut same = known("near-name-same");
        assert_eq!(
            same.remember_one("ossa", capture(), 2, false, false),
            Err(Refused::NearTo("Ossa".into()))
        );
        assert_eq!(
            same.remember_one("ossa", capture(), 3, false, true),
            Ok("Ossa".into())
        );
        assert_eq!(same.people[0].prints.len(), MOST_PRINTS);
        assert_eq!(
            whose(&same, &print(0.3)),
            Some("Ossa".into()),
            "their own still"
        );
        // Their name with a face not near theirs: refused, `replace` or
        // `apart` too, and they are still recognised.
        let mut other = known("near-name-other");
        for (replace, apart) in [(false, false), (true, false), (false, true), (true, true)] {
            assert_eq!(
                other.remember_one("Ossa", vec![print(2.9)], 2, replace, apart),
                Err(Refused::NotLikeThem),
                "replace {replace}, apart {apart}"
            );
        }
        assert_eq!(whose(&other, &print(0.3)), Some("Ossa".into()));
        // Two known, names one letter apart: a capture near the first's face
        // and far from the second's, spelled as the second's name, takes
        // nothing of the second's (the reviewer's third path on #2211).
        let mut two = known("near-name-two");
        two.remember("Ossi", vec![print(2.9)], 1).unwrap();
        // Ossi's own face isn't near, spelled or not, so it's refused.
        assert_eq!(
            two.remember_one("Ossi", vec![at(0.33)], 2, false, false),
            Err(Refused::NotLikeThem)
        );
        assert_eq!(
            two.remember_one("Ossi", vec![at(0.33)], 3, false, true),
            Err(Refused::NotLikeThem)
        );
        assert_eq!(whose(&two, &print(2.9)), Some("Ossi".into()));
        // Jarvis's P1 on #2235: one near print among four unrelated ones,
        // spelled as their name, is not near as a whole, and nothing of it
        // is kept; four near and one unrelated adds only the near four.
        let unrelated = || vec![print(0.5), print(0.7), print(0.9), print(1.1)];
        let mut mixed = known("near-name-mixed");
        let mut few = vec![at(0.33)];
        few.extend(unrelated());
        assert_eq!(
            mixed.remember_one("Ossa", few, 2, false, true),
            Err(Refused::NotLikeThem)
        );
        assert_eq!(mixed.people[0].prints.len(), 1);
        let mut most = vec![at(0.33); 4];
        most.push(print(2.9));
        assert_eq!(
            mixed.remember_one("Ossa", most, 3, false, true),
            Ok("Ossa".into())
        );
        assert_eq!(
            whose(&mixed, &print(2.9)),
            None,
            "the unrelated print isn't theirs"
        );
        assert_eq!(whose(&mixed, &print(0.3)), Some("Ossa".into()));
        // The reviewer's P1 after #2252: theirs as a whole (three of five at
        // their face) keeps only the three, so neither an unrelated face nor
        // a sibling's near print (Reviewer-lead's P3 on #2269) goes in with
        // theirs.
        let mut whole = known("near-name-whole");
        let mut capture_of_three = vec![at(0.9); 3];
        capture_of_three.push(at(0.33));
        capture_of_three.push(print(0.5));
        assert_eq!(
            whole.remember_one("Ossa", capture_of_three, 2, false, false),
            Ok("Ossa".into())
        );
        assert_eq!(whole.people[0].prints.len(), 3, "only their own three");
        assert_eq!(whose(&whole, &print(0.5)), None);
        assert_eq!(whose(&whole, &at(0.9)), Some("Ossa".into()));
        // Jarvis's new P1: a face known under another name never takes a
        // known name, `replace` or `apart` or not, even when it's near theirs
        // (siblings), and both stay as they were.
        let mut renamed = known("near-name-renamed");
        renamed.remember("Bex", vec![at(0.33)], 1).unwrap();
        for (replace, apart) in [(false, false), (true, false), (false, true), (true, true)] {
            assert_eq!(
                renamed.remember_one("Ossa", vec![at(0.33)], 2, replace, apart),
                Err(Refused::NotLikeThem),
                "replace {replace}, apart {apart}"
            );
        }
        assert_eq!(
            renamed
                .people
                .iter()
                .find(|p| p.name == "Ossa")
                .unwrap()
                .prints
                .len(),
            1
        );
        assert_eq!(whose(&renamed, &print(0.3)), Some("Ossa".into()));
        assert_eq!(whose(&renamed, &at(0.33)), Some("Bex".into()));
        // A new name spelled after the question is kept apart.
        let mut apart = known("near-name-apart");
        assert_eq!(
            apart.remember_one("Ossi", vec![at(0.33)], 2, false, true),
            Ok("Ossi".into())
        );
        assert_eq!(apart.names().len(), 2, "both kept, as asked");
    }

    /// #3739, a tester's lamp on 27 Oct: one person was remembered under
    /// their name and, 21 s later, under a name misheard but not one letter
    /// off, and was kept twice. A capture whose median is at or over
    /// [`NEAR_PERSON`] to someone kept under another name, but not
    /// recognised as them, is refused with their name whatever the name,
    /// and a yes (`replace`) renames nobody and shares no memory (the HOLDs
    /// on #3792: it may be a sibling's); their own name spelled goes beside
    /// theirs, `apart` adds a second person, and a capture under
    /// [`NEAR_PERSON`] is added as before. A face recognised under another
    /// name is renamed with only its prints at [`SAME_PERSON`] to them.
    /// Made-up names only.
    #[test]
    fn a_new_name_for_a_face_near_someone_kept_is_asked_about_not_added() {
        let known = |case: &str| {
            let mut people = People::open(file(case)).unwrap().with_stable_ids(true);
            people.remember("Ossa", vec![print(0.3)], 1).unwrap();
            people
        };
        let capture = || vec![at(0.33); MOST_PRINTS];
        assert!(!near_name("Ossa", "Kemal"), "a far name");
        // The issue's case: under the recognition line, near as a whole.
        let mut people = known("near-face-far-name");
        assert_eq!(people.who(&at(0.33)), None, "not recognised");
        let id = people.id_of("Ossa").unwrap();
        let before = std::fs::read(&people.path).unwrap();
        assert_eq!(
            people.remember_one("Kemal", capture(), 2, false, false),
            Err(Refused::NearTo("Ossa".into()))
        );
        // A yes from whoever is there renames nobody and shares no memory.
        assert_eq!(
            people.remember_one("Kemal", capture(), 3, true, false),
            Err(Refused::NearTo("Ossa".into()))
        );
        assert_eq!(people.names(), vec!["Ossa".to_owned()], "one person kept");
        assert_eq!(people.id_of("Ossa"), Some(id.clone()));
        assert_eq!(people.id_of("Kemal"), None);
        assert_eq!(
            std::fs::read(&people.path).unwrap(),
            before,
            "people.json unchanged"
        );
        // The same person spelling their own name: beside theirs, one person.
        assert_eq!(
            people.remember_one("Ossa", capture(), 4, false, true),
            Ok("Ossa".into())
        );
        assert_eq!(people.names(), vec!["Ossa".to_owned()]);
        assert_eq!(people.id_of("Ossa"), Some(id));
        // Someone else: kept apart, two people.
        let mut apart = known("near-face-far-name-apart");
        assert_eq!(
            apart.remember_one("Kemal", capture(), 2, false, true),
            Ok("Kemal".into())
        );
        assert_eq!(apart.names().len(), 2, "both kept, as asked");
        assert_ne!(apart.id_of("Kemal"), apart.id_of("Ossa"));
        // A face under `NEAR_PERSON` with a new name is someone new.
        let mut far = known("near-face-far-face");
        assert_eq!(
            far.remember_one("Kemal", vec![at(0.2); MOST_PRINTS], 2, false, false),
            Ok("Kemal".into())
        );
        assert_eq!(far.names().len(), 2);
        // Judged by the median: two near prints among three far ones are
        // not near as a whole.
        let mut few = known("near-face-few");
        let mut mixed = vec![at(0.33); 2];
        mixed.extend(vec![at(0.2); 3]);
        assert_eq!(
            few.remember_one("Kemal", mixed, 2, false, false),
            Ok("Kemal".into())
        );
        // Recognised under another name: asked, and a yes renames with the
        // memory id and only the prints at `SAME_PERSON` to them.
        let mut seen = known("near-face-recognised");
        let id = seen.id_of("Ossa").unwrap();
        let mut again = vec![at(0.9); 3];
        again.extend([at(0.33), at(0.2)]);
        assert_eq!(
            seen.remember_one("Kemal", again.clone(), 2, false, false),
            Err(Refused::KnownAs("Ossa".into()))
        );
        assert_eq!(
            seen.remember_one("Kemal", again, 3, true, false),
            Ok("Kemal".into())
        );
        assert_eq!(seen.names(), vec!["Kemal".to_owned()]);
        assert_eq!(seen.id_of("Kemal"), Some(id), "their memory id kept");
        assert_eq!(seen.people[0].prints.len(), 3, "only the recognised three");
    }

    #[test]
    fn names_one_letter_apart_are_near_and_short_or_same_names_are_not() {
        for (a, b) in [
            ("Ossa", "Ossai"),
            ("Ossai", "ossa"),
            ("Minh", "Linh"),
            ("Anna", "Ana"),
            ("Hoa", "Hoà"),
        ] {
            assert!(near_name(a, b), "{a} {b}");
        }
        for (a, b) in [
            ("Ossa", "OSSA"),
            ("Al", "Ali"),
            ("Ossa", "Osman"),
            ("Minh", "Mike"),
            ("Bo", "Bob"),
        ] {
            assert!(!near_name(a, b), "{a} {b}");
        }
    }

    /// The first builder's 13:24: a face known as "A" is asked to be kept
    /// as "B". With one name for one face it is refused with the name it
    /// is known by, and kept as "B" only with `replace`, "A" gone. Another
    /// person's face, or the same name again, is kept as before.
    #[test]
    fn one_face_keeps_one_name_and_another_is_taken_only_in_its_place() {
        let mut people = People::open(file("one-face")).unwrap();
        people
            .remember("A", vec![print(0.3), print(0.31)], 1)
            .unwrap();
        assert_eq!(
            people.remember_one("B", vec![print(0.3)], 2, false, false),
            Err(Refused::KnownAs("A".into()))
        );
        assert_eq!(people.names(), vec!["A".to_owned()]);
        // The same name again replaces its own prints, as before.
        assert_eq!(
            people.remember_one("a", vec![print(0.31)], 3, false, false),
            Ok("a".into())
        );
        // Said yes to: the new name in place of the old.
        assert_eq!(
            people.remember_one("B", vec![print(0.31)], 4, true, false),
            Ok("B".into())
        );
        assert_eq!(people.names(), vec!["B".to_owned()]);
        assert_eq!(people.who(&print(0.31)).unwrap().0, "B");
        // Someone else is kept beside them.
        assert_eq!(
            people.remember_one("C", vec![print(1.7)], 5, false, false),
            Ok("C".into())
        );
        assert_eq!(people.names(), vec!["B".to_owned(), "C".to_owned()]);
        assert_eq!(
            people.remember_one("  ", vec![print(2.9)], 6, false, false),
            Err(Refused::NotAName)
        );
        // Without the check, a second name sits beside the first, as today.
        people.remember("Jay", vec![print(0.31)], 7).unwrap();
        assert_eq!(people.names().len(), 3);
    }

    /// #7704: the voice skipped its face question only because the eyes'
    /// known file named a face at the lamp, and that file can still name
    /// Ada for up to 3 s after a stranger steps in. Asked `known_only`, a
    /// capture recognised as nobody is refused ([`Refused::NotKnown`]) and
    /// nobody is kept; a known face is still told by the name it is known
    /// by, and its own name on its own face is still kept in place. Without
    /// `known_only`, the stranger is kept as before.
    #[test]
    fn a_save_for_a_known_face_only_refuses_a_face_known_as_nobody() {
        let mut people = People::open(file("known-only")).unwrap();
        people
            .remember("Ada", vec![print(0.3), print(0.31)], 1)
            .unwrap();
        assert_eq!(
            people.remember_one_known_only("Walter", vec![print(2.9)], 2, false, false),
            Err(Refused::NotKnown)
        );
        assert_eq!(people.names(), vec!["Ada".to_owned()]);
        assert_eq!(
            people.remember_one_known_only("Jay", vec![print(0.3)], 3, false, false),
            Err(Refused::KnownAs("Ada".into()))
        );
        assert_eq!(
            people
                .remember_one_known_only("Ada", vec![print(0.31)], 4, false, false)
                .map(|kept| kept.name),
            Ok("Ada".into())
        );
        assert_eq!(people.names(), vec!["Ada".to_owned()]);
        assert_eq!(
            people.remember_one("Walter", vec![print(2.9)], 5, false, false),
            Ok("Walter".into())
        );
        assert_eq!(people.names(), vec!["Ada".to_owned(), "Walter".to_owned()]);
    }

    /// Reviewer-three's P1 on #5149: a remembering says exactly whom a
    /// `replace` forgot, so the voice moves the setup owner only on a
    /// rename of the owner's own face. Nobody for a plain remembering, the
    /// same name again, someone new, or a refusal.
    #[test]
    fn a_remembering_says_exactly_whom_it_replaced() {
        let mut people = People::open(file("replaced")).unwrap();
        people.remember("Rosa", vec![print(0.3)], 1).unwrap();
        people
            .remember("Original Owner", vec![print(1.7)], 2)
            .unwrap();
        // Someone new, and the same name again: nobody replaced.
        let new = people
            .remember_one_replacing("Ines", vec![print(2.9)], 3, false, false)
            .unwrap();
        assert_eq!(new, Remembered::plain("Ines".into()));
        let again = people
            .remember_one_replacing("rosa", vec![print(0.31)], 4, true, false)
            .unwrap();
        assert!(again.replaced.is_empty(), "{again:?}");
        // A refusal says nothing kept, nothing replaced, and forgets nobody.
        assert_eq!(
            people.remember_one_replacing("Bea", vec![print(1.7)], 5, false, false),
            Err(Refused::KnownAs("Original Owner".into()))
        );
        assert_eq!(people.names().len(), 3);
        // Renamed with a yes: exactly the one forgotten, as kept.
        let renamed = people
            .remember_one_replacing("Bea", vec![print(1.7)], 6, true, false)
            .unwrap();
        assert_eq!(
            renamed,
            Remembered {
                name: "Bea".into(),
                replaced: vec!["Original Owner".into()],
                already: false,
            }
        );
        assert!(!people.names().contains(&"Original Owner".to_owned()));
        // A face known by two names, replaced for both: both said.
        let mut two = People::open(file("replaced-two")).unwrap();
        two.remember("Rosa", vec![print(0.3)], 1).unwrap();
        two.remember("Cal", vec![print(1.7)], 2).unwrap();
        let both = two
            .remember_one_replacing("Dee", vec![print(0.3), print(1.7)], 3, true, false)
            .unwrap();
        let mut replaced = both.replaced.clone();
        replaced.sort();
        assert_eq!(replaced, vec!["Cal".to_owned(), "Rosa".to_owned()]);
        assert_eq!(two.names(), vec!["Dee".to_owned()]);
        // The answer carries them, `[]` when none.
        assert_eq!(
            renamed.answer(false),
            serde_json::json!({"remembered": "Bea", "replaced": ["Original Owner"]})
        );
        assert_eq!(
            new.answer(true),
            serde_json::json!({"remembered": "Ines", "replaced": [], "visits": true})
        );
    }

    /// lamp-74ff, 19 Nov: a second remembering of a face already kept,
    /// under its own name, said "I'll know you now" as a first one. It is
    /// `already`, and said so; a first, a rename, another face under that
    /// name and a new person are not.
    #[test]
    fn a_face_kept_again_under_its_own_name_is_said_to_be_known_already() {
        let mut people = People::open(file("already")).unwrap();
        let first = people
            .remember_one_replacing("Ana", vec![print(0.3)], 1, false, false)
            .unwrap();
        assert!(!first.already, "{first:?}");
        assert!(first.answer(false).get("already").is_none());
        let again = people
            .remember_one_replacing("Ana", vec![print(0.3)], 2, false, false)
            .unwrap();
        assert!(again.already, "{again:?}");
        assert_eq!(
            again.answer(true),
            serde_json::json!({"remembered": "Ana", "replaced": [], "already": true, "visits": true})
        );
        assert_eq!(people.names(), vec!["Ana".to_owned()]);
        // With `replace`, not.
        let replaced = people
            .remember_one_replacing("Ana", vec![print(0.3)], 3, true, false)
            .unwrap();
        assert!(!replaced.already, "{replaced:?}");
        // Another face under that name is refused, and a new person is no
        // `already`.
        assert_eq!(
            people.remember_one_replacing("Ana", vec![print(2.9)], 4, false, false),
            Err(Refused::NotLikeThem)
        );
        let new = people
            .remember_one_replacing("Ines", vec![print(2.9)], 5, false, false)
            .unwrap();
        assert!(!new.already, "{new:?}");
    }

    /// The reviewer on #1057: prints known by two names are refused with
    /// both, and `replace`, which forgets both, keeps only the new one.
    #[test]
    fn a_face_known_by_two_names_is_refused_with_both_and_replaced_for_both() {
        let mut people = People::open(file("two-names")).unwrap();
        people.remember("A", vec![print(0.3)], 1).unwrap();
        people.remember("C", vec![print(1.7)], 2).unwrap();
        let both = vec![print(0.3), print(1.7)];
        assert_eq!(
            people.remember_one("B", both.clone(), 3, false, false),
            Err(Refused::KnownAs("A and C".into()))
        );
        assert_eq!(
            people.remember_one("B", both, 4, true, false),
            Ok("B".into())
        );
        assert_eq!(people.names(), vec!["B".to_owned()]);
    }

    #[test]
    fn the_voice_asks_in_one_of_four_lines_and_anything_else_is_nothing() {
        assert_eq!(
            ask_of(br#"{"remember":"A"}"#),
            Some(Ask::Remember("A".into()))
        );
        assert_eq!(ask_of(br#"{"forget":"A"}"#), Some(Ask::Forget("A".into())));
        assert_eq!(
            ask_of(br#"{"remember":"A","one_face":true}"#),
            Some(Ask::RememberOne {
                name: "A".into(),
                replace: false,
                apart: false,
                known_only: false
            })
        );
        assert_eq!(
            ask_of(br#"{"remember":"A","one_face":true,"replace":true}"#),
            Some(Ask::RememberOne {
                name: "A".into(),
                replace: true,
                apart: false,
                known_only: false
            })
        );
        assert_eq!(
            ask_of(br#"{"remember":"A","one_face":true,"apart":true}"#),
            Some(Ask::RememberOne {
                name: "A".into(),
                replace: false,
                apart: true,
                known_only: false
            })
        );
        assert_eq!(
            ask_of(br#"{"remember":"A","one_face":true,"known_only":true}"#),
            Some(Ask::RememberOne {
                name: "A".into(),
                replace: false,
                apart: false,
                known_only: true
            })
        );
        assert_eq!(ask_of(br#"{"remember":"A","known_only":true}"#), None);
        assert_eq!(ask_of(br#"{"remember":"A","apart":true}"#), None);
        assert_eq!(ask_of(br#"{"remember":"A","replace":true}"#), None);
        assert_eq!(ask_of(br#"{"forget":"A","one_face":true}"#), None);
        // From a photo (`--photo-dir`): a name and the photo's file.
        assert_eq!(
            ask_of(br#"{"remember":"A","photo":"a.jpg"}"#),
            Some(Ask::RememberPhoto {
                name: "A".into(),
                file: "a.jpg".into(),
            })
        );
        // A photo never replaces anyone: it has no say for them.
        assert_eq!(
            ask_of(br#"{"remember":"A","photo":"a.jpg","replace":true}"#),
            None
        );
        // Its person's consent, one ask at a time.
        assert_eq!(ask_of(br#"{"photo_here":true}"#), Some(Ask::PhotoHere));
        assert_eq!(
            ask_of(br#"{"photo_asked":"A"}"#),
            Some(Ask::PhotoAsked("A".into()))
        );
        assert_eq!(
            ask_of(br#"{"photo_yes":"A"}"#),
            Some(Ask::PhotoYes {
                name: "A".into(),
                face: None
            })
        );
        // The face the voice heard saying it (`LAMP_PHOTO_SPEAKER=on`, #2856):
        // only beside a yes.
        assert_eq!(
            ask_of(br#"{"photo_yes":"A","face":"b0/f3"}"#),
            Some(Ask::PhotoYes {
                name: "A".into(),
                face: Some(Some("b0/f3".into()))
            })
        );
        // `null` is a `face` key too, not its absence (Fourth's P3 on
        // #3257): told apart for the yes, and refused beside anything else.
        assert_eq!(
            ask_of(br#"{"photo_yes":"A","face":null}"#),
            Some(Ask::PhotoYes {
                name: "A".into(),
                face: Some(None)
            })
        );
        assert_eq!(ask_of(br#"{"photo_here":true,"face":null}"#), None);
        assert_eq!(ask_of(br#"{"photo_no":"A","face":null}"#), None);
        assert_eq!(ask_of(br#"{"photo_no":"A","face":"b0/f3"}"#), None);
        assert_eq!(ask_of(br#"{"photo_here":true,"face":"b0/f3"}"#), None);
        assert_eq!(ask_of(br#"{"photo_asked":"A","face":"b0/f3"}"#), None);
        assert_eq!(
            ask_of(br#"{"photo_no":"A"}"#),
            Some(Ask::PhotoNo("A".into()))
        );
        assert_eq!(ask_of(br#"{"photo_yes":"A","photo_no":"A"}"#), None);
        assert_eq!(ask_of(br#"{"photo_here":false}"#), None);
        assert_eq!(ask_of(br#"{"photo":"a.jpg"}"#), None);
        assert_eq!(
            ask_of(br#"{"remember":"A","photo":"a.jpg","one_face":true}"#),
            None
        );
        assert_eq!(ask_of(br#"{"forget":"A","photo":"a.jpg"}"#), None);
        assert_eq!(ask_of(br#"{"list":true}"#), Some(Ask::List));
        assert_eq!(
            ask_of(br#"{"list":true,"waiting":true}"#),
            Some(Ask::ListWaiting)
        );
        assert_eq!(ask_of(br#"{"list":true,"waiting":false}"#), None);
        assert_eq!(ask_of(br#"{"waiting":true}"#), None);
        assert_eq!(ask_of(br#"{"who":true}"#), Some(Ask::Who));
        for nothing in [
            &br#"{"who":false}"#[..],
            br#"{"remember":"A","forget":"A"}"#,
            br#"{"remember":"A","extra":1}"#,
            br#"{}"#,
            b"who",
        ] {
            assert_eq!(ask_of(nothing), None);
        }
    }

    #[test]
    fn a_face_is_remembered_only_as_the_one_face_near_and_otherwise_says_why() {
        let mut taking = Taking::new("A".into(), 0);
        // Nobody there: said after a second and a half, not four.
        taking.look(&[], None);
        assert_eq!(taking.given_up(NOBODY_FOR_US - 1), None);
        assert_eq!(taking.given_up(NOBODY_FOR_US), Some(NotTaken::NoFace));
        // Then someone across the room, then two at the lamp: the full four
        // seconds to come closer or step aside.
        taking.look(&[0.05], None);
        assert_eq!(taking.given_up(NOBODY_FOR_US), None);
        assert_eq!(taking.given_up(TAKING_FOR_US), Some(NotTaken::TooFar));
        taking.look(&[0.2, 0.15], Some(print(0.3)));
        assert_eq!(taking.given_up(TAKING_FOR_US), Some(NotTaken::TwoFaces));
        assert!(taking.taken().is_none());
        // One person at the lamp, five looks: taken.
        let mut taking = Taking::new("A".into(), 0);
        for n in 0..MOST_PRINTS {
            assert!(taking.taken().is_none());
            taking.look(&[0.2, 0.04], Some(print(0.3 + n as f32 * 0.001)));
        }
        assert_eq!(taking.given_up(1), None);
        assert_eq!(taking.taken().unwrap().len(), MOST_PRINTS);
    }

    #[test]
    fn names_prints_and_people_are_bounded_and_a_bad_file_is_set_aside() {
        let path = file("bounds");
        let mut people = People::open(path.clone()).unwrap();
        for bad in ["", "  ", "1A", "rm -rf /", "A;", &"a".repeat(41)] {
            assert!(
                people.remember(bad, vec![print(0.3)], 1).is_err(),
                "{bad:?}"
            );
        }
        assert!(people.remember("B", vec![], 1).is_err());
        assert!(
            people
                .remember("B", vec![print(0.3); MOST_PRINTS + 1], 1)
                .is_err()
        );
        assert!(people.remember("B", vec![vec![0.5; PRINT - 1]], 1).is_err());
        assert_eq!(plain_name("Nguyễn Thị B").as_deref(), Some("Nguyễn Thị B"));
        assert_eq!(plain_name("O’Brien").as_deref(), Some("O’Brien"));
        for n in 0..MOST_PEOPLE {
            let name = format!("Person {}", char::from(b'A' + n as u8));
            people
                .remember(&name, vec![print(0.1 + n as f32)], 1)
                .unwrap();
        }
        assert!(people.remember("One More", vec![print(0.05)], 1).is_err());
        // Someone already known may be asked again even when full.
        people.remember("person a", vec![print(0.1)], 2).unwrap();
        assert_eq!(
            People::open(path.clone()).unwrap().names().len(),
            MOST_PEOPLE
        );
        // A person this build does not keep is set aside, never dropped
        // (#1505), and a file too large is moved there whole.
        std::fs::write(
            &path,
            b"{\"version\":1,\"people\":[{\"name\":\"x;y\",\"prints\":[],\"added_unix_s\":1}]}",
        )
        .unwrap();
        assert!(People::open(path.clone()).unwrap().names().is_empty());
        assert_eq!(set_aside_count(&path), 1);
        std::fs::write(&path, vec![b' '; MOST_FILE_BYTES as usize + 1]).unwrap();
        assert!(People::open(path.clone()).unwrap().names().is_empty());
        assert!(!path.exists(), "moved whole, not copied");
        assert_eq!(set_aside_count(&path), 2);
    }

    /// The set-aside folder's files, as names and modes.
    fn set_aside_files(path: &Path) -> Vec<(String, u32)> {
        use std::os::unix::fs::PermissionsExt;
        let folder = path.parent().unwrap().join(SET_ASIDE);
        let mut found: Vec<(String, u32)> = std::fs::read_dir(&folder)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .map(|entry| {
                        let mode = entry.metadata().unwrap().permissions().mode() & 0o777;
                        (entry.file_name().to_string_lossy().into_owned(), mode)
                    })
                    .collect()
            })
            .unwrap_or_default();
        found.sort();
        found
    }

    /// #1505, harm 3: a later build's field, on the file and on a person,
    /// is no reason to refuse: everyone loads, nothing is set aside, and the
    /// next save writes this build's fields only.
    #[test]
    fn a_later_field_reads_one_release_forward() {
        let path = file("forward");
        let one = serde_json::to_string(&print(0.2)).unwrap();
        std::fs::write(
            &path,
            format!(
                r#"{{"version":1,"later":true,"people":[{{"name":"Ann","prints":[{one}],"added_unix_s":1,"seen_unix_s":9}}]}}"#
            ),
        )
        .unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(people.names(), ["Ann"]);
        assert_eq!(set_aside_count(&path), 0);
        assert!(set_aside_files(&path).is_empty());
        people.remember("Bo", vec![print(0.7)], 2).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(
            !saved.contains("seen_unix_s") && !saved.contains("later"),
            "{saved}"
        );
    }

    /// One person this build cannot read is set aside, in a 0600 file in a
    /// 0700 folder; the others load and are saved back without them, so a
    /// restart sets nothing aside again.
    #[test]
    fn a_person_it_cannot_read_is_set_aside_and_the_rest_load() {
        let path = file("one-aside");
        let good = serde_json::to_string(&print(0.2)).unwrap();
        std::fs::write(
            &path,
            format!(
                r#"{{"version":1,"people":[{{"name":"Ann","prints":[{good}],"added_unix_s":1}},{{"name":"Cy","prints":"a newer shape","added_unix_s":1}}]}}"#
            ),
        )
        .unwrap();
        let people = People::open(path.clone()).unwrap();
        assert_eq!(people.names(), ["Ann"]);
        assert_eq!(set_aside_count(&path), 1);
        let files = set_aside_files(&path);
        assert_eq!(files.len(), 1, "{files:?}");
        assert!(files[0].0.starts_with("people-person-"), "{files:?}");
        assert_eq!(files[0].1, 0o600);
        {
            use std::os::unix::fs::PermissionsExt;
            let folder = path.parent().unwrap().join(SET_ASIDE);
            assert_eq!(
                std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
                0o700
            );
            let kept = std::fs::read_to_string(folder.join(&files[0].0)).unwrap();
            assert!(
                kept.contains("Cy") && kept.contains("a newer shape"),
                "{kept}"
            );
        }
        assert!(!std::fs::read_to_string(&path).unwrap().contains("Cy"));
        // Opened again: nothing more set aside.
        assert_eq!(People::open(path.clone()).unwrap().names(), ["Ann"]);
        assert_eq!(set_aside_files(&path).len(), 1);
    }

    /// A file it cannot read at all, a newer build's `version` or not JSON,
    /// is moved whole, and the eyes start knowing nobody.
    #[test]
    fn a_whole_file_it_cannot_read_is_moved_and_the_eyes_start() {
        for (name, text, starts) in [
            ("newer", r#"{"version":2,"people":[]}"#, "people-version-2"),
            ("broken", "not json at all", "people-not-JSON-"),
        ] {
            let path = file(name);
            std::fs::write(&path, text).unwrap();
            let people = People::open(path.clone()).unwrap();
            assert!(people.names().is_empty(), "{name}");
            assert!(!path.exists(), "{name}");
            let files = set_aside_files(&path);
            assert_eq!(files.len(), 1, "{name}: {files:?}");
            assert!(files[0].0.starts_with(starts), "{name}: {files:?}");
            let kept = path.parent().unwrap().join(SET_ASIDE).join(&files[0].0);
            assert_eq!(std::fs::read_to_string(kept).unwrap(), text, "{name}");
        }
    }

    /// "Forget my face" reaches what was set aside (the reviewer on #1558):
    /// a person set aside alone, and one in a whole file moved aside, are
    /// forgotten there too, and no set-aside file holds them after.
    #[test]
    fn forgetting_a_name_reaches_its_set_aside_records() {
        let path = file("forget-aside");
        let good = serde_json::to_string(&print(0.2)).unwrap();
        std::fs::write(
            &path,
            format!(
                r#"{{"version":1,"people":[{{"name":"Ann","prints":[{good}],"added_unix_s":1}},{{"name":"Cy","prints":"a newer shape","added_unix_s":1}},{{"name":"Di","prints":"a newer shape","added_unix_s":1}}]}}"#
            ),
        )
        .unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(set_aside_count(&path), 2);
        assert!(
            people.forget("cy").unwrap().forgot,
            "set aside, and forgotten there"
        );
        assert_eq!(set_aside_count(&path), 1);
        let folder = path.parent().unwrap().join(SET_ASIDE);
        for (name, _) in set_aside_files(&path) {
            let kept = std::fs::read_to_string(folder.join(name)).unwrap();
            assert!(!kept.contains("\"Cy\""), "{kept}");
        }
        // The last one in a file: the file goes.
        assert!(people.forget("Di").unwrap().forgot);
        assert!(set_aside_files(&path).is_empty());
        // A whole file moved aside, from a newer build.
        let path = file("forget-whole");
        std::fs::write(
            &path,
            format!(
                r#"{{"version":2,"people":[{{"name":"Ed","prints":[{good}],"added_unix_s":1}}]}}"#
            ),
        )
        .unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert!(people.names().is_empty());
        assert!(people.forget("Ed").unwrap().forgot);
        assert!(set_aside_files(&path).is_empty());
        assert!(
            !people.forget("Ed").unwrap().forgot,
            "not known anywhere now"
        );
    }

    /// #1586: a set-aside file that cannot be searched might hold the face.
    /// The forget says so (never "not known", never a fault) and waits: a
    /// face of theirs read back is dropped at once, and once the file can be
    /// searched it is forgotten there and nothing waits any more.
    #[test]
    fn a_forget_that_cannot_reach_a_set_aside_file_waits_and_is_finished_when_it_can() {
        let path = file("forget-waits");
        let good = serde_json::to_string(&print(0.2)).unwrap();
        let folder = path.parent().unwrap().join(SET_ASIDE);
        std::fs::create_dir(&folder).unwrap();
        let unreadable = folder.join("people-whole-0000.json");
        std::fs::write(&unreadable, "not json").unwrap();
        let fay = format!(
            r#"{{"version":1,"people":[{{"name":"Fay","prints":[{good}],"added_unix_s":1}}]}}"#
        );
        std::fs::write(&path, &fay).unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(people.names(), ["Fay"]);
        assert_eq!(
            people.forget("Fay").unwrap(),
            Forgot {
                forgot: true,
                unsearched: 1
            }
        );
        assert!(people.names().is_empty());
        // It waits, hashed: the name itself is never kept for it, and it is
        // not counted as anyone's record.
        let waiting = std::fs::read_to_string(folder.join(PENDING_FORGETS)).unwrap();
        assert!(!waiting.to_lowercase().contains("fay"), "{waiting}");
        assert_eq!(set_aside_count(&path), 1);
        // Read back into the file (by a later build, or by hand): forgotten
        // again at once.
        std::fs::write(&path, &fay).unwrap();
        let people = People::open(path.clone()).unwrap();
        assert!(people.names().is_empty());
        assert!(!std::fs::read_to_string(&path).unwrap().contains("Fay"));
        assert!(folder.join(PENDING_FORGETS).exists(), "still waits");
        // The set-aside file can be searched now, and holds her: forgotten
        // there, and nothing waits.
        std::fs::write(&unreadable, &fay).unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert!(!unreadable.exists(), "her record was all that was in it");
        assert!(!folder.join(PENDING_FORGETS).exists());
        assert_eq!(set_aside_count(&path), 0);
        assert_eq!(
            people.forget("Fay").unwrap(),
            Forgot {
                forgot: false,
                unsearched: 0
            }
        );

        // A set-aside person whose name is no plain string might be anyone,
        // so it cannot be searched either (the reviewer on #1558).
        let path = file("forget-nameless");
        std::fs::write(
            &path,
            r#"{"version":1,"people":[{"name":{"given":"Cy"},"prints":[],"added_unix_s":1}]}"#,
        )
        .unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(set_aside_count(&path), 1);
        assert_eq!(
            people.forget("Cy").unwrap(),
            Forgot {
                forgot: false,
                unsearched: 1
            }
        );
        assert_eq!(
            set_aside_count(&path),
            1,
            "kept: nothing can be told about it"
        );
    }

    /// #2850 (lamp-c0a4, 22 October): a 2-byte set-aside
    /// `people-not-a-list-of-people-….json`, `{}`, made every forget wait.
    /// JSON that holds nothing (`{}`, `[]`, a number, `null`) holds nobody,
    /// so it is searched and a forget finishes; one that can't be read, or
    /// an object with something in it but no list of people (a newer build's
    /// shape), still keeps it waiting (#1586).
    #[test]
    fn a_set_aside_file_that_holds_nothing_never_keeps_a_forget_waiting() {
        let good = serde_json::to_string(&print(0.2)).unwrap();
        let fay = format!(
            r#"{{"version":1,"people":[{{"name":"Fay","prints":[{good}],"added_unix_s":1}}]}}"#
        );
        for (name, text, unsearched) in [
            ("empty-object", "{}", 0),
            ("empty-list", "[]", 0),
            ("number", "7", 0),
            ("null", "null", 0),
            ("garbled", "{\"peo", 1),
            ("newer-shape", r#"{"version":3,"faces":{"Fay":[1]}}"#, 1),
            ("a-name", r#""Fay""#, 1),
        ] {
            let path = file(&format!("aside-holds-{name}"));
            let folder = path.parent().unwrap().join(SET_ASIDE);
            std::fs::create_dir(&folder).unwrap();
            let aside = folder.join("people-not-a-list-of-people-0000.json");
            std::fs::write(&aside, text).unwrap();
            std::fs::write(&path, &fay).unwrap();
            let mut people = People::open(path.clone()).unwrap();
            assert_eq!(
                people.forget("Fay").unwrap(),
                Forgot {
                    forgot: true,
                    unsearched
                },
                "{name}"
            );
            assert_eq!(
                folder.join(PENDING_FORGETS).exists(),
                unsearched > 0,
                "{name}: a forget waits only on a file that might hold her"
            );
            assert!(aside.exists(), "{name}: never removed");
        }
    }

    /// #1680's rule for the forgets that wait (#2052's audit): a file from a
    /// later build, with fields this one doesn't know, is read and its waits
    /// kept; one that can't be read is set aside, kept as it was, never
    /// counted as anyone's records, and a forget goes on and waits afresh.
    /// Before, every forget failed while it couldn't be read.
    #[test]
    fn the_forgets_that_wait_never_stop_a_forget() {
        let good = serde_json::to_string(&print(0.2)).unwrap();
        let fay = format!(
            r#"{{"version":1,"people":[{{"name":"Fay","prints":[{good}],"added_unix_s":1}}]}}"#
        );
        let setup = |name: &str, waits: &str| {
            let path = file(name);
            let folder = path.parent().unwrap().join(SET_ASIDE);
            std::fs::create_dir(&folder).unwrap();
            // One set-aside file nothing can search, so a forget must wait.
            std::fs::write(folder.join("people-whole-0000.json"), "not json").unwrap();
            std::fs::write(folder.join(PENDING_FORGETS), waits).unwrap();
            std::fs::write(&path, &fay).unwrap();
            (path, folder)
        };
        let waits_for = |folder: &Path| -> Vec<String> {
            let text = std::fs::read_to_string(folder.join(PENDING_FORGETS)).unwrap();
            let value: serde_json::Value = serde_json::from_str(&text).unwrap();
            value["forget"]
                .as_array()
                .unwrap()
                .iter()
                .map(|wait| wait["hash"].as_str().unwrap().to_owned())
                .collect()
        };
        let waited = Forgot {
            forgot: true,
            unsearched: 1,
        };

        // From a later build: a field at its top and in a wait.
        let later = format!(
            r#"{{"forget":[{{"hash":"{}","at_unix_s":5,"why":"asked"}}],"kind":2}}"#,
            name_hash("Gil")
        );
        let (path, folder) = setup("pending-later", &later);
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(people.forget("Fay").unwrap(), waited);
        assert_eq!(waits_for(&folder), [name_hash("Gil"), name_hash("Fay")]);

        // Not readable at all: set aside as it was, and the forget waits.
        let (path, folder) = setup("pending-unreadable", "{\"forget\": [tor");
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(people.forget("Fay").unwrap(), waited);
        assert!(people.names().is_empty());
        assert_eq!(waits_for(&folder), [name_hash("Fay")]);
        let kept: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with("forgets-pending.unreadable-"))
            .collect();
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(
            std::fs::read_to_string(folder.join(&kept[0])).unwrap(),
            "{\"forget\": [tor"
        );
        // Never anyone's records: still the one set-aside file.
        assert_eq!(set_aside_count(&path), 1);

        // The reviewer on #2070: the build that wrote it, back after a step
        // back, reads it again. At its next start its waits are merged back,
        // the later word kept for a name in both, and the copy goes.
        std::fs::write(
            folder.join(&kept[0]),
            format!(
                r#"{{"forget":[{{"hash":"{}","at_unix_s":7}},{{"hash":"{}","at_unix_s":1}}]}}"#,
                name_hash("Gil"),
                name_hash("Fay")
            ),
        )
        .unwrap();
        let fay_asked = {
            let text = std::fs::read_to_string(folder.join(PENDING_FORGETS)).unwrap();
            let value: serde_json::Value = serde_json::from_str(&text).unwrap();
            value["forget"][0]["at_unix_s"].as_u64().unwrap()
        };
        People::open(path.clone()).unwrap();
        assert_eq!(waits_for(&folder), [name_hash("Fay"), name_hash("Gil")]);
        let text = std::fs::read_to_string(folder.join(PENDING_FORGETS)).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["forget"][0]["at_unix_s"].as_u64(), Some(fay_asked));
        assert!(!folder.join(&kept[0]).exists());
        assert_eq!(set_aside_count(&path), 1);
    }

    /// Twelve's P2 on #1767: a waiting forget covers only the faces kept
    /// before it was asked. Someone remembered again after is theirs to
    /// keep, across a start and a forget of someone else, while their old
    /// record still goes once its set-aside file can be searched.
    #[test]
    fn someone_remembered_after_a_waiting_forget_is_kept() {
        let path = file("forget-then-remember");
        let folder = path.parent().unwrap().join(SET_ASIDE);
        std::fs::create_dir(&folder).unwrap();
        let unreadable = folder.join("people-whole-0000.json");
        std::fs::write(&unreadable, "not json").unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(people.forget_at("Fay", 100).unwrap().unsearched, 1);
        people
            .remember("Fay", vec![print(0.7)], 200)
            .expect("remembered again");
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(people.names(), ["Fay"], "her later word stands");
        people.forget_at("Gus", 300).unwrap();
        assert_eq!(People::open(path.clone()).unwrap().names(), ["Fay"]);
        // Her old record, kept before she asked, still goes when it can be
        // searched; her new one stays.
        let good = serde_json::to_string(&print(0.2)).unwrap();
        std::fs::write(
            &unreadable,
            format!(
                r#"{{"version":1,"people":[{{"name":"Fay","prints":[{good}],"added_unix_s":50}},{{"name":"Fay","prints":[{good}]}}]}}"#
            ),
        )
        .unwrap();
        let people = People::open(path.clone()).unwrap();
        assert!(
            !unreadable.exists(),
            "both old records gone, the timeless one too"
        );
        assert_eq!(people.names(), ["Fay"]);
        assert!(!folder.join(PENDING_FORGETS).exists());
    }

    /// A temporary file a crash left in `set-aside/` is neither counted nor
    /// searched; and a linked `set-aside` is not followed by `forget` or the
    /// count (the reviewer on #1558).
    #[test]
    fn a_left_temporary_file_and_a_linked_folder_are_left_alone() {
        let path = file("aside-temporary");
        let folder = path.parent().unwrap().join(SET_ASIDE);
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("people-person-0000.json.new"), "cut sho").unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(set_aside_count(&path), 0);
        assert!(!people.forget("Hal").unwrap().forgot);

        let path = file("aside-linked");
        let elsewhere = path.parent().unwrap().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::write(
            elsewhere.join("people-person-1111.json"),
            r#"{"version":1,"people":[{"name":"Ivy","prints":"x","added_unix_s":1}]}"#,
        )
        .unwrap();
        std::os::unix::fs::symlink(&elsewhere, path.parent().unwrap().join(SET_ASIDE)).unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(set_aside_count(&path), 1, "said as one, not followed");
        assert!(people.forget("Ivy").is_err());
        assert!(elsewhere.join("people-person-1111.json").exists());
    }

    /// The same record set aside again (a crash, or a failed save back,
    /// before the rest were saved) is one file, counted once; and a
    /// set-aside that is a link is refused, never followed.
    #[test]
    fn the_same_record_is_set_aside_once_and_a_linked_folder_is_refused() {
        let path = file("aside-once");
        let text =
            r#"{"version":1,"people":[{"name":"Gus","prints":"a newer shape","added_unix_s":1}]}"#;
        std::fs::write(&path, text).unwrap();
        People::open(path.clone()).unwrap();
        // As if the save back never happened.
        std::fs::write(&path, text).unwrap();
        People::open(path.clone()).unwrap();
        assert_eq!(set_aside_files(&path).len(), 1);
        assert_eq!(set_aside_count(&path), 1);

        let path = file("aside-link");
        let elsewhere = path.parent().unwrap().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, path.parent().unwrap().join(SET_ASIDE)).unwrap();
        std::fs::write(&path, "not json").unwrap();
        assert!(People::open(path.clone()).is_err());
        assert!(path.exists(), "nothing moved through the link");
        assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    }

    /// #2176 row 3: with `LAMP_MEMORY_STABLE_ID=on`, a person keeps one
    /// memory id from their first remembering, through a later one and a
    /// rename (A to B carries A's id), and the known file has it on the line
    /// after the name.
    #[test]
    fn a_rename_keeps_the_memory_id_and_the_known_file_tells_it() {
        use lamp_msgs::known::person_id;
        let path = file("stable-rename");
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        people.remember("Minh", vec![print(0.3)], 1).unwrap();
        assert_eq!(people.id_of("Minh"), Some(person_id("Minh")));
        // Remembered again: the same id.
        assert_eq!(
            people.remember_one("minh", vec![print(0.31)], 2, false, false),
            Ok("minh".into())
        );
        assert_eq!(people.id_of("Minh"), Some(person_id("Minh")));
        // Renamed, said yes to: Sam keeps Minh's id, in the file too.
        assert_eq!(
            people.remember_one("Sam", vec![print(0.31)], 3, true, false),
            Ok("Sam".into())
        );
        assert_eq!(people.names(), vec!["Sam".to_owned()]);
        assert_eq!(people.id_of("Sam"), Some(person_id("Minh")));
        let reopened = People::open(path.clone()).unwrap().with_stable_ids(true);
        assert_eq!(reopened.id_of("Sam"), Some(person_id("Minh")));
        // The known file: the name, then the id.
        let known = path.with_file_name("known");
        let id = people.id_of("Sam");
        keep_known(&known, Some("Sam"), id.as_deref(), None);
        assert_eq!(
            std::fs::read_to_string(&known).unwrap(),
            format!("Sam\n{}\n", person_id("Minh"))
        );
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// #5485: a rename keeps the old name as an alias, reopened too; a
    /// rename back drops the name now kept from the aliases, and none is
    /// kept twice, any case. A file from before aliases still loads, with
    /// none, and is only read.
    #[test]
    fn a_rename_keeps_the_old_name_as_an_alias() {
        let path = file("alias-rename");
        let old = format!(
            r#"{{"version":1,"people":[{{"name":"Odile","prints":[{:?}],"added_unix_s":1}}]}}"#,
            print(0.3)
        );
        std::fs::write(&path, &old).unwrap();
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        assert!(people.people[0].aliases.is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), old, "only read");
        let aliases = |people: &People| people.people[0].aliases.clone();
        people
            .remember_one("Bram", vec![print(0.31)], 2, true, false)
            .unwrap();
        assert_eq!(aliases(&people), vec!["Odile".to_owned()]);
        let reopened = People::open(path.clone()).unwrap();
        assert_eq!(aliases(&reopened), vec!["Odile".to_owned()]);
        // Remembered again under the same name: the aliases stay.
        people
            .remember_one("Bram", vec![print(0.31)], 3, false, false)
            .unwrap();
        assert_eq!(aliases(&people), vec!["Odile".to_owned()]);
        // Renamed back: the name kept is never its own alias.
        people
            .remember_one("odile", vec![print(0.31)], 4, true, false)
            .unwrap();
        assert_eq!(aliases(&people), vec!["Bram".to_owned()]);
        // Renamed again, in another case: only the name left behind.
        people
            .remember_one("BRAM", vec![print(0.31)], 5, true, false)
            .unwrap();
        assert_eq!(aliases(&people), vec!["odile".to_owned()]);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// #5485, the reviewer's P2 on #5570: a forget of a name kept only as
    /// an alias reaches it. The alias goes, the person under their live
    /// name stays, the forget says it forgot, and the file holds no trace.
    #[test]
    fn forgetting_an_old_name_drops_the_alias() {
        let path = file("alias-forget");
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        people.remember("Odile", vec![print(0.3)], 1).unwrap();
        people
            .remember_one("Bram", vec![print(0.31)], 2, true, false)
            .unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("Odile"));
        assert!(people.forget("odile").unwrap().forgot);
        assert_eq!(people.names(), vec!["Bram".to_owned()]);
        assert!(people.people[0].aliases.is_empty());
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            !String::from_utf8_lossy(&bytes)
                .to_lowercase()
                .contains("odile"),
            "no trace"
        );
        assert!(!people.forget("Odile").unwrap().forgot, "not known now");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// The same in a set-aside record: the alias leaves the file, the
    /// record under its live name stays there.
    #[test]
    fn forgetting_an_old_name_drops_the_alias_set_aside() {
        let path = file("alias-forget-aside");
        let good = serde_json::to_string(&print(0.2)).unwrap();
        std::fs::write(
            &path,
            format!(
                r#"{{"version":1,"people":[{{"name":"Ann","prints":[{good}],"added_unix_s":1}},{{"name":"Bram","prints":"a newer shape","added_unix_s":1,"aliases":["Odile"]}}]}}"#
            ),
        )
        .unwrap();
        let mut people = People::open(path.clone()).unwrap();
        assert_eq!(set_aside_count(&path), 1);
        assert!(people.forget("ODILE").unwrap().forgot);
        assert_eq!(set_aside_count(&path), 1, "Bram stays set aside");
        let folder = path.parent().unwrap().join(SET_ASIDE);
        for (name, _) in set_aside_files(&path) {
            let kept = std::fs::read_to_string(folder.join(name)).unwrap();
            assert!(kept.contains("\"Bram\""), "{kept}");
            assert!(!kept.to_lowercase().contains("odile"), "{kept}");
        }
        assert!(!people.forget("Odile").unwrap().forgot, "not known now");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// The reviewer's P3 on #5570: a new record under a name another holds
    /// as an alias takes it from that record, so no two hold it.
    #[test]
    fn a_new_name_leaves_another_records_aliases() {
        let path = file("alias-new-name");
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        people.remember("Odile", vec![print(0.3)], 1).unwrap();
        people
            .remember_one("Bram", vec![print(0.31)], 2, true, false)
            .unwrap();
        people.remember("Odile", vec![print(0.9)], 3).unwrap();
        let bram = people
            .people
            .iter()
            .find(|person| person.name == "Bram")
            .unwrap();
        assert!(bram.aliases.is_empty());
        let reopened = People::open(path.clone()).unwrap();
        assert!(
            reopened
                .people
                .iter()
                .all(|person| person.aliases.is_empty())
        );
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Nobody's memory moves: a record from before the stable id, with no
    /// id, is given exactly `person_id` of its name, written with its next
    /// write; until then the file is as it was.
    #[test]
    fn an_old_record_with_no_id_keeps_its_memory_key() {
        let path = file("stable-old");
        let old = format!(
            r#"{{"version":1,"people":[{{"name":"Lan","prints":[{:?}],"added_unix_s":1}}]}}"#,
            print(0.3)
        );
        std::fs::write(&path, &old).unwrap();
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        assert_eq!(
            people.id_of("Lan"),
            Some(lamp_msgs::known::person_id("Lan"))
        );
        assert_eq!(people.id_of("Lan").unwrap(), "p-094a367b026246fb");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), old, "only read");
        people.tell_visits("Lan", true).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""id":"p-094a367b026246fb""#), "{text}");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Two people never share one id: a new "Minh" after the first was
    /// renamed Sam (who keeps Minh's id) is given Minh's id with `-2`; and
    /// of two records with one id in the file, the later is given another.
    #[test]
    fn two_people_never_share_one_memory_id() {
        use lamp_msgs::known::person_id;
        let path = file("stable-two");
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        people.remember("Minh", vec![print(0.3)], 1).unwrap();
        people
            .remember_one("Sam", vec![print(0.3)], 2, true, false)
            .unwrap();
        // Prints apart from Sam's: someone new.
        assert_eq!(
            people.remember_one("Minh", vec![print(1.7)], 3, false, true),
            Ok("Minh".into())
        );
        let minh = person_id("Minh");
        assert_eq!(people.id_of("Sam"), Some(minh.clone()));
        assert_eq!(people.id_of("Minh"), Some(format!("{minh}-2")));
        // A file where two share one: the later is given another.
        let shared = format!(
            r#"{{"version":1,"people":[{{"name":"Sam","prints":[{:?}],"added_unix_s":1,"id":"{minh}"}},{{"name":"Minh","prints":[{:?}],"added_unix_s":1,"id":"{minh}"}}]}}"#,
            print(0.3),
            print(1.7)
        );
        std::fs::write(&path, shared).unwrap();
        let people = People::open(path.clone()).unwrap().with_stable_ids(true);
        assert_eq!(people.id_of("Sam"), Some(minh.clone()));
        assert_eq!(people.id_of("Minh"), Some(format!("{minh}-2")));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Ids already held go first: a file an older eyes build saved, a new
    /// "Minh" with no id before Sam (renamed from Minh, holding Minh's id).
    /// Sam keeps the id, so Sam's memory stays; the new Minh gets `-2`.
    #[test]
    fn a_held_id_is_kept_before_an_earlier_record_with_none_is_given_one() {
        use lamp_msgs::known::person_id;
        let path = file("stable-order");
        let minh = person_id("Minh");
        let older = format!(
            r#"{{"version":1,"people":[{{"name":"Minh","prints":[{:?}],"added_unix_s":1}},{{"name":"Sam","prints":[{:?}],"added_unix_s":1,"id":"{minh}"}}]}}"#,
            print(1.7),
            print(0.3)
        );
        std::fs::write(&path, older).unwrap();
        let people = People::open(path.clone()).unwrap().with_stable_ids(true);
        assert_eq!(people.id_of("Sam"), Some(minh.clone()));
        assert_eq!(people.id_of("Minh"), Some(format!("{minh}-2")));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// The reviewer-lead's chain on #2330: "Lan" renamed "Mai" keeps `p-` of
    /// "Lan"; then "Minh" renamed "Lan" keeps `p-` of "Minh". Forgetting
    /// "Lan" says her by-name id is not free (Mai holds it), so the app's
    /// remove leaves Mai's memory. One person never renamed, forgotten, is
    /// free; and off, the name is always the only key, so free.
    #[test]
    fn a_forget_says_whether_the_names_memory_id_is_someone_elses() {
        use lamp_msgs::known::person_id;
        let path = file("stable-chain");
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        people.remember("Lan", vec![print(0.3)], 1).unwrap();
        people
            .remember_one("Mai", vec![print(0.3)], 2, true, false)
            .unwrap();
        people
            .remember_one("Minh", vec![print(1.7)], 3, false, true)
            .unwrap();
        people
            .remember_one("Lan", vec![print(1.7)], 4, true, false)
            .unwrap();
        assert_eq!(people.id_of("Mai"), Some(person_id("Lan")));
        assert_eq!(people.id_of("Lan"), Some(person_id("Minh")));
        people.forget_at("Lan", 5).unwrap();
        assert!(!people.name_id_free("Lan"), "Mai holds Lan's by-name id");
        assert_eq!(people.id_of("Mai"), Some(person_id("Lan")));
        // Mai herself, forgotten: her name's id is nobody's.
        people.forget_at("Mai", 6).unwrap();
        assert!(people.name_id_free("Mai"));
        assert!(people.name_id_free("Lan"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        // One person, never renamed: free once forgotten.
        let path = file("stable-plain");
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(true);
        people.remember("Lan", vec![print(0.3)], 1).unwrap();
        people.forget_at("Lan", 2).unwrap();
        assert!(people.name_id_free("Lan"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        // Off: free, whatever ids an earlier run left in the file.
        let path = file("stable-chain-off");
        let held = format!(
            r#"{{"version":1,"people":[{{"name":"Mai","prints":[{:?}],"added_unix_s":1,"id":"{}"}}]}}"#,
            print(0.3),
            person_id("Lan")
        );
        std::fs::write(&path, held).unwrap();
        let people = People::open(path.clone()).unwrap().with_stable_ids(false);
        assert!(people.name_id_free("Lan"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// Off (the default), nothing changes: no id in the people file or the
    /// known file, byte for byte as before, and a rename carries nothing,
    /// no alias either (#5485).
    #[test]
    fn without_the_stable_id_the_files_are_as_before() {
        let path = file("stable-off");
        let mut people = People::open(path.clone()).unwrap().with_stable_ids(false);
        people.remember("Minh", vec![print(0.3)], 1).unwrap();
        people
            .remember_one("Sam", vec![print(0.3)], 2, true, false)
            .unwrap();
        assert_eq!(people.id_of("Sam"), None);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("\"id\""), "{text}");
        let kept: serde_json::Value = serde_json::from_str(&text).unwrap();
        let keys: Vec<&String> = kept["people"][0].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["added_unix_s", "name", "prints"]);
        assert_eq!(kept["people"].as_array().unwrap().len(), 1);
        let known = path.with_file_name("known");
        keep_known(&known, Some("Sam"), people.id_of("Sam").as_deref(), None);
        assert_eq!(std::fs::read_to_string(&known).unwrap(), "Sam\n");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// A unit print on `axis`, mixed with `axis + 1` so its likeness to
    /// the pure `axis` print is `alike`.
    fn print_alike(axis: usize, alike: f32) -> Vec<f32> {
        let mut print = vec![0.0; PRINT];
        print[axis] = alike;
        print[axis + 1] = (1.0 - alike * alike).max(0.0).sqrt();
        print
    }

    /// The plan's T3 (the owner's call on #7933, 20 Nov 01:55): with
    /// `LAMP_FACE_STICKY`, a match, misses, a print under 0.30 on the same
    /// id, then 10 s with no face, then a match: the name holds throughout.
    /// No face for 31 s clears it; so does a print on a new id. Off, today's
    /// hold: a print under 0.30 lets go.
    #[test]
    fn sticky_holds_the_name_through_unknown_prints_on_its_id() {
        let start = Instant::now();
        let mut held = Held::new(true).sticky(true).following(true);
        held.matched(start, Some("f3".to_owned()));
        let mut at = start;
        // Misses: their face on its id, no print.
        for _ in 0..3 {
            at += RECOGNISE_EVERY;
            held.looked(|id| id == "f3", true);
            assert!(held.keeps_unprinted(at, true, Some("f3")));
            held.seen_theirs(at);
        }
        // A print under 0.30 on the same id, any likeness: kept.
        at += RECOGNISE_EVERY;
        for likeness in [Some(0.29), Some(0.05), None] {
            assert!(held.keeps_print(at, likeness, Some("f3")), "{likeness:?}");
        }
        held.seen_theirs(at);
        // Then 10 s with no face.
        for gone in [2, 6, 10] {
            assert!(
                held.keeps_unprinted(at + Duration::from_secs(gone), false, None),
                "{gone} s"
            );
        }
        // Then a match.
        at += Duration::from_secs(10);
        held.matched(at, Some("f3".to_owned()));
        assert!(held.holding());
        // No face for 31 s clears it.
        assert!(held.keeps_unprinted(at + Duration::from_secs(29), false, None));
        assert!(!held.keeps_unprinted(at + Duration::from_secs(31), false, None));
        // A print on a new id lets go; the followed id keeps.
        assert!(!held.keeps_print(at + RECOGNISE_EVERY, Some(0.29), Some("f9")));
        assert!(held.follow(at + RECOGNISE_EVERY, Some("f4"), Some("f3"), 1));
        assert!(held.keeps_print(at + RECOGNISE_EVERY, Some(0.10), Some("f4")));
        // Off: today's hold lets a print under 0.30 go.
        let mut off = Held::new(true);
        off.matched(start, Some("f3".to_owned()));
        off.looked(|id| id == "f3", true);
        assert!(!off.keeps_print(start + RECOGNISE_EVERY, Some(0.29), Some("f3")));
    }

    /// T3 with no print: a covered face the detector misses (25 s), a
    /// turned head on their own id, or their box on the id that follows it,
    /// past today's 4 s, to [`STICKY_HOLD`] since their face was last seen.
    /// Off, 4 s as before.
    #[test]
    fn sticky_holds_the_name_through_no_print_to_its_bound() {
        let start = Instant::now();
        let mut held = Held::new(true).sticky(true).following(true);
        held.matched(start, Some("f3".to_owned()));
        held.looked(|id| id == "f3", true);
        // No face detected for 25 s.
        for gone in [4, 10, 25] {
            let at = start + Duration::from_secs(gone);
            assert!(held.keeps_unprinted(at, false, None), "{gone} s");
            assert_eq!(held.unprinted(at, false, None), Unprinted::Sure, "{gone} s");
        }
        // A turned head, no print, on their unbroken id.
        assert!(held.keeps_unprinted(start + Duration::from_secs(20), true, Some("f3")));
        // Another near face with no print: not theirs.
        assert!(!held.keeps_unprinted(start + Duration::from_secs(20), true, Some("f9")));
        // Their box lost, on the id that follows it, no print.
        let then = start + Duration::from_secs(20);
        assert!(held.follow(then, Some("f4"), Some("f3"), 1));
        assert!(held.keeps_unprinted(then, true, Some("f4")));
        // The bound: 30 s from the last match.
        assert!(!held.keeps_unprinted(start + STICKY_HOLD, false, None));
        assert_eq!(
            held.unprinted(start + STICKY_HOLD, false, None),
            Unprinted::LetGo
        );
        // Off: nobody near keeps only today's 4 s from the match.
        let mut off = Held::new(true);
        off.matched(start, Some("f3".to_owned()));
        assert!(off.keeps_unprinted(start + Duration::from_secs(3), false, None));
        assert!(!off.keeps_unprinted(start + Duration::from_secs(5), false, None));
    }

    /// lamp-74ff, 19 Nov at lunch: its one enrolled user ate with his hands
    /// over his face, a face on his id the whole time and matched in none of
    /// about 230 looks. With `LAMP_FACE_STICKY` each look of his face on its
    /// id renews the hold, so the name stays all meal; only nobody near for
    /// [`STICKY_HOLD`] ends it.
    #[test]
    fn a_face_on_its_id_unmatched_for_minutes_keeps_its_name() {
        let start = Instant::now();
        let mut held = Held::new(true).sticky(true);
        held.matched(start, Some("f3".to_owned()));
        let mut at = start;
        while at < start + Duration::from_secs(9 * 60) {
            at += RECOGNISE_EVERY;
            held.looked(|id| id == "f3", true);
            assert!(held.keeps_print(at, Some(0.12), Some("f3")));
            held.seen_theirs(at);
        }
        assert!(held.keeps_unprinted(at + Duration::from_secs(29), false, None));
        assert!(!held.keeps_unprinted(at + STICKY_HOLD, false, None));
        // Off the sticky switch, seeing renews nothing.
        let mut off = Held::new(true);
        off.matched(start, Some("f3".to_owned()));
        off.seen_theirs(start + Duration::from_secs(3));
        assert!(!off.keeps_unprinted(start + KNOWN_HOLD, false, None));
    }

    /// T4's two looks (`Takeover`): the second look of the same person
    /// within `TAKEOVER_WITHIN`, each over the held person's likeness, takes
    /// the name; the first keeps the one held ([`sticky_look`]).
    #[test]
    fn another_enrolled_person_takes_the_name_only_on_two_looks() {
        let start = Instant::now();
        let mut takeover = Takeover::default();
        assert!(!takeover.look(start, "Bea", 0.50, Some(0.20)));
        assert!(takeover.pending());
        assert!(takeover.look(start + RECOGNISE_EVERY, "Bea", 0.45, Some(0.21)));
        // Too far apart: the second look is a first again.
        let mut slow = Takeover::default();
        assert!(!slow.look(start, "Bea", 0.50, Some(0.20)));
        assert!(!slow.look(
            start + TAKEOVER_WITHIN + Duration::from_millis(1),
            "Bea",
            0.50,
            Some(0.20)
        ));
        // Not over the held person's likeness: nothing starts.
        let mut under = Takeover::default();
        assert!(!under.look(start, "Bea", 0.40, Some(0.41)));
        assert!(!under.pending());
        // Another name between the two looks: a first again.
        let mut two = Takeover::default();
        assert!(!two.look(start, "Bea", 0.50, Some(0.20)));
        assert!(!two.look(start + RECOGNISE_EVERY, "Cal", 0.50, Some(0.20)));
        // A match of the held person resets it.
        two.reset();
        assert!(!two.pending());
        // The held person no longer kept: taken at once.
        assert!(Takeover::default().look(start, "Bea", 0.50, None));
    }

    /// The plan's T4 (the owner's call on #7933, 20 Nov 01:55, overruling
    /// the 22:14 drop on the first look): held A, one stray B print on A's
    /// face keeps A; a second within `TAKEOVER_WITHIN` switches to B. B on a
    /// new id is named as found (T3 clears A on a new id anyway). Off, as
    /// found.
    #[test]
    fn one_stray_print_of_another_enrolled_person_keeps_the_one_held() {
        let start = Instant::now();
        let step = RECOGNISE_EVERY;
        let mut held = Held::new(true).sticky(true);
        held.matched(start, Some("f3".to_owned()));
        let mut takeover = Takeover::default();
        let look = |takeover: &mut Takeover, held: &Held, at, id| {
            sticky_look(
                held,
                takeover,
                at,
                Some("Ann"),
                Some(("Bea", 0.50)),
                Some(0.20),
                id,
                None,
            )
        };
        // One stray B print: A kept.
        assert_eq!(
            look(&mut takeover, &held, start + step, Some("f3")),
            StickyLook::KeepsHeld
        );
        assert!(
            held.keeps_print(start + step, Some(0.20), Some("f3")),
            "A held"
        );
        // A's own match between: nothing pending.
        assert_eq!(
            sticky_look(
                &held,
                &mut takeover,
                start + step * 2,
                Some("Ann"),
                Some(("Ann", 0.6)),
                Some(0.6),
                Some("f3"),
                None
            ),
            StickyLook::AsFound
        );
        assert!(!takeover.pending());
        // Two B prints within 4 s: B.
        assert_eq!(
            look(&mut takeover, &held, start + step * 3, Some("f3")),
            StickyLook::KeepsHeld
        );
        assert_eq!(
            look(&mut takeover, &held, start + step * 4, Some("f3")),
            StickyLook::SecondLook
        );
        // B on a new id: as found.
        assert_eq!(
            look(&mut Takeover::default(), &held, start + step, Some("f9")),
            StickyLook::AsFound
        );
        // Off: as found.
        let mut off = Held::new(true);
        off.matched(start, Some("f3".to_owned()));
        assert_eq!(
            look(&mut Takeover::default(), &off, start + step, Some("f3")),
            StickyLook::AsFound
        );
    }

    /// With a name held under `LAMP_FACE_STICKY`, a newly seen near face (a
    /// new id, or a box jump over a third of its width) is checked on the
    /// next look, outside the 2 s cadence; a steady box asks for no extra
    /// print. It only speeds recognition and agrees with T3: the print on a
    /// new id lets the name go, one on the same id keeps it.
    #[test]
    fn a_newly_seen_face_is_printed_at_once_while_a_name_is_held() {
        let start = Instant::now();
        let look = Duration::from_millis(100);
        let mut held = Held::new(true).sticky(true);
        held.matched(start, Some("f3".to_owned()));
        // A steady box: no extra print within the 2 s cadence.
        let mut new_face = NewFace::default();
        // The look that matched them: its check answers it.
        new_face.looked(Some((Some("f3"), 160.0, 60.0)), true);
        new_face.checked();
        let mut extra = 0;
        for step in 0..19u32 {
            let at = start + look * step;
            new_face.looked(Some((Some("f3"), 160.0 + (step % 3) as f32, 60.0)), true);
            if new_face.due(Some(start), at) {
                extra += 1;
                new_face.checked();
            }
        }
        assert_eq!(extra, 0, "no extra print on a steady box");
        assert!(!recognise_due(Some(start), false, start + look * 18));
        // A new id: a print on the next look, not theirs: the name drops.
        let at = start + Duration::from_millis(1_000);
        new_face.looked(Some((Some("f9"), 161.0, 60.0)), true);
        assert!(
            new_face.due(Some(start), at),
            "a new id is printed on the next look"
        );
        assert!(
            !recognise_due(Some(start), false, at),
            "outside the 2 s cadence"
        );
        new_face.checked();
        assert!(
            !held.keeps_print(at, Some(0.21), Some("f9")),
            "a new id: let go (T3)"
        );
        // Once printed, the same id asks for nothing more.
        new_face.looked(Some((Some("f9"), 161.0, 60.0)), true);
        assert!(!new_face.due(Some(at), at + look * 6));
        // A box jump (on the same id) does the same.
        let mut jump = NewFace::default();
        jump.looked(Some((Some("f3"), 100.0, 60.0)), true);
        jump.checked();
        jump.looked(Some((Some("f3"), 100.0 + 21.0, 60.0)), true);
        assert!(
            jump.due(Some(start), at),
            "a jump over a third of the width is printed"
        );
        jump.checked();
        assert!(
            held.keeps_print(at, Some(0.21), Some("f3")),
            "the same id: kept (T3), a match renews it"
        );
        jump.looked(Some((Some("f3"), 121.0 + 19.0, 60.0)), true);
        assert!(!jump.due(Some(start), at), "under a third: steady");
        // At most every REFOUND_RETRY; and nothing asked with no name held.
        jump.looked(Some((Some("f5"), 140.0, 60.0)), true);
        assert!(!jump.due(Some(at), at + Duration::from_millis(400)));
        assert!(jump.due(Some(at), at + REFOUND_RETRY));
        let mut free = NewFace::default();
        free.looked(Some((Some("f1"), 100.0, 60.0)), false);
        free.looked(Some((Some("f2"), 300.0, 60.0)), false);
        assert!(!free.due(None, at), "no name held: the 2 s cadence only");
    }

    /// The plan's T7 (restored by the owner's call on #7933, 20 Nov 01:55):
    /// 0.32 after a recent match counts; 0.32 with no recent match doesn't;
    /// 0.32 when B scores 0.33 doesn't; past ten minutes, nothing.
    #[test]
    fn someone_matched_recently_is_matched_again_at_the_lower_bar() {
        let start = Instant::now();
        let mut recent = Recent::default();
        assert_eq!(
            recent.rematch(start, |_| Some(0.32), Some(0.32)),
            None,
            "no recent match"
        );
        recent.matched("Ann", start);
        let soon = start + Duration::from_secs(60);
        assert_eq!(
            recent.rematch(soon, |_| Some(0.32), Some(0.32)),
            Some(("Ann".to_owned(), 0.32))
        );
        assert_eq!(
            recent.rematch(soon, |_| Some(0.32), Some(0.33)),
            None,
            "B scores 0.33"
        );
        assert_eq!(
            recent.rematch(soon, |_| Some(0.29), Some(0.29)),
            None,
            "under the bar"
        );
        assert_eq!(
            recent.rematch(soon, |_| None, Some(0.35)),
            None,
            "no longer kept"
        );
        assert_eq!(
            recent.rematch(
                start + REMATCH_WITHIN + Duration::from_secs(1),
                |_| Some(0.32),
                Some(0.32)
            ),
            None
        );
        recent.clear();
        assert_eq!(recent.rematch(soon, |_| Some(0.32), Some(0.32)), None);
        const { assert!(REMATCH_LIKENESS <= 0.32 && REMATCH_LIKENESS < SAME_PERSON) };
    }

    /// T0: the recognition line has its measures and never a name.
    #[test]
    fn the_recognition_line_has_numbers_only() {
        let line = recognition_told(&RecognitionMeasures {
            best: Some(0.341),
            second: Some(0.12),
            tallest: 0.2,
            eyes_px: Some(14.25),
            turned_deg: Some(-12.4),
            score: Some(0.91),
            print_ms: Some(152),
            path: Some("held"),
        });
        assert_eq!(
            line,
            "lamp-eyes: recognition best 0.341 height 0.200 (near at 0.1, same at 0.363) second 0.120 eyes 14.2 px turned -12 deg score 0.91 print 152 ms path held"
        );
        let none = recognition_told(&RecognitionMeasures::default());
        assert!(
            none.contains("best none") && none.contains("print none ms path none"),
            "{none}"
        );
        // Nothing in it but words of its own and numbers.
        for word in line.split_whitespace() {
            assert!(
                word.parse::<f32>().is_ok()
                    || [
                        "lamp-eyes:",
                        "recognition",
                        "best",
                        "height",
                        "(near",
                        "at",
                        "0.1,",
                        "same",
                        "0.363)",
                        "second",
                        "eyes",
                        "px",
                        "turned",
                        "deg",
                        "score",
                        "print",
                        "ms",
                        "path",
                        "held"
                    ]
                    .contains(&word),
                "{word}"
            );
        }
    }

    /// The second person's likeness, for T0's line; none with one person.
    #[test]
    fn the_second_likeness_is_the_second_person_s_best() {
        let path = file("second-likeness");
        let mut people = People::open(path.clone()).unwrap();
        people
            .remember("Ann", vec![print_alike(0, 1.0)], 1)
            .unwrap();
        assert_eq!(people.second_likeness(&print_alike(0, 1.0)), None);
        people
            .remember("Bea", vec![print_alike(2, 1.0)], 1)
            .unwrap();
        let second = people.second_likeness(&print_alike(0, 1.0)).unwrap();
        assert!(second.abs() < 1e-6, "{second}");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// The held mark: written before a held write, kept by it, and removed
    /// by a match's write or a let-go.
    #[test]
    fn the_held_mark_goes_with_a_held_write_and_only_a_match_or_let_go_clears_it() {
        let known = file("known-held").with_file_name("known");
        keep_known(&known, Some("Ann"), None, Some("f3"));
        assert!(!known_held_of(&known).exists());
        keep_known_held(&known, "Ann", None, Some("f4"));
        assert!(known_held_of(&known).exists());
        assert_eq!(std::fs::read_to_string(&known).unwrap(), "Ann\n");
        assert_eq!(
            std::fs::read_to_string(known_face_of(&known))
                .unwrap()
                .trim(),
            "f4"
        );
        mark_held(&known);
        assert!(known_held_of(&known).exists());
        keep_known(&known, Some("Ann"), None, Some("f4"));
        assert!(!known_held_of(&known).exists(), "a match clears it");
        mark_held(&known);
        keep_known(&known, None, None, None);
        assert!(!known_held_of(&known).exists(), "a let-go clears it");
        std::fs::remove_dir_all(known.parent().unwrap()).unwrap();
    }

    /// Friday's P1 on #7933 (20 Nov 03:16): a T7 rematch (0.31 within ten
    /// minutes of a match) writes the held mark, as a held check does, so the
    /// voice gives it no forget and no private read-back; a real match at
    /// `SAME_PERSON` clears the mark.
    #[test]
    fn a_rematch_is_written_held_and_only_a_real_match_clears_the_mark() {
        let known = file("rematch-held").with_file_name("known");
        let start = Instant::now();
        let mut recent = Recent::default();
        recent.matched("Ann", start);
        let (name, likeness) = recent
            .rematch(start + Duration::from_secs(60), |_| Some(0.31), Some(0.31))
            .expect("rematched at 0.31");
        assert!(likeness < SAME_PERSON);
        keep_found(&known, Some(&name), None, Some("f3"), true);
        assert!(known_held_of(&known).exists(), "a rematch is held");
        assert_eq!(std::fs::read_to_string(&known).unwrap(), "Ann\n");
        keep_found(&known, Some("Ann"), None, Some("f3"), false);
        assert!(!known_held_of(&known).exists(), "a real match clears it");
        keep_found(&known, None, None, None, true);
        assert!(!known.exists(), "nobody: let go");
        std::fs::remove_dir_all(known.parent().unwrap()).unwrap();
    }

    /// One check with a print, as lamp-eyes' loop runs it while `held_name`
    /// is held under `LAMP_FACE_STICKY`: the near face (passing id, box
    /// centre, width) and its detector `score`, the match `found`, the held
    /// person's likeness, whether it was a T7 rematch, `score_on`
    /// (`LAMP_FACE_TAKEOVER_SCORE`) and the sitter check. The name it names
    /// ("" for nobody).
    #[allow(clippy::too_many_arguments)]
    fn row5_check(
        held: &mut Held,
        takeover: &mut Takeover,
        now: Instant,
        held_name: &str,
        near: (&str, f32, f32),
        score: f32,
        found: Option<(&str, f32)>,
        held_likeness: f32,
        rematched: bool,
        score_on: bool,
    ) -> String {
        held.follow_near(now, Some(near), 1, true);
        let look = sticky_look(
            held,
            takeover,
            now,
            Some(held_name),
            found,
            Some(held_likeness),
            Some(near.0),
            takeover_uncounted(rematched, Some(score), score_on),
        );
        let waits = matches!(look, StickyLook::KeepsHeld | StickyLook::NotALook(_));
        let found = if waits { None } else { found };
        let kept =
            waits || (found.is_none() && held.keeps_print(now, Some(held_likeness), Some(near.0)));
        if kept {
            held.carry(Some(near.0));
            if look != StickyLook::KeepsHeld {
                held.seen_theirs(now);
            }
            held.saw_near(Some(near.0), near.1, near.2);
            return held_name.to_owned();
        }
        takeover.reset();
        match found {
            Some((name, _)) => {
                held.matched(now, Some(near.0.to_owned()));
                held.saw_near(Some(near.0), near.1, near.2);
                name.to_owned()
            }
            None => {
                held.let_go();
                String::new()
            }
        }
    }

    /// Row 5's leg E on lamp-06c1 (20 Nov), as the journal had it: Ann held
    /// on f42, her lower face covered, the detector losing it and finding it
    /// again in the same place as f43, f44, f46, each print matching Bea at
    /// 0.36 to 0.50 with a detector score of 0.60 to 0.72. With
    /// LAMP_FACE_FOLLOW_NEAR_NEW_ID and LAMP_FACE_TAKEOVER_SCORE on, Ann
    /// stays named throughout, past 30 s; with both off (the product today), Bea is
    /// named on the first print, on its new id; with only the follow on, Bea
    /// takes the name on two looks within 4 s.
    #[test]
    fn a_covered_face_on_new_ids_in_its_place_keeps_the_name_with_the_follow_and_score_on() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        // Passing id, box centre, time after the match, detector score, the
        // match, and whether it was a T7 rematch.
        type Check<'a> = (&'a str, f32, Duration, f32, (&'a str, f32), bool);
        let checks: [Check; 6] = [
            ("f43", 305.0, ms(3_100), 0.66, ("Bea", 0.364), false),
            ("f44", 302.0, ms(6_200), 0.60, ("Bea", 0.348), true),
            ("f45", 298.0, ms(9_100), 0.69, ("Bea", 0.499), false),
            ("f46", 301.0, ms(12_700), 0.72, ("Bea", 0.391), false),
            ("f46", 301.0, ms(13_600), 0.60, ("Bea", 0.393), false),
            // Past 30 s from the match: a look that does not count is her
            // face on its id, so it renewed the sticky hold.
            ("f50", 299.0, ms(34_000), 0.81, ("Bea", 0.408), false),
        ];
        let run = |follow: bool, score_on: bool| -> Vec<String> {
            let mut held = Held::new(true).sticky(true).follows_near(follow);
            held.matched(start, Some("f42".to_owned()));
            held.saw_near(Some("f42"), 300.0, 90.0);
            let mut takeover = Takeover::default();
            checks
                .iter()
                .map(|(id, x, after, score, found, rematched)| {
                    row5_check(
                        &mut held,
                        &mut takeover,
                        start + *after,
                        "Ann",
                        (id, *x, 90.0),
                        *score,
                        Some(*found),
                        0.12,
                        *rematched,
                        score_on,
                    )
                })
                .collect()
        };
        assert!(
            run(true, true).iter().all(|name| name == "Ann"),
            "both on: Ann held"
        );
        assert_eq!(
            run(false, false)[0],
            "Bea",
            "both off: Bea on one print, on its new id"
        );
        let follow_only = run(true, false);
        assert_eq!(
            &follow_only[..2],
            ["Ann", "Ann"],
            "the follow alone keeps the first look"
        );
        assert_eq!(
            follow_only[3], "Bea",
            "and Bea takes it on two looks within 4 s"
        );
    }

    /// Row 5's leg F-enrolled: Ann held on f22, Bea in her place on the same
    /// id, scored 0.87, matching 0.6 twice within 4 s: Bea takes the name on
    /// the second look whatever the two switches.
    #[test]
    fn a_real_swap_on_the_same_id_switches_on_two_looks_whatever_the_switches() {
        let start = Instant::now();
        for (follow, score_on) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut held = Held::new(true).sticky(true).follows_near(follow);
            held.matched(start, Some("f22".to_owned()));
            held.saw_near(Some("f22"), 300.0, 50.0);
            let mut takeover = Takeover::default();
            let mut look = |after| {
                row5_check(
                    &mut held,
                    &mut takeover,
                    start + after,
                    "Ann",
                    ("f22", 302.0, 50.0),
                    0.87,
                    Some(("Bea", 0.6)),
                    0.2,
                    false,
                    score_on,
                )
            };
            assert_eq!(
                look(RECOGNISE_EVERY),
                "Ann",
                "{follow} {score_on}: one look"
            );
            assert_eq!(
                look(RECOGNISE_EVERY * 2),
                "Bea",
                "{follow} {score_on}: two looks"
            );
        }
    }

    /// A T7 rematch of another enrolled person on the held face never counts
    /// toward T4's two looks, whatever LAMP_FACE_TAKEOVER_SCORE; with it on,
    /// a look under `TAKEOVER_SCORE` or with no score doesn't either.
    #[test]
    fn a_rematch_never_counts_as_a_takeover_look() {
        assert_eq!(
            takeover_uncounted(true, Some(0.95), false),
            Some(Uncounted::Rematch)
        );
        assert_eq!(
            takeover_uncounted(true, Some(0.95), true),
            Some(Uncounted::Rematch)
        );
        assert_eq!(takeover_uncounted(false, Some(0.66), false), None);
        assert_eq!(
            takeover_uncounted(false, Some(0.66), true),
            Some(Uncounted::Score)
        );
        assert_eq!(
            takeover_uncounted(false, None, true),
            Some(Uncounted::Score)
        );
        assert_eq!(takeover_uncounted(false, Some(TAKEOVER_SCORE), true), None);
        let start = Instant::now();
        let mut held = Held::new(true).sticky(true);
        held.matched(start, Some("f3".to_owned()));
        let mut takeover = Takeover::default();
        for k in 1..=3 {
            assert_eq!(
                sticky_look(
                    &held,
                    &mut takeover,
                    start + RECOGNISE_EVERY * k,
                    Some("Ann"),
                    Some(("Bea", 0.34)),
                    Some(0.1),
                    Some("f3"),
                    Some(Uncounted::Rematch),
                ),
                StickyLook::NotALook(Uncounted::Rematch)
            );
        }
        assert!(!takeover.pending(), "no first look started");
    }

    /// Leg 1b on lamp-06c1 (20 Nov): Ann held on f7, a partial cover, Bea
    /// matched at 0.452 (a look blocked by the score bar) and so recent,
    /// then a print at 0.356 to Bea: T7's lower bar does not take Bea while
    /// Ann is held. Ann stays, on her id, and no first look is started.
    #[test]
    fn a_rematch_of_another_than_the_one_held_is_not_taken() {
        let start = Instant::now();
        let mut held = Held::new(true).sticky(true);
        held.matched(start, Some("f7".to_owned()));
        held.seen_theirs(start);
        let mut recent = Recent::default();
        recent.matched("Bea", start);
        let now = start + Duration::from_secs(4);
        let rematch = recent.rematch(now, |_| Some(0.356), Some(0.356));
        assert_eq!(
            held_rematch(rematch, Some("Ann")),
            Some(Rematch::Refused(0.356))
        );
        // Not a match: nothing found, so no takeover look.
        let mut takeover = Takeover::default();
        assert_eq!(
            sticky_look(
                &held,
                &mut takeover,
                now,
                Some("Ann"),
                None,
                Some(-0.019),
                Some("f7"),
                None,
            ),
            StickyLook::AsFound
        );
        assert!(!takeover.pending());
        assert!(
            held.keeps_print(now, Some(-0.019), Some("f7")),
            "Ann stays on her id"
        );
        assert_eq!(
            rematch_refused_told(0.356, true),
            "lamp-eyes: matched again at 0.356 to another than the one held: not taken (sticky T7), the one held stays"
        );
        assert!(rematch_refused_told(0.356, false).ends_with("the hold lets go"));
        assert!(!rematch_refused_told(0.356, true).contains("Bea"));
    }

    /// While Ann is held, a rematch at the lower bar of Ann herself is taken
    /// as T7 does (any case of her name).
    #[test]
    fn a_rematch_of_the_one_held_is_taken() {
        let start = Instant::now();
        let mut recent = Recent::default();
        recent.matched("Ann", start);
        let soon = start + Duration::from_secs(60);
        assert_eq!(
            held_rematch(
                recent.rematch(soon, |_| Some(0.32), Some(0.32)),
                Some("Ann")
            ),
            Some(Rematch::Taken("Ann".to_owned(), 0.32))
        );
        assert_eq!(
            held_rematch(
                recent.rematch(soon, |_| Some(0.32), Some(0.32)),
                Some("ann")
            ),
            Some(Rematch::Taken("Ann".to_owned(), 0.32))
        );
        assert_eq!(held_rematch(None, Some("Ann")), None);
    }

    /// With nobody held, T7 as before: 0.32 after a recent match of Bea
    /// counts.
    #[test]
    fn with_nobody_held_a_rematch_is_taken_as_before() {
        let start = Instant::now();
        let mut recent = Recent::default();
        recent.matched("Bea", start);
        let soon = start + Duration::from_secs(60);
        assert_eq!(
            held_rematch(recent.rematch(soon, |_| Some(0.32), Some(0.32)), None),
            Some(Rematch::Taken("Bea".to_owned(), 0.32))
        );
        assert_eq!(held_rematch(None, None), None);
    }

    /// While Ann is held, Bea on two clear looks at the real bar within 4 s
    /// still takes the name (T4), with the score bar on: the held rule only
    /// stops the lower bar.
    #[test]
    fn two_clear_looks_of_another_still_take_the_name_while_one_is_held() {
        let start = Instant::now();
        let mut held = Held::new(true).sticky(true);
        held.matched(start, Some("f7".to_owned()));
        held.seen_theirs(start);
        let mut takeover = Takeover::default();
        let mut look = |after| {
            sticky_look(
                &held,
                &mut takeover,
                start + after,
                Some("Ann"),
                Some(("Bea", SAME_PERSON)),
                Some(0.1),
                Some("f7"),
                takeover_uncounted(false, Some(0.9), true),
            )
        };
        assert_eq!(look(RECOGNISE_EVERY), StickyLook::KeepsHeld);
        assert_eq!(
            look(RECOGNISE_EVERY + Duration::from_secs(3)),
            StickyLook::SecondLook
        );
    }

    /// LAMP_FACE_FOLLOW_NEAR_NEW_ID follows a new id only near the held
    /// face's last box, as the only near face, with the sitter not standing
    /// up, within the sticky hold; off, never.
    #[test]
    fn a_new_id_follows_only_near_the_held_box_one_face_and_no_standing_up() {
        let start = Instant::now();
        let fresh = || {
            let mut held = Held::new(true).sticky(true).follows_near(true);
            held.matched(start, Some("f42".to_owned()));
            held.saw_near(Some("f42"), 300.0, 90.0);
            held
        };
        let at = start + Duration::from_secs(3);
        assert!(fresh().follow_near(at, Some(("f43", 329.0, 90.0)), 1, true));
        assert!(
            !fresh().follow_near(at, Some(("f43", 331.0, 90.0)), 1, true),
            "past a third of its width"
        );
        assert!(
            !fresh().follow_near(at, Some(("f43", 305.0, 90.0)), 2, true),
            "two near faces"
        );
        assert!(
            !fresh().follow_near(at, Some(("f43", 305.0, 90.0)), 1, false),
            "standing up"
        );
        assert!(
            !fresh().follow_near(start + STICKY_HOLD, Some(("f43", 305.0, 90.0)), 1, true),
            "past the sticky hold"
        );
        let mut off = Held::new(true).sticky(true);
        off.matched(start, Some("f42".to_owned()));
        off.saw_near(Some("f42"), 300.0, 90.0);
        assert!(
            !off.follow_near(at, Some(("f43", 305.0, 90.0)), 1, true),
            "off"
        );
        let mut followed = fresh();
        assert!(followed.follow_near(at, Some(("f43", 305.0, 90.0)), 1, true));
        assert!(followed.on_held_face(Some("f43")));
        followed.let_go();
        assert!(
            !followed.follow_near(at, Some(("f44", 305.0, 90.0)), 1, true),
            "let go: no box"
        );
    }

    /// `LAMP_SESSION_PERSON` (the memory owner's choice "B with 5s", 23 Nov):
    /// a new near id follows only within [`FOLLOW_GAP`] of the held face's
    /// last sighting: 0.2, 1, 3 and 5 s follow; 5.1 and 10 s don't. Off, any
    /// gap within the sticky hold follows, as before.
    #[test]
    fn with_the_session_person_a_new_id_follows_only_within_the_follow_gap() {
        let start = Instant::now();
        let held = |gap: bool| {
            let mut held = Held::new(true)
                .sticky(true)
                .follows_near(true)
                .follows_within_gap(gap);
            held.matched(start, Some("f42".to_owned()));
            held.saw_near(Some("f42"), 300.0, 90.0);
            held
        };
        let ms = Duration::from_millis;
        for (after, follows) in [
            (ms(200), true),
            (ms(1_000), true),
            (ms(3_000), true),
            (ms(5_000), true),
            (ms(5_100), false),
            (ms(10_000), false),
        ] {
            assert_eq!(
                held(true).follow_near(start + after, Some(("f43", 305.0, 90.0)), 1, true),
                follows,
                "on, {after:?}"
            );
            assert!(
                held(false).follow_near(start + after, Some(("f43", 305.0, 90.0)), 1, true),
                "off, {after:?}"
            );
        }
        // Counted from the last sighting, not the match.
        let mut seen = held(true);
        seen.seen_theirs(start + ms(20_000));
        assert!(seen.follow_near(start + ms(24_000), Some(("f43", 305.0, 90.0)), 1, true));
    }

    /// El's P2 on #8401: the gap counts from the last look that saw the held
    /// face (every 250 ms), not the last recognition check (every 2 s).
    /// Recognised at t0, seen by looks to t0+1.9 s, nothing until t0+6.5 s:
    /// a 4.6 s gap follows. 5.1 s after the last look doesn't.
    #[test]
    fn the_follow_gap_counts_from_the_last_look_that_saw_the_face() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        let looked = || {
            let mut held = Held::new(true)
                .sticky(true)
                .follows_near(true)
                .follows_within_gap(true);
            held.matched(start, Some("f42".to_owned()));
            held.seen_theirs(start);
            let mut at = ms(0);
            while at <= ms(1_900) {
                held.saw_near_at(start + at, Some("f42"), 300.0, 90.0);
                at += ms(250);
            }
            // The last look at 1.75 s; one more at 1.9 s.
            held.saw_near_at(start + ms(1_900), Some("f42"), 300.0, 90.0);
            held
        };
        assert!(
            looked().follow_near(start + ms(6_500), Some(("f43", 305.0, 90.0)), 1, true),
            "a 4.6 s gap from the last look follows"
        );
        assert!(
            !looked().follow_near(start + ms(7_000), Some(("f43", 305.0, 90.0)), 1, true),
            "5.1 s after the last look doesn't"
        );
        // A look of another id is not a look of the held face.
        let mut other = looked();
        other.saw_near_at(start + ms(4_000), Some("f77"), 300.0, 90.0);
        assert!(!other.follow_near(start + ms(7_000), Some(("f43", 305.0, 90.0)), 1, true));
    }

    /// The gap line says what the check did: "let go" when it let go,
    /// "followed" on a new id that follows, "kept on its id" otherwise.
    #[test]
    fn the_gap_line_says_let_go_or_followed_truthfully() {
        assert_eq!(gap_told(true, true, false, false, false), "same face");
        assert_eq!(gap_told(false, false, false, false, false), "let go");
        assert_eq!(gap_told(false, false, true, false, false), "let go");
        assert_eq!(
            gap_told(false, true, false, false, false),
            "not read as theirs, kept on its id (sticky)"
        );
        assert!(gap_told(false, true, true, false, false).contains("followed"));
        assert!(gap_told(false, true, false, false, true).contains("away from the one held"));
    }

    /// A check whose print matched someone says "matched", never "let go"
    /// (1795163856.5 on lamp-06c1: a 0.726 match printed "let go").
    #[test]
    fn the_gap_line_says_matched_on_a_match() {
        assert_eq!(gap_told(false, false, false, true, false), "matched");
        assert_eq!(gap_told(false, false, true, true, false), "matched");
        assert_eq!(gap_told(true, false, false, true, false), "same face");
    }

    fn held_on_f42_at(start: Instant) -> Held {
        let mut held = Held::new(true).sticky(true).follows_near(true);
        held.matched(start, Some("f42".to_owned()));
        held.saw_near(Some("f42"), 300.0, 90.0);
        held
    }

    /// Sticky T3: a new unknown id far from the held box keeps the name
    /// without renewing the 30 s from the last sighting (`kept_at`).
    #[test]
    fn a_new_unknown_face_far_from_the_held_box_keeps_the_name_unrenewed() {
        let start = Instant::now();
        let mut held = held_on_f42_at(start);
        let at = start + Duration::from_secs(10);
        // Far across (x 80 px against the held 300 px, width 90).
        assert!(held.keeps_away(at, false, Some(("f50", 80.0))));
        assert!(
            !held.keeps_print(at, None, Some("f50")),
            "today's rule lets go"
        );
        // The caller renews nothing on it: the hold still ends 30 s from
        // the match, not from this check.
        assert_eq!(held.kept_at, Some(start));
        assert!(!held.keeps_away(start + STICKY_HOLD, false, Some(("f50", 80.0))));
        assert!(
            held.away_told(80.0)
                .contains("until 30 s from their last sighting")
        );
        held.let_go();
        assert!(
            !held.keeps_away(at, false, Some(("f50", 80.0))),
            "let go: no box"
        );
    }

    /// 30 s after the last sighting of the held face, a far unknown face
    /// lets go, however often it was seen in between.
    #[test]
    fn a_far_unknown_face_lets_go_30_s_after_the_last_sighting() {
        let start = Instant::now();
        let held = held_on_f42_at(start);
        for s in [5, 15, 25, 29] {
            assert!(held.keeps_away(start + Duration::from_secs(s), false, Some(("f50", 80.0))));
        }
        assert!(!held.keeps_away(start + STICKY_HOLD, false, Some(("f50", 80.0))));
        assert!(!held.keeps_face(start + STICKY_HOLD));
    }

    /// A new id within a third of the held box's width is not "away": it
    /// follows (`follow_near`) or lets go, as before.
    #[test]
    fn a_new_unknown_face_near_the_held_box_follows_or_lets_go_as_before() {
        let start = Instant::now();
        let at = start + Duration::from_secs(3);
        let held = held_on_f42_at(start);
        assert!(!held.keeps_away(at, false, Some(("f43", 329.0))));
        assert!(
            !held.keeps_print(at, None, Some("f43")),
            "unfollowed: lets go"
        );
        let mut followed = held_on_f42_at(start);
        assert!(followed.follow_near(at, Some(("f43", 329.0, 90.0)), 1, true));
        assert!(
            followed.keeps_print(at, None, Some("f43")),
            "followed: held"
        );
        assert!(
            !followed.keeps_away(at, false, Some(("f43", 329.0))),
            "on the held face"
        );
        // Their own id far across is theirs, not someone else's.
        assert!(!held.keeps_away(at, false, Some(("f42", 80.0))));
    }

    /// A far new face whose print matches someone else is no "nobody":
    /// `keeps_away` never holds on a match, and the look goes as today
    /// (T4's `sticky_look`: on a new id, as found).
    #[test]
    fn a_far_new_face_matching_someone_goes_through_t4() {
        let start = Instant::now();
        let held = held_on_f42_at(start);
        let at = start + Duration::from_secs(3);
        assert!(!held.keeps_away(at, true, Some(("f50", 80.0))));
        let mut takeover = Takeover::default();
        assert_eq!(
            sticky_look(
                &held,
                &mut takeover,
                at,
                Some("X"),
                Some(("Y", 0.6)),
                Some(0.2),
                Some("f50"),
                None
            ),
            StickyLook::AsFound
        );
    }

    /// Sticky off: no new rule, a far new id lets go as before.
    #[test]
    fn sticky_off_a_far_new_face_is_unchanged() {
        let start = Instant::now();
        let mut held = Held::new(true).follows_near(true);
        held.matched(start, Some("f42".to_owned()));
        held.saw_near(Some("f42"), 300.0, 90.0);
        let at = start + Duration::from_secs(1);
        assert!(!held.keeps_away(at, false, Some(("f50", 80.0))));
        assert!(!held.keeps_print(at, Some(0.9), Some("f50")));
    }
}
