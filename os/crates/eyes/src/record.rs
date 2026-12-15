//! The eyes' recording mode, for measuring vision (`docs/vision-eval.md`).
//!
//! With `--record on` each look's camera frame is kept as it came from the
//! camera (a JPEG) and one JSON line says what the eyes made of it: the
//! faces' boxes and scores, the near face, a recognition check's likeness to
//! each known person, the path the check took and the name held after the
//! look. A recorded session can then be scored against labels, and replayed
//! through changed code, without anyone sitting at the lamp again.
//!
//! A test flag: no unit lampOS deploys passes it. It writes only under
//! [`DIR`], which a reset wipes (`reset-plan-product.json` names it), owner-only (0700 folders, 0600
//! files), each start in a new folder named for its start in Unix
//! milliseconds. A writer thread does the disk work behind a bounded queue,
//! so a slow disk drops a frame (counted) rather than holding a look. It
//! stops by itself after [`MOST_SECONDS`] or [`MOST_BYTES`], or at the first
//! failed write.

use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::faces::Face;

/// The one place recordings are written: inside the eyes' state folder,
/// which a reset wipes: the product's reset plan names this folder (#9325).
pub const DIR: &str = "/var/lib/lampos-eyes/record";
/// A recording stops by itself after this long.
pub const MOST_SECONDS: u64 = 90 * 60;
/// Or once its frames and lines come to this many bytes.
pub const MOST_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Frames and lines waiting for the writer; one more is dropped, not waited for.
const QUEUED: usize = 16;

/// A face's box, as fractions of the picture, and the detector's score.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FaceBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub score: f32,
}

/// A recognition check made on this look.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Check {
    /// How long the near face's print took, when one was read.
    pub print_ms: Option<u64>,
    /// The print's likeness to each known person, by name; empty without a
    /// print.
    pub likeness: Vec<(String, f32)>,
}

/// One look, as one line of `looks.jsonl`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Look {
    /// The look's number since the recording began, from 1.
    pub look: u64,
    /// When the frame was captured, on the host's monotonic clock in
    /// microseconds (the look's own time when the driver's is not known).
    pub at_us: u64,
    /// The same moment on the wall clock, in Unix milliseconds.
    pub at_unix_ms: u64,
    /// The frame's file under `frames/`, or none when it was dropped.
    pub frame: Option<String>,
    /// The working picture's size the boxes are fractions of.
    pub picture: [usize; 2],
    pub faces: Vec<FaceBox>,
    /// The near face's place in `faces`: the tallest at the desk.
    pub near: Option<usize>,
    pub check: Option<Check>,
    /// The path the check took: `taking`, `found`, `rematched`, `held`,
    /// `carried`, `away`, `let_go`, `unprinted_sure`, `unprinted_unsure` or
    /// `cleared`. None when no check was made on this look.
    pub path: Option<&'static str>,
    /// The name held after this look.
    pub known: Option<String>,
    /// Whether someone was being remembered.
    pub taking: bool,
    /// Whether the look was made from the picture lifted (`dark::Lift`);
    /// left out when not.
    #[serde(skip_serializing_if = "is_false")]
    pub lifted: bool,
    /// Whether the look was a plain try passed over in the dark
    /// (`dark::Looked::PassedOver`): no faces, and nothing told; left out
    /// when not.
    #[serde(skip_serializing_if = "is_false")]
    pub passed_over: bool,
    /// Frames and lines dropped so far in this recording.
    pub dropped: u64,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl Look {
    /// The faces this look found, best first, in a picture `filled` large,
    /// and which of them is the near face.
    pub fn saw(&mut self, faces: &[Face], filled: (usize, usize), near: Option<usize>) {
        let (wide, tall) = (filled.0.max(1) as f32, filled.1.max(1) as f32);
        self.picture = [filled.0, filled.1];
        self.faces = faces
            .iter()
            .map(|face| FaceBox {
                x: face.x / wide,
                y: face.y / tall,
                width: face.width / wide,
                height: face.height / tall,
                score: face.score,
            })
            .collect();
        self.near = near;
    }

    /// A recognition check: the print's likeness to each person, when read.
    pub fn checked(&mut self, likeness: Vec<(String, f32)>, print_ms: Option<u128>) {
        self.check = Some(Check {
            print_ms: print_ms.map(|ms| u64::try_from(ms).unwrap_or(u64::MAX)),
            likeness,
        });
    }
}

/// Mark the path this look's check took, when the look is recorded.
pub fn took(look: &mut Option<Look>, path: &'static str) {
    if let Some(look) = look {
        look.path = Some(path);
    }
}

enum Item {
    Frame(PathBuf, Vec<u8>),
    Line(String),
}

/// An open recording.
pub struct Recorder {
    folder: PathBuf,
    queue: Option<SyncSender<Item>>,
    writer: Option<thread::JoinHandle<()>>,
    bytes: Arc<AtomicU64>,
    failed: Arc<AtomicBool>,
    started: Instant,
    looks: u64,
    dropped: u64,
    stopped: Option<&'static str>,
    most_seconds: u64,
    most_bytes: u64,
}

