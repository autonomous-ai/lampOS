//! One record for each finished turn, made as the session's events pass
//! (`SessionState::record`), for an app holding `turns` (#8726, `docs/apps.md`,
//! "Lamp Doctor's grants"): the times, the outcome, the counts, each failed
//! call as a case, and nothing anyone said. The events carry words (the
//! transcripts); the ledger counts them as they pass and keeps no text, and
//! [`lamp_msgs::TurnRecord`] has no field to put one in.
//!
//! A failed call is told here by the code that saw it ([`failed`], beside its
//! journal line), with the request it was made for; the turn's record takes
//! the cases of its request when it finishes. A case nobody takes (a request
//! that never finishes) is dropped when more than [`MOST_WAITING`] wait.
//!
//! Published on `voice/turn` from a thread of its own, one `try_send` away
//! from the caller, never waited on, as `did_ring` does; nothing reads the
//! topic unless an installed, running app holds `turns` (lamp-control).
use lamp_msgs::doctor::{
    Admission, CallKind, CaseOutcome, Evidence, FailedCall, Fault, MOST_WAIT_MS, Origin, Outcome,
    Proof, Route, SnapshotReason, Terminal, TurnAccounting, TurnRecord,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock, mpsc};

/// The switch: `on` only, off unless set, in no product unit. With it off
/// nothing is tallied or published, and a worker's cases are dropped.
pub const ENVIRONMENT: &str = "LAMP_DOCTOR_TURNS";

/// Whether [`ENVIRONMENT`] is `on` in this process.
pub fn on() -> bool {
    std::env::var(ENVIRONMENT).ok().as_deref() == Some("on")
}

/// Failed calls told and not yet taken by a turn that finished.
pub const MOST_WAITING: usize = 64;
/// Turns begun and not yet finished that the ledger keeps.
const MOST_OPEN: usize = 16;

/// Failed calls waiting for their turn to finish, and proofs, by request.
#[derive(Debug, Default)]
pub struct Cases {
    failed: Vec<(u64, FailedCall)>,
    proofs: Vec<(u64, Proof)>,
}

impl Cases {
    pub fn failed(&mut self, request: u64, call: FailedCall) {
        if self.failed.len() >= MOST_WAITING {
            self.failed.remove(0);
        }
        self.failed.push((request, call));
    }

    pub fn proved(&mut self, request: u64, proof: Proof) {
        if self.proofs.len() >= MOST_WAITING {
            self.proofs.remove(0);
        }
        self.proofs.push((request, proof));
    }

    /// The cases told for `request`, taken.
    fn take(&mut self, request: u64) -> (Vec<FailedCall>, Vec<Proof>) {
        let mut failed = Vec::new();
        self.failed.retain(|(of, call)| {
            let mine = *of == request;
            if mine {
                failed.push(*call);
            }
            !mine
        });
        let mut proofs = Vec::new();
        self.proofs.retain(|(of, proof)| {
            let mine = *of == request;
            if mine {
                proofs.push(*proof);
            }
            !mine
        });
        (failed, proofs)
    }
}

static CASES: Mutex<Cases> = Mutex::new(Cases {
    failed: Vec::new(),
    proofs: Vec::new(),
});

/// The waiting cases, locked; none if another thread panicked holding them.
pub(crate) fn cases() -> Option<std::sync::MutexGuard<'static, Cases>> {
    CASES.lock().ok()
}

/// A call made for `request` failed: what it was to, how, the fixed codes and
/// how long it waited. Say it beside the journal line, once.
pub fn failed(
    request: u64,
    kind: CallKind,
    outcome: CaseOutcome,
    http: Option<u16>,
    fault: Option<Fault>,
    waited_ms: u64,
) {
    failed_if(on(), request, kind, outcome, http, fault, waited_ms);
}

/// [`failed`] with the switch given: told only when on, so a lamp (or a test)
/// with it off keeps nothing, and two requests of the same number in one
/// process never meet in the statics.
fn failed_if(
    on: bool,
    request: u64,
    kind: CallKind,
    outcome: CaseOutcome,
    http: Option<u16>,
    fault: Option<Fault>,
    waited_ms: u64,
) {
    if !on {
        return;
    }
    if let Ok(mut cases) = CASES.lock() {
        cases.failed(
            request,
            FailedCall {
                kind,
                outcome,
                http,
                fault,
                // A wait past the most a case may say is told as that most, so the
                // report that carries it is never refused for the number.
                waited_ms: u32::try_from(waited_ms.min(u64::from(MOST_WAIT_MS)))
                    .unwrap_or(MOST_WAIT_MS),
                request,
            },
        );
    }
}

/// How a failed service call reads as a case: its outcome, the HTTP status it
/// answered if it did, and the fault category (the same ten names as
/// `second_provider::fault`, never the service's text).
pub fn case_of(
    error: &crate::second_provider::net::Error,
) -> (CaseOutcome, Option<u16>, Option<Fault>) {
    use crate::second_provider::net::Error;
    match error {
        Error::Url => (CaseOutcome::Error, None, Some(Fault::Local)),
        Error::Transport(_) => (CaseOutcome::Error, None, Some(Fault::Transport)),
        Error::Timeout(step) if step.contains("connect") => {
            (CaseOutcome::Timeout, None, Some(Fault::ConnectTimeout))
        }
        Error::Timeout(_) => (CaseOutcome::Timeout, None, Some(Fault::ResponseTimeout)),
        Error::Status(status) => {
            let (outcome, fault) = match status {
                401 | 403 => (CaseOutcome::Refused, Fault::Authentication),
                402 => (CaseOutcome::Refused, Fault::QuotaExceeded),
                429 => (CaseOutcome::Refused, Fault::RateLimited),
                500.. => (CaseOutcome::Error, Fault::ServerUnavailable),
                _ => (CaseOutcome::Error, Fault::ServerRejected),
            };
            (outcome, Some(*status), Some(fault))
        }
        Error::UsageLimit(_) => (CaseOutcome::Refused, Some(429), Some(Fault::RateLimited)),
        Error::KeyInvalid => (CaseOutcome::Refused, Some(400), Some(Fault::Authentication)),
        Error::Protocol(_) => (CaseOutcome::Error, None, Some(Fault::Protocol)),
    }
}

/// The cases told in THIS process for `request`, taken: the second worker's
/// side of them. A call fails in the worker, a process of its own, and the
/// ledger that makes the record lives in the coordinator's: the worker sends
/// what it took as `ProviderOutput::Cases` before the request's
/// `TurnComplete`, and the coordinator tells them again with [`told_cases`].
pub fn take(request: u64) -> (Vec<FailedCall>, Vec<Proof>) {
    CASES
        .lock()
        .map(|mut cases| cases.take(request))
        .unwrap_or_default()
}

/// The coordinator's side: the cases the worker sent for `request`, kept for
/// the turn's record. Dropped with the switch off.
pub fn told_cases(request: u64, failed: Vec<FailedCall>, proofs: Vec<Proof>) {
    told_cases_if(on(), request, failed, proofs);
}

fn told_cases_if(on: bool, request: u64, failed: Vec<FailedCall>, proofs: Vec<Proof>) {
    if !on {
        return;
    }
    if let Ok(mut cases) = CASES.lock() {
        for call in failed {
            cases.failed(request, FailedCall { request, ..call });
        }
        for proof in proofs {
            cases.proved(request, proof);
        }
    }
}

/// A call made for `request` failed with `error`, after `waited`.
pub fn failed_by(
    request: u64,
    kind: CallKind,
    error: &crate::second_provider::net::Error,
    waited: std::time::Duration,
) {
    let (outcome, http, fault) = case_of(error);
    failed(
        request,
        kind,
        outcome,
        http,
        fault,
        waited.as_millis() as u64,
    );
}

/// A call made for `request` waited `waited` for a first sound or answer and
/// did not get one.
pub fn timed_out(request: u64, kind: CallKind, waited: std::time::Duration) {
    failed(
        request,
        kind,
        CaseOutcome::Timeout,
        None,
        Some(Fault::ResponseTimeout),
        waited.as_millis() as u64,
    );
}

/// A call made for `request` that has a proof did, or did not, do what it was
/// for (the skill ran, the memory saved).
pub fn proved(request: u64, kind: CallKind, proved: bool) {
    proved_if(on(), request, kind, proved);
}

fn proved_if(on: bool, request: u64, kind: CallKind, proved: bool) {
    if !on {
        return;
    }
    if let Ok(mut cases) = CASES.lock() {
        cases.proved(request, Proof { kind, proved });
    }
}

/// What the ledger knows of a turn before it finishes.
#[derive(Debug, Default)]
struct Open {
    endpoint_us: Option<u64>,
    first_sound_us: Option<u64>,
    tool_calls: u32,
    words_said: Option<u32>,
    admitted: bool,
    origin: Origin,
    provider_wrote: bool,
    local_wrote: bool,
}

/// Evicted turns remembered, so a finish that comes after is dropped once.
const MOST_EVICTED: usize = 64;

/// The outcomes a turn's completion is told with (`Reply::delivery_outcome`);
/// any other `turn_finished` outcome is a cancel's reason.
const DELIVERY_OUTCOMES: [&str; 4] = [
    "provider_failed",
    "no_audio_answer",
    "audio_written_with_playback_gaps_unscored",
    "audio_written_unscored",
];

