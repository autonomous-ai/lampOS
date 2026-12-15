//! Input continuity for a sentence. Capture waits for a certified playback
//! clock after a reopen. The coordinator cuts the current sentence across a
//! dropped frame, an expired input lease or a restarted microphone. A stall
//! cannot extend authority, even while the worker tries to recover.
use crate::wire::ReferenceTiming;
use lamp_msgs::audio_continuity::Stamp;
use lamp_turn_owner::Snapshot;
use std::io;

/// Evidence cannot describe a future frame or renew a stale microphone lease.
pub(crate) fn accepts_evidence(frame: Stamp, produced_at_us: u64, now_us: u64) -> bool {
    produced_at_us >= frame.at_us && frame.live(now_us)
}

/// A capture that stops for less than this is a gap, not the end of the
/// voice: its late frames are dropped and it goes on. On lamp-4ace the
/// kernel re-tuning the SD/MMC hosts held the microphone's USB reads for
/// about 0.3 s some eleven times a day, and each ended the whole voice
/// (#784). The lease itself still lapses at `INPUT_LEASE_US`, so nothing is
/// retained or admitted while the capture is stalled.
pub(crate) const CAPTURE_GAP_US: u64 = 1_500_000;
/// How long before a held turn's lease lapses the coordinator cuts that
/// turn as a capture gap (#4332). While a turn is held every worker's lease
/// is clipped to the input leases, the last kept frame's read time +
/// `INPUT_LEASE_US`, and renewing it does not move that until a newer frame
/// is kept. On lamp-e82d frames stopped being kept during a turn, every
/// lease lapsed before the turn was cut, and the privacy worker ended on its
/// lapsed granting lease (fail-closed, as it must) and the voice with it.
/// Cut this much early, the revocation reaches the workers as authority
/// withdrawn, never lapsed: 40 ms is two 20 ms publish ticks, so it is
/// published at least ~35 ms ahead even at the coordinator's slowest 5 ms
/// pass. It cuts only a turn whose newest kept frame is 60 ms old, six
/// 10 ms blocks with none kept; nothing is extended, and the microphone
/// still closes when the last frame's lease ends.
pub(crate) const HELD_TURN_LEASE_MARGIN_US: u64 = 40_000;
/// Whether `snapshot` holds a turn whose lease, clipped to the input
/// leases, ends within [`HELD_TURN_LEASE_MARGIN_US`] of its issue (#4332).
/// A held turn's lease has not lapsed: the controller revokes the turn
/// when an input lease does.
pub(crate) fn held_turn_lease_ending(snapshot: Snapshot) -> bool {
    snapshot.owner().is_some()
        && snapshot.expires_at().as_micros()
            <= snapshot
                .issued_at()
                .as_micros()
                .saturating_add(HELD_TURN_LEASE_MARGIN_US)
}

/// How long a reopen waits for the clock before its frames are counted as
/// dropped past the wait.
pub const WAIT_US: u64 = 500_000;

/// How long after a reopen a clock that has not started is recovered by a
/// fresh reopen, and how long after that reopen it ends capture. Both are
/// inside the coordinator's own 1.5 s retention heartbeat counted from the
/// last kept frame ([`CAPTURE_GAP_US`]), which ends the voice
/// first if neither has.
pub const RECOVER_US: u64 = 800_000;

/// The error the coordinator's check ended the voice with, kept for the
/// exit that a failed recovery ends in.
pub const UNSTARTED_ERROR: &str = "capture frame preceded certified running reference clock";

/// The reason of the `CaptureGap` capture sends when its reopen hold
/// closes the microphone for a clock that has not come.
pub const CLOCK_NOT_STARTED: &str = "ClockNotStarted";

/// What the capture worker does about a clock that has not come.
#[derive(Debug, PartialEq, Eq)]
pub enum Recovery {
    /// Close the microphone as a gap and reopen it under the next fresh
    /// authority; with the journal line.
    Reopen(String),
    /// End capture with [`UNSTARTED_ERROR`]; with the journal line.
    Exit(String),
}

