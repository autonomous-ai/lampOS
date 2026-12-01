//! Runtime bridge for the one default-off walk. Filesystem and local socket
//! work belong to one service-owned worker; interaction calls only try a lock,
//! poll a bounded acknowledgement, or submit one intent. Nothing here treats
//! an observed face as the speaker or a cue response as spoof resistance.

use super::{Delivery, Onboarding, Outcome, Step, required_face};
use lamp_msgs::required_face::Name;
use lamp_turn_owner::BootId;
use required_face::driver::{
    Context, Driver, DriverState, Intent, Output, PlaybackToken, Transport, TransportFault, Worker,
};
use serde_json::json;
use std::{
    io,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub(crate) type Shared = Arc<Mutex<ServiceDriver>>;
pub(crate) struct ServiceDriver {
    driver: Driver<Worker>,
    maintenance: super::reconcile::Maintenance,
}
impl ServiceDriver {
    pub(crate) fn new(driver: Driver<Worker>) -> Self {
        Self {
            driver,
            maintenance: Default::default(),
        }
    }
    fn maintain(
        &mut self,
        storage: &super::storage::Client,
        committed: &super::Progress,
        desired: &super::Progress,
        now_us: u64,
    ) {
        self.maintenance
            .poll(&mut self.driver, storage, committed, desired, now_us);
    }
    fn activate_erased(
        &mut self,
        storage: &super::storage::Client,
        progress: &super::Progress,
        boot: BootId,
    ) {
        self.maintenance
            .activate(&mut self.driver, storage, progress, boot);
    }
}
impl std::ops::Deref for ServiceDriver {
    type Target = Driver<Worker>;
    fn deref(&self) -> &Self::Target {
        &self.driver
    }
}
impl std::ops::DerefMut for ServiceDriver {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.driver
    }
}

/// Called by the service's privacy wait, including every unchanged closed
/// switch pass. No Onboarding session or camera permission is necessary.
pub(crate) fn maintain_idle(shared: &Shared, storage: &super::storage::Client, now_us: u64) {
    let Ok(snapshot) = storage.snapshot() else {
        return;
    };
    let Some(progress) = snapshot.progress else {
        return;
    };
    let Ok(mut service) = shared.try_lock() else {
        return;
    };
    let _ = service.poll(now_us, Context { eligible: false });
    service.maintain(storage, &progress, &progress, now_us);
}

const NOTICE: &str = "I'll learn your face so I know you and keep your memories yours.";
const CLOSER: &str = "Could you scoot a little closer? I'd love a good look at you.";
const TURN: &str = "Now turn your head a little to the left… and to the right. Perfect!";
const PATIENCE: &str = "Take your time. Just look my way, like we're chatting.";
pub(crate) const FAULT: &str = "I couldn't finish learning your face just now. Let's try again.";
/// Wording only, read when the v2 walk is constructed. It cannot enable v2,
/// change an outcome or make a healthy collection fault (#8971, 07:50 ruling).
pub(crate) const FAULT_WORDS_ENVIRONMENT: &str = "LAMP_ONBOARDING_FACE_FAULT_WORDS";

fn configured_fault_words(value: Option<&str>) -> Option<String> {
    let words = value?.trim();
    (!words.is_empty()
        && words.len() <= 240
        && !words.chars().any(char::is_control)
        && super::said_as_is(words).is_some())
    .then(|| words.to_owned())
}

/// Construct once before input starts, retained by SessionState across cycles.
/// The journal has a separate private directory and never replaces setup data.
pub(crate) fn start(progress: &Path, socket: PathBuf) -> io::Result<Shared> {
    lamp_schedule::client::validate_socket(&socket).map_err(io::Error::other)?;
    let path = checkpoint_path(progress)?;
    private_directory(path.parent().expect("checkpoint has parent"))?;
    // Also validates every ancestor without following symlinks.
    let _ = required_face::store::load(&path)?;
    let known = crate::known_faces::known_file_of(&socket);
    let transport = Socket {
        path: socket,
        eyes_uid: lamp_ipc::caller::uid_named("lampos"),
        #[cfg(test)]
        verifier: None,
        runtime: tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?,
    };
    let boot = crate::process::new_boot()?;
    let worker = Worker::start_with_known(path, Some(known), transport)?;
    Ok(Arc::new(Mutex::new(ServiceDriver::new(Driver::new(
        required_face::Config { enabled: true },
        boot,
        worker,
    )))))
}

/// The producer fence and the service worker use one canonical location.
pub(super) fn checkpoint_path(progress: &Path) -> io::Result<PathBuf> {
    let mut name = progress
        .file_name()
        .ok_or_else(|| io::Error::other("missing progress filename"))?
        .to_os_string();
    name.push(".required-face");
    Ok(progress.with_file_name(name).join("checkpoint.json"))
}

/// Startup-only creation through owned directory descriptors. Missing setup
/// parents may race the asynchronous setup store, but symlinks and `..` cannot
/// redirect creation. The existing private-store load then applies its same
/// final parent/file checks. Never run this on the interaction thread.
fn private_directory(path: &Path) -> io::Result<()> {
    use rustix::fs::{Mode, OFlags, fstat, fsync, mkdirat, open, openat};
    if !path.is_absolute() || path.as_os_str().len() > 4096 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid required-face path",
        ));
    }
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut directory = open("/", flags, Mode::empty())?;
    for component in path.components() {
        match component {
            Component::RootDir => {}
            Component::Normal(name) => {
                let next = match openat(&directory, name, flags, Mode::empty()) {
                    Ok(next) => next,
                    Err(rustix::io::Errno::NOENT) => {
                        match mkdirat(&directory, name, Mode::RWXU) {
                            Ok(()) => fsync(&directory)?,
                            Err(rustix::io::Errno::EXIST) => {}
                            Err(error) => return Err(error.into()),
                        }
                        openat(&directory, name, flags, Mode::empty())?
                    }
                    Err(error) => return Err(error.into()),
                };
                directory = next;
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid required-face path",
                ));
            }
        }
    }
    let metadata = fstat(&directory)?;
    if metadata.st_uid != rustix::process::geteuid().as_raw() || metadata.st_mode & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "required-face directory is not owned and private",
        ));
    }
    fsync(&directory)?;
    Ok(())
}

/// Only after the interaction service has stopped and all walk handles dropped.
pub(crate) fn finish(shared: Shared) -> io::Result<()> {
    let driver = Arc::try_unwrap(shared)
        .map_err(|_| io::Error::other("required-face service still borrowed"))?
        .into_inner()
        .map_err(|_| io::Error::other("required-face service poisoned"))?;
    driver.driver.into_executor().stop_and_join()
}

#[cfg(test)]
type PeerVerifier = fn(Option<&lamp_ipc::caller::Caller>, Option<u32>) -> bool;

struct Socket {
    path: PathBuf,
    eyes_uid: Option<u32>,
    #[cfg(test)]
    verifier: Option<PeerVerifier>,
    runtime: tokio::runtime::Runtime,
}

impl Transport for Socket {
    fn inspect(
        &mut self,
        request: &[u8],
        reply: &mut [u8],
        deadline: Duration,
    ) -> Result<usize, TransportFault> {
        self.exchange_checked(request, reply, deadline, true)
    }
    fn exchange(
        &mut self,
        request: &[u8],
        reply: &mut [u8],
        deadline: Duration,
    ) -> Result<usize, TransportFault> {
        self.exchange_checked(request, reply, deadline, false)
    }
}
impl Socket {
    fn exchange_checked(
        &mut self,
        request: &[u8],
        reply: &mut [u8],
        deadline: Duration,
        authenticate: bool,
    ) -> Result<usize, TransportFault> {
        self.runtime.block_on(async {
            tokio::time::timeout(deadline, async {
                let mut stream = tokio::net::UnixStream::connect(&self.path)
                    .await
                    .map_err(|_| TransportFault::Unavailable)?;
                if authenticate {
                    let standard = stream.into_std().map_err(|_| TransportFault::Io)?;
                    let peer = lamp_ipc::caller::of_stream(&standard);
                    let permitted = lamp_ipc::caller::is_unit_as(
                        peer.as_ref(),
                        self.eyes_uid,
                        "lamp-eyes.service",
                    );
                    #[cfg(test)]
                    let permitted = self
                        .verifier
                        .map_or(permitted, |verify| verify(peer.as_ref(), self.eyes_uid));
                    if !permitted {
                        return Err(TransportFault::Unavailable);
                    }
                    stream = tokio::net::UnixStream::from_std(standard)
                        .map_err(|_| TransportFault::Io)?;
                }
                stream
                    .write_all(request)
                    .await
                    .map_err(|_| TransportFault::Io)?;
                stream
                    .write_all(b"\n")
                    .await
                    .map_err(|_| TransportFault::Io)?;
                let mut used = 0;
                loop {
                    if used == reply.len() {
                        return Err(TransportFault::Protocol);
                    }
                    let read = stream
                        .read(&mut reply[used..])
                        .await
                        .map_err(|_| TransportFault::Io)?;
                    if read == 0 {
                        return Err(TransportFault::Protocol);
                    }
                    if let Some(end) = reply[used..used + read]
                        .iter()
                        .position(|byte| *byte == b'\n')
                    {
                        if end + 1 != read {
                            return Err(TransportFault::Protocol);
                        }
                        return Ok(used + end);
                    }
                    used += read;
                }
            })
            .await
            .map_err(|_| TransportFault::Timeout)?
        })
    }
}

#[derive(Clone, Copy, Default)]
enum Recovery {
    #[default]
    None,
    Offered,
    Playing {
        boot: BootId,
        turn: u64,
    },
    RetryPending,
    Declined,
}

#[derive(Clone, Copy)]
struct FaultBudget {
    generation: u64,
    attempt: u64,
    count: u8,
}

#[derive(Default)]
pub(super) struct Flow {
    fault_words: Option<String>,
    shared: Option<Shared>,
    boot: Option<BootId>,
    eligible: bool,
    gate_eligible: bool,
    face_present: bool,
    started: bool,
    wanted_attempt: Option<u64>,
    pending: Option<Output>,
    playing: Option<(BootId, u64, PlaybackToken, Intent)>,
    /// Retain the actual receipt across a busy local owner lock. Its original
    /// boot, turn and completion time never change while it waits.
    finished: Option<(BootId, u64, Delivery, u64)>,
    pub(super) bindable: bool,
    fault_said: bool,
    /// One current, fully played fault can be answered with a natural yes.
    /// Its first microphone read completion must follow this receipt. The
    /// coordinator separately proves whole read intervals clear of playback.
    finished_fault: Option<(FaultBudget, u64)>,
    fault_fenced: bool,
    failed: bool,
    retryable: bool,
    recovery: Recovery,
    fault_budget: Option<FaultBudget>,
    restart_pending: bool,
    fence_pending: bool,
    residual_light_hold: bool,
    erasure_fenced: bool,
    erased_redo_pending: bool,
    // The service thread owns marker transitions. Contention must preserve its
    // last observed startup gate; final output admission still checks Driver.
    marker_ready: bool,
}

impl Flow {
    pub(super) fn confirm_erased_redo(&mut self) -> bool {
        let Some(shared) = &self.shared else {
            return true;
        };
        let Ok(service) = shared.try_lock() else {
            return false;
        };
        if !service.privacy_held() {
            return true;
        }
        if !service.maintenance.settled() {
            return false;
        }
        self.erased_redo_pending = true;
        true
    }
    pub(super) fn shared_ready(&self) -> bool {
        self.shared.as_ref().is_none_or(|shared| {
            shared.try_lock().map_or(self.marker_ready, |driver| {
                driver.maintenance_loaded() && !driver.privacy_held()
            })
        })
    }
    pub(super) fn configure_words(&mut self) {
        self.fault_words =
            configured_fault_words(std::env::var(FAULT_WORDS_ENVIRONMENT).ok().as_deref());
    }

    fn fault_words(&self) -> &str {
        self.fault_words.as_deref().unwrap_or(FAULT)
    }