/// The first writes of the lamp's own clips (`SpeechOrigin::trace_name` with
/// `_first_write`), apart from the provider's `speaker_first_write`.
pub const LOCAL_WRITES: [&str; 10] = [
    "failure_notice",
    "head_tap_cue",
    "unclear_hum",
    "head_sleep_breath",
    "head_wake_cue",
    "skill_sound",
    "exact_line",
    "requested_audio",
    "computer_stream",
    "offline_ring",
];

/// Every reason a turn is cancelled with (`cancel_reply`'s last argument) and
/// how it reads. The one map: a reason not in it is `cancelled_other`. A test
/// lists every literal and named constant passed at a `cancel_reply` call
/// site, and the reasons a say's guard gives (`cut_why`), so a new one fails
/// the tests instead of reading as `cancelled_other` for weeks.
pub const CANCEL_REASONS: [(&str, Terminal); 39] = [
    ("user_interrupted", Terminal::CancelledPerson),
    ("barge_in", Terminal::CancelledPerson),
    ("asker_stopped", Terminal::CancelledPerson),
    ("hand_stop", Terminal::CancelledPerson),
    ("head_stop", Terminal::CancelledPerson),
    ("spoken_stop", Terminal::CancelledPerson),
    ("body_pushed", Terminal::CancelledPerson),
    ("head_sleep", Terminal::CancelledPerson),
    ("privacy_muted", Terminal::CancelledPrivacy),
    ("privacy_gap", Terminal::CancelledPrivacy),
    ("unplug_authority_lost", Terminal::CancelledPrivacy),
    ("owner_not_alone", Terminal::CancelledPrivacy),
    ("software_muted", Terminal::CancelledPrivacy),
    ("capture_gap", Terminal::CancelledPrivacy),
    ("requested_audio_revoked", Terminal::CancelledPrivacy),
    ("deadline_cancelled", Terminal::CancelledDeadline),
    ("reminder_lease_expired", Terminal::CancelledDeadline),
    ("runtime_failed", Terminal::CancelledFault),
    ("second_route_failed", Terminal::CancelledFault),
    ("speaker_lapsed", Terminal::CancelledFault),
    ("provider_interrupted", Terminal::CancelledFault),
    ("playback_discarded", Terminal::CancelledFault),
    ("camera_disclosure_binding_failed", Terminal::CancelledFault),
    ("service_stopped", Terminal::CancelledOther),
    ("update_give_way", Terminal::CancelledOther),
    ("reminder_authority_lost", Terminal::CancelledOther),
    ("reminder_deferred", Terminal::CancelledOther),
    (
        "camera_disclosure_no_longer_eligible",
        Terminal::CancelledOther,
    ),
    ("onboarding_sentence", Terminal::CancelledOther),
    ("onboarding_near_call", Terminal::CancelledOther),
    ("not_speech", Terminal::CancelledOther),
    ("nothing_said", Terminal::CancelledOther),
    ("unclear", Terminal::CancelledOther),
    ("control_ended", Terminal::CancelledOther),
    ("care_held", Terminal::CancelledOther),
    ("last_words", Terminal::CancelledOther),
    ("stream_replaced", Terminal::CancelledOther),
    ("stream_reminder_due", Terminal::CancelledOther),
    ("expected_discard", Terminal::CancelledOther),
];

/// How a cancel's reason reads; one the map does not list is
/// `cancelled_other`.
pub fn terminal_of(reason: &str) -> Terminal {
    CANCEL_REASONS
        .iter()
        .find(|(listed, _)| *listed == reason)
        .map_or(Terminal::CancelledOther, |(_, terminal)| *terminal)
}

/// Whether `reason` is in [`CANCEL_REASONS`].
pub fn terminal_known(reason: &str) -> bool {
    CANCEL_REASONS.iter().any(|(listed, _)| *listed == reason)
}

/// The origin a written turn's basis (`commit_written_turn`'s `basis`) is
/// admitted as. A basis not listed is `other`; a test lists every one passed.
pub const WRITTEN_ORIGINS: [(&str, Origin); 23] = [
    ("lamp_looks", Origin::System),
    ("lamp_looks_again", Origin::System),
    ("asked_again", Origin::System),
    ("care_still_here", Origin::System),
    ("update_give_way", Origin::System),
    ("agent_switch", Origin::System),
    ("photo_face_ask", Origin::System),
    ("onboarding_privacy_invitation", Origin::System),
    ("onboarding_near_call_prompt", Origin::System),
    ("onboarding_giving_way_invitation", Origin::System),
    ("onboarding_invitation", Origin::System),
    ("lamp_leads_setup", Origin::System),
    ("camera_disclosure", Origin::System),
    ("lamp_tells_news", Origin::System),
    ("run_write_read_back", Origin::System),
    ("long_make_told", Origin::System),
    ("signed_out", Origin::System),
    ("back_online", Origin::System),
    ("skill_says", Origin::App),
    ("control_turn_prompt", Origin::App),
    ("schedule_reminder", Origin::Task),
    ("continued_after_early_end", Origin::Person),
    ("fixture_at_ms", Origin::Other),
];

/// The origin a written turn's `basis` is admitted as.
pub fn written_origin(basis: &str) -> Origin {
    WRITTEN_ORIGINS
        .iter()
        .find(|(listed, _)| *listed == basis)
        .map_or(Origin::Other, |(_, origin)| *origin)
}

/// The origin each lamp-own sound turn's basis (`commit_sound_turn`'s
/// `basis`, what it plays) is admitted as: an app's or a paired computer's
/// say, stream or skill sound is `app`; an offline timer's or reminder's ring
/// is `task`; the lamp's own cues (a tap, the sleep and wake cues, the
/// unclear hum, an asked sleep line) are `system`. One not listed is `other`;
/// a test lists every basis passed at a call site.
pub const SOUND_ORIGINS: [(&str, Origin); 10] = [
    ("exact_line", Origin::App),
    ("computer_stream", Origin::App),
    ("skill_sound", Origin::App),
    ("control_turn_cue", Origin::App),
    ("offline_ring", Origin::Task),
    ("head_tap_cue", Origin::System),
    ("head_sleep_breath", Origin::System),
    ("head_sleep_line", Origin::System),
    ("head_wake_cue", Origin::System),
    ("unclear_hum", Origin::System),
];

/// The origin a sound turn's `basis` is admitted as.
pub fn sound_origin(basis: &str) -> Origin {
    if basis == "asked_sleep_line" {
        return Origin::System;
    }
    SOUND_ORIGINS
        .iter()
        .find(|(listed, _)| *listed == basis)
        .map_or(Origin::Other, |(_, origin)| *origin)
}

/// The origin an `input_admitted` event says: its `origin` key, a name from
/// the closed list; one off the list is `other`, none is `unknown`.
fn origin_of(event: &Value) -> Origin {
    match event.get("origin") {
        None | Some(Value::Null) => Origin::Unknown,
        Some(value) => serde_json::from_value(value.clone()).unwrap_or(Origin::Other),
    }
}

/// A yes/no key of the event as evidence: missing is unknown.
fn evidence(event: &Value, key: &str) -> Evidence {
    event[key]
        .as_bool()
        .map_or(Evidence::Unknown, Evidence::from)
}

/// The account of the records since the epoch (#8830), kept beside the
/// cases: the ledger counts what it admits, finalizes and drops; `told` what
/// the queue had no room for; the publishing thread what it told, refused or
/// failed to write. One lock, so a snapshot reads them all at one moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub epoch: u64,
    pub last_seq: u64,
    pub admitted: u32,
    pub finalized: u32,
    pub finalized_unadmitted: u32,
    pub unfinished: u32,
    pub evicted: u32,
    pub late_finish: u32,
    pub published: u32,
    pub refused: u32,
    pub bus_failed: u32,
    pub lost_queue: u32,
    pub cases_truncated: u32,
    pub proofs_truncated: u32,
    pub saturated: bool,
}

/// A random, non-zero epoch.
fn new_epoch() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(lamp_ipc::monotonic_us());
    hasher.finish().max(1)
}

impl Account {
    pub fn new(epoch: u64) -> Self {
        Self {
            epoch: epoch.max(1),
            last_seq: 0,
            admitted: 0,
            finalized: 0,
            finalized_unadmitted: 0,
            unfinished: 0,
            evicted: 0,
            late_finish: 0,
            published: 0,
            refused: 0,
            bus_failed: 0,
            lost_queue: 0,
            cases_truncated: 0,
            proofs_truncated: 0,
            saturated: false,
        }
    }

    /// One more of a counter, stopping at its most (and saying so).
    fn add(count: &mut u32, by: u32, saturated: &mut bool) {
        match count.checked_add(by) {
            Some(sum) => *count = sum,
            None => {
                *count = u32::MAX;
                *saturated = true;
            }
        }
    }

    /// The next record's key: a new epoch, counted from zero, when the
    /// sequence has run out, never a key used again.
    fn next_key(&mut self) -> (u64, u64) {
        if self.last_seq == u64::MAX {
            let carried = self.unfinished;
            *self = Self::new(new_epoch());
            // Turns open across the reset are still open.
            self.unfinished = carried;
            self.admitted = carried;
        }
        self.last_seq += 1;
        (self.epoch, self.last_seq)
    }

