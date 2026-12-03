//! Dedicated audio loops with actual accepted PCM and a direct reference link. On Linux they open ALSA
//! cards; on any unix they run over the bus devices (`bus:mic1`, `bus:speaker1`).
#[cfg(target_os = "linux")]
use crate::open_at_start::{SPEAKER_BUSY_AT_START, open_waiting_out_busy};
use crate::{
    activity::SpeechProbability,
    diagnostic_control::{DiagnosticFinished, DiagnosticStarted},
    diagnostics::{self, EndReason, Recorder, ResetMeta, ResetReason, StreamKind},
    open_at_start::{BUSY_AT_START, GoneMidRun, OpenAtStart},
    options::{
        AudioWorkerOptions, NoiseSuppression, ReferenceClock, ReferenceRecovery, SoftwareProcessing,
    },
    peer_stop,
    playback::SpeechPlayback,
    reference::{
        PRIME_FRAMES, PrimeBarrier, RecoveryPolicy, ReferenceAssembly, accepted_write_survived,
        barrier_us,
        hold::{self, CaptureHold},
    },
    stage_cost::Stage,
    stop_words::Source,
    transport::{ReferenceChannels, WorkerChannels},
    wire::{
        CaptureTiming, ClockPrimed, Control, MicrophoneFrame, PlaybackDiscardReason,
        ReferenceControl, ReferenceFault, ReferenceFaultKind, ReferenceTiming, RenderPayload,
        RenderReference, SpeakerChunk, WorkerEvent,
    },
};
#[cfg(target_os = "linux")]
use lamp_audio::device::AlsaCapture;
use lamp_audio::{
    EchoProcessor, RENDER_SAMPLES,
    capture::{
        CaptureConfig, CaptureError, Discontinuity, ErrorKind as CaptureErrorKind, MicrophoneOn,
        StartReport,
    },
    device::CaptureDevice,
    pcm::{Speaker, Underrun, Written},
};
use lamp_ipc::monotonic_us;
use lamp_turn_owner::{
    BootId, Error as InteractionError, MonoTime, Permission, Snapshot, TurnOwner,
};
use std::{
    collections::VecDeque,
    io,
    path::Path,
    time::{Duration, Instant},
};

/// One minute of completed 10 ms mic2 blocks, with empty/partial reads in the CPU total.
#[derive(Default)]
struct Mic2ReadCounts {
    reads: u64,
    blocks: u64,
    queries: u64,
    qualified: u64,
    stamped: u64,
    query_cpu_ns: u64,
    read_cpu_ns: u64,
}

impl Mic2ReadCounts {
    fn read(&mut self, elapsed: u64, timing: Option<&lamp_audio::capture::ReadTiming>) {
        self.reads += 1;
        self.read_cpu_ns += elapsed;
        if let Some(timing) = timing {
            self.blocks += 1;
            if let Some(ns) = timing.link_query_cpu_ns {
                self.queries += 1;
                self.query_cpu_ns += ns;
            }
            self.qualified += u64::from(timing.qualified_source_cursor);
            self.stamped += u64::from(timing.capture_span_us.is_some());
        }
    }
}
#[cfg(test)]
#[test]
fn mic2_owner_counts_partial_reads_unqualified_queries_and_completed_stamps() {
    use lamp_audio::capture::{ReadTiming, SampleSpan};
    let mut counts = Mic2ReadCounts::default();
    counts.read(11, None);
    let mut status = ReadTiming {
        link_query_cpu_ns: None,
        qualified_source_cursor: false,
        capture_span_us: None,
        first_read_started_at_us: 0,
        last_read_started_at_us: 0,
        read_completed_at_us: 0,
        successful_reads: 1,
        alsa_status_monotonic_us: None,
        status_observed_at_us: 0,
        available_frames: 0,
        delayed_frames: 0,
    };
    counts.read(20, Some(&status));
    status.link_query_cpu_ns = Some(3);
    counts.read(21, Some(&status));
    status.qualified_source_cursor = true;
    counts.read(22, Some(&status));
    status.capture_span_us = Some(SampleSpan {
        boot: None,
        epoch: 1,
        sequence: 3,
        from_us: 10,
        to_us: 23,
    });
    counts.read(23, Some(&status));
    assert_eq!(
        (
            counts.reads,
            counts.blocks,
            counts.queries,
            counts.qualified,
            counts.stamped
        ),
        (5, 4, 3, 2, 1)
    );
    assert_eq!((counts.query_cpu_ns, counts.read_cpu_ns), (9, 97));
}

impl std::fmt::Display for Mic2ReadCounts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} reads, {} blocks, {} link queries, {} qualified cursors, {} stamped blocks, {} query CPU ns, {} total read CPU ns",
            self.reads,
            self.blocks,
            self.queries,
            self.qualified,
            self.stamped,
            self.query_cpu_ns,
            self.read_cpu_ns
        )
    }
}
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
/// The capture device of the board's own entry points. Off Linux there is no sound card: it is the
/// bus microphone, which refuses any device name but `bus:mic1`.
#[cfg(target_os = "linux")]
type BoardCapture = AlsaCapture;
#[cfg(not(target_os = "linux"))]
type BoardCapture = crate::bus_capture::BusCapture;
const TICK: Duration = Duration::from_millis(2);
/// With `LAMP_CAPTURE_WAIT=on` (`quiet_pace::CAPTURE_WAIT_ENVIRONMENT`, #705,
/// the lamp's heat) the loop waits in `poll` on the microphone and its
/// sockets between passes, instead of passing every [`TICK`]. Off unless
/// set; off, the loop is the ticking one. With the switch, the longest one wait lasts from its pass's start: a wake
/// that was missed costs at most this, and the authority, the partial
/// block's deadline and the channels' ages are still looked at this often.
const WAIT_AT_MOST: Duration = Duration::from_millis(20);
const MAX_CONTROL: usize = 8;
const MAX_REFERENCE: usize = 16;
/// The reference's cursor as a recording keeps it, for a capture block and
/// for a step whose block is held back.
fn reference_meta(timing: &ReferenceTiming) -> diagnostics::ReferenceMeta {
    diagnostics::ReferenceMeta {
        playback_epoch: timing.playback_epoch,
        accepted_through: timing.accepted_through,
        analysed_through: timing.analysed_through,
        capture_blocks_processed: timing.capture_blocks_processed,
        capture_blocks_before_clock_start: timing.capture_blocks_before_clock_start,
        accepted_at_us: timing.accepted_at_us,
        analysed_at_us: timing.analysed_at_us,
        queue_observed_at_us: timing.queue_observed_at_us,
        queued_frames: timing.queued_frames as u64,
        clock_start_requested_at_us: timing.clock_start_requested_at_us,
        clock_started_at_us: timing.clock_started_at_us,
        ignored_old_epoch_packets: timing.ignored_old_epoch_packets,
    }
}

/// With `LAMP_QUIET_EVIDENCE=on`, how often capture says in the journal how
/// many blocks the echo evidence's search was skipped on (#705), so a run
/// with the switch can say how often it applied.
const EVIDENCE_SAID_EVERY: Duration = Duration::from_secs(60);

/// Whether capture says its line now: only with the switch, once a minute.
fn evidence_due(on: bool, since: Duration) -> bool {
    on && since >= EVIDENCE_SAID_EVERY
}

/// The journal's line for [`EVIDENCE_SAID_EVERY`]: since the last line, the
/// blocks processed, skipped, and of those the ones that saved work (a loud
/// room searched or an alignment held fitted, [`lamp_audio::evidence::Skipped`]).
fn evidence_line(
    now: lamp_audio::evidence::Skipped,
    then: lamp_audio::evidence::Skipped,
    over: Duration,
) -> String {
    let blocks = now.observed.saturating_sub(then.observed);
    let skipped = now.skipped.saturating_sub(then.skipped);
    let saved = now.saved.saturating_sub(then.saved);
    format!(
        "lamp-voice: capture: the echo search was skipped on {skipped} of {blocks} blocks in the last {} s, {saved} of them loud or with an alignment held (LAMP_QUIET_EVIDENCE=on)",
        over.as_secs()
    )
}

/// How long a microphone closed by a stall may stay closed before the
/// worker gives up: the coordinator's own bound on a capture gap (#784).
const REOPEN_US: u64 = 1_500_000;
/// The longest the speaker stays up on a lapsed authority (#1178): the
/// same bound, after which the voice has ended anyway (the reviewer on #1214).
const LAPSE_MOST_US: u64 = REOPEN_US;
/// A tick that comes this long after the last was held up.
const HELD_UP: Duration = Duration::from_millis(50);
/// What a held-up capture or speaker worker may read in one tick: snapshots
/// come no faster than one a capture block, so 1.5 s leaves at most 150.
const HELD_UP_CONTROL: usize = 256;

/// How many control messages a worker's tick may read, asked before each
/// one: a tick held up (#784), since the last tick or within this one (an
/// install's look at the device), finds the snapshots sent meanwhile queued,
/// and reads them all. The speaker kept the tight bound (#7804, lamp-0c89 in
/// an update's restart): a hold-up's queued renewals ended it with "speaker
/// control tick bound", and lamp-voice with it.
fn control_bound(tick: Instant, last_tick: Instant) -> usize {
    if tick.duration_since(last_tick) > HELD_UP || tick.elapsed() > HELD_UP {
        HELD_UP_CONTROL
    } else {
        MAX_CONTROL
    }
}

/// A discontinuity a short stall of this worker causes: the authority it
/// held lapsed while it was held up, or its 40 ms buffer overran. Anything
/// else (privacy, the device, the clock, control) still ends the worker.
fn stall(error: &CaptureError) -> Option<Discontinuity> {
    match error.kind {
        CaptureErrorKind::Discontinuity(
            reason @ (Discontinuity::AuthorityExpired
            | Discontinuity::XRun
            | Discontinuity::PartialTimeout
            | Discontinuity::ReadBudgetExceeded),
        ) => Some(reason),
        _ => None,
    }
}

/// The microphone was closed by a stall: say so, and drop the blocks held
/// for the canceller, which belong to the closed epoch. Returns when.
fn begin_gap<T>(
    channels: &mut WorkerChannels,
    epoch: u64,
    error: &CaptureError,
    hold: &mut CaptureHold<T>,
) -> Result<u64> {
    let reason = stall(error).ok_or_else(|| io::Error::other("not a stall"))?;
    let closed_at_us = monotonic_us();
    channels.control.send(WorkerEvent::CaptureGap {
        epoch,
        reason: format!("{reason:?}"),
        closed_at_us,
    })?;
    *hold = CaptureHold::new(hold.blocks())
        .ok_or_else(|| io::Error::other("capture hold beyond its bound"))?;
    Ok(closed_at_us)
}

/// A stall in any epoch: open a gap, or stay in the one already open (a
/// second stall of the same worker, or one while it reopens).
fn into_gap<T>(
    gap: &mut Option<u64>,
    channels: &mut WorkerChannels,
    epoch: u64,
    error: &CaptureError,
    hold: &mut CaptureHold<T>,
) -> Result<()> {
    if gap.is_none() {
        *gap = Some(begin_gap(channels, epoch, error, hold)?);
    }
    Ok(())
}

/// Whether `errno` is a device gone mid-run (#8269): unplugged or reset
/// (ENODEV, EBADFD) or suspended (ESTRPIPE).
fn gone_errno(errno: i32) -> bool {
    use lamp_audio::device::errno;
    matches!(errno, errno::NODEV | errno::BADFD | errno::STRPIPE)
}

/// A microphone gone mid-run (#8269): the read or status found it
/// disconnected or suspended. The discard of a gone device fails as the
/// device did (06c1's `snd_pcm_drop failed with errno 19`); any other close
/// error is still the fault it was.
fn gone(error: &CaptureError) -> Option<Discontinuity> {
    let reason = match error.kind {
        CaptureErrorKind::Discontinuity(
            reason @ (Discontinuity::Disconnected | Discontinuity::Suspended),
        ) => reason,
        _ => return None,
    };
    match error.close_error {
        None => Some(reason),
        Some(fault) if gone_errno(fault.errno) => Some(reason),
        Some(_) => None,
    }
}

/// A try to open a gone microphone again that found it not back yet: still
/// gone or suspended, not yet named again (ENOENT) or taken for a moment as
/// it comes back (EBUSY), its authority lapsed meanwhile (the next snapshot
/// opens it), or a stall. Anything else ends the wait and the worker.
fn not_back(error: &CaptureError) -> bool {
    use lamp_audio::device::{OPEN_CALL, errno};
    gone(error).is_some()
        || stall(error).is_some()
        || matches!(error.kind, CaptureErrorKind::NotPermitted)
        || error.device_error.is_some_and(|fault| {
            fault.call == OPEN_CALL
                && (gone_errno(fault.errno) || matches!(fault.errno, errno::NOENT | errno::BUSY))
        })
}

/// A stall's gap reopen that found the microphone gone (#8269): the device
/// went while the stall had it closed. Its open failed as a gone device's
/// does (`ENODEV`, `EBADFD`, `ESTRPIPE`, or `ENOENT` while the card is not
/// yet named again), or it opened and was found disconnected or suspended.
/// The gap's own reason for the coordinator, as a read's would be.
fn gone_on_reopen(error: &CaptureError) -> Option<&'static str> {
    use lamp_audio::device::{OPEN_CALL, errno};
    if let Some(reason) = gone(error) {
        return Some(match reason {
            Discontinuity::Suspended => "Suspended",
            _ => "Disconnected",
        });
    }
    let fault = error.device_error.filter(|fault| fault.call == OPEN_CALL)?;
    match fault.errno {
        errno::STRPIPE => Some("Suspended"),
        errno::NODEV | errno::BADFD | errno::NOENT => Some("Disconnected"),
        _ => None,
    }
}

/// A device gone mid-run (#8269), the microphone or the speaker: open a gone
/// wait, said in the journal, with the coordinator told the microphone
/// closed. Once a wait: a second device going joins the one open, and a
/// speaker gone starts its bound again. A stall's gap already open is taken
/// over by the wait, and the coordinator, told of it as a stall, is told it
/// is now a device gone (`CaptureGapGone`), so its bound is the wait's.
#[allow(clippy::too_many_arguments)]
fn into_gone<T>(
    waiting: &mut Option<GoneMidRun>,
    gap: &mut Option<u64>,
    channels: &mut WorkerChannels,
    epoch: u64,
    what: &'static str,
    reason: &str,
    errno: Option<i32>,
    hold: &mut CaptureHold<T>,
) -> Result<()> {
    if waiting.is_some() {
        // A speaker gone while the microphone's wait is open: the wait
        // starts again from now, so a speaker back within its own 10 s is
        // not cut at the microphone's bound, and the coordinator's bound
        // moves with it, so the worker's own line still comes first.
        if reason != "SpeakerGone" {
            return Ok(());
        }
        let wait = GoneMidRun::began("capture", what, Instant::now());
        eprintln!("{}", wait.went(errno));
        channels.control.send(WorkerEvent::CaptureGapGone {
            epoch,
            reason: reason.to_owned(),
            gone_at_us: monotonic_us(),
        })?;
        *waiting = Some(wait);
        return Ok(());
    }
    let wait = GoneMidRun::began("capture", what, Instant::now());
    eprintln!("{}", wait.went(errno));
    if gap.take().is_none() {
        channels.control.send(WorkerEvent::CaptureGap {
            epoch,
            reason: reason.to_owned(),
            closed_at_us: monotonic_us(),
        })?;
        *hold = CaptureHold::new(hold.blocks())
            .ok_or_else(|| io::Error::other("capture hold beyond its bound"))?;
    } else {
        // The stall's gap is taken over: the coordinator was told of it as
        // a stall, with a stall's 1.5 s bound. It is told the gap is now a
        // device gone, so its bound becomes this wait's.
        channels.control.send(WorkerEvent::CaptureGapGone {
            epoch,
            reason: reason.to_owned(),
            gone_at_us: monotonic_us(),
        })?;
    }
    *waiting = Some(wait);
    Ok(())
}

/// The errno a capture error names, the device's or its discard's.
fn capture_errno(error: &CaptureError) -> Option<i32> {
    error
        .device_error
        .or(error.close_error)
        .map(|fault| fault.errno)
}

fn capture_started(
    report: &StartReport,
    dsp_epoch: u64,
    noise_suppression: NoiseSuppression,
    privacy: u64,
) -> WorkerEvent {
    WorkerEvent::CaptureStarted {
        epoch: report.epoch,
        dsp_epoch,
        noise_suppression,
        privacy_generation: privacy,
        rate: report.format.rate,
        channels: report.format.channels,
        period_frames: report.format.period_frames,
        buffer_frames: report.format.buffer_frames,
        monotonic_status_timestamps: report.format.monotonic_status_timestamps,
        open_started_at_us: report.open_started_at_us,
        prepared_at_us: report.prepared_at_us,
        capture_started_at_us: report.capture_started_at_us,
        start_completed_at_us: report.start_completed_at_us,
    }
}

struct Recording {
    recorder: Recorder,
    started: DiagnosticStarted,
    privacy: Option<(u64, bool)>,
}
impl Recording {
    fn start(
        path: Option<&Path>,
        boot: BootId,
        stream: StreamKind,
        software_processing: Option<SoftwareProcessing>,
        channels: &mut WorkerChannels,
    ) -> Result<Option<Self>> {
        let Some(path) = path else {
            return Ok(None);
        };
        let mut config = diagnostics::Config::new(path.to_owned(), boot, stream);
        config.software_processing = software_processing;
        let recorder = Recorder::start(config)?;
        let started = DiagnosticStarted {
            boot,
            stream: stream.into(),
            started_at_us: recorder.started_at_us(),
        };
        channels
            .control
            .send(WorkerEvent::DiagnosticsStarted { started })?;
        Ok(Some(Self {
            recorder,
            started,
            privacy: None,
        }))
    }
    fn observe_privacy(&mut self, snapshot: Snapshot) {
        let observed = (
            snapshot.microphone_generation(),
            snapshot.microphone_permission() == Permission::Allowed,
        );
        if self.privacy != Some(observed) {
            let _ = self.recorder.try_privacy(diagnostics::PrivacyMeta {
                at_us: monotonic_us(),
                generation: observed.0,
                open: observed.1,
            });
            self.privacy = Some(observed);
        }
    }
    fn render(
        &mut self,
        written: Written,
        owner: Option<TurnOwner>,
        sequence: Option<u64>,
    ) -> diagnostics::RenderMeta {
        diagnostics::RenderMeta {
            playback_epoch: written.first_sample.epoch,
            privacy_generation: self.privacy.map_or(0, |p| p.0),
            first_sample: written.first_sample.frame,
            end_sample: written.end_sample.frame,
            accepted_at_us: written.completed_at_us,
            queue_observed_at_us: written.queue_observed_at_us,
            queued_frames: written.queued_frames,
            owner,
            chunk_sequence: sequence,
        }
    }
    fn finish(self, channels: &mut WorkerChannels, reason: EndReason) -> Result<()> {
        let report = self.recorder.finish(
            diagnostics::EndMeta {
                at_us: monotonic_us(),
                reason,
            },
            diagnostics::DEFAULT_FINISH_WAIT,
        );
        let valid = report.valid;
        channels.control.send(WorkerEvent::DiagnosticsFinished {
            receipt: DiagnosticFinished::from_report(self.started, report),
        })?;
        if !valid {
            return Err(
                io::Error::other("audio diagnostic recording did not finish validly").into(),
            );
        }
        Ok(())
    }
}

fn discarded_range(range: lamp_audio::ownership::QueuedRange) -> diagnostics::DiscardedRange {
    diagnostics::DiscardedRange {
        playback_epoch: range.epoch,
        retired_through: range.retired_through,
        accepted_through: range.accepted_through,
    }
}

fn diagnostic_reset(
    recording: &mut Option<Recording>,
    reason: ResetReason,
    capture_epoch: u64,
    dsp_epoch: u64,
    playback_epoch: u64,
    privacy_generation: u64,
    discarded: Option<lamp_audio::ownership::QueuedRange>,
) {
    if let Some(recording) = recording {
        let _ = recording.recorder.try_reset(ResetMeta {
            at_us: monotonic_us(),
            reason,
            capture_epoch,
            dsp_epoch,
            playback_epoch,
            privacy_generation,
            discarded: discarded.map(discarded_range),
        });
    }
}

