//! Word-free owner observations. No provider text or audio-arrival flags enter
//! this ledger. Accepted PCM is a device boundary, never acoustic evidence.
use lamp_audio::ownership::PlaybackCursor;
use lamp_ipc::action_evidence::{Reporter, Ticket};
use lamp_msgs::{
    ActionCapability, ActionEffect, ActionEffectKind, ActionEffectResult, ActionOrigin,
    ActionServer, ActionSpeechContext, ActionStopPhase,
};
use lamp_turn_owner::TurnOwner;

const WINDOW_US: u64 = 30_000_000;
const HAND_CAPACITY: usize = 64;
pub(crate) const CAPABILITIES: &[ActionCapability] = &[
    ActionCapability::PlaybackStop,
    ActionCapability::SpeechContext,
];

#[derive(Clone, Copy)]
struct Segment {
    owner: TurnOwner,
    sequence: u64,
    end: PlaybackCursor,
    accepted_us: u64,
    drained_us: Option<u64>,
    receipt_due_us: u64,
}

/// One current segment suffices: older drained segments cannot be more recent.
/// An evidence fault poisons the cycle. Only a new supervised cycle resets it;
/// neither elapsed time nor a reset event repairs missing device provenance.
#[derive(Default)]
pub(crate) struct Ledger {
    segment: Option<Segment>,
    last_observed_us: u64,
    last_receipt_us: u64,
    failed: bool,
}

impl Ledger {
    pub(crate) fn invalidate(&mut self) {
        self.failed = true;
    }

    fn receipt_time(&mut self, at: u64, now: u64) -> bool {
        if at == 0 || at < self.last_receipt_us || at > now {
            self.invalidate();
            return false;
        }
        self.last_receipt_us = at;
        true
    }

    /// Called only after matching the original pending chunk and owner. Still
    /// validates cursors/times when the optional PlaybackMask is disabled.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn accepted(
        &mut self,
        owner: TurnOwner,
        sequence: u64,
        first: PlaybackCursor,
        end: PlaybackCursor,
        frames: usize,
        queued_frames: usize,
        at: u64,
        queue_at: u64,
        now: u64,
    ) {
        // Missing drain/acceptance reports never leave Speaking latched
        // forever. This is a receipt deadline, not an estimated speech end.
        let due = (queued_frames as u64)
            .checked_mul(1_000_000)
            .map(|us| us.div_ceil(u64::from(lamp_audio::RENDER_RATE)))
            .and_then(|us| queue_at.checked_add(us))
            .and_then(|us| us.checked_add(100_000));
        if !self.receipt_time(at, now)
            || due.is_none()
            || sequence == 0
            || frames == 0
            || first.epoch == 0
            || first.epoch != end.epoch
            || end.frame.checked_sub(first.frame) != Some(frames as u64)
            || queue_at < at
            || queue_at > now
            || self.segment.is_some_and(|old| {
                old.end.epoch != first.epoch
                    || old.end.frame > first.frame
                    || (old.drained_us.is_none() && (old.owner != owner || at > old.receipt_due_us))
                    || (old.owner == owner && sequence < old.sequence)
            })
        {
            self.invalidate();
            return;
        }
        self.segment = Some(Segment {
            owner,
            sequence,
            end,
            accepted_us: at,
            drained_us: None,
            receipt_due_us: due.unwrap_or(0),
        });
    }

    pub(crate) fn drained(
        &mut self,
        owner: TurnOwner,
        sequence: u64,
        end: PlaybackCursor,
        at: u64,
        now: u64,
    ) {
        if !self.receipt_time(at, now) {
            return;
        }
        let Some(segment) = self.segment.as_mut() else {
            self.invalidate();
            return;
        };
        if segment.owner != owner
            || segment.sequence != sequence
            || segment.end != end
            || at < segment.accepted_us
            || (segment.drained_us.is_none() && at > segment.receipt_due_us)
        {
            self.invalidate();
            return;
        }
        // Final retirement can repeat the same drained cursor. It must not
        // move the segment's end forward to a later final-completion time.
        if segment.drained_us.is_none() {
            segment.drained_us = Some(at);
        }
    }

    pub(crate) fn context(&mut self, at: u64) -> ActionSpeechContext {
        if at == 0 || at < self.last_observed_us || at < self.last_receipt_us {
            self.invalidate();
        }
        self.last_observed_us = at;
        if self
            .segment
            .is_some_and(|s| s.drained_us.is_none() && at > s.receipt_due_us)
        {
            self.invalidate();
        }
        if self.failed {
            return ActionSpeechContext::Unknown;
        }
        let Some(segment) = self.segment else {
            return ActionSpeechContext::Unknown;
        };
        match segment.drained_us {
            None => ActionSpeechContext::Speaking,
            Some(end) if at - end <= WINDOW_US => ActionSpeechContext::EndedWithin30s,
            Some(_) => ActionSpeechContext::OutsideWindow,
        }
    }
}

