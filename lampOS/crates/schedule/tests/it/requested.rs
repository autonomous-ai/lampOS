//! Explicit requested output: durable authority and one-occurrence reservation.
use super::*;
use lamp_schedule::protocol::{ClosedClaim, ExplicitRequest};

fn origin(call: &str) -> ExplicitRequest {
    ExplicitRequest {
        worker_boot: "07".repeat(16),
        provider_session: 2,
        request: 3,
        call_id: call.into(),
        issued_us: 1,
    }
}
fn requested(engine: &mut Engine<Disk>, at: u64, when: When, call: &str) -> Value {
    engine
        .answer(
            Request::SetRequested {
                guard: guard(engine),
                text: "Check the calendar".into(),
                when,
                person: None,
                origin: origin(call),
            },
            &now(at),
        )
        .unwrap()
}
fn every() -> When {
    When::Every {
        minutes: Some(15),
        hours: None,
        from: None,
        to: None,
        zone: None,
    }
}
fn claim(engine: &mut Engine<Disk>, id: u64, at: u64) -> Request {
    let item = get(engine, &now(at), id);
    Request::ClaimClosed {
        guard: guard(engine),
        id,
        delivery: item["delivery"].as_u64().unwrap(),
        set_request: item["request_id"].as_str().unwrap().into(),
        claim: ClosedClaim {
            consumer_session: "voice-one".into(),
            sequence: 1,
            attempt: 1,
        },
    }
}

#[test]
fn direct_request_survives_restart_without_inventing_a_person() {
    let disk = Disk::default();
    let mut engine = open(disk.clone(), &now(0));
    requested(&mut engine, 0, When::After { seconds: 1 }, "direct");
    let bytes: Value =
        serde_json::from_slice(disk.0.lock().unwrap().bytes.as_ref().unwrap()).unwrap();
    assert_eq!(bytes["schema"], 3);
    drop(engine);
    let mut engine = open(disk, &now(1000));
    let item = get(&mut engine, &now(1000), 1);
    assert_eq!(item["explicit_request"], json!(origin("direct")));
    assert!(item["person"].is_null());
}

#[test]
fn legacy_skill_and_requested_repeats_never_deduplicate_across_origins() {
    let mut engine = open(Disk::default(), &now(0));
    engine.allow_every(true);
    assert_eq!(create(&mut engine, &now(0), every())["id"], 1);
    assert_eq!(requested(&mut engine, 1, every(), "one")["id"], 2);
    let same = requested(&mut engine, 2, every(), "two");
    assert_eq!(same["id"], 2);
    assert_eq!(same["already_set"], true);
    assert_eq!(
        get(&mut engine, &now(2), 2)["explicit_request"],
        json!(origin("one"))
    );
    assert_eq!(create(&mut engine, &now(3), every())["id"], 1);
    assert!(
        get(&mut engine, &now(3), 1)
            .get("explicit_request")
            .is_none()
    );
}

#[test]
fn closed_claim_is_exact_idempotent_and_never_marks_speech() {
    let disk = Disk::default();
    let mut engine = open(disk.clone(), &now(0));
    requested(&mut engine, 0, When::After { seconds: 1 }, "one");
    engine.tick(&now(1000)).unwrap();
    let request = claim(&mut engine, 1, 1000);
    let receipt = engine.answer(request.clone(), &now(1000)).unwrap();
    assert_eq!(engine.answer(request.clone(), &now(1000)).unwrap(), receipt);
    let mut wrong = request.clone();
    if let Request::ClaimClosed {
        guard: g, claim, ..
    } = &mut wrong
    {
        *g = guard(&engine);
        claim.attempt += 1;
    }
    assert_eq!(
        engine.answer(wrong, &now(1000)).unwrap_err().code,
        "already_reserved"
    );
    drop(engine);
    let mut engine = open(disk, &now(2000));
    assert_eq!(get(&mut engine, &now(2000), 1)["state"], "closed_output");
    let listed = engine
        .answer(
            Request::ListSet {
                after_id: 0,
                limit: 8,
                pending_only: false,
                asker: None,
            },
            &now(2000),
        )
        .unwrap();
    assert_eq!(listed["said"], json!([]));
}

#[test]
fn only_exact_explicit_pending_occurrence_can_be_reserved() {
    let mut engine = open(Disk::default(), &now(0));
    set(&mut engine, &now(0), 1);
    let request = claim(&mut engine, 1, 1000);
    assert_eq!(
        engine.answer(request, &now(1000)).unwrap_err().code,
        "stale_delivery"
    );
    requested(&mut engine, 1000, When::After { seconds: 1 }, "one");
    let mut request = claim(&mut engine, 2, 2000);
    if let Request::ClaimClosed { set_request, .. } = &mut request {
        *set_request = "different-set".into();
    }
    assert_eq!(
        engine.answer(request, &now(2000)).unwrap_err().code,
        "stale_delivery"
    );
}

#[test]
fn held_repeat_is_not_replayed_but_its_next_round_is_independently_pending() {
    let disk = Disk::default();
    let mut engine = open(disk.clone(), &now(0));
    engine.allow_every(true);
    requested(&mut engine, 0, every(), "one");
    engine.tick(&now(900_000)).unwrap();
    let request = claim(&mut engine, 1, 900_000);
    engine.answer(request, &now(900_000)).unwrap();
    drop(engine);
    let mut engine = open(disk, &now(900_001));
    engine.allow_every(true);
    assert_eq!(get(&mut engine, &now(900_001), 1)["state"], "closed_output");
    let next = get(&mut engine, &now(1_800_000), 1);
    assert_eq!(next["state"], "pending");
    assert_eq!(next["delivery"], 2);
    assert!(next.get("closed_claim").is_none());
    assert_eq!(next["explicit_request"], json!(origin("one")));
}

#[test]
fn completed_closed_late_reminder_never_waits_for_a_listened_reply() {
    let mut engine = open(Disk::default(), &now(0));
    requested(&mut engine, 0, When::After { seconds: 10800 }, "one");
    let at = 11_500_000;
    let request = claim(&mut engine, 1, at);
    engine.answer(request, &now(at)).unwrap();
    ack(&mut engine, &now(at), 1, 1);
    let listed = engine
        .answer(
            Request::ListSet {
                after_id: 0,
                limit: 8,
                pending_only: false,
                asker: None,
            },
            &now(at),
        )
        .unwrap();
    assert_eq!(listed["said"][0]["waiting_for_answer"], false);
}

#[test]
fn ambiguous_claim_commit_is_recovered_as_reserved_not_as_permission_to_retry() {
    for after in [false, true] {
        let disk = Disk::default();
        let mut engine = open(disk.clone(), &now(0));
        requested(&mut engine, 0, When::After { seconds: 1 }, "one");
        let request = claim(&mut engine, 1, 1000);
        {
            let mut state = disk.0.lock().unwrap();
            state.fail = !after;
            state.after_commit = after;
        }
        assert_eq!(
            engine.answer(request, &now(1000)).unwrap_err().code,
            "storage"
        );
        drop(engine);
        let mut engine = open(disk, &now(1001));
        assert_eq!(
            get(&mut engine, &now(1001), 1)["state"],
            if after { "closed_output" } else { "pending" }
        );
    }
}