pub fn capture(
    channels: WorkerChannels,
    controller: BootId,
    worker: BootId,
    directory: &Path,
    device: &str,
    diagnostic_directory: Option<&Path>,
) -> Result<()> {
    capture_with_noise_suppression(
        channels,
        controller,
        worker,
        directory,
        device,
        diagnostic_directory,
        NoiseSuppression::On,
    )
}

pub fn capture_with_noise_suppression(
    channels: WorkerChannels,
    controller: BootId,
    worker: BootId,
    directory: &Path,
    device: &str,
    diagnostic_directory: Option<&Path>,
    noise_suppression: NoiseSuppression,
) -> Result<()> {
    // `--microphone-device bus:mic1` (a developer's computer): the bus's sound,
    // by the same loop. Any other name is the board's ALSA device, as ever.
    // The bus device has no `wait`, so the loop ticks every [`TICK`] and each pass is one
    // non-blocking read of the bus (more in `bus_capture`).
    if crate::bus_capture::is_bus_device(device) {
        return capture_on::<crate::bus_capture::BusCapture>(
            channels,
            controller,
            worker,
            directory,
            device,
            diagnostic_directory,
            noise_suppression,
            ReferenceClock::Fixed,
            ReferenceRecovery::Off,
            lamp_audio::Reference::AsGiven,
            Source::Processed,
            capture_wait_from_environment(),
        );
    }
    capture_on::<BoardCapture>(
        channels,
        controller,
        worker,
        directory,
        device,
        diagnostic_directory,
        noise_suppression,
        ReferenceClock::Fixed,
        ReferenceRecovery::Off,
        lamp_audio::Reference::AsGiven,
        Source::Processed,
        capture_wait_from_environment(),
    )
}

/// The capture worker as the supervisor configured it: the noise suppression
/// and the way the echo reference is kept beside the microphone.
pub fn capture_with_options(
    channels: WorkerChannels,
    controller: BootId,
    worker: BootId,
    directory: &Path,
    device: &str,
    options: &AudioWorkerOptions,
) -> Result<()> {
    // `--microphone-device silent` (only `directed-fixture` can ask for it): no sound at all.
    if crate::silent_capture::is_silent_device(device) {
        return capture_on::<crate::silent_capture::SilentCapture>(
            channels,
            controller,
            worker,
            directory,
            device,
            options.diagnostic_directory.as_deref(),
            options.noise_suppression,
            options.reference_clock,
            options.reference_recovery,
            options.echo_reference.reference(),
            options.stop_words,
            capture_wait_from_environment(),
        );
    }
    if crate::bus_capture::is_bus_device(device) {
        return capture_on::<crate::bus_capture::BusCapture>(
            channels,
            controller,
            worker,
            directory,
            device,
            options.diagnostic_directory.as_deref(),
            options.noise_suppression,
            options.reference_clock,
            options.reference_recovery,
            options.echo_reference.reference(),
            options.stop_words,
            capture_wait_from_environment(),
        );
    }
    capture_on::<BoardCapture>(
        channels,
        controller,
        worker,
        directory,
        device,
        options.diagnostic_directory.as_deref(),
        options.noise_suppression,
        options.reference_clock,
        options.reference_recovery,
        options.echo_reference.reference(),
        options.stop_words,
        capture_wait_from_environment(),
    )
}

/// The capture worker over any capture device. The entry points above are the
/// board's and use ALSA. A process-level test names a scripted device instead
/// and runs this same loop: nothing in it knows which one it has.
#[allow(clippy::too_many_arguments)]
pub fn capture_on<D: CaptureDevice>(
    mut channels: WorkerChannels,
    controller: BootId,
    worker: BootId,
    directory: &Path,
    device: &str,
    diagnostic_directory: Option<&Path>,
    noise_suppression: NoiseSuppression,
    reference_clock: ReferenceClock,
    reference_recovery: ReferenceRecovery,
    echo_reference: lamp_audio::Reference,
    stop_words: Source,
    // `LAMP_CAPTURE_WAIT=on` (#705): wait on the microphone between passes.
    capture_wait: bool,
) -> Result<()> {
    // The worker inherits the unit's RR 20 and all cores; with
    // LAMP_CAPTURE_CORES its thread (and the ones it starts) keep to those
    // cores. Unset, nothing; a bad value logs and keeps the default (#705).
    crate::capture_cores::apply_from_environment();
    let mut recording = Recording::start(
        diagnostic_directory,
        controller,
        StreamKind::Capture,
        Some(noise_suppression.software_processing()),
        &mut channels,
    )?;
    let mut microphone = MicrophoneOn::<D>::new(device, controller, CaptureConfig::default())?;
    let mut held = VecDeque::new();
    // Kept here, not in the loop, so that a refused link can be read for
    // the speaker's own Stopped at the end (#7224).
    let mut link = None;
    // Whether the last authority capture took denies the microphone: in a
    // ridden gap it closes nothing, so nothing denied is left queued for
    // the look at a refused link below (#7224).
    let mut denied_taken = false;
    let result = capture_loop(
        &mut channels,
        &mut link,
        &mut denied_taken,
        &mut microphone,
        worker,
        directory,
        &mut recording,
        noise_suppression,
        reference_clock,
        reference_recovery,
        echo_reference,
        hold::blocks_for(device, reference_clock),
        stop_words,
        device,
        capture_wait,
        &mut held,
    );
    // #4332: the speaker took the coordinator's Stop first and closed the
    // reference link; this worker's own Stop is queued behind. That is the
    // Stop's clean end, as the loop's own would have been, never a fault
    // that fails the voice's cleanup. A refused link with no Stop queued
    // still is one. So is a closed slide in a ridden gap (#7224): the
    // speaker ended on the denied authority and said Stopped; that, or the
    // denied authority queued here or already taken, is the same clean end.
    // On Linux the refused send drops the Stopped queued on the link, and
    // in a ridden gap capture has taken the denial before it, so the taken
    // denial is what is left to read.
    let result = match result {
        Err(error)
            if peer_stop::stopped_with_peer(
                &mut channels,
                &mut held,
                link.as_mut().map(|link| &mut link.control),
                error.as_ref(),
            ) || (denied_taken && peer_stop::refused_by_reference_peer(error.as_ref())) =>
        {
            eprintln!(
                "lamp-voice: capture: the speaker had gone at the voice's stop ({error}); capture ends stopped"
            );
            microphone
                .revoke()
                .map_err(Into::into)
                .and_then(|()| {
                    channels
                        .control
                        .send(WorkerEvent::CaptureStopped)
                        .map_err(Into::into)
                })
                .map(|()| EndReason::Stopped)
        }
        result => result,
    };
    // Closed where the loop's own end closed it before.
    drop(link);
    // Invalidate input authority and close hardware before any filesystem acknowledgement wait.
    let close = microphone.control_lost();
    drop(microphone);
    if let Err(error) = &result {
        report_fault(&mut channels, error.as_ref());
    }
    if let Err(error) = &close {
        report_fault(&mut channels, error);
    }
    let reason = if close.is_err() {
        EndReason::Fault
    } else {
        result.as_ref().copied().unwrap_or(EndReason::Fault)
    };
    let finish = recording.map_or(Ok(()), |r| r.finish(&mut channels, reason));
    result
        .map(|_| ())
        .and_then(|()| close.map_err(Into::into))
        .and(finish)
}

