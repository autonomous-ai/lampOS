use super::*;
use proof::{Anchor, Capture, Competitor, Distance, Gate, Proof, Verification, Yaw};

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
            privacy_epoch: 3,
            reset_generation: 4,
        },
        target: [5; 32],
        verification_bank: None,
        gallery_revision: 6,
        identity_revision: 7,
        recipe: 1,
    }
}

fn controller() -> Controller {
    Controller::new(Config { enabled: true }, boot(1), binding().authority)
}

fn receipt() -> Receipt {
    let binding = binding();
    let anchors = (0..9)
        .map(|i| Anchor {
            capture: Capture {
                sequence: i + 1,
                at_us: i * 500_000,
            },
            yaw: match i % 3 {
                0 => Yaw::Front,
                1 => Yaw::Left,
                _ => Yaw::Right,
            },
            distance: if i < 5 {
                Distance::Seat
            } else {
                Distance::Closer
            },
            gate: Gate::ConfirmedFitAlone,
        })
        .collect();
    Receipt {
        binding,
        receipt_id: boot(9),
        committed_revision: 7,
        committed_identity_revision: 8,
        durably_committed: true,
        proof: Proof {
            binding,
            camera_boot: boot(2),
            camera_epoch: 10,
            anchor_set: [8; 32],
            anchors,
            look_away: Capture {
                sequence: 10,
                at_us: 4_250_000,
            },
            look_back: Capture {
                sequence: 11,
                at_us: 4_500_000,
            },
            verification: std::array::from_fn(|i| Verification {
                capture: Capture {
                    sequence: 12 + i as u64,
                    at_us: 5_000_000 + i as u64 * 500_000,
                },
                score: 0.8,
                competitor: Competitor::Best(0.2),
                gate: Gate::ConfirmedFitAlone,
            }),
        },
    }
}

fn persist(step: Step) -> Persist {
    step.effects
        .into_iter()
        .find_map(|e| match e {
            Effect::Persist(p) => Some(p),
            _ => None,
        })
        .expect("one pending persistence intent")
}

fn acknowledge(c: &mut Controller, p: &Persist) -> Step {
    assert!(c.permits(&Effect::Persist(p.clone())));
    c.persisted(p.token, store::WriteOutcome::Durable(digest(&p.bytes)))
}

fn started() -> Controller {
    let mut c = controller();
    let p = persist(c.begin(binding()));
    assert!(matches!(
        acknowledge(&mut c, &p).effects.as_slice(),
        [Effect::NoticeOwed(_)]
    ));
    c
}

fn admitted() -> Controller {
    let mut c = started();
    let token = c.notice_started(11).unwrap();
    let p = persist(c.notice_finished(token, Playback::Whole, 10_000));
    assert!(
        matches!(acknowledge(&mut c, &p).effects.as_slice(), [Effect::Begin(b)] if *b == binding())
    );
    c
}

fn snapshot(p: &Persist) -> store::Snapshot {
    store::Snapshot {
        bytes: p.bytes.clone(),
        digest: digest(&p.bytes),
    }
}

fn checkpoint_snapshot(c: &Controller) -> store::Snapshot {
    let bytes = c.checkpoint().unwrap().encode().unwrap();
    store::Snapshot {
        digest: digest(&bytes),
        bytes,
    }
}

fn completed_for_redo() -> Controller {
    let mut c = admitted();
    let p = persist(c.verified(receipt()));
    acknowledge(&mut c, &p);
    assert_eq!(c.state(), State::Complete);
    c
}

#[test]
fn confirmed_redo_preserves_exact_receipt_until_durable_release_and_ack() {
    let mut c = completed_for_redo();
    let old = c.checkpoint().unwrap().receipt.clone();
    let p = persist(c.prepare_redo());
    let release = Effect::Release {
        binding: binding(),
        receipt: boot(9),
    };
    assert_eq!(c.checkpoint().unwrap().receipt, old);
    assert!(!c.permits(&release));
    assert!(!c.permits(&Effect::Completed {
        binding: binding(),
        receipt: boot(9)
    }));
    let effect = acknowledge(&mut c, &p);
    assert!(
        matches!(effect.effects.as_slice(), [Effect::Release { binding: b, receipt: r }] if *b == binding() && *r == boot(9))
    );
    assert!(c.permits(&release));
    assert_eq!(
        c.released(binding(), boot(8)).refusal,
        Some(Refusal::Binding)
    );
    assert_eq!(c.checkpoint().unwrap().receipt, old);
    let p = persist(c.released(binding(), boot(9)));
    assert_eq!(c.state(), State::Saving);
    no_completion(&acknowledge(&mut c, &p));
    assert_eq!(c.state(), State::Active(Phase::RedoReady));
    assert!(c.checkpoint().unwrap().receipt.is_none());
    assert!(c.checkpoint().unwrap().redo);
    assert!(c.checkpoint().unwrap().encode().unwrap().len() <= store::MAX_BYTES);
}

#[test]
fn release_pending_restart_replays_exact_binding_and_never_old_success() {
    let mut c = completed_for_redo();
    let p = persist(c.prepare_redo());
    acknowledge(&mut c, &p);
    let mut restored = Controller::restore(
        Config { enabled: true },
        boot(2),
        binding().authority,
        snapshot(&p),
    )
    .unwrap();
    assert_eq!(restored.state(), State::RecoveryHold);
    let p = persist(restored.resume());
    let next = acknowledge(&mut restored, &p);
    assert!(
        matches!(next.effects.as_slice(), [Effect::Release { binding: b, receipt: r }] if *b == binding() && *r == boot(9))
    );
    assert_eq!(restored.checkpoint().unwrap().receipt, Some(receipt()));
    no_completion(&next);
}

#[test]
fn unfinished_redo_requires_exact_cancel_ack_and_ready_checkpoint() {
    let mut c = admitted();
    let p = persist(c.prepare_redo());
    let next = acknowledge(&mut c, &p);
    assert!(matches!(next.effects.as_slice(), [Effect::Cancel(a)] if *a == binding().attempt));
    let mut wrong = binding();
    wrong.target = [7; 32];
    assert_eq!(c.redo_cancelled(wrong).refusal, Some(Refusal::Binding));
    let p = persist(c.redo_cancelled(binding()));
    assert_eq!(c.state(), State::Saving);
    assert!(acknowledge(&mut c, &p).effects.is_empty());
    assert_eq!(c.state(), State::Active(Phase::RedoReady));
    let mut next = binding();
    next.attempt.number += 1;
    let p = persist(c.begin(next));
    assert!(!Checkpoint::decode(&p.bytes).unwrap().redo_pending());
}

