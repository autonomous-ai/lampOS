//! A finite speaker-only player for explicitly requested scheduled output.
//!
//! There is no capture device, AEC reference, normal speech permission or clock
//! handshake here. The supervisor must own the sole speaker writer, authenticate
//! grant updates, drain priority controls before each tick, and poll even when
//! no new PCM arrives. A stalled caller cannot renew an expired job. Hardware
//! delay and drain completion are device observations, not acoustic timings.
use crate::{
    RENDER_RATE, RENDER_SAMPLES, Result,
    ownership::PlaybackCursor,
    pcm::{PcmError, PcmFormat, PcmState, PlaybackPcm},
};
use lamp_turn_owner::{
    BootId, Error, MAX_SCHEDULED_FRAMES, MonoTime, ScheduledManifest, ScheduledOutputGrant,
    ScheduledOutputGuard, ScheduledOutputId,
};
use std::io;

/// Negotiated and tracked device queue: at most 40 ms at the render rate.
pub const MAX_SCHEDULED_QUEUED_FRAMES: usize = RENDER_SAMPLES * 4;
/// Nonrenewable deadline from final acceptance, not a blocking drain timeout.
pub const MAX_SCHEDULED_DRAIN_US: u64 = 100_000;

/// Accepted and retired cursors within one finite attempt's device epoch.
/// Only `drained` proves that the complete declared tone and line left the PCM
/// queue under live authority; acceptance or a partial retirement does not.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScheduledProgress {
    pub id: ScheduledOutputId,
    pub manifest: ScheduledManifest,
    pub accepted: PlaybackCursor,
    pub retired: PlaybackCursor,
    pub drained: bool,
}