/// Whether a frame's reference timing says the clock it was cancelled
/// against has not started: no playback epoch yet, or the first frame of a
/// microphone epoch with no clock start. The coordinator's check.
pub fn unstarted(frame_sequence: u64, reference: &ReferenceTiming) -> bool {
    reference.playback_epoch == 0
        || (frame_sequence == 1 && reference.clock_started_at_us.is_none())
}

/// The capture worker's side: after a reopen, frames are held back until
/// the current playback epoch's clock has started.
#[derive(Debug, Default)]
pub struct ReopenHold {
    /// Since when a reopen has waited for the clock.
    waiting_since: Option<u64>,
    /// Frames held back inside the wait, and past it, since the last line.
    held: u64,
    past_wait: u64,
    /// The wait's bound was passed and said.
    overran: bool,
    /// The recovery's reopen has been asked for: the next bound ends
    /// capture.
    recovering: bool,
    /// The recovery has closed the microphone and its reopen has not come
    /// yet: that reopen starts step 2's clock.
    recovery_reopen_owed: bool,
    /// The last reopen's wait, for its line: from the reopen to the clock's
    /// start, in ms.
    waited_ms: Option<u64>,
    /// The last reopen, until a clock started after it: a re-prime soon
    /// after it is held as the reopen is.
    last_reopen_at: Option<u64>,
}

impl ReopenHold {
    /// The microphone reopened after a gap, at `at_us`. A reopen during a
    /// wait starts step 1's clock again; once the recovery's reopen has
    /// been made, a further reopen leaves step 2's clock where it is, so
    /// the hold ends within [`RECOVER_US`] of the recovery's reopen
    /// however many stalls come in it. `recovering` is cleared only by a
    /// started clock.
    pub fn reopened(&mut self, at_us: u64) {
        self.last_reopen_at = Some(at_us);
        if !self.recovering || std::mem::take(&mut self.recovery_reopen_owed) {
            self.waiting_since = Some(at_us);
            self.overran = false;
        }
    }

    /// The speaker re-primed at `at_us`. Within [`RECOVER_US`] of a reopen
    /// whose clock has not yet started after it, the re-prime is the
    /// reopen's, and its blocks are held as the reopen's are, its bounds
    /// counted from the reopen. Otherwise nothing: a re-prime at a
    /// cancelled answer keeps the two blocks before the start notice.
    pub fn primed(&mut self, at_us: u64) {
        if self.waiting_since.is_none()
            && let Some(reopen) = self.last_reopen_at
            && at_us.saturating_sub(reopen) < RECOVER_US
        {
            self.waiting_since = Some(reopen);
            self.overran = false;
        }
    }

    /// Whether blocks are being held back for the clock.
    pub fn waiting(&self) -> bool {
        self.waiting_since.is_some()
    }

    /// Each pass, whether the clock that a reopen waits for has come, and
    /// if not, what its bounds call for. Once a recovery's reopen is asked
    /// for, the wait starts again at that reopen.
    pub fn due(&mut self, reference: &ReferenceTiming, at_us: u64) -> Option<Recovery> {
        let since = self.waiting_since?;
        if reference.playback_epoch != 0 && reference.clock_started_at_us.is_some() {
            return None;
        }
        // Step 1's reopen has not come: step 2 counts only from it, so a
        // slow fresh authority never cuts the recovery short. A reopen that
        // never comes ends at the gap's own 1.5 s bound (the worker's
        // `REOPEN_US`, the coordinator's retention heartbeat from the gap's
        // `closed_at_us`).
        if self.recovery_reopen_owed {
            return None;
        }
        let waited = at_us.saturating_sub(since);
        if waited < RECOVER_US {
            return None;
        }
        let dropped = std::mem::take(&mut self.held) + std::mem::take(&mut self.past_wait);
        if self.recovering {
            return Some(Recovery::Exit(format!(
                "lamp-voice: capture: the speaker's clock has not started {} ms after the recovery's reopen, {dropped} blocks dropped since; recovery step 2: capture ends",
                waited / 1_000
            )));
        }
        // Still waiting through the recovery's own close and reopen: the
        // hold, never the 100 ms prime barrier, bounds the clock until a
        // start or step 2 (the ARM64 run on #8011: a `BarrierTimeout` right
        // after step 1).
        self.recovering = true;
        self.recovery_reopen_owed = true;
        self.waiting_since = Some(at_us);
        self.overran = false;
        Some(Recovery::Reopen(format!(
            "lamp-voice: capture: the speaker's clock has not started {} ms after a reopen, {dropped} blocks dropped; recovery step 1: the microphone is reopened under a fresh authority",
            waited / 1_000
        )))
    }