pub(crate) struct Evidence {
    pub(crate) reporter: Reporter,
    pub(crate) ledger: Ledger,
}
impl Evidence {
    pub(crate) fn from_environment() -> Option<Self> {
        let reporter = Reporter::from_environment(ActionServer::Voice, CAPABILITIES);
        reporter.enabled().then(|| Self {
            reporter,
            ledger: Ledger::default(),
        })
    }
    pub(crate) fn restart(&mut self) {
        self.reporter.source_known(false);
        self.ledger = Ledger::default();
    }
    pub(crate) fn invalidate(&mut self) {
        self.ledger.invalidate();
        self.reporter.source_known(false);
    }
    pub(crate) fn cancellation(&mut self, receipt_pending: bool) -> PendingCancellation {
        let ticket = self
            .reporter
            .begin(ActionEffectKind::Stop, ActionOrigin::Physical);
        let context = self.ledger.context(ticket.at_us());
        let context = if receipt_pending {
            ActionSpeechContext::Unknown
        } else {
            context
        };
        PendingCancellation { ticket, context }
    }
}

pub(crate) struct PendingCancellation {
    ticket: Ticket,
    context: ActionSpeechContext,
}
impl PendingCancellation {
    /// Only after hand::cancel succeeds. One operation, even when a batch
    /// contained several requests. A later Tap never emits another Stop.
    pub(crate) fn accepted(self, cancelled_turn: bool) {
        let at = self.ticket.at_us();
        let mut effect = ActionEffect::unknown(ActionEffectKind::Stop, ActionOrigin::Physical);
        effect.speech_context = self.context;
        effect.stop_phase = ActionStopPhase::CancellationAccepted;
        effect.effect_result = if cancelled_turn {
            ActionEffectResult::Applied
        } else {
            ActionEffectResult::NoChange
        };
        self.ticket.finish_at(effect, at);
    }
}

/// Exists only while reporting is enabled and this coordinator owns the path.
/// Tickets preserve each deduplicated event before poll's boolean aggregation.
/// No contact IDs/names are copied. Touch and Tap remain separate stages: only
/// the cancellation operation reports Stop, and Tap never asserts it caused it.
pub(crate) struct HandReports {
    reporter: Reporter,
    pending: Vec<(Ticket, ActionEffectKind)>,
}
impl HandReports {
    pub(crate) fn new(reporter: Reporter) -> Self {
        Self {
            reporter,
            pending: Vec::with_capacity(HAND_CAPACITY),
        }
    }
    pub(crate) fn observe(&mut self, kind: ActionEffectKind) {
        let ticket = self.reporter.begin(kind, ActionOrigin::Physical);
        if self.pending.len() < HAND_CAPACITY {
            self.pending.push((ticket, kind));
        } else {
            self.reporter.source_known(false);
        }
        // A full buffer drops the reserved ticket and counts rejection.
    }
    pub(crate) fn finish(&mut self, evidence: &mut Evidence, receipt_pending: bool) {
        for (ticket, kind) in self.pending.drain(..) {
            let at = ticket.at_us();
            let mut effect = ActionEffect::unknown(kind, ActionOrigin::Physical);
            effect.speech_context = evidence.ledger.context(at);
            if receipt_pending {
                effect.speech_context = ActionSpeechContext::Unknown;
            }
            if kind == ActionEffectKind::Stop {
                effect.stop_phase = ActionStopPhase::Recognized;
            }
            ticket.finish_at(effect, at);
        }
        // Other spoken/control stop paths and muted waits are not covered by
        // this owner hook. Never turn partial counts into complete coverage.
        evidence.reporter.source_known(false);
    }
}
