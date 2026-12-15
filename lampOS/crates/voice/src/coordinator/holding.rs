//! Quiet admission for a care follow-up after an interruption.
use super::{InputAdmission, MonoTime, Snapshot, reminder_quiet};
use crate::turn_taking::PlaybackMask;

pub(super) struct Gates<'a> {
    pub at_us: u64,
    pub cycle_started_us: u64,
    pub last_speech_us: u64,
    pub last_capture_us: Option<u64>,
    pub session: Option<u64>,
    pub snapshot: &'a Snapshot,
    pub admission: &'a InputAdmission,
    pub playback: &'a PlaybackMask,
    pub speaker_pending: bool,
    pub submission_draining: bool,
}

/// Whether a written continuation may begin now: nothing queued or owed to
/// the speaker, no input, a fresh second of quiet (`last_speech_us` is the
/// continuation's own last speech) and the speaker's tail played.
pub(super) fn ready(gates: &Gates<'_>, queue_empty: bool, last_speech_us: u64) -> bool {
    queue_empty
        && !gates.speaker_pending
        && gates.admission.idle_for_reminder()
        && !gates.submission_draining
        && gates
            .snapshot
            .listening_ready(MonoTime::from_micros(gates.at_us))
        && reminder_quiet(
            gates.at_us,
            gates.cycle_started_us,
            gates.last_speech_us.max(last_speech_us),
            gates.last_capture_us,
        )
        && gates.playback.available(gates.at_us)
}
