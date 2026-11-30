//! Opt-in numeric blink experiment (#8971); no presence consumer.
//! One worker holds at most the current and newest pending JPEG in memory.
//! It owns inference and file I/O, so ordinary eyes/voice never wait for them.
use crate::{blendshapes, faces, latest, mesh, picture::Picture};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};

pub const ENVIRONMENT: &str = "LAMP_EYES_BLINK_TRACE";
pub const FPS_ENVIRONMENT: &str = "LAMP_EYES_BLINK_TRACE_FPS";
pub const PATH: &str = "/run/lampos-eyes/blink-trace.jsonl";
pub const WINDOW_US: u64 = 30_000_000;
pub const MOST_LINES: u32 = 2_000;
pub const MOST_FRAME_BYTES: usize = 8 * 1024 * 1024;
pub const MOST_LOG_BYTES: u64 = 2 * 1024 * 1024;

/// Exact opt-in. Requested rate is not measured throughput.
pub fn rate(on: Option<&str>, fps: Option<&str>) -> Result<Option<u32>, &'static str> {
    if on != Some("on") {
        return Ok(None);
    }
    match fps {
        None | Some("30") => Ok(Some(30)),
        Some("15") => Ok(Some(15)),
        _ => Err("blink trace fps must be 15 or 30"),
    }
}

#[derive(Clone)]
pub struct Models {
    pub detector: PathBuf,
    pub mesh: PathBuf,
    pub blendshapes: PathBuf,
    pub runtime: Option<PathBuf>,
}

/// Same pinned models and preprocessing for camera and offline inputs.
pub struct Reader {
    detector: faces::Detector,
    mesh: mesh::Mesh,
    blendshapes: blendshapes::Reader,
}

/// Raw measurements, not identity or liveness. No landmarks or image retained.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Features {
    pub faces: usize,
    pub left: Option<f32>,
    pub right: Option<f32>,
    pub face_score: Option<f32>,
    pub height_fraction: Option<f32>,
    pub width_fraction: Option<f32>,
    pub min_border_fraction: Option<f32>,
    pub marks_seen: Option<bool>,
    pub native_eye_pixels: Option<f32>,
    pub yaw_deg: Option<f32>,
    pub pitch_deg: Option<f32>,
    pub clipped: Option<bool>,
    /// 0 measured; 1 decode; 2 detector; 3 no face; 4 multiple faces;
    /// 5 crop/geometry; 6 model/scores. A failure is never a zero score.
    pub unavailable: u8,
    /// Decode and detector time in this shadow worker, not the product gate.
    pub detector_elapsed_us: Option<u64>,
    #[serde(skip)]
    face: Option<faces::Face>,
}

