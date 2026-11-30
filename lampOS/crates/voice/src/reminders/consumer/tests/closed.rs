//! Real Schedule and durable consumer, authored output receipts only.
use super::*;
use crate::reminders::{Availability, Muted, availability::Observation};
use lamp_schedule::{delivery::QualifiedClosedCompletion, protocol::ExplicitRequest};

fn served_requested() -> (Arc<Mutex<Engine<Disk>>>, Socket) {
    let mut engine = Engine::open(Disk::default(), "Etc/UTC", &sample(0), STORE_ID).unwrap();
    engine
        .answer(
            Request::SetRequested {
                guard: guard(&engine, "direct-set"),
                text: TEXT.into(),
                when: When::After { seconds: 1 },
                person: None,
                origin: ExplicitRequest {
                    worker_boot: "07".repeat(16),
                    provider_session: 2,
                    request: 3,
                    call_id: "direct".into(),
                    issued_us: 1,
                },
            },
            &sample(0),
        )
        .unwrap();
    engine.tick(&sample(1000)).unwrap();
    let engine = Arc::new(Mutex::new(engine));
    let shared = engine.clone();
    let socket = Socket::new(move |request| Some(answer(&mut shared.lock().unwrap(), request)));
    (engine, socket)
}
fn closed(consumer: &mut Consumer<Disk>, allowed: bool) {
    let now = monotonic_us();
    consumer
        .command(
            ToWorker::Availability {
                observation: Observation {
                    sequence: 1,
                    since_us: now,
                    at_us: now,
                    presence: Availability::Unknown,
                    muted: Some(Muted::Slide),
                    closed_output: allowed,
                },
            },
            now,
        )
        .unwrap();
    consumer.outgoing.clear();
}
fn closed_proof(token: &PreparedToken) -> QualifiedClosedCompletion {
    QualifiedClosedCompletion {
        correlation: token.correlation.clone(),
        output_boot: [7; 16],
        output_sequence: 9,
        manifest: [8; 32],
        expected_frames: 24_000,
        accepted_frames: 24_000,
        final_epoch: 0,
        final_frame: 24_000,
    }
}

/// A closed tick also reports the owed light independently of the one offer.
fn take_closed_offer<P: Persistence>(worker: &mut Consumer<P>) -> Offer {
    let (mut offered, mut owed) = (None, None);
    for message in worker.outgoing.drain(..) {
        match message {
            FromWorker::Offer { offer } => assert!(offered.replace(offer).is_none()),
            FromWorker::Owed { key, .. } => assert!(owed.replace(key).is_none()),
            other => panic!("unexpected closed tick message {other:?}"),
        }
    }
    let offered = offered.expect("exactly one closed offer");
    if let Some(owed) = owed {
        assert_eq!(owed, offered.token.key);
    }
    offered
}

fn begin_closed<P: Persistence>(
    worker: &mut Consumer<P>,
    engine: &Arc<Mutex<Engine<Disk>>>,
    socket: &Socket,
) -> Offer {
    let now = monotonic_us();
    let report = due(&engine.lock().unwrap(), now);
    worker.tick(&socket.path(), Some(&report), now).unwrap();
    take_closed_offer(worker)
}

#[test]
fn only_explicit_item_with_separate_closed_permission_is_offered_without_presence() {
    for requested in [false, true] {
        for allowed in [false, true] {
            let (engine, socket) = if requested {
                served_requested()
            } else {
                served(1)
            };
            let mut worker = consumer(Disk::default());
            closed(&mut worker, allowed);
            let now = monotonic_us();
            let report = due(&engine.lock().unwrap(), now);
            worker.tick(&socket.path(), Some(&report), now).unwrap();
            if requested && allowed {
                let offer = take_closed_offer(&mut worker);
                assert!(offer.closed_output);
                assert!(offer.also.is_empty());
                assert!(
                    worker
                        .ledger
                        .view(&offer.token.key)
                        .unwrap()
                        .unwrap()
                        .closed_reserved
                );
                let item = answer(&mut engine.lock().unwrap(), &Request::Get { id: 1 });
                assert_eq!(item["item"]["state"], "closed_output");
                assert!(
                    socket
                        .requests()
                        .iter()
                        .any(|r| matches!(r, Request::ClaimClosed { .. }))
                );
            } else {
                no_offer(&worker);
                assert!(
                    !socket
                        .requests()
                        .iter()
                        .any(|r| matches!(r, Request::ClaimClosed { .. }))
                );
            }
        }
    }
}

#[test]
fn incomplete_closed_output_stays_held_after_restart_and_slide_reopen() {
    let (engine, socket) = served_requested();
    let disk = Disk::default();
    let mut worker = consumer(disk.clone());
    closed(&mut worker, true);
    let offer = begin_closed(&mut worker, &engine, &socket);
    worker
        .command(
            ToWorker::HoldClosed {
                token: offer.token.clone(),
            },
            monotonic_us(),
        )
        .unwrap();
    assert!(
        !worker
            .ledger
            .view(&offer.token.key)
            .unwrap()
            .unwrap()
            .has_completion()
    );
    drop(worker);
    for keep_ledger in [true, false] {
        let mut reopened = consumer(if keep_ledger {
            disk.clone()
        } else {
            Disk::default()
        });
        reopened.retire_earlier_voices().unwrap();
        for _ in 0..2 {
            let now = monotonic_us();
            let report = due(&engine.lock().unwrap(), now);
            reopened.tick(&socket.path(), Some(&report), now).unwrap();
        }
        no_offer(&reopened);
    }
    assert!(
        !socket
            .requests()
            .iter()
            .any(|r| matches!(r, Request::Ack { .. }))
    );
}

