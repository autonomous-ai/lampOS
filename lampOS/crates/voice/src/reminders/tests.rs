//! Real anonymous IPC and claim transfer around the parent state owner.
//! No Schedule, provider, microphone or acoustic outcome is inferred here.
use super::*;
use lamp_schedule::delivery::{Correlation, DeliveryKey, RetirementBasis};
use lamp_turn_owner::{
    AdmissionState, AdmittedInput, BootId, CaptureState, Controller, MonoTime, Permission,
};
use std::{
    fs,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

const AT: u64 = 10_000_000;
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Test {
    parent: Reminders,
    worker: transport::WorkerTransport,
    directory: PathBuf,
}
impl Test {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "schedule-parent-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let (transport, worker) = transport::test_pair(&directory.join("claim")).unwrap();
        let parent = Reminders {
            transport,
            availability: availability::Mailbox::available_for_test(),
            owed: None,
            owed_key_told: None,
            offer: None,
            active: None,
            closed_active: None,
            unadmitted: None,
            sent: false,
            failed: false,
            by_skill: false,
            owed_told: None,
            said_at_us: None,
            notice_owed: false,
            cut_last: None,
            stop_owed: None,
            upcoming: None,
            link_waits: false,
            link_back_owed: false,
        };
        Self {
            parent,
            worker,
            directory,
        }
    }
    fn send(&mut self, message: FromWorker, at: u64) {
        assert!(self.worker.send(&message).unwrap());
        // A poll reads for at most `POLL_TARGET_US` (2 ms) of the host's
        // time, so a test thread stalled past it on a loaded host reads
        // nothing in that poll (#1569 row 74). Polled again until one poll is
        // shorter than that, and so read all there was; a second poll sends
        // nothing again.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let began = std::time::Instant::now();
            self.parent.poll(at);
            assert!(!self.parent.failed);
            if began.elapsed().as_micros() < u128::from(super::POLL_TARGET_US) {
                break;
            }
            assert!(
                std::time::Instant::now() < until,
                "no poll within its budget in 5 s"
            );
        }
    }
    fn offer(&mut self, offer: Offer, at: u64) {
        self.send(FromWorker::Offer { offer }, at);
    }
    fn command(&mut self) -> Option<ToWorker> {
        self.worker.receive().unwrap()
    }
}
impl Drop for Test {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.directory).unwrap();
    }
}
fn offer() -> Offer {
    Offer {
        closed_output: false,
        token: PreparedToken {
            key: DeliveryKey {
                store_id: "0123456789abcdef0123456789abcdef".into(),
                id: 3,
                delivery: 2,
            },
            attempt: 1,
            correlation: Correlation {
                consumer_session: "parent-test".into(),
                sequence: 1,
            },
        },
        text: "The kettle timer is due.".into(),
        late: false,
        late_by_ms: None,
        observed_at_us: AT,
        expires_at_us: AT + LEASE_US,
        also: Vec::new(),
        due_local: Vec::new(),
        again: false,
        timer: false,
        rung_offline: false,
    }
}

#[test]
fn muted_one_off_observation_owes_health_but_grants_no_speech() {
    let mut test = Test::new();
    test.parent
        .availability(Availability::Unknown, Some(Muted::Software), AT);
    test.send(
        FromWorker::Owed {
            key: offer().token.key,
            observed_at_us: AT,
            expires_at_us: AT + LEASE_US,
        },
        AT,
    );
    assert!(test.parent.offer(AT).is_none());
    assert_eq!(test.parent.owed_while_muted(AT), Some(true));
    assert_eq!(test.parent.owed_while_muted(AT + 1), Some(false));
    test.send(FromWorker::Idle {}, AT + 2);
    assert_eq!(
        test.parent.owed_while_muted(AT + 2),
        None,
        "the child withdrew the owed observation before its lease expired"
    );
    assert_eq!(test.parent.owed_while_muted(AT + LEASE_US), None);
    assert!(!matches!(test.command(), Some(ToWorker::Complete { .. })));
}

#[test]
fn unknown_presence_blocks_new_admission_but_does_not_revoke_an_owned_reminder() {
    let mut test = Test::new();
    let first = offer();
    test.offer(first.clone(), AT);
    let (owner, privacy) = owner(1);
    let _receipt = test.parent.admitted(first, owner, privacy, 1);
    test.parent
        .availability(Availability::Unknown, None, AT + 10);
    assert!(test.parent.active_valid(owner, AT + 10));
    assert!(test.parent.offer(AT + 10).is_none());
    test.parent.availability(Availability::Away, None, AT + 20);
    assert!(!test.parent.active_valid(owner, AT + 20));
}

/// #7642: an offer from a build before `timer` is a reminder's, and a
/// reminder's offer is sent as before, with no `timer` key.
#[test]
fn an_offer_without_timer_is_a_reminders_and_sent_as_before() {
    let sent = serde_json::to_value(offer()).unwrap();
    assert!(sent.get("timer").is_none(), "{sent}");
    let read: Offer = serde_json::from_value(sent).unwrap();
    assert!(!read.timer);
    let timer = serde_json::to_value(Offer {
        timer: true,
        ..offer()
    })
    .unwrap();
    assert_eq!(timer["timer"], true);
    assert!(serde_json::from_value::<Offer>(timer).unwrap().timer);
}