impl Reader {
    pub fn load(models: &Models) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self {
            detector: faces::Detector::load(&models.detector)?,
            mesh: match &models.runtime {
                Some(runtime) => mesh::Mesh::load_with_runtime(&models.mesh, runtime)?,
                None => mesh::Mesh::load(&models.mesh)?,
            },
            blendshapes: blendshapes::Reader::load(&models.blendshapes)?,
        })
    }
    pub fn read(&mut self, jpeg: &[u8]) -> Features {
        let mut out = Features::default();
        let detector_began = Instant::now();
        if jpeg.is_empty() || jpeg.len() > MOST_FRAME_BYTES {
            out.unavailable = 1;
            return out;
        }
        let Ok((picture, frame)) = Picture::from_jpeg_full(jpeg) else {
            out.unavailable = 1;
            return out;
        };
        let Ok(found) = self.detector.find(&picture) else {
            out.unavailable = 2;
            return out;
        };
        out.faces = found.len();
        out.detector_elapsed_us = Some(
            detector_began
                .elapsed()
                .as_micros()
                .min(u128::from(u64::MAX)) as u64,
        );
        if found.len() != 1 {
            out.unavailable = if found.is_empty() { 3 } else { 4 };
            return out;
        }
        let face = found[0];
        out.face = Some(face);
        out.face_score = Some(face.score);
        out.height_fraction = Some(face.height / picture.filled.1 as f32);
        let (width, height) = (picture.filled.0 as f32, picture.filled.1 as f32);
        out.width_fraction = Some(face.width / width);
        out.min_border_fraction = Some(
            (face.x / width)
                .min(face.y / height)
                .min((width - face.x - face.width) / width)
                .min((height - face.y - face.height) / height),
        );
        out.marks_seen = Some(crate::facing::marks_seen(&face.marks, width, height));
        out.native_eye_pixels = Some(
            (face.marks[1].0 - face.marks[0].0).hypot(face.marks[1].1 - face.marks[0].1)
                / frame.scale,
        );
        out.yaw_deg = crate::facing::yaw_deg(&face.marks);
        out.pitch_deg = crate::facing::pitch_deg(&face.marks);
        out.clipped = Some(
            face.x < 0.0
                || face.y < 0.0
                || face.x + face.width > picture.filled.0 as f32
                || face.y + face.height > picture.filled.1 as f32,
        );
        let Some(eye_line) = mesh::eye_line(&face) else {
            out.unavailable = 5;
            return out;
        };
        let Some(crop) = mesh::crop_full(&frame, &face) else {
            out.unavailable = 5;
            return out;
        };
        let scores = self
            .mesh
            .landmarks_of(crop)
            .ok()
            .and_then(|points| blendshapes::points(&points, eye_line))
            .and_then(|points| self.blendshapes.scores(&points).ok());
        match scores.as_deref().and_then(eye_blink) {
            Some((left, right)) => {
                out.left = Some(left);
                out.right = Some(right);
            }
            None => out.unavailable = 6,
        }
        out
    }
}

/// MediaPipe eyeBlinkLeft/Right indices, not alphabetical ARKit order.
pub fn eye_blink(scores: &[f32]) -> Option<(f32, f32)> {
    (scores.len() == blendshapes::SCORES
        && scores
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v)))
    .then(|| (scores[9], scores[10]))
}

/// This experiment requires an explicit expression yes, even with noticing
/// on by default. Content plus filesystem generation fences a replaced yes.
/// The private stamp is never exported.
fn consent_stamp(path: &Path) -> Option<[u8; 32]> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let before = file.metadata().ok()?;
    if !before.is_file() || before.len() > 4096 {
        return None;
    }
    let mut bytes = Vec::with_capacity(4097);
    file.take(4097).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 4096 {
        return None;
    }
    let after = std::fs::symlink_metadata(path).ok()?;
    if !after.is_file() || signature(&before) != signature(&after) {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    if value.get(lamp_msgs::consent::FACE_EXPRESSIONS)?.as_str()? != "yes" {
        return None;
    }
    let mut hash = Sha256::new();
    hash.update(bytes);
    for value in signature(&before) {
        hash.update(value.to_le_bytes());
    }
    Some(hash.finalize().into())
}
fn signature(meta: &std::fs::Metadata) -> [u64; 7] {
    [
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime() as u64,
        meta.mtime_nsec() as u64,
        meta.ctime() as u64,
        meta.ctime_nsec() as u64,
    ]
}

struct Log {
    file: File,
    lines: u32,
    bytes: u64,
}
impl Log {
    fn open(path: &Path) -> io::Result<Self> {
        let meta = std::fs::symlink_metadata(
            path.parent()
                .ok_or_else(|| io::Error::other("no trace folder"))?,
        )?;
        if !meta.is_dir() || meta.permissions().mode() & 0o022 != 0 {
            return Err(io::Error::other(
                "trace folder must not be writable by others",
            ));
        }
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        Ok(Self {
            file,
            lines: 0,
            bytes: 0,
        })
    }
    fn write(&mut self, value: &impl Serialize) -> io::Result<()> {
        self.append(serde_json::to_vec(value)?)
    }
    fn append(&mut self, mut bytes: Vec<u8>) -> io::Result<()> {
        bytes.push(b'\n');
        if self.lines >= MOST_LINES || self.bytes + bytes.len() as u64 > MOST_LOG_BYTES {
            return Err(io::Error::other("blink trace bound reached"));
        }
        self.file.write_all(&bytes)?;
        self.lines += 1;
        self.bytes += bytes.len() as u64;
        Ok(())
    }
    /// Serialize and bound first, then authorize once, with no queued retry.
    /// The resulting historical append can finish after a concurrent revoke.
    /// Camera closure deliberately never waits for this file I/O.
    fn write_authorized(
        &mut self,
        value: &impl Serialize,
        authorized: impl FnOnce() -> bool,
    ) -> io::Result<Option<u64>> {
        let mut bytes = serde_json::to_vec(value)?;
        if bytes.last() != Some(&b'}')
            || self.lines >= MOST_LINES
            || self.bytes + bytes.len() as u64 + 64 > MOST_LOG_BYTES
        {
            return Err(io::Error::other("blink trace bound or record shape"));
        }
        if !authorized() {
            return Ok(None);
        }
        let ready_us = lamp_ipc::monotonic_us();
        // Only this bounded numeric suffix remains after the final check.
        bytes.pop();
        write!(&mut bytes, ",\"ready_us\":{ready_us}}}")?;
        self.append(bytes)?;
        Ok(Some(ready_us))
    }
}

