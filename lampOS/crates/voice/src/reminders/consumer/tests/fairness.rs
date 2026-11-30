//! Slow missed-round maintenance cannot consume unrelated delivery's budget.
use super::super::missed::Missed;
use super::*;
use crate::reminders::{Availability, Muted, availability::Observation};

#[test]
fn timed_out_missed_scan_still_offers_a_one_off_and_does_not_delay_its_renewal() {
    let engine = Arc::new(Mutex::new(prepared_engine(Disk::default(), 1)));
    let shared = Arc::clone(&engine);
    let mut delayed = false;
    let socket = Socket::new(move |request| {
        if !delayed && matches!(request, Request::Status {} | Request::ListSet { .. }) {
            delayed = true;
            thread::sleep(REQUEST_BUDGET + Duration::from_millis(75));
        }
        Some(answer(&mut shared.lock().unwrap(), request))
    });
    let missed = Missed::open(Box::<Disk>::default(), CLOCK.into()).unwrap();
    let mut consumer = Consumer::with_missed(
        DeliveryLedger::open(Disk::default(), LEDGER_ID).unwrap(),
        SESSION.into(),
        missed,
    );
    let now = monotonic_us();
    for observation in [
        Observation {
            closed_output: false,
            sequence: 1,
            since_us: now - 100_000,
            at_us: now - 100_000,
            presence: Availability::Unknown,
            muted: Some(Muted::Slide),
        },
        Observation {
            closed_output: false,
            sequence: 2,
            since_us: now,
            at_us: now,
            presence: Availability::Available,
            muted: None,
        },
    ] {
        consumer
            .command(ToWorker::Availability { observation }, now)
            .unwrap();
    }
    consumer.outgoing.clear();
    let due = due(&engine.lock().unwrap(), now);
    let started = Instant::now();
    consumer.tick(&socket.path(), Some(&due), now).unwrap();
    let first_elapsed = started.elapsed();
    let first = take_offer(&mut consumer);
    assert!(first.fresh(monotonic_us()));
    assert_eq!(first.token.key, key(&due));
    let maintenance = |requests: Vec<Request>| {
        requests
            .iter()
            .filter(|request| matches!(request, Request::Status {} | Request::ListSet { .. }))
            .count()
    };
    let attempted = maintenance(socket.requests());
    assert!(attempted > 0, "the timed-out maintenance path must run");
    assert!(first_elapsed >= REQUEST_BUDGET);

    let started = Instant::now();
    consumer
        .tick(&socket.path(), Some(&due), monotonic_us())
        .unwrap();
    let warm_elapsed = started.elapsed();
    let renewed = take_offer(&mut consumer);
    assert_eq!(renewed.token.key, first.token.key);
    assert!(renewed.fresh(monotonic_us()));
    assert_eq!(maintenance(socket.requests()), attempted);
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. }))
    );
    eprintln!(
        "one-off host offer under maintenance timeout: first_us={} warm_us={}",
        first_elapsed.as_micros(),
        warm_elapsed.as_micros()
    );
}