fn owner(boot: u8) -> (TurnOwner, u64) {
    let at = MonoTime::from_micros(AT);
    let until = MonoTime::from_micros(AT + LEASE_US);
    let mut controller = Controller::new(BootId::new([boot; 16]).unwrap(), at);
    controller
        .set_microphone_permission(at, Permission::Allowed)
        .unwrap();
    controller
        .set_capture(at, CaptureState::RetainingUntil(until))
        .unwrap();
    controller
        .set_admission(at, AdmissionState::OpenUntil(until))
        .unwrap();
    let turn = controller.admit(at, AdmittedInput::NewTurn).unwrap();
    (
        turn,
        controller.snapshot(at).unwrap().microphone_generation(),
    )
}

#[test]
fn offered_lease_is_bounded_and_does_not_gain_age_from_parent_poll() {
    let mut test = Test::new();
    let valid = offer();
    test.offer(valid.clone(), AT);
    assert!(test.parent.offer(AT + LEASE_US - 1).is_some());
    test.parent.poll(AT + LEASE_US);
    assert!(test.parent.offer(AT + LEASE_US).is_none());
    assert!(test.command().is_none());
    for index in 0..7 {
        let mut bad = valid.clone();
        match index {
            0 => bad.expires_at_us += 1,
            1 => bad.observed_at_us += 1,
            2 => bad.token.attempt = 0,
            3 => bad.text = "x".repeat(301),
            4 => bad.text = "  ".into(),
            5 => bad.text = "line\nbreak".into(),
            _ => bad.token.key.delivery = 0,
        }
        test.offer(bad, AT);
        assert!(test.parent.offer(AT).is_none());
    }
}

#[test]
fn withdrawal_before_admission_retires_exact_attempt_and_waits_for_settlement() {
    let mut test = Test::new();
    let first = offer();
    test.offer(first.clone(), AT);
    test.send(
        FromWorker::Withdraw {
            token: first.token.clone(),
        },
        AT,
    );
    let Some(ToWorker::Retire { token, proof, .. }) = test.command() else {
        panic!("missing retirement")
    };
    assert_eq!(token, first.token);
    assert_eq!(proof.correlation, token.correlation);
    assert_eq!(proof.retired_by_session, token.correlation.consumer_session);
    assert!(matches!(proof.basis, RetirementBasis::NeverAdmitted {}));
    test.offer(first.clone(), AT);
    assert!(test.parent.offer(AT).is_none());
    assert!(
        test.command().is_none(),
        "one settlement packet per attempt"
    );
    let mut wrong = first.token.clone();
    wrong.attempt += 1;
    test.send(FromWorker::Settled { token: wrong }, AT);
    assert!(test.parent.unadmitted.is_some());
    test.send(FromWorker::Settled { token: first.token }, AT);
    assert!(test.parent.unadmitted.is_none());
    assert!(
        test.parent.offer(AT).is_none(),
        "old lease is discarded after settlement"
    );
}

#[test]
fn active_lease_is_exact_and_does_not_revoke_an_unrelated_person_turn() {
    let mut test = Test::new();
    let first = offer();
    test.offer(first.clone(), AT);
    let (turn, privacy) = owner(1);
    let receipt = test.parent.admitted(first.clone(), turn, privacy, 7);
    assert!(test.parent.offer(AT).is_none());
    assert!(test.parent.active_valid(turn, AT));
    let mut later = first.clone();
    later.observed_at_us += 100;
    later.expires_at_us += 100;
    test.offer(later.clone(), AT + 100);
    assert!(test.parent.active_valid(turn, AT + LEASE_US + 1));
    later.token.correlation.sequence += 1;
    later.observed_at_us += 100;
    later.expires_at_us += 100;
    test.offer(later.clone(), AT + 200);
    assert!(!test.parent.active_valid(turn, AT + LEASE_US + 100));
    assert!(test.parent.active_valid(owner(2).0, AT + LEASE_US + 100));
    test.send(FromWorker::Withdraw { token: later.token }, AT + 200);
    assert!(
        test.parent.active_valid(turn, AT + 200),
        "unrelated withdrawal has no authority"
    );
    test.send(
        FromWorker::Withdraw {
            token: first.token.clone(),
        },
        AT + 200,
    );
    assert!(!test.parent.active_valid(turn, AT + 200));
    assert!(
        test.command().is_none(),
        "live Reply still owns its receipt"
    );
    drop(receipt);
    test.parent.poll(AT + 200);
    assert!(
        matches!(test.command(), Some(ToWorker::Abandon { token, no_audio: true, .. }) if token == first.token)
    );
}

