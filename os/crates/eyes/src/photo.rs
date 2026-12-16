//! A face remembered from a photo (`pai-eyes --photo-dir`, the first builder
//! on #1722, 19 Oct 21:51): the app sends a picture of the person, something
//! on the lamp puts it in the eyes' photo folder, and the eyes are asked
//! `{"remember":"NAME","photo":"FILE"}` on their `who` socket.
//!
//! The file is read once and removed whatever follows ([`take`]): no
//! picture is kept. Its one face ([`one_face`]) is cut out upright and
//! printed as recognition does (`who::align`, `Recogniser::print`), and only
//! the print is kept, with the name, as a face remembered at the lamp is.
use crate::faces::Face;
use std::{
    fs::File,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::Path,
};

/// The photo folder, made (0700) if it isn't there; a
/// folder already there is refused unless it is a folder, not a link, and
/// no one else's to read (#1968: pai-cloud, the same user, writes into
/// it).
pub fn ready(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    match std::fs::symlink_metadata(dir) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            std::fs::DirBuilder::new().mode(0o700).create(dir)
        }
        Err(error) => Err(error),
        Ok(meta) if !meta.file_type().is_dir() => {
            Err(io::Error::other("the photo folder is not a folder"))
        }
        Ok(meta) if meta.permissions().mode() & 0o077 != 0 => Err(io::Error::other(
            "the photo folder is open to others; it must be 0700",
        )),
        Ok(_) => Ok(()),
    }
}

/// The largest photo read.
pub const MOST_BYTES: u64 = 8 << 20;
/// A second face this share of the first's height or more makes the photo
/// two people's.
pub const SECOND_FACE: f32 = 0.5;

/// Why a photo gave no face to remember, in the eyes' own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotTaken {
    /// No file, a link, not a plain file, too large or not a picture.
    Unreadable,
    NoFace,
    /// The one face is under `who::NEAR_ENOUGH` of the picture's height.
    TooFar,
    TwoFaces,
}

impl NotTaken {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unreadable => "unreadable",
            Self::NoFace => "no_face",
            Self::TooFar => "too_far",
            Self::TwoFaces => "two_faces",
        }
    }
}

