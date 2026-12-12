//! The newest frame, kept in one private file for the voice service.
//!
//! A person asks the lamp what it sees. The voice service gives the model one
//! picture with what was said (`lamp-voice`, `--eyes-sight`), and this is
//! where it finds it: the frame the eyes last looked at, replaced whole about
//! six times a second while the camera is open and removed the moment it
//! closes. One file, never a history, readable by its owner only. The file's
//! modification time is how old the picture is.
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

/// A frame larger than this is not kept: the voice service would refuse it.
pub const MOST_BYTES: usize = 64 * 1024;

/// A kept file's mode: its owner's alone.
const PRIVATE: u32 = 0o600;
/// A shared one's ([`Kept::shared`]): its group may read it too.
const SHARED: u32 = 0o640;

pub struct Kept {
    path: PathBuf,
    writing: PathBuf,
    /// A frame may be in the file's place: until a removal of it works.
    present: bool,
    /// A frame may be beside it, written in part or not yet put in place:
    /// until it is renamed into place or a removal of it works (#9426).
    staged: bool,
    most: usize,
    mode: u32,
    /// What the keeps cost since the last [`Kept::take_cost`]: the check,
    /// the open and write, and the rename, and the bytes written (#1441:
    /// a third of each look on lamp-4ace went to the sight file).
    pub cost: KeepCost,
}

/// Where a keep's time goes, summed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeepCost {
    pub keeps: u32,
    pub bytes: u64,
    pub check: std::time::Duration,
    pub write: std::time::Duration,
    pub rename: std::time::Duration,
}

impl KeepCost {
    /// `, sight file: N KB a frame, check C, write W, rename R ms`, each a
    /// keep's mean; nothing without a keep.
    pub fn line(&self) -> String {
        if self.keeps == 0 {
            return String::new();
        }
        let each = |spent: std::time::Duration| spent.as_secs_f32() * 1e3 / self.keeps as f32;
        format!(
            "; sight file: {:.1} KB a frame, check {:.2}, write {:.2}, rename {:.2} ms",
            self.bytes as f32 / 1024.0 / self.keeps as f32,
            each(self.check),
            each(self.write),
            each(self.rename)
        )
    }
}

/// A whole JPEG with its own Huffman tables: what a reader other than this
/// process can decode. Camera frames sometimes come without the tables.
pub fn whole_jpeg(frame: &[u8]) -> bool {
    if frame.len() < 4 || !frame.starts_with(&[0xff, 0xd8]) || !frame.ends_with(&[0xff, 0xd9]) {
        return false;
    }
    let (mut at, mut tables) = (2usize, false);
    // Segments up to the start of the scan: marker, length, contents.
    while let Some(&[0xff, marker, high, low]) = frame.get(at..at + 4) {
        tables |= marker == 0xc4;
        if marker == 0xda {
            return tables;
        }
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
    }
    false
}

impl Kept {
    pub fn new(path: PathBuf) -> Self {
        Self::up_to(path, MOST_BYTES)
    }

    /// A file that takes frames of up to `most` bytes: a full look's still
    /// asked for at a size of its own (`full_look::LARGE_MOST_BYTES`).
    pub fn up_to(path: PathBuf, most: usize) -> Self {
        let mut writing = path.clone().into_os_string();
        writing.push(".new");
        Self {
            path,
            writing: writing.into(),
            present: false,
            staged: false,
            most,
            mode: PRIVATE,
            cost: KeepCost::default(),
        }
    }

    /// The same file readable by its owner's group too (0640, whatever the
    /// umask): the camera stream any lamp program may follow
    /// (`camera_image`, #9416). Every other kept
    /// file stays its owner's alone.
    pub fn shared(mut self) -> Self {
        self.mode = SHARED;
        self
    }

    /// Put this frame in the file's place. A reader sees the frame before or
    /// this one, never part of either. A frame that could not be written or
    /// put in place is removed from beside the file at once (#9426).
    pub fn keep(&mut self, frame: &[u8]) -> io::Result<()> {
        self.keep_while(frame, &|| true).map(|_| ())
    }