#[allow(clippy::too_many_arguments)]
fn capture_loop<D: CaptureDevice>(
    channels: &mut WorkerChannels,
    // The reference link to the speaker, bound at ConnectReference.
    link: &mut Option<ReferenceChannels>,
    // Set to whether each authority taken denies the microphone (#7224).
    denied_taken: &mut bool,
    microphone: &mut MicrophoneOn<D>,
    worker: BootId,
    directory: &Path,
    recording: &mut Option<Recording>,
    noise_suppression: NoiseSuppression,
    reference_clock: ReferenceClock,
    reference_recovery: ReferenceRecovery,
    echo_reference: lamp_audio::Reference,
    hold_blocks: usize,
    // What each frame also carries for the stop words: the block before
    // the canceller (#1047) or the canceller's linear output (#828).
    stop_words: Source,
    // The ALSA name opened: whose it is when busy at start (#1567).
    device: &str,
    wait: bool,
    // What the coordinator sent while `prepare()` ran, read to look for a
    // Stop (#4332): the next tick takes it first, in order.
    held: &mut VecDeque<Control>,
) -> Result<EndReason> {
    // A frame waits this many capture blocks before it is cancelled, so that
    // the canceller has its render first. Whatever still waits when this
    // loop returns is dropped with it.
    let mut hold = CaptureHold::new(hold_blocks)
        .ok_or_else(|| io::Error::other("capture hold beyond its bound"))?;
    let mut prepare_requested = false;
    let mut capture_prepared = false;
    let mut at_start = OpenAtStart::default();
    let mut privacy = 0;
    // The fixed margin is the default and the fallback. The capture-clocked
    // reference follows the difference between the two USB clocks; loss,
    // reordering and staleness fault exactly as they do in the fixed mode.
    // With bounded recovery a doubt that can be resolved is: the fixed margin
    // is re-centred when the clocks use it up, and the capture-clocked
    // reference stops cancelling until fresh reference returns. Either way
    // within a budget, with a status for every change.
    let mut reference = match (reference_clock, reference_recovery) {
        (ReferenceClock::Fixed, ReferenceRecovery::Off) => ReferenceAssembly::default(),
        (ReferenceClock::Capture, ReferenceRecovery::Off) => ReferenceAssembly::capture_clocked(),
        (ReferenceClock::Fixed, ReferenceRecovery::Bounded) => {
            ReferenceAssembly::recentring(RecoveryPolicy::BOUNDED)
        }
        (ReferenceClock::Capture, ReferenceRecovery::Bounded) => {
            ReferenceAssembly::recovering(RecoveryPolicy::BOUNDED)
        }
    };
    let mut echo = EchoProcessor::with_reference(noise_suppression.enabled(), echo_reference);
    // The detector may read the canceller's linear output (#828); the
    // canceller keeps it only then.
    let vad_input = crate::activity::DetectorInput::from_environment();
    let vad_linear = vad_input.reads_linear();
    // So may the stop words (`--linear-blocks`, #828).
    let words_linear = stop_words == Source::Linear;
    if vad_input.value().is_some() || words_linear {
        echo = echo.with_linear_output();
    }
    if words_linear {
        eprintln!(
            "lamp-voice: capture: the stop words are sent the canceller's linear output (LAMP_STOP_WORDS_SOURCE=linear)"
        );
    }
    if let Some(value) = vad_input.value() {
        eprintln!(
            "lamp-voice: capture: the speech detector reads the canceller's linear output{} (LAMP_VAD_INPUT={value})",
            if value == "linear-gated" {
                " where the duplex rules would take speech for a person"
            } else {
                ""
            }
        );
    }
    // Blocks the detector scored, and of those on the linear output, since
    // the last minute's line: a run with the switch shows it took.
    let mut vad_said = (Instant::now(), 0u64, 0u64);
    // Blocks sent, and of those with the linear output for the stop words,
    // since the last minute's line: the rest went without it.
    let mut words_said = (Instant::now(), 0u64, 0u64);
    let evidence_skip = crate::quiet_pace::evidence_skipped();
    echo.skip_evidence_while_render_silent(evidence_skip);
    let mut evidence_said = (Instant::now(), echo.evidence_skipped());
    let mut speech = SpeechProbability::default();
    let mut dsp_epoch = 1u64;
    let mut last_diagnostic = 0;
    let mut primed_at = None;
    // Since when a stall has kept the microphone closed. Only a microphone
    // that has started is reopened: before that, the start is the
    // reference's barrier to keep, and a stall in it still ends the worker.
    let mut gap: Option<u64> = None;
    // A device gone mid-run (#8269): the microphone, or the speaker as it
    // said on the reference link, waited for up to `GONE_AT_START`.
    let mut waiting_gone: Option<GoneMidRun> = None;
    // The speaker said it went; until its new clock starts the microphone
    // stays closed.
    let mut speaker_gone = false;
    let mut started = false;
    // With LAMP_VOICE_UNSTARTED_FRAME_DROP=on (#7224), a reopened
    // microphone sends nothing until the speaker's clock has started again,
    // as the first start waits for it: the speaker may re-prime on the
    // same fresh authority.
    let mut reopen_hold =
        crate::unstarted_frames::ReopenHold::new(crate::unstarted_frames::from_environment());
    // With LAMP_VOICE_STALL_KEEPS_VOICE=on (#9069): a held-up later prime is
    // taken unanswered, and the blocks the reopen hold drops are told with
    // the next frame sent, so the coordinator declares their gap.
    let stall_keeps_voice = crate::stall_keeps_voice::from_environment();
    let mut held_back = crate::stall_keeps_voice::HeldBack::new(stall_keeps_voice);
    let mut last_tick = Instant::now();
    channels.control.send(WorkerEvent::Ready)?;
    // With LAMP_STALLS=on, a pass or an overrun wait of 50 ms or more is
    // recorded with what held it (#1178).
    let mut stalls = crate::stalls::Stalls::from_environment("capture");
    // With LAMP_CAPTURE_STAGES=on, each stage's thread CPU time, a line a
    // minute.
    let mut mic2_counts = (device == "plug:device_micro2").then(Mic2ReadCounts::default);
    let mut cost = crate::stage_cost::StageCost::new(crate::stage_cost::on());
    if wait {
        eprintln!(
            "lamp-voice: capture: waits on the microphone and its sockets between blocks (LAMP_CAPTURE_WAIT=on)"
        );
    }
    loop {
        let tick = Instant::now();
        let stall_pass = stalls.begin();
        cost.begin();
        // A worker held up (#784) finds the snapshots sent meanwhile queued:
        // they are read in this tick, up to what the longest gap can leave.
        let previous = std::mem::replace(&mut last_tick, tick);
        let mut bound = control_bound(tick, previous);
        for index in 0..=HELD_UP_CONTROL {
            let control = match held.pop_front() {
                Some(control) => control,
                None => match channels.control.receive_renewed(Control::is_renewal)? {
                    Some(control) => control,
                    None => break,
                },
            };
            bound = control_bound(tick, previous);
            if index == bound {
                return Err(io::Error::other("capture control tick bound").into());
            }
            match control {
                Control::Authority { snapshot } => match microphone.install(snapshot) {
                    Ok(update) => {
                        *denied_taken = snapshot.microphone_permission() == Permission::Denied;
                        if let Some(recording) = recording {
                            recording.observe_privacy(snapshot);
                        }
                        if update.closed {
                            channels.control.send(WorkerEvent::CaptureStopped)?;
                            return Ok(EndReason::PrivacyClosed);
                        }
                        // #8269: a mute or the switch while a gone device is
                        // waited for ends the wait as it ends a running
                        // capture, and nothing is opened.
                        if waiting_gone.is_some()
                            && (snapshot.microphone_permission() != Permission::Allowed
                                || snapshot.microphone_generation() != privacy)
                        {
                            eprintln!(
                                "lamp-voice: capture: the microphones closed while a gone device was waited for: nothing is opened"
                            );
                            channels.control.send(WorkerEvent::CaptureStopped)?;
                            return Ok(EndReason::PrivacyClosed);
                        }
                    }
                    Err(error) if matches!(error.kind, CaptureErrorKind::Authority(reason) if rejected_old_state(reason)) =>
                        {}
                    Err(error) if started && stall(&error).is_some() => {
                        into_gap(&mut gap, channels, microphone.epoch(), &error, &mut hold)?;
                    }
                    Err(error) => return Err(error.into()),
                },
                Control::ConnectReference { peer } => {
                    if link.is_some() {
                        return Err(io::Error::other("reference peer already bound").into());
                    }
                    *link = Some(ReferenceChannels::bind(directory, "capture", worker, peer)?);
                }
                Control::StartCapture => {
                    if prepare_requested {
                        return Err(io::Error::other("capture start already requested").into());
                    }
                    prepare_requested = true;
                }
                Control::ProviderOutputCapacity { .. } => {
                    return Err(io::Error::other("provider capacity sent to capture").into());
                }
                // The sleep's grant is its own worker's, never the capture's.
                Control::NameGrant { .. } => {
                    return Err(io::Error::other("a name grant sent to capture").into());
                }
                Control::CheckLink | Control::RingHold { .. } => {
                    return Err(io::Error::other("a link check sent to capture").into());
                }
                Control::AirSaid { .. } => {
                    return Err(io::Error::other("the air's line sent to capture").into());
                }
                Control::Stop => {
                    microphone.revoke()?;
                    channels.control.send(WorkerEvent::CaptureStopped)?;
                    return Ok(EndReason::Stopped);
                }
            }
        }
        match microphone.maintain() {
            Ok(()) => {}
            Err(error) if started && stall(&error).is_some() => {
                into_gap(&mut gap, channels, microphone.epoch(), &error, &mut hold)?;
            }
            Err(error) => return Err(error.into()),
        }
        // #8269: a gone device is tried again every 250 ms for up to 10 s,
        // through `prepare`, so each try checks a fresh authority, the
        // privacy switch and the mute before the device is touched, and the
        // privacy generation is the one capture started under. While the
        // speaker is gone the microphone waits for its new clock.
        let mut back = None;
        if let Some(wait) = waiting_gone.as_mut() {
            let now = Instant::now();
            if wait.over(now) {
                let said = wait.not_back();
                eprintln!("{said}");
                return Err(io::Error::other(said).into());
            }
            if !speaker_gone && wait.due(now) {
                wait.tried(now);
                if microphone.reset_required().is_some() {
                    microphone.reset()?;
                }
                match microphone.prepare() {
                    Ok(report) if report.microphone_generation == privacy => {
                        match microphone.start_prepared() {
                            Ok(report) => back = Some(report),
                            Err(error) if not_back(&error) => {}
                            Err(error) => return Err(error.into()),
                        }
                    }
                    Ok(_) => {
                        return Err(io::Error::other(
                            "privacy changed while a gone device was waited for",
                        )
                        .into());
                    }
                    Err(error) if not_back(&error) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        if let Some(report) = back
            && let Some(wait) = waiting_gone.take()
        {
            channels.control.send(capture_started(
                &report,
                dsp_epoch,
                noise_suppression,
                privacy,
            ))?;
            eprintln!("{}", wait.back(Instant::now()));
            reference.capture_reopened(monotonic_us());
            reopen_hold.reopened(monotonic_us());
        }
        // A stall closed the microphone: it opens again only under a fresh
        // authority. `prepare` checks it, the privacy switch and the mute
        // before the device is touched; until the coordinator's next
        // snapshot arrives it is not permitted, and the worker waits.
        if let Some(since) = gap {
            if monotonic_us().saturating_sub(since) > REOPEN_US {
                return Err(io::Error::other("microphone did not reopen after a stall").into());
            }
            if microphone.reset_required().is_some() {
                microphone.reset()?;
            }
            match microphone.prepare() {
                Ok(report) if report.microphone_generation == privacy => {
                    match microphone.start_prepared() {
                        Ok(report) => {
                            channels.control.send(capture_started(
                                &report,
                                dsp_epoch,
                                noise_suppression,
                                privacy,
                            ))?;
                            gap = None;
                            reopen_hold.reopened(monotonic_us());
                        }
                        // The fresh authority lapsed between open and start:
                        // the microphone closed again; the next one reopens it.
                        Err(error) if stall(&error).is_some() => {}
                        // The device went during the stall (#8269): the gap
                        // is taken over by a gone wait.
                        Err(error) if gone_on_reopen(&error).is_some() => {
                            into_gone(
                                &mut waiting_gone,
                                &mut gap,
                                channels,
                                microphone.epoch(),
                                "the microphone",
                                gone_on_reopen(&error).unwrap_or("Disconnected"),
                                capture_errno(&error),
                                &mut hold,
                            )?;
                        }
                        Err(error) => return Err(error.into()),
                    }
                }
                // The privacy switch moved during the gap: not a stall.
                Ok(_) => {
                    return Err(io::Error::other("privacy changed during a capture gap").into());
                }
                Err(error)
                    if matches!(error.kind, CaptureErrorKind::NotPermitted)
                        || stall(&error).is_some() => {}
                // The device went during the stall (#8269): the gap is taken
                // over by a gone wait, whose retries open it once it is back.
                Err(error) if gone_on_reopen(&error).is_some() => {
                    into_gone(
                        &mut waiting_gone,
                        &mut gap,
                        channels,
                        microphone.epoch(),
                        "the microphone",
                        gone_on_reopen(&error).unwrap_or("Disconnected"),
                        capture_errno(&error),
                        &mut hold,
                    )?;
                }
                Err(error) => return Err(error.into()),
            }
        }
        if let Some(link) = link.as_mut()
            && link.connect_step()?
        {
            if prepare_requested && !capture_prepared && at_start.due(Instant::now()) {
                microphone.reset()?;
                let report = match microphone.prepare() {
                    Ok(report) => Some(report),
                    Err(error) if at_start.waits(&error, Instant::now()) => {
                        if at_start.busy_first() {
                            let looked = Instant::now();
                            let holder = crate::mic_holder::said(Path::new("/proc"), device);
                            eprintln!(
                                "lamp-voice: capture: microphone busy at start ({holder}, looked up in {} ms); waiting up to {} s",
                                looked.elapsed().as_millis(),
                                BUSY_AT_START.as_secs()
                            );
                        }
                        None
                    }
                    Err(error) => return Err(error.into()),
                };
                if let Some(report) = report {
                    let waited = at_start.opened(Instant::now());
                    if let Some(waited) = &waited {
                        eprintln!("lamp-voice: capture: {}", waited.plain());
                    }
                    privacy = report.microphone_generation;
                    // #4332: the coordinator's Stop reached every worker
                    // while the microphone opened, and the speaker may have
                    // taken its own and gone. Nothing is said to either:
                    // the next tick reads the Stop, after what came before
                    // it, and ends.
                    if !peer_stop::stop_queued(channels, held, HELD_UP_CONTROL)? {
                        capture_prepared = true;
                        channels.control.send(WorkerEvent::CapturePrepared {
                            epoch: report.epoch,
                            privacy_generation: privacy,
                            prepared_at_us: report.prepared_at_us,
                            waited,
                        })?;
                        link.control.send(ReferenceControl::CapturePrepared {
                            privacy_generation: privacy,
                        })?;
                    }
                }
            }
            let mut control_count = 0;
            // Receive data first, then recheck priority lifecycle before using
            // it: two sockets can become readable between separate drains.
            // Held up, the speaker's reference queued as well: read it all.
            let reference_bound = if bound == MAX_CONTROL {
                MAX_REFERENCE
            } else {
                HELD_UP_CONTROL
            };
            for data_index in 0..=reference_bound {
                let packet = link.data.receive::<RenderReference>()?;
                for _ in 0..=MAX_CONTROL {
                    let Some(control) = link.control.receive::<ReferenceControl>()? else {
                        break;
                    };
                    if control_count == MAX_CONTROL {
                        return Err(io::Error::other("reference control tick bound").into());
                    }
                    control_count += 1;
                    match control {
                        ReferenceControl::ClockPrimed { prime } => {
                            if !capture_prepared {
                                return Err(reference
                                    .fault(ReferenceFaultKind::InvalidPrime, monotonic_us())
                                    .into());
                            }
                            let previous = reference.timing().playback_epoch;
                            let prepared = reference.take_prime(
                                prime,
                                monotonic_us(),
                                privacy,
                                &mut echo,
                                stall_keeps_voice,
                            )?;
                            speech.reset();
                            if previous != 0 {
                                dsp_epoch = dsp_epoch
                                    .checked_add(1)
                                    .ok_or_else(|| io::Error::other("DSP epoch exhausted"))?;
                                channels.control.send(WorkerEvent::CaptureDspReset {
                                    epoch: microphone.epoch(),
                                    dsp_epoch,
                                    observed_at_us: monotonic_us(),
                                })?;
                            }
                            diagnostic_reset(
                                recording,
                                if previous == 0 {
                                    ResetReason::Start
                                } else {
                                    ResetReason::DspReset
                                },
                                microphone.epoch(),
                                dsp_epoch,
                                prime.playback_epoch,
                                privacy,
                                prime.discarded,
                            );
                            // No microphone sequence or retained upstream prefix is reset.
                            primed_at = Some(monotonic_us());
                            // A re-prime soon after a reopen is held as the
                            // reopen is (#7224).
                            reopen_hold.primed(monotonic_us());
                            if let Some(prepared) = prepared {
                                link.control
                                    .send(ReferenceControl::ReferencePrimed { prepared })?;
                            }
                        }
                        ReferenceControl::ClockStarted {
                            playback_epoch,
                            start_requested_at_us,
                            started_at_us,
                        } => {
                            reference.started(
                                playback_epoch,
                                start_requested_at_us,
                                started_at_us,
                                monotonic_us(),
                            )?;
                            primed_at = None;
                            // The speaker that went is back with a new clock
                            // (#8269): the microphone may open again.
                            speaker_gone = false;
                            if !microphone.is_running() && gap.is_none() && waiting_gone.is_none() {
                                let report = microphone.start_prepared()?;
                                started = true;
                                channels.control.send(capture_started(
                                    &report,
                                    dsp_epoch,
                                    noise_suppression,
                                    privacy,
                                ))?;
                            }
                        }
                        ReferenceControl::Stopped { .. } => {
                            microphone.revoke()?;
                            channels.control.send(WorkerEvent::CaptureStopped)?;
                            return Ok(EndReason::Stopped);
                        }
                        // #8269: the speaker's device went (one USB card
                        // carries both). A gap, not a fault: the microphone
                        // closes, its discard excused if the card took it too,
                        // and opens again once the speaker's new clock starts.
                        ReferenceControl::SpeakerGone { .. } if started => {
                            speaker_gone = true;
                            if microphone.is_open() {
                                match microphone.revoke() {
                                    Ok(()) => {}
                                    Err(error)
                                        if error
                                            .close_error
                                            .is_some_and(|fault| gone_errno(fault.errno)) => {}
                                    Err(error) => return Err(error.into()),
                                }
                            }
                            into_gone(
                                &mut waiting_gone,
                                &mut gap,
                                channels,
                                microphone.epoch(),
                                "the speaker",
                                "SpeakerGone",
                                None,
                                &mut hold,
                            )?;
                        }
                        // Before capture's first start the speaker's own open
                        // at start bounds it; a speaker gone then ends the
                        // run as it did, said as what it is.
                        ReferenceControl::SpeakerGone { .. } => {
                            return Err(io::Error::other(
                                "the speaker went before capture first started: the run ends",
                            )
                            .into());
                        }
                        _ => {
                            return Err(io::Error::other(
                                "wrong direct reference command for capture",
                            )
                            .into());
                        }
                    }
                }
                let Some(packet) = packet else {
                    break;
                };
                if data_index == reference_bound {
                    return Err(reference
                        .fault(ReferenceFaultKind::ReferenceBacklog, monotonic_us())
                        .into());
                }
                // A closed microphone is a privacy mismatch, unless a stall
                // closed it: the speaker's reference goes on through the gap
                // (#784, the third stall on lamp-52e6 ended on this), and the
                // privacy generation is still checked on every packet.
                if !microphone.is_open() && gap.is_none() && waiting_gone.is_none() {
                    return Err(reference
                        .fault(ReferenceFaultKind::PrivacyMismatch, monotonic_us())
                        .into());
                }
                let from = cost.now();
                reference.accept(packet, monotonic_us(), privacy, &mut echo)?;
                cost.stage(Stage::Reference, from);
            }
        }
        // While a reopen holds its blocks back (#7224), its own two steps
        // bound the clock's start, not the barrier.
        if !reopen_hold.waiting()
            && primed_at.is_some_and(|at| {
                monotonic_us().saturating_sub(at)
                    >= capture_barrier_us(reference.timing().playback_epoch, stall_keeps_voice)
            })
        {
            return Err(reference
                .fault(ReferenceFaultKind::BarrierTimeout, monotonic_us())
                .into());
        }
        // A clock a reopen waits for that has not come (#7224): first a
        // fresh reopen, as after a stall, then the old exit. Never silent
        // for good.
        if gap.is_none() && waiting_gone.is_none() {
            match reopen_hold.due(&reference.timing(), monotonic_us()) {
                None => {}
                Some(crate::unstarted_frames::Recovery::Reopen(line)) => {
                    eprintln!("{line}");
                    microphone.revoke()?;
                    let closed_at_us = monotonic_us();
                    channels.control.send(WorkerEvent::CaptureGap {
                        epoch: microphone.epoch(),
                        reason: crate::unstarted_frames::CLOCK_NOT_STARTED.to_owned(),
                        closed_at_us,
                    })?;
                    hold = CaptureHold::new(hold.blocks())
                        .ok_or_else(|| io::Error::other("capture hold beyond its bound"))?;
                    gap = Some(closed_at_us);
                }
                Some(crate::unstarted_frames::Recovery::Exit(line)) => {
                    eprintln!("{line}");
                    return Err(io::Error::other(crate::unstarted_frames::UNSTARTED_ERROR).into());
                }
            }
        }
        let read = if microphone.is_running() {
            let from = cost.now();
            let read_start = mic2_counts
                .as_ref()
                .map(|_| lamp_audio::capture::thread_cpu_ns());
            let read = microphone.try_read();
            let read_elapsed =
                read_start.map(|start| lamp_audio::capture::thread_cpu_ns().saturating_sub(start));
            cost.stage(Stage::Read, from);
            if let (Some(counts), Some(elapsed)) = (&mut mic2_counts, read_elapsed) {
                let timing = read
                    .as_ref()
                    .ok()
                    .and_then(|f| f.as_ref())
                    .map(|f| &f.timing);
                counts.read(elapsed, timing);
                if counts.blocks == 6_000 {
                    eprintln!("lamp-voice: mic2 source clock: {counts}");
                    *counts = Mic2ReadCounts::default();
                }
            }
            match read {
                Ok(frame) => frame,
                Err(error) if started && gone(&error).is_some() => {
                    let reason = gone(&error).map_or_else(String::new, |r| format!("{r:?}"));
                    into_gone(
                        &mut waiting_gone,
                        &mut gap,
                        channels,
                        microphone.epoch(),
                        "the microphone",
                        &reason,
                        capture_errno(&error),
                        &mut hold,
                    )?;
                    None
                }
                Err(error) if started && stall(&error).is_some() => {
                    into_gap(&mut gap, channels, microphone.epoch(), &error, &mut hold)?;
                    None
                }
                Err(error) => return Err(error.into()),
            }
        } else {
            None
        };
        let available = read.as_ref().map(|frame| frame.timing.available_frames);
        // After a reopen, nothing before the clock has started again
        // (#7224): the block, read under the authority `try_read` checked,
        // is dropped before the reference sees it, so the strict count
        // before a start notice is never spent on it, as at the first
        // start no block is read before the start.
        if read.is_some() && !reopen_hold.takes(&reference.timing(), monotonic_us()) {
            held_back.dropped();
            if let Some(line) = reopen_hold.line() {
                eprintln!("{line}");
            }
            said(cost.done());
            stall_pass.done();
            pace(
                wait,
                microphone,
                channels,
                link.as_ref(),
                gap,
                primed_at,
                available,
                tick,
            );
            continue;
        }
        if let Some(line) = reopen_hold.line() {
            eprintln!("{line}");
        }
        if let Some(frame) = read {
            let from = cost.now();
            let step = reference.capture_step(
                frame.timing.delayed_frames,
                frame.timing.read_completed_at_us,
                monotonic_us(),
                &mut echo,
            )?;
            cost.stage(Stage::Reference, from);
            // A reseed is a new DSP epoch from this block on.
            report_reference(
                &mut reference,
                channels,
                recording,
                &mut speech,
                &mut dsp_epoch,
                microphone.epoch(),
                privacy,
            )?;
            // The reference has moved on by this block; the block cancelled
            // against it is the one that has waited its turn. Until the
            // first has, there is nothing to hand on: the reference was
            // reported just above, so the rest of this pass has nothing to do.
            let held = (frame.epoch, frame.microphone_generation, frame.sequence);
            let Some(frame) = hold.push(frame) else {
                // A recording keeps the step, so its replay can take it as
                // the lamp did before the block it waits for (#828).
                if let Some(recording) = recording {
                    let _ = recording
                        .recorder
                        .try_reference_step(diagnostics::ReferenceStepMeta {
                            epoch: held.0,
                            dsp_epoch,
                            privacy_generation: held.1,
                            frame_sequence: held.2,
                            at_us: monotonic_us(),
                            reference: reference_meta(&reference.timing()),
                        });
                }
                said(cost.done());
                stall_pass.done();
                pace(
                    wait,
                    microphone,
                    channels,
                    link.as_ref(),
                    gap,
                    primed_at,
                    available,
                    tick,
                );
                continue;
            };
            // As the microphone recorded it, for the stop words, when asked.
            let raw = (stop_words == Source::Raw).then(|| frame.samples.to_vec());
            // The canceller has this block's reference, or the block goes on
            // as the microphone recorded it. Nothing is put in its place.
            let from = cost.now();
            let (clean, delay) = match step {
                Some(delay) => (echo.capture(&frame.samples, delay)?, delay),
                None => (frame.samples, 0),
            };
            cost.stage(Stage::Canceller, from);
            // The linear output is this block's only when the canceller ran.
            // With the switch the score is 4 ms (one canceller block) ahead
            // of the block handed on; the letters, `explained` and `heard`
            // still come from `clean`.
            let linear = step.and(echo.linear());
            // The same, for the stop words, when asked. A block the
            // canceller did not run for goes without, and the coordinator
            // hands on what it sends instead, as the microphone recorded it.
            let words_linear_block = linear
                .filter(|_| words_linear)
                .map(|linear| linear.to_vec());
            words_said.1 += u64::from(words_linear);
            words_said.2 += u64::from(words_linear_block.is_some());
            // With `linear-gated`, the block's own trusted evidence, as the
            // frame would carry it, admits the linear output. Nothing is
            // judged with any other value.
            let admitted = vad_input == crate::activity::DetectorInput::LinearGated
                && crate::activity::linear_admitted(
                    &lamp_audio::duplex::Hearing::EVALUATED,
                    reference
                        .evidence_trusted()
                        .then(|| echo.evidence())
                        .flatten()
                        .as_ref(),
                );
            let input = crate::activity::detector_input(vad_input, admitted, &clean, linear);
            vad_said.1 += 1;
            vad_said.2 += u64::from(linear.is_some_and(|linear| std::ptr::eq(input, linear)));
            let from = cost.now();
            let probability = speech.analyze(input);
            cost.stage(Stage::Detector, from);
            reference.note_score(probability);
            if !probability.is_finite() || !(0.0..=1.0).contains(&probability) {
                return Err(io::Error::other("invalid local speech probability").into());
            }
            // The last authority check of the frame: a stall landing after
            // the read (#784, the second stall on lamp-4ace) is a gap like
            // any other, and this frame is not handed on.
            match microphone.maintain() {
                Ok(()) => {}
                Err(error) if started && stall(&error).is_some() => {
                    into_gap(&mut gap, channels, microphone.epoch(), &error, &mut hold)?;
                    said(cost.done());
                    stall_pass.done();
                    finish_tick(tick);
                    continue;
                }
                Err(error) => return Err(error.into()),
            }
            let timing = reference.timing();
            let processing_completed_at_us = monotonic_us();
            if let Some(recording) = recording {
                let _ = recording.recorder.try_capture(
                    diagnostics::CaptureMeta {
                        epoch: frame.epoch,
                        dsp_epoch,
                        privacy_generation: frame.microphone_generation,
                        frame_sequence: frame.sequence,
                        first_read_started_at_us: frame.timing.first_read_started_at_us,
                        last_read_started_at_us: frame.timing.last_read_started_at_us,
                        read_completed_at_us: frame.timing.read_completed_at_us,
                        successful_reads: frame.timing.successful_reads,
                        alsa_status_monotonic_us: frame.timing.alsa_status_monotonic_us,
                        status_observed_at_us: frame.timing.status_observed_at_us,
                        available_frames: frame.timing.available_frames,
                        delayed_frames: frame.timing.delayed_frames,
                        processing_completed_at_us,
                        aec_queue_delay_ms: delay,
                        aec_internal_alignment_ms: echo.internal_alignment_ms(),
                        vad_score: probability,
                        reference: reference_meta(&timing),
                    },
                    &frame.samples,
                    &clean,
                );
            }
            let from = cost.now();
            channels.data.send(MicrophoneFrame {
                held_back: held_back.take(),
                epoch: frame.epoch,
                dsp_epoch,
                privacy_generation: frame.microphone_generation,
                frame_sequence: frame.sequence,
                read_completed_at_us: frame.timing.read_completed_at_us,
                timing: CaptureTiming {
                    capture_span_us: frame.timing.capture_span_us,
                    first_read_started_at_us: frame.timing.first_read_started_at_us,
                    last_read_started_at_us: frame.timing.last_read_started_at_us,
                    successful_reads: frame.timing.successful_reads,
                    alsa_status_monotonic_us: frame.timing.alsa_status_monotonic_us,
                    status_observed_at_us: frame.timing.status_observed_at_us,
                    available_frames: frame.timing.available_frames,
                    delayed_frames: frame.timing.delayed_frames,
                    processing_completed_at_us,
                    aec_queue_delay_ms: delay,
                    reference: timing,
                },
                probability,
                // What the render explains of this very block, for a
                // coordinator that listens while the lamp speaks. Withheld
                // while the reference is untrusted or the canceller is cold.
                echo: if reference.evidence_trusted() {
                    echo.evidence()
                } else {
                    None
                },
                reference: reference.trust(),
                samples: clean.to_vec(),
                raw,
                linear: words_linear_block,
            })?;
            cost.stage(Stage::Encode, from);
            cost.block();
            if monotonic_us().saturating_sub(last_diagnostic) >= 1_000_000 {
                channels
                    .control
                    .send(WorkerEvent::ReferenceClock { timing })?;
                last_diagnostic = monotonic_us();
            }
            if evidence_due(evidence_skip, evidence_said.0.elapsed()) {
                let counts = echo.evidence_skipped();
                eprintln!(
                    "{}",
                    evidence_line(counts, evidence_said.1, evidence_said.0.elapsed())
                );
                evidence_said = (Instant::now(), counts);
            }
            if evidence_due(vad_linear, vad_said.0.elapsed()) {
                let (since, blocks, linear) = vad_said;
                eprintln!(
                    "lamp-voice: capture: the speech detector read the linear output on {linear} of {blocks} blocks in the last {} s (LAMP_VAD_INPUT={})",
                    since.elapsed().as_secs(),
                    vad_input.value().unwrap_or("")
                );
                vad_said = (Instant::now(), 0, 0);
            }
            if evidence_due(words_linear, words_said.0.elapsed()) {
                let (since, blocks, linear) = words_said;
                eprintln!(
                    "lamp-voice: capture: the stop words were sent the linear output on {linear} of {blocks} blocks in the last {} s (LAMP_STOP_WORDS_SOURCE=linear)",
                    since.elapsed().as_secs()
                );
                words_said = (Instant::now(), 0, 0);
            }
        }
        // A change of trust found while draining reference is not kept
        // waiting for the next capture block.
        report_reference(
            &mut reference,
            channels,
            recording,
            &mut speech,
            &mut dsp_epoch,
            microphone.epoch(),
            privacy,
        )?;
        said(cost.done());
        stall_pass.done();
        pace(
            wait,
            microphone,
            channels,
            link.as_ref(),
            gap,
            primed_at,
            available,
            tick,
        );
    }
}

/// A minute's line from [`crate::stage_cost`], to the journal.
fn said(line: Option<String>) {
    if let Some(line) = line {
        eprintln!("{line}");
    }
}

/// Send what recovery changed: a new DSP epoch for each reseed, with the
/// detector's state started again beside the canceller's, then each status.
fn report_reference(
    reference: &mut ReferenceAssembly,
    channels: &mut WorkerChannels,
    recording: &mut Option<Recording>,
    speech: &mut SpeechProbability,
    dsp_epoch: &mut u64,
    capture_epoch: u64,
    privacy: u64,
) -> Result<()> {
    if reference.take_reseed() {
        *dsp_epoch = dsp_epoch
            .checked_add(1)
            .ok_or_else(|| io::Error::other("DSP epoch exhausted"))?;
        speech.reset();
        channels.control.send(WorkerEvent::CaptureDspReset {
            epoch: capture_epoch,
            dsp_epoch: *dsp_epoch,
            observed_at_us: monotonic_us(),
        })?;
        diagnostic_reset(
            recording,
            ResetReason::DspReset,
            capture_epoch,
            *dsp_epoch,
            reference.timing().playback_epoch,
            privacy,
            None,
        );
    }
    while let Some(status) = reference.take_status() {
        channels
            .control
            .send(WorkerEvent::ReferenceStatus { status })?;
    }
    Ok(())
}

pub fn speaker(
    channels: WorkerChannels,
    controller: BootId,
    worker: BootId,
    directory: &Path,
    device: &str,
    diagnostic_directory: Option<&Path>,
) -> Result<()> {
    if device.is_empty()
        || device.len() > 128
        || device.bytes().any(|b| b == 0 || b.is_ascii_control())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "explicit valid speaker alias required",
        )
        .into());
    }
    speaker_on(
        channels,
        controller,
        worker,
        directory,
        diagnostic_directory,
        |channels| open_speaker(channels, device, controller),
        || reopen_speaker(device, controller),
    )
}

