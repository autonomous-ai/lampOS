//! Inert bounded collector for one required-face attempt.
//!
//! No runtime calls this module yet. It performs no I/O, inference, entropy,
//! clock read, durable write or speech. The trusted adapter must establish
//! confirmation/quality, actual look direction and same-person continuity;
//! a tracking ID, one detector box or room VAD does not establish those facts.
//! There is deliberately no default quality or freshness policy. Each call
//! supplies the current binding and an explicit acquisition freshness floor.
//! Missing evidence never becomes an accepted anchor or verification look.
//! The explicitly authorized trial cue gate remains distinct in every proof;
//! its full cue recipe is observation evidence, not a live-person/spoof verdict.
//!
//! One attempt retains at most ten immutable 128-f32 anchors and three numeric
//! verification observations. Verification vectors are used once, then dropped.
//! Staging is not durable completion or authorization to commit. The future
//! exclusive writer must recheck authority, target/gallery revisions and the
//! staged digest at its final boundary, atomically committing identity + receipt.
use lamp_msgs::required_face::{
    self as shared, Anchor, Authority, Binding, Capture, Competitor, Distance, Gate, MAX_ANCHORS,
    MIN_ANCHORS, PRINT_INTERVAL_US, Proof, Rejection, Verification, Yaw,
};
use lamp_turn_owner::BootId;
use sha2::{Digest, Sha256};

pub mod gallery;
pub mod runtime;
pub mod trial;

pub const PRINT_DIMENSIONS: usize = 128;
pub const MAX_GALLERY_PEOPLE: usize = 20;
/// Fixed anchors plus separately bounded spares; this collector creates no spares.
pub const MAX_GALLERY_PRINTS: usize = 20;

/// Validated without changing any coefficient. Never serialize or Debug prints.
#[derive(Clone)]
pub struct UnitPrint([f32; PRINT_DIMENSIONS]);

impl UnitPrint {
    pub fn from_slice(values: &[f32]) -> Result<Self, Error> {
        if values.len() != PRINT_DIMENSIONS || values.iter().any(|v| !v.is_finite()) {
            return Err(Error::InvalidPrint);
        }
        let squared: f64 = values.iter().map(|v| f64::from(*v).powi(2)).sum();
        if (squared - 1.0).abs() > 0.001 {
            return Err(Error::InvalidPrint);
        }
        let mut print = [0.0; PRINT_DIMENSIONS];
        print.copy_from_slice(values);
        Ok(Self(print))
    }

    pub fn values(&self) -> &[f32; PRINT_DIMENSIONS] {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Camera {
    pub boot: BootId,
    pub epoch: u64,
}

/// Source-qualified candidate, not a canonical person ID or identity proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub boot: BootId,
    pub number: u64,
}

/// Current values supplied by the authority owner, not copied from a request.
#[derive(Clone, Copy, Debug)]
pub struct Current {
    pub binding: Binding,
    pub now_us: u64,
    /// Exclusive acquisition-time floor from the qualified runtime policy.
    /// No collector default invents a freshness budget.
    pub fresh_after_us: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Observation {
    pub camera: Camera,
    pub candidate: Option<Candidate>,
    pub capture: Capture,
    pub gate: Gate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintSource {
    Acquisition,
    Held,
    Unavailable,
}

/// The recognition adapter must keep the print tied to its actual acquisition.
/// Never advance the timestamp of a cached, held or rematched print.
pub struct PrintSample<'a> {
    pub capture: Capture,
    pub source: PrintSource,
    pub values: &'a [f32],
}

pub struct KnownIdentity<'a> {
    /// Same authoritative target digest namespace used by Binding::target.
    pub target: [u8; 32],
    pub prints: &'a [UnitPrint],
}

/// A trusted assertion of the entire bound gallery, not a filtered top-k list.
/// Construction validates bounds and duplicate IDs; the owner proves completeness.
pub struct CompleteGallery<'a> {
    revision: u64,
    identities: &'a [KnownIdentity<'a>],
}

impl<'a> CompleteGallery<'a> {
    pub fn from_complete_snapshot(
        revision: u64,
        identities: &'a [KnownIdentity<'a>],
    ) -> Result<Self, Error> {
        if identities.len() > MAX_GALLERY_PEOPLE {
            return Err(Error::InvalidGallery);
        }
        for (index, identity) in identities.iter().enumerate() {
            if identity.target == [0; 32]
                || !(1..=MAX_GALLERY_PRINTS).contains(&identity.prints.len())
                || identities[..index]
                    .iter()
                    .any(|other| other.target == identity.target)
            {
                return Err(Error::InvalidGallery);
            }
        }
        Ok(Self {
            revision,
            identities,
        })
    }

    fn best_other(&self, target: &[u8; 32], print: &UnitPrint) -> Competitor {
        self.identities
            .iter()
            .filter(|person| &person.target != target)
            .flat_map(|person| person.prints)
            .map(|other| crate::who::likeness(other.values(), print.values()))
            .reduce(f32::max)
            .map_or(Competitor::NoOtherKnown, Competitor::Best)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Away,
    Back,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Collecting,
    AwaitingAway,
    AwaitingBack,
    Verifying,
    Staged,
    Transferred,
    Cancelled,
    Failed(Error),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Conflict,
    Phase,
    InvalidCandidate,
    CandidateChanged,
    CameraChanged,
    CaptureOrder,
    StaleCapture,
    PrintSpacing,
    PrintProvenance,
    InvalidPrint,
    ClassificationUnavailable,
    GalleryUnavailable,
    GalleryChanged,
    InvalidGallery,
    AnchorLimit,
    Proof(Rejection),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    pub anchors: usize,
    pub verified: usize,
}