#[test]
fn completion_waits_for_reply_drop_and_durable_worker_settlement() {
    let mut test = Test::new();
    let first = offer();
    test.offer(first.clone(), AT);
    let (turn, privacy) = owner(1);
    let mut receipt = test.parent.admitted(first.clone(), turn, privacy, 7);
    receipt.audio();
    receipt.retired(12, 0, 480);
    receipt.completed();
    test.parent.poll(AT);
    assert!(
        test.command().is_none(),
        "live Reply has not finished teardown"
    );
    drop(receipt);
    test.parent.poll(AT);
    let Some(ToWorker::Complete { token, proof }) = test.command() else {
        panic!("missing completion")
    };
    assert_eq!(token, first.token);
    assert_eq!(proof.provider_session, 7);
    assert_eq!(proof.microphone_generation, privacy);
    assert_eq!(
        (
            proof.playback_sequence,
            proof.final_epoch,
            proof.final_frame
        ),
        (12, 0, 480)
    );
    let mut second = first.clone();
    second.token.key.id += 1;
    test.offer(second.clone(), AT);
    assert!(
        test.parent.offer(AT).is_none(),
        "a sent packet is not a durable receipt"
    );
    test.parent.poll(AT);
    assert!(test.command().is_none());
    test.send(
        FromWorker::Settled {
            token: second.token.clone(),
        },
        AT,
    );
    assert!(test.parent.active.is_some());
    test.send(FromWorker::Settled { token: first.token }, AT);
    assert!(test.parent.active.is_none());
    test.offer(second, AT);
    assert!(test.parent.offer(AT).is_some());
}

#[test]
fn failed_worker_invalidates_only_the_due_owner_and_does_not_restart() {
    let mut test = Test::new();
    let first = offer();
    test.offer(first.clone(), AT);
    let (turn, privacy) = owner(1);
    let receipt = test.parent.admitted(first, turn, privacy, 7);
    assert!(
        test.worker
            .send(&serde_json::json!({"unknown":"packet"}))
            .unwrap()
    );
    test.parent.poll(AT);
    assert!(test.parent.failed);
    assert!(!test.parent.active_valid(turn, AT));
    assert!(test.parent.active_valid(owner(2).0, AT));
    assert!(test.parent.transport.claim_held());
    drop(receipt);
    for index in 0..100 {
        test.parent.poll(AT + index);
    }
    assert!(test.parent.failed && test.parent.offer(AT).is_none());
    assert!(test.command().is_none());
}

#[test]
fn queued_completion_survives_privacy_cycle_state_dropping_without_new_admission() {
    let mut test = Test::new();
    let first = offer();
    test.offer(first.clone(), AT);
    let (turn, privacy) = owner(1);
    let mut receipt = test.parent.admitted(first.clone(), turn, privacy, 7);
    receipt.audio();
    receipt.retired(1, 2, 240);
    receipt.completed();
    drop(receipt);
    // The manager belongs to run_source, so polling it during the privacy
    // wait may persist already-completed audio without granting a new turn.
    test.parent.poll(AT + LEASE_US + 1);
    assert!(
        matches!(test.command(), Some(ToWorker::Complete { token, .. }) if token == first.token)
    );
    assert!(test.parent.offer(AT + LEASE_US + 1).is_none());
    test.send(
        FromWorker::Settled { token: first.token },
        AT + LEASE_US + 1,
    );
    assert!(test.parent.active.is_none());
}

#[test]
fn interrupted_receipt_retires_before_or_after_audio_without_claiming_completion() {
    for audio in [false, true] {
        let (turn, privacy) = owner(1);
        let (mut receipt, probe) = receipt_for_test(turn, privacy, 7);
        if audio {
            receipt.audio();
        }
        // This is the receipt boundary, not a claim that a speaker was
        // fenced here. The coordinator tests exercise that publication.
        receipt.interrupted_after_owner_fenced(None);
        let Some(ToWorker::Retire { token, proof, .. }) = probe.settlement() else {
            panic!("known interruption did not retire (audio={audio})");
        };
        assert_eq!(proof.correlation, token.correlation);
        assert_eq!(proof.retired_by_session, token.correlation.consumer_session);
        assert_eq!(
            proof.basis,
            RetirementBasis::OwnerFenced {
                owner_boot: turn.boot().bytes(),
                turn: turn.turn(),
                microphone_generation: privacy,
            }
        );
        assert!(!receipt.eligible_for_completion());
        receipt.audio();
        receipt.retired(2, 2, 480);
        receipt.completed();
        receipt.interrupted_after_owner_fenced(None);
        assert!(!receipt.completion_recorded());
        drop(receipt);
        assert!(
            matches!(probe.settlement(), Some(ToWorker::Retire { token: kept, proof: kept_proof, .. })
            if kept == token && kept_proof == proof)
        );
    }
}