#[test]
fn cancelled_binding_cannot_substitute_another_verification_bank() {
    let mut c = admitted();
    let p = persist(c.invalidate(binding().authority, Invalidation::Cancel));
    acknowledge(&mut c, &p);
    let mut malformed = c.checkpoint().unwrap().clone();
    malformed.cancel_binding.as_mut().unwrap().verification_bank = Some([7; 32]);
    assert_eq!(malformed.encode(), Err(CheckpointError::Invariant));
}

#[test]
fn release_pending_invariants_and_post_rename_uncertainty_stay_closed() {
    let mut c = completed_for_redo();
    let p = persist(c.prepare_redo());
    let step = c.persisted(
        p.token,
        store::WriteOutcome::Indeterminate(store::Fault::DirectorySync),
    );
    no_completion(&step);
    assert!(!c.permits(&Effect::Release {
        binding: binding(),
        receipt: boot(9)
    }));
    assert_eq!(c.state(), State::StorageUnknown);
    let mut malformed = c.checkpoint().unwrap().clone();
    malformed.redo = false;
    assert_eq!(malformed.encode(), Err(CheckpointError::Invariant));
    malformed.redo = true;
    malformed.receipt = None;
    assert_eq!(malformed.encode(), Err(CheckpointError::Invariant));
}

fn fault_effect(step: &Step) -> Effect {
    step.effects
        .iter()
        .find(|effect| matches!(effect, Effect::Fault { .. }))
        .expect("one fault intent")
        .clone()
}

fn no_completion(step: &Step) {
    assert!(
        !step
            .effects
            .iter()
            .any(|e| matches!(e, Effect::Completed { .. }))
    );
}

#[test]
fn disabled_has_no_work_even_for_invalid_inputs_or_restore_bytes() {
    let mut c = Controller::new(Config::default(), boot(1), binding().authority);
    let mut bad = binding();
    bad.attempt.number = 0;
    assert!(c.begin(bad).effects.is_empty());
    assert!(c.progress(bad, Progress::Verifying).effects.is_empty());
    assert!(c.verified(receipt()).effects.is_empty());
    assert!(
        c.invalidate(binding().authority, Invalidation::Cancel)
            .effects
            .is_empty()
    );
    assert!(c.checkpoint().is_none());
    assert_eq!(c.state(), State::Disabled);
    let c = Controller::restore(
        Config::default(),
        boot(1),
        binding().authority,
        store::Snapshot {
            bytes: vec![0; store::MAX_BYTES + 1],
            digest: [0; 32],
        },
    )
    .unwrap();
    assert_eq!(c.state(), State::Disabled);
    assert!(!c.permits(&Effect::Cancel(binding().attempt)));
}

#[test]
fn whole_notice_and_its_durable_intent_precede_begin() {
    let mut c = controller();
    let p = persist(c.begin(binding()));
    assert_eq!(c.notice_started(11), Err(Refusal::Playback));
    no_completion(&acknowledge(&mut c, &p));
    let token = c.notice_started(11).unwrap();
    let mut wrong = token;
    wrong.voice_boot = boot(2);
    assert_eq!(
        c.notice_finished(wrong, Playback::Whole, 10).refusal,
        Some(Refusal::Playback)
    );
    let p = persist(c.notice_finished(token, Playback::Whole, 10));
    assert_eq!(c.state(), State::Saving);
    assert!(!c.permits(&Effect::Begin(binding())));
    assert!(matches!(
        acknowledge(&mut c, &p).effects.as_slice(),
        [Effect::Begin(_)]
    ));
    assert_eq!(
        c.notice_finished(token, Playback::Whole, 10).refusal,
        Some(Refusal::Playback)
    );
}

#[test]
fn cut_and_unsaid_notice_remain_owed_with_fresh_playback_binding() {
    for delivery in [Playback::Cut, Playback::Unsaid] {
        let mut c = started();
        let token = c.notice_started(11).unwrap();
        let p = persist(c.notice_finished(token, delivery, 10));
        assert!(matches!(
            acknowledge(&mut c, &p).effects.as_slice(),
            [Effect::NoticeOwed(_)]
        ));
        let fresh = c.notice_started(12).unwrap();
        assert_ne!(fresh, token);
        assert_eq!(
            c.notice_finished(token, Playback::Whole, 20).refusal,
            Some(Refusal::Playback)
        );
        assert_eq!(c.checkpoint().unwrap().phase, Phase::NoticeOwed);
    }
}

#[test]
fn durable_verified_receipt_plus_local_ack_completes_once() {
    let mut c = admitted();
    let p = persist(c.verified(receipt()));
    assert_ne!(c.state(), State::Complete);
    let mut wrong = p.token;
    wrong.revision += 1;
    assert_eq!(
        c.persisted(wrong, store::WriteOutcome::Durable(wrong.digest))
            .refusal,
        Some(Refusal::StaleStorage)
    );
    let done = acknowledge(&mut c, &p);
    assert!(matches!(
        done.effects.as_slice(),
        [Effect::Completed { .. }]
    ));
    assert!(c.permits(&done.effects[0]));
    assert_eq!(c.state(), State::Complete);
    assert_eq!(
        c.persisted(p.token, store::WriteOutcome::Durable(p.token.digest))
            .refusal,
        Some(Refusal::StaleStorage)
    );
    no_completion(&c.verified(receipt()));
}

#[test]
fn one_bad_member_and_a_legacy_not_durable_save_cannot_advance() {
    for index in 0..4 {
        let mut c = admitted();
        let mut r = receipt();
        if index < 3 {
            r.proof.verification[index].score = 0.49;
        } else {
            r.durably_committed = false;
        }
        let step = c.verified(r);
        assert!(matches!(step.refusal, Some(Refusal::Proof(_))));
        no_completion(&step);
        let p = persist(step);
        no_completion(&acknowledge(&mut c, &p));
        assert_eq!(c.state(), State::Active(Phase::Fault));
        assert!(matches!(
            c.checkpoint().unwrap().causes.last().unwrap().cause,
            Cause::VerificationRefused(_)
        ));
    }
}

#[test]
fn wrong_attempt_target_and_authority_do_not_modify_the_current_step() {
    for field in 0..5 {
        let mut c = admitted();
        let before = c.checkpoint().unwrap().encode().unwrap();
        let mut r = receipt();
        match field {
            0 => r.binding.attempt.number += 1,
            1 => r.binding.target[0] += 1,
            2 => r.binding.authority.privacy_epoch += 1,
            3 => r.binding.authority.reset_generation += 1,
            _ => r.binding.gallery_revision += 1,
        }
        assert_eq!(c.verified(r).refusal, Some(Refusal::Binding));
        assert_eq!(before, c.checkpoint().unwrap().encode().unwrap());
    }
}