/// Consumed once by a future writer; intentionally neither a Receipt nor Clone.
pub struct Staged {
    proof: Proof,
    anchors: Vec<UnitPrint>,
}

impl Staged {
    pub fn proof(&self) -> &Proof {
        &self.proof
    }
    pub fn anchors(&self) -> &[UnitPrint] {
        &self.anchors
    }
    pub fn into_parts(self) -> (Proof, Vec<UnitPrint>) {
        (self.proof, self.anchors)
    }
}

pub struct Collector {
    binding: Binding,
    camera: Camera,
    candidate: Candidate,
    target_anchors: usize,
    phase: Phase,
    last_seen: Capture,
    anchors: Vec<Anchor>,
    prints: Vec<UnitPrint>,
    anchor_set: [u8; 32],
    look_away: Option<Capture>,
    look_back: Option<Capture>,
    verification: Vec<Verification>,
    verification_bank: Option<Vec<UnitPrint>>,
}

impl Collector {
    /// Caller supplies the already reserved binding and the acquisition boundary
    /// after admission. Repeated Begin must call resume, not construct another
    /// collector. The owner alone allocates a new attempt after termination.
    pub fn new(
        binding: Binding,
        camera: Camera,
        candidate: Candidate,
        after: Capture,
        target_anchors: usize,
    ) -> Result<Self, Error> {
        binding.validate().map_err(Error::Proof)?;
        if candidate.number == 0 {
            return Err(Error::InvalidCandidate);
        }
        if !(MIN_ANCHORS..=MAX_ANCHORS).contains(&target_anchors) {
            return Err(Error::AnchorLimit);
        }
        Ok(Self {
            binding,
            camera,
            candidate,
            target_anchors,
            phase: Phase::Collecting,
            last_seen: after,
            anchors: Vec::with_capacity(MAX_ANCHORS),
            prints: Vec::with_capacity(MAX_ANCHORS),
            anchor_set: [0; 32],
            look_away: None,
            look_back: None,
            verification: Vec::with_capacity(3),
            verification_bank: None,
        })
    }

    /// Bind the already stored target bank before any new coverage is taken.
    /// Fresh coverage can never be a fallback for this explicit mode.
    pub fn use_existing_bank(&mut self, prints: &[UnitPrint]) -> Result<(), Error> {
        if self.phase != Phase::Collecting || !self.anchors.is_empty() {
            return Err(Error::Phase);
        }
        let expected = self.binding.verification_bank.ok_or(Error::Conflict)?;
        let count = if self.binding.identity_revision == 0 {
            (1..=crate::who::MOST_PRINTS).contains(&prints.len())
        } else {
            (MIN_ANCHORS..=MAX_ANCHORS).contains(&prints.len())
        };
        if !count
            || verification_bank_digest(self.binding.target, self.binding.identity_revision, prints)
                != expected
        {
            return Err(Error::GalleryChanged);
        }
        self.verification_bank = Some(prints.to_vec());
        Ok(())
    }

    pub fn resume(&self, binding: Binding) -> Result<Status, Error> {
        self.bound(binding)?;
        Ok(Status {
            phase: self.phase,
            anchors: self.anchors.len(),
            verified: self.verification.len(),
        })
    }

    pub fn cancel(&mut self, binding: Binding) -> Result<(), Error> {
        self.bound(binding)?;
        self.clear(Phase::Cancelled);
        Ok(())
    }

    /// Immediate in-memory invalidation. A transferred write must separately be
    /// fenced by its exclusive owner; this does not claim to undo durable work.
    pub fn invalidate(&mut self, authority: Authority) {
        if authority != self.binding.authority {
            self.clear(Phase::Cancelled);
        }
    }

    pub fn push_anchor(
        &mut self,
        current: Current,
        observation: Observation,
        yaw: Option<Yaw>,
        distance: Option<Distance>,
        sample: PrintSample<'_>,
    ) -> Result<Status, Error> {
        self.bound(current.binding)?;
        if self.phase != Phase::Collecting {
            return Err(Error::Phase);
        }
        if self.anchors.len() == self.target_anchors {
            return Err(Error::AnchorLimit);
        }
        self.observe(current, observation)?;
        let yaw = yaw.ok_or(Error::ClassificationUnavailable)?;
        let distance = distance.ok_or(Error::ClassificationUnavailable)?;
        if let Some(previous) = self.anchors.last() {
            self.spaced(previous.capture, observation.capture)?;
        }
        let print = self.sample(observation, sample)?;
        self.anchors.push(Anchor {
            capture: observation.capture,
            yaw,
            distance,
            gate: observation.gate,
        });
        self.prints.push(print);
        self.resume(current.binding)
    }

    /// Freeze the declared count and marginal coverage before any verification.
    /// No ranking, pruning or later addition of more flattering anchors occurs.
    pub fn freeze_anchors(&mut self, binding: Binding) -> Result<(), Error> {
        self.bound(binding)?;
        if self.phase != Phase::Collecting {
            return Err(Error::Phase);
        }
        if self.anchors.len() != self.target_anchors {
            return Err(Error::AnchorLimit);
        }
        if let Err(reason) = shared::validate_anchors(&self.anchors) {
            return self.fail(Error::Proof(reason));
        }
        self.anchor_set = anchor_digest(self.binding, self.camera, &self.anchors, &self.prints);
        self.phase = Phase::AwaitingAway;
        Ok(())
    }

