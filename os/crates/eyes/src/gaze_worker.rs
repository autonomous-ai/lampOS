//! The gaze, read beside the look (#10529): after a look has said its faces
//! and told the body, it offers its largest face and the frame at its own
//! size here, and this thread cuts the face again from the frame
//! (`mesh::crop_full`, made the bytes the mesh takes), asks pai-npu's
//! `gaze_mesh` for its points, cuts the
//! ETH-XGaze patch (`gaze::patch`), asks pai-npu's `gaze` for its two
//! angles, and reads the gaze ([`gaze::Blend`]). The angle goes back to the
//! look loop, which votes it into the face's `looking` at the next look. So
//! a look never waits for the gaze, and the gaze's asks fall between looks.
//!
//! Its own breakers, apart from the look's (`npu::Npu`): a failing gaze
//! never sends the mouth's mesh or the faces to the CPU. Never the CPU here
//! either: a crop the NPU doesn't mesh gives no gaze, and a patch the model
//! doesn't read gives the mesh's gaze alone. An offer taken later than
//! [`LATE`] after its look began is dropped (counted), and every ask ends by
//! [`DEADLINE`] after its look began (its wait the time left, taken again
//! after the patch is cut, the model's ask not made with too little, its
//! patch not cut with the model's breaker open), so the gaze's asks are off
//! pai-npu's socket before the next
//! look's, which begins 250 ms after this one did. Until the model has
//! answered (a product lamp's pai-npu has no `gaze/` from the Store, and
//! says `busy` or `unavailable`), a patch is cut and asked at most every
//! [`PROBE_EVERY`], not each look, and not through the model's breaker:
//! the patch, a 224-square warp, is the gaze's dearest work on the CPU.
//! Only the newest offer is kept
//! (`latest`); the frame is the look's own, shared, never copied or kept.
//! The counts are kept apart during the asks and added under the lock at
//! the end, so the look's minute report never waits for an ask.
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

/// An offer taken this long after its look began is dropped: its asks could
/// not end by the [`DEADLINE`] (two of at least [`LEAST_ASK`] each).
pub const LATE: Duration = Duration::from_millis(180);
/// Every ask of an offer ends by this long after its look began: each waits
/// at most the time left ([`npu::WAIT`] at most), and one with under
/// [`LEAST_ASK`] left is not made (counted). The next look begins 250 ms
/// after this one did, so the gaze's asks are off pai-npu's socket before
/// its `faces` ask.
pub const DEADLINE: Duration = Duration::from_millis(200);
/// The least time left worth an ask: about a crop's ask on the lamp.
pub const LEAST_ASK: Duration = Duration::from_millis(10);
/// How often the journal says the gaze's counts.
pub const REPORT_EVERY: Duration = Duration::from_secs(60);
/// While the model doesn't answer (not yet since the eyes began, or since
/// pai-npu said it `unavailable`), a patch is cut and asked at most this
/// often, never through the model's breaker: a product lamp, whose pai-npu
/// has no `gaze/`, asks once each 5 s and the journal says nothing of it
/// but the minute line. Once it answers, every look's patch is cut again,
/// through the breaker, and a `busy` (an encoder of Light-ASD's running)
/// skips only its own look.
pub const PROBE_EVERY: Duration = Duration::from_secs(5);
/// Once the model answers, a `rate` refusal (pai-npu's heat budget for
/// `gaze`: one patch each 250 ms at `ok`, 1 s warm, 4 s hot) stops the
/// patch this long, its warm pace, rather than cut one each look that is
/// refused.
pub const RATE_PAUSE: Duration = Duration::from_secs(1);

/// One look's largest face, for its gaze.
pub struct Offer {
    /// Its passing id and the look's time (`monotonic_us`), as the bus has them.
    pub id: u32,
    pub at_us: u64,
    pub face: Face,
    pub frame: Arc<Frame>,
    /// When its look began (the look loop's `looked_at`): [`LATE`] and
    /// [`DEADLINE`] count from it, so the gaze's asks end before the next
    /// look's, however long this look's own work took.
    pub given: Instant,
}

/// Asks the NPU for a crop's points (`gaze_mesh`; the crop as its bytes),
/// waiting at most the time given.
pub type MeshAsk = Box<dyn FnMut(&[u8], Duration) -> Result<MeshAnswer, Failure> + Send>;
/// Asks the NPU for a patch's two angles (`gaze`), waiting at most the time
/// given.
pub type ModelAsk = Box<dyn FnMut(&[u8], Duration) -> Result<GazeAnswer, Failure> + Send>;