/// Whether `name` is a plain file name in the photo folder: no folder of
/// its own, not hidden, at most 128 bytes.
pub fn plain_file(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// The photo's bytes, read once from `dir`, and the file removed whatever
/// they are: no picture is kept. A link, anything but a plain file and a
/// file over [`MOST_BYTES`] are refused, and removed too.
pub fn take(dir: &Path, name: &str) -> Result<Vec<u8>, NotTaken> {
    if !plain_file(name) {
        return Err(NotTaken::Unreadable);
    }
    let path = dir.join(name);
    let read = (|| -> io::Result<Vec<u8>> {
        // The entry itself, not what a link names; then the file opened is
        // checked to be that same entry. The folder is the eyes' own (0700).
        let entry = std::fs::symlink_metadata(&path)?;
        if !entry.file_type().is_file() || entry.len() > MOST_BYTES {
            return Err(io::Error::other("not a photo"));
        }
        let file = File::open(&path)?;
        let meta = file.metadata()?;
        if meta.dev() != entry.dev() || meta.ino() != entry.ino() || meta.len() > MOST_BYTES {
            return Err(io::Error::other("not a photo"));
        }
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        File::take(file, MOST_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MOST_BYTES {
            return Err(io::Error::other("not a photo"));
        }
        Ok(bytes)
    })();
    // Gone whatever it was, a link included (the link, not what it names);
    // a folder is left.
    let _ = std::fs::remove_file(&path);
    read.map_err(|_| NotTaken::Unreadable)
}

/// The photo's one face: the largest, if it is at least `near` of the
/// picture's height (`tall` pixels) and no other face is [`SECOND_FACE`] of
/// its height or more.
pub fn one_face(faces: &[Face], tall: f32, near: f32) -> Result<&Face, NotTaken> {
    let largest = faces
        .iter()
        .max_by(|a, b| a.height.total_cmp(&b.height))
        .ok_or(NotTaken::NoFace)?;
    let others = faces
        .iter()
        .filter(|face| !std::ptr::eq(*face, largest))
        .any(|face| face.height >= largest.height * SECOND_FACE);
    if others {
        return Err(NotTaken::TwoFaces);
    }
    if largest.height / tall.max(1.0) < near {
        return Err(NotTaken::TooFar);
    }
    Ok(largest)
}

/// The print of the photo's one face, from its JPEG bytes: decoded at the
/// detector's size as a camera frame is, its faces found, the one face cut
/// out upright and printed as recognition does.
pub fn print_of(
    bytes: &[u8],
    detector: &crate::faces::Detector,
    recogniser: &crate::who::Recogniser,
) -> Result<Vec<f32>, NotTaken> {
    let picture = crate::picture::Picture::from_jpeg(bytes).map_err(|_| NotTaken::Unreadable)?;
    let faces = detector.find(&picture).map_err(|_| NotTaken::Unreadable)?;
    let face = one_face(&faces, picture.filled.1 as f32, crate::who::NEAR_ENOUGH)?;
    let aligned = crate::who::align(&picture, &face.marks).ok_or(NotTaken::NoFace)?;
    recogniser.print(&aligned).map_err(|_| NotTaken::NoFace)
}

/// An unconfirmed face is deleted this long after it was added from a
/// photo, if its person never said yes at the lamp (the first builder on
/// #1968, 22:12).
pub const UNCONFIRMED_FOR_S: u64 = 30 * 86_400;
/// The most unconfirmed faces kept at once.
pub const MOST_UNCONFIRMED: usize = 20;
/// A meeting is over once an asked face hasn't been seen this long: its
/// person gave no answer, and the face is let go.
pub const MEETING_GAP_US: u64 = 20_000_000;
/// The prints of an unconfirmed face seen at the lamp kept beside its photo's,
/// the newest: with the photo's, the most a person keeps (#2854). A selfie is
/// one view, the phone's; seen only by it, the face was named only where it
/// looked most like the selfie, near the middle (lamp-0c89, 21 Oct, #1968).
pub const SEEN_PRINTS: usize = crate::who::MOST_PRINTS - 1;

/// One face added from a photo, not yet agreed to by its person.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Unconfirmed {
    name: String,
    print: Vec<f32>,
    added_unix_s: u64,
    /// The voice has asked them, in this meeting.
    #[serde(default)]
    asked: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct UnconfirmedFile {
    version: u32,
    unconfirmed: Vec<Unconfirmed>,
}

/// The faces added from photos and not yet agreed to, in their own private
/// file beside the people's (mode 0600), never in it: an older build reads
/// the people's file only, so it never takes one of these as someone who
/// asked. None is ever named, counted, greeted or used for "who is this?";
/// the eyes say only that one is at the lamp, so the voice can ask.
pub struct Unconfirmeds {
    path: std::path::PathBuf,
    kept: Vec<Unconfirmed>,
    /// Each face's prints as the lamp saw it, the newest [`SEEN_PRINTS`]: in
    /// memory only, never in the file, kept with its photo's on a yes and
    /// gone with it otherwise.
    seen: Vec<(String, Vec<Vec<f32>>)>,
    /// A staging copy is still there that could not be removed: every look
    /// ([`Self::expire`]) tries again, whether or not a face is kept.
    staging_left: std::cell::Cell<bool>,
}

impl Unconfirmeds {
    /// Beside the people's file `people`: `<people>.from-photos`.
    pub fn beside(people: &Path) -> std::path::PathBuf {
        let mut path = people.as_os_str().to_owned();
        path.push(".from-photos");
        path.into()
    }

    /// Offline rename backup. Unlike startup, never treat a damaged file
    /// as an empty gallery or discard other people's pending prints.
    pub(crate) fn forget_retained(
        people: &Path,
        belongs: impl Fn(&str, &[f32]) -> io::Result<bool>,
    ) -> io::Result<()> {
        use std::os::unix::fs::MetadataExt;
        let path = Self::beside(people);
        if !Self::drop_staging(&path) {
            return Err(io::Error::other("pending photo staging blocked"));
        }
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Ok(m) if m.is_file() && m.nlink() == 1 && m.len() <= 1024 * 1024 => (),
            _ => return Err(io::Error::other("unsafe pending photos")),
        }
        let file: UnconfirmedFile = serde_json::from_slice(&std::fs::read(&path)?)?;
        if file.version != 1 || file.unconfirmed.len() > MOST_UNCONFIRMED {
            return Err(io::Error::other("invalid pending photos"));
        }
        let mut photos = Self {
            path,
            kept: file.unconfirmed,
            seen: Vec::new(),
            staging_left: std::cell::Cell::new(false),
        };
        let before = photos.kept.len();
        for i in (0..before).rev() {
            let entry = &photos.kept[i];
            if belongs(&entry.name, &entry.print)? {
                photos.kept.remove(i);
            }
        }
        if photos.kept.len() != before {
            photos.save()?;
        }
        Ok(())
    }

    /// The kept file, or none; a file that can't be read is said and left
    /// as it is, and nothing is unconfirmed until the next one added
    /// replaces it.
    pub fn open(path: std::path::PathBuf) -> Self {
        let kept = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<UnconfirmedFile>(&bytes) {
                Ok(file) if file.version == 1 => file.unconfirmed,
                // Unconfirmed prints out of the 30 days' reach are no one's
                // to keep: the file goes (the reviewer on #1968, 22:28).
                _ => {
                    let _ = std::fs::remove_file(&path);
                    eprintln!(
                        "pai-eyes: the faces from photos could not be read; the file is removed and none is kept"
                    );
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };
        // A save cut between its write and its rename leaves its staging
        // copy, names and prints in it: never read, so removed.
        let staging_left = !Self::drop_staging(&path);
        if staging_left {
            eprintln!(
                "pai-eyes: the staging copy of the faces from photos could not be removed; each look tries again"
            );
        }
        Self {
            path,
            kept,
            seen: Vec::new(),
            staging_left: std::cell::Cell::new(staging_left),
        }
    }

    /// The staging copy a save writes before its rename:
    /// `<people>.from-photos.new`, which the product reset wipes too.
    fn staging(path: &Path) -> std::path::PathBuf {
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".new");
        temporary.into()
    }

    /// Removes the staging copy beside `path`; false when one is there and
    /// could not be removed.
    fn drop_staging(path: &Path) -> bool {
        match std::fs::remove_file(Self::staging(path)) {
            Ok(()) => true,
            Err(error) => error.kind() == io::ErrorKind::NotFound,
        }
    }

    /// Written whole or not at all: a write or rename that fails removes
    /// its staging copy, so no print is left beside the file.
    fn save(&self) -> io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let text = serde_json::to_vec(&UnconfirmedFile {
            version: 1,
            unconfirmed: self.kept.clone(),
        })?;
        let temporary = Self::staging(&self.path);
        let written = (|| {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&temporary)?;
            file.write_all(&text)?;
            file.sync_all()?;
            std::fs::rename(&temporary, &self.path)
        })();
        // A renamed copy is gone; a failed one is removed, or left to the
        // next look.
        self.staging_left
            .set(written.is_err() && !Self::drop_staging(&self.path));
        written
    }

    /// Keeps `print` for `name`, unconfirmed, in place of any for that name.
    pub fn add(&mut self, name: &str, print: Vec<f32>, now_unix_s: u64) -> io::Result<()> {
        let mut next = self.kept.clone();
        next.retain(|kept| !crate::who::same_name(&kept.name, name));
        if next.len() >= MOST_UNCONFIRMED {
            return Err(io::Error::other("too many faces from photos"));
        }
        next.push(Unconfirmed {
            name: name.to_owned(),
            print,
            added_unix_s: now_unix_s,
            asked: false,
        });
        let before = std::mem::replace(&mut self.kept, next);
        self.save().inspect_err(|_| self.kept = before)?;
        // A new face under the name: nothing the lamp saw of the last.
        self.take_seen(name);
        Ok(())
    }

    /// `print` of the unconfirmed face `name`, as the lamp saw it, kept in
    /// memory with the newest [`SEEN_PRINTS`] of it. Only for a face that is
    /// `name`'s by [`Self::here`] and nobody known's.
    pub fn saw(&mut self, name: &str, print: Vec<f32>) {
        if self.find(name).is_none() {
            return;
        }
        let at = match self
            .seen
            .iter()
            .position(|(seen, _)| crate::who::same_name(seen, name))
        {
            Some(at) => at,
            None => {
                self.seen.push((name.to_owned(), Vec::new()));
                self.seen.len() - 1
            }
        };
        let prints = &mut self.seen[at].1;
        prints.push(print);
        let over = prints.len().saturating_sub(SEEN_PRINTS);
        prints.drain(..over);
    }

    fn take_seen(&mut self, name: &str) -> Vec<Vec<f32>> {
        match self
            .seen
            .iter()
            .position(|(seen, _)| crate::who::same_name(seen, name))
        {
            Some(at) => self.seen.remove(at).1,
            None => Vec::new(),
        }
    }

    /// The unconfirmed face this print is, if any, by the likeness that
    /// recognises a face.
    pub fn here(&self, print: &[f32]) -> Option<String> {
        self.kept
            .iter()
            .map(|kept| (kept, crate::who::likeness(&kept.print, print)))
            .filter(|(_, likeness)| *likeness >= crate::who::SAME_PERSON)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(kept, _)| kept.name.clone())
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.kept
            .iter()
            .position(|kept| crate::who::same_name(&kept.name, name))
    }

    /// The voice has asked them; `false` if there is no such face.
    pub fn asked(&mut self, name: &str) -> io::Result<bool> {
        let Some(at) = self.find(name) else {
            return Ok(false);
        };
        self.kept[at].asked = true;
        self.save().map(|()| true)
    }

    /// Whether `name` was asked, in this meeting.
    pub fn was_asked(&self, name: &str) -> bool {
        self.find(name).is_some_and(|at| self.kept[at].asked)
    }

    /// The names asked, whose meeting may end with no answer.
    pub fn asked_names(&self) -> Vec<String> {
        self.kept
            .iter()
            .filter(|kept| kept.asked)
            .map(|kept| kept.name.clone())
            .collect()
    }

    /// Their yes: the print, taken out to be kept as an ordinary one. Put
    /// back with [`Self::put_back`] if the people's store refuses it.
    pub fn confirmed(&mut self, name: &str) -> io::Result<Option<Taken>> {
        let Some(at) = self.find(name) else {
            return Ok(None);
        };
        let kept = self.kept.remove(at);
        if let Err(error) = self.save() {
            self.kept.insert(at, kept);
            return Err(error);
        }
        let seen = self.take_seen(name);
        Ok(Some(Taken(kept, seen)))
    }

    /// A yes the people's store refused (full, or not written): the face is
    /// unconfirmed again as it was, its 30 days unchanged.
    pub fn put_back(&mut self, taken: Taken) -> io::Result<()> {
        self.kept
            .retain(|kept| !crate::who::same_name(&kept.name, &taken.0.name));
        if !taken.1.is_empty() {
            self.seen.push((taken.0.name.clone(), taken.1));
        }
        self.kept.push(taken.0);
        self.save()
    }

    /// Their no, no answer, or "forget my face": the print deleted. A save
    /// that fails keeps the face as it was, in memory as on disk, so the
    /// next let-go tries again.
    pub fn let_go(&mut self, name: &str) -> io::Result<bool> {
        let Some(at) = self.find(name) else {
            return Ok(false);
        };
        let kept = self.kept.remove(at);
        if let Err(error) = self.save() {
            self.kept.insert(at, kept);
            return Err(error);
        }
        self.take_seen(name);
        Ok(true)
    }

    /// Deletes those added [`UNCONFIRMED_FOR_S`] ago or more; how many. A
    /// save that fails deletes none, so the next look tries again. A staging
    /// copy left behind is removed first, kept faces or not.
    pub fn expire(&mut self, now_unix_s: u64) -> io::Result<usize> {
        if self.staging_left.get() {
            self.staging_left.set(!Self::drop_staging(&self.path));
        }
        let before = self.kept.clone();
        self.kept
            .retain(|kept| now_unix_s.saturating_sub(kept.added_unix_s) < UNCONFIRMED_FOR_S);
        let gone = before.len() - self.kept.len();
        if gone > 0
            && let Err(error) = self.save()
        {
            self.kept = before;
            return Err(error);
        }
        let kept = &self.kept;
        self.seen.retain(|(name, _)| {
            kept.iter()
                .any(|face| crate::who::same_name(&face.name, name))
        });
        Ok(gone)
    }

    /// The names that wait for their person's yes: only for the lamp's
    /// owner's own page (`face.list`, #2192), who sent them. Never said at
    /// the lamp, counted or greeted.
    pub fn names(&self) -> Vec<String> {
        self.kept.iter().map(|kept| kept.name.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.kept.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }
}