#[test]
fn receipt_before_dispatch_is_not_authority() {
    let mut c = started();
    assert_eq!(c.verified(receipt()).refusal, Some(Refusal::Phase));
    let notice = c.notice_started(11).unwrap();
    let _p = persist(c.notice_finished(notice, Playback::Whole, 10));
    assert_eq!(c.verified(receipt()).refusal, Some(Refusal::Phase));
}

#[test]
fn cancellation_drains_old_write_then_persists_tombstone_without_completion() {
    for stage in 0..4 {
        let mut c = if stage == 0 {
            controller()
        } else if stage == 1 {
            started()
        } else {
            admitted()
        };
        let p = match stage {
            0 => persist(c.begin(binding())),
            1 => {
                let n = c.notice_started(11).unwrap();
                persist(c.notice_finished(n, Playback::Whole, 10))
            }
            2 => persist(c.progress(binding(), Progress::Collecting)),
            _ => persist(c.verified(receipt())),
        };
        let mut authority = binding().authority;
        authority.privacy_epoch += 1;
        let cancelled = c.invalidate(authority, Invalidation::Privacy);
        assert!(matches!(cancelled.effects.as_slice(), [Effect::Cancel(_)]));
        assert!(!c.permits(&Effect::Begin(binding())));
        no_completion(&c.verified(receipt()));
        let next = acknowledge(&mut c, &p);
        no_completion(&next);
        let tombstone = persist(next);
        let record = Checkpoint::decode(&tombstone.bytes).unwrap();
        assert_eq!(record.phase, Phase::Invalidated);
        assert!(record.receipt.is_none() && record.notice.is_none());
        no_completion(&acknowledge(&mut c, &tombstone));
        assert_eq!(c.state(), State::Active(Phase::Invalidated));
    }
}

#[test]
fn completed_effect_is_fenced_before_late_delivery() {
    let mut c = admitted();
    let p = persist(c.verified(receipt()));
    let done = acknowledge(&mut c, &p).effects.remove(0);
    assert!(c.permits(&done));
    let cancelled = c.invalidate(binding().authority, Invalidation::Cancel);
    assert!(!c.permits(&done));
    assert!(c.permits(&Effect::Cancel(binding().attempt)));
    let mut other = binding().attempt;
    other.number += 5;
    assert!(!c.permits(&Effect::Cancel(other)));
    let p = persist(cancelled);
    acknowledge(&mut c, &p);
    let mut next = binding();
    next.attempt.number += 1;
    let p = persist(c.begin(next));
    acknowledge(&mut c, &p);
    assert_eq!(c.verified(receipt()).refusal, Some(Refusal::Binding));
}

#[test]
fn pre_rename_failure_needs_explicit_retry_and_no_begin() {
    let mut c = started();
    let token = c.notice_started(11).unwrap();
    let p = persist(c.notice_finished(token, Playback::Whole, 10));
    let failed = c.persisted(
        p.token,
        store::WriteOutcome::NotWritten(store::Fault::FileSync),
    );
    no_completion(&failed);
    assert_eq!(c.state(), State::StorageFault);
    assert!(!c.permits(&Effect::Begin(binding())));
    let retry = persist(c.retry_storage());
    assert_eq!(retry.expected, p.expected);
    assert!(matches!(
        acknowledge(&mut c, &retry).effects.as_slice(),
        [Effect::Begin(_)]
    ));
}

#[test]
fn post_rename_matching_bytes_are_not_a_durable_ack() {
    for complete in [false, true] {
        let mut c = if complete { admitted() } else { started() };
        let p = if complete {
            persist(c.verified(receipt()))
        } else {
            let n = c.notice_started(11).unwrap();
            persist(c.notice_finished(n, Playback::Whole, 10))
        };
        let failed = c.persisted(
            p.token,
            store::WriteOutcome::Indeterminate(store::Fault::DirectorySync),
        );
        assert!(
            failed
                .effects
                .iter()
                .any(|e| matches!(e, Effect::ReadStorage))
        );
        assert_eq!(c.state(), State::StorageUnknown);
        let recheck = c.storage_resolved(Some(snapshot(&p)));
        no_completion(&recheck);
        let replacement = persist(recheck);
        assert_eq!(
            replacement.expected,
            store::Expected::Digest(digest(&p.bytes))
        );
        assert_ne!(replacement.token, p.token);
        let result = acknowledge(&mut c, &replacement);
        if complete {
            assert!(matches!(
                result.effects.as_slice(),
                [Effect::Completed { .. }]
            ));
        } else {
            assert!(matches!(result.effects.as_slice(), [Effect::Begin(_)]));
        }
    }
}

#[test]
fn unknown_storage_content_is_never_overwritten() {
    let mut c = controller();
    let p = persist(c.begin(binding()));
    c.persisted(
        p.token,
        store::WriteOutcome::Indeterminate(store::Fault::DirectorySync),
    );
    let bytes = b"someone else's snapshot".to_vec();
    let result = c.storage_resolved(Some(store::Snapshot {
        digest: digest(&bytes),
        bytes,
    }));
    assert_eq!(result.refusal, Some(Refusal::StorageConflict));
    assert!(result.effects.is_empty());
    assert_eq!(c.state(), State::StorageUnknown);
    let replacement = persist(c.storage_resolved(None));
    assert_eq!(replacement.expected, store::Expected::Missing);
}

#[test]
fn invalidation_during_unknown_write_reconciles_before_tombstone() {
    let mut c = admitted();
    let p = persist(c.verified(receipt()));
    c.persisted(
        p.token,
        store::WriteOutcome::Indeterminate(store::Fault::DirectorySync),
    );
    let mut authority = binding().authority;
    authority.reset_generation += 1;
    let cancelled = c.invalidate(authority, Invalidation::Forget);
    assert!(matches!(cancelled.effects.as_slice(), [Effect::Cancel(_)]));
    let p = persist(c.storage_resolved(Some(snapshot(&p))));
    let record = Checkpoint::decode(&p.bytes).unwrap();
    assert_eq!(record.phase, Phase::Invalidated);
    assert!(record.receipt.is_none());
    no_completion(&acknowledge(&mut c, &p));
}