impl Recorder {
    /// Start a recording in a new folder under `dir`, which is made
    /// owner-only if it is missing and refused if it is a link or open to
    /// anyone else.
    pub fn open(dir: &Path) -> io::Result<Self> {
        Self::open_bounded(dir, MOST_SECONDS, MOST_BYTES)
    }

    fn open_bounded(dir: &Path, most_seconds: u64, most_bytes: u64) -> io::Result<Self> {
        match fs::symlink_metadata(dir) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::DirBuilder::new().mode(0o700).create(dir)?;
            }
            Err(error) => return Err(error),
        }
        let meta = fs::symlink_metadata(dir)?;
        let uid = rustix::process::geteuid().as_raw();
        if !meta.file_type().is_dir() || meta.mode() & 0o077 != 0 || meta.uid() != uid {
            return Err(io::Error::other(format!(
                "{} must be a folder of this user's only (0700), not a link",
                dir.display()
            )));
        }
        let started_ms = crate::full_look::unix_ms();
        let folder = dir.join(started_ms.to_string());
        fs::DirBuilder::new().mode(0o700).create(&folder)?;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(folder.join("frames"))?;
        let lines = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(folder.join("looks.jsonl"))?;
        let (queue, items) = mpsc::sync_channel::<Item>(QUEUED);
        let (bytes, failed) = (
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let (written, broke) = (bytes.clone(), failed.clone());
        let writer = thread::Builder::new()
            .name("eyes-record".into())
            .spawn(move || write_all(items, lines, &written, &broke))?;
        Ok(Self {
            folder,
            queue: Some(queue),
            writer: Some(writer),
            bytes,
            failed,
            started: Instant::now(),
            looks: 0,
            dropped: 0,
            stopped: None,
            most_seconds,
            most_bytes,
        })
    }

    /// This recording's folder.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Why the recording stopped, if it has.
    pub fn stopped(&self) -> Option<&'static str> {
        self.stopped
    }

    /// Begin a look: its frame is queued for the disk. None once the
    /// recording has stopped.
    pub fn begin(&mut self, at_us: u64, at_unix_ms: u64, jpeg: &[u8]) -> Option<Look> {
        self.check_bounds();
        let queue = self.queue.as_ref()?;
        self.looks += 1;
        let name = format!("{:06}.jpg", self.looks);
        let item = Item::Frame(self.folder.join("frames").join(&name), jpeg.to_vec());
        let frame = match queue.try_send(item) {
            Ok(()) => Some(name),
            Err(TrySendError::Full(_)) => {
                self.dropped += 1;
                None
            }
            Err(TrySendError::Disconnected(_)) => {
                self.stop("the writer ended");
                None
            }
        };
        let at_us = if at_us > 0 {
            at_us
        } else {
            pai_ipc::monotonic_us()
        };
        Some(Look {
            look: self.looks,
            at_us,
            at_unix_ms,
            frame,
            picture: [0, 0],
            faces: Vec::new(),
            near: None,
            check: None,
            path: None,
            known: None,
            taking: false,
            lifted: false,
            passed_over: false,
            dropped: self.dropped,
        })
    }

    /// Finish a look: its line is queued after its frame.
    pub fn finish(&mut self, mut look: Look) {
        let Some(queue) = self.queue.as_ref() else {
            return;
        };
        look.dropped = self.dropped;
        let Ok(line) = serde_json::to_string(&look) else {
            self.dropped += 1;
            return;
        };
        match queue.try_send(Item::Line(line)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => self.dropped += 1,
            Err(TrySendError::Disconnected(_)) => self.stop("the writer ended"),
        }
    }

    fn check_bounds(&mut self) {
        if self.stopped.is_some() {
            return;
        }
        if self.failed.load(Ordering::Relaxed) {
            self.stop("a write failed");
        } else if self.started.elapsed() >= Duration::from_secs(self.most_seconds) {
            self.stop("its time is up");
        } else if self.bytes.load(Ordering::Relaxed) >= self.most_bytes {
            self.stop("its size is reached");
        }
    }

    fn stop(&mut self, why: &'static str) {
        if self.stopped.is_none() {
            eprintln!(
                "lamp-eyes: recording stopped, {why}: {} looks, {} dropped, in {}",
                self.looks,
                self.dropped,
                self.folder.display()
            );
            self.stopped = Some(why);
        }
        self.queue = None;
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.queue = None;
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

fn write_all(items: mpsc::Receiver<Item>, lines: fs::File, bytes: &AtomicU64, failed: &AtomicBool) {
    let mut lines = io::BufWriter::new(lines);
    for item in items {
        let wrote = match item {
            Item::Frame(path, jpeg) => fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&path)
                .and_then(|mut file| file.write_all(&jpeg))
                .map(|()| jpeg.len()),
            Item::Line(line) => lines
                .write_all(line.as_bytes())
                .and_then(|()| lines.write_all(b"\n"))
                .and_then(|()| lines.flush())
                .map(|()| line.len() + 1),
        };
        match wrote {
            Ok(count) => {
                bytes.fetch_add(count as u64, Ordering::Relaxed);
            }
            Err(error) => {
                eprintln!("lamp-eyes: recording write failed: {error}");
                failed.store(true, Ordering::Relaxed);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyes-record-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        dir
    }

    fn face(x: f32, height: f32, score: f32) -> Face {
        Face {
            score,
            x,
            y: 10.0,
            width: height * 0.8,
            height,
            marks: [(0.0, 0.0); 5],
        }
    }

    fn lines(folder: &Path) -> Vec<serde_json::Value> {
        fs::read_to_string(folder.join("looks.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn a_look_keeps_its_frame_and_one_line() {
        let dir = private_dir("look");
        let folder = {
            let mut recorder = Recorder::open(&dir).unwrap();
            let mut look = recorder
                .begin(1_000, 1_700_000_000_000, b"jpeg one")
                .unwrap();
            look.saw(&[face(160.0, 64.0, 0.92)], (320, 256), Some(0));
            look.checked(vec![("Ann".into(), 0.52), ("Bo".into(), 0.11)], Some(151));
            let mut look = Some(look);
            took(&mut look, "found");
            let mut look = look.unwrap();
            look.known = Some("Ann".into());
            recorder.finish(look);
            recorder.folder().to_path_buf()
        };
        assert_eq!(
            fs::read(folder.join("frames/000001.jpg")).unwrap(),
            b"jpeg one"
        );
        let lines = lines(&folder);
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        assert_eq!(line["look"], 1);
        assert_eq!(line["at_us"], 1_000);
        assert_eq!(line["frame"], "000001.jpg");
        assert_eq!(line["picture"], serde_json::json!([320, 256]));
        assert_eq!(line["faces"][0]["x"], 0.5);
        assert_eq!(line["faces"][0]["height"], 0.25);
        assert_eq!(line["near"], 0);
        assert_eq!(line["check"]["print_ms"], 151);
        assert_eq!(line["check"]["likeness"][0][0], "Ann");
        assert_eq!(line["path"], "found");
        assert_eq!(line["known"], "Ann");
        assert_eq!(line["dropped"], 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_and_folders_are_the_owners_only() {
        let dir = private_dir("modes");
        let folder = {
            let mut recorder = Recorder::open(&dir).unwrap();
            let look = recorder.begin(1, 1, b"x").unwrap();
            recorder.finish(look);
            recorder.folder().to_path_buf()
        };
        let mode = |path: &Path| fs::metadata(path).unwrap().mode() & 0o777;
        assert_eq!(mode(&folder), 0o700);
        assert_eq!(mode(&folder.join("frames")), 0o700);
        assert_eq!(mode(&folder.join("looks.jsonl")), 0o600);
        assert_eq!(mode(&folder.join("frames/000001.jpg")), 0o600);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_open_or_linked_folder_is_refused() {
        let dir = private_dir("open");
        fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        assert!(Recorder::open(&dir).is_err());
        let link = std::env::temp_dir().join(format!("eyes-record-link-{}", std::process::id()));
        let _ = fs::remove_file(&link);
        fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(Recorder::open(&link).is_err());
        let _ = fs::remove_file(&link);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_folder_is_made_owner_only() {
        let parent = private_dir("missing");
        let dir = parent.join("record");
        let recorder = Recorder::open(&dir).unwrap();
        assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
        drop(recorder);
        let _ = fs::remove_dir_all(&parent);
    }

    #[test]
    fn it_stops_at_its_size_and_says_why() {
        let dir = private_dir("size");
        let mut recorder = Recorder::open_bounded(&dir, MOST_SECONDS, 8).unwrap();
        let look = recorder.begin(1, 1, b"twelve bytes").unwrap();
        recorder.finish(look);
        // Let the writer count the bytes.
        let until = Instant::now() + Duration::from_secs(5);
        while recorder.bytes.load(Ordering::Relaxed) < 8 && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(recorder.begin(2, 2, b"more").is_none());
        assert_eq!(recorder.stopped(), Some("its size is reached"));
        drop(recorder);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn it_stops_when_its_time_is_up() {
        let dir = private_dir("time");
        let mut recorder = Recorder::open_bounded(&dir, 0, MOST_BYTES).unwrap();
        assert!(recorder.begin(1, 1, b"x").is_none());
        assert_eq!(recorder.stopped(), Some("its time is up"));
        drop(recorder);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_full_queue_drops_and_counts_never_waits() {
        let dir = private_dir("full");
        let mut recorder = Recorder::open(&dir).unwrap();
        // Stall the writer: replace its queue with one nobody reads.
        let (stalled, _keep) = mpsc::sync_channel::<Item>(QUEUED);
        recorder.queue = Some(stalled);
        let began = Instant::now();
        let mut kept = 0;
        for at in 0..(QUEUED as u64 + 4) {
            let look = recorder.begin(at + 1, 1, b"frame").unwrap();
            kept += usize::from(look.frame.is_some());
        }
        assert!(began.elapsed() < Duration::from_secs(1));
        assert_eq!(kept, QUEUED);
        assert_eq!(recorder.dropped, 4);
        drop(recorder);
        let _ = fs::remove_dir_all(&dir);
    }
}
