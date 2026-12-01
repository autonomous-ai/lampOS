//! Bounded required-face orchestration and an explicitly constructed I/O worker.
//!
//! `poll` handles at most one acknowledgement, one submission and one output.
//! It does no filesystem, socket, clock, wait or thread-join work. The intended
//! host interaction-thread budget is below 1 ms (not a measured device claim).
//! A single worker serializes the bounded checkpoint and Eyes exchanges. It
//! retains each acknowledgement until consumed; a timeout never starts another
//! worker or repeats a checkpoint write. Filesystem stalls remain stalls.
//!
//! Eyes supplies its durable authority through State before reservation. The
//! caller supplies actual setup/privacy eligibility on EVERY poll and checks
//! `permits` again at the speech boundary. These are separate requirements; a
//! server epoch cannot open a microphone or camera. A changed server authority
//! invalidates the old attempt, never silently rebinds it. Names are optional.
//!
//! Parent integration owns exact speech, actual whole-playback evidence, and
//! durable walk completion after whole success playback. A durable face receipt
//! alone is not evidence that the success sentence was heard. `reoffer_success`
//! re-owes that sentence without creating another attempt or saving another face.
//!
//! The transport must be the exclusive versioned Eyes writer for this walk;
//! there is no legacy fallback. Eyes must recheck authority and permissions at
//! acquisition and commit. Local revocation cannot recall an already sent RPC.
//! After an executor disconnect, stop/join it OFF the interaction loop before
//! constructing a replacement Driver; then load/reconcile the retained journal.
//! Neither elapsed time nor channel disconnection proves executor quiescence.