#[test]
fn interrupted_receipt_with_own_retirement_stays_held_even_with_later_audio() {
    for later_audio in [false, true] {
        let (turn, privacy) = owner(1);
        let (mut receipt, probe) = receipt_for_test(turn, privacy, 7);
        receipt.audio();
        receipt.retired(1, 2, 240);
        if later_audio {
            receipt.audio();
        }
        assert!(receipt.eligible_for_completion());
        receipt.interrupted_after_owner_fenced(None);
        assert!(probe.settlement().is_none());
        assert!(!receipt.completion_recorded());
        drop(receipt);
        assert!(matches!(probe.settlement(), Some(ToWorker::Abandon { .. })));
    }
}

/// The Reviewer-lead's P2 on #5351, end to end in the parent: a ring cut by
/// a line goes out as an abandon with audio, and the second route's stop for
/// that line, within 5 s, sends the worker `RingStopped` for that attempt,
/// once. A stop later than that, or with no ring cut, sends nothing.
#[test]
fn a_stop_said_for_the_line_that_cut_a_ring_is_sent_once_within_5_s() {
    for (later_us, sent) in [(1_000_000, true), (STOP_FOR_THE_CUT_US + 1, false)] {
        let mut test = Test::new();
        let first = offer();
        test.offer(first.clone(), AT);
        let (turn, privacy) = owner(1);
        let mut receipt = test.parent.admitted(first.clone(), turn, privacy, 7);
        receipt.audio();
        drop(receipt);
        test.parent.poll(AT + 200);
        assert!(matches!(
            test.command(),
            Some(ToWorker::Abandon {
                no_audio: false,
                stopped: false,
                ..
            })
        ));
        test.parent.stop_said(1, AT + 200 + later_us);
        test.parent.poll(AT + 200 + later_us);
        let command = test.command();
        if sent {
            assert!(
                matches!(&command, Some(ToWorker::RingStopped { token }) if *token == first.token),
                "{command:?}"
            );
        } else {
            assert!(command.is_none(), "{command:?}");
        }
        test.parent.stop_said(1, AT + 300 + later_us);
        test.parent.poll(AT + 300 + later_us);
        assert!(test.command().is_none(), "once");
    }
}

/// Thirteen's P3 on #5351: a ring a known line cut in (a fenced `Retire`,
/// its cutting request kept) is held only by that line's own stop; a stop
/// the second route answered for another line, within the 5 s, holds
/// nothing, and the cut ring is still that line's to hold.
#[test]
fn only_the_cutting_lines_stop_holds_the_ring() {
    let mut test = Test::new();
    let first = offer();
    test.offer(first.clone(), AT);
    let (turn, privacy) = owner(1);
    let mut receipt = test.parent.admitted(first.clone(), turn, privacy, 7);
    receipt.audio();
    receipt.interrupted_after_owner_fenced(Some(5));
    drop(receipt);
    test.parent.poll(AT + 200);
    assert!(matches!(test.command(), Some(ToWorker::Retire { .. })));
    test.parent.stop_said(6, AT + 1_000);
    test.parent.poll(AT + 1_000);
    assert!(test.command().is_none(), "another line's stop");
    test.parent.stop_said(5, AT + 2_000);
    test.parent.poll(AT + 2_000);
    let command = test.command();
    assert!(
        matches!(&command, Some(ToWorker::RingStopped { token }) if *token == first.token),
        "{command:?}"
    );
}

/// Only a ring cut by a person's line, with some of it played, is one a stop
/// said for that line can hold: a fenced `Retire` (a cut-in) or an
/// `Abandon` with audio not already stopped.
#[test]
fn only_a_ring_cut_by_a_line_waits_for_its_stop() {
    let (turn, privacy) = owner(1);
    let (mut receipt, probe) = receipt_for_test(turn, privacy, 7);
    receipt.audio();
    drop(receipt);
    let cut = probe.settlement().unwrap();
    assert!(super::cut_by_a_line(&cut).is_some(), "{cut:?}");
    let ToWorker::Abandon { token, .. } = cut else {
        unreachable!()
    };
    for (settlement, waits) in [
        (
            ToWorker::Abandon {
                token: token.clone(),
                no_audio: true,
                stopped: false,
            },
            false,
        ),
        (
            ToWorker::Abandon {
                token: token.clone(),
                no_audio: false,
                stopped: true,
            },
            false,
        ),
        (
            ToWorker::Retire {
                token: token.clone(),
                proof: QualifiedRetirement {
                    correlation: token.correlation.clone(),
                    retired_by_session: token.correlation.consumer_session.clone(),
                    basis: RetirementBasis::NeverAdmitted {},
                },
                heard_some: false,
                light_cut: false,
            },
            false,
        ),
    ] {
        assert_eq!(
            super::cut_by_a_line(&settlement).is_some(),
            waits,
            "{settlement:?}"
        );
    }
}