/// The speaker worker over the speaker `open` gives it. The entry point
/// above is the board's; a process-level test hands it a software queue
/// instead and runs this same loop. `reopen` opens the same device again,
/// once, with a new guard (#8269).
pub fn speaker_on(
    mut channels: WorkerChannels,
    controller: BootId,
    worker: BootId,
    directory: &Path,
    diagnostic_directory: Option<&Path>,
    open: impl FnOnce(&mut WorkerChannels) -> Result<Speaker>,
    mut reopen: impl FnMut() -> Result<Speaker>,
) -> Result<()> {
    let mut recording = Recording::start(
        diagnostic_directory,
        controller,
        StreamKind::Render,
        None,
        &mut channels,
    )?;
    let mut speaker = open(&mut channels)?;
    let mut speech = SpeechPlayback::default();
    let mut output = ReferenceOutput {
        stall_keeps_voice: crate::stall_keeps_voice::from_environment(),
        ..ReferenceOutput::default()
    };
    let result = speaker_loop(
        &mut channels,
        &mut speaker,
        worker,
        directory,
        &mut recording,
        &mut speech,
        &mut output,
        &mut reopen,
    );
    let result = ended_at_peer_stop(
        &mut channels,
        &mut speaker,
        &mut recording,
        &mut speech,
        &output,
        result,
    );
    // Physical drop and permanent authority invalidation precede diagnostic finalization.
    let stop = speaker.fault();
    drop(speaker);
    if let Err(error) = &result {
        report_fault(&mut channels, error.as_ref());
    }
    if let Err(error) = &stop {
        report_fault(&mut channels, error.as_ref());
    }
    let reason = if stop.is_err() {
        EndReason::Fault
    } else {
        result.as_ref().copied().unwrap_or(EndReason::Fault)
    };
    // A diagnostic, said only when the speaker ends on a fault (the Mac start's F1): never on a clean
    // stop. After the device is dropped and the fault reported: a stderr write that blocks under load
    // must never keep a faulted speaker sounding (El's read of #7443).
    if result.is_err()
        && let Some(line) = output.times.line()
    {
        eprintln!("{line}");
    }
    let finish = recording.map_or(Ok(()), |r| r.finish(&mut channels, reason));
    result.map(|_| ()).and(stop).and(finish)
}
/// #4332, the other way round: capture took the coordinator's Stop first and
/// closed the reference link while the speaker was in a tick; the speaker's
/// own Stop is queued behind. A clean end, ended as the loop's own Stop ends
/// it: the device stopped, a speech gap reported, the reset recorded (Fifth
/// on #4951). A refused link with no Stop queued, and any other error, are
/// returned as they were.
fn ended_at_peer_stop(
    channels: &mut WorkerChannels,
    speaker: &mut Speaker,
    recording: &mut Option<Recording>,
    speech: &mut SpeechPlayback,
    output: &ReferenceOutput,
    result: Result<EndReason>,
) -> Result<EndReason> {
    let error = match result {
        Err(error)
            if peer_stop::stopped_with_peer(
                channels,
                &mut VecDeque::new(),
                None,
                error.as_ref(),
            ) =>
        {
            error
        }
        result => return result,
    };
    eprintln!(
        "lamp-voice: speaker: capture had gone at the voice's stop ({error}); the speaker ends stopped"
    );
    speaker.stop()?;
    report_speech_reset(channels, speech)?;
    diagnostic_reset(
        recording,
        ResetReason::Stop,
        0,
        0,
        speaker.queued_range().epoch,
        output.privacy.unwrap_or(0),
        speaker.last_discard(),
    );
    Ok(EndReason::Stopped)
}
/// The speaker's clock opened, a busy device waited out first as the
/// microphone's is (#4332): the coordinator is told at the first busy answer,
/// before this worker is ready, so it waits for it that much longer. Nothing
/// is sent to this worker before it is ready, so there is no lease to keep
/// and no control to answer while it waits; a stop ends the coordinator's
/// wait, which kills this process.
fn open_speaker(
    channels: &mut WorkerChannels,
    device: &str,
    controller: BootId,
) -> Result<Speaker> {
    // `--speaker-device bus:speaker1` (a developer's computer): the voice's sound put on the
    // bus for a simulator, by the same speaker; no sound card, so nothing to wait out.
    if crate::bus_speaker::is_bus_device(device) {
        return crate::bus_speaker::open(controller);
    }
    open_alsa_speaker(channels, device, controller)
}

/// The same device opened again, once, nothing waited out: what a speaker
/// gone mid-run tries every 250 ms (#8269). A fresh `Speaker`, so a new
/// guard with no authority until the coordinator's next snapshot.
fn reopen_speaker(device: &str, controller: BootId) -> Result<Speaker> {
    if crate::bus_speaker::is_bus_device(device) {
        return crate::bus_speaker::open(controller);
    }
    reopen_alsa_speaker(device, controller)
}

#[cfg(target_os = "linux")]
fn reopen_alsa_speaker(device: &str, controller: BootId) -> Result<Speaker> {
    Speaker::open_clock(device, controller)
}

#[cfg(not(target_os = "linux"))]
fn reopen_alsa_speaker(device: &str, controller: BootId) -> Result<Speaker> {
    let _ = controller;
    Err(io::Error::other(format!(
        "this build has no sound card: the speaker device {device} is not available, only bus:speaker1 is"
    ))
    .into())
}

#[cfg(not(target_os = "linux"))]
fn open_alsa_speaker(
    _channels: &mut WorkerChannels,
    device: &str,
    _controller: BootId,
) -> Result<Speaker> {
    Err(io::Error::other(format!(
        "this build has no sound card: the speaker device {device} is not available, only bus:speaker1 is"
    ))
    .into())
}

#[cfg(target_os = "linux")]
fn open_alsa_speaker(
    channels: &mut WorkerChannels,
    device: &str,
    controller: BootId,
) -> Result<Speaker> {
    let (speaker, waited) = open_waiting_out_busy(
        || Speaker::open_clock(device, controller),
        lamp_audio::pcm::open_fault,
        || {
            eprintln!(
                "lamp-voice: speaker: the speaker {device} is busy at start; waiting up to {} s for it, as the microphone waits for its own",
                SPEAKER_BUSY_AT_START.as_secs()
            );
            // A lost word costs only the coordinator's longer wait, so the
            // open keeps waiting rather than ending on a socket error.
            if let Err(error) = channels.control.send(WorkerEvent::BusyAtStart) {
                eprintln!(
                    "lamp-voice: speaker: could not tell the coordinator the speaker is busy at start: {error}; still waiting for it"
                );
            }
            Ok(())
        },
        |until| {
            std::thread::sleep(until.saturating_duration_since(Instant::now()));
            Ok(())
        },
        Instant::now,
    )?;
    if let Some(waited) = waited {
        eprintln!(
            "lamp-voice: speaker: the speaker was busy for {:.1} s at start; opened on try {}",
            waited.waited_ms as f64 / 1000.0,
            waited.opened_on_try
        );
    }
    Ok(speaker)
}
struct PendingChunk {
    chunk: SpeakerChunk,
    offset: usize,
}
/// How many passes of the speaker with its clock running are timed (a diagnostic only).
const PASS_ROWS: usize = 64;

/// One timed pass, in microseconds: when it began (from the first timed pass), how long it ran
/// before the write block, in the device write (the sink included), in sending the reference
/// packet, and in all before its sleep.
#[derive(Clone, Copy, Default)]
struct PassRow {
    at_us: u64,
    pre_us: u32,
    write_us: u32,
    send_us: u32,
    work_us: u32,
}

/// What the speaker's first passes with the clock running cost, kept in fixed arrays (no
/// allocation in the loop) and said once, on stderr, when the speaker ends on a fault. A
/// diagnostic: nothing decides on it, nothing goes to the journal or the wire.
struct PassTimes {
    rows: [PassRow; PASS_ROWS],
    len: usize,
    first: Option<Instant>,
    started: Option<Instant>,
    current: PassRow,
    clocked: bool,
}

impl Default for PassTimes {
    fn default() -> Self {
        Self {
            rows: [PassRow::default(); PASS_ROWS],
            len: 0,
            first: None,
            started: None,
            current: PassRow::default(),
            clocked: false,
        }
    }
}

fn micros(duration: Duration) -> u32 {
    u32::try_from(duration.as_micros()).unwrap_or(u32::MAX)
}

impl PassTimes {
    /// A pass begins: the one before is kept if its clock was running and there is room.
    fn begin(&mut self, now: Instant) {
        if self.clocked && self.len < PASS_ROWS {
            self.rows[self.len] = self.current;
            self.len += 1;
        }
        self.started = Some(now);
        self.current = PassRow::default();
        self.clocked = false;
    }

    /// The pass reached its write block with the clock running.
    fn clock_pass(&mut self) {
        let Some(started) = self.started else { return };
        let first = *self.first.get_or_insert(started);
        self.current.at_us = started.duration_since(first).as_micros() as u64;
        self.current.pre_us = micros(started.elapsed());
        self.clocked = true;
    }

    fn add_write(&mut self, spent: Duration) {
        self.current.write_us = self.current.write_us.saturating_add(micros(spent));
    }

    fn add_send(&mut self, spent: Duration) {
        self.current.send_us = self.current.send_us.saturating_add(micros(spent));
    }

    /// The pass's work is done, its sleep is next.
    fn work_done(&mut self) {
        if let Some(started) = self.started {
            self.current.work_us = micros(started.elapsed());
        }
    }

    /// The passes as one line, or none when no pass ran with the clock.
    fn line(&self) -> Option<String> {
        let mut rows = self.rows[..self.len].to_vec();
        if self.clocked && self.len < PASS_ROWS {
            rows.push(self.current);
        }
        if rows.is_empty() {
            return None;
        }
        let said: Vec<String> = rows
            .iter()
            .map(|row| {
                format!(
                    "{}/{}/{}/{}/{}",
                    row.at_us, row.pre_us, row.write_us, row.send_us, row.work_us
                )
            })
            .collect();
        Some(format!(
            "lamp-voice: speaker passes (first {} with the clock running; us: began/before the write/in the device write/in sending the reference/work before the sleep): {}",
            rows.len(),
            said.join(" ")
        ))
    }
}

#[derive(Default)]
struct ReferenceOutput {
    times: PassTimes,
    sequence: u64,
    privacy: Option<u64>,
    primed_at: Option<u64>,
    prime_last_write: Option<Written>,
    prime_barrier: PrimeBarrier,
    /// `LAMP_VOICE_STALL_KEEPS_VOICE=on` (#9069): a later epoch's missed
    /// barrier primes once more instead of faulting.
    stall_keeps_voice: bool,
    /// Primes again since a clock last started; kept across `reset`.
    primed_again: u32,
}
impl ReferenceOutput {
    /// Whether a missed barrier of `epoch` is primed once more (#9069): with the switch, for a
    /// later epoch, at most [`crate::stall_keeps_voice::REPRIMES`] times before a clock starts.
    fn prime_again(&mut self, epoch: u64) -> bool {
        if !self.stall_keeps_voice
            || epoch < 2
            || self.primed_again >= crate::stall_keeps_voice::REPRIMES
        {
            return false;
        }
        self.primed_again += 1;
        true
    }
    fn reset(&mut self) {
        self.sequence = 0;
        self.primed_at = None;
        self.prime_last_write = None;
        self.prime_barrier.reset();
    }
    fn fault(&self, speaker: &Speaker, reason: ReferenceFaultKind) -> ReferenceFault {
        let range = speaker.queued_range();
        ReferenceFault {
            reason,
            at_us: monotonic_us(),
            expected_sequence: self.sequence.saturating_add(1),
            received_sequence: None,
            received_first_sample: None,
            timing: ReferenceTiming {
                playback_epoch: range.epoch,
                accepted_through: range.accepted_through,
                queue_observed_at_us: speaker.last_poll().map_or(0, |s| s.observed_at_us),
                queued_frames: speaker.last_poll().map_or(0, |s| s.queued_frames),
                ..ReferenceTiming::default()
            },
        }
    }
    fn prime(
        &mut self,
        speaker: &mut Speaker,
        link: &mut ReferenceChannels,
        recording: &mut Option<Recording>,
    ) -> Result<()> {
        if self.prime_barrier.is_waiting() || speaker.clock_started() {
            return Ok(());
        }
        let token = speaker.zero_authority()?;
        if Some(token.microphone_generation()) != self.privacy {
            return Err(self
                .fault(speaker, ReferenceFaultKind::PrivacyMismatch)
                .into());
        }
        if self.primed_at.is_none() && speaker.queued_range().epoch == 1 {
            diagnostic_reset(
                recording,
                ResetReason::Start,
                0,
                0,
                1,
                token.microphone_generation(),
                None,
            );
        }
        self.primed_at.get_or_insert_with(monotonic_us);
        let remaining =
            PRIME_FRAMES.saturating_sub(speaker.queued_range().accepted_through as usize);
        if remaining > 0 {
            let written = speaker.try_write_silence(token, remaining.min(RENDER_SAMPLES))?;
            if written.frames > 0 {
                if let Some(recording) = recording {
                    let meta = recording.render(written, None, None);
                    let _ = recording.recorder.try_silence(
                        meta,
                        diagnostics::SilenceKind::Prime,
                        written.frames as u16,
                    );
                }
                self.prime_last_write = Some(written);
            }
        }
        if speaker.queued_range().accepted_through == PRIME_FRAMES as u64 {
            let last = self
                .prime_last_write
                .ok_or_else(|| self.fault(speaker, ReferenceFaultKind::InvalidPrime))?;
            if last.queued_frames != PRIME_FRAMES as i64 {
                return Err(self.fault(speaker, ReferenceFaultKind::InvalidPrime).into());
            }
            let prime = ClockPrimed {
                playback_epoch: speaker.queued_range().epoch,
                privacy_generation: token.microphone_generation(),
                accepted_zero_frames: PRIME_FRAMES,
                accepted_at_us: last.completed_at_us,
                queue_observed_at_us: last.queue_observed_at_us,
                queued_frames: last.queued_frames as usize,
                discarded: speaker.last_discard(),
            };
            link.control.send(ReferenceControl::ClockPrimed { prime })?;
            let began_at = self
                .primed_at
                .ok_or_else(|| self.fault(speaker, ReferenceFaultKind::InvalidPrime))?;
            self.prime_barrier
                .sent(prime, began_at)
                .map_err(|reason| self.fault(speaker, reason))?;
        }
        Ok(())
    }
    fn send(
        &mut self,
        link: &mut ReferenceChannels,
        written: Written,
        payload: RenderPayload,
    ) -> Result<()> {
        let sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| io::Error::other("render sequence exhausted"))?;
        link.data.send(RenderReference {
            playback_epoch: written.first_sample.epoch,
            privacy_generation: self
                .privacy
                .ok_or_else(|| io::Error::other("missing reference privacy"))?,
            sequence,
            first_sample: written.first_sample.frame,
            accepted_at_us: written.completed_at_us,
            queue_observed_at_us: written.queue_observed_at_us,
            queued_frames: written.queued_frames as usize,
            payload,
        })?;
        self.sequence = sequence;
        Ok(())
    }
}

/// Takes the next speech chunk off the data socket when none is pending: validated, its authority
/// installed, and it becomes the pending chunk. Once at the top of a pass, and again before each
/// further block a software queue's pass writes, so that a block of speech already waiting is
/// written and never a block of silence in its place.
#[allow(clippy::too_many_arguments)]
fn receive_chunk(
    channels: &mut WorkerChannels,
    speaker: &mut Speaker,
    output: &mut ReferenceOutput,
    speech: &mut SpeechPlayback,
    recording: &mut Option<Recording>,
    pending: &mut Option<PendingChunk>,
    last_sequence: &mut u64,
    flush_count: &mut u64,
    // The revision floor after a gone speaker (#8269), and the newest seen.
    (floor, seen_revision): (u64, &mut u64),
) -> Result<()> {
    if pending.is_none()
        && let Some(chunk) = channels.data.receive::<SpeakerChunk>()?
    {
        if chunk.samples.is_empty()
            || chunk.samples.len() > RENDER_SAMPLES
            || chunk.chunk_sequence <= *last_sequence
            || (chunk.end_of_speech && chunk.samples.len() != RENDER_SAMPLES)
        {
            return Err(io::Error::other("invalid speaker chunk size/sequence/final block").into());
        }
        *last_sequence = chunk.chunk_sequence;
        *seen_revision = (*seen_revision).max(chunk.snapshot.revision());
        // Speech sent under the authority a gone speaker had (#8269) is
        // refused, never written by the fresh one.
        if chunk.snapshot.revision() <= floor {
            channels.control.send(WorkerEvent::PlaybackRejected {
                turn: chunk.permit.owner().turn(),
                sequence: chunk.chunk_sequence,
                reason: SPEAKER_WENT.to_owned(),
                lapsed: true,
            })?;
            return Ok(());
        }
        match speaker.install(chunk.snapshot) {
            Ok(()) => supersede_speech(
                channels,
                speaker,
                speech,
                chunk.snapshot,
                output.privacy,
                *flush_count,
            )?,
            Err(error) if old_interaction_error(error.as_ref()) => {}
            // Installed before the check underran (#3697); reset below.
            Err(error) if underran(error.as_ref()) => underrun(
                channels,
                speaker,
                output,
                flush_count,
                speech.unfinished_owner(),
                speech,
                pending,
                recording,
            )?,
            Err(error) => return Err(error),
        }
        if report_discard(channels, speaker, output, flush_count, recording)? {
            report_speech_reset(channels, speech)?;
        }
        *pending = Some(PendingChunk { chunk, offset: 0 });
    }
    Ok(())
}

// `speech` and `output` are the caller's, so that an end at the voice's
// Stop found through a refused reference link (#4332) reports and records
// its reset as the loop's own Stop does.
#[allow(clippy::too_many_arguments)]
fn speaker_loop(
    channels: &mut WorkerChannels,
    speaker: &mut Speaker,
    worker: BootId,
    directory: &Path,
    recording: &mut Option<Recording>,
    speech: &mut SpeechPlayback,
    output: &mut ReferenceOutput,
    reopen: &mut dyn FnMut() -> Result<Speaker>,
) -> Result<EndReason> {
    let mut state = SpeakerState {
        link: None,
        pending: None,
        last_sequence: 0,
        flush_count: speaker.flush_count(),
        lapsed_since: None,
        seen_revision: 0,
        floor_revision: 0,
        ending: false,
    };
    channels.control.send(WorkerEvent::Ready)?;
    // With LAMP_STALLS=on, a pass or an overrun wait of 50 ms or more is
    // recorded with what held it (#1178).
    let mut stalls = crate::stalls::Stalls::from_environment("speaker");
    loop {
        let result = speaker_passes(
            channels,
            speaker,
            worker,
            directory,
            recording,
            speech,
            output,
            &mut state,
            &mut stalls,
        );
        // #8269: the device went mid-run. Not the end of the voice: the
        // speaker waits for it and goes on with a fresh one, unless the
        // error came in a Stop or a privacy close, which end the run as
        // they did.
        let gone = match &result {
            Err(error) if !state.ending => speaker_gone(error.as_ref()),
            _ => None,
        };
        let Some(errno) = gone else {
            return result;
        };
        if let Some(end) = wait_for_speaker(
            channels,
            speaker,
            worker,
            directory,
            recording,
            speech,
            output,
            &mut state,
            &mut stalls,
            reopen,
            errno,
        )? {
            return Ok(end);
        }
    }
}

/// What the speaker's passes keep across a device gone mid-run (#8269): the
/// reference link, the chunk waiting, the chunk sequence, the discards
/// reported, a lapse, and the authority revisions.
struct SpeakerState {
    link: Option<ReferenceChannels>,
    pending: Option<PendingChunk>,
    last_sequence: u64,
    flush_count: u64,
    // Since when the authority has been lapsed, the speaker silent (#1178).
    lapsed_since: Option<u64>,
    /// The newest authority revision the worker has been sent.
    seen_revision: u64,
    /// A fresh speaker after a gone one takes only a snapshot newer than
    /// every one the gone speaker was sent: its guard is new, never the
    /// old one's authority (#8269).
    floor_revision: u64,
    /// A Stop or a privacy close is being carried out: a device error then
    /// ends the run as it did.
    ending: bool,
}