    /// Records finalized and not yet told, refused or lost.
    pub fn pending(&self) -> u32 {
        let resolved = u64::from(self.published)
            + u64::from(self.refused)
            + u64::from(self.bus_failed)
            + u64::from(self.lost_queue);
        u32::try_from(self.last_seq.saturating_sub(resolved)).unwrap_or(u32::MAX)
    }

    /// The account as a snapshot.
    #[allow(clippy::too_many_arguments)]
    pub fn snapshot(
        &self,
        seq: u64,
        prev_seq: u64,
        at_min: u64,
        clock_set: Evidence,
        clock_jump: bool,
        build: u32,
        build_id: Option<String>,
        reason: SnapshotReason,
    ) -> TurnAccounting {
        TurnAccounting {
            epoch: self.epoch,
            seq,
            prev_seq,
            at_min,
            clock_set,
            clock_jump,
            build,
            build_id,
            reason,
            clean_stop: reason == SnapshotReason::Stop,
            admitted: self.admitted,
            finalized: self.finalized,
            finalized_unadmitted: self.finalized_unadmitted,
            unfinished: self.unfinished,
            evicted: self.evicted,
            late_finish: self.late_finish,
            last_seq: self.last_seq,
            published: self.published,
            refused: self.refused,
            bus_failed: self.bus_failed,
            lost_queue: self.lost_queue,
            pending: self.pending(),
            cases_truncated: self.cases_truncated,
            proofs_truncated: self.proofs_truncated,
            saturated: self.saturated,
        }
    }
}

static ACCOUNT: Mutex<Option<Account>> = Mutex::new(None);

/// The account, locked and made on first use; none if a thread panicked
/// holding it.
pub(crate) fn account() -> Option<std::sync::MutexGuard<'static, Option<Account>>> {
    let mut guard = ACCOUNT.lock().ok()?;
    if guard.is_none() {
        *guard = Some(Account::new(new_epoch()));
    }
    Some(guard)
}

/// The ledger of one session's events.
#[derive(Debug)]
pub struct Ledger {
    open: BTreeMap<u64, Open>,
    /// The newest turn admitted: what the input's transcription is of.
    admitted: Option<u64>,
    heard: BTreeMap<u64, u32>,
    evicted: std::collections::VecDeque<u64>,
    /// Whether the kernel's clock is kept by a time client, read once as a
    /// record is finalized (a syscall that only reads; no file).
    clock: fn() -> Option<bool>,
}

/// A transcription's words, counted: the text is not kept.
fn words(text: &str) -> u32 {
    u32::try_from(text.split_whitespace().count()).unwrap_or(u32::MAX)
}

/// How the session's `turn_finished` outcome reads for a scorer.
fn outcome_of(why: &str) -> Outcome {
    match why {
        "provider_failed" => Outcome::Error,
        "no_audio_answer" => Outcome::NoAnswer,
        why if why.starts_with("audio_written") => Outcome::Answered,
        _ => Outcome::Cancelled,
    }
}

/// How a completion reads as software (a `turn_finished` whose outcome is a
/// delivery outcome): `completed` only on a provider write, a settled
/// output and a complete request; never from the legacy outcome's name.
fn completion_terminal(
    why: &str,
    provider_wrote: bool,
    local_wrote: bool,
    settled: Evidence,
    complete: Evidence,
    gaps: Option<u32>,
) -> Terminal {
    if why == "provider_failed" {
        return Terminal::ProviderFailed;
    }
    match (provider_wrote, settled, complete) {
        (true, Evidence::Yes, Evidence::Yes) => match gaps {
            Some(0) => Terminal::Completed,
            Some(_) => Terminal::CompletedWithGaps,
            None => Terminal::Unknown,
        },
        (false, Evidence::Yes, _) if local_wrote => Terminal::CompletedLocal,
        (false, _, _) if !local_wrote => Terminal::NoAudio,
        _ => Terminal::Unknown,
    }
}

impl Ledger {
    pub fn new() -> Self {
        Self::with_clock(lamp_ipc::clock_synced)
    }

    /// A ledger reading the clock's trust from `clock` (tests give one).
    pub fn with_clock(clock: fn() -> Option<bool>) -> Self {
        Self {
            open: BTreeMap::new(),
            admitted: None,
            heard: BTreeMap::new(),
            evicted: std::collections::VecDeque::new(),
            clock,
        }
    }

    /// The record this event finishes, if it is a turn's end. `at_min` is
    /// the time now in whole minutes since the Unix epoch. The account is
    /// kept as the turns pass.
    pub fn observe(
        &mut self,
        event: &Value,
        cases: &mut Cases,
        account: &mut Account,
        at_min: u64,
    ) -> Option<TurnRecord> {
        let made = self.observed(event, cases, account, at_min);
        let unfinished = self.open.values().filter(|open| open.admitted).count();
        account.unfinished = u32::try_from(unfinished).unwrap_or(u32::MAX);
        made
    }

    fn observed(
        &mut self,
        event: &Value,
        cases: &mut Cases,
        account: &mut Account,
        at_min: u64,
    ) -> Option<TurnRecord> {
        let turn = event["turn"].as_u64();
        let at = event["at_us"].as_u64();
        let kind = event["kind"].as_str()?;
        match (kind, turn, at) {
            ("local_endpoint", Some(turn), Some(at)) => {
                self.entry(turn, account).endpoint_us.get_or_insert(at);
            }
            ("input_admitted", Some(turn), _) => {
                self.admitted = Some(turn);
                let origin = origin_of(event);
                let open = self.entry(turn, account);
                if !open.admitted {
                    open.admitted = true;
                    open.origin = origin;
                    Account::add(&mut account.admitted, 1, &mut account.saturated);
                }
            }
            ("speaker_first_write", Some(turn), Some(at)) => {
                let open = self.entry(turn, account);
                open.first_sound_us.get_or_insert(at);
                open.provider_wrote = true;
            }
            (kind, Some(turn), _)
                if kind
                    .strip_suffix("_first_write")
                    .is_some_and(|origin| LOCAL_WRITES.contains(&origin)) =>
            {
                self.entry(turn, account).local_wrote = true;
            }
            ("function_named", Some(turn), _) => {
                let open = self.entry(turn, account);
                open.tool_calls = open.tool_calls.saturating_add(1);
            }
            ("transcript", Some(turn), _) if event["finished"] == true => {
                if let Some(text) = event["text"].as_str() {
                    let open = self.entry(turn, account);
                    open.words_said =
                        Some(open.words_said.unwrap_or(0).saturating_add(words(text)));
                }
            }
            ("transcript", None, _) if event["finished"] == true => {
                if let (Some(turn), Some(text)) = (self.admitted, event["text"].as_str()) {
                    let count = self.heard.entry(turn).or_insert(0);
                    *count = count.saturating_add(words(text));
                }
            }
            ("turn_finished", Some(turn), _) => {
                return self.finish(turn, event, cases, account, at_min);
            }
            _ => {}
        }
        None
    }

    fn entry(&mut self, turn: u64, account: &mut Account) -> &mut Open {
        if !self.open.contains_key(&turn)
            && self.open.len() >= MOST_OPEN
            && let Some(oldest) = self.open.keys().next().copied()
        {
            if self.open.remove(&oldest).is_some_and(|open| open.admitted) {
                Account::add(&mut account.evicted, 1, &mut account.saturated);
            }
            self.heard.remove(&oldest);
            if self.evicted.len() >= MOST_EVICTED {
                self.evicted.pop_front();
            }
            self.evicted.push_back(oldest);
        }
        self.open.entry(turn).or_default()
    }