    fn require_retry(&mut self) {
        if !self.retryable {
            self.fault_said = false;
            self.finished_fault = None;
        }
        self.retryable = true;
    }

    /// Only this process's last reserved fault or proved retry may cross a
    /// paused budget. A retry still waits for its durable reset before work;
    /// a new process has neither this presentation allowance nor input proof.
    fn fault_presentation_pending(&self) -> bool {
        self.fault_budget.is_some()
            || matches!(
                self.recovery,
                Recovery::Offered | Recovery::Playing { .. } | Recovery::RetryPending
            )
    }

    pub(super) fn forget_target(&self) -> Option<([u8; 32], Option<BootId>)> {
        self.shared.as_ref()?.try_lock().ok()?.forget_target()
    }
    /// Residual capture survives presentation loss. A contended owner lock
    /// cannot release the blank ring before exact cancellation is observed.
    pub(super) fn needs_light_hold(&self) -> bool {
        self.residual_light_hold || self.fence_pending
    }

    pub(super) fn binding(&self) -> Option<(BootId, u64)> {
        self.playing
            .map(|(boot, turn, _, _)| (boot, turn))
            .or(match self.recovery {
                Recovery::Playing { boot, turn } => Some((boot, turn)),
                _ => None,
            })
    }

    fn clear_presentation(&mut self) {
        self.eligible = false;
        self.gate_eligible = false;
        self.pending = None;
        self.playing = None;
        self.finished = None;
        self.fault_budget = None;
        self.finished_fault = None;
        self.bindable = false;
        self.started = false;
        self.wanted_attempt = None;
        // Losing presentation authority must not undo a person's decline.
        if !matches!(self.recovery, Recovery::Declined) {
            self.recovery = Recovery::None;
        }
    }
}

impl Onboarding {
    pub(crate) fn attach_required_face(
        &mut self,
        shared: Option<Shared>,
        boot: BootId,
        now_us: u64,
    ) {
        if !self.walk_v2 {
            return;
        }
        self.face_flow.shared = shared;
        self.face_flow.boot = Some(boot);
        self.face_flow.marker_ready = false;
        self.face_flow.clear_presentation();
        self.face_flow.restart_pending = true;
        self.face_flow.failed = false;
        self.face_flow.retryable = false;
        self.face_flow.fault_said = false;
        self.face_flow.fence_pending = false;
        // Conservatively retain the hold until the shared worker is inspected.
        self.face_flow.residual_light_hold = self.face_flow.shared.is_some();
        // Lock contention is retried by poll before any old output is consumed.
        let _ = now_us;
    }

    /// Must run every interaction pass, before any speech binding. `permitted`
    /// is the current real privacy/keeper gate. The ring acknowledgement is
    /// required before the face phase starts, not inferred from a sent command.
    pub(crate) fn poll_required_face(
        &mut self,
        now_us: u64,
        permitted: bool,
        light_ready: bool,
        face_present: bool,
    ) {
        if !self.walk_v2 {
            return;
        }
        if let Some(shared) = self.face_flow.shared.clone()
            && let Ok(mut service) = shared.try_lock()
        {
            service.maintain(&self.storage, &self.committed, &self.desired, now_us);
            self.face_flow.marker_ready = service.maintenance_loaded() && !service.privacy_held();
            if self.face_flow.erased_redo_pending && !service.privacy_held() {
                self.face_flow.erased_redo_pending = false;
                self.face_flow.erasure_fenced = false;
                self.face_flow.restart_pending = false;
            }
            if self.face_flow.erased_redo_pending
                && self.desired == self.committed
                && self.committed.walk_v2_face_redo
                && self.committed.walk_v2_face_scrub.is_none()
                && self.storage_idle()
                && service.maintenance.settled()
                && let Some(boot) = self.face_flow.boot
            {
                if service.privacy_held() {
                    service.activate_erased(&self.storage, &self.committed, boot);
                } else {
                    self.face_flow.erased_redo_pending = false;
                    self.face_flow.erasure_fenced = false;
                    self.face_flow.restart_pending = false;
                }
            }
            if service.privacy_held() {
                let _ = service.poll(now_us, Context { eligible: false });
                service.maintain(&self.storage, &self.committed, &self.desired, now_us);
                drop(service);
                self.clear_reconciled_face();
                return;
            }
        }
        self.face_flow.face_present = face_present;
        let presentation_current = self.walk_start_allowed()
            && self.face_light_hold()
            && self.committed.walk_v2_name_decided
            && !self.voice_paused
            && !self.storage_failed
            && self
                .led
                .as_ref()
                .is_some_and(|led| led.step == Step::WhoYouAre && led.asked_us.is_some());
        let active = presentation_current
            && ((!self.desired.walk_v2_face_fault_paused
                && !self.committed.walk_v2_face_fault_paused)
                || self.face_flow.fault_presentation_pending());
        let eligible = active && permitted && light_ready && face_present;
        // The final fault pauses capture and clears gate_eligible, but its
        // completed receipt still needs current input authority. Revocation
        // cannot depend on a capture gate that is already closed by the budget.
        let receipt_revoked = self.face_flow.finished_fault.is_some()
            && !(presentation_current && permitted && light_ready && face_present);
        if (self.face_flow.gate_eligible && !eligible) || receipt_revoked {
            self.face_flow.clear_presentation();
            self.face_flow.fence_pending = true;
        }
        self.face_flow.eligible = eligible;
        self.face_flow.gate_eligible = eligible;
        let context = Context {
            eligible: self.face_flow.eligible,
        };
        let Some(shared) = self.face_flow.shared.clone() else {
            if active {
                self.face_flow.failed = true;
            }
            return;
        };
        let Ok(mut driver) = shared.try_lock() else {
            self.face_flow.eligible = false;
            // Keep an actual receipt, but make old presentation unavailable
            // while the owning driver cannot be checked.
            return;
        };
        if self.face_flow.restart_pending {
            let Some(boot) = self.face_flow.boot else {
                self.face_flow.failed = true;
                return;
            };
            if driver.voice_boot() != boot && driver.restart_for_voice(boot, now_us).is_err() {
                self.face_flow.failed = true;
                return;
            }
            self.face_flow.restart_pending = false;
        }
        if self.face_flow.fence_pending {
            if driver.requires_explicit_retry() {
                self.face_flow.require_retry();
            }
            driver.fence(now_us);
            self.face_flow.fence_pending = false;
        }
        if let Some(output) = driver.poll(now_us, context) {
            match output.intent {
                Intent::Stall(reason) => {
                    if reason == required_face::driver::Stall::IncompletePlayback {
                        self.face_flow.require_retry();
                    }
                    self.records
                        .push(json!({"kind":"onboarding_face_incomplete",
                        "reason":format!("{reason:?}"),"at_us":now_us}));
                    let _ = driver.dismiss(output.token);
                    if reason == required_face::driver::Stall::IncompletePlayback
                        && !self.face_flow.fault_fenced
                    {
                        self.face_flow.fault_fenced = true;
                        driver.fence(now_us);
                    }
                }
                Intent::Fault(reason) => {
                    self.face_flow.failed = true;
                    self.face_flow.require_retry();
                    self.records.push(json!({"kind":"onboarding_face_fault",
                        "reason":format!("{reason:?}"),"at_us":now_us}));
                    // A failed transaction cannot resume capture by itself.
                    // Speak through the local, durably budgeted fallback, not
                    // a pending driver token that a failed bind could replay.
                    self.face_flow.pending = None;
                    self.face_flow.playing = None;
                    self.face_flow.finished = None;
                    self.face_flow.bindable = false;
                    if !self.face_flow.fault_fenced {
                        self.face_flow.fault_fenced = true;
                        driver.fence(now_us);
                    }
                }
                _ => self.face_flow.pending = Some(output),
            }
        }
        self.face_flow.residual_light_hold = driver.needs_light_hold();
        if self.desired.walk_v2_face_redo || self.committed.walk_v2_face_redo {
            self.face_flow.pending = None;
            self.face_flow.playing = None;
            self.face_flow.finished = None;
            self.face_flow.bindable = false;
            self.face_flow.started = false;
            self.face_flow.wanted_attempt = None;
            self.face_flow.retryable = false;
            self.face_flow.recovery = Recovery::None;
            self.face_flow.fault_budget = None;
            self.face_flow.finished_fault = None;
            // Parent confirmation must reach its matching durable progress
            // acknowledgement before any release/cancel handshake begins.
            if !context.eligible || !self.committed.walk_v2_face_redo {
                return;
            }
            if (driver.has_receipt() || (!driver.has_checkpoint() && !driver.fresh_setup()))
                && !self.desired.walk_v2_face_existing_required
            {
                self.desired.walk_v2_face_existing_required = true;
                self.save();
                return;
            }
            if self.desired.walk_v2_face_existing_required
                != self.committed.walk_v2_face_existing_required
            {
                return;
            }
            if driver.redo_ready() {
                if self.desired.walk_v2_face_redo {
                    self.desired.walk_v2_face_redo = false;
                    self.face_flow.failed = false;
                    self.face_flow.fault_said = false;
                    self.save();
                }
            } else {
                let _ = driver.prepare_redo(now_us);
            }
            self.face_flow.residual_light_hold = driver.needs_light_hold();
            return;
        }
        if self
            .face_flow
            .pending
            .as_ref()
            .is_some_and(|output| !driver.permits(output, context))
        {
            self.face_flow.pending = None;
            self.face_flow.bindable = false;
            self.face_flow.playing = None;
        }
        // Consume the retained actual receipt only after this pass's authority
        // fences. Drop the mutex before the helper takes its nonblocking lock.
        if context.eligible && self.face_flow.finished.is_some() {
            drop(driver);
            if let Some((boot, turn, delivery, finished_us)) = self.face_flow.finished {
                self.required_face_finished(boot, turn, delivery, finished_us);
            }
            return;
        }
        // Only a correlated, outside-playback person input queues this request.
        // Its budget reset must be durable before cancelling/reserving anew.
        if matches!(self.face_flow.recovery, Recovery::RetryPending) {
            if context.eligible
                && self.desired.walk_v2_face_fault_lines == self.committed.walk_v2_face_fault_lines
                && driver.retry_after_fault(now_us).is_ok()
            {
                self.face_flow.failed = false;
                self.face_flow.retryable = false;
                self.face_flow.fault_said = false;
                self.face_flow.started = false;
                self.face_flow.wanted_attempt = None;
                self.face_flow.pending = None;
                self.face_flow.playing = None;
                self.face_flow.finished = None;
                self.face_flow.bindable = false;
                self.face_flow.recovery = Recovery::None;
                self.face_flow.fault_budget = None;
            }
            return;
        }
        if self.face_flow.started
            && matches!(
                driver.state(),
                DriverState::Ready(required_face::State::Active(
                    required_face::Phase::Invalidated
                ))
            )
            && !driver.needs_light_hold()
        {
            self.face_flow.started = false;
        }
        if !context.eligible
            || self.face_flow.started
            || self.face_flow.failed
            || self.face_flow.retryable
        {
            return;
        }
        match driver.state() {
            DriverState::Ready(required_face::State::RecoveryHold) => {
                if driver.resume(now_us).is_ok() {
                    self.face_flow.started = true;
                }
            }
            DriverState::Ready(required_face::State::Complete) => {
                if driver.reoffer_success().is_ok() {
                    self.face_flow.started = true;
                }
            }
            DriverState::Ready(
                required_face::State::Idle
                | required_face::State::Active(
                    required_face::Phase::Invalidated | required_face::Phase::RedoReady,
                ),
            ) => {
                let number = if let Some(number) = self.face_flow.wanted_attempt {
                    number
                } else {
                    let Some(number) = self.desired.walk_v2_face_attempts.checked_add(1) else {
                        self.face_flow.failed = true;
                        return;
                    };
                    self.desired.walk_v2_face_attempts = number;
                    self.face_flow.wanted_attempt = Some(number);
                    self.save();
                    return;
                };
                if self.committed.walk_v2_face_attempts != number {
                    return;
                }
                let display_name = match self.committed.owner.as_deref().map(Name::new).transpose()
                {
                    Ok(name) => name,
                    Err(_) => {
                        self.face_flow.failed = true;
                        return;
                    }
                };
                if driver
                    .start_visible(
                        number,
                        display_name,
                        self.committed.walk_v2_face_existing_required,
                        now_us,
                    )
                    .is_ok()
                {
                    self.face_flow.started = true;
                    self.face_flow.fault_fenced = false;
                    self.records
                        .push(json!({"kind":"onboarding_face_attempt","gate":"trial_cue",
                        "speaking":"unavailable","blur":"not_applied_in_trial","at_us":now_us}));
                }
            }
            DriverState::Unavailable | DriverState::ExecutorStopped => self.face_flow.failed = true,
            _ => {}
        }
    }

