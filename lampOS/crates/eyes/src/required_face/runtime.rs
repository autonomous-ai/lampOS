//! Required-face runtime: bounded capture state, one off-thread gallery owner.
//!
//! Trial cues are challenge response observations, not spoof resistance. Whole
//! playback receipts come only from the trusted Voice player/controller adapter.
//! A queued Begin is AdmissionPending; admission is dated only by an actual
//! eligible camera observation. No timeout or unavailable measurement succeeds.

use super::{
    Camera, Candidate, Collector, CompleteGallery, Current, Error as CollectError, Look,
    Observation, Phase, PrintSample, PrintSource, Staged, trial,
};
use lamp_msgs::required_face::{
    Binding, Capture, Cue, CueTicket, Distance, Gate, Progress, Reply, WholePlayback, Yaw,
};

pub const ENVIRONMENT: &str = "LAMP_ONBOARDING_WALK_V2";
pub const TARGET_ANCHORS: usize = 9;
pub const STALL_US: u64 = 180_000_000;
/// Same acquisition-age ceiling as remember_speaker, not measured readiness.
pub const FRESH_FRAME_US: u64 = 1_200_000;
/// Frozen v2-gallery trial setting from First's #8971 read on 29 November.
/// This does not change the legacy reader or enrollment verification bars.
const RECOGNITION_LIKENESS: f32 = 0.395;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Notice,
    AwaitBegin,
    Front,
    Left,
    Right,
    Closer,
    Away,
    Back,
    Verify,
    Commit,
    Cancelled,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StallReason {
    Notice,
    CuePlayback,
    Camera,
    Geometry(trial::GeometryFailure),
    Pose,
    Distance,
    Print,
    Gallery,
    Capture,
    Storage,
}

/// No IDs, words, raw scores or pixels in these journal events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Admitted { at_us: u64 },
    Stalled { reason: StallReason },
    Failed { reason: StallReason },
    StagedTrialCue,
}

/// Two local size records per attempt, from accepted anchors only. No identity,
/// descriptor, image pixels or inferred physical distance is recorded.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SizeObservation {
    distance: Distance,
    native_eye_pixels: f32,
    captured_at_us: u64,
}

pub struct Session {
    binding: Binding,
    step: Step,
    target: usize,
    reserved_us: u64,
    began_us: Option<u64>,
    admitted_us: Option<u64>,
    last_progress_us: u64,
    last_capture: Capture,
    last_reason: StallReason,
    playback: [Option<WholePlayback>; 3],
    collector: Option<Collector>,
    verification_bank: Option<Vec<UnitPrint>>,
    seat_eye_pixels: Option<f32>,
    pending_sizes: [Option<SizeObservation>; 2],
    stage_anchors: usize,
    camera: Option<Camera>,
    candidate: Option<Candidate>,
    stalled: bool,
}

impl Session {
    pub fn new(binding: Binding, reserved_us: u64, target: usize) -> Result<Self, CollectError> {
        binding.validate().map_err(CollectError::Proof)?;
        if !(8..=10).contains(&target) {
            return Err(CollectError::AnchorLimit);
        }
        Ok(Self {
            binding,
            step: Step::Notice,
            target,
            reserved_us,
            began_us: None,
            admitted_us: None,
            last_progress_us: reserved_us,
            last_capture: Capture {
                sequence: 0,
                at_us: 0,
            },
            last_reason: StallReason::Notice,
            playback: [None; 3],
            collector: None,
            verification_bank: None,
            seat_eye_pixels: None,
            pending_sizes: [None; 2],
            stage_anchors: 0,
            camera: None,
            candidate: None,
            stalled: false,
        })
    }

    pub fn binding(&self) -> Binding {
        self.binding
    }

    fn use_existing_bank(&mut self, prints: &[UnitPrint]) -> Result<(), CollectError> {
        if self.step != Step::Notice || self.began_us.is_some() {
            return Err(CollectError::Phase);
        }
        if self.binding.verification_bank
            != Some(super::verification_bank_digest(
                self.binding.target,
                self.binding.identity_revision,
                prints,
            ))
            || if self.binding.identity_revision == 0 {
                !(1..=crate::who::MOST_PRINTS).contains(&prints.len())
            } else {
                !(8..=10).contains(&prints.len())
            }
        {
            return Err(CollectError::GalleryChanged);
        }
        self.verification_bank = Some(prints.to_vec());
        Ok(())
    }
    pub fn admitted_us(&self) -> Option<u64> {
        self.admitted_us
    }
    pub fn active(&self) -> bool {
        !matches!(self.step, Step::Commit | Step::Cancelled | Step::Failed)
    }

    fn cue(&self) -> Option<Cue> {
        match self.step {
            Step::Notice => Some(Cue::Notice),
            Step::Left | Step::Right => Some(Cue::Turn),
            Step::Closer => Some(Cue::Closer),
            _ => None,
        }
    }

    fn ticket(&self, cue: Cue) -> CueTicket {
        CueTicket {
            binding: self.binding,
            cue,
            sequence: cue.sequence(),
        }
    }

    pub fn reply(&self) -> Reply {
        if let Some(cue) = self.cue()
            && self.playback[usize::from(cue.sequence() - 1)].is_none()
        {
            return Reply::CueNeeded {
                ticket: self.ticket(cue),
            };
        }
        match self.step {
            Step::AwaitBegin => Reply::Absent {
                binding: self.binding,
            },
            Step::Cancelled => Reply::Cancelled {
                binding: self.binding,
            },
            Step::Failed => self.unavailable(lamp_msgs::required_face::Unavailable::Quality),
            _ => {
                let status = self
                    .collector
                    .as_ref()
                    .and_then(|c| c.resume(self.binding).ok());
                let phase = if self.admitted_us.is_none() {
                    Progress::AdmissionPending
                } else {
                    match self.step {
                        Step::Away | Step::Back => Progress::AwaitingLookBack,
                        Step::Verify => Progress::Verifying,
                        Step::Commit => Progress::CommitPending,
                        _ => Progress::Collecting,
                    }
                };
                Reply::Progress {
                    binding: self.binding,
                    phase,
                    anchors: status.map_or(0, |s| s.anchors as u8),
                    verified: status.map_or(0, |s| s.verified as u8),
                }
            }
        }
    }

    fn unavailable(&self, reason: lamp_msgs::required_face::Unavailable) -> Reply {
        Reply::Unavailable {
            attempt: self.binding.attempt,
            reason,
        }
    }

    pub fn cue_finished(
        &mut self,
        ticket: CueTicket,
        playback: WholePlayback,
        now_us: u64,
    ) -> Reply {
        if ticket.validate().is_err()
            || playback.validate().is_err()
            || ticket.binding != self.binding
        {
            return Reply::Conflict {
                attempt: self.binding.attempt,
            };
        }
        let index = usize::from(ticket.sequence - 1);
        if let Some(accepted) = self.playback[index] {
            return if accepted == playback {
                Reply::CueAccepted { ticket, playback }
            } else {
                Reply::Conflict {
                    attempt: self.binding.attempt,
                }
            };
        }
        let prior = self.playback.iter().flatten().last().copied();
        let reused = self.playback.iter().flatten().any(|p| {
            p.voice_boot == playback.voice_boot
                && p.turn == playback.turn
                && p.revision == playback.revision
        });
        if self.cue() != Some(ticket.cue)
            || playback.finished_us > now_us
            || playback.finished_us <= self.reserved_us.max(self.last_progress_us)
            || reused
            || prior.is_some_and(|p| {
                p.voice_boot != playback.voice_boot || p.finished_us >= playback.finished_us
            })
        {
            return Reply::Conflict {
                attempt: self.binding.attempt,
            };
        }
        self.playback[index] = Some(playback);
        self.last_progress_us = now_us;
        self.last_reason = StallReason::Camera;
        if ticket.cue == Cue::Notice {
            self.step = Step::AwaitBegin;
        }
        Reply::CueAccepted { ticket, playback }
    }

    pub fn begin(&mut self, binding: Binding, now_us: u64) -> Reply {
        if binding != self.binding {
            return Reply::Conflict {
                attempt: binding.attempt,
            };
        }
        if self.began_us.is_some() {
            return self.reply();
        }
        if self.step != Step::AwaitBegin {
            return self.reply();
        }
        if self.binding.verification_bank.is_some() && self.verification_bank.is_none() {
            return self.unavailable(lamp_msgs::required_face::Unavailable::Gallery);
        }
        self.began_us = Some(now_us);
        self.last_progress_us = now_us;
        self.last_reason = StallReason::Camera;
        self.step = Step::Front;
        self.reply()
    }

    pub fn cancel(&mut self) {
        if let Some(mut collector) = self.collector.take() {
            let _ = collector.cancel(self.binding);
        }
        self.verification_bank = None;
        self.pending_sizes = [None; 2];
        self.step = Step::Cancelled;
    }

    fn take_size_observations(&mut self) -> [Option<SizeObservation>; 2] {
        std::mem::take(&mut self.pending_sizes)
    }

    pub fn tick(&mut self, now_us: u64) -> Option<Event> {
        if self.active()
            && !self.stalled
            && now_us.saturating_sub(self.last_progress_us) >= STALL_US
        {
            self.stalled = true;
            self.cancel();
            self.step = Step::Failed;
            return Some(Event::Stalled {
                reason: self.last_reason,
            });
        }
        None
    }

    fn cue_ready(&self) -> bool {
        self.cue()
            .is_none_or(|cue| self.playback[usize::from(cue.sequence() - 1)].is_some())
    }

    fn wanted_yaw(&self, geometry: trial::Geometry) -> bool {
        match self.step {
            Step::Front | Step::Closer | Step::Back | Step::Verify => geometry.yaw == Yaw::Front,
            Step::Left => geometry.yaw == Yaw::Left,
            Step::Right => geometry.yaw == Yaw::Right,
            Step::Away => matches!(geometry.yaw, Yaw::Left | Yaw::Right),
            _ => false,
        }
    }

    /// Decide before inference. A false result cannot turn a held print into a
    /// sample. Away/back use geometry only; every admitted print is new.
    pub fn wants_print(&self, geometry: trial::Geometry, captured_us: u64) -> bool {
        self.cue_ready()
            && self.wanted_yaw(geometry)
            && matches!(
                self.step,
                Step::Front | Step::Left | Step::Right | Step::Closer | Step::Verify
            )
            && (self.step != Step::Closer
                || self
                    .seat_eye_pixels
                    .is_some_and(|seat| trial::is_closer(seat, geometry)))
            && self
                .collector
                .as_ref()
                .and_then(|c| {
                    c.verification
                        .last()
                        .map(|v| v.capture.at_us)
                        .or_else(|| c.anchors.last().map(|a| a.capture.at_us))
                })
                .is_none_or(|last| captured_us.saturating_sub(last) >= super::PRINT_INTERVAL_US)
    }

