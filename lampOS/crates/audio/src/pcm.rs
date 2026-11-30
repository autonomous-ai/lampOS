//! Linux ALSA output boundary. This module never changes mixer volume or routing.
//!
//! Use the board's `plug:device_speaker` alias to preserve its soft-volume stage.
//! One supervisor must own the physical speaker; opening an arbitrary ALSA alias
//! is not an exclusive ownership mechanism. Audio writes are nonblocking and at
//! most 10 ms. The speaker worker must pump priority state and `maintain` even
//! while its audio queue is empty. Hardware delay and acoustic latency differ.
use crate::{
    RENDER_RATE, RENDER_SAMPLES, Result,
    device::DeviceFault,
    ownership::{OwnershipFailure, PlaybackCursor, PlaybackOwnership, QueuedRange},
    underrun::UnderrunBudget,
};
#[cfg(target_os = "linux")]
use alsa::{
    Direction, ValueOr,
    pcm::{Access, Format, HwParams, PCM},
};
use lamp_ipc::monotonic_us;
use lamp_turn_owner::{
    BootId, BoundaryGuard, MonoTime, OutputKind, OutputPermit, Snapshot, ZeroAuthority,
};
use serde::Serialize;
use std::{fmt, io};

pub use crate::pcm_types::{PcmError, PcmResult, PcmState};

/// 40 ms maximum negotiated PCM queue plus 60 ms scheduling/device margin.
const MAX_FINISH_US: u64 = 100_000;

/// The speaker underran (#3697): ALSA's EPIPE outside a declared drain,
/// within the budget of `crate::underrun`. The device was stopped as by
/// `stop`, its discard counted, and the guard kept, so the worker reports the
/// reset and primes again. Speech it had queued is in `take_underran`.
#[derive(Debug)]
pub struct Underrun;

impl fmt::Display for Underrun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the speaker underran; stopped to prime again")
    }
}

/// Speech an underrun discarded (#3697): its oldest owner, as an ownership
/// failure names it, and the frames dropped with it. Never written again:
/// the answer is cut, as after a lapse (#1178), and the voice goes on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnderranSpeech {
    pub owner: lamp_turn_owner::TurnOwner,
    pub queued_frames: usize,
    pub other_owners: bool,
}

impl std::error::Error for Underrun {}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct PcmFormat {
    pub rate: u32,
    pub period_frames: i64,
    pub buffer_frames: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct Written {
    /// Only these accepted frames may be forwarded to the AEC reference path.
    pub frames: usize,
    pub completed_at_us: u64,
    /// ALSA software/hardware queue delay; not a physical speaker timestamp.
    pub queued_frames: i64,
    pub queue_observed_at_us: u64,
    pub first_sample: PlaybackCursor,
    pub end_sample: PlaybackCursor,
}

/// The last ALSA queue observation, not proof of acoustic silence in the room.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct PlaybackStatus {
    pub observed_at_us: u64,
    pub queued_frames: usize,
    pub tracked_authorized_frames: usize,
    pub tracked_speech_frames: usize,
    pub range: QueuedRange,
}

/// What [`Speaker`] asks of the queue it plays into: the seven calls it made on
/// ALSA's `PCM`, and no others. The ownership ledger, the privacy guard,
/// the underrun budget and the echo reference all sit above this and do not
/// know which queue is below. `PCM` is the board's; a developer's computer
/// beside a simulator can give the speaker another. The errors and the state
/// are ALSA's own on Linux and a portable copy elsewhere (`pcm_types`).
pub trait PlaybackPcm: Send {
    /// Available frames and total queued delay, as `snd_pcm_avail_delay`.
    fn avail_delay(&self) -> PcmResult<(i64, i64)>;
    /// Starts playback of what is queued.
    fn start(&self) -> PcmResult<()>;
    /// Writes at most `samples.len()` frames and returns how many were taken;
    /// never blocks (`EAGAIN` is the queue being full).
    fn writei(&self, samples: &[i16]) -> PcmResult<usize>;
    /// Plays out what is queued, `EAGAIN` while it has not finished.
    fn drain(&self) -> PcmResult<()>;
    /// Makes the queue ready to be written again.
    fn prepare(&self) -> PcmResult<()>;
    /// The queue's state.
    fn state(&self) -> PcmState;
    /// Throws away what is queued, never plays it.
    fn discard(&self) -> PcmResult<()>;
}

#[cfg(target_os = "linux")]
impl PlaybackPcm for PCM {
    fn avail_delay(&self) -> PcmResult<(i64, i64)> {
        PCM::avail_delay(self)
    }
    fn start(&self) -> PcmResult<()> {
        PCM::start(self)
    }
    fn writei(&self, samples: &[i16]) -> PcmResult<usize> {
        self.io_i16()?.writei(samples)
    }
    fn drain(&self) -> PcmResult<()> {
        PCM::drain(self)
    }
    fn prepare(&self) -> PcmResult<()> {
        PCM::prepare(self)
    }
    fn state(&self) -> PcmState {
        PCM::state(self)
    }
    fn discard(&self) -> PcmResult<()> {
        PCM::drop(self)
    }
}

pub struct Speaker {
    pcm: Box<dyn PlaybackPcm>,
    format: PcmFormat,
    guard: BoundaryGuard,
    pending: PlaybackOwnership,
    flush_count: u64,
    last_poll: Option<PlaybackStatus>,
    finish_deadline: Option<MonoTime>,
    discarded: Option<OwnershipFailure>,
    clock_mode: bool,
    clock_started: bool,
    last_discard: Option<QueuedRange>,
    underruns: UnderrunBudget,
    underran: Option<UnderranSpeech>,
    /// Speech dropped because the device went mid-run (#8269), until reported.
    gone: Option<UnderranSpeech>,
    /// See [`Speaker::write_ahead_frames`].
    write_ahead: usize,
    #[cfg(test)]
    post_write_check_at: Option<MonoTime>,
    // The software null sink never underruns; tests inject ALSA's errno.
    #[cfg(test)]
    avail_errno: Option<i32>,
}