#[derive(Default)]
struct Track {
    id: u64,
    previous: Option<(faces::Face, u64, u64, u64, [u8; 32])>,
}
impl Track {
    fn update(
        &mut self,
        features: &Features,
        capture_us: u64,
        epoch: u64,
        hold: u64,
        consent: [u8; 32],
    ) -> Option<u64> {
        let Some(face) = features
            .face
            .filter(|_| features.unavailable == 0 && capture_us > 0)
        else {
            self.previous = None;
            return None;
        };
        let same = self
            .previous
            .is_some_and(|(old, at, camera, camera_hold, yes)| {
                epoch == camera
                    && hold == camera_hold
                    && consent == yes
                    && capture_us > at
                    && capture_us - at <= crate::blink::MAX_SAMPLE_GAP_US
                    && intersection(&old, &face) >= 0.5
            });
        if !same {
            self.id = self.id.saturating_add(1);
        }
        self.previous = Some((face, capture_us, epoch, hold, consent));
        Some(self.id)
    }
}
fn intersection(a: &faces::Face, b: &faces::Face) -> f32 {
    let overlap = ((a.x + a.width).min(b.x + b.width) - a.x.max(b.x)).max(0.0)
        * ((a.y + a.height).min(b.y + b.height) - a.y.max(b.y)).max(0.0);
    overlap / (a.width * a.height + b.width * b.height - overlap).max(f32::EPSILON)
}
struct Offer {
    jpeg: Vec<u8>,
    capture_us: u64,
    hold: u64,
    epoch: u64,
    sequence: u64,
}
#[derive(Serialize)]
struct Record {
    schema: &'static str,
    capture_us: u64,
    processing_started_us: u64,
    model_finished_us: u64,
    sequence: u64,
    camera: u64,
    camera_hold: u64,
    consent: u64,
    track: Option<u64>,
    dropped_total: u64,
    processing_us: u64,
    #[serde(flatten)]
    features: Features,
}

/// A maximum-rate schedule anchored to deadlines, not the last late frame.
/// Skipped slots never trigger catch-up work, and duplicate clocks stay closed.
#[derive(Default)]
struct Cadence {
    next_us: Option<u64>,
    last_us: Option<u64>,
}
impl Cadence {
    fn take(&mut self, now_us: u64, fps: u32) -> bool {
        if self.last_us.is_some_and(|last| now_us <= last)
            || self.next_us.is_some_and(|next| now_us < next)
        {
            return false;
        }
        let period_us = 1_000_000 / u64::from(fps);
        let due = self.next_us.unwrap_or(now_us);
        let skipped = (now_us - due) / period_us;
        let Some(next) = (skipped + 1)
            .checked_mul(period_us)
            .and_then(|step| due.checked_add(step))
        else {
            return false;
        };
        self.next_us = Some(next);
        self.last_us = Some(now_us);
        true
    }
}