/// The errno of a speaker error that is its device gone mid-run (#8269):
/// ALSA's ENODEV, EBADFD or ESTRPIPE, from the call that found it or from
/// the discard of the gone device.
fn speaker_gone(error: &(dyn std::error::Error + Send + Sync + 'static)) -> Option<i32> {
    error
        .downcast_ref::<lamp_audio::pcm::PcmError>()
        .map(|error| error.errno())
        .filter(|errno| gone_errno(*errno))
}

/// A try to open a gone speaker again that found it not back yet: still
/// gone, not yet named again (ENOENT) or taken for a moment as it comes
/// back (EBUSY). Anything else ends the wait and the run.
fn speaker_not_back(error: &(dyn std::error::Error + Send + Sync + 'static)) -> bool {
    use lamp_audio::device::errno;
    error
        .downcast_ref::<lamp_audio::pcm::PcmError>()
        .is_some_and(|error| {
            gone_errno(error.errno()) || matches!(error.errno(), errno::NOENT | errno::BUSY)
        })
}

/// #8269: the speaker's device went mid-run. Its guard is latched and stays
/// so; what it had queued is dropped and reported as a discard is, and the
/// chunk waiting is refused, so the answer it was saying is cut and nothing
/// of it is written again. The capture side is told the speaker went, and
/// keeps its microphone closed until the new clock starts. The device is
/// tried again every 250 ms for up to 10 s (`GONE_AT_START`); when it opens,
/// a fresh speaker with a new guard takes the old one's place, and takes
/// only a snapshot newer than any the old one was sent: the coordinator's
/// next. Meanwhile the coordinator's control is read: a Stop or a mute ends
/// the wait, and chunks that come are refused. Nothing is spoken. Past the
/// bound the run ends as before. Returns how the run ended, or `None` to go
/// on.
#[allow(clippy::too_many_arguments)]
fn wait_for_speaker(
    channels: &mut WorkerChannels,
    speaker: &mut Speaker,
    worker: BootId,
    directory: &Path,
    recording: &mut Option<Recording>,
    speech: &mut SpeechPlayback,
    output: &mut ReferenceOutput,
    state: &mut SpeakerState,
    stalls: &mut crate::stalls::Stalls,
    reopen: &mut dyn FnMut() -> Result<Speaker>,
    errno: i32,
) -> Result<Option<EndReason>> {
    let mut wait = GoneMidRun::began("speaker", "the speaker", Instant::now());
    eprintln!("{}", wait.went(Some(errno)));
    let epoch = speaker.queued_range().epoch;
    speaker.drop_gone()?;
    if report_discard(channels, speaker, output, &mut state.flush_count, recording)? {
        report_speech_reset(channels, speech)?;
    }
    if let Some(partial) = state.pending.take() {
        channels.control.send(WorkerEvent::PlaybackRejected {
            turn: partial.chunk.permit.owner().turn(),
            sequence: partial.chunk.chunk_sequence,
            reason: SPEAKER_WENT.to_owned(),
            lapsed: true,
        })?;
    }
    state.floor_revision = state.seen_revision;
    state.lapsed_since = None;
    if let Some(link) = state.link.as_mut() {
        link.control.send(ReferenceControl::SpeakerGone {
            playback_epoch: epoch,
            observed_at_us: monotonic_us(),
        })?;
    }
    loop {
        let tick = Instant::now();
        let stall_pass = stalls.begin();
        for index in 0..=HELD_UP_CONTROL {
            let Some(control) = channels.control.receive_renewed(Control::is_renewal)? else {
                break;
            };
            if index == HELD_UP_CONTROL {
                return Err(io::Error::other("speaker control tick bound").into());
            }
            match control {
                Control::Authority { snapshot } => {
                    // Issued after the device went: the fresh speaker may
                    // take the next one, never one the gone speaker had.
                    state.seen_revision = state.seen_revision.max(snapshot.revision());
                    if let Some(recording) = recording {
                        recording.observe_privacy(snapshot);
                    }
                    if output.privacy.is_some()
                        && snapshot.microphone_permission() != Permission::Allowed
                    {
                        eprintln!(
                            "lamp-voice: speaker: the microphones closed while the speaker was waited for; the speaker ends closed"
                        );
                        report_speech_reset(channels, speech)?;
                        if let Some(link) = state.link.as_mut() {
                            link.notify_stopped_after_local_close(speaker.queued_range().epoch);
                        }
                        return Ok(Some(EndReason::PrivacyClosed));
                    }
                }
                Control::ConnectReference { peer } => {
                    if state.link.is_some() {
                        return Err(io::Error::other("reference peer already bound").into());
                    }
                    state.link = Some(ReferenceChannels::bind(directory, "speaker", worker, peer)?);
                }
                Control::Stop => {
                    report_speech_reset(channels, speech)?;
                    diagnostic_reset(
                        recording,
                        ResetReason::Stop,
                        0,
                        0,
                        speaker.queued_range().epoch,
                        output.privacy.unwrap_or(0),
                        speaker.last_discard(),
                    );
                    if let Some(link) = state.link.as_mut() {
                        link.notify_stopped_after_local_close(speaker.queued_range().epoch);
                    }
                    return Ok(Some(EndReason::Stopped));
                }
                Control::StartCapture
                | Control::ProviderOutputCapacity { .. }
                | Control::NameGrant { .. }
                | Control::CheckLink
                | Control::AirSaid { .. }
                | Control::RingHold { .. } => {
                    return Err(io::Error::other("invalid speaker command").into());
                }
            }
        }
        // Speech sent meanwhile is refused, never kept for the new speaker.
        for _ in 0..MAX_CONTROL {
            let Some(chunk) = channels.data.receive::<SpeakerChunk>()? else {
                break;
            };
            if chunk.chunk_sequence <= state.last_sequence {
                return Err(
                    io::Error::other("invalid speaker chunk size/sequence/final block").into(),
                );
            }
            state.last_sequence = chunk.chunk_sequence;
            channels.control.send(WorkerEvent::PlaybackRejected {
                turn: chunk.permit.owner().turn(),
                sequence: chunk.chunk_sequence,
                reason: SPEAKER_WENT.to_owned(),
                lapsed: true,
            })?;
        }
        let now = Instant::now();
        if wait.over(now) {
            let said = wait.not_back();
            eprintln!("{said}");
            return Err(io::Error::other(said).into());
        }
        if wait.due(now) {
            wait.tried(now);
            match reopen() {
                Ok(mut fresh) => {
                    fresh.follow(speaker)?;
                    // The gone speaker goes here; its guard went with it.
                    *speaker = fresh;
                    output.reset();
                    eprintln!("{}", wait.back(Instant::now()));
                    return Ok(None);
                }
                Err(error) if speaker_not_back(error.as_ref()) => {}
                Err(error) => return Err(error),
            }
        }
        stall_pass.done();
        finish_tick(tick);
    }
}

/// Why speech is refused while the speaker's device is gone (#8269).
const SPEAKER_WENT: &str = "the speaker went mid-run";

/// The speaker's passes, until one ends the loop or fails.
#[allow(clippy::too_many_arguments)]
fn speaker_passes(
    channels: &mut WorkerChannels,
    speaker: &mut Speaker,
    worker: BootId,
    directory: &Path,
    recording: &mut Option<Recording>,
    speech: &mut SpeechPlayback,
    output: &mut ReferenceOutput,
    state: &mut SpeakerState,
    stalls: &mut crate::stalls::Stalls,
) -> Result<EndReason> {
    let SpeakerState {
        link,
        pending,
        last_sequence,
        flush_count,
        lapsed_since,
        seen_revision,
        floor_revision,
        ending,
    } = state;
    let floor = *floor_revision;
    let mut last_tick = Instant::now();
    'tick: loop {
        let tick = Instant::now();
        output.times.begin(tick);
        let stall_pass = stalls.begin();
        let previous = std::mem::replace(&mut last_tick, tick);
        for index in 0..=HELD_UP_CONTROL {
            let Some(control) = channels.control.receive_renewed(Control::is_renewal)? else {
                break;
            };
            if index == control_bound(tick, previous) {
                return Err(io::Error::other("speaker control tick bound").into());
            }
            match control {
                Control::Authority { snapshot } => {
                    *seen_revision = (*seen_revision).max(snapshot.revision());
                    // A fresh speaker after a gone one (#8269) takes only
                    // the coordinator's next snapshot, never one the gone
                    // speaker was sent.
                    if snapshot.revision() <= floor {
                        continue;
                    }
                    if let Err(error) = speaker.install(snapshot) {
                        if underran(error.as_ref()) {
                            // Installed before the check underran (#3697).
                            underrun(
                                channels,
                                speaker,
                                output,
                                flush_count,
                                speech.unfinished_owner(),
                                speech,
                                pending,
                                recording,
                            )?;
                        } else if error
                            .downcast_ref::<InteractionError>()
                            .is_some_and(|reason| rejected_old_state(*reason))
                        {
                            continue;
                        } else if snapshot.microphone_permission() == Permission::Allowed
                            || error.downcast_ref::<InteractionError>()
                                != Some(&InteractionError::PrivacyClosed)
                        {
                            return Err(error);
                        }
                    }
                    if let Some(recording) = recording {
                        recording.observe_privacy(snapshot);
                    }
                    if output.privacy.is_some()
                        && snapshot.microphone_permission() != Permission::Allowed
                    {
                        // install may already have dropped queued PCM. Preserve
                        // that original discarded range instead of replacing it
                        // with a second empty drop before its diagnostic receipt.
                        *ending = true;
                        if speaker.flush_count() == *flush_count {
                            speaker.stop()?;
                        }
                        report_speech_reset(channels, speech)?;
                        diagnostic_reset(
                            recording,
                            ResetReason::PrivacyChange,
                            0,
                            0,
                            speaker.queued_range().epoch,
                            snapshot.microphone_generation(),
                            speaker.last_discard(),
                        );
                        if let Some(link) = link.as_mut() {
                            link.notify_stopped_after_local_close(speaker.queued_range().epoch);
                        }
                        return Ok(EndReason::PrivacyClosed);
                    }
                    supersede_speech(
                        channels,
                        speaker,
                        speech,
                        snapshot,
                        output.privacy,
                        *flush_count,
                    )?;
                }
                Control::ConnectReference { peer } => {
                    if link.is_some() {
                        return Err(io::Error::other("reference peer already bound").into());
                    }
                    *link = Some(ReferenceChannels::bind(directory, "speaker", worker, peer)?);
                }
                Control::Stop => {
                    *ending = true;
                    speaker.stop()?;
                    report_speech_reset(channels, speech)?;
                    diagnostic_reset(
                        recording,
                        ResetReason::Stop,
                        0,
                        0,
                        speaker.queued_range().epoch,
                        output.privacy.unwrap_or(0),
                        speaker.last_discard(),
                    );
                    if let Some(link) = link.as_mut() {
                        link.notify_stopped_after_local_close(speaker.queued_range().epoch);
                    }
                    return Ok(EndReason::Stopped);
                }
                Control::StartCapture
                | Control::ProviderOutputCapacity { .. }
                | Control::NameGrant { .. }
                | Control::CheckLink
                | Control::AirSaid { .. }
                | Control::RingHold { .. } => {
                    return Err(io::Error::other("invalid speaker command").into());
                }
            }
        }
        // #1178: held up past its lease (on lamp-4ace at midnight, the log
        // sync loading the eMMC; a turn's lease is 100 ms) with nothing
        // fresher queued, the authority has lapsed. That costs a gap, never
        // the voice, as the provider workers skip a lapsed snapshot: the
        // device stops, its reset is reported as after any discard, and
        // nothing is written or primed until a fresh authority is installed
        // above; then the clock is primed again, as after any reset.
        if speaker.authority_lapsed() {
            lapse(
                channels,
                speaker,
                output,
                flush_count,
                speech,
                pending,
                recording,
                lapsed_since,
            )?;
            stall_pass.done();
            finish_tick(tick);
            continue;
        }
        if let Some(since) = lapsed_since.take() {
            eprintln!(
                "lamp-voice speaker: a fresh authority after {} ms silent; going on",
                monotonic_us().saturating_sub(since) / 1_000
            );
        }
        // It may lapse during the tick too; the device has then stopped.
        match speaker.maintain() {
            Ok(()) => {}
            Err(error) if underran(error.as_ref()) => {
                underrun(
                    channels,
                    speaker,
                    output,
                    flush_count,
                    speech.unfinished_owner(),
                    speech,
                    pending,
                    recording,
                )?;
                stall_pass.done();
                finish_tick(tick);
                continue 'tick;
            }
            Err(error) if lapsed(error.as_ref()) => {
                lapse(
                    channels,
                    speaker,
                    output,
                    flush_count,
                    speech,
                    pending,
                    recording,
                    lapsed_since,
                )?;
                stall_pass.done();
                finish_tick(tick);
                continue 'tick;
            }
            Err(error) => return Err(error),
        }
        if report_discard(channels, speaker, output, flush_count, recording)? {
            report_speech_reset(channels, speech)?;
        }
        if let Some(tail) = speaker.take_retired_tail()? {
            channels.control.send(WorkerEvent::CancelledTailRetired {
                owner: tail.owner,
                superseded_by: tail.superseded_by,
                first_sample: tail.first_sample,
                end_sample: tail.end_sample,
                queued_frames: tail.queued_frames,
                speech_frames: tail.speech_frames,
                started_at_us: tail.started_at_us,
                observed_at_us: speaker
                    .last_poll()
                    .ok_or_else(|| {
                        io::Error::other("tail retirement requires a device observation")
                    })?
                    .observed_at_us,
            })?;
        }
        // A hard deadline can expire while collecting the retirement receipt.
        if report_discard(channels, speaker, output, flush_count, recording)? {
            report_speech_reset(channels, speech)?;
        }
        let Some(link) = link.as_mut() else {
            stall_pass.done();
            finish_tick(tick);
            continue;
        };
        if !link.connect_step()? {
            stall_pass.done();
            finish_tick(tick);
            continue;
        }
        for index in 0..=MAX_CONTROL {
            let Some(control) = link.receive_control()? else {
                break;
            };
            if index == MAX_CONTROL {
                return Err(io::Error::other("speaker reference control tick bound").into());
            }
            match control {
                ReferenceControl::CapturePrepared { privacy_generation }
                    if output.privacy.is_none() =>
                {
                    output.privacy = Some(privacy_generation);
                }
                ReferenceControl::ReferencePrimed { prepared } => {
                    // The capture side's answer to a prime the speaker reset
                    // before it came (a lapse during the handshake, #1178):
                    // that epoch is gone, and its late answer starts nothing.
                    // Taken, it ended the worker (`InvalidStart`; Ten on #1214).
                    if prepared.playback_epoch < speaker.queued_range().epoch {
                        eprintln!(
                            "lamp-voice speaker: a late prime of epoch {} from before a reset is dropped",
                            prepared.playback_epoch
                        );
                        continue;
                    }
                    let token = match speaker.zero_authority() {
                        Ok(token) => token,
                        Err(error) if lapsed(error.as_ref()) => {
                            lapse(
                                channels,
                                speaker,
                                output,
                                flush_count,
                                speech,
                                pending,
                                recording,
                                lapsed_since,
                            )?;
                            stall_pass.done();
                            finish_tick(tick);
                            continue 'tick;
                        }
                        Err(error) => return Err(error),
                    };
                    let playback_epoch = match output.prime_barrier.acknowledge(
                        prepared,
                        speaker.queued_range(),
                        token.microphone_generation(),
                        monotonic_us(),
                    ) {
                        Ok(epoch) => epoch,
                        // Its answer came past the barrier: as the check
                        // below finds it, with the switch primed once more.
                        Err(ReferenceFaultKind::BarrierTimeout)
                            if output.prime_again(speaker.queued_range().epoch) =>
                        {
                            prime_again(channels, speaker, output, flush_count, speech, recording)?;
                            stall_pass.done();
                            finish_tick(tick);
                            continue 'tick;
                        }
                        Err(reason) => return Err(output.fault(speaker, reason).into()),
                    };
                    // A host bound on the method call, not exact DAC start.
                    // Failed/expired starts return before any success receipt.
                    let start_requested_at_us = monotonic_us();
                    let started_at_us = match speaker.start_clock(token) {
                        Ok(at) => at,
                        Err(error) if lapsed(error.as_ref()) => {
                            lapse(
                                channels,
                                speaker,
                                output,
                                flush_count,
                                speech,
                                pending,
                                recording,
                                lapsed_since,
                            )?;
                            stall_pass.done();
                            finish_tick(tick);
                            continue 'tick;
                        }
                        Err(error) => return Err(error),
                    };
                    output.primed_at = None;
                    output.primed_again = 0;
                    link.control.send(ReferenceControl::ClockStarted {
                        playback_epoch,
                        start_requested_at_us,
                        started_at_us,
                    })?;
                }
                _ => {
                    return Err(output
                        .fault(speaker, ReferenceFaultKind::InvalidStart)
                        .into());
                }
            }
        }
        if output.primed_at.is_some_and(|at| {
            monotonic_us().saturating_sub(at) >= barrier_us(speaker.queued_range().epoch)
        }) {
            // With LAMP_VOICE_STALL_KEEPS_VOICE=on (#9069), a later epoch's
            // prime capture did not answer, as when it is held up after a
            // cut, is primed once more on the next epoch; a second miss
            // before a clock starts is the fault below.
            if output.prime_again(speaker.queued_range().epoch) {
                prime_again(channels, speaker, output, flush_count, speech, recording)?;
                stall_pass.done();
                finish_tick(tick);
                continue 'tick;
            }
            return Err(output
                .fault(speaker, ReferenceFaultKind::BarrierTimeout)
                .into());
        }
        // A fresh speaker after a gone one (#8269) primes once the
        // coordinator's next snapshot is installed in its new guard.
        if output.privacy.is_some() && !speaker.clock_started() && speaker.has_authority() {
            match output.prime(speaker, link, recording) {
                Ok(()) => {}
                Err(error) if underran(error.as_ref()) => {
                    underrun(
                        channels,
                        speaker,
                        output,
                        flush_count,
                        speech.unfinished_owner(),
                        speech,
                        pending,
                        recording,
                    )?;
                    stall_pass.done();
                    finish_tick(tick);
                    continue 'tick;
                }
                Err(error) if lapsed(error.as_ref()) => {
                    lapse(
                        channels,
                        speaker,
                        output,
                        flush_count,
                        speech,
                        pending,
                        recording,
                        lapsed_since,
                    )?;
                    stall_pass.done();
                    finish_tick(tick);
                    continue 'tick;
                }
                Err(error) => return Err(error),
            }
        }
        if !speaker.clock_started() {
            stall_pass.done();
            finish_tick(tick);
            continue;
        }
        report_speech_drained(channels, speaker, speech)?;
        if let Some(final_write) = speech.take_retired(speaker.queued_range()) {
            channels.control.send(WorkerEvent::SpeechRetired {
                owner: final_write.owner,
                sequence: final_write.sequence,
                final_sample: final_write.cursor,
                observed_at_us: speaker
                    .last_poll()
                    .map_or_else(monotonic_us, |s| s.observed_at_us),
            })?;
        }
        receive_chunk(
            channels,
            speaker,
            output,
            speech,
            recording,
            pending,
            last_sequence,
            flush_count,
            (floor, &mut *seen_revision),
        )?;
        // Aim for 10..20 ms (a software queue: 20..30 ms, `write_ahead_frames`). Provider pacing must not stop the physical clock:
        // accept real zero-only PCM if speech is unavailable, and report that
        // delivery gap without consuming or completing any missing speech.
        // A pass writes again while the queue is below its target, at most `blocks_per_pass` blocks
        // (a software queue: two; ALSA: exactly one, as ever), each time reading the queue anew: on
        // a macOS runner a 2 ms sleep comes back after ~10 ms (C5b-1c), so a pass that writes one
        // block cannot keep a queue draining 24 frames a millisecond.
        for block in 0..speaker.blocks_per_pass() {
            if block > 0 {
                receive_chunk(
                    channels,
                    speaker,
                    output,
                    speech,
                    recording,
                    pending,
                    last_sequence,
                    flush_count,
                    (floor, &mut *seen_revision),
                )?;
            }
            let writable_block = speaker.last_poll().is_some_and(|status| {
                status.tracked_authorized_frames <= speaker.write_ahead_frames()
            });
            if speaker.clock_started() && writable_block {
                if block == 0 {
                    output.times.clock_pass();
                }
                let mut wrote_speech = false;
                if let Some(partial) = pending.as_mut() {
                    // Read before this write's reset report clears it (#3697).
                    let speaking = speech
                        .unfinished_owner()
                        .or((partial.offset > 0).then(|| partial.chunk.permit.owner()));
                    let write_started = Instant::now();
                    let result = speaker.try_write(
                        partial.chunk.permit,
                        &partial.chunk.samples[partial.offset..],
                    );
                    output.times.add_write(write_started.elapsed());
                    // Record actual acceptance under its original epoch even if the
                    // post-write permission check already dropped it. The following
                    // reset receipt marks that tail; it never reaches new-epoch AEC.
                    if let Ok(written) = &result
                        && written.frames > 0
                        && let Some(recording) = recording
                    {
                        let end = partial
                            .offset
                            .checked_add(written.frames)
                            .filter(|end| *end <= partial.chunk.samples.len())
                            .ok_or_else(|| {
                                io::Error::other("invalid diagnostic accepted speaker count")
                            })?;
                        let meta = recording.render(
                            *written,
                            Some(partial.chunk.permit.owner()),
                            Some(partial.chunk.chunk_sequence),
                        );
                        let _ = recording
                            .recorder
                            .try_render(meta, &partial.chunk.samples[partial.offset..end]);
                    }
                    if report_discard(channels, speaker, output, flush_count, recording)? {
                        report_speech_reset(channels, speech)?;
                    }
                    match result {
                        Ok(written) => {
                            if !accepted_write_survived(
                                written.first_sample,
                                written.end_sample,
                                speaker.queued_range(),
                                written.frames,
                            )? {
                                // Receipt first; the dropped tail is never new-epoch render.
                                *pending = None;
                                stall_pass.done();
                                finish_tick(tick);
                                continue 'tick;
                            }
                            if written.frames > 0 {
                                wrote_speech = true;
                                let end = partial
                                    .offset
                                    .checked_add(written.frames)
                                    .filter(|end| *end <= partial.chunk.samples.len())
                                    .ok_or_else(|| {
                                        io::Error::other("invalid accepted speaker count")
                                    })?;
                                let owner = partial.chunk.permit.owner();
                                let send_started = Instant::now();
                                output.send(
                                    link,
                                    written,
                                    RenderPayload::Speech {
                                        owner,
                                        samples: partial.chunk.samples[partial.offset..end]
                                            .to_vec(),
                                    },
                                )?;
                                output.times.add_send(send_started.elapsed());
                                partial.offset = end;
                                if let Some(gap) = speech.speech_accepted(
                                    owner,
                                    partial.chunk.chunk_sequence,
                                    written.first_sample,
                                    written.end_sample,
                                    written.completed_at_us,
                                    partial.chunk.end_of_speech
                                        && partial.offset == partial.chunk.samples.len(),
                                )? {
                                    channels.control.send(gap)?;
                                }
                                channels.control.send(WorkerEvent::Playback {
                                    owner,
                                    first_sample: written.first_sample,
                                    end_sample: written.end_sample,
                                    queue_observed_at_us: written.queue_observed_at_us,
                                    turn: owner.turn(),
                                    sequence: partial.chunk.chunk_sequence,
                                    queued_frames: written.queued_frames as usize,
                                    accepted_frames: written.frames,
                                    observed_at_us: written.completed_at_us,
                                })?;
                                if partial.offset == partial.chunk.samples.len() {
                                    *pending = None;
                                }
                            }
                        }
                        Err(error) if old_interaction_error(error.as_ref()) => {
                            channels.control.send(WorkerEvent::PlaybackRejected {
                                turn: partial.chunk.permit.owner().turn(),
                                sequence: partial.chunk.chunk_sequence,
                                reason: error.to_string(),
                                lapsed: lapsed(error.as_ref()),
                            })?;
                            *pending = None;
                        }
                        Err(error) if underran(error.as_ref()) => {
                            underrun(
                                channels,
                                speaker,
                                output,
                                flush_count,
                                speaking,
                                speech,
                                pending,
                                recording,
                            )?;
                            stall_pass.done();
                            finish_tick(tick);
                            continue 'tick;
                        }
                        Err(error) => return Err(error),
                    }
                }
                // A stale independently queued packet is rejected above without
                // sacrificing this tick's zero reference. A valid successor waits
                // while the immutable old tail retires; it cannot extend that tail.
                if speaker.clock_started()
                    && !wrote_speech
                    && (pending.is_none() || speaker.is_retiring_tail())
                {
                    let write_started = Instant::now();
                    let silence = speaker
                        .zero_authority()
                        .and_then(|token| speaker.try_write_silence(token, RENDER_SAMPLES));
                    output.times.add_write(write_started.elapsed());
                    let written = match silence {
                        Ok(written) => written,
                        Err(error) if underran(error.as_ref()) => {
                            underrun(
                                channels,
                                speaker,
                                output,
                                flush_count,
                                speech.unfinished_owner(),
                                speech,
                                pending,
                                recording,
                            )?;
                            stall_pass.done();
                            finish_tick(tick);
                            continue 'tick;
                        }
                        Err(error) if lapsed(error.as_ref()) => {
                            lapse(
                                channels,
                                speaker,
                                output,
                                flush_count,
                                speech,
                                pending,
                                recording,
                                lapsed_since,
                            )?;
                            stall_pass.done();
                            finish_tick(tick);
                            continue 'tick;
                        }
                        Err(error) => return Err(error),
                    };
                    if written.frames > 0 {
                        if let Some(recording) = recording {
                            let meta = recording.render(written, None, None);
                            let _ = recording.recorder.try_silence(
                                meta,
                                if speech.unfinished_owner().is_some() {
                                    diagnostics::SilenceKind::SpeechGap
                                } else {
                                    diagnostics::SilenceKind::Idle
                                },
                                written.frames as u16,
                            );
                        }
                        if !accepted_write_survived(
                            written.first_sample,
                            written.end_sample,
                            speaker.queued_range(),
                            written.frames,
                        )? {
                            return Err(output
                                .fault(speaker, ReferenceFaultKind::ClockStopped)
                                .into());
                        }
                        let send_started = Instant::now();
                        output.send(
                            link,
                            written,
                            RenderPayload::Silence {
                                frames: written.frames as u16,
                            },
                        )?;
                        output.times.add_send(send_started.elapsed());
                        if let Some(gap) = speech.zeros_accepted(
                            written.first_sample,
                            written.end_sample,
                            written.completed_at_us,
                        )? {
                            channels.control.send(gap)?;
                        }
                    }
                }
            } else {
                break;
            }
        }
        output.times.work_done();
        stall_pass.done();
        finish_tick(tick);
    }
}

fn report_speech_drained(
    channels: &mut WorkerChannels,
    speaker: &Speaker,
    speech: &mut SpeechPlayback,
) -> Result<()> {
    if let Some(drained) = speech.take_drained(speaker.queued_range()) {
        channels.control.send(WorkerEvent::SpeechDrained {
            owner: drained.owner,
            sequence: drained.sequence,
            last_sample: drained.cursor,
            observed_at_us: speaker
                .last_poll()
                .ok_or_else(|| io::Error::other("speech retirement requires a device observation"))?
                .observed_at_us,
        })?;
    }
    Ok(())
}

fn report_speech_reset(channels: &mut WorkerChannels, speech: &mut SpeechPlayback) -> Result<()> {
    if let Some(gap) = speech.reset(monotonic_us()) {
        channels.control.send(gap)?;
    }
    Ok(())
}

fn supersede_speech(
    channels: &mut WorkerChannels,
    speaker: &mut Speaker,
    speech: &mut SpeechPlayback,
    snapshot: lamp_turn_owner::Snapshot,
    microphone_generation: Option<u64>,
    previous_flush_count: u64,
) -> Result<()> {
    if speech
        .owner()
        .is_some_and(|owner| snapshot.owner() != Some(owner))
        && speaker.flush_count() == previous_flush_count
    {
        // Retire from the checked old queue before any explicit drop clears
        // that observation. A drop itself is reported separately, never drained.
        report_speech_drained(channels, speaker, speech)?;
        if !speech.can_supersede(
            snapshot,
            microphone_generation,
            MonoTime::from_micros(monotonic_us()),
        ) {
            speaker.stop()?;
        }
        report_speech_reset(channels, speech)?;
    }
    Ok(())
}

fn report_discard(
    channels: &mut WorkerChannels,
    speaker: &mut Speaker,
    output: &mut ReferenceOutput,
    flush_count: &mut u64,
    recording: &mut Option<Recording>,
) -> Result<bool> {
    if speaker.flush_count() == *flush_count {
        return Ok(false);
    }
    *flush_count = speaker.flush_count();
    channels.control.send(WorkerEvent::PlaybackClockReset {
        previous: speaker
            .last_discard()
            .ok_or_else(|| io::Error::other("physical reset lost its original cursor range"))?,
        next_epoch: speaker.queued_range().epoch,
        observed_at_us: monotonic_us(),
    })?;
    diagnostic_reset(
        recording,
        ResetReason::PlaybackReset,
        0,
        0,
        speaker.queued_range().epoch,
        output.privacy.unwrap_or(0),
        speaker.last_discard(),
    );
    if let Some(discarded) = speaker.take_discard() {
        channels.control.send(WorkerEvent::PlaybackDiscarded {
            owner: discarded.owner,
            reason: discarded.reason.into(),
            queued_frames: discarded.queued_frames,
            other_owners: discarded.other_owners,
            observed_at_us: monotonic_us(),
        })?;
    }
    // Speech an underrun dropped (#3697), named as a discard names it.
    if let Some(underran) = speaker.take_underran() {
        channels.control.send(WorkerEvent::PlaybackDiscarded {
            owner: underran.owner,
            reason: PlaybackDiscardReason::Underran,
            queued_frames: underran.queued_frames,
            other_owners: underran.other_owners,
            observed_at_us: monotonic_us(),
        })?;
    }
    // Speech a device gone mid-run dropped (#8269), named the same way.
    if let Some(gone) = speaker.take_gone() {
        channels.control.send(WorkerEvent::PlaybackDiscarded {
            owner: gone.owner,
            reason: PlaybackDiscardReason::DeviceGone,
            queued_frames: gone.queued_frames,
            other_owners: gone.other_owners,
            observed_at_us: monotonic_us(),
        })?;
    }
    output.reset();
    Ok(true)
}
/// Capture's own bound on the speaker's clock start after a prime it took: the start barrier;
/// with `LAMP_VOICE_STALL_KEEPS_VOICE=on`, for a later epoch, also the one prime again the
/// speaker may make after it (#9069), whose answer capture held up may give only once it goes on.
/// The speaker's own barrier still bounds each prime.
fn capture_barrier_us(playback_epoch: u64, stall_keeps_voice: bool) -> u64 {
    let barrier = barrier_us(playback_epoch);
    if stall_keeps_voice && playback_epoch > 1 {
        barrier.saturating_mul(1 + u64::from(crate::stall_keeps_voice::REPRIMES))
    } else {
        barrier
    }
}

/// A later epoch's prime that capture did not answer within its barrier (#9069, lamp-06c1:
/// capture held up after a held turn's cut): the device is stopped, its reset reported as after
/// any discard, which moves the speaker to the next epoch, and that epoch is primed on the next
/// tick, through its own barrier. Capture's late answer to the old one is dropped as a late
/// prime from before a reset.
fn prime_again(
    channels: &mut WorkerChannels,
    speaker: &mut Speaker,
    output: &mut ReferenceOutput,
    flush_count: &mut u64,
    speech: &mut SpeechPlayback,
    recording: &mut Option<Recording>,
) -> Result<()> {
    let missed = speaker.queued_range().epoch;
    if speaker.flush_count() == *flush_count {
        speaker.stop()?;
    }
    if report_discard(channels, speaker, output, flush_count, recording)? {
        report_speech_reset(channels, speech)?;
    }
    eprintln!(
        "lamp-voice speaker: capture did not answer epoch {missed}'s prime within {} ms; priming once more on epoch {} ({}=on)",
        barrier_us(missed) / 1_000,
        speaker.queued_range().epoch,
        crate::stall_keeps_voice::ENVIRONMENT
    );
    Ok(())
}
fn report_fault(
    channels: &mut WorkerChannels,
    error: &(dyn std::error::Error + Send + Sync + 'static),
) {
    if let Some(fault) = error.downcast_ref::<ReferenceFault>() {
        let _ = channels
            .control
            .send(WorkerEvent::ReferenceFault { fault: *fault });
    } else {
        let _ = channels.control.send(WorkerEvent::Fault {
            code: error.to_string(),
        });
    }
}
/// Whether an error is the speaker's authority lapsing (#1178).
fn lapsed(error: &(dyn std::error::Error + Send + Sync + 'static)) -> bool {
    error.downcast_ref::<InteractionError>() == Some(&InteractionError::ExpiredState)
}

/// The speaker's authority lapsed (#1178): once a lapse, stop the device
/// unless a check already has, report the reset as after any discard, and
/// say so. Nothing is written until a fresh authority is installed.
///
/// What it was saying is lost, and the coordinator is told so in the forms
/// it takes as a cut answer, never as a failed voice (the reviewer on
/// #1214): queued speech is dropped by its own ownership check, which names
/// its owner and the lapse (`PlaybackDiscarded`, `ExpiredState`), and the
/// chunk not yet written in full is refused as lapsed (`PlaybackRejected`),
/// so it is never written under its old permit after the fresh authority.
#[allow(clippy::too_many_arguments)]
fn lapse(
    channels: &mut WorkerChannels,
    speaker: &mut Speaker,
    output: &mut ReferenceOutput,
    flush_count: &mut u64,
    speech: &mut SpeechPlayback,
    pending: &mut Option<PendingChunk>,
    recording: &mut Option<Recording>,
    lapsed_since: &mut Option<u64>,
) -> Result<()> {
    if let Some(since) = *lapsed_since {
        // Past the capture worker's own bound the voice has ended anyway,
        // and a speaker whose coordinator is gone (its datagrams give no
        // end) must not keep the device until systemd stops it.
        if monotonic_us().saturating_sub(since) >= LAPSE_MOST_US {
            return Err(InteractionError::ExpiredState.into());
        }
        return Ok(());
    }
    *lapsed_since = Some(monotonic_us());
    match speaker.maintain() {
        Ok(()) => {}
        // Either way the device has stopped; its discard is reported below.
        Err(error) if lapsed(error.as_ref()) || underran(error.as_ref()) => {}
        Err(error) => return Err(error),
    }
    if speaker.flush_count() == *flush_count {
        speaker.stop()?;
    }
    if report_discard(channels, speaker, output, flush_count, recording)? {
        report_speech_reset(channels, speech)?;
    }
    if let Some(partial) = pending.take() {
        channels.control.send(WorkerEvent::PlaybackRejected {
            turn: partial.chunk.permit.owner().turn(),
            sequence: partial.chunk.chunk_sequence,
            reason: InteractionError::ExpiredState.to_string(),
            lapsed: true,
        })?;
    }
    eprintln!(
        "lamp-voice speaker: its authority lapsed while it was held up; silent until a fresh one"
    );
    Ok(())
}

/// Whether an error is the speaker underrunning with only zeros queued (#3697).
fn underran(error: &(dyn std::error::Error + Send + Sync + 'static)) -> bool {
    error.downcast_ref::<Underrun>().is_some()
}

/// The speaker underran while it was held up (#3697): on lamp-52e6 0.39 s
/// into a start, as the models loaded, it ended the voice, and the restart
/// guard muted the next start. `pcm` stopped the device and kept the guard,
/// so, as after any reset, the discard is reported and the clock primed again
/// through the barrier: a gap, never the voice.
///
/// An answer under way (`speaking`, read before any reset this tick
/// reported clears it) loses what it was saying mid-word, as after a lapse
/// (#1178): its queued speech is reported dropped (`Underran`), and its chunk
/// waiting or part-written is refused as lapsed, so the coordinator cuts the
/// answer and nothing is written again under its old permit. Another
/// owner's waiting chunk, never begun, is kept for after the prime.
#[allow(clippy::too_many_arguments)]
fn underrun(
    channels: &mut WorkerChannels,
    speaker: &mut Speaker,
    output: &mut ReferenceOutput,
    flush_count: &mut u64,
    speaking: Option<TurnOwner>,
    speech: &mut SpeechPlayback,
    pending: &mut Option<PendingChunk>,
    recording: &mut Option<Recording>,
) -> Result<()> {
    let cut = speaking
        .or(speaker.underran().map(|dropped| dropped.owner))
        .or(pending
            .as_ref()
            .filter(|partial| partial.offset > 0)
            .map(|partial| partial.chunk.permit.owner()));
    if report_discard(channels, speaker, output, flush_count, recording)? {
        report_speech_reset(channels, speech)?;
    }
    let Some(cut) = cut else {
        eprintln!(
            "lamp-voice speaker: it underran while held up with only zeros queued; priming again"
        );
        return Ok(());
    };
    if pending
        .as_ref()
        .is_some_and(|partial| partial.offset > 0 || partial.chunk.permit.owner() == cut)
        && let Some(partial) = pending.take()
    {
        channels.control.send(WorkerEvent::PlaybackRejected {
            turn: partial.chunk.permit.owner().turn(),
            sequence: partial.chunk.chunk_sequence,
            reason: Underrun.to_string(),
            lapsed: true,
        })?;
    }
    eprintln!(
        "lamp-voice speaker: it underran while held up mid-answer; the answer is cut, priming again"
    );
    Ok(())
}

fn rejected_old_state(error: InteractionError) -> bool {
    matches!(
        error,
        InteractionError::StaleSnapshot
            | InteractionError::WrongBoot
            | InteractionError::FutureState
            | InteractionError::ExpiredState
    )
}
fn old_interaction_error(error: &(dyn std::error::Error + Send + Sync + 'static)) -> bool {
    error
        .downcast_ref::<InteractionError>()
        .is_some_and(|error| {
            rejected_old_state(*error)
                || matches!(
                    error,
                    InteractionError::PrivacyClosed
                        | InteractionError::NoAuthority
                        | InteractionError::ExpiredPermit
                        | InteractionError::FuturePermit
                        | InteractionError::StaleOwner
                        | InteractionError::InputStillActive
                        | InteractionError::StaleCameraGrant
                        | InteractionError::StalePresentation
                        | InteractionError::StateTooOld
                )
        })
}
/// Whether `LAMP_CAPTURE_WAIT` says `on`.
fn wait_switched_on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The switch as the board's capture worker reads it.
fn capture_wait_from_environment() -> bool {
    wait_switched_on(
        std::env::var(crate::quiet_pace::CAPTURE_WAIT_ENVIRONMENT)
            .ok()
            .as_deref(),
    )
}

/// How a wait between passes ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Waited {
    /// A block was already there: no wait.
    AtOnce,
    Samples,
    Sockets,
    Timeout,
    /// The device cannot be waited on, the wait failed, or it woke with
    /// neither before its bound: a tick instead.
    Ticked,
}

/// One wait between passes with `LAMP_CAPTURE_WAIT=on`: the microphone
/// (`device`, woken once the block being assembled can be read whole, its
/// `avail_min`) and the sockets in one `poll`, for the whole wait, until
/// [`WAIT_AT_MOST`] from the pass's start, `tick`. So a block is read as it
/// arrives, whenever the render comes. `block_there`: the device already
/// held a block after the last read, so there is no wait. Nothing is read
/// here: the next pass reads it in its old order.
fn wait_between_passes(
    sockets: &[std::os::fd::BorrowedFd<'_>],
    block_there: bool,
    tick: Instant,
    device: impl FnOnce(
        &[std::os::fd::BorrowedFd<'_>],
        Duration,
    ) -> Option<
        std::result::Result<lamp_audio::device::Woken, lamp_audio::device::DeviceFault>,
    >,
) -> Waited {
    if block_there {
        return Waited::AtOnce;
    }
    let deadline = tick + WAIT_AT_MOST;
    match device(sockets, deadline.saturating_duration_since(Instant::now())) {
        Some(Ok(woken)) if woken.samples => Waited::Samples,
        Some(Ok(woken)) if woken.others => Waited::Sockets,
        Some(Ok(_)) if Instant::now() >= deadline => Waited::Timeout,
        // A descriptor that woke with neither (a plugin's) may still be
        // readable: a tick before it is polled again, never a busy loop.
        Some(Ok(_)) => {
            std::thread::sleep(TICK);
            Waited::Ticked
        }
        // A failed wait is never a busy loop: it waits as the tick does,
        // and the read finds what failed.
        None | Some(Err(_)) => {
            finish_tick(tick);
            Waited::Ticked
        }
    }
}

/// The end of a pass: the old tick, or with the switch a wait on the
/// microphone and the sockets (the coordinator's control, which carries the
/// stop, and the speaker's reference control and render). It waits only
/// while the microphone runs with nothing pending on time alone (no gap, no
/// prime awaiting its start); otherwise it ticks as before. `available`: the
/// samples the device still held after the block this pass read.
#[allow(clippy::too_many_arguments)]
fn pace<D: CaptureDevice>(
    wait: bool,
    microphone: &mut MicrophoneOn<D>,
    channels: &WorkerChannels,
    link: Option<&ReferenceChannels>,
    gap: Option<u64>,
    primed_at: Option<u64>,
    available: Option<i64>,
    tick: Instant,
) {
    use std::os::fd::AsFd;
    let Some(link) =
        link.filter(|_| wait && microphone.is_running() && gap.is_none() && primed_at.is_none())
    else {
        finish_tick(tick);
        return;
    };
    let block_there =
        available.is_some_and(|available| available >= lamp_audio::CAPTURE_SAMPLES as i64);
    let sockets = [
        channels.control.as_fd(),
        link.control.as_fd(),
        link.data.as_fd(),
    ];
    wait_between_passes(&sockets, block_there, tick, |sockets, timeout| {
        microphone.wait(sockets, timeout)
    });
}

fn finish_tick(started: Instant) {
    if let Some(remaining) = TICK.checked_sub(started.elapsed()) {
        std::thread::sleep(remaining);
    }
}

#[cfg(test)]
mod evidence_line_tests {
    use super::*;

    #[test]
    fn the_journal_says_the_blocks_skipped_since_its_last_line() {
        use lamp_audio::evidence::Skipped;
        let now = Skipped {
            observed: 7_000,
            skipped: 6_100,
            saved: 4_500,
        };
        let then = Skipped {
            observed: 1_000,
            skipped: 400,
            saved: 400,
        };
        assert_eq!(
            evidence_line(now, then, Duration::from_millis(60_400)),
            "lamp-voice: capture: the echo search was skipped on 5700 of 6000 blocks in the last 60 s, 4100 of them loud or with an alignment held (LAMP_QUIET_EVIDENCE=on)"
        );
    }

    /// Said only with the switch, and then once a minute.
    #[test]
    fn the_line_is_said_only_with_the_switch_once_a_minute() {
        let minute = EVIDENCE_SAID_EVERY;
        assert!(!evidence_due(false, minute * 10));
        assert!(!evidence_due(true, minute - Duration::from_millis(1)));
        assert!(evidence_due(true, minute));
    }
}

#[cfg(test)]
mod capture_wait_tests {
    use super::*;
    use lamp_audio::device::{DeviceFault, Woken};
    use rustix::event::{PollFd, PollFlags, poll};
    use std::{
        cell::Cell,
        os::{
            fd::{AsFd, BorrowedFd, OwnedFd},
            unix::net::UnixDatagram,
        },
    };

    type Answer = Option<std::result::Result<Woken, DeviceFault>>;

    /// A microphone's descriptor: a pipe, readable once written.
    fn pcm() -> (OwnedFd, OwnedFd) {
        rustix::pipe::pipe().unwrap()
    }

    /// Wait as a device does: its descriptor and the others in one poll.
    fn device<'a>(
        pcm: &'a OwnedFd,
        calls: &'a Cell<u32>,
    ) -> impl FnOnce(&[BorrowedFd<'_>], Duration) -> Answer + 'a {
        move |others, timeout| {
            calls.set(calls.get() + 1);
            let mut fds = vec![PollFd::new(pcm, PollFlags::IN)];
            fds.extend(
                others
                    .iter()
                    .map(|fd| PollFd::from_borrowed_fd(*fd, PollFlags::IN)),
            );
            let timeout = rustix::time::Timespec {
                tv_sec: 0,
                tv_nsec: timeout.as_nanos() as _,
            };
            poll(&mut fds, Some(&timeout)).unwrap();
            Some(Ok(Woken {
                samples: !fds[0].revents().is_empty(),
                others: fds[1..].iter().any(|fd| !fd.revents().is_empty()),
            }))
        }
    }

    #[test]
    fn a_block_arriving_wakes_the_wait() {
        let (read, write) = pcm();
        let (socket, _peer) = UnixDatagram::pair().unwrap();
        rustix::io::write(&write, &[1]).unwrap();
        let calls = Cell::new(0);
        let waited = wait_between_passes(
            &[socket.as_fd()],
            false,
            Instant::now(),
            device(&read, &calls),
        );
        assert_eq!(waited, Waited::Samples);
        assert_eq!(calls.get(), 1);
        // The claim is that it was woken, not timed out, and the answer says
        // so: a poll that ran out reports no readiness, so it would be
        // `Timeout` or `Ticked`, never `Samples`. No wall-clock bound: a
        // loaded macOS runner took 6.8 ms, then 43 ms (train 1042), to a
        // wait that returned at once.
    }

    /// The stop comes on the coordinator's control socket: it ends the wait
    /// at once, the microphone polled beside it.
    #[test]
    fn a_stop_on_the_control_socket_ends_the_wait_at_once() {
        let (read, _write) = pcm();
        let (socket, peer) = UnixDatagram::pair().unwrap();
        peer.send(b"stop").unwrap();
        let calls = Cell::new(0);
        let waited = wait_between_passes(
            &[socket.as_fd()],
            false,
            Instant::now(),
            device(&read, &calls),
        );
        assert_eq!(waited, Waited::Sockets);
        assert_eq!(calls.get(), 1);
        // The claim is that it was woken, not timed out, and the answer says
        // so: a poll that ran out reports no readiness, so it would be
        // `Timeout` or `Ticked`, never `Sockets`. No wall-clock bound: a
        // loaded macOS runner took 6.8 ms, then 35 ms (train 1042), to a
        // wait that returned at once.
    }

    /// A block the device already holds (read ahead of the wait, as its
    /// status said) is handled without waiting or polling at all.
    #[test]
    fn a_block_already_there_is_handled_without_waiting() {
        let (read, _write) = pcm();
        let (socket, _peer) = UnixDatagram::pair().unwrap();
        let calls = Cell::new(0);
        let waited = wait_between_passes(
            &[socket.as_fd()],
            true,
            Instant::now(),
            device(&read, &calls),
        );
        assert_eq!(waited, Waited::AtOnce);
        assert_eq!(calls.get(), 0);
    }

    /// Nothing comes: the wait ends at its bound from the pass's start.
    #[test]
    fn with_nothing_the_wait_ends_at_its_bound() {
        let (read, _write) = pcm();
        let (socket, _peer) = UnixDatagram::pair().unwrap();
        let calls = Cell::new(0);
        let given = Cell::new(Duration::MAX);
        let started = Instant::now();
        let waited = wait_between_passes(&[socket.as_fd()], false, started, |others, timeout| {
            given.set(timeout);
            device(&read, &calls)(others, timeout)
        });
        assert_eq!(waited, Waited::Timeout);
        let took = started.elapsed();
        assert!(took >= WAIT_AT_MOST - Duration::from_millis(1), "{took:?}");
        // That it ends at its bound, not later, is the timeout it hands the
        // poll: never more than WAIT_AT_MOST from the pass's start. Not a
        // wall-clock ceiling, which a loaded macOS runner overshoots.
        assert!(given.get() <= WAIT_AT_MOST, "{:?}", given.get());
    }

    /// A device that cannot be waited on, whose wait failed, or that woke
    /// with neither before the bound is paced by the old tick, not spun on.
    #[test]
    fn a_device_that_cannot_wait_is_ticked() {
        let (socket, _peer) = UnixDatagram::pair().unwrap();
        for answer in [
            None,
            Some(Err(DeviceFault::new("poll", 4))),
            Some(Ok(Woken::default())),
        ] {
            let started = Instant::now();
            let waited = wait_between_passes(&[socket.as_fd()], false, started, |_, _| answer);
            assert_eq!(waited, Waited::Ticked);
            assert!(started.elapsed() >= TICK, "{:?}", started.elapsed());
        }
    }

    /// Only `on` switches it on; anything else is the ticking loop.
    #[test]
    fn the_switch_is_on_only_when_it_says_on() {
        assert!(wait_switched_on(Some("on")));
        for other in [None, Some(""), Some("off"), Some("1"), Some("ON")] {
            assert!(!wait_switched_on(other), "{other:?}");
        }
    }
}

/// The speaker's end at a refused reference link (#4332, Fifth on #4951),
/// on the real `null` device, the real channels and a send refused by a
/// capture side that has closed its socket. `null` never starts the
/// speaker's clock, so its loop cannot reach a send to capture; the end it
/// returns through is driven here directly.
#[cfg(test)]
mod peer_stop_speaker_tests {
    use super::*;
    use crate::process::{SessionDirectory, new_boot};
    use crate::wire::PlaybackGapPhase;
    use lamp_audio::ownership::PlaybackCursor;

    struct Ends {
        _directory: SessionDirectory,
        parent: WorkerChannels,
        channels: WorkerChannels,
        speaker: Speaker,
        speech: SpeechPlayback,
        refused: Box<dyn std::error::Error + Send + Sync>,
    }

    /// A speaker with speech paused mid-answer (a gap of accepted zeros),
    /// and the error its send to a gone capture side returned.
    fn ends() -> Ends {
        // A private (0700) session directory, as the transport requires.
        let directory = SessionDirectory::create().unwrap();
        let (parent_boot, worker_boot, capture_boot) = (
            new_boot().unwrap(),
            new_boot().unwrap(),
            new_boot().unwrap(),
        );
        let mut parent =
            WorkerChannels::bind(&directory.path, "speaker", parent_boot, worker_boot, false)
                .unwrap();
        let mut channels =
            WorkerChannels::bind(&directory.path, "speaker", parent_boot, worker_boot, true)
                .unwrap();
        parent.connect(&directory.path, "speaker", false).unwrap();
        channels.connect(&directory.path, "speaker", true).unwrap();
        let capture =
            ReferenceChannels::bind(&directory.path, "capture", capture_boot, worker_boot).unwrap();
        let mut link =
            ReferenceChannels::bind(&directory.path, "speaker", worker_boot, capture_boot).unwrap();
        assert!(link.connect_step().unwrap());
        drop(capture);
        // What the OS says of a send to a closed peer: refused on Linux, reset on macOS (ECONNRESET).
        #[cfg(target_os = "linux")]
        let closed_peer = io::ErrorKind::ConnectionRefused;
        #[cfg(not(target_os = "linux"))]
        let closed_peer = io::ErrorKind::ConnectionReset;
        // Sent until it is refused, for at most 5 s: a child another test forks just as the peer
        // drops holds a copy of its socket until its exec (on macOS, std sets close-on-exec only
        // after `socket()`, so a fork in that gap keeps it for good), and a send to it is then
        // accepted (`process::Worker::send_stop_until_peer_gone`, #1569; Heron's pairs run on #7137).
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let refused = loop {
            let sent = link.control.send(ReferenceControl::Stopped {
                playback_epoch: 1,
                observed_at_us: monotonic_us(),
            });
            match sent {
                Err(error) if error.kind() == closed_peer => break error,
                other => assert!(
                    std::time::Instant::now() < until,
                    "a send to a closed capture side was still not refused after 5 s: {other:?}"
                ),
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        assert_eq!(refused.kind(), closed_peer, "{refused}");
        #[cfg(target_os = "linux")]
        let speaker = Speaker::open_clock("null", parent_boot).unwrap();
        // Off Linux there is no ALSA "null" device: the same clock speaker over a software queue
        // that drops what it plays.
        #[cfg(not(target_os = "linux"))]
        let speaker = Speaker::with_pcm(
            Box::new(lamp_audio::soft_pcm::SoftPcm::real_time(|_| {})),
            lamp_audio::soft_pcm::FORMAT,
            parent_boot,
            true,
        )
        .unwrap();
        let owner: TurnOwner = serde_json::from_value(serde_json::json!({
            "boot": serde_json::to_value(parent_boot).unwrap(),
            "turn": 1,
            "generation": 1,
        }))
        .unwrap();
        let at = |frame| PlaybackCursor { epoch: 1, frame };
        let mut speech = SpeechPlayback::default();
        speech
            .speech_accepted(owner, 1, at(0), at(100), monotonic_us(), false)
            .unwrap();
        assert!(
            speech
                .zeros_accepted(at(100), at(200), monotonic_us())
                .unwrap()
                .is_some()
        );
        Ends {
            _directory: directory,
            parent,
            channels,
            speaker,
            speech,
            refused: refused.into(),
        }
    }

    fn gaps_cancelled(parent: &mut WorkerChannels) -> usize {
        let mut cancelled = 0;
        while let Some(event) = parent.control.receive::<WorkerEvent>().unwrap() {
            if matches!(
                event,
                WorkerEvent::PlaybackGap {
                    phase: PlaybackGapPhase::Cancelled,
                    ..
                }
            ) {
                cancelled += 1;
            }
        }
        cancelled
    }

    /// Capture gone at the voice's Stop, the speaker's own Stop queued: it
    /// ends stopped, as the loop's Stop ends it, the device stopped and the
    /// paused answer's gap reported cancelled.
    #[test]
    fn a_refused_capture_link_with_the_stop_queued_ends_the_speaker_as_its_stop_does() {
        let mut ends = ends();
        ends.parent.control.send(Control::Stop).unwrap();
        let flushes = ends.speaker.flush_count();
        let ended = ended_at_peer_stop(
            &mut ends.channels,
            &mut ends.speaker,
            &mut None,
            &mut ends.speech,
            &ReferenceOutput::default(),
            Err(ends.refused),
        );
        assert!(matches!(ended, Ok(EndReason::Stopped)), "{ended:?}");
        assert_eq!(
            ends.speaker.flush_count(),
            flushes + 1,
            "the device was not stopped"
        );
        assert_eq!(
            gaps_cancelled(&mut ends.parent),
            1,
            "the gap was not reported"
        );
    }

    /// The same refused link with no Stop queued, as a capture worker that
    /// crashed leaves it: the fault it was, nothing stopped or reported here.
    #[test]
    fn a_refused_capture_link_without_a_stop_is_still_the_speakers_fault() {
        let mut ends = ends();
        let flushes = ends.speaker.flush_count();
        let ended = ended_at_peer_stop(
            &mut ends.channels,
            &mut ends.speaker,
            &mut None,
            &mut ends.speech,
            &ReferenceOutput::default(),
            Err(ends.refused),
        );
        let error = ended.expect_err("still a fault");
        assert!(error.to_string().starts_with("ref.c.speaker: "), "{error}");
        assert_eq!(ends.speaker.flush_count(), flushes);
        assert_eq!(gaps_cancelled(&mut ends.parent), 0);
    }
}

#[cfg(test)]
mod pass_times_tests {
    use super::*;

    /// The speaker's pass diagnostic: nothing before a pass ran with the clock, then one row per
    /// such pass (the write and send times as given), at most [`PASS_ROWS`] of them.
    #[test]
    fn the_pass_line_has_a_row_for_each_pass_with_the_clock_and_no_more_than_the_bound() {
        let mut times = PassTimes::default();
        assert!(times.line().is_none());
        // A pass before the clock runs is not kept.
        times.begin(Instant::now());
        times.work_done();
        assert!(times.line().is_none());
        times.begin(Instant::now());
        times.clock_pass();
        times.add_write(Duration::from_micros(150));
        times.add_write(Duration::from_micros(50));
        times.add_send(Duration::from_micros(40));
        times.work_done();
        let line = times.line().unwrap();
        assert!(line.contains("(first 1 with the clock running;"), "{line}");
        let row: Vec<u32> = line
            .rsplit(": ")
            .next()
            .unwrap()
            .split('/')
            .map(|field| field.parse().unwrap())
            .collect();
        assert_eq!(row.len(), 5);
        assert_eq!((row[0], row[2], row[3]), (0, 200, 40));
        for _ in 0..(PASS_ROWS + 10) {
            times.begin(Instant::now());
            times.clock_pass();
        }
        let line = times.line().unwrap();
        assert!(line.contains(&format!("(first {PASS_ROWS} with")), "{line}");
        assert_eq!(
            line.rsplit(": ").next().unwrap().split(' ').count(),
            PASS_ROWS
        );
    }
}

#[cfg(test)]
mod speaker_chunk_tests {
    use super::*;
    use crate::process::{SessionDirectory, new_boot};
    use crate::reference::{PRIME_FRAMES, ReferenceAssembly};
    use crate::wire::{ClockPrimed, RenderReference};
    use lamp_audio::EchoProcessor;
    use lamp_audio::soft_pcm::{self, SoftPcm};
    use lamp_turn_owner::{
        AdmissionState, AdmittedInput, CaptureState, Controller, MonoTime, OutputKind, Permission,
    };
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    };

    fn at() -> MonoTime {
        MonoTime::from_micros(monotonic_us())
    }

    /// The speaker's own loop over a software queue, on a clock the test moves: the controller's
    /// side of its channels and the capture worker's side of its reference link are played here,
    /// as `speaker_lapse_worker` plays them against ALSA's `null`.
    struct Rig {
        _directory: SessionDirectory,
        controller: Controller,
        parent: WorkerChannels,
        capture: ReferenceChannels,
        clock: Arc<AtomicU64>,
        /// One entry per block the queue was given: true if it holds sound.
        blocks: Arc<Mutex<Vec<bool>>>,
        /// Held by the test, the worker's next read of the queue's clock waits for it: a speaker
        /// held up mid-tick, as by a busy lamp.
        hold: Arc<Mutex<()>>,
        worker: Option<std::thread::JoinHandle<std::result::Result<(), String>>>,
        privacy: u64,
        linked: bool,
        prepared_sent: bool,
        started: bool,
        authority_at: Instant,
        /// The turn that speaks, admitted by the first chunk sent, and the last chunk's sequence.
        speaker_turn: Option<lamp_turn_owner::TurnOwner>,
        last_sequence: u64,
        /// No authority renewal while chunks wait: a renewal bumps the controller's revision, and a
        /// permit issued before it is an old one ("rejected_old_state"): the chunk would be dropped.
        hold_authority: bool,
        /// The capture side, as the capture worker keeps it: the reference it assembles from the
        /// speaker's primes, starts and render packets (#9069). Capture-clocked, so a packet is
        /// checked for its epoch, sequence, cursor, privacy and age without capture blocks.
        assembly: ReferenceAssembly,
        echo: EchoProcessor,
        /// The capture side is held up (#9069): nothing it is sent is read until it goes on, as a
        /// stalled capture worker's sockets hold it.
        capture_held: bool,
        /// The epoch of each prime the speaker sent, and of each clock it started, in order.
        primes: Vec<u64>,
        started_epochs: Vec<u64>,
        /// Render packets the assembly took after a clock started, and what it refused.
        rendered: Vec<Rendered>,
        reference_faults: Vec<String>,
        /// Lengthen every authority this long only, in µs, when set: shorter than the rig's
        /// usual second, so a test can let it lapse.
        lease_us: u64,
        /// The epoch each playback clock reset the speaker reported moved to.
        clock_resets: Vec<u64>,
        /// The capture side as `LAMP_VOICE_STALL_KEEPS_VOICE` has it, as the speaker does.
        stall_keeps_voice: bool,
    }

    /// What the rig's capture side took of one render packet.
    #[derive(Debug)]
    struct Rendered {
        playback_epoch: u64,
        sequence: u64,
        first_sample: u64,
        frames: u64,
        speech: bool,
    }

    impl Rig {
        fn start() -> Self {
            Self::start_with(false)
        }

        /// With `stall_keeps_voice`, the speaker as `LAMP_VOICE_STALL_KEEPS_VOICE=on` runs it.
        fn start_with(stall_keeps_voice: bool) -> Self {
            let directory = SessionDirectory::create().unwrap();
            let (parent_boot, worker_boot, capture_boot) = (
                new_boot().unwrap(),
                new_boot().unwrap(),
                new_boot().unwrap(),
            );
            let mut parent =
                WorkerChannels::bind(&directory.path, "speaker", parent_boot, worker_boot, false)
                    .unwrap();
            let mut channels =
                WorkerChannels::bind(&directory.path, "speaker", parent_boot, worker_boot, true)
                    .unwrap();
            parent.connect(&directory.path, "speaker", false).unwrap();
            channels.connect(&directory.path, "speaker", true).unwrap();
            let capture =
                ReferenceChannels::bind(&directory.path, "capture", capture_boot, worker_boot)
                    .unwrap();
            let clock = Arc::new(AtomicU64::new(5_000_000));
            let blocks = Arc::new(Mutex::new(Vec::new()));
            let hold = Arc::new(Mutex::new(()));
            let mut controller = Controller::new(parent_boot, at());
            controller
                .set_microphone_permission(at(), Permission::Allowed)
                .unwrap();
            let path = directory.path.clone();
            let (read, seen, held) = (clock.clone(), blocks.clone(), hold.clone());
            let worker = std::thread::spawn(move || {
                let pcm = SoftPcm::with_clock(
                    move || {
                        drop(held.lock().unwrap_or_else(|p| p.into_inner()));
                        read.load(Ordering::SeqCst)
                    },
                    move |frames| {
                        seen.lock()
                            .unwrap()
                            .push(frames.iter().any(|sample| *sample != 0));
                    },
                );
                let mut speaker =
                    Speaker::with_pcm(Box::new(pcm), soft_pcm::FORMAT, parent_boot, true)
                        .map_err(|error| error.to_string())?;
                assert_eq!(speaker.blocks_per_pass(), 2, "a soft queue's pass");
                speaker_loop(
                    &mut channels,
                    &mut speaker,
                    worker_boot,
                    &path,
                    &mut None,
                    &mut SpeechPlayback::default(),
                    &mut ReferenceOutput {
                        stall_keeps_voice,
                        ..ReferenceOutput::default()
                    },
                    &mut || Err(io::Error::other("no speaker to open again").into()),
                )
                .map(|_| ())
                .map_err(|error| error.to_string())
            });
            let mut rig = Self {
                _directory: directory,
                controller,
                parent,
                capture,
                clock,
                blocks,
                hold,
                worker: Some(worker),
                privacy: 0,
                linked: false,
                prepared_sent: false,
                started: false,
                authority_at: Instant::now() - Duration::from_secs(1),
                speaker_turn: None,
                last_sequence: 0,
                hold_authority: false,
                assembly: ReferenceAssembly::capture_clocked(),
                echo: EchoProcessor::new(false),
                capture_held: false,
                primes: Vec::new(),
                started_epochs: Vec::new(),
                rendered: Vec::new(),
                reference_faults: Vec::new(),
                lease_us: 1_000_000,
                clock_resets: Vec::new(),
                stall_keeps_voice,
            };
            rig.renew();
            rig.parent
                .control
                .send(Control::ConnectReference { peer: capture_boot })
                .unwrap();
            rig
        }

        fn renew(&mut self) {
            // The longest input lease there is (renewed every 20 ms): a loaded runner that stalls this
            // thread for a while must not lapse the turn the chunks belong to.
            let until = at().checked_add(self.lease_us).unwrap();
            self.controller
                .set_capture(at(), CaptureState::RetainingUntil(until))
                .unwrap();
            self.controller
                .set_admission(at(), AdmissionState::OpenUntil(until))
                .unwrap();
            let snapshot = self.controller.snapshot(at()).unwrap();
            self.privacy = snapshot.microphone_generation();
            self.parent
                .control
                .send(Control::Authority { snapshot })
                .unwrap();
            self.authority_at = Instant::now();
        }

        /// One turn of the controller's and the capture side's work: authority every 20 ms, the
        /// reference link, the prime answered, the render packets taken off the link.
        fn service(&mut self) {
            assert!(
                !self.worker.as_ref().unwrap().is_finished(),
                "the speaker ended: {:?}",
                self.worker.take().unwrap().join()
            );
            if !self.hold_authority && self.authority_at.elapsed() >= Duration::from_millis(20) {
                self.renew();
            }
            loop {
                match self.parent.control.receive::<WorkerEvent>() {
                    Ok(Some(WorkerEvent::PlaybackClockReset { next_epoch, .. })) => {
                        self.clock_resets.push(next_epoch)
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    // A worker that ended (and closed its end) between the check above and this
                    // read: say why it ended, not the reset the peer saw.
                    Err(error) => panic!(
                        "the speaker's control link failed ({error}); the worker ended with: {:?}",
                        self.worker.take().map(|worker| worker.join())
                    ),
                }
            }
            if !self.linked {
                self.linked = self.capture.connect_step().unwrap();
            }
            if self.linked {
                if !self.prepared_sent {
                    self.capture
                        .control
                        .send(ReferenceControl::CapturePrepared {
                            privacy_generation: self.privacy,
                        })
                        .unwrap();
                    self.prepared_sent = true;
                }
                if self.capture_held {
                    return;
                }
                while let Some(control) = self.capture.receive_control().unwrap() {
                    match control {
                        ReferenceControl::ClockPrimed { prime } => {
                            self.primes.push(prime.playback_epoch);
                            self.take_prime(prime);
                        }
                        ReferenceControl::ClockStarted {
                            playback_epoch,
                            start_requested_at_us,
                            started_at_us,
                        } => {
                            self.started = true;
                            self.started_epochs.push(playback_epoch);
                            if let Err(error) = self.assembly.started(
                                playback_epoch,
                                start_requested_at_us,
                                started_at_us,
                                monotonic_us(),
                            ) {
                                self.reference_faults.push(error.to_string());
                            }
                        }
                        _ => {}
                    }
                }
                while let Some(packet) = self.capture.data.receive::<RenderReference>().unwrap() {
                    if self.assembly.timing().clock_started_at_us.is_none() {
                        continue;
                    }
                    let kept = Rendered {
                        playback_epoch: packet.playback_epoch,
                        sequence: packet.sequence,
                        first_sample: packet.first_sample,
                        frames: packet.payload.frames() as u64,
                        speech: matches!(packet.payload, crate::wire::RenderPayload::Speech { .. }),
                    };
                    match self
                        .assembly
                        .accept(packet, monotonic_us(), self.privacy, &mut self.echo)
                    {
                        Ok(true) => self.rendered.push(kept),
                        Ok(false) => {}
                        Err(error) => self.reference_faults.push(error.to_string()),
                    }
                }
            }
        }

        /// The capture side's answer to a prime, as the capture worker gives it: prepared by the
        /// reference it assembles and sent back.
        fn take_prime(&mut self, prime: ClockPrimed) {
            match self.assembly.take_prime(
                prime,
                monotonic_us(),
                self.privacy,
                &mut self.echo,
                self.stall_keeps_voice,
            ) {
                Ok(Some(prepared)) => self
                    .capture
                    .control
                    .send(ReferenceControl::ReferencePrimed { prepared })
                    .unwrap(),
                Ok(None) => {}
                Err(error) => self.reference_faults.push(error.to_string()),
            }
        }

        fn until(&mut self, what: &str, mut done: impl FnMut(&Self) -> bool) {
            let from = Instant::now();
            while !done(self) {
                assert!(
                    from.elapsed() < Duration::from_secs(10),
                    "{what}: not in 10 s (blocks given to the queue, true = sound: {:?})",
                    self.blocks.lock().unwrap()
                );
                self.service();
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        fn speech_blocks(&self) -> usize {
            self.blocks.lock().unwrap().iter().filter(|b| **b).count()
        }

        /// `count` chunks of speech, sent at once, each with a permit and a snapshot of this moment:
        /// all of them wait on the data socket for the speaker's pass. Sent just before the pass
        /// that is to write them, so none is old when it is read (the channel refuses a message
        /// older than its bound, and a loaded runner reads late).
        fn send_chunks(&mut self, count: u64) {
            // A fresh authority first, then none until the chunks are written (`hold_authority`).
            self.renew();
            self.hold_authority = true;
            let owner = match self.speaker_turn {
                Some(owner) => owner,
                None => {
                    let owner = self.controller.admit(at(), AdmittedInput::NewTurn).unwrap();
                    self.controller.input_ended(at(), owner).unwrap();
                    self.speaker_turn = Some(owner);
                    owner
                }
            };
            for _ in 0..count {
                self.last_sequence += 1;
                let sequence = self.last_sequence;
                let plan = self
                    .controller
                    .plan_output(at(), owner, OutputKind::Speech, None)
                    .unwrap();
                let permit = self.controller.issue_output(at(), plan, 250_000).unwrap();
                self.parent
                    .data
                    .send(SpeakerChunk {
                        snapshot: self.controller.snapshot(at()).unwrap(),
                        permit,
                        chunk_sequence: sequence,
                        end_of_speech: false,
                        samples: vec![1_000 + sequence as i16; RENDER_SAMPLES],
                    })
                    .unwrap();
            }
        }

        /// Service until the queue has been given nothing for 30 ms: the loop is idle (the queue
        /// is full on the clock the test holds).
        fn settle(&mut self) {
            let mut quiet = 0;
            let mut seen = self.blocks.lock().unwrap().len();
            let from = Instant::now();
            while quiet < 6 {
                assert!(
                    from.elapsed() < Duration::from_secs(10),
                    "the loop never went idle"
                );
                self.service();
                std::thread::sleep(Duration::from_millis(5));
                let now_seen = self.blocks.lock().unwrap().len();
                quiet = if now_seen == seen { quiet + 1 } else { 0 };
                seen = now_seen;
            }
        }
    }

    /// B1b's loop writes up to two blocks a pass on a software queue, and the next chunk is taken
    /// before each: in a late pass (the clock jumps 40 ms, the queue is empty) with two chunks of
    /// speech waiting, the second is written right after the first, never a block of silence
    /// between them (an audible 10 ms hole in the simulator). Without the receive in the loop the
    /// second block of such a pass was silence. Three such passes; each pair's chunks are sent
    /// just before its pass, so on a slow runner none has aged past the channel's bound.
    // Ignored on a Mac: on the CI runner the speaker worker ends early (the control link resets,
    // os error 54) for a reason not yet known; the test passes on Linux, where CI still runs it.
    #[cfg_attr(
        target_os = "macos",
        ignore = "the Mac CI runner ends the worker early (reset, os error 54); runs on Linux"
    )]
    #[test]
    fn speech_waiting_is_written_back_to_back_in_a_late_pass_never_split_by_silence() {
        let mut rig = Rig::start();
        rig.until("the clock starts", |rig| rig.started);
        // The clock the test moves does not drain the queue: it holds its prime and idle blocks.
        rig.until("the queue is topped up", |rig| {
            rig.blocks.lock().unwrap().len() >= 3
        });
        rig.settle();
        for batch in 1..=3usize {
            rig.send_chunks(2);
            // A late pass: 40 ms go by (960 frames drain, the queue is empty), then the loop wakes.
            rig.clock.fetch_add(40_000, Ordering::SeqCst);
            rig.until("the pair is written", |rig| {
                rig.speech_blocks() == batch * 2
            });
            rig.hold_authority = false;
            rig.settle();
            let blocks = rig.blocks.lock().unwrap().clone();
            let speech: Vec<usize> = (0..blocks.len()).filter(|at| blocks[*at]).collect();
            let (second, first) = (speech[speech.len() - 1], speech[speech.len() - 2]);
            assert_eq!(
                second,
                first + 1,
                "a block of silence between two blocks of speech (pair {batch}): {blocks:?}"
            );
        }
        rig.parent.control.send(Control::Stop).unwrap();
        let ended = rig.worker.take().unwrap().join().unwrap();
        assert_eq!(ended, Ok(()));
    }

    /// #7804, lamp-0c89 in an update's restart: the speaker held up past its authority's lease
    /// while the controller kept renewing it. Its authority lapsed ("silent until a fresh one"),
    /// and the next tick found the renewals queued meanwhile, more than its tight bound: it ended
    /// with "speaker control tick bound", and lamp-voice with it, so the update rolled back. Read
    /// as the capture worker reads a hold-up's backlog (#784), the newest renewal is the fresh
    /// authority, and the speaker goes on.
    #[cfg_attr(
        target_os = "macos",
        ignore = "the Mac CI runner ends the worker early (reset, os error 54); runs on Linux"
    )]
    #[test]
    fn a_speaker_held_up_past_its_authority_goes_on_with_the_renewals_queued_meanwhile() {
        let mut rig = Rig::start();
        rig.until("the clock starts", |rig| rig.started);
        rig.settle();
        // Held up past the rig's 1 s lease, a renewal every 20 ms queued behind it: about 60,
        // far past the tight bound of 8, and within the 1.5 s a hold-up may take.
        let hold = rig.hold.clone();
        let guard = hold.lock().unwrap();
        let held = Instant::now();
        let mut renewals = 0;
        while held.elapsed() < Duration::from_millis(1_200) {
            rig.renew();
            renewals += 1;
            std::thread::sleep(Duration::from_millis(20));
        }
        drop(guard);
        assert!(renewals > MAX_CONTROL, "{renewals} renewals queued");
        // A fresh authority after the hold-up, and the speaker still up for a while after it.
        rig.settle();
        let from = Instant::now();
        while from.elapsed() < Duration::from_millis(200) {
            rig.service();
            std::thread::sleep(Duration::from_millis(5));
        }
        rig.parent.control.send(Control::Stop).unwrap();
        let ended = rig.worker.take().unwrap().join().unwrap();
        assert_eq!(ended, Ok(()));
    }

    /// Service the rig for `ms`, as the controller and a capture side do between steps.
    fn serve_for(rig: &mut Rig, ms: u64) {
        let from = Instant::now();
        while from.elapsed() < Duration::from_millis(ms) {
            rig.service();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The clock started on epoch 1, then a lapsed authority (#1178), as a held turn's cut
    /// revokes both audio workers (#4332): the device stops, the speaker reports the reset to
    /// epoch 2 and, on the fresh authority given here, primes it. From that authority on, the
    /// capture side is held up: nothing it is sent is read, as a capture worker stopped (the
    /// kit's SIGSTOP on lamp-06c1, #9069).
    fn a_later_prime_with_capture_held_up(rig: &mut Rig) {
        rig.until("the clock starts", |rig| rig.started);
        rig.settle();
        rig.lease_us = 50_000;
        rig.renew();
        rig.hold_authority = true;
        rig.until("the authority lapses", |rig| !rig.clock_resets.is_empty());
        assert_eq!(rig.clock_resets, [2]);
        rig.lease_us = 1_000_000;
        rig.capture_held = true;
        rig.hold_authority = false;
        rig.renew();
    }

    /// How the speaker worker ended, within 2 s, servicing nothing meanwhile: its authority, the
    /// rig's second, outlasts that.
    fn ended(rig: &mut Rig) -> String {
        let from = Instant::now();
        while !rig.worker.as_ref().unwrap().is_finished() {
            assert!(
                from.elapsed() < Duration::from_secs(2),
                "the speaker is still running"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        match rig.worker.take().unwrap().join().unwrap() {
            Ok(()) => "ended without an error".to_owned(),
            Err(error) => error,
        }
    }

    /// #9069, lamp-06c1 at 11:55:01 on 30 Nov, switch off: a capture held up past a later
    /// epoch's 100 ms barrier ends the speaker on `BarrierTimeout`, as before the switch.
    #[cfg_attr(
        target_os = "macos",
        ignore = "the Mac CI runner ends the worker early (reset, os error 54); runs on Linux"
    )]
    #[test]
    fn a_capture_held_up_past_a_later_prime_ends_the_speaker_with_the_switch_off() {
        let mut rig = Rig::start_with(false);
        a_later_prime_with_capture_held_up(&mut rig);
        let error = ended(&mut rig);
        assert!(
            error.contains("BarrierTimeout") && error.contains("epoch=2"),
            "{error}"
        );
    }

    /// R1 (#9069), lamp-06c1 at 11:55:01 on 30 Nov: a 250 ms stall of the capture worker came
    /// 60 ms before its held turn was cut, so capture was still stopped for about 190 ms after the
    /// speaker's re-prime. With `LAMP_VOICE_STALL_KEEPS_VOICE=on` the speaker whose epoch 2 prime
    /// is not answered in 100 ms primes epoch 3; capture, back 150 ms after the first prime, takes
    /// the first only to chain the epochs and answers the second; its clock starts within 200 ms
    /// of the capture going on, and the speaker never ends.
    #[cfg_attr(
        target_os = "macos",
        ignore = "the Mac CI runner ends the worker early (reset, os error 54); runs on Linux"
    )]
    #[test]
    fn a_capture_held_up_past_a_later_prime_is_primed_once_more_with_the_switch() {
        let mut rig = Rig::start_with(true);
        a_later_prime_with_capture_held_up(&mut rig);
        serve_for(&mut rig, 150);
        rig.capture_held = false;
        let back = Instant::now();
        rig.until("a clock starts again", |rig| rig.started_epochs.len() >= 2);
        let heard_again = back.elapsed();
        assert_eq!(rig.started_epochs, [1, 3], "primes {:?}", rig.primes);
        assert_eq!(rig.primes, [1, 2, 3]);
        assert!(
            rig.reference_faults.is_empty(),
            "{:?}",
            rig.reference_faults
        );
        assert!(
            heard_again < Duration::from_millis(200),
            "the clock started {heard_again:?} after capture went on"
        );
        // Up a while after it, then stopped as usual.
        serve_for(&mut rig, 200);
        rig.parent.control.send(Control::Stop).unwrap();
        let ended = rig.worker.take().unwrap().join().unwrap();
        assert_eq!(ended, Ok(()));
    }

    /// #9069: the prime again is one. A capture held up past both barriers (400 ms) still ends
    /// the speaker on `BarrierTimeout`, on the epoch it primed again.
    #[cfg_attr(
        target_os = "macos",
        ignore = "the Mac CI runner ends the worker early (reset, os error 54); runs on Linux"
    )]
    #[test]
    fn a_capture_held_up_past_the_prime_again_still_ends_the_speaker_with_the_switch() {
        let mut rig = Rig::start_with(true);
        a_later_prime_with_capture_held_up(&mut rig);
        let error = ended(&mut rig);
        assert!(
            error.contains("BarrierTimeout") && error.contains("epoch=3"),
            "{error}"
        );
    }

    /// R4 (#9069, the first builder's 13:08): after the stall and the prime again, the lamp's
    /// next line is in the reference capture cancels it against: every render packet after the
    /// new clock's start is of that clock's epoch, in order, its cursor going on from the prime
    /// with no hole, and the reference capture assembles takes each, so its own voice is
    /// cancelled, never heard back as input.
    #[cfg_attr(
        target_os = "macos",
        ignore = "the Mac CI runner ends the worker early (reset, os error 54); runs on Linux"
    )]
    #[test]
    fn after_the_prime_again_the_lamps_next_line_is_in_the_started_epochs_reference() {
        let mut rig = Rig::start_with(true);
        a_later_prime_with_capture_held_up(&mut rig);
        serve_for(&mut rig, 150);
        rig.capture_held = false;
        rig.until("a clock starts again", |rig| rig.started_epochs.len() >= 2);
        rig.settle();
        rig.send_chunks(2);
        rig.clock.fetch_add(40_000, Ordering::SeqCst);
        rig.until("the line is written", |rig| rig.speech_blocks() == 2);
        rig.hold_authority = false;
        rig.settle();
        assert!(
            rig.reference_faults.is_empty(),
            "{:?}",
            rig.reference_faults
        );
        let after: Vec<_> = rig
            .rendered
            .iter()
            .filter(|packet| packet.playback_epoch == 3)
            .collect();
        // Epoch 2's clock never started: nothing of it is in the reference.
        assert!(rig.rendered.iter().all(|packet| packet.playback_epoch != 2));
        assert!(
            after.iter().filter(|packet| packet.speech).count() >= 2,
            "the line's packets: {after:?}"
        );
        assert_eq!(after[0].first_sample, PRIME_FRAMES as u64);
        assert_eq!(after[0].sequence, 1);
        for pair in after.windows(2) {
            assert_eq!(pair[1].sequence, pair[0].sequence + 1);
            assert_eq!(pair[1].first_sample, pair[0].first_sample + pair[0].frames);
        }
        assert_eq!(rig.assembly.timing().playback_epoch, 3);
        rig.parent.control.send(Control::Stop).unwrap();
        let ended = rig.worker.take().unwrap().join().unwrap();
        assert_eq!(ended, Ok(()));
    }
}
