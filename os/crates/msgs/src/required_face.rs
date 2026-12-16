//! Strict local required-face IPC and bounded verification proof.
//!
//! These values are assertions from trusted adapters, not authentication or
//! newly allocated person IDs. The adapters must establish actual capture
//! provenance, freshness, confirmation, quality, gallery contents and durable
//! storage. This module performs no inference, I/O or clock reads. Its bounded
//! validation work has a host target below 1 ms, not a measured device latency.
//! A controller must separately fence authority changes and deduplicate receipts.
//! Deserialization bounds shape and allocation; it does not replace `validate`.

use lamp_turn_owner::BootId;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::SeqAccess, ser::SerializeSeq};
use std::fmt;

pub const RECIPE_VERSION: u32 = 1;
pub const MIN_ANCHORS: usize = 8;
pub const MAX_ANCHORS: usize = 10;
pub const PRINT_INTERVAL_US: u64 = 500_000;
const MIN_SIMILARITY: f64 = 0.50;
const MIN_MARGIN: f64 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    pub boot: BootId,
    pub number: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Authority {
    pub privacy_epoch: u64,
    pub reset_generation: u64,
}

/// Opaque trusted binding to an existing stable ID or new-person reservation.
/// It does not create a canonical person ID or prove authority by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub attempt: Attempt,
    pub authority: Authority,
    pub target: [u8; 32],
    pub gallery_revision: u64,
    pub identity_revision: u64,
    pub recipe: u32,
    /// Eyes-selected immutable target-bank digest for an existing identity.
    /// Revision zero binds imported v1 anchors; None installs a new setup bank.
    /// Voice never supplies this in Reserve.
    pub verification_bank: Option<[u8; 32]>,
}

impl Binding {
    pub fn validate(&self) -> Result<(), Rejection> {
        if self.attempt.number == 0 {
            return Err(Rejection::InvalidAttempt);
        }
        if self.target == [0; 32] {
            return Err(Rejection::InvalidTarget);
        }
        if self.recipe != RECIPE_VERSION {
            return Err(Rejection::UnsupportedRecipe);
        }
        self.gallery_revision
            .checked_add(1)
            .ok_or(Rejection::RevisionOverflow)?;
        self.committed_identity_revision()?;
        Ok(())
    }

    pub fn committed_identity_revision(&self) -> Result<u64, Rejection> {
        match self.verification_bank {
            Some(bank) if bank != [0; 32] => Ok(self.identity_revision),
            Some(_) => Err(Rejection::InvalidVerificationBank),
            None => self
                .identity_revision
                .checked_add(1)
                .ok_or(Rejection::RevisionOverflow),
        }
    }
}