#[test]
fn restore_never_replays_completion_and_queries_same_attempt_after_resume() {
    let mut original = admitted();
    let p = persist(original.verified(receipt()));
    let mut c = Controller::restore(
        Config { enabled: true },
        boot(20),
        binding().authority,
        snapshot(&p),
    )
    .unwrap();
    assert_eq!(c.state(), State::RecoveryHold);
    assert_eq!(c.verified(receipt()).refusal, Some(Refusal::Phase));
    let p = persist(c.resume());
    assert!(
        matches!(acknowledge(&mut c, &p).effects.as_slice(), [Effect::Query(b)] if *b == binding())
    );
    let p = persist(c.verified(receipt()));
    assert!(matches!(
        acknowledge(&mut c, &p).effects.as_slice(),
        [Effect::Completed { .. }]
    ));
}

#[test]
fn changed_authority_on_restore_invalidates_old_completion() {
    let mut original = admitted();
    let p = persist(original.verified(receipt()));
    let mut authority = binding().authority;
    authority.reset_generation += 1;
    let mut c =
        Controller::restore(Config { enabled: true }, boot(20), authority, snapshot(&p)).unwrap();
    let p = persist(c.resume());
    assert_eq!(
        Checkpoint::decode(&p.bytes).unwrap().phase,
        Phase::Invalidated
    );
    assert!(matches!(
        acknowledge(&mut c, &p).effects.as_slice(),
        [Effect::Cancel(attempt)] if *attempt == binding().attempt
    ));
    assert_eq!(c.verified(receipt()).refusal, Some(Refusal::Binding));
}

#[test]
fn restored_notice_owed_uses_current_voice_boot() {
    let mut original = controller();
    let p = persist(original.begin(binding()));
    let mut c = Controller::restore(
        Config { enabled: true },
        boot(20),
        binding().authority,
        snapshot(&p),
    )
    .unwrap();
    let p = persist(c.resume());
    acknowledge(&mut c, &p);
    assert_eq!(c.notice_started(12).unwrap().voice_boot, boot(20));
}

#[test]
fn duplicate_progress_is_bounded_and_healthy_wait_has_no_success_timer() {
    let mut c = admitted();
    let p = persist(c.progress(binding(), Progress::Collecting));
    acknowledge(&mut c, &p);
    let before = c.checkpoint().unwrap().encode().unwrap();
    for _ in 0..10_000 {
        assert!(
            c.progress(binding(), Progress::Collecting)
                .effects
                .is_empty()
        );
    }
    assert_eq!(c.state(), State::Active(Phase::Collecting));
    assert_eq!(before, c.checkpoint().unwrap().encode().unwrap());
    assert_eq!(
        c.checkpoint().unwrap().speaking(),
        SpeakingEvidence::Unavailable
    );
}

#[test]
fn lost_replies_query_same_attempt_and_journal_stays_bounded() {
    let mut c = admitted();
    for _ in 0..100 {
        let step = c.transport_lost(binding());
        assert!(step.effects.iter().any(|e| matches!(
            e,
            Effect::Fault {
                cause: Cause::TransportLost,
                ..
            }
        )));
        let p = persist(step);
        assert!(
            matches!(acknowledge(&mut c, &p).effects.as_slice(), [Effect::Query(b)] if *b == binding())
        );
        let p = persist(c.progress(binding(), Progress::Collecting));
        acknowledge(&mut c, &p);
    }
    assert_eq!(c.checkpoint().unwrap().causes().len(), MAX_CAUSES);
    assert!(c.checkpoint().unwrap().encode().unwrap().len() <= store::MAX_BYTES);
}

#[test]
fn pending_phase_updates_coalesce_behind_one_write() {
    let mut c = admitted();
    let first = persist(c.progress(binding(), Progress::Collecting));
    assert!(
        c.progress(binding(), Progress::AwaitingLookBack)
            .effects
            .is_empty()
    );
    assert!(
        c.progress(binding(), Progress::Verifying)
            .effects
            .is_empty()
    );
    let next = persist(acknowledge(&mut c, &first));
    assert_eq!(
        Checkpoint::decode(&next.bytes).unwrap().phase,
        Phase::Verifying
    );
    acknowledge(&mut c, &next);
    assert_eq!(
        c.progress(binding(), Progress::Collecting).refusal,
        Some(Refusal::Phase)
    );
}

#[test]
fn codec_rejects_bad_version_shape_size_and_phase_receipt_mismatch() {
    let mut c = controller();
    let p = persist(c.begin(binding()));
    let mut value: serde_json::Value = serde_json::from_slice(&p.bytes).unwrap();
    value["schema"] = 2.into();
    assert_eq!(
        Checkpoint::decode(&serde_json::to_vec(&value).unwrap()),
        Err(CheckpointError::Version)
    );
    value["schema"] = 1.into();
    value["unrecognized"] = true.into();
    assert_eq!(
        Checkpoint::decode(&serde_json::to_vec(&value).unwrap()),
        Err(CheckpointError::Encoding)
    );
    assert_eq!(
        Checkpoint::decode(&vec![0; store::MAX_BYTES + 1]),
        Err(CheckpointError::Size)
    );
    assert_eq!(Checkpoint::decode(b"{"), Err(CheckpointError::Encoding));
    let mut malformed = c.checkpoint().unwrap().clone();
    malformed.receipt = Some(receipt());
    assert_eq!(malformed.encode(), Err(CheckpointError::Invariant));
}

#[test]
fn changed_persist_payload_and_wrong_digest_ack_cannot_advance() {
    let mut c = controller();
    let mut p = persist(c.begin(binding()));
    p.bytes.push(b' ');
    assert!(!c.permits(&Effect::Persist(p.clone())));
    let mut wrong = p.token.digest;
    wrong[0] ^= 1;
    let result = c.persisted(p.token, store::WriteOutcome::Durable(wrong));
    no_completion(&result);
    assert_eq!(c.state(), State::StorageUnknown);
}

#[test]
fn counter_exhaustion_cannot_complete_or_wrap() {
    let mut c = controller();
    let p = persist(c.begin(binding()));
    acknowledge(&mut c, &p);
    c.checkpoint.as_mut().unwrap().revision = u64::MAX;
    let n = c.notice_started(11).unwrap();
    let result = c.notice_finished(n, Playback::Whole, 10);
    assert_eq!(
        result.refusal,
        Some(Refusal::Checkpoint(CheckpointError::Exhausted))
    );
    assert!(result.effects.is_empty());
    assert_eq!(c.state(), State::StorageFault);
}

#[test]
fn cancellation_at_exhaustion_fences_a_late_completion() {
    let mut c = admitted();
    let p = persist(c.verified(receipt()));
    c.checkpoint.as_mut().unwrap().revision = u64::MAX;
    let result = c.invalidate(binding().authority, Invalidation::Cancel);
    no_completion(&result);
    no_completion(&acknowledge(&mut c, &p));
    assert_ne!(c.state(), State::Complete);
}

