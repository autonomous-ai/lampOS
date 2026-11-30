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

pub(crate) type Shared = Arc<Mutex<Driver<Worker>>>;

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
    let name = progress
        .file_name()
        .ok_or_else(|| io::Error::other("missing progress filename"))?;
    let mut directory_name = name.to_os_string();
    directory_name.push(".required-face");
    let directory = progress.with_file_name(directory_name);
    private_directory(&directory)?;
    let path = directory.join("checkpoint.json");
    // Also validates every ancestor without following symlinks.
    let _ = required_face::store::load(&path)?;
    let known = crate::known_faces::known_file_of(&socket);
    let transport = Socket {
        path: socket,
        runtime: tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?,
    };
    let boot = crate::process::new_boot()?;
    let worker = Worker::start_with_known(path, Some(known), transport)?;
    Ok(Arc::new(Mutex::new(Driver::new(
        required_face::Config { enabled: true },
        boot,
        worker,
    ))))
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
    driver.into_executor().stop_and_join()
}

struct Socket {
    path: PathBuf,
    runtime: tokio::runtime::Runtime,
}

impl Transport for Socket {
    fn exchange(
        &mut self,
        request: &[u8],
        reply: &mut [u8],
        deadline: Duration,
    ) -> Result<usize, TransportFault> {
        self.runtime.block_on(async {
            tokio::time::timeout(deadline, async {
                let mut stream = tokio::net::UnixStream::connect(&self.path)
                    .await
                    .map_err(|_| TransportFault::Unavailable)?;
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

#[derive(Default)]
pub(super) struct Flow {
    fault_words: Option<String>,
    shared: Option<Shared>,
    boot: Option<BootId>,
    eligible: bool,
    gate_eligible: bool,
    started: bool,
    wanted_attempt: Option<u64>,
    pending: Option<Output>,
    playing: Option<(BootId, u64, PlaybackToken, Intent)>,
    /// Retain the actual receipt across a busy local owner lock. Its original
    /// boot, turn and completion time never change while it waits.
    finished: Option<(BootId, u64, Delivery, u64)>,
    pub(super) bindable: bool,
    fault_said: bool,
    failed: bool,
    retryable: bool,
    restart_pending: bool,
    fence_pending: bool,
    residual_light_hold: bool,
}

impl Flow {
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
        }
        self.retryable = true;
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
        self.playing.map(|(boot, turn, _, _)| (boot, turn))
    }

    fn clear_presentation(&mut self) {
        self.eligible = false;
        self.gate_eligible = false;
        self.pending = None;
        self.playing = None;
        self.finished = None;
        self.bindable = false;
        self.started = false;
        self.wanted_attempt = None;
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
    pub(crate) fn poll_required_face(&mut self, now_us: u64, permitted: bool, light_ready: bool) {
        if !self.walk_v2 {
            return;
        }
        let active = self.face_light_hold()
            && self.committed.walk_v2_name_decided
            && !self.voice_paused
            && !self.storage_failed
            && self
                .led
                .as_ref()
                .is_some_and(|led| led.step == Step::WhoYouAre && led.asked_us.is_some());
        let eligible = active && permitted && light_ready;
        if self.face_flow.gate_eligible && !eligible {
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
                }
                Intent::Fault(reason) => {
                    self.face_flow.failed = true;
                    self.records.push(json!({"kind":"onboarding_face_fault",
                        "reason":format!("{reason:?}"),"at_us":now_us}));
                    self.face_flow.pending = Some(output);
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
            // Parent confirmation must reach its matching durable progress
            // acknowledgement before any release/cancel handshake begins.
            if !context.eligible || !self.committed.walk_v2_face_redo {
                return;
            }
            if (driver.has_receipt() || !driver.has_checkpoint())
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
                    self.records
                        .push(json!({"kind":"onboarding_face_attempt","gate":"trial_cue",
                        "speaking":"unavailable","blur":"not_applied_in_trial","at_us":now_us}));
                }
            }
            DriverState::Unavailable | DriverState::ExecutorStopped => self.face_flow.failed = true,
            _ => {}
        }
    }

    pub(super) fn required_face_line(&mut self, can_speak: bool, _now_us: u64) -> Option<String> {
        if !can_speak
            || !self.face_flow.eligible
            || self.face_flow.playing.is_some()
            || self.desired.walk_v2_face_redo
            || self.committed.walk_v2_face_redo
        {
            return None;
        }
        let Some(output) = self.face_flow.pending.as_ref() else {
            if (self.face_flow.failed || self.face_flow.retryable) && !self.face_flow.fault_said {
                self.face_flow.fault_said = true;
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
            Intent::Fault(_) => self.face_flow.fault_words().to_owned(),
            Intent::Stall(_) => return None,
        };
        let line = super::said_as_is(&words)?;
        self.face_flow.bindable = true;
        Some(line)
    }

    pub(super) fn bind_required_face(&mut self, boot: BootId, turn: u64) -> bool {
        self.face_flow.bindable = false;
        if self.face_flow.boot != Some(boot) || !self.face_flow.eligible {
            return false;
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
        let Some((playing_boot, playing_turn, token, intent)) = self.face_flow.playing else {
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
        if !self.face_flow.eligible {
            if self.face_flow.gate_eligible {
                self.face_flow.finished.get_or_insert(completion);
            }
            return;
        }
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
        if !self.walk_v2
            || !(self.face_flow.failed || self.face_flow.retryable)
            || !self.face_light_hold()
        {
            return false;
        }
        let Some(words) = super::walk_v2::command_words(words) else {
            return false;
        };
        if !matches!(words.as_str(), "try again" | "let's try again" | "retry") {
            return false;
        }
        let Some(shared) = self.face_flow.shared.clone() else {
            return true;
        };
        let Ok(mut driver) = shared.try_lock() else {
            return true;
        };
        if driver.retry_after_fault(now_us).is_ok() {
            self.face_flow.failed = false;
            self.face_flow.retryable = false;
            self.face_flow.fault_said = false;
            self.face_flow.started = false;
            self.face_flow.wanted_attempt = None;
            self.face_flow.pending = None;
            self.face_flow.playing = None;
        }
        true
    }

    pub(super) fn fence_required_face(&mut self, now_us: u64) {
        self.face_flow.clear_presentation();
        self.face_flow.fence_pending = true;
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
        assert!(walk.required_face_line(true, f.now).is_none());
        walk.face_flow.failed = true;
        assert!(walk.required_face_line(false, f.now).is_none());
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
    }
    pub(crate) struct Generated(pub(crate) Arc<Mutex<Peer>>);
    impl Transport for Generated {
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
                    authority: Authority {
                        privacy_epoch: 1,
                        reset_generation: 1,
                    },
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
                        target: [7; 32],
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
                Request::Forget { .. } => return Err(TransportFault::Protocol),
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
            let shared = Arc::new(Mutex::new(Driver::new(
                required_face::Config { enabled: true },
                boot(90),
                worker,
            )));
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
            walk.drain_storage_for_test(self.now);
            walk.poll_required_face(self.now, permitted, light);
            walk.drain_storage_for_test(self.now);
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
        assert_eq!(
            f.walk.as_mut().unwrap().required_face_line(true, f.now),
            super::super::said_as_is(FAULT)
        );
        assert!(
            f.walk
                .as_mut()
                .unwrap()
                .required_face_retry_heard("Hey Lamp, try again.", f.now)
        );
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
                    walk.poll_required_face(f.now, true, true);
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
                f.walk
                    .as_mut()
                    .unwrap()
                    .heard("Hey Lamp, try again.", f.now);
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
            assert!(!walk.required_face_retry_heard(words, f.now));
            walk.face_flow.failed = true;
            assert!(walk.required_face_retry_heard(words, f.now), "{words}");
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
            assert!(!walk.required_face_retry_heard(words, f.now), "{words:?}");
        }
        walk.walk_v2 = false;
        assert!(!walk.required_face_retry_heard("Hey Lamp, retry", f.now));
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
        assert_eq!(
            f.walk.as_mut().unwrap().required_face_line(true, f.now),
            super::super::said_as_is(FAULT)
        );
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
}
