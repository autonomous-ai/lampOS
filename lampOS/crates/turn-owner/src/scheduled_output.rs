//! A finite, explicitly requested reminder's speaker-only authority.
//!
//! This is separate from [`crate::Snapshot`], capture, normal speech and the
//! sleep name listener. The trusted supervisor verifies schedule provenance,
//! independent inhibitors and a fresh confirmed-closed physical observation
//! before issuing it. Neither the digest nor a stored schedule is authority.
//! Transport authentication and the sole speaker writer remain the caller's
//! responsibility. Renewals retain the exact delivery/content binding.
use crate::{BootId, Error, MAX_AUTHORITY_LEASE_US, MAX_OUTPUT_LEASE_US, MonoTime};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;

/// Physical evidence expires after 50 ms, even when a slower caller renews it.
pub const SCHEDULED_SOURCE_FRESHNESS_US: u64 = 50_000;
/// At 24 kHz mono: at most 21 seconds, including the tone and complete line.
pub const MAX_SCHEDULED_FRAMES: u64 = 24_000 * 21;

/// One finite delivery attempt in a controller incarnation, never a normal turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledOutputId {
    boot: BootId,
    sequence: NonZeroU64,
}

impl ScheduledOutputId {
    pub fn new(boot: BootId, sequence: u64) -> Result<Self, Error> {
        Ok(Self {
            boot,
            sequence: NonZeroU64::new(sequence).ok_or(Error::MalformedState)?,
        })
    }

    pub fn boot(self) -> BootId {
        self.boot
    }

    pub fn sequence(self) -> u64 {
        self.sequence.get()
    }
}

/// SHA256 of the exact delivery token and rendered PCM, plus its finite length.
/// The trusted renderer defines a canonical encoding and hashes before playback;
/// the boundary compares this entire immutable tag on every submitted chunk.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "ManifestWire", into = "ManifestWire")]
pub struct ScheduledManifest {
    digest: [u8; 32],
    total_frames: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestWire {
    digest: [u8; 32],
    total_frames: u64,
}

impl ScheduledManifest {
    pub fn new(digest: [u8; 32], total_frames: u64) -> Result<Self, Error> {
        if total_frames == 0 || total_frames > MAX_SCHEDULED_FRAMES {
            return Err(Error::MalformedState);
        }
        Ok(Self {
            digest,
            total_frames,
        })
    }

    pub fn digest(self) -> [u8; 32] {
        self.digest
    }

    pub fn total_frames(self) -> u64 {
        self.total_frames
    }

    fn validate(self) -> Result<(), Error> {
        Self::new(self.digest, self.total_frames).map(|_| ())
    }
}

impl TryFrom<ManifestWire> for ScheduledManifest {
    type Error = Error;

    fn try_from(value: ManifestWire) -> Result<Self, Self::Error> {
        Self::new(value.digest, value.total_frames)
    }
}

impl From<ScheduledManifest> for ManifestWire {
    fn from(value: ScheduledManifest) -> Self {
        Self {
            digest: value.digest,
            total_frames: value.total_frames,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    id: ScheduledOutputId,
    manifest: ScheduledManifest,
}

/// A short speaker-only lease, or explicit revocation (`granted() == false`).
/// Private fields cannot be assembled into a normal output/capture permit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledOutputGrant {
    boot: BootId,
    worker_boot: BootId,
    revision: NonZeroU64,
    issued_at: MonoTime,
    observed_at: MonoTime,
    expires_at: MonoTime,
    binding: Option<Binding>,
}

impl ScheduledOutputGrant {
    pub fn boot(self) -> BootId {
        self.boot
    }
    pub fn worker_boot(self) -> BootId {
        self.worker_boot
    }
    pub fn revision(self) -> u64 {
        self.revision.get()
    }
    pub fn issued_at(self) -> MonoTime {
        self.issued_at
    }
    pub fn observed_at(self) -> MonoTime {
        self.observed_at
    }
    pub fn expires_at(self) -> MonoTime {
        self.expires_at
    }
    pub fn granted(self) -> bool {
        self.binding.is_some()
    }
    pub fn id(self) -> Option<ScheduledOutputId> {
        self.binding.map(|binding| binding.id)
    }
    pub fn manifest(self) -> Option<ScheduledManifest> {
        self.binding.map(|binding| binding.manifest)
    }

