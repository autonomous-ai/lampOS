//! Inactive, numeric blink confirmation for offline/shadow evaluation (#8971).
//!
//! This implements `blink-evaluation-plan/1`, not a liveness claim: replayed
//! blinking faces can pass. It has no model, worker, I/O, environment switch or
//! live caller. Scores are coefficients, not eyelid percentages. One [`Gate`]
//! belongs to one observer-labelled sitting and holds only one candidate.
//!
//! Construct it with the **first raw candidate's capture time**, before quality
//! filtering. [`Config::default`] is disabled and chooses no thresholds. Enabled
//! parameters must be supplied explicitly from the frozen calibration grid;
//! none of those settings has been selected for production.
//!
//! Deliver observations in capture/result-ready order and re-read permissions
//! and the unambiguous generation at delivery. All times use the same monotonic
//! microsecond clock. Capture times determine coverage and closure duration;
//! result-ready time determines success by N. [`Gate::check_current`] reports
//! deadline expiry and revokes changed permissions/tracks without a model
//! result. It does not infer capture gaps from worker receipt times. Explicit
//! dropped-frame, track-ambiguity and other invalidation events use
//! [`Gate::reset`], even if no result follows. Callers must serialize these
//! operations with delivery and must never reuse generation tokens.
//!
//! A reset clears active evidence but never restarts the sitting deadline or
//! erases its first confirmation measurement. Historical [`Outcome::met_deadline`]
//! is therefore separate from currently valid [`Outcome::confirmed`]. A new
//! sitting needs a new gate; replacing a track does not. There is no identity or
//! `follows` inheritance. Numeric updates allocate nothing and have bounded work;
//! the target is <1 ms, independently of unmeasured model/device latency.

/// Frozen calibration grid, not selected production thresholds.
pub const OPEN_GRID: [f32; 2] = [0.2, 0.3];
pub const CLOSED_GRID: [f32; 2] = [0.6, 0.7];
pub const CLOSED_SAMPLES_GRID: [u8; 2] = [1, 2];
pub const WINDOW_SECONDS_GRID: [u8; 5] = [1, 2, 3, 5, 10];
/// Consecutive accepted captures may be exactly this far apart.
pub const MAX_SAMPLE_GAP_US: u64 = 100_000;
/// Reopening may occur exactly this long after the first CLOSED sample.
pub const MAX_CLOSE_TO_REOPEN_US: u64 = 500_000;

/// Every enabled setting is explicit. No production defaults are provided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parameters {
    pub open_at_or_below: f32,
    pub closed_at_or_above: f32,
    pub minimum_consecutive_closed: u8,
    pub window_seconds: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub parameters: Option<Parameters>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigError {
    MissingParameters,
    InvalidThresholds,
    ThresholdsOutsideGrid,
    InvalidClosedSamples,
    InvalidWindow,
    DeadlineOverflow,
}

impl Config {
    /// Validate supplied settings even when disabled, so bad settings cannot
    /// become valid merely by toggling `enabled` later.
    pub fn validate(self) -> Result<(), ConfigError> {
        let Some(p) = self.parameters else {
            return if self.enabled {
                Err(ConfigError::MissingParameters)
            } else {
                Ok(())
            };
        };
        if !score_valid(p.open_at_or_below)
            || !score_valid(p.closed_at_or_above)
            || p.open_at_or_below >= p.closed_at_or_above
        {
            return Err(ConfigError::InvalidThresholds);
        }
        if !OPEN_GRID.contains(&p.open_at_or_below) || !CLOSED_GRID.contains(&p.closed_at_or_above)
        {
            return Err(ConfigError::ThresholdsOutsideGrid);
        }
        if !CLOSED_SAMPLES_GRID.contains(&p.minimum_consecutive_closed) {
            return Err(ConfigError::InvalidClosedSamples);
        }
        if !WINDOW_SECONDS_GRID.contains(&p.window_seconds) {
            return Err(ConfigError::InvalidWindow);
        }
        Ok(())
    }
}

/// Opaque tokens, compared exactly. Increment/replace the appropriate token on
/// track loss/swap/merge, camera reopen, or permission revocation/regrant.
/// Neither a geometric track nor a blink establishes physical identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Generation {
    pub track: u64,
    pub camera: u64,
    pub consent: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub capture_us: u64,
    pub generation: Generation,
}

/// Numeric output for one original camera capture. Missing data is explicit;
/// callers must not interpolate scores or silently bridge dropped jobs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Observation {
    pub stamp: Stamp,
    /// When this result became available to the reducer, not its capture time.
    pub ready_us: u64,
    pub left: Option<f32>,
    pub right: Option<f32>,
    pub quality_usable: bool,
    pub eyes_observable: bool,
}

/// Fresh delivery/timer context, read by the caller at the final boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CurrentContext {
    pub now_us: u64,
    /// `None` means lost, ambiguous, swapped or merged until a new token exists.
    pub generation: Option<Generation>,
    pub camera_permitted: bool,
    /// Gaze-only permission is insufficient for blink coefficients.
    pub face_expressions_permitted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Confirmation {
    /// The reopening capture and the exact candidate it belongs to.
    pub stamp: Stamp,
    pub ready_us: u64,
}

/// Invalidation reasons are numeric enums: no strings or per-sample allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetReason {
    CameraNotPermitted,
    FaceExpressionsNotPermitted,
    NoUnambiguousTrack,
    GenerationChanged,
    MissingScores,
    InvalidScores,
    FaceQualityUnusable,
    EyesNotObservable,
    DuplicateOrReversedCapture,
    InvalidResultTime,
    ReversedCurrentTime,
    BeforeCandidate,
    SampleGap,
    /// A queue drop is missing coverage even when captures are <100 ms apart.
    DroppedSample,
    /// Caller-owned coverage/watchdog expiry, distinct from the N deadline.
    TimerExpired,
    CallerReset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Disabled,
    AwaitingOpen,
    Armed,
    Closing,
    Intermediate,
    ReopenedEarly,
    ClosureTimedOut,
    Confirmed,
    ConfirmedLate,
    Retained,
    DeadlineExpired,
    /// An old generation/capture cannot modify the current candidate's state.
    DiscardedObsolete,
    Reset(ResetReason),
}

/// A snapshot, not a transferable permission or identity. Recheck current
/// context at every use; never cache `confirmed` across invalidation events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub reason: Reason,
    pub confirmed: bool,
    /// Active evidence; `None` after any validation reset.
    pub confirmation: Option<Confirmation>,
    /// First completed transition in this sitting, retained across resets.
    pub first_confirmation: Option<Confirmation>,
    pub first_candidate_capture_us: u64,
    /// Absent only when disabled.
    pub deadline_us: Option<u64>,
    /// Historical success by N; a reset can make `confirmed` false afterward.
    pub met_deadline: bool,
    /// Current time is strictly past N. Does not erase late measurements.
    pub deadline_expired: bool,
}