/// Seventh's P3 on #5258: a receipt the person stopped over its ring says
/// so on its drop, only once some of its audio came; the field is sent only
/// when true, and a packet without it reads as a cut by talk.
#[test]
fn a_stop_over_the_ring_is_said_only_once_some_of_it_played() {
    for had_audio in [false, true] {
        let (turn, privacy) = owner(1);
        let (mut receipt, probe) = receipt_for_test(turn, privacy, 7);
        if had_audio {
            receipt.audio();
        }
        receipt.stopped_by_the_person();
        drop(receipt);
        let settlement = probe.settlement().unwrap();
        assert!(
            matches!(settlement, ToWorker::Abandon { stopped, .. } if stopped == had_audio),
            "{settlement:?}"
        );
        let wire = serde_json::to_value(&settlement).unwrap();
        assert_eq!(wire.get("stopped").is_some(), had_audio, "{wire}");
    }
    let (turn, privacy) = owner(1);
    let (mut receipt, probe) = receipt_for_test(turn, privacy, 7);
    receipt.audio();
    drop(receipt);
    let settlement = probe.settlement().unwrap();
    assert!(matches!(
        settlement,
        ToWorker::Abandon { stopped: false, .. }
    ));
    let mut older = serde_json::to_value(&settlement).unwrap();
    older.as_object_mut().unwrap().remove("stopped");
    assert!(matches!(
        serde_json::from_value::<ToWorker>(older).unwrap(),
        ToWorker::Abandon { stopped: false, .. }
    ));
}

/// #5219: a receipt dropped unsettled says whether any of its audio came,
/// and the packet reads as before when some did: the field is sent only
/// when true, and a packet without it is taken as possibly heard.
#[test]
fn an_abandon_says_whether_any_audio_came() {
    for had_audio in [false, true] {
        let (turn, privacy) = owner(1);
        let (mut receipt, probe) = receipt_for_test(turn, privacy, 7);
        if had_audio {
            receipt.audio();
        }
        drop(receipt);
        let settlement = probe.settlement().unwrap();
        assert!(
            matches!(settlement, ToWorker::Abandon { no_audio, .. } if no_audio != had_audio),
            "{settlement:?}"
        );
        let wire = serde_json::to_value(&settlement).unwrap();
        assert_eq!(wire.get("no_audio").is_some(), !had_audio, "{wire}");
    }
    let (turn, privacy) = owner(1);
    let (receipt, probe) = receipt_for_test(turn, privacy, 7);
    drop(receipt);
    let mut older = serde_json::to_value(probe.settlement().unwrap()).unwrap();
    older.as_object_mut().unwrap().remove("no_audio");
    assert!(matches!(
        serde_json::from_value::<ToWorker>(older).unwrap(),
        ToWorker::Abandon {
            no_audio: false,
            ..
        }
    ));
}

#[test]
fn interrupted_receipt_preserves_completed_and_invalidated_outcomes() {
    let (turn, privacy) = owner(1);
    let (mut receipt, probe) = receipt_for_test(turn, privacy, 7);
    receipt.audio();
    receipt.retired(1, 2, 240);
    receipt.completed();
    let Some(ToWorker::Complete { token, proof }) = probe.settlement() else {
        panic!("completion missing");
    };
    receipt.interrupted_after_owner_fenced(None);
    drop(receipt);
    assert!(
        matches!(probe.settlement(), Some(ToWorker::Complete { token: kept, proof: kept_proof })
        if kept == token && kept_proof == proof)
    );

    for invalidated in [false, true] {
        let (mut receipt, probe) = receipt_for_test(turn, privacy, 7);
        receipt.audio();
        receipt.retired(1, 2, 240);
        if invalidated {
            receipt.invalidate();
            receipt.interrupted_after_owner_fenced(None);
            assert!(probe.settlement().is_none());
        }
        // An unexplained drop and a reset-invalidated interruption both
        // remain uncertain, even after one generation was retired.
        drop(receipt);
        assert!(matches!(probe.settlement(), Some(ToWorker::Abandon { .. })));
    }
}

#[test]
fn interrupted_receipt_waits_for_drop_and_exact_consumer_settlement() {
    let mut test = Test::new();
    let offered = offer();
    test.offer(offered.clone(), AT);
    let (turn, privacy) = owner(1);
    let mut receipt = test.parent.admitted(offered.clone(), turn, privacy, 7);
    receipt.audio();
    receipt.interrupted_after_owner_fenced(None);
    test.parent.poll(AT);
    assert!(test.command().is_none(), "a live receipt cannot be settled");
    drop(receipt);
    test.parent.poll(AT);
    assert!(
        matches!(test.command(), Some(ToWorker::Retire { token, .. }) if token == offered.token)
    );
    assert!(test.parent.offer(AT).is_none());
    let mut wrong = offered.token.clone();
    wrong.attempt += 1;
    test.send(FromWorker::Settled { token: wrong }, AT);
    assert!(test.parent.active.is_some());
    test.send(
        FromWorker::Settled {
            token: offered.token,
        },
        AT,
    );
    assert!(test.parent.active.is_none());
    assert!(test.command().is_none(), "one settlement per attempt");
}

