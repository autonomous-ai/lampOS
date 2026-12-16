//! Private, attributed setup consequences of an acknowledged gallery erase.
//! Reads and appends run on the existing tool worker, never the voice loop.

use super::Progress;
use crate::known_faces::VerifiedForget;
use lamp_turn_owner::BootId;
use serde::{Deserialize, Serialize};
use std::path::Path;

// Called under the shared mailbox lock, after the ordinary ticket checks.
// A crash can leave old progress behind a durable erased checkpoint marker.
fn producer_checkpoint_open(file: &Path) -> bool {
    let Ok(path) = super::required_face_flow::checkpoint_path(file) else {
        return false;
    };
    match super::required_face::store::load(&path) {
        Ok(Some(snapshot)) => {
            super::required_face::Checkpoint::decode(&snapshot.bytes).is_ok()
                || super::reconcile::fresh(&snapshot.bytes)
        }
        Ok(None) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(_) => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ticket {
    walk_id: u64,
    generation: u64,
    receipt: Option<BootId>,
}

impl Ticket {
    fn from_progress(progress: &Progress) -> Option<Self> {
        Some(Self {
            walk_id: progress.walk_id.filter(|id| *id != 0)?,
            generation: (progress.walk_v2_evidence_generation != 0)
                .then_some(progress.walk_v2_evidence_generation)?,
            receipt: progress.walk_v2_face_receipt,
        })
    }

    pub(crate) fn capture(file: &Path) -> Option<Self> {
        if !super::walk_v2::on() {
            return None;
        }
        let snapshot = lamp_ipc::private_store::load(file, 64 * 1024).ok()??;
        let progress: Progress = serde_json::from_slice(&snapshot.bytes).ok()?;
        progress.check().ok()?;
        Self::from_progress(&progress)
    }

    pub(crate) fn post(self, file: &Path, erased: VerifiedForget, current: impl Fn() -> bool) {
        self.post_after_validation(file, erased, current, || {});
    }

    pub(super) fn post_after_validation(
        self,
        file: &Path,
        erased: VerifiedForget,
        current: impl Fn() -> bool,
        after_validation: impl FnOnce(),
    ) {
        let Ok(_guard) = super::reconcile::mailbox_guard(file) else {
            return;
        };
        // The final validation and append share the erasure lock. A producer
        // delayed behind cleanup cannot write the old identity back afterward.
        if !erased.valid() || !current() || Self::capture(file) != Some(self) || !current() {
            return;
        }
        if !producer_checkpoint_open(file) {
            return;
        }
        after_validation();
        let effect = Effect {
            ticket: self,
            erased,
        };
        // The consumer repeats the binding checks; an append can race a pause.
        let _ = super::post_locked(
            file,
            &serde_json::json!({"required_face_forgotten":effect}),
            true,
        );
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Effect {
    ticket: Ticket,
    erased: VerifiedForget,
}

impl Effect {
    pub(super) fn targets(&self, target: [u8; 32]) -> bool {
        self.erased.person.target_digest() == target
    }
    pub(super) fn producer_current(&self, file: &Path) -> bool {
        self.erased.valid()
            && Ticket::capture(file) == Some(self.ticket)
            && producer_checkpoint_open(file)
    }

    pub(super) fn matches(
        &self,
        committed: &Progress,
        desired: &Progress,
        target: Option<([u8; 32], Option<BootId>)>,
    ) -> bool {
        if committed.walk_v2_face_target != desired.walk_v2_face_target {
            return false;
        }
        let target = match (
            committed.walk_v2_face_target,
            committed.walk_v2_face_receipt,
        ) {
            (Some(target), Some(receipt)) if desired.walk_v2_face_target == Some(target) => {
                Some((target, Some(receipt)))
            }
            _ => target,
        };
        self.erased.valid()
            && Ticket::from_progress(committed) == Some(self.ticket)
            && Ticket::from_progress(desired) == Some(self.ticket)
            && target == Some((self.erased.person.target_digest(), self.ticket.receipt))
    }
}

/// A name association is not an erasure proof. Its producer must retain the
/// exact setup it observed before doing work; it cannot bind old words to a
/// new identity when it finally reaches the mailbox.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Association {
    ticket: Ticket,
    target: [u8; 32],
    snapshot: [u8; 32],
}
impl Association {
    pub(crate) fn capture(file: &Path) -> Option<Self> {
        if !super::walk_v2::on() {
            return None;
        }
        let snapshot = lamp_ipc::private_store::load(file, 64 * 1024).ok()??;
        let progress: Progress = serde_json::from_slice(&snapshot.bytes).ok()?;
        progress.check().ok()?;
        if progress.walk_v2_face_scrub.is_some() || progress.walk_v2_face_redo {
            return None;
        }
        progress.walk_v2_face_receipt?;
        Some(Self {
            ticket: Ticket::from_progress(&progress)?,
            target: progress.walk_v2_face_target?,
            snapshot: snapshot.digest,
        })
    }
    pub(crate) fn post(self, file: &Path, mut row: serde_json::Value) -> bool {
        let Ok(_guard) = super::reconcile::mailbox_guard(file) else {
            return false;
        };
        if Self::capture(file) != Some(self) || !producer_checkpoint_open(file) {
            return false;
        }
        row["walk_id"] = self.ticket.walk_id.into();
        row["evidence_generation"] = self.ticket.generation.into();
        row["face_target"] = serde_json::json!(self.target);
        row["face_receipt"] = serde_json::json!(self.ticket.receipt);
        super::post_locked(file, &row, true).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_msgs::required_face::{Authority, PersonId};

    #[test]
    fn erase_effect_requires_exact_walk_generation_receipt_and_stable_identity() {
        let receipt = BootId::new([3; 16]).unwrap();
        let progress = Progress {
            walk_id: Some(7),
            walk_v2_evidence_generation: 2,
            walk_v2_face_receipt: Some(receipt),
            ..Progress::default()
        };
        let erased = VerifiedForget {
            person: PersonId::new("p-0123456789abcdef").unwrap(),
            before: Authority {
                privacy_epoch: 1,
                reset_generation: 2,
            },
            after: Authority {
                privacy_epoch: 1,
                reset_generation: 3,
            },
        };
        let effect = Effect {
            ticket: Ticket::from_progress(&progress).unwrap(),
            erased,
        };
        let identity = effect.erased.person.target_digest();
        let target = Some((identity, Some(receipt)));
        assert!(effect.matches(&progress, &progress, target));
        assert!(!effect.matches(&progress, &progress, Some(([8; 32], Some(receipt)))));
        assert!(!effect.matches(&progress, &progress, None));
        assert!(!effect.matches(&progress, &progress, Some((identity, None))));
        let mut changed = progress.clone();
        changed.walk_v2_evidence_generation += 1;
        assert!(!effect.matches(&progress, &changed, target));
        changed = progress.clone();
        changed.walk_id = Some(8);
        assert!(!effect.matches(&changed, &changed, target));
        changed = progress.clone();
        changed.walk_v2_face_receipt = Some(BootId::new([4; 16]).unwrap());
        assert!(!effect.matches(&changed, &changed, target));
        let mut invalid = effect.clone();
        invalid.erased.after.reset_generation = 2;
        assert!(!invalid.matches(&progress, &progress, target));
    }
}