/// A face taken out on its person's yes: its name and prints, and what to put
/// back if the people's store refuses it.
pub struct Taken(Unconfirmed, Vec<Vec<f32>>);

impl Taken {
    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn print(&self) -> Vec<f32> {
        self.0.print.clone()
    }

    /// What is kept on the yes: the photo's print, then the newest prints
    /// the lamp took of the face (#2854).
    pub fn prints(&self) -> Vec<Vec<f32>> {
        std::iter::once(self.0.print.clone())
            .chain(self.1.iter().cloned())
            .collect()
    }
}

/// Whether the eyes take an answer for `name`: only while that face is the
/// one at the lamp, seen within `fresh` (the reviewer on #1968, 22:28). A
/// yes for a face elsewhere would remember someone who never agreed.
pub fn is_here(
    here: Option<(&str, std::time::Duration)>,
    name: &str,
    fresh: std::time::Duration,
) -> bool {
    here.is_some_and(|(here, ago)| ago < fresh && crate::who::same_name(here, name))
}

/// Frame capture time on the monotonic clock, or zero if unavailable.
pub fn frame_us(timestamp: Option<pai_camera::DriverTimestamp>) -> u64 {
    timestamp
        .filter(|at| at.domain == pai_camera::TimestampDomain::HostMonotonic)
        .map_or(0, |at| at.micros)
}