/// #939, (c): `skill` turns Schedule speech on as `on` does; the due
/// reminder then also waits for a skill's ask. Nothing else turns it on.
#[test]
fn on_and_skill_turn_schedule_speech_on_and_nothing_else_does() {
    assert!(speaking(Ok("on")) && speaking(Ok("skill")));
    for off in ["off", "ON", "SKILL", "skills", " skill", ""] {
        assert!(!speaking(Ok(off)), "{off:?}");
    }
    assert!(!speaking(Err(&std::env::VarError::NotPresent)));
}

#[test]
fn disabled_switch_never_opens_the_requested_ledger_or_consumer() {
    const MARKER: &str = "LAMP_SCHEDULE_PARENT_TEST_DISABLED";
    if std::env::var_os(MARKER).is_some() {
        assert!(Reminders::from_environment().unwrap().is_none());
        assert!(run_consumer().is_err());
        return;
    }
    for value in [
        None,
        Some("off"),
        Some("ON"),
        Some("true"),
        Some("1"),
        Some(" on "),
        Some("SKILL"),
        Some("skills"),
    ] {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "reminders::tests::disabled_switch_never_opens_the_requested_ledger_or_consumer",
                "--exact",
            ])
            .env(MARKER, "1")
            .env(LEDGER_VARIABLE, "/a/path/that/must/not/be/opened")
            .env("LAMP_SCHEDULE_SOCKET", "relative-invalid-path");
        if let Some(value) = value {
            command.env(SPEAK_VARIABLE, value);
        } else {
            command.env_remove(SPEAK_VARIABLE);
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{:?}: {}",
            value,
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    }
}

#[test]
#[ignore = "host-only parent polling measurement; run alone with --ignored --exact --nocapture"]
fn parent_poll_cost() {
    use serde_json::json;
    fn measure(test: &mut Test, mode: &str, sample: u64) -> u64 {
        let availability = mode.starts_with("availability_");
        let now = if availability {
            AT + sample * 250_000
        } else {
            AT
        };
        let start = Instant::now();
        if availability {
            test.parent
                .availability(Availability::Unknown, Some(Muted::Slide), now);
        }
        test.parent.poll(now);
        let nanos = start.elapsed().as_nanos().try_into().unwrap();
        assert!(!test.parent.failed);
        if mode == "availability_replies" {
            let Some(ToWorker::Availability { observation }) = test.command() else {
                panic!("availability command must reach the cooperative child")
            };
            assert!(
                test.worker
                    .send(&FromWorker::AvailabilityKept {
                        sequence: observation.sequence,
                    })
                    .unwrap()
            );
        }
        nanos
    }
    fn fill_offers(test: &mut Test) {
        let message = FromWorker::Offer { offer: offer() };
        for _ in 0..1024 {
            if !test.worker.send(&message).unwrap() {
                return;
            }
        }
        panic!("fixture queue was not bounded");
    }
    let mut report = Vec::new();
    for mode in [
        "idle",
        "incoming_offers_full",
        "outgoing_full_completion_waiting",
        "availability_replies",
        "availability_withheld",
    ] {
        let mut test = Test::new();
        if mode == "incoming_offers_full" {
            fill_offers(&mut test);
        }
        if mode == "outgoing_full_completion_waiting" {
            let offered = offer();
            test.offer(offered.clone(), AT);
            let (turn, privacy) = owner(1);
            let mut receipt = test.parent.admitted(offered.clone(), turn, privacy, 7);
            receipt.audio();
            receipt.retired(1, 1, 240);
            receipt.completed();
            drop(receipt);
            let packet = ToWorker::Abandon {
                token: offered.token,
                no_audio: false,
                stopped: false,
            };
            let mut full = false;
            for _ in 0..1024 {
                if !test.parent.transport.send(&packet).unwrap() {
                    full = true;
                    break;
                }
            }
            assert!(full);
        }
        let first_ns = measure(&mut test, mode, 0);
        let mut warm_ns = Vec::with_capacity(100);
        for sample in 1..=100 {
            if mode == "incoming_offers_full" {
                fill_offers(&mut test);
            }
            warm_ns.push(measure(&mut test, mode, sample));
        }
        if mode == "outgoing_full_completion_waiting" {
            assert!(
                !test.parent.sent,
                "withheld peer cannot establish settlement"
            );
            assert!(test.parent.active.is_some());
        }
        let mut sorted = warm_ns.clone();
        sorted.sort_unstable();
        report.push(json!({"case":mode,"first_ns":first_ns,"warm_ns":warm_ns,
            "warm_p50_ns":(sorted[49] as f64 + sorted[50] as f64)/2.0,
            "warm_p95_ns":sorted[94],"warm_max_ns":sorted[99]}));
    }
    println!(
        "{}",
        json!({"measurement":"schedule_parent_poll","os":std::env::consts::OS,
        "arch":std::env::consts::ARCH,"samples_per_case":101,"cooperative_target_us":POLL_TARGET_US,
        "boundary":"Instant immediately before Reminders::poll through return, including bounded datagram receive, JSON decoding, state checks and settlement encode/send. The availability cases also include the preceding availability observation and mailbox update; replies supplies acknowledgements, withheld never reads or acknowledges commands. Idle, incoming and availability first samples include claim receive; outgoing setup has already received it. Peer filling/acknowledgement is outside timing. No child process, file/lock opening, Schedule I/O, ledger commit, provider, coordinator iteration, audio or device in the measured interval. Debug test binary; no hard deadline assertion.",
        "cases":report})
    );
}