/// How long an ask of `offer` may wait, `now`: the time left before its
/// [`DEADLINE`], at most [`npu::WAIT`]; none under [`LEAST_ASK`].
fn left(offer: &Offer, now: Instant) -> Option<Duration> {
    DEADLINE
        .checked_sub(now.saturating_duration_since(offer.given))
        .filter(|left| *left >= LEAST_ASK)
        .map(|left| left.min(npu::WAIT))
}

/// What the journal says each minute.
#[derive(Debug, Default)]
pub struct Counts {
    pub crops: u64,
    pub crops_unanswered: u64,
    /// Of those, the ones pai-npu refused over the gaze mesh's budget.
    pub crops_rate: u64,
    pub patches: u64,
    pub patches_unanswered: u64,
    /// Patches not cut, nor asked, while the model doesn't answer
    /// ([`PROBE_EVERY`]).
    pub patches_waiting: u64,
    /// Offers taken too late to ask, patches with too little time left
    /// before the [`DEADLINE`], and faces too small to mesh.
    pub late: u64,
    pub patches_late: u64,
    pub small: u64,
    /// From the offer taken to the angle read.
    pub times: Vec<Duration>,
    pub failures: BTreeMap<String, u64>,
}

impl Counts {
    /// `other`'s counts added to these.
    pub fn add(&mut self, other: Counts) {
        self.crops += other.crops;
        self.crops_unanswered += other.crops_unanswered;
        self.crops_rate += other.crops_rate;
        self.patches += other.patches;
        self.patches_unanswered += other.patches_unanswered;
        self.patches_waiting += other.patches_waiting;
        self.late += other.late;
        self.patches_late += other.patches_late;
        self.small += other.small;
        self.times.extend(other.times);
        for (why, count) in other.failures {
            *self.failures.entry(why).or_default() += count;
        }
    }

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
            "gaze, last minute: {} crops meshed by the NPU, {} not answered ({} over its budget); {} patches read by the gaze model, {} not answered, {} not cut while it doesn't answer; {} offers too late, {} patches past the deadline, {} faces too small; a gaze p50 {} p95 {} ms; NPU failed: {failures}",
            self.crops,
            self.crops_unanswered,
            self.crops_rate,
            self.patches,
            self.patches_unanswered,
            self.patches_waiting,
            self.late,
            self.patches_late,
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
    /// Whether the model has answered since the eyes began, or since
    /// pai-npu last said it `unavailable`.
    model_answers: bool,
    /// While it doesn't answer: no patch is cut before this.
    next_patch: Option<Instant>,
    /// [`PROBE_EVERY`]; the tests' shorter.
    pub probe_every: Duration,
    /// The clock an offer's time is read by, against [`LATE`] and
    /// [`DEADLINE`]: `Instant::now`, or a test's own, so a deadline is
    /// checked in time the test sets, whatever the machine's load.
    now: fn() -> Instant,
}

impl Gazer {
    pub fn new(mesh: MeshAsk, model: Option<ModelAsk>) -> Self {
        Self {
            mesh,
            model,
            reader: Box::new(gaze::Blend),
            mesh_breaker: Breaker::new("gaze_mesh"),
            model_breaker: Breaker::new("gaze"),
            counts: Arc::new(Mutex::new(Counts::default())),
            model_answers: false,
            next_patch: None,
            probe_every: PROBE_EVERY,
            now: Instant::now,
        }
    }

    /// The gaze of one offer, if read. Its counts are kept apart during
    /// the asks and added under the lock only at the end.
    pub fn read(&mut self, offer: &Offer) -> Option<gaze::Read> {
        let began = Instant::now();
        let mut counts = Counts::default();
        let read = self.read_counted(offer, &mut counts);
        if read.is_some() {
            counts.times.push(began.elapsed());
        }
        self.counts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .add(counts);
        read
    }