pub struct Sampler {
    pending: latest::Latest<Offer>,
    epoch: Arc<AtomicU64>,
    done: Arc<AtomicBool>,
    dropped: Arc<AtomicU64>,
    started_us: Arc<AtomicU64>,
    cadence: Cadence,
    grant: Option<(u64, u64, u64)>,
    sequence: u64,
    fps: u32,
}
impl Sampler {
    /// Missing model/file ends only the experiment. Existing traces are
    /// never overwritten, appended across boots or deleted automatically.
    pub fn start(
        models: Models,
        fps: u32,
        permit: impl Fn() -> Option<u64> + Send + 'static,
    ) -> io::Result<Self> {
        if fps != 15 && fps != 30 {
            return Err(io::Error::other("blink trace fps must be 15 or 30"));
        }
        let epoch = Arc::new(AtomicU64::new(0));
        let done = Arc::new(AtomicBool::new(false));
        let dropped = Arc::new(AtomicU64::new(0));
        let started_us = Arc::new(AtomicU64::new(0));
        let (worker_epoch, worker_done, worker_dropped, worker_started) = (
            epoch.clone(),
            done.clone(),
            dropped.clone(),
            started_us.clone(),
        );
        let mut reader = None;
        let mut log = None;
        let mut track = Track::default();
        let mut last_consent = None;
        let mut consent_generation = 0u64;
        let mut consent_since_us = 0u64;
        let (pending, _) = latest::worker("eyes-blink-trace", move |offer: Offer| {
            if worker_done.load(Ordering::Acquire) {
                return;
            }
            let valid_camera = || {
                permit() == Some(offer.hold) && worker_epoch.load(Ordering::Acquire) == offer.epoch
            };
            let path = Path::new(crate::seems::FACE_EXPRESSIONS_FILE);
            let Some(yes) = consent_stamp(path).filter(|_| valid_camera()) else {
                track.previous = None;
                last_consent = None;
                return;
            };
            if last_consent != Some(yes) {
                consent_generation = consent_generation.saturating_add(1);
                last_consent = Some(yes);
                consent_since_us = lamp_ipc::monotonic_us();
                track.previous = None;
            }
            // Queued frames captured before the newly observed permission
            // are not inferred, even if permission stands at delivery.
            if offer.capture_us < consent_since_us {
                return;
            }
            if reader.is_none() {
                let began = Instant::now();
                worker_started.store(lamp_ipc::monotonic_us(), Ordering::Release);
                match Reader::load(&models).and_then(|loaded| {
                    let mut opened = Log::open(Path::new(PATH))?;
                    opened.write(
                        &serde_json::json!({"schema":"lamp-blink-trace/1", "requested_fps":fps,
                        "window_us":WINDOW_US, "model_load_us":began.elapsed().as_micros(),
                        "detector_sha256":faces::MODEL_SHA256, "mesh_sha256":mesh::MODEL_SHA256,
                        "blendshapes_sha256":blendshapes::MODEL_SHA256}),
                    )?;
                    Ok((loaded, opened))
                }) {
                    Ok((loaded, opened)) => {
                        reader = Some(loaded);
                        log = Some(opened);
                    }
                    Err(_) => {
                        eprintln!(
                            "lamp-eyes: blink trace unavailable: model or private file could not open"
                        );
                        worker_done.store(true, Ordering::Release);
                        return;
                    }
                }
            }
            if consent_stamp(path) != Some(yes) || !valid_camera() {
                track.previous = None;
                return;
            }
            let processing_started_us = lamp_ipc::monotonic_us();
            let features = reader.as_mut().expect("loaded reader").read(&offer.jpeg);
            let model_finished_us = lamp_ipc::monotonic_us();
            if consent_stamp(path) != Some(yes) || !valid_camera() {
                track.previous = None;
                return;
            }
            let id = track.update(&features, offer.capture_us, offer.epoch, offer.hold, yes);
            let record = Record {
                schema: "lamp-blink-frame/1",
                capture_us: offer.capture_us,
                processing_started_us,
                model_finished_us,
                sequence: offer.sequence,
                camera: offer.epoch,
                camera_hold: offer.hold,
                consent: consent_generation,
                track: id,
                dropped_total: worker_dropped.load(Ordering::Relaxed),
                processing_us: model_finished_us.saturating_sub(processing_started_us),
                features,
            };
            let ready_us = match log
                .as_mut()
                .expect("opened log")
                .write_authorized(&record, || {
                    consent_stamp(path) == Some(yes) && valid_camera()
                }) {
                Ok(Some(ready_us)) => ready_us,
                Ok(None) => {
                    track.previous = None;
                    return;
                }
                Err(_) => {
                    eprintln!("lamp-eyes: blink trace stopped: write failed or bound reached");
                    worker_done.store(true, Ordering::Release);
                    return;
                }
            };
            if ready_us.saturating_sub(worker_started.load(Ordering::Acquire)) >= WINDOW_US {
                worker_done.store(true, Ordering::Release);
            }
        })?;
        Ok(Self {
            pending,
            epoch,
            done,
            dropped,
            started_us,
            cadence: Cadence::default(),
            grant: None,
            sequence: 0,
            fps,
        })
    }
    /// Invalidate before any slow camera close and discard the pending JPEG.
    /// A worker that observes this boundary discards its result. One already
    /// authorized historical append may finish; camera close never waits on I/O.
    pub fn camera_closed(&self) {
        self.epoch.store(0, Ordering::Release);
        self.pending.clear();
    }
    /// Unknown or pre-grant capture times are discarded, never replaced by
    /// processing time. Copy/I/O costs are measured separately from inference.
    pub fn offer(
        &mut self,
        jpeg: &[u8],
        capture_us: u64,
        hold: Option<u64>,
        epoch: u64,
        now_us: u64,
    ) {
        let Some(hold) = hold else {
            self.camera_closed();
            return;
        };
        if self.done.load(Ordering::Acquire) || jpeg.len() > MOST_FRAME_BYTES || epoch == 0 {
            return;
        }
        let started = self.started_us.load(Ordering::Acquire);
        if started != 0 && now_us.saturating_sub(started) >= WINDOW_US {
            self.done.store(true, Ordering::Release);
            self.pending.clear();
            return;
        }
        if self.epoch.load(Ordering::Acquire) == 0
            || self
                .grant
                .is_none_or(|(old, camera, _)| old != hold || camera != epoch)
        {
            self.grant = Some((hold, epoch, now_us));
            self.cadence = Cadence::default();
        }
        self.epoch.store(epoch, Ordering::Release);
        if capture_us == 0
            || capture_us > now_us
            || capture_us < self.grant.expect("current grant").2
        {
            return;
        }
        if !self.cadence.take(now_us, self.fps) {
            return;
        }
        self.sequence += 1;
        if self.pending.offer(Offer {
            jpeg: jpeg.to_vec(),
            capture_us,
            hold,
            epoch,
            sequence: self.sequence,
        }) {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}
impl Drop for Sampler {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
        self.camera_closed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn folder(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "blink-{label}-{}-{}",
            std::process::id(),
            lamp_ipc::monotonic_us()
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        path
    }
    #[test]
    fn inactive_is_default_and_bad_rates_do_not_enable_it() {
        assert_eq!(rate(None, Some("invalid")), Ok(None));
        assert_eq!(rate(Some("ON"), None), Ok(None));
        assert_eq!(rate(Some("on"), None), Ok(Some(30)));
        assert_eq!(rate(Some("on"), Some("15")), Ok(Some(15)));
        assert!(rate(Some("on"), Some("60")).is_err());
    }
    #[test]
    fn reads_exact_scores_and_refuses_invalid_vectors() {
        let mut scores = vec![0.0; 52];
        scores[9] = 0.15;
        scores[10] = 0.75;
        assert_eq!(eye_blink(&scores), Some((0.15, 0.75)));
        scores[8] = f32::NAN;
        assert_eq!(eye_blink(&scores), None);
        scores[8] = -0.1;
        assert_eq!(eye_blink(&scores), None);
        assert_eq!(eye_blink(&[0.0; 51]), None);
    }
    #[test]
    fn a_replaced_yes_does_not_restore_an_old_grant() {
        let dir = folder("consent");
        let path = dir.join("consent.json");
        assert_eq!(consent_stamp(&path), None);
        std::fs::write(&path, b"{\"face_expressions\":\"yes\"}").unwrap();
        let first = consent_stamp(&path).unwrap();
        let next = dir.join("new");
        std::fs::write(&next, b"{\"face_expressions\":\"yes\"}").unwrap();
        std::fs::rename(&next, &path).unwrap();
        assert_ne!(consent_stamp(&path), Some(first));
        std::fs::write(&path, b"{\"face_expressions\":\"no\"}").unwrap();
        assert_eq!(consent_stamp(&path), None);
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("missing", &path).unwrap();
        assert_eq!(consent_stamp(&path), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn trace_is_private_bounded_and_never_overwrites() {
        let dir = folder("log");
        let path = dir.join("trace");
        let mut log = Log::open(&path).unwrap();
        assert_eq!(
            log.file.metadata().unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(Log::open(&path).is_err());
        log.lines = MOST_LINES - 1;
        log.write(&serde_json::json!({"count":1})).unwrap();
        assert!(log.write(&serde_json::json!({"count":2})).is_err());
        drop(log);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn historical_append_is_authorized_after_preparation_and_never_retried() {
        let dir = folder("authorization");
        let path = dir.join("trace");
        let mut log = Log::open(&path).unwrap();
        let held = AtomicBool::new(false);
        assert_eq!(
            log.write_authorized(&serde_json::json!({"ordinal":1}), || held
                .load(Ordering::Acquire))
                .unwrap(),
            None
        );
        assert_eq!(log.file.metadata().unwrap().len(), 0);
        held.store(true, Ordering::Release);
        let accepted = log
            .write_authorized(&serde_json::json!({"ordinal":2}), || {
                let accepted = held.load(Ordering::Acquire);
                // A concurrent revoke after acceptance does not retroactively
                // erase this historical record or authorize any next one.
                held.store(false, Ordering::Release);
                accepted
            })
            .unwrap()
            .unwrap();
        assert_eq!(
            log.write_authorized(&serde_json::json!({"ordinal":3}), || held
                .load(Ordering::Acquire))
                .unwrap(),
            None
        );
        drop(log);
        let lines = std::fs::read_to_string(&path).unwrap();
        let records: Vec<serde_json::Value> = lines
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["ordinal"], 2);
        assert_eq!(records[0]["ready_us"], accepted);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn sample_sink() -> (Sampler, std::sync::mpsc::Receiver<Offer>) {
        let (send, receive) = std::sync::mpsc::channel();
        let (pending, _) = latest::worker("blink-input-test", move |offer| {
            let _ = send.send(offer);
        })
        .unwrap();
        (
            Sampler {
                pending,
                epoch: Arc::new(AtomicU64::new(0)),
                done: Arc::new(AtomicBool::new(false)),
                dropped: Arc::new(AtomicU64::new(0)),
                started_us: Arc::new(AtomicU64::new(0)),
                cadence: Cadence::default(),
                grant: None,
                sequence: 0,
                fps: 30,
            },
            receive,
        )
    }
    #[test]
    fn input_discards_pregrant_unknown_future_and_overrate_frames() {
        let (mut sampler, received) = sample_sink();
        let jpeg = b"test input only";
        sampler.offer(jpeg, 900_000, Some(1), 1, 1_000_000);
        sampler.offer(jpeg, 0, Some(1), 1, 1_010_000);
        sampler.offer(jpeg, 1_200_000, Some(1), 1, 1_020_000);
        sampler.offer(jpeg, 1_040_000, Some(1), 1, 1_040_000);
        let first = received
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!((first.capture_us, first.sequence), (1_040_000, 1));
        sampler.offer(jpeg, 1_040_001, Some(1), 1, 1_040_001);
        sampler.offer(jpeg, 1_080_000, Some(1), 1, 1_080_000);
        let next = received
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!((next.capture_us, next.sequence), (1_080_000, 2));
        assert!(received.try_recv().is_err());
    }
    #[test]
    fn input_regrant_and_camera_reopen_start_new_capture_fences() {
        let (mut sampler, received) = sample_sink();
        let jpeg = b"test input only";
        sampler.offer(jpeg, 1_000_000, Some(1), 1, 1_000_000);
        received
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        sampler.offer(jpeg, 1_010_000, None, 1, 1_020_000);
        assert_eq!(sampler.epoch.load(Ordering::Acquire), 0);
        sampler.offer(jpeg, 1_030_000, Some(2), 1, 1_040_000);
        sampler.offer(jpeg, 1_080_000, Some(2), 1, 1_080_000);
        let next = received
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(
            (next.hold, next.capture_us, next.sequence),
            (2, 1_080_000, 2)
        );
        sampler.camera_closed();
        sampler.offer(jpeg, 1_090_000, Some(2), 2, 1_120_000);
        sampler.offer(jpeg, 1_160_000, Some(2), 2, 1_160_000);
        let next = received
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(
            (next.epoch, next.capture_us, next.sequence),
            (2, 1_160_000, 3)
        );
    }
    #[test]
    fn cold_load_and_missing_frames_do_not_extend_the_trace_window() {
        let (mut sampler, received) = sample_sink();
        sampler.started_us.store(1_000_000, Ordering::Release);
        sampler.offer(b"frame", 31_000_000, Some(1), 1, 31_000_000);
        assert!(sampler.done.load(Ordering::Acquire));
        sampler.offer(b"frame", 31_040_000, Some(1), 2, 31_040_000);
        assert!(received.try_recv().is_err());
        assert_eq!(sampler.sequence, 0);
    }
    fn measured(x: f32) -> Features {
        Features {
            face: Some(faces::Face {
                x,
                y: 10.0,
                width: 100.0,
                height: 100.0,
                score: 0.95,
                marks: [(0.0, 0.0); 5],
            }),
            ..Features::default()
        }
    }
    #[test]
    fn tracking_never_inherits_across_missing_coverage_or_grants() {
        let mut track = Track::default();
        let yes = [1; 32];
        let first = track.update(&measured(0.0), 1_000_000, 1, 1, yes).unwrap();
        assert_eq!(
            track.update(&measured(2.0), 1_050_000, 1, 1, yes),
            Some(first)
        );
        let gap = track.update(&measured(2.0), 1_150_001, 1, 1, yes).unwrap();
        assert_ne!(gap, first);
        let camera = track.update(&measured(2.0), 1_180_000, 2, 1, yes).unwrap();
        assert_ne!(camera, gap);
        let consent = track
            .update(&measured(2.0), 1_210_000, 2, 1, [2; 32])
            .unwrap();
        assert_ne!(consent, camera);
        assert_eq!(
            track.update(
                &Features {
                    unavailable: 6,
                    ..measured(2.0)
                },
                1_240_000,
                2,
                1,
                [2; 32]
            ),
            None
        );
        let recovered = track
            .update(&measured(2.0), 1_270_000, 2, 1, [2; 32])
            .unwrap();
        assert_ne!(recovered, consent);
        let other = track
            .update(&measured(300.0), 1_300_000, 2, 1, [2; 32])
            .unwrap();
        assert_ne!(other, recovered);
        let regranted = track
            .update(&measured(300.0), 1_330_000, 2, 2, [2; 32])
            .unwrap();
        assert_ne!(
            regranted, other,
            "a close/regrant between camera-loop checks is a new track"
        );
    }
    #[test]
    fn cadence_slightly_early_camera_frames_do_not_halve_the_rate() {
        for (fps, want) in [(15, 150), (30, 300)] {
            let mut cadence = Cadence::default();
            let accepted = (0..10_000_000u64)
                .step_by(32_000)
                .filter(|&now| cadence.take(now, fps))
                .count();
            assert_eq!(accepted, want);
        }
    }
    #[test]
    fn cadence_long_pause_skips_slots_and_never_bursts() {
        let mut cadence = Cadence::default();
        assert!(cadence.take(1_000_000, 30));
        assert!(cadence.take(10_000_000, 30));
        for now in 10_000_000..10_030_000 {
            assert!(!cadence.take(now, 30));
        }
        assert!(cadence.take(10_040_000, 30));
    }
    #[test]
    fn cadence_reversed_and_saturated_clocks_do_not_resubmit() {
        let mut cadence = Cadence::default();
        assert!(cadence.take(1_000_000, 30));
        assert!(!cadence.take(999_999, 30));
        assert!(!cadence.take(u64::MAX - 1, 30));
        assert!(!cadence.take(u64::MAX, 30));
    }
}