/// The device call a failed [`Speaker::open`] or [`Speaker::open_clock`]
/// names, and its `errno`: `snd_pcm_open` and `EBUSY` while another holds
/// the speaker (#4332). None for an error that is not ALSA's.
pub fn open_fault(error: &(dyn std::error::Error + Send + Sync + 'static)) -> Option<DeviceFault> {
    error
        .downcast_ref::<PcmError>()
        .map(|error| DeviceFault::new(error.func(), error.errno()))
}

/// Shared nonblocking playback configuration. Both speaker paths keep the board
/// alias, mono signed-16 render format, bounded buffer and existing soft volume.
/// This opens playback only; it does not create capture or reference workers.
#[cfg(target_os = "linux")]
pub(crate) fn open_playback_pcm(
    device: &str,
    clock_mode: bool,
) -> Result<(Box<dyn PlaybackPcm>, PcmFormat)> {
    let pcm = PCM::new(device, Direction::Playback, true)?;
    let format = {
        let params = HwParams::any(&pcm)?;
        params.set_access(Access::RWInterleaved)?;
        params.set_format(Format::s16())?;
        params.set_channels(1)?;
        params.set_rate(RENDER_RATE, ValueOr::Nearest)?;
        params.set_period_size_near(RENDER_SAMPLES as i64, ValueOr::Nearest)?;
        params.set_buffer_size_near((RENDER_SAMPLES * 4) as i64)?;
        pcm.hw_params(&params)?;
        let current = pcm.hw_params_current()?;
        let format = PcmFormat {
            rate: current.get_rate()?,
            period_frames: current.get_period_size()?,
            buffer_frames: current.get_buffer_size()?,
        };
        if format.rate != RENDER_RATE
            || current.get_channels()? != 1
            || current.get_format()? != Format::s16()
            || format.period_frames <= 0
            || format.period_frames > RENDER_SAMPLES as i64
            || format.buffer_frames <= 0
            || format.buffer_frames > (RENDER_SAMPLES * 4) as i64
            || (clock_mode && format.buffer_frames < (RENDER_SAMPLES * 2) as i64)
        {
            return Err(io::Error::other(format!(
                "ALSA cannot meet bounded speaker format: {format:?}"
            ))
            .into());
        }
        let software = pcm.sw_params_current()?;
        software.set_start_threshold(if clock_mode {
            // A threshold beyond the buffer disables automatic write-start.
            software.get_boundary()?
        } else {
            format.period_frames
        })?;
        software.set_avail_min(1)?;
        pcm.sw_params(&software)?;
        format
    };
    Ok((Box::new(pcm), format))
}

#[cfg(target_os = "linux")]
impl Speaker {
    pub fn open(device: &str, boot: BootId) -> Result<Self> {
        Self::open_mode(device, boot, false)
    }

    /// Prepare a continuous PCM clock without starting playback. Only accepted
    /// zero-only writes may prime it, then `start_clock` starts explicitly after
    /// the capture worker acknowledges the matching reference epoch. A newer
    /// active admitted owner may retire a fixed accepted tail without resetting
    /// this clock; all new writes and every hard revocation remain strict.
    pub fn open_clock(device: &str, boot: BootId) -> Result<Self> {
        Self::open_mode(device, boot, true)
    }

    fn open_mode(device: &str, boot: BootId, clock_mode: bool) -> Result<Self> {
        let (pcm, format) = open_playback_pcm(device, clock_mode)?;
        // ALSA's queue: one block, as it always was.
        Ok(Self::from_parts(
            pcm,
            format,
            boot,
            clock_mode,
            RENDER_SAMPLES,
        ))
    }
}

impl Speaker {
    /// A speaker that plays into `pcm` rather than into an ALSA device (a software queue: see
    /// [`crate::soft_pcm`]), in the same modes as [`Speaker::open`] and [`Speaker::open_clock`].
    /// `format` must be one the speaker accepts of ALSA: the rendering rate, a period of at most a
    /// block, a buffer of at most four blocks and, with `clock_mode`, at least two.
    pub fn with_pcm(
        pcm: Box<dyn PlaybackPcm>,
        format: PcmFormat,
        boot: BootId,
        clock_mode: bool,
    ) -> Result<Self> {
        if format.rate != RENDER_RATE
            || format.period_frames <= 0
            || format.period_frames > RENDER_SAMPLES as i64
            || format.buffer_frames <= 0
            || format.buffer_frames > (RENDER_SAMPLES * 4) as i64
            || (clock_mode && format.buffer_frames < (RENDER_SAMPLES * 2) as i64)
        {
            return Err(io::Error::other(format!(
                "the playback queue cannot meet the bounded speaker format: {format:?}"
            ))
            .into());
        }
        // A software queue never underruns and is looked at by a loop whose ticks a loaded
        // computer (a Mac runner) delays by up to 20 ms: it is written two blocks ahead (20-30 ms)
        // where its buffer holds that, so a late tick does not run it dry.
        let write_ahead = if format.buffer_frames >= (RENDER_SAMPLES * 3) as i64 {
            RENDER_SAMPLES * 2
        } else {
            RENDER_SAMPLES
        };
        Ok(Self::from_parts(pcm, format, boot, clock_mode, write_ahead))
    }

    fn from_parts(
        pcm: Box<dyn PlaybackPcm>,
        format: PcmFormat,
        boot: BootId,
        clock_mode: bool,
        write_ahead: usize,
    ) -> Self {
        Self {
            pcm,
            format,
            guard: BoundaryGuard::new(boot, now()),
            pending: PlaybackOwnership::new(),
            flush_count: 0,
            last_poll: None,
            finish_deadline: None,
            discarded: None,
            clock_mode,
            clock_started: false,
            last_discard: None,
            underruns: UnderrunBudget::default(),
            underran: None,
            gone: None,
            write_ahead,
            #[cfg(test)]
            post_write_check_at: None,
            #[cfg(test)]
            avail_errno: None,
        }
    }

    pub fn format(&self) -> PcmFormat {
        self.format
    }

    /// Install the newest authoritative state before handling another audio block.
    /// Stale packets cannot disturb newer audio. A latched control fault flushes it.
    pub fn install(&mut self, snapshot: Snapshot) -> Result<()> {
        self.install_with_maintenance(snapshot, Self::maintain)
    }

    // The injected maintenance observation lets tests model queued PCM while
    // using ALSA's null sink, which itself consumes every frame immediately.
    fn install_with_maintenance(
        &mut self,
        snapshot: Snapshot,
        maintain: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        if let Err(error) = self.guard.install(now(), snapshot) {
            if self.guard.is_faulted() {
                self.stop()?;
            } else {
                maintain(self)?;
            }
            return Err(error.into());
        }
        maintain(self)
    }

    /// Must run at least once per worker tick, independent of new PCM arrival.
    /// Hard authority loss or an expired tail deadline flushes buffered audio.
    /// Ordinary admitted supersession may instead retire the fixed accepted tail.
    pub fn maintain(&mut self) -> Result<()> {
        self.maintain_available().map(|_| ())
    }

    fn maintain_available(&mut self) -> Result<usize> {
        let (_, available) = self.poll_available()?;
        self.check_pending(now(), available)
    }

    fn check_pending(&mut self, at: MonoTime, available: usize) -> Result<usize> {
        let speech = if self.clock_mode && self.clock_started {
            self.pending.check_clock_owned(at, &mut self.guard)
        } else {
            self.pending.check_owned(at, &mut self.guard)
        };
        if let Err(failure) = speech {
            self.stop()?;
            if self.discarded.is_some() {
                self.guard.invalidate();
                return Err(
                    io::Error::other("unreported playback discard exceeded one receipt").into(),
                );
            }
            self.discarded = Some(failure);
            // Discard/reset invalidates the observation. Let the next worker
            // tick obtain fresh space before accepting a later valid write.
            return Ok(0);
        }
        if let Err(error) = self.pending.check_silence(at, &mut self.guard) {
            self.stop()?;
            return Err(error.into());
        }
        // The sole writer must report the discard before any newer PCM/reference
        // can be accepted. There is one receipt, never an unbounded event queue.
        Ok(if self.discarded.is_some() {
            0
        } else {
            available
        })
    }

    /// Retire authorization only for samples ALSA reports no longer queued.
    /// Call after the last write too, so natural completion can end speaking cues.
    pub fn poll(&mut self) -> Result<PlaybackStatus> {
        self.poll_available().map(|(status, _)| status)
    }

    fn poll_available(&mut self) -> Result<(PlaybackStatus, usize)> {
        self.check_finish_deadline()?;
        // A returning poll must not erase expired/cancelled tail metadata before
        // its hard fences have been checked. Stop still means immediate drop.
        if self.pending.is_retiring_tail() {
            self.check_pending(now(), 0)?;
        }
        // ALSA synchronizes both values with the same hardware observation.
        // Available ring space and total I/O delay are different quantities;
        // never retire ownership using buffer_frames - available.
        #[cfg(test)]
        let observed = match self.avail_errno.take() {
            Some(errno) => Err(PcmError::new("snd_pcm_avail_delay", errno)),
            None => self.pcm.avail_delay(),
        };
        #[cfg(not(test))]
        let observed = self.pcm.avail_delay();
        let (available, queued) = match observed {
            Ok((available, delay)) if available >= 0 && delay >= 0 => {
                (available as usize, delay as usize)
            }
            Ok(_) if self.expected_end_state() => (0, 0),
            Ok(_) => {
                self.fault()?;
                return Err(io::Error::other(
                    "negative ALSA availability/delay: playback discontinuity",
                )
                .into());
            }
            Err(error)
                if self.expected_end_state()
                    && (error.errno() == rustix::io::Errno::PIPE.raw_os_error()
                        || error.errno() == crate::device::errno::BADFD) =>
            {
                (0, 0)
            }
            Err(error) => return Err(self.discontinuity(error)),
        };
        self.check_finish_deadline()?;
        if !self.clock_mode || self.clock_started {
            self.pending.retire_to(queued);
        }
        let status = PlaybackStatus {
            observed_at_us: monotonic_us(),
            queued_frames: queued,
            tracked_authorized_frames: self.pending.pending_frames(),
            tracked_speech_frames: self.pending.pending_speech_frames(),
            range: self.pending.queued_range(),
        };
        self.last_poll = Some(status);
        Ok((status, available))
    }

    /// The caller must consume priority control first. Never cache this permission
    /// check or hand a whole utterance to ALSA. Partial writes retain the same owner.
    pub fn try_write(&mut self, permit: OutputPermit, samples: &[i16]) -> Result<Written> {
        self.write(permit, samples, false)
    }

    /// Declare the final block before its post-write poll. Partial writes do not
    /// begin finishing until the entire supplied remainder is actually accepted.
    /// The caller retains this flag and permit across partial writes.
    pub fn try_write_final(&mut self, permit: OutputPermit, samples: &[i16]) -> Result<Written> {
        if self.clock_mode {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "continuous playback ends speech by its final sample cursor, not drain",
            )
            .into());
        }
        self.write(permit, samples, true)
    }

    pub fn zero_authority(&mut self) -> Result<ZeroAuthority> {
        Ok(self.guard.zero_authority(now())?)
    }

    /// No sample argument exists, so a session-only token cannot smuggle speech.
    /// Real ALSA-accepted zeros consume the same 960-frame ledger as speech.
    pub fn try_write_silence(
        &mut self,
        authority: ZeroAuthority,
        frames: usize,
    ) -> Result<Written> {
        if !self.clock_mode {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "zero clock requires open_clock",
            )
            .into());
        }
        self.write_authorized(
            None,
            Some(authority),
            &[0; RENDER_SAMPLES][..frames.min(RENDER_SAMPLES)],
            false,
            frames,
        )
    }

    /// Explicitly start only a complete, acknowledged two-block zero prime.
    /// Callers retain responsibility for the bounded cross-worker ACK deadline.
    pub fn start_clock(&mut self, authority: ZeroAuthority) -> Result<u64> {
        self.guard.check_zero(now(), authority)?;
        if !self.clock_mode
            || self.clock_started
            || self.discarded.is_some()
            || self.underran.is_some()
            || self.pending.pending_speech_frames() != 0
            || self.pending.pending_frames() != RENDER_SAMPLES * 2
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "PCM clock requires exactly 480 accepted zero frames",
            )
            .into());
        }
        if let Err(error) = self.pcm.start() {
            self.fault()?;
            return Err(error.into());
        }
        let started_at_us = monotonic_us();
        if let Err(error) = self.guard.check_zero(now(), authority) {
            self.stop()?;
            return Err(error.into());
        }
        self.clock_started = true;
        Ok(started_at_us)
    }

    pub fn clock_started(&self) -> bool {
        self.clock_started
    }

    /// Whether any authority has been installed in this speaker's guard: a
    /// fresh speaker after a gone one has none until the coordinator's next
    /// snapshot (#8269), and primes nothing before it.
    pub fn has_authority(&self) -> bool {
        self.guard.state().is_some()
    }

    /// Whether the authority installed here has lapsed now: the worker was
    /// held up past its lease and nothing fresher has been installed since.
    /// None installed yet is not a lapse.
    pub fn authority_lapsed(&self) -> bool {
        let now = now();
        self.guard
            .state()
            .is_some_and(|state| now >= state.expires_at())
    }

    pub fn queued_range(&self) -> QueuedRange {
        self.pending.queued_range()
    }

    pub fn speech_retired(&self, final_sample: PlaybackCursor) -> bool {
        self.pending.is_retired(final_sample)
    }

    pub fn is_retiring_tail(&self) -> bool {
        self.pending.is_retiring_tail()
    }

    /// Exactly one cancelled-tail receipt, only after checked ALSA retirement.
    /// This neither completes the old answer nor authorizes a successor write.
    pub fn take_retired_tail(
        &mut self,
    ) -> Result<Option<crate::ownership::CancelledTailRetirement>> {
        self.check_pending(now(), 0)?;
        Ok(self.pending.take_retired_tail())
    }

    pub fn last_discard(&self) -> Option<QueuedRange> {
        self.last_discard
    }

    fn write(
        &mut self,
        permit: OutputPermit,
        samples: &[i16],
        final_block: bool,
    ) -> Result<Written> {
        if self.clock_mode && !self.clock_started {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "PCM reference clock has not started",
            )
            .into());
        }
        self.write_authorized(Some(permit), None, samples, final_block, samples.len())
    }

    fn write_authorized(
        &mut self,
        permit: Option<OutputPermit>,
        zero: Option<ZeroAuthority>,
        samples: &[i16],
        final_block: bool,
        requested: usize,
    ) -> Result<Written> {
        if self.is_finishing() {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "speaker is finishing declared output",
            )
            .into());
        }
        if requested == 0 || requested > RENDER_SAMPLES || requested != samples.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "speaker write must contain 1..240 samples",
            )
            .into());
        }
        let available = self.maintain_available()?;
        let allowed = match (permit, zero) {
            (Some(permit), None) => self.guard.check(now(), permit, OutputKind::Speech),
            (None, Some(zero)) => self.guard.check_zero(now(), zero),
            _ => unreachable!("private callers specify exactly one authority"),
        };
        if let Err(error) = allowed {
            // A stale PCM packet is not permission to stop a newer valid answer.
            if self.guard.is_faulted() {
                self.stop()?;
            }
            return Err(error.into());
        }
        let accepted_microphone = if permit.is_some() && self.clock_mode {
            Some(self.guard.zero_authority(now())?)
        } else {
            None
        };
        // The device may consume more PCM between observation and write, making
        // additional space available. Reserve only the ownership credit proven
        // by our observation, so an accepted write can never overrun the ledger.
        let offered = if permit.is_some() && self.pending.is_retiring_tail() {
            // No successor PCM may mix with or conceal the old fixed tail.
            // The caller may keep the clock running through the zero-only API.
            0
        } else {
            self.pending.writable_frames(samples.len(), available)
        };
        let written = if offered == 0 {
            Ok(0)
        } else {
            self.pcm.writei(&samples[..offered])
        };
        let frames = match written {
            Ok(frames) => frames,
            Err(error)
                if io::Error::from_raw_os_error(error.errno()).kind()
                    == io::ErrorKind::WouldBlock =>
            {
                0
            }
            // An underrun, disconnect or suspend is a discontinuity. Do not
            // recover by replaying queued speech under an old permission.
            Err(error) => return Err(self.discontinuity(error)),
        };
        let tracked_before = self.pending.pending_frames();
        let first_sample = self.pending.accepted_cursor();
        let accounting_error = if frames > offered {
            Some("ALSA accepted more frames than offered".to_owned())
        } else if frames > 0 {
            match (permit, zero) {
                (Some(permit), None) => match accepted_microphone {
                    Some(token) => self.pending.push_clock(permit, token, frames),
                    None => self.pending.push(permit, frames),
                },
                (None, Some(zero)) => self.pending.push_silence(zero, frames),
                _ => unreachable!("private callers specify exactly one authority"),
            }
            .err()
            .map(|e| e.to_string())
        } else {
            None
        };
        if let Some(error) = accounting_error {
            let observed_delay = self.last_poll.map(|status| status.queued_frames);
            self.fault()?;
            return Err(io::Error::other(format!(
                "{error}; requested={} offered={offered} accepted={frames} \
                 available={available} tracked_before={tracked_before} \
                 observed_delay={observed_delay:?}",
                samples.len()
            ))
            .into());
        }
        let completed_at_us = monotonic_us();
        let end_sample = self.pending.accepted_cursor();
        // Recheck after writei while all accepted frames still have lineage.
        // A discard keeps its old-epoch receipt; never relabel the write with a
        // newer empty epoch or treat it as normally completed speech.
        #[cfg(test)]
        let post_write_now = self.post_write_check_at.take().unwrap_or_else(now);
        #[cfg(not(test))]
        let post_write_now = now();
        self.check_pending(post_write_now, 0)?;
        if final_block
            && frames == samples.len()
            && end_sample.epoch == self.pending.accepted_cursor().epoch
        {
            self.arm_finish()?;
        }
        let status = self.poll()?;
        Ok(Written {
            frames,
            completed_at_us,
            queued_frames: status.queued_frames as i64,
            queue_observed_at_us: status.observed_at_us,
            first_sample,
            end_sample,
        })
    }

    /// Start an explicitly declared end-of-speech drain. This PCM is nonblocking;
    /// `false` means it still has work. Continue priority control and `maintain`
    /// between `poll_finish` calls. Cancellation still uses immediate `stop`.
    pub fn begin_finish(&mut self) -> Result<bool> {
        if self.clock_mode {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "continuous PCM clock cannot drain per answer",
            )
            .into());
        }
        self.arm_finish()?;
        self.poll_finish()
    }

    /// True means ALSA completed its declared drain and was prepared for a later
    /// utterance. This is a device-queue observation, not measured acoustic silence.
    /// Unexpected underruns remain faults outside this explicitly declared state.
    /// Completion has a 100 ms deadline from final acceptance/declaration; repeated
    /// polls or begin_finish calls cannot extend it. Checks occur around returning
    /// ALSA calls; this is not a hard kernel deadline.
    pub fn poll_finish(&mut self) -> Result<bool> {
        if !self.is_finishing() {
            return Ok(true);
        }
        self.maintain()?;
        if !self.is_finishing() {
            // Priority cancellation already discarded and prepared the device.
            return Ok(true);
        }
        let result = self.pcm.drain();
        self.check_finish_deadline()?;
        let drained = match result {
            Ok(()) => true,
            Err(error)
                if io::Error::from_raw_os_error(error.errno()).kind()
                    == io::ErrorKind::WouldBlock =>
            {
                false
            }
            Err(error)
                if self.expected_end_state()
                    && (error.errno() == rustix::io::Errno::PIPE.raw_os_error()
                        || error.errno() == crate::device::errno::BADFD) =>
            {
                true
            }
            Err(error) => {
                self.fault()?;
                return Err(error.into());
            }
        };
        if !drained {
            return Ok(false);
        }
        self.pending.clear()?;
        self.finish_deadline = None;
        if let Err(error) = self.pcm.prepare() {
            self.guard.invalidate();
            return Err(error.into());
        }
        self.last_poll = Some(PlaybackStatus {
            observed_at_us: monotonic_us(),
            queued_frames: 0,
            tracked_authorized_frames: 0,
            tracked_speech_frames: 0,
            range: self.pending.queued_range(),
        });
        Ok(true)
    }

    fn expected_end_state(&self) -> bool {
        self.is_finishing() && matches!(self.pcm.state(), PcmState::XRun | PcmState::Setup)
    }

    pub fn is_finishing(&self) -> bool {
        self.finish_deadline.is_some()
    }

    fn arm_finish(&mut self) -> Result<()> {
        if self.finish_deadline.is_none() {
            let Some(deadline) = now().checked_add(MAX_FINISH_US) else {
                self.fault()?;
                return Err(io::Error::other("speaker finish deadline overflow").into());
            };
            self.finish_deadline = Some(deadline);
        }
        Ok(())
    }

    fn check_finish_deadline(&mut self) -> Result<()> {
        if self
            .finish_deadline
            .is_some_and(|deadline| now() >= deadline)
        {
            let mut message = "speaker declared finish exceeded 100 ms".to_owned();
            if let Err(error) = self.fault() {
                message.push_str(&format!("; discard/reset failed: {error}"));
            }
            return Err(io::Error::new(io::ErrorKind::TimedOut, message).into());
        }
        Ok(())
    }

    /// Immediate local discard, never an ALSA drain that finishes old speech.
    pub fn stop(&mut self) -> Result<()> {
        self.last_poll = None;
        self.finish_deadline = None;
        self.clock_started = false;
        if let Err(error) = self.pcm.discard() {
            // A failed discard is not confirmation that queued speech stopped.
            // Keep its authorization metadata and latch further output closed.
            self.guard.invalidate();
            return Err(error.into());
        }
        self.last_discard = Some(self.pending.clear()?);
        self.flush_count = self.flush_count.saturating_add(1);
        if let Err(error) = self.pcm.prepare() {
            self.guard.invalidate();
            return Err(error.into());
        }
        Ok(())
    }

    /// An ALSA error outside a declared drain. #3697: an underrun (EPIPE) is a
    /// held-up worker, never the voice (on lamp-52e6, 0.39 s into a start as
    /// the models loaded): discard and prepare as `stop` does, keep the guard,
    /// and return `Underrun` for the worker to report and prime again. Speech
    /// it had queued is kept as `take_underran`'s receipt, never written again.
    /// A retiring tail, an unreported discard or underrun receipt, a
    /// disconnect or suspend (ENODEV, EBADFD, ESTRPIPE), or more underruns
    /// than `crate::underrun` allows latch the guard closed.
    fn discontinuity(&mut self, error: PcmError) -> Box<dyn std::error::Error + Send + Sync> {
        if error.errno() == rustix::io::Errno::PIPE.raw_os_error()
            && !self.pending.is_retiring_tail()
            && self.discarded.is_none()
            && self.underran.is_none()
            && self.underruns.admit(monotonic_us())
        {
            let speech = self
                .pending
                .speech_owner()
                .map(|(owner, other_owners)| UnderranSpeech {
                    owner,
                    queued_frames: self.pending.pending_frames(),
                    other_owners,
                });
            return match self.stop() {
                Ok(()) => {
                    self.underran = speech;
                    Underrun.into()
                }
                Err(stop) => stop,
            };
        }
        // #8269: a device gone mid-run. The speech it held is kept as the
        // receipt before the stop below drops it, for a worker that waits
        // for the device and goes on.
        if matches!(
            error.errno(),
            crate::device::errno::NODEV
                | crate::device::errno::BADFD
                | crate::device::errno::STRPIPE
        ) {
            self.gone = self.speech_receipt();
        }
        match self.fault() {
            Ok(()) => error.into(),
            Err(fault) => fault,
        }
    }

    /// The speech queued, as a dropped-speech receipt names it.
    fn speech_receipt(&self) -> Option<UnderranSpeech> {
        self.pending
            .speech_owner()
            .map(|(owner, other_owners)| UnderranSpeech {
                owner,
                queued_frames: self.pending.pending_frames(),
                other_owners,
            })
    }

    /// #8269: the device went mid-run (ENODEV, EBADFD, ESTRPIPE) and
    /// `discontinuity` latched the guard. Nothing more is asked of the
    /// device: what was queued is dropped here, never played, and the
    /// ledger moves to the next epoch as a discard moves it (unless the
    /// fault's own stop already did), so the reset is reported as any
    /// other. The speech it held is kept as [`Speaker::take_gone`]'s
    /// receipt. The guard stays latched for good.
    pub fn drop_gone(&mut self) -> Result<()> {
        self.guard.invalidate();
        self.last_poll = None;
        self.finish_deadline = None;
        self.clock_started = false;
        if self.gone.is_none() {
            self.gone = self.speech_receipt();
        }
        // The fault's own stop may have dropped it already, its discard
        // answered before the device went: then the epoch is fresh and empty.
        if self.pending.has_pending() || self.pending.queued_range().accepted_through > 0 {
            self.last_discard = Some(self.pending.clear()?);
            self.flush_count = self.flush_count.saturating_add(1);
        }
        Ok(())
    }

    /// #8269: this is a fresh speaker, opened on the device `old` played
    /// into before it went, and it takes `old`'s place. Its guard is its
    /// own, new, with no authority until the coordinator's next snapshot is
    /// installed: `old`'s, latched, is never carried over. `old`'s queue was
    /// dropped by [`Speaker::drop_gone`]; this one goes on from the epoch
    /// after it, so nothing of it is written again and the capture side's
    /// reference is primed again for a new epoch.
    pub fn follow(&mut self, old: &mut Speaker) -> Result<()> {
        if !old.guard.is_faulted()
            || old.pending.has_pending()
            || old.gone.is_some()
            || self.flush_count != 0
            || self.pending.queued_range().epoch != 1
            || self.pending.queued_range().accepted_through != 0
        {
            return Err(io::Error::other(
                "a fresh speaker follows only a gone one, its queue dropped and reported",
            )
            .into());
        }
        self.pending = std::mem::take(&mut old.pending);
        self.flush_count = old.flush_count;
        self.last_discard = old.last_discard;
        Ok(())
    }

    /// Speech dropped because the device went (#8269), until reported.
    pub fn take_gone(&mut self) -> Option<UnderranSpeech> {
        self.gone.take()
    }

    /// Control transport loss or malformed control input latches the guard closed.
    pub fn fault(&mut self) -> Result<()> {
        self.guard.invalidate();
        self.stop()
    }

    /// Based on the last poll; hardware may drain between polls.
    pub fn is_active(&self) -> bool {
        self.pending.has_pending()
    }

    pub fn flush_count(&self) -> u64 {
        self.flush_count
    }

    /// Consume once, after physical stop and before accepting newer PCM. Losing
    /// the reporting channel is a worker fault, never permission to hide a loss.
    pub fn take_discard(&mut self) -> Option<OwnershipFailure> {
        self.discarded.take()
    }

    /// Speech the last underrun discarded, until reported (#3697).
    pub fn underran(&self) -> Option<UnderranSpeech> {
        self.underran
    }

    pub fn take_underran(&mut self) -> Option<UnderranSpeech> {
        self.underran.take()
    }

    pub fn last_poll(&self) -> Option<PlaybackStatus> {
        self.last_poll
    }

    /// Frames the speaker's tick lets stay tracked before it writes the next block: one block
    /// (10 ms) for ALSA, as ever; two for a software queue (`with_pcm`) whose buffer holds three,
    /// so the tick of a loaded computer that comes up to 20 ms late does not find it empty.
    pub fn write_ahead_frames(&self) -> usize {
        self.write_ahead
    }

    /// The most blocks a speaker pass writes: its write-ahead in blocks, so one for ALSA (as ever)
    /// and two for a software queue, which then catches up when a pass comes late.
    pub fn blocks_per_pass(&self) -> usize {
        (self.write_ahead / RENDER_SAMPLES).max(1)
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        let _ = self.pcm.discard();
    }
}