#[test]
fn complete_closed_output_recovers_only_ack_without_provider_or_microphone_proof() {
    let (engine, socket) = served_requested();
    let disk = Disk::default();
    let mut worker = consumer(disk.clone());
    closed(&mut worker, true);
    let offer = begin_closed(&mut worker, &engine, &socket);
    worker
        .command(
            ToWorker::CompleteClosed {
                token: offer.token.clone(),
                proof: closed_proof(&offer.token),
            },
            monotonic_us(),
        )
        .unwrap();
    let saved = worker.ledger.view(&offer.token.key).unwrap().unwrap();
    assert!(saved.completion.is_none());
    assert!(saved.closed_completion.is_some());
    drop(worker);
    let mut reopened = consumer(disk);
    reopened.retire_earlier_voices().unwrap();
    reopened
        .recover_one(&socket.path(), request_deadline())
        .unwrap();
    no_offer(&reopened);
    assert!(
        socket
            .requests()
            .iter()
            .any(|r| matches!(r, Request::Ack { .. }))
    );
    let item = answer(&mut engine.lock().unwrap(), &Request::Get { id: 1 });
    assert_eq!(item["ok"], false);
}

#[test]
fn reserve_ledger_before_claim_crash_is_recovered_as_hold_not_as_a_fresh_offer() {
    let (engine, socket) = served_requested();
    let disk = Disk::default();
    let request = Request::Get { id: 1 };
    let value = answer(&mut engine.lock().unwrap(), &request);
    let pending = PendingEvidence::from_get(&request, &value).unwrap();
    let mut worker = consumer(disk.clone());
    let token = worker.prepare(&pending).unwrap();
    worker.ledger.reserve_closed(&token).unwrap();
    drop(worker);
    let mut reopened = consumer(disk);
    reopened.retire_earlier_voices().unwrap();
    reopened
        .recover_one(&socket.path(), request_deadline())
        .unwrap();
    let item = answer(&mut engine.lock().unwrap(), &request);
    assert_eq!(item["item"]["state"], "closed_output");
    assert!(
        !reopened
            .ledger
            .view(&token.key)
            .unwrap()
            .unwrap()
            .has_completion()
    );
    no_offer(&reopened);
}

#[test]
fn held_closed_repeat_does_not_consume_or_skip_its_independent_next_round() {
    let mut schedule = Engine::open(Disk::default(), "Etc/UTC", &sample(0), STORE_ID).unwrap();
    schedule.allow_every(true);
    schedule
        .answer(
            Request::SetRequested {
                guard: guard(&schedule, "repeat-set"),
                text: TEXT.into(),
                person: None,
                origin: ExplicitRequest {
                    worker_boot: "07".repeat(16),
                    provider_session: 2,
                    request: 3,
                    call_id: "repeat".into(),
                    issued_us: 1,
                },
                when: When::Every {
                    minutes: Some(15),
                    hours: None,
                    from: None,
                    to: None,
                    zone: None,
                },
            },
            &sample(0),
        )
        .unwrap();
    let schedule = Arc::new(Mutex::new(schedule));
    let clock = Arc::new(AtomicU64::new(900_000));
    let shared = schedule.clone();
    let at = clock.clone();
    let socket = Socket::new(move |request| {
        Some(
            shared
                .lock()
                .unwrap()
                .answer(request.clone(), &sample(at.load(Ordering::Acquire)))
                .unwrap_or_else(|error| refusal(error.code, error.message)),
        )
    });
    let disk = Disk::default();
    for delivery in [1, 2] {
        let at = delivery * 900_000;
        clock.store(at, Ordering::Release);
        schedule.lock().unwrap().tick(&sample(at)).unwrap();
        // A restarted consumer has a fresh process/session identity even
        // though its ledger and the original repeat cadence survive.
        let mut worker = Consumer::new(
            DeliveryLedger::open(disk.clone(), LEDGER_ID).unwrap(),
            format!("closed-repeat-{delivery}"),
        );
        let now = monotonic_us();
        worker
            .missed_tick(&socket.path(), now, request_deadline())
            .unwrap();
        closed(&mut worker, true);
        let now = monotonic_us();
        let report = schedule
            .lock()
            .unwrap()
            .due(&sample(at), stamp(now, delivery), true);
        let expected = key(&report);
        worker
            .offer(&socket.path(), &report, &expected, now, request_deadline())
            .unwrap();
        let offer = take_closed_offer(&mut worker);
        assert!(offer.closed_output);
        assert!(offer.also.is_empty());
        assert_eq!(offer.token.key.delivery, delivery);
        worker
            .command(ToWorker::HoldClosed { token: offer.token }, now)
            .unwrap();
    }
    assert!(
        !socket
            .requests()
            .iter()
            .any(|request| matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. }))
    );
}
