//! Output-only evidence has no microphone or provider-turn surrogate.
use super::*;
use lamp_schedule::{
    delivery::QualifiedClosedCompletion,
    protocol::{ClosedClaim, ExplicitRequest},
};

fn requested_timer() -> (Engine<Disk>, PendingEvidence) {
    let mut engine = engine(Disk::default());
    let set = engine
        .answer(
            Request::SetRequested {
                guard: guard(&engine, "direct-set"),
                text: PRIVATE_TEXT.into(),
                when: When::After { seconds: 1 },
                person: None,
                origin: ExplicitRequest {
                    worker_boot: "07".repeat(16),
                    provider_session: 2,
                    request: 3,
                    call_id: "original".into(),
                    issued_us: 1,
                },
            },
            &now(0),
        )
        .unwrap();
    let pending = pending(&mut engine, set["id"].as_u64().unwrap(), 1000);
    (engine, pending)
}
fn closed_proof(token: &PreparedToken) -> QualifiedClosedCompletion {
    QualifiedClosedCompletion {
        correlation: token.correlation.clone(),
        output_boot: [7; 16],
        output_sequence: 1,
        manifest: [8; 32],
        expected_frames: 24_000,
        accepted_frames: 24_000,
        final_epoch: 0,
        final_frame: 24_000,
    }
}
fn reserved(
    engine: &mut Engine<Disk>,
    token: &PreparedToken,
    original: &PendingEvidence,
) -> PendingEvidence {
    engine
        .answer(
            Request::ClaimClosed {
                guard: guard(engine, "reserve"),
                id: token.key.id,
                delivery: token.key.delivery,
                set_request: original.request_id().into(),
                claim: ClosedClaim {
                    consumer_session: token.correlation.consumer_session.clone(),
                    sequence: token.correlation.sequence,
                    attempt: token.attempt,
                },
            },
            &now(1000),
        )
        .unwrap();
    pending(engine, token.key.id, 1000)
}

#[test]
fn legacy_prepare_cannot_be_promoted_to_closed_output() {
    let (_, pending) = timer();
    let mut ledger = ledger(Disk::default());
    let token = ledger.prepare(&pending, correlation(1)).unwrap();
    assert_eq!(
        ledger.reserve_closed(&token).unwrap_err().code,
        "not_prepared_requested"
    );
    assert_eq!(
        ledger
            .complete_closed(&token, &closed_proof(&token))
            .unwrap_err()
            .code,
        "invalid_closed_completion"
    );
}

#[test]
fn whole_manifest_and_exact_attempt_are_required_before_ack() {
    let (_, pending) = requested_timer();
    let mut ledger = ledger(Disk::default());
    let token = ledger.prepare(&pending, correlation(1)).unwrap();
    ledger.reserve_closed(&token).unwrap();
    for fault in 0..7 {
        let mut p = closed_proof(&token);
        match fault {
            0 => p.accepted_frames -= 1,
            1 => p.accepted_frames += 1,
            2 => p.final_frame -= 1,
            3 => p.manifest = [0; 32],
            4 => p.output_boot = [0; 16],
            5 => p.correlation.sequence += 1,
            _ => {
                p.expected_frames = 24_000 * 21 + 1;
                p.accepted_frames = p.expected_frames;
                p.final_frame = p.expected_frames;
            }
        }
        assert_eq!(
            ledger.complete_closed(&token, &p).unwrap_err().code,
            "invalid_closed_completion"
        );
        assert!(ledger.pending_ack(&token.key).unwrap().is_none());
    }
    assert_eq!(
        ledger.complete(&token, &proof(&token)).unwrap_err().code,
        "wrong_completion_kind"
    );
    assert_eq!(
        ledger.mark_rung_untold(&token).unwrap_err().code,
        "not_prepared"
    );
    assert_eq!(
        ledger
            .retry_interrupted(&token, &pending, &retirement(&token), correlation(2))
            .unwrap_err()
            .code,
        "not_prepared"
    );
    assert!(
        ledger
            .view(&token.key)
            .unwrap()
            .unwrap()
            .completed_token()
            .is_none()
    );
}

#[test]
fn completed_closed_attempt_reopens_and_recovers_ack_without_new_admission() {
    let (mut engine, initial) = requested_timer();
    let disk = Disk::default();
    let mut ledger = ledger(disk.clone());
    let token = ledger.prepare(&initial, correlation(1)).unwrap();
    ledger.reserve_closed(&token).unwrap();
    let pending = reserved(&mut engine, &token, &initial);
    assert!(pending.explicit());
    assert!(pending.closed_claim().is_some());
    let proof = closed_proof(&token);
    let complete = ledger.complete_closed(&token, &proof).unwrap();
    let writes = disk.writes();
    assert_eq!(ledger.complete_closed(&token, &proof).unwrap(), complete);
    assert_eq!(disk.writes(), writes);
    assert_eq!(disk.json()["schema"], 4);
    let entry = ledger.view(&token.key).unwrap().unwrap();
    assert!(entry.completion.is_none());
    assert_eq!(entry.closed_completion, Some(proof));
    drop(ledger);
    let mut ledger = super::ledger(disk.clone());
    assert_eq!(
        ledger.prepare(&pending, correlation(2)).unwrap_err().code,
        "already_known"
    );
    let complete = ledger
        .view(&token.key)
        .unwrap()
        .unwrap()
        .completed_token()
        .unwrap();
    let ack = ledger.plan_ack(&complete, &pending).unwrap();
    // The reply is lost after Schedule commits; reopen both sides of the receipt.
    let response = engine.answer(ack.request.clone(), &now(1000)).unwrap();
    drop(ledger);
    let mut ledger = super::ledger(disk);
    let kept = ledger.pending_ack(&token.key).unwrap().unwrap();
    assert_eq!(kept, ack);
    let replayed_receipt = engine.answer(kept.request.clone(), &now(1000)).unwrap();
    assert_eq!(replayed_receipt, response);
    assert!(matches!(
        ledger
            .reconcile(
                &token.key,
                &Evidence::Ack(AckEvidence::from_reply(&kept, &replayed_receipt).unwrap())
            )
            .unwrap(),
        Reconciled::Resolved(Resolution::AckConfirmed { .. })
    ));
}

#[test]
fn completion_commit_failures_hold_or_recover_proof_never_replay() {
    for failure in [Failure::Before, Failure::After] {
        let (_, pending) = requested_timer();
        let disk = Disk::default();
        let mut ledger = ledger(disk.clone());
        let token = ledger.prepare(&pending, correlation(1)).unwrap();
        ledger.reserve_closed(&token).unwrap();
        disk.fail(failure);
        assert!(
            ledger
                .complete_closed(&token, &closed_proof(&token))
                .is_err()
        );
        assert!(ledger.failed());
        drop(ledger);
        let mut ledger = super::ledger(disk);
        let entry = ledger.view(&token.key).unwrap().unwrap();
        assert!(entry.closed_reserved);
        assert_eq!(entry.has_completion(), matches!(failure, Failure::After));
        assert_eq!(
            ledger.prepare(&pending, correlation(2)).unwrap_err().code,
            "already_known"
        );
        assert!(
            ledger
                .retry_interrupted(&token, &pending, &retirement(&token), correlation(2))
                .is_err()
        );
    }
}