fn now() -> MonoTime {
    MonoTime::from_micros(monotonic_us())
}

#[cfg(all(test, target_os = "linux"))]
mod finish_tests {
    use super::*;
    use lamp_turn_owner::{AdmissionState, AdmittedInput, CaptureState, Controller, Permission};

    fn clock_with_accepted_tail() -> (Speaker, Controller, OutputPermit) {
        let boot = BootId::new([120; 16]).unwrap();
        let mut speaker = Speaker::open_clock("null", boot).unwrap();
        let mut controller = Controller::new(boot, now());
        controller
            .set_microphone_permission(now(), Permission::Allowed)
            .unwrap();
        let until = now().checked_add(500_000).unwrap();
        controller
            .set_capture(now(), CaptureState::RetainingUntil(until))
            .unwrap();
        controller
            .set_admission(now(), AdmissionState::OpenUntil(until))
            .unwrap();
        let owner = controller.admit(now(), AdmittedInput::NewTurn).unwrap();
        controller.input_ended(now(), owner).unwrap();
        let plan = controller
            .plan_output(now(), owner, OutputKind::Speech, None)
            .unwrap();
        let permit = controller.issue_output(now(), plan, 250_000).unwrap();
        speaker
            .install(controller.snapshot(now()).unwrap())
            .unwrap();
        let token = speaker.zero_authority().unwrap();
        speaker.try_write_silence(token, 240).unwrap();
        speaker.try_write_silence(token, 240).unwrap();
        speaker.start_clock(token).unwrap();
        speaker.maintain().unwrap(); // The software null sink consumes its prime.
        assert!(!speaker.pending.has_pending());
        // Inject queued ownership for the null-sink model, not real hardware PCM.
        speaker.pending.push_clock(permit, token, 456).unwrap();
        (speaker, controller, permit)
    }