    /// Whether a frame cancelled against `reference` may be sent at `at_us`.
    /// After a reopen, one before the clock has started is dropped and
    /// counted: inside the wait as held, past it as dropped.
    pub fn takes(&mut self, reference: &ReferenceTiming, at_us: u64) -> bool {
        let Some(since) = self.waiting_since else {
            return true;
        };
        if reference.playback_epoch != 0
            && let Some(clock) = reference.clock_started_at_us
        {
            self.waiting_since = None;
            self.recovering = false;
            self.recovery_reopen_owed = false;
            self.waited_ms = Some(clock.saturating_sub(since) / 1_000);
            if self.last_reopen_at.is_some_and(|reopen| clock >= reopen) {
                self.last_reopen_at = None;
            }
            return true;
        }
        if at_us.saturating_sub(since) < WAIT_US {
            self.held += 1;
        } else {
            self.past_wait += 1;
        }
        false
    }

    /// A journal line, counts only: once when the wait passes its bound,
    /// and once when the clock has come after frames were held.
    pub fn line(&mut self) -> Option<String> {
        if self.waiting_since.is_some() {
            if self.past_wait > 0 && !self.overran {
                self.overran = true;
                return Some(format!(
                    "lamp-voice: capture: the speaker's clock has not started {} ms after a reopen; {} blocks held, dropping until it does",
                    WAIT_US / 1_000,
                    self.held
                ));
            }
            return None;
        }
        let waited_ms = self.waited_ms.take()?;
        let (held, past) = (
            std::mem::take(&mut self.held),
            std::mem::take(&mut self.past_wait),
        );
        Some(format!(
            "lamp-voice: capture: the speaker's clock started {waited_ms} ms after the reopen; {} blocks read before it were dropped, {past} of them past the {} ms wait",
            held + past,
            WAIT_US / 1_000
        ))
    }
}

/// What the coordinator does with a frame that failed only the
/// unstarted-clock check.
#[derive(Debug, PartialEq, Eq)]
pub enum Unstarted {
    /// End the voice at the boot barrier.
    Exit,
    /// Drop it as a gap's frame; with the line to journal, once per reopen.
    Drop(Option<String>),
}

/// The coordinator's side, a backstop to [`ReopenHold`].
#[derive(Debug, Default)]
pub(crate) struct Continuity {
    previous: Option<Stamp>,
    pub(crate) dropped: u64,
    pub(crate) closed: bool,
    pub(crate) cut: bool,
    /// A frame has passed the check: the first certified start is behind.
    certified: bool,
    /// The microphone epoch last said.
    said_epoch: Option<u64>,
}

/// A capture gap that has just ended, for one journal line.
#[derive(Debug, PartialEq)]
pub(crate) struct EndedGap {
    pub(crate) stalled_us: u64,
    pub(crate) dropped: u64,
}

impl std::fmt::Display for EndedGap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the microphone stalled {} ms; {} late frames dropped, listening again",
            self.stalled_us / 1_000,
            self.dropped
        )
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Arrival {
    Dropped,
    Kept,
    Resumed(EndedGap),
}

impl Continuity {
    /// Only live audio can renew capture. The next valid frame after a cut
    /// belongs to fresh detector history, even if the gap was very short.
    pub(crate) fn accept(&mut self, stamp: Stamp, now_us: u64) -> io::Result<Arrival> {
        if !stamp.live(now_us) {
            if now_us
                .checked_sub(stamp.at_us)
                .is_none_or(|age| age >= CAPTURE_GAP_US)
            {
                return Err(io::Error::other("capture became stale"));
            }
            self.dropped += 1;
            return Ok(Arrival::Dropped);
        }
        let previous = self.previous.replace(stamp);
        if !self.closed
            && !self.cut
            && self.dropped == 0
            && previous.is_none_or(|last| stamp.follows(last))
        {
            return Ok(Arrival::Kept);
        }
        self.closed = false;
        self.cut = false;
        Ok(Arrival::Resumed(EndedGap {
            stalled_us: previous.map_or(0, |last| stamp.at_us.saturating_sub(last.at_us)),
            dropped: std::mem::take(&mut self.dropped),
        }))
    }