    fn validate(self) -> Result<(), Error> {
        if let Some(binding) = self.binding {
            binding.manifest.validate()?;
            if binding.id.boot != self.boot {
                return Err(Error::WrongBoot);
            }
            if self.observed_at > self.issued_at {
                return Err(Error::FutureObservation);
            }
            let source_end = self
                .observed_at
                .checked_add(SCHEDULED_SOURCE_FRESHNESS_US)
                .ok_or(Error::InvalidLease)?;
            if self.expires_at <= self.issued_at
                || self.expires_at > source_end
                || self
                    .expires_at
                    .elapsed_since(self.issued_at)
                    .is_none_or(|lease| {
                        lease > MAX_AUTHORITY_LEASE_US || lease > MAX_OUTPUT_LEASE_US
                    })
            {
                return Err(Error::InvalidLease);
            }
        } else if self.expires_at != self.issued_at || self.observed_at != self.issued_at {
            return Err(Error::MalformedState);
        }
        Ok(())
    }
}

/// One supervisor's monotonic issuer, bound to one output-worker incarnation.
/// This owns no microphone permission and cannot modify a [`crate::Controller`].
#[derive(Debug)]
pub struct ScheduledOutputIssuer {
    boot: BootId,
    worker_boot: BootId,
    revision: u64,
    sequence: u64,
    last_now: Option<MonoTime>,
    last_observed: Option<MonoTime>,
    last_binding: Option<Binding>,
    faulted: bool,
}

impl ScheduledOutputIssuer {
    pub fn new(boot: BootId, worker_boot: BootId) -> Self {
        Self {
            boot,
            worker_boot,
            revision: 0,
            sequence: 0,
            last_now: None,
            last_observed: None,
            last_binding: None,
            faulted: false,
        }
    }

    pub fn next_id(&mut self) -> Result<ScheduledOutputId, Error> {
        if self.faulted {
            return Err(Error::Faulted);
        }
        self.sequence = self.sequence.checked_add(1).ok_or_else(|| {
            self.faulted = true;
            Error::CounterExhausted
        })?;
        ScheduledOutputId::new(self.boot, self.sequence)
    }

    /// Issue only after draining priority controls and validating current source
    /// evidence. Reusing its acquisition time can never extend its 50 ms bound.
    pub fn grant(
        &mut self,
        now: MonoTime,
        observed_at: MonoTime,
        id: ScheduledOutputId,
        manifest: ScheduledManifest,
    ) -> Result<ScheduledOutputGrant, Error> {
        self.advance(now)?;
        if id.boot != self.boot {
            return Err(Error::WrongBoot);
        }
        manifest.validate()?;
        if let Some(last) = self.last_binding {
            if id.sequence < last.id.sequence {
                return Err(Error::StaleOwner);
            }
            if id == last.id && manifest != last.manifest {
                return Err(Error::MalformedState);
            }
        }
        if observed_at > now {
            return Err(Error::FutureObservation);
        }
        if self.last_observed.is_some_and(|last| observed_at < last) {
            return Err(Error::OutOfOrderObservation);
        }
        let source_end = observed_at
            .checked_add(SCHEDULED_SOURCE_FRESHNESS_US)
            .ok_or(Error::InvalidLease)?;
        let normal_end = now
            .checked_add(MAX_AUTHORITY_LEASE_US.min(MAX_OUTPUT_LEASE_US))
            .ok_or(Error::InvalidLease)?;
        let expires_at = source_end.min(normal_end);
        if expires_at <= now {
            return Err(Error::ExpiredState);
        }
        let revision = self.next_revision()?;
        self.last_observed = Some(observed_at);
        self.last_binding = Some(Binding { id, manifest });
        self.sequence = self.sequence.max(id.sequence());
        Ok(ScheduledOutputGrant {
            boot: self.boot,
            worker_boot: self.worker_boot,
            revision,
            issued_at: now,
            observed_at,
            expires_at,
            binding: Some(Binding { id, manifest }),
        })
    }