impl ScheduledProgress {
    /// A saved device completion may support durable settlement by the caller;
    /// it cannot authorize another playback or prove acoustic silence.
    pub fn final_cursor(self) -> Option<PlaybackCursor> {
        (self.drained
            && self.accepted == self.retired
            && self.retired.frame == self.manifest.total_frames())
        .then_some(self.retired)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScheduledWritten {
    /// Retry only the unaccepted suffix, retaining the original id and manifest.
    pub frames: usize,
    pub progress: ScheduledProgress,
}

#[derive(Clone, Copy, Debug)]
struct Job {
    progress: ScheduledProgress,
    finish_deadline: Option<MonoTime>,
    drain_started: bool,
    running_seen: bool,
}

pub struct ScheduledSpeaker {
    pcm: Box<dyn PlaybackPcm>,
    format: PcmFormat,
    guard: ScheduledOutputGuard,
    job: Option<Job>,
    sequence_highwater: u64,
    epoch: u64,
    faulted: bool,
    #[cfg(test)]
    clock: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
}

impl ScheduledSpeaker {
    /// Open the same board speaker alias as ordinary playback (normally
    /// `plug:device_speaker`), with its existing volume/routing untouched.
    /// A fresh worker boot is required for every new writer incarnation.
    #[cfg(target_os = "linux")]
    pub fn open(device: &str, boot: BootId, worker_boot: BootId) -> Result<Self> {
        let (pcm, format) = crate::pcm::open_playback_pcm(device, false)?;
        Self::with_pcm(pcm, format, boot, worker_boot)
    }

    /// Supply a nonblocking playback queue for host tests or a software device.
    /// This API cannot open capture or create a capture/reference handshake.
    pub fn with_pcm(
        pcm: Box<dyn PlaybackPcm>,
        format: PcmFormat,
        boot: BootId,
        worker_boot: BootId,
    ) -> Result<Self> {
        if format.rate != RENDER_RATE
            || format.period_frames <= 0
            || format.period_frames > RENDER_SAMPLES as i64
            || format.buffer_frames <= 0
            || format.buffer_frames > MAX_SCHEDULED_QUEUED_FRAMES as i64
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "scheduled playback requires mono render PCM and at most a 40 ms queue",
            )
            .into());
        }
        Ok(Self {
            pcm,
            format,
            guard: ScheduledOutputGuard::new(boot, worker_boot),
            job: None,
            sequence_highwater: 0,
            epoch: 0,
            faulted: false,
            #[cfg(test)]
            clock: None,
        })
    }

    pub fn format(&self) -> PcmFormat {
        self.format
    }

    /// Serialize renewals/revocation in the sole writer. Even a valid newer
    /// grant cannot revive queued audio whose previous lease already expired.
    pub fn install(&mut self, grant: ScheduledOutputGrant) -> Result<()> {
        if self.faulted {
            return Err(Error::Faulted.into());
        }
        let prior = self
            .job
            .filter(|job| !job.progress.drained)
            .map(|job| self.authorize(job.progress));
        // Retain the incoming revision even if prior authority has lapsed.
        let installed = self.guard.install(self.now(), grant);
        if let Some(Err(error)) = prior {
            return self.fail(error);
        }
        if let Err(error) = installed {
            return self.fail(error.into());
        }
        if !grant.granted() {
            return self.cancel();
        }
        if let Some(job) = self.job.filter(|job| !job.progress.drained)
            && let Err(error) = self.authorize(job.progress)
        {
            return self.fail(error);
        }
        Ok(())
    }

    /// Consume one id exactly once. Cancellation, reset and completion never
    /// rewind this high-water, so fresh grants cannot replay a used attempt.
    pub fn begin(&mut self, id: ScheduledOutputId, manifest: ScheduledManifest) -> Result<()> {
        let result = self.begin_inner(id, manifest);
        match result {
            Ok(()) => Ok(()),
            Err(error) => self.fail(error),
        }
    }

    fn begin_inner(&mut self, id: ScheduledOutputId, manifest: ScheduledManifest) -> Result<()> {
        if self.faulted {
            return Err(Error::Faulted.into());
        }
        if self.job.is_some_and(|job| !job.progress.drained) {
            return Err(Error::AlreadyPlaying.into());
        }
        if id.sequence() <= self.sequence_highwater {
            return Err(Error::StalePlayback.into());
        }
        self.guard.check(self.now(), id, manifest)?;
        if manifest.total_frames() == 0 || manifest.total_frames() > MAX_SCHEDULED_FRAMES {
            return Err(Error::MalformedState.into());
        }
        self.sequence_highwater = id.sequence();
        self.epoch = self.epoch.checked_add(1).ok_or(Error::CounterExhausted)?;
        self.job = None;
        self.reset_pcm()?;
        self.guard.check(self.now(), id, manifest)?;
        let cursor = PlaybackCursor {
            epoch: self.epoch,
            frame: 0,
        };
        self.job = Some(Job {
            progress: ScheduledProgress {
                id,
                manifest,
                accepted: cursor,
                retired: cursor,
                drained: false,
            },
            finish_deadline: None,
            drain_started: false,
            running_seen: false,
        });
        Ok(())
    }

    /// Submit at most one 10 ms chunk with its original id and full manifest.
    /// The trusted renderer must provide only the immutable PCM it hashed into
    /// that manifest. Partial writes do not change the manifest or frame budget.
    pub fn try_write(
        &mut self,
        id: ScheduledOutputId,
        manifest: ScheduledManifest,
        samples: &[i16],
    ) -> Result<ScheduledWritten> {
        match self.write_inner(id, manifest, samples) {
            Ok(written) => Ok(written),
            Err(error) => self.fail(error),
        }
    }

    fn write_inner(
        &mut self,
        id: ScheduledOutputId,
        manifest: ScheduledManifest,
        samples: &[i16],
    ) -> Result<ScheduledWritten> {
        let job = self.live_job()?;
        if job.progress.id != id || job.progress.manifest != manifest {
            return Err(Error::StaleOwner.into());
        }
        if job.progress.drained || job.finish_deadline.is_some() {
            return Err(Error::StalePlayback.into());
        }
        let remaining = manifest.total_frames() - job.progress.accepted.frame;
        if samples.is_empty() || samples.len() > RENDER_SAMPLES || samples.len() as u64 > remaining
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "scheduled write exceeds its 10 ms chunk or finite manifest",
            )
            .into());
        }
        let available = self.observe_queue()?;
        self.authorize(job.progress)?;
        let offered = samples.len().min(available);
        let frames = if offered == 0 {
            0
        } else {
            match self.pcm.writei(&samples[..offered]) {
                Ok(frames) if frames <= offered => frames,
                Ok(_) => return Err(io::Error::other("PCM accepted more than offered").into()),
                Err(error) if would_block(&error) => 0,
                Err(error) => return Err(error.into()),
            }
        };
        // Record all actual acceptance before the post-write authority check.
        let now = self.now();
        let job = self.job.as_mut().ok_or(Error::NoAuthority)?;
        job.progress.accepted.frame += frames as u64;
        if job.progress.accepted.frame == manifest.total_frames() {
            job.finish_deadline = Some(
                now.checked_add(MAX_SCHEDULED_DRAIN_US)
                    .ok_or(Error::InvalidLease)?,
            );
        }
        let progress = job.progress;
        self.authorize(progress)?;
        self.start_prepared()?;
        let progress = self.poll_inner()?;
        Ok(ScheduledWritten { frames, progress })
    }

    /// Poll every worker tick, including when the producer has no next chunk.
    /// Full acceptance automatically starts a nonblocking finite drain.
    pub fn poll(&mut self) -> Result<ScheduledProgress> {
        match self.poll_inner() {
            Ok(progress) => Ok(progress),
            Err(error) => self.fail(error),
        }
    }

    /// Refuse a tone-only or partial-line end. Repeated calls cannot move the
    /// final acceptance deadline. `drained == false` means keep pumping controls
    /// and polling; it never means completion or permission to acknowledge.
    pub fn finish(&mut self) -> Result<ScheduledProgress> {
        if let Some(job) = self.job
            && job.progress.accepted.frame == job.progress.manifest.total_frames()
        {
            return self.poll();
        }
        self.fail(
            io::Error::new(io::ErrorKind::UnexpectedEof, "scheduled PCM is incomplete").into(),
        )
    }

    fn poll_inner(&mut self) -> Result<ScheduledProgress> {
        let job = self.live_job()?;
        if job.progress.drained {
            // This saved historical evidence authorizes no new device work.
            return Ok(job.progress);
        }
        self.authorize(job.progress)?;
        if job.finish_deadline.is_some() {
            self.poll_drain()?;
        } else {
            self.observe_queue()?;
        }
        Ok(self.job.ok_or(Error::NoAuthority)?.progress)
    }

    fn start_prepared(&mut self) -> Result<()> {
        if self.pcm.state() != PcmState::Prepared {
            return Ok(());
        }
        // ALSA normally starts automatically at one period. Software playback
        // queues can require an explicit start; neither case needs capture or
        // a reference handshake. Validate queued debt before starting so a reset
        // cannot turn discarded final samples into an empty successful drain.
        self.observe_queue()?;
        let job = self.live_job()?;
        let queued = job.progress.accepted.frame - job.progress.retired.frame;
        if queued == 0
            || (queued < self.format.period_frames as u64 && job.finish_deadline.is_none())
        {
            return Ok(());
        }
        self.authorize(job.progress)?;
        self.check_deadline()?;
        self.pcm.start()?;
        self.authorize(job.progress)?;
        self.check_deadline()?;
        self.job.as_mut().ok_or(Error::NoAuthority)?.running_seen = true;
        Ok(())
    }

    fn observe_queue(&mut self) -> Result<usize> {
        let job = self.live_job()?;
        self.authorize(job.progress)?;
        self.check_deadline()?;
        let observation = self.pcm.avail_delay();
        let state = self.pcm.state();
        self.authorize(job.progress)?;
        self.check_deadline()?;
        if state == PcmState::Setup && job.drain_started {
            if let Err(error) = observation
                && error.errno() != crate::device::errno::BADFD
            {
                return Err(error.into());
            }
            self.complete_drain()?;
            return Ok(0);
        }
        let (available, queued) = observation?;
        let pending = job.progress.accepted.frame - job.progress.retired.frame;
        if available < 0
            || queued < 0
            || queued > self.format.buffer_frames
            || queued as u64 > pending
            || !matches!(
                state,
                PcmState::Prepared | PcmState::Running | PcmState::Draining
            )
            || (state == PcmState::Draining && !job.drain_started)
            || (state == PcmState::Prepared && (job.running_seen || queued as u64 != pending))
        {
            return Err(
                io::Error::other("scheduled PCM queue reset, underrun or discontinuity").into(),
            );
        }
        let live = self.job.as_mut().ok_or(Error::NoAuthority)?;
        live.running_seen |= matches!(state, PcmState::Running | PcmState::Draining);
        live.progress.retired.frame = live.progress.accepted.frame - queued as u64;
        Ok((available as usize).min((self.format.buffer_frames - queued) as usize))
    }

    fn poll_drain(&mut self) -> Result<()> {
        let job = self.live_job()?;
        self.authorize(job.progress)?;
        self.check_deadline()?;
        if job.progress.accepted.frame != job.progress.manifest.total_frames() {
            return Err(Error::MalformedState.into());
        }
        match self.pcm.state() {
            PcmState::Setup if job.drain_started => return self.complete_drain(),
            PcmState::Prepared if !job.running_seen => {}
            PcmState::Running => {}
            PcmState::Draining if job.drain_started => {}
            _ => {
                return Err(
                    io::Error::other("scheduled PCM underran or reset before drain").into(),
                );
            }
        }
        // Observe before the first drain as well: a reset after final acceptance
        // must not turn an empty prepared queue into a successful completion.
        self.observe_queue()?;
        if self.job.is_some_and(|job| job.progress.drained) {
            return Ok(());
        }
        self.job.as_mut().ok_or(Error::NoAuthority)?.drain_started = true;
        let drained = self.pcm.drain();
        self.authorize(job.progress)?;
        self.check_deadline()?;
        match drained {
            Ok(()) => self.complete_drain(),
            Err(error) if would_block(&error) => {
                // ALSA can complete its asynchronous drain between calls.
                if self.pcm.state() == PcmState::Setup {
                    self.complete_drain()
                } else {
                    self.observe_queue().map(|_| ())
                }
            }
            Err(error) => Err(error.into()),
        }
    }

    fn complete_drain(&mut self) -> Result<()> {
        let job = self.live_job()?;
        self.authorize(job.progress)?;
        self.check_deadline()?;
        if !job.drain_started || job.progress.accepted.frame != job.progress.manifest.total_frames()
        {
            return Err(Error::MalformedState.into());
        }
        if let Err(error) = self.pcm.prepare() {
            self.faulted = true;
            return Err(error.into());
        }
        // Never turn a returning device call after expiry into completion.
        self.authorize(job.progress)?;
        self.check_deadline()?;
        let live = self.job.as_mut().ok_or(Error::NoAuthority)?;
        live.progress.retired = live.progress.accepted;
        live.progress.drained = true;
        live.finish_deadline = None;
        Ok(())
    }

    fn check_deadline(&self) -> Result<()> {
        if self
            .job
            .and_then(|job| job.finish_deadline)
            .is_some_and(|deadline| self.now() >= deadline)
        {
            return Err(
                io::Error::new(io::ErrorKind::TimedOut, "scheduled drain exceeded 100 ms").into(),
            );
        }
        Ok(())
    }

    fn authorize(&mut self, progress: ScheduledProgress) -> Result<()> {
        self.guard
            .check(self.now(), progress.id, progress.manifest)
            .map_err(Into::into)
    }

    fn live_job(&self) -> Result<Job> {
        if self.faulted {
            return Err(Error::Faulted.into());
        }
        self.job.ok_or_else(|| Error::NoAuthority.into())
    }

    /// Immediate discard, never drain. Failure fences this instance: the caller
    /// must report cleanup failure and must not open a competing writer.
    pub fn cancel(&mut self) -> Result<()> {
        self.guard.invalidate();
        self.job = None;
        self.reset_pcm()
    }

    fn reset_pcm(&mut self) -> Result<()> {
        if let Err(error) = self.pcm.discard() {
            self.faulted = true;
            return Err(error.into());
        }
        if let Err(error) = self.pcm.prepare() {
            self.faulted = true;
            return Err(error.into());
        }
        Ok(())
    }

    fn fail<T>(&mut self, error: Box<dyn std::error::Error + Send + Sync>) -> Result<T> {
        match self.cancel() {
            Ok(()) => Err(error),
            Err(cleanup) => {
                Err(io::Error::other(format!("{error}; discard/reset failed: {cleanup}")).into())
            }
        }
    }

    fn now(&self) -> MonoTime {
        #[cfg(test)]
        if let Some(clock) = &self.clock {
            return MonoTime::from_micros(clock.load(std::sync::atomic::Ordering::SeqCst));
        }
        MonoTime::from_micros(lamp_ipc::monotonic_us())
    }
}

