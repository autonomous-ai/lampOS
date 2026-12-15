//! The gaze, read beside the look (#10529): after a look has said its faces
//! and told the body, it offers its largest face and the frame at its own
//! size here, and this thread cuts the face again from the frame
//! (`mesh::crop_full`), asks lamp-npu's `gaze_mesh` for its points, cuts the
//! ETH-XGaze patch (`gaze::patch`), asks lamp-npu's `gaze` for its two
//! angles, and reads the gaze ([`gaze::Fused`]). The angle goes back to the
//! look loop, which votes it into the face's `looking` at the next look. So
//! a look never waits for the gaze, and the gaze's asks fall between looks.
//!
//! Its own breakers, apart from the look's (`npu::Npu`): a failing gaze
//! never sends the mouth's mesh or the faces to the CPU. Never the CPU here
//! either: a crop the NPU doesn't mesh gives no gaze, and a patch the model
//! doesn't read gives the mesh's gaze alone. An offer taken later than
//! [`LATE`] after its look is dropped (counted), so a slow thread never asks
//! the socket while the next look does. Only the newest offer is kept
//! (`latest`); the frame is the look's own, shared, never copied or kept.
use crate::{
    faces::Face,
    gaze::{self, Reader},
    latest::{self, Latest},
    mesh,
    npu::{self, Breaker, Failure, GazeAnswer, MeshAnswer},
    picture::Frame,
};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc::Receiver},
    time::{Duration, Instant},
};

/// An offer this long after its look is dropped: the next look is due 250
/// ms after the last, and the gaze's asks take about 10 ms.
pub const LATE: Duration = Duration::from_millis(120);
/// How often the journal says the gaze's counts.
pub const REPORT_EVERY: Duration = Duration::from_secs(60);

/// One look's largest face, for its gaze.
pub struct Offer {
    /// Its passing id and the look's time (`monotonic_us`), as the bus has them.
    pub id: u32,
    pub at_us: u64,
    pub face: Face,
    pub frame: Arc<Frame>,
    /// When the look offered it.
    pub given: Instant,
}

/// Asks the NPU for a crop's points (`gaze_mesh`).
pub type MeshAsk = Box<dyn FnMut(&[f32]) -> Result<MeshAnswer, Failure> + Send>;
/// Asks the NPU for a patch's two angles (`gaze`).
pub type ModelAsk = Box<dyn FnMut(&[u8]) -> Result<GazeAnswer, Failure> + Send>;

/// What the journal says each minute.
#[derive(Debug, Default)]
pub struct Counts {
    pub crops: u64,
    pub crops_unanswered: u64,
    pub patches: u64,
    pub patches_unanswered: u64,
    /// Offers taken too late to ask, and faces too small to mesh.
    pub late: u64,
    pub small: u64,
    /// From the offer taken to the angle read.
    pub times: Vec<Duration>,
    pub failures: BTreeMap<String, u64>,
}