    /// Revoke immediately; no source observation is needed to deny output.
    pub fn revoke(&mut self, now: MonoTime) -> Result<ScheduledOutputGrant, Error> {
        self.advance(now)?;
        Ok(ScheduledOutputGrant {
            boot: self.boot,
            worker_boot: self.worker_boot,
            revision: self.next_revision()?,
            issued_at: now,
            observed_at: now,
            expires_at: now,
            binding: None,
        })
    }

    fn next_revision(&mut self) -> Result<NonZeroU64, Error> {
        self.revision = self.revision.checked_add(1).ok_or_else(|| {
            self.faulted = true;
            Error::CounterExhausted
        })?;
        NonZeroU64::new(self.revision).ok_or(Error::CounterExhausted)
    }

    fn advance(&mut self, now: MonoTime) -> Result<(), Error> {
        if self.faulted {
            return Err(Error::Faulted);
        }
        if self.last_now.is_some_and(|last| now < last) {
            self.faulted = true;
            return Err(Error::ClockRegression);
        }
        self.last_now = Some(now);
        Ok(())
    }
}

/// The final speaker boundary's separate, fixed-size authority.
/// Failed packets deny output but never erase the revision high-water, including
/// failures before any successful install. A clock regression latches a fault.
#[derive(Debug)]
pub struct ScheduledOutputGuard {
    boot: BootId,
    worker_boot: BootId,
    revision_highwater: u64,
    current: Option<ScheduledOutputGrant>,
    last_binding: Option<Binding>,
    last_issued: Option<MonoTime>,
    last_observed: Option<MonoTime>,
    last_now: Option<MonoTime>,
    faulted: bool,
}

impl ScheduledOutputGuard {
    pub fn new(boot: BootId, worker_boot: BootId) -> Self {
        Self {
            boot,
            worker_boot,
            revision_highwater: 0,
            current: None,
            last_binding: None,
            last_issued: None,
            last_observed: None,
            last_now: None,
            faulted: false,
        }
    }

    pub fn install(&mut self, now: MonoTime, grant: ScheduledOutputGrant) -> Result<(), Error> {
        // Consume ordering evidence even when the envelope is otherwise invalid.
        let prior_revision = self.revision_highwater;
        self.revision_highwater = prior_revision.max(grant.revision());
        self.current = None;
        self.advance(now)?;
        if grant.boot != self.boot || grant.worker_boot != self.worker_boot {
            return Err(Error::WrongBoot);
        }
        if grant.revision() <= prior_revision {
            return Err(Error::StaleSnapshot);
        }
        grant.validate()?;
        if grant.issued_at > now {
            return Err(Error::FutureState);
        }
        if self.last_issued.is_some_and(|last| grant.issued_at < last) {
            return Err(Error::StateRegression);
        }
        if let Some(binding) = grant.binding {
            if grant.expires_at <= now {
                return Err(Error::ExpiredState);
            }
            if self
                .last_observed
                .is_some_and(|last| grant.observed_at < last)
            {
                return Err(Error::OutOfOrderObservation);
            }
            if let Some(last) = self.last_binding {
                if binding.id.sequence < last.id.sequence {
                    return Err(Error::StaleOwner);
                }
                if binding.id == last.id && binding.manifest != last.manifest {
                    return Err(Error::MalformedState);
                }
            }
            self.last_binding = Some(binding);
            self.last_observed = Some(grant.observed_at);
        }
        self.last_issued = Some(grant.issued_at);
        self.current = Some(grant);
        Ok(())
    }

