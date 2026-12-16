//! Inert required-face transaction core for #8971.
//!
//! No runtime caller, sensor permission, speech, light, socket or storage worker
//! is installed here. Effects are intents for a future versioned adapter. That
//! adapter must check current authority again at the final output boundary and
//! serialize storage work off the interaction thread. A trusted caller supplies
//! fresh boot/attempt IDs and the current durable reset/privacy authority.
//!
//! The storage executor must execute each permitted write token at most once and
//! retain its result until consumed. Losing a result does not authorize a second
//! worker: stop/join the old executor, drain queued copies, then attest quiescence
//! before reload/rewrite recovery. A timeout or disconnected channel is not that
//! proof. Privacy/reset authority must already be durable before invalidation;
//! the journal may still drain an older write before its tombstone is durable.
//!
//! Begin, Query and Cancel are exact-binding/attempt, idempotent transport intents.
//! A repeated Begin resumes the same transaction, never allocates another person
//! or changes its binding. The caller owns a finite retry/backoff policy; this
//! core has no timer, background loop or transport. Authoritative absence is a
//! typed lookup result, never inferred from silence, disconnection or a timeout.
pub mod driver;
pub mod proof;
pub mod store;

use lamp_turn_owner::BootId;
pub use proof::{Attempt, Authority, Binding, Receipt};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