/// All reminders now need someone at the lamp (#9067), including the older
/// overdue case and an occurrence due just now. Unknown is not presence.
#[test]
fn an_overdue_reminder_begins_only_with_someone_at_the_lamp() {
    let late = |late: bool, late_by_ms: Option<u64>| Offer {
        late,
        late_by_ms,
        ..offer()
    };
    let overdue = late(true, Some(12 * 3_600_000));
    assert!(overdue.overdue());
    assert!(!overdue.may_begin(false));
    assert!(overdue.may_begin(true));
    // Lateness unknown (no trusted wall clock yet after a boot): it waits
    // too, so an overdue one is never said into an empty room as due now
    // (the reviewer on #1103).
    for waits in [late(true, None), late(false, None)] {
        assert!(waits.overdue());
        assert!(!waits.may_begin(false));
        assert!(waits.may_begin(true));
    }
    for begins in [late(false, Some(0)), late(true, Some(59 * 60_000))] {
        assert!(!begins.overdue());
        assert!(!begins.may_begin(false));
        assert!(begins.may_begin(true));
    }
    assert!(late(true, Some(super::OVERDUE_MS)).overdue());
}

/// Someone is here from the eyes, or from something said within two
/// minutes, and no longer; the wait is said once for each attempt.
#[test]
fn someone_is_here_for_two_minutes_after_speech_and_the_wait_is_said_once() {
    let s = 1_000_000u64;
    assert!(super::someone_here(true, None, 500 * s));
    assert!(!super::someone_here(false, None, 500 * s));
    assert!(super::someone_here(false, Some(100 * s), 219 * s));
    assert!(!super::someone_here(false, Some(100 * s), 220 * s));
    let overdue = Offer {
        late: true,
        late_by_ms: Some(2 * super::OVERDUE_MS),
        ..offer()
    };
    let mut wait = super::OverdueWait::default();
    assert!(!wait.may_begin(&overdue, false));
    assert_eq!(wait.told(), Some(&overdue.token));
    assert!(!wait.may_begin(&overdue, false));
    assert!(wait.may_begin(&overdue, true));
    let mut retried = overdue.clone();
    retried.token.attempt += 1;
    assert!(!wait.may_begin(&retried, false));
    assert_eq!(wait.told(), Some(&retried.token));
    let on_time = Offer {
        late_by_ms: Some(0),
        ..offer()
    };
    assert!(
        !wait.may_begin(&on_time, false),
        "an on-time one waits for a person too"
    );
}

/// 29e7, 2 Nov: a late one waits for a pause in the talk, three minutes at
/// most; one on time does not wait.
#[test]
fn a_late_one_waits_for_a_pause_in_the_talk_and_no_longer_than_its_bound() {
    use super::{TALK_PAUSE_US, TALK_PAUSE_WAIT_US, TalkPause};
    let mut late = offer();
    late.late = true;
    late.late_by_ms = Some(13 * 3_600_000);
    assert!(late.late_line());
    let mut pause = TalkPause::default();
    let now = 1_000_000_000;
    // Nobody spoke: said now.
    assert!(pause.may_begin(&late, None, now));
    // Someone spoke 5 s ago: it waits.
    assert!(!pause.may_begin(&late, Some(now - 5_000_000), now));
    // A pause: said.
    assert!(pause.may_begin(
        &late,
        Some(now - 5_000_000),
        now - 5_000_000 + TALK_PAUSE_US
    ));
    // Talk that never pauses: said once the bound has passed.
    let mut pause = TalkPause::default();
    assert!(!pause.may_begin(&late, Some(now), now));
    let later = now + TALK_PAUSE_WAIT_US - 1;
    assert!(!pause.may_begin(&late, Some(later - 1_000_000), later));
    assert!(pause.may_begin(&late, Some(later), later + 1));
    // On time, or a few minutes late: no wait.
    let mut on_time = offer();
    on_time.late_by_ms = Some(0);
    assert!(pause.may_begin(&on_time, Some(now), now));
    let mut few = offer();
    few.late = true;
    few.late_by_ms = Some(4 * 60_000);
    assert!(!few.late_line());
    // Unknown lateness counts as late.
    let mut unknown = offer();
    unknown.late_by_ms = None;
    assert!(unknown.late_line());
}