#[derive(Clone, Copy, Debug, Default)]
enum Phase {
    #[default]
    AwaitingOpen,
    Armed,
    Closing {
        first_closed_us: u64,
        /// Capped at k. Once complete, intermediate samples do not undo it.
        consecutive: u8,
    },
}

/// Constant-size state for one sitting; no queues, identities or allocations.
#[derive(Debug)]
pub struct Gate {
    parameters: Option<Parameters>,
    first_candidate_capture_us: u64,
    deadline_us: Option<u64>,
    generation: Option<Generation>,
    phase: Phase,
    confirmation: Option<Confirmation>,
    first_confirmation: Option<Confirmation>,
    last_valid_capture_us: Option<u64>,
    // High-water marks survive resets; late data must not rewind the stream.
    last_capture_us: Option<u64>,
    last_ready_us: Option<u64>,
    last_current_us: Option<u64>,
    // Explicit invalidations reject all captures at/before the event, even if
    // a caller has not yet replaced the generation of an in-flight job.
    revoked_through_us: Option<u64>,
}

impl Gate {
    /// `first_candidate_capture_us` is immutable across quality changes, track
    /// replacements and resets. Overflow is rejected, never saturated into a
    /// different confirmation window. A no-candidate trial needs no gate and
    /// must remain unconfirmed in the caller's planned denominator.
    pub fn new(config: Config, first_candidate_capture_us: u64) -> Result<Self, ConfigError> {
        config.validate()?;
        let parameters = config.enabled.then_some(config.parameters).flatten();
        let deadline_us = parameters
            .map(|p| {
                first_candidate_capture_us
                    .checked_add(u64::from(p.window_seconds) * 1_000_000)
                    .ok_or(ConfigError::DeadlineOverflow)
            })
            .transpose()?;
        Ok(Self {
            parameters,
            first_candidate_capture_us,
            deadline_us,
            generation: None,
            phase: Phase::AwaitingOpen,
            confirmation: None,
            first_confirmation: None,
            last_valid_capture_us: None,
            last_capture_us: None,
            last_ready_us: None,
            last_current_us: None,
            revoked_through_us: None,
        })
    }

    /// Deliver one result with a fresh context. A valid OPEN after a capture
    /// gap or replacement may immediately arm, but cannot confirm the previous
    /// candidate. Obsolete results are discarded after checking context; they
    /// cannot restore (or erase) newer valid evidence.
    pub fn observe(&mut self, observation: Observation, current: CurrentContext) -> Outcome {
        self.observe_with_drop(observation, current, false)
    }

    /// Atomically report missing coverage immediately before this observation.
    /// A valid current OPEN may rearm without fencing its own capture time.
    /// Unlike a standalone reset, this loss marker belongs to this result:
    /// obsolete generations/captures are discarded before it can change any
    /// evidence. Capture/ready high-water marks and the sitting deadline stay.
    pub fn observe_after_drop(
        &mut self,
        observation: Observation,
        current: CurrentContext,
    ) -> Outcome {
        self.observe_with_drop(observation, current, true)
    }

    fn observe_with_drop(
        &mut self,
        observation: Observation,
        current: CurrentContext,
        dropped_before: bool,
    ) -> Outcome {
        let Some(p) = self.parameters else {
            return self.outcome(Reason::Disabled);
        };
        let mut reset = match self.synchronize(current) {
            Ok(reset) => reset,
            Err(reason) => return self.outcome(Reason::Reset(reason)),
        };
        let at = observation.stamp.capture_us;
        if Some(observation.stamp.generation) != self.generation
            || self.revoked_through_us.is_some_and(|floor| at <= floor)
        {
            return self.outcome(Reason::DiscardedObsolete);
        }
        if at < self.first_candidate_capture_us {
            return self.reject(ResetReason::BeforeCandidate);
        }
        if observation.ready_us < at
            || observation.ready_us > current.now_us
            || self
                .last_ready_us
                .is_some_and(|last| observation.ready_us < last)
        {
            return self.reject(ResetReason::InvalidResultTime);
        }
        if self.last_capture_us.is_some_and(|last| at <= last) {
            return self.reject(ResetReason::DuplicateOrReversedCapture);
        }
        self.last_capture_us = Some(at);
        self.last_ready_us = Some(observation.ready_us);
        if !observation.quality_usable {
            return self.reject(ResetReason::FaceQualityUnusable);
        }
        if !observation.eyes_observable {
            return self.reject(ResetReason::EyesNotObservable);
        }
        let (Some(left), Some(right)) = (observation.left, observation.right) else {
            return self.reject(ResetReason::MissingScores);
        };
        if !score_valid(left) || !score_valid(right) {
            return self.reject(ResetReason::InvalidScores);
        }
        if dropped_before {
            self.clear_evidence();
            reset = Some(ResetReason::DroppedSample);
        }
        if self
            .last_valid_capture_us
            .is_some_and(|last| at - last > MAX_SAMPLE_GAP_US)
        {
            self.clear_evidence();
            reset = Some(ResetReason::SampleGap);
        }
        self.last_valid_capture_us = Some(at);
        if self.confirmation.is_some() {
            return self.outcome(Reason::Retained);
        }
        let open = left <= p.open_at_or_below && right <= p.open_at_or_below;
        let closed = left >= p.closed_at_or_above && right >= p.closed_at_or_above;
        let reason = self.transition(observation, open, closed, p.minimum_consecutive_closed);
        self.outcome(reset.map_or(reason, Reason::Reset))
    }

    /// Check permission, generation and the fixed N deadline without waiting
    /// for another model result. Expiry is reported, not an implicit reset:
    /// otherwise a late valid transition would disappear from evaluation.
    /// Capture-gap/closure timers remain capture-based, never receipt-based.
    /// For an independently detected coverage loss use `reset(TimerExpired, …)`.
    pub fn check_current(&mut self, current: CurrentContext) -> Outcome {
        if self.parameters.is_none() {
            return self.outcome(Reason::Disabled);
        }
        let reason = match self.synchronize(current) {
            Err(reason) | Ok(Some(reason)) => Reason::Reset(reason),
            Ok(None) if self.confirmation.is_some() => Reason::Retained,
            Ok(None) if self.deadline_us.is_some_and(|at| current.now_us > at) => {
                Reason::DeadlineExpired
            }
            Ok(None) => match self.phase {
                Phase::AwaitingOpen => Reason::AwaitingOpen,
                Phase::Armed => Reason::Armed,
                Phase::Closing { .. } => Reason::Closing,
            },
        };
        self.outcome(reason)
    }