    fn read_counted(&mut self, offer: &Offer, counts: &mut Counts) -> Option<gaze::Read> {
        if (self.now)().saturating_duration_since(offer.given) > LATE {
            counts.late += 1;
            return None;
        }
        if npu::eye_distance(&offer.face) < npu::MESH_LEAST_EYES_PX {
            counts.small += 1;
            return None;
        }
        let crop = npu::crop_bytes(&mesh::crop_full(&offer.frame, &offer.face)?);
        let Some(wait) = left(offer, (self.now)()) else {
            counts.late += 1;
            return None;
        };
        let mesh = &mut self.mesh;
        let landmarks = match npu::through(&mut self.mesh_breaker, || mesh(&crop, wait)) {
            Ok(answer) => {
                counts.crops += 1;
                answer.landmarks
            }
            Err(failure) => {
                counts.crops_unanswered += 1;
                counts.crops_rate += u64::from(failure == Failure::Refused("rate".into()));
                *counts
                    .failures
                    .entry(format!("gaze_mesh {}", failure.word()))
                    .or_default() += 1;
                return None;
            }
        };
        let features = gaze::features(&landmarks)?;
        let angles = match self.model.as_mut() {
            None => None,
            Some(model) => match left(offer, (self.now)()) {
                // Too little time left before the next look: the mesh alone.
                None => {
                    counts.patches_late += 1;
                    None
                }
                Some(_) => {
                    // The patch (a 224-square warp) is cut only for an ask that
                    // goes. While no model has answered, one each PROBE_EVERY
                    // and no breaker: the probe is the pace, and the mesh's
                    // breaker already guards a hung pai-npu. Once one has,
                    // none with its breaker open or within a `rate` pause.
                    let now = Instant::now();
                    let asked = if self.next_patch.is_some_and(|at| now < at) {
                        counts.patches_waiting += 1;
                        None
                    } else if self.model_answers && self.model_breaker.is_open(now) {
                        Some(Err(Failure::Open))
                    } else {
                        match gaze::patch(&offer.frame, &offer.face, features.head_yaw) {
                            None => None,
                            // The time left taken again once the patch is cut,
                            // so the ask still ends by the DEADLINE.
                            Some(patch) => match left(offer, (self.now)()) {
                                None => {
                                    counts.patches_late += 1;
                                    None
                                }
                                Some(wait) if self.model_answers => {
                                    Some(npu::through(&mut self.model_breaker, || {
                                        model(&patch, wait)
                                    }))
                                }
                                Some(wait) => Some(model(&patch, wait)),
                            },
                        }
                    };
                    match &asked {
                        Some(Ok(_)) => {
                            self.model_answers = true;
                            self.next_patch = None;
                        }
                        Some(Err(Failure::Open | Failure::Withdrawn)) | None => {}
                        Some(Err(failure)) => {
                            // `unavailable`: pai-npu has no model now. Anything
                            // else waits a probe only while none has answered;
                            // once one has, `rate` (its heat budget) waits
                            // RATE_PAUSE and the rest skip only their own look.
                            if *failure == Failure::Refused("unavailable".into()) {
                                self.model_answers = false;
                            }
                            if !self.model_answers {
                                self.next_patch = Some(Instant::now() + self.probe_every);
                            } else if *failure == Failure::Refused("rate".into()) {
                                self.next_patch = Some(Instant::now() + RATE_PAUSE);
                            }
                        }
                    }
                    match asked {
                        None => None,
                        Some(Ok(answer)) => {
                            counts.patches += 1;
                            Some(answer.angles)
                        }
                        Some(Err(failure)) => {
                            counts.patches_unanswered += 1;
                            *counts
                                .failures
                                .entry(format!("gaze {}", failure.word()))
                                .or_default() += 1;
                            None
                        }
                    }
                }
            },
        };
        let reading = self.reader.read(&gaze::Look {
            landmarks: &landmarks,
            face: &offer.face,
            frame: &offer.frame,
            model: angles,
        })?;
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
    /// The thread, asking pai-npu at `socket`.
    pub fn start(socket: PathBuf) -> std::io::Result<Self> {
        let mesh_socket = socket.clone();
        let gazer = Gazer::new(
            Box::new(move |crop, wait| npu::ask_gaze_mesh_bytes(&mesh_socket, crop, wait)),
            Some(Box::new(move |patch, wait| {
                npu::ask_gaze(&socket, patch, wait)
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

    /// Every [`REPORT_EVERY`], the journal's line, and its counts begin
    /// again. Called on the look's thread: it never waits for the lock (the
    /// gaze's thread holds it only to add a read's counts), and with it
    /// held the line comes at a later look.
    pub fn report(&mut self, now: Instant) -> Option<String> {
        if now.saturating_duration_since(self.said_at) < REPORT_EVERY {
            return None;
        }
        let mut counts = match self.counts.try_lock() {
            Ok(counts) => counts,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        };
        self.said_at = now;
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
        Box::new(move |_, _| {
            Ok(MeshAnswer {
                landmarks: points.clone(),
                took: Duration::from_millis(5),
            })
        })
    }

    thread_local! {
        /// The tests' clock ([`Gazer::now`]), on the thread that reads it.
        static NOW: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    }

    /// The tests' clock: still but for a millisecond each time the gazer
    /// reads it, and what a test's ask moves it, so a deadline is checked
    /// in that time alone, never the machine's: the crop and the patch's
    /// cut take none of it, however loaded the machine. The tests that
    /// read through the gaze's own thread (`Worker`) keep the wall clock:
    /// this one is the test thread's.
    fn test_clock() -> Instant {
        NOW.with(|now| {
            let at = now.get().expect("the test's clock is set") + Duration::from_millis(1);
            now.set(Some(at));
            at
        })
    }

    fn clock_now() -> Instant {
        NOW.with(|now| now.get().expect("the test's clock is set"))
    }

    fn clock_set(at: Instant) {
        NOW.with(|now| now.set(Some(at)));
    }

    fn clock_moves(by: Duration) {
        clock_set(clock_now() + by);
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// A gazer on the tests' clock.
    fn clocked(mut gazer: Gazer) -> Gazer {
        gazer.now = test_clock;
        gazer
    }

    /// An offer read on the tests' clock as soon as it is made: its look
    /// began at the clock's time, which only the gazer's reads move.
    fn read_fresh(gazer: &mut Gazer) -> Option<gaze::Read> {
        let given = Instant::now();
        clock_set(given);
        gazer.read(&offer(given))
    }

    #[test]
    fn a_gaze_is_read_from_the_npus_mesh_and_model_and_its_ask_is_counted() {
        let asked = Arc::new(AtomicUsize::new(0));
        let seen = asked.clone();
        let mut gazer = clocked(Gazer::new(
            answered(),
            Some(Box::new(move |patch: &[u8], _| {
                assert_eq!(patch.len(), gaze::PATCH_BYTES);
                seen.fetch_add(1, Ordering::SeqCst);
                Ok(GazeAnswer {
                    angles: [0.0, 0.0],
                    took: Duration::from_millis(3),
                })
            })),
        ));
        let read = read_fresh(&mut gazer).unwrap();
        assert_eq!((read.id, read.at_us), (7, 1_000));
        assert!(read.angle_deg.is_finite());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        let counts = gazer.counts.lock().unwrap();
        assert_eq!((counts.crops, counts.patches), (1, 1));
        assert!(counts.line().starts_with(
            "gaze, last minute: 1 crops meshed by the NPU, 0 not answered (0 over its budget); 1 patches read"
        ));
    }

    #[test]
    fn no_mesh_from_the_npu_is_no_gaze_never_the_cpu_and_its_breaker_is_its_own() {
        let mut gazer = clocked(Gazer::new(
            Box::new(|_, _| Err(Failure::Failed("hung".into()))),
            None,
        ));
        for _ in 0..3 {
            assert_eq!(read_fresh(&mut gazer), None);
        }
        // Three failures open the gaze's own breaker; the look's are not here.
        assert!(gazer.mesh_breaker.is_open(Instant::now()));
        assert_eq!(gazer.mesh_breaker.opened, 1);
        assert_eq!(read_fresh(&mut gazer), None);
        let counts = gazer.counts.lock().unwrap();
        assert_eq!((counts.crops, counts.crops_unanswered), (0, 4));
        assert_eq!(counts.failures.get("gaze_mesh failed"), Some(&3));
    }

    #[test]
    fn a_model_that_fails_leaves_the_meshs_gaze_and_opens_only_its_own_breaker() {
        // It answers once (its breaker counts from then on), then fails.
        let asks = AtomicUsize::new(0);
        let mut gazer = clocked(Gazer::new(
            answered(),
            Some(Box::new(move |_: &[u8], _| {
                if asks.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Ok(GazeAnswer {
                        angles: [0.0, 0.0],
                        took: Duration::ZERO,
                    });
                }
                Err(Failure::Failed("hung".into()))
            })),
        ));
        let mesh_alone = read_fresh(&mut clocked(Gazer::new(answered(), None))).unwrap();
        assert_ne!(
            read_fresh(&mut gazer).unwrap().angle_deg,
            mesh_alone.angle_deg
        );
        for _ in 0..3 {
            let read = read_fresh(&mut gazer).unwrap();
            assert_eq!(read.angle_deg, mesh_alone.angle_deg);
        }
        assert!(gazer.model_breaker.is_open(Instant::now()));
        assert!(!gazer.mesh_breaker.is_open(Instant::now()));
        // Open: not asked, still the mesh's gaze.
        assert_eq!(
            read_fresh(&mut gazer).unwrap().angle_deg,
            mesh_alone.angle_deg
        );
        let counts = gazer.counts.lock().unwrap();
        assert_eq!((counts.patches, counts.patches_unanswered), (1, 4));
    }

    /// A product lamp: pai-npu has no gaze model and says `unavailable` to
    /// every probe. However many, the model's breaker never counts them, so
    /// the journal has no breaker line, only the minute's counts.
    #[test]
    fn a_lamp_with_no_gaze_model_probes_without_its_breaker_and_says_no_breaker_line() {
        let unavailable =
            || -> ModelAsk { Box::new(|_: &[u8], _| Err(Failure::Refused("unavailable".into()))) };
        let mut gazer = clocked(Gazer::new(answered(), Some(unavailable())));
        // 60 probes, five minutes of a product lamp's, each one due.
        gazer.probe_every = Duration::ZERO;
        let mesh_alone = read_fresh(&mut clocked(Gazer::new(answered(), None))).unwrap();
        for _ in 0..60 {
            let read = read_fresh(&mut gazer).unwrap();
            assert_eq!(read.angle_deg, mesh_alone.angle_deg);
        }
        let breaker = &gazer.model_breaker;
        assert!(!breaker.is_open(Instant::now()));
        assert_eq!((breaker.opened, breaker.closed), (0, 0));
        let counts = gazer.counts.lock().unwrap();
        // Each asked and refused: twenty times BREAK_AFTER.
        assert_eq!((counts.patches, counts.patches_unanswered), (0, 60));
        assert_eq!(counts.failures.get("gaze unavailable"), Some(&60));
        assert_eq!(counts.failures.get("gaze breaker open"), None);
        drop(counts);
        // At the product's own pace: one ask, then none for PROBE_EVERY.
        let mut paced = clocked(Gazer::new(answered(), Some(unavailable())));
        for _ in 0..20 {
            read_fresh(&mut paced).unwrap();
        }
        let counts = paced.counts.lock().unwrap();
        assert_eq!((counts.patches_unanswered, counts.patches_waiting), (1, 19));
        assert_eq!(paced.model_breaker.opened, 0);
    }

    #[test]
    fn while_no_model_answers_a_patch_is_cut_only_each_probe_and_each_look_once_it_does() {
        // pai-npu's `gaze`: unavailable (no model from the Store), busy (one
        // loading), then answering, then busy behind an encoder.
        let said = Arc::new(Mutex::new(Vec::<Result<(), &'static str>>::new()));
        let asks = Arc::new(AtomicUsize::new(0));
        let (next, seen) = (said.clone(), asks.clone());
        let mut gazer = clocked(Gazer::new(
            answered(),
            Some(Box::new(move |patch: &[u8], _| {
                assert_eq!(patch.len(), gaze::PATCH_BYTES);
                seen.fetch_add(1, Ordering::SeqCst);
                match next.lock().unwrap().pop() {
                    Some(Err(code)) => Err(Failure::Refused(code.into())),
                    _ => Ok(GazeAnswer {
                        angles: [0.0, 0.0],
                        took: Duration::ZERO,
                    }),
                }
            })),
        ));
        // A probe due only when the test says so.
        gazer.probe_every = Duration::from_secs(3_600);
        let mesh_alone = read_fresh(&mut clocked(Gazer::new(answered(), None))).unwrap();
        let look = |gazer: &mut Gazer, answers: &[Result<(), &'static str>]| {
            *said.lock().unwrap() = answers.iter().rev().copied().collect();
            read_fresh(gazer).unwrap().angle_deg
        };
        // Unavailable: asked once, then the mesh's gaze with no patch cut
        // until the probe is due.
        assert_eq!(
            look(&mut gazer, &[Err("unavailable")]),
            mesh_alone.angle_deg
        );
        for _ in 0..3 {
            assert_eq!(look(&mut gazer, &[]), mesh_alone.angle_deg);
        }
        assert_eq!(asks.load(Ordering::SeqCst), 1);
        // Due: asked; busy while none has answered waits again.
        gazer.next_patch = Some(Instant::now());
        assert_eq!(look(&mut gazer, &[Err("busy")]), mesh_alone.angle_deg);
        assert_eq!(look(&mut gazer, &[]), mesh_alone.angle_deg);
        assert_eq!(asks.load(Ordering::SeqCst), 2);
        // Answered: the blend, and every look's patch from then on.
        gazer.next_patch = Some(Instant::now());
        assert_ne!(look(&mut gazer, &[Ok(())]), mesh_alone.angle_deg);
        assert_ne!(look(&mut gazer, &[Ok(())]), mesh_alone.angle_deg);
        assert_eq!(asks.load(Ordering::SeqCst), 4);
        // Busy once it answers: that look's mesh alone, the next asked.
        assert_eq!(look(&mut gazer, &[Err("busy")]), mesh_alone.angle_deg);
        assert_ne!(look(&mut gazer, &[Ok(())]), mesh_alone.angle_deg);
        assert_eq!(asks.load(Ordering::SeqCst), 6);
        // Over pai-npu's heat budget: no patch cut for RATE_PAUSE, then asked.
        assert_eq!(look(&mut gazer, &[Err("rate")]), mesh_alone.angle_deg);
        assert_eq!(look(&mut gazer, &[]), mesh_alone.angle_deg);
        assert_eq!(asks.load(Ordering::SeqCst), 7);
        gazer.next_patch = Some(Instant::now());
        assert_ne!(look(&mut gazer, &[Ok(())]), mesh_alone.angle_deg);
        assert_eq!(asks.load(Ordering::SeqCst), 8);
        // Unavailable again (pai-npu lost it): back to a probe's pace.
        assert_eq!(
            look(&mut gazer, &[Err("unavailable")]),
            mesh_alone.angle_deg
        );
        assert_eq!(look(&mut gazer, &[Ok(())]), mesh_alone.angle_deg);
        assert_eq!(asks.load(Ordering::SeqCst), 9);
        let counts = gazer.counts.lock().unwrap();
        assert_eq!(
            (
                counts.patches,
                counts.patches_unanswered,
                counts.patches_waiting
            ),
            (4, 5, 6)
        );
        assert!(counts.line().contains(
            "4 patches read by the gaze model, 5 not answered, 6 not cut while it doesn't answer;"
        ));
    }

    #[test]
    fn an_offer_taken_late_or_a_face_too_small_asks_nothing() {
        let asked = Arc::new(AtomicUsize::new(0));
        let seen = asked.clone();
        let points = points();
        let mut gazer = clocked(Gazer::new(
            Box::new(move |_, _| {
                seen.fetch_add(1, Ordering::SeqCst);
                Ok(MeshAnswer {
                    landmarks: points.clone(),
                    took: Duration::ZERO,
                })
            }),
            None,
        ));
        // Read a millisecond past LATE after its look began: dropped.
        let given = Instant::now();
        clock_set(given + LATE);
        assert_eq!(gazer.read(&offer(given)), None);
        let given = Instant::now();
        clock_set(given);
        let mut small = offer(given);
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

    /// Every ask ends by the deadline after its look: each waits at most
    /// the time left when it is asked (the model's taken again once its
    /// patch is cut), the model is asked with LEAST_ASK left and not with
    /// less (the mesh's gaze then), and pai-npu's `rate` on the mesh is
    /// counted and never opens its breaker. On the tests' clock, so it holds
    /// on a loaded machine (by the wall clock, the patch's cut on a busy box
    /// left the model no time: #11313).
    #[test]
    fn each_ask_waits_only_the_time_left_before_the_next_look() {
        let given = Instant::now();
        let waits = Arc::new(Mutex::new(Vec::new()));
        let (mesh_waits, model_waits, mesh_points) = (waits.clone(), waits.clone(), points());
        let mut gazer = clocked(Gazer::new(
            Box::new(move |_, wait| {
                // Its wait ends at the deadline from the clock's last read,
                // and the ask takes 60 ms.
                assert_eq!(clock_now() + wait, given + DEADLINE);
                mesh_waits.lock().unwrap().push(wait);
                clock_moves(ms(60));
                Ok(MeshAnswer {
                    landmarks: mesh_points.clone(),
                    took: ms(60),
                })
            }),
            Some(Box::new(move |_: &[u8], wait| {
                // Its wait ends at the deadline from the clock's last read;
                // that the read was the one after the cut, the waits say.
                assert_eq!(clock_now() + wait, given + DEADLINE);
                model_waits.lock().unwrap().push(wait);
                Ok(GazeAnswer {
                    angles: [0.0, 0.0],
                    took: Duration::ZERO,
                })
            })),
        ));
        // Offered 50 ms ago. The gazer reads the clock four times: +51
        // (LATE), +52 (the mesh's wait: 148), the mesh's 60 ms to +112, +113
        // (before the patch is cut: 87 left), +114 (taken again after the
        // cut: 86). A wait taken before the cut would give the model 87.
        clock_set(given + ms(50));
        assert!(gazer.read(&offer(given)).is_some());
        assert_eq!(*waits.lock().unwrap(), [ms(148), ms(86)]);
        // The model's LEAST_ASK, behind a 95-ms mesh. Offered 91 ms ago:
        // reads at +92 and +93, the mesh's 95 ms to +188, then +189 (11
        // left, the patch cut) and +190 (10 left): asked with 10 ms. Offered
        // 92 ms ago: 10 left before the cut, 9 after: not asked. Offered
        // 93 ms ago: 9 left before the cut: not asked. Those two read the
        // mesh's gaze alone, their patch counted late.
        for (ago, asked) in [(91, Some(ms(10))), (92, None), (93, None)] {
            let model_waits = Arc::new(Mutex::new(Vec::new()));
            let kept = model_waits.clone();
            let mut slower = clocked(Gazer::new(
                Box::new({
                    let points = points();
                    move |_, _| {
                        clock_moves(ms(95));
                        Ok(MeshAnswer {
                            landmarks: points.clone(),
                            took: Duration::ZERO,
                        })
                    }
                }),
                Some(Box::new(move |_: &[u8], wait| {
                    kept.lock().unwrap().push(wait);
                    Ok(GazeAnswer {
                        angles: [0.0, 0.0],
                        took: Duration::ZERO,
                    })
                })),
            ));
            let given = Instant::now();
            clock_set(given + ms(ago));
            assert!(slower.read(&offer(given)).is_some(), "{ago} ms");
            assert_eq!(
                model_waits.lock().unwrap().first().copied(),
                asked,
                "{ago} ms"
            );
            let late = u64::from(asked.is_none());
            assert_eq!(slower.counts.lock().unwrap().patches_late, late, "{ago} ms");
        }
        // pai-npu's `rate` on the gaze's mesh, counted as such, and one more
        // in a row than would open its breaker if it counted.
        let mut rated = clocked(Gazer::new(
            Box::new(|_, _| Err(Failure::Refused("rate".into()))),
            None,
        ));
        let times = u64::from(npu::BREAK_AFTER) + 1;
        for _ in 0..times {
            assert_eq!(read_fresh(&mut rated), None);
        }
        assert!(
            !rated.mesh_breaker.is_open(Instant::now()),
            "rate never opens it"
        );
        let counts = rated.counts.lock().unwrap();
        assert_eq!((counts.crops_unanswered, counts.crops_rate), (times, times));
        assert!(
            counts
                .line()
                .contains(&format!("{times} not answered ({times} over its budget)"))
        );
    }

    /// The look's minute report never waits for the gaze's thread: the
    /// counts' lock is not held through an ask, however long it takes.
    #[test]
    fn the_minute_report_never_waits_for_a_slow_ask() {
        let points = points();
        let mut worker = Worker::with(Gazer::new(
            Box::new(move |_, _| {
                std::thread::sleep(Duration::from_millis(400));
                Ok(MeshAnswer {
                    landmarks: points.clone(),
                    took: Duration::ZERO,
                })
            }),
            None,
        ))
        .unwrap();
        worker.offer(offer(Instant::now()));
        std::thread::sleep(Duration::from_millis(50));
        let began = Instant::now();
        let line = worker.report(Instant::now() + REPORT_EVERY);
        assert!(
            began.elapsed() < Duration::from_millis(50),
            "{:?}",
            began.elapsed()
        );
        assert!(line.is_some());
    }
}