    /// Consume the allowance durably before handing any fault sentence to the
    /// speaker. A failed bind, missing receipt or restart cannot refund it.
    fn reserve_face_fault_line(&mut self, now_us: u64) -> bool {
        if let Some(budget) = self.face_flow.fault_budget {
            if budget.generation != self.desired.walk_v2_evidence_generation
                || budget.attempt != self.desired.walk_v2_face_attempts
                || budget.count != self.desired.walk_v2_face_fault_lines
            {
                self.face_flow.fault_budget = None;
                return false;
            }
            return budget.generation == self.committed.walk_v2_evidence_generation
                && budget.attempt == self.committed.walk_v2_face_attempts
                && budget.count == self.committed.walk_v2_face_fault_lines
                && self.storage_idle();
        }
        if self.desired.walk_v2_face_fault_lines >= 2 {
            self.pause_face_faults(now_us);
            return false;
        }
        if !self.storage_idle()
            || self.desired.walk_v2_face_fault_lines != self.committed.walk_v2_face_fault_lines
            || self.desired.walk_v2_face_attempts != self.committed.walk_v2_face_attempts
            || self.desired.walk_v2_evidence_generation
                != self.committed.walk_v2_evidence_generation
        {
            return false;
        }
        self.desired.walk_v2_face_fault_lines += 1;
        self.face_flow.finished_fault = None;
        self.face_flow.fault_budget = Some(FaultBudget {
            generation: self.desired.walk_v2_evidence_generation,
            attempt: self.desired.walk_v2_face_attempts,
            count: self.desired.walk_v2_face_fault_lines,
        });
        if self.desired.walk_v2_face_fault_lines == 2 {
            // Persist the quiet stop in the same write as the final allowance,
            // before offering it. Missing playback or a failed bind cannot
            // leave an active attempt, and a restart cannot refund the line.
            self.desired.walk_v2_face_fault_paused = true;
            self.face_flow.fence_pending = true;
            self.records.push(json!({"kind":"onboarding_face_paused",
                "why":"fault_limit","at_us":now_us}));
        }
        self.save();
        false
    }

    fn pause_face_faults(&mut self, now_us: u64) {
        if !self.desired.walk_v2_face_fault_paused {
            self.desired.walk_v2_face_fault_paused = true;
            self.save();
            self.records.push(json!({"kind":"onboarding_face_paused",
                "why":"fault_limit","at_us":now_us}));
        }
        self.fence_required_face(now_us);
        self.face_flow.require_retry();
        self.face_flow.fault_said = true;
    }

    pub(crate) fn required_face_binding(&self) -> Option<(BootId, u64)> {
        self.face_flow.binding()
    }

    pub(crate) fn required_face_offer_pending(&self) -> bool {
        self.face_flow.bindable
    }

    pub(super) fn required_face_line(&mut self, can_speak: bool, now_us: u64) -> Option<String> {
        if !can_speak
            || !self.face_flow.eligible
            || !self.face_flow.face_present
            || ((self.desired.walk_v2_face_fault_paused
                || self.committed.walk_v2_face_fault_paused)
                && !self.face_flow.fault_presentation_pending())
            || self.face_flow.playing.is_some()
            || matches!(
                self.face_flow.recovery,
                Recovery::Playing { .. } | Recovery::RetryPending | Recovery::Declined
            )
            || self.desired.walk_v2_face_redo
            || self.committed.walk_v2_face_redo
        {
            return None;
        }
        let Some(output) = self.face_flow.pending.as_ref() else {
            if (self.face_flow.failed || self.face_flow.retryable) && !self.face_flow.fault_said {
                if !self.reserve_face_fault_line(now_us) {
                    return None;
                }
                self.face_flow.fault_budget = None;
                self.face_flow.fault_said = true;
                self.face_flow.bindable = true;
                self.face_flow.recovery = Recovery::Offered;
                return super::said_as_is(self.face_flow.fault_words());
            }
            return None;
        };
        let shared = self.face_flow.shared.as_ref()?;
        let driver = shared.try_lock().ok()?;
        if !driver.permits(
            output,
            Context {
                eligible: self.face_flow.eligible,
            },
        ) {
            return None;
        }
        let words = match output.intent {
            Intent::Notice => NOTICE.to_owned(),
            Intent::Closer => CLOSER.to_owned(),
            Intent::Turn => TURN.to_owned(),
            Intent::Patience => PATIENCE.to_owned(),
            Intent::Success { .. } => self.committed.owner.as_deref().map_or_else(
                || "Got it! I'll know you from now on.".to_owned(),
                |name| format!("Got it, {name}! I'll know you from now on."),
            ),
            // Faults are converted to the local budgeted fallback by poll.
            Intent::Fault(_) => return None,
            Intent::Stall(_) => return None,
        };
        let line = super::said_as_is(&words)?;
        self.face_flow.bindable = true;
        Some(line)
    }

    pub(super) fn bind_required_face(&mut self, boot: BootId, turn: u64) -> bool {
        let bindable = std::mem::take(&mut self.face_flow.bindable);
        if !bindable
            || turn == 0
            || self.face_flow.boot != Some(boot)
            || !self.face_flow.eligible
            || !self.face_flow.face_present
        {
            if matches!(self.face_flow.recovery, Recovery::Offered) {
                self.face_flow.clear_presentation();
                self.face_flow.fence_pending = true;
            }
            return false;
        }
        if matches!(self.face_flow.recovery, Recovery::Offered) && self.face_flow.pending.is_none()
        {
            self.face_flow.recovery = Recovery::Playing { boot, turn };
            return true;
        }
        let Some(output) = self.face_flow.pending.as_ref() else {
            return false;
        };
        let Some(shared) = self.face_flow.shared.as_ref() else {
            return false;
        };
        let Ok(mut driver) = shared.try_lock() else {
            return false;
        };
        if !driver.permits(
            output,
            Context {
                eligible: self.face_flow.eligible,
            },
        ) {
            return false;
        }
        let Ok(playback) = driver.playback_started(output.token, turn) else {
            return false;
        };
        self.face_flow.playing = Some((boot, turn, playback, output.intent));
        true
    }

    pub(super) fn required_face_finished(
        &mut self,
        boot: BootId,
        turn: u64,
        delivery: Delivery,
        now_us: u64,
    ) {
        let Some((playing_boot, playing_turn)) = self.face_flow.binding() else {
            return;
        };
        if (playing_boot, playing_turn) != (boot, turn) {
            return;
        }
        let completion = (boot, turn, delivery, now_us);
        if self
            .face_flow
            .finished
            .is_some_and(|first| first != completion)
        {
            return;
        }
        let finished_fault = (matches!(self.face_flow.recovery, Recovery::Playing { .. })
            && matches!(delivery, Delivery::Whole | Delivery::Gapped)
            && now_us != 0)
            .then_some((
                FaultBudget {
                    generation: self.desired.walk_v2_evidence_generation,
                    attempt: self.desired.walk_v2_face_attempts,
                    count: self.desired.walk_v2_face_fault_lines,
                },
                now_us,
            ));
        if !self.face_flow.eligible {
            if self.face_flow.gate_eligible {
                self.face_flow.finished.get_or_insert(completion);
                // A busy owner lock may defer receipt processing, but it must
                // not make a subsequent proved person reply disappear.
                self.face_flow.finished_fault = finished_fault;
            }
            return;
        }
        if matches!(self.face_flow.recovery, Recovery::Playing { .. }) {
            self.face_flow.finished = None;
            self.face_flow.recovery = Recovery::None;
            // Playback is never an input command, including our own retry words.
            if self.desired.walk_v2_face_fault_lines >= 2 {
                self.pause_face_faults(now_us);
            }
            self.face_flow.finished_fault = finished_fault;
            return;
        }
        let Some((_, _, token, intent)) = self.face_flow.playing else {
            return;
        };
        let Some(shared) = self.face_flow.shared.clone() else {
            return;
        };
        let Ok(mut driver) = shared.try_lock() else {
            self.face_flow.finished.get_or_insert(completion);
            return;
        };
        self.face_flow.finished = None;
        self.face_flow.playing = None;
        let playback = match delivery {
            // Gapped playback resumed and delivered every word.
            Delivery::Whole | Delivery::Gapped => required_face::Playback::Whole,
            Delivery::Unsaid => required_face::Playback::Unsaid,
            Delivery::Cut => required_face::Playback::Cut,
        };
        if !self.face_flow.eligible || driver.playback_finished(token, playback, now_us).is_err() {
            return;
        }
        self.face_flow.pending = None;
        if let Intent::Success { receipt } = intent {
            if playback == required_face::Playback::Whole {
                let Some((target, Some(kept))) = driver.forget_target() else {
                    return;
                };
                if kept != receipt {
                    return;
                }
                self.required_face_complete = true;
                self.desired.walk_v2_face_receipt = Some(receipt);
                self.desired.walk_v2_face_target = Some(target);
                self.records.push(json!({"kind":"onboarding_face_verified",
                    "gate":"trial_cue","challenge_response":"observed","success_playback":"whole","at_us":now_us}));
                self.finish(Step::WhoYouAre, Outcome::Done, None, now_us);
            } else {
                let _ = driver.reoffer_success();
            }
        }
        if matches!(intent, Intent::Fault(_)) {
            self.face_flow.fault_said = true;
        }
    }

    pub(super) fn required_face_retry_heard(&mut self, words: &str, now_us: u64) -> bool {
        self.required_face_recovery_heard(words, now_us, None)
    }

    /// Called only after the coordinator joins a correlated person transcript
    /// to current original capture intervals wholly outside lamp playback.
    pub(crate) fn required_face_retry_person(
        &mut self,
        words: &str,
        capture_first_read_us: u64,
        now_us: u64,
    ) -> bool {
        self.required_face_recovery_heard(words, now_us, Some(capture_first_read_us))
    }

    fn required_face_recovery_heard(
        &mut self,
        words: &str,
        now_us: u64,
        person_capture: Option<u64>,
    ) -> bool {
        if !self.walk_v2 || !self.face_light_hold() {
            return false;
        }
        let Some(words) = super::walk_v2::command_words(words) else {
            return false;
        };
        // Declining a promised retry also revokes its in-flight sentence or
        // fresh attempt. The normal walk parser still handles pause/redo.
        if matches!(
            words.as_str(),
            "no" | "no thanks"
                | "no thank you"
                | "don't retry"
                | "do not retry"
                | "don't try again"
                | "do not try again"
                | "never mind"
                | "nevermind"
        ) || matches!(
            super::walk_v2::talk_asked(&words, self.voice_paused),
            Some(
                super::walk_v2::Talk::Pause
                    | super::walk_v2::Talk::Skip
                    | super::walk_v2::Talk::StartOver
            )
        ) {
            self.desired.walk_v2_face_fault_paused = true;
            self.save();
            self.fence_required_face(now_us);
            self.face_flow.require_retry();
            self.face_flow.fault_said = true;
            self.face_flow.recovery = Recovery::Declined;
            return false;
        }
        let explicit_retry = matches!(words.as_str(), "try again" | "let's try again" | "retry");
        let natural_reply = matches!(words.as_str(), "okay" | "sure" | "yes" | "alright")
            && self.face_flow.face_present
            && !self.desired.walk_v2_face_redo
            && !self.committed.walk_v2_face_redo
            && self
                .face_flow
                .finished_fault
                .is_some_and(|(fault, finished_us)| {
                    person_capture.is_some_and(|captured_us| captured_us > finished_us)
                        && fault.generation == self.desired.walk_v2_evidence_generation
                        && fault.generation == self.committed.walk_v2_evidence_generation
                        && fault.attempt == self.desired.walk_v2_face_attempts
                        && fault.attempt == self.committed.walk_v2_face_attempts
                        && fault.count == self.desired.walk_v2_face_fault_lines
                        && fault.count == self.committed.walk_v2_face_fault_lines
                });
        if !person_capture.is_some_and(|captured_us| captured_us != 0 && captured_us <= now_us)
            || !(self.face_flow.failed
                || self.face_flow.retryable
                || self.desired.walk_v2_face_fault_paused
                || self.committed.walk_v2_face_fault_paused)
            || !(explicit_retry || natural_reply)
        {
            return false;
        }
        // The explicit request supersedes any old speech receipt, including
        // one retained while the driver was busy. Otherwise a local recovery
        // receipt could outlive its binding and block the queued retry forever.
        self.face_flow.pending = None;
        self.face_flow.playing = None;
        self.face_flow.finished = None;
        self.face_flow.bindable = false;
        self.face_flow.fault_budget = None;
        self.face_flow.finished_fault = None;
        self.desired.walk_v2_face_fault_lines = 0;
        self.desired.walk_v2_face_fault_paused = false;
        self.save();
        self.face_flow.recovery = Recovery::RetryPending;
        true
    }