    fn finish(
        &mut self,
        turn: u64,
        event: &Value,
        cases: &mut Cases,
        account: &mut Account,
        at_min: u64,
    ) -> Option<TurnRecord> {
        if let Some(at) = self.evicted.iter().position(|evicted| *evicted == turn) {
            // Counted once, as evicted: its late finish is dropped and said.
            self.evicted.remove(at);
            // Whatever a later event made of the turn again goes with it.
            self.open.remove(&turn);
            self.heard.remove(&turn);
            let (_, _) = cases.take(turn);
            Account::add(&mut account.late_finish, 1, &mut account.saturated);
            return None;
        }
        let open = self.open.remove(&turn).unwrap_or_default();
        let heard = self.heard.remove(&turn);
        let (mut failed, mut proofs) = cases.take(turn);
        let timeouts = failed
            .iter()
            .filter(|call| call.kind == CallKind::Tool && call.outcome == CaseOutcome::Timeout)
            .count();
        let errors = failed
            .iter()
            .filter(|call| call.kind == CallKind::Tool && call.outcome == CaseOutcome::Error)
            .count();
        let sound = open
            .first_sound_us
            .zip(open.endpoint_us)
            .and_then(|(sound, endpoint)| sound.checked_sub(endpoint))
            .map(|us| u32::try_from(us / 1_000).unwrap_or(u32::MAX));
        let why = event["outcome"].as_str().unwrap_or_default();
        let gaps = event["playback_gaps"]
            .as_u64()
            .map(|gaps| u32::try_from(gaps).unwrap_or(u32::MAX));
        let settled = evidence(event, "settled");
        let provider_complete = evidence(event, "provider_complete");
        let terminal = if DELIVERY_OUTCOMES.contains(&why) {
            completion_terminal(
                why,
                open.provider_wrote,
                open.local_wrote,
                settled,
                provider_complete,
                gaps,
            )
        } else if why.is_empty() {
            Terminal::Unknown
        } else {
            terminal_of(why)
        };
        let cases_truncated = failed.len().saturating_sub(TurnRecord::MOST_CASES);
        let proofs_truncated = proofs.len().saturating_sub(TurnRecord::MOST_CASES);
        failed.truncate(TurnRecord::MOST_CASES);
        proofs.truncate(TurnRecord::MOST_CASES);
        let cases_truncated = u32::try_from(cases_truncated).unwrap_or(u32::MAX);
        let proofs_truncated = u32::try_from(proofs_truncated).unwrap_or(u32::MAX);
        let saturated = &mut account.saturated;
        Account::add(&mut account.cases_truncated, cases_truncated, saturated);
        Account::add(&mut account.proofs_truncated, proofs_truncated, saturated);
        if open.admitted {
            Account::add(&mut account.finalized, 1, saturated);
        } else {
            Account::add(&mut account.finalized_unadmitted, 1, saturated);
        }
        let (epoch, seq) = account.next_key();
        Some(TurnRecord {
            turn,
            at_min,
            heard_to_first_sound_ms: sound,
            cut_ins: None,
            tool_calls: open.tool_calls,
            tool_timeouts: u32::try_from(timeouts).unwrap_or(u32::MAX),
            tool_errors: u32::try_from(errors).unwrap_or(u32::MAX),
            outcome: outcome_of(why),
            words_heard: heard,
            words_said: open.words_said,
            heard_wrongly: false,
            name_missed: false,
            held_then_repeated: false,
            failed,
            proofs,
            route: Route::Unknown,
            // The publishing thread stamps the build, read once there.
            build: 0,
            epoch,
            seq,
            admission: if open.admitted {
                Admission::Admitted
            } else {
                Admission::Unadmitted
            },
            origin: open.origin,
            terminal,
            provider_wrote: open.provider_wrote.into(),
            local_wrote: open.local_wrote.into(),
            provider_audio: evidence(event, "provider_audio_seen"),
            settled,
            provider_complete,
            playback_gaps: gaps,
            build_id: None,
            clock_set: (self.clock)().map_or(Evidence::Unknown, Evidence::from),
            cases_truncated,
            proofs_truncated,
            signals_measured: false,
        })
    }
}

impl Default for Ledger {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Ledger {
    /// The voice's session ends in order: the publishing thread tells what
    /// it holds and the last account (`clean_stop`), waiting a second at most
    /// (#8830). Nothing when the switch is off or the thread never started.
    fn drop(&mut self) {
        stop();
    }
}

/// What the publishing thread is handed.
enum Told {
    Record(TurnRecord),
    /// The voice is stopping in order: tell what is queued, then the last
    /// snapshot, then answer.
    Stop(mpsc::SyncSender<()>),
}

static OUT: OnceLock<Option<mpsc::SyncSender<Told>>> = OnceLock::new();

/// How often the account is told while the voice runs, idle or not.
pub const SNAPSHOT_EVERY: std::time::Duration = std::time::Duration::from_secs(600);
/// The most a clean stop waits for the queue to be told.
pub const STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

/// The publishing thread, started once (the bus and the build's state are
/// opened there, never by the caller); none if it could not start.
fn out() -> Option<&'static mpsc::SyncSender<Told>> {
    OUT.get_or_init(|| {
        let (to_thread, from_callers) = mpsc::sync_channel::<Told>(8);
        let spawned = std::thread::Builder::new()
            .name("turn-ledger".into())
            .spawn(move || publish(from_callers))
            .is_ok();
        spawned.then_some(to_thread)
    })
    .as_ref()
}

/// Start the publishing thread, so the account is told every
/// [`SNAPSHOT_EVERY`] from the ledger's start, before any turn ends.
pub fn start() {
    if on() {
        let _ = out();
    }
}

/// Tell a finished turn's record: one `try_send` to the thread that
/// publishes, never waited on. A full queue (or a thread gone) drops the
/// record and counts it in the account's `lost_queue`.
pub fn told(record: TurnRecord) {
    if !on() {
        return;
    }
    let sent = out().is_some_and(|out| out.try_send(Told::Record(record)).is_ok());
    if !sent && let Some(mut account) = account() {
        let account = account.get_or_insert_with(|| Account::new(new_epoch()));
        Account::add(&mut account.lost_queue, 1, &mut account.saturated);
    }
}