    #[test]
    fn continuous_supersession_keeps_clock_and_rejects_old_suffix_without_stopping_successor() {
        let (mut speaker, mut controller, old) = clock_with_accepted_tail();
        let before = speaker.queued_range();
        let flushes = speaker.flush_count();
        let new = controller
            .admit(now(), AdmittedInput::Interruption)
            .unwrap();
        speaker
            .install_with_maintenance(controller.snapshot(now()).unwrap(), |speaker| {
                // Model the observation before the null device consumes the tail.
                assert_eq!(speaker.check_pending(now(), 504)?, 504);
                Ok(())
            })
            .unwrap();
        assert!(speaker.is_retiring_tail());
        assert!(speaker.clock_started());
        assert_eq!(speaker.flush_count(), flushes);
        controller.input_ended(now(), new).unwrap();
        let plan = controller
            .plan_output(now(), new, OutputKind::Speech, None)
            .unwrap();
        let permit = controller.issue_output(now(), plan, 100_000).unwrap();
        speaker
            .install_with_maintenance(controller.snapshot(now()).unwrap(), |speaker| {
                speaker.check_pending(now(), 504).map(|_| ())
            })
            .unwrap();
        assert_eq!(
            speaker.try_write(permit, &[7; 240]).unwrap().frames,
            0,
            "retired-but-unreported tail still blocks successor PCM"
        );
        let tail = speaker.take_retired_tail().unwrap().unwrap();
        assert_eq!(tail.owner, old.owner());
        assert_eq!(tail.superseded_by, new);
        assert_eq!(tail.end_sample.frame, before.accepted_through);
        assert_eq!(
            speaker
                .try_write(old, &[8; 23])
                .unwrap_err()
                .downcast_ref::<lamp_turn_owner::Error>(),
            Some(&lamp_turn_owner::Error::StaleOwner)
        );
        assert_eq!(speaker.try_write(permit, &[7; 240]).unwrap().frames, 240);
        assert!(speaker.try_write(old, &[8; 23]).is_err());
        assert_eq!(
            speaker.flush_count(),
            flushes,
            "stale queued PCM cannot stop new output"
        );
        assert_eq!(speaker.queued_range().epoch, before.epoch);
        assert!(speaker.clock_started());
    }