    fn clear_reconciled_face(&mut self) {
        self.face_flow.marker_ready = false;
        if self.face_flow.erasure_fenced {
            return;
        }
        self.face_flow.erasure_fenced = true;
        self.face_flow.clear_presentation();
        self.face_flow.failed = false;
        self.face_flow.retryable = false;
        self.face_flow.residual_light_hold = false;
        self.face_flow.fence_pending = false;
        self.required_face_complete = false;
        self.face_saved_name = None;
        self.face_saved_unasked = false;
        self.playing = None;
        self.words_turn = None;
        self.playing_words.clear();
        self.owed = None;
        self.owed_after = None;
        self.closing = None;
        self.led = None;
        self.name_answer_since_us = None;
        self.name_invitation = None;
        self.answer_opened_unix_ms = None;
        self.voice_paused = true;
        self.desired.owner = None;
        self.committed.owner = None;
        self.desired.face_again_names.clear();
        self.committed.face_again_names.clear();
        self.desired.walk_v2_face_target = None;
        self.committed.walk_v2_face_target = None;
        self.desired.walk_v2_face_receipt = None;
        self.committed.walk_v2_face_receipt = None;
        self.desired.walk_v2_name_decided = false;
        self.committed.walk_v2_name_decided = false;
        self.desired.walk_v2_legacy_who = None;
        self.committed.walk_v2_legacy_who = None;
        self.desired.steps.remove(Step::WhoYouAre.name());
        self.committed.steps.remove(Step::WhoYouAre.name());
        // The transferred storage epoch owns persistence; this must never
        // queue an ordinary write behind its privacy transaction.
        self.dirty = false;
        self.pending_records.clear();
        self.state_key = None;
    }