    /// One actual camera acquisition, after all slow work: recheck current
    /// binding/permission outside this call and use its original timestamp.
    /// Caller passes a freshly computed native-full-frame print or None.
    #[expect(
        clippy::too_many_arguments,
        reason = "Keep independent capture, geometry, print and authority inputs explicit at the validation boundary"
    )]
    pub fn observe(
        &mut self,
        current: Current,
        camera: Camera,
        candidate: Option<Candidate>,
        capture: Capture,
        geometry: Result<trial::Geometry, trial::GeometryFailure>,
        print: Option<&[f32]>,
        gallery: Option<&CompleteGallery<'_>>,
    ) -> Option<Event> {
        if !self.active() || self.began_us.is_none() {
            return None;
        }
        if current.binding != self.binding {
            return self.fail(StallReason::Capture);
        }
        if capture.sequence == 0
            || capture.sequence <= self.last_capture.sequence
            || capture.at_us <= self.last_capture.at_us
            || capture.at_us > current.now_us
            || capture.at_us <= current.fresh_after_us
            || capture.at_us <= self.began_us.unwrap_or(u64::MAX)
            || current.now_us - capture.at_us > FRESH_FRAME_US
        {
            self.last_reason = StallReason::Capture;
            return None;
        }
        self.last_capture = capture;
        if self.camera.is_some_and(|was| was != camera)
            || self.candidate.is_some_and(|was| candidate != Some(was))
        {
            return self.fail(StallReason::Capture);
        }
        if !self.cue_ready() {
            self.last_reason = StallReason::CuePlayback;
            return None;
        }
        let finished_us = self
            .playback
            .iter()
            .flatten()
            .last()
            .map_or(u64::MAX, |p| p.finished_us);
        if capture.at_us <= finished_us {
            self.last_reason = StallReason::Capture;
            return None;
        }
        let geometry = match geometry {
            Ok(g) => g,
            Err(reason) => {
                self.last_reason = StallReason::Geometry(reason);
                return None;
            }
        };
        if !self.wanted_yaw(geometry) {
            self.last_reason = StallReason::Pose;
            return None;
        }
        if self.step == Step::Closer
            && !self
                .seat_eye_pixels
                .is_some_and(|seat| trial::is_closer(seat, geometry))
        {
            self.last_reason = StallReason::Distance;
            return None;
        }
        let Some(candidate) = candidate else {
            self.last_reason = StallReason::Capture;
            return None;
        };
        let mut event = None;
        if self.collector.is_none() {
            let collector = Collector::new(
                self.binding,
                camera,
                candidate,
                Capture {
                    sequence: 0,
                    at_us: self.began_us.unwrap_or(0),
                },
                self.target,
            );
            let Ok(mut collector) = collector else {
                return self.fail(StallReason::Capture);
            };
            if self.binding.verification_bank.is_some()
                && self
                    .verification_bank
                    .as_deref()
                    .is_none_or(|prints| collector.use_existing_bank(prints).is_err())
            {
                return self.fail(StallReason::Gallery);
            }
            self.collector = Some(collector);
            self.camera = Some(camera);
            self.candidate = Some(candidate);
            self.admitted_us = Some(current.now_us);
            event = Some(Event::Admitted {
                at_us: current.now_us,
            });
        }
        let observation = Observation {
            camera,
            candidate: Some(candidate),
            capture,
            gate: Gate::TrialCueFitAlone,
        };
        let collector = self.collector.as_mut().expect("collector set above");
        match self.step {
            Step::Away | Step::Back => {
                let look = if self.step == Step::Away {
                    Look::Away
                } else {
                    Look::Back
                };
                if collector.observe_look(current, observation, look).is_err() {
                    return self.fail(StallReason::Capture);
                }
                self.step = if self.step == Step::Away {
                    Step::Back
                } else {
                    Step::Verify
                };
                self.last_progress_us = current.now_us;
            }
            Step::Front | Step::Left | Step::Right | Step::Closer => {
                let Some(values) = print else {
                    self.last_reason = StallReason::Print;
                    return event;
                };
                let distance = if self.step == Step::Front {
                    Distance::Seat
                } else {
                    // Closer was established by front-only size change before
                    // the one combined turn cue. Side IOD never establishes it.
                    Distance::Closer
                };
                match collector.push_anchor(
                    current,
                    observation,
                    Some(geometry.yaw),
                    Some(distance),
                    PrintSample {
                        capture,
                        source: PrintSource::Acquisition,
                        values,
                    },
                ) {
                    Ok(_) => {}
                    Err(CollectError::PrintSpacing) => return event,
                    Err(_) => return self.fail(StallReason::Print),
                }
                if self.seat_eye_pixels.is_none() {
                    self.seat_eye_pixels = Some(geometry.native_eye_pixels);
                    self.pending_sizes[0] = Some(SizeObservation {
                        distance: Distance::Seat,
                        native_eye_pixels: geometry.native_eye_pixels,
                        captured_at_us: capture.at_us,
                    });
                }
                if self.step == Step::Closer && self.stage_anchors == 0 {
                    self.pending_sizes[1] = Some(SizeObservation {
                        distance: Distance::Closer,
                        native_eye_pixels: geometry.native_eye_pixels,
                        captured_at_us: capture.at_us,
                    });
                }
                self.stage_anchors += 1;
                self.last_progress_us = current.now_us;
                let needed = if self.step == Step::Closer {
                    self.target - 6
                } else {
                    2
                };
                if self.stage_anchors == needed {
                    self.stage_anchors = 0;
                    self.step = match self.step {
                        Step::Front => Step::Closer,
                        Step::Left => Step::Right,
                        Step::Closer => Step::Left,
                        Step::Right => {
                            if collector.freeze_anchors(self.binding).is_err() {
                                return self.fail(StallReason::Capture);
                            }
                            Step::Away
                        }
                        _ => unreachable!(),
                    };
                }
            }
            Step::Verify => {
                let Some(values) = print else {
                    self.last_reason = StallReason::Print;
                    return event;
                };
                if gallery.is_none() {
                    self.last_reason = StallReason::Gallery;
                    return event;
                }
                match collector.verify(
                    current,
                    observation,
                    PrintSample {
                        capture,
                        source: PrintSource::Acquisition,
                        values,
                    },
                    gallery,
                ) {
                    Ok(status) if status.phase == Phase::Staged => {
                        self.step = Step::Commit;
                        event = Some(Event::StagedTrialCue);
                    }
                    Ok(_) => {}
                    Err(_) => return self.fail(StallReason::Print),
                }
                self.last_progress_us = current.now_us;
            }
            _ => {}
        }
        event
    }

    pub fn take_staged(&mut self) -> Option<Staged> {
        if self.step != Step::Commit {
            return None;
        }
        self.collector
            .as_mut()?
            .take_staged(self.binding)
            .ok()
            .flatten()
    }

    fn fail(&mut self, reason: StallReason) -> Option<Event> {
        self.cancel();
        self.step = Step::Failed;
        self.last_reason = reason;
        Some(Event::Failed { reason })
    }
}

use super::{KnownIdentity, UnitPrint, gallery};
use crate::{
    faces::Face,
    picture::{Frame, Picture},
    who::Recogniser,
};
use lamp_msgs::required_face::{Authority, KnownObservation, PersonId, Request, Unavailable};
use lamp_turn_owner::BootId;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    time::Duration,
};

const QUEUE: usize = 8;
type Permission = Arc<dyn Fn() -> Option<u64> + Send + Sync>;

struct Fence {
    generation: AtomicU64,
    exhausted: AtomicBool,
    blocked: AtomicBool,
    privacy_due: AtomicBool,
    last_hold: AtomicU64,
    write: Mutex<()>,
    permission: Permission,
}

impl Fence {
    fn advance_generation(&self) -> Option<u64> {
        self.blocked.store(true, Ordering::SeqCst);
        match self
            .generation
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_add(1))
        {
            Ok(before) => Some(before + 1),
            Err(_) => {
                self.exhausted.store(true, Ordering::SeqCst);
                None
            }
        }
    }

    fn observe_permission(&self) -> bool {
        let now = (self.permission)().unwrap_or(0);
        let before = self.last_hold.swap(now, Ordering::SeqCst);
        if before != 0 && before != now {
            self.blocked.store(true, Ordering::SeqCst);
            let _ = self.advance_generation();
            self.privacy_due.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    fn permit(
        &self,
        generation: u64,
        hold: Option<u64>,
        transition: bool,
    ) -> Option<MutexGuard<'_, ()>> {
        let guard = self.write.lock().ok()?;
        if self.exhausted.load(Ordering::SeqCst)
            || self.generation.load(Ordering::SeqCst) != generation
            || (!transition && self.blocked.load(Ordering::SeqCst))
            || hold.is_some_and(|expected| (self.permission)() != Some(expected))
        {
            return None;
        }
        Some(guard)
    }
}

struct PersonPrints {
    id: PersonId,
    name: Option<lamp_msgs::required_face::Name>,
    aliases: Vec<String>,
    anchor_count: usize,
    prints: Vec<UnitPrint>,
}

/// Immutable full v1-import + v2 gallery; never a filtered best-other list.
struct Snapshot {
    authority: Authority,
    revision: u64,
    people: Vec<PersonPrints>,
}

impl Snapshot {
    fn target_bank(&self, binding: Binding) -> Option<&[UnitPrint]> {
        if self.authority != binding.authority || self.revision != binding.gallery_revision {
            return None;
        }
        let person = self
            .people
            .iter()
            .find(|p| gallery::target_of(&p.id) == binding.target)?;
        let anchors = person.prints.get(..person.anchor_count)?;
        (binding.verification_bank
            == Some(super::verification_bank_digest(
                binding.target,
                binding.identity_revision,
                anchors,
            )))
        .then_some(anchors)
    }

    fn legacy_people_json(&self) -> serde_json::Value {
        // Legacy inventory has no anonymous identity slot. Typed recognition
        // retains the stable ID; never expose it as a fabricated display name.
        serde_json::json!({"people":self.people.iter().filter_map(|p| p.name.as_ref()).collect::<Vec<_>>()})
    }