/// The voice stops in order: the thread tells what it holds, then the last
/// snapshot (`stop`, `clean_stop`). Waits [`STOP_WAIT`] at most; what was not
/// told stays `pending` in that snapshot, never counted as told.
pub fn stop() {
    if !on() {
        return;
    }
    let Some(out) = OUT.get().and_then(Option::as_ref) else {
        return;
    };
    let (answer, answered) = mpsc::sync_channel(1);
    let until = std::time::Instant::now() + STOP_WAIT;
    let mut stop = Told::Stop(answer);
    loop {
        match out.try_send(stop) {
            Ok(()) => break,
            Err(mpsc::TrySendError::Full(again)) if std::time::Instant::now() < until => {
                stop = again;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(_) => return,
        }
    }
    let _ = answered.recv_timeout(until.saturating_duration_since(std::time::Instant::now()));
}

/// Where the account's clock is told from.
struct Snapshots {
    seq: u64,
    epoch: u64,
    /// The wall clock (seconds) and the monotonic one (microseconds) at the
    /// last snapshot.
    last: Option<(u64, u64)>,
}

impl Snapshots {
    /// The next snapshot of `account`, if it can be made.
    fn next(
        &mut self,
        account: &Account,
        build: u32,
        build_id: &Option<String>,
        reason: SnapshotReason,
    ) -> TurnAccounting {
        if account.epoch != self.epoch {
            self.epoch = account.epoch;
            self.seq = 0;
        }
        let prev = self.seq;
        self.seq = self.seq.saturating_add(1);
        let wall = now_secs();
        let mono = lamp_ipc::monotonic_us();
        let jump = self.last.is_some_and(|(was_wall, was_mono)| {
            let wall_gone = i128::from(wall) - i128::from(was_wall);
            let mono_gone = i128::from(mono.saturating_sub(was_mono) / 1_000_000);
            wall_gone < 0 || (wall_gone - mono_gone).abs() > 120
        });
        self.last = Some((wall, mono));
        let clock = lamp_ipc::clock_synced().map_or(Evidence::Unknown, Evidence::from);
        account.snapshot(
            self.seq,
            prev,
            wall / 60,
            clock,
            jump,
            build,
            build_id.clone(),
            reason,
        )
    }
}

fn publish(told: mpsc::Receiver<Told>) {
    let (build, build_id) = build_of(&read_state());
    let bus = lamp_bus::Bus::from_environment().ok();
    let mut records = bus.as_ref().and_then(|bus| {
        bus.publisher_declared(TurnRecord::TOPIC, &TurnRecord::declaration(), "voice")
            .ok()
    });
    let mut accounts = bus.as_ref().and_then(|bus| {
        bus.publisher_declared(
            TurnAccounting::TOPIC,
            &TurnAccounting::declaration(),
            "voice",
        )
        .ok()
    });
    let mut snapshots = Snapshots {
        seq: 0,
        epoch: 0,
        last: None,
    };
    serve(
        &told,
        SNAPSHOT_EVERY,
        |mut record| {
            record.build = build;
            record.build_id = build_id.clone();
            if record.check().is_err() {
                return Err(Resolved::Refused);
            }
            match records.as_mut() {
                Some(out) => out
                    .publish_json(lamp_ipc::monotonic_us(), &record)
                    .map(|_| ())
                    .map_err(|error| {
                        eprintln!("lamp-voice: a turn record was not told: {error}");
                        Resolved::BusFailed
                    }),
                None => Err(Resolved::BusFailed),
            }
        },
        |reason| {
            let Some(snapshot) = account().and_then(|account| {
                account
                    .as_ref()
                    .map(|account| snapshots.next(account, build, &build_id, reason))
            }) else {
                return;
            };
            // Best effort: a snapshot the bus did not take is seen as a gap
            // in the next one's `prev_seq`.
            if let Some(out) = accounts.as_mut()
                && snapshot.check().is_ok()
            {
                let _ = out.publish_json(lamp_ipc::monotonic_us(), &snapshot);
            }
        },
    );
}

/// The publishing thread's loop, with the bus given as closures so a test can
/// stand in for it: each queued record is written (and counted in the
/// account), and the account is told every `every` on the loop's own
/// deadline, whether or not the queue is empty, and once when the voice stops
/// in order. A stop is read in the order the queue holds it, after the
/// records queued before it, so a record still behind a slow write is
/// pending, not told.
fn serve(
    told: &mpsc::Receiver<Told>,
    every: std::time::Duration,
    mut write: impl FnMut(TurnRecord) -> Result<(), Resolved>,
    mut tell: impl FnMut(SnapshotReason),
) {
    let mut due = std::time::Instant::now() + every;
    loop {
        // The snapshot is due on its own deadline, not when the queue is
        // empty: a steady backlog (a record always waiting) must not put it
        // off (#8988).
        if std::time::Instant::now() >= due {
            tell(SnapshotReason::Periodic);
            due = std::time::Instant::now() + every;
        }
        let wait = due.saturating_duration_since(std::time::Instant::now());
        match told.recv_timeout(wait) {
            Ok(Told::Record(record)) => {
                let result = write(record);
                if let Some(mut account) = account()
                    && let Some(account) = account.as_mut()
                {
                    resolve(account, result);
                }
            }
            Ok(Told::Stop(answer)) => {
                tell(SnapshotReason::Stop);
                let _ = answer.try_send(());
                return;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// How a record the thread took ended, apart from being told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resolved {
    Refused,
    BusFailed,
}

/// Count a record the thread took as told, refused or failed on the bus.
fn resolve(account: &mut Account, result: Result<(), Resolved>) {
    let saturated = &mut account.saturated;
    match result {
        Ok(()) => Account::add(&mut account.published, 1, saturated),
        Err(Resolved::Refused) => Account::add(&mut account.refused, 1, saturated),
        Err(Resolved::BusFailed) => Account::add(&mut account.bus_failed, 1, saturated),
    }
}

/// `lamp-update`'s `state.json`, read once by the publishing thread.
fn read_state() -> String {
    std::fs::read_to_string("/var/lib/lampos-update/state.json").unwrap_or_default()
}

/// The build number and id `state` names (`{"installed":{"sequence":N,
/// "commit":"<hex>"}}`): 0 and none when it can't be read. The id is the
/// commit's first 12, as the hello's build says it, only when the commit is
/// 12 to 40 lowercase hex characters; anything else is none, never cut from
/// something odd.
pub fn build_of(state: &str) -> (u32, Option<String>) {
    let state: Value = serde_json::from_str(state.trim()).unwrap_or(Value::Null);
    let installed = &state["installed"];
    let build = installed["sequence"]
        .as_u64()
        .and_then(|sequence| u32::try_from(sequence).ok())
        .unwrap_or(0);
    let id = installed["commit"]
        .as_str()
        .filter(|commit| {
            (12..=40).contains(&commit.len())
                && commit
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        .map(|commit| commit[..12].to_owned())
        .filter(|id| lamp_msgs::doctor::build_id_ok(id));
    (build, id)
}

/// This lamp's build number from `lamp-update`'s `state.json`, 0 when it
/// can't be read.
pub fn build_number() -> u32 {
    build_of(&read_state()).0
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The time now in whole minutes since the Unix epoch.
pub fn now_min() -> u64 {
    now_secs() / 60
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn finished(ledger: &mut Ledger, cases: &mut Cases, events: &[Value]) -> Vec<TurnRecord> {
        events
            .iter()
            .filter_map(|event| ledger.observe(event, cases, &mut Account::new(7), 29_000_000))
            .collect()
    }

    #[test]
    fn a_wait_past_two_minutes_is_told_as_the_most_a_case_may_say() {
        // A request number no other test uses: the statics are shared.
        let request = 4_000_000_017;
        failed_if(
            true,
            request,
            CallKind::Llm,
            CaseOutcome::Timeout,
            None,
            None,
            600_000,
        );
        let (failed, _) = take(request);
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].waited_ms, MOST_WAIT_MS);
        assert_eq!(failed[0].request, request);
    }

    #[test]
    fn a_turn_makes_one_record_with_its_times_counts_and_no_words() {
        let mut ledger = Ledger::with_clock(|| Some(true));
        let mut cases = Cases::default();
        let made = finished(
            &mut ledger,
            &mut cases,
            &[
                json!({"kind":"input_admitted","turn":3,"at_us":1_000_000}),
                json!({"kind":"transcript","turn":null,"text":"set a timer for ten minutes","finished":true,"at_us":1_100_000}),
                json!({"kind":"local_endpoint","turn":3,"at_us":2_000_000}),
                json!({"kind":"function_named","turn":3,"at_us":2_400_000}),
                json!({"kind":"speaker_first_write","turn":3,"at_us":3_850_000}),
                json!({"kind":"transcript","turn":3,"text":"Timer set for ten minutes.","finished":true,"at_us":4_000_000}),
                json!({"kind":"turn_finished","turn":3,"outcome":"audio_written_unscored","at_us":5_000_000}),
            ],
        );
        assert_eq!(made.len(), 1);
        let record = &made[0];
        assert_eq!(record.turn, 3);
        assert_eq!(record.heard_to_first_sound_ms, Some(1_850));
        assert_eq!(record.outcome, Outcome::Answered);
        assert_eq!(record.tool_calls, 1);
        assert_eq!(record.words_heard, Some(6));
        assert_eq!(record.words_said, Some(5));
        // The publishing thread stamps the build, read once there.
        assert_eq!(record.build, 0);
        // Nothing of what was said is in what goes out.
        let sent = serde_json::to_string(record).unwrap();
        for word in ["timer", "Timer", "ten", "minutes", "set a"] {
            assert!(!sent.contains(word), "{word} in {sent}");
        }
    }

    #[test]
    fn the_outcome_reads_the_sessions_and_a_turn_with_no_answer_has_no_sound() {
        let mut ledger = Ledger::with_clock(|| Some(true));
        let mut cases = Cases::default();
        for (why, want) in [
            ("provider_failed", Outcome::Error),
            ("no_audio_answer", Outcome::NoAnswer),
            (
                "audio_written_with_playback_gaps_unscored",
                Outcome::Answered,
            ),
            ("stopped by the person", Outcome::Cancelled),
        ] {
            let made = finished(
                &mut ledger,
                &mut cases,
                &[
                    json!({"kind":"local_endpoint","turn":4,"at_us":1_000}),
                    json!({"kind":"turn_finished","turn":4,"outcome":why,"at_us":9_000}),
                ],
            );
            assert_eq!(made[0].outcome, want, "{why}");
            assert_eq!(made[0].heard_to_first_sound_ms, None);
            assert_eq!(made[0].words_heard, None);
        }
    }

    #[test]
    fn a_failed_call_is_a_case_of_its_turn_and_only_of_its_turn() {
        let mut ledger = Ledger::with_clock(|| Some(true));
        let mut cases = Cases::default();
        let call = |request, kind, outcome| FailedCall {
            kind,
            outcome,
            http: None,
            fault: Some(Fault::ResponseTimeout),
            waited_ms: 4_500,
            request,
        };
        cases.failed(5, call(5, CallKind::Tool, CaseOutcome::Timeout));
        cases.failed(5, call(5, CallKind::Tool, CaseOutcome::Error));
        cases.failed(6, call(6, CallKind::Llm, CaseOutcome::Timeout));
        cases.proved(
            5,
            Proof {
                kind: CallKind::Memory,
                proved: false,
            },
        );
        let made = finished(
            &mut ledger,
            &mut cases,
            &[json!({"kind":"turn_finished","turn":5,"outcome":"no_audio_answer","at_us":1})],
        );
        assert_eq!(made[0].failed.len(), 2);
        assert_eq!((made[0].tool_timeouts, made[0].tool_errors), (1, 1));
        assert_eq!(made[0].proofs.len(), 1);
        // Turn 6's case waits for turn 6, and is taken once.
        let later = finished(
            &mut ledger,
            &mut cases,
            &[
                json!({"kind":"turn_finished","turn":6,"outcome":"no_audio_answer","at_us":2}),
                json!({"kind":"turn_finished","turn":5,"outcome":"no_audio_answer","at_us":3}),
            ],
        );
        assert_eq!(later[0].failed.len(), 1);
        assert_eq!(later[0].failed[0].kind, CallKind::Llm);
        assert!(later[1].failed.is_empty());
    }

    #[test]
    fn a_failed_service_call_reads_as_a_case_with_fixed_codes_only() {
        use crate::second_provider::net::Error;
        let case = |error: Error| case_of(&error);
        assert_eq!(
            case(Error::Status(429)),
            (CaseOutcome::Refused, Some(429), Some(Fault::RateLimited))
        );
        assert_eq!(
            case(Error::Status(503)),
            (
                CaseOutcome::Error,
                Some(503),
                Some(Fault::ServerUnavailable)
            )
        );
        assert_eq!(
            case(Error::Status(404)),
            (CaseOutcome::Error, Some(404), Some(Fault::ServerRejected))
        );
        assert_eq!(
            case(Error::Timeout("speech socket connect")),
            (CaseOutcome::Timeout, None, Some(Fault::ConnectTimeout))
        );
        assert_eq!(
            case(Error::Timeout("chat stream data")),
            (CaseOutcome::Timeout, None, Some(Fault::ResponseTimeout))
        );
        assert_eq!(
            case(Error::Transport("speech to text send")),
            (CaseOutcome::Error, None, Some(Fault::Transport))
        );
        assert_eq!(
            case(Error::KeyInvalid),
            (CaseOutcome::Refused, Some(400), Some(Fault::Authentication))
        );
    }

    /// The worker is a process of its own (#8766's read): a call that fails
    /// there is told in its static, which the coordinator's ledger never sees.
    /// What crosses is `ProviderOutput::Cases`, as the wire writes it.
    #[test]
    fn a_failed_call_in_the_worker_reaches_the_coordinators_record_over_the_wire() {
        use crate::provider_worker::ProviderOutput;
        use std::time::Duration;
        // Request numbers no other test uses: the statics are shared.
        const REQUEST: u64 = 9_000_001;
        // The worker's side: the call fails, and is told in ITS process.
        let (outcome, http, fault) = case_of(&crate::second_provider::net::Error::Status(429));
        failed_if(
            true,
            REQUEST,
            CallKind::Llm,
            outcome,
            http,
            fault,
            Duration::from_millis(800).as_millis() as u64,
        );
        proved_if(true, REQUEST, CallKind::Memory, false);
        // With the switch off a worker tells nothing at all.
        failed_if(
            false,
            REQUEST + 1,
            CallKind::Tts,
            CaseOutcome::Error,
            None,
            None,
            1,
        );
        assert_eq!(take(REQUEST + 1), (Vec::new(), Vec::new()));
        let (failed, proofs) = take(REQUEST);
        assert_eq!((failed.len(), proofs.len()), (1, 1));
        // It left the worker's static: the record cannot take it from there.
        assert_eq!(take(REQUEST), (Vec::new(), Vec::new()));
        // What goes over the channel is the wire's text.
        let sent = serde_json::to_string(&ProviderOutput::Cases {
            request: REQUEST,
            failed,
            proofs,
        })
        .unwrap();
        assert!(!sent.contains("Mai"));
        // The coordinator's side, a process with nothing in its static.
        let ProviderOutput::Cases {
            request,
            failed,
            proofs,
        } = serde_json::from_str(&sent).unwrap()
        else {
            panic!("not the cases: {sent}");
        };
        // Off, they are dropped at the coordinator.
        told_cases_if(false, request, failed.clone(), proofs.clone());
        assert_eq!(take(REQUEST), (Vec::new(), Vec::new()));
        told_cases_if(true, request, failed, proofs);
        let mut ledger = Ledger::with_clock(|| Some(true));
        let mut guard = cases().expect("the statics");
        let made = ledger
            .observe(
                &json!({"kind":"turn_finished","turn":REQUEST,"outcome":"provider_failed","at_us":1}),
                &mut guard,
                &mut Account::new(1),
                0,
            )
            .expect("the turn's record");
        assert_eq!(made.failed.len(), 1);
        assert_eq!(made.failed[0].http, Some(429));
        assert_eq!(made.failed[0].fault, Some(Fault::RateLimited));
        assert_eq!(made.failed[0].kind, CallKind::Llm);
        assert_eq!(made.proofs.len(), 1);
        assert_eq!(made.outcome, Outcome::Error);
    }

    #[test]
    fn waiting_cases_and_open_turns_are_bounded() {
        let mut cases = Cases::default();
        for request in 0..(MOST_WAITING as u64 * 2) {
            cases.failed(
                request,
                FailedCall {
                    kind: CallKind::Stt,
                    outcome: CaseOutcome::Error,
                    http: Some(500),
                    fault: None,
                    waited_ms: 1,
                    request,
                },
            );
        }
        assert_eq!(cases.failed.len(), MOST_WAITING);
        let mut ledger = Ledger::with_clock(|| Some(true));
        let mut account = Account::new(1);
        for turn in 0..(MOST_OPEN as u64 * 3) {
            ledger.observe(
                &json!({"kind":"input_admitted","turn":turn,"at_us":1}),
                &mut cases,
                &mut account,
                0,
            );
        }
        assert!(ledger.open.len() <= MOST_OPEN);
    }

    /// A turn's events, from its admission to its finish with `finish`'s
    /// keys, with the first writes named.
    fn turn_events(turn: u64, writes: &[&str], finish: Value) -> Vec<Value> {
        let mut events = vec![
            json!({"kind":"input_admitted","turn":turn,"origin":"person","at_us":1_000}),
            json!({"kind":"local_endpoint","turn":turn,"at_us":2_000}),
        ];
        for write in writes {
            events.push(json!({"kind":format!("{write}_first_write"),"turn":turn,"at_us":3_000}));
        }
        let mut finish = finish;
        finish["kind"] = json!("turn_finished");
        finish["turn"] = json!(turn);
        finish["at_us"] = json!(9_000);
        events.push(finish);
        events
    }

    fn one(writes: &[&str], finish: Value) -> TurnRecord {
        let mut ledger = Ledger::with_clock(|| Some(true));
        let mut account = Account::new(7);
        let mut made: Vec<TurnRecord> = turn_events(4, writes, finish)
            .iter()
            .filter_map(|event| ledger.observe(event, &mut Cases::default(), &mut account, 1))
            .collect();
        assert_eq!(made.len(), 1);
        made.remove(0)
    }

    #[test]
    fn completed_needs_a_provider_write_a_settled_output_and_a_complete_request() {
        let done = json!({"outcome":"audio_written_unscored","playback_gaps":0,"settled":true,"provider_complete":true,"provider_audio_seen":true});
        let record = one(&["speaker"], done.clone());
        assert_eq!(record.terminal, Terminal::Completed);
        assert_eq!(
            (record.provider_wrote, record.local_wrote),
            (Evidence::Yes, Evidence::No)
        );
        assert_eq!(
            (record.admission, record.origin),
            (Admission::Admitted, Origin::Person)
        );
        let mut gaps = done.clone();
        gaps["playback_gaps"] = json!(2);
        gaps["outcome"] = json!("audio_written_with_playback_gaps_unscored");
        assert_eq!(
            one(&["speaker"], gaps).terminal,
            Terminal::CompletedWithGaps
        );
        // The provider's audio arrived and nothing of it was written.
        let arrived = one(&[], done.clone());
        assert_eq!(arrived.terminal, Terminal::NoAudio);
        assert_eq!(
            (arrived.provider_audio, arrived.provider_wrote),
            (Evidence::Yes, Evidence::No)
        );
        // The legacy name says written; without the settled key it is unknown.
        let old = json!({"outcome":"audio_written_unscored","playback_gaps":0});
        let unknown = one(&["speaker"], old);
        assert_eq!(unknown.terminal, Terminal::Unknown);
        assert_eq!(
            (unknown.settled, unknown.provider_complete),
            (Evidence::Unknown, Evidence::Unknown)
        );
        // An audible failure notice is the provider's failure, with a local write.
        let failed = one(
            &["failure_notice"],
            json!({"outcome":"provider_failed","playback_gaps":0,"settled":true,"provider_complete":false}),
        );
        assert_eq!(failed.terminal, Terminal::ProviderFailed);
        assert_eq!(
            (failed.provider_wrote, failed.local_wrote),
            (Evidence::No, Evidence::Yes)
        );
        // A local clip (a skill's sound, an offline reminder), settled.
        for clip in ["skill_sound", "offline_ring"] {
            let local = one(
                &[clip],
                json!({"outcome":"no_audio_answer","playback_gaps":0,"settled":true,"provider_complete":false}),
            );
            assert_eq!(local.terminal, Terminal::CompletedLocal, "{clip}");
        }
        // A partial answer the person cut: cancelled, with its write kept.
        let cut = one(
            &["speaker"],
            json!({"outcome":"user_interrupted","provider_audio_seen":true,"playback_gaps":0,"settled":false}),
        );
        assert_eq!(cut.terminal, Terminal::CancelledPerson);
        assert_eq!(cut.provider_wrote, Evidence::Yes);
        // A cancel reason off the map is other, never a completion.
        assert_eq!(
            one(&["speaker"], json!({"outcome":"a reason nobody listed"})).terminal,
            Terminal::CancelledOther
        );
        assert_eq!(one(&[], json!({})).terminal, Terminal::Unknown);
    }

    #[test]
    fn every_admitted_turn_counts_once_across_eviction_late_finish_and_a_stop() {
        let mut ledger = Ledger::with_clock(|| None);
        let mut account = Account::new(7);
        let mut cases = Cases::default();
        let mut seen = |ledger: &mut Ledger, account: &mut Account, event: Value| {
            let made = ledger.observe(&event, &mut cases, account, 1);
            let a = account.snapshot(
                1,
                0,
                1,
                Evidence::Unknown,
                false,
                0,
                None,
                SnapshotReason::Periodic,
            );
            // Nothing told yet: every record is pending.
            assert!(a.check().is_ok(), "{a:?}");
            made
        };
        let total = MOST_OPEN as u64 + 3;
        for turn in 1..=total {
            seen(
                &mut ledger,
                &mut account,
                json!({"kind":"input_admitted","turn":turn,"at_us":1}),
            );
        }
        assert_eq!(
            (account.admitted, account.evicted, account.unfinished),
            (19, 3, 16)
        );
        // Turn 1 was evicted: its finish is dropped, counted once.
        assert!(
            seen(
                &mut ledger,
                &mut account,
                json!({"kind":"turn_finished","turn":1,"outcome":"no_audio_answer"})
            )
            .is_none()
        );
        assert_eq!(
            (account.late_finish, account.finalized, account.evicted),
            (1, 0, 3)
        );
        let record = seen(
            &mut ledger,
            &mut account,
            json!({"kind":"turn_finished","turn":5,"outcome":"no_audio_answer"}),
        )
        .unwrap();
        assert_eq!((record.epoch, record.seq), (7, 1));
        assert_eq!(record.clock_set, Evidence::Unknown);
        // A notice with no admission: its own count, the next sequence.
        let notice = seen(
            &mut ledger,
            &mut account,
            json!({"kind":"turn_finished","turn":99,"outcome":"no_audio_answer"}),
        )
        .unwrap();
        assert_eq!((notice.admission, notice.seq), (Admission::Unadmitted, 2));
        assert_eq!(
            (
                account.finalized,
                account.finalized_unadmitted,
                account.unfinished
            ),
            (1, 1, 15)
        );
        // The stop's snapshot keeps what is open and what is not told.
        let stop = account.snapshot(2, 1, 1, Evidence::Yes, false, 0, None, SnapshotReason::Stop);
        assert!(stop.check().is_ok() && stop.clean_stop);
        assert_eq!((stop.unfinished, stop.pending), (15, 2));
    }

    #[test]
    fn a_record_left_queued_or_failed_on_the_bus_is_never_counted_as_told() {
        let mut account = Account::new(3);
        let mut ledger = Ledger::with_clock(|| Some(false));
        for turn in 1..=5 {
            for event in turn_events(
                turn,
                &["speaker"],
                json!({"outcome":"audio_written_unscored","playback_gaps":0,"settled":true,"provider_complete":true}),
            ) {
                ledger.observe(&event, &mut Cases::default(), &mut account, 1);
            }
        }
        assert_eq!((account.last_seq, account.pending()), (5, 5));
        resolve(&mut account, Ok(()));
        resolve(&mut account, Err(Resolved::BusFailed));
        resolve(&mut account, Err(Resolved::Refused));
        Account::add(&mut account.lost_queue, 1, &mut account.saturated);
        let snapshot =
            account.snapshot(4, 3, 1, Evidence::No, false, 0, None, SnapshotReason::Stop);
        assert!(snapshot.check().is_ok());
        assert_eq!(
            (
                snapshot.published,
                snapshot.bus_failed,
                snapshot.refused,
                snapshot.lost_queue,
                snapshot.pending
            ),
            (1, 1, 1, 1, 1)
        );
        // A dropped snapshot is a gap the next one shows.
        let next = account.snapshot(
            6,
            4,
            1,
            Evidence::No,
            false,
            0,
            None,
            SnapshotReason::Periodic,
        );
        assert!(next.check().is_ok() && next.seq - next.prev_seq == 2);
    }

    #[test]
    fn a_count_stops_at_its_most_and_says_so_and_a_spent_sequence_draws_a_new_epoch() {
        let mut account = Account::new(9);
        account.published = u32::MAX - 1;
        Account::add(&mut account.published, 1, &mut account.saturated);
        assert!(!account.saturated);
        Account::add(&mut account.published, 1, &mut account.saturated);
        assert_eq!((account.published, account.saturated), (u32::MAX, true));
        let mut spent = Account::new(9);
        spent.last_seq = u64::MAX - 1;
        assert_eq!(spent.next_key(), (9, u64::MAX));
        spent.unfinished = 2;
        let (epoch, seq) = spent.next_key();
        assert!(epoch != 9 && epoch != 0);
        assert_eq!((seq, spent.admitted, spent.unfinished), (1, 2, 2));
    }

    #[test]
    fn the_build_is_its_sequence_and_the_first_twelve_of_a_lowercase_hex_commit() {
        let full =
            r#"{"installed":{"sequence":188,"commit":"3e8af97d64bd5b4992bda939141dfe84840d0c43"}}"#;
        assert_eq!(build_of(full), (188, Some("3e8af97d64bd".into())));
        for odd in [
            "abc1234",
            "3E8AF97D64BD5B49",
            "3e8af97d64bd5b4992bda939141dfe84840d0c43ff",
            "3e8af97d64bg",
        ] {
            let state = format!(r#"{{"installed":{{"sequence":7,"commit":"{odd}"}}}}"#);
            assert_eq!(build_of(&state), (7, None), "{odd}");
        }
        assert_eq!(build_of(""), (0, None));
        assert_eq!(build_of("not json"), (0, None));
    }

    /// The voice's own source, without its test modules.
    fn source(text: &str) -> &str {
        text.find("#[cfg(test)]\nmod tests")
            .map_or(text, |at| &text[..at])
    }

    const COORDINATOR: &str = include_str!("coordinator.rs");
    const SAY: &str = include_str!("say.rs");
    const RECEIPTS: &str = include_str!("receipt_history.rs");
    const NOTICES: &str = include_str!("coordinator/notices.rs");
    const SPEAKER_TONE: &str = include_str!("coordinator/speaker_tone.rs");

    /// The last argument of each call of `name(` in `text`.
    fn last_arguments(text: &str, name: &str) -> Vec<String> {
        let mut found = Vec::new();
        let needle = format!("{name}(");
        let mut from = 0;
        while let Some(at) = text[from..].find(&needle) {
            let start = from + at;
            from = start + needle.len();
            if text[..start].ends_with("fn ") {
                continue;
            }
            let (mut depth, mut end, mut quoted) = (1, from, false);
            let bytes = text.as_bytes();
            while depth > 0 && end < bytes.len() {
                match bytes[end] {
                    b'"' if bytes[end - 1] != b'\\' => quoted = !quoted,
                    _ if quoted => {}
                    b'(' | b'{' | b'[' => depth += 1,
                    b')' | b'}' | b']' => depth -= 1,
                    _ => {}
                }
                end += 1;
            }
            let args = &text[from..end - 1];
            let (mut depth, mut split, mut quoted) = (0, 0, false);
            for (i, b) in args.bytes().enumerate() {
                match b {
                    b'"' => quoted = !quoted,
                    _ if quoted => {}
                    b'(' | b'{' | b'[' => depth += 1,
                    b')' | b'}' | b']' => depth -= 1,
                    b',' if depth == 0 && !args[i + 1..].trim().is_empty() => split = i + 1,
                    _ => {}
                }
            }
            found.push(args[split..].trim().trim_end_matches(',').trim().to_owned());
        }
        found
    }

    /// The string literals in `text`.
    fn literals(text: &str) -> Vec<String> {
        text.split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect()
    }

    /// The value of the `&str` constant `name` (its last path part) in the
    /// voice's sources.
    fn constant(path: &str) -> Option<String> {
        let name = path.rsplit("::").next()?;
        let files = if path.contains("receipt_history") {
            [RECEIPTS, SAY, COORDINATOR]
        } else if path.contains("say::") {
            [SAY, RECEIPTS, COORDINATOR]
        } else {
            [COORDINATOR, SAY, RECEIPTS]
        };
        for text in files {
            let needle = format!("const {name}: &str = ");
            if let Some(at) = text.find(&needle) {
                let rest = &text[at + needle.len()..];
                return match rest.strip_prefix('"') {
                    Some(quoted) => quoted.split('"').next().map(str::to_owned),
                    None => constant(rest.split(';').next()?.trim()),
                };
            }
        }
        None
    }

    #[test]
    fn every_cancel_reason_passed_at_a_call_site_is_on_the_map() {
        let mut checked = 0;
        for argument in [
            source(COORDINATOR),
            source(include_str!("coordinator/camera_disclosure.rs")),
        ]
        .into_iter()
        .flat_map(|text| last_arguments(text, "cancel_reply"))
        {
            let reasons = if argument.contains('"') {
                literals(&argument)
            } else if argument
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase())
                && !argument.contains("::")
            {
                // A variable (`why`, `reason`): its sources are the say
                // guard's and the named constants checked below.
                continue;
            } else {
                vec![constant(&argument).unwrap_or_else(|| panic!("no constant {argument}"))]
            };
            for reason in reasons {
                assert!(
                    terminal_known(&reason),
                    "a cancel reason off the map: {reason}"
                );
                checked += 1;
            }
        }
        assert!(checked >= 25, "{checked}");
        // The say guard's one reason (`cut_why`), and the receipts' names.
        assert!(terminal_known(crate::say::unplug_guard::LOST));
        // And the reasons `cut_why` and the receipts name.
        for name in [
            "crate::say::ASKER_STOPPED",
            "crate::receipt_history::CARE_HELD",
            "crate::receipt_history::LAST_WORDS",
            "crate::receipt_history::STREAM_REPLACED",
            "crate::receipt_history::STREAM_REMINDER_DUE",
            "SPEAKER_LAPSED",
        ] {
            let reason = constant(name).unwrap_or_else(|| panic!("no constant {name}"));
            assert!(terminal_known(&reason), "{name} = {reason}");
        }
    }

    #[test]
    fn every_input_admission_says_its_origin_and_every_written_basis_is_mapped() {
        for text in [source(COORDINATOR), source(SPEAKER_TONE)] {
            for (at, _) in text.match_indices(r#"json!({"kind":"input_admitted""#) {
                let line = &text[at..text[at..].find("}),").map_or(text.len(), |end| at + end)];
                assert!(
                    line.contains(r#""origin":"#),
                    "an admission with no origin: {}",
                    &line[..line.len().min(120)]
                );
            }
        }
        let mut checked = 0;
        for text in [
            source(COORDINATOR),
            source(include_str!("coordinator/camera_disclosure.rs")),
        ] {
            for argument in written_bases(text) {
                for basis in literals(&argument) {
                    assert!(
                        WRITTEN_ORIGINS.iter().any(|(listed, _)| *listed == basis),
                        "a written basis off the map: {basis}"
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked >= 15, "{checked}");
        for name in ["crate::run_write_yes::BASIS", "crate::long_make::BASIS"] {
            assert!(COORDINATOR.contains(name));
        }
        for basis in [crate::run_write_yes::BASIS, crate::long_make::BASIS] {
            assert!(
                WRITTEN_ORIGINS.iter().any(|(listed, _)| *listed == basis),
                "{basis}"
            );
        }
        assert_eq!(origin_of(&json!({"origin":"app"})), Origin::App);
        assert_eq!(origin_of(&json!({"origin":"a thing"})), Origin::Other);
        assert_eq!(origin_of(&json!({})), Origin::Unknown);
    }

    /// `commit_written_turn`'s `basis` (its sixth argument) at each call.
    fn written_bases(text: &str) -> Vec<String> {
        let mut found = Vec::new();
        for (at, _) in text.match_indices("commit_written_turn(") {
            if text[..at].ends_with("fn ") {
                continue;
            }
            let rest = &text[at + "commit_written_turn(".len()..];
            let (mut depth, mut args, mut current) = (0, Vec::new(), String::new());
            let mut quoted = false;
            for c in rest.chars() {
                match c {
                    '"' => quoted = !quoted,
                    _ if quoted => {}
                    '(' | '{' | '[' => depth += 1,
                    ')' | '}' | ']' if depth == 0 => break,
                    ')' | '}' | ']' => depth -= 1,
                    ',' if depth == 0 => {
                        args.push(std::mem::take(&mut current));
                        continue;
                    }
                    _ => {}
                }
                current.push(c);
            }
            // owner, reply, provider_queue, note, look, basis, ...
            if let Some(basis) = args.get(5) {
                found.push(basis.trim().to_owned());
            }
        }
        found
    }

    #[test]
    fn the_local_writes_are_the_lamps_own_clips_and_not_the_providers() {
        let start = NOTICES.find("fn trace_name").expect("trace_name");
        let body = &NOTICES[start..start + NOTICES[start..].find("\n    }\n").unwrap()];
        let names: Vec<String> = literals(body);
        assert!(names.contains(&"speaker".to_owned()));
        let mut local: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|n| *n != "speaker")
            .collect();
        let mut listed = LOCAL_WRITES.to_vec();
        local.sort_unstable();
        listed.sort_unstable();
        assert_eq!(local, listed);
    }

    const ALONE_GUARD: &str = include_str!("say/alone_guard.rs");
    const UNPLUG_GUARD: &str = include_str!("say/unplug_guard.rs");

    #[test]
    fn every_reason_a_say_guard_cuts_with_is_on_the_map_as_privacy() {
        let mut found = 0;
        for text in [source(ALONE_GUARD), source(UNPLUG_GUARD)] {
            let mut from = 0;
            while let Some(at) = text[from..].find("Guard::new(") {
                let start = from + at + "Guard::new(".len();
                from = start;
                let argument = text[start..].split(')').next().unwrap().trim();
                if argument.starts_with("why") || argument.contains(':') {
                    continue;
                }
                let value = text
                    .split(&format!("const {argument}: &str = \""))
                    .nth(1)
                    .and_then(|rest| rest.split('"').next())
                    .unwrap_or_else(|| panic!("no constant {argument}"));
                assert_eq!(terminal_of(value), Terminal::CancelledPrivacy, "{value}");
                found += 1;
            }
        }
        assert!(found >= 2, "{found}");
        // And the guards' own constants, as the coordinator receives them.
        for reason in [crate::say::unplug_guard::LOST, crate::say::NOT_ALONE] {
            assert_eq!(terminal_of(reason), Terminal::CancelledPrivacy, "{reason}");
        }
    }

    #[test]
    fn every_function_that_records_a_cancel_gets_a_mapped_reason() {
        let mut checked = 0;
        for (name, index) in [
            ("record_cancelled_reply", 2),
            ("cancel_lapsed_reply", 3),
            ("cancel_reply", 3),
        ] {
            for argument in [
                source(COORDINATOR),
                source(include_str!("coordinator/camera_disclosure.rs")),
            ]
            .into_iter()
            .flat_map(|text| nth_arguments(text, name, index))
            {
                if argument.contains('"') {
                    for reason in literals(&argument) {
                        assert!(terminal_known(&reason), "{name}: off the map: {reason}");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked >= 20, "{checked}");
    }

    /// The `index`th argument of each call of `name(` in `text`.
    fn nth_arguments(text: &str, name: &str, index: usize) -> Vec<String> {
        let needle = format!("{name}(");
        let mut found = Vec::new();
        for (at, _) in text.match_indices(&needle) {
            if text[..at].ends_with("fn ") {
                continue;
            }
            let rest = &text[at + needle.len()..];
            let (mut depth, mut quoted) = (0, false);
            let (mut args, mut current) = (Vec::new(), String::new());
            for c in rest.chars() {
                match c {
                    '"' => quoted = !quoted,
                    _ if quoted => {}
                    '(' | '{' | '[' => depth += 1,
                    ')' | '}' | ']' if depth == 0 => break,
                    ')' | '}' | ']' => depth -= 1,
                    ',' if depth == 0 => {
                        args.push(std::mem::take(&mut current));
                        continue;
                    }
                    _ => {}
                }
                current.push(c);
            }
            args.push(current);
            if let Some(argument) = args.get(index) {
                found.push(argument.trim().to_owned());
            }
        }
        found
    }

    #[test]
    fn every_sound_turn_says_who_asked_for_it() {
        // The call sites' literal bases are on the map.
        let mut checked = 0;
        for argument in nth_arguments(source(COORDINATOR), "commit_sound_turn", 3) {
            if argument.starts_with('"') {
                let basis = literals(&argument).remove(0);
                assert!(
                    SOUND_ORIGINS.iter().any(|(listed, _)| *listed == basis)
                        || basis == "asked_sleep_line",
                    "a sound basis off the map: {basis}"
                );
                checked += 1;
            }
        }
        assert!(checked >= 7, "{checked}");
        // What each asks for, from who.
        for (basis, origin) in [
            ("exact_line", Origin::App),
            ("computer_stream", Origin::App),
            ("skill_sound", Origin::App),
            ("offline_ring", Origin::Task),
            ("head_tap_cue", Origin::System),
            ("head_sleep_line", Origin::System),
            ("asked_sleep_line", Origin::System),
            ("a basis nobody listed", Origin::Other),
        ] {
            assert_eq!(sound_origin(basis), origin, "{basis}");
        }
        assert!(
            source(SPEAKER_TONE).contains("sound_origin(basis)")
                && !source(SPEAKER_TONE).contains(r#""origin":"system""#),
            "commit_sound_turn passes its caller's provenance"
        );
    }

    /// A queue that never empties does not put the snapshot off.
    #[test]
    fn a_busy_queue_does_not_starve_the_periodic_snapshot() {
        use std::sync::Arc;
        use std::time::{Duration, Instant};
        let (to, from) = mpsc::sync_channel::<Told>(8);
        let snapshots = Arc::new(Mutex::new(Vec::new()));
        let writes = Arc::new(Mutex::new(Vec::new()));
        let (seen_snapshots, seen_writes) = (snapshots.clone(), writes.clone());
        let thread = std::thread::spawn(move || {
            serve(
                &from,
                Duration::from_millis(20),
                |_| {
                    std::thread::sleep(Duration::from_millis(2));
                    seen_writes.lock().unwrap().push(Instant::now());
                    Ok(())
                },
                |reason| {
                    seen_snapshots
                        .lock()
                        .unwrap()
                        .push((Instant::now(), reason))
                },
            );
        });
        let record = |turn| {
            let mut ledger = Ledger::with_clock(|| None);
            let mut made = None;
            for event in turn_events(turn, &["speaker"], json!({"outcome":"no_audio_answer"})) {
                made = ledger
                    .observe(&event, &mut Cases::default(), &mut Account::new(2), 1)
                    .or(made);
            }
            made.unwrap()
        };
        // A producer always ahead of the thread: 100 records, 2 ms each.
        for turn in 0..100 {
            to.send(Told::Record(record(turn))).unwrap();
        }
        let (answer, answered) = mpsc::sync_channel(1);
        to.send(Told::Stop(answer)).unwrap();
        answered.recv_timeout(Duration::from_secs(10)).unwrap();
        thread.join().unwrap();
        let last_write = *writes.lock().unwrap().last().unwrap();
        let snapshots = snapshots.lock().unwrap();
        let periodic_during_backlog = snapshots
            .iter()
            .filter(|(at, reason)| *reason == SnapshotReason::Periodic && *at < last_write)
            .count();
        assert!(periodic_during_backlog >= 3, "{periodic_during_backlog}");
        // And the stop's is the last, after every record before it.
        assert_eq!(snapshots.last().unwrap().1, SnapshotReason::Stop);
        assert!(snapshots.last().unwrap().0 >= last_write);
    }

    #[test]
    fn a_late_finish_clears_what_a_later_event_made_of_the_evicted_turn() {
        let mut ledger = Ledger::with_clock(|| None);
        let mut account = Account::new(2);
        let mut cases = Cases::default();
        for turn in 1..=(MOST_OPEN as u64 + 1) {
            ledger.observe(
                &json!({"kind":"input_admitted","turn":turn,"at_us":1}),
                &mut cases,
                &mut account,
                1,
            );
        }
        // Turn 1 was evicted; an event makes it again (as an unadmitted one).
        ledger.observe(
            &json!({"kind":"function_named","turn":1,"at_us":2}),
            &mut cases,
            &mut account,
            1,
        );
        assert!(ledger.open.contains_key(&1));
        let finished = ledger.observe(
            &json!({"kind":"turn_finished","turn":1,"outcome":"no_audio_answer"}),
            &mut cases,
            &mut account,
            1,
        );
        assert!(finished.is_none());
        assert!(!ledger.open.contains_key(&1) && !ledger.heard.contains_key(&1));
        assert_eq!(account.late_finish, 1);
    }
}