use super::{
    Absent, Config, Controller, CueState, CueToken, Effect, Invalidation, NoticeToken, Persist,
    Phase, Playback, Progress, Refusal, State, Step, store,
};
use lamp_msgs::required_face::{
    self as wire, Attempt, Authority, Binding, Cue, CueTicket, Reply, Request, Target, Unavailable,
    WholePlayback,
};
use lamp_turn_owner::BootId;
use std::{
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

/// At most two local socket operations per second during healthy collection.
pub const QUERY_INTERVAL_US: u64 = 500_000;
/// Waiting is not a fault, failed verification or evidence of completion.
pub const PATIENCE_AFTER_US: u64 = 10_000_000;
pub const STALL_AFTER_US: u64 = 30_000_000;
/// Three transport retries in total per attempt/bootstrap, not per healthy poll.
pub const MAX_TRANSPORT_RETRIES: u8 = 3;
pub const RPC_DEADLINE: Duration = Duration::from_millis(500);
const MAX_INCOMPLETE_PLAYBACKS: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    /// Current actual privacy, setup ownership and cancellation eligibility.
    pub eligible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriverState {
    Disabled,
    Bootstrapping,
    Reserving,
    Ready(State),
    ExecutorStopped,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotReady,
    Ineligible,
    Busy,
    InvalidInput,
    Stale,
    Exhausted,
    Controller(Refusal),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportFault {
    Unavailable,
    Timeout,
    Io,
    Protocol,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Transport(TransportFault),
    Eyes(Unavailable),
    Conflict,
    CheckpointRead,
    CheckpointInvalid,
    Storage(super::Cause),
    Executor,
    Protocol,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stall {
    Waiting,
    RetryBudget,
    IncompletePlayback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Notice,
    /// One approved combined left-and-right sentence, never two prompts.
    Turn,
    Closer,
    Patience,
    Success {
        receipt: BootId,
    },
    Fault(Fault),
    Stall(Stall),
}

/// Private correlation fields cannot be refreshed by replaying an old output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputToken {
    boot: BootId,
    generation: u64,
    serial: u64,
}

#[derive(Clone, Debug)]
enum Permit {
    Core(Effect),
    Local,
}

#[derive(Clone, Debug)]
pub struct Output {
    pub token: OutputToken,
    pub intent: Intent,
    permit: Permit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackToken {
    output: OutputToken,
    turn: u64,
    notice: Option<NoticeToken>,
    cue: Option<CueToken>,
}

/// The transport writes one complete request and reads one complete reply into
/// the supplied bounded buffer. It must enforce `deadline` across CONNECT,
/// write and read together, without its own retries, threads or legacy calls.
/// Only the worker invokes this method. A returned size beyond the buffer is a
/// protocol failure. The request bytes are already strictly encoded/validated.
pub trait Transport: Send + 'static {
    /// Separate authenticated proof channel. Existing transports cannot silently
    /// acquire this authority; tests must explicitly implement the verifier.
    fn inspect(
        &mut self,
        _request: &[u8],
        _reply: &mut [u8],
        _deadline: Duration,
    ) -> Result<usize, TransportFault> {
        Err(TransportFault::Unavailable)
    }

    fn exchange(
        &mut self,
        request: &[u8],
        reply: &mut [u8],
        deadline: Duration,
    ) -> Result<usize, TransportFault>;
}

#[derive(Clone, Debug)]
pub enum Task {
    Inspect {
        query: BootId,
        target: [u8; 32],
        expected: store::Digest,
    },
    Scrub(super::super::reconcile::Scrub),
    Activate(super::super::reconcile::Activate),
    Load,
    Save(Persist),
    Rpc(Request),
    /// Resolve the current strict v2 identity on this worker immediately before
    /// Reserve. A required existing target never falls back to New.
    ReserveVisible {
        request: Request,
        require_existing: bool,
    },
}

#[derive(Clone, Debug)]
pub struct Job {
    pub id: u64,
    pub generation: u64,
    pub task: Task,
}

#[derive(Debug)]
pub enum ResultValue {
    Inspected(Result<Reply, TransportFault>),
    Scrubbed(Result<super::super::reconcile::Scrubbed, ()>),
    Activated(Result<(), ()>),
    Loaded(Result<Option<store::Snapshot>, ()>),
    Saved(store::WriteOutcome),
    Reply(Result<Reply, TransportFault>),
    ReservedVisible {
        request: Option<Request>,
        result: Result<Reply, TransportFault>,
    },
    Revoked,
}

#[derive(Debug)]
pub struct Completion {
    pub job: Job,
    pub result: ResultValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitError {
    Busy,
    Stopped,
}

/// One outstanding job and one retained acknowledgement. Implementations must
/// not execute a rejected submission, drop an acknowledgement, retry a Save,
/// perform blocking work here, or accept a second job before result consumption.
pub trait Executor {
    fn revoke_before(&mut self, generation: u64);
    fn try_submit(&mut self, job: Job) -> Result<(), SubmitError>;
    fn try_result(&mut self) -> Result<Option<Completion>, SubmitError>;
}

pub struct Worker {
    jobs: SyncSender<Job>,
    results: Receiver<Completion>,
    generation: Arc<AtomicU64>,
    running: bool,
    thread: JoinHandle<()>,
}

impl Worker {
    /// Call off the interaction loop, exactly once per owned executor. The
    /// checkpoint's existing private parent directory is trusted and must have
    /// been provisioned off-loop; this constructor creates no directories.
    /// The transport owns its endpoint and has no implicit environment lookup.
    pub fn start<T: Transport>(path: PathBuf, transport: T) -> io::Result<Self> {
        Self::start_with_known(path, None, transport)
    }

    pub fn start_with_known<T: Transport>(
        path: PathBuf,
        known: Option<PathBuf>,
        mut transport: T,
    ) -> io::Result<Self> {
        let (jobs, receive) = mpsc::sync_channel::<Job>(1);
        let (send, results) = mpsc::sync_channel::<Completion>(1);
        let generation = Arc::new(AtomicU64::new(1));
        let guard = Arc::clone(&generation);
        let thread = thread::Builder::new()
            .name("required-face-io".into())
            .spawn(move || {
                while let Ok(job) = receive.recv() {
                    let result = match &job.task {
                        Task::Inspect {
                            query,
                            target,
                            expected,
                        } => {
                            let result = if job.generation != guard.load(Ordering::Acquire)
                                || store::load(&path)
                                    .ok()
                                    .flatten()
                                    .is_none_or(|s| s.digest != *expected)
                            {
                                Err(TransportFault::Unavailable)
                            } else {
                                inspect(&mut transport, *query, *target)
                            };
                            ResultValue::Inspected(result)
                        }
                        Task::Scrub(scrub) => ResultValue::Scrubbed(
                            if job.generation == guard.load(Ordering::Acquire) {
                                super::super::reconcile::scrub(&path, scrub)
                                    .map(|progress| super::super::reconcile::Scrubbed {
                                        progress,
                                        target: scrub.target.or(scrub.before.walk_v2_face_target),
                                    })
                                    .map_err(|_| ())
                            } else {
                                Err(())
                            },
                        ),
                        Task::Activate(request) => ResultValue::Activated(
                            if job.generation == guard.load(Ordering::Acquire) {
                                super::super::reconcile::activate(&path, request).map_err(|_| ())
                            } else {
                                Err(())
                            },
                        ),
                        Task::Load => ResultValue::Loaded(store::load(&path).map_err(|_| ())),
                        Task::Save(p) => {
                            ResultValue::Saved(store::replace(&path, p.expected, &p.bytes))
                        }
                        Task::Rpc(request) => {
                            let cancel = matches!(request, Request::Cancel { .. });
                            if !cancel && job.generation != guard.load(Ordering::Acquire) {
                                ResultValue::Revoked
                            } else {
                                ResultValue::Reply(exchange(&mut transport, request))
                            }
                        }
                        Task::ReserveVisible {
                            request,
                            require_existing,
                        } => {
                            if job.generation != guard.load(Ordering::Acquire) {
                                ResultValue::Revoked
                            } else {
                                let observation = known
                                    .as_deref()
                                    .and_then(crate::known_faces::FaceObservation::read_required);
                                let person = observation
                                    .as_ref()
                                    .and_then(crate::known_faces::FaceObservation::required_person)
                                    .cloned();
                                let selected = match request {
                                    Request::Reserve {
                                        attempt,
                                        authority,
                                        recipe,
                                        target,
                                    } => person
                                        .map(|person| Target::Existing { person })
                                        .or_else(|| (!require_existing).then(|| target.clone()))
                                        .map(|target| Request::Reserve {
                                            attempt: *attempt,
                                            authority: *authority,
                                            recipe: *recipe,
                                            target,
                                        }),
                                    _ => None,
                                };
                                if job.generation != guard.load(Ordering::Acquire) {
                                    ResultValue::Revoked
                                } else if let Some(request) = selected {
                                    let result = exchange(&mut transport, &request);
                                    ResultValue::ReservedVisible {
                                        request: Some(request),
                                        result,
                                    }
                                } else {
                                    ResultValue::ReservedVisible {
                                        request: None,
                                        result: Err(TransportFault::Unavailable),
                                    }
                                }
                            }
                        }
                    };
                    if send.send(Completion { job, result }).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            jobs,
            results,
            generation,
            running: false,
            thread,
        })
    }

    /// Blocking cleanup for the owner, NEVER the interaction thread. Closing the
    /// sole submission sender drains its at-most-one accepted job, retains the
    /// reply until the worker has exited, then drains it. Only AFTER this returns
    /// successfully may the owner construct another worker for the same path.
    pub fn stop_and_join(self) -> io::Result<()> {
        let Self {
            jobs,
            results,
            thread,
            ..
        } = self;
        drop(jobs);
        let joined = thread
            .join()
            .map_err(|_| io::Error::other("required-face worker panicked"));
        while results.try_recv().is_ok() {}
        joined
    }
}

impl Executor for Worker {
    fn revoke_before(&mut self, generation: u64) {
        self.generation.store(generation, Ordering::Release);
    }

    fn try_submit(&mut self, job: Job) -> Result<(), SubmitError> {
        if self.running {
            return Err(SubmitError::Busy);
        }
        match self.jobs.try_send(job) {
            Ok(()) => {
                self.running = true;
                Ok(())
            }
            Err(TrySendError::Full(_)) => Err(SubmitError::Busy),
            Err(TrySendError::Disconnected(_)) => Err(SubmitError::Stopped),
        }
    }

    fn try_result(&mut self) -> Result<Option<Completion>, SubmitError> {
        match self.results.try_recv() {
            Ok(value) => {
                self.running = false;
                Ok(Some(value))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(SubmitError::Stopped),
        }
    }
}

fn exchange<T: Transport>(transport: &mut T, request: &Request) -> Result<Reply, TransportFault> {
    let bytes = wire::encode_request(request).map_err(|_| TransportFault::Protocol)?;
    let mut reply = [0; wire::MAX_REPLY_BYTES + 1];
    let n = transport.exchange(&bytes, &mut reply, RPC_DEADLINE)?;
    if n > wire::MAX_REPLY_BYTES {
        return Err(TransportFault::Protocol);
    }
    wire::decode_reply(&reply[..n]).map_err(|_| TransportFault::Protocol)
}

fn inspect<T: Transport>(
    transport: &mut T,
    query: BootId,
    target: [u8; 32],
) -> Result<Reply, TransportFault> {
    let bytes = wire::encode_request(&Request::InspectTarget { query, target })
        .map_err(|_| TransportFault::Protocol)?;
    let mut buffer = [0; wire::MAX_REPLY_BYTES + 1];
    let n = transport.inspect(&bytes, &mut buffer, RPC_DEADLINE)?;
    if n > wire::MAX_REPLY_BYTES {
        return Err(TransportFault::Protocol);
    }
    let reply = wire::decode_reply(&buffer[..n]).map_err(|_| TransportFault::Protocol)?;
    match &reply {
        Reply::TargetState {
            query: q,
            target: t,
            ..
        } if *q == query && *t == target => Ok(reply),
        Reply::TargetUnavailable { query: q, .. } if *q == query => Ok(reply),
        _ => Err(TransportFault::Protocol),
    }
}

/// No timer, thread, socket, file or environment work occurs at construction.
pub struct Driver<E: Executor> {
    config: Config,
    boot: BootId,
    executor: E,
    disk_snapshot: Option<store::Snapshot>,
    maintenance_result: Option<Completion>,
    privacy_hold: bool,
    controller: Option<Controller>,
    authority: Option<Authority>,
    loaded: bool,
    initial: Option<store::Snapshot>,
    read_pending: bool,
    discover: bool,
    stopped: bool,
    restart: Option<BootId>,
    unavailable: bool,
    ambiguity_hold: bool,
    capture_possible: bool,
    visible_reserve: Option<bool>,
    eligible: bool,
    generation: u64,
    serial: u64,
    job_id: u64,
    flight: Option<Job>,
    save: Option<Persist>,
    rpc: Option<Request>,
    cancel: Option<Binding>,
    binding: Option<Binding>,
    reservation: Option<Request>,
    begin_pending: Option<Binding>,
    cue: Option<CueTicket>,
    whole: Option<(CueTicket, WholePlayback)>,
    offered: Option<Output>,
    output_pending: bool,
    playing: Option<PlaybackToken>,
    failures: u8,
    incomplete: u8,
    next_rpc_us: u64,
    next_cancel_us: u64,
    progress_at_us: u64,
    progress_key: Option<(wire::Progress, u8, u8)>,
    patience_emitted: bool,
    stall_emitted: bool,
}

impl<E: Executor> Driver<E> {
    pub fn new(config: Config, voice_boot: BootId, executor: E) -> Self {
        Self {
            config,
            boot: voice_boot,
            executor,
            disk_snapshot: None,
            maintenance_result: None,
            privacy_hold: false,
            controller: None,
            authority: None,
            loaded: false,
            initial: None,
            read_pending: config.enabled,
            discover: config.enabled,
            stopped: false,
            restart: None,
            unavailable: false,
            ambiguity_hold: false,
            capture_possible: false,
            visible_reserve: None,
            eligible: false,
            generation: 1,
            serial: 0,
            job_id: 0,
            flight: None,
            save: None,
            rpc: None,
            cancel: None,
            binding: None,
            reservation: None,
            begin_pending: None,
            cue: None,
            whole: None,
            offered: None,
            output_pending: false,
            playing: None,
            failures: 0,
            incomplete: 0,
            next_rpc_us: 0,
            next_cancel_us: 0,
            progress_at_us: 0,
            progress_key: None,
            patience_emitted: false,
            stall_emitted: false,
        }
    }

    pub(crate) fn maintenance_snapshot(&self) -> Option<&store::Snapshot> {
        (self.loaded
            && !self.eligible
            && !self.stopped
            && self.restart.is_none()
            && self.flight.is_none()
            && self.save.is_none()
            && !self.read_pending
            && self.rpc.is_none()
            && self.cancel.is_none()
            && self.reservation.is_none())
        .then_some(self.disk_snapshot.as_ref())
        .flatten()
    }
    pub(crate) fn maintenance_generation(&self) -> (BootId, u64) {
        (self.boot, self.generation)
    }
    pub(crate) fn maintenance_result(&mut self) -> Option<Completion> {
        self.maintenance_result.take()
    }
    pub(crate) fn maintenance_submit(&mut self, task: Task) -> Result<(), Error> {
        if self.flight.is_some() || self.save.is_some() || self.read_pending || self.stopped {
            return Err(Error::Busy);
        }
        let id = self.job_id.checked_add(1).ok_or(Error::Exhausted)?;
        let job = Job {
            id,
            generation: self.generation,
            task,
        };
        self.executor
            .try_submit(job.clone())
            .map_err(|_| Error::Busy)?;
        self.job_id = id;
        self.flight = Some(job);
        Ok(())
    }
    pub(crate) fn privacy_hold(&mut self) {
        self.revoke();
        self.privacy_hold = true;
        self.eligible = false;
        self.rpc = None;
        self.reservation = None;
        self.visible_reserve = None;
        self.begin_pending = None;
        self.cancel = None;
        self.cue = None;
        self.whole = None;
        self.binding = None;
        self.controller = None;
        self.initial = None;
        self.disk_snapshot = None;
        self.maintenance_result = None;
        self.capture_possible = false;
    }
    pub(crate) fn scrub_completed(&mut self, token: BootId) {
        self.disk_snapshot = Some(super::super::reconcile::final_marker(token));
    }
    pub(crate) fn activation_task(
        &self,
        boot: BootId,
        progress: PathBuf,
        before: super::super::Progress,
    ) -> Result<super::super::reconcile::Activate, Error> {
        if !self.privacy_hold || self.flight.is_some() || self.save.is_some() {
            return Err(Error::NotReady);
        }
        let snapshot = self
            .disk_snapshot
            .as_ref()
            .filter(|s| super::super::reconcile::erased(&s.bytes))
            .ok_or(Error::NotReady)?;
        let request = super::super::reconcile::Activate {
            progress,
            before,
            expected: snapshot.digest,
            next: super::super::reconcile::fresh_marker(boot),
        };
        Ok(request)
    }
    pub(crate) fn activation_completed(&mut self, next: store::Snapshot, boot: BootId) {
        self.revoke();
        self.boot = boot;
        self.privacy_hold = false;
        self.loaded = true;
        self.read_pending = false;
        self.discover = true;
        self.authority = None;
        self.initial = Some(next.clone());
        self.disk_snapshot = Some(next);
        self.unavailable = false;
        self.restart = None;
        self.failures = 0;
    }
    pub(crate) fn fresh_setup(&self) -> bool {
        self.disk_snapshot
            .as_ref()
            .is_some_and(|s| super::super::reconcile::fresh(&s.bytes))
    }
    pub(crate) fn privacy_held(&self) -> bool {
        self.privacy_hold
    }
    pub(crate) fn maintenance_loaded(&self) -> bool {
        self.loaded
    }

    pub fn state(&self) -> DriverState {
        if !self.config.enabled {
            DriverState::Disabled
        } else if self.stopped {
            DriverState::ExecutorStopped
        } else if self.restart.is_some() {
            DriverState::Bootstrapping
        } else if self.unavailable || self.privacy_hold {
            DriverState::Unavailable
        } else if self.reservation.is_some() {
            DriverState::Reserving
        } else if let Some(controller) = &self.controller {
            DriverState::Ready(controller.state())
        } else {
            DriverState::Bootstrapping
        }
    }

    pub fn authority(&self) -> Option<Authority> {
        self.authority
    }

    pub fn voice_boot(&self) -> BootId {
        self.boot
    }

    pub fn needs_light_hold(&self) -> bool {
        (self.config.enabled && (!self.loaded || self.initial.is_some() || self.restart.is_some()))
            || self.capture_possible
            || self.cancel.is_some()
            || self.flight.as_ref().is_some_and(|job| {
                matches!(
                    job.task,
                    Task::Rpc(
                        Request::Begin { .. } | Request::Cancel { .. } | Request::Release { .. }
                    )
                )
            })
    }

    pub fn has_receipt(&self) -> bool {
        self.controller
            .as_ref()
            .and_then(Controller::checkpoint)
            .is_some_and(|c| c.has_receipt())
    }

    pub fn has_checkpoint(&self) -> bool {
        self.controller
            .as_ref()
            .and_then(Controller::checkpoint)
            .is_some()
    }

    pub fn forget_target(&self) -> Option<([u8; 32], Option<BootId>)> {
        let checkpoint = self.controller.as_ref()?.checkpoint()?;
        Some((checkpoint.binding().target, checkpoint.receipt_id()))
    }

    pub fn redo_ready(&self) -> bool {
        !self.discover
            && !self.stopped
            && !self.unavailable
            && self.flight.is_none()
            && self.save.is_none()
            && self.cancel.is_none()
            && self.reservation.is_none()
            && self
                .controller
                .as_ref()
                .is_some_and(|c| matches!(c.state(), State::Idle | State::Active(Phase::RedoReady)))
    }

    /// Caller already persisted explicit redo and its existing-target rule.
    /// This is distinct from a local pause/Drop. It first makes Release/Cancel
    /// durable, never directly starts another enrollment.
    pub fn prepare_redo(&mut self, now_us: u64) -> Result<(), Error> {
        if !self.eligible
            || self.discover
            || self.restart.is_some()
            || self.stopped
            || self.unavailable
            || self.flight.is_some()
            || self.save.is_some()
            || self.reservation.is_some()
            || self.cancel.is_some()
        {
            return Err(Error::NotReady);
        }
        if self.redo_ready() {
            return Ok(());
        }
        if self.rpc.is_some()
            && self
                .controller
                .as_ref()
                .and_then(Controller::checkpoint)
                .is_some_and(|c| c.redo_pending())
        {
            return Err(Error::Busy);
        }
        self.revoke();
        self.rpc = None;
        self.begin_pending = None;
        self.ambiguity_hold = false;
        let step = self
            .controller
            .as_mut()
            .ok_or(Error::NotReady)?
            .prepare_redo();
        self.accept(step, now_us)
    }

    pub fn requires_explicit_retry(&self) -> bool {
        self.ambiguity_hold
            || self
                .controller
                .as_ref()
                .and_then(Controller::checkpoint)
                .is_some_and(|c| {
                    [Cue::Closer, Cue::Turn].iter().any(|cue| {
                        c.cue(*cue).is_some_and(|r| {
                            matches!(r.state, CueState::Started | CueState::Incomplete)
                        })
                    })
                })
    }

    /// Journal-only acknowledgement; it cannot manufacture a playback receipt.
    pub fn dismiss(&mut self, token: OutputToken) -> Result<(), Error> {
        let output = self.offered.as_ref().ok_or(Error::Stale)?;
        if output.token != token
            || !matches!(output.intent, Intent::Stall(_))
            || !self.permits(
                output,
                Context {
                    eligible: self.eligible,
                },
            )
        {
            return Err(Error::Stale);
        }
        self.offered = None;
        self.output_pending = false;
        Ok(())
    }

    /// Explicit parent-owned user retry: first revoke/cancel the old attempt and
    /// rediscover authority. The parent must wait for durable Invalidated and
    /// then call start with a fresh attempt number; this never repeats an old
    /// once-only cue or re-enrolls an already committed receipt.
    pub fn retry_after_fault(&mut self, now_us: u64) -> Result<(), Error> {
        if self.stopped
            || self.controller.as_ref().is_some_and(|c| {
                c.state() == State::Complete || c.checkpoint().is_some_and(|c| c.receipt.is_some())
            })
        {
            return Err(Error::NotReady);
        }
        self.failures = 0;
        self.unavailable = false;
        self.fence(now_us);
        self.ambiguity_hold = false;
        if let (Some(c), Some(authority)) = (&mut self.controller, self.authority)
            && c.checkpoint()
                .is_some_and(|c| c.phase != Phase::Invalidated)
        {
            let step = c.invalidate(authority, Invalidation::Cancel);
            self.accept(step, now_us)?;
        }
        Ok(())
    }

    /// Fresh attempt numbers are parent-owned, nonzero and never reused in this
    /// voice boot. Reserve is authoritative; optional names do not create IDs.
    pub fn start(&mut self, attempt_number: u64, target: Target, now_us: u64) -> Result<(), Error> {
        if !self.eligible {
            return Err(Error::Ineligible);
        }
        if self.privacy_hold
            || self.stopped
            || self.unavailable
            || self.discover
            || self.restart.is_some()
        {
            return Err(Error::NotReady);
        }
        let controller = self.controller.as_ref().ok_or(Error::NotReady)?;
        if !matches!(
            controller.state(),
            State::Idle | State::Active(Phase::Invalidated | Phase::RedoReady)
        ) || self.flight.is_some()
            || self.save.is_some()
            || self.cancel.is_some()
            || self.reservation.is_some()
        {
            return Err(Error::Busy);
        }
        if attempt_number == 0
            || controller.checkpoint().is_some_and(|c| {
                c.binding.attempt.boot == self.boot && attempt_number <= c.binding.attempt.number
            })
        {
            return Err(Error::InvalidInput);
        }
        let request = Request::Reserve {
            attempt: Attempt {
                boot: self.boot,
                number: attempt_number,
            },
            authority: self.authority.ok_or(Error::NotReady)?,
            recipe: wire::RECIPE_VERSION,
            target,
        };
        request.validate().map_err(|_| Error::InvalidInput)?;
        self.clear_presentation();
        self.binding = None;
        self.failures = 0;
        self.incomplete = 0;
        self.progress(now_us);
        self.reservation = Some(request.clone());
        self.visible_reserve = None;
        self.rpc = Some(request);
        self.next_rpc_us = now_us;
        Ok(())
    }

    pub fn start_visible(
        &mut self,
        attempt_number: u64,
        display_name: Option<wire::Name>,
        require_existing: bool,
        now_us: u64,
    ) -> Result<(), Error> {
        self.start(attempt_number, Target::New { display_name }, now_us)?;
        self.visible_reserve = Some(require_existing);
        Ok(())
    }

    /// Restore never starts itself. The parent first establishes actual current
    /// eligibility and then explicitly resumes this exact retained attempt.
    pub fn resume(&mut self, now_us: u64) -> Result<(), Error> {
        if !self.eligible {
            return Err(Error::Ineligible);
        }
        if self.discover || self.stopped || self.unavailable || self.restart.is_some() {
            return Err(Error::NotReady);
        }
        if self.requires_explicit_retry() {
            self.ambiguity_hold = true;
            self.cancel = self.binding;
            self.next_cancel_us = now_us;
            self.offer(Intent::Stall(Stall::IncompletePlayback), Permit::Local);
            return Ok(());
        }
        let step = self.controller.as_mut().ok_or(Error::NotReady)?.resume();
        self.progress(now_us);
        self.next_rpc_us = now_us;
        self.accept(step, now_us)
    }

    /// Immediate local fence. Actual privacy/reset authority remains owned by
    /// Eyes; a local eligibility loss uses Cancel, not an invented epoch. The
    /// old full binding is retained for exact cancellation, including after a
    /// late reservation acknowledgement. No output is permitted while closed.
    pub fn fence(&mut self, now_us: u64) {
        if self.privacy_hold {
            self.clear_presentation();
            return;
        }
        let ambiguous = self.requires_explicit_retry();
        let committed = self
            .controller
            .as_ref()
            .and_then(Controller::checkpoint)
            .is_some_and(|c| c.receipt.is_some());
        self.eligible = false;
        self.revoke();
        self.reservation = None;
        self.visible_reserve = None;
        self.rpc = None;
        self.begin_pending = None;
        self.ambiguity_hold |= ambiguous;
        if ambiguous && !committed {
            self.cancel = self.binding;
            self.next_cancel_us = now_us;
        }
        if !ambiguous
            && !committed
            && let (Some(c), Some(authority)) = (&mut self.controller, self.authority)
            && !matches!(c.state(), State::Idle | State::Active(Phase::Invalidated))
        {
            let step = c.invalidate(authority, Invalidation::Cancel);
            let _ = self.accept(step, now_us);
        }
        self.discover = true;
        self.next_rpc_us = now_us;
    }

    /// Rebind the service-owned driver without another worker or a blocking
    /// join. Accepted writes (including a queued tombstone or uncertainty
    /// recovery) drain before a fresh bounded Load and State discovery. Old
    /// speech and RPC results cannot authorize this boot. The caller must supply
    /// a genuinely fresh voice boot and explicitly resume after bootstrap.
    pub fn restart_for_voice(&mut self, voice_boot: BootId, now_us: u64) -> Result<(), Error> {
        if self.privacy_hold || self.stopped {
            return Err(Error::NotReady);
        }
        if voice_boot == self.boot || self.restart.is_some() {
            return Err(Error::InvalidInput);
        }
        self.revoke();
        self.eligible = false;
        self.restart = Some(voice_boot);
        self.reservation = None;
        self.visible_reserve = None;
        self.rpc = None;
        self.begin_pending = None;
        if self.controller.is_none() {
            self.read_pending = false;
        }
        self.next_rpc_us = now_us;
        self.finish_restart();
        Ok(())
    }

    fn finish_restart(&mut self) {
        if self.flight.is_some()
            || self.save.is_some()
            || self.read_pending
            || self.cancel.is_some()
        {
            return;
        }
        if self
            .controller
            .as_ref()
            .is_some_and(|c| matches!(c.state(), State::StorageFault | State::StorageUnknown))
        {
            return;
        }
        let Some(boot) = self.restart.take() else {
            return;
        };
        self.boot = boot;
        self.controller = None;
        self.authority = None;
        self.loaded = false;
        self.initial = None;
        self.disk_snapshot = None;
        self.maintenance_result = None;
        self.read_pending = self.config.enabled;
        self.discover = self.config.enabled;
        self.binding = None;
        self.unavailable = false;
        self.failures = 0;
        self.incomplete = 0;
        self.ambiguity_hold = false;
        self.capture_possible = false;
        self.progress_key = None;
        self.patience_emitted = false;
        self.stall_emitted = false;
    }

    /// Check the gate BEFORE consuming worker results. One returned output may
    /// be held by the parent, but must pass `permits` again before presentation.
    pub fn poll(&mut self, now_us: u64, context: Context) -> Option<Output> {
        if !self.config.enabled {
            return None;
        }
        if self.eligible && !context.eligible {
            self.fence(now_us);
        }
        self.eligible = context.eligible && !self.privacy_hold;
        if !self.stopped {
            match self.executor.try_result() {
                Ok(Some(completion)) => self.completed(completion, now_us),
                Ok(None) => {}
                Err(_) => self.executor_failed(),
            }
            if !self.privacy_hold {
                self.finish_restart();
                self.schedule(now_us);
                self.submit(now_us);
            }
        }
        if self.output_pending {
            self.output_pending = false;
            if let Some(output) = self.offered.as_ref()
                && self.permits(output, context)
            {
                return Some(output.clone());
            }
        }
        None
    }

    pub fn permits(&self, output: &Output, context: Context) -> bool {
        if !self.config.enabled
            || self.privacy_hold
            || self.restart.is_some()
            || !context.eligible
            || !self.eligible
            || output.token.boot != self.boot
            || output.token.generation != self.generation
            || self
                .offered
                .as_ref()
                .is_none_or(|o| o.token != output.token)
        {
            return false;
        }
        match &output.permit {
            Permit::Core(effect) => {
                !self.discover
                    && !self.unavailable
                    && !self.stopped
                    && self.controller.as_ref().is_some_and(|c| c.permits(effect))
            }
            Permit::Local => true,
        }
    }

    /// `turn` must name the actual current playback, not generated text. The
    /// parent must bind this token through its whole-playback accounting path.
    pub fn playback_started(
        &mut self,
        output: OutputToken,
        turn: u64,
    ) -> Result<PlaybackToken, Error> {
        let offered = self.offered.as_ref().ok_or(Error::Stale)?;
        if offered.token != output
            || turn == 0
            || self.playing.is_some()
            || !self.permits(
                offered,
                Context {
                    eligible: self.eligible,
                },
            )
        {
            return Err(Error::Stale);
        }
        let notice = if offered.intent == Intent::Notice {
            Some(
                self.controller
                    .as_mut()
                    .ok_or(Error::NotReady)?
                    .notice_started(turn)
                    .map_err(Error::Controller)?,
            )
        } else {
            None
        };
        let cue = match &offered.permit {
            Permit::Core(Effect::CueReady(token)) => Some(*token),
            _ => None,
        };
        let token = PlaybackToken {
            output,
            turn,
            notice,
            cue,
        };
        self.playing = Some(token);
        Ok(token)
    }

    pub fn playback_finished(
        &mut self,
        token: PlaybackToken,
        result: Playback,
        finished_us: u64,
    ) -> Result<(), Error> {
        let output = self.offered.clone().ok_or(Error::Stale)?;
        if self.playing != Some(token)
            || token.output != output.token
            || !self.permits(
                &output,
                Context {
                    eligible: self.eligible,
                },
            )
            || (result == Playback::Whole && finished_us == 0)
        {
            return Err(Error::Stale);
        }
        self.playing = None;
        self.offered = None;
        self.output_pending = false;
        if result != Playback::Whole && token.notice.is_some() {
            self.incomplete = self.incomplete.saturating_add(1);
        }
        if let Some(notice) = token.notice {
            let ticket = self.cue.ok_or(Error::Stale)?;
            if result == Playback::Whole {
                self.whole = Some((
                    ticket,
                    WholePlayback {
                        voice_boot: notice.voice_boot,
                        turn: notice.turn,
                        revision: notice.revision,
                        finished_us,
                    },
                ));
            }
            let step = self
                .controller
                .as_mut()
                .ok_or(Error::NotReady)?
                .notice_finished(notice, result, finished_us);
            self.accept(step, finished_us)?;
        } else if let Some(cue) = token.cue {
            let step = self
                .controller
                .as_mut()
                .ok_or(Error::NotReady)?
                .cue_finished(cue, result, token.turn, finished_us);
            self.accept(step, finished_us)?;
        }
        if self.incomplete >= MAX_INCOMPLETE_PLAYBACKS && result != Playback::Whole {
            self.offer(Intent::Stall(Stall::IncompletePlayback), Permit::Local);
        }
        Ok(())
    }

    /// Parent calls after a cut/unsaid success. Parent persists walk Done only
    /// after whole playback and its own matching durable progress acknowledgement.
    pub fn reoffer_success(&mut self) -> Result<(), Error> {
        let c = self.controller.as_ref().ok_or(Error::NotReady)?;
        if !self.eligible
            || self.discover
            || self.restart.is_some()
            || self.stopped
            || self.unavailable
            || c.state() != State::Complete
        {
            return Err(Error::NotReady);
        }
        let cp = c.checkpoint().ok_or(Error::NotReady)?;
        let receipt = cp.receipt.as_ref().ok_or(Error::NotReady)?.receipt_id;
        let effect = Effect::Completed {
            binding: cp.binding,
            receipt,
        };
        self.offer(Intent::Success { receipt }, Permit::Core(effect));
        Ok(())
    }

    /// Explicit storage retry only; no timer retries an uncertain or failed write.
    pub fn retry_storage(&mut self, now_us: u64) -> Result<(), Error> {
        if !self.eligible || self.stopped {
            return Err(Error::NotReady);
        }
        let step = self
            .controller
            .as_mut()
            .ok_or(Error::NotReady)?
            .retry_storage();
        self.accept(step, now_us)
    }

    /// Take ownership for off-loop shutdown. Dropping a JoinHandle is not proof
    /// of shutdown; Worker owners must call `stop_and_join` before replacement.
    pub fn into_executor(mut self) -> E {
        self.revoke();
        self.executor
    }

    fn revoke(&mut self) {
        if let Some(next) = self.generation.checked_add(1) {
            self.generation = next;
            self.executor.revoke_before(next);
        } else {
            self.stopped = true;
        }
        self.clear_presentation();
    }

    fn clear_presentation(&mut self) {
        self.offered = None;
        self.output_pending = false;
        self.playing = None;
        self.cue = None;
        self.whole = None;
    }

    fn offer(&mut self, intent: Intent, permit: Permit) {
        let Some(serial) = self.serial.checked_add(1) else {
            self.stopped = true;
            return;
        };
        self.serial = serial;
        self.offered = Some(Output {
            token: OutputToken {
                boot: self.boot,
                generation: self.generation,
                serial,
            },
            intent,
            permit,
        });
        self.output_pending = true;
    }

    fn accept(&mut self, step: Step, now_us: u64) -> Result<(), Error> {
        for effect in step.effects {
            if self.restart.is_some()
                && !matches!(
                    effect,
                    Effect::Persist(_) | Effect::ReadStorage | Effect::Cancel(_)
                )
            {
                continue;
            }
            match effect {
                Effect::Persist(p) => self.save = Some(p),
                Effect::ReadStorage => self.read_pending = true,
                Effect::Cancel(attempt) => {
                    if let Some(binding) = self.binding.filter(|b| b.attempt == attempt) {
                        self.cancel = Some(binding);
                        self.next_cancel_us = now_us;
                    }
                }
                Effect::NoticeOwed(_) => {
                    if self.incomplete >= MAX_INCOMPLETE_PLAYBACKS {
                        self.offer(Intent::Stall(Stall::IncompletePlayback), Permit::Local);
                    } else if self.cue.is_some_and(|t| t.cue == Cue::Notice) {
                        self.offer(Intent::Notice, Permit::Core(effect));
                    } else if let Some(binding) = self.binding {
                        self.rpc = Some(Request::Query { binding });
                        self.next_rpc_us = now_us;
                    }
                }
                Effect::Begin(binding) => {
                    self.capture_possible = true;
                    self.begin_pending = Some(binding);
                    if let Some((ticket, playback)) = self.notice_playback(binding) {
                        self.rpc = Some(Request::CueFinished { ticket, playback });
                    } else {
                        self.rpc = Some(Request::Query { binding });
                    }
                    self.next_rpc_us = now_us;
                }
                Effect::Query(binding) => {
                    self.rpc = Some(Request::Query { binding });
                    self.next_rpc_us = self.next_rpc_us.max(now_us);
                }
                Effect::Completed { receipt, .. } => {
                    self.capture_possible = false;
                    self.rpc = None;
                    self.cue = None;
                    self.whole = None;
                    self.offer(Intent::Success { receipt }, Permit::Core(effect));
                }
                Effect::Fault { cause, .. } => {
                    self.offer(Intent::Fault(Fault::Storage(cause)), Permit::Core(effect))
                }
                Effect::CueOwed(ticket) => {
                    let step = self
                        .controller
                        .as_mut()
                        .expect("cue has controller")
                        .cue_started(ticket);
                    self.accept(step, now_us)?;
                }
                Effect::CueReady(token) => {
                    self.cue = Some(token.ticket);
                    self.offer(cue_intent(token.ticket.cue), Permit::Core(effect));
                }
                Effect::CueWhole { ticket, playback } => {
                    self.whole = Some((ticket, playback));
                    self.rpc = Some(Request::CueFinished { ticket, playback });
                    self.next_rpc_us = now_us;
                }
                Effect::CueIncomplete(_) => self.offer(
                    Intent::Stall(Stall::IncompletePlayback),
                    Permit::Core(effect),
                ),
                Effect::Release { binding, receipt } => {
                    self.rpc = Some(Request::Release { binding, receipt });
                    self.next_rpc_us = now_us;
                }
            }
        }
        if let Some(reason) = step.refusal {
            if matches!(
                reason,
                Refusal::Binding
                    | Refusal::Authority
                    | Refusal::ReceiptConflict
                    | Refusal::StorageConflict
                    | Refusal::Proof(_)
                    | Refusal::Checkpoint(_)
            ) && self
                .offered
                .as_ref()
                .is_none_or(|o| !matches!(o.intent, Intent::Fault(_)))
            {
                self.offer(Intent::Fault(Fault::Protocol), Permit::Local);
            }
            Err(Error::Controller(reason))
        } else {
            Ok(())
        }
    }

    fn notice_playback(&self, binding: Binding) -> Option<(CueTicket, WholePlayback)> {
        if let Some(pair) = self
            .whole
            .filter(|(t, _)| t.binding == binding && t.cue == Cue::Notice)
        {
            return Some(pair);
        }
        let notice = self.controller.as_ref()?.checkpoint()?.notice?;
        Some((
            CueTicket {
                binding,
                cue: Cue::Notice,
                sequence: Cue::Notice.sequence(),
            },
            WholePlayback {
                voice_boot: notice.token.voice_boot,
                turn: notice.token.turn,
                revision: notice.token.revision,
                finished_us: notice.finished_us,
            },
        ))
    }

    fn progress(&mut self, now_us: u64) {
        self.retire_transient();
        self.progress_at_us = now_us;
        self.patience_emitted = false;
        self.stall_emitted = false;
    }

    fn retire_transient(&mut self) {
        if self.offered.as_ref().is_some_and(|o| {
            matches!(
                o.intent,
                Intent::Fault(_) | Intent::Patience | Intent::Stall(_)
            )
        }) {
            self.offered = None;
            self.output_pending = false;
            self.playing = None;
        }
    }

    fn schedule(&mut self, now_us: u64) {
        if !self.eligible
            || self.ambiguity_hold
            || self.restart.is_some()
            || self.unavailable
            || self.failures > MAX_TRANSPORT_RETRIES
        {
            return;
        }
        if self.rpc.is_none()
            && !self.discover
            && self.cue.is_none()
            && self.playing.is_none()
            && now_us >= self.next_rpc_us
            && let (Some(c), Some(binding)) = (&self.controller, self.binding)
            && matches!(
                c.state(),
                State::Active(
                    Phase::DispatchPending
                        | Phase::Collecting
                        | Phase::AwaitingLookBack
                        | Phase::Verifying
                        | Phase::CommitPending
                        | Phase::Reconciling
                )
            )
        {
            self.rpc = Some(Request::Query { binding });
        }
        if self.offered.is_none()
            && self.cue.is_none()
            && self.binding.is_some()
            && self.controller.as_ref().is_some_and(|c| {
                matches!(
                    c.state(),
                    State::Active(
                        Phase::DispatchPending
                            | Phase::Collecting
                            | Phase::AwaitingLookBack
                            | Phase::Verifying
                            | Phase::CommitPending
                            | Phase::Reconciling
                    )
                )
            })
        {
            let waited = now_us.saturating_sub(self.progress_at_us);
            if waited >= STALL_AFTER_US && !self.stall_emitted {
                self.stall_emitted = true;
                self.offer(Intent::Stall(Stall::Waiting), Permit::Local);
            } else if waited >= PATIENCE_AFTER_US && !self.patience_emitted {
                self.patience_emitted = true;
                self.offer(Intent::Patience, Permit::Local);
            }
        }
    }

    fn submit(&mut self, now_us: u64) {
        if self.flight.is_some() || self.stopped {
            return;
        }
        let task = if let Some(p) = &self.save {
            if !self
                .controller
                .as_ref()
                .is_some_and(|c| c.permits(&Effect::Persist(p.clone())))
            {
                self.executor_failed();
                return;
            }
            Task::Save(p.clone())
        } else if self.read_pending {
            Task::Load
        } else if let Some(binding) = self.cancel.filter(|_| now_us >= self.next_cancel_us) {
            Task::Rpc(Request::Cancel { binding })
        } else if self.eligible
            && self.restart.is_none()
            && !self.unavailable
            && self.failures <= MAX_TRANSPORT_RETRIES
            && now_us >= self.next_rpc_us
        {
            if self.discover {
                Task::Rpc(Request::State)
            } else if let Some(request) = &self.rpc {
                if matches!(request, Request::Reserve { .. })
                    && let Some(require_existing) = self.visible_reserve
                {
                    Task::ReserveVisible {
                        request: request.clone(),
                        require_existing,
                    }
                } else {
                    Task::Rpc(request.clone())
                }
            } else {
                return;
            }
        } else {
            return;
        };
        let Some(id) = self.job_id.checked_add(1) else {
            self.executor_failed();
            return;
        };
        let job = Job {
            id,
            generation: self.generation,
            task,
        };
        match self.executor.try_submit(job.clone()) {
            Ok(()) => {
                self.job_id = id;
                match &job.task {
                    Task::Inspect { .. } | Task::Scrub(_) | Task::Activate(_) => {
                        unreachable!("maintenance submits directly")
                    }
                    Task::Load => self.read_pending = false,
                    Task::Save(_) => self.save = None,
                    Task::Rpc(Request::Cancel { .. }) => self.cancel = None,
                    Task::Rpc(Request::State) => {}
                    Task::Rpc(_) => self.rpc = None,
                    Task::ReserveVisible { .. } => self.rpc = None,
                }
                self.flight = Some(job);
            }
            Err(SubmitError::Busy) => {}
            Err(SubmitError::Stopped) => self.executor_failed(),
        }
    }

    fn completed(&mut self, completion: Completion, now_us: u64) {
        let Some(expected) = self.flight.take() else {
            self.executor_failed();
            return;
        };
        if completion.job.id != expected.id || completion.job.generation != expected.generation {
            self.executor_failed();
            return;
        }
        if matches!(
            expected.task,
            Task::Inspect { .. } | Task::Scrub(_) | Task::Activate(_)
        ) {
            if expected.generation == self.generation {
                self.maintenance_result = Some(Completion {
                    job: expected,
                    result: completion.result,
                });
            }
            return;
        }
        match (expected.task, completion.result) {
            (Task::Load, ResultValue::Loaded(result)) => match result {
                Ok(snapshot) => {
                    self.disk_snapshot = snapshot.clone();
                    if snapshot
                        .as_ref()
                        .is_some_and(|s| super::super::reconcile::marker(&s.bytes).is_some())
                    {
                        // A voice-cycle restart may have been admitted while
                        // this load was in flight. The erased marker replaces
                        // that old controller entirely; finish its boot fence
                        // without scheduling discovery or waiting on itself.
                        self.privacy_hold();
                        if let Some(boot) = self.restart.take() {
                            self.boot = boot;
                        }
                        self.disk_snapshot = snapshot;
                        self.loaded = true;
                        self.read_pending = false;
                        return;
                    }
                    if let Some(c) = &mut self.controller {
                        let step = c.storage_resolved(snapshot);
                        let _ = self.accept(step, now_us);
                    } else {
                        // A retained but unreadable journal cannot prove that
                        // an earlier capture was cancelled. Keep the residual
                        // output hold until a valid state is established.
                        self.capture_possible |= snapshot.is_some();
                        self.initial = snapshot;
                        self.loaded = true;
                    }
                }
                Err(()) => {
                    self.unavailable = true;
                    self.offer(Intent::Fault(Fault::CheckpointRead), Permit::Local);
                }
            },
            (Task::Save(p), ResultValue::Saved(outcome)) => {
                match outcome {
                    store::WriteOutcome::Durable(digest) => {
                        self.disk_snapshot = Some(store::Snapshot {
                            digest,
                            bytes: p.bytes.clone(),
                        })
                    }
                    _ => self.disk_snapshot = None,
                }
                if let Some(c) = &mut self.controller {
                    let step = c.persisted(p.token, outcome);
                    let _ = self.accept(step, now_us);
                } else {
                    self.executor_failed();
                }
            }
            (
                Task::ReserveVisible {
                    request: original, ..
                },
                ResultValue::ReservedVisible { request, result },
            ) => {
                if expected.generation != self.generation {
                    if let (
                        Some(Request::Reserve {
                            attempt, authority, ..
                        }),
                        Ok(Reply::Reserved { binding }),
                    ) = (&request, &result)
                        && binding.attempt == *attempt
                        && binding.authority == *authority
                        && binding.validate().is_ok()
                    {
                        self.cancel = Some(*binding);
                        self.next_cancel_us = now_us;
                    }
                    return;
                }
                let Some(request) = request else {
                    // No fresh required identity is a waiting condition. Keep
                    // this same attempt number; never try a New fallback.
                    self.rpc = Some(original);
                    self.next_rpc_us = now_us.saturating_add(QUERY_INTERVAL_US);
                    if !self.stall_emitted {
                        self.stall_emitted = true;
                        self.offer(Intent::Stall(Stall::Waiting), Permit::Local);
                    }
                    return;
                };
                if !matches!((&original, &request),
                    (Request::Reserve { attempt: a, authority: x, recipe: p, .. },
                     Request::Reserve { attempt: b, authority: y, recipe: q, .. })
                    if a == b && x == y && p == q)
                {
                    self.executor_failed();
                    return;
                }
                // Pin the resolved stable ID for all same-attempt RPC retries.
                self.visible_reserve = None;
                self.reservation = Some(request.clone());
                match result {
                    Ok(reply) if reply.validate().is_ok() => self.reply(request, reply, now_us),
                    Ok(_) => self.rpc_failed(request, TransportFault::Protocol, now_us),
                    Err(fault) => self.rpc_failed(request, fault, now_us),
                }
            }
            (Task::Rpc(request), ResultValue::Reply(result)) => {
                if expected.generation != self.generation
                    && !matches!(request, Request::Cancel { .. })
                {
                    // A reservation may already exist despite a concurrent local
                    // fence. Cancel its exact returned ticket, never begin it.
                    if let (
                        Request::Reserve {
                            attempt, authority, ..
                        },
                        Ok(Reply::Reserved { binding }),
                    ) = (&request, &result)
                        && binding.attempt == *attempt
                        && binding.authority == *authority
                        && binding.validate().is_ok()
                    {
                        self.cancel = Some(*binding);
                        self.next_cancel_us = now_us;
                    }
                    return;
                }
                match result {
                    Ok(reply) if reply.validate().is_ok() => self.reply(request, reply, now_us),
                    Ok(_) => self.rpc_failed(request, TransportFault::Protocol, now_us),
                    Err(fault) => self.rpc_failed(request, fault, now_us),
                }
            }
            (Task::Rpc(_) | Task::ReserveVisible { .. }, ResultValue::Revoked) => {}
            _ => self.executor_failed(),
        }
    }

    fn reply(&mut self, request: Request, reply: Reply, now_us: u64) {
        self.next_rpc_us = now_us.saturating_add(QUERY_INTERVAL_US);
        if let Request::State = request {
            match reply {
                Reply::Authority { authority } => self.discovered(authority, now_us),
                Reply::StateUnavailable { reason } => {
                    self.rpc_failed(Request::State, unavailable_transport(reason), now_us)
                }
                _ => self.rpc_failed(Request::State, TransportFault::Protocol, now_us),
            }
            return;
        }
        if let Request::Cancel { binding } = request {
            if !matches!(reply, Reply::Cancelled { binding: b } if b == binding) {
                self.rpc_failed(
                    Request::Cancel { binding },
                    TransportFault::Protocol,
                    now_us,
                );
            } else {
                self.capture_possible = false;
                if let Some(c) = &mut self.controller
                    && c.checkpoint().is_some_and(|c| c.redo_pending())
                    && c.state() == State::Active(Phase::Invalidated)
                {
                    let step = c.redo_cancelled(binding);
                    let _ = self.accept(step, now_us);
                }
                if self.discover {
                    self.next_rpc_us = now_us;
                }
            }
            return;
        }
        if !self.eligible {
            return;
        }
        if let Request::Release { binding, receipt } = request {
            match reply {
                Reply::Released {
                    binding: b,
                    receipt: r,
                } if b == binding && r == receipt => {
                    self.capture_possible = false;
                    if let Some(c) = &mut self.controller {
                        let step = c.released(binding, receipt);
                        let _ = self.accept(step, now_us);
                    }
                }
                Reply::Unavailable {
                    attempt,
                    reason: Unavailable::Authority,
                }
                | Reply::Conflict { attempt }
                    if attempt == binding.attempt =>
                {
                    self.unavailable = true;
                    self.offer(Intent::Fault(Fault::Conflict), Permit::Local);
                }
                _ => self.rpc_failed(request, TransportFault::Protocol, now_us),
            }
            return;
        }
        if let Request::Reserve {
            attempt,
            authority,
            recipe,
            target,
        } = &request
        {
            match reply {
                Reply::Reserved { binding }
                    if binding.attempt == *attempt
                        && binding.authority == *authority
                        && binding.recipe == *recipe =>
                {
                    self.reservation = None;
                    self.binding = Some(binding);
                    if let Target::Existing { person } = target
                        && (binding.target != person.target_digest()
                            || binding.verification_bank.is_none())
                    {
                        // An older Eyes can reserve an imported identity with
                        // no original bank. Never journal/admit that setup;
                        // keep its exact ticket until cancellation is known.
                        self.capture_possible = true;
                        self.ambiguity_hold = true;
                        self.cancel = Some(binding);
                        self.next_cancel_us = now_us;
                        self.rpc = None;
                        self.unavailable = true;
                        self.offer(Intent::Fault(Fault::Protocol), Permit::Local);
                        return;
                    }
                    self.progress(now_us);
                    if let Some(c) = &mut self.controller {
                        let step = c.begin(binding);
                        let _ = self.accept(step, now_us);
                    }
                }
                Reply::Conflict { attempt: a } if a == *attempt => self.authority_conflict(now_us),
                Reply::Unavailable { attempt: a, reason } if a == *attempt => {
                    self.eyes_unavailable(reason, now_us)
                }
                _ => self.rpc_failed(request, TransportFault::Protocol, now_us),
            }
            return;
        }
        let Some(binding) = self.binding else {
            self.offer(Intent::Fault(Fault::Protocol), Permit::Local);
            return;
        };
        match reply {
            Reply::Progress {
                binding: b,
                phase,
                anchors,
                verified,
            } if b == binding
                && matches!(request, Request::Query { .. } | Request::Begin { .. }) =>
            {
                if self.progress_key != Some((phase, anchors, verified)) {
                    self.progress_key = Some((phase, anchors, verified));
                    self.progress(now_us);
                }
                self.cue = None;
                self.whole = None;
                if let Some(c) = &mut self.controller
                    && let Some(phase) = core_progress(phase)
                {
                    let step = c.progress(binding, phase);
                    let _ = self.accept(step, now_us);
                }
            }
            Reply::Verified { receipt }
                if receipt.binding == binding
                    && matches!(request, Request::Query { .. } | Request::Begin { .. }) =>
            {
                if let Some(c) = &mut self.controller {
                    let step = c.verified(*receipt);
                    let _ = self.accept(step, now_us);
                }
            }
            Reply::Absent { binding: b }
                if b == binding && matches!(request, Request::Query { .. }) =>
            {
                if let Some(c) = &mut self.controller {
                    // A healthy-state Query may also discover a lost server
                    // transaction. Reconcile durably before accepting absence.
                    if c.state() == State::Active(Phase::Reconciling) {
                        let step = c.absent(Absent::authoritative(binding));
                        let _ = self.accept(step, now_us);
                    } else {
                        let step = c.transport_lost(binding);
                        let _ = self.accept(step, now_us);
                    }
                }
            }
            Reply::CueNeeded { ticket }
                if ticket.binding == binding
                    && matches!(request, Request::Query { .. } | Request::Begin { .. }) =>
            {
                self.cue_needed(ticket, now_us)
            }
            Reply::CueAccepted { ticket, playback } if matches!(request, Request::CueFinished { ticket: t, playback: p } if t == ticket && p == playback) =>
            {
                self.cue = None;
                self.whole = None;
                self.progress(now_us);
                if ticket.cue == Cue::Notice && self.begin_pending == Some(binding) {
                    self.begin_pending = None;
                    self.rpc = Some(Request::Begin { binding });
                    self.next_rpc_us = now_us;
                } else {
                    self.rpc = Some(Request::Query { binding });
                    self.next_rpc_us = now_us;
                }
            }
            Reply::Conflict { attempt } if attempt == binding.attempt => {
                self.authority_conflict(now_us)
            }
            Reply::Unavailable { attempt, reason } if attempt == binding.attempt => {
                self.eyes_unavailable(reason, now_us)
            }
            _ => self.rpc_failed(request, TransportFault::Protocol, now_us),
        }
    }

    fn discovered(&mut self, authority: Authority, now_us: u64) {
        if !self.loaded {
            self.executor_failed();
            return;
        }
        self.discover = false;
        if let Some(old) = self.authority {
            if authority.privacy_epoch < old.privacy_epoch
                || authority.reset_generation < old.reset_generation
            {
                self.unavailable = true;
                self.offer(Intent::Fault(Fault::Conflict), Permit::Local);
                return;
            }
            if old != authority {
                if self
                    .controller
                    .as_ref()
                    .and_then(Controller::checkpoint)
                    .is_some_and(|c| c.phase() == Phase::ReleasePending)
                {
                    self.unavailable = true;
                    self.offer(Intent::Fault(Fault::Conflict), Permit::Local);
                    return;
                }
                self.revoke();
                self.rpc = None;
                self.reservation = None;
                self.begin_pending = None;
                if let Some(c) = &mut self.controller {
                    let reason = if authority.reset_generation != old.reset_generation {
                        Invalidation::Reset
                    } else {
                        Invalidation::Privacy
                    };
                    let step = c.invalidate(authority, reason);
                    let _ = self.accept(step, now_us);
                }
            }
            self.authority = Some(authority);
            if self.ambiguity_hold {
                self.offer(Intent::Stall(Stall::IncompletePlayback), Permit::Local);
            }
            return;
        }
        self.authority = Some(authority);
        let controller = if let Some(snapshot) = self.initial.take() {
            if super::Checkpoint::decode(&snapshot.bytes).is_ok_and(|c| {
                c.phase() == Phase::ReleasePending && c.binding.authority != authority
            }) {
                self.unavailable = true;
                self.offer(Intent::Fault(Fault::Conflict), Permit::Local);
                return;
            }
            if super::Checkpoint::decode(&snapshot.bytes)
                .is_ok_and(|c| c.phase == Phase::Invalidated && c.cancel_binding().is_none())
            {
                // An older inert-format tombstone does not contain the original
                // full ticket. Retain it and stay unavailable; do not guess the
                // prior authority or silently start another reservation.
                self.unavailable = true;
                self.offer(Intent::Fault(Fault::CheckpointInvalid), Permit::Local);
                return;
            }
            self.binding = super::Checkpoint::decode(&snapshot.bytes)
                .ok()
                .and_then(|c| {
                    if c.phase == Phase::Invalidated {
                        c.cancel_binding().copied()
                    } else {
                        Some(c.binding)
                    }
                });
            if super::super::reconcile::fresh(&snapshot.bytes) {
                Ok(Controller::after_erasure(
                    self.config,
                    self.boot,
                    authority,
                    snapshot.digest,
                ))
            } else {
                Controller::restore(self.config, self.boot, authority, snapshot)
            }
        } else {
            Ok(Controller::new(self.config, self.boot, authority))
        };
        match controller {
            Ok(c) => {
                self.capture_possible = c.checkpoint().is_some_and(|c| {
                    !c.has_receipt() && !matches!(c.phase(), Phase::NoticeOwed | Phase::RedoReady)
                });
                self.controller = Some(c);
            }
            Err(_) => {
                self.unavailable = true;
                self.offer(Intent::Fault(Fault::CheckpointInvalid), Permit::Local);
            }
        }
    }

    fn cue_needed(&mut self, ticket: CueTicket, now_us: u64) {
        let Some(c) = self.controller.as_ref() else {
            return;
        };
        if ticket.cue == Cue::Notice {
            if c.state() == State::Active(Phase::NoticeOwed) {
                self.cue = Some(ticket);
                if self.incomplete < MAX_INCOMPLETE_PLAYBACKS {
                    self.offer(
                        Intent::Notice,
                        Permit::Core(Effect::NoticeOwed(ticket.binding.attempt)),
                    );
                }
            } else if let Some((_, playback)) = self.notice_playback(ticket.binding) {
                self.cue = Some(ticket);
                self.whole = Some((ticket, playback));
                self.rpc = Some(Request::CueFinished { ticket, playback });
                self.next_rpc_us = now_us;
            } else {
                self.rpc_failed(
                    Request::Query {
                        binding: ticket.binding,
                    },
                    TransportFault::Protocol,
                    now_us,
                );
            }
            return;
        }
        if !matches!(
            c.state(),
            State::Active(
                Phase::DispatchPending
                    | Phase::Collecting
                    | Phase::AwaitingLookBack
                    | Phase::Verifying
                    | Phase::Reconciling
            )
        ) {
            self.rpc_failed(
                Request::Query {
                    binding: ticket.binding,
                },
                TransportFault::Protocol,
                now_us,
            );
            return;
        }
        let record = c.checkpoint().and_then(|c| c.cue(ticket.cue)).copied();
        self.cue = Some(ticket);
        self.progress(now_us);
        match record {
            Some(record) if record.ticket != ticket => {
                self.offer(Intent::Fault(Fault::Protocol), Permit::Local)
            }
            Some(record) if record.state == CueState::Whole => {
                let playback = record.whole.expect("validated cue");
                self.whole = Some((ticket, playback));
                self.rpc = Some(Request::CueFinished { ticket, playback });
                self.next_rpc_us = now_us;
            }
            Some(record) if matches!(record.state, CueState::Started | CueState::Incomplete) => {
                self.offer(Intent::Stall(Stall::IncompletePlayback), Permit::Local);
            }
            Some(_) => {
                let step = self
                    .controller
                    .as_mut()
                    .expect("checked")
                    .cue_started(ticket);
                let _ = self.accept(step, now_us);
            }
            None => {
                let step = self.controller.as_mut().expect("checked").cue_owed(ticket);
                let _ = self.accept(step, now_us);
            }
        }
    }

    fn eyes_unavailable(&mut self, reason: Unavailable, now_us: u64) {
        if reason == Unavailable::Authority {
            self.authority_conflict(now_us);
            return;
        }
        if let (Some(c), Some(binding)) = (&mut self.controller, self.binding) {
            let step = c.eyes_unavailable(binding);
            let _ = self.accept(step, now_us);
        }
        self.failures = self.failures.saturating_add(1);
        if self.reservation.is_some() {
            self.rpc = self.reservation.clone();
        }
        self.retry_same(now_us);
        self.offer(Intent::Fault(Fault::Eyes(reason)), Permit::Local);
    }

    fn authority_conflict(&mut self, now_us: u64) {
        let eligible = self.eligible;
        self.fence(now_us);
        self.eligible = eligible;
        self.offer(Intent::Fault(Fault::Conflict), Permit::Local);
    }

    fn rpc_failed(&mut self, request: Request, fault: TransportFault, now_us: u64) {
        self.failures = self.failures.saturating_add(1);
        if let Request::Cancel { binding } = request {
            // Cancel is idempotent, but its retries are finite as well. A later
            // explicit restore may replay the retained durable tombstone.
            if self.failures <= MAX_TRANSPORT_RETRIES {
                self.cancel = Some(binding);
                self.next_cancel_us =
                    now_us.saturating_add(250_000_u64 << self.failures.saturating_sub(1));
            }
        } else if matches!(request, Request::State) {
            self.discover = true;
        } else if matches!(request, Request::Reserve { .. }) {
            self.rpc = self.reservation.clone();
        } else if matches!(request, Request::Release { .. }) {
            self.rpc = Some(request);
        } else if let (Some(c), Some(binding)) = (&mut self.controller, self.binding) {
            self.begin_pending = None;
            let step = c.transport_lost(binding);
            let _ = self.accept(step, now_us);
            // Never blindly repeat Begin or a CueFinished whose reply was lost.
            // Query first; the exact saved playback may then be replayed.
            self.rpc = Some(Request::Query { binding });
        }
        self.retry_same(now_us);
        self.offer(Intent::Fault(Fault::Transport(fault)), Permit::Local);
    }

    fn retry_same(&mut self, now_us: u64) {
        if self.failures > MAX_TRANSPORT_RETRIES {
            self.rpc = None;
            self.stall_emitted = true;
            self.unavailable = true;
        } else {
            self.next_rpc_us =
                now_us.saturating_add(250_000_u64 << self.failures.saturating_sub(1));
        }
    }

    fn executor_failed(&mut self) {
        self.stopped = true;
        self.revoke();
        self.offer(Intent::Fault(Fault::Executor), Permit::Local);
    }
}

fn unavailable_transport(_: Unavailable) -> TransportFault {
    TransportFault::Unavailable
}

fn core_progress(progress: wire::Progress) -> Option<Progress> {
    match progress {
        wire::Progress::AdmissionPending => None,
        wire::Progress::Collecting => Some(Progress::Collecting),
        wire::Progress::AwaitingLookBack => Some(Progress::AwaitingLookBack),
        wire::Progress::Verifying => Some(Progress::Verifying),
        wire::Progress::CommitPending => Some(Progress::CommitPending),
    }
}

fn cue_intent(cue: Cue) -> Intent {
    match cue {
        Cue::Notice => Intent::Notice,
        Cue::Turn => Intent::Turn,
        Cue::Closer => Intent::Closer,
    }
}

#[cfg(test)]
#[path = "driver_tests.rs"]
mod tests;