    fn from_store(store: &gallery::Store) -> Option<Self> {
        if !store.is_ready() {
            return None;
        }
        let g = store.gallery();
        let people = g
            .people()
            .iter()
            .map(|person| {
                let prints = person
                    .anchors
                    .iter()
                    .map(Vec::as_slice)
                    .chain(person.spares.iter().map(|s| s.print.as_slice()))
                    .map(UnitPrint::from_slice)
                    .collect::<Result<Vec<_>, _>>()
                    .ok()?;
                Some(PersonPrints {
                    id: person.id.clone(),
                    name: person.display_name.clone(),
                    aliases: person.aliases.clone(),
                    anchor_count: person.anchors.len(),
                    prints,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            authority: g.authority(),
            revision: g.revision(),
            people,
        })
    }

    fn recognize(
        &self,
        print: &[f32],
        camera: Camera,
        capture: Capture,
        clock_id: &str,
    ) -> Option<KnownObservation> {
        let print = UnitPrint::from_slice(print).ok()?;
        let (person, _) = self
            .people
            .iter()
            .filter_map(|person| {
                let best = person
                    .prints
                    .iter()
                    .map(|kept| crate::who::likeness(kept.values(), print.values()))
                    .reduce(f32::max)?;
                (best.is_finite() && best >= RECOGNITION_LIKENESS).then_some((person, best))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(KnownObservation {
            person: person.id.clone(),
            display_name: person.name.clone(),
            clock_id: clock_id.to_owned(),
            camera_boot: camera.boot,
            camera_epoch: camera.epoch,
            capture,
        })
    }
}

enum WorkKind {
    Request(Request),
    Commit(Box<Staged>),
}
struct Work {
    id: u64,
    generation: u64,
    hold: Option<u64>,
    kind: WorkKind,
}
struct Finished {
    id: u64,
    generation: u64,
    reply: Reply,
    snapshot: Option<Arc<Snapshot>>,
}

/// Retained at admission, before the forget fences and drops the snapshot.
/// Only a matching durable completion can authorize Cloud's memory removal.
pub struct ForgetReply {
    person: PersonId,
    name_id_free: bool,
}

impl ForgetReply {
    pub fn finish(self, reply: Reply) -> serde_json::Value {
        match reply {
            Reply::Forgotten { person, .. } if person == self.person => {
                serde_json::json!({"forgot":true,"id":person,"name_id_free":self.name_id_free})
            }
            _ => serde_json::json!({"error":"required_face_forget_unavailable"}),
        }
    }
}

pub enum Dispatch {
    Immediate(Reply),
    Pending(u64),
}

/// This owner never waits for filesystem work. Main owns at most four pending
/// socket replies; this queue bounds all additional work, including a staged
/// commit. Revocation is an atomic fence, independent of queue availability.
pub struct Runtime {
    owner: BootId,
    fence: Arc<Fence>,
    send: SyncSender<Work>,
    finished: Receiver<Finished>,
    next: u64,
    snapshot: Option<Arc<Snapshot>>,
    snapshot_generation: u64,
    session: Option<Session>,
    receipt: Option<lamp_msgs::required_face::Receipt>,
    ids: crate::bus_out::Ids,
    tracker_camera: Option<Camera>,
    last_print_us: u64,
    pending_commit: Option<Staged>,
    commit_began_us: Option<u64>,
    commit_stall_said: bool,
    known: Option<KnownObservation>,
    known_candidate: Option<Candidate>,
    known_source: Option<(u64, u64)>,
    observed_generation: u64,
    observed_hold: Option<u64>,
    capture_after_us: u64,
}

fn random_boot() -> std::io::Result<BootId> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes)
        .map_err(|_| std::io::Error::other("required-face OS entropy unavailable"))?;
    BootId::new(bytes).map_err(|_| std::io::Error::other("zero required-face boot"))
}

impl Runtime {
    pub fn start(legacy: PathBuf, permission: Permission) -> std::io::Result<Self> {
        let owner = random_boot()?;
        let observed_hold = permission();
        let capture_after_us = lamp_ipc::monotonic_us();
        let fence = Arc::new(Fence {
            generation: AtomicU64::new(1),
            exhausted: AtomicBool::new(false),
            blocked: AtomicBool::new(true),
            privacy_due: AtomicBool::new(false),
            last_hold: AtomicU64::new(observed_hold.unwrap_or(0)),
            write: Mutex::new(()),
            permission,
        });
        let (send, receive) = mpsc::sync_channel(QUEUE);
        let (complete, finished) = mpsc::sync_channel(QUEUE);
        let writer_fence = Arc::clone(&fence);
        std::thread::Builder::new()
            .name("eyes-required-face".into())
            .spawn(move || {
                writer(legacy, owner, writer_fence, receive, complete);
            })?;
        Ok(Self {
            owner,
            fence,
            send,
            finished,
            next: 1,
            snapshot: None,
            snapshot_generation: 0,
            session: None,
            receipt: None,
            ids: crate::bus_out::Ids::default(),
            tracker_camera: None,
            last_print_us: 0,
            pending_commit: None,
            commit_began_us: None,
            commit_stall_said: false,
            known: None,
            known_candidate: None,
            known_source: None,
            observed_generation: 1,
            observed_hold,
            capture_after_us,
        })
    }

    fn current(&self) -> Option<&Arc<Snapshot>> {
        (!self.fence.exhausted.load(Ordering::SeqCst)
            && !self.fence.blocked.load(Ordering::SeqCst)
            && self.snapshot_generation == self.fence.generation.load(Ordering::SeqCst))
        .then_some(self.snapshot.as_ref())
        .flatten()
    }

    fn clear_frame_source(&mut self, now_us: u64) {
        self.capture_after_us = self.capture_after_us.max(now_us);
        self.ids = crate::bus_out::Ids::default();
        self.tracker_camera = None;
        self.last_print_us = 0;
        self.known = None;
        self.known_candidate = None;
        self.known_source = None;
    }

    fn revoke_capture(&mut self, now_us: u64) {
        if let Some(session) = self.session.as_mut() {
            session.cancel();
        }
        self.pending_commit = None;
        self.receipt = None;
        self.snapshot = None;
        self.clear_frame_source(now_us);
    }

    fn sync_frame_source(&mut self, now_us: u64) {
        let revoked = self.fence.observe_permission();
        let generation = self.fence.generation.load(Ordering::SeqCst);
        let hold = (self.fence.permission)();
        // The writer may have observed revocation first. Foreground lineage
        // must still advance even when observe_permission returns false here.
        if revoked
            || generation != self.observed_generation
            || (self.observed_hold.is_some() && self.observed_hold != hold)
        {
            self.revoke_capture(now_us);
        } else if self.observed_hold != hold {
            // A first grant cannot admit frames buffered before it. It does
            // not invalidate a durable gallery or a still-owed notice ticket.
            self.clear_frame_source(now_us);
        }
        self.observed_generation = generation;
        self.observed_hold = hold;
    }

    fn frame_source_current(&self, hold: u64) -> bool {
        self.current().is_some()
            && self.observed_generation == self.fence.generation.load(Ordering::SeqCst)
            && self.observed_hold == Some(hold)
            && (self.fence.permission)() == Some(hold)
    }

    fn capture_current(&self, capture: Capture, hold: u64, now_us: u64) -> bool {
        self.frame_source_current(hold)
            && capture.sequence != 0
            && capture.at_us > self.capture_after_us
            && capture.at_us <= now_us
            && now_us - capture.at_us <= FRESH_FRAME_US
    }

    fn finish_capture(&mut self, capture: Capture, hold: u64, now_us: u64) -> bool {
        self.sync_frame_source(now_us);
        if self.capture_current(capture, hold, now_us) {
            return true;
        }
        if self.frame_source_current(hold) {
            // Slow inference can make this capture stale without changing the
            // durable gallery. Discard the result and its capture attempt;
            // keeping the snapshot lets a later fresh look still recognize.
            if let Some(session) = self.session.as_mut() {
                session.cancel();
            }
            self.pending_commit = None;
            self.clear_frame_source(now_us);
        } else {
            self.revoke_capture(now_us);
        }
        false
    }

    /// The only valid foreground/file projection, tied to the generation and
    /// permission hold of its actual print. Regrant cannot revive an old one.
    pub fn project_known(&mut self, now_us: u64, camera_epoch: u64) -> Option<KnownObservation> {
        self.sync_frame_source(now_us);
        let valid = self.current().is_some()
            && self.known_source.is_some_and(|(generation, hold)| {
                generation == self.fence.generation.load(Ordering::SeqCst)
                    && (self.fence.permission)() == Some(hold)
            })
            && self.known.as_ref().is_some_and(|known| {
                known.camera_boot == self.owner
                    && known.camera_epoch == camera_epoch
                    && known.capture.sequence != 0
                    && known.capture.at_us > self.capture_after_us
                    && now_us >= known.capture.at_us
                    && now_us - known.capture.at_us <= FRESH_FRAME_US
            });
        if !valid {
            self.known = None;
            self.known_candidate = None;
            self.known_source = None;
        }
        self.known.clone()
    }

    /// Immediate memory fence on permission loss; durable authority advances
    /// off-thread.
    pub fn invalidate(&mut self) {
        self.fence.blocked.store(true, Ordering::SeqCst);
        let _ = self.fence.advance_generation();
        self.fence.privacy_due.store(true, Ordering::SeqCst);
        self.revoke_capture(lamp_ipc::monotonic_us());
    }

    pub fn poll(&mut self, now_us: u64) -> Vec<(u64, Reply)> {
        self.sync_frame_source(now_us);
        if self.current().is_none() && self.snapshot.is_some() {
            self.revoke_capture(now_us);
        }
        let mut replies = Vec::with_capacity(QUEUE);
        for _ in 0..QUEUE {
            let result = match self.finished.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            };
            let current = self.fence.generation.load(Ordering::SeqCst);
            if result.generation != current || self.fence.exhausted.load(Ordering::SeqCst) {
                if result.id != 0 {
                    replies.push((result.id, stale_reply(&result.reply)));
                }
                continue;
            }
            if let Some(snapshot) = result.snapshot {
                self.snapshot = Some(snapshot);
                self.snapshot_generation = result.generation;
            }
            match &result.reply {
                Reply::Reserved { binding } => {
                    if self
                        .session
                        .as_ref()
                        .is_none_or(|s| s.binding() != *binding)
                    {
                        self.session = Session::new(*binding, now_us, TARGET_ANCHORS)
                            .ok()
                            .and_then(|mut session| {
                                if binding.verification_bank.is_some() {
                                    let prints = self.current()?.target_bank(*binding)?;
                                    session.use_existing_bank(prints).ok()?;
                                }
                                Some(session)
                            });
                        self.receipt = None;
                    }
                }
                Reply::Verified { receipt } => {
                    self.receipt = Some((**receipt).clone());
                    self.commit_began_us = None;
                }
                Reply::Released { binding, .. } => {
                    if self
                        .session
                        .as_ref()
                        .is_some_and(|s| s.binding() == *binding)
                    {
                        self.session = None;
                    }
                    if self.receipt.as_ref().is_some_and(|r| r.binding == *binding) {
                        self.receipt = None;
                    }
                }
                _ => {}
            }
            if result.id != 0 {
                replies.push((result.id, result.reply));
            }
        }
        if let Some(event) = self.session.as_mut().and_then(|s| s.tick(now_us)) {
            eprintln!("lamp-eyes: required-face {event:?}");
        }
        if !self.commit_stall_said
            && self
                .commit_began_us
                .is_some_and(|at| now_us.saturating_sub(at) >= STALL_US)
        {
            self.commit_stall_said = true;
            eprintln!(
                "lamp-eyes: required-face {:?}",
                Event::Stalled {
                    reason: StallReason::Storage
                }
            );
        }
        self.offer_commit(now_us);
        replies
    }

    pub fn active(&self) -> bool {
        self.session.as_ref().is_some_and(Session::active)
    }

    pub fn dispatch(&mut self, request: Request, now_us: u64) -> Dispatch {
        self.sync_frame_source(now_us);
        if request.validate().is_err() {
            return Dispatch::Immediate(unavailable_request(&request, Unavailable::Unsupported));
        }
        if let Request::State = request {
            return Dispatch::Immediate(self.current().map_or(
                Reply::StateUnavailable {
                    reason: Unavailable::Storage,
                },
                |s| Reply::Authority {
                    authority: s.authority,
                },
            ));
        }
        // This read grants no capture and is independent of old enrollment
        // authority and the foreground recognition snapshot.
        if matches!(request, Request::InspectTarget { .. }) {
            return self.queue(request);
        }
        let Some(snapshot) = self.current().cloned() else {
            // Reconcile an original exact-binding commit while publication is
            // held. Only the writer can decide whether its authority/digests
            // still match; this grants neither capture nor a new reservation.
            if matches!(request, Request::Query { .. } | Request::Release { .. })
                && !self.fence.exhausted.load(Ordering::SeqCst)
            {
                return self.queue(request);
            }
            return Dispatch::Immediate(unavailable_request(&request, Unavailable::Authority));
        };
        let authority = match &request {
            Request::Reserve { authority, .. } | Request::Forget { authority, .. } => *authority,
            Request::Begin { binding }
            | Request::Query { binding }
            | Request::Cancel { binding }
            | Request::Release { binding, .. } => binding.authority,
            Request::CueFinished { ticket, .. } => ticket.binding.authority,
            Request::State | Request::InspectTarget { .. } => unreachable!(),
        };
        if authority != snapshot.authority {
            return Dispatch::Immediate(unavailable_request(&request, Unavailable::Authority));
        }
        match &request {
            Request::Begin { binding } => {
                if (self.fence.permission)().is_none() {
                    return Dispatch::Immediate(unavailable_request(&request, Unavailable::Camera));
                }
                if let Some(receipt) = self.receipt.as_ref().filter(|r| r.binding == *binding) {
                    return Dispatch::Immediate(Reply::Verified {
                        receipt: Box::new(receipt.clone()),
                    });
                }
                return Dispatch::Immediate(
                    self.session
                        .as_mut()
                        .filter(|s| s.binding() == *binding)
                        .map_or(
                            Reply::Conflict {
                                attempt: binding.attempt,
                            },
                            |s| s.begin(*binding, now_us),
                        ),
                );
            }
            Request::CueFinished { ticket, playback } => {
                return Dispatch::Immediate(
                    self.session
                        .as_mut()
                        .filter(|s| s.binding() == ticket.binding)
                        .map_or(
                            Reply::Conflict {
                                attempt: ticket.binding.attempt,
                            },
                            |s| s.cue_finished(*ticket, *playback, now_us),
                        ),
                );
            }
            Request::Query { binding } => {
                if let Some(receipt) = self.receipt.as_ref().filter(|r| r.binding == *binding) {
                    return Dispatch::Immediate(Reply::Verified {
                        receipt: Box::new(receipt.clone()),
                    });
                }
                if let Some(session) = self.session.as_ref().filter(|s| s.binding() == *binding)
                    && !matches!(session.step, Step::Commit | Step::Cancelled)
                {
                    return Dispatch::Immediate(session.reply());
                }
            }
            Request::Cancel { binding } => {
                if let Some(session) = self.session.as_mut().filter(|s| s.binding() == *binding) {
                    session.cancel();
                }
                self.pending_commit = None;
                // A cancel fences queued/in-flight work before its final
                // permit. A write already holding that permit precedes cancel.
                self.fence.blocked.store(true, Ordering::SeqCst);
                let _ = self.fence.advance_generation();
                self.revoke_capture(now_us);
            }
            Request::Forget { .. } => {
                // Clear every foreground descriptor/capture copy before enqueue.
                self.fence.blocked.store(true, Ordering::SeqCst);
                let _ = self.fence.advance_generation();
                self.revoke_capture(now_us);
            }
            _ => {}
        }
        self.queue(request)
    }

    fn queue(&mut self, request: Request) -> Dispatch {
        let id = self.next;
        let Some(next) = self.next.checked_add(1) else {
            return Dispatch::Immediate(unavailable_request(&request, Unavailable::Busy));
        };
        self.next = next;
        let generation = self.fence.generation.load(Ordering::SeqCst);
        let fallback = unavailable_request(&request, Unavailable::Busy);
        match self.send.try_send(Work {
            id,
            generation,
            hold: None,
            kind: WorkKind::Request(request),
        }) {
            Ok(()) => Dispatch::Pending(id),
            Err(_) => {
                if self.fence.blocked.load(Ordering::SeqCst) {
                    self.fence.privacy_due.store(true, Ordering::SeqCst);
                }
                Dispatch::Immediate(fallback)
            }
        }
    }

    /// Exact unique local name or stable ID, never a fabricated anonymous name.
    pub fn person_for_forget(&self, name_or_id: &str) -> Option<(PersonId, Authority)> {
        let snapshot = self.current()?;
        let mut matched = snapshot.people.iter().filter(|p| {
            p.id.as_str() == name_or_id
                || p.name
                    .as_ref()
                    .is_some_and(|n| crate::who::same_name(n.as_str(), name_or_id))
        });
        let person = matched.next()?;
        if matched.next().is_some() {
            return None;
        }
        Some((person.id.clone(), snapshot.authority))
    }

    /// App erasure uses the same typed writer and revocation fence as Voice.
    /// It needs a healthy identity inventory, but never a face or camera grant.
    /// Missing is distinct from unavailable/ambiguous, for Cloud's memory retry.
    pub fn forget_named(
        &mut self,
        name_or_id: &str,
        now_us: u64,
    ) -> Result<(Dispatch, ForgetReply), serde_json::Value> {
        self.sync_frame_source(now_us);
        let snapshot = self
            .current()
            .ok_or_else(|| serde_json::json!({"error":"required_face_unavailable"}))?;
        let mut matches = snapshot.people.iter().filter(|p| {
            p.id.as_str() == name_or_id
                || p.name
                    .as_ref()
                    .is_some_and(|n| crate::who::same_name(n.as_str(), name_or_id))
                || p.aliases
                    .iter()
                    .any(|n| crate::who::same_name(n, name_or_id))
        });
        let person = matches.next();
        if matches.next().is_some() {
            return Err(serde_json::json!({"error":"ambiguous"}));
        }
        let by_name = lamp_msgs::known::person_id(name_or_id);
        let free = !snapshot
            .people
            .iter()
            .any(|other| other.id.as_str() == by_name && person.is_none_or(|p| p.id != other.id));
        let Some(person) = person else {
            return Err(serde_json::json!({"forgot":false,"name_id_free":free}));
        };
        let metadata = ForgetReply {
            person: person.id.clone(),
            name_id_free: free,
        };
        let request = Request::Forget {
            person: person.id.clone(),
            authority: snapshot.authority,
        };
        Ok((self.dispatch(request, now_us), metadata))
    }

    pub fn people_json(&self) -> serde_json::Value {
        match self.current() {
            None => serde_json::json!({"error":"required_face_unavailable"}),
            Some(snapshot) => snapshot.legacy_people_json(),
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "The native frame, original capture stamp and permission hold have independent provenance"
    )]
    pub fn frame(
        &mut self,
        faces: &[Face],
        picture: &Picture,
        native: Option<&Frame>,
        epoch: u64,
        capture: Capture,
        frame_hold: Option<u64>,
        recogniser: &Recogniser,
    ) -> Option<KnownObservation> {
        let now_us = lamp_ipc::monotonic_us();
        self.sync_frame_source(now_us);
        let snapshot = self.current()?.clone();
        let hold = frame_hold?;
        if !self.capture_current(capture, hold, now_us) {
            return None;
        }
        let camera = Camera {
            boot: self.owner,
            epoch,
        };
        if self.tracker_camera != Some(camera) {
            self.ids = crate::bus_out::Ids::default();
            self.tracker_camera = Some(camera);
        }
        let boxes: Vec<_> = faces
            .iter()
            .map(|f| crate::bus_out::edges(f, picture.filled))
            .collect();
        let numbers = self.ids.of(&boxes, capture.at_us);
        let candidate = if numbers.len() == 1 {
            Some(Candidate {
                boot: self.owner,
                number: u64::from(numbers[0]),
            })
        } else {
            None
        };
        let geometry = trial::measure(faces, picture, native);
        let capture_due = geometry.is_ok_and(|g| {
            self.session
                .as_ref()
                .is_some_and(|s| s.wants_print(g, capture.at_us))
        });
        let recognize_due = !snapshot.people.is_empty()
            && self
                .session
                .as_ref()
                .is_none_or(|s| s.began_us.is_some() && s.cue_ready())
            && geometry.is_ok()
            && capture.at_us.saturating_sub(self.last_print_us) >= super::PRINT_INTERVAL_US;
        let print = if capture_due || recognize_due {
            self.last_print_us = capture.at_us;
            native
                .and_then(|frame| {
                    faces
                        .first()
                        .and_then(|face| crate::who::align_full(frame, &face.marks))
                })
                .and_then(|aligned| recogniser.print(&aligned).ok())
        } else {
            None
        };
        let now_us = lamp_ipc::monotonic_us();
        if !self.finish_capture(capture, hold, now_us) {
            return None;
        }
        let identities: Vec<_> = snapshot
            .people
            .iter()
            .map(|p| KnownIdentity {
                target: gallery::target_of(&p.id),
                prints: &p.prints,
            })
            .collect();
        let gallery = CompleteGallery::from_complete_snapshot(snapshot.revision, &identities).ok();
        if let Some(session) = self.session.as_mut() {
            let current = Current {
                binding: session.binding(),
                now_us,
                fresh_after_us: self
                    .capture_after_us
                    .max(now_us.saturating_sub(FRESH_FRAME_US).saturating_sub(1)),
            };
            if let Some(event) = session.observe(
                current,
                camera,
                candidate,
                capture,
                geometry,
                print.as_deref(),
                gallery.as_ref(),
            ) {
                eprintln!("lamp-eyes: required-face {event:?}");
            }
            for size in session.take_size_observations().into_iter().flatten() {
                // Geometry already qualified this same decoded native frame.
                if let Some(native) = native {
                    eprintln!(
                        "lamp-eyes: required-face size stage={:?} native_eye_pixels={:.3} capture_us={} native={}x{}",
                        size.distance,
                        size.native_eye_pixels,
                        size.captured_at_us,
                        native.width,
                        native.height,
                    );
                }
            }
            if let Some(staged) = session.take_staged() {
                self.pending_commit = Some(staged);
            }
        }
        self.offer_commit(now_us);
        if let Some(print) = print.as_deref() {
            self.known = lamp_bus::kernel_boot_id()
                .and_then(|clock| snapshot.recognize(print, camera, capture, clock));
            self.known_candidate = candidate;
            self.known_source = self
                .known
                .as_ref()
                .map(|_| (self.snapshot_generation, hold));
        } else if geometry.is_err() || candidate != self.known_candidate {
            self.known = None;
            self.known_candidate = None;
            self.known_source = None;
        }
        self.project_known(now_us, epoch)
    }

    fn offer_commit(&mut self, now_us: u64) {
        let Some(staged) = self.pending_commit.take() else {
            return;
        };
        let Some(hold) = (self.fence.permission)() else {
            return;
        };
        if self.current().is_none() {
            return;
        }
        let work = Work {
            id: 0,
            generation: self.fence.generation.load(Ordering::SeqCst),
            hold: Some(hold),
            kind: WorkKind::Commit(Box::new(staged)),
        };
        match self.send.try_send(work) {
            Ok(()) => {
                self.commit_began_us = Some(now_us);
                self.commit_stall_said = false;
            }
            Err(mpsc::TrySendError::Full(Work {
                kind: WorkKind::Commit(staged),
                ..
            })) => self.pending_commit = Some(*staged),
            Err(_) => {}
        }
    }
}

pub fn unavailable_request(request: &Request, reason: Unavailable) -> Reply {
    let attempt = match request {
        Request::State => return Reply::StateUnavailable { reason },
        Request::InspectTarget { query, .. } => {
            return Reply::TargetUnavailable {
                query: *query,
                reason,
            };
        }
        Request::Forget { person, .. } => {
            return Reply::ForgetUnavailable {
                person: person.clone(),
                reason,
            };
        }
        Request::Reserve { attempt, .. } => *attempt,
        Request::Begin { binding }
        | Request::Query { binding }
        | Request::Cancel { binding }
        | Request::Release { binding, .. } => binding.attempt,
        Request::CueFinished { ticket, .. } => ticket.binding.attempt,
    };
    Reply::Unavailable { attempt, reason }
}

fn stale_reply(reply: &Reply) -> Reply {
    match reply {
        Reply::TargetState { query, .. } | Reply::TargetUnavailable { query, .. } => {
            Reply::TargetUnavailable {
                query: *query,
                reason: Unavailable::Authority,
            }
        }
        Reply::Reserved { binding }
        | Reply::Absent { binding }
        | Reply::Cancelled { binding }
        | Reply::Released { binding, .. }
        | Reply::Progress { binding, .. } => Reply::Unavailable {
            attempt: binding.attempt,
            reason: Unavailable::Authority,
        },
        Reply::Verified { receipt } => Reply::Unavailable {
            attempt: receipt.binding.attempt,
            reason: Unavailable::Authority,
        },
        Reply::CueNeeded { ticket } | Reply::CueAccepted { ticket, .. } => Reply::Unavailable {
            attempt: ticket.binding.attempt,
            reason: Unavailable::Authority,
        },
        Reply::Unavailable { attempt, .. } | Reply::Conflict { attempt } => Reply::Unavailable {
            attempt: *attempt,
            reason: Unavailable::Authority,
        },
        Reply::Forgotten { person, .. } | Reply::ForgetUnavailable { person, .. } => {
            Reply::ForgetUnavailable {
                person: person.clone(),
                reason: Unavailable::Authority,
            }
        }
        _ => Reply::StateUnavailable {
            reason: Unavailable::Authority,
        },
    }
}

fn query_reply(binding: Binding, query: gallery::Query) -> Reply {
    match query {
        gallery::Query::Reserved(binding) => Reply::Reserved { binding },
        gallery::Query::Verified(receipt) => Reply::Verified { receipt },
        gallery::Query::Absent => Reply::Absent { binding },
        gallery::Query::Cancelled => Reply::Cancelled { binding },
    }
}

/// One exact staged job remains owned here through uncertainty. Receipt entropy
/// is generated once, retained, and never changed by a query retry.
struct PendingCommit {
    staged: Box<Staged>,
    receipt_id: Option<BootId>,
    generation: u64,
    hold: Option<u64>,
}

fn commit_retained(
    store: &mut gallery::Store,
    pending: &mut Option<PendingCommit>,
    fence: &Fence,
    generation: u64,
    recovery: bool,
) -> Result<Reply, gallery::Error> {
    let work = pending.as_mut().ok_or(gallery::Error::Invalid)?;
    if work.generation != generation {
        return Err(gallery::Error::Authority);
    }
    let receipt_id = match work.receipt_id {
        Some(id) => id,
        None => {
            let id = random_boot().map_err(|_| gallery::Error::Read)?;
            work.receipt_id = Some(id);
            id
        }
    };
    let authority = work.staged.proof().binding.authority;
    let receipt = store.commit_with_fence(&work.staged, receipt_id, authority, || {
        fence.permit(generation, work.hold, recovery)
    })?;
    *pending = None;
    Ok(Reply::Verified {
        receipt: Box::new(receipt),
    })
}

fn recover_query(
    store: &mut gallery::Store,
    pending: &mut Option<PendingCommit>,
    fence: &Fence,
    generation: u64,
    binding: Binding,
    authority_pending: bool,
) -> Result<Reply, gallery::Error> {
    // A failed startup/privacy/reset/forget transition cannot recover by
    // republishing its old pair. Only a fresh loaded authority advance may.
    if authority_pending || store.gallery().authority() != binding.authority {
        return Err(gallery::Error::Authority);
    }
    if !store.is_ready() {
        store.reconcile_with_fence(binding.authority, || fence.permit(generation, None, true))?;
    }
    let query = store.query(binding, binding.authority)?;
    let same = pending
        .as_ref()
        .is_some_and(|p| p.staged.proof().binding == binding);
    match query {
        gallery::Query::Verified(receipt) => {
            if same {
                *pending = None;
            }
            Ok(Reply::Verified { receipt })
        }
        gallery::Query::Reserved(_) if same => {
            commit_retained(store, pending, fence, generation, true)
        }
        other => Ok(query_reply(binding, other)),
    }
}

fn writer(
    legacy: PathBuf,
    owner: BootId,
    fence: Arc<Fence>,
    receive: Receiver<Work>,
    complete: SyncSender<Finished>,
) {
    let mut store = gallery::Store::open(
        legacy.clone(),
        Authority {
            privacy_epoch: 0,
            reset_generation: 0,
        },
        owner,
    )
    .ok();
    let generation = fence.generation.load(Ordering::SeqCst);
    let startup = store.as_mut().and_then(|s| {
        s.advance_authority_with_fence(owner, gallery::AuthorityCause::Restart, || {
            fence.permit(generation, None, true)
        })
        .ok()
    });
    let mut authority_pending = startup.is_none();
    let mut pending_commit: Option<PendingCommit> = None;
    publish(
        &complete,
        &fence,
        &store,
        0,
        generation,
        startup.map_or(
            Reply::StateUnavailable {
                reason: Unavailable::Storage,
            },
            |authority| Reply::Authority { authority },
        ),
    );
    loop {
        fence.observe_permission();
        if fence.privacy_due.swap(false, Ordering::SeqCst) {
            pending_commit = None;
            let generation = fence.generation.load(Ordering::SeqCst);
            if store.as_ref().is_none_or(|s| !s.is_ready()) {
                store = gallery::Store::open(
                    legacy.clone(),
                    Authority {
                        privacy_epoch: 0,
                        reset_generation: 0,
                    },
                    owner,
                )
                .ok();
            }
            let result = store.as_mut().and_then(|s| {
                s.advance_authority_with_fence(owner, gallery::AuthorityCause::Privacy, || {
                    fence.permit(generation, None, true)
                })
                .ok()
            });
            authority_pending = result.is_none();
            publish(
                &complete,
                &fence,
                &store,
                0,
                generation,
                result.map_or(
                    Reply::StateUnavailable {
                        reason: Unavailable::Storage,
                    },
                    |authority| Reply::Authority { authority },
                ),
            );
        }
        let work = match receive.recv_timeout(Duration::from_millis(50)) {
            Ok(work) => work,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let Work {
            id,
            generation,
            hold,
            kind,
        } = work;
        if generation != fence.generation.load(Ordering::SeqCst)
            || fence.exhausted.load(Ordering::SeqCst)
        {
            let reply = match &kind {
                WorkKind::Request(request) => unavailable_request(request, Unavailable::Authority),
                WorkKind::Commit(staged) => Reply::Unavailable {
                    attempt: staged.proof().binding.attempt,
                    reason: Unavailable::Authority,
                },
            };
            let _ = complete.send(Finished {
                id,
                generation,
                reply,
                snapshot: None,
            });
            continue;
        }
        let Some(current_store) = store.as_mut() else {
            let reply = match &kind {
                WorkKind::Request(request) => unavailable_request(request, Unavailable::Storage),
                WorkKind::Commit(staged) => Reply::Unavailable {
                    attempt: staged.proof().binding.attempt,
                    reason: Unavailable::Storage,
                },
            };
            let _ = complete.send(Finished {
                id,
                generation,
                reply,
                snapshot: None,
            });
            continue;
        };
        let current = current_store.gallery().authority();
        let reply = match kind {
            WorkKind::Request(request) => {
                let result = match &request {
                    Request::InspectTarget { query, target } => {
                        if authority_pending {
                            Err(gallery::Error::Authority)
                        } else {
                            current_store.inspect_target(*target, current).and_then(
                                |(revision, present)| {
                                    // Filesystem inspection stays off the foreground
                                    // lock; take a fresh generation permit afterward.
                                    let _permit = fence
                                        .permit(generation, None, false)
                                        .ok_or(gallery::Error::Authority)?;
                                    Ok(Reply::TargetState {
                                        query: *query,
                                        target: *target,
                                        authority: current,
                                        revision,
                                        present,
                                    })
                                },
                            )
                        }
                    }
                    Request::Reserve { .. } => random_boot()
                        .map_err(|_| gallery::Error::Read)
                        .and_then(|entropy| {
                            let unix_s = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map_or(0, |d| d.as_secs());
                            current_store
                                .reserve_with_fence(&request, entropy, unix_s, current, || {
                                    fence.permit(generation, None, false)
                                })
                                .map(|binding| Reply::Reserved { binding })
                        }),
                    Request::Query { binding } => recover_query(
                        current_store,
                        &mut pending_commit,
                        &fence,
                        generation,
                        *binding,
                        authority_pending,
                    ),
                    Request::Release { binding, receipt } => {
                        if authority_pending || current != binding.authority {
                            Err(gallery::Error::Authority)
                        } else {
                            let reconciled = if current_store.is_ready() {
                                Ok(())
                            } else {
                                current_store.reconcile_with_fence(current, || {
                                    fence.permit(generation, None, true)
                                })
                            };
                            reconciled
                                .and_then(|()| {
                                    current_store.release_exact_with_fence(
                                        *binding,
                                        *receipt,
                                        current,
                                        || fence.permit(generation, None, true),
                                    )
                                })
                                .map(|()| Reply::Released {
                                    binding: *binding,
                                    receipt: *receipt,
                                })
                        }
                    }
                    Request::Cancel { binding } => {
                        pending_commit = None;
                        current_store
                            .cancel_with_fence(*binding, current, || {
                                fence.permit(generation, None, true)
                            })
                            .map(|q| query_reply(*binding, q))
                    }
                    Request::Forget { person, authority } => {
                        pending_commit = None;
                        let result = current_store.forget_v2_with_fence(person, *authority, || {
                            fence.permit(generation, None, true)
                        });
                        if !current_store.is_ready() {
                            authority_pending = true;
                        }
                        result.map(|authority| Reply::Forgotten {
                            person: person.clone(),
                            authority,
                        })
                    }
                    _ => Err(gallery::Error::Invalid),
                };
                result.unwrap_or_else(|error| {
                    unavailable_request(
                        &request,
                        match error {
                            gallery::Error::Authority => Unavailable::Authority,
                            gallery::Error::Busy => Unavailable::Busy,
                            _ => Unavailable::Storage,
                        },
                    )
                })
            }
            WorkKind::Commit(staged) => {
                let binding = staged.proof().binding;
                if pending_commit.is_none() {
                    pending_commit = Some(PendingCommit {
                        staged,
                        receipt_id: None,
                        generation,
                        hold,
                    });
                }
                let result = if pending_commit
                    .as_ref()
                    .is_some_and(|p| p.staged.proof().binding == binding)
                    && !authority_pending
                {
                    commit_retained(
                        current_store,
                        &mut pending_commit,
                        &fence,
                        generation,
                        false,
                    )
                } else {
                    Err(gallery::Error::Conflict)
                };
                result.map_or(
                    Reply::Unavailable {
                        attempt: binding.attempt,
                        reason: Unavailable::Storage,
                    },
                    |reply| reply,
                )
            }
        };
        publish(&complete, &fence, &store, id, generation, reply);
    }
}

fn publish(
    complete: &SyncSender<Finished>,
    fence: &Fence,
    store: &Option<gallery::Store>,
    id: u64,
    generation: u64,
    reply: Reply,
) {
    let success = !matches!(
        reply,
        Reply::Unavailable { .. }
            | Reply::StateUnavailable { .. }
            | Reply::ForgetUnavailable { .. }
            | Reply::TargetUnavailable { .. }
            | Reply::Conflict { .. }
    );
    let snapshot = success
        .then(|| store.as_ref().and_then(Snapshot::from_store).map(Arc::new))
        .flatten();
    if store.as_ref().is_none_or(|s| !s.is_ready()) {
        fence.blocked.store(true, Ordering::SeqCst);
    }
    if snapshot.is_some()
        && generation == fence.generation.load(Ordering::SeqCst)
        && !fence.exhausted.load(Ordering::SeqCst)
    {
        fence.blocked.store(false, Ordering::SeqCst);
    }
    let _ = complete.send(Finished {
        id,
        generation,
        reply,
        snapshot,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_msgs::required_face::{Attempt, RECIPE_VERSION};

    fn boot(value: u8) -> BootId {
        BootId::new([value; 16]).unwrap()
    }
    fn binding() -> Binding {
        Binding {
            attempt: Attempt {
                boot: boot(1),
                number: 1,
            },
            authority: Authority {
                privacy_epoch: 2,
                reset_generation: 3,
            },
            target: [4; 32],
            gallery_revision: 5,
            identity_revision: 6,
            recipe: RECIPE_VERSION,
            verification_bank: None,
        }
    }
    fn session(count: usize) -> Session {
        Session::new(binding(), 0, count).unwrap()
    }
    fn camera() -> Camera {
        Camera {
            boot: boot(7),
            epoch: 8,
        }
    }
    fn candidate() -> Candidate {
        Candidate {
            boot: boot(7),
            number: 1,
        }
    }
    fn unit(first: f32) -> [f32; 128] {
        let mut print = [0.0; 128];
        print[0] = first;
        print[1] = (1.0 - first * first).sqrt();
        print
    }
    fn geometry(yaw: Yaw, eyes: f32) -> trial::Geometry {
        trial::Geometry {
            native_eye_pixels: eyes,
            signed_yaw_deg: match yaw {
                Yaw::Front => 0.0,
                Yaw::Left => -25.0,
                Yaw::Right => 25.0,
            },
            yaw,
        }
    }
    fn finish(session: &mut Session, cue: Cue, at_us: u64) -> WholePlayback {
        let ticket = CueTicket {
            binding: session.binding(),
            cue,
            sequence: cue.sequence(),
        };
        let playback = WholePlayback {
            voice_boot: boot(9),
            turn: u64::from(cue.sequence()),
            revision: 10,
            finished_us: at_us,
        };
        assert_eq!(
            session.cue_finished(ticket, playback, at_us),
            Reply::CueAccepted { ticket, playback }
        );
        playback
    }
    fn offer(
        session: &mut Session,
        sequence: u64,
        yaw: Yaw,
        eyes: f32,
        print: Option<&[f32]>,
    ) -> Option<Event> {
        let capture = Capture {
            sequence,
            at_us: sequence * 500_000,
        };
        let current = Current {
            binding: session.binding(),
            now_us: capture.at_us + 1,
            fresh_after_us: capture.at_us - 1,
        };
        let gallery =
            CompleteGallery::from_complete_snapshot(session.binding().gallery_revision, &[])
                .unwrap();
        session.observe(
            current,
            camera(),
            Some(candidate()),
            capture,
            Ok(geometry(yaw, eyes)),
            print,
            Some(&gallery),
        )
    }
    fn through_anchors(count: usize) -> (Session, u64) {
        through_anchors_for(session(count), count, unit(1.0))
    }
    fn through_anchors_for(mut s: Session, count: usize, print: [f32; 128]) -> (Session, u64) {
        finish(&mut s, Cue::Notice, 1000);
        s.begin(s.binding(), 1001);
        offer(&mut s, 1, Yaw::Front, 50.0, Some(&print));
        offer(&mut s, 2, Yaw::Front, 50.0, Some(&print));
        assert_eq!(s.cue(), Some(Cue::Closer));
        finish(&mut s, Cue::Closer, 1_000_010);
        let close_count = count as u64 - 6;
        for sequence in 3..3 + close_count {
            offer(&mut s, sequence, Yaw::Front, 70.0, Some(&print));
        }
        let left = 3 + close_count;
        assert_eq!(s.cue(), Some(Cue::Turn));
        finish(&mut s, Cue::Turn, (left - 1) * 500_000 + 10);
        offer(&mut s, left, Yaw::Left, 63.0, Some(&print));
        offer(&mut s, left + 1, Yaw::Left, 63.0, Some(&print));
        offer(&mut s, left + 2, Yaw::Right, 63.0, Some(&print));
        offer(&mut s, left + 3, Yaw::Right, 63.0, Some(&print));
        assert_eq!(s.step, Step::Away);
        (s, left + 4)
    }

    #[test]
    fn complete_recipe_has_only_three_spoken_cues_and_actual_observed_return() {
        for count in 8..=10 {
            let (mut s, sequence) = through_anchors(count);
            let print = unit(1.0);
            assert_eq!(s.cue(), None);
            // Front first cannot substitute for the fresh away observation.
            offer(&mut s, sequence, Yaw::Front, 70.0, None);
            assert_eq!(s.step, Step::Away);
            offer(&mut s, sequence + 1, Yaw::Right, 63.0, None);
            assert_eq!(s.step, Step::Back);
            assert_eq!(s.cue(), None);
            offer(&mut s, sequence + 2, Yaw::Front, 70.0, None);
            assert_eq!(s.step, Step::Verify);
            for n in sequence + 3..sequence + 6 {
                offer(&mut s, n, Yaw::Front, 70.0, Some(&print));
            }
            let staged = s.take_staged().unwrap();
            assert_eq!(staged.anchors().len(), count);
            assert_eq!(
                lamp_msgs::required_face::validate_proof(staged.proof(), &binding()),
                Ok(())
            );
            assert!(
                staged
                    .proof()
                    .anchors
                    .iter()
                    .all(|a| a.gate == Gate::TrialCueFitAlone)
            );
            assert!(s.take_staged().is_none());
        }
    }

    #[test]
    fn whole_notice_ack_precedes_begin_and_queued_begin_is_not_admission() {
        let mut s = session(9);
        let print = unit(1.0);
        assert!(matches!(s.begin(binding(), 1), Reply::CueNeeded { .. }));
        assert_eq!(offer(&mut s, 1, Yaw::Front, 50.0, Some(&print)), None);
        assert!(s.collector.is_none());
        let playback = finish(&mut s, Cue::Notice, 1000);
        let ticket = s.ticket(Cue::Notice);
        assert!(matches!(s.reply(), Reply::Absent { .. }));
        assert!(matches!(
            s.begin(binding(), 1001),
            Reply::Progress {
                phase: Progress::AdmissionPending,
                anchors: 0,
                verified: 0,
                ..
            }
        ));
        assert_eq!(s.admitted_us(), None);
        assert!(matches!(
            offer(&mut s, 1, Yaw::Front, 50.0, Some(&print)),
            Some(Event::Admitted { at_us: 500_001 })
        ));
        assert_eq!(s.admitted_us(), Some(500_001));
        assert_eq!(
            s.cue_finished(ticket, playback, 600_000),
            Reply::CueAccepted { ticket, playback }
        );
        s.begin(binding(), 600_001);
        assert_eq!(
            s.collector
                .as_ref()
                .unwrap()
                .resume(binding())
                .unwrap()
                .anchors,
            1
        );
        let changed = WholePlayback {
            turn: 99,
            ..playback
        };
        assert!(matches!(
            s.cue_finished(ticket, changed, 600_001),
            Reply::Conflict { .. }
        ));
    }

    #[test]
    fn earlier_side_poses_and_turned_size_cannot_satisfy_closer() {
        let mut s = session(8);
        let print = unit(1.0);
        finish(&mut s, Cue::Notice, 1000);
        s.begin(binding(), 1001);
        offer(&mut s, 1, Yaw::Left, 100.0, Some(&print));
        assert!(s.collector.is_none());
        offer(&mut s, 2, Yaw::Front, 50.0, Some(&print));
        offer(&mut s, 3, Yaw::Front, 50.0, Some(&print));
        finish(&mut s, Cue::Closer, 1_500_010);
        offer(&mut s, 4, Yaw::Left, 200.0, Some(&print));
        offer(&mut s, 5, Yaw::Front, 69.0, Some(&print));
        assert_eq!(
            s.collector
                .as_ref()
                .unwrap()
                .resume(binding())
                .unwrap()
                .anchors,
            2
        );
        assert_eq!(s.seat_eye_pixels, Some(50.0));
        offer(&mut s, 6, Yaw::Front, 70.0, Some(&print));
        assert_eq!(
            s.collector
                .as_ref()
                .unwrap()
                .resume(binding())
                .unwrap()
                .anchors,
            3
        );
    }

    #[test]
    fn size_records_use_first_accepted_seat_and_closer_captures_once() {
        let mut s = session(9);
        let print = unit(1.0);
        finish(&mut s, Cue::Notice, 1000);
        s.begin(binding(), 1001);
        offer(&mut s, 1, Yaw::Front, 55.0, None);
        assert_eq!(s.take_size_observations(), [None; 2]);
        offer(&mut s, 2, Yaw::Front, 56.0, Some(&print));
        assert_eq!(
            s.take_size_observations(),
            [
                Some(SizeObservation {
                    distance: Distance::Seat,
                    native_eye_pixels: 56.0,
                    captured_at_us: 1_000_000,
                }),
                None,
            ]
        );
        assert_eq!(s.take_size_observations(), [None; 2]);
        offer(&mut s, 3, Yaw::Front, 57.0, Some(&print));
        assert_eq!(s.take_size_observations(), [None; 2]);
        // An unacknowledged closer cue, side pose and insufficient size must
        // not become the measured closer anchor in the journal.
        offer(&mut s, 4, Yaw::Front, 80.0, Some(&print));
        assert_eq!(s.take_size_observations(), [None; 2]);
        finish(&mut s, Cue::Closer, 2_000_010);
        offer(&mut s, 5, Yaw::Left, 100.0, Some(&print));
        offer(&mut s, 6, Yaw::Front, 78.0, Some(&print));
        assert_eq!(s.take_size_observations(), [None; 2]);
        offer(&mut s, 7, Yaw::Front, 80.0, Some(&print));
        assert_eq!(
            s.take_size_observations(),
            [
                None,
                Some(SizeObservation {
                    distance: Distance::Closer,
                    native_eye_pixels: 80.0,
                    captured_at_us: 3_500_000,
                }),
            ]
        );
        offer(&mut s, 8, Yaw::Front, 81.0, Some(&print));
        assert_eq!(s.take_size_observations(), [None; 2]);
    }

    #[test]
    fn cancellation_discards_undrained_size_records() {
        let (mut s, _) = through_anchors(9);
        assert!(s.pending_sizes.iter().all(Option::is_some));
        s.cancel();
        assert_eq!(s.take_size_observations(), [None; 2]);
    }

    #[test]
    fn delayed_whole_ack_drops_intermediate_frames_without_rejecting_valid_receipt() {
        let mut s = session(8);
        let print = unit(1.0);
        finish(&mut s, Cue::Notice, 1000);
        s.begin(binding(), 1001);
        offer(&mut s, 1, Yaw::Front, 50.0, Some(&print));
        offer(&mut s, 2, Yaw::Front, 50.0, Some(&print));
        // This frame arrives after the actual playback but before its ack.
        offer(&mut s, 3, Yaw::Front, 70.0, Some(&print));
        let ticket = s.ticket(Cue::Closer);
        let playback = WholePlayback {
            voice_boot: boot(9),
            turn: 2,
            revision: 10,
            finished_us: 1_000_010,
        };
        assert_eq!(
            s.cue_finished(ticket, playback, 1_500_010),
            Reply::CueAccepted { ticket, playback }
        );
        assert_eq!(
            s.collector
                .as_ref()
                .unwrap()
                .resume(binding())
                .unwrap()
                .anchors,
            2
        );
        offer(&mut s, 4, Yaw::Front, 70.0, Some(&print));
        assert_eq!(
            s.collector
                .as_ref()
                .unwrap()
                .resume(binding())
                .unwrap()
                .anchors,
            3
        );
    }

    #[test]
    fn stale_camera_candidate_and_failed_verification_never_become_success() {
        let print = unit(1.0);
        for wrong_camera in [false, true] {
            let (mut s, next) = through_anchors(8);
            let capture = Capture {
                sequence: next,
                at_us: next * 500_000,
            };
            let mut cam = camera();
            let mut who = candidate();
            if wrong_camera {
                cam.epoch += 1;
            } else {
                who.number += 1;
            }
            assert!(matches!(
                s.observe(
                    Current {
                        binding: binding(),
                        now_us: capture.at_us + 1,
                        fresh_after_us: capture.at_us - 1
                    },
                    cam,
                    Some(who),
                    capture,
                    Ok(geometry(Yaw::Right, 63.0)),
                    None,
                    None
                ),
                Some(Event::Failed {
                    reason: StallReason::Capture
                })
            ));
            assert!(s.take_staged().is_none());
        }
        let (mut s, next) = through_anchors(8);
        offer(&mut s, next, Yaw::Right, 63.0, None);
        offer(&mut s, next + 1, Yaw::Front, 70.0, None);
        assert!(matches!(
            offer(&mut s, next + 2, Yaw::Front, 70.0, Some(&unit(0.49))),
            Some(Event::Failed { .. })
        ));
        offer(&mut s, next + 3, Yaw::Front, 70.0, Some(&print));
        assert!(s.take_staged().is_none());
    }

    #[test]
    fn three_minute_stall_is_a_typed_single_failure_never_completion() {
        let mut s = session(8);
        assert_eq!(s.tick(STALL_US - 1), None);
        assert_eq!(
            s.tick(STALL_US),
            Some(Event::Stalled {
                reason: StallReason::Notice
            })
        );
        assert_eq!(s.tick(STALL_US + 1), None);
        assert!(matches!(s.reply(), Reply::Unavailable { .. }));
        assert!(s.take_staged().is_none());
    }

    #[test]
    fn revocation_fences_new_permits_and_keeps_old_completion_stale() {
        let permission = Arc::new(AtomicU64::new(5));
        let source = Arc::clone(&permission);
        let fence = Fence {
            generation: AtomicU64::new(1),
            exhausted: AtomicBool::new(false),
            blocked: AtomicBool::new(false),
            privacy_due: AtomicBool::new(false),
            last_hold: AtomicU64::new(5),
            write: Mutex::new(()),
            permission: Arc::new(move || match source.load(Ordering::SeqCst) {
                0 => None,
                n => Some(n),
            }),
        };
        let permit = fence.permit(1, Some(5), false).unwrap();
        permission.store(0, Ordering::SeqCst);
        assert!(fence.observe_permission());
        assert!(fence.blocked.load(Ordering::SeqCst));
        assert_eq!(fence.generation.load(Ordering::SeqCst), 2);
        drop(permit); // Already ordered old write, no cancellation claim.
        assert!(fence.permit(1, Some(5), false).is_none());
        assert!(fence.permit(2, None, false).is_none());
        assert!(fence.permit(2, None, true).is_some());
        assert!(matches!(
            stale_reply(&Reply::Reserved { binding: binding() }),
            Reply::Unavailable {
                reason: Unavailable::Authority,
                ..
            }
        ));
        fence.generation.store(u64::MAX, Ordering::SeqCst);
        assert_eq!(fence.advance_generation(), None);
        assert!(fence.exhausted.load(Ordering::SeqCst));
        assert_eq!(fence.generation.load(Ordering::SeqCst), u64::MAX);
        assert!(fence.permit(u64::MAX, None, true).is_none());
    }

    fn runtime_with_known() -> (Runtime, Arc<AtomicU64>, Arc<Snapshot>, KnownObservation) {
        let permission = Arc::new(AtomicU64::new(5));
        let source = Arc::clone(&permission);
        let fence = Arc::new(Fence {
            generation: AtomicU64::new(1),
            exhausted: AtomicBool::new(false),
            blocked: AtomicBool::new(false),
            privacy_due: AtomicBool::new(false),
            last_hold: AtomicU64::new(5),
            write: Mutex::new(()),
            permission: Arc::new(move || match source.load(Ordering::SeqCst) {
                0 => None,
                n => Some(n),
            }),
        });
        let kept = KnownObservation {
            person: PersonId::new("p-0123456789abcdef").unwrap(),
            display_name: None,
            clock_id: "generated-clock-1".into(),
            camera_boot: boot(7),
            camera_epoch: 3,
            capture: Capture {
                sequence: 1,
                at_us: 20,
            },
        };
        let snapshot = Arc::new(Snapshot {
            authority: binding().authority,
            revision: 1,
            people: Vec::new(),
        });
        let (send, _) = mpsc::sync_channel(1);
        let (_, finished) = mpsc::sync_channel(1);
        let runtime = Runtime {
            owner: boot(7),
            fence: Arc::clone(&fence),
            send,
            finished,
            next: 1,
            snapshot: Some(Arc::clone(&snapshot)),
            snapshot_generation: 1,
            session: None,
            receipt: None,
            ids: crate::bus_out::Ids::default(),
            tracker_camera: Some(Camera {
                boot: boot(7),
                epoch: 3,
            }),
            last_print_us: 20,
            pending_commit: None,
            commit_began_us: None,
            commit_stall_said: false,
            known: Some(kept.clone()),
            known_candidate: Some(candidate()),
            known_source: Some((1, 5)),
            observed_generation: 1,
            observed_hold: Some(5),
            capture_after_us: 0,
        };
        (runtime, permission, snapshot, kept)
    }

    fn app_forget_runtime() -> (Runtime, std::path::PathBuf) {
        use std::io::Write;
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("runtime-app-forget-{}-{nonce}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let root = root.canonicalize().unwrap();
        let path = root.join("people.json");
        let data = serde_json::json!({"version":1,"people":[{
            "name":"Generated Person","id":"p-0123456789abcdef","prints":[unit(1.0).to_vec()],"added_unix_s":1,
            "aliases":["Generated Original"]
        }]});
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        write!(file, "{data}").unwrap();
        drop(file);
        let mut runtime = Runtime::start(path, Arc::new(|| None)).unwrap();
        let start = std::time::Instant::now();
        loop {
            runtime.poll(lamp_ipc::monotonic_us());
            if runtime.person_for_forget("Generated Person").is_some() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(2));
            std::thread::sleep(Duration::from_millis(1));
        }
        (runtime, root)
    }

    fn finish_target_dispatch(runtime: &mut Runtime, dispatch: Dispatch) -> Reply {
        let Dispatch::Pending(id) = dispatch else {
            let Dispatch::Immediate(reply) = dispatch else {
                unreachable!()
            };
            return reply;
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Some((_, reply)) = runtime
                .poll(lamp_ipc::monotonic_us())
                .into_iter()
                .find(|(found, _)| *found == id)
            {
                return reply;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "inventory reply deadline"
            );
            std::thread::park_timeout(Duration::from_millis(1));
        }
    }

    #[test]
    fn target_inspection_with_camera_closed_checks_storage_after_app_erasure() {
        let (mut runtime, root) = app_forget_runtime();
        let person = PersonId::new("p-0123456789abcdef").unwrap();
        let target = person.target_digest();
        let request = Request::InspectTarget {
            query: boot(41),
            target,
        };
        let mut admissions = Vec::new();
        for _ in 0..20 {
            let began = std::time::Instant::now();
            let dispatch = runtime.dispatch(request.clone(), lamp_ipc::monotonic_us());
            admissions.push(began.elapsed().as_nanos());
            assert!(matches!(
                finish_target_dispatch(&mut runtime, dispatch),
                Reply::TargetState { present: true, .. }
            ));
        }
        let first = admissions[0];
        admissions.sort_unstable();
        eprintln!(
            "target-inspection closed-camera admission first_ns={first} p95_ns={} max_ns={}",
            admissions[18], admissions[19]
        );
        let (dispatch, _) = runtime
            .forget_named(person.as_str(), lamp_ipc::monotonic_us())
            .unwrap();
        assert!(matches!(
            finish_target_dispatch(&mut runtime, dispatch),
            Reply::Forgotten { .. }
        ));
        let dispatch = runtime.dispatch(request.clone(), lamp_ipc::monotonic_us());
        let Reply::TargetState {
            query,
            target: actual,
            present,
            ..
        } = finish_target_dispatch(&mut runtime, dispatch)
        else {
            panic!("no complete inventory")
        };
        assert_eq!(query, boot(41));
        assert_eq!(actual, target);
        assert!(!present);
        // A cached empty foreground inventory cannot authorize erasure after
        // a new canonical file appears outside the writer's pinned source.
        std::fs::write(root.join("people.json"), b"{}").unwrap();
        let dispatch = runtime.dispatch(request, lamp_ipc::monotonic_us());
        assert!(
            matches!(finish_target_dispatch(&mut runtime, dispatch), Reply::TargetUnavailable { query, reason: Unavailable::Storage } if query == boot(41))
        );
        drop(runtime);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn target_inspection_generation_change_rejects_queued_or_finished_proof() {
        let (mut runtime, root) = app_forget_runtime();
        let request = Request::InspectTarget {
            query: boot(42),
            target: [9; 32],
        };
        let fence = Arc::clone(&runtime.fence);
        let guard = fence.write.lock().unwrap();
        let dispatch = runtime.dispatch(request.clone(), lamp_ipc::monotonic_us());
        assert!(matches!(dispatch, Dispatch::Pending(_)));
        fence.advance_generation().unwrap();
        drop(guard);
        assert_eq!(
            finish_target_dispatch(&mut runtime, dispatch),
            Reply::TargetUnavailable {
                query: boot(42),
                reason: Unavailable::Authority
            }
        );
        assert_eq!(
            stale_reply(&Reply::TargetState {
                query: boot(42),
                target: [9; 32],
                authority: binding().authority,
                revision: 0,
                present: false
            }),
            Reply::TargetUnavailable {
                query: boot(42),
                reason: Unavailable::Authority
            }
        );
        assert_eq!(
            unavailable_request(&request, Unavailable::Busy),
            Reply::TargetUnavailable {
                query: boot(42),
                reason: Unavailable::Busy
            }
        );
        drop(runtime);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn app_forget_socket_first_repeated_and_delayed_storage() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::os::unix::net::UnixStream;
        use std::time::Instant;
        let mut admissions = Vec::new();
        let mut completions = Vec::new();
        for round in 0..21 {
            let (mut runtime, root) = app_forget_runtime();
            let (mut app, mut eyes) = UnixStream::pair().unwrap();
            app.set_read_timeout(Some(Duration::from_millis(80)))
                .unwrap();
            let name = match round % 3 {
                0 => "Generated Person",
                1 => "Generated Original",
                _ => "p-0123456789abcdef",
            };
            writeln!(app, "{}", serde_json::json!({"forget":name})).unwrap();
            let mut line = String::new();
            BufReader::new(&eyes).read_line(&mut line).unwrap();
            let Some(crate::who::Ask::Forget(name)) = crate::who::ask_of(line.trim().as_bytes())
            else {
                panic!("request")
            };
            let fence = Arc::clone(&runtime.fence);
            // Hold the final write boundary to model slow storage without
            // adding a production delay hook or blocking the foreground.
            let delayed = round == 20;
            if delayed {
                let (session, _) = through_anchors(8);
                runtime.session = Some(session);
                runtime.known_candidate = Some(candidate());
            }
            let guard = delayed.then(|| fence.write.lock().unwrap());
            let start = Instant::now();
            let (dispatch, metadata) = runtime
                .forget_named(&name, lamp_ipc::monotonic_us())
                .unwrap();
            let admission = start.elapsed().as_micros();
            let Dispatch::Pending(id) = dispatch else {
                panic!("not queued")
            };
            assert!(runtime.snapshot.is_none());
            if delayed {
                assert_eq!(runtime.session.as_ref().unwrap().step, Step::Cancelled);
                assert!(runtime.session.as_ref().unwrap().collector.is_none());
                assert!(runtime.pending_commit.is_none());
                assert!(runtime.receipt.is_none());
                assert!(runtime.known_candidate.is_none());
                assert!(runtime.known_source.is_none());
                let mut byte = [0];
                let error = app.read(&mut byte).unwrap_err();
                assert!(matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ));
                assert!(
                    runtime.poll(lamp_ipc::monotonic_us()).is_empty(),
                    "no durable reply while writer blocked"
                );
                assert!(
                    admission < 1_000,
                    "slow storage blocked dispatch: {admission} us"
                );
            }
            drop(guard);
            loop {
                if let Some((_, reply)) = runtime
                    .poll(lamp_ipc::monotonic_us())
                    .into_iter()
                    .find(|(pending, _)| *pending == id)
                {
                    writeln!(eyes, "{}", metadata.finish(reply)).unwrap();
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(1));
                std::thread::sleep(Duration::from_millis(1));
            }
            line.clear();
            BufReader::new(&app).read_line(&mut line).unwrap();
            let reply: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(reply["forgot"], true, "{reply}");
            assert_eq!(reply["id"], "p-0123456789abcdef");
            let complete = start.elapsed().as_micros();
            if round == 0 || delayed {
                eprintln!(
                    "app forget round={round} delayed={delayed} admission_us={admission} durable_socket_reply_us={complete}"
                );
            }
            if !delayed {
                admissions.push(admission);
                completions.push(complete);
            }
            assert_eq!(runtime.people_json(), serde_json::json!({"people":[]}));
            let retry = runtime.forget_named("Generated Person", lamp_ipc::monotonic_us());
            assert!(
                matches!(retry,Err(value) if value == serde_json::json!({"forgot":false,"name_id_free":true}))
            );
            drop(runtime);
            std::fs::remove_dir_all(root).unwrap();
        }
        admissions.sort_unstable();
        completions.sort_unstable();
        eprintln!(
            "app forget 20 healthy-storage samples: admission_p95_us={} durable_socket_reply_p95_us={} max_us={}",
            admissions[18], completions[18], completions[19]
        );
        assert!(admissions[18] < 1_000);
        assert!(completions[19] < 1_000_000);
    }

    #[test]
    fn app_forget_socket_storage_error_is_not_missing_or_success() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::{
            fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
            net::UnixStream,
        };
        for partial in [false, true] {
            let (mut runtime, root) = app_forget_runtime();
            // Only these synthetic fixtures: fail before any erase, or after
            // canonical erasure with an unsearchable set-aside record remaining.
            if partial {
                let aside = root.join(crate::who::SET_ASIDE);
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&aside)
                    .unwrap();
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(aside.join("unsearchable.json"))
                    .unwrap()
                    .write_all(b"{invalid")
                    .unwrap();
            } else {
                std::fs::set_permissions(
                    root.join("people.json"),
                    std::fs::Permissions::from_mode(0o644),
                )
                .unwrap();
            }
            let (mut app, mut eyes) = UnixStream::pair().unwrap();
            writeln!(app, "{}", serde_json::json!({"forget":"Generated Person"})).unwrap();
            let mut line = String::new();
            BufReader::new(&eyes).read_line(&mut line).unwrap();
            let Some(crate::who::Ask::Forget(name)) = crate::who::ask_of(line.trim().as_bytes())
            else {
                panic!("request")
            };
            let (dispatch, metadata) = runtime
                .forget_named(&name, lamp_ipc::monotonic_us())
                .unwrap();
            let Dispatch::Pending(id) = dispatch else {
                panic!("not queued")
            };
            let start = std::time::Instant::now();
            loop {
                if let Some((_, reply)) = runtime
                    .poll(lamp_ipc::monotonic_us())
                    .into_iter()
                    .find(|(pending, _)| *pending == id)
                {
                    assert!(matches!(
                        reply,
                        Reply::ForgetUnavailable {
                            reason: Unavailable::Storage,
                            ..
                        }
                    ));
                    writeln!(eyes, "{}", metadata.finish(reply)).unwrap();
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(1));
                std::thread::sleep(Duration::from_millis(1));
            }
            line.clear();
            BufReader::new(app).read_line(&mut line).unwrap();
            let reply: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert!(reply.get("forgot").is_none(), "{reply}");
            assert!(reply.get("id").is_none());
            assert!(runtime.current().is_none());
            assert!(
                matches!(runtime.forget_named(&name,lamp_ipc::monotonic_us()),Err(reply) if reply.get("error").is_some())
            );
            if partial {
                let canonical: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(root.join("people.json")).unwrap())
                        .unwrap();
                assert_eq!(
                    canonical["people"],
                    serde_json::json!([]),
                    "partial fixture reached canonical erasure"
                );
            }
            drop(runtime);
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn app_forget_unique_identity_and_memory_name_collision() {
        let (mut runtime, _, _, known) = runtime_with_known();
        let victim = PersonPrints {
            id: known.person.clone(),
            name: Some(lamp_msgs::required_face::Name::new("Generated Person").unwrap()),
            aliases: vec!["Generated Alias".into()],
            anchor_count: 1,
            prints: vec![UnitPrint::from_slice(&unit(1.0)).unwrap()],
        };
        let other = PersonPrints {
            id: PersonId::new(&lamp_msgs::known::person_id("Generated Person")).unwrap(),
            name: Some(lamp_msgs::required_face::Name::new("Generated Other").unwrap()),
            aliases: vec!["Generated Alias".into()],
            anchor_count: 1,
            prints: vec![UnitPrint::from_slice(&unit(0.0)).unwrap()],
        };
        runtime.snapshot = Some(Arc::new(Snapshot {
            authority: binding().authority,
            revision: 1,
            people: vec![victim, other],
        }));
        assert!(
            matches!(runtime.forget_named("Generated Alias",30),Err(reply) if reply["error"] == "ambiguous")
        );
        assert!(runtime.snapshot.is_some());
        let (send, _receive) = mpsc::sync_channel(1);
        runtime.send = send;
        let (dispatch, metadata) = runtime.forget_named("Generated Person", 31).unwrap();
        assert!(matches!(dispatch, Dispatch::Pending(_)));
        assert_eq!(metadata.person, known.person);
        assert!(
            !metadata.name_id_free,
            "another person owns the by-name memory id"
        );
        let reply = metadata.finish(Reply::Forgotten {
            person: known.person,
            authority: binding().authority,
        });
        assert_eq!(reply["name_id_free"], false);
    }

    #[test]
    fn forget_fences_snapshot_session_and_known_projection_before_queued_erasure() {
        let (mut runtime, _, _, known) = runtime_with_known();
        runtime.snapshot = Some(Arc::new(Snapshot {
            authority: binding().authority,
            revision: binding().gallery_revision,
            people: vec![PersonPrints {
                id: known.person.clone(),
                name: None,
                aliases: vec![],
                anchor_count: 1,
                prints: vec![UnitPrint::from_slice(&unit(1.0)).unwrap()],
            }],
        }));
        let (session, _) = through_anchors(8);
        runtime.session = Some(session);
        let (send, receive) = mpsc::sync_channel(1);
        runtime.send = send;
        let request = Request::Forget {
            person: known.person.clone(),
            authority: binding().authority,
        };
        assert!(matches!(
            runtime.forget_named(known.person.as_str(), 30).unwrap().0,
            Dispatch::Pending(_)
        ));
        assert!(runtime.current().is_none());
        assert!(runtime.snapshot.is_none());
        assert!(runtime.known.is_none());
        assert!(runtime.known_candidate.is_none());
        assert!(runtime.known_source.is_none());
        assert!(runtime.receipt.is_none());
        assert!(runtime.pending_commit.is_none());
        assert_eq!(runtime.session.as_ref().unwrap().step, Step::Cancelled);
        assert!(runtime.session.as_ref().unwrap().collector.is_none());
        let work = receive.try_recv().unwrap();
        assert!(matches!(work.kind, WorkKind::Request(queued) if queued == request));
        assert_eq!(work.generation, 2);
    }

    #[test]
    fn known_projection_cannot_survive_quick_regrant_or_storage_hold() {
        let (mut runtime, permission, snapshot, kept) = runtime_with_known();
        let fence = Arc::clone(&runtime.fence);
        assert_eq!(runtime.project_known(21, 3), Some(kept.clone()));
        // No sampled None: revocation and regrant happened between polls.
        permission.store(6, Ordering::SeqCst);
        assert_eq!(runtime.project_known(22, 3), None);
        assert_eq!(fence.generation.load(Ordering::SeqCst), 2);
        // Even a new ready snapshot cannot freshen a queued old projection.
        fence.blocked.store(false, Ordering::SeqCst);
        runtime.snapshot = Some(snapshot);
        runtime.snapshot_generation = 2;
        runtime.known = Some(kept.clone());
        runtime.known_source = Some((1, 5));
        assert_eq!(runtime.project_known(23, 3), None);
        runtime.known = Some(kept);
        runtime.known_source = Some((2, 6));
        fence.blocked.store(true, Ordering::SeqCst);
        assert_eq!(runtime.project_known(24, 3), None);
    }

    #[test]
    fn buffered_frames_cannot_cross_quick_regrant_or_first_grant() {
        let (mut runtime, permission, snapshot, _) = runtime_with_known();
        let fence = Arc::clone(&runtime.fence);
        let capture = |at_us| Capture { sequence: 2, at_us };
        assert!(runtime.capture_current(capture(21), 5, 21));
        // A worker noticed the quick revoke/regrant first. The foreground
        // still establishes its own fresh-after boundary before any print.
        permission.store(6, Ordering::SeqCst);
        assert!(fence.observe_permission());
        runtime.sync_frame_source(22);
        assert_eq!(runtime.capture_after_us, 22);
        assert!(runtime.known.is_none());
        fence.blocked.store(false, Ordering::SeqCst);
        runtime.snapshot = Some(Arc::clone(&snapshot));
        runtime.snapshot_generation = 2;
        assert!(!runtime.capture_current(capture(21), 6, 24));
        assert!(!runtime.capture_current(capture(22), 6, 24));
        assert!(!runtime.capture_current(capture(23), 5, 24));
        assert!(runtime.capture_current(capture(23), 6, 24));

        permission.store(0, Ordering::SeqCst);
        runtime.sync_frame_source(25);
        fence.blocked.store(false, Ordering::SeqCst);
        runtime.snapshot = Some(snapshot);
        runtime.snapshot_generation = 3;
        runtime.session = Some(session(TARGET_ANCHORS));
        // A notice may be owed before the first camera grant. Granting it
        // clears buffered observations without losing that durable session.
        permission.store(7, Ordering::SeqCst);
        runtime.sync_frame_source(30);
        assert_eq!(runtime.capture_after_us, 30);
        assert_eq!(runtime.session.as_ref().unwrap().step, Step::Notice);
        assert!(runtime.current().is_some());
        assert!(!runtime.capture_current(capture(29), 7, 32));
        assert!(!runtime.capture_current(capture(30), 7, 32));
        assert!(runtime.capture_current(capture(31), 7, 32));
    }

    #[test]
    fn only_fresh_native_monotonic_capture_can_reach_recognition() {
        use lamp_camera::{DriverTimestamp, TimestampDomain, TimestampPoint};
        let (mut runtime, _, _, _) = runtime_with_known();
        runtime.capture_after_us = 100;
        let at = |micros, domain| {
            crate::photo::frame_us(Some(DriverTimestamp {
                micros,
                domain,
                point: TimestampPoint::EndOfFrame,
            }))
        };
        let capture = |at_us| Capture { sequence: 2, at_us };
        for at_us in [
            crate::photo::frame_us(None),
            at(101, TimestampDomain::Unknown),
            at(101, TimestampDomain::Realtime),
            at(99, TimestampDomain::HostMonotonic),
            at(100, TimestampDomain::HostMonotonic),
            at(103, TimestampDomain::HostMonotonic),
        ] {
            assert!(!runtime.capture_current(capture(at_us), 5, 102));
        }
        let native = at(101, TimestampDomain::HostMonotonic);
        assert_eq!(native, 101);
        assert!(runtime.capture_current(capture(native), 5, 102));
        assert!(runtime.capture_current(capture(native), 5, native + FRESH_FRAME_US));
        assert!(!runtime.capture_current(capture(native), 5, native + FRESH_FRAME_US + 1));
        assert!(!runtime.capture_current(
            Capture {
                sequence: 0,
                at_us: native
            },
            5,
            102
        ));
    }

    #[test]
    fn slow_capture_cancels_evidence_without_losing_unchanged_gallery() {
        let (mut runtime, permission, snapshot, kept) = runtime_with_known();
        let mut taking = session(TARGET_ANCHORS);
        finish(&mut taking, Cue::Notice, 1);
        taking.begin(binding(), 2);
        runtime.session = Some(taking);
        let late = kept.capture.at_us + FRESH_FRAME_US + 1;
        assert!(!runtime.finish_capture(kept.capture, 5, late));
        assert!(Arc::ptr_eq(runtime.current().unwrap(), &snapshot));
        assert_eq!(runtime.fence.generation.load(Ordering::SeqCst), 1);
        assert!(runtime.known.is_none());
        assert!(runtime.pending_commit.is_none());
        let taking = runtime.session.as_mut().unwrap();
        assert_eq!(taking.step, Step::Cancelled);
        assert_eq!(offer(taking, 4, Yaw::Front, 50.0, Some(&unit(1.0))), None);
        assert!(taking.collector.is_none());
        let fresh = Capture {
            sequence: 2,
            at_us: late + 1,
        };
        assert!(runtime.finish_capture(fresh, 5, late + 2));
        assert!(runtime.project_known(late + 2, 3).is_none());

        // A real permission transition still drops the entire foreground
        // snapshot until the single writer publishes the new authority.
        permission.store(6, Ordering::SeqCst);
        assert!(!runtime.finish_capture(fresh, 5, late + 3));
        assert!(runtime.current().is_none());
        assert!(runtime.snapshot.is_none());
        assert_eq!(runtime.fence.generation.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn same_authority_recovery_reuses_original_staging_and_receipt_id() {
        use std::os::unix::fs::DirBuilderExt;
        for already_committed in [false, true] {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "required-face-recovery-{}-{nonce}-{already_committed}",
                std::process::id()
            ));
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&root)
                .unwrap();
            let root = root.canonicalize().unwrap();
            let path = root.join("people.json");
            let authority = binding().authority;
            let mut store = gallery::Store::open(path.clone(), authority, boot(7)).unwrap();
            store.reconcile(authority).unwrap();
            let b = store
                .reserve(
                    &Request::Reserve {
                        attempt: binding().attempt,
                        authority,
                        recipe: RECIPE_VERSION,
                        target: lamp_msgs::required_face::Target::New { display_name: None },
                    },
                    boot(11),
                    1,
                    authority,
                )
                .unwrap();
            let unit = unit(1.0);
            let mut collector = Collector::new(
                b,
                camera(),
                candidate(),
                Capture {
                    sequence: 0,
                    at_us: 0,
                },
                8,
            )
            .unwrap();
            for sequence in 1..=8 {
                let capture = Capture {
                    sequence,
                    at_us: sequence * 500_000,
                };
                let obs = Observation {
                    camera: camera(),
                    candidate: Some(candidate()),
                    capture,
                    gate: Gate::TrialCueFitAlone,
                };
                collector
                    .push_anchor(
                        Current {
                            binding: b,
                            now_us: capture.at_us + 1,
                            fresh_after_us: capture.at_us - 1,
                        },
                        obs,
                        Some([Yaw::Front, Yaw::Left, Yaw::Right][(sequence as usize - 1) % 3]),
                        Some(if sequence == 8 {
                            Distance::Closer
                        } else {
                            Distance::Seat
                        }),
                        PrintSample {
                            capture,
                            source: PrintSource::Acquisition,
                            values: &unit,
                        },
                    )
                    .unwrap();
            }
            collector.freeze_anchors(b).unwrap();
            for (sequence, look) in [(9, Look::Away), (10, Look::Back)] {
                let capture = Capture {
                    sequence,
                    at_us: sequence * 500_000,
                };
                collector
                    .observe_look(
                        Current {
                            binding: b,
                            now_us: capture.at_us + 1,
                            fresh_after_us: capture.at_us - 1,
                        },
                        Observation {
                            camera: camera(),
                            candidate: Some(candidate()),
                            capture,
                            gate: Gate::TrialCueFitAlone,
                        },
                        look,
                    )
                    .unwrap();
            }
            let empty = CompleteGallery::from_complete_snapshot(b.gallery_revision, &[]).unwrap();
            for sequence in 11..=13 {
                let capture = Capture {
                    sequence,
                    at_us: sequence * 500_000,
                };
                collector
                    .verify(
                        Current {
                            binding: b,
                            now_us: capture.at_us + 1,
                            fresh_after_us: capture.at_us - 1,
                        },
                        Observation {
                            camera: camera(),
                            candidate: Some(candidate()),
                            capture,
                            gate: Gate::TrialCueFitAlone,
                        },
                        PrintSample {
                            capture,
                            source: PrintSource::Acquisition,
                            values: &unit,
                        },
                        Some(&empty),
                    )
                    .unwrap();
            }
            let staged = collector.take_staged(b).unwrap().unwrap();
            let receipt_id = boot(12);
            if already_committed {
                store.commit(&staged, receipt_id, authority).unwrap();
            }
            // Reopen as an explicitly unready known old/new canonical state;
            // recovery must not advance authority or select new evidence.
            let mut store = gallery::Store::open(path, authority, boot(7)).unwrap();
            assert!(!store.is_ready());
            let fence = Fence {
                generation: AtomicU64::new(1),
                exhausted: AtomicBool::new(false),
                blocked: AtomicBool::new(true),
                privacy_due: AtomicBool::new(false),
                last_hold: AtomicU64::new(5),
                write: Mutex::new(()),
                permission: Arc::new(|| Some(5)),
            };
            let mut pending = Some(PendingCommit {
                staged: Box::new(staged),
                receipt_id: Some(receipt_id),
                generation: 1,
                hold: Some(5),
            });
            assert!(matches!(
                recover_query(&mut store, &mut pending, &fence, 1, b, true),
                Err(gallery::Error::Authority)
            ));
            assert!(pending.is_some());
            let reply = recover_query(&mut store, &mut pending, &fence, 1, b, false).unwrap();
            let Reply::Verified { receipt } = reply else {
                panic!("same attempt was not recovered");
            };
            assert_eq!(receipt.receipt_id, receipt_id);
            assert_eq!(receipt.binding, b);
            assert_eq!(store.gallery().authority(), authority);
            assert!(pending.is_none());
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn imported_person_recognized_at_trial_bar_still_verifies_original_v1_bank() {
        let id = PersonId::new("p-0123456789abcdef").unwrap();
        let snapshot = Snapshot {
            authority: binding().authority,
            revision: binding().gallery_revision,
            people: vec![PersonPrints {
                id: id.clone(),
                name: None,
                aliases: vec![],
                anchor_count: 1,
                prints: vec![UnitPrint::from_slice(&unit(1.0)).unwrap()],
            }],
        };
        for similarity in [0.4, 0.5, 1.0] {
            let seen = snapshot
                .recognize(
                    &unit(similarity),
                    camera(),
                    Capture {
                        sequence: 1,
                        at_us: 20,
                    },
                    "generated-clock-1",
                )
                .unwrap();
            assert_eq!(seen.person, id);
            let mut bound = binding();
            bound.target = gallery::target_of(&id);
            bound.identity_revision = 0;
            bound.verification_bank = Some(super::super::verification_bank_digest(
                bound.target,
                0,
                &snapshot.people[0].prints,
            ));
            let mut initial = Session::new(bound, 0, 8).unwrap();
            initial
                .use_existing_bank(snapshot.target_bank(bound).unwrap())
                .unwrap();
            let (mut session, sequence) = through_anchors_for(initial, 8, unit(similarity));
            offer(&mut session, sequence, Yaw::Right, 63.0, None);
            offer(&mut session, sequence + 1, Yaw::Front, 70.0, None);
            for next in sequence + 2..=sequence + 4 {
                offer(
                    &mut session,
                    next,
                    Yaw::Front,
                    70.0,
                    Some(&unit(similarity)),
                );
            }
            if similarity < 0.5 {
                assert!(session.take_staged().is_none());
                assert_ne!(session.step, Step::Commit);
            } else {
                let staged = session.take_staged().expect("genuine import verification");
                assert!(staged.proof().verification.iter().all(|v| v.score >= 0.5));
                assert_eq!(
                    staged.proof().binding.verification_bank,
                    bound.verification_bank
                );
                assert_eq!(staged.proof().binding.identity_revision, 0);
            }
        }
    }

    #[test]
    fn anonymous_recognition_uses_exact_stable_id_and_trial_similarity() {
        let id = PersonId::new("p-0123456789abcdef").unwrap();
        let snapshot = Snapshot {
            authority: binding().authority,
            revision: 5,
            people: vec![PersonPrints {
                id: id.clone(),
                name: None,
                aliases: vec![],
                anchor_count: 1,
                prints: vec![UnitPrint::from_slice(&unit(1.0)).unwrap()],
            }],
        };
        let capture = Capture {
            sequence: 1,
            at_us: 20,
        };
        let found = snapshot
            .recognize(&unit(1.0), camera(), capture, "generated-clock-1")
            .unwrap();
        assert_eq!(found.person, id);
        assert_eq!(found.display_name, None);
        assert_eq!(found.capture, capture);
        assert_eq!(found.clock_id, "generated-clock-1");
        assert_eq!(
            snapshot.legacy_people_json(),
            serde_json::json!({"people":[]})
        );
        assert!(
            snapshot
                .recognize(&unit(0.0), camera(), capture, "generated-clock-1")
                .is_none()
        );
        // A print accepted by the old 0.363 reader must not borrow that lower
        // bar in the larger v2 bank. Exercise the actual cosine boundary.
        for similarity in [0.363, 0.38, 0.394_999] {
            assert!(
                snapshot
                    .recognize(&unit(similarity), camera(), capture, "generated-clock-1")
                    .is_none(),
                "v2 recognized below its trial bar: {similarity}"
            );
        }
        for similarity in [0.395, 0.396, 0.50] {
            assert_eq!(
                snapshot
                    .recognize(&unit(similarity), camera(), capture, "generated-clock-1")
                    .unwrap()
                    .person,
                id,
                "v2 lost a print at its trial bar: {similarity}"
            );
        }
    }
}