    #[test]
    fn continuous_tail_hard_stop_privacy_and_exact_permit_expiry_still_drop() {
        for mode in 0..3 {
            let (mut speaker, mut controller, old) = clock_with_accepted_tail();
            controller
                .admit(now(), AdmittedInput::Interruption)
                .unwrap();
            speaker
                .install_with_maintenance(controller.snapshot(now()).unwrap(), |speaker| {
                    speaker.check_pending(now(), 504).map(|_| ())
                })
                .unwrap();
            let epoch = speaker.queued_range().epoch;
            let flushes = speaker.flush_count();
            match mode {
                0 => speaker.stop().unwrap(),
                1 => {
                    controller
                        .set_microphone_permission(now(), Permission::Denied)
                        .unwrap();
                    speaker
                        .install_with_maintenance(controller.snapshot(now()).unwrap(), |speaker| {
                            speaker.check_pending(now(), 504).map(|_| ())
                        })
                        .unwrap();
                    assert_eq!(
                        speaker.take_discard().unwrap().reason,
                        lamp_turn_owner::Error::PrivacyClosed
                    );
                }
                _ => {
                    speaker.check_pending(old.expires_at(), 504).unwrap();
                    // State expiry can be the earlier authoritative fence.
                    assert!(matches!(
                        speaker.take_discard().unwrap().reason,
                        lamp_turn_owner::Error::ExpiredState
                            | lamp_turn_owner::Error::ExpiredPermit
                    ));
                }
            }
            assert_eq!(speaker.flush_count(), flushes + 1);
            assert!(!speaker.clock_started());
            assert_eq!(speaker.queued_range().epoch, epoch + 1);
            assert!(!speaker.pending.is_retiring_tail());
            assert!(speaker.pending.take_retired_tail().is_none());
        }
    }