    /// [`Kept::keep`], only while `still()` says the frame may be kept: it
    /// is asked before the frame is written, and again once it is written,
    /// just before it is put in place. A frame no longer to be kept is
    /// removed from beside the file, never put in place, and nothing else is
    /// touched: the caller forgets what is in place. Whether it was put in
    /// place.
    pub fn keep_while(&mut self, frame: &[u8], still: &dyn Fn() -> bool) -> io::Result<bool> {
        let began = std::time::Instant::now();
        let whole = frame.len() <= self.most && whole_jpeg(frame);
        let checked = std::time::Instant::now();
        self.cost.check += checked - began;
        if !whole {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "not a whole JPEG of the file's size at most",
            ));
        }
        if !still() {
            return Ok(false);
        }
        // From the open until a rename or a removal works, a frame may be
        // beside the file.
        self.staged = true;
        let placed = match self.write_beside(frame) {
            Ok(()) => {
                let written = std::time::Instant::now();
                self.cost.write += written - checked;
                if still() {
                    fs::rename(&self.writing, &self.path).map(|()| {
                        self.cost.rename += written.elapsed();
                        true
                    })
                } else {
                    Ok(false)
                }
            }
            Err(error) => Err(error),
        };
        if let Ok(true) = placed {
            (self.staged, self.present) = (false, true);
            self.cost.keeps += 1;
            self.cost.bytes += frame.len() as u64;
        } else {
            // Not written whole, not put in place, or no longer to be kept:
            // nothing of it stays beside the file.
            self.unstage();
        }
        placed
    }

    /// The frame written whole beside the file, in the file's mode.
    fn write_beside(&self, frame: &[u8]) -> io::Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(self.mode)
            .open(&self.writing)?;
        // A shared file is for its group to read: set whatever the umask,
        // and over a half-written one an earlier run left.
        if self.mode != PRIVATE {
            file.set_permissions(fs::Permissions::from_mode(self.mode))?;
        }
        file.write_all(frame)
    }

    /// Whatever may be beside the file removed, the frame in place left: a
    /// frame written in part or never put in place is never kept. A removal
    /// that fails is tried again at the next call, or [`Kept::forget`].
    /// Costs nothing when nothing is beside the file.
    pub fn unstage(&mut self) {
        if self.staged && removed(&self.writing) {
            self.staged = false;
        }
    }

    /// The camera closed: there is nothing to see. The frame in place and
    /// anything beside it are removed; one whose removal fails is tried
    /// again at the next call (#9426), so a caller calls this until
    /// [`Kept::pending`] says nothing is left.
    pub fn forget(&mut self) {
        if self.present && removed(&self.path) {
            self.present = false;
        }
        self.unstage();
    }

    /// Whether a frame may still be in place or beside it.
    pub fn pending(&self) -> bool {
        self.present || self.staged
    }
}