#[test]
fn maximum_receipt_and_full_journal_fit_the_combined_limit() {
    let mut c = admitted();
    for _ in 0..40 {
        let p = persist(c.transport_lost(binding()));
        acknowledge(&mut c, &p);
        let p = persist(c.progress(binding(), Progress::Collecting));
        acknowledge(&mut c, &p);
    }
    let p = persist(c.verified(receipt()));
    assert!(p.bytes.len() <= store::MAX_BYTES);
    assert_eq!(
        Checkpoint::decode(&p.bytes).unwrap().causes().len(),
        MAX_CAUSES
    );
}

#[test]
fn stale_busy_and_read_outcomes_reload_before_retry_or_completion() {
    for fault in [store::Fault::Stale, store::Fault::Busy, store::Fault::Read] {
        for attempted_is_visible in [false, true] {
            for complete in [false, true] {
                let mut c = if complete { admitted() } else { started() };
                let before = checkpoint_snapshot(&c);
                let p = if complete {
                    persist(c.verified(receipt()))
                } else {
                    let token = c.notice_started(11).unwrap();
                    persist(c.notice_finished(token, Playback::Whole, 10))
                };
                let uncertain = c.persisted(p.token, store::WriteOutcome::NotWritten(fault));
                no_completion(&uncertain);
                assert_eq!(c.state(), State::StorageUnknown);
                assert!(
                    uncertain
                        .effects
                        .iter()
                        .any(|e| matches!(e, Effect::ReadStorage))
                );
                assert!(c.permits(&Effect::ReadStorage));
                assert_eq!(c.retry_storage().refusal, Some(Refusal::Phase));
                assert!(!c.permits(&Effect::Begin(binding())));
                let actual = if attempted_is_visible {
                    snapshot(&p)
                } else {
                    before
                };
                let actual_digest = actual.digest;
                let replacement = persist(c.storage_resolved(Some(actual)));
                assert_eq!(replacement.expected, store::Expected::Digest(actual_digest));
                assert_ne!(replacement.token, p.token);
                assert!(!c.permits(&Effect::Persist(p.clone())));
                assert_eq!(
                    c.persisted(p.token, store::WriteOutcome::Durable(p.token.digest))
                        .refusal,
                    Some(Refusal::StaleStorage)
                );
                let done = acknowledge(&mut c, &replacement);
                if complete {
                    assert!(matches!(
                        done.effects.as_slice(),
                        [Effect::Completed { .. }]
                    ));
                } else {
                    assert!(
                        matches!(done.effects.as_slice(), [Effect::Begin(b)] if *b == binding())
                    );
                }
            }
        }
    }
}

#[test]
fn stale_cas_does_not_overwrite_an_unrelated_snapshot() {
    let mut c = controller();
    let p = persist(c.begin(binding()));
    c.persisted(
        p.token,
        store::WriteOutcome::NotWritten(store::Fault::Stale),
    );
    let bytes = b"unrelated canonical bytes".to_vec();
    let step = c.storage_resolved(Some(store::Snapshot {
        digest: digest(&bytes),
        bytes,
    }));
    assert_eq!(step.refusal, Some(Refusal::StorageConflict));
    assert!(step.effects.is_empty());
    assert_eq!(c.state(), State::StorageUnknown);
    assert_eq!(c.retry_storage().refusal, Some(Refusal::Phase));
}

#[test]
fn restored_invalidation_replays_only_the_exact_cancel_after_durable_resume() {
    for reason in [
        Invalidation::Cancel,
        Invalidation::Privacy,
        Invalidation::Reset,
        Invalidation::Forget,
    ] {
        let mut original = admitted();
        let mut authority = binding().authority;
        match reason {
            Invalidation::Cancel => {}
            Invalidation::Privacy => authority.privacy_epoch += 1,
            Invalidation::Reset | Invalidation::Forget => authority.reset_generation += 1,
        }
        let tombstone = persist(original.invalidate(authority, reason));
        let cancel = acknowledge(&mut original, &tombstone);
        assert!(
            matches!(cancel.effects.as_slice(), [Effect::Cancel(a)] if *a == binding().attempt)
        );
        // The tombstone survived, but the earlier Cancel delivery did not.
        let mut restored = Controller::restore(
            Config { enabled: true },
            boot(20),
            authority,
            snapshot(&tombstone),
        )
        .unwrap();
        assert!(!restored.permits(&Effect::Cancel(binding().attempt)));
        let resume = restored.resume();
        assert!(matches!(resume.effects.as_slice(), [Effect::Persist(_)]));
        let p = persist(resume);
        let replay = acknowledge(&mut restored, &p);
        assert!(
            matches!(replay.effects.as_slice(), [Effect::Cancel(a)] if *a == binding().attempt)
        );
        assert!(restored.permits(&replay.effects[0]));
        assert!(!restored.permits(&Effect::Begin(binding())));
        no_completion(&replay);
        assert_eq!(restored.resume().refusal, Some(Refusal::Phase));
    }
}

#[test]
fn queued_faults_are_fenced_by_new_failures_and_invalidation() {
    for reason in [
        Invalidation::Cancel,
        Invalidation::Privacy,
        Invalidation::Reset,
    ] {
        let mut c = admitted();
        let lost = c.transport_lost(binding());
        let transport_fault = fault_effect(&lost);
        assert!(c.permits(&transport_fault));
        let p = persist(lost);
        let failed = c.persisted(
            p.token,
            store::WriteOutcome::NotWritten(store::Fault::FileSync),
        );
        let old_storage_fault = fault_effect(&failed);
        assert!(!c.permits(&transport_fault));
        assert!(c.permits(&old_storage_fault));
        let mut authority = binding().authority;
        match reason {
            Invalidation::Privacy => authority.privacy_epoch += 1,
            Invalidation::Reset => authority.reset_generation += 1,
            _ => {}
        }
        c.invalidate(authority, reason);
        assert!(!c.permits(&transport_fault));
        assert!(!c.permits(&old_storage_fault));
        let tombstone = persist(c.retry_storage());
        let failed = c.persisted(
            tombstone.token,
            store::WriteOutcome::NotWritten(store::Fault::FileSync),
        );
        let current = fault_effect(&failed);
        assert!(c.permits(&current));
        assert!(!c.permits(&old_storage_fault));
        let mut tampered = current;
        if let Effect::Fault { cause, .. } = &mut tampered {
            *cause = Cause::TransportLost;
        }
        assert!(!c.permits(&tampered));
    }
}