    #[test]
    fn snapshot_installation_discard_blocks_new_writes_until_its_receipt_is_taken() {
        let boot = BootId::new([95; 16]).unwrap();
        // Device setup is not the timed authority boundary under this test.
        let mut speaker = Speaker::open("null", boot).unwrap();
        let mut controller = Controller::new(boot, now());
        controller
            .set_microphone_permission(now(), Permission::Allowed)
            .unwrap();
        let until = now().checked_add(500_000).unwrap();
        controller
            .set_capture(now(), CaptureState::RetainingUntil(until))
            .unwrap();
        controller
            .set_admission(now(), AdmissionState::OpenUntil(until))
            .unwrap();
        let old = controller.admit(now(), AdmittedInput::NewTurn).unwrap();
        controller.input_ended(now(), old).unwrap();
        let old_plan = controller
            .plan_output(now(), old, OutputKind::Speech, None)
            .unwrap();
        let old_permit = controller.issue_output(now(), old_plan, 100_000).unwrap();
        speaker
            .install(controller.snapshot(now()).unwrap())
            .unwrap();
        // Model a queued write: the ALSA null sink would otherwise retire it
        // immediately. No physical output is opened by this test.
        speaker.pending.push(old_permit, 240).unwrap();
        let new = controller
            .admit(now(), AdmittedInput::Interruption)
            .unwrap();
        controller.input_ended(now(), new).unwrap();
        let new_plan = controller
            .plan_output(now(), new, OutputKind::Speech, None)
            .unwrap();
        let new_permit = controller.issue_output(now(), new_plan, 100_000).unwrap();
        let flushes = speaker.flush_count();
        speaker
            .install_with_maintenance(controller.snapshot(now()).unwrap(), |speaker| {
                // A fresh observation still sees all 240 old frames outstanding.
                assert_eq!(speaker.check_pending(now(), 720)?, 0);
                Ok(())
            })
            .unwrap();
        assert_eq!(speaker.flush_count(), flushes + 1);
        assert!(!speaker.pending.has_pending());
        assert_eq!(
            speaker
                .try_write(new_permit, &[1; RENDER_SAMPLES])
                .unwrap()
                .frames,
            0
        );
        let receipt = speaker.take_discard().unwrap();
        assert_eq!(receipt.owner, old);
        assert_eq!(receipt.reason, lamp_turn_owner::Error::StaleOwner);
        assert_eq!(receipt.queued_frames, 240);
        assert!(!receipt.other_owners);
        assert!(speaker.take_discard().is_none());
        assert_eq!(
            speaker
                .try_write(new_permit, &[1; RENDER_SAMPLES])
                .unwrap()
                .frames,
            RENDER_SAMPLES
        );
    }

    #[test]
    fn expired_finish_faults_even_with_no_remaining_pcm_ledger() {
        let boot = BootId::new([93; 16]).unwrap();
        let mut speaker = Speaker::open("null", boot).unwrap();
        assert!(!speaker.pending.has_pending());
        // Inject an elapsed deadline rather than sleeping or opening hardware.
        speaker.finish_deadline = Some(MonoTime::from_micros(monotonic_us().saturating_sub(1)));
        let flushes = speaker.flush_count();
        let error = speaker.poll_finish().unwrap_err();
        assert_eq!(
            error.downcast_ref::<io::Error>().unwrap().kind(),
            io::ErrorKind::TimedOut
        );
        assert!(speaker.guard.is_faulted());
        assert!(!speaker.is_finishing());
        assert_eq!(speaker.flush_count(), flushes + 1);
    }

    #[test]
    fn repeated_finish_declaration_cannot_renew_its_original_deadline() {
        let boot = BootId::new([94; 16]).unwrap();
        let mut speaker = Speaker::open("null", boot).unwrap();
        let original = now().checked_add(50_000).unwrap();
        speaker.finish_deadline = Some(original);
        speaker.arm_finish().unwrap();
        assert_eq!(speaker.finish_deadline, Some(original));
        speaker.stop().unwrap();
        assert_eq!(speaker.finish_deadline, None);
        assert!(
            !speaker.guard.is_faulted(),
            "an ordinary cancel is not a timeout"
        );
    }