impl Drop for ScheduledSpeaker {
    fn drop(&mut self) {
        // Destruction never plays the tail. Explicit cancel reports any error;
        // Drop can only make this last bounded discard attempt before closing.
        let _ = self.pcm.discard();
    }
}

fn would_block(error: &PcmError) -> bool {
    io::Error::from_raw_os_error(error.errno()).kind() == io::ErrorKind::WouldBlock
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pcm::PcmResult;
    use lamp_turn_owner::ScheduledOutputIssuer;
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    };

    struct FakeState {
        state: PcmState,
        queued: usize,
        accepted: Vec<i16>,
        partial: usize,
        writes: usize,
        drains: usize,
        starts: usize,
        discards: usize,
        prepares: usize,
        write_errno: Option<i32>,
        start_errno: Option<i32>,
        observe_errno: Option<i32>,
        drain_errno: Option<i32>,
        discard_errno: Option<i32>,
        prepare_errno: Option<i32>,
        observation: Option<(i64, i64)>,
        over_accept: bool,
        reset_after_write: bool,
        drain_stalls: bool,
        write_at: Option<u64>,
        start_at: Option<u64>,
        observe_at: Option<u64>,
        drain_at: Option<u64>,
        prepare_at: Option<u64>,
    }

    impl Default for FakeState {
        fn default() -> Self {
            Self {
                state: PcmState::Prepared,
                queued: 0,
                accepted: Vec::new(),
                partial: RENDER_SAMPLES,
                writes: 0,
                drains: 0,
                starts: 0,
                discards: 0,
                prepares: 0,
                write_errno: None,
                start_errno: None,
                observe_errno: None,
                drain_errno: None,
                discard_errno: None,
                prepare_errno: None,
                observation: None,
                over_accept: false,
                reset_after_write: false,
                drain_stalls: false,
                write_at: None,
                start_at: None,
                observe_at: None,
                drain_at: None,
                prepare_at: None,
            }
        }
    }

    struct FakePcm {
        state: Arc<Mutex<FakeState>>,
        clock: Arc<AtomicU64>,
    }

    impl PlaybackPcm for FakePcm {
        fn avail_delay(&self) -> PcmResult<(i64, i64)> {
            let mut state = self.state.lock().unwrap();
            if let Some(at) = state.observe_at.take() {
                self.clock.store(at, Ordering::SeqCst);
            }
            if let Some(errno) = state.observe_errno.take() {
                return Err(PcmError::new("fake_avail_delay", errno));
            }
            Ok(state.observation.take().unwrap_or((
                MAX_SCHEDULED_QUEUED_FRAMES.saturating_sub(state.queued) as i64,
                state.queued as i64,
            )))
        }

        fn start(&self) -> PcmResult<()> {
            let mut state = self.state.lock().unwrap();
            state.starts += 1;
            if let Some(at) = state.start_at.take() {
                self.clock.store(at, Ordering::SeqCst);
            }
            if let Some(errno) = state.start_errno.take() {
                return Err(PcmError::new("fake_start", errno));
            }
            state.state = PcmState::Running;
            Ok(())
        }

        fn writei(&self, samples: &[i16]) -> PcmResult<usize> {
            let mut state = self.state.lock().unwrap();
            state.writes += 1;
            if let Some(at) = state.write_at.take() {
                self.clock.store(at, Ordering::SeqCst);
            }
            if let Some(errno) = state.write_errno.take() {
                return Err(PcmError::new("fake_writei", errno));
            }
            if state.over_accept {
                return Ok(samples.len() + 1);
            }
            let frames = samples
                .len()
                .min(state.partial)
                .min(MAX_SCHEDULED_QUEUED_FRAMES - state.queued);
            state.accepted.extend_from_slice(&samples[..frames]);
            state.queued += frames;
            if state.state == PcmState::Running || state.queued >= RENDER_SAMPLES {
                state.state = PcmState::Running;
            }
            if state.reset_after_write {
                state.queued = 0;
                state.state = PcmState::Prepared;
            }
            Ok(frames)
        }

        fn drain(&self) -> PcmResult<()> {
            let mut state = self.state.lock().unwrap();
            state.drains += 1;
            if let Some(at) = state.drain_at.take() {
                self.clock.store(at, Ordering::SeqCst);
            }
            if let Some(errno) = state.drain_errno.take() {
                return Err(PcmError::new("fake_drain", errno));
            }
            if state.queued > 0 || state.drain_stalls {
                state.state = PcmState::Draining;
                return Err(PcmError::new(
                    "fake_drain",
                    rustix::io::Errno::AGAIN.raw_os_error(),
                ));
            }
            state.state = PcmState::Setup;
            Ok(())
        }

        fn prepare(&self) -> PcmResult<()> {
            let mut state = self.state.lock().unwrap();
            state.prepares += 1;
            if let Some(at) = state.prepare_at.take() {
                self.clock.store(at, Ordering::SeqCst);
            }
            if let Some(errno) = state.prepare_errno.take() {
                return Err(PcmError::new("fake_prepare", errno));
            }
            state.queued = 0;
            state.state = PcmState::Prepared;
            Ok(())
        }

        fn state(&self) -> PcmState {
            self.state.lock().unwrap().state
        }

        fn discard(&self) -> PcmResult<()> {
            let mut state = self.state.lock().unwrap();
            state.discards += 1;
            if let Some(errno) = state.discard_errno.take() {
                return Err(PcmError::new("fake_discard", errno));
            }
            state.queued = 0;
            state.state = PcmState::Setup;
            Ok(())
        }
    }

    fn boot(byte: u8) -> BootId {
        BootId::new([byte; 16]).unwrap()
    }
    fn at(us: u64) -> MonoTime {
        MonoTime::from_micros(us)
    }
    fn format() -> PcmFormat {
        PcmFormat {
            rate: RENDER_RATE,
            period_frames: RENDER_SAMPLES as i64,
            buffer_frames: MAX_SCHEDULED_QUEUED_FRAMES as i64,
        }
    }

    struct Rig {
        speaker: ScheduledSpeaker,
        pcm: Arc<Mutex<FakeState>>,
        clock: Arc<AtomicU64>,
        issuer: ScheduledOutputIssuer,
        id: ScheduledOutputId,
        manifest: ScheduledManifest,
        first_grant: ScheduledOutputGrant,
    }

    impl Rig {
        fn new(frames: u64) -> Self {
            let pcm = Arc::new(Mutex::new(FakeState::default()));
            let clock = Arc::new(AtomicU64::new(1_000));
            let mut speaker = ScheduledSpeaker::with_pcm(
                Box::new(FakePcm {
                    state: pcm.clone(),
                    clock: clock.clone(),
                }),
                format(),
                boot(1),
                boot(2),
            )
            .unwrap();
            speaker.clock = Some(clock.clone());
            let mut issuer = ScheduledOutputIssuer::new(boot(1), boot(2));
            let id = issuer.next_id().unwrap();
            let manifest = ScheduledManifest::new([9; 32], frames).unwrap();
            let first_grant = issuer.grant(at(1_000), at(1_000), id, manifest).unwrap();
            speaker.install(first_grant).unwrap();
            speaker.begin(id, manifest).unwrap();
            Self {
                speaker,
                pcm,
                clock,
                issuer,
                id,
                manifest,
                first_grant,
            }
        }

        fn write(&mut self, frames: usize) -> Result<ScheduledWritten> {
            self.speaker
                .try_write(self.id, self.manifest, &vec![1; frames])
        }

        fn retire(&mut self, frames: usize) {
            let mut pcm = self.pcm.lock().unwrap();
            assert!(frames <= pcm.queued);
            pcm.queued -= frames;
            if pcm.queued == 0 && pcm.state == PcmState::Draining && !pcm.drain_stalls {
                pcm.state = PcmState::Setup;
            }
        }

        fn renew(&mut self, micros: u64) -> Result<()> {
            self.clock.store(micros, Ordering::SeqCst);
            let grant = self
                .issuer
                .grant(at(micros), at(micros), self.id, self.manifest)
                .unwrap();
            self.speaker.install(grant)
        }

        fn assert_cancelled(&mut self) {
            assert_eq!(self.pcm.lock().unwrap().queued, 0);
            assert!(self.speaker.poll().is_err());
            assert!(self.speaker.finish().is_err());
        }
    }

    #[test]
    fn partial_writes_and_last_tail_retire_without_capture_or_reference_handshake() {
        let mut rig = Rig::new(480);
        rig.pcm.lock().unwrap().partial = 120;
        let first = rig.write(240).unwrap();
        assert_eq!(first.frames, 120);
        assert_eq!(first.progress.accepted.frame, 120);
        assert_eq!(first.progress.retired.frame, 0);
        assert_eq!(first.progress.final_cursor(), None);
        assert_eq!(rig.write(120).unwrap().frames, 120);
        rig.pcm.lock().unwrap().partial = 240;
        let last = rig.write(240).unwrap();
        assert_eq!(last.progress.accepted.frame, 480);
        assert_eq!(last.progress.retired.frame, 0);
        assert!(!last.progress.drained);
        assert!(!rig.speaker.finish().unwrap().drained);
        rig.retire(479);
        let tail = rig.speaker.poll().unwrap();
        assert_eq!(tail.retired.frame, 479);
        assert_eq!(tail.final_cursor(), None);
        rig.retire(1);
        let complete = rig.speaker.finish().unwrap();
        assert_eq!(
            complete.final_cursor(),
            Some(PlaybackCursor {
                epoch: 1,
                frame: 480
            })
        );
        // No capture device, reference peer, zero prime or explicit clock start.
        let pcm = rig.pcm.lock().unwrap();
        assert_eq!(pcm.starts, 0);
        assert_eq!(pcm.accepted, vec![1; 480]);
        drop(pcm);
        rig.clock.store(1_000_000, Ordering::SeqCst);
        assert_eq!(rig.speaker.poll().unwrap(), complete);
    }

    #[test]
    fn queue_and_chunk_caps_hold_even_when_device_reports_extra_space() {
        assert_eq!(MAX_SCHEDULED_FRAMES, u64::from(RENDER_RATE) * 21);
        let mut rig = Rig::new(1_440);
        for _ in 0..4 {
            assert_eq!(rig.write(240).unwrap().frames, 240);
        }
        assert_eq!(rig.pcm.lock().unwrap().queued, 960);
        rig.pcm.lock().unwrap().observation = Some((100_000, 960));
        assert_eq!(rig.write(240).unwrap().frames, 0);
        assert_eq!(rig.pcm.lock().unwrap().writes, 4);
        rig.retire(240);
        assert_eq!(rig.write(240).unwrap().frames, 240);
        assert_eq!(rig.pcm.lock().unwrap().queued, 960);
        for frames in [0, RENDER_SAMPLES + 1] {
            let mut rig = Rig::new(480);
            assert!(rig.write(frames).is_err());
            assert_eq!(rig.pcm.lock().unwrap().writes, 0);
        }
        let mut rig = Rig::new(100);
        assert!(rig.write(101).is_err());
        assert_eq!(rig.pcm.lock().unwrap().writes, 0);
    }

    #[test]
    fn a_subperiod_final_chunk_drains_without_a_clock_prime() {
        let mut rig = Rig::new(100);
        let written = rig.write(100).unwrap();
        assert_eq!(written.frames, 100);
        assert_eq!(written.progress.final_cursor(), None);
        assert_eq!(rig.pcm.lock().unwrap().state, PcmState::Draining);
        rig.retire(100);
        assert_eq!(
            rig.speaker.finish().unwrap().final_cursor().unwrap().frame,
            100
        );
        assert_eq!(rig.pcm.lock().unwrap().starts, 1);
    }

    #[test]
    fn software_pcm_starts_and_retires_successive_jobs_without_capture() {
        let clock = Arc::new(AtomicU64::new(1_000));
        let received = Arc::new(Mutex::new(Vec::new()));
        let (pcm_clock, sink) = (clock.clone(), received.clone());
        let pcm = crate::soft_pcm::SoftPcm::with_clock(
            move || pcm_clock.load(Ordering::SeqCst),
            move |samples| sink.lock().unwrap().extend_from_slice(samples),
        );
        let mut speaker =
            ScheduledSpeaker::with_pcm(Box::new(pcm), crate::soft_pcm::FORMAT, boot(1), boot(2))
                .unwrap();
        speaker.clock = Some(clock.clone());
        let mut issuer = ScheduledOutputIssuer::new(boot(1), boot(2));
        let manifest = ScheduledManifest::new([9; 32], 1_440).unwrap();
        for epoch in 1..=2 {
            let id = issuer.next_id().unwrap();
            let now = at(clock.load(Ordering::SeqCst));
            speaker
                .install(issuer.grant(now, now, id, manifest).unwrap())
                .unwrap();
            speaker.begin(id, manifest).unwrap();
            for block in 1..=6 {
                let written = speaker
                    .try_write(id, manifest, &[2; RENDER_SAMPLES])
                    .unwrap();
                assert_eq!(written.frames, RENDER_SAMPLES);
                assert!(!written.progress.drained);
                clock.fetch_add(10_000, Ordering::SeqCst);
                let now = at(clock.load(Ordering::SeqCst));
                speaker
                    .install(issuer.grant(now, now, id, manifest).unwrap())
                    .unwrap();
                let progress = speaker.poll().unwrap();
                assert_eq!(progress.retired.frame, block * RENDER_SAMPLES as u64);
                assert_eq!(progress.drained, block == 6);
            }
            assert_eq!(
                speaker.finish().unwrap().final_cursor(),
                Some(PlaybackCursor {
                    epoch,
                    frame: 1_440
                })
            );
        }
        assert_eq!(*received.lock().unwrap(), vec![2; 2_880]);
    }

    #[test]
    fn prepared_start_failure_or_return_after_expiry_discards_without_completion() {
        for expires in [false, true] {
            let mut rig = Rig::new(100);
            if expires {
                rig.pcm.lock().unwrap().start_at = Some(51_000);
            } else {
                rig.pcm.lock().unwrap().start_errno = Some(rustix::io::Errno::IO.raw_os_error());
            }
            assert!(rig.write(100).is_err());
            assert_eq!(rig.pcm.lock().unwrap().drains, 0);
            rig.assert_cancelled();
        }
    }

    #[test]
    fn tone_only_or_partial_line_cannot_finish_even_after_all_accepted_tone_retires() {
        let mut rig = Rig::new(480);
        rig.write(240).unwrap();
        rig.retire(240);
        let status = rig.speaker.poll().unwrap();
        assert_eq!(status.accepted.frame, 240);
        assert_eq!(status.retired.frame, 240);
        assert_eq!(status.final_cursor(), None);
        assert!(rig.speaker.finish().is_err());
        rig.assert_cancelled();
        assert_eq!(rig.pcm.lock().unwrap().drains, 0);
    }

    #[test]
    fn every_chunk_keeps_its_original_id_digest_and_total() {
        for which in 0..4 {
            let mut rig = Rig::new(480);
            rig.write(120).unwrap();
            let (id, manifest) = match which {
                0 => (ScheduledOutputId::new(boot(1), 2).unwrap(), rig.manifest),
                1 => (ScheduledOutputId::new(boot(3), 1).unwrap(), rig.manifest),
                2 => (rig.id, ScheduledManifest::new([8; 32], 480).unwrap()),
                _ => (rig.id, ScheduledManifest::new([9; 32], 481).unwrap()),
            };
            assert!(rig.speaker.try_write(id, manifest, &[2; 120]).is_err());
            assert_eq!(rig.pcm.lock().unwrap().accepted, vec![1; 120]);
            rig.assert_cancelled();
        }
    }

    #[test]
    fn revoke_wrong_worker_or_reordered_grant_drops_pending_frames() {
        for which in 0..3 {
            let mut rig = Rig::new(480);
            rig.write(240).unwrap();
            match which {
                0 => {
                    let revoked = rig.issuer.revoke(at(1_000)).unwrap();
                    rig.speaker.install(revoked).unwrap();
                }
                1 => {
                    let mut other = ScheduledOutputIssuer::new(boot(1), boot(3));
                    let wrong = other
                        .grant(at(1_000), at(1_000), rig.id, rig.manifest)
                        .unwrap();
                    assert!(rig.speaker.install(wrong).is_err());
                }
                _ => assert!(rig.speaker.install(rig.first_grant).is_err()),
            }
            rig.assert_cancelled();
            assert!(rig.speaker.install(rig.first_grant).is_err());
            assert_eq!(rig.pcm.lock().unwrap().accepted.len(), 240);
        }
    }

    #[test]
    fn no_grant_or_new_identity_cannot_borrow_queued_authority() {
        let mut rig = Rig::new(480);
        rig.write(240).unwrap();
        let next = rig.issuer.next_id().unwrap();
        let grant = rig
            .issuer
            .grant(at(1_000), at(1_000), next, rig.manifest)
            .unwrap();
        assert!(rig.speaker.install(grant).is_err());
        rig.assert_cancelled();
        assert!(rig.speaker.begin(next, rig.manifest).is_err());
        assert_eq!(rig.pcm.lock().unwrap().accepted.len(), 240);
    }

    #[test]
    fn expiry_drops_queue_and_fresh_renewal_cannot_hide_the_lapse() {
        let mut rig = Rig::new(480);
        rig.write(240).unwrap();
        rig.clock.store(51_000, Ordering::SeqCst);
        assert!(rig.write(240).is_err());
        assert_eq!(rig.pcm.lock().unwrap().accepted.len(), 240);
        rig.assert_cancelled();

        let mut rig = Rig::new(480);
        rig.write(240).unwrap();
        assert!(rig.renew(51_000).is_err());
        rig.assert_cancelled();
        assert!(rig.renew(52_000).is_ok());
        assert!(rig.speaker.begin(rig.id, rig.manifest).is_err());
    }

    #[test]
    fn returning_observation_or_write_after_expiry_cannot_keep_audio() {
        for during_write in [false, true] {
            let mut rig = Rig::new(480);
            if during_write {
                rig.pcm.lock().unwrap().write_at = Some(51_000);
            } else {
                rig.pcm.lock().unwrap().observe_at = Some(51_000);
            }
            assert!(rig.write(240).is_err());
            let physically_accepted = rig.pcm.lock().unwrap().accepted.len();
            assert_eq!(physically_accepted, if during_write { 240 } else { 0 });
            rig.assert_cancelled();
        }
    }

    #[test]
    fn returning_drain_or_final_prepare_after_expiry_never_proves_completion() {
        let mut rig = Rig::new(240);
        rig.pcm.lock().unwrap().drain_at = Some(51_000);
        assert!(rig.write(240).is_err());
        rig.assert_cancelled();

        let mut rig = Rig::new(240);
        rig.write(240).unwrap();
        rig.retire(240);
        rig.pcm.lock().unwrap().prepare_at = Some(51_000);
        assert!(rig.speaker.finish().is_err());
        rig.assert_cancelled();
    }

    #[test]
    fn final_queue_retirement_after_expiry_has_no_completion() {
        let mut rig = Rig::new(240);
        let accepted = rig.write(240).unwrap().progress;
        assert_eq!(accepted.final_cursor(), None);
        rig.retire(240);
        rig.clock.store(51_000, Ordering::SeqCst);
        assert!(rig.speaker.poll().is_err());
        rig.assert_cancelled();
    }

    #[test]
    fn drain_deadline_is_nonblocking_and_never_extended_by_renewals() {
        let mut rig = Rig::new(240);
        rig.pcm.lock().unwrap().drain_stalls = true;
        assert!(!rig.write(240).unwrap().progress.drained);
        assert_eq!(rig.clock.load(Ordering::SeqCst), 1_000);
        rig.renew(41_000).unwrap();
        assert!(!rig.speaker.finish().unwrap().drained);
        rig.renew(81_000).unwrap();
        assert!(!rig.speaker.finish().unwrap().drained);
        rig.clock.store(101_000, Ordering::SeqCst);
        let error = rig.speaker.finish().unwrap_err();
        assert_eq!(
            error.downcast_ref::<io::Error>().unwrap().kind(),
            io::ErrorKind::TimedOut
        );
        rig.assert_cancelled();
    }

    #[test]
    fn write_observe_drain_and_underrun_errors_never_recover_or_replay() {
        for which in 0..4 {
            let mut rig = Rig::new(480);
            rig.write(240).unwrap();
            {
                let mut pcm = rig.pcm.lock().unwrap();
                match which {
                    0 => pcm.write_errno = Some(rustix::io::Errno::IO.raw_os_error()),
                    1 => pcm.observe_errno = Some(rustix::io::Errno::PIPE.raw_os_error()),
                    2 => pcm.drain_errno = Some(rustix::io::Errno::PIPE.raw_os_error()),
                    _ => pcm.state = PcmState::XRun,
                }
            }
            assert!(rig.write(240).is_err());
            rig.assert_cancelled();
            rig.renew(2_000).unwrap();
            assert!(rig.speaker.begin(rig.id, rig.manifest).is_err());
        }
    }

    #[test]
    fn spurious_reset_or_impossible_device_accounting_is_not_retirement() {
        for which in 0..4 {
            let mut rig = Rig::new(480);
            rig.write(240).unwrap();
            {
                let mut pcm = rig.pcm.lock().unwrap();
                match which {
                    0 => pcm.state = PcmState::Prepared,
                    1 => pcm.observation = Some((900, 241)),
                    2 => pcm.observation = Some((960, -1)),
                    _ => pcm.over_accept = true,
                }
            }
            assert!(rig.write(120).is_err());
            rig.assert_cancelled();
        }
    }

    #[test]
    fn failed_discard_or_prepare_permanently_fences_this_writer() {
        for discard in [true, false] {
            let mut rig = Rig::new(480);
            rig.write(240).unwrap();
            if discard {
                rig.pcm.lock().unwrap().discard_errno = Some(rustix::io::Errno::IO.raw_os_error());
            } else {
                rig.pcm.lock().unwrap().prepare_errno = Some(rustix::io::Errno::IO.raw_os_error());
            }
            assert!(rig.speaker.cancel().is_err());
            assert!(rig.speaker.faulted);
            if discard {
                // A failed discard never claims the old queued tail is gone.
                assert_eq!(rig.pcm.lock().unwrap().queued, 240);
            }
            assert!(rig.renew(2_000).is_err());
            assert!(rig.write(240).is_err());
            assert_eq!(rig.pcm.lock().unwrap().accepted.len(), 240);
        }
    }

    #[test]
    fn final_prepare_failure_has_no_success_receipt() {
        let mut rig = Rig::new(240);
        rig.write(240).unwrap();
        rig.retire(240);
        rig.pcm.lock().unwrap().prepare_errno = Some(rustix::io::Errno::IO.raw_os_error());
        assert!(rig.speaker.finish().is_err());
        assert!(rig.speaker.faulted);
        rig.assert_cancelled();
    }

    #[test]
    fn a_reset_after_final_acceptance_is_not_a_successful_empty_drain() {
        for frames in [240, 480] {
            let mut rig = Rig::new(frames);
            if frames == 480 {
                rig.write(240).unwrap();
            }
            rig.pcm.lock().unwrap().reset_after_write = true;
            assert!(rig.write(240).is_err());
            assert_eq!(rig.pcm.lock().unwrap().drains, 0);
            rig.assert_cancelled();
        }
    }

    #[test]
    fn completed_or_cancelled_attempts_cannot_be_replayed_with_new_grants() {
        for complete in [true, false] {
            let mut rig = Rig::new(240);
            rig.write(240).unwrap();
            if complete {
                rig.retire(240);
                assert!(rig.speaker.finish().unwrap().drained);
            } else {
                rig.speaker.cancel().unwrap();
            }
            rig.renew(2_000).unwrap();
            assert!(rig.speaker.begin(rig.id, rig.manifest).is_err());
            assert!(rig.write(240).is_err());
            assert_eq!(rig.pcm.lock().unwrap().accepted.len(), 240);
        }
    }

    #[test]
    fn a_new_attempt_has_a_new_epoch_and_old_completion_cannot_complete_it() {
        let mut rig = Rig::new(240);
        rig.write(240).unwrap();
        rig.retire(240);
        let first = rig.speaker.finish().unwrap();
        rig.id = rig.issuer.next_id().unwrap();
        rig.renew(2_000).unwrap();
        rig.speaker.begin(rig.id, rig.manifest).unwrap();
        let second = rig.write(240).unwrap().progress;
        assert_eq!(first.final_cursor().unwrap().epoch, 1);
        assert_eq!(second.accepted.epoch, 2);
        assert_ne!(first.id, second.id);
        assert_eq!(second.final_cursor(), None);
        rig.speaker.cancel().unwrap();
        rig.assert_cancelled();
    }

    #[test]
    fn would_block_writes_never_advance_acceptance() {
        let mut rig = Rig::new(240);
        rig.pcm.lock().unwrap().write_errno = Some(rustix::io::Errno::AGAIN.raw_os_error());
        let blocked = rig.write(240).unwrap();
        assert_eq!(blocked.frames, 0);
        assert_eq!(blocked.progress.accepted.frame, 0);
        assert_eq!(blocked.progress.final_cursor(), None);
        assert_eq!(rig.write(240).unwrap().frames, 240);
    }

    #[test]
    fn drop_discards_without_draining_the_tail() {
        let mut rig = Rig::new(480);
        rig.write(240).unwrap();
        let pcm = rig.pcm.clone();
        let discards = pcm.lock().unwrap().discards;
        drop(rig);
        let pcm = pcm.lock().unwrap();
        assert_eq!(pcm.queued, 0);
        assert_eq!(pcm.discards, discards + 1);
        assert_eq!(pcm.drains, 0);
    }

    #[test]
    fn oversized_queue_or_wrong_render_format_is_rejected_without_writes() {
        for format in [
            PcmFormat {
                buffer_frames: 961,
                ..format()
            },
            PcmFormat {
                period_frames: 241,
                ..format()
            },
            PcmFormat {
                rate: 16_000,
                ..format()
            },
        ] {
            let pcm = Arc::new(Mutex::new(FakeState::default()));
            assert!(
                ScheduledSpeaker::with_pcm(
                    Box::new(FakePcm {
                        state: pcm.clone(),
                        clock: Arc::new(AtomicU64::new(1_000))
                    }),
                    format,
                    boot(1),
                    boot(2),
                )
                .is_err()
            );
            assert_eq!(pcm.lock().unwrap().writes, 0);
        }
    }
}