impl Counts {
    pub fn line(&self) -> String {
        let failures = if self.failures.is_empty() {
            "none".to_owned()
        } else {
            self.failures
                .iter()
                .map(|(why, count)| format!("{why} {count}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let at = |share: f64| -> String {
            if self.times.is_empty() {
                return "-".to_owned();
            }
            let mut times = self.times.clone();
            times.sort();
            let index = ((times.len() as f64 * share).ceil() as usize).clamp(1, times.len()) - 1;
            format!("{:.1}", times[index].as_secs_f64() * 1e3)
        };
        format!(
            "gaze, last minute: {} crops meshed by the NPU, {} not answered; {} patches read by the gaze model, {} not answered; {} offers too late, {} faces too small; a gaze p50 {} p95 {} ms; NPU failed: {failures}",
            self.crops,
            self.crops_unanswered,
            self.patches,
            self.patches_unanswered,
            self.late,
            self.small,
            at(0.5),
            at(0.95)
        )
    }
}

/// The gaze's work for one offer, with its own askers and breakers.
pub struct Gazer {
    mesh: MeshAsk,
    model: Option<ModelAsk>,
    reader: Box<dyn Reader>,
    pub mesh_breaker: Breaker,
    pub model_breaker: Breaker,
    pub counts: Arc<Mutex<Counts>>,
}

impl Gazer {
    pub fn new(mesh: MeshAsk, model: Option<ModelAsk>) -> Self {
        Self {
            mesh,
            model,
            reader: Box::new(gaze::Fused),
            mesh_breaker: Breaker::new("gaze_mesh"),
            model_breaker: Breaker::new("gaze"),
            counts: Arc::new(Mutex::new(Counts::default())),
        }
    }

    /// The gaze of one offer, if read.
    pub fn read(&mut self, offer: &Offer) -> Option<gaze::Read> {
        let began = Instant::now();
        let mut counts = self
            .counts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if offer.given.elapsed() > LATE {
            counts.late += 1;
            return None;
        }
        if npu::eye_distance(&offer.face) < npu::MESH_LEAST_EYES_PX {
            counts.small += 1;
            return None;
        }
        let crop = mesh::crop_full(&offer.frame, &offer.face)?;
        let mesh = &mut self.mesh;
        let landmarks = match npu::through(&mut self.mesh_breaker, || mesh(&crop)) {
            Ok(answer) => {
                counts.crops += 1;
                answer.landmarks
            }
            Err(failure) => {
                counts.crops_unanswered += 1;
                *counts
                    .failures
                    .entry(format!("gaze_mesh {}", failure.word()))
                    .or_default() += 1;
                return None;
            }
        };
        let features = gaze::features(&landmarks)?;
        let angles = match (
            self.model.as_mut(),
            gaze::patch(&offer.frame, &offer.face, features.head_yaw),
        ) {
            (Some(model), Some(patch)) => {
                match npu::through(&mut self.model_breaker, || model(&patch)) {
                    Ok(answer) => {
                        counts.patches += 1;
                        Some(answer.angles)
                    }
                    Err(failure) => {
                        counts.patches_unanswered += 1;
                        *counts
                            .failures
                            .entry(format!("gaze {}", failure.word()))
                            .or_default() += 1;
                        None
                    }
                }
            }
            _ => None,
        };
        let reading = self.reader.read(&gaze::Look {
            landmarks: &landmarks,
            face: &offer.face,
            frame: &offer.frame,
            model: angles,
        })?;
        counts.times.push(began.elapsed());
        Some(gaze::Read {
            id: offer.id,
            at_us: offer.at_us,
            angle_deg: reading.angle_deg(),
        })
    }
}

/// The gaze's thread, as the look loop holds it.
pub struct Worker {
    latest: Latest<Offer>,
    done: Receiver<Option<gaze::Read>>,
    counts: Arc<Mutex<Counts>>,
    said_at: Instant,
}

impl Worker {
    /// The thread, asking lamp-npu at `socket`.
    pub fn start(socket: PathBuf) -> std::io::Result<Self> {
        let mesh_socket = socket.clone();
        let gazer = Gazer::new(
            Box::new(move |crop| npu::ask_gaze_mesh(&mesh_socket, crop, npu::WAIT)),
            Some(Box::new(move |patch| {
                npu::ask_gaze(&socket, patch, npu::WAIT)
            })),
        );
        Self::with(gazer)
    }

    /// The thread, with a gazer of its own (the tests' askers).
    pub fn with(mut gazer: Gazer) -> std::io::Result<Self> {
        let counts = gazer.counts.clone();
        let (latest, done) = latest::worker("eyes-gaze", move |offer: Offer| gazer.read(&offer))?;
        Ok(Self {
            latest,
            done,
            counts,
            said_at: Instant::now(),
        })
    }

    /// The look's offer: never waits.
    pub fn offer(&self, offer: Offer) {
        self.latest.offer(offer);
    }

    /// The gazes read since the last look.
    pub fn reads(&self) -> Vec<gaze::Read> {
        self.done.try_iter().flatten().collect()
    }

    /// Every [`REPORT_EVERY`], the journal's line, and its counts begin again.
    pub fn report(&mut self, now: Instant) -> Option<String> {
        if now.saturating_duration_since(self.said_at) < REPORT_EVERY {
            return None;
        }
        self.said_at = now;
        let mut counts = self
            .counts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let line = counts.line();
        *counts = Counts::default();
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn offer(given: Instant) -> Offer {
        let (width, height) = (1280, 960);
        Offer {
            id: 7,
            at_us: 1_000,
            face: Face {
                score: 0.9,
                x: 140.0,
                y: 85.0,
                width: 40.0,
                height: 50.0,
                marks: [
                    (150.0, 100.0),
                    (170.0, 100.0),
                    (160.0, 112.0),
                    (152.0, 122.0),
                    (168.0, 122.0),
                ],
            },
            frame: Arc::new(Frame {
                rgb: vec![90; width * height * 3],
                width,
                height,
                scale: 0.25,
            }),
            given,
        }
    }

    /// A level face's points, as the mesh would give them (the canonical
    /// face's steady points and lids level; irises at their eyes' middles).
    fn points() -> Vec<f32> {
        let mut out = vec![128.0f32; mesh::LANDMARKS * 3];
        let set = |out: &mut Vec<f32>, at: usize, p: [f32; 3]| {
            out[at * 3..at * 3 + 3].copy_from_slice(&p)
        };
        for (at, x, y) in [
            (33, 98.0, 100.0),
            (133, 118.0, 100.0),
            (263, 158.0, 100.0),
            (362, 138.0, 100.0),
        ] {
            set(&mut out, at, [x, y, 0.0]);
        }
        for (at, x, y) in [
            (159, 108.0, 97.0),
            (145, 108.0, 103.0),
            (386, 148.0, 97.0),
            (374, 148.0, 103.0),
        ] {
            set(&mut out, at, [x, y, 0.0]);
        }
        set(&mut out, 468, [108.0, 100.0, 0.0]);
        set(&mut out, 473, [148.0, 100.0, 0.0]);
        out
    }

    fn answered() -> MeshAsk {
        let points = points();
        Box::new(move |_| {
            Ok(MeshAnswer {
                landmarks: points.clone(),
                took: Duration::from_millis(5),
            })
        })
    }

    #[test]
    fn a_gaze_is_read_from_the_npus_mesh_and_model_and_its_ask_is_counted() {
        let asked = Arc::new(AtomicUsize::new(0));
        let seen = asked.clone();
        let mut gazer = Gazer::new(
            answered(),
            Some(Box::new(move |patch: &[u8]| {
                assert_eq!(patch.len(), gaze::PATCH_BYTES);
                seen.fetch_add(1, Ordering::SeqCst);
                Ok(GazeAnswer {
                    angles: [0.0, 0.0],
                    took: Duration::from_millis(3),
                })
            })),
        );
        let read = gazer.read(&offer(Instant::now())).unwrap();
        assert_eq!((read.id, read.at_us), (7, 1_000));
        assert!(read.angle_deg.is_finite());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        let counts = gazer.counts.lock().unwrap();
        assert_eq!((counts.crops, counts.patches), (1, 1));
        assert!(counts.line().starts_with(
            "gaze, last minute: 1 crops meshed by the NPU, 0 not answered; 1 patches read"
        ));
    }

    #[test]
    fn no_mesh_from_the_npu_is_no_gaze_never_the_cpu_and_its_breaker_is_its_own() {
        let mut gazer = Gazer::new(Box::new(|_| Err(Failure::Failed("hung".into()))), None);
        for _ in 0..3 {
            assert_eq!(gazer.read(&offer(Instant::now())), None);
        }
        // Three failures open the gaze's own breaker; the look's are not here.
        assert!(gazer.mesh_breaker.is_open(Instant::now()));
        assert_eq!(gazer.mesh_breaker.opened, 1);
        assert_eq!(gazer.read(&offer(Instant::now())), None);
        let counts = gazer.counts.lock().unwrap();
        assert_eq!((counts.crops, counts.crops_unanswered), (0, 4));
        assert_eq!(counts.failures.get("gaze_mesh failed"), Some(&3));
    }

    #[test]
    fn a_model_that_fails_leaves_the_meshs_gaze_and_opens_only_its_own_breaker() {
        let mut gazer = Gazer::new(
            answered(),
            Some(Box::new(|_: &[u8]| Err(Failure::Failed("loading".into())))),
        );
        let mesh_alone = Gazer::new(answered(), None)
            .read(&offer(Instant::now()))
            .unwrap();
        for _ in 0..3 {
            let read = gazer.read(&offer(Instant::now())).unwrap();
            assert_eq!(read.angle_deg, mesh_alone.angle_deg);
        }
        assert!(gazer.model_breaker.is_open(Instant::now()));
        assert!(!gazer.mesh_breaker.is_open(Instant::now()));
        // Open: not asked, still the mesh's gaze.
        assert_eq!(
            gazer.read(&offer(Instant::now())).unwrap().angle_deg,
            mesh_alone.angle_deg
        );
        assert_eq!(gazer.counts.lock().unwrap().patches_unanswered, 4);
    }

    #[test]
    fn an_offer_taken_late_or_a_face_too_small_asks_nothing() {
        let asked = Arc::new(AtomicUsize::new(0));
        let seen = asked.clone();
        let points = points();
        let mut gazer = Gazer::new(
            Box::new(move |_| {
                seen.fetch_add(1, Ordering::SeqCst);
                Ok(MeshAnswer {
                    landmarks: points.clone(),
                    took: Duration::ZERO,
                })
            }),
            None,
        );
        let late = offer(Instant::now() - LATE - Duration::from_millis(1));
        assert_eq!(gazer.read(&late), None);
        let mut small = offer(Instant::now());
        small.face.marks[1] = (155.0, 100.0);
        assert_eq!(gazer.read(&small), None);
        assert_eq!(asked.load(Ordering::SeqCst), 0);
        let counts = gazer.counts.lock().unwrap();
        assert_eq!((counts.late, counts.small), (1, 1));
    }

    #[test]
    fn the_worker_reads_beside_the_look_and_says_its_minute() {
        let mut worker = Worker::with(Gazer::new(answered(), None)).unwrap();
        worker.offer(offer(Instant::now()));
        let began = Instant::now();
        let mut reads = Vec::new();
        while reads.is_empty() && began.elapsed() < Duration::from_secs(5) {
            reads = worker.reads();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(reads.len(), 1);
        assert_eq!(worker.report(Instant::now()), None);
        let line = worker.report(Instant::now() + REPORT_EVERY).unwrap();
        assert!(line.contains("1 crops meshed by the NPU"), "{line}");
        assert!(
            worker
                .report(Instant::now() + REPORT_EVERY * 2)
                .unwrap()
                .contains("0 crops meshed")
        );
    }
}