    /// Direction must be a real, same-candidate source observation. A spoken
    /// prompt, timer, missing face or unavailable classifier is not look-away.
    pub fn observe_look(
        &mut self,
        current: Current,
        observation: Observation,
        look: Look,
    ) -> Result<(), Error> {
        self.bound(current.binding)?;
        if !matches!(self.phase, Phase::AwaitingAway | Phase::AwaitingBack) {
            return Err(Error::Phase);
        }
        self.observe(current, observation)?;
        match (self.phase, look) {
            (_, Look::Unavailable) => Err(Error::ClassificationUnavailable),
            (Phase::AwaitingAway, Look::Away) => {
                self.look_away = Some(observation.capture);
                self.phase = Phase::AwaitingBack;
                Ok(())
            }
            (Phase::AwaitingBack, Look::Back) => {
                self.look_back = Some(observation.capture);
                self.phase = Phase::Verifying;
                Ok(())
            }
            _ => Err(Error::Phase),
        }
    }

    /// Exactly three chosen fresh observations, each individually passing.
    /// Any failed member terminates the attempt; no later best-three rescue.
    pub fn verify(
        &mut self,
        current: Current,
        observation: Observation,
        sample: PrintSample<'_>,
        gallery: Option<&CompleteGallery<'_>>,
    ) -> Result<Status, Error> {
        self.bound(current.binding)?;
        if self.phase != Phase::Verifying {
            return Err(Error::Phase);
        }
        let result = self.verify_one(current, observation, sample, gallery);
        match result {
            Ok(()) => self.resume(current.binding),
            Err(error) => self.fail(error),
        }
    }

    pub fn take_staged(&mut self, binding: Binding) -> Result<Option<Staged>, Error> {
        self.bound(binding)?;
        if self.phase == Phase::Transferred {
            return Ok(None);
        }
        if self.phase != Phase::Staged {
            return Err(Error::Phase);
        }
        let proof = self.proof()?;
        shared::validate_proof(&proof, &binding).map_err(Error::Proof)?;
        let anchors = std::mem::take(&mut self.prints);
        self.phase = Phase::Transferred;
        Ok(Some(Staged { proof, anchors }))
    }

    fn verify_one(
        &mut self,
        current: Current,
        observation: Observation,
        sample: PrintSample<'_>,
        gallery: Option<&CompleteGallery<'_>>,
    ) -> Result<(), Error> {
        self.observe(current, observation)?;
        let previous = self
            .verification
            .last()
            .map(|v| v.capture)
            .or_else(|| self.anchors.last().map(|a| a.capture))
            .ok_or(Error::Phase)?;
        self.spaced(previous, observation.capture)?;
        let print = self.sample(observation, sample)?;
        let gallery = gallery.ok_or(Error::GalleryUnavailable)?;
        if gallery.revision != self.binding.gallery_revision {
            return Err(Error::GalleryChanged);
        }
        let anchors = match self.binding.verification_bank {
            Some(expected) => {
                let prints = self
                    .verification_bank
                    .as_deref()
                    .ok_or(Error::GalleryUnavailable)?;
                if verification_bank_digest(
                    self.binding.target,
                    self.binding.identity_revision,
                    prints,
                ) != expected
                {
                    return Err(Error::GalleryChanged);
                }
                prints
            }
            None => self.prints.as_slice(),
        };
        let score = anchors
            .iter()
            .map(|anchor| crate::who::likeness(anchor.values(), print.values()))
            .reduce(f32::max)
            .ok_or(Error::Phase)?;
        let verification = Verification {
            capture: observation.capture,
            score,
            competitor: gallery.best_other(&self.binding.target, &print),
            gate: observation.gate,
        };
        shared::validate_verification(&verification).map_err(Error::Proof)?;
        self.verification.push(verification);
        if self.verification.len() == 3 {
            shared::validate_proof(&self.proof()?, &self.binding).map_err(Error::Proof)?;
            self.phase = Phase::Staged;
        }
        Ok(())
    }

    fn bound(&self, binding: Binding) -> Result<(), Error> {
        if self.binding == binding {
            Ok(())
        } else {
            Err(Error::Conflict)
        }
    }

    fn observe(&mut self, current: Current, observation: Observation) -> Result<(), Error> {
        if observation.camera != self.camera {
            return self.fail(Error::CameraChanged);
        }
        if observation.candidate != Some(self.candidate) {
            return self.fail(Error::CandidateChanged);
        }
        let capture = observation.capture;
        if capture.sequence == 0
            || capture.sequence <= self.last_seen.sequence
            || capture.at_us <= self.last_seen.at_us
        {
            return Err(Error::CaptureOrder);
        }
        // Consume source order even when newer quality is unavailable: the same
        // acquisition cannot be replayed later with a more flattering verdict.
        self.last_seen = capture;
        if current.fresh_after_us > current.now_us
            || capture.at_us > current.now_us
            || capture.at_us <= current.fresh_after_us
        {
            return Err(Error::StaleCapture);
        }
        match observation.gate {
            Gate::ConfirmedFitAlone | Gate::TrialCueFitAlone => Ok(()),
            Gate::Unavailable => Err(Error::Proof(Rejection::GateUnavailable)),
            Gate::Rejected => Err(Error::Proof(Rejection::GateRejected)),
        }
    }