    /// Revoke immediately for a dropped sample, ambiguous/lost track or caller
    /// timer, without a model result. Captures at/before `current.now_us` are
    /// fenced out, including work still in flight under the same generation.
    /// The original sitting origin, deadline and first measurement survive.
    pub fn reset(&mut self, reason: ResetReason, current: CurrentContext) -> Outcome {
        if self.parameters.is_none() {
            return self.outcome(Reason::Disabled);
        }
        if let Err(invalid) = self.synchronize(current) {
            return self.outcome(Reason::Reset(invalid));
        }
        self.clear_evidence();
        self.fence(current.now_us);
        self.outcome(Reason::Reset(reason))
    }

    fn synchronize(&mut self, current: CurrentContext) -> Result<Option<ResetReason>, ResetReason> {
        if current.now_us < self.first_candidate_capture_us
            || self
                .last_current_us
                .is_some_and(|last| current.now_us < last)
        {
            self.clear_evidence();
            self.fence(
                self.last_current_us
                    .unwrap_or(self.first_candidate_capture_us),
            );
            return Err(ResetReason::ReversedCurrentTime);
        }
        self.last_current_us = Some(current.now_us);
        let invalid = if !current.camera_permitted {
            Some(ResetReason::CameraNotPermitted)
        } else if !current.face_expressions_permitted {
            Some(ResetReason::FaceExpressionsNotPermitted)
        } else if current.generation.is_none() {
            Some(ResetReason::NoUnambiguousTrack)
        } else {
            None
        };
        if let Some(reason) = invalid {
            self.clear_evidence();
            self.generation = None;
            self.fence(current.now_us);
            return Err(reason);
        }
        if self.generation != current.generation {
            let changed = self.generation.is_some();
            self.clear_evidence();
            self.generation = current.generation;
            return Ok(changed.then_some(ResetReason::GenerationChanged));
        }
        Ok(None)
    }

    fn transition(&mut self, observation: Observation, open: bool, closed: bool, k: u8) -> Reason {
        let at = observation.stamp.capture_us;
        if let Phase::Closing {
            first_closed_us, ..
        } = self.phase
            && at - first_closed_us > MAX_CLOSE_TO_REOPEN_US
        {
            self.phase = if open {
                Phase::Armed
            } else {
                Phase::AwaitingOpen
            };
            return Reason::ClosureTimedOut;
        }
        match self.phase {
            Phase::AwaitingOpen if open => {
                self.phase = Phase::Armed;
                Reason::Armed
            }
            Phase::AwaitingOpen => Reason::AwaitingOpen,
            Phase::Armed if closed => {
                self.phase = Phase::Closing {
                    first_closed_us: at,
                    consecutive: 1,
                };
                Reason::Closing
            }
            Phase::Armed if open => Reason::Armed,
            Phase::Armed => Reason::Intermediate,
            Phase::Closing { consecutive, .. } if open => {
                self.phase = Phase::Armed;
                if consecutive < k {
                    return Reason::ReopenedEarly;
                }
                let confirmation = Confirmation {
                    stamp: observation.stamp,
                    ready_us: observation.ready_us,
                };
                self.confirmation = Some(confirmation);
                self.first_confirmation.get_or_insert(confirmation);
                if self
                    .deadline_us
                    .is_some_and(|deadline| observation.ready_us <= deadline)
                {
                    Reason::Confirmed
                } else {
                    Reason::ConfirmedLate
                }
            }
            Phase::Closing {
                first_closed_us,
                consecutive,
            } => {
                let consecutive = if closed {
                    (consecutive + 1).min(k)
                } else if consecutive < k {
                    0
                } else {
                    consecutive
                };
                self.phase = Phase::Closing {
                    first_closed_us,
                    consecutive,
                };
                if closed {
                    Reason::Closing
                } else {
                    Reason::Intermediate
                }
            }
        }
    }

    fn clear_evidence(&mut self) {
        self.phase = Phase::AwaitingOpen;
        self.confirmation = None;
        self.last_valid_capture_us = None;
    }

    fn fence(&mut self, at: u64) {
        self.revoked_through_us = Some(self.revoked_through_us.map_or(at, |old| old.max(at)));
    }

    fn reject(&mut self, reason: ResetReason) -> Outcome {
        self.clear_evidence();
        self.outcome(Reason::Reset(reason))
    }

    fn outcome(&self, reason: Reason) -> Outcome {
        Outcome {
            reason,
            confirmed: self.confirmation.is_some(),
            confirmation: self.confirmation,
            first_confirmation: self.first_confirmation,
            first_candidate_capture_us: self.first_candidate_capture_us,
            deadline_us: self.deadline_us,
            met_deadline: self.first_confirmation.is_some_and(|confirmation| {
                self.deadline_us
                    .is_some_and(|deadline| confirmation.ready_us <= deadline)
            }),
            deadline_expired: self
                .deadline_us
                .is_some_and(|deadline| self.last_current_us.is_some_and(|now| now > deadline)),
        }
    }
}