#[test]
fn exhausted_invalidation_still_revokes_the_current_fault_token() {
    for reject_proof in [false, true] {
        let mut c = admitted();
        c.checkpoint.as_mut().unwrap().revision = u64::MAX - 1;
        let step = c.transport_lost(binding());
        let queued = fault_effect(&step);
        assert!(c.permits(&queued));
        let result = if reject_proof {
            let mut invalid = receipt();
            invalid.proof.verification[0].score = 0.1;
            c.verified(invalid)
        } else {
            c.invalidate(binding().authority, Invalidation::Cancel)
        };
        assert_eq!(
            result.refusal,
            Some(Refusal::Checkpoint(CheckpointError::Exhausted))
        );
        assert!(
            !result
                .effects
                .iter()
                .any(|effect| matches!(effect, Effect::Fault { .. }))
        );
        assert!(!c.permits(&queued));
    }
}

#[test]
fn explicit_query_retry_emits_one_intent_without_mutation_or_journal_growth() {
    let mut c = admitted();
    assert_eq!(c.retry_query(binding()).refusal, Some(Refusal::Phase));
    let p = persist(c.transport_lost(binding()));
    assert_eq!(c.retry_query(binding()).refusal, Some(Refusal::Phase));
    acknowledge(&mut c, &p);
    let before = c.checkpoint().unwrap().encode().unwrap();
    for _ in 0..10_000 {
        let step = c.retry_query(binding());
        assert!(matches!(step.effects.as_slice(), [Effect::Query(b)] if *b == binding()));
        assert!(c.permits(&step.effects[0]));
    }
    assert_eq!(c.checkpoint().unwrap().encode().unwrap(), before);
    assert!(c.flight.is_none());
    let mut wrong = binding();
    wrong.target[0] ^= 1;
    assert_eq!(c.retry_query(wrong).refusal, Some(Refusal::Binding));
    let p = persist(c.progress(binding(), Progress::Collecting));
    assert_eq!(c.retry_query(binding()).refusal, Some(Refusal::Phase));
    acknowledge(&mut c, &p);
    assert_eq!(c.retry_query(binding()).refusal, Some(Refusal::Phase));
}

#[test]
fn reconciliation_preserves_the_exact_known_receipt_and_rejects_conflicts() {
    let mut original = admitted();
    let committed = persist(original.verified(receipt()));
    let mut c = Controller::restore(
        Config { enabled: true },
        boot(20),
        binding().authority,
        snapshot(&committed),
    )
    .unwrap();
    let p = persist(c.resume());
    acknowledge(&mut c, &p);
    let before = c.checkpoint().unwrap().encode().unwrap();
    let known = serde_json::to_vec(c.checkpoint().unwrap().receipt.as_ref().unwrap()).unwrap();
    for progress in [
        Progress::Collecting,
        Progress::AwaitingLookBack,
        Progress::Verifying,
        Progress::CommitPending,
    ] {
        assert_eq!(
            c.progress(binding(), progress).refusal,
            Some(Refusal::ReceiptConflict)
        );
        assert_eq!(c.checkpoint().unwrap().encode().unwrap(), before);
    }
    for field in 0..4 {
        let mut conflict = receipt();
        match field {
            0 => conflict.receipt_id = boot(30),
            1 => conflict.proof.verification[0].score = 0.81,
            2 => conflict.proof.verification[0].score = 0.1,
            _ => conflict.committed_identity_revision += 1,
        }
        let step = c.verified(conflict);
        assert_eq!(step.refusal, Some(Refusal::ReceiptConflict));
        assert!(step.effects.is_empty());
        assert_eq!(c.checkpoint().unwrap().encode().unwrap(), before);
    }
    assert_eq!(
        c.absent(Absent::authoritative(binding())).refusal,
        Some(Refusal::ReceiptConflict)
    );
    assert!(c.transport_lost(binding()).effects.is_empty());
    assert!(matches!(
        c.retry_query(binding()).effects.as_slice(),
        [Effect::Query(_)]
    ));
    assert_eq!(c.checkpoint().unwrap().encode().unwrap(), before);
    let p = persist(c.verified(receipt()));
    assert_eq!(
        serde_json::to_vec(c.checkpoint().unwrap().receipt.as_ref().unwrap()).unwrap(),
        known
    );
    let result = acknowledge(&mut c, &p);
    assert!(matches!(
        result.effects.as_slice(),
        [Effect::Completed { .. }]
    ));
}

#[test]
fn authoritative_absence_redispatches_the_same_binding_only_after_durability() {
    let mut c = admitted();
    assert_eq!(
        c.absent(Absent::authoritative(binding())).refusal,
        Some(Refusal::Phase)
    );
    let p = persist(c.transport_lost(binding()));
    assert_eq!(
        c.absent(Absent::authoritative(binding())).refusal,
        Some(Refusal::Phase)
    );
    acknowledge(&mut c, &p);
    let mut wrong = binding();
    wrong.gallery_revision += 1;
    assert_eq!(
        c.absent(Absent::authoritative(wrong)).refusal,
        Some(Refusal::Binding)
    );
    let p = persist(c.absent(Absent::authoritative(binding())));
    let record = Checkpoint::decode(&p.bytes).unwrap();
    assert_eq!(record.phase, Phase::DispatchPending);
    assert_eq!(record.binding, binding());
    assert!(record.notice.is_some());
    assert!(record.receipt.is_none());
    assert!(!c.permits(&Effect::Begin(binding())));
    assert!(!c.permits(&Effect::Query(binding())));
    assert_eq!(c.verified(receipt()).refusal, Some(Refusal::Phase));
    let step = acknowledge(&mut c, &p);
    assert!(matches!(step.effects.as_slice(), [Effect::Begin(b)] if *b == binding()));
    assert!(c.permits(&step.effects[0]));
    assert_eq!(
        c.absent(Absent::authoritative(binding())).refusal,
        Some(Refusal::Phase)
    );
    assert_eq!(c.begin(binding()).refusal, Some(Refusal::Busy));
}

#[test]
fn crash_after_absent_intent_queries_before_redispatching() {
    let mut original = admitted();
    let p = persist(original.transport_lost(binding()));
    acknowledge(&mut original, &p);
    let p = persist(original.absent(Absent::authoritative(binding())));
    let mut c = Controller::restore(
        Config { enabled: true },
        boot(20),
        binding().authority,
        snapshot(&p),
    )
    .unwrap();
    let p = persist(c.resume());
    let step = acknowledge(&mut c, &p);
    assert!(matches!(step.effects.as_slice(), [Effect::Query(b)] if *b == binding()));
    assert!(!c.permits(&Effect::Begin(binding())));
    let p = persist(c.absent(Absent::authoritative(binding())));
    assert!(
        matches!(acknowledge(&mut c, &p).effects.as_slice(), [Effect::Begin(b)] if *b == binding())
    );
}