/// The eyes' answer to `{"photo_here":true}`: the face from a photo seen at
/// the lamp within `fresh` (`here`: its name and how long ago), and whether
/// that face was asked about, its own mark. A face let go and added again
/// under the same name is a new face, not asked yet (Mobile on #1968).
pub fn here_answer(
    unconfirmed: &Unconfirmeds,
    here: Option<(&str, std::time::Duration)>,
    fresh: std::time::Duration,
) -> serde_json::Value {
    let name = here.filter(|(_, ago)| *ago < fresh).map(|(name, _)| name);
    serde_json::json!({
        "photo_here": name,
        "asked": name.map(|name| unconfirmed.was_asked(name)),
    })
}

/// The asked names whose meeting is over: not seen for [`MEETING_GAP_US`]
/// (`seen` gives each asked name's last sighting), so their person gave no
/// answer and the face is let go.
pub fn unanswered(asked: &[String], seen: &[(String, u64)], now_us: u64) -> Vec<String> {
    asked
        .iter()
        .filter(|name| {
            seen.iter()
                .find(|(seen_name, _)| crate::who::same_name(seen_name, name))
                .is_none_or(|(_, at)| now_us.saturating_sub(*at) >= MEETING_GAP_US)
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(height: f32) -> Face {
        Face {
            score: 0.9,
            x: 10.0,
            y: 10.0,
            width: height * 0.8,
            height,
            marks: [(0.0, 0.0); 5],
        }
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eyes-photo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_photo_is_read_once_and_removed_whatever_it_is() {
        let dir = folder("take");
        std::fs::write(dir.join("one.jpg"), b"picture").unwrap();
        assert_eq!(take(&dir, "one.jpg").unwrap(), b"picture");
        assert!(!dir.join("one.jpg").exists());
        // Gone, so a second ask finds nothing.
        assert_eq!(take(&dir, "one.jpg"), Err(NotTaken::Unreadable));
        // Too large: refused, and removed.
        let big = std::fs::File::create(dir.join("big.jpg")).unwrap();
        big.set_len(MOST_BYTES + 1).unwrap();
        assert_eq!(take(&dir, "big.jpg"), Err(NotTaken::Unreadable));
        assert!(!dir.join("big.jpg").exists());
        // A link is not followed: refused, the link removed, what it names kept.
        let outside = folder("take-outside").join("kept.jpg");
        std::fs::write(&outside, b"not ours").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("link.jpg")).unwrap();
        assert_eq!(take(&dir, "link.jpg"), Err(NotTaken::Unreadable));
        assert!(std::fs::symlink_metadata(dir.join("link.jpg")).is_err());
        assert_eq!(std::fs::read(&outside).unwrap(), b"not ours");
        // A folder is not a photo, and is left.
        std::fs::create_dir(dir.join("sub")).unwrap();
        assert_eq!(take(&dir, "sub"), Err(NotTaken::Unreadable));
        std::fs::remove_dir_all(outside.parent().unwrap()).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_photo_folder_is_made_the_eyes_own_or_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder("ready");
        let photos = dir.join("photos");
        ready(&photos).unwrap();
        assert_eq!(
            std::fs::metadata(&photos).unwrap().permissions().mode() & 0o777,
            0o700
        );
        ready(&photos).unwrap();
        std::fs::set_permissions(&photos, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(ready(&photos).is_err());
        std::fs::write(dir.join("file"), b"").unwrap();
        assert!(ready(&dir.join("file")).is_err());
        std::os::unix::fs::symlink(&dir, dir.join("link")).unwrap();
        assert!(ready(&dir.join("link")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_a_plain_file_name_is_taken() {
        for good in ["photo.jpg", "a-b_c.1.jpeg"] {
            assert!(plain_file(good), "{good}");
        }
        for bad in [
            "",
            "../people.json",
            "a/b.jpg",
            ".hidden",
            "with space.jpg",
            &"x".repeat(129),
        ] {
            assert!(!plain_file(bad), "{bad}");
        }
        let dir = folder("names");
        assert_eq!(take(&dir, "../x.jpg"), Err(NotTaken::Unreadable));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// With the pinned detector and recogniser in `PAI_EYES_MODELS`: a
    /// picture of no face is `no_face`, bytes that are no JPEG `unreadable`,
    /// and with `PAI_FACE_PHOTO` (a JPEG of one face, never committed) a
    /// print of length one.
    #[test]
    fn a_photo_is_printed_with_the_pinned_models_when_present() {
        let Some(models) = pai_env::var_os("PAI_EYES_MODELS") else {
            return;
        };
        let models = std::path::PathBuf::from(models);
        let detector =
            crate::faces::Detector::load(&models.join(crate::faces::MODEL_FILE)).unwrap();
        let recogniser =
            crate::who::Recogniser::load(&models.join(crate::who::MODEL_FILE)).unwrap();
        let mut grey = Vec::new();
        jpeg_encoder::Encoder::new(&mut grey, 80)
            .encode(
                &[128u8; 320 * 240 * 3],
                320,
                240,
                jpeg_encoder::ColorType::Rgb,
            )
            .unwrap();
        assert_eq!(
            print_of(&grey, &detector, &recogniser),
            Err(NotTaken::NoFace)
        );
        assert_eq!(
            print_of(b"not a picture", &detector, &recogniser),
            Err(NotTaken::Unreadable)
        );
        if let Some(photo) = pai_env::var_os("PAI_FACE_PHOTO") {
            let print = print_of(&std::fs::read(photo).unwrap(), &detector, &recogniser).unwrap();
            let length: f32 = print.iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!((length - 1.0).abs() < 1e-3);
        }
    }

    fn unit(n: usize) -> Vec<f32> {
        let mut print = vec![0.0f32; crate::who::PRINT];
        print[n] = 1.0;
        print
    }

    /// The first builder on #1968, 22:12: a face from a photo is kept
    /// unconfirmed in its own file, found only as "one is here", taken out
    /// on a yes, deleted on a no, after a meeting with no answer, or after
    /// 30 days, and never written into the people's file.
    #[test]
    fn a_face_from_a_photo_is_unconfirmed_until_its_person_says_yes() {
        let dir = folder("unconfirmed");
        let people = dir.join("people.json");
        let path = Unconfirmeds::beside(&people);
        assert!(path.ends_with("people.json.from-photos"));
        let mut faces = Unconfirmeds::open(path.clone());
        assert!(faces.is_empty());
        faces.add("Lan", unit(0), 1_000).unwrap();
        faces.add("Minh", unit(1), 1_000).unwrap();
        // Kept in its own file, 0600, never the people's.
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!people.exists());
        // Found as the face here, by likeness, and nobody else's.
        assert_eq!(faces.here(&unit(0)).as_deref(), Some("Lan"));
        assert_eq!(faces.here(&unit(2)), None);
        // Read back as written.
        let mut faces = Unconfirmeds::open(path.clone());
        assert_eq!(faces.len(), 2);
        // Named, for the owner's page only (`face.list`, #2192).
        assert_eq!(faces.names(), ["Lan", "Minh"]);
        // Yes: taken out, to be kept as an ordinary print.
        let taken = faces.confirmed("lan").unwrap().unwrap();
        assert_eq!((taken.name(), taken.print()), ("Lan", unit(0)));
        assert_eq!(faces.here(&unit(0)), None);
        // A yes the people's store refused: unconfirmed again, as it was.
        faces.put_back(taken).unwrap();
        assert_eq!(faces.here(&unit(0)).as_deref(), Some("Lan"));
        faces.confirmed("Lan").unwrap().unwrap();
        // No: deleted.
        assert!(faces.let_go("Minh").unwrap());
        assert!(faces.is_empty());
        assert!(!faces.let_go("Minh").unwrap());
        assert!(faces.confirmed("Minh").unwrap().is_none());
        // Asked, and the meeting over with no answer: let go.
        faces.add("Hoa", unit(3), 1_000).unwrap();
        assert!(!faces.was_asked("Hoa"));
        assert!(faces.asked("Hoa").unwrap());
        assert!(faces.was_asked("hoa"));
        assert!(!faces.asked("Nobody").unwrap());
        assert_eq!(faces.asked_names(), ["Hoa"]);
        // What the voice is told: the face here, and whether it was asked.
        let fresh = std::time::Duration::from_secs(5);
        let near = Some(("Hoa", std::time::Duration::from_secs(1)));
        assert_eq!(
            here_answer(&faces, near, fresh),
            serde_json::json!({"photo_here": "Hoa", "asked": true})
        );
        assert_eq!(
            here_answer(&faces, Some(("Hoa", fresh)), fresh),
            serde_json::json!({"photo_here": null, "asked": null})
        );
        // Let go and added again under the name: a new face, not asked.
        assert!(faces.let_go("Hoa").unwrap());
        faces.add("Hoa", unit(3), 1_000).unwrap();
        assert_eq!(
            here_answer(&faces, near, fresh),
            serde_json::json!({"photo_here": "Hoa", "asked": false})
        );
        assert!(faces.asked("Hoa").unwrap());
        let seen = [("Hoa".to_owned(), 5_000_000u64)];
        assert!(unanswered(&faces.asked_names(), &seen, 5_000_000 + MEETING_GAP_US - 1).is_empty());
        assert_eq!(
            unanswered(&faces.asked_names(), &seen, 5_000_000 + MEETING_GAP_US),
            ["Hoa"]
        );
        assert_eq!(unanswered(&faces.asked_names(), &[], 0), ["Hoa"]);
        // Thirty days after it was added, never confirmed: deleted.
        assert_eq!(faces.expire(1_000 + UNCONFIRMED_FOR_S - 1).unwrap(), 0);
        assert_eq!(faces.expire(1_000 + UNCONFIRMED_FOR_S).unwrap(), 1);
        assert!(Unconfirmeds::open(path.clone()).is_empty());
        // A file that can't be read is removed, not kept out of reach.
        std::fs::write(&path, b"not json").unwrap();
        assert!(Unconfirmeds::open(path.clone()).is_empty());
        assert!(!path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A no, a meeting's end or the 30 days whose save fails (here its
    /// rename, onto a folder in the file's place) deletes nothing: the face
    /// stays, in memory as on disk, no staging copy is left, and the next
    /// try deletes it.
    #[test]
    fn a_let_go_whose_save_fails_keeps_the_face_and_deletes_it_on_the_next_try() {
        let dir = folder("let-go-retry");
        let path = Unconfirmeds::beside(&dir.join("people.json"));
        let staging = Unconfirmeds::staging(&path);
        let mut faces = Unconfirmeds::open(path.clone());
        faces.add("Lan", unit(0), 1_000).unwrap();
        faces.saw("Lan", unit(1));
        let on_disk = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir_all(path.join("blocker")).unwrap();
        assert!(faces.let_go("Lan").is_err());
        assert!(!staging.exists());
        assert_eq!(faces.names(), ["Lan"]);
        assert_eq!(faces.seen.len(), 1);
        std::fs::remove_dir_all(&path).unwrap();
        std::fs::write(&path, &on_disk).unwrap();
        assert!(faces.let_go("Lan").unwrap());
        assert!(faces.seen.is_empty());
        assert!(Unconfirmeds::open(path.clone()).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_expiry_whose_save_fails_keeps_the_face_and_deletes_it_on_the_next_look() {
        let dir = folder("expire-retry");
        let path = Unconfirmeds::beside(&dir.join("people.json"));
        let staging = Unconfirmeds::staging(&path);
        let mut faces = Unconfirmeds::open(path.clone());
        faces.add("Minh", unit(0), 1_000).unwrap();
        let on_disk = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir_all(path.join("blocker")).unwrap();
        let late = 1_000 + UNCONFIRMED_FOR_S;
        assert!(faces.expire(late).is_err());
        assert!(!staging.exists());
        assert_eq!(faces.names(), ["Minh"]);
        std::fs::remove_dir_all(&path).unwrap();
        std::fs::write(&path, &on_disk).unwrap();
        assert_eq!(faces.expire(late).unwrap(), 1);
        assert!(Unconfirmeds::open(path.clone()).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A save cut between its write and its rename (a crash) leaves its
    /// staging copy: the next start removes it.
    #[test]
    fn a_staging_copy_left_by_a_cut_save_is_removed_at_start() {
        let dir = folder("cut-save");
        let path = Unconfirmeds::beside(&dir.join("people.json"));
        let staging = Unconfirmeds::staging(&path);
        assert!(staging.ends_with("people.json.from-photos.new"));
        std::fs::write(&staging, br#"{"version":1,"unconfirmed":[]}"#).unwrap();
        assert!(Unconfirmeds::open(path.clone()).is_empty());
        assert!(!staging.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A staging copy that can't be removed at start (here a folder in its
    /// place) is tried again on every look, with no face from a photo kept
    /// at all, and goes once it can be: its prints never wait for another
    /// save.
    #[test]
    fn a_staging_copy_not_removed_at_start_goes_on_a_later_look_with_none_kept() {
        let dir = folder("staging-retry");
        let path = Unconfirmeds::beside(&dir.join("people.json"));
        let staging = Unconfirmeds::staging(&path);
        std::fs::create_dir_all(staging.join("blocker")).unwrap();
        let mut faces = Unconfirmeds::open(path.clone());
        assert!(faces.is_empty());
        assert!(staging.exists());
        assert_eq!(faces.expire(1_000).unwrap(), 0);
        assert!(staging.exists());
        // The way is clear again, the copy still there: the next look takes it.
        std::fs::remove_dir_all(&staging).unwrap();
        std::fs::write(&staging, br#"{"version":1,"unconfirmed":[]}"#).unwrap();
        assert_eq!(faces.expire(1_001).unwrap(), 0);
        assert!(!staging.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A save whose write fails and whose staging copy can't be removed
    /// either leaves the copy to the next look, not to the next save.
    #[test]
    fn a_staging_copy_a_failed_save_could_not_remove_goes_on_a_later_look() {
        let dir = folder("save-staging-retry");
        let path = Unconfirmeds::beside(&dir.join("people.json"));
        let staging = Unconfirmeds::staging(&path);
        let mut faces = Unconfirmeds::open(path.clone());
        std::fs::create_dir_all(staging.join("blocker")).unwrap();
        assert!(faces.add("Tuan", unit(0), 1_000).is_err());
        assert!(faces.is_empty());
        std::fs::remove_dir_all(&staging).unwrap();
        std::fs::write(&staging, b"prints").unwrap();
        assert_eq!(faces.expire(1_001).unwrap(), 0);
        assert!(!staging.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn mixed(parts: &[(usize, f32)]) -> Vec<f32> {
        let mut print = vec![0.0f32; crate::who::PRINT];
        for (n, share) in parts {
            print[*n] = *share;
        }
        let length = print.iter().map(|v| v * v).sum::<f32>().sqrt();
        print.iter().map(|v| v / length).collect()
    }

    /// #2854: the prints the lamp took of an unconfirmed face are kept in
    /// memory only, the newest four, and go with its photo's on a yes, or
    /// with it on a no, a new photo under the name or its 30 days.
    #[test]
    fn the_lamps_own_prints_of_a_face_from_a_photo_go_with_it() {
        let dir = folder("seen");
        let path = Unconfirmeds::beside(&dir.join("people.json"));
        let mut faces = Unconfirmeds::open(path.clone());
        faces.add("Lan", unit(0), 1_000).unwrap();
        // Nothing kept for a face that isn't one of these.
        faces.saw("Minh", unit(9));
        for n in 1..=6 {
            faces.saw("Lan", unit(n));
        }
        // Never written: read back, the photo's print alone.
        let file = std::fs::read_to_string(&path).unwrap();
        assert!(!file.contains("seen"));
        let mut again = Unconfirmeds::open(path.clone());
        assert_eq!(again.confirmed("Lan").unwrap().unwrap().prints(), [unit(0)]);
        // The yes: the photo's, then the newest four as the lamp saw them.
        let mut faces = Unconfirmeds::open(path.clone());
        faces.add("Lan", unit(0), 1_000).unwrap();
        for n in 1..=6 {
            faces.saw("lan", unit(n));
        }
        let taken = faces.confirmed("Lan").unwrap().unwrap();
        assert_eq!(
            taken.prints(),
            [unit(0), unit(3), unit(4), unit(5), unit(6)]
        );
        assert_eq!(taken.prints().len(), crate::who::MOST_PRINTS);
        // Refused by the people's store: put back with them.
        faces.put_back(taken).unwrap();
        assert_eq!(faces.confirmed("Lan").unwrap().unwrap().prints().len(), 5);
        // A no, a new photo under the name, or 30 days: they go too.
        for end in ["no", "new photo", "expired"] {
            faces.add("Lan", unit(0), 1_000).unwrap();
            faces.saw("Lan", unit(7));
            match end {
                "no" => assert!(faces.let_go("Lan").unwrap()),
                "new photo" => {}
                _ => assert_eq!(faces.expire(1_000 + UNCONFIRMED_FOR_S).unwrap(), 1),
            }
            // Gone at once on a no or the 30 days, not only at the next add.
            assert_eq!(faces.seen.is_empty(), end != "new photo", "{end}");
            faces.add("Lan", unit(0), 1_000).unwrap();
            assert_eq!(
                faces.confirmed("Lan").unwrap().unwrap().prints(),
                [unit(0)],
                "{end}"
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// #2854, lamp-0c89 on 21 Oct: a face from a photo was named only near
    /// the middle of the view. The selfie is one view; at the side the face
    /// is turned and seen through the lens's edge, unlike it, but like the
    /// lamp's own views of the same face. Kept with those on the yes, it is
    /// named there too; with the photo's print alone, it isn't.
    #[test]
    fn a_face_from_a_photo_is_named_at_the_side_as_at_the_middle() {
        let selfie = unit(0);
        // At the middle: like the selfie, so found as the face here.
        let middle = mixed(&[(0, 0.8), (1, 0.6)]);
        // At the side: unlike the selfie, like the lamp's middle view.
        let side = mixed(&[(0, 0.2), (1, 0.6), (2, 0.77)]);
        assert!(crate::who::likeness(&selfie, &middle) >= crate::who::SAME_PERSON);
        assert!(crate::who::likeness(&selfie, &side) < crate::who::SAME_PERSON);
        // Before #2854 nothing the lamp saw was kept: as if it saw nothing.
        for (seen_kept, named_at_side) in [(false, false), (true, true)] {
            let dir = folder(if seen_kept { "side-seen" } else { "side-photo" });
            let mut people = crate::who::People::open(dir.join("people.json")).unwrap();
            let mut faces = Unconfirmeds::open(Unconfirmeds::beside(&dir.join("people.json")));
            faces.add("Lan", selfie.clone(), 1_000).unwrap();
            let here = faces.here(&middle).unwrap();
            if seen_kept {
                faces.saw(&here, middle.clone());
            }
            let taken = faces.confirmed("Lan").unwrap().unwrap();
            people
                .remember_one(taken.name(), taken.prints(), 1_000, false, true)
                .unwrap();
            assert_eq!(
                people.who(&middle).map(|(name, _)| name).as_deref(),
                Some("Lan")
            );
            assert_eq!(
                people.who(&side).map(|(name, _)| name).as_deref(),
                named_at_side.then_some("Lan"),
                "kept with the lamp's prints: {seen_kept}"
            );
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    /// An answer is taken only for the face at the lamp now.
    #[test]
    fn an_answer_is_taken_only_while_that_face_is_here() {
        let fresh = std::time::Duration::from_secs(5);
        let ago = std::time::Duration::from_secs;
        assert!(is_here(Some(("Lan", ago(1))), "lan", fresh));
        assert!(!is_here(Some(("Lan", ago(5))), "Lan", fresh));
        assert!(!is_here(Some(("Minh", ago(1))), "Lan", fresh));
        assert!(!is_here(None, "Lan", fresh));
    }

    /// Only driver timestamps on the monotonic clock can date a frame.
    #[test]
    fn a_frame_is_dated_only_by_the_drivers_monotonic_time() {
        const ARRIVED_US: u64 = 1_000_000;
        use pai_camera::{DriverTimestamp, TimestampDomain, TimestampPoint};
        let at = |micros, domain| {
            Some(DriverTimestamp {
                micros,
                domain,
                point: TimestampPoint::EndOfFrame,
            })
        };
        assert_eq!(frame_us(None), 0);
        assert_eq!(
            frame_us(at(ARRIVED_US + 60_000, TimestampDomain::Unknown)),
            0
        );
        assert_eq!(
            frame_us(at(ARRIVED_US + 60_000, TimestampDomain::Realtime)),
            0
        );
        let old = frame_us(at(ARRIVED_US - 40_000, TimestampDomain::HostMonotonic));
        let new = frame_us(at(ARRIVED_US + 60_000, TimestampDomain::HostMonotonic));
        assert_eq!((old, new), (ARRIVED_US - 40_000, ARRIVED_US + 60_000));
    }

    #[test]
    fn the_photos_one_face_is_taken_or_the_reason_said() {
        let tall = 256.0;
        assert_eq!(one_face(&[], tall, 0.10), Err(NotTaken::NoFace));
        assert_eq!(one_face(&[face(60.0)], tall, 0.10).unwrap().height, 60.0);
        // Two people: a second face half the first's height or more.
        assert_eq!(
            one_face(&[face(60.0), face(30.0)], tall, 0.10),
            Err(NotTaken::TwoFaces)
        );
        // A face far behind them is no second person.
        assert_eq!(
            one_face(&[face(29.0), face(60.0)], tall, 0.10)
                .unwrap()
                .height,
            60.0
        );
        // Too small to print well.
        assert_eq!(one_face(&[face(20.0)], tall, 0.10), Err(NotTaken::TooFar));
        assert_eq!(NotTaken::TwoFaces.code(), "two_faces");
    }
}