    fn sample(
        &self,
        observation: Observation,
        sample: PrintSample<'_>,
    ) -> Result<UnitPrint, Error> {
        if sample.source != PrintSource::Acquisition || sample.capture != observation.capture {
            return Err(Error::PrintProvenance);
        }
        UnitPrint::from_slice(sample.values)
    }

    fn spaced(&self, previous: Capture, capture: Capture) -> Result<(), Error> {
        if capture
            .at_us
            .checked_sub(previous.at_us)
            .is_none_or(|gap| gap < PRINT_INTERVAL_US)
        {
            Err(Error::PrintSpacing)
        } else {
            Ok(())
        }
    }

    fn proof(&self) -> Result<Proof, Error> {
        let verification: [Verification; 3] = self
            .verification
            .as_slice()
            .try_into()
            .map_err(|_| Error::Phase)?;
        Ok(Proof {
            binding: self.binding,
            camera_boot: self.camera.boot,
            camera_epoch: self.camera.epoch,
            anchor_set: self.anchor_set,
            anchors: self.anchors.clone(),
            look_away: self.look_away.ok_or(Error::Phase)?,
            look_back: self.look_back.ok_or(Error::Phase)?,
            verification,
        })
    }

    fn clear(&mut self, phase: Phase) {
        self.prints.clear();
        self.anchors.clear();
        self.verification.clear();
        self.verification_bank = None;
        self.look_away = None;
        self.look_back = None;
        self.anchor_set = [0; 32];
        self.phase = phase;
    }

    fn fail<T>(&mut self, error: Error) -> Result<T, Error> {
        self.clear(Phase::Failed(error));
        Err(error)
    }
}

/// Domain-separated digest of the exact ordered coefficients and metadata.
/// It is an integrity binding, never a person ID or authorization token.
pub fn anchor_digest(
    binding: Binding,
    camera: Camera,
    anchors: &[Anchor],
    prints: &[UnitPrint],
) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"lamp-required-face-anchors-v1\0");
    hash.update(binding.attempt.boot.bytes());
    hash.update(binding.attempt.number.to_le_bytes());
    hash.update(binding.target);
    hash.update(binding.recipe.to_le_bytes());
    hash.update(binding.authority.privacy_epoch.to_le_bytes());
    hash.update(binding.authority.reset_generation.to_le_bytes());
    hash.update(binding.gallery_revision.to_le_bytes());
    hash.update(binding.identity_revision.to_le_bytes());
    match binding.verification_bank {
        None => hash.update([0]),
        Some(bank) => {
            hash.update([1]);
            hash.update(bank);
        }
    }
    hash.update(camera.boot.bytes());
    hash.update(camera.epoch.to_le_bytes());
    hash.update((anchors.len() as u64).to_le_bytes());
    hash.update((prints.len() as u64).to_le_bytes());
    for anchor in anchors {
        hash.update(anchor.capture.sequence.to_le_bytes());
        hash.update(anchor.capture.at_us.to_le_bytes());
        hash.update([
            match anchor.yaw {
                Yaw::Front => 0,
                Yaw::Left => 1,
                Yaw::Right => 2,
            },
            match anchor.distance {
                Distance::Seat => 0,
                Distance::Closer => 1,
            },
            match anchor.gate {
                Gate::ConfirmedFitAlone => 0,
                Gate::Unavailable => 1,
                Gate::Rejected => 2,
                Gate::TrialCueFitAlone => 3,
            },
        ]);
    }
    for print in prints {
        for value in print.values() {
            hash.update(value.to_le_bytes());
        }
    }
    hash.finalize().into()
}