/// #8894: with Schedule speech off the consumer never starts, so the
/// voice's start clears the reminders' clips; with it on, the consumer's
/// start decides.
#[test]
fn the_voice_start_clears_the_clips_with_schedule_speech_off() {
    let dir = std::env::temp_dir().join(format!("lamp-8894-clips-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let fill = || {
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["0123-4.wav", "0123-4.json", "stray.tmp"] {
            std::fs::write(dir.join(name), b"clip").unwrap();
        }
    };
    let clips = crate::ring_clips::Clips::new(&dir);
    for on in [Some("on"), Some("skill")] {
        fill();
        assert_eq!(clear_clips_without_speech(on, &clips), 0, "{on:?}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3, "{on:?}");
    }
    for off in [None, Some("off"), Some("ON")] {
        fill();
        assert_eq!(clear_clips_without_speech(off, &clips), 3, "{off:?}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "{off:?}");
    }
    // No folder: nothing to clear, and no error.
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(clear_clips_without_speech(None, &clips), 0);
}

fn closed_parent_offer() -> (Test, Offer) {
    let mut test = Test::new();
    test.parent.availability = availability::Mailbox::default();
    test.parent.availability_closed(true, AT);
    // This first child packet actually transfers and acquires the claim fd.
    test.send(FromWorker::Idle {}, AT);
    assert!(test.parent.transport.claim_held());
    let Some(ToWorker::Availability { observation }) = test.command() else {
        panic!("closed availability")
    };
    assert_eq!(observation.presence, Availability::Unknown);
    assert!(observation.closed_output);
    test.send(
        FromWorker::AvailabilityKept {
            sequence: observation.sequence,
        },
        AT,
    );
    let closed = Offer {
        closed_output: true,
        ..offer()
    };
    test.offer(closed.clone(), AT);
    assert!(test.parent.offer(AT).is_none());
    assert_eq!(test.parent.closed_offer(AT).unwrap().token, closed.token);
    (test, closed)
}

#[test]
fn closed_offer_uses_real_claim_and_ipc_and_settles_only_the_whole_exact_receipt() {
    let _clock =
        crate::scenario_clock::Scope::enter_at(std::time::Duration::from_secs(5), AT).unwrap();
    let (mut test, closed) = closed_parent_offer();
    let id = ScheduledOutputId::new(BootId::new([7; 16]).unwrap(), 9).unwrap();
    let wrong_id = ScheduledOutputId::new(BootId::new([7; 16]).unwrap(), 10).unwrap();
    let mut mismatched = closed.clone();
    mismatched.text = "Different words".into();
    assert!(test.parent.admitted_closed(mismatched, id).is_err());
    let mut receipt = test.parent.admitted_closed(closed.clone(), id).unwrap();
    assert!(test.parent.closed_active_valid(id, AT));
    assert!(!test.parent.closed_active_valid(wrong_id, AT));
    assert!(test.parent.offer(AT).is_none());
    assert!(!receipt.completed([8; 32], 24_000, 23_999, 0, 24_000));
    assert!(!receipt.completed([8; 32], 24_000, 24_000, 0, 23_999));
    test.parent.poll(AT);
    assert!(test.command().is_none());
    assert!(receipt.completed([8; 32], 24_000, 24_000, 0, 24_000));
    test.parent.poll(AT);
    assert!(
        test.command().is_none(),
        "receipt retained until the output fence"
    );
    drop(receipt);
    test.parent.poll(AT);
    let Some(ToWorker::CompleteClosed { token, proof }) = test.command() else {
        panic!("whole output settlement")
    };
    assert_eq!(token, closed.token);
    assert_eq!(proof.output_boot, id.boot().bytes());
    assert_eq!(proof.output_sequence, id.sequence());
    assert_eq!(proof.manifest, [8; 32]);
    assert_eq!(proof.accepted_frames, 24_000);
    assert_eq!(proof.final_frame, 24_000);
    assert!(test.parent.said_at_us.is_none());
    assert!(!test.parent.notice_owed);
    test.send(FromWorker::Settled { token }, AT);
    assert!(test.parent.closed_active.is_none());
    assert!(test.parent.offer(AT).is_none());
}

#[test]
fn incomplete_closed_receipt_sends_hold_and_never_creates_open_replay_or_followup() {
    let _clock =
        crate::scenario_clock::Scope::enter_at(std::time::Duration::from_secs(5), AT).unwrap();
    let (mut test, closed) = closed_parent_offer();
    let id = ScheduledOutputId::new(BootId::new([7; 16]).unwrap(), 9).unwrap();
    let mut receipt = test.parent.admitted_closed(closed.clone(), id).unwrap();
    assert!(!receipt.completed([8; 32], 24_000, 1_000, 0, 1_000));
    receipt.invalidate();
    drop(receipt);
    test.parent.poll(AT);
    let Some(ToWorker::HoldClosed { token }) = test.command() else {
        panic!("hold exact occurrence")
    };
    assert_eq!(token, closed.token);
    test.send(FromWorker::Settled { token }, AT);
    test.parent.availability_closed(false, AT + 1);
    test.parent
        .availability(Availability::Available, None, AT + 1);
    test.parent.poll(AT + 1);
    assert!(test.parent.closed_offer(AT + 1).is_none());
    assert!(test.parent.offer(AT + 1).is_none());
    assert!(test.parent.said_at_us.is_none());
    assert!(!test.parent.notice_owed);
}
