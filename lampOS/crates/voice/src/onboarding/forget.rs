//! Private, attributed setup consequences of an acknowledged gallery erase.
//! Reads and appends run on the existing tool worker, never the voice loop.

use super::Progress;
use crate::known_faces::VerifiedForget;
use lamp_turn_owner::BootId;
use serde::{Deserialize, Serialize};
use std::path::Path;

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
        if !erased.valid() || !current() || Self::capture(file) != Some(self) || !current() {
            return;
        }
        let effect = Effect {
            ticket: self,
            erased,
        };
        // The consumer repeats the binding checks; an append can race a pause.
        let _ = super::post(file, &serde_json::json!({"required_face_forgotten":effect}));
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Effect {
    ticket: Ticket,
    erased: VerifiedForget,
}

impl Effect {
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