fn score_valid(score: f32) -> bool {
    score.is_finite() && (0.0..=1.0).contains(&score)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GENERATION: Generation = Generation {
        track: 7,
        camera: 11,
        consent: 13,
    };

    fn config(k: u8, window_seconds: u8) -> Config {
        Config {
            enabled: true,
            parameters: Some(Parameters {
                open_at_or_below: 0.2,
                closed_at_or_above: 0.7,
                minimum_consecutive_closed: k,
                window_seconds,
            }),
        }
    }

    fn gate(k: u8) -> Gate {
        Gate::new(config(k, 1), 0).unwrap()
    }

    fn context(now_us: u64) -> CurrentContext {
        CurrentContext {
            now_us,
            generation: Some(GENERATION),
            camera_permitted: true,
            face_expressions_permitted: true,
        }
    }

    fn observation(at: u64, left: f32, right: f32) -> Observation {
        Observation {
            stamp: Stamp {
                capture_us: at,
                generation: GENERATION,
            },
            ready_us: at,
            left: Some(left),
            right: Some(right),
            quality_usable: true,
            eyes_observable: true,
        }
    }

    fn look(gate: &mut Gate, at: u64, score: f32) -> Outcome {
        gate.observe(observation(at, score, score), context(at))
    }

    fn delivered(gate: &mut Gate, at: u64, ready_us: u64, score: f32) -> Outcome {
        gate.observe(
            Observation {
                ready_us,
                ..observation(at, score, score)
            },
            context(ready_us),
        )
    }

    fn under(gate: &mut Gate, at: u64, score: f32, generation: Generation) -> Outcome {
        let mut observation = observation(at, score, score);
        observation.stamp.generation = generation;
        gate.observe(
            observation,
            CurrentContext {
                generation: Some(generation),
                ..context(at)
            },
        )
    }

    fn confirmed_gate() -> Gate {
        let mut gate = gate(1);
        look(&mut gate, 0, 0.0);
        look(&mut gate, 10_000, 1.0);
        assert!(look(&mut gate, 20_000, 0.0).confirmed);
        gate
    }

    #[test]
    fn disabled_by_default_without_selected_parameters_or_processing() {
        let config = Config::default();
        assert!(!config.enabled && config.parameters.is_none());
        let mut gate = Gate::new(config, u64::MAX).unwrap();
        for score in [0.0, 1.0, 0.0, f32::NAN] {
            let outcome = look(&mut gate, 0, score);
            assert_eq!(outcome.reason, Reason::Disabled);
            assert!(!outcome.confirmed && !outcome.met_deadline && !outcome.deadline_expired);
            assert_eq!(outcome.deadline_us, None);
            assert_eq!(outcome.first_confirmation, None);
        }
        assert_eq!(
            gate.reset(ResetReason::CallerReset, context(0)).reason,
            Reason::Disabled
        );
        assert_eq!(gate.check_current(context(0)).reason, Reason::Disabled);
        // Supplying settings alone cannot enable the reducer.
        let mut gate = Gate::new(
            Config {
                enabled: false,
                ..self::config(1, 1)
            },
            0,
        )
        .unwrap();
        assert_eq!(look(&mut gate, 0, 0.0).reason, Reason::Disabled);
    }

    #[test]
    fn every_frozen_grid_setting_accepts_its_inclusive_bilateral_boundaries() {
        for open_at_or_below in OPEN_GRID {
            for closed_at_or_above in CLOSED_GRID {
                for minimum_consecutive_closed in CLOSED_SAMPLES_GRID {
                    for window_seconds in WINDOW_SECONDS_GRID {
                        let p = Parameters {
                            open_at_or_below,
                            closed_at_or_above,
                            minimum_consecutive_closed,
                            window_seconds,
                        };
                        let mut gate = Gate::new(
                            Config {
                                enabled: true,
                                parameters: Some(p),
                            },
                            0,
                        )
                        .unwrap();
                        assert_eq!(look(&mut gate, 0, open_at_or_below).reason, Reason::Armed);
                        for n in 1..=minimum_consecutive_closed {
                            assert!(
                                !look(&mut gate, u64::from(n) * 10_000, closed_at_or_above)
                                    .confirmed
                            );
                        }
                        let outcome = look(&mut gate, 30_000, open_at_or_below);
                        assert_eq!(outcome.reason, Reason::Confirmed);
                        assert!(outcome.confirmed && outcome.met_deadline);
                        assert_eq!(
                            outcome.deadline_us,
                            Some(u64::from(window_seconds) * 1_000_000)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn config_rejects_missing_nonfinite_unordered_or_unfrozen_parameters() {
        assert_eq!(
            Config {
                enabled: true,
                parameters: None
            }
            .validate(),
            Err(ConfigError::MissingParameters)
        );
        let valid = config(1, 1).parameters.unwrap();
        let validate = |p| {
            Config {
                enabled: true,
                parameters: Some(p),
            }
            .validate()
        };
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1, 1.1] {
            assert_eq!(
                validate(Parameters {
                    open_at_or_below: value,
                    ..valid
                }),
                Err(ConfigError::InvalidThresholds)
            );
            assert_eq!(
                validate(Parameters {
                    closed_at_or_above: value,
                    ..valid
                }),
                Err(ConfigError::InvalidThresholds)
            );
        }
        for (open, closed) in [(0.7, 0.7), (0.7, 0.2)] {
            assert_eq!(
                validate(Parameters {
                    open_at_or_below: open,
                    closed_at_or_above: closed,
                    ..valid
                }),
                Err(ConfigError::InvalidThresholds)
            );
        }
        for (open, closed) in [(0.0, 1.0), (0.25, 0.7), (0.2, 0.65)] {
            assert_eq!(
                validate(Parameters {
                    open_at_or_below: open,
                    closed_at_or_above: closed,
                    ..valid
                }),
                Err(ConfigError::ThresholdsOutsideGrid)
            );
        }
        for k in [0, 3, u8::MAX] {
            assert_eq!(
                validate(Parameters {
                    minimum_consecutive_closed: k,
                    ..valid
                }),
                Err(ConfigError::InvalidClosedSamples)
            );
        }
        for n in [0, 4, 11, u8::MAX] {
            assert_eq!(
                validate(Parameters {
                    window_seconds: n,
                    ..valid
                }),
                Err(ConfigError::InvalidWindow)
            );
        }
        assert_eq!(
            Config {
                enabled: false,
                parameters: Some(Parameters {
                    window_seconds: 0,
                    ..valid
                })
            }
            .validate(),
            Err(ConfigError::InvalidWindow)
        );
    }

    #[test]
    fn initially_closed_eyes_and_constant_scores_cannot_confirm() {
        for score in [0.0, 0.4, 1.0] {
            let mut gate = gate(1);
            for n in 0..200 {
                assert!(!look(&mut gate, n * 50_000, score).confirmed);
            }
        }
        let mut gate = gate(1);
        look(&mut gate, 0, 1.0);
        look(&mut gate, 10_000, 1.0);
        assert_eq!(look(&mut gate, 20_000, 0.0).reason, Reason::Armed);
        look(&mut gate, 30_000, 1.0);
        assert!(look(&mut gate, 40_000, 0.0).confirmed);
    }

    #[test]
    fn unilateral_or_between_threshold_scores_are_neither_open_nor_closed() {
        for (left, right) in [
            (1.0, 0.0),
            (0.0, 1.0),
            (0.4, 0.4),
            (0.0, 0.4),
            (0.4, 0.0),
            (1.0, 0.5),
            (0.5, 1.0),
        ] {
            let mut gate = gate(1);
            // An intermediate look cannot arm the gate.
            gate.observe(observation(0, left, right), context(0));
            look(&mut gate, 10_000, 1.0);
            assert!(!look(&mut gate, 20_000, 0.0).confirmed);
            // Once armed, that same intermediate look cannot satisfy closure.
            assert_eq!(
                gate.observe(observation(30_000, left, right), context(30_000))
                    .reason,
                Reason::Intermediate
            );
            assert!(!look(&mut gate, 40_000, 0.0).confirmed);
        }
    }

    #[test]
    fn reopening_before_k_rejects_that_closure_and_arms_anew() {
        let mut gate = gate(2);
        look(&mut gate, 0, 0.0);
        look(&mut gate, 10_000, 1.0);
        assert_eq!(look(&mut gate, 20_000, 0.0).reason, Reason::ReopenedEarly);
        look(&mut gate, 30_000, 1.0);
        look(&mut gate, 40_000, 1.0);
        assert!(look(&mut gate, 50_000, 0.0).confirmed);
    }

    #[test]
    fn intermediate_breaks_only_an_incomplete_consecutive_closed_run() {
        let mut gate = gate(2);
        look(&mut gate, 0, 0.0);
        look(&mut gate, 100_000, 1.0);
        look(&mut gate, 200_000, 0.4);
        look(&mut gate, 300_000, 1.0);
        assert_eq!(look(&mut gate, 400_000, 0.0).reason, Reason::ReopenedEarly);
        look(&mut gate, 450_000, 1.0);
        look(&mut gate, 500_000, 1.0);
        look(&mut gate, 550_000, 0.4);
        assert!(look(&mut gate, 600_000, 0.0).confirmed);
    }

    #[test]
    fn interrupted_closed_runs_never_extend_the_first_closed_deadline() {
        let mut gate = gate(2);
        for (at, score) in [
            (0, 0.0),
            (10_000, 1.0),
            (100_000, 0.4),
            (200_000, 1.0),
            (300_000, 0.4),
            (400_000, 1.0),
            (500_000, 1.0),
        ] {
            assert!(!look(&mut gate, at, score).confirmed);
        }
        let outcome = look(&mut gate, 510_001, 0.0);
        assert_eq!(outcome.reason, Reason::ClosureTimedOut);
        assert!(!outcome.confirmed);
        // The late open is fresh arming evidence, not the old reopening.
        look(&mut gate, 520_000, 1.0);
        look(&mut gate, 530_000, 1.0);
        assert!(look(&mut gate, 540_000, 0.0).confirmed);
    }

    #[test]
    fn close_to_reopen_limit_is_inclusive_and_needs_continuous_coverage() {
        let mut gate = gate(2);
        look(&mut gate, 0, 0.0);
        look(&mut gate, 100_000, 1.0);
        look(&mut gate, 200_000, 1.0);
        for at in [300_000, 400_000, 500_000] {
            look(&mut gate, at, 0.4);
        }
        assert!(look(&mut gate, 600_000, 0.0).confirmed);
    }

    #[test]
    fn closed_timeout_requires_a_fresh_open_even_if_closed_samples_continue() {
        let mut gate = gate(1);
        look(&mut gate, 0, 0.0);
        for n in 1..=6 {
            look(&mut gate, n * 100_000, 1.0);
        }
        assert_eq!(
            look(&mut gate, 600_001, 1.0).reason,
            Reason::ClosureTimedOut
        );
        assert_eq!(look(&mut gate, 700_000, 1.0).reason, Reason::AwaitingOpen);
        assert_eq!(look(&mut gate, 800_000, 0.0).reason, Reason::Armed);
        look(&mut gate, 850_000, 1.0);
        assert!(look(&mut gate, 900_000, 0.0).confirmed);
    }

    #[test]
    fn closed_sample_count_stays_bounded_during_dense_coverage() {
        let mut gate = gate(2);
        look(&mut gate, 0, 0.0);
        for n in 0..1_000 {
            assert!(!look(&mut gate, 1 + n * 500, 1.0).confirmed);
        }
        assert!(look(&mut gate, 500_001, 0.0).confirmed);
    }

    #[test]
    fn exact_sample_gap_passes_but_one_more_microsecond_resets_and_rearms() {
        let mut gate = gate(1);
        look(&mut gate, 0, 0.0);
        look(&mut gate, 100_000, 1.0);
        assert!(look(&mut gate, 200_000, 0.0).confirmed);
        let outcome = look(&mut gate, 300_001, 0.0);
        assert_eq!(outcome.reason, Reason::Reset(ResetReason::SampleGap));
        assert!(!outcome.confirmed);
        look(&mut gate, 350_001, 1.0);
        assert!(look(&mut gate, 400_001, 0.0).confirmed);
    }

    #[test]
    fn a_gap_during_partial_closure_cannot_count_as_reopening() {
        let mut gate = gate(1);
        look(&mut gate, 0, 0.0);
        look(&mut gate, 50_000, 1.0);
        assert_eq!(
            look(&mut gate, 150_001, 0.0).reason,
            Reason::Reset(ResetReason::SampleGap)
        );
        look(&mut gate, 160_000, 1.0);
        assert!(look(&mut gate, 170_000, 0.0).confirmed);
        let mut gate = self::gate(1);
        look(&mut gate, 0, 0.0);
        assert_eq!(
            look(&mut gate, 100_001, 1.0).reason,
            Reason::Reset(ResetReason::SampleGap)
        );
        assert!(!look(&mut gate, 150_000, 0.0).confirmed);
    }

    #[test]
    fn continuing_valid_samples_retain_confirmation_without_periodic_blinks() {
        let mut gate = confirmed_gate();
        let first = gate.first_confirmation;
        for n in 3..=1_000 {
            let outcome = look(&mut gate, n * 10_000, [0.0, 0.4, 1.0][n as usize % 3]);
            assert_eq!(outcome.reason, Reason::Retained);
            assert!(outcome.confirmed && outcome.met_deadline);
            assert_eq!(outcome.first_confirmation, first);
            assert_eq!(outcome.confirmation, first);
        }
        assert!(gate.check_current(context(10_000_000)).deadline_expired);
    }

    #[test]
    fn every_missing_invalid_quality_or_visibility_sample_revokes_partial_and_confirmed_state() {
        let good = observation(30_000, 0.0, 0.0);
        let mut cases = vec![
            (
                Observation { left: None, ..good },
                ResetReason::MissingScores,
            ),
            (
                Observation {
                    right: None,
                    ..good
                },
                ResetReason::MissingScores,
            ),
            (
                Observation {
                    quality_usable: false,
                    ..good
                },
                ResetReason::FaceQualityUnusable,
            ),
            (
                Observation {
                    eyes_observable: false,
                    ..good
                },
                ResetReason::EyesNotObservable,
            ),
        ];
        for bad in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -f32::EPSILON,
            1.0 + f32::EPSILON,
        ] {
            cases.push((
                Observation {
                    left: Some(bad),
                    ..good
                },
                ResetReason::InvalidScores,
            ));
            cases.push((
                Observation {
                    right: Some(bad),
                    ..good
                },
                ResetReason::InvalidScores,
            ));
        }
        for (invalid, reason) in cases {
            for confirmed in [false, true] {
                let mut gate = gate(1);
                look(&mut gate, 0, 0.0);
                look(&mut gate, 10_000, 1.0);
                if confirmed {
                    look(&mut gate, 20_000, 0.0);
                }
                let result = gate.observe(invalid, context(30_000));
                assert_eq!(result.reason, Reason::Reset(reason));
                assert!(!result.confirmed);
                assert_eq!(result.first_confirmation.is_some(), confirmed);
                // A closed sample after invalid data cannot inherit the old arm.
                look(&mut gate, 40_000, 1.0);
                assert!(!look(&mut gate, 50_000, 0.0).confirmed);
                look(&mut gate, 60_000, 1.0);
                assert!(look(&mut gate, 70_000, 0.0).confirmed);
            }
        }
    }

    #[test]
    fn duplicate_and_reversed_capture_revoke_without_lowering_the_high_water_mark() {
        for bad_at in [20_000, 19_999, 0] {
            let mut gate = confirmed_gate();
            let result = delivered(&mut gate, bad_at, 30_000, 0.0);
            assert_eq!(
                result.reason,
                Reason::Reset(ResetReason::DuplicateOrReversedCapture)
            );
            assert!(!result.confirmed);
            assert_eq!(
                delivered(&mut gate, 20_000, 31_000, 0.0).reason,
                Reason::Reset(ResetReason::DuplicateOrReversedCapture)
            );
            look(&mut gate, 40_000, 0.0);
            look(&mut gate, 50_000, 1.0);
            assert!(look(&mut gate, 60_000, 0.0).confirmed);
        }
    }

    #[test]
    fn invalid_capture_ready_or_current_time_cannot_preserve_confirmation() {
        for (at, ready, now) in [(30_000, 29_999, 40_000), (30_000, 40_001, 40_000)] {
            let mut gate = confirmed_gate();
            let result = gate.observe(
                Observation {
                    ready_us: ready,
                    ..observation(at, 0.0, 0.0)
                },
                context(now),
            );
            assert_eq!(result.reason, Reason::Reset(ResetReason::InvalidResultTime));
            assert!(!result.confirmed);
        }
        let mut gate = gate(1);
        delivered(&mut gate, 0, 90_000, 0.0);
        delivered(&mut gate, 10_000, 100_000, 1.0);
        assert_eq!(
            gate.observe(
                Observation {
                    ready_us: 99_999,
                    ..observation(20_000, 0.0, 0.0)
                },
                context(110_000)
            )
            .reason,
            Reason::Reset(ResetReason::InvalidResultTime)
        );
        let mut gate = confirmed_gate();
        let result = gate.check_current(context(19_999));
        assert_eq!(
            result.reason,
            Reason::Reset(ResetReason::ReversedCurrentTime)
        );
        assert!(!result.confirmed);
        assert_eq!(
            delivered(&mut gate, 20_000, 30_000, 0.0).reason,
            Reason::DiscardedObsolete
        );
    }

    #[test]
    fn samples_before_the_original_raw_candidate_are_rejected() {
        let mut gate = Gate::new(config(1, 1), 100).unwrap();
        assert_eq!(
            delivered(&mut gate, 99, 101, 0.0).reason,
            Reason::Reset(ResetReason::BeforeCandidate)
        );
        assert_eq!(
            gate.check_current(context(99)).reason,
            Reason::Reset(ResetReason::ReversedCurrentTime)
        );
    }

    #[test]
    fn deadline_uses_result_ready_time_and_is_inclusive() {
        for ready in [1_000_000, 1_000_001] {
            let mut gate = gate(1);
            delivered(&mut gate, 0, 800_000, 0.0);
            delivered(&mut gate, 50_000, 900_000, 1.0);
            let outcome = delivered(&mut gate, 100_000, ready, 0.0);
            assert!(outcome.confirmed);
            assert_eq!(outcome.met_deadline, ready == 1_000_000);
            assert_eq!(
                outcome.reason,
                if ready == 1_000_000 {
                    Reason::Confirmed
                } else {
                    Reason::ConfirmedLate
                }
            );
            assert_eq!(outcome.first_confirmation.unwrap().ready_us, ready);
            assert_eq!(
                outcome.first_confirmation.unwrap().stamp.capture_us,
                100_000
            );
        }
    }

    #[test]
    fn capture_gaps_and_closure_duration_are_never_worker_receipt_gaps() {
        let mut gate = gate(1);
        delivered(&mut gate, 0, 300_000, 0.0);
        delivered(&mut gate, 50_000, 400_000, 1.0);
        // 600 ms between results, but only 50 ms between camera captures.
        let outcome = delivered(&mut gate, 100_000, 1_000_000, 0.0);
        assert!(outcome.confirmed && outcome.met_deadline);
    }

    #[test]
    fn checking_expiry_without_a_model_result_keeps_late_completion_measurable() {
        let mut gate = gate(1);
        delivered(&mut gate, 0, 800_000, 0.0);
        delivered(&mut gate, 50_000, 900_000, 1.0);
        assert!(!gate.check_current(context(1_000_000)).deadline_expired);
        let expired = gate.check_current(context(1_000_001));
        assert_eq!(expired.reason, Reason::DeadlineExpired);
        assert!(expired.deadline_expired && !expired.confirmed && !expired.met_deadline);
        let late = delivered(&mut gate, 100_000, 1_000_002, 0.0);
        assert_eq!(late.reason, Reason::ConfirmedLate);
        assert!(late.confirmed && !late.met_deadline);
    }

    #[test]
    fn quality_changes_and_repeated_resets_never_restart_the_sitting_deadline() {
        let mut gate = Gate::new(config(1, 1), 5_000).unwrap();
        for at in [5_000, 400_000, 800_000] {
            let bad = Observation {
                quality_usable: false,
                ..observation(at, 0.0, 0.0)
            };
            gate.observe(bad, context(at));
            let outcome = gate.reset(ResetReason::CallerReset, context(at));
            assert_eq!(outcome.deadline_us, Some(1_005_000));
            assert_eq!(outcome.first_candidate_capture_us, 5_000);
        }
        look(&mut gate, 900_000, 0.0);
        look(&mut gate, 950_000, 1.0);
        let outcome = delivered(&mut gate, 1_000_000, 1_005_001, 0.0);
        assert_eq!(outcome.reason, Reason::ConfirmedLate);
        assert!(!outcome.met_deadline);
    }

    #[test]
    fn first_confirmation_is_historical_and_active_confirmation_is_revocable() {
        let mut gate = confirmed_gate();
        let first = gate.first_confirmation.unwrap();
        let outcome = gate.reset(ResetReason::CallerReset, context(30_000));
        assert!(!outcome.confirmed && outcome.met_deadline);
        assert_eq!(outcome.confirmation, None);
        assert_eq!(outcome.first_confirmation, Some(first));
        look(&mut gate, 900_000, 0.0);
        look(&mut gate, 950_000, 1.0);
        let later = look(&mut gate, 1_000_001, 0.0);
        assert_eq!(later.reason, Reason::ConfirmedLate);
        assert!(later.confirmed && later.met_deadline);
        assert_eq!(later.first_confirmation, Some(first));
        assert_eq!(later.confirmation.unwrap().ready_us, 1_000_001);
    }

    #[test]
    fn each_generation_dimension_replaces_evidence_without_restarting_n() {
        for generation in [
            Generation {
                track: 8,
                ..GENERATION
            },
            Generation {
                camera: 12,
                ..GENERATION
            },
            Generation {
                consent: 14,
                ..GENERATION
            },
        ] {
            let mut gate = confirmed_gate();
            let outcome = under(&mut gate, 30_000, 1.0, generation);
            assert_eq!(
                outcome.reason,
                Reason::Reset(ResetReason::GenerationChanged)
            );
            assert!(!outcome.confirmed);
            assert_eq!(outcome.deadline_us, Some(1_000_000));
            assert!(!under(&mut gate, 40_000, 0.0, generation).confirmed);
            under(&mut gate, 50_000, 1.0, generation);
            assert!(under(&mut gate, 60_000, 0.0, generation).confirmed);
            // An obsolete generation is discarded without erasing new evidence
            // or poisoning its capture/ready high-water marks.
            let outcome = gate.observe(
                observation(u64::MAX, 0.0, 0.0),
                CurrentContext {
                    generation: Some(generation),
                    ..context(70_000)
                },
            );
            assert_eq!(outcome.reason, Reason::DiscardedObsolete);
            assert!(outcome.confirmed);
            assert!(under(&mut gate, 80_000, 0.0, generation).confirmed);
        }
    }

    #[test]
    fn replacement_open_can_arm_but_never_complete_the_old_tracks_closure() {
        let mut gate = gate(1);
        look(&mut gate, 0, 0.0);
        look(&mut gate, 10_000, 1.0);
        let new = Generation {
            track: 8,
            ..GENERATION
        };
        let replaced = under(&mut gate, 20_000, 0.0, new);
        assert!(!replaced.confirmed);
        assert_eq!(replaced.first_confirmation, None);
        under(&mut gate, 30_000, 1.0, new);
        let result = under(&mut gate, 40_000, 0.0, new);
        assert!(result.confirmed);
        assert_eq!(result.first_confirmation.unwrap().stamp.generation, new);
    }

    #[test]
    fn a_context_generation_change_revokes_before_any_new_model_result() {
        let mut gate = confirmed_gate();
        let new = Generation {
            camera: 12,
            consent: 14,
            ..GENERATION
        };
        let current = CurrentContext {
            generation: Some(new),
            ..context(30_000)
        };
        let changed = gate.check_current(current);
        assert_eq!(
            changed.reason,
            Reason::Reset(ResetReason::GenerationChanged)
        );
        assert!(!changed.confirmed);
        let obsolete = gate.observe(observation(30_000, 0.0, 0.0), current);
        assert_eq!(obsolete.reason, Reason::DiscardedObsolete);
        assert!(!obsolete.confirmed);
        under(&mut gate, 40_000, 1.0, new);
        assert!(!under(&mut gate, 50_000, 0.0, new).confirmed);
    }

    #[test]
    fn current_context_rejects_revoked_or_obsolete_delivery_even_without_prior_reset() {
        for current in [
            CurrentContext {
                camera_permitted: false,
                ..context(20_000)
            },
            CurrentContext {
                face_expressions_permitted: false,
                ..context(20_000)
            },
            CurrentContext {
                generation: None,
                ..context(20_000)
            },
            CurrentContext {
                generation: Some(Generation {
                    consent: 14,
                    ..GENERATION
                }),
                ..context(20_000)
            },
        ] {
            let mut gate = gate(1);
            look(&mut gate, 0, 0.0);
            look(&mut gate, 10_000, 1.0);
            let result = gate.observe(observation(20_000, 0.0, 0.0), current);
            assert!(!result.confirmed);
            assert_eq!(result.first_confirmation, None);
        }
    }

    #[test]
    fn privacy_and_track_loss_revoke_without_another_result_and_fence_in_flight_work() {
        for (current, reason) in [
            (
                CurrentContext {
                    camera_permitted: false,
                    ..context(30_000)
                },
                ResetReason::CameraNotPermitted,
            ),
            (
                CurrentContext {
                    face_expressions_permitted: false,
                    ..context(30_000)
                },
                ResetReason::FaceExpressionsNotPermitted,
            ),
            (
                CurrentContext {
                    generation: None,
                    ..context(30_000)
                },
                ResetReason::NoUnambiguousTrack,
            ),
        ] {
            let mut gate = confirmed_gate();
            let revoked = gate.check_current(current);
            assert_eq!(revoked.reason, Reason::Reset(reason));
            assert!(!revoked.confirmed);
            for capture in [20_000, 30_000] {
                let stale = delivered(&mut gate, capture, 40_000, 0.0);
                assert_eq!(stale.reason, Reason::DiscardedObsolete);
                assert!(!stale.confirmed);
            }
            // Even accidental reuse of a token cannot reinstate queued evidence.
            // Real callers must still replace tokens on loss/revocation.
            look(&mut gate, 50_000, 1.0);
            assert!(!look(&mut gate, 60_000, 0.0).confirmed);
            look(&mut gate, 70_000, 1.0);
            assert!(look(&mut gate, 80_000, 0.0).confirmed);
        }
    }

    #[test]
    fn explicit_drop_and_watchdog_reset_revoke_even_below_the_gap_limit() {
        for reason in [
            ResetReason::DroppedSample,
            ResetReason::TimerExpired,
            ResetReason::CallerReset,
        ] {
            for was_confirmed in [false, true] {
                let mut gate = gate(1);
                look(&mut gate, 0, 0.0);
                look(&mut gate, 10_000, 1.0);
                if was_confirmed {
                    look(&mut gate, 20_000, 0.0);
                }
                let reset = gate.reset(reason, context(25_000));
                assert!(!reset.confirmed);
                assert_eq!(reset.reason, Reason::Reset(reason));
                assert_eq!(reset.deadline_us, Some(1_000_000));
                assert_eq!(
                    delivered(&mut gate, 24_000, 30_000, 0.0).reason,
                    Reason::DiscardedObsolete
                );
                assert_eq!(
                    delivered(&mut gate, 25_000, 30_000, 0.0).reason,
                    Reason::DiscardedObsolete
                );
                look(&mut gate, 40_000, 0.0);
                look(&mut gate, 50_000, 1.0);
                assert!(look(&mut gate, 60_000, 0.0).confirmed);
            }
        }
    }

    #[test]
    fn atomic_drop_rearms_from_the_first_open_even_with_delayed_results() {
        for was_confirmed in [false, true] {
            let mut gate = gate(1);
            delivered(&mut gate, 0, 700_000, 0.0);
            delivered(&mut gate, 10_000, 710_000, 1.0);
            if was_confirmed {
                delivered(&mut gate, 20_000, 720_000, 0.0);
            }
            let after_drop = Observation {
                ready_us: 730_000,
                ..observation(30_000, 0.0, 0.0)
            };
            let dropped = gate.observe_after_drop(after_drop, context(730_000));
            assert_eq!(dropped.reason, Reason::Reset(ResetReason::DroppedSample));
            assert!(!dropped.confirmed);
            assert_eq!(dropped.first_confirmation.is_some(), was_confirmed);
            assert_eq!(dropped.deadline_us, Some(1_000_000));
            delivered(&mut gate, 40_000, 740_000, 1.0);
            assert!(delivered(&mut gate, 50_000, 750_000, 0.0).confirmed);
        }
    }

    #[test]
    fn obsolete_drop_markers_cannot_erase_newer_evidence_or_lower_high_water_marks() {
        let new = Generation {
            track: 8,
            ..GENERATION
        };
        let mut gate = gate(1);
        under(&mut gate, 0, 0.0, new);
        under(&mut gate, 10_000, 1.0, new);
        assert!(under(&mut gate, 20_000, 0.0, new).confirmed);
        let current = CurrentContext {
            generation: Some(new),
            ..context(30_000)
        };
        let result = gate.observe_after_drop(observation(u64::MAX, 0.0, 0.0), current);
        assert_eq!(result.reason, Reason::DiscardedObsolete);
        assert!(result.confirmed);
        assert!(under(&mut gate, 40_000, 0.0, new).confirmed);

        let mut gate = confirmed_gate();
        gate.reset(ResetReason::CallerReset, context(30_000));
        look(&mut gate, 40_000, 0.0);
        look(&mut gate, 50_000, 1.0);
        assert!(look(&mut gate, 60_000, 0.0).confirmed);
        let fenced = Observation {
            ready_us: 70_000,
            ..observation(30_000, 0.0, 0.0)
        };
        let result = gate.observe_after_drop(fenced, context(70_000));
        assert_eq!(result.reason, Reason::DiscardedObsolete);
        assert!(result.confirmed);
        // A duplicate current capture still obeys ordinary validation; the
        // loss marker cannot bypass it and turn the duplicate into a new arm.
        let duplicate = Observation {
            ready_us: 80_000,
            ..observation(60_000, 0.0, 0.0)
        };
        let result = gate.observe_after_drop(duplicate, context(80_000));
        assert_eq!(
            result.reason,
            Reason::Reset(ResetReason::DuplicateOrReversedCapture)
        );
        assert!(!result.confirmed);
    }

    #[test]
    fn atomic_drop_preserves_default_off_and_delivery_permission_checks() {
        let mut disabled = Gate::new(Config::default(), 0).unwrap();
        assert_eq!(
            disabled
                .observe_after_drop(observation(0, 0.0, 0.0), context(0))
                .reason,
            Reason::Disabled
        );
        let mut gate = confirmed_gate();
        let result = gate.observe_after_drop(
            observation(30_000, 0.0, 0.0),
            CurrentContext {
                face_expressions_permitted: false,
                ..context(30_000)
            },
        );
        assert_eq!(
            result.reason,
            Reason::Reset(ResetReason::FaceExpressionsNotPermitted)
        );
        assert!(!result.confirmed);
    }

    #[test]
    fn large_timestamps_and_deadline_overflow_never_wrap_or_panic() {
        assert!(matches!(
            Gate::new(config(1, 1), u64::MAX - 999_999),
            Err(ConfigError::DeadlineOverflow)
        ));
        let origin = u64::MAX - 1_000_000;
        let mut gate = Gate::new(config(1, 1), origin).unwrap();
        look(&mut gate, origin, 0.0);
        look(&mut gate, origin + 100_000, 1.0);
        let result = delivered(&mut gate, origin + 200_000, u64::MAX, 0.0);
        assert!(result.confirmed && result.met_deadline && !result.deadline_expired);
        assert_eq!(result.deadline_us, Some(u64::MAX));
        assert!(
            !gate
                .reset(ResetReason::TimerExpired, context(u64::MAX))
                .confirmed
        );
        assert_eq!(
            look(&mut gate, u64::MAX, 0.0).reason,
            Reason::DiscardedObsolete
        );
        let mut gate = self::gate(1);
        look(&mut gate, 0, 0.0);
        assert_eq!(
            look(&mut gate, u64::MAX, 1.0).reason,
            Reason::Reset(ResetReason::SampleGap)
        );
    }

    /// Run explicitly with an optimized standalone test binary. These are host
    /// numeric-call timings, including clock measurement overhead; they say
    /// nothing about ARM inference, cold models or end-to-end response latency.
    #[test]
    #[ignore = "host timing probe; run explicitly with --ignored --nocapture"]
    fn numeric_update_latency() {
        use std::hint::black_box;
        use std::time::Instant;

        let mut first = gate(2);
        let observation = black_box(observation(0, 0.0, 0.0));
        let current = black_box(context(0));
        let start = Instant::now();
        black_box(first.observe(observation, current));
        eprintln!("first numeric observe: {} ns", start.elapsed().as_nanos());
        for delayed in [false, true] {
            let mut gate = gate(2);
            let mut times = Vec::with_capacity(50_000);
            for n in 0..50_000u64 {
                let capture = n * 1_000;
                let ready = capture + if delayed { 750_000 } else { 0 };
                let score = match n % 16 {
                    0 | 3 => 0.0,
                    1 | 2 => 1.0,
                    _ => 0.4,
                };
                if n % 16 == 0 {
                    // Start another simulated sitting outside the measured
                    // boundary. Both delay cases exercise arming, closure,
                    // confirmation and retention, rather than a reset fence
                    // discarding all still-in-flight delayed captures.
                    gate = Gate::new(config(2, 1), capture).unwrap();
                }
                let observation = black_box(Observation {
                    ready_us: ready,
                    ..self::observation(capture, score, score)
                });
                let current = black_box(context(ready));
                let start = Instant::now();
                black_box(gate.observe(observation, current));
                times.push(start.elapsed().as_nanos());
            }
            times.sort_unstable();
            eprintln!(
                "numeric observe delayed={delayed}, n={}: p50={} p90={} p99={} max={} ns",
                times.len(),
                times[25_000],
                times[45_000],
                times[49_500],
                times[49_999]
            );
            assert!(
                times[49_500] < 1_000_000,
                "host numeric p99 exceeds the 1 ms target"
            );
        }
    }
}