    #[test]
    fn accepted_write_crossing_exact_expiry_retains_loss_and_old_epoch_cursors() {
        let boot = BootId::new([96; 16]).unwrap();
        let mut speaker = Speaker::open("null", boot).unwrap();
        let mut controller = Controller::new(boot, now());
        controller
            .set_microphone_permission(now(), Permission::Allowed)
            .unwrap();
        let until = now().checked_add(500_000).unwrap();
        controller
            .set_capture(now(), CaptureState::RetainingUntil(until))
            .unwrap();
        controller
            .set_admission(now(), AdmissionState::OpenUntil(until))
            .unwrap();
        let owner = controller.admit(now(), AdmittedInput::NewTurn).unwrap();
        controller.input_ended(now(), owner).unwrap();
        let plan = controller
            .plan_output(now(), owner, OutputKind::Speech, None)
            .unwrap();
        let permit = controller.issue_output(now(), plan, 100_000).unwrap();
        speaker
            .install(controller.snapshot(now()).unwrap())
            .unwrap();
        // Only the test's post-write check advances to exact expiry. No sleep,
        // production clock override, or real device is involved.
        speaker.post_write_check_at = Some(permit.expires_at());
        let written = speaker.try_write(permit, &[111; RENDER_SAMPLES]).unwrap();
        assert_eq!(written.frames, RENDER_SAMPLES);
        assert_eq!(written.first_sample.epoch, written.end_sample.epoch);
        assert!(written.end_sample.epoch < speaker.queued_range().epoch);
        let loss = speaker.take_discard().unwrap();
        assert_eq!(loss.owner, owner);
        assert_eq!(loss.reason, lamp_turn_owner::Error::ExpiredPermit);
        assert_eq!(loss.queued_frames, RENDER_SAMPLES);
        assert_eq!(loss.range.accepted_through, written.end_sample.frame);
        assert!(!speaker.speech_retired(written.end_sample));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod underrun_tests {
    use super::*;
    use crate::underrun::MAX_UNDERRUNS;
    use lamp_turn_owner::{AdmissionState, AdmittedInput, CaptureState, Controller, Permission};

    /// A started zero clock with nothing said: the speaker between answers,
    /// or 0.39 s into a start as on lamp-52e6 (#3697).
    fn started_clock() -> (Speaker, Controller) {
        let boot = BootId::new([121; 16]).unwrap();
        let mut speaker = Speaker::open_clock("null", boot).unwrap();
        let mut controller = Controller::new(boot, now());
        controller
            .set_microphone_permission(now(), Permission::Allowed)
            .unwrap();
        let until = now().checked_add(500_000).unwrap();
        controller
            .set_capture(now(), CaptureState::RetainingUntil(until))
            .unwrap();
        controller
            .set_admission(now(), AdmissionState::OpenUntil(until))
            .unwrap();
        speaker
            .install(controller.snapshot(now()).unwrap())
            .unwrap();
        prime(&mut speaker);
        (speaker, controller)
    }

    fn prime(speaker: &mut Speaker) {
        let token = speaker.zero_authority().unwrap();
        speaker.try_write_silence(token, 240).unwrap();
        speaker.try_write_silence(token, 240).unwrap();
        speaker.start_clock(token).unwrap();
        speaker.maintain().unwrap(); // The software null sink consumes its prime.
    }

    fn underrun(
        speaker: &mut Speaker,
        errno: rustix::io::Errno,
    ) -> Box<dyn std::error::Error + Send + Sync> {
        speaker.avail_errno = Some(errno.raw_os_error());
        speaker.maintain().unwrap_err()
    }

    #[test]
    fn an_underrun_with_only_zeros_queued_stops_keeps_the_guard_and_primes_again() {
        let (mut speaker, _controller) = started_clock();
        let flushes = speaker.flush_count();
        let epoch = speaker.queued_range().epoch;
        let error = underrun(&mut speaker, rustix::io::Errno::PIPE);
        assert!(error.downcast_ref::<Underrun>().is_some(), "{error}");
        assert!(!speaker.clock_started());
        assert_eq!(speaker.flush_count(), flushes + 1, "a discard to report");
        assert!(speaker.last_discard().is_some());
        assert_eq!(speaker.queued_range().epoch, epoch + 1);
        // The guard is kept: the same authority primes and starts again.
        prime(&mut speaker);
        assert!(speaker.clock_started());
    }

    #[test]
    fn one_underrun_past_the_budget_latches_the_guard_closed() {
        let (mut speaker, _controller) = started_clock();
        for n in 0..MAX_UNDERRUNS {
            let error = underrun(&mut speaker, rustix::io::Errno::PIPE);
            assert!(
                error.downcast_ref::<Underrun>().is_some(),
                "underrun {n}: {error}"
            );
            prime(&mut speaker);
        }
        let error = underrun(&mut speaker, rustix::io::Errno::PIPE);
        assert!(error.downcast_ref::<Underrun>().is_none(), "{error}");
        assert!(speaker.zero_authority().is_err(), "the guard is closed");
    }

    #[test]
    fn a_disconnect_suspend_or_bad_state_is_still_a_fault() {
        for errno in [
            rustix::io::Errno::NODEV,
            rustix::io::Errno::BADFD,
            rustix::io::Errno::STRPIPE,
        ] {
            let (mut speaker, _controller) = started_clock();
            let error = underrun(&mut speaker, errno);
            assert!(
                error.downcast_ref::<Underrun>().is_none(),
                "{errno:?}: {error}"
            );
            assert!(
                speaker.zero_authority().is_err(),
                "{errno:?}: the guard is closed"
            );
        }
    }

    /// A started clock with 240 frames of `owner`'s speech queued: an answer
    /// under way when the worker is held up.
    fn speaking() -> (Speaker, Controller, lamp_turn_owner::TurnOwner) {
        let (mut speaker, mut controller) = started_clock();
        let owner = controller.admit(now(), AdmittedInput::NewTurn).unwrap();
        controller.input_ended(now(), owner).unwrap();
        let plan = controller
            .plan_output(now(), owner, OutputKind::Speech, None)
            .unwrap();
        let permit = controller.issue_output(now(), plan, 250_000).unwrap();
        speaker
            .install(controller.snapshot(now()).unwrap())
            .unwrap();
        let token = speaker.zero_authority().unwrap();
        // Inject queued ownership for the null-sink model, not real hardware PCM.
        speaker.pending.push_clock(permit, token, 240).unwrap();
        (speaker, controller, owner)
    }

    #[test]
    fn an_underrun_mid_answer_drops_its_speech_keeps_the_guard_and_primes_again() {
        let (mut speaker, _controller, owner) = speaking();
        let queued = speaker.pending.pending_frames();
        let error = underrun(&mut speaker, rustix::io::Errno::PIPE);
        assert!(error.downcast_ref::<Underrun>().is_some(), "{error}");
        assert_eq!(
            speaker.underran(),
            Some(UnderranSpeech {
                owner,
                queued_frames: queued,
                other_owners: false,
            })
        );
        // Nothing it said is left to replay, and nothing starts before the
        // receipt is reported.
        assert_eq!(speaker.pending.pending_speech_frames(), 0);
        let token = speaker.zero_authority().unwrap();
        speaker.try_write_silence(token, 240).unwrap();
        speaker.try_write_silence(token, 240).unwrap();
        assert!(speaker.start_clock(token).is_err());
        assert!(speaker.take_underran().is_some());
        // The guard is kept: the same authority starts the clock again.
        speaker.start_clock(token).unwrap();
        assert!(speaker.clock_started());
    }

    /// #8269: an answer under way when the device goes (ENODEV): the guard
    /// is latched, the speech queued is dropped and kept as the receipt, and
    /// a fresh speaker follows from the next epoch with its own guard, which
    /// has no authority until a snapshot is installed in it. Nothing of the
    /// old queue is left in the new one to be written again.
    #[test]
    fn a_speaker_gone_mid_answer_drops_its_speech_and_a_fresh_one_follows_with_its_own_guard() {
        let (mut speaker, mut controller, owner) = speaking();
        let queued = speaker.pending.pending_frames();
        let epoch = speaker.queued_range().epoch;
        let flushes = speaker.flush_count();
        let error = underrun(&mut speaker, rustix::io::Errno::NODEV);
        assert!(error.downcast_ref::<Underrun>().is_none(), "{error}");
        assert!(speaker.zero_authority().is_err(), "the guard is latched");
        speaker.drop_gone().unwrap();
        // Dropped once, by the fault's stop or here: one discard to report.
        assert_eq!(speaker.flush_count(), flushes + 1, "a discard to report");
        assert_eq!(
            speaker.take_gone(),
            Some(UnderranSpeech {
                owner,
                queued_frames: queued,
                other_owners: false,
            })
        );
        assert_eq!(speaker.last_discard().map(|range| range.epoch), Some(epoch));
        let boot = BootId::new([121; 16]).unwrap();
        let mut fresh = Speaker::open_clock("null", boot).unwrap();
        // Only a gone speaker is followed.
        let mut running = Speaker::open_clock("null", boot).unwrap();
        assert!(fresh.follow(&mut running).is_err());
        fresh.follow(&mut speaker).unwrap();
        assert_eq!(fresh.queued_range().epoch, epoch + 1);
        assert_eq!(fresh.queued_range().accepted_through, 0);
        assert_eq!(
            fresh.pending.pending_speech_frames(),
            0,
            "nothing to replay"
        );
        assert_eq!(fresh.flush_count(), flushes + 1);
        assert_eq!(fresh.last_discard(), speaker.last_discard());
        assert!(
            fresh.zero_authority().is_err(),
            "no authority before a snapshot"
        );
        assert!(
            speaker.zero_authority().is_err(),
            "the old guard stays latched"
        );
        fresh.install(controller.snapshot(now()).unwrap()).unwrap();
        prime(&mut fresh);
        assert!(fresh.clock_started());
    }

    #[test]
    fn an_underrun_before_the_last_ones_receipt_is_reported_is_a_fault() {
        let (mut speaker, _controller, _owner) = speaking();
        let error = underrun(&mut speaker, rustix::io::Errno::PIPE);
        assert!(error.downcast_ref::<Underrun>().is_some(), "{error}");
        let error = underrun(&mut speaker, rustix::io::Errno::PIPE);
        assert!(error.downcast_ref::<Underrun>().is_none(), "{error}");
        assert!(speaker.zero_authority().is_err(), "the guard is closed");
    }
}

#[cfg(test)]
mod soft_queue_tests {
    use super::*;
    use crate::soft_pcm::{self, SoftPcm};
    use lamp_turn_owner::{AdmissionState, CaptureState, Controller, Permission};
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    };

    /// The seam in use: a speaker over a software queue primes, starts its clock and sees the queue
    /// drain by the clock, with every frame it was given told to the sink. Nothing here is ALSA.
    #[test]
    fn a_speaker_plays_into_a_software_queue_as_into_alsa() {
        let clock = Arc::new(AtomicU64::new(5_000_000));
        let told = Arc::new(Mutex::new(0usize));
        let (read, count) = (clock.clone(), told.clone());
        let pcm = SoftPcm::with_clock(
            move || read.load(Ordering::SeqCst),
            move |frames| *count.lock().unwrap() += frames.len(),
        );
        let boot = BootId::new([122; 16]).unwrap();
        let mut speaker = Speaker::with_pcm(Box::new(pcm), soft_pcm::FORMAT, boot, true).unwrap();
        assert_eq!(speaker.format().buffer_frames, soft_pcm::DEPTH_FRAMES);
        let mut controller = Controller::new(boot, now());
        controller
            .set_microphone_permission(now(), Permission::Allowed)
            .unwrap();
        let until = now().checked_add(500_000).unwrap();
        controller
            .set_capture(now(), CaptureState::RetainingUntil(until))
            .unwrap();
        controller
            .set_admission(now(), AdmissionState::OpenUntil(until))
            .unwrap();
        speaker
            .install(controller.snapshot(now()).unwrap())
            .unwrap();
        let token = speaker.zero_authority().unwrap();
        speaker.try_write_silence(token, 240).unwrap();
        speaker.try_write_silence(token, 240).unwrap();
        assert_eq!(*told.lock().unwrap(), 480);
        // Not started: the clock has not begun, so nothing has drained, however long it waits.
        clock.fetch_add(1_000_000, Ordering::SeqCst);
        speaker.maintain().unwrap();
        assert!(speaker.pending.has_pending());
        speaker.start_clock(token).unwrap();
        // 480 frames at 24 kHz are 20 ms; after that the speaker sees an empty queue.
        clock.fetch_add(20_000, Ordering::SeqCst);
        speaker.maintain().unwrap();
        assert!(!speaker.pending.has_pending());
    }

    /// The worker's passes in miniature: each pass, up to `blocks` times, if no more than `ahead`
    /// frames are tracked one block of silence is written (the queue read anew each time).
    /// Passes come as a loaded Mac runner's did (C5b-1c: a 2 ms sleep returning after 10-18 ms).
    /// Returns (passes that found the queue EMPTY before a write, writes in the first pass).
    fn empty_passes(ahead: usize, blocks: usize) -> (usize, usize) {
        let clock = Arc::new(AtomicU64::new(5_000_000));
        let read = clock.clone();
        let pcm = SoftPcm::with_clock(move || read.load(Ordering::SeqCst), |_| {});
        let boot = BootId::new([124; 16]).unwrap();
        let mut speaker = Speaker::with_pcm(Box::new(pcm), soft_pcm::FORMAT, boot, true).unwrap();
        let mut controller = Controller::new(boot, now());
        controller
            .set_microphone_permission(now(), Permission::Allowed)
            .unwrap();
        let until = now().checked_add(500_000).unwrap();
        controller
            .set_capture(now(), CaptureState::RetainingUntil(until))
            .unwrap();
        controller
            .set_admission(now(), AdmissionState::OpenUntil(until))
            .unwrap();
        speaker
            .install(controller.snapshot(now()).unwrap())
            .unwrap();
        let token = speaker.zero_authority().unwrap();
        speaker.try_write_silence(token, 240).unwrap();
        speaker.try_write_silence(token, 240).unwrap();
        speaker.start_clock(token).unwrap();
        let steps = [10_000, 10_700, 11_000, 18_000, 10_300, 10_900, 15_000];
        let (mut empty, mut first_pass_writes) = (0, 0);
        for pass in 0..140 {
            clock.fetch_add(steps[pass % steps.len()], Ordering::SeqCst);
            speaker.maintain().unwrap();
            for _ in 0..blocks {
                let status = speaker.last_poll().unwrap();
                if status.tracked_authorized_frames > ahead {
                    break;
                }
                if status.queued_frames == 0 {
                    empty += 1;
                }
                speaker.try_write_silence(token, 240).unwrap();
                if pass == 0 {
                    first_pass_writes += 1;
                }
            }
        }
        (empty, first_pass_writes)
    }

    /// B1/B1b (the Mac start's F1): a software queue is written two blocks ahead and up to two
    /// blocks a pass; ALSA's rule (the threshold of one block, one write a pass) is what a
    /// two-block buffer gets, so it keeps its one write a pass.
    #[test]
    fn a_software_queue_catches_up_in_a_late_pass_and_a_one_block_speaker_writes_once_a_pass() {
        let boot = BootId::new([125; 16]).unwrap();
        let soft = Speaker::with_pcm(
            Box::new(SoftPcm::with_clock(|| 0, |_| {})),
            soft_pcm::FORMAT,
            boot,
            true,
        )
        .unwrap();
        assert_eq!(soft.write_ahead_frames(), RENDER_SAMPLES * 2);
        assert_eq!(soft.blocks_per_pass(), 2);
        // A buffer of two blocks (ALSA's) keeps the one block a pass.
        let small = Speaker::with_pcm(
            Box::new(SoftPcm::with_clock(|| 0, |_| {})),
            PcmFormat {
                buffer_frames: (RENDER_SAMPLES * 2) as i64,
                ..soft_pcm::FORMAT
            },
            boot,
            true,
        )
        .unwrap();
        assert_eq!(small.write_ahead_frames(), RENDER_SAMPLES);
        assert_eq!(small.blocks_per_pass(), 1);
        // The worker's passes at the Mac's pace: the catching-up soft speaker never finds the
        // queue empty before a write; one block a pass (the old rule) does.
        let (empty_catching_up, _) =
            empty_passes(soft.write_ahead_frames(), soft.blocks_per_pass());
        assert_eq!(empty_catching_up, 0, "two blocks a pass keeps the queue");
        let (empty_one, _) = empty_passes(RENDER_SAMPLES, 1);
        assert!(
            empty_one > 0,
            "one block a pass at 10.7 ms cannot keep a 24 frames/ms drain"
        );
        // And the one-block speaker takes exactly one write in a pass even when its queue is empty
        // (after that write 240 are tracked, which is not above its threshold of 240: without the
        // bound it would write twice).
        let (_, first_pass_writes) =
            empty_passes(small.write_ahead_frames(), small.blocks_per_pass());
        assert_eq!(first_pass_writes, 1);
    }

    /// A format the speaker would not take of ALSA is not taken of a queue either.
    #[test]
    fn a_queue_of_a_format_the_speaker_refuses_is_refused() {
        let boot = BootId::new([123; 16]).unwrap();
        for format in [
            PcmFormat {
                rate: 16_000,
                ..soft_pcm::FORMAT
            },
            PcmFormat {
                buffer_frames: (RENDER_SAMPLES * 5) as i64,
                ..soft_pcm::FORMAT
            },
            PcmFormat {
                buffer_frames: RENDER_SAMPLES as i64,
                ..soft_pcm::FORMAT
            },
        ] {
            let pcm = SoftPcm::with_clock(|| 0, |_| {});
            assert!(
                Speaker::with_pcm(Box::new(pcm), format, boot, true).is_err(),
                "{format:?}"
            );
        }
    }
}