    /// A frame passed the check.
    pub fn passed(&mut self) {
        self.certified = true;
    }

    /// A frame of microphone epoch `epoch` failed only the unstarted-clock
    /// check.
    pub fn failed(&mut self, epoch: u64) -> Unstarted {
        if !self.certified {
            return Unstarted::Exit;
        }
        if self.said_epoch == Some(epoch) {
            return Unstarted::Drop(None);
        }
        self.said_epoch = Some(epoch);
        Unstarted::Drop(Some(format!(
            "lamp-voice: a capture frame of microphone epoch {epoch} came before the speaker's clock had started again; dropped as a gap"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fresh_adjacent_blocks_keep_sentence_history() {
        let mut input = Continuity::default();
        let block = |sequence, at_us| Stamp { sequence, at_us };
        assert_eq!(input.accept(block(1, 10), 10).unwrap(), Arrival::Kept);
        assert_eq!(
            input.accept(block(2, 50_010), 50_010).unwrap(),
            Arrival::Kept
        );
        assert!(matches!(
            input.accept(block(4, 60_010), 60_010).unwrap(),
            Arrival::Resumed(_)
        ));
        assert!(matches!(
            input.accept(block(5, 110_011), 110_011).unwrap(),
            Arrival::Resumed(_)
        ));
        assert_eq!(
            input
                .accept(
                    block(6, 120_011),
                    120_011 + lamp_msgs::audio_continuity::INPUT_LEASE_US
                )
                .unwrap(),
            Arrival::Dropped
        );
        assert!(matches!(
            input.accept(block(7, 230_011), 230_011).unwrap(),
            Arrival::Resumed(EndedGap { dropped: 1, .. })
        ));
        assert!(input.accept(block(8, 240_011), 240_010).is_err());
        assert!(
            input
                .accept(block(8, 240_011), 240_011 + CAPTURE_GAP_US)
                .is_err()
        );
    }

    fn started(epoch: u64, at: Option<u64>) -> ReferenceTiming {
        ReferenceTiming {
            playback_epoch: epoch,
            clock_started_at_us: at,
            ..ReferenceTiming::default()
        }
    }

    #[test]
    fn the_check_is_the_coordinators() {
        assert!(unstarted(5, &started(0, Some(1))));
        assert!(unstarted(1, &started(2, None)));
        assert!(!unstarted(2, &started(2, None)));
        assert!(!unstarted(1, &started(2, Some(1))));
    }

    /// A re-prime during a reopen: sequence 1 and what follows it, read
    /// before `ClockStarted`, are held back and counted, and go once the
    /// clock has started; one line with the count.
    #[test]
    fn after_a_reopen_frames_wait_for_the_clock_and_are_counted() {
        let mut hold = ReopenHold::default();
        // Before any reopen nothing is held, even with no start.
        assert!(hold.takes(&started(1, None), 0));
        hold.reopened(1_000_000);
        // The speaker re-primed: epoch 2, its clock not started.
        for at in [1_000_000, 1_010_000, 1_020_000] {
            assert!(!hold.takes(&started(2, None), at));
            assert_eq!(hold.line(), None, "said only once the wait ends");
        }
        assert!(hold.takes(&started(2, Some(1_025_000)), 1_030_000));
        let line = hold.line().unwrap();
        assert!(
            line.contains("started 25 ms after the reopen; 3 blocks "),
            "{line}"
        );
        assert!(line.contains("0 of them past"), "{line}");
        assert_eq!(hold.line(), None);
        // Once started, a later re-prime with no reopen holds nothing back.
        assert!(hold.takes(&started(3, None), 1_040_000));
    }

    /// The 500 ms bound: past it the frames are still dropped and counted
    /// until the clock comes, said once at the bound and once at the end.
    #[test]
    fn past_the_wait_frames_are_dropped_and_counted_until_the_clock() {
        let mut hold = ReopenHold::default();
        hold.reopened(0);
        assert!(!hold.takes(&started(2, None), WAIT_US - 1));
        assert_eq!(hold.line(), None);
        assert!(!hold.takes(&started(2, None), WAIT_US));
        let bound = hold.line().unwrap();
        assert!(
            bound.contains("not started 500 ms after a reopen; 1 blocks held"),
            "{bound}"
        );
        assert!(!hold.takes(&started(2, None), WAIT_US + 10_000));
        assert_eq!(hold.line(), None, "the bound is said once");
        assert!(hold.takes(&started(2, Some(WAIT_US)), WAIT_US + 20_000));
        let end = hold.line().unwrap();
        assert!(
            end.contains("started 500 ms after the reopen; 3 blocks "),
            "{end}"
        );
        assert!(end.contains("2 of them past the 500 ms wait"), "{end}");
    }

    /// A clock that never starts after a reopen: recovered by a fresh
    /// reopen at the bound, said once, and if the clock still has not come
    /// within another bound, capture ends with the old error. It never ends
    /// in silence for good.
    #[test]
    fn a_clock_that_never_starts_is_recovered_then_ends_capture() {
        let mut hold = ReopenHold::default();
        let unstarted = started(2, None);
        hold.reopened(0);
        assert_eq!(hold.due(&unstarted, RECOVER_US - 1), None);
        assert!(!hold.takes(&unstarted, 100_000));
        let Some(Recovery::Reopen(line)) = hold.due(&unstarted, RECOVER_US) else {
            panic!("step 1 at the bound");
        };
        assert!(
            line.contains("800 ms after a reopen, 1 blocks dropped; recovery step 1"),
            "{line}"
        );
        // Still waiting through the recovery's close: the hold, not the
        // prime barrier, bounds it.
        assert!(hold.waiting());
        assert!(!hold.takes(&unstarted, RECOVER_US + 10_000));
        let reopened = RECOVER_US + 50_000;
        hold.reopened(reopened);
        assert_eq!(hold.due(&unstarted, reopened + RECOVER_US - 1), None);
        let Some(Recovery::Exit(line)) = hold.due(&unstarted, reopened + RECOVER_US) else {
            panic!("step 2 ends capture");
        };
        assert!(line.contains("recovery step 2"), "{line}");
        assert_eq!(
            UNSTARTED_ERROR,
            "capture frame preceded certified running reference clock"
        );
    }

    /// Step 2 waits for step 1's reopen however slow its fresh authority:
    /// the 800 ms count starts at the reopen, not at step 1.
    #[test]
    fn step_2_waits_for_the_recoverys_reopen() {
        let mut hold = ReopenHold::default();
        let unstarted = started(2, None);
        hold.reopened(0);
        let step1 = RECOVER_US;
        assert!(matches!(
            hold.due(&unstarted, step1),
            Some(Recovery::Reopen(_))
        ));
        assert_eq!(hold.due(&unstarted, step1 + RECOVER_US + 1), None);
        assert_eq!(hold.due(&unstarted, step1 + 10 * RECOVER_US), None);
        assert!(hold.waiting());
        let reopened = step1 + RECOVER_US + 100_000;
        hold.reopened(reopened);
        assert_eq!(hold.due(&unstarted, reopened + RECOVER_US - 1), None);
        let Some(Recovery::Exit(line)) = hold.due(&unstarted, reopened + RECOVER_US) else {
            panic!("step 2 from the reopen");
        };
        assert!(
            line.contains("800 ms after the recovery's reopen"),
            "{line}"
        );
    }

    /// A recovery whose reopen brings the clock goes on, and the next
    /// reopen starts again at step 1.
    #[test]
    fn a_recovery_that_brings_the_clock_goes_on() {
        let mut hold = ReopenHold::default();
        hold.reopened(0);
        assert!(matches!(
            hold.due(&started(2, None), RECOVER_US),
            Some(Recovery::Reopen(_))
        ));
        hold.reopened(RECOVER_US + 10_000);
        assert_eq!(hold.due(&started(3, Some(1)), 3 * RECOVER_US), None);
        assert!(hold.takes(&started(3, Some(1)), 3 * RECOVER_US));
        hold.reopened(4 * RECOVER_US);
        assert!(matches!(
            hold.due(&started(4, None), 5 * RECOVER_US),
            Some(Recovery::Reopen(_))
        ));
    }

    /// A reopen with the clock running sends at once; its line says the
    /// clock waited for nothing, so every reopen's wait is journalled.
    #[test]
    fn a_reopen_with_the_clock_running_waits_for_nothing() {
        let mut hold = ReopenHold::default();
        hold.reopened(5_000);
        assert!(hold.takes(&started(1, Some(1)), 5_000));
        let line = hold.line().unwrap();
        assert!(
            line.contains("started 0 ms after the reopen; 0 blocks"),
            "{line}"
        );
        assert_eq!(hold.line(), None);
    }

    /// Twelve's P3b on #8011: a reopen during the wait starts step 1 again;
    /// after the recovery's reopen a further one leaves step 2's clock, so
    /// the total stays bounded; only a started clock clears it.
    #[test]
    fn a_reopen_in_the_wait_restarts_step_1_but_not_step_2() {
        let mut hold = ReopenHold::default();
        let unstarted = started(2, None);
        hold.reopened(0);
        hold.reopened(500_000);
        assert_eq!(
            hold.due(&unstarted, RECOVER_US),
            None,
            "step 1 from the new reopen"
        );
        assert!(matches!(
            hold.due(&unstarted, 500_000 + RECOVER_US),
            Some(Recovery::Reopen(_))
        ));
        let recovery = 2 * RECOVER_US;
        hold.reopened(recovery);
        hold.reopened(recovery + 400_000);
        assert!(
            matches!(
                hold.due(&unstarted, recovery + RECOVER_US),
                Some(Recovery::Exit(_))
            ),
            "step 2 counts from the recovery's reopen"
        );
    }

    /// A re-prime right after a reopen whose first block went with the old
    /// clock is held as the reopen is; one long after it, or with no
    /// reopen, holds nothing.
    #[test]
    fn a_reprime_soon_after_a_reopen_is_held() {
        let mut hold = ReopenHold::default();
        hold.primed(10);
        assert!(!hold.waiting(), "no reopen");
        hold.reopened(1_000);
        assert!(
            hold.takes(&started(1, Some(1)), 1_000),
            "the old clock runs"
        );
        hold.primed(30_000);
        assert!(hold.waiting());
        assert!(!hold.takes(&started(2, None), 40_000));
        assert!(hold.takes(&started(2, Some(300_000)), 300_000));
        assert!(
            hold.line()
                .unwrap()
                .contains("started 299 ms after the reopen; 1 blocks")
        );
        // That clock started after the reopen: a later re-prime is not it.
        hold.primed(320_000);
        assert!(!hold.waiting());
        let mut late = ReopenHold::default();
        late.reopened(0);
        assert!(late.takes(&started(1, Some(1)), 0));
        late.primed(RECOVER_US);
        assert!(!late.waiting());
    }

    /// Mid-run, an unstarted frame is a gap's drop, said once per reopen,
    /// however many come: there is no count that ends the voice.
    #[test]
    fn mid_run_unstarted_frames_are_dropped_and_said_once_per_reopen() {
        let mut frames = Continuity::default();
        frames.passed();
        let Unstarted::Drop(Some(line)) = frames.failed(2) else {
            panic!("the first of epoch 2 is said");
        };
        assert!(line.contains("microphone epoch 2"), "{line}");
        for _ in 0..100 {
            assert_eq!(frames.failed(2), Unstarted::Drop(None));
        }
        frames.passed();
        assert!(matches!(frames.failed(3), Unstarted::Drop(Some(_))));
    }

    /// Before the first certified start, the boot barrier's exit is
    /// unchanged.
    #[test]
    fn at_boot_the_exit_is_unchanged() {
        let mut frames = Continuity::default();
        assert_eq!(frames.failed(1), Unstarted::Exit);
    }
}