    /// Recheck the exact original delivery and manifest around each bounded
    /// device call and before reporting final retirement. A successful check is
    /// not permission for a whole utterance or for another actuator.
    pub fn check(
        &mut self,
        now: MonoTime,
        id: ScheduledOutputId,
        manifest: ScheduledManifest,
    ) -> Result<(), Error> {
        self.advance(now)?;
        if id.boot != self.boot {
            return Err(Error::WrongBoot);
        }
        manifest.validate()?;
        let grant = self.current.ok_or(Error::NoAuthority)?;
        let binding = grant.binding.ok_or(Error::NoAuthority)?;
        if now >= grant.expires_at {
            self.current = None;
            return Err(Error::ExpiredState);
        }
        if binding.id != id {
            return Err(Error::StaleOwner);
        }
        if binding.manifest != manifest {
            return Err(Error::MalformedState);
        }
        Ok(())
    }

    /// Decode/control loss and cancellation deny output without resetting order.
    pub fn invalidate(&mut self) {
        self.current = None;
    }

    pub fn revision_highwater(&self) -> u64 {
        self.revision_highwater
    }

    fn advance(&mut self, now: MonoTime) -> Result<(), Error> {
        if self.faulted {
            return Err(Error::Faulted);
        }
        if self.last_now.is_some_and(|last| now < last) {
            self.faulted = true;
            self.invalidate();
            return Err(Error::ClockRegression);
        }
        self.last_now = Some(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AdmissionState, AdmittedInput, BoundaryGuard, CaptureState, Controller, OutputKind,
        Permission,
    };

    fn boot(byte: u8) -> BootId {
        BootId::new([byte; 16]).unwrap()
    }
    fn at(us: u64) -> MonoTime {
        MonoTime::from_micros(us)
    }
    fn manifest() -> ScheduledManifest {
        ScheduledManifest::new([7; 32], 480).unwrap()
    }
    fn issuer() -> ScheduledOutputIssuer {
        ScheduledOutputIssuer::new(boot(1), boot(2))
    }
    fn guard() -> ScheduledOutputGuard {
        ScheduledOutputGuard::new(boot(1), boot(2))
    }

    #[test]
    fn identity_and_manifest_validate_on_construction_and_wire() {
        assert_eq!(
            ScheduledOutputId::new(boot(1), 0),
            Err(Error::MalformedState)
        );
        let mut issuer = issuer();
        let first = issuer.next_id().unwrap();
        assert_eq!(first.boot(), boot(1));
        assert_eq!(first.sequence(), 1);
        assert_eq!(issuer.next_id().unwrap().sequence(), 2);
        for frames in [0, MAX_SCHEDULED_FRAMES + 1, u64::MAX] {
            assert!(ScheduledManifest::new([7; 32], frames).is_err());
            let value = serde_json::json!({"digest": ([7; 32].to_vec()), "total_frames": frames});
            assert!(serde_json::from_value::<ScheduledManifest>(value).is_err());
        }
        assert!(ScheduledManifest::new([7; 32], MAX_SCHEDULED_FRAMES).is_ok());
        let grant = issuer.grant(at(10), at(10), first, manifest()).unwrap();
        let mut value = serde_json::to_value(grant).unwrap();
        assert_eq!(
            serde_json::from_value::<ScheduledOutputGrant>(value.clone()).unwrap(),
            grant
        );
        value["binding"]["id"]["sequence"] = serde_json::json!(0);
        assert!(serde_json::from_value::<ScheduledOutputGrant>(value).is_err());
        let mut value = serde_json::to_value(grant).unwrap();
        value["microphone"] = serde_json::json!("allowed");
        assert!(serde_json::from_value::<ScheduledOutputGrant>(value).is_err());
    }

    #[test]
    fn source_time_bounds_renewal_and_exact_expiry() {
        let mut issuer = issuer();
        let id = issuer.next_id().unwrap();
        let mut guard = guard();
        let first = issuer.grant(at(20), at(10), id, manifest()).unwrap();
        assert_eq!(first.expires_at(), at(50_010));
        guard.install(at(20), first).unwrap();
        let renewed = issuer.grant(at(49_000), at(10), id, manifest()).unwrap();
        assert_eq!(renewed.expires_at(), first.expires_at());
        guard.install(at(49_000), renewed).unwrap();
        assert!(guard.check(at(50_009), id, manifest()).is_ok());
        assert_eq!(
            guard.check(at(50_010), id, manifest()),
            Err(Error::ExpiredState)
        );
        assert_eq!(
            issuer.grant(at(50_010), at(10), id, manifest()),
            Err(Error::ExpiredState)
        );
        assert_eq!(
            issuer.grant(at(50_011), at(50_012), id, manifest()),
            Err(Error::FutureObservation)
        );
    }

    #[test]
    fn invalid_packets_and_revoke_do_not_erase_revision_highwater() {
        let mut issuer = issuer();
        let id = issuer.next_id().unwrap();
        let mut guard = guard();
        let first = issuer.grant(at(10), at(10), id, manifest()).unwrap();
        let second = issuer.grant(at(20), at(20), id, manifest()).unwrap();
        guard.install(at(20), second).unwrap();
        assert_eq!(guard.install(at(21), first), Err(Error::StaleSnapshot));
        assert_eq!(guard.install(at(22), second), Err(Error::StaleSnapshot));
        let future = issuer.grant(at(100), at(100), id, manifest()).unwrap();
        assert_eq!(guard.install(at(30), future), Err(Error::FutureState));
        assert_eq!(guard.revision_highwater(), future.revision());
        assert_eq!(guard.install(at(100), future), Err(Error::StaleSnapshot));
        let fresh = issuer.grant(at(101), at(101), id, manifest()).unwrap();
        guard.install(at(101), fresh).unwrap();
        let revoked = issuer.revoke(at(102)).unwrap();
        guard.install(at(102), revoked).unwrap();
        assert_eq!(
            guard.check(at(102), id, manifest()),
            Err(Error::NoAuthority)
        );
        assert_eq!(guard.install(at(103), fresh), Err(Error::StaleSnapshot));
        guard.invalidate();
        assert_eq!(guard.install(at(104), revoked), Err(Error::StaleSnapshot));
    }

    #[test]
    fn wrong_worker_boot_identity_manifest_and_malformed_leases_fail_closed() {
        let mut issuer = issuer();
        let id = issuer.next_id().unwrap();
        let grant = issuer.grant(at(10), at(10), id, manifest()).unwrap();
        for which in 0..7 {
            let mut bad = grant;
            match which {
                0 => bad.boot = boot(3),
                1 => bad.worker_boot = boot(3),
                2 => bad.binding.as_mut().unwrap().id = ScheduledOutputId::new(boot(3), 1).unwrap(),
                3 => bad.binding.as_mut().unwrap().manifest.total_frames = MAX_SCHEDULED_FRAMES + 1,
                4 => bad.expires_at = at(50_011),
                5 => bad.observed_at = at(11),
                6 => bad.expires_at = at(10),
                _ => unreachable!(),
            }
            let mut guard = guard();
            assert!(guard.install(at(10), bad).is_err());
            assert_eq!(guard.check(at(10), id, manifest()), Err(Error::NoAuthority));
            assert_eq!(guard.install(at(10), grant), Err(Error::StaleSnapshot));
        }
        let mut guard = guard();
        guard.install(at(10), grant).unwrap();
        assert_eq!(
            guard.check(
                at(10),
                ScheduledOutputId::new(boot(1), 2).unwrap(),
                manifest()
            ),
            Err(Error::StaleOwner)
        );
        let other = ScheduledManifest::new([8; 32], 480).unwrap();
        assert_eq!(guard.check(at(10), id, other), Err(Error::MalformedState));
        assert_eq!(
            issuer.grant(at(11), at(11), id, other),
            Err(Error::MalformedState)
        );
        let mut rebound = issuer.grant(at(11), at(11), id, manifest()).unwrap();
        rebound.binding.as_mut().unwrap().manifest = other;
        assert_eq!(guard.install(at(11), rebound), Err(Error::MalformedState));
    }

    #[test]
    fn expired_first_packet_reordered_sources_and_clock_regression_cannot_recover_old_authority() {
        let mut issuer = issuer();
        let id = issuer.next_id().unwrap();
        let first = issuer.grant(at(10), at(10), id, manifest()).unwrap();
        let mut late = guard();
        assert_eq!(late.install(at(50_010), first), Err(Error::ExpiredState));
        assert_eq!(late.install(at(50_011), first), Err(Error::StaleSnapshot));
        let mut guard = guard();
        guard.install(at(10), first).unwrap();
        let mut reordered = issuer.grant(at(20), at(20), id, manifest()).unwrap();
        reordered.observed_at = at(9);
        reordered.expires_at = at(50_009);
        assert_eq!(
            guard.install(at(20), reordered),
            Err(Error::OutOfOrderObservation)
        );
        assert_eq!(
            guard.check(at(19), id, manifest()),
            Err(Error::ClockRegression)
        );
        let fresh = issuer.grant(at(21), at(21), id, manifest()).unwrap();
        assert_eq!(guard.install(at(21), fresh), Err(Error::Faulted));
    }

    #[test]
    fn scheduled_output_never_grants_normal_input_output_or_camera() {
        let mut normal = Controller::new(boot(1), at(0));
        normal
            .set_microphone_permission(at(0), Permission::Allowed)
            .unwrap();
        normal
            .set_capture(at(0), CaptureState::RetainingUntil(at(100_000)))
            .unwrap();
        normal
            .set_admission(at(0), AdmissionState::OpenUntil(at(100_000)))
            .unwrap();
        let owner = normal.admit(at(0), AdmittedInput::NewTurn).unwrap();
        normal.input_ended(at(0), owner).unwrap();
        let planned = normal
            .plan_output(at(0), owner, OutputKind::Speech, None)
            .unwrap();
        let speech = normal.issue_output(at(0), planned, 50_000).unwrap();
        normal
            .set_microphone_permission(at(1), Permission::Denied)
            .unwrap();
        normal
            .set_camera_permission(at(1), Permission::Denied)
            .unwrap();
        let snapshot = normal.snapshot(at(1)).unwrap();
        let mut normal_guard = BoundaryGuard::new(boot(1), at(1));
        normal_guard.install(at(1), snapshot).unwrap();
        let mut issuer = issuer();
        let id = issuer.next_id().unwrap();
        let mut guard = guard();
        guard
            .install(at(1), issuer.grant(at(1), at(1), id, manifest()).unwrap())
            .unwrap();
        assert!(guard.check(at(1), id, manifest()).is_ok());
        assert!(!snapshot.listening_ready(at(1)));
        assert!(!snapshot.camera_allowed(at(1)));
        assert_eq!(snapshot.microphone_permission(), Permission::Denied);
        assert_eq!(snapshot.owner(), None);
        assert_eq!(
            normal.admit(at(1), AdmittedInput::NewTurn),
            Err(Error::InputUnavailable)
        );
        assert!(
            normal
                .plan_output(at(1), owner, OutputKind::Speech, None)
                .is_err()
        );
        assert!(
            normal_guard
                .check(at(1), speech, OutputKind::Speech)
                .is_err()
        );
        assert_eq!(
            normal_guard.zero_authority(at(1)),
            Err(Error::PrivacyClosed)
        );
        assert!(normal_guard.current_camera_grant(at(1)).is_err());
        assert!(
            normal
                .set_capture(at(1), CaptureState::RetainingUntil(at(100_000)))
                .is_err()
        );
    }
}