/// Stable digest of the immutable target setup bank, independent of a redo's
/// new capture metadata. It names ordered coefficients, not a human identity.
pub fn verification_bank_digest(
    target: [u8; 32],
    identity_revision: u64,
    prints: &[UnitPrint],
) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"lamp-required-face-verification-bank-v1\0");
    hash.update(target);
    hash.update(identity_revision.to_le_bytes());
    hash.update((prints.len() as u64).to_le_bytes());
    for print in prints {
        for value in print.values() {
            hash.update(value.to_le_bytes());
        }
    }
    hash.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{Attempt, RECIPE_VERSION};

    fn boot(n: u8) -> BootId {
        BootId::new([n; 16]).unwrap()
    }
    fn binding() -> Binding {
        Binding {
            attempt: Attempt {
                boot: boot(1),
                number: 1,
            },
            authority: Authority {
                privacy_epoch: 2,
                reset_generation: 3,
            },
            target: [4; 32],
            gallery_revision: 5,
            identity_revision: 6,
            recipe: RECIPE_VERSION,
            verification_bank: None,
        }
    }
    fn camera() -> Camera {
        Camera {
            boot: boot(2),
            epoch: 7,
        }
    }
    fn candidate() -> Candidate {
        Candidate {
            boot: boot(3),
            number: 8,
        }
    }
    fn vector(first: f32) -> [f32; PRINT_DIMENSIONS] {
        let mut result = [0.0; PRINT_DIMENSIONS];
        result[0] = first;
        result[1] = (1.0 - first * first).sqrt();
        result
    }
    fn observation(sequence: u64) -> Observation {
        Observation {
            camera: camera(),
            candidate: Some(candidate()),
            capture: Capture {
                sequence,
                at_us: sequence * PRINT_INTERVAL_US,
            },
            gate: Gate::ConfirmedFitAlone,
        }
    }
    fn current(observation: Observation) -> Current {
        Current {
            binding: binding(),
            now_us: observation.capture.at_us + 1,
            fresh_after_us: observation.capture.at_us - 1,
        }
    }
    fn sample<'a>(observation: Observation, values: &'a [f32]) -> PrintSample<'a> {
        PrintSample {
            capture: observation.capture,
            source: PrintSource::Acquisition,
            values,
        }
    }
    fn collector(count: usize) -> Collector {
        Collector::new(
            binding(),
            camera(),
            candidate(),
            Capture {
                sequence: 0,
                at_us: 0,
            },
            count,
        )
        .unwrap()
    }
    fn collected(count: usize, print: &[f32]) -> Collector {
        let mut result = collector(count);
        for i in 0..count {
            let frame = observation(i as u64 + 1);
            let yaw = [Yaw::Front, Yaw::Left, Yaw::Right][i % 3];
            let distance = if i == count - 1 {
                Distance::Closer
            } else {
                Distance::Seat
            };
            result
                .push_anchor(
                    current(frame),
                    frame,
                    Some(yaw),
                    Some(distance),
                    sample(frame, print),
                )
                .unwrap();
        }
        result.freeze_anchors(binding()).unwrap();
        result
    }
    fn verifying(count: usize, print: &[f32]) -> Collector {
        let mut result = collected(count, print);
        for (offset, look) in [(1, Look::Away), (2, Look::Back)] {
            let frame = observation(count as u64 + offset);
            result.observe_look(current(frame), frame, look).unwrap();
        }
        result
    }

    #[test]
    fn eight_nine_ten_anchors_stage_once_without_any_durable_receipt() {
        for count in 8..=10 {
            let unit = vector(1.0);
            let mut collector = verifying(count, &unit);
            let gallery =
                CompleteGallery::from_complete_snapshot(binding().gallery_revision, &[]).unwrap();
            for offset in 3..=5 {
                let frame = observation(count as u64 + offset);
                collector
                    .verify(current(frame), frame, sample(frame, &unit), Some(&gallery))
                    .unwrap();
            }
            let staged = collector.take_staged(binding()).unwrap().unwrap();
            assert_eq!(staged.anchors().len(), count);
            assert_eq!(shared::validate_proof(staged.proof(), &binding()), Ok(()));
            assert!(
                staged
                    .proof()
                    .verification
                    .iter()
                    .all(|v| v.competitor == Competitor::NoOtherKnown)
            );
            assert_eq!(
                staged.proof().anchor_set,
                anchor_digest(
                    binding(),
                    camera(),
                    &staged.proof().anchors,
                    staged.anchors()
                )
            );
            assert!(collector.take_staged(binding()).unwrap().is_none());
            assert_eq!(
                collector.resume(binding()).unwrap().phase,
                Phase::Transferred
            );
        }
    }

    #[test]
    fn fixed_count_and_both_marginal_coverages_are_required() {
        for count in [0, 7, 11, usize::MAX] {
            assert!(matches!(
                Collector::new(
                    binding(),
                    camera(),
                    candidate(),
                    Capture {
                        sequence: 0,
                        at_us: 0
                    },
                    count
                ),
                Err(Error::AnchorLimit)
            ));
        }
        let unit = vector(1.0);
        let mut collector = collector(8);
        for i in 1..=8 {
            let frame = observation(i);
            collector
                .push_anchor(
                    current(frame),
                    frame,
                    Some(Yaw::Front),
                    Some(Distance::Seat),
                    sample(frame, &unit),
                )
                .unwrap();
        }
        assert_eq!(
            collector.freeze_anchors(binding()),
            Err(Error::Proof(Rejection::YawCoverage))
        );
        assert!(matches!(
            collector.resume(binding()).unwrap().phase,
            Phase::Failed(_)
        ));
    }

    #[test]
    fn unavailable_quality_is_not_replayed_as_pass_and_classification_has_no_default() {
        for gate in [Gate::Unavailable, Gate::Rejected] {
            let mut collector = collector(8);
            let unit = vector(1.0);
            let mut frame = observation(1);
            frame.gate = gate;
            assert!(
                collector
                    .push_anchor(
                        current(frame),
                        frame,
                        Some(Yaw::Front),
                        Some(Distance::Seat),
                        sample(frame, &unit)
                    )
                    .is_err()
            );
            assert_eq!(collector.resume(binding()).unwrap().anchors, 0);
            frame.gate = Gate::ConfirmedFitAlone;
            assert_eq!(
                collector.push_anchor(
                    current(frame),
                    frame,
                    Some(Yaw::Front),
                    Some(Distance::Seat),
                    sample(frame, &unit)
                ),
                Err(Error::CaptureOrder)
            );
            let frame = observation(2);
            assert_eq!(
                collector.push_anchor(
                    current(frame),
                    frame,
                    None,
                    Some(Distance::Seat),
                    sample(frame, &unit)
                ),
                Err(Error::ClassificationUnavailable)
            );
            let frame = observation(3);
            assert_eq!(
                collector.push_anchor(
                    current(frame),
                    frame,
                    Some(Yaw::Front),
                    None,
                    sample(frame, &unit)
                ),
                Err(Error::ClassificationUnavailable)
            );
        }
    }

    #[test]
    fn anchors_cannot_change_after_freeze_and_no_timeout_creates_success() {
        let unit = vector(1.0);
        let mut collector = collected(8, &unit);
        let frame = observation(999_999);
        assert_eq!(
            collector.push_anchor(
                current(frame),
                frame,
                Some(Yaw::Front),
                Some(Distance::Seat),
                sample(frame, &unit)
            ),
            Err(Error::Phase)
        );
        assert_eq!(
            collector.resume(binding()).unwrap().phase,
            Phase::AwaitingAway
        );
        assert!(matches!(
            collector.take_staged(binding()),
            Err(Error::Phase)
        ));
        assert_eq!(
            collector.verify(current(frame), frame, sample(frame, &unit), None),
            Err(Error::Phase)
        );
    }

    #[test]
    fn actual_away_and_back_must_both_precede_verification() {
        let unit = vector(1.0);
        let mut collector = collected(8, &unit);
        let frame = observation(9);
        assert_eq!(
            collector.observe_look(current(frame), frame, Look::Back),
            Err(Error::Phase)
        );
        let frame = observation(10);
        assert_eq!(
            collector.observe_look(current(frame), frame, Look::Unavailable),
            Err(Error::ClassificationUnavailable)
        );
        assert_eq!(
            collector.resume(binding()).unwrap().phase,
            Phase::AwaitingAway
        );
        let frame = observation(11);
        collector
            .observe_look(current(frame), frame, Look::Away)
            .unwrap();
        assert_eq!(
            collector.verify(current(frame), frame, sample(frame, &unit), None),
            Err(Error::Phase)
        );
        let frame = observation(12);
        collector
            .observe_look(current(frame), frame, Look::Back)
            .unwrap();
        let gallery =
            CompleteGallery::from_complete_snapshot(binding().gallery_revision, &[]).unwrap();
        assert_eq!(
            collector.verify(current(frame), frame, sample(frame, &unit), Some(&gallery)),
            Err(Error::CaptureOrder)
        );
    }

    #[test]
    fn exactly_three_fresh_samples_not_the_best_three_after_a_failure() {
        let anchor = vector(1.0);
        let low = vector(0.49);
        let gallery =
            CompleteGallery::from_complete_snapshot(binding().gallery_revision, &[]).unwrap();
        for failed_index in 0..3 {
            let mut collector = verifying(8, &anchor);
            for i in 0..=failed_index {
                let frame = observation(11 + i);
                let values = if i == failed_index { &low } else { &anchor };
                let result =
                    collector.verify(current(frame), frame, sample(frame, values), Some(&gallery));
                if i == failed_index {
                    assert_eq!(result, Err(Error::Proof(Rejection::Similarity)));
                } else {
                    assert!(result.is_ok());
                }
            }
            let frame = observation(20);
            assert_eq!(
                collector.verify(
                    current(frame),
                    frame,
                    sample(frame, &anchor),
                    Some(&gallery)
                ),
                Err(Error::Phase)
            );
            assert!(matches!(
                collector.take_staged(binding()),
                Err(Error::Phase)
            ));
        }
    }

    #[test]
    fn competitor_is_best_other_identity_not_second_rank_overall() {
        let anchor = vector(0.8);
        let input = vector(1.0);
        let target = [UnitPrint::from_slice(&vector(0.4)).unwrap()];
        let other = [UnitPrint::from_slice(&vector(0.9)).unwrap()];
        let identities = [
            KnownIdentity {
                target: binding().target,
                prints: &target,
            },
            KnownIdentity {
                target: [9; 32],
                prints: &other,
            },
        ];
        let gallery =
            CompleteGallery::from_complete_snapshot(binding().gallery_revision, &identities)
                .unwrap();
        let mut collector = verifying(8, &anchor);
        let frame = observation(11);
        assert_eq!(
            collector.verify(current(frame), frame, sample(frame, &input), Some(&gallery)),
            Err(Error::Proof(Rejection::Margin))
        );
        let target = [UnitPrint::from_slice(&input).unwrap()];
        let identities = [KnownIdentity {
            target: binding().target,
            prints: &target,
        }];
        let gallery =
            CompleteGallery::from_complete_snapshot(binding().gallery_revision, &identities)
                .unwrap();
        let mut collector = verifying(8, &input);
        collector
            .verify(current(frame), frame, sample(frame, &input), Some(&gallery))
            .unwrap();
        assert_eq!(
            collector.verification[0].competitor,
            Competitor::NoOtherKnown
        );
    }

    #[test]
    fn existing_setup_verifies_immutable_bank_never_new_coverage_or_missing_bank() {
        for (revision, count) in [(6, 8), (0, 1), (0, 5)] {
            let stored = vec![UnitPrint::from_slice(&vector(1.0)).unwrap(); count];
            let wrong = vec![UnitPrint::from_slice(&vector(0.0)).unwrap(); count];
            let mut bound = binding();
            bound.identity_revision = revision;
            bound.verification_bank = Some(verification_bank_digest(
                bound.target,
                bound.identity_revision,
                &stored,
            ));
            let identities = [KnownIdentity {
                target: bound.target,
                prints: &stored,
            }];
            let gallery =
                CompleteGallery::from_complete_snapshot(bound.gallery_revision, &identities)
                    .unwrap();
            for (install, input_first, accepted) in
                [(true, 0.4, false), (true, 1.0, true), (false, 1.0, false)]
            {
                let mut collector = Collector::new(
                    bound,
                    camera(),
                    candidate(),
                    Capture {
                        sequence: 0,
                        at_us: 0,
                    },
                    8,
                )
                .unwrap();
                assert_eq!(
                    collector.use_existing_bank(&wrong),
                    Err(Error::GalleryChanged)
                );
                if install {
                    collector.use_existing_bank(&stored).unwrap();
                }
                let coverage = vector(0.4);
                for i in 1..=8 {
                    let frame = observation(i);
                    let current = Current {
                        binding: bound,
                        ..current(frame)
                    };
                    collector
                        .push_anchor(
                            current,
                            frame,
                            Some([Yaw::Front, Yaw::Left, Yaw::Right][(i as usize - 1) % 3]),
                            Some(if i == 8 {
                                Distance::Closer
                            } else {
                                Distance::Seat
                            }),
                            sample(frame, &coverage),
                        )
                        .unwrap();
                }
                assert_eq!(collector.use_existing_bank(&stored), Err(Error::Phase));
                collector.freeze_anchors(bound).unwrap();
                for (sequence, look) in [(9, Look::Away), (10, Look::Back)] {
                    let frame = observation(sequence);
                    collector
                        .observe_look(
                            Current {
                                binding: bound,
                                ..current(frame)
                            },
                            frame,
                            look,
                        )
                        .unwrap();
                }
                let input = vector(input_first);
                for sequence in 11..=13 {
                    let frame = observation(sequence);
                    let result = collector.verify(
                        Current {
                            binding: bound,
                            ..current(frame)
                        },
                        frame,
                        sample(frame, &input),
                        Some(&gallery),
                    );
                    if !accepted {
                        assert_eq!(
                            result,
                            Err(if install {
                                Error::Proof(Rejection::Similarity)
                            } else {
                                Error::GalleryUnavailable
                            })
                        );
                        assert!(collector.take_staged(bound).is_err());
                        break;
                    }
                    result.unwrap();
                }
                if accepted {
                    let staged = collector.take_staged(bound).unwrap().unwrap();
                    assert_eq!(staged.anchors()[0].values(), &coverage);
                    assert!(
                        staged
                            .proof()
                            .verification
                            .iter()
                            .all(|v| v.score == 1.0 && v.competitor == Competitor::NoOtherKnown)
                    );
                }
            }
        }
    }

    #[test]
    fn float64_margin_boundary_matches_shared_proof_without_epsilon() {
        let input = vector(1.0);
        let other = [UnitPrint::from_slice(&vector(0.5)).unwrap()];
        let identities = [KnownIdentity {
            target: [9; 32],
            prints: &other,
        }];
        let gallery =
            CompleteGallery::from_complete_snapshot(binding().gallery_revision, &identities)
                .unwrap();
        for (value, accepted) in [(0.65, false), (f32::from_bits(0.65f32.to_bits() + 1), true)] {
            let mut collector = verifying(8, &vector(value));
            let frame = observation(11);
            let result =
                collector.verify(current(frame), frame, sample(frame, &input), Some(&gallery));
            assert_eq!(result.is_ok(), accepted);
            if !accepted {
                assert_eq!(result, Err(Error::Proof(Rejection::Margin)));
            }
        }
    }

    #[test]
    fn stale_future_repeated_and_held_inputs_cannot_enter_the_triple() {
        let unit = vector(1.0);
        let gallery =
            CompleteGallery::from_complete_snapshot(binding().gallery_revision, &[]).unwrap();
        for mode in 0..6 {
            let mut collector = verifying(8, &unit);
            let mut frame = observation(11);
            let mut now = current(frame);
            let mut input = sample(frame, &unit);
            match mode {
                0 => now.fresh_after_us = frame.capture.at_us,
                1 => now.now_us = frame.capture.at_us - 1,
                2 => input.source = PrintSource::Held,
                3 => input.capture = observation(1).capture,
                4 => frame.capture.sequence = 10,
                _ => frame.gate = Gate::Unavailable,
            }
            assert!(collector.verify(now, frame, input, Some(&gallery)).is_err());
            assert!(matches!(
                collector.resume(binding()).unwrap().phase,
                Phase::Failed(_)
            ));
        }
        let mut collector = verifying(8, &unit);
        let frame = observation(11);
        collector
            .verify(current(frame), frame, sample(frame, &unit), Some(&gallery))
            .unwrap();
        assert_eq!(
            collector.verify(current(frame), frame, sample(frame, &unit), Some(&gallery)),
            Err(Error::CaptureOrder)
        );
    }

    #[test]
    fn half_second_spacing_and_camera_candidate_lineage_are_enforced() {
        let unit = vector(1.0);
        for mode in 0..4 {
            let mut collector = collector(8);
            let first = observation(1);
            collector
                .push_anchor(
                    current(first),
                    first,
                    Some(Yaw::Front),
                    Some(Distance::Seat),
                    sample(first, &unit),
                )
                .unwrap();
            let mut next = observation(2);
            match mode {
                0 => next.capture.at_us -= 1,
                1 => next.camera.epoch += 1,
                2 => next.camera.boot = boot(9),
                _ => {
                    next.candidate = Some(Candidate {
                        number: 9,
                        ..candidate()
                    })
                }
            }
            assert!(
                collector
                    .push_anchor(
                        current(next),
                        next,
                        Some(Yaw::Front),
                        Some(Distance::Seat),
                        sample(next, &unit)
                    )
                    .is_err()
            );
        }
    }

    #[test]
    fn same_attempt_resume_conflict_cancel_and_authority_fences_preserve_order() {
        let unit = vector(1.0);
        let mut collector = collected(8, &unit);
        assert_eq!(collector.resume(binding()).unwrap().anchors, 8);
        assert_eq!(
            collector.resume(Binding {
                target: [99; 32],
                ..binding()
            }),
            Err(Error::Conflict)
        );
        assert_eq!(
            collector.cancel(Binding {
                identity_revision: 99,
                ..binding()
            }),
            Err(Error::Conflict)
        );
        assert_eq!(
            collector.resume(binding()).unwrap().phase,
            Phase::AwaitingAway
        );
        collector.cancel(binding()).unwrap();
        collector.cancel(binding()).unwrap();
        assert_eq!(collector.resume(binding()).unwrap().phase, Phase::Cancelled);
        assert_eq!(collector.resume(binding()).unwrap().anchors, 0);
        let mut collector = collected(8, &unit);
        collector.invalidate(Authority {
            reset_generation: 99,
            ..binding().authority
        });
        assert_eq!(collector.resume(binding()).unwrap().phase, Phase::Cancelled);
        let frame = observation(11);
        assert_eq!(
            collector.observe_look(current(frame), frame, Look::Away),
            Err(Error::Phase)
        );
    }

    #[test]
    fn unavailable_or_changed_gallery_is_not_an_empty_gallery() {
        let unit = vector(1.0);
        let frame = observation(11);
        let mut collector = verifying(8, &unit);
        assert_eq!(
            collector.verify(current(frame), frame, sample(frame, &unit), None),
            Err(Error::GalleryUnavailable)
        );
        let gallery =
            CompleteGallery::from_complete_snapshot(binding().gallery_revision + 1, &[]).unwrap();
        let mut collector = verifying(8, &unit);
        assert_eq!(
            collector.verify(current(frame), frame, sample(frame, &unit), Some(&gallery)),
            Err(Error::GalleryChanged)
        );
        let prints = [UnitPrint::from_slice(&unit).unwrap()];
        let duplicate = [
            KnownIdentity {
                target: [9; 32],
                prints: &prints,
            },
            KnownIdentity {
                target: [9; 32],
                prints: &prints,
            },
        ];
        assert!(matches!(
            CompleteGallery::from_complete_snapshot(5, &duplicate),
            Err(Error::InvalidGallery)
        ));
    }

    #[test]
    fn shape_finiteness_and_normalization_are_checked_without_modifying_coefficients() {
        let valid = vector(0.5);
        let kept = UnitPrint::from_slice(&valid).unwrap();
        assert!(
            kept.values()
                .iter()
                .zip(valid)
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
        for invalid in [
            vec![0.0; 128],
            vec![1.0; 127],
            vec![1.0; 129],
            vec![f32::NAN; 128],
            vec![f32::INFINITY; 128],
        ] {
            assert!(matches!(
                UnitPrint::from_slice(&invalid),
                Err(Error::InvalidPrint)
            ));
        }
        let mut scaled = vector(1.0);
        scaled[0] = 2.0;
        assert!(matches!(
            UnitPrint::from_slice(&scaled),
            Err(Error::InvalidPrint)
        ));
    }

    #[test]
    fn trial_cue_observations_keep_their_provenance_through_the_full_recipe() {
        let mut collector = collector(8);
        let unit = vector(1.0);
        for sequence in 1..=8 {
            let mut frame = observation(sequence);
            frame.gate = Gate::TrialCueFitAlone;
            collector
                .push_anchor(
                    current(frame),
                    frame,
                    Some([Yaw::Front, Yaw::Left, Yaw::Right][(sequence as usize - 1) % 3]),
                    Some(if sequence == 8 {
                        Distance::Closer
                    } else {
                        Distance::Seat
                    }),
                    sample(frame, &unit),
                )
                .unwrap();
        }
        collector.freeze_anchors(binding()).unwrap();
        assert!(matches!(
            collector.take_staged(binding()),
            Err(Error::Phase)
        ));
        for (sequence, look) in [(9, Look::Away), (10, Look::Back)] {
            let mut frame = observation(sequence);
            frame.gate = Gate::TrialCueFitAlone;
            collector.observe_look(current(frame), frame, look).unwrap();
        }
        let gallery =
            CompleteGallery::from_complete_snapshot(binding().gallery_revision, &[]).unwrap();
        for sequence in 11..=13 {
            let mut frame = observation(sequence);
            frame.gate = Gate::TrialCueFitAlone;
            collector
                .verify(current(frame), frame, sample(frame, &unit), Some(&gallery))
                .unwrap();
        }
        let staged = collector.take_staged(binding()).unwrap().unwrap();
        assert_eq!(shared::validate_proof(staged.proof(), &binding()), Ok(()));
        assert!(
            staged
                .proof()
                .anchors
                .iter()
                .all(|a| a.gate == Gate::TrialCueFitAlone)
        );
        assert!(
            staged
                .proof()
                .verification
                .iter()
                .all(|v| v.gate == Gate::TrialCueFitAlone)
        );
        let mut confirmed = staged.proof().anchors.clone();
        for anchor in &mut confirmed {
            anchor.gate = Gate::ConfirmedFitAlone;
        }
        assert_ne!(
            staged.proof().anchor_set,
            anchor_digest(binding(), camera(), &confirmed, staged.anchors())
        );
    }
}