const SCHEMA: u8 = 1;
pub const MAX_CAUSES: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    NoticeOwed,
    DispatchPending,
    Collecting,
    AwaitingLookBack,
    Verifying,
    CommitPending,
    Reconciling,
    VerifiedReceipt,
    ReleasePending,
    RedoReady,
    Invalidated,
    Fault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Disabled,
    Idle,
    RecoveryHold,
    StorageUnknown,
    StorageFault,
    Saving,
    Active(Phase),
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeakingEvidence {
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Started,
    NoticeWhole,
    NoticeInterrupted,
    Collecting,
    AwaitingLookBack,
    Verifying,
    CommitPending,
    TransportLost,
    EyesUnavailable,
    VerificationRefused(proof::Rejection),
    VerifiedReceipt,
    LocalWriteFailed,
    LocalWriteUncertain,
    StorageReconciled,
    StorageRetry,
    AuthoritativeAbsent,
    Restored,
    Cancelled,
    PrivacyClosed,
    Reset,
    Forgotten,
    CueOwed(proof::Cue),
    CueStarted(proof::Cue),
    CueWhole(proof::Cue),
    CueInterrupted(proof::Cue),
    RedoRequested,
    Released,
    RedoCancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CauseEntry {
    pub sequence: u64,
    pub cause: Cause,
}

/// A complete playback receipt, not text generation or a turn-start event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoticeToken {
    binding: Binding,
    voice_boot: BootId,
    turn: u64,
    revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Notice {
    token: NoticeToken,
    finished_us: u64,
}

/// The two once-only spoken recipe cues have bounded durable delivery state.
/// Started means permission to present was durable, not that any sound played.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CueState {
    Owed,
    Started,
    Whole,
    Incomplete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CueToken {
    ticket: proof::CueTicket,
    voice_boot: BootId,
    revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CueRecord {
    pub ticket: proof::CueTicket,
    pub state: CueState,
    started: Option<CueToken>,
    pub whole: Option<proof::WholePlayback>,
}

fn cue_index(cue: proof::Cue) -> Option<usize> {
    match cue {
        proof::Cue::Notice => None,
        proof::Cue::Closer => Some(0),
        proof::Cue::Turn => Some(1),
    }
}

/// One bounded local record. It contains no names, audio, pictures or prints.
/// Target digests and receipts are local bindings, not authentication tokens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    schema: u8,
    binding: Binding,
    revision: u64,
    phase: Phase,
    notice: Option<Notice>,
    receipt: Option<Receipt>,
    /// Exact pre-invalidation Eyes binding. Its authority must not be replaced
    /// by the new authority when replaying cancellation after a crash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cancel_binding: Option<Binding>,
    #[serde(default)]
    cues: [Option<CueRecord>; 2],
    /// Only an explicitly confirmed parent redo sets this. It survives a
    /// crash until the completion reservation or exact active ticket is closed.
    #[serde(default)]
    redo: bool,
    speaking: SpeakingEvidence,
    cause_sequence: u64,
    causes: Vec<CauseEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckpointError {
    Size,
    Encoding,
    Version,
    Invariant,
    Exhausted,
}

fn digest(bytes: &[u8]) -> store::Digest {
    Sha256::digest(bytes).into()
}

impl Checkpoint {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn binding(&self) -> &Binding {
        &self.binding
    }

    pub fn causes(&self) -> &[CauseEntry] {
        &self.causes
    }

    pub fn speaking(&self) -> SpeakingEvidence {
        self.speaking
    }

    pub fn cancel_binding(&self) -> Option<&Binding> {
        self.cancel_binding.as_ref()
    }

    pub fn cue(&self, cue: proof::Cue) -> Option<&CueRecord> {
        self.cues.get(cue_index(cue)?)?.as_ref()
    }

    pub fn has_receipt(&self) -> bool {
        self.receipt.is_some()
    }

    pub fn receipt_id(&self) -> Option<BootId> {
        self.receipt.as_ref().map(|receipt| receipt.receipt_id)
    }

    pub(crate) fn inventory_version(&self) -> (Authority, u64) {
        (
            self.binding.authority,
            self.receipt
                .as_ref()
                .map_or(self.binding.gallery_revision, |r| r.committed_revision),
        )
    }

    pub fn redo_pending(&self) -> bool {
        self.redo
    }

    pub fn encode(&self) -> Result<Vec<u8>, CheckpointError> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|_| CheckpointError::Encoding)?;
        if bytes.len() > store::MAX_BYTES {
            return Err(CheckpointError::Size);
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, CheckpointError> {
        if bytes.is_empty() || bytes.len() > store::MAX_BYTES {
            return Err(CheckpointError::Size);
        }
        let value: Self = serde_json::from_slice(bytes).map_err(|_| CheckpointError::Encoding)?;
        value.validate()?;
        Ok(value)
    }

    fn validate(&self) -> Result<(), CheckpointError> {
        if self.schema != SCHEMA {
            return Err(CheckpointError::Version);
        }
        if self.binding.validate().is_err()
            || self.revision == 0
            || self.causes.is_empty()
            || self.causes.len() > MAX_CAUSES
            || self.causes[0].sequence == 0
            || self.causes.last().map(|e| e.sequence) != Some(self.cause_sequence)
            || self
                .causes
                .windows(2)
                .any(|w| w[0].sequence >= w[1].sequence)
        {
            return Err(CheckpointError::Invariant);
        }
        if let Some(notice) = self.notice
            && (notice.token.binding != self.binding
                || notice.token.turn == 0
                || notice.token.revision == 0
                || notice.token.revision > self.revision)
        {
            return Err(CheckpointError::Invariant);
        }
        match self.phase {
            Phase::NoticeOwed | Phase::Invalidated | Phase::RedoReady
                if self.notice.is_some() || self.receipt.is_some() =>
            {
                return Err(CheckpointError::Invariant);
            }
            Phase::Fault => {}
            Phase::NoticeOwed | Phase::Invalidated | Phase::RedoReady => {}
            _ if self.notice.is_none() => return Err(CheckpointError::Invariant),
            _ => {}
        }
        if matches!(self.phase, Phase::VerifiedReceipt | Phase::ReleasePending)
            && self.receipt.is_none()
        {
            return Err(CheckpointError::Invariant);
        }
        if (matches!(self.phase, Phase::ReleasePending | Phase::RedoReady) && !self.redo)
            || (self.redo
                && !matches!(
                    self.phase,
                    Phase::ReleasePending | Phase::Invalidated | Phase::RedoReady
                ))
        {
            return Err(CheckpointError::Invariant);
        }
        if let Some(cancel) = self.cancel_binding
            && (!matches!(self.phase, Phase::Invalidated | Phase::RedoReady)
                || cancel.validate().is_err()
                || cancel.attempt != self.binding.attempt
                || cancel.target != self.binding.target
                || cancel.gallery_revision != self.binding.gallery_revision
                || cancel.identity_revision != self.binding.identity_revision
                || cancel.recipe != self.binding.recipe
                || cancel.verification_bank != self.binding.verification_bank
                || cancel.authority.privacy_epoch > self.binding.authority.privacy_epoch
                || cancel.authority.reset_generation > self.binding.authority.reset_generation)
        {
            return Err(CheckpointError::Invariant);
        }
        for (index, record) in self.cues.iter().enumerate() {
            let Some(record) = record else {
                continue;
            };
            if record.ticket.validate().is_err()
                || record.ticket.binding != self.binding
                || cue_index(record.ticket.cue) != Some(index)
                || matches!(
                    self.phase,
                    Phase::NoticeOwed | Phase::Invalidated | Phase::RedoReady
                )
                || (index == 1 && self.cues[0].is_none_or(|c| c.state != CueState::Whole))
            {
                return Err(CheckpointError::Invariant);
            }
            let started_valid = record.started.is_some_and(|s| {
                s.ticket == record.ticket && s.revision > 0 && s.revision <= self.revision
            });
            let whole_valid = record.whole.is_some_and(|w| {
                w.validate().is_ok()
                    && record
                        .started
                        .is_some_and(|s| w.voice_boot == s.voice_boot && w.revision == s.revision)
            });
            let valid = match record.state {
                CueState::Owed => record.started.is_none() && record.whole.is_none(),
                CueState::Started | CueState::Incomplete => started_valid && record.whole.is_none(),
                CueState::Whole => started_valid && whole_valid,
            };
            if !valid {
                return Err(CheckpointError::Invariant);
            }
        }
        if let Some(receipt) = &self.receipt
            && (proof::validate(receipt, &self.binding).is_err()
                || !matches!(
                    self.phase,
                    Phase::VerifiedReceipt | Phase::Reconciling | Phase::ReleasePending
                ))
        {
            return Err(CheckpointError::Invariant);
        }
        Ok(())
    }

    fn mark(&mut self, cause: Cause) -> Result<(), CheckpointError> {
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(CheckpointError::Exhausted)?;
        let sequence = self
            .cause_sequence
            .checked_add(1)
            .ok_or(CheckpointError::Exhausted)?;
        self.revision = revision;
        self.cause_sequence = sequence;
        if self.causes.len() == MAX_CAUSES {
            self.causes.remove(0);
        }
        self.causes.push(CauseEntry { sequence, cause });
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WriteToken {
    controller_boot: BootId,
    attempt: Attempt,
    revision: u64,
    digest: store::Digest,
}

/// Trusted executor attestation, not evidence produced by this inert core.
/// Consumed by recovery and deliberately not Clone/Copy.
#[derive(Debug)]
pub struct ExecutorQuiescent {
    token: WriteToken,
}

impl ExecutorQuiescent {
    /// The executor owner may construct this only after it has stopped/joined
    /// the worker for `token` and removed every queued copy of that write. The
    /// old worker must no longer be able to rename or deliver further work.
    /// A lost reply, timeout, cancellation request or channel close is not enough.
    pub fn after_stopped_and_drained(token: WriteToken) -> Self {
        Self { token }
    }
}

/// Private fields bind a fault intent to the exact authority/revision that
/// emitted it. Copying a queued effect cannot refresh this authorization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaultToken {
    controller_boot: BootId,
    binding: Binding,
    revision: u64,
    cause: Cause,
}

/// A trusted versioned adapter's authoritative transaction lookup result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Absent {
    binding: Binding,
}

impl Absent {
    /// The adapter must have looked up the complete binding in the authoritative
    /// transaction store and established that it is neither pending nor committed.
    /// Transport failure or a local cache miss cannot construct this assertion.
    pub fn authoritative(binding: Binding) -> Self {
        Self { binding }
    }
}

#[derive(Clone, Debug)]
pub struct Persist {
    pub token: WriteToken,
    pub expected: store::Expected,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
pub enum Effect {
    Persist(Persist),
    NoticeOwed(Attempt),
    Begin(Binding),
    Query(Binding),
    Cancel(Attempt),
    Release {
        binding: Binding,
        receipt: BootId,
    },
    Completed {
        binding: Binding,
        receipt: BootId,
    },
    Fault {
        attempt: Attempt,
        cause: Cause,
        token: FaultToken,
    },
    ReadStorage,
    CueOwed(proof::CueTicket),
    CueReady(CueToken),
    CueWhole {
        ticket: proof::CueTicket,
        playback: proof::WholePlayback,
    },
    CueIncomplete(proof::CueTicket),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Busy,
    Binding,
    Phase,
    Playback,
    StaleStorage,
    StorageConflict,
    ReceiptConflict,
    Authority,
    Proof(proof::Rejection),
    Checkpoint(CheckpointError),
}

#[derive(Clone, Debug, Default)]
pub struct Step {
    pub effects: Vec<Effect>,
    pub refusal: Option<Refusal>,
}

impl Step {
    fn refused(reason: Refusal) -> Self {
        Self {
            effects: Vec::new(),
            refusal: Some(reason),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    Whole,
    Cut,
    Unsaid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Collecting,
    AwaitingLookBack,
    Verifying,
    CommitPending,
}

impl Progress {
    fn phase(self) -> Phase {
        match self {
            Self::Collecting => Phase::Collecting,
            Self::AwaitingLookBack => Phase::AwaitingLookBack,
            Self::Verifying => Phase::Verifying,
            Self::CommitPending => Phase::CommitPending,
        }
    }

    fn cause(self) -> Cause {
        match self {
            Self::Collecting => Cause::Collecting,
            Self::AwaitingLookBack => Cause::AwaitingLookBack,
            Self::Verifying => Cause::Verifying,
            Self::CommitPending => Cause::CommitPending,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalidation {
    Cancel,
    Privacy,
    Reset,
    Forget,
}

#[derive(Clone, Copy)]
struct Flight {
    token: WriteToken,
    before: store::Expected,
}

#[derive(Clone, Copy)]
enum Disk {
    Known(store::Expected),
    Uncertain {
        before: store::Expected,
        attempted: store::Digest,
    },
}

pub struct Controller {
    config: Config,
    voice_boot: BootId,
    authority: Authority,
    checkpoint: Option<Checkpoint>,
    disk: Disk,
    flight: Option<Flight>,
    dirty: bool,
    storage_blocked: bool,
    recovery_hold: bool,
    playing: Option<NoticeToken>,
    eyes_contacted: bool,
    completion_emitted: bool,
    cancelled_attempt: Option<Attempt>,
    fault_token: Option<FaultToken>,
    cue_pending: Option<(proof::CueTicket, CueState)>,
}

impl Controller {
    /// Construction performs no I/O, reads no environment and generates no IDs.
    pub fn new(config: Config, voice_boot: BootId, authority: Authority) -> Self {
        Self {
            config,
            voice_boot,
            authority,
            checkpoint: None,
            disk: Disk::Known(store::Expected::Missing),
            flight: None,
            dirty: false,
            storage_blocked: false,
            recovery_hold: false,
            playing: None,
            eyes_contacted: false,
            completion_emitted: false,
            cancelled_attempt: None,
            fault_token: None,
            cue_pending: None,
        }
    }

    /// Only the driver's existing explicit-start admission may open an erased
    /// marker. The next checkpoint write still CAS-binds that exact marker.
    pub(crate) fn after_erasure(
        config: Config,
        boot: BootId,
        authority: Authority,
        expected: store::Digest,
    ) -> Self {
        let mut this = Self::new(config, boot, authority);
        this.disk = Disk::Known(store::Expected::Digest(expected));
        this
    }

    /// Restoration is deliberately held. The caller must first establish current
    /// setup eligibility and durable reset/privacy authority, then call `resume`.
    /// A loaded completion never publishes completion on its own.
    /// A loaded invalidation replays its exact-attempt Cancel after resume is
    /// durable, including when an earlier cancellation delivery was lost.
    pub fn restore(
        config: Config,
        voice_boot: BootId,
        authority: Authority,
        snapshot: store::Snapshot,
    ) -> Result<Self, CheckpointError> {
        let mut this = Self::new(config, voice_boot, authority);
        if !config.enabled {
            return Ok(this);
        }
        if snapshot.bytes.is_empty() || snapshot.bytes.len() > store::MAX_BYTES {
            return Err(CheckpointError::Size);
        }
        if digest(&snapshot.bytes) != snapshot.digest {
            return Err(CheckpointError::Invariant);
        }
        let mut checkpoint = Checkpoint::decode(&snapshot.bytes)?;
        if checkpoint.binding.authority != authority {
            checkpoint.cancel_binding.get_or_insert(checkpoint.binding);
            checkpoint.binding.authority = authority;
            checkpoint.phase = Phase::Invalidated;
            checkpoint.notice = None;
            checkpoint.receipt = None;
            checkpoint.cues = [None; 2];
            checkpoint.mark(Cause::Reset)?;
        }
        if checkpoint.phase == Phase::Invalidated {
            this.cancelled_attempt = Some(checkpoint.binding.attempt);
        }
        this.checkpoint = Some(checkpoint);
        this.disk = Disk::Known(store::Expected::Digest(snapshot.digest));
        this.recovery_hold = true;
        Ok(this)
    }

    pub fn checkpoint(&self) -> Option<&Checkpoint> {
        self.checkpoint.as_ref()
    }

    pub fn state(&self) -> State {
        if !self.config.enabled {
            return State::Disabled;
        }
        if self.recovery_hold {
            return State::RecoveryHold;
        }
        if matches!(self.disk, Disk::Uncertain { .. }) {
            return State::StorageUnknown;
        }
        if self.storage_blocked {
            return State::StorageFault;
        }
        if self.flight.is_some() || self.dirty {
            return State::Saving;
        }
        if self.completion_emitted {
            return State::Complete;
        }
        self.checkpoint
            .as_ref()
            .map_or(State::Idle, |c| State::Active(c.phase))
    }

    pub fn begin(&mut self, binding: Binding) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if binding.validate().is_err()
            || binding.authority != self.authority
            || binding.attempt.boot != self.voice_boot
        {
            return Step::refused(Refusal::Binding);
        }
        if self.flight.is_some()
            || self.dirty
            || self.storage_blocked
            || self.recovery_hold
            || !matches!(self.disk, Disk::Known(_))
        {
            return Step::refused(Refusal::Busy);
        }
        let revision = match &self.checkpoint {
            None => 1,
            Some(old)
                if matches!(old.phase, Phase::Invalidated | Phase::RedoReady)
                    && (old.binding.attempt.boot != binding.attempt.boot
                        || binding.attempt.number > old.binding.attempt.number) =>
            {
                let Some(next) = old.revision.checked_add(1) else {
                    return Step::refused(Refusal::Checkpoint(CheckpointError::Exhausted));
                };
                next
            }
            _ => return Step::refused(Refusal::Busy),
        };
        self.checkpoint = Some(Checkpoint {
            schema: SCHEMA,
            binding,
            revision,
            phase: Phase::NoticeOwed,
            notice: None,
            receipt: None,
            cancel_binding: None,
            cues: [None; 2],
            redo: false,
            speaking: SpeakingEvidence::Unavailable,
            cause_sequence: 1,
            causes: vec![CauseEntry {
                sequence: 1,
                cause: Cause::Started,
            }],
        });
        self.playing = None;
        self.eyes_contacted = false;
        self.completion_emitted = false;
        self.fault_token = None;
        self.cue_pending = None;
        self.dirty = true;
        self.flush()
    }

    pub fn resume(&mut self) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if !self.recovery_hold {
            return Step::refused(Refusal::Phase);
        }
        self.recovery_hold = false;
        self.edit(Cause::Restored, |c| {
            if c.notice.is_some()
                && !matches!(
                    c.phase,
                    Phase::Invalidated | Phase::ReleasePending | Phase::RedoReady
                )
            {
                c.phase = Phase::Reconciling;
            }
        })
    }

    /// Parent confirmation must already be durable. A known receipt is kept
    /// exactly until the strict Release acknowledgement. An unfinished attempt
    /// is cancelled with its original full binding. No success is authorized
    /// while this durable redo handoff is pending.
    pub fn prepare_redo(&mut self) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if self.flight.is_some()
            || self.dirty
            || self.storage_blocked
            || !matches!(self.disk, Disk::Known(_))
        {
            return Step::refused(Refusal::Busy);
        }
        let Some(c) = &self.checkpoint else {
            return Step::default();
        };
        if c.redo {
            return if self.recovery_hold {
                self.resume()
            } else {
                self.after_durable()
            };
        }
        self.recovery_hold = false;
        self.playing = None;
        self.completion_emitted = false;
        self.fault_token = None;
        self.cue_pending = None;
        let committed = c.receipt.is_some();
        let attempt = c.binding.attempt;
        if !committed {
            self.cancelled_attempt = Some(attempt);
        }
        self.edit(Cause::RedoRequested, |c| {
            c.redo = true;
            if committed {
                c.phase = Phase::ReleasePending;
            } else {
                c.cancel_binding.get_or_insert(c.binding);
                c.phase = Phase::Invalidated;
                c.notice = None;
                c.cues = [None; 2];
            }
        })
    }

    pub fn released(&mut self, binding: Binding, receipt: BootId) -> Step {
        if self.state() != State::Active(Phase::ReleasePending)
            || self.checkpoint.as_ref().is_none_or(|c| {
                c.binding != binding || c.receipt.as_ref().is_none_or(|r| r.receipt_id != receipt)
            })
        {
            return Step::refused(Refusal::Binding);
        }
        self.edit(Cause::Released, |c| {
            c.phase = Phase::RedoReady;
            c.notice = None;
            c.receipt = None;
            c.cues = [None; 2];
        })
    }

    pub fn redo_cancelled(&mut self, binding: Binding) -> Step {
        if self.state() != State::Active(Phase::Invalidated)
            || self
                .checkpoint
                .as_ref()
                .is_none_or(|c| !c.redo || c.cancel_binding != Some(binding))
        {
            return Step::refused(Refusal::Binding);
        }
        self.edit(Cause::RedoCancelled, |c| c.phase = Phase::RedoReady)
    }

    pub fn notice_started(&mut self, turn: u64) -> Result<NoticeToken, Refusal> {
        if self.state() != State::Active(Phase::NoticeOwed) || turn == 0 || self.playing.is_some() {
            return Err(Refusal::Playback);
        }
        let c = self.checkpoint.as_ref().ok_or(Refusal::Phase)?;
        let token = NoticeToken {
            binding: c.binding,
            voice_boot: self.voice_boot,
            turn,
            revision: c.revision,
        };
        self.playing = Some(token);
        Ok(token)
    }

    pub fn notice_finished(
        &mut self,
        token: NoticeToken,
        result: Playback,
        finished_us: u64,
    ) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if self.playing != Some(token) || self.state() != State::Active(Phase::NoticeOwed) {
            return Step::refused(Refusal::Playback);
        }
        self.playing = None;
        match result {
            Playback::Whole => self.edit(Cause::NoticeWhole, |c| {
                c.notice = Some(Notice { token, finished_us });
                c.phase = Phase::DispatchPending;
            }),
            Playback::Cut | Playback::Unsaid => self.edit(Cause::NoticeInterrupted, |_| {}),
        }
    }

    /// Record only an authoritative exact-binding cue request. No count or
    /// timeout may synthesize a cue. Two fixed records keep the journal bounded.
    pub fn cue_owed(&mut self, ticket: proof::CueTicket) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        let Some(index) = cue_index(ticket.cue) else {
            return Step::refused(Refusal::Playback);
        };
        if ticket.validate().is_err() {
            return Step::refused(Refusal::Binding);
        }
        if let Some(reason) = self.eyes_refusal(ticket.binding) {
            return Step::refused(reason);
        }
        if !matches!(self.state(), State::Active(_)) {
            return Step::refused(Refusal::Busy);
        }
        let c = self.checkpoint.as_ref().expect("checked");
        if c.receipt.is_some()
            || c.cues[index].is_some()
            || (index == 1 && c.cues[0].is_none_or(|r| r.state != CueState::Whole))
        {
            return Step::refused(Refusal::Phase);
        }
        self.cue_pending = Some((ticket, CueState::Owed));
        self.edit(Cause::CueOwed(ticket.cue), |c| {
            c.cues[index] = Some(CueRecord {
                ticket,
                state: CueState::Owed,
                started: None,
                whole: None,
            });
        })
    }

    /// Persist BEFORE offering the speech output. A crash after this durable
    /// intent cannot establish silence or whole playback, so restoration must
    /// leave Started incomplete instead of automatically repeating the cue.
    pub fn cue_started(&mut self, ticket: proof::CueTicket) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if let Some(reason) = self.eyes_refusal(ticket.binding) {
            return Step::refused(reason);
        }
        if !matches!(self.state(), State::Active(_)) {
            return Step::refused(Refusal::Busy);
        }
        let c = self.checkpoint.as_ref().expect("checked");
        let Some(index) = cue_index(ticket.cue) else {
            return Step::refused(Refusal::Playback);
        };
        if c.cues[index].is_none_or(|r| r.ticket != ticket || r.state != CueState::Owed) {
            return Step::refused(Refusal::Playback);
        }
        let Some(revision) = c.revision.checked_add(1) else {
            return Step::refused(Refusal::Checkpoint(CheckpointError::Exhausted));
        };
        let token = CueToken {
            ticket,
            voice_boot: self.voice_boot,
            revision,
        };
        self.cue_pending = Some((ticket, CueState::Started));
        self.edit(Cause::CueStarted(ticket.cue), |c| {
            let r = c.cues[index].as_mut().expect("checked");
            r.state = CueState::Started;
            r.started = Some(token);
        })
    }

    /// Only the matching fresh-boot playback token may record Whole. No network
    /// operation is authorized until this checkpoint's durable acknowledgement.
    pub fn cue_finished(
        &mut self,
        token: CueToken,
        result: Playback,
        turn: u64,
        finished_us: u64,
    ) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if let Some(reason) = self.eyes_refusal(token.ticket.binding) {
            return Step::refused(reason);
        }
        if !matches!(self.state(), State::Active(_)) {
            return Step::refused(Refusal::Busy);
        }
        let Some(index) = cue_index(token.ticket.cue) else {
            return Step::refused(Refusal::Playback);
        };
        let c = self.checkpoint.as_ref().expect("checked");
        if token.voice_boot != self.voice_boot
            || turn == 0
            || (result == Playback::Whole && finished_us == 0)
            || c.cues[index]
                .is_none_or(|r| r.state != CueState::Started || r.started != Some(token))
        {
            return Step::refused(Refusal::Playback);
        }
        let whole = (result == Playback::Whole).then_some(proof::WholePlayback {
            voice_boot: token.voice_boot,
            turn,
            revision: token.revision,
            finished_us,
        });
        let state = if whole.is_some() {
            CueState::Whole
        } else {
            CueState::Incomplete
        };
        self.cue_pending = Some((token.ticket, state));
        let cause = if whole.is_some() {
            Cause::CueWhole(token.ticket.cue)
        } else {
            Cause::CueInterrupted(token.ticket.cue)
        };
        self.edit(cause, |c| {
            let r = c.cues[index].as_mut().expect("checked");
            r.state = state;
            r.whole = whole;
        })
    }

    pub fn progress(&mut self, binding: Binding, progress: Progress) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if let Some(reason) = self.eyes_refusal(binding) {
            return Step::refused(reason);
        }
        let checkpoint = self.checkpoint.as_ref().expect("checked");
        if checkpoint.receipt.is_some() {
            // A recovered durable receipt is immutable evidence. Progress cannot
            // turn it back into an uncommitted attempt or erase its proof.
            return Step::refused(Refusal::ReceiptConflict);
        }
        let phase = checkpoint.phase;
        let next = progress.phase();
        if phase == next {
            return Step::default();
        }
        let rank = |p| match p {
            Phase::DispatchPending => 0,
            Phase::Collecting => 1,
            Phase::AwaitingLookBack => 2,
            Phase::Verifying => 3,
            Phase::CommitPending => 4,
            _ => 5,
        };
        if phase != Phase::Reconciling && rank(next) < rank(phase) {
            return Step::refused(Refusal::Phase);
        }
        self.edit(progress.cause(), |c| {
            c.phase = next;
        })
    }

    /// Emit at most one explicit retry of a durable reconciliation query.
    /// The caller must supply a finite retry/backoff policy. There is no timer,
    /// loop, counter advancement or journal growth in this operation.
    pub fn retry_query(&self, binding: Binding) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if let Some(reason) = self.eyes_refusal(binding) {
            return Step::refused(reason);
        }
        if self.state() != State::Active(Phase::Reconciling) {
            return Step::refused(Refusal::Phase);
        }
        Step {
            effects: vec![Effect::Query(binding)],
            refusal: None,
        }
    }

    /// Re-dispatch the same transaction only after an authoritative absence and
    /// a durable local intent. Begin must be idempotent for the complete binding;
    /// this does not reserve a new identity or mint a new attempt.
    pub fn absent(&mut self, absent: Absent) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if let Some(reason) = self.eyes_refusal(absent.binding) {
            return Step::refused(reason);
        }
        if self.state() != State::Active(Phase::Reconciling) {
            return Step::refused(Refusal::Phase);
        }
        if self.checkpoint.as_ref().expect("checked").receipt.is_some() {
            return Step::refused(Refusal::ReceiptConflict);
        }
        self.eyes_contacted = false;
        self.edit(Cause::AuthoritativeAbsent, |c| {
            c.phase = Phase::DispatchPending;
        })
    }

    pub fn transport_lost(&mut self, binding: Binding) -> Step {
        self.eyes_fault(binding, Cause::TransportLost)
    }

    pub fn eyes_unavailable(&mut self, binding: Binding) -> Step {
        self.eyes_fault(binding, Cause::EyesUnavailable)
    }

    fn eyes_fault(&mut self, binding: Binding, cause: Cause) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if let Some(reason) = self.eyes_refusal(binding) {
            return Step::refused(reason);
        }
        if self
            .checkpoint
            .as_ref()
            .is_some_and(|c| c.phase == Phase::Reconciling)
        {
            return Step::default();
        }
        let mut step = self.edit(cause, |c| c.phase = Phase::Reconciling);
        self.append_fault(&mut step, cause);
        step
    }

    pub fn verified(&mut self, receipt: Receipt) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if let Some(reason) = self.eyes_refusal(receipt.binding) {
            return Step::refused(reason);
        }
        let checkpoint = self.checkpoint.as_ref().expect("checked");
        let expected = checkpoint.binding;
        if checkpoint
            .receipt
            .as_ref()
            .is_some_and(|known| known != &receipt)
        {
            return Step::refused(Refusal::ReceiptConflict);
        }
        if let Err(reason) = proof::validate(&receipt, &expected) {
            let cause = Cause::VerificationRefused(reason);
            let mut step = self.edit(cause, |c| {
                c.phase = Phase::Fault;
                c.receipt = None;
            });
            if step.refusal.is_none() {
                step.refusal = Some(Refusal::Proof(reason));
            }
            self.append_fault(&mut step, cause);
            return step;
        }
        self.edit(Cause::VerifiedReceipt, |c| {
            if c.receipt.is_none() {
                c.receipt = Some(receipt);
            }
            c.phase = Phase::VerifiedReceipt;
        })
    }

    fn eyes_refusal(&self, binding: Binding) -> Option<Refusal> {
        let Some(c) = &self.checkpoint else {
            return Some(Refusal::Phase);
        };
        if c.binding != binding || binding.authority != self.authority {
            return Some(Refusal::Binding);
        }
        if self.recovery_hold
            || !self.eyes_contacted
            || matches!(
                c.phase,
                Phase::NoticeOwed
                    | Phase::Invalidated
                    | Phase::Fault
                    | Phase::VerifiedReceipt
                    | Phase::ReleasePending
                    | Phase::RedoReady
            )
        {
            return Some(Refusal::Phase);
        }
        None
    }

    pub fn invalidate(&mut self, authority: Authority, reason: Invalidation) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        let advances = authority.privacy_epoch >= self.authority.privacy_epoch
            && authority.reset_generation >= self.authority.reset_generation
            && match reason {
                Invalidation::Cancel => true,
                Invalidation::Privacy => authority.privacy_epoch > self.authority.privacy_epoch,
                Invalidation::Reset | Invalidation::Forget => {
                    authority.reset_generation > self.authority.reset_generation
                }
            };
        if !advances {
            return Step::refused(Refusal::Authority);
        }
        self.authority = authority;
        self.playing = None;
        self.eyes_contacted = false;
        self.completion_emitted = false;
        self.recovery_hold = false;
        self.fault_token = None;
        self.cue_pending = None;
        let Some(c) = &self.checkpoint else {
            return Step::default();
        };
        let attempt = c.binding.attempt;
        self.cancelled_attempt = Some(attempt);
        let cause = match reason {
            Invalidation::Cancel => Cause::Cancelled,
            Invalidation::Privacy => Cause::PrivacyClosed,
            Invalidation::Reset => Cause::Reset,
            Invalidation::Forget => Cause::Forgotten,
        };
        let mut step = self.edit(cause, |c| {
            c.cancel_binding.get_or_insert(c.binding);
            c.binding.authority = authority;
            c.phase = Phase::Invalidated;
            c.notice = None;
            c.receipt = None;
            c.cues = [None; 2];
            c.causes.clear();
        });
        step.effects.insert(0, Effect::Cancel(attempt));
        step
    }

    /// A matching local durable acknowledgement is the only route to completion.
    /// An old in-flight write is drained before a queued invalidation is written.
    pub fn persisted(&mut self, token: WriteToken, outcome: store::WriteOutcome) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        let Some(flight) = self.flight else {
            return Step::refused(Refusal::StaleStorage);
        };
        if flight.token != token {
            return Step::refused(Refusal::StaleStorage);
        }
        self.flight = None;
        match outcome {
            store::WriteOutcome::Durable(actual) if actual == token.digest => {
                self.disk = Disk::Known(store::Expected::Digest(actual));
                if self.dirty {
                    self.flush()
                } else if self.storage_blocked || self.recovery_hold {
                    Step::default()
                } else {
                    self.after_durable()
                }
            }
            store::WriteOutcome::NotWritten(
                store::Fault::Stale | store::Fault::Busy | store::Fault::Read,
            ) => self.storage_uncertain(flight),
            store::WriteOutcome::NotWritten(_) => {
                self.disk = Disk::Known(flight.before);
                self.storage_blocked = true;
                self.storage_fault(Cause::LocalWriteFailed)
            }
            store::WriteOutcome::Durable(_) | store::WriteOutcome::Indeterminate(_) => {
                self.storage_uncertain(flight)
            }
        }
    }

    /// Recover a lost result only after the exact old executor is quiescent.
    /// This revokes the old write token, requests a fresh read, and still requires
    /// a new CAS write plus durable acknowledgement. It never reissues the old
    /// physical write and rejects callbacks/witnesses for earlier flights/boots.
    pub fn storage_result_lost(&mut self, quiescent: ExecutorQuiescent) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        let Some(flight) = self.flight else {
            return Step::refused(Refusal::StaleStorage);
        };
        if flight.token != quiescent.token {
            return Step::refused(Refusal::StaleStorage);
        }
        self.flight = None;
        self.storage_uncertain(flight)
    }

    fn storage_uncertain(&mut self, flight: Flight) -> Step {
        self.disk = Disk::Uncertain {
            before: flight.before,
            attempted: flight.token.digest,
        };
        let mut step = self.storage_fault(Cause::LocalWriteUncertain);
        step.effects.push(Effect::ReadStorage);
        step
    }

    fn storage_fault(&mut self, cause: Cause) -> Step {
        let mut step = self.edit(cause, |_| {});
        self.append_fault(&mut step, cause);
        step
    }

    fn append_fault(&mut self, step: &mut Step, cause: Cause) {
        if matches!(step.refusal, Some(Refusal::Checkpoint(_))) {
            return;
        }
        if let Some(c) = &self.checkpoint {
            let token = FaultToken {
                controller_boot: self.voice_boot,
                binding: c.binding,
                revision: c.revision,
                cause,
            };
            self.fault_token = Some(token);
            step.effects.push(Effect::Fault {
                attempt: c.binding.attempt,
                cause,
                token,
            });
        }
    }

    /// Matching bytes after an uncertain sync are not a durable acknowledgement.
    /// This always rewrites the current intent and waits for a new durable ack.
    pub fn storage_resolved(&mut self, actual: Option<store::Snapshot>) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        let Disk::Uncertain { before, attempted } = self.disk else {
            return Step::refused(Refusal::Phase);
        };
        let expected = match actual {
            None if before == store::Expected::Missing => store::Expected::Missing,
            Some(snapshot)
                if !snapshot.bytes.is_empty()
                    && snapshot.bytes.len() <= store::MAX_BYTES
                    && digest(&snapshot.bytes) == snapshot.digest
                    && (snapshot.digest == attempted
                        || before == store::Expected::Digest(snapshot.digest)) =>
            {
                store::Expected::Digest(snapshot.digest)
            }
            _ => return Step::refused(Refusal::StorageConflict),
        };
        self.disk = Disk::Known(expected);
        self.storage_blocked = false;
        self.edit(Cause::StorageReconciled, |_| {})
    }

    pub fn retry_storage(&mut self) -> Step {
        if !self.config.enabled {
            return Step::default();
        }
        if !self.storage_blocked || !matches!(self.disk, Disk::Known(_)) {
            return Step::refused(Refusal::Phase);
        }
        self.storage_blocked = false;
        self.edit(Cause::StorageRetry, |_| {})
    }

    fn edit(&mut self, cause: Cause, change: impl FnOnce(&mut Checkpoint)) -> Step {
        // Fence queued diagnostics even if exhausted counters reject this edit.
        self.fault_token = None;
        let Some(c) = self.checkpoint.as_mut() else {
            return Step::refused(Refusal::Phase);
        };
        // Check counters before a mutation so exhaustion cannot create an
        // unjournalled transition. The caller must keep the step incomplete.
        if c.revision == u64::MAX || c.cause_sequence == u64::MAX {
            self.storage_blocked = true;
            return Step::refused(Refusal::Checkpoint(CheckpointError::Exhausted));
        }
        change(c);
        if let Err(error) = c.mark(cause) {
            self.storage_blocked = true;
            return Step::refused(Refusal::Checkpoint(error));
        }
        self.completion_emitted = false;
        self.dirty = true;
        self.flush()
    }

    fn flush(&mut self) -> Step {
        if self.flight.is_some() || self.storage_blocked || self.recovery_hold {
            return Step::default();
        }
        let Disk::Known(expected) = self.disk else {
            return Step::default();
        };
        if !self.dirty {
            return Step::default();
        }
        let Some(c) = &self.checkpoint else {
            return Step::refused(Refusal::Phase);
        };
        let bytes = match c.encode() {
            Ok(bytes) => bytes,
            Err(error) => {
                self.storage_blocked = true;
                return Step::refused(Refusal::Checkpoint(error));
            }
        };
        let token = WriteToken {
            controller_boot: self.voice_boot,
            attempt: c.binding.attempt,
            revision: c.revision,
            digest: digest(&bytes),
        };
        self.flight = Some(Flight {
            token,
            before: expected,
        });
        self.dirty = false;
        Step {
            effects: vec![Effect::Persist(Persist {
                token,
                expected,
                bytes,
            })],
            refusal: None,
        }
    }

    fn after_durable(&mut self) -> Step {
        if let Some((ticket, state)) = self.cue_pending.take() {
            let record = self.checkpoint.as_ref().and_then(|c| c.cue(ticket.cue));
            if let Some(record) = record.filter(|r| r.ticket == ticket && r.state == state) {
                let effect = match state {
                    CueState::Owed => Effect::CueOwed(ticket),
                    CueState::Started => Effect::CueReady(record.started.expect("validated")),
                    CueState::Whole => Effect::CueWhole {
                        ticket,
                        playback: record.whole.expect("validated"),
                    },
                    CueState::Incomplete => Effect::CueIncomplete(ticket),
                };
                return Step {
                    effects: vec![effect],
                    refusal: None,
                };
            }
        }
        let Some(c) = &self.checkpoint else {
            return Step::refused(Refusal::Phase);
        };
        let effect = match c.phase {
            Phase::NoticeOwed => Some(Effect::NoticeOwed(c.binding.attempt)),
            Phase::DispatchPending => {
                self.eyes_contacted = true;
                Some(Effect::Begin(c.binding))
            }
            Phase::Reconciling => {
                self.eyes_contacted = true;
                Some(Effect::Query(c.binding))
            }
            Phase::VerifiedReceipt if !self.completion_emitted => {
                self.completion_emitted = true;
                Some(Effect::Completed {
                    binding: c.binding,
                    receipt: c.receipt.as_ref().expect("validated").receipt_id,
                })
            }
            Phase::ReleasePending => Some(Effect::Release {
                binding: c.binding,
                receipt: c.receipt.as_ref().expect("validated").receipt_id,
            }),
            Phase::Invalidated => {
                self.cancelled_attempt = Some(c.binding.attempt);
                Some(Effect::Cancel(c.binding.attempt))
            }
            _ => None,
        };
        Step {
            effects: effect.into_iter().collect(),
            refusal: None,
        }
    }

    /// Final-boundary check for queued intents. Cancellation and storage draining
    /// are exact-attempt operations; adapters must never interpret Cancel as
    /// deleting whichever identity happens to be current. Cancel may be emitted
    /// immediately, after a durable tombstone, and after restart; it is idempotent.
    pub fn permits(&self, effect: &Effect) -> bool {
        if !self.config.enabled || self.recovery_hold {
            return false;
        }
        match effect {
            Effect::Cancel(attempt) => self.cancelled_attempt == Some(*attempt),
            Effect::Release { binding, receipt } => {
                self.state() == State::Active(Phase::ReleasePending)
                    && self.checkpoint.as_ref().is_some_and(|c| {
                        c.binding == *binding
                            && c.redo
                            && c.receipt.as_ref().is_some_and(|r| r.receipt_id == *receipt)
                    })
            }
            Effect::Persist(p) => self.flight.is_some_and(|f| {
                f.token == p.token
                    && f.before == p.expected
                    && !p.bytes.is_empty()
                    && p.bytes.len() <= store::MAX_BYTES
                    && digest(&p.bytes) == p.token.digest
            }),
            Effect::ReadStorage => matches!(self.disk, Disk::Uncertain { .. }),
            Effect::NoticeOwed(attempt) => {
                self.state() == State::Active(Phase::NoticeOwed)
                    && self
                        .checkpoint
                        .as_ref()
                        .is_some_and(|c| c.binding.attempt == *attempt)
            }
            Effect::Begin(binding) => {
                self.state() == State::Active(Phase::DispatchPending)
                    && self
                        .checkpoint
                        .as_ref()
                        .is_some_and(|c| c.binding == *binding)
            }
            Effect::Query(binding) => {
                self.state() == State::Active(Phase::Reconciling)
                    && self
                        .checkpoint
                        .as_ref()
                        .is_some_and(|c| c.binding == *binding)
            }
            Effect::Completed { binding, receipt } => {
                self.state() == State::Complete
                    && self.checkpoint.as_ref().is_some_and(|c| {
                        c.binding == *binding
                            && c.receipt.as_ref().is_some_and(|r| r.receipt_id == *receipt)
                    })
            }
            Effect::Fault {
                attempt,
                cause,
                token,
            } => self.checkpoint.as_ref().is_some_and(|c| {
                self.fault_token == Some(*token)
                    && token.controller_boot == self.voice_boot
                    && token.binding == c.binding
                    && token.binding.authority == self.authority
                    && token.revision == c.revision
                    && token.cause == *cause
                    && c.binding.attempt == *attempt
                    && (self.storage_blocked
                        || matches!(self.disk, Disk::Uncertain { .. })
                        || matches!(c.phase, Phase::Fault | Phase::Reconciling))
            }),
            Effect::CueOwed(ticket) => self.cue_permitted(*ticket, CueState::Owed),
            Effect::CueReady(token) => {
                self.cue_permitted(token.ticket, CueState::Started)
                    && token.voice_boot == self.voice_boot
                    && self
                        .checkpoint
                        .as_ref()
                        .and_then(|c| c.cue(token.ticket.cue))
                        .is_some_and(|r| r.started == Some(*token))
            }
            Effect::CueWhole { ticket, playback } => {
                self.cue_permitted(*ticket, CueState::Whole)
                    && self
                        .checkpoint
                        .as_ref()
                        .and_then(|c| c.cue(ticket.cue))
                        .is_some_and(|r| r.whole == Some(*playback))
            }
            Effect::CueIncomplete(ticket) => self.cue_permitted(*ticket, CueState::Incomplete),
        }
    }

    fn cue_permitted(&self, ticket: proof::CueTicket, state: CueState) -> bool {
        matches!(self.state(), State::Active(_))
            && self.eyes_refusal(ticket.binding).is_none()
            && self
                .checkpoint
                .as_ref()
                .and_then(|c| c.cue(ticket.cue))
                .is_some_and(|r| r.ticket == ticket && r.state == state)
    }
}

#[cfg(test)]
mod tests;