#[test]
fn lost_storage_result_requires_exact_quiescence_and_a_new_durable_write() {
    for attempted_is_visible in [false, true] {
        let mut c = controller();
        let p = persist(c.begin(binding()));
        assert_eq!(c.state(), State::Saving);
        assert_eq!(c.storage_resolved(None).refusal, Some(Refusal::Phase));
        let mut wrong = p.token;
        wrong.revision += 1;
        assert_eq!(
            c.storage_result_lost(ExecutorQuiescent::after_stopped_and_drained(wrong))
                .refusal,
            Some(Refusal::StaleStorage)
        );
        assert!(c.permits(&Effect::Persist(p.clone())));
        let lost = c.storage_result_lost(ExecutorQuiescent::after_stopped_and_drained(p.token));
        assert_eq!(c.state(), State::StorageUnknown);
        assert!(
            lost.effects
                .iter()
                .any(|e| matches!(e, Effect::ReadStorage))
        );
        assert!(!lost.effects.iter().any(|e| matches!(e, Effect::Persist(_))));
        assert!(!c.permits(&Effect::Persist(p.clone())));
        assert_eq!(
            c.persisted(p.token, store::WriteOutcome::Durable(p.token.digest))
                .refusal,
            Some(Refusal::StaleStorage)
        );
        let actual = attempted_is_visible.then(|| snapshot(&p));
        let rewrite = persist(c.storage_resolved(actual));
        assert_ne!(rewrite.token, p.token);
        assert_eq!(
            rewrite.expected,
            if attempted_is_visible {
                store::Expected::Digest(p.token.digest)
            } else {
                store::Expected::Missing
            }
        );
        assert_eq!(
            c.storage_result_lost(ExecutorQuiescent::after_stopped_and_drained(p.token))
                .refusal,
            Some(Refusal::StaleStorage)
        );
        assert!(matches!(
            acknowledge(&mut c, &rewrite).effects.as_slice(),
            [Effect::NoticeOwed(_)]
        ));
    }
}

#[test]
fn lost_storage_result_after_privacy_closure_rewrites_only_a_tombstone() {
    let mut c = admitted();
    let p = persist(c.verified(receipt()));
    let mut authority = binding().authority;
    authority.privacy_epoch += 1;
    let cancelled = c.invalidate(authority, Invalidation::Privacy);
    assert!(matches!(cancelled.effects.as_slice(), [Effect::Cancel(_)]));
    let lost = c.storage_result_lost(ExecutorQuiescent::after_stopped_and_drained(p.token));
    no_completion(&lost);
    assert!(!c.permits(&Effect::Persist(p.clone())));
    let tombstone = persist(c.storage_resolved(Some(snapshot(&p))));
    let record = Checkpoint::decode(&tombstone.bytes).unwrap();
    assert_eq!(record.phase, Phase::Invalidated);
    assert!(record.receipt.is_none() && record.notice.is_none());
    let result = acknowledge(&mut c, &tombstone);
    assert!(matches!(result.effects.as_slice(), [Effect::Cancel(a)] if *a == binding().attempt));
    no_completion(&result);
}

#[test]
fn identical_restore_bytes_do_not_share_write_or_fault_tokens_across_boots() {
    let base = checkpoint_snapshot(&started());
    let mut first = Controller::restore(
        Config { enabled: true },
        boot(20),
        binding().authority,
        base.clone(),
    )
    .unwrap();
    let mut second = Controller::restore(
        Config { enabled: true },
        boot(21),
        binding().authority,
        base,
    )
    .unwrap();
    let a = persist(first.resume());
    let b = persist(second.resume());
    assert_eq!(a.bytes, b.bytes);
    assert_eq!(a.expected, b.expected);
    assert_ne!(a.token, b.token);
    assert_eq!(
        second
            .storage_result_lost(ExecutorQuiescent::after_stopped_and_drained(a.token))
            .refusal,
        Some(Refusal::StaleStorage)
    );
    assert_eq!(
        second
            .persisted(a.token, store::WriteOutcome::Durable(a.token.digest))
            .refusal,
        Some(Refusal::StaleStorage)
    );
    let first_fault = fault_effect(&first.persisted(
        a.token,
        store::WriteOutcome::NotWritten(store::Fault::FileSync),
    ));
    let second_fault = fault_effect(&second.persisted(
        b.token,
        store::WriteOutcome::NotWritten(store::Fault::FileSync),
    ));
    assert!(first.permits(&first_fault));
    assert!(second.permits(&second_fault));
    assert!(!second.permits(&first_fault));
}

#[test]
fn disabled_recovery_entry_points_emit_nothing() {
    let p = persist(controller().begin(binding()));
    let mut c = Controller::new(Config::default(), boot(20), binding().authority);
    assert!(c.retry_query(binding()).effects.is_empty());
    assert!(
        c.absent(Absent::authoritative(binding()))
            .effects
            .is_empty()
    );
    assert!(
        c.storage_result_lost(ExecutorQuiescent::after_stopped_and_drained(p.token))
            .effects
            .is_empty()
    );
    assert_eq!(c.state(), State::Disabled);
}

fn cue_ticket(cue: proof::Cue) -> proof::CueTicket {
    proof::CueTicket {
        binding: binding(),
        cue,
        sequence: cue.sequence(),
    }
}

fn cue_ready(c: &mut Controller, cue: proof::Cue) -> CueToken {
    let ticket = cue_ticket(cue);
    let owed = persist(c.cue_owed(ticket));
    assert!(!c.permits(&Effect::CueOwed(ticket)));
    assert!(
        matches!(acknowledge(c, &owed).effects.as_slice(), [Effect::CueOwed(t)] if *t == ticket)
    );
    let started = persist(c.cue_started(ticket));
    match acknowledge(c, &started).effects.as_slice() {
        [Effect::CueReady(token)] => *token,
        _ => panic!("one durable cue permission"),
    }
}

#[test]
fn cancellation_preserves_original_full_binding_across_authority_change_and_crash() {
    let mut c = admitted();
    let mut next = binding().authority;
    next.privacy_epoch += 1;
    let p = persist(c.invalidate(next, Invalidation::Privacy));
    acknowledge(&mut c, &p);
    assert_eq!(c.checkpoint().unwrap().cancel_binding(), Some(&binding()));
    let mut restored = Controller::restore(
        Config { enabled: true },
        boot(20),
        next,
        store::Snapshot {
            digest: digest(&p.bytes),
            bytes: p.bytes,
        },
    )
    .unwrap();
    assert_eq!(
        restored.checkpoint().unwrap().cancel_binding(),
        Some(&binding())
    );
    let p = persist(restored.resume());
    assert!(
        matches!(acknowledge(&mut restored, &p).effects.as_slice(), [Effect::Cancel(a)] if *a == binding().attempt)
    );
}