    pub(crate) fn fence_required_face(&mut self, now_us: u64) {
        self.face_flow.clear_presentation();
        // A configured idle walk can fence its control generation before any
        // face worker is attached. There is then no owner to inspect/cancel.
        self.face_flow.fence_pending = self.face_flow.shared.is_some();
        if let Some(shared) = self.face_flow.shared.clone()
            && let Ok(mut driver) = shared.try_lock()
        {
            if driver.requires_explicit_retry() {
                self.face_flow.require_retry();
            }
            driver.fence(now_us);
            self.face_flow.residual_light_hold |= driver.needs_light_hold();
            self.face_flow.fence_pending = false;
            let _ = driver.poll(now_us, Context { eligible: false });
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use lamp_msgs::required_face::{
        self as wire, Authority, Binding, Cue, CueTicket, Reply, Request, Target,
    };
    use std::{
        os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, symlink},
        time::Instant,
    };

    fn boot(n: u8) -> BootId {
        BootId::new([n; 16]).unwrap()
    }

    #[test]
    fn fault_wording_accepts_only_a_bounded_literal_line() {
        for value in [
            None,
            Some(""),
            Some("   "),
            Some("two\nlines"),
            Some("a\0b"),
            Some("a \"quote\""),
        ] {
            assert!(configured_fault_words(value).is_none());
        }
        assert_eq!(
            configured_fault_words(Some("  Generated fault wording.  ")).as_deref(),
            Some("Generated fault wording.")
        );
        assert!(configured_fault_words(Some(&"é".repeat(120))).is_some());
        assert!(configured_fault_words(Some(&"é".repeat(121))).is_none());
        assert_eq!(Flow::default().fault_words(), FAULT);
    }

    #[test]
    fn changed_fault_wording_never_creates_a_fault_or_completes_the_face() {
        let mut f = Fixture::new();
        let walk = f.walk.as_mut().unwrap();
        walk.face_flow.fault_words = configured_fault_words(Some("Generated fault wording."));
        walk.face_flow.eligible = true;
        walk.face_flow.face_present = true;
        assert!(walk.required_face_line(true, f.now).is_none());
        walk.face_flow.failed = true;
        assert!(walk.required_face_line(false, f.now).is_none());
        assert!(walk.required_face_line(true, f.now).is_none());
        walk.drain_storage_for_test(f.now);
        assert_eq!(
            walk.required_face_line(true, f.now),
            super::super::said_as_is("Generated fault wording.")
        );
        assert!(walk.required_face_line(true, f.now).is_none());
        assert!(!walk.desired.steps.contains_key(Step::WhoYouAre.name()));
        assert!(walk.desired.walk_v2_face_receipt.is_none());
        walk.face_flow.clear_presentation();
        assert_eq!(walk.face_flow.fault_words(), "Generated fault wording.");
    }

    #[derive(Default)]
    pub(crate) struct Peer {
        binding: Option<Binding>,
        notice: bool,
        closer: bool,
        turn: bool,
        began: bool,
        pub(crate) requests: Vec<Request>,
        pub(crate) unavailable: Option<wire::Unavailable>,
        cancel_fault: Option<TransportFault>,
        inspection_socket: Option<PathBuf>,
        authority: Option<Authority>,
    }
    pub(crate) struct Generated(pub(crate) Arc<Mutex<Peer>>);
    impl Transport for Generated {
        fn inspect(
            &mut self,
            request: &[u8],
            reply: &mut [u8],
            deadline: Duration,
        ) -> Result<usize, TransportFault> {
            let path = self
                .0
                .lock()
                .unwrap()
                .inspection_socket
                .clone()
                .ok_or(TransportFault::Unavailable)?;
            let mut socket = Socket {
                path,
                eyes_uid: Some(rustix::process::geteuid().as_raw()),
                verifier: Some(|peer, uid| peer.is_some_and(|p| Some(p.uid) == uid)),
                runtime: tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap(),
            };
            socket.inspect(request, reply, deadline)
        }
        fn exchange(
            &mut self,
            bytes: &[u8],
            into: &mut [u8],
            deadline: Duration,
        ) -> Result<usize, TransportFault> {
            assert_eq!(deadline, required_face::driver::RPC_DEADLINE);
            let request = wire::decode_request(bytes).map_err(|_| TransportFault::Protocol)?;
            let mut peer = self.0.lock().unwrap();
            peer.requests.push(request.clone());
            if matches!(request, Request::Cancel { .. })
                && let Some(fault) = peer.cancel_fault
            {
                return Err(fault);
            }
            let reply = match request {
                Request::Begin { binding } | Request::Query { binding }
                    if peer.notice && peer.unavailable.is_some() =>
                {
                    Reply::Unavailable {
                        attempt: binding.attempt,
                        reason: peer.unavailable.expect("guarded"),
                    }
                }
                Request::State => Reply::Authority {
                    authority: peer.authority.unwrap_or(Authority {
                        privacy_epoch: 1,
                        reset_generation: 1,
                    }),
                },
                Request::Reserve {
                    attempt,
                    authority,
                    recipe,
                    target,
                } => {
                    let existing = matches!(target, Target::Existing { .. });
                    let binding = Binding {
                        attempt,
                        authority,
                        recipe,
                        target: match &target {
                            Target::Existing { person } => person.target_digest(),
                            Target::New { .. } => [7; 32],
                        },
                        gallery_revision: u64::from(existing),
                        identity_revision: u64::from(existing),
                        verification_bank: existing.then_some([6; 32]),
                    };
                    peer.binding = Some(binding);
                    peer.notice = false;
                    peer.closer = false;
                    peer.turn = false;
                    peer.began = false;
                    Reply::Reserved { binding }
                }
                Request::CueFinished { ticket, playback } => {
                    assert_eq!(peer.binding, Some(ticket.binding));
                    match ticket.cue {
                        Cue::Notice => peer.notice = true,
                        Cue::Closer => peer.closer = true,
                        Cue::Turn => peer.turn = true,
                    }
                    Reply::CueAccepted { ticket, playback }
                }
                Request::Begin { binding } => {
                    assert!(peer.notice);
                    peer.began = true;
                    Reply::Progress {
                        binding,
                        phase: wire::Progress::Collecting,
                        anchors: 0,
                        verified: 0,
                    }
                }
                Request::Query { binding } => {
                    if peer.turn {
                        Reply::Verified {
                            receipt: Box::new(generated_receipt(binding)),
                        }
                    } else if !peer.notice {
                        Reply::CueNeeded {
                            ticket: CueTicket {
                                binding,
                                cue: Cue::Notice,
                                sequence: 1,
                            },
                        }
                    } else if !peer.began {
                        Reply::Absent { binding }
                    } else if !peer.closer {
                        Reply::CueNeeded {
                            ticket: CueTicket {
                                binding,
                                cue: Cue::Closer,
                                sequence: 2,
                            },
                        }
                    } else {
                        Reply::CueNeeded {
                            ticket: CueTicket {
                                binding,
                                cue: Cue::Turn,
                                sequence: 3,
                            },
                        }
                    }
                }
                Request::Cancel { binding } => Reply::Cancelled { binding },
                Request::Release { binding, receipt } => Reply::Released { binding, receipt },
                Request::Forget { .. } | Request::InspectTarget { .. } => {
                    return Err(TransportFault::Protocol);
                }
            };
            let bytes = wire::encode_reply(&reply).map_err(|_| TransportFault::Protocol)?;
            if bytes.len() > into.len() {
                return Err(TransportFault::Protocol);
            }
            into[..bytes.len()].copy_from_slice(&bytes);
            Ok(bytes.len())
        }
    }

    fn generated_receipt(binding: Binding) -> wire::Receipt {
        use wire::{Anchor, Capture, Competitor, Distance, Gate, Proof, Verification, Yaw};
        wire::Receipt {
            binding,
            receipt_id: boot(9),
            committed_revision: binding.gallery_revision + 1,
            committed_identity_revision: binding.committed_identity_revision().unwrap(),
            durably_committed: true,
            proof: Proof {
                binding,
                camera_boot: boot(5),
                camera_epoch: 1,
                anchor_set: [8; 32],
                anchors: (0..9)
                    .map(|i| Anchor {
                        capture: Capture {
                            sequence: i + 1,
                            at_us: i * 500_000,
                        },
                        yaw: match i % 3 {
                            0 => Yaw::Front,
                            1 => Yaw::Left,
                            _ => Yaw::Right,
                        },
                        distance: if i < 5 {
                            Distance::Seat
                        } else {
                            Distance::Closer
                        },
                        gate: Gate::ConfirmedFitAlone,
                    })
                    .collect(),
                look_away: Capture {
                    sequence: 10,
                    at_us: 4_250_000,
                },
                look_back: Capture {
                    sequence: 11,
                    at_us: 4_500_000,
                },
                verification: std::array::from_fn(|i| Verification {
                    capture: Capture {
                        sequence: 12 + i as u64,
                        at_us: 5_000_000 + i as u64 * 500_000,
                    },
                    score: 0.8,
                    competitor: Competitor::Best(0.2),
                    gate: Gate::ConfirmedFitAlone,
                }),
            },
        }
    }

    struct Fixture {
        root: PathBuf,
        checkpoint: PathBuf,
        known: PathBuf,
        shared: Option<Shared>,
        walk: Option<Onboarding>,
        peer: Arc<Mutex<Peer>>,
        now: u64,
        boot: BootId,
        turn: u64,
        samples: Vec<u128>,
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "required-flow-{}",
                crate::process::boot_text(crate::process::new_boot().unwrap())
            ));
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&root)
                .unwrap();
            let directory = root.join("journal");
            private_directory(&directory).unwrap();
            let checkpoint = directory.join("checkpoint.json");
            let known = root.join("known");
            let peer = Arc::new(Mutex::new(Peer::default()));
            let worker = Worker::start_with_known(
                checkpoint.clone(),
                Some(known.clone()),
                Generated(peer.clone()),
            )
            .unwrap();
            let shared = Arc::new(Mutex::new(ServiceDriver::new(Driver::new(
                required_face::Config { enabled: true },
                boot(90),
                worker,
            ))));
            let mut fixture = Self {
                root,
                checkpoint,
                known,
                shared: Some(shared),
                walk: None,
                peer,
                now: 1_000_000,
                boot: boot(1),
                turn: 0,
                samples: Vec::new(),
            };
            fixture.new_walk();
            fixture
        }
        fn new_walk(&mut self) {
            let mut walk = Onboarding::at(self.root.join("progress.json"));
            walk.set_walk_v2();
            walk.desired.walk_v2_name_decided = true;
            walk.desired.steps.insert(
                Step::WhereYouSit.name().into(),
                super::super::Kept {
                    outcome: Outcome::Done,
                    at_unix_s: 1,
                    framing: None,
                    offered_at_unix_s: None,
                    later_offers: 0,
                    ended_at_unix_ms: None,
                },
            );
            walk.save();
            walk.drain_storage_for_test(self.now);
            walk.led = Some(super::super::Led {
                step: Step::WhoYouAre,
                asked_us: Some(self.now),
                ..Default::default()
            });
            walk.attach_required_face(self.shared.clone(), self.boot, self.now);
            self.walk = Some(walk);
        }
        fn tick(&mut self, permitted: bool, light: bool) {
            self.now += 100_000;
            let walk = self.walk.as_mut().unwrap();
            if walk
                .face_flow
                .shared
                .as_ref()
                .is_some_and(|s| s.try_lock().is_ok_and(|driver| driver.privacy_held()))
            {
                walk.poll_storage(self.now);
            } else {
                walk.drain_storage_for_test(self.now);
            }
            let measured = Instant::now();
            walk.poll_required_face(self.now, permitted, light, true);
            self.samples.push(measured.elapsed().as_micros());
            if walk
                .face_flow
                .shared
                .as_ref()
                .is_some_and(|s| s.try_lock().is_ok_and(|driver| driver.privacy_held()))
            {
                walk.poll_storage(self.now);
            } else {
                walk.drain_storage_for_test(self.now);
            }
        }
        fn wait(&mut self, wanted: Intent) {
            let until = Instant::now() + Duration::from_secs(5);
            loop {
                self.tick(true, true);
                if self
                    .walk
                    .as_ref()
                    .unwrap()
                    .face_flow
                    .pending
                    .as_ref()
                    .is_some_and(|o| o.intent == wanted)
                {
                    return;
                }
                assert!(Instant::now() < until, "missing {wanted:?}");
                std::thread::park_timeout(Duration::from_millis(1));
            }
        }
        fn speak(&mut self, delivery: Delivery) {
            let walk = self.walk.as_mut().unwrap();
            assert!(walk.required_face_line(true, self.now).is_some());
            self.turn += 1;
            assert!(walk.bind_required_face(self.boot, self.turn));
            walk.required_face_finished(self.boot, self.turn, delivery, self.now + 1);
        }
        fn interrupted(&mut self) {
            self.wait(Intent::Notice);
            self.speak(Delivery::Whole);
            self.wait(Intent::Closer);
            self.speak(Delivery::Cut);
            let until = Instant::now() + Duration::from_secs(5);
            while !self.walk.as_ref().unwrap().face_flow.retryable {
                self.tick(true, true);
                assert!(Instant::now() < until, "cut did not require retry");
                std::thread::park_timeout(Duration::from_millis(1));
            }
        }
        fn fault_line(&mut self) -> String {
            let until = Instant::now() + Duration::from_secs(2);
            loop {
                let walk = self.walk.as_mut().unwrap();
                walk.drain_storage_for_test(self.now);
                if let Some(line) = walk.required_face_line(true, self.now) {
                    return line;
                }
                assert!(
                    Instant::now() < until,
                    "missing durably budgeted fault line"
                );
                std::thread::park_timeout(Duration::from_millis(1));
            }
        }
        fn bind_recovery(&mut self) -> u64 {
            assert_eq!(Some(self.fault_line()), super::super::said_as_is(FAULT));
            let walk = self.walk.as_mut().unwrap();
            self.turn += 1;
            assert!(walk.bind_opener(self.boot, self.turn));
            assert_eq!(walk.invitation_binding(), Some((self.boot, self.turn)));
            self.turn
        }
        fn wait_real(&mut self, wanted: Intent, limit: Duration) -> Duration {
            let started = Instant::now();
            let before = self.now;
            loop {
                self.now = before + u64::try_from(started.elapsed().as_micros()).unwrap();
                let walk = self.walk.as_mut().unwrap();
                walk.drain_storage_for_test(self.now);
                walk.poll_required_face(self.now, true, true, true);
                walk.drain_storage_for_test(self.now);
                if walk
                    .face_flow
                    .pending
                    .as_ref()
                    .is_some_and(|o| o.intent == wanted)
                {
                    assert!(started.elapsed() <= limit, "late {wanted:?}");
                    return started.elapsed();
                }
                assert!(started.elapsed() < limit, "missing {wanted:?}");
                std::thread::park_timeout(Duration::from_millis(1));
            }
        }
        fn success(&mut self) {
            for intent in [Intent::Notice, Intent::Closer, Intent::Turn] {
                self.wait(intent);
                self.speak(Delivery::Whole);
            }
            self.wait(Intent::Success { receipt: boot(9) });
        }
        fn reserves(&self) -> usize {
            self.peer
                .lock()
                .unwrap()
                .requests
                .iter()
                .filter(|r| matches!(r, Request::Reserve { .. }))
                .count()
        }
        fn known_source(&self, age_us: u64) {
            let record = wire::KnownObservation {
                person: wire::PersonId::new("p-0123456789abcdef").unwrap(),
                display_name: None,
                clock_id: lamp_bus::kernel_boot_id().unwrap().to_owned(),
                camera_boot: boot(8),
                camera_epoch: 1,
                capture: wire::Capture {
                    sequence: 1,
                    at_us: lamp_ipc::monotonic_us().saturating_sub(age_us),
                },
            };
            let mut path = self.known.as_os_str().to_owned();
            path.push("-required-face-v2");
            std::fs::write(
                PathBuf::from(path),
                serde_json::to_vec(&json!({
                    "required_face_known_v2": record
                }))
                .unwrap(),
            )
            .unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            drop(self.walk.take());
            if let Some(shared) = self.shared.take() {
                finish(shared).unwrap();
            }
            std::fs::remove_dir_all(&self.root).unwrap();
        }
    }

    #[test]
    fn no_enrollment_or_notice_before_current_ring_ack_and_permission() {
        let mut f = Fixture::new();
        for _ in 0..8 {
            f.tick(true, false);
        }
        assert_eq!(f.reserves(), 0);
        assert!(
            f.walk
                .as_mut()
                .unwrap()
                .required_face_line(true, f.now)
                .is_none()
        );
        for _ in 0..8 {
            f.tick(false, true);
        }
        assert_eq!(f.reserves(), 0);
        f.wait(Intent::Notice);
        assert_eq!(f.reserves(), 1);
    }

    #[test]
    fn actual_worker_receipt_and_whole_success_are_both_required_for_done() {
        let mut f = Fixture::new();
        f.success();
        assert!(
            !f.walk
                .as_ref()
                .unwrap()
                .desired
                .steps
                .contains_key(Step::WhoYouAre.name())
        );
        f.speak(Delivery::Cut);
        assert!(
            !f.walk
                .as_ref()
                .unwrap()
                .desired
                .steps
                .contains_key(Step::WhoYouAre.name())
        );
        f.wait(Intent::Success { receipt: boot(9) });
        f.speak(Delivery::Whole);
        f.walk.as_mut().unwrap().drain_storage_for_test(f.now);
        assert_eq!(
            f.walk.as_ref().unwrap().committed.steps[Step::WhoYouAre.name()].outcome,
            Outcome::Done
        );
        assert_eq!(f.reserves(), 1);
        drop(f.walk.take());
        finish(f.shared.take().unwrap()).unwrap();
        let snapshot = required_face::store::load(&f.checkpoint).unwrap().unwrap();
        let checkpoint = required_face::Checkpoint::decode(&snapshot.bytes).unwrap();
        assert_eq!(
            checkpoint.phase(),
            required_face::Phase::VerifiedReceipt,
            "Drop must retain the receipt"
        );
    }

    #[test]
    fn contended_finished_receipt_keeps_original_turn_and_completion_time() {
        let mut f = Fixture::new();
        f.wait(Intent::Notice);
        let shared = f.shared.as_ref().unwrap().clone();
        let walk = f.walk.as_mut().unwrap();
        assert!(walk.required_face_line(true, f.now).is_some());
        assert!(walk.bind_required_face(f.boot, 41));
        let guard = shared.lock().unwrap();
        walk.required_face_finished(f.boot, 41, Delivery::Whole, 1_234_567);
        walk.required_face_finished(f.boot, 41, Delivery::Cut, 1_234_568);
        assert_eq!(
            walk.face_flow.finished,
            Some((f.boot, 41, Delivery::Whole, 1_234_567))
        );
        drop(guard);
        f.wait(Intent::Closer);
        assert!(f.peer.lock().unwrap().requests.iter().any(|r| matches!(r,
            Request::CueFinished { ticket, playback } if ticket.cue == Cue::Notice && playback.turn == 41 && playback.finished_us == 1_234_567)));
    }

    #[test]
    fn pause_of_once_only_cue_is_incomplete_until_explicit_user_retry() {
        let mut f = Fixture::new();
        f.wait(Intent::Notice);
        f.speak(Delivery::Whole);
        f.wait(Intent::Closer);
        f.walk.as_mut().unwrap().fence_required_face(f.now);
        for _ in 0..20 {
            f.tick(true, true);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        assert_eq!(f.reserves(), 1);
        assert!(f.walk.as_ref().unwrap().face_flow.retryable);
        assert_eq!(Some(f.fault_line()), super::super::said_as_is(FAULT));
        assert!(f.walk.as_mut().unwrap().required_face_retry_person(
            "Hey Lamp, try again.",
            f.now,
            f.now
        ));
        f.wait(Intent::Notice);
        assert_eq!(f.reserves(), 2);
    }

    #[test]
    fn cut_cues_offer_one_recovery_line_within_four_seconds_and_retry_fresh() {
        for cut in [Intent::Closer, Intent::Turn] {
            let mut f = Fixture::new();
            for attempt in 1..=2 {
                f.wait(Intent::Notice);
                f.speak(Delivery::Whole);
                f.wait(Intent::Closer);
                if cut == Intent::Turn {
                    f.speak(Delivery::Whole);
                    f.wait(Intent::Turn);
                }
                let cut_at = f.now + 1;
                let host_start = Instant::now();
                f.speak(Delivery::Cut);
                let line = loop {
                    // The worker does real I/O. Advancing 100 simulated ms per
                    // 1 ms yield can expire its deadlines before it can run.
                    f.now = cut_at + u64::try_from(host_start.elapsed().as_micros()).unwrap();
                    let walk = f.walk.as_mut().unwrap();
                    walk.drain_storage_for_test(f.now);
                    walk.poll_required_face(f.now, true, true, true);
                    walk.drain_storage_for_test(f.now);
                    let quiet_us = f.now.saturating_sub(cut_at);
                    let line = walk.tick(f.now, quiet_us, true, false, None, true);
                    if quiet_us < super::super::START_QUIET_US {
                        assert!(line.is_none(), "recovery must wait for the quiet gate");
                    }
                    if let Some(line) = line {
                        assert!(
                            host_start.elapsed() <= Duration::from_secs(4),
                            "late recovery after cut {cut:?}"
                        );
                        break line;
                    }
                    assert!(
                        host_start.elapsed() < Duration::from_secs(4),
                        "silent after cut {cut:?}: retryable={} said={} eligible={} pending={:?} storage_idle={}",
                        walk.face_flow.retryable,
                        walk.face_flow.fault_said,
                        walk.face_flow.eligible,
                        walk.face_flow.pending.as_ref().map(|o| o.intent),
                        walk.storage_idle()
                    );
                    std::thread::park_timeout(Duration::from_millis(1));
                };
                assert_eq!(Some(line), super::super::said_as_is(FAULT));
                eprintln!(
                    "cut-recovery {cut:?} attempt={attempt} clock_us={} host_us={}",
                    f.now - cut_at,
                    host_start.elapsed().as_micros()
                );
                assert_eq!(f.reserves(), attempt);
                assert!(f.walk.as_ref().unwrap().face_light_hold());
                assert!(!f.walk.as_ref().unwrap().required_face_complete);
                assert!(
                    f.walk
                        .as_mut()
                        .unwrap()
                        .required_face_line(true, f.now)
                        .is_none()
                );
                f.walk.as_mut().unwrap().required_face_retry_person(
                    "Hey Lamp, try again.",
                    f.now,
                    f.now,
                );
                f.wait(Intent::Notice);
                assert_eq!(f.reserves(), attempt + 1);
            }
        }
    }

    #[test]
    fn complete_gapped_face_cues_and_success_finish_the_same_attempt() {
        let mut f = Fixture::new();
        for intent in [Intent::Notice, Intent::Closer, Intent::Turn] {
            f.wait(intent);
            f.speak(Delivery::Gapped);
        }
        f.wait(Intent::Success { receipt: boot(9) });
        f.speak(Delivery::Gapped);
        f.walk.as_mut().unwrap().drain_storage_for_test(f.now);
        assert_eq!(
            f.walk.as_ref().unwrap().committed.steps[Step::WhoYouAre.name()].outcome,
            Outcome::Done
        );
        assert_eq!(f.reserves(), 1);
    }

    #[test]
    fn fault_playback_and_raw_transcripts_never_authorize_a_retry() {
        for delivery in [Delivery::Whole, Delivery::Gapped] {
            let mut f = Fixture::new();
            f.interrupted();
            let turn = f.bind_recovery();
            f.walk
                .as_mut()
                .unwrap()
                .invitation_finished(f.boot, turn, delivery, f.now);
            for _ in 0..875 {
                let walk = f.walk.as_mut().unwrap();
                assert!(!walk.required_face_retry_heard("Let's try again.", f.now));
                walk.heard("Hey Lamp, try again.", f.now);
                f.tick(true, true);
            }
            assert_eq!(f.reserves(), 1);
            assert!(f.walk.as_ref().unwrap().face_flow.retryable);
            assert!(f.walk.as_mut().unwrap().required_face_retry_person(
                "Hey Lamp, try again.",
                f.now,
                f.now
            ));
            let elapsed = f.wait_real(Intent::Notice, Duration::from_secs(2));
            eprintln!(
                "person-retry {delivery:?} verified-input-return-to-fresh-notice-host-us={}",
                elapsed.as_micros()
            );
            assert_eq!(f.reserves(), 2);
            let peer = f.peer.lock().unwrap();
            let cancelled = peer
                .requests
                .iter()
                .position(|r| matches!(r, Request::Cancel { .. }))
                .unwrap();
            let fresh = peer
                .requests
                .iter()
                .rposition(|r| matches!(r, Request::Reserve { .. }))
                .unwrap();
            assert!(cancelled < fresh);
            drop(peer);
            f.walk
                .as_mut()
                .unwrap()
                .invitation_finished(f.boot, turn, Delivery::Whole, f.now + 1);
            assert!(matches!(
                f.walk.as_ref().unwrap().face_flow.recovery,
                Recovery::None
            ));
        }
    }

    #[test]
    fn recovery_needs_the_exact_complete_current_playback() {
        for delivery in [Delivery::Cut, Delivery::Unsaid] {
            let mut f = Fixture::new();
            f.interrupted();
            let turn = f.bind_recovery();
            let walk = f.walk.as_mut().unwrap();
            walk.invitation_finished(boot(2), turn, Delivery::Whole, f.now);
            walk.invitation_finished(f.boot, turn + 1, Delivery::Whole, f.now);
            assert!(matches!(walk.face_flow.recovery, Recovery::Playing { .. }));
            walk.invitation_finished(f.boot, turn, delivery, f.now);
            walk.invitation_finished(f.boot, turn, Delivery::Whole, f.now + 1);
            assert!(matches!(walk.face_flow.recovery, Recovery::None));
            for _ in 0..8 {
                f.tick(true, true);
            }
            assert_eq!(f.reserves(), 1);
        }
        let mut f = Fixture::new();
        f.interrupted();
        let turn = f.bind_recovery();
        f.walk
            .as_mut()
            .unwrap()
            .invitation_finished(f.boot, turn, Delivery::Whole, 0);
        assert!(matches!(
            f.walk.as_ref().unwrap().face_flow.recovery,
            Recovery::None
        ));
    }

    #[test]
    fn a_decline_cancels_a_fault_offer_or_a_person_requested_retry() {
        for words in [
            "no",
            "Hey Lamp, no thanks.",
            "don't try again",
            "pause setup",
            "not now",
        ] {
            for fresh_started in [false, true] {
                let mut f = Fixture::new();
                f.interrupted();
                let turn = f.bind_recovery();
                f.walk
                    .as_mut()
                    .unwrap()
                    .invitation_finished(f.boot, turn, Delivery::Whole, f.now);
                if fresh_started {
                    assert!(f.walk.as_mut().unwrap().required_face_retry_person(
                        "try again",
                        f.now,
                        f.now
                    ));
                    f.wait_real(Intent::Notice, Duration::from_secs(2));
                }
                let reserves = f.reserves();
                let walk = f.walk.as_mut().unwrap();
                walk.heard(words, f.now);
                walk.invitation_finished(f.boot, turn, Delivery::Whole, f.now + 1);
                assert!(matches!(walk.face_flow.recovery, Recovery::Declined));
                assert!(walk.face_flow.retryable);
                assert!(!walk.required_face_complete);
                for _ in 0..8 {
                    f.tick(true, true);
                }
                assert_eq!(f.reserves(), reserves, "{words}, fresh={fresh_started}");
            }
        }
    }

    #[test]
    fn a_fence_revokes_recovery_playback_and_a_queued_person_retry() {
        for finished in [false, true] {
            let mut f = Fixture::new();
            f.interrupted();
            let turn = f.bind_recovery();
            if finished {
                f.walk
                    .as_mut()
                    .unwrap()
                    .invitation_finished(f.boot, turn, Delivery::Whole, f.now);
                assert!(f.walk.as_mut().unwrap().required_face_retry_person(
                    "try again",
                    f.now,
                    f.now
                ));
            }
            f.tick(false, true);
            f.walk
                .as_mut()
                .unwrap()
                .invitation_finished(f.boot, turn, Delivery::Whole, f.now + 1);
            for _ in 0..8 {
                f.tick(true, true);
            }
            assert_eq!(f.reserves(), 1);
            assert!(matches!(
                f.walk.as_ref().unwrap().face_flow.recovery,
                Recovery::None
            ));
        }
    }

    #[test]
    fn an_explicit_retry_survives_a_contended_driver_without_repeating_the_command() {
        for receipt_waiting in [false, true] {
            let mut f = Fixture::new();
            f.interrupted();
            let turn = receipt_waiting.then(|| f.bind_recovery());
            let shared = f.shared.as_ref().unwrap().clone();
            let guard = shared.lock().unwrap();
            f.tick(true, true);
            if let Some(turn) = turn {
                let walk = f.walk.as_mut().unwrap();
                walk.invitation_finished(f.boot, turn, Delivery::Whole, f.now);
                assert!(walk.face_flow.finished.is_some());
            }
            assert!(f.walk.as_mut().unwrap().required_face_retry_person(
                "Hey Lamp, try again.",
                f.now,
                f.now
            ));
            assert!(f.walk.as_ref().unwrap().face_flow.finished.is_none());
            f.tick(true, true);
            assert_eq!(f.reserves(), 1);
            drop(guard);
            f.wait_real(Intent::Notice, Duration::from_secs(2));
            assert_eq!(f.reserves(), 2);
            assert!(matches!(
                f.walk.as_ref().unwrap().face_flow.recovery,
                Recovery::None
            ));
        }
    }

    #[test]
    fn a_decline_survives_a_cancellation_fault_and_authority_fence() {
        let mut f = Fixture::new();
        f.interrupted();
        let turn = f.bind_recovery();
        f.walk
            .as_mut()
            .unwrap()
            .invitation_finished(f.boot, turn, Delivery::Whole, f.now);
        assert!(
            f.walk
                .as_mut()
                .unwrap()
                .required_face_retry_person("try again", f.now, f.now)
        );
        f.wait_real(Intent::Notice, Duration::from_secs(2));
        let cancelled_before = f
            .peer
            .lock()
            .unwrap()
            .requests
            .iter()
            .filter(|request| matches!(request, Request::Cancel { .. }))
            .count();
        f.peer.lock().unwrap().cancel_fault = Some(TransportFault::Timeout);
        f.walk.as_mut().unwrap().heard("no", f.now);
        let until = Instant::now() + Duration::from_secs(2);
        // The generated peer records the actual Cancel before returning its
        // injected timeout. An ineligible declined attempt need not publish
        // a speakable Fault output to prove that cancellation failed.
        while f
            .peer
            .lock()
            .unwrap()
            .requests
            .iter()
            .filter(|request| matches!(request, Request::Cancel { .. }))
            .count()
            == cancelled_before
        {
            f.tick(true, true);
            assert!(
                Instant::now() < until,
                "missing failed cancellation request"
            );
            std::thread::park_timeout(Duration::from_millis(1));
        }
        for fenced in [false, true] {
            if fenced {
                f.tick(false, true);
                f.tick(true, true);
            }
            let walk = f.walk.as_mut().unwrap();
            assert!(matches!(walk.face_flow.recovery, Recovery::Declined));
            assert!(walk.required_face_line(true, f.now).is_none());
            walk.invitation_finished(f.boot, turn, Delivery::Whole, f.now + 1);
            assert!(!walk.required_face_complete);
            assert_eq!(f.reserves(), 2);
        }
        // Only a new explicit request can revoke the person's decline.
        f.peer.lock().unwrap().cancel_fault = None;
        assert!(
            f.walk
                .as_mut()
                .unwrap()
                .required_face_retry_person("try again", f.now, f.now)
        );
        f.wait_real(Intent::Notice, Duration::from_secs(2));
        assert_eq!(f.reserves(), 3);
    }

    #[test]
    fn fenced_cue_recovery_waits_for_permission_ring_and_speech_eligibility() {
        for contended in [false, true] {
            let mut f = Fixture::new();
            f.wait(Intent::Notice);
            f.speak(Delivery::Whole);
            f.wait(Intent::Closer);
            let shared = f.shared.as_ref().unwrap().clone();
            let guard = contended.then(|| shared.lock().unwrap());
            f.walk.as_mut().unwrap().fence_required_face(f.now);
            drop(guard);
            for (permitted, light) in [(false, true), (true, false)] {
                f.tick(permitted, light);
                assert!(
                    f.walk
                        .as_mut()
                        .unwrap()
                        .required_face_line(true, f.now)
                        .is_none()
                );
                assert!(f.walk.as_ref().unwrap().face_light_hold());
            }
            f.tick(true, true);
            let walk = f.walk.as_mut().unwrap();
            assert!(walk.required_face_line(false, f.now).is_none());
            assert!(walk.required_face_line(true, f.now).is_none());
            walk.drain_storage_for_test(f.now);
            assert_eq!(
                walk.required_face_line(true, f.now),
                super::super::said_as_is(FAULT)
            );
            assert!(walk.required_face_line(true, f.now).is_none());
            assert!(!walk.required_face_complete);
            assert_eq!(f.reserves(), 1);
        }
    }

    #[test]
    fn natural_face_retry_needs_whole_fault_then_current_person_capture() {
        for delivery in [Delivery::Whole, Delivery::Gapped] {
            for words in ["Okay.", "Sure!", "Hey Lamp, yes.", "Alright, please."] {
                let mut f = Fixture::new();
                f.interrupted();
                let turn = f.bind_recovery();
                let finished_us = f.now;
                let walk = f.walk.as_mut().unwrap();
                assert!(!walk.required_face_retry_person(words, f.now, f.now));
                walk.invitation_finished(f.boot, turn + 1, delivery, finished_us);
                assert!(!walk.required_face_retry_person(words, f.now, f.now));
                walk.invitation_finished(f.boot, turn, delivery, finished_us);
                f.now += 1;
                assert!(!walk.required_face_retry_heard(words, f.now));
                // A transcript delivered after the line is insufficient when
                // its original capture predates, overlaps or lacks that end.
                for captured_us in [0, finished_us - 1, finished_us, f.now + 1] {
                    assert!(!walk.required_face_retry_person(words, captured_us, f.now));
                }
                assert!(walk.required_face_retry_person(words, f.now, f.now));
                assert!(!walk.required_face_retry_person(words, f.now, f.now));
                let elapsed = f.wait_real(Intent::Notice, Duration::from_secs(2));
                eprintln!(
                    "natural-face-retry {delivery:?} words={words:?} verified-input-return-to-fresh-notice-host-us={}",
                    elapsed.as_micros()
                );
                assert_eq!(f.reserves(), 2);
                assert!(!f.walk.as_ref().unwrap().required_face_complete);
                let peer = f.peer.lock().unwrap();
                let cancelled = peer
                    .requests
                    .iter()
                    .position(|request| matches!(request, Request::Cancel { .. }))
                    .unwrap();
                let fresh = peer
                    .requests
                    .iter()
                    .rposition(|request| matches!(request, Request::Reserve { .. }))
                    .unwrap();
                assert!(cancelled < fresh);
            }
        }
    }

    #[test]
    fn natural_face_retry_keeps_one_person_reply_across_driver_contention() {
        for previously_spent in [0, 1] {
            let mut f = Fixture::new();
            f.interrupted();
            let walk = f.walk.as_mut().unwrap();
            walk.desired.walk_v2_face_fault_lines = previously_spent;
            walk.save();
            walk.drain_storage_for_test(f.now);
            let turn = f.bind_recovery();
            let shared = f.shared.clone().unwrap();
            let guard = shared.lock().unwrap();
            let walk = f.walk.as_mut().unwrap();
            walk.poll_required_face(f.now, true, true, true);
            assert!(!walk.face_flow.eligible && walk.face_flow.gate_eligible);
            walk.invitation_finished(f.boot, turn, Delivery::Whole, f.now);
            f.now += 1;
            assert!(walk.required_face_retry_person("okay", f.now, f.now));
            assert!(walk.face_flow.finished.is_none());
            assert!(matches!(walk.face_flow.recovery, Recovery::RetryPending));
            drop(guard);
            // Poll without consuming the async storage acknowledgement. The
            // final offer's committed pause must not discard the proved reply.
            walk.poll_required_face(f.now, true, true, true);
            assert_eq!(
                walk.committed.walk_v2_face_fault_lines,
                previously_spent + 1
            );
            assert!(matches!(walk.face_flow.recovery, Recovery::RetryPending));
            assert_eq!(f.reserves(), 1, "no work before durable budget reset");
            f.wait_real(Intent::Notice, Duration::from_secs(2));
            assert_eq!(f.reserves(), 2);
        }
    }

    #[test]
    fn natural_face_retry_refuses_incomplete_fault_and_revoked_receipts() {
        for delivery in [Delivery::Cut, Delivery::Unsaid] {
            let mut f = Fixture::new();
            f.interrupted();
            let turn = f.bind_recovery();
            let walk = f.walk.as_mut().unwrap();
            walk.invitation_finished(f.boot, turn, delivery, f.now);
            // A later conflicting receipt cannot upgrade an incomplete line.
            walk.invitation_finished(f.boot, turn, Delivery::Whole, f.now + 1);
            f.now += 2;
            assert!(!walk.required_face_retry_person("okay", f.now, f.now));
            assert_eq!(f.reserves(), 1);
        }
        for fence in [
            "privacy",
            "absence",
            "decline",
            "restart",
            "generation",
            "attempt",
        ] {
            let mut f = Fixture::new();
            f.interrupted();
            let turn = f.bind_recovery();
            f.walk
                .as_mut()
                .unwrap()
                .invitation_finished(f.boot, turn, Delivery::Whole, f.now);
            f.now += 1;
            match fence {
                "privacy" => f.tick(false, true),
                "absence" => f
                    .walk
                    .as_mut()
                    .unwrap()
                    .poll_required_face(f.now, true, true, false),
                "decline" => {
                    f.walk.as_mut().unwrap().heard("no thanks", f.now);
                }
                "restart" => {
                    drop(f.walk.take());
                    f.new_walk();
                }
                "generation" => {
                    f.walk.as_mut().unwrap().desired.walk_v2_evidence_generation += 1;
                }
                "attempt" => {
                    f.walk.as_mut().unwrap().desired.walk_v2_face_attempts += 1;
                }
                _ => unreachable!(),
            }
            assert!(
                !f.walk
                    .as_mut()
                    .unwrap()
                    .required_face_retry_person("sure", f.now, f.now),
                "{fence}"
            );
            assert_eq!(f.reserves(), 1, "{fence}");
        }
    }

    #[test]
    fn natural_face_retry_after_final_fault_still_needs_person_and_durable_reset() {
        let mut f = Fixture::new();
        f.interrupted();
        // Model one previously spent allowance in the durable progress state.
        let walk = f.walk.as_mut().unwrap();
        walk.desired.walk_v2_face_fault_lines = 1;
        walk.save();
        walk.drain_storage_for_test(f.now);
        let turn = f.bind_recovery();
        f.walk
            .as_mut()
            .unwrap()
            .invitation_finished(f.boot, turn, Delivery::Whole, f.now);
        for _ in 0..20 {
            f.tick(true, true);
            assert_eq!(f.reserves(), 1, "silence must never restart capture");
        }
        let walk = f.walk.as_mut().unwrap();
        assert_eq!(walk.committed.walk_v2_face_fault_lines, 2);
        assert!(walk.committed.walk_v2_face_fault_paused);
        assert!(walk.face_light_hold());
        assert!(!walk.required_face_retry_heard("yes", f.now));
        assert!(walk.required_face_retry_person("yes", f.now, f.now));
        assert_eq!(walk.desired.walk_v2_face_fault_lines, 0);
        assert_eq!(walk.committed.walk_v2_face_fault_lines, 2);
        f.wait_real(Intent::Notice, Duration::from_secs(2));
        assert_eq!(f.reserves(), 2);
        assert_eq!(
            f.walk.as_ref().unwrap().committed.walk_v2_face_fault_lines,
            0
        );
    }

    fn assert_natural_retry_revoked_after_gate_loss(
        permitted: bool,
        light_ready: bool,
        face_present: bool,
    ) {
        for count in [1, 2] {
            for intervening_polls in [0, 3] {
                for contended in [false, true] {
                    let mut f = Fixture::new();
                    f.interrupted();
                    let walk = f.walk.as_mut().unwrap();
                    walk.desired.walk_v2_face_fault_lines = count - 1;
                    walk.save();
                    walk.drain_storage_for_test(f.now);
                    let turn = f.bind_recovery();
                    f.walk.as_mut().unwrap().invitation_finished(
                        f.boot,
                        turn,
                        Delivery::Whole,
                        f.now,
                    );
                    for _ in 0..intervening_polls {
                        f.tick(true, true);
                    }
                    let shared = f.shared.as_ref().unwrap().clone();
                    let guard = contended.then(|| shared.lock().unwrap());
                    f.now += 1;
                    let started = Instant::now();
                    f.walk.as_mut().unwrap().poll_required_face(
                        f.now,
                        permitted,
                        light_ready,
                        face_present,
                    );
                    eprintln!(
                        "natural-face-retry-fence count={count} polls={intervening_polls} contended={contended} host-us={}",
                        started.elapsed().as_micros()
                    );
                    drop(guard);
                    // A later face or reopened privacy gate cannot revive
                    // the old fault's authority, even after the final offer.
                    for _ in 0..3 {
                        f.tick(true, true);
                    }
                    let walk = f.walk.as_mut().unwrap();
                    walk.invitation_finished(f.boot, turn, Delivery::Whole, f.now);
                    f.now += 1;
                    assert!(
                        !walk.required_face_retry_person("yes", f.now, f.now),
                        "stale natural retry: count={count}, polls={intervening_polls}, contended={contended}"
                    );
                    assert_eq!(walk.desired.walk_v2_face_fault_lines, count);
                    assert_eq!(walk.committed.walk_v2_face_fault_lines, count);
                    if count == 2 {
                        assert!(walk.desired.walk_v2_face_fault_paused);
                        assert!(walk.committed.walk_v2_face_fault_paused);
                    }
                    for _ in 0..3 {
                        f.tick(true, true);
                        assert_eq!(f.reserves(), 1, "a stale reply starts no capture");
                    }
                }
            }
        }
    }

    #[test]
    fn natural_face_retry_final_fault_receipt_is_revoked_when_a_face_leaves() {
        assert_natural_retry_revoked_after_gate_loss(true, true, false);
    }

    #[test]
    fn natural_face_retry_final_fault_receipt_is_revoked_by_a_privacy_toggle() {
        assert_natural_retry_revoked_after_gate_loss(false, true, true);
    }

    #[test]
    fn natural_face_retry_final_fault_receipt_is_revoked_when_the_ring_loses_readiness() {
        assert_natural_retry_revoked_after_gate_loss(true, false, true);
    }

    #[test]
    fn face_retry_accepts_only_bounded_complete_commands_while_v2_is_incomplete() {
        for words in [
            "try again",
            "Hey Lamp, try again.",
            "please retry",
            "Hey Lamp, let's try again!",
            "Hey Lamp, let’s try again please.",
        ] {
            let mut f = Fixture::new();
            let walk = f.walk.as_mut().unwrap();
            assert!(!walk.required_face_retry_person(words, f.now, f.now));
            walk.face_flow.failed = true;
            assert!(
                walk.required_face_retry_person(words, f.now, f.now),
                "{words}"
            );
        }
        let mut f = Fixture::new();
        let walk = f.walk.as_mut().unwrap();
        walk.face_flow.failed = true;
        for words in [
            "why should I try again",
            "do not retry",
            "retry later",
            "Hey Lamp, try again and skip this",
            "try\0 again",
            &" ".repeat(257),
        ] {
            assert!(
                !walk.required_face_retry_person(words, f.now, f.now),
                "{words:?}"
            );
        }
        walk.walk_v2 = false;
        assert!(!walk.required_face_retry_person("Hey Lamp, retry", f.now, f.now));
    }

    #[test]
    fn committed_face_pause_reoffers_same_success_without_reserving_again() {
        let mut f = Fixture::new();
        f.success();
        f.walk.as_mut().unwrap().fence_required_face(f.now);
        f.wait(Intent::Success { receipt: boot(9) });
        assert_eq!(f.reserves(), 1);
        assert!(
            !f.walk
                .as_ref()
                .unwrap()
                .desired
                .steps
                .contains_key(Step::WhoYouAre.name())
        );
    }

    #[test]
    fn confirmed_redo_releases_then_waits_for_fresh_v2_existing_identity() {
        let mut f = Fixture::new();
        f.success();
        {
            let walk = f.walk.as_mut().unwrap();
            walk.desired.walk_v2_face_redo = true;
            walk.save();
            walk.drain_storage_for_test(f.now);
        }
        let until = Instant::now() + Duration::from_secs(5);
        while f.walk.as_ref().unwrap().committed.walk_v2_face_redo {
            f.tick(true, true);
            assert!(Instant::now() < until);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        assert!(
            f.walk
                .as_ref()
                .unwrap()
                .committed
                .walk_v2_face_existing_required
        );
        assert!(
            f.peer
                .lock()
                .unwrap()
                .requests
                .iter()
                .any(|r| matches!(r, Request::Release { receipt, .. } if *receipt == boot(9)))
        );
        // A legacy named file, a missing v2 file, and an expired original
        // capture are all insufficient for this explicitly existing target.
        std::fs::write(&f.known, "generated legacy label\np-0123456789abcdef\n").unwrap();
        for _ in 0..15 {
            f.tick(true, true);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        assert_eq!(f.reserves(), 1);
        f.known_source(5_000_000);
        for _ in 0..15 {
            f.tick(true, true);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        assert_eq!(f.reserves(), 1);
        assert!(
            f.walk
                .as_mut()
                .unwrap()
                .required_face_line(true, f.now)
                .is_none()
        );
        f.known_source(0);
        f.wait(Intent::Notice);
        assert_eq!(f.reserves(), 2);
        let peer = f.peer.lock().unwrap();
        let requests: Vec<_> = peer
            .requests
            .iter()
            .filter(|r| matches!(r, Request::Reserve { .. }))
            .collect();
        assert!(
            matches!(requests[1], Request::Reserve { target: Target::Existing { person }, .. }
            if person.as_str() == "p-0123456789abcdef")
        );
        assert_eq!(
            peer.requests
                .iter()
                .filter(|r| matches!(r, Request::Release { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn fresh_anonymous_v2_identity_selects_existing_without_display_name_matching() {
        let mut f = Fixture::new();
        f.known_source(0);
        f.wait(Intent::Notice);
        assert!(f.peer.lock().unwrap().requests.iter().any(|r| matches!(r,
            Request::Reserve { target: Target::Existing { person }, .. }
            if person.as_str() == "p-0123456789abcdef")));
        assert_eq!(f.reserves(), 1);
    }

    #[test]
    fn contended_pause_keeps_light_blank_until_exact_cancel_settles() {
        let mut f = Fixture::new();
        f.wait(Intent::Notice);
        f.speak(Delivery::Whole);
        f.wait(Intent::Closer);
        let shared = f.shared.as_ref().unwrap().clone();
        let guard = shared.lock().unwrap();
        f.walk.as_mut().unwrap().fence_required_face(f.now);
        assert!(f.walk.as_ref().unwrap().face_flow.needs_light_hold());
        assert!(
            f.walk
                .as_mut()
                .unwrap()
                .required_face_line(true, f.now)
                .is_none()
        );
        drop(guard);
        let until = Instant::now() + Duration::from_secs(5);
        while f.walk.as_ref().unwrap().face_flow.needs_light_hold() {
            f.tick(false, true);
            assert!(Instant::now() < until);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        assert!(
            f.peer
                .lock()
                .unwrap()
                .requests
                .iter()
                .any(|r| matches!(r, Request::Cancel { .. }))
        );
        assert_eq!(f.reserves(), 1);
    }

    #[test]
    fn new_voice_cycle_reuses_worker_and_never_repeats_started_closer() {
        let mut f = Fixture::new();
        f.wait(Intent::Notice);
        f.speak(Delivery::Whole);
        f.wait(Intent::Closer);
        drop(f.walk.take());
        f.boot = boot(2);
        f.new_walk();
        let until = Instant::now() + Duration::from_secs(5);
        while !f.walk.as_ref().unwrap().face_flow.retryable {
            f.tick(true, true);
            assert!(Instant::now() < until);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        assert_eq!(f.reserves(), 1);
        assert_eq!(Some(f.fault_line()), super::super::said_as_is(FAULT));
    }

    #[test]
    fn a_fault_offer_is_consumed_before_binding_and_restart_cannot_refund_it() {
        let mut f = Fixture::new();
        f.interrupted();
        for allowance in 1..=2 {
            assert_eq!(Some(f.fault_line()), super::super::said_as_is(FAULT));
            let walk = f.walk.as_mut().unwrap();
            assert_eq!(walk.committed.walk_v2_face_fault_lines, allowance);
            assert!(!walk.bind_required_face(boot(88), 900));
            for _ in 0..875 {
                assert!(walk.required_face_line(true, f.now).is_none());
                walk.poll_required_face(f.now, true, true, true);
            }
            if allowance == 2 {
                assert!(walk.desired.walk_v2_face_fault_paused);
                assert!(walk.committed.walk_v2_face_fault_paused);
                assert!(!walk.face_flow.eligible);
            }
            // Reconstruct the parent from its real durable progress. Keep the
            // same original transaction; no person requested another attempt.
            drop(f.walk.take());
            f.new_walk();
            assert_eq!(
                f.walk.as_ref().unwrap().committed.walk_v2_face_fault_lines,
                allowance
            );
            let walk = f.walk.as_mut().unwrap();
            walk.face_flow.failed = true;
            walk.face_flow.retryable = true;
            walk.face_flow.eligible = true;
            walk.face_flow.gate_eligible = true;
            walk.face_flow.face_present = true;
        }
        let walk = f.walk.as_mut().unwrap();
        assert!(walk.required_face_line(true, f.now).is_none());
        walk.drain_storage_for_test(f.now);
        assert_eq!(walk.committed.walk_v2_face_fault_lines, 2);
        assert!(walk.committed.walk_v2_face_fault_paused);
        assert!(!walk.required_face_complete);
        assert!(!walk.required_face_retry_heard("try again", f.now));
        assert!(walk.required_face_retry_person("try again", f.now, f.now));
        walk.drain_storage_for_test(f.now);
        assert_eq!(walk.committed.walk_v2_face_fault_lines, 0);
        assert!(!walk.committed.walk_v2_face_fault_paused);
    }

    #[test]
    fn an_interrupted_cue_cancels_capture_while_waiting_for_person_words() {
        let mut f = Fixture::new();
        f.interrupted();
        let reserves = f.reserves();
        let turn = f.bind_recovery();
        f.walk
            .as_mut()
            .unwrap()
            .required_face_finished(f.boot, turn, Delivery::Whole, f.now + 1);
        let until = Instant::now() + Duration::from_secs(5);
        while f.walk.as_ref().unwrap().face_flow.needs_light_hold() {
            f.tick(true, true);
            assert!(Instant::now() < until, "old capture never cancelled");
            std::thread::park_timeout(Duration::from_millis(1));
        }
        assert!(
            f.peer
                .lock()
                .unwrap()
                .requests
                .iter()
                .any(|request| matches!(request, Request::Cancel { .. }))
        );
        for _ in 0..875 {
            f.tick(true, true);
            assert!(
                f.walk
                    .as_mut()
                    .unwrap()
                    .required_face_line(true, f.now)
                    .is_none()
            );
        }
        assert_eq!(f.reserves(), reserves);
    }

    #[test]
    fn a_decline_stays_quiet_after_a_first_run_voice_restart() {
        let mut f = Fixture::new();
        f.wait(Intent::Notice);
        f.walk
            .as_mut()
            .unwrap()
            .required_face_retry_heard("no", f.now);
        let until = Instant::now() + Duration::from_secs(5);
        while f.walk.as_ref().unwrap().face_flow.needs_light_hold() {
            f.tick(true, true);
            assert!(Instant::now() < until);
            std::thread::park_timeout(Duration::from_millis(1));
        }
        f.walk.as_mut().unwrap().drain_storage_for_test(f.now);
        drop(f.walk.take());
        f.boot = boot(2);
        f.new_walk();
        assert!(f.walk.as_ref().unwrap().committed.walk_v2_face_fault_paused);
        for _ in 0..875 {
            f.tick(true, true);
            assert!(
                f.walk
                    .as_mut()
                    .unwrap()
                    .required_face_line(true, f.now)
                    .is_none()
            );
        }
        assert_eq!(f.reserves(), 1);
        assert!(
            f.walk
                .as_mut()
                .unwrap()
                .required_face_retry_person("try again", f.now, f.now)
        );
        f.wait(Intent::Notice);
        assert_eq!(f.reserves(), 2);
    }

    #[test]
    fn an_absent_face_blocks_start_and_fences_a_late_success_receipt() {
        let mut f = Fixture::new();
        for _ in 0..10 {
            f.now += 100_000;
            let walk = f.walk.as_mut().unwrap();
            walk.poll_required_face(f.now, true, true, false);
            walk.drain_storage_for_test(f.now);
            assert!(walk.required_face_line(true, f.now).is_none());
        }
        assert_eq!(f.reserves(), 0);
        f.success();
        let walk = f.walk.as_mut().unwrap();
        assert!(walk.required_face_line(true, f.now).is_some());
        assert!(walk.bind_required_face(f.boot, 800));
        walk.poll_required_face(f.now + 1, true, true, false);
        walk.required_face_finished(f.boot, 800, Delivery::Whole, f.now + 2);
        walk.drain_storage_for_test(f.now + 2);
        assert!(!walk.required_face_complete);
        assert!(!walk.committed.steps.contains_key(Step::WhoYouAre.name()));
        assert!(walk.required_face_line(true, f.now + 2).is_none());
    }

    #[test]
    fn the_dispatch_and_completion_guard_keeps_a_revoked_face_turn_revoked() {
        for success in [false, true] {
            for expired in [false, true] {
                let mut f = Fixture::new();
                if success {
                    f.success();
                } else {
                    f.wait(Intent::Notice);
                }
                let walk = f.walk.as_mut().unwrap();
                let bound = (f.boot, 850);
                assert!(walk.required_face_line(true, f.now).is_some());
                assert!(walk.bind_required_face(bound.0, bound.1));
                let face = super::super::Framing {
                    size: 0.2,
                    x: 0.0,
                    y: 0.0,
                };
                walk.looked = Some((f.now, Some(face)));
                assert!(crate::coordinator::required_face_output_allowed(
                    walk,
                    bound,
                    Some(bound),
                    f.now,
                ));
                walk.looked = if expired {
                    Some((
                        f.now.saturating_sub(super::super::READ_EVERY_US),
                        Some(face),
                    ))
                } else {
                    Some((f.now, None))
                };
                for _ in 0..2 {
                    assert!(!crate::coordinator::required_face_output_allowed(
                        walk,
                        bound,
                        Some(bound),
                        f.now + 1,
                    ));
                    assert_eq!(walk.required_face_binding(), None);
                }
                walk.required_face_finished(bound.0, bound.1, Delivery::Whole, f.now + 2);
                walk.drain_storage_for_test(f.now + 2);
                assert!(!walk.required_face_complete);
                assert!(!walk.committed.steps.contains_key(Step::WhoYouAre.name()));
                assert!(
                    crate::coordinator::required_face_output_allowed(
                        walk,
                        (f.boot, 851),
                        Some(bound),
                        f.now + 2,
                    ),
                    "ordinary voice does not require a camera"
                );
            }
        }
    }

    #[test]
    fn startup_creates_missing_private_parents_and_refuses_symlink_redirection() {
        let f = Fixture::new();
        let directory = f.root.join("not-yet-created").join("setup").join("face");
        private_directory(&directory).unwrap();
        assert_eq!(std::fs::metadata(&directory).unwrap().mode() & 0o777, 0o700);
        let alias = f.root.join("alias");
        symlink(f.root.join("journal"), &alias).unwrap();
        assert!(private_directory(&alias.join("must-not-exist")).is_err());
        assert!(!f.root.join("journal/must-not-exist").exists());
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(private_directory(&directory).is_err());
    }
    #[path = "checkpoint_reconcile_tests.rs"]
    mod checkpoint_reconcile_tests;
}