/// Original acquisition sequence/time in the proof's one camera lineage.
/// Receipt/processing time must not be substituted for acquisition time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub sequence: u64,
    pub at_us: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Gate {
    ConfirmedFitAlone,
    /// Authorized trial observation cues, not a live-person or spoof verdict.
    /// This is admissible only as part of the complete required-face recipe;
    /// a single cue, anchor or score can never establish completion.
    TrialCueFitAlone,
    Unavailable,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Yaw {
    Front,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Distance {
    Seat,
    Closer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub capture: Capture,
    pub yaw: Yaw,
    pub distance: Distance,
    pub gate: Gate,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Competitor {
    /// Trusted assertion that this bound gallery has no other known identity.
    /// There is no margin to compare, and no fabricated zero comparator.
    NoOtherKnown,
    Best(f32),
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verification {
    pub capture: Capture,
    pub score: f32,
    pub competitor: Competitor,
    pub gate: Gate,
}

/// One fixed triple, never a running selection of the three best observations.
/// All captures share camera_boot/camera_epoch; the real adapter must bind
/// every sample to that lineage and to the same candidate and frozen anchors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub binding: Binding,
    pub camera_boot: BootId,
    pub camera_epoch: u64,
    pub anchor_set: [u8; 32],
    #[serde(
        serialize_with = "serialize_anchors",
        deserialize_with = "deserialize_anchors"
    )]
    pub anchors: Vec<Anchor>,
    pub look_away: Capture,
    pub look_back: Capture,
    pub verification: [Verification; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub binding: Binding,
    pub receipt_id: BootId,
    pub committed_revision: u64,
    pub committed_identity_revision: u64,
    pub durably_committed: bool,
    pub proof: Proof,
}

/// Fixed reason codes contain no identifiers, scores, names or raw input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum Rejection {
    InvalidAttempt,
    InvalidTarget,
    InvalidVerificationBank,
    UnsupportedRecipe,
    BindingMismatch,
    NotDurable,
    RevisionOverflow,
    RevisionMismatch,
    EmptyAnchorSet,
    AnchorCount,
    YawCoverage,
    DistanceCoverage,
    GateUnavailable,
    GateRejected,
    InvalidCapture,
    CaptureOrder,
    PrintSpacing,
    InvalidScore,
    Similarity,
    CompetitorUnavailable,
    InvalidCompetitor,
    Margin,
}

/// Check the receipt against the caller's current trusted binding.
///
/// Each f32 score is promoted separately to f64 before comparison. Similarity
/// uses >= 0.50f64; margin uses (f64(score) - f64(best)) >= 0.15f64, with no
/// epsilon, rounding, average or f32 subtraction. Thus 0.65f32 versus 0.50f32
/// rejects: their stored values differ by less than 0.15. Authoritative absence
/// of other known identities waives only the margin, never similarity or gates.
pub fn validate(receipt: &Receipt, expected: &Binding) -> Result<(), Rejection> {
    expected.validate()?;
    let proof = &receipt.proof;
    if receipt.binding != *expected || proof.binding != *expected {
        return Err(Rejection::BindingMismatch);
    }
    if !receipt.durably_committed {
        return Err(Rejection::NotDurable);
    }
    let gallery_revision = expected
        .gallery_revision
        .checked_add(1)
        .ok_or(Rejection::RevisionOverflow)?;
    let identity_revision = expected.committed_identity_revision()?;
    if receipt.committed_revision != gallery_revision
        || receipt.committed_identity_revision != identity_revision
    {
        return Err(Rejection::RevisionMismatch);
    }
    validate_proof(proof, expected)
}

/// Validate staged capture evidence without inventing a durable receipt.
/// Passing this does not authorize a write or claim that storage completed.
pub fn validate_proof(proof: &Proof, expected: &Binding) -> Result<(), Rejection> {
    expected.validate()?;
    if proof.binding != *expected {
        return Err(Rejection::BindingMismatch);
    }
    if proof.anchor_set == [0; 32] {
        return Err(Rejection::EmptyAnchorSet);
    }
    let last_anchor = validate_anchors(&proof.anchors)?;
    after(last_anchor, proof.look_away)?;
    after(proof.look_away, proof.look_back)?;
    let mut last_capture = proof.look_back;
    let mut last_print = last_anchor;
    for verification in &proof.verification {
        gate(verification.gate)?;
        after(last_capture, verification.capture)?;
        print_after(last_print, verification.capture)?;
        validate_verification(verification)?;
        last_capture = verification.capture;
        last_print = verification.capture;
    }
    Ok(())
}

/// The exact frozen anchor metadata rule, shared with the inert collector.
pub fn validate_anchors(anchors: &[Anchor]) -> Result<Capture, Rejection> {
    if !(MIN_ANCHORS..=MAX_ANCHORS).contains(&anchors.len()) {
        return Err(Rejection::AnchorCount);
    }
    let (mut yaw, mut distance) = (0u8, 0u8);
    let mut previous = None;
    for anchor in anchors {
        gate(anchor.gate)?;
        capture(anchor.capture)?;
        if let Some(before) = previous {
            print_after(before, anchor.capture)?;
        }
        previous = Some(anchor.capture);
        yaw |= match anchor.yaw {
            Yaw::Front => 1,
            Yaw::Left => 2,
            Yaw::Right => 4,
        };
        distance |= match anchor.distance {
            Distance::Seat => 1,
            Distance::Closer => 2,
        };
    }
    if yaw != 7 {
        return Err(Rejection::YawCoverage);
    }
    if distance != 3 {
        return Err(Rejection::DistanceCoverage);
    }
    // The checked 8..=10 bound makes this last anchor present. Pose and
    // distance coverage are marginal, not an invented six-cell cross-product.
    Ok(anchors[anchors.len() - 1].capture)
}

/// One member of the fixed verification triple must independently pass.
pub fn validate_verification(verification: &Verification) -> Result<(), Rejection> {
    gate(verification.gate)?;
    let score = f64::from(verification.score);
    if !score.is_finite() || !(-1.0..=1.0).contains(&score) {
        return Err(Rejection::InvalidScore);
    }
    if score < MIN_SIMILARITY {
        return Err(Rejection::Similarity);
    }
    match verification.competitor {
        Competitor::NoOtherKnown => {}
        Competitor::Unavailable => return Err(Rejection::CompetitorUnavailable),
        Competitor::Best(best) => {
            let best = f64::from(best);
            if !best.is_finite() || !(-1.0..=1.0).contains(&best) {
                return Err(Rejection::InvalidCompetitor);
            }
            if score - best < MIN_MARGIN {
                return Err(Rejection::Margin);
            }
        }
    }
    Ok(())
}

fn gate(value: Gate) -> Result<(), Rejection> {
    match value {
        Gate::ConfirmedFitAlone | Gate::TrialCueFitAlone => Ok(()),
        Gate::Unavailable => Err(Rejection::GateUnavailable),
        Gate::Rejected => Err(Rejection::GateRejected),
    }
}

fn capture(value: Capture) -> Result<(), Rejection> {
    if value.sequence == 0 {
        Err(Rejection::InvalidCapture)
    } else {
        Ok(())
    }
}

fn after(before: Capture, value: Capture) -> Result<(), Rejection> {
    capture(value)?;
    if value.sequence <= before.sequence || value.at_us <= before.at_us {
        Err(Rejection::CaptureOrder)
    } else {
        Ok(())
    }
}

fn print_after(before: Capture, value: Capture) -> Result<(), Rejection> {
    after(before, value)?;
    if value.at_us - before.at_us < PRINT_INTERVAL_US {
        Err(Rejection::PrintSpacing)
    } else {
        Ok(())
    }
}

fn serialize_anchors<S: Serializer>(anchors: &[Anchor], serializer: S) -> Result<S::Ok, S::Error> {
    if anchors.len() > MAX_ANCHORS {
        return Err(serde::ser::Error::custom("more than ten anchors"));
    }
    let mut sequence = serializer.serialize_seq(Some(anchors.len()))?;
    for anchor in anchors {
        sequence.serialize_element(anchor)?;
    }
    sequence.end()
}

fn deserialize_anchors<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Anchor>, D::Error> {
    struct Anchors;
    impl<'de> serde::de::Visitor<'de> for Anchors {
        type Value = Vec<Anchor>;
        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("at most ten anchors")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Self::Value, A::Error> {
            let mut anchors = Vec::with_capacity(MAX_ANCHORS);
            while let Some(anchor) = sequence.next_element::<Anchor>()? {
                if anchors.len() == MAX_ANCHORS {
                    return Err(serde::de::Error::custom("more than ten anchors"));
                }
                anchors.push(anchor);
            }
            Ok(anchors)
        }
    }
    deserializer.deserialize_seq(Anchors)
}

/// The transport must stop reading at this bound before calling the decoder.
pub const MAX_REQUEST_BYTES: usize = 2 * 1024;
pub const MAX_REPLY_BYTES: usize = 16 * 1024;
pub const MAX_NAME_BYTES: usize = 160;
pub const MAX_NAME_CHARS: usize = 40;
pub const MAX_PERSON_ID_BYTES: usize = 32;

/// Bounded transport text, not a canonicalization or identity authority API.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Name(String);

impl Name {
    pub fn new(value: &str) -> Result<Self, WireError> {
        if !valid_name(value) {
            return Err(WireError::Value);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Name(<private>)")
    }
}

fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_NAME_BYTES
        && value.chars().count() <= MAX_NAME_CHARS
        && value.trim() == value
        && !value.chars().any(char::is_control)
}

/// Existing canonical ID only. Reserving a new ID is Eyes' responsibility.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct PersonId(String);

impl PersonId {
    pub fn new(value: &str) -> Result<Self, WireError> {
        if !valid_person_id(value) {
            return Err(WireError::Value);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
    /// The same private target binding used by Eyes' gallery receipts.
    pub fn target_digest(&self) -> [u8; 32] {
        use sha2::{Digest as _, Sha256};
        let mut digest = Sha256::new();
        digest.update(b"lamp-required-face-person-id-v1\0");
        digest.update(self.as_str().as_bytes());
        digest.finalize().into()
    }
}

impl fmt::Debug for PersonId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PersonId(<private>)")
    }
}

fn valid_person_id(value: &str) -> bool {
    value.len() <= MAX_PERSON_ID_BYTES && crate::known::is_person_id(value)
}

fn bounded_text<'de, D: Deserializer<'de>>(
    deserializer: D,
    valid: fn(&str) -> bool,
) -> Result<String, D::Error> {
    struct Text(fn(&str) -> bool);
    impl serde::de::Visitor<'_> for Text {
        type Value = String;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("bounded required-face text")
        }
        fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<String, E> {
            if !(self.0)(value) {
                return Err(E::custom("invalid bounded required-face text"));
            }
            Ok(value.to_owned())
        }
    }
    deserializer.deserialize_str(Text(valid))
}

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        bounded_text(deserializer, valid_name).map(Self)
    }
}

impl<'de> Deserialize<'de> for PersonId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        bounded_text(deserializer, valid_person_id).map(Self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    Existing {
        person: PersonId,
    },
    /// A declined name does not block reservation or fabricate a human name.
    /// Eyes allocates the stable ID once; a name may be supplied later.
    New {
        display_name: Option<Name>,
    },
}