#[test]
fn restored_new_authority_records_original_cancel_binding_before_rewriting() {
    let mut c = admitted();
    let p = persist(c.transport_lost(binding()));
    acknowledge(&mut c, &p);
    let mut authority = binding().authority;
    authority.reset_generation += 1;
    let restored = Controller::restore(
        Config { enabled: true },
        boot(20),
        authority,
        store::Snapshot {
            digest: digest(&p.bytes),
            bytes: p.bytes,
        },
    )
    .unwrap();
    assert_eq!(
        restored.checkpoint().unwrap().cancel_binding(),
        Some(&binding())
    );
    assert_eq!(
        restored.checkpoint().unwrap().binding().authority,
        authority
    );
}

#[test]
fn cue_requires_two_durable_permissions_and_exact_whole_ack_before_transport() {
    let mut c = admitted();
    let token = cue_ready(&mut c, proof::Cue::Closer);
    assert!(c.permits(&Effect::CueReady(token)));
    let p = persist(c.cue_finished(token, Playback::Whole, 42, 800));
    let playback = proof::WholePlayback {
        voice_boot: boot(1),
        turn: 42,
        revision: token.revision,
        finished_us: 800,
    };
    let effect = Effect::CueWhole {
        ticket: token.ticket,
        playback,
    };
    assert!(!c.permits(&effect));
    let ack = acknowledge(&mut c, &p);
    assert!(
        matches!(ack.effects.as_slice(), [Effect::CueWhole { ticket, playback: p }] if *ticket == token.ticket && *p == playback)
    );
    assert!(c.permits(&effect));
    let restored = Controller::restore(
        Config { enabled: true },
        boot(20),
        binding().authority,
        store::Snapshot {
            digest: digest(&p.bytes),
            bytes: p.bytes,
        },
    )
    .unwrap();
    assert_eq!(
        restored
            .checkpoint()
            .unwrap()
            .cue(proof::Cue::Closer)
            .unwrap()
            .whole,
        Some(playback)
    );
}

#[test]
fn crash_after_started_cannot_prove_whole_or_authorize_repeat_in_fresh_boot() {
    let mut c = admitted();
    let token = cue_ready(&mut c, proof::Cue::Closer);
    let bytes = c.checkpoint().unwrap().encode().unwrap();
    let mut restored = Controller::restore(
        Config { enabled: true },
        boot(20),
        binding().authority,
        store::Snapshot {
            digest: digest(&bytes),
            bytes,
        },
    )
    .unwrap();
    let p = persist(restored.resume());
    acknowledge(&mut restored, &p);
    assert_eq!(
        restored
            .checkpoint()
            .unwrap()
            .cue(proof::Cue::Closer)
            .unwrap()
            .state,
        CueState::Started
    );
    assert!(!restored.permits(&Effect::CueReady(token)));
    assert_eq!(
        restored.cue_started(token.ticket).refusal,
        Some(Refusal::Playback)
    );
    assert_eq!(
        restored
            .cue_finished(token, Playback::Whole, 42, 800)
            .refusal,
        Some(Refusal::Playback)
    );
}

#[test]
fn crash_after_owed_can_start_once_but_cut_never_becomes_whole() {
    let mut c = admitted();
    let ticket = cue_ticket(proof::Cue::Closer);
    let p = persist(c.cue_owed(ticket));
    acknowledge(&mut c, &p);
    let mut restored = Controller::restore(
        Config { enabled: true },
        boot(20),
        binding().authority,
        store::Snapshot {
            digest: digest(&p.bytes),
            bytes: p.bytes,
        },
    )
    .unwrap();
    let resume = persist(restored.resume());
    acknowledge(&mut restored, &resume);
    let p = persist(restored.cue_started(ticket));
    let ack = acknowledge(&mut restored, &p);
    let [Effect::CueReady(token)] = ack.effects.as_slice() else {
        panic!();
    };
    let p = persist(restored.cue_finished(*token, Playback::Cut, 45, 900));
    let ack = acknowledge(&mut restored, &p);
    assert!(matches!(ack.effects.as_slice(), [Effect::CueIncomplete(t)] if *t == ticket));
    let record = restored
        .checkpoint()
        .unwrap()
        .cue(proof::Cue::Closer)
        .unwrap();
    assert_eq!(record.state, CueState::Incomplete);
    assert!(record.whole.is_none());
    assert_eq!(
        restored.cue_started(ticket).refusal,
        Some(Refusal::Playback)
    );
}

#[test]
fn stale_cue_write_ack_after_privacy_only_emits_tombstone_then_exact_cancel() {
    let mut c = admitted();
    let owed = persist(c.cue_owed(cue_ticket(proof::Cue::Closer)));
    let mut next = binding().authority;
    next.privacy_epoch += 1;
    let _ = c.invalidate(next, Invalidation::Privacy);
    let ack = acknowledge(&mut c, &owed);
    let tombstone = persist(ack);
    assert!(c.checkpoint().unwrap().cue(proof::Cue::Closer).is_none());
    assert!(
        matches!(acknowledge(&mut c, &tombstone).effects.as_slice(), [Effect::Cancel(a)] if *a == binding().attempt)
    );
    assert_eq!(c.checkpoint().unwrap().cancel_binding(), Some(&binding()));
}

#[test]
fn cue_order_and_cancel_scope_are_validated_in_bounded_checkpoint() {
    let mut c = admitted();
    assert_eq!(
        c.cue_owed(cue_ticket(proof::Cue::Turn)).refusal,
        Some(Refusal::Phase)
    );
    let token = cue_ready(&mut c, proof::Cue::Closer);
    let p = persist(c.cue_finished(token, Playback::Whole, 42, 800));
    acknowledge(&mut c, &p);
    let token = cue_ready(&mut c, proof::Cue::Turn);
    let p = persist(c.cue_finished(token, Playback::Whole, 43, 900));
    acknowledge(&mut c, &p);
    assert!(p.bytes.len() < store::MAX_BYTES);
    let mut cp = c.checkpoint().unwrap().clone();
    cp.cues[0] = None;
    assert_eq!(cp.encode(), Err(CheckpointError::Invariant));
    let p = persist(c.invalidate(binding().authority, Invalidation::Cancel));
    acknowledge(&mut c, &p);
    let mut cp = c.checkpoint().unwrap().clone();
    cp.cancel_binding.as_mut().unwrap().target = [99; 32];
    assert_eq!(cp.encode(), Err(CheckpointError::Invariant));
}