/// `path` removed, or not there to remove.
fn removed(path: &Path) -> bool {
    match fs::remove_file(path) {
        Ok(()) => true,
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

/// The camera closed, for whatever reason: the working frame and a full
/// look's still are both gone, at once (#842).
pub fn forget_all(working: &mut Option<Kept>, still: &mut Option<Kept>) {
    for kept in [working, still].into_iter().flatten() {
        kept.forget();
    }
}

/// How large the near face is, said on `eyes/near` after each look that finds
/// one ([`lamp_msgs::EyesNear`], #10152: once a file the voice read, `present`
/// in the eyes' runtime folder): how the voice knows someone has come to sit in
/// front of the lamp. No picture, no place, no identity: a number between 0 and
/// 1, the face's height as a share of the picture's. Nothing said for a second
/// and a half means nobody.
pub struct Presence {
    out: lamp_bus::Publisher,
}

impl Presence {
    /// On `bus`, declaring `eyes/near`.
    pub fn on(bus: &lamp_bus::Bus) -> io::Result<Self> {
        let out = bus.publisher_declared(
            lamp_msgs::EyesNear::TOPIC,
            &lamp_msgs::EyesNear::declaration(),
            crate::bus_out::SOURCE,
        )?;
        Ok(Self { out })
    }

    /// On the bus the environment names, when the eyes' bus is on
    /// (`LAMP_BUS=on`); none otherwise, or when it can't be used (said once).
    pub fn from_environment() -> Option<Self> {
        if std::env::var(crate::bus_out::ENVIRONMENT).ok().as_deref() != Some("on") {
            return None;
        }
        lamp_bus::Bus::from_environment()
            .and_then(|bus| Self::on(&bus))
            .map_err(|error| {
                eprintln!(
                    "lamp-eyes: {} is not said: {error}",
                    lamp_msgs::EyesNear::TOPIC
                )
            })
            .ok()
    }

    /// There is a face this large in the look just made.
    pub fn there(&mut self, size: f32) -> io::Result<()> {
        let near = lamp_msgs::EyesNear {
            size: size.clamp(0.0, 1.0),
        };
        self.out
            .publish_json(lamp_ipc::monotonic_us(), &near)
            .map(|_| ())
    }

    /// The camera closed: nobody can be seen. Nothing is said: the last word
    /// runs out in a second and a half, as the file it replaced did.
    pub fn gone(&mut self) {}
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_file(&self.writing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// Reviewer's case on #842: a still finished just before the eyes close
    /// the camera to try the full size again, and the reopen fails. Every
    /// close goes through `forget_all`, so the still is gone with the
    /// working frame at once, not left for a 3 s expiry that a failed
    /// reopen's early return would skip.
    #[test]
    fn a_camera_close_removes_the_working_frame_and_the_still_at_once() {
        let directory = std::env::temp_dir().join(format!(
            "lamp-eyes-forget-all-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let (working_path, still_path) = (directory.join("sight.jpg"), directory.join("full.jpg"));
        let mut working = Some(Kept::new(working_path.clone()));
        let mut still = Some(Kept::new(still_path.clone()));
        working.as_mut().unwrap().keep(&frame(true, 10)).unwrap();
        still.as_mut().unwrap().keep(&frame(true, 10)).unwrap();
        assert!(working_path.exists() && still_path.exists());
        forget_all(&mut working, &mut still);
        assert!(!working_path.exists() && !still_path.exists());
        // Without the files, nothing to do.
        forget_all(&mut None, &mut None);
        fs::remove_dir_all(&directory).unwrap();
    }

    /// #1441: each keep's check, write and rename are counted, with its
    /// bytes, for the eyes' 10 s line; a refused frame counts its check
    /// only, and a take starts the counts again.
    #[test]
    fn a_keeps_cost_is_counted() {
        let directory = std::env::temp_dir().join(format!(
            "lamp-eyes-keep-cost-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let mut kept = Kept::new(directory.join("sight.jpg"));
        let whole = frame(true, 10);
        kept.keep(&whole).unwrap();
        kept.keep(&whole).unwrap();
        assert!(kept.keep(&frame(false, 10)).is_err());
        let cost = std::mem::take(&mut kept.cost);
        assert_eq!((cost.keeps, cost.bytes), (2, 2 * whole.len() as u64));
        assert!(cost.line().starts_with("; sight file: "), "{}", cost.line());
        assert_eq!(kept.cost, KeepCost::default());
        assert_eq!(KeepCost::default().line(), "");
        fs::remove_dir_all(&directory).unwrap();
    }

    /// A folder of its own for one test.
    fn folder(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "lamp-eyes-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    /// Reviewer-three's probe on #9426: a rename that fails after the frame
    /// was written (a folder in the file's place) leaves nothing beside the
    /// file, private or shared, at once: no forget is needed for it.
    #[test]
    fn a_failed_rename_leaves_nothing_beside_the_file() {
        let directory = folder("failed-rename");
        for shared in [false, true] {
            let path = directory.join(format!("camera-{shared}.jpg"));
            fs::create_dir(&path).unwrap();
            let kept = Kept::up_to(path.clone(), MOST_BYTES);
            let mut kept = if shared { kept.shared() } else { kept };
            assert!(kept.keep(&frame(true, 10)).is_err());
            let mut beside = path.clone().into_os_string();
            beside.push(".new");
            assert!(!PathBuf::from(beside).exists(), "shared {shared}");
            assert!(!kept.pending(), "shared {shared}");
            kept.forget();
            assert!(path.is_dir(), "a forget removes only files it kept");
        }
        fs::remove_dir_all(&directory).unwrap();
    }

    /// `keep_while` asks before the write and before the rename: no, at
    /// either, leaves nothing beside the file and the frame before in place
    /// (the caller forgets it); yes at both puts the frame in place.
    #[test]
    fn a_frame_no_longer_to_be_kept_is_never_put_in_place() {
        let directory = folder("keep-while");
        let path = directory.join("camera.jpg");
        let mut kept = Kept::up_to(path.clone(), MOST_BYTES).shared();
        let (first, second) = (frame(true, 10), frame(true, 20));
        assert!(kept.keep_while(&first, &|| true).unwrap());
        for yes in 0..2 {
            let asked = std::cell::Cell::new(0);
            let still = || {
                asked.set(asked.get() + 1);
                asked.get() <= yes
            };
            assert!(!kept.keep_while(&second, &still).unwrap());
            assert_eq!(asked.get(), yes + 1);
            assert_eq!(fs::read(&path).unwrap(), first, "the frame before stays");
            assert_eq!(
                fs::read_dir(&directory).unwrap().count(),
                1,
                "nothing beside"
            );
        }
        kept.forget();
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 0);
        assert!(!kept.pending());
        fs::remove_dir_all(&directory).unwrap();
    }

    /// A removal that fails, of the frame in place or of one left beside it,
    /// is tried again at the next forget (#9426): the folder can't be
    /// written to for a while.
    #[test]
    fn a_removal_that_fails_is_tried_again_at_the_next_forget() {
        let directory = folder("forget-again");
        let path = directory.join("camera.jpg");
        let mut kept = Kept::up_to(path.clone(), MOST_BYTES).shared();
        kept.keep(&frame(true, 10)).unwrap();
        // A frame beside it too, as a removal that failed after a failed
        // write would leave it.
        let mut beside = path.clone().into_os_string();
        beside.push(".new");
        let beside = PathBuf::from(beside);
        fs::write(&beside, frame(true, 10)).unwrap();
        kept.staged = true;
        let mode = |mode| fs::set_permissions(&directory, fs::Permissions::from_mode(mode));
        mode(0o500).unwrap();
        kept.forget();
        // Root removes them at once; anyone else can't until it opens.
        if !rustix::process::geteuid().is_root() {
            assert!(path.exists() && beside.exists() && kept.pending());
            kept.forget();
            assert!(path.exists() && beside.exists() && kept.pending());
        }
        mode(0o700).unwrap();
        kept.forget();
        assert!(!path.exists() && !beside.exists() && !kept.pending());
        fs::remove_dir_all(&directory).unwrap();
    }

    /// A frame shaped like the lamp's camera gives: two quantisation tables,
    /// the frame header, Huffman tables, a restart interval, the scan.
    fn frame(tables: bool, filler: usize) -> Vec<u8> {
        let mut bytes = vec![0xff, 0xd8];
        let mut segment = |marker: u8, length: u16| {
            bytes.extend([0xff, marker]);
            bytes.extend(length.to_be_bytes());
            bytes.extend(vec![0u8; usize::from(length) - 2]);
        };
        segment(0xdb, 67);
        segment(0xdb, 67);
        segment(0xc0, 17);
        if tables {
            segment(0xc4, 31);
            segment(0xc4, 181);
        }
        segment(0xdd, 4);
        segment(0xda, 12);
        bytes.extend(vec![0x55; filler]);
        bytes.extend([0xff, 0xd9]);
        bytes
    }

    #[test]
    fn only_a_whole_jpeg_with_its_tables_is_one() {
        assert!(whole_jpeg(&frame(true, 100)));
        assert!(!whole_jpeg(&frame(false, 100)));
        let whole = frame(true, 100);
        assert!(!whole_jpeg(&whole[..whole.len() - 1]));
        assert!(!whole_jpeg(&whole[1..]));
        assert!(!whole_jpeg(&whole[..40]));
        assert!(!whole_jpeg(&[0xff, 0xd8, 0xff, 0xd9]));
        assert!(!whole_jpeg(b""));
        // A length that runs off the end.
        let mut cut = frame(true, 0);
        cut[4] = 0xff;
        cut[5] = 0xff;
        assert!(!whole_jpeg(&cut));
    }

    #[test]
    fn the_file_is_the_newest_frame_private_and_gone_when_forgotten() {
        let directory = std::env::temp_dir().join(format!(
            "lamp-eyes-kept-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("sight.jpg");
        let mut kept = Kept::new(path.clone());
        kept.forget();
        assert!(!path.exists());
        let (first, second) = (frame(true, 10), frame(true, 2_000));
        kept.keep(&first).unwrap();
        assert_eq!(fs::read(&path).unwrap(), first);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        kept.keep(&second).unwrap();
        assert_eq!(fs::read(&path).unwrap(), second);
        // Refused frames leave the last good one where it was.
        assert!(kept.keep(&frame(false, 10)).is_err());
        assert!(kept.keep(&frame(true, MOST_BYTES)).is_err());
        assert_eq!(fs::read(&path).unwrap(), second);
        // A still's file takes what its own bound allows, and no more.
        let large = directory.join("full.jpg");
        let mut still = Kept::up_to(large.clone(), 4 * MOST_BYTES);
        still.keep(&frame(true, MOST_BYTES)).unwrap();
        assert!(still.keep(&frame(true, 4 * MOST_BYTES)).is_err());
        drop(still);
        assert!(!large.exists());
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        kept.forget();
        assert!(!path.exists());
        kept.keep(&first).unwrap();
        drop(kept);
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 0);
        // The near face's size, said on eyes/near (#10152): clamped to 0..1, and
        // nothing said when the camera closes (the last word runs out).
        let bus = lamp_bus::Bus::new(directory.join("bus")).unwrap();
        let said = || {
            lamp_msgs::EyesNear::size_in(bus.latest(lamp_msgs::EyesNear::TOPIC).unwrap().as_ref())
        };
        let mut presence = Presence::on(&bus).unwrap();
        presence.gone();
        assert_eq!(said(), None);
        presence.there(0.2134).unwrap();
        assert_eq!(said(), Some(0.2134));
        presence.there(7.0).unwrap();
        assert_eq!(said(), Some(1.0));
        presence.gone();
        assert_eq!(said(), Some(1.0), "said until it runs out");
        drop(presence);
        fs::remove_dir_all(directory.join("bus")).unwrap();
        fs::remove_dir(&directory).unwrap();
    }
}