/// Ordered trial cue; this is a prompt to observe, never a liveness verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cue {
    Notice,
    Closer,
    Turn,
}

impl Cue {
    pub fn sequence(self) -> u8 {
        match self {
            Self::Notice => 1,
            Self::Closer => 2,
            Self::Turn => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CueTicket {
    pub binding: Binding,
    pub cue: Cue,
    pub sequence: u8,
}

impl CueTicket {
    pub fn validate(&self) -> Result<(), WireError> {
        self.binding.validate().map_err(|_| WireError::Value)?;
        if self.sequence != self.cue.sequence() {
            return Err(WireError::Value);
        }
        Ok(())
    }
}

/// Trusted actual whole playback, never text generation or a queued utterance.
/// The sender validates its player receipt and supplies the exact controller
/// boot, turn and revision. These fields are correlation, not authentication.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WholePlayback {
    pub voice_boot: BootId,
    pub turn: u64,
    pub revision: u64,
    pub finished_us: u64,
}

/// Fresh local recognition of a stable identity; a missing name stays missing.
/// This is not a speaking-face attribution or confirmation of a live person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnownObservation {
    pub person: PersonId,
    pub display_name: Option<Name>,
    #[serde(deserialize_with = "deserialize_clock_id")]
    pub clock_id: String,
    pub camera_boot: BootId,
    pub camera_epoch: u64,
    pub capture: Capture,
}

fn deserialize_clock_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    bounded_text(deserializer, |value| {
        (1..=64).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

impl WholePlayback {
    pub fn validate(&self) -> Result<(), WireError> {
        if self.turn == 0 || self.revision == 0 || self.finished_us == 0 {
            return Err(WireError::Value);
        }
        Ok(())
    }
}

/// This is a trusted local runtime operation, never model-selected arguments.
/// Reserve must be idempotent for the complete request, including its target.
/// A reservation is not a face save, a new identity, or permission to capture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    State,
    /// Read a complete durable target inventory, not a reservation lookup.
    InspectTarget {
        query: BootId,
        target: [u8; 32],
    },
    Forget {
        person: PersonId,
        authority: Authority,
    },
    Reserve {
        attempt: Attempt,
        authority: Authority,
        recipe: u32,
        target: Target,
    },
    Begin {
        binding: Binding,
    },
    Query {
        binding: Binding,
    },
    Cancel {
        binding: Binding,
    },
    /// Release only the exact retained completed reservation, not its identity.
    Release {
        binding: Binding,
        receipt: BootId,
    },
    CueFinished {
        ticket: CueTicket,
        playback: WholePlayback,
    },
}

impl Request {
    pub fn validate(&self) -> Result<(), WireError> {
        match self {
            Self::State | Self::Forget { .. } => {}
            Self::InspectTarget { target, .. } => {
                if *target == [0; 32] {
                    return Err(WireError::Value);
                }
            }
            Self::Reserve {
                attempt, recipe, ..
            } => {
                if attempt.number == 0 || *recipe != RECIPE_VERSION {
                    return Err(WireError::Value);
                }
            }
            Self::Begin { binding }
            | Self::Query { binding }
            | Self::Cancel { binding }
            | Self::Release { binding, .. } => {
                binding.validate().map_err(|_| WireError::Value)?;
            }
            Self::CueFinished { ticket, playback } => {
                ticket.validate()?;
                playback.validate()?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    /// Begin accepted for later observation; no capture/readiness claim yet.
    AdmissionPending,
    Collecting,
    AwaitingLookBack,
    Verifying,
    CommitPending,
}

/// Fixed reasons contain no names, identifiers, print vectors or raw input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unavailable {
    Disabled,
    Unsupported,
    Authority,
    Quality,
    Confirmation,
    Classification,
    Camera,
    Gallery,
    Storage,
    Busy,
}

/// Verified is meaningful only from the authoritative writer, after durability.
/// Absent is an authoritative exact-binding lookup, never a transport timeout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case", deny_unknown_fields)]
pub enum Reply {
    /// Meaningful only from an authenticated writer and for this exact query.
    TargetState {
        query: BootId,
        target: [u8; 32],
        authority: Authority,
        revision: u64,
        present: bool,
    },
    TargetUnavailable {
        query: BootId,
        reason: Unavailable,
    },
    Authority {
        authority: Authority,
    },
    StateUnavailable {
        reason: Unavailable,
    },
    Forgotten {
        person: PersonId,
        authority: Authority,
    },
    ForgetUnavailable {
        person: PersonId,
        reason: Unavailable,
    },
    Reserved {
        binding: Binding,
    },
    Progress {
        binding: Binding,
        phase: Progress,
        anchors: u8,
        verified: u8,
    },
    Verified {
        receipt: Box<Receipt>,
    },
    Absent {
        binding: Binding,
    },
    Cancelled {
        binding: Binding,
    },
    Released {
        binding: Binding,
        receipt: BootId,
    },
    Unavailable {
        attempt: Attempt,
        reason: Unavailable,
    },
    Conflict {
        attempt: Attempt,
    },
    CueNeeded {
        ticket: CueTicket,
    },
    CueAccepted {
        ticket: CueTicket,
        playback: WholePlayback,
    },
}

impl Reply {
    pub fn validate(&self) -> Result<(), WireError> {
        match self {
            Self::Authority { .. }
            | Self::TargetUnavailable { .. }
            | Self::StateUnavailable { .. }
            | Self::Forgotten { .. }
            | Self::ForgetUnavailable { .. } => {}
            Self::TargetState { target, .. } => {
                if *target == [0; 32] {
                    return Err(WireError::Value);
                }
            }
            Self::Reserved { binding }
            | Self::Absent { binding }
            | Self::Cancelled { binding }
            | Self::Released { binding, .. } => {
                binding.validate().map_err(|_| WireError::Value)?;
            }
            Self::Progress {
                binding,
                phase,
                anchors,
                verified,
            } => {
                binding.validate().map_err(|_| WireError::Value)?;
                let enough = (MIN_ANCHORS..=MAX_ANCHORS).contains(&usize::from(*anchors));
                let valid = match phase {
                    Progress::AdmissionPending => *anchors == 0 && *verified == 0,
                    Progress::Collecting => usize::from(*anchors) <= MAX_ANCHORS && *verified == 0,
                    Progress::AwaitingLookBack => enough && *verified == 0,
                    Progress::Verifying => enough && *verified < 3,
                    Progress::CommitPending => enough && *verified == 3,
                };
                if !valid {
                    return Err(WireError::Value);
                }
            }
            Self::Verified { receipt } => {
                validate(receipt, &receipt.binding).map_err(|_| WireError::Value)?
            }
            Self::Unavailable { attempt, .. } | Self::Conflict { attempt } => {
                if attempt.number == 0 {
                    return Err(WireError::Value);
                }
            }
            Self::CueNeeded { ticket } => ticket.validate()?,
            Self::CueAccepted { ticket, playback } => {
                ticket.validate()?;
                playback.validate()?;
            }
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestFrame {
    required_face_v1: Request,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplyFrame {
    required_face_v1: Reply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireError {
    Size,
    Encoding,
    Value,
}

/// Bound the complete frame before JSON allocation, then validate its values.
pub fn decode_request(bytes: &[u8]) -> Result<Request, WireError> {
    if bytes.is_empty() || bytes.len() > MAX_REQUEST_BYTES {
        return Err(WireError::Size);
    }
    let frame: RequestFrame = serde_json::from_slice(bytes).map_err(|_| WireError::Encoding)?;
    frame.required_face_v1.validate()?;
    Ok(frame.required_face_v1)
}

pub fn encode_request(request: &Request) -> Result<Vec<u8>, WireError> {
    request.validate()?;
    let bytes = serde_json::to_vec(&RequestFrame {
        required_face_v1: request.clone(),
    })
    .map_err(|_| WireError::Encoding)?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(WireError::Size);
    }
    Ok(bytes)
}

pub fn decode_reply(bytes: &[u8]) -> Result<Reply, WireError> {
    if bytes.is_empty() || bytes.len() > MAX_REPLY_BYTES {
        return Err(WireError::Size);
    }
    let frame: ReplyFrame = serde_json::from_slice(bytes).map_err(|_| WireError::Encoding)?;
    frame.required_face_v1.validate()?;
    Ok(frame.required_face_v1)
}

pub fn encode_reply(reply: &Reply) -> Result<Vec<u8>, WireError> {
    reply.validate()?;
    let bytes = serde_json::to_vec(&ReplyFrame {
        required_face_v1: reply.clone(),
    })
    .map_err(|_| WireError::Encoding)?;
    if bytes.len() > MAX_REPLY_BYTES {
        return Err(WireError::Size);
    }
    Ok(bytes)
}

#[cfg(test)]
mod wire_tests {
    use super::*;

    fn binding() -> Binding {
        Binding {
            attempt: Attempt {
                boot: BootId::new([1; 16]).unwrap(),
                number: 2,
            },
            authority: Authority {
                privacy_epoch: 3,
                reset_generation: 4,
            },
            target: [5; 32],
            gallery_revision: 6,
            identity_revision: 7,
            recipe: RECIPE_VERSION,
            verification_bank: None,
        }
    }

    fn reserve(display_name: Option<Name>) -> Request {
        let b = binding();
        Request::Reserve {
            attempt: b.attempt,
            authority: b.authority,
            recipe: RECIPE_VERSION,
            target: Target::New { display_name },
        }
    }

    #[test]
    fn exact_target_inspection_is_a_separate_read_from_reservation_query() {
        let frame = serde_json::json!({"required_face_v1": {
            "operation": "inspect_target",
            "query": binding().attempt.boot,
            "target": binding().target,
        }});
        assert!(decode_request(&serde_json::to_vec(&frame).unwrap()).is_ok());
    }

    #[test]
    fn target_inspection_frames_are_strict_and_zero_revision_is_valid() {
        let b = binding();
        let request = Request::InspectTarget {
            query: b.attempt.boot,
            target: b.target,
        };
        let request_bytes = encode_request(&request).unwrap();
        assert_eq!(decode_request(&request_bytes).unwrap(), request);
        assert_eq!(
            encode_request(&Request::InspectTarget {
                query: b.attempt.boot,
                target: [0; 32]
            }),
            Err(WireError::Value)
        );
        for present in [true, false] {
            let reply = Reply::TargetState {
                query: b.attempt.boot,
                target: b.target,
                authority: b.authority,
                revision: 0,
                present,
            };
            let bytes = encode_reply(&reply).unwrap();
            assert_eq!(decode_reply(&bytes).unwrap(), reply);
            let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            value["required_face_v1"]["name"] = "Generated Person".into();
            assert_eq!(
                decode_reply(&serde_json::to_vec(&value).unwrap()),
                Err(WireError::Encoding)
            );
            assert!(decode_reply(&bytes[..bytes.len() - 1]).is_err());
        }
        assert_eq!(
            encode_reply(&Reply::TargetState {
                query: b.attempt.boot,
                target: [0; 32],
                authority: b.authority,
                revision: 1,
                present: false
            }),
            Err(WireError::Value)
        );
        let unavailable = Reply::TargetUnavailable {
            query: b.attempt.boot,
            reason: Unavailable::Storage,
        };
        assert_eq!(
            decode_reply(&encode_reply(&unavailable).unwrap()).unwrap(),
            unavailable
        );
        let mut value: serde_json::Value = serde_json::from_slice(&request_bytes).unwrap();
        value["required_face_v1"]["present"] = false.into();
        assert_eq!(
            decode_request(&serde_json::to_vec(&value).unwrap()),
            Err(WireError::Encoding)
        );
        assert_eq!(
            decode_reply(&vec![b' '; MAX_REPLY_BYTES + 1]),
            Err(WireError::Size)
        );
    }

    #[test]
    fn anonymous_and_named_reservations_do_not_allocate_client_ids() {
        for request in [
            reserve(None),
            reserve(Some(Name::new("Generated Person").unwrap())),
            Request::Reserve {
                attempt: binding().attempt,
                authority: binding().authority,
                recipe: RECIPE_VERSION,
                target: Target::Existing {
                    person: PersonId::new("p-0123456789abcdef").unwrap(),
                },
            },
        ] {
            let encoded = encode_request(&request).unwrap();
            assert_eq!(decode_request(&encoded).unwrap(), request);
        }
        let value: serde_json::Value =
            serde_json::from_slice(&encode_request(&reserve(None)).unwrap()).unwrap();
        assert!(value["required_face_v1"]["target"]["display_name"].is_null());
        assert!(value["required_face_v1"]["target"].get("person").is_none());
    }

    #[test]
    fn operations_are_distinct_and_exact_binding_is_preserved() {
        let b = binding();
        for request in [
            Request::Begin { binding: b },
            Request::Query { binding: b },
            Request::Cancel { binding: b },
            Request::Release {
                binding: b,
                receipt: BootId::new([9; 16]).unwrap(),
            },
        ] {
            assert_eq!(
                decode_request(&encode_request(&request).unwrap()).unwrap(),
                request
            );
        }
        assert_eq!(
            decode_request(br#"{"remember":"Generated Person"}"#),
            Err(WireError::Encoding)
        );
        let reply = Reply::Reserved { binding: b };
        assert_eq!(decode_reply(&encode_reply(&reply).unwrap()).unwrap(), reply);
        let released = Reply::Released {
            binding: b,
            receipt: BootId::new([9; 16]).unwrap(),
        };
        assert_eq!(
            decode_reply(&encode_reply(&released).unwrap()).unwrap(),
            released
        );
        let mut supplied: serde_json::Value =
            serde_json::from_slice(&encode_request(&reserve(None)).unwrap()).unwrap();
        supplied["required_face_v1"]["verification_bank"] = serde_json::json!(vec![23; 32]);
        assert_eq!(
            decode_request(&serde_json::to_vec(&supplied).unwrap()),
            Err(WireError::Encoding)
        );
    }

    #[test]
    fn frames_names_ids_and_versions_are_bounded_before_admission() {
        assert_eq!(
            decode_request(&vec![b' '; MAX_REQUEST_BYTES + 1]),
            Err(WireError::Size)
        );
        assert_eq!(
            decode_reply(&vec![b' '; MAX_REPLY_BYTES + 1]),
            Err(WireError::Size)
        );
        assert_eq!(decode_request(&[]), Err(WireError::Size));
        for name in [
            "".to_owned(),
            " ".to_owned(),
            "x".repeat(41),
            "é".repeat(81),
            "a\nb".to_owned(),
        ] {
            assert_eq!(Name::new(&name), Err(WireError::Value));
            let bytes = serde_json::to_vec(&serde_json::json!({"required_face_v1":{
                "operation":"reserve", "attempt":binding().attempt, "authority":binding().authority,
                "recipe":1,"target":{"kind":"new","display_name":name}}}))
            .unwrap();
            assert!(decode_request(&bytes).is_err());
        }
        assert!(Name::new(&"界".repeat(40)).is_ok());
        for id in [
            "",
            "someone",
            "p-0123456789ABCDEF",
            "p-0123456789abcdef-1234",
        ] {
            assert!(PersonId::new(id).is_err());
        }
        let bytes = encode_request(&reserve(None)).unwrap();
        let text = String::from_utf8(bytes)
            .unwrap()
            .replace("required_face_v1", "required_face_v2");
        assert_eq!(decode_request(text.as_bytes()), Err(WireError::Encoding));
    }

    #[test]
    fn unknown_fields_zero_attempts_and_wrong_recipe_are_refused() {
        let original: serde_json::Value =
            serde_json::from_slice(&encode_request(&reserve(None)).unwrap()).unwrap();
        for pointer in [
            "",
            "/required_face_v1",
            "/required_face_v1/target",
            "/required_face_v1/attempt",
            "/required_face_v1/authority",
        ] {
            let mut value = original.clone();
            value
                .pointer_mut(pointer)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .insert("unexpected".into(), true.into());
            assert!(decode_request(&serde_json::to_vec(&value).unwrap()).is_err());
        }
        for (pointer, value) in [
            ("/required_face_v1/recipe", 2),
            ("/required_face_v1/attempt/number", 0),
        ] {
            let mut invalid = original.clone();
            *invalid.pointer_mut(pointer).unwrap() = value.into();
            assert_eq!(
                decode_request(&serde_json::to_vec(&invalid).unwrap()),
                Err(WireError::Value)
            );
        }
        let duplicate = String::from_utf8(encode_request(&reserve(None)).unwrap())
            .unwrap()
            .replace("\"recipe\":1", "\"recipe\":1,\"recipe\":1");
        assert_eq!(
            decode_request(duplicate.as_bytes()),
            Err(WireError::Encoding)
        );
    }

    #[test]
    fn unavailable_and_absent_are_distinct_and_progress_cannot_be_completion() {
        let b = binding();
        for reply in [
            Reply::Absent { binding: b },
            Reply::Cancelled { binding: b },
            Reply::Unavailable {
                attempt: b.attempt,
                reason: Unavailable::Confirmation,
            },
            Reply::Conflict { attempt: b.attempt },
            Reply::Progress {
                binding: b,
                phase: Progress::CommitPending,
                anchors: 9,
                verified: 3,
            },
        ] {
            assert_eq!(decode_reply(&encode_reply(&reply).unwrap()).unwrap(), reply);
        }
        for (phase, anchors, verified) in [
            (Progress::Collecting, 11, 0),
            (Progress::AwaitingLookBack, 7, 0),
            (Progress::Verifying, 8, 3),
            (Progress::CommitPending, 8, 2),
        ] {
            assert_eq!(
                encode_reply(&Reply::Progress {
                    binding: b,
                    phase,
                    anchors,
                    verified
                }),
                Err(WireError::Value)
            );
        }
        assert_eq!(
            decode_reply(br#"{"required_face_v1":{"result":"timeout"}}"#),
            Err(WireError::Encoding)
        );
    }

    #[test]
    fn only_three_approved_cue_tokens_roundtrip_with_exact_whole_receipts() {
        for cue in [Cue::Notice, Cue::Closer, Cue::Turn] {
            let ticket = CueTicket {
                binding: binding(),
                cue,
                sequence: cue.sequence(),
            };
            let playback = WholePlayback {
                voice_boot: BootId::new([9; 16]).unwrap(),
                turn: 1,
                revision: 2,
                finished_us: 3,
            };
            let request = Request::CueFinished { ticket, playback };
            assert_eq!(
                decode_request(&encode_request(&request).unwrap()).unwrap(),
                request
            );
            for reply in [
                Reply::CueNeeded { ticket },
                Reply::CueAccepted { ticket, playback },
            ] {
                assert_eq!(decode_reply(&encode_reply(&reply).unwrap()).unwrap(), reply);
            }
            let mut wrong = ticket;
            wrong.sequence = 0;
            assert_eq!(
                encode_request(&Request::CueFinished {
                    ticket: wrong,
                    playback
                }),
                Err(WireError::Value)
            );
            let wrong = WholePlayback {
                turn: 0,
                ..playback
            };
            assert_eq!(
                encode_request(&Request::CueFinished {
                    ticket,
                    playback: wrong
                }),
                Err(WireError::Value)
            );
        }
        for invented in ["left", "right", "look_away", "look_back"] {
            assert!(serde_json::from_value::<Cue>(serde_json::json!(invented)).is_err());
        }
    }

    #[test]
    fn authority_and_explicit_identity_erase_do_not_invent_attempts_or_names() {
        let person = PersonId::new("p-0123456789abcdef").unwrap();
        let authority = binding().authority;
        for request in [
            Request::State,
            Request::Forget {
                person: person.clone(),
                authority,
            },
        ] {
            assert_eq!(
                decode_request(&encode_request(&request).unwrap()).unwrap(),
                request
            );
        }
        for reply in [
            Reply::Authority { authority },
            Reply::StateUnavailable {
                reason: Unavailable::Storage,
            },
            Reply::Forgotten {
                person: person.clone(),
                authority,
            },
            Reply::ForgetUnavailable {
                person,
                reason: Unavailable::Unsupported,
            },
        ] {
            assert_eq!(decode_reply(&encode_reply(&reply).unwrap()).unwrap(), reply);
        }
    }

    #[test]
    fn known_observation_has_bounded_real_clock_namespace_and_optional_name() {
        let known = KnownObservation {
            person: PersonId::new("p-0123456789abcdef").unwrap(),
            display_name: None,
            clock_id: "generated-clock-1".into(),
            camera_boot: BootId::new([7; 16]).unwrap(),
            camera_epoch: 2,
            capture: Capture {
                sequence: 1,
                at_us: 5,
            },
        };
        let value = serde_json::to_value(&known).unwrap();
        assert_eq!(
            serde_json::from_value::<KnownObservation>(value.clone()).unwrap(),
            known
        );
        for clock in ["".to_owned(), "x".repeat(65), "../clock".into()] {
            let mut changed = value.clone();
            changed["clock_id"] = clock.into();
            assert!(serde_json::from_value::<KnownObservation>(changed).is_err());
        }
        let mut changed = value;
        changed["extra"] = true.into();
        assert!(serde_json::from_value::<KnownObservation>(changed).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boot(byte: u8) -> BootId {
        BootId::new([byte; 16]).unwrap()
    }

    fn fixture(count: usize) -> Receipt {
        let binding = Binding {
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
        };
        let anchors: Vec<_> = (0..count)
            .map(|i| Anchor {
                capture: Capture {
                    sequence: i as u64 + 1,
                    at_us: i as u64 * PRINT_INTERVAL_US,
                },
                yaw: [Yaw::Front, Yaw::Left, Yaw::Right][i % 3],
                // Only one closer pose: a valid proof need not cover all six cells.
                distance: if i + 1 == count {
                    Distance::Closer
                } else {
                    Distance::Seat
                },
                gate: Gate::ConfirmedFitAlone,
            })
            .collect();
        let last = anchors.last().unwrap().capture;
        Receipt {
            binding,
            receipt_id: boot(7),
            committed_revision: 6,
            committed_identity_revision: 7,
            durably_committed: true,
            proof: Proof {
                binding,
                camera_boot: boot(8),
                camera_epoch: 9,
                anchor_set: [10; 32],
                anchors,
                look_away: Capture {
                    sequence: last.sequence + 1,
                    at_us: last.at_us + 1,
                },
                look_back: Capture {
                    sequence: last.sequence + 2,
                    at_us: last.at_us + 2,
                },
                verification: std::array::from_fn(|i| Verification {
                    capture: Capture {
                        sequence: last.sequence + 3 + i as u64,
                        at_us: last.at_us + (i as u64 + 1) * PRINT_INTERVAL_US,
                    },
                    score: 0.75,
                    competitor: Competitor::Best(0.5),
                    gate: Gate::ConfirmedFitAlone,
                }),
            },
        }
    }

    fn check(receipt: &Receipt) -> Result<(), Rejection> {
        validate(receipt, &fixture(8).binding)
    }

    #[test]
    fn eight_nine_and_ten_anchors_cover_margins_without_all_six_cells() {
        for count in 8..=10 {
            let receipt = fixture(count);
            assert_eq!(check(&receipt), Ok(()));
            assert_eq!(
                receipt
                    .proof
                    .anchors
                    .iter()
                    .filter(|a| a.distance == Distance::Closer)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn similarity_and_promoted_margin_boundaries_are_inclusive_without_epsilon() {
        let mut receipt = fixture(8);
        receipt.proof.verification[0].score = 0.5;
        receipt.proof.verification[0].competitor = Competitor::Best(0.35);
        assert!(f64::from(0.5f32) - f64::from(0.35f32) >= 0.15);
        assert_eq!(check(&receipt), Ok(()));
        receipt.proof.verification[0].competitor =
            Competitor::Best(f32::from_bits(0.35f32.to_bits() + 1));
        assert_eq!(check(&receipt), Err(Rejection::Margin));
        receipt.proof.verification[0].competitor = Competitor::NoOtherKnown;
        receipt.proof.verification[0].score = f32::from_bits(0.5f32.to_bits() - 1);
        assert_eq!(check(&receipt), Err(Rejection::Similarity));
        receipt.proof.verification[0].score = 0.65;
        receipt.proof.verification[0].competitor = Competitor::Best(0.5);
        assert_eq!(check(&receipt), Err(Rejection::Margin));
        receipt.proof.verification[0].score = f32::from_bits(0.65f32.to_bits() + 1);
        assert_eq!(check(&receipt), Ok(()));
    }

    #[test]
    fn each_member_must_pass_without_averaging_or_best_three_selection() {
        for i in 0..3 {
            let mut receipt = fixture(8);
            receipt.proof.verification[i].score = 0.49;
            assert_eq!(check(&receipt), Err(Rejection::Similarity));
            receipt.proof.verification[i].score = 0.6;
            assert_eq!(check(&receipt), Err(Rejection::Margin));
        }
    }

    #[test]
    fn no_other_known_is_not_an_unavailable_or_fabricated_comparator() {
        let mut receipt = fixture(8);
        for observation in &mut receipt.proof.verification {
            observation.score = 0.5;
            observation.competitor = Competitor::NoOtherKnown;
        }
        assert_eq!(check(&receipt), Ok(()));
        receipt.proof.verification[1].competitor = Competitor::Unavailable;
        assert_eq!(check(&receipt), Err(Rejection::CompetitorUnavailable));
        receipt.proof.verification[1].competitor = Competitor::Best(1.0);
        assert_eq!(check(&receipt), Err(Rejection::Margin));
    }

    #[test]
    fn scores_and_competitors_must_be_finite_in_the_unit_interval() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0001, -1.0001] {
            let mut receipt = fixture(8);
            receipt.proof.verification[1].score = value;
            assert_eq!(check(&receipt), Err(Rejection::InvalidScore));
            receipt.proof.verification[1].score = 0.75;
            receipt.proof.verification[1].competitor = Competitor::Best(value);
            assert_eq!(check(&receipt), Err(Rejection::InvalidCompetitor));
        }
        let mut receipt = fixture(8);
        receipt.proof.verification[0].score = 1.0;
        receipt.proof.verification[0].competitor = Competitor::Best(-1.0);
        assert_eq!(check(&receipt), Ok(()));
        receipt.proof.verification[0].score = -1.0;
        assert_eq!(check(&receipt), Err(Rejection::Similarity));
    }

    #[test]
    fn anchors_are_bounded_and_need_an_anchor_set_and_marginal_coverage() {
        for count in [7, 11] {
            assert_eq!(check(&fixture(count)), Err(Rejection::AnchorCount));
        }
        let mut receipt = fixture(8);
        receipt.proof.anchors.clear();
        assert_eq!(check(&receipt), Err(Rejection::AnchorCount));
        receipt = fixture(8);
        receipt.proof.anchor_set = [0; 32];
        assert_eq!(check(&receipt), Err(Rejection::EmptyAnchorSet));
        for absent in [Yaw::Front, Yaw::Left, Yaw::Right] {
            receipt = fixture(8);
            for a in &mut receipt.proof.anchors {
                if a.yaw == absent {
                    a.yaw = if absent == Yaw::Front {
                        Yaw::Left
                    } else {
                        Yaw::Front
                    };
                }
            }
            assert_eq!(check(&receipt), Err(Rejection::YawCoverage));
        }
        for distance in [Distance::Seat, Distance::Closer] {
            receipt = fixture(8);
            for a in &mut receipt.proof.anchors {
                a.distance = distance;
            }
            assert_eq!(check(&receipt), Err(Rejection::DistanceCoverage));
        }
    }

    #[test]
    fn every_anchor_and_verification_needs_confirmed_fit_alone() {
        for (gate, rejection) in [
            (Gate::Unavailable, Rejection::GateUnavailable),
            (Gate::Rejected, Rejection::GateRejected),
        ] {
            for i in 0..8 {
                let mut receipt = fixture(8);
                receipt.proof.anchors[i].gate = gate;
                assert_eq!(check(&receipt), Err(rejection));
            }
            for i in 0..3 {
                let mut receipt = fixture(8);
                receipt.proof.verification[i].gate = gate;
                assert_eq!(check(&receipt), Err(rejection));
            }
        }
    }

    #[test]
    fn captures_have_nonzero_sequences_and_strict_sequence_and_time_order() {
        for i in 0..8 {
            let mut receipt = fixture(8);
            receipt.proof.anchors[i].capture.sequence = 0;
            assert_eq!(check(&receipt), Err(Rejection::InvalidCapture));
        }
        for i in 0..3 {
            let mut receipt = fixture(8);
            receipt.proof.verification[i].capture.sequence = 0;
            assert_eq!(check(&receipt), Err(Rejection::InvalidCapture));
        }
        for is_back in [false, true] {
            let mut receipt = fixture(8);
            if is_back {
                receipt.proof.look_back.sequence = 0;
            } else {
                receipt.proof.look_away.sequence = 0;
            }
            assert_eq!(check(&receipt), Err(Rejection::InvalidCapture));
        }
        for change_time in [false, true] {
            let mut receipt = fixture(8);
            if change_time {
                receipt.proof.anchors[1].capture.at_us = 0;
            } else {
                receipt.proof.anchors[1].capture.sequence = 1;
            }
            assert_eq!(check(&receipt), Err(Rejection::CaptureOrder));
            receipt = fixture(8);
            receipt.proof.verification.swap(0, 1);
            assert_eq!(check(&receipt), Err(Rejection::CaptureOrder));
        }
    }

    #[test]
    fn glance_must_be_after_anchors_and_before_every_verification() {
        let original = fixture(8);
        let mut receipt = original.clone();
        receipt.proof.look_away = receipt.proof.anchors[7].capture;
        assert_eq!(check(&receipt), Err(Rejection::CaptureOrder));
        receipt = original.clone();
        receipt.proof.look_back = receipt.proof.look_away;
        assert_eq!(check(&receipt), Err(Rejection::CaptureOrder));
        receipt = original.clone();
        receipt.proof.verification[0].capture = receipt.proof.look_back;
        assert_eq!(check(&receipt), Err(Rejection::CaptureOrder));
        for i in 0..3 {
            receipt = original.clone();
            receipt.proof.verification[i].capture = receipt.proof.anchors[0].capture;
            assert_eq!(check(&receipt), Err(Rejection::CaptureOrder));
        }
        receipt = original.clone();
        receipt.proof.verification[1].capture = receipt.proof.verification[0].capture;
        assert_eq!(check(&receipt), Err(Rejection::CaptureOrder));
    }

    #[test]
    fn print_spacing_includes_last_anchor_to_first_verification() {
        let mut receipt = fixture(8);
        assert_eq!(check(&receipt), Ok(())); // All print gaps are exactly 500,000 us.
        receipt.proof.anchors[1].capture.at_us -= 1;
        assert_eq!(check(&receipt), Err(Rejection::PrintSpacing));
        for i in 0..3 {
            receipt = fixture(8);
            receipt.proof.verification[i].capture.at_us -= 1;
            assert_eq!(check(&receipt), Err(Rejection::PrintSpacing));
        }
        receipt = fixture(8);
        receipt.proof.look_away.at_us = u64::MAX;
        assert_eq!(check(&receipt), Err(Rejection::CaptureOrder));
    }

    #[test]
    fn every_binding_field_must_match_receipt_proof_and_expected() {
        let original = fixture(8);
        let b = original.binding;
        let changed = [
            Binding {
                attempt: Attempt {
                    number: 2,
                    ..b.attempt
                },
                ..b
            },
            Binding {
                attempt: Attempt {
                    boot: boot(11),
                    ..b.attempt
                },
                ..b
            },
            Binding {
                authority: Authority {
                    privacy_epoch: 12,
                    ..b.authority
                },
                ..b
            },
            Binding {
                authority: Authority {
                    reset_generation: 13,
                    ..b.authority
                },
                ..b
            },
            Binding {
                target: [14; 32],
                ..b
            },
            Binding {
                gallery_revision: 15,
                ..b
            },
            Binding {
                identity_revision: 16,
                ..b
            },
            Binding { recipe: 2, ..b },
        ];
        for binding in changed {
            let mut receipt = original.clone();
            receipt.binding = binding;
            assert_eq!(check(&receipt), Err(Rejection::BindingMismatch));
            receipt = original.clone();
            receipt.proof.binding = binding;
            assert_eq!(check(&receipt), Err(Rejection::BindingMismatch));
        }
        let mut expected = b;
        expected.attempt.number = 0;
        assert_eq!(expected.validate(), Err(Rejection::InvalidAttempt));
        assert_eq!(
            validate(&original, &expected),
            Err(Rejection::InvalidAttempt)
        );
        expected = b;
        expected.target = [0; 32];
        assert_eq!(expected.validate(), Err(Rejection::InvalidTarget));
        expected = b;
        expected.recipe = 0;
        assert_eq!(expected.validate(), Err(Rejection::UnsupportedRecipe));
    }

    #[test]
    fn committed_revisions_are_durable_exact_successors_without_wraparound() {
        let mut receipt = fixture(8);
        receipt.durably_committed = false;
        assert_eq!(check(&receipt), Err(Rejection::NotDurable));
        for revision in [0, 5, 7, u64::MAX] {
            receipt = fixture(8);
            receipt.committed_revision = revision;
            assert_eq!(check(&receipt), Err(Rejection::RevisionMismatch));
        }
        for revision in [0, 6, 8, u64::MAX] {
            receipt = fixture(8);
            receipt.committed_identity_revision = revision;
            assert_eq!(check(&receipt), Err(Rejection::RevisionMismatch));
        }
        for gallery in [false, true] {
            receipt = fixture(8);
            if gallery {
                receipt.binding.gallery_revision = u64::MAX;
            } else {
                receipt.binding.identity_revision = u64::MAX;
            }
            receipt.proof.binding = receipt.binding;
            assert_eq!(
                validate(&receipt, &receipt.binding),
                Err(Rejection::RevisionOverflow)
            );
        }
        receipt = fixture(8);
        receipt.binding.gallery_revision = u64::MAX - 1;
        receipt.binding.identity_revision = u64::MAX - 1;
        receipt.proof.binding = receipt.binding;
        receipt.committed_revision = u64::MAX;
        receipt.committed_identity_revision = u64::MAX;
        assert_eq!(validate(&receipt, &receipt.binding), Ok(()));
    }

    #[test]
    fn authoritative_verification_bank_requires_unchanged_identity_revision() {
        let mut receipt = fixture(8);
        let mut binding = receipt.binding;
        binding.verification_bank = Some([23; 32]);
        receipt.binding = binding;
        receipt.proof.binding = binding;
        receipt.committed_identity_revision = binding.identity_revision;
        assert_eq!(validate(&receipt, &binding), Ok(()));
        receipt.committed_identity_revision += 1;
        assert_eq!(
            validate(&receipt, &binding),
            Err(Rejection::RevisionMismatch)
        );
        binding.verification_bank = Some([0; 32]);
        assert_eq!(binding.validate(), Err(Rejection::InvalidVerificationBank));
        binding.verification_bank = Some([23; 32]);
        binding.identity_revision = 0;
        assert_eq!(binding.validate(), Ok(()));
        assert_eq!(binding.committed_identity_revision(), Ok(0));
        receipt.binding = binding;
        receipt.proof.binding = binding;
        receipt.committed_identity_revision = 0;
        assert_eq!(validate(&receipt, &binding), Ok(()));
        receipt.committed_identity_revision = 1;
        assert_eq!(
            validate(&receipt, &binding),
            Err(Rejection::RevisionMismatch)
        );

        let reply = Reply::Reserved { binding };
        let bytes = encode_reply(&reply).unwrap();
        assert_eq!(decode_reply(&bytes), Ok(reply));
        binding.verification_bank = Some([0; 32]);
        assert_eq!(binding.validate(), Err(Rejection::InvalidVerificationBank));
        binding.verification_bank = None;
        assert_eq!(binding.committed_identity_revision(), Ok(1));
    }

    #[test]
    fn rejection_codes_are_fixed_snake_case_metadata() {
        for (reason, text) in [
            (Rejection::BindingMismatch, "binding_mismatch"),
            (Rejection::NotDurable, "not_durable"),
            (Rejection::CompetitorUnavailable, "competitor_unavailable"),
        ] {
            let value = serde_json::to_value(reason).unwrap();
            assert_eq!(value, serde_json::json!(text));
            assert_eq!(serde_json::from_value::<Rejection>(value).unwrap(), reason);
        }
        assert!(serde_json::from_value::<Rejection>(serde_json::json!("Unsupported")).is_err());
    }

    #[test]
    fn serde_round_trip_is_bounded_and_the_triple_has_exactly_three_members() {
        for count in 8..=10 {
            let receipt = fixture(count);
            let bytes = serde_json::to_vec(&receipt).unwrap();
            assert!(bytes.len() < 16 * 1024);
            assert_eq!(serde_json::from_slice::<Receipt>(&bytes).unwrap(), receipt);
        }
        assert!(serde_json::to_vec(&fixture(11)).is_err());
        let mut value = serde_json::to_value(fixture(10)).unwrap();
        let anchor = value["proof"]["anchors"][0].clone();
        value["proof"]["anchors"]
            .as_array_mut()
            .unwrap()
            .push(anchor);
        assert!(serde_json::from_value::<Receipt>(value).is_err());
        for count in [2, 4] {
            let mut value = serde_json::to_value(fixture(8)).unwrap();
            let entries = value["proof"]["verification"].as_array_mut().unwrap();
            let example = entries[0].clone();
            entries.resize(count, example);
            assert!(serde_json::from_value::<Receipt>(value).is_err());
        }
    }

    #[test]
    fn serde_rejects_unknown_fields_enums_and_zero_boot_ids() {
        let value = serde_json::to_value(fixture(8)).unwrap();
        for pointer in [
            "",
            "/binding",
            "/binding/attempt",
            "/binding/authority",
            "/proof",
            "/proof/binding",
            "/proof/anchors/0",
            "/proof/anchors/0/capture",
            "/proof/look_away",
            "/proof/look_back",
            "/proof/verification/0",
            "/proof/verification/0/capture",
        ] {
            let mut unknown = value.clone();
            unknown
                .pointer_mut(pointer)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .insert("unsupported".into(), serde_json::json!(true));
            assert!(
                serde_json::from_value::<Receipt>(unknown).is_err(),
                "{pointer}"
            );
        }
        for pointer in [
            "/proof/anchors/0/yaw",
            "/proof/anchors/0/distance",
            "/proof/anchors/0/gate",
            "/proof/verification/0/competitor",
        ] {
            let mut unknown = value.clone();
            *unknown.pointer_mut(pointer).unwrap() = serde_json::json!("Unsupported");
            assert!(serde_json::from_value::<Receipt>(unknown).is_err());
        }
        for pointer in ["/binding/attempt/boot", "/receipt_id", "/proof/camera_boot"] {
            let mut invalid = value.clone();
            *invalid.pointer_mut(pointer).unwrap() = serde_json::to_value([0u8; 16]).unwrap();
            assert!(serde_json::from_value::<Receipt>(invalid).is_err());
        }
    }

    #[test]
    fn trial_cues_remain_distinct_and_require_the_complete_recipe() {
        let mut receipt = fixture(8);
        for anchor in &mut receipt.proof.anchors {
            anchor.gate = Gate::TrialCueFitAlone;
        }
        for verification in &mut receipt.proof.verification {
            verification.gate = Gate::TrialCueFitAlone;
        }
        assert_ne!(Gate::TrialCueFitAlone, Gate::ConfirmedFitAlone);
        assert_eq!(check(&receipt), Ok(()));
        let encoded = encode_reply(&Reply::Verified {
            receipt: Box::new(receipt.clone()),
        })
        .unwrap();
        assert!(
            String::from_utf8(encoded.clone())
                .unwrap()
                .contains("TrialCueFitAlone")
        );
        assert_eq!(
            decode_reply(&encoded).unwrap(),
            Reply::Verified {
                receipt: Box::new(receipt.clone()),
            }
        );
        let mut incomplete = receipt.clone();
        for anchor in &mut incomplete.proof.anchors {
            anchor.yaw = Yaw::Front;
        }
        assert_eq!(check(&incomplete), Err(Rejection::YawCoverage));
        incomplete = receipt.clone();
        for anchor in &mut incomplete.proof.anchors {
            anchor.distance = Distance::Seat;
        }
        assert_eq!(check(&incomplete), Err(Rejection::DistanceCoverage));
        incomplete = receipt.clone();
        incomplete.proof.look_back = incomplete.proof.look_away;
        assert_eq!(check(&incomplete), Err(Rejection::CaptureOrder));
        incomplete = receipt;
        incomplete.proof.verification[2].gate = Gate::Unavailable;
        assert_eq!(check(&incomplete), Err(Rejection::GateUnavailable));
    }

    #[test]
    fn staged_evidence_and_progress_never_serialize_as_a_durable_success() {
        let mut receipt = fixture(10);
        receipt.durably_committed = false;
        assert_eq!(validate_proof(&receipt.proof, &receipt.binding), Ok(()));
        assert_eq!(check(&receipt), Err(Rejection::NotDurable));
        assert_eq!(
            encode_reply(&Reply::Verified {
                receipt: Box::new(receipt),
            }),
            Err(WireError::Value)
        );
        let good = fixture(10);
        let reply = Reply::Verified {
            receipt: Box::new(good),
        };
        assert_eq!(decode_reply(&encode_reply(&reply).unwrap()).unwrap(), reply);
    }
}
