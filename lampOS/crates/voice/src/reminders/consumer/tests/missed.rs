//! Real guarded Schedule calls and reopened journals; no played receipts.
use super::super::missed::Missed;
use super::*;
use crate::reminders::{Availability, Muted, availability::Observation};

const MINUTE: u64 = 60_000;

#[test]
fn backward_step_cannot_reuse_old_mute_coverage_for_a_series_created_after_return() {
    for reopen in [false, true] {
        let _scope =
            crate::scenario_clock::Scope::enter_at(Duration::from_secs(15), 122_000_000).unwrap();
        let (engine, _) = rings(9);
        let clock = IndependentClock::new(122_000, 16 * MINUTE + 1_000);
        let shared_clock = clock.clone();
        let shared = Arc::clone(&engine);
        let socket = Socket::new(move |request| {
            // Retry retention leaves the old sealed span present throughout
            // both clock bases. Merely retiring it would hide the defect.
            if matches!(request, Request::Get { id: 1 | 9 }) {
                return None;
            }
            Some(
                shared
                    .lock()
                    .unwrap()
                    .answer(request.clone(), &shared_clock.sample())
                    .unwrap_or_else(|error| refusal(error.code, error.message)),
            )
        });
        let mut journal = Disk::default();
        closed_interval(&mut journal, 14 * MINUTE, 16 * MINUTE);
        let mut state = saved(&journal);
        state["windows"][0]["from_us"] = json!(1_000_000);
        state["windows"][0]["through_us"] = json!(121_000_000);
        state["windows"][0]["proven_through_us"] = json!(121_000_000);
        let low = (WALL as u64 + 16 * MINUTE + 1_000) * 1_000 - 122_000_000;
        state["anchor"] = json!({"clock":CLOCK,"before_us":122_000_000,
            "after_us":122_000_000,"low_us":low,"high_us":low + 999});
        journal
            .commit(&serde_json::to_vec(&state).unwrap())
            .unwrap();
        let sealed = state["windows"][0]["wall"].clone();
        let ledger = Disk::default();
        let mut consumer = worker(ledger.clone(), journal.clone());
        availability_at(&mut consumer, 1, 122_000, 122_000, Availability::Available);
        sweep(&mut consumer, &socket); // First page does not reach the repeat.
        clock.advance(123_000, 14 * MINUTE);
        let new_id = {
            let mut engine = engine.lock().unwrap();
            let local = lamp_schedule::time::set_at(
                WALL + (15 * MINUTE) as i64,
                &clock.sample(),
                "Etc/UTC",
            )
            .unwrap()
            .0;
            let request = Request::Set {
                guard: guard(&engine, "new-series-after-return"),
                text: "A new repeat created after the return".into(),
                person: None,
                // An unwindowed Every starts one interval from creation;
                // this new series must fall inside the old sealed wall span.
                when: When::Daily {
                    time: local[11..16].into(),
                    zone: None,
                },
            };
            let created = engine.answer(request, &clock.sample()).unwrap();
            assert_eq!(created["due_unix_ms"], WALL + (15 * MINUTE) as i64);
            created["id"].as_u64().unwrap()
        };
        availability_at(&mut consumer, 2, 122_000, 123_000, Availability::Available);
        sweep(&mut consumer, &socket); // Detect and persist the incompatible basis.
        assert_eq!(saved(&journal)["windows"][0]["wall"], sealed);
        assert_eq!(saved(&journal)["windows"][0]["eligible"], false);
        if reopen {
            consumer = worker(ledger, journal.clone());
        }
        for second in 1..=61 {
            let boot = 123_000 + second * 1_000;
            clock.advance(boot, 14 * MINUTE + second * 1_000);
            availability_at(
                &mut consumer,
                second + 2,
                boot - 1_000,
                boot,
                Availability::Available,
            );
            sweep(&mut consumer, &socket);
        }
        let request = Request::Get { id: new_id };
        let value = engine
            .lock()
            .unwrap()
            .answer(request.clone(), &clock.sample())
            .unwrap();
        let pending = PendingEvidence::from_get(&request, &value).unwrap();
        assert_eq!(
            value["item"]["original_due_unix_ms"],
            WALL + (15 * MINUTE) as i64
        );
        assert_eq!(value["item"]["request_id"], "new-series-after-return");
        assert!(
            !consumer
                .missed
                .plan(&pending, &value["item"], SESSION)
                .unwrap(),
            "fresh Available proof allows this new round; old mute history cannot skip it"
        );
        assert_eq!(saved(&journal)["windows"][0]["wall"], sealed);
        assert_eq!(saved(&journal)["windows"][0]["eligible"], false);
        assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
        assert!(socket.requests().iter().all(|request| {
            !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. })
        }));
    }
}

#[test]
fn mute_from_13_to_18_skips_15_then_continuous_available_actually_offers_30() {
    for old_unknown_history in [false, true] {
        let _scope =
            crate::scenario_clock::Scope::enter_at(Duration::from_secs(20), 1_000_000).unwrap();
        let (engine, id) = rings(0);
        let clock = IndependentClock::new(1_000, 18 * MINUTE);
        let shared_clock = clock.clone();
        let shared = Arc::clone(&engine);
        let socket = Socket::new(move |request| {
            Some(
                shared
                    .lock()
                    .unwrap()
                    .answer(request.clone(), &shared_clock.sample())
                    .unwrap_or_else(|error| refusal(error.code, error.message)),
            )
        });
        let mut journal = Disk::default();
        closed_interval(&mut journal, 13 * MINUTE, 18 * MINUTE - 1);
        if old_unknown_history {
            let mut state = saved(&journal);
            state["quarantined"] = json!(true);
            journal
                .commit(&serde_json::to_vec(&state).unwrap())
                .unwrap();
        }
        let mut consumer = worker(Disk::default(), journal.clone());
        sweep(&mut consumer, &socket);
        availability_at(&mut consumer, 1, 1_000, 1_000, Availability::Available);
        sweep(&mut consumer, &socket);
        sweep(&mut consumer, &socket);
        assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
        for second in 1..=721 {
            let boot = 1_000 + second * 1_000;
            clock.advance(boot, 18 * MINUTE + second * 1_000);
            availability_at(
                &mut consumer,
                second + 1,
                boot - 1_000,
                boot,
                Availability::Available,
            );
            sweep(&mut consumer, &socket);
        }
        let now = monotonic_us();
        let due = engine
            .lock()
            .unwrap()
            .due(&clock.sample(), stamp(now, 1), true);
        consumer.tick(&socket.path(), Some(&due), now).unwrap();
        let offered = take_offer(&mut consumer);
        assert_eq!(offered.token.key.id, id);
        assert_eq!(
            offered.token.key.delivery, 2,
            "round 30 must actually be offered"
        );
        assert_eq!(
            socket
                .requests()
                .iter()
                .filter(|request| matches!(request, Request::SkipRepeat { .. }))
                .count(),
            1
        );
        assert!(
            socket
                .requests()
                .iter()
                .all(|request| !matches!(request, Request::Ack { .. }))
        );
        assert!(
            consumer
                .ledger
                .entries()
                .unwrap()
                .iter()
                .all(|entry| entry.completion.is_none())
        );
        assert_eq!(saved(&journal)["quarantined"], old_unknown_history);
    }
}

#[test]
fn available_proof_releases_only_the_exact_due_not_an_old_rounds_shown_successor() {
    let (engine, id) = rings(0);
    let socket = serve_at(&engine, 46 * MINUTE);
    let mut journal = Disk::default();
    journal
        .commit(
            &serde_json::to_vec(&json!({
                "kind":"lamp_voice_missed_rounds", "schema":2, "next":1,
                "windows":[], "intents":[], "quarantined":true,
                "available":{"id":0,"clock":CLOCK,"from_us":1,"through_us":2,
                    "wall":[WALL as u64 + 20 * MINUTE, WALL as u64 + 46 * MINUTE],
                    "proven_through_us":2,"eligible":true}
            }))
            .unwrap(),
        )
        .unwrap();
    let mut consumer = worker(Disk::default(), journal);
    sweep(&mut consumer, &socket);
    let request = Request::Get { id };
    let value = engine
        .lock()
        .unwrap()
        .answer(request.clone(), &sample(46 * MINUTE))
        .unwrap();
    assert_eq!(value["item"]["due_unix_ms"], WALL + (45 * MINUTE) as i64);
    let pending = PendingEvidence::from_get(&request, &value).unwrap();
    assert!(
        consumer
            .missed
            .plan(&pending, &value["item"], SESSION)
            .is_err()
    );
    assert!(
        socket.requests().iter().all(|request| {
            !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. })
        })
    );
}

#[test]
fn trusted_status_cannot_supply_missing_or_false_list_set_sample_trust() {
    for missing in [false, true] {
        let _scope =
            crate::scenario_clock::Scope::enter_at(Duration::from_secs(10), 1_000_000).unwrap();
        let (engine, id) = rings(0);
        let clock = IndependentClock::new(1_000, 15 * MINUTE - 2_000);
        let shared_clock = clock.clone();
        let shared = Arc::clone(&engine);
        let reject_sample = Arc::new(AtomicBool::new(false));
        let reject = Arc::clone(&reject_sample);
        let socket = Socket::new(move |request| {
            let mut response = shared
                .lock()
                .unwrap()
                .answer(request.clone(), &shared_clock.sample())
                .unwrap_or_else(|error| refusal(error.code, error.message));
            if matches!(request, Request::Status {}) {
                response["wall_trusted"] = json!(true);
            }
            if reject.load(Ordering::Acquire) && matches!(request, Request::ListSet { .. }) {
                if missing {
                    response.as_object_mut().unwrap().remove("wall_trusted");
                } else {
                    response["wall_trusted"] = json!(false);
                }
            }
            Some(response)
        });
        let journal = Disk::default();
        let mut consumer = worker(Disk::default(), journal.clone());
        sweep(&mut consumer, &socket);
        clock.advance(1_100, 15 * MINUTE - 1_900);
        availability_at(&mut consumer, 1, 1_100, 1_100, Availability::Away);
        clock.advance(4_000, 15 * MINUTE + 1_000);
        availability_at(&mut consumer, 2, 1_100, 4_000, Availability::Away);
        reject_sample.store(true, Ordering::Release);
        sweep(&mut consumer, &socket);
        assert_eq!(saved(&journal)["quarantined"], true);
        assert!(saved(&journal)["windows"].as_array().unwrap().is_empty());
        assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
        let request = Request::Get { id };
        let value = engine
            .lock()
            .unwrap()
            .answer(request.clone(), &clock.sample())
            .unwrap();
        let pending = PendingEvidence::from_get(&request, &value).unwrap();
        let mut reopened = worker(Disk::default(), journal);
        assert!(
            reopened
                .missed
                .plan(&pending, &value["item"], SESSION)
                .is_err()
        );
        assert!(socket.requests().iter().all(|request| {
            !matches!(
                request,
                Request::Status {} | Request::SkipRepeat { .. } | Request::Ack { .. }
            )
        }));
    }
}

#[test]
fn schema_one_intent_keeps_exact_identity_for_reconciliation_without_send_authority() {
    let (engine, _) = rings(0);
    let socket = serve_at(&engine, 46 * MINUTE);
    let mut journal = Disk::default();
    closed_interval(&mut journal, 27 * MINUTE, 32 * MINUTE);
    let mut consumer = worker(Disk::default(), journal.clone());
    sweep(&mut consumer, &socket);
    let mut old = saved(&journal);
    let exact = old["intents"][0]["request"].clone();
    old["schema"] = json!(1);
    old["intents"][0]
        .as_object_mut()
        .unwrap()
        .remove("authorized");
    journal.commit(&serde_json::to_vec(&old).unwrap()).unwrap();
    let mut reopened = worker(Disk::default(), journal.clone());
    assert_eq!(saved(&journal)["schema"], 3);
    assert_eq!(saved(&journal)["intents"][0]["request"], exact);
    assert_eq!(saved(&journal)["intents"][0]["authorized"], false);
    sweep(&mut reopened, &socket);
    assert_eq!(saved(&journal)["intents"][0]["request"], exact);
    assert!(
        socket.requests().iter().all(|request| {
            !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. })
        })
    );
    // The old process may have committed before losing its response. Reading
    // that advancement retires the same identity without retransmission.
    engine
        .lock()
        .unwrap()
        .answer(serde_json::from_value(exact).unwrap(), &sample(46 * MINUTE))
        .unwrap();
    sweep(&mut reopened, &socket);
    assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
    assert!(
        reopened
            .ledger
            .entries()
            .unwrap()
            .iter()
            .all(|entry| entry.completion.is_none())
    );
    assert!(
        socket.requests().iter().all(|request| {
            !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. })
        })
    );
}

fn worker(ledger: Disk, journal: Disk) -> Consumer<Disk> {
    Consumer::with_missed(
        DeliveryLedger::open(ledger, LEDGER_ID).unwrap(),
        SESSION.into(),
        Missed::open(Box::new(journal), CLOCK.into()).unwrap(),
    )
}

fn closed_interval(disk: &mut Disk, from: u64, through: u64) {
    disk.commit(
        &serde_json::to_vec(&json!({
            "kind":"lamp_voice_missed_rounds", "schema":2, "next":2,
            "windows":[{"id":1,"clock":CLOCK,"from_us":1,"through_us":2,
                "wall":[WALL as u64 + from, WALL as u64 + through],
                "proven_through_us":2,"eligible":true}], "intents":[]
        }))
        .unwrap(),
    )
    .unwrap();
}

fn saved(disk: &Disk) -> Value {
    serde_json::from_slice(&disk.load().unwrap().unwrap()).unwrap()
}

fn rings(one_offs: usize) -> (Arc<Mutex<Engine<Disk>>>, u64) {
    let mut engine = Engine::open(Disk::default(), "Etc/UTC", &sample(0), STORE_ID).unwrap();
    engine.allow_every(true);
    for index in 0..one_offs {
        let local = lamp_schedule::time::set_at(WALL + MINUTE as i64, &sample(0), "Etc/UTC")
            .unwrap()
            .0;
        engine
            .answer(
                Request::Set {
                    guard: guard(&engine, &format!("once-{index}")),
                    text: format!("Once {index}"),
                    person: None,
                    when: When::At {
                        time: local[11..16].into(),
                        day: Some(local[..10].into()),
                        zone: None,
                        fold: None,
                    },
                },
                &sample(0),
            )
            .unwrap();
    }
    let repeated = engine
        .answer(
            Request::Set {
                guard: guard(&engine, "repeat"),
                text: "Stretch".into(),
                person: None,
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
        .unwrap()["id"]
        .as_u64()
        .unwrap();
    (Arc::new(Mutex::new(engine)), repeated)
}

fn serve_at(engine: &Arc<Mutex<Engine<Disk>>>, ms: u64) -> Socket {
    let engine = Arc::clone(engine);
    Socket::new(move |request| {
        Some(
            engine
                .lock()
                .unwrap()
                .answer(request.clone(), &sample(ms))
                .unwrap_or_else(|error| refusal(error.code, error.message)),
        )
    })
}

fn sweep(consumer: &mut Consumer<Disk>, socket: &Socket) {
    consumer
        .missed_tick(&socket.path(), monotonic_us(), request_deadline())
        .unwrap();
    consumer.outgoing.clear();
}

#[test]
fn missed_intermediate_round_survives_restart_lost_reply_and_preserves_successor() {
    let (engine, id) = rings(1);
    let disk = Disk::default();
    let mut journal = Disk::default();
    // Original round 15, missed round 30, current shown round 45.
    closed_interval(&mut journal, 27 * MINUTE, 32 * MINUTE);
    let shared = Arc::clone(&engine);
    let socket = Socket::new(move |request| {
        let answer = shared
            .lock()
            .unwrap()
            .answer(request.clone(), &sample(46 * MINUTE))
            .unwrap_or_else(|error| refusal(error.code, error.message));
        if matches!(request, Request::SkipRepeat { .. }) {
            None
        } else {
            Some(answer)
        }
    });
    let mut first = worker(disk.clone(), journal.clone());
    sweep(&mut first, &socket);
    assert_eq!(
        saved(&journal)["intents"].as_array().unwrap().len(),
        1,
        "intent first"
    );
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::SkipRepeat { .. }))
    );
    drop(first);
    let mut reopened = worker(disk.clone(), journal.clone());
    reopened.retire_earlier_voices().unwrap();
    sweep(&mut reopened, &socket); // Commit, then lose the response.
    drop(reopened);
    let mut reopened = worker(disk, journal.clone());
    sweep(&mut reopened, &socket); // Exact Get resolves advancement without resending.
    assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
    let item = engine
        .lock()
        .unwrap()
        .answer(Request::Get { id }, &sample(46 * MINUTE))
        .unwrap();
    assert_eq!(item["item"]["delivery"], 2);
    assert_eq!(item["item"]["due_unix_ms"], WALL + (45 * MINUTE) as i64);
    assert_eq!(
        socket
            .requests()
            .iter()
            .filter(|request| matches!(request, Request::SkipRepeat { .. }))
            .count(),
        1
    );
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::Ack { .. }))
    );
    assert!(
        reopened
            .ledger
            .entries()
            .unwrap()
            .iter()
            .all(|entry| entry.completion.is_none())
    );
}

#[test]
fn conflict_rebases_same_intent_identity_and_fixed_boundary_only() {
    let (engine, _) = rings(0);
    let mut journal = Disk::default();
    closed_interval(&mut journal, 27 * MINUTE, 32 * MINUTE);
    let shared = Arc::clone(&engine);
    let mut first_skip = true;
    let socket = Socket::new(move |request| {
        let mut engine = shared.lock().unwrap();
        if matches!(request, Request::SkipRepeat { .. }) && first_skip {
            first_skip = false;
            let guard = guard(&engine, "unrelated-write");
            engine
                .answer(
                    Request::Set {
                        guard,
                        text: "Later".into(),
                        person: None,
                        when: When::After { seconds: 60 },
                    },
                    &sample(46 * MINUTE),
                )
                .unwrap();
        }
        Some(
            engine
                .answer(request.clone(), &sample(46 * MINUTE))
                .unwrap_or_else(|error| refusal(error.code, error.message)),
        )
    });
    let mut consumer = worker(Disk::default(), journal.clone());
    for _ in 0..4 {
        sweep(&mut consumer, &socket);
    }
    let skips: Vec<_> = socket
        .requests()
        .into_iter()
        .filter(|request| matches!(request, Request::SkipRepeat { .. }))
        .collect();
    assert_eq!(skips.len(), 2);
    let (
        Request::SkipRepeat {
            guard: before,
            id,
            delivery,
            through_unix_ms,
        },
        Request::SkipRepeat {
            guard: after,
            id: later_id,
            delivery: later_delivery,
            through_unix_ms: later_through,
        },
    ) = (&skips[0], &skips[1])
    else {
        unreachable!()
    };
    assert!(after.revision > before.revision);
    assert_eq!(before.request_id, after.request_id);
    assert_eq!(
        (id, delivery, through_unix_ms),
        (later_id, later_delivery, later_through)
    );
    assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
}

#[test]
fn a_reused_key_with_another_set_identity_never_receives_the_old_skip() {
    let (engine, _) = rings(0);
    let mut journal = Disk::default();
    closed_interval(&mut journal, 27 * MINUTE, 32 * MINUTE);
    let original = serve_at(&engine, 46 * MINUTE);
    let mut consumer = worker(Disk::default(), journal.clone());
    sweep(&mut consumer, &original);
    assert_eq!(saved(&journal)["intents"].as_array().unwrap().len(), 1);
    let shared = Arc::clone(&engine);
    let reused = Socket::new(move |request| {
        let mut value = shared
            .lock()
            .unwrap()
            .answer(request.clone(), &sample(46 * MINUTE))
            .unwrap();
        if matches!(request, Request::Get { .. }) {
            value["item"]["request_id"] = json!("another-set");
        }
        Some(value)
    });
    sweep(&mut consumer, &reused);
    assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
    assert!(
        reused
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. }))
    );
}

#[test]
fn old_server_holds_exact_repeat_but_pending_one_offs_join_before_ten_minutes() {
    let (engine, id) = rings(3);
    let mut journal = Disk::default();
    closed_interval(&mut journal, 14 * MINUTE, 16 * MINUTE);
    let shared = Arc::clone(&engine);
    let socket = Socket::new(move |request| {
        if matches!(request, Request::SkipRepeat { .. }) {
            return Some(refusal("bad_request", "older Schedule"));
        }
        Some(
            shared
                .lock()
                .unwrap()
                .answer(request.clone(), &sample(16 * MINUTE))
                .unwrap_or_else(|error| refusal(error.code, error.message)),
        )
    });
    let mut consumer = worker(Disk::default(), journal.clone());
    for _ in 0..3 {
        sweep(&mut consumer, &socket);
    }
    assert_eq!(saved(&journal)["intents"][0]["key"]["id"], id);
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::Ack { .. }))
    );
    let now = monotonic_us();
    consumer
        .command(
            ToWorker::Availability {
                observation: Observation {
                    closed_output: false,
                    sequence: 1,
                    since_us: now,
                    at_us: now,
                    presence: Availability::Available,
                    muted: None,
                },
            },
            now,
        )
        .unwrap();
    consumer.outgoing.clear();
    let due = engine
        .lock()
        .unwrap()
        .due(&sample(16 * MINUTE), stamp(now, 1), true);
    consumer.tick(&socket.path(), Some(&due), now).unwrap();
    assert_eq!(
        take_offer(&mut consumer).also.len(),
        2,
        "unsupported skip cannot hold unrelated one-offs"
    );
    // Separate young one-offs: they join without needing the old lateness threshold.
    let (young, _) = rings(3);
    let young_socket = serve_at(&young, 5 * MINUTE);
    let mut ready = worker(Disk::default(), Disk::default());
    let now = monotonic_us();
    ready
        .command(
            ToWorker::Availability {
                observation: Observation {
                    closed_output: false,
                    sequence: 1,
                    since_us: now,
                    at_us: now,
                    presence: Availability::Available,
                    muted: None,
                },
            },
            now,
        )
        .unwrap();
    ready.outgoing.clear();
    young.lock().unwrap().tick(&sample(5 * MINUTE)).unwrap();
    let due = young
        .lock()
        .unwrap()
        .due(&sample(5 * MINUTE), stamp(now, 1), true);
    ready.tick(&young_socket.path(), Some(&due), now).unwrap();
    let offer = take_offer(&mut ready);
    assert_eq!(offer.also.len(), 2);
    assert!(offer.late_by_ms.unwrap() < lamp_schedule::engine::SAID_LATE_MS);
}

#[test]
fn current_one_off_does_not_block_repeat_scan_and_skips_have_no_audio_proof() {
    let (engine, _) = rings(1);
    let socket = serve_at(&engine, 46 * MINUTE);
    engine.lock().unwrap().tick(&sample(46 * MINUTE)).unwrap();
    let ledger = Disk::default();
    let journal = Disk::default();
    let mut consumer = worker(ledger, journal.clone());
    let now = monotonic_us();
    consumer
        .command(
            ToWorker::Availability {
                observation: Observation {
                    closed_output: false,
                    sequence: 1,
                    since_us: now,
                    at_us: now,
                    presence: Availability::Available,
                    muted: None,
                },
            },
            now,
        )
        .unwrap();
    consumer.outgoing.clear();
    let due = engine
        .lock()
        .unwrap()
        .due(&sample(46 * MINUTE), stamp(now, 1), true);
    consumer.tick(&socket.path(), Some(&due), now).unwrap();
    let offered = take_offer(&mut consumer);
    assert_eq!(offered.token.key.id, 1);
    // Load an already durable unavailable interval without retiring the current one-off.
    let mut journal = journal;
    closed_interval(&mut journal, 27 * MINUTE, 32 * MINUTE);
    consumer.missed = Missed::open(Box::new(journal.clone()), CLOCK.into()).unwrap();
    for _ in 0..3 {
        sweep(&mut consumer, &socket);
    }
    assert_eq!(consumer.current.as_ref().unwrap().token, offered.token);
    let one_off = engine
        .lock()
        .unwrap()
        .answer(Request::Get { id: 1 }, &sample(46 * MINUTE))
        .unwrap();
    assert_eq!(one_off["item"]["state"], "pending");
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::Ack { .. }))
    );
}

#[test]
fn failed_intent_commit_never_sends_skip_and_unknown_never_discards() {
    let (engine, _) = rings(0);
    let socket = serve_at(&engine, 46 * MINUTE);
    let mut journal = Disk::default();
    closed_interval(&mut journal, 27 * MINUTE, 32 * MINUTE);
    let mut consumer = worker(Disk::default(), journal.clone());
    journal.0.lock().unwrap().fail = true;
    assert!(
        consumer
            .missed_tick(&socket.path(), monotonic_us(), request_deadline())
            .is_err()
    );
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. }))
    );
    let journal = Disk::default();
    let mut unknown = worker(Disk::default(), journal.clone());
    let now = monotonic_us();
    unknown
        .command(
            ToWorker::Availability {
                observation: Observation {
                    closed_output: false,
                    sequence: 1,
                    since_us: now,
                    at_us: now,
                    presence: Availability::Unknown,
                    muted: None,
                },
            },
            now,
        )
        .unwrap();
    sweep(&mut unknown, &socket);
    assert!(!unknown.missed.available(now));
    assert!(
        journal.load().unwrap().is_none(),
        "unknown creates no discard evidence"
    );
}

#[test]
fn a_commit_then_sync_failure_recovers_its_kept_intent_without_speaking() {
    struct CommitThenFail(Disk);
    impl Persistence for CommitThenFail {
        fn load(&self) -> io::Result<Option<Vec<u8>>> {
            self.0.load()
        }
        fn commit(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.0.commit(bytes)?;
            Err(io::Error::other("authored failure after durable commit"))
        }
    }
    let (engine, _) = rings(0);
    let socket = serve_at(&engine, 46 * MINUTE);
    let mut journal = Disk::default();
    closed_interval(&mut journal, 27 * MINUTE, 32 * MINUTE);
    let ledger = Disk::default();
    let mut consumer = Consumer::with_missed(
        DeliveryLedger::open(ledger.clone(), LEDGER_ID).unwrap(),
        SESSION.into(),
        Missed::open(Box::new(CommitThenFail(journal.clone())), CLOCK.into()).unwrap(),
    );
    assert!(
        consumer
            .missed_tick(&socket.path(), monotonic_us(), request_deadline())
            .is_err()
    );
    assert_eq!(saved(&journal)["intents"].as_array().unwrap().len(), 1);
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::SkipRepeat { .. }))
    );
    drop(consumer);
    let mut recovered = worker(ledger, journal);
    for _ in 0..3 {
        sweep(&mut recovered, &socket);
    }
    assert_eq!(
        socket
            .requests()
            .iter()
            .filter(|request| matches!(request, Request::SkipRepeat { .. }))
            .count(),
        1
    );
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::Ack { .. }))
    );
}

#[test]
fn an_unobserved_gap_before_return_is_not_persisted_as_absence() {
    let journal = Disk::default();
    let mut consumer = worker(Disk::default(), journal.clone());
    for (sequence, at_us, presence) in [
        (1, 1_000_000, Availability::Away),
        (2, 20_000_000, Availability::Available),
    ] {
        consumer
            .command(
                ToWorker::Availability {
                    observation: Observation {
                        closed_output: false,
                        sequence,
                        since_us: at_us,
                        at_us,
                        presence,
                        muted: None,
                    },
                },
                at_us,
            )
            .unwrap();
    }
    assert!(saved(&journal)["windows"].as_array().unwrap().is_empty());
    assert_eq!(saved(&journal)["quarantined"], true);
}

#[test]
fn unknown_renews_current_offer_but_cannot_start_the_next_one() {
    let (engine, _) = rings(1);
    engine.lock().unwrap().tick(&sample(5 * MINUTE)).unwrap();
    let socket = serve_at(&engine, 5 * MINUTE);
    let mut consumer = worker(Disk::default(), Disk::default());
    let now = monotonic_us();
    consumer
        .command(
            ToWorker::Availability {
                observation: Observation {
                    closed_output: false,
                    sequence: 1,
                    since_us: now,
                    at_us: now,
                    presence: Availability::Available,
                    muted: None,
                },
            },
            now,
        )
        .unwrap();
    consumer.outgoing.clear();
    let due = engine
        .lock()
        .unwrap()
        .due(&sample(5 * MINUTE), stamp(now, 1), true);
    consumer.tick(&socket.path(), Some(&due), now).unwrap();
    let first = take_offer(&mut consumer);
    consumer
        .command(
            ToWorker::Availability {
                observation: Observation {
                    closed_output: false,
                    sequence: 2,
                    since_us: now + 1,
                    at_us: now + 1,
                    presence: Availability::Unknown,
                    muted: None,
                },
            },
            now + 1,
        )
        .unwrap();
    consumer.outgoing.clear();
    consumer.tick(&socket.path(), Some(&due), now + 1).unwrap();
    assert_eq!(
        take_offer(&mut consumer).token,
        first.token,
        "existing owner keeps its lease"
    );
    consumer
        .command(
            ToWorker::Retire {
                token: first.token.clone(),
                proof: QualifiedRetirement {
                    correlation: first.token.correlation.clone(),
                    retired_by_session: SESSION.into(),
                    basis: RetirementBasis::NeverAdmitted {},
                },
                heard_some: false,
                light_cut: false,
            },
            now + 2,
        )
        .unwrap();
    consumer.outgoing.clear();
    consumer.tick(&socket.path(), Some(&due), now + 2).unwrap();
    no_offer(&consumer);
}

#[test]
fn old_boot_unmapped_interval_holds_repeats_and_survives_scan() {
    let (engine, id) = rings(0);
    let socket = serve_at(&engine, 46 * MINUTE);
    let mut journal = Disk::default();
    closed_interval(&mut journal, 27 * MINUTE, 32 * MINUTE);
    let mut state = saved(&journal);
    state["windows"][0]["clock"] = json!("previous-boot");
    state["windows"][0]["wall"] = Value::Null;
    state["windows"][0]["proven_through_us"] = Value::Null;
    journal
        .commit(&serde_json::to_vec(&state).unwrap())
        .unwrap();
    let mut consumer = worker(Disk::default(), journal.clone());
    sweep(&mut consumer, &socket);
    assert!(saved(&journal)["windows"].as_array().unwrap().is_empty());
    assert_eq!(saved(&journal)["quarantined"], true);
    let request = Request::Get { id };
    let value = engine
        .lock()
        .unwrap()
        .answer(request.clone(), &sample(46 * MINUTE))
        .unwrap();
    let pending = PendingEvidence::from_get(&request, &value).unwrap();
    assert!(
        consumer
            .missed
            .plan(&pending, &value["item"], SESSION)
            .is_err()
    );
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. }))
    );
}

#[test]
fn delayed_page_cannot_shift_a_closed_interval_over_the_next_occurrence() {
    let (engine, _) = rings(0);
    let start = monotonic_us();
    let began = Instant::now();
    let mut journal = Disk::default();
    // The person returned 20 ms before minute 30. Reading the page takes
    // longer than that; treating tick start as its clock sample would skip 30.
    journal
        .commit(
            &serde_json::to_vec(&json!({
                "kind":"lamp_voice_missed_rounds", "schema":1, "next":2,
                "windows":[{"id":1,"clock":CLOCK,
                    "from_us":start - 40_000,
                    "through_us":start - 30_000,"wall":null}], "intents":[]
            }))
            .unwrap(),
        )
        .unwrap();
    let shared = Arc::clone(&engine);
    let socket = Socket::new(move |request| {
        if matches!(request, Request::ListSet { .. }) {
            thread::sleep(Duration::from_millis(80));
        }
        let at = sample(15 * MINUTE + 10 + began.elapsed().as_millis() as u64);
        Some(
            shared
                .lock()
                .unwrap()
                .answer(request.clone(), &at)
                .unwrap_or_else(|error| refusal(error.code, error.message)),
        )
    });
    let mut consumer = worker(Disk::default(), journal.clone());
    consumer
        .missed_tick(
            &socket.path(),
            start,
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
    assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
    assert!(
        saved(&journal)["windows"].as_array().unwrap().is_empty(),
        "unanchored history is compacted instead of mapped by a delayed page"
    );
    assert_eq!(saved(&journal)["quarantined"], true);
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. }))
    );
}

#[test]
fn explicit_mute_keeps_one_off_observable_while_unknown_is_not_a_skip() {
    let (engine, _) = rings(1);
    let socket = serve_at(&engine, 5 * MINUTE);
    let mut consumer = worker(Disk::default(), Disk::default());
    let now = monotonic_us();
    consumer
        .command(
            ToWorker::Availability {
                observation: Observation {
                    closed_output: false,
                    sequence: 1,
                    since_us: now - 1_000_000,
                    at_us: now,
                    presence: Availability::Unknown,
                    muted: Some(Muted::Slide),
                },
            },
            now,
        )
        .unwrap();
    consumer.outgoing.clear();
    consumer
        .missed_tick(&socket.path(), now, request_deadline())
        .unwrap();
    assert!(
        consumer
            .outgoing
            .iter()
            .any(|message| matches!(message, FromWorker::Owed { .. }))
    );
    assert!(!consumer.missed.available(now));
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. }))
    );
}

#[test]
fn old_one_off_local_metadata_is_validated_bounded_and_preserves_original_text() {
    let (engine, _) = rings(1);
    let value = engine
        .lock()
        .unwrap()
        .answer(Request::Get { id: 1 }, &sample(3 * 3_600_000))
        .unwrap();
    let local = due_local(&value["item"]).unwrap();
    assert!(local.len() <= 40 && !local.contains('['));
    let mut malformed = value["item"].clone();
    malformed["local"] = json!("2026-99-99T99:99:99+07:00[Asia/Ho_Chi_Minh]");
    assert!(due_local(&malformed).is_none());
    malformed = value["item"].clone();
    malformed["late_by_ms"] = Value::Null;
    assert!(due_local(&malformed).is_none());
    assert_eq!(value["item"]["text"], "Once 0");
}

/// Both peers use the authored boot clock; only wall time is stepped. Nothing
/// here treats a backwards wall adjustment as a backwards monotonic clock.
#[derive(Clone)]
struct IndependentClock(Arc<Mutex<ClockSample>>);
impl IndependentClock {
    fn new(boot_ms: u64, wall_ms: u64) -> Self {
        Self(Arc::new(Mutex::new(ClockSample {
            boot_ms,
            unix_ms: WALL + wall_ms as i64,
            boot_id: CLOCK.into(),
            wall_trusted: true,
        })))
    }
    fn sample(&self) -> ClockSample {
        self.0.lock().unwrap().clone()
    }
    fn advance(&self, boot_ms: u64, wall_ms: u64) {
        let mut at = self.0.lock().unwrap();
        assert!(boot_ms > at.boot_ms);
        crate::scenario_clock::elapse_in_pass(Duration::from_millis(boot_ms - at.boot_ms)).unwrap();
        at.boot_ms = boot_ms;
        at.unix_ms = WALL + wall_ms as i64;
    }
}

fn availability_at(
    consumer: &mut Consumer<Disk>,
    sequence: u64,
    since_ms: u64,
    at_ms: u64,
    presence: Availability,
) {
    consumer
        .command(
            ToWorker::Availability {
                observation: Observation {
                    closed_output: false,
                    sequence,
                    since_us: since_ms * 1_000,
                    at_us: at_ms * 1_000,
                    presence,
                    muted: None,
                },
            },
            at_ms * 1_000,
        )
        .unwrap();
    consumer.outgoing.clear();
}

#[test]
fn forward_and_backward_steps_between_scan_pages_and_reopen_never_move_closed_coverage() {
    for reopen in [false, true] {
        for forward in [false, true] {
            let _scope =
                crate::scenario_clock::Scope::enter_at(Duration::from_secs(15), 1_000_000).unwrap();
            let (engine, id) = rings(9);
            let baseline = if forward {
                14 * MINUTE - 1_000
            } else {
                15 * MINUTE + 39_000
            };
            let clock = IndependentClock::new(1_000, baseline);
            let shared_clock = clock.clone();
            let shared = Arc::clone(&engine);
            let retain_history = Arc::new(AtomicBool::new(true));
            let retain = Arc::clone(&retain_history);
            let socket = Socket::new(move |request| {
                if retain.load(Ordering::Acquire) && matches!(request, Request::Get { id: 1 }) {
                    return None;
                }
                Some(
                    shared
                        .lock()
                        .unwrap()
                        .answer(request.clone(), &shared_clock.sample())
                        .unwrap_or_else(|error| refusal(error.code, error.message)),
                )
            });
            let journal = Disk::default();
            let ledger = Disk::default();
            let mut consumer = worker(ledger.clone(), journal.clone());
            sweep(&mut consumer, &socket); // Left anchor, before any absence.
            clock.advance(2_000, baseline + 1_000);
            availability_at(&mut consumer, 1, 2_000, 2_000, Availability::Away);
            for second in 1..=30 {
                let boot = 2_000 + second * 1_000;
                clock.advance(boot, baseline + boot - 1_000);
                availability_at(
                    &mut consumer,
                    second + 1,
                    boot - 1_000,
                    boot,
                    Availability::Away,
                );
                sweep(&mut consumer, &socket);
            }
            clock.advance(32_001, baseline + 31_001);
            availability_at(&mut consumer, 32, 32_001, 32_001, Availability::Available);
            sweep(&mut consumer, &socket); // Eight one-offs leave another page.
            let sealed = saved(&journal)["windows"][0]["wall"].clone();
            assert!(sealed.is_array());
            assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
            assert!(
                socket
                    .requests()
                    .iter()
                    .any(|request| matches!(request, Request::ListSet { after_id: 8, .. }))
            );
            retain_history.store(false, Ordering::Release);
            if reopen {
                consumer = worker(ledger, journal.clone());
            }
            let wall = if forward {
                baseline + 92_001
            } else {
                baseline - 27_999
            };
            clock.advance(33_001, wall);
            sweep(&mut consumer, &socket);
            if reopen {
                assert_eq!(saved(&journal)["windows"][0]["wall"], sealed);
                sweep(&mut consumer, &socket);
            }
            assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
            assert!(socket.requests().iter().all(|request| {
                !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. })
            }));
            let item = engine
                .lock()
                .unwrap()
                .answer(Request::Get { id }, &clock.sample())
                .unwrap();
            assert_eq!(item["item"]["delivery"], 1);
            assert_eq!(
                item["item"]["original_due_unix_ms"],
                WALL + (15 * MINUTE) as i64
            );
        }
    }
}

#[test]
fn backward_step_with_failed_open_refresh_and_recovery_never_plans_from_a_renewal() {
    let _scope =
        crate::scenario_clock::Scope::enter_at(Duration::from_secs(10), 1_000_000).unwrap();
    let (engine, id) = rings(9);
    // The round became pending while available, before a first correction.
    engine
        .lock()
        .unwrap()
        .tick(&ClockSample {
            boot_ms: 1,
            unix_ms: WALL + (16 * MINUTE) as i64,
            boot_id: CLOCK.into(),
            wall_trusted: true,
        })
        .unwrap();
    let clock = IndependentClock::new(1_000, 15 * MINUTE - 2_000);
    let shared_clock = clock.clone();
    let shared = Arc::clone(&engine);
    let fail_page = Arc::new(AtomicBool::new(false));
    let fail = Arc::clone(&fail_page);
    let socket = Socket::new(move |request| {
        if fail.load(Ordering::Acquire) && matches!(request, Request::ListSet { .. }) {
            return None;
        }
        Some(
            shared
                .lock()
                .unwrap()
                .answer(request.clone(), &shared_clock.sample())
                .unwrap_or_else(|error| refusal(error.code, error.message)),
        )
    });
    let journal = Disk::default();
    let ledger = Disk::default();
    let mut consumer = worker(ledger.clone(), journal.clone());
    sweep(&mut consumer, &socket);
    clock.advance(1_100, 15 * MINUTE - 1_900);
    availability_at(&mut consumer, 1, 1_100, 1_100, Availability::Away);
    clock.advance(2_000, 15 * MINUTE - 1_000);
    availability_at(&mut consumer, 2, 1_100, 2_000, Availability::Away);
    // Keep the first page unfinished so its already proven prefix remains.
    let request = Request::Get { id };
    sweep(&mut consumer, &socket);
    let before = saved(&journal)["windows"][0]["wall"].clone();
    assert!(
        before.is_array(),
        "the first page retains its proven prefix"
    );
    clock.advance(4_000, 14 * MINUTE + 1_000);
    availability_at(&mut consumer, 3, 2_000, 4_000, Availability::Away);
    fail_page.store(true, Ordering::Release);
    sweep(&mut consumer, &socket);
    assert_eq!(saved(&journal)["windows"][0]["wall"], before);
    let value = engine
        .lock()
        .unwrap()
        .answer(request.clone(), &clock.sample())
        .unwrap();
    let pending = PendingEvidence::from_get(&request, &value).unwrap();
    assert!(
        consumer
            .missed
            .plan(&pending, &value["item"], SESSION)
            .is_err()
    );
    assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
    availability_at(&mut consumer, 4, 4_000, 4_000, Availability::Available);
    consumer = worker(ledger, journal.clone());
    sweep(&mut consumer, &socket); // Recovery precedes the still-failing refresh.
    fail_page.store(false, Ordering::Release);
    clock.advance(5_000, 14 * MINUTE + 2_000);
    sweep(&mut consumer, &socket);
    sweep(&mut consumer, &socket);
    assert_eq!(saved(&journal)["quarantined"], true);
    assert!(saved(&journal)["intents"].as_array().unwrap().is_empty());
    assert!(
        socket.requests().iter().all(|request| {
            !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. })
        })
    );
}

#[test]
fn start_muted_unknown_prefix_does_not_disable_a_later_proven_missed_round() {
    let _scope =
        crate::scenario_clock::Scope::enter_at(Duration::from_secs(10), 1_000_000).unwrap();
    let (engine, id) = rings(0);
    let clock = IndependentClock::new(1_000, 15 * MINUTE - 3_000);
    let shared_clock = clock.clone();
    let shared = Arc::clone(&engine);
    let socket = Socket::new(move |request| {
        Some(
            shared
                .lock()
                .unwrap()
                .answer(request.clone(), &shared_clock.sample())
                .unwrap_or_else(|error| refusal(error.code, error.message)),
        )
    });
    let journal = Disk::default();
    let mut consumer = worker(Disk::default(), journal.clone());
    consumer
        .command(
            ToWorker::Availability {
                observation: Observation {
                    closed_output: false,
                    sequence: 1,
                    since_us: 1_000_000,
                    at_us: 1_000_000,
                    presence: Availability::Unknown,
                    muted: Some(Muted::Slide),
                },
            },
            1_000_000,
        )
        .unwrap();
    sweep(&mut consumer, &socket);
    assert_eq!(saved(&journal)["quarantined"], true);
    for step in 1..=4 {
        let boot = 1_000 + step * 1_000;
        clock.advance(boot, 15 * MINUTE - 3_000 + step * 1_000);
        consumer
            .command(
                ToWorker::Availability {
                    observation: Observation {
                        closed_output: false,
                        sequence: step + 1,
                        since_us: (boot - 1_000) * 1_000,
                        at_us: boot * 1_000,
                        presence: Availability::Unknown,
                        muted: Some(Muted::Slide),
                    },
                },
                boot * 1_000,
            )
            .unwrap();
        sweep(&mut consumer, &socket);
    }
    assert_eq!(saved(&journal)["intents"].as_array().unwrap().len(), 1);
    sweep(&mut consumer, &socket);
    sweep(&mut consumer, &socket);
    let item = engine
        .lock()
        .unwrap()
        .answer(Request::Get { id }, &clock.sample())
        .unwrap();
    assert_eq!(item["item"]["delivery"], 2);
    assert_eq!(item["item"]["due_unix_ms"], WALL + (30 * MINUTE) as i64);
    assert_eq!(
        socket
            .requests()
            .iter()
            .filter(|request| matches!(request, Request::SkipRepeat { .. }))
            .count(),
        1
    );
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::Ack { .. }))
    );
}

#[test]
fn repeat_at_a_scanned_prefixs_uncertainty_edge_is_skipped_by_the_next_proven_tail() {
    let _scope =
        crate::scenario_clock::Scope::enter_at(Duration::from_secs(10), 1_000_000).unwrap();
    let (engine, id) = rings(0);
    let clock = IndependentClock::new(1_000, 15 * MINUTE - 900);
    let shared_clock = clock.clone();
    let shared = Arc::clone(&engine);
    let socket = Socket::new(move |request| {
        Some(
            shared
                .lock()
                .unwrap()
                .answer(request.clone(), &shared_clock.sample())
                .unwrap_or_else(|error| refusal(error.code, error.message)),
        )
    });
    let journal = Disk::default();
    let mut consumer = worker(Disk::default(), journal.clone());
    sweep(&mut consumer, &socket);
    clock.advance(2_000, 15 * MINUTE + 100);
    availability_at(&mut consumer, 1, 1_100, 1_900, Availability::Away);
    sweep(&mut consumer, &socket);
    // Round 15 is pending, but the first inward proof stops one millisecond
    // before it. Scanning that prefix must preserve its raw uncertainty tail.
    let state = saved(&journal);
    assert_eq!(
        state["windows"][0]["scanned_wall_through"],
        WALL + (15 * MINUTE) as i64 - 1
    );
    assert!(state["windows"][0]["wall"].is_null());
    assert!(state["intents"].as_array().unwrap().is_empty());
    clock.advance(3_000, 15 * MINUTE + 1_100);
    availability_at(&mut consumer, 2, 1_900, 2_900, Availability::Away);
    sweep(&mut consumer, &socket);
    assert_eq!(saved(&journal)["intents"].as_array().unwrap().len(), 1);
    sweep(&mut consumer, &socket);
    sweep(&mut consumer, &socket);
    let item = engine
        .lock()
        .unwrap()
        .answer(Request::Get { id }, &clock.sample())
        .unwrap();
    assert_eq!(item["item"]["delivery"], 2);
    assert_eq!(item["item"]["due_unix_ms"], WALL + (30 * MINUTE) as i64);
    assert_eq!(
        socket
            .requests()
            .iter()
            .filter(|request| matches!(request, Request::SkipRepeat { .. }))
            .count(),
        1
    );
    assert!(
        socket
            .requests()
            .iter()
            .all(|request| !matches!(request, Request::Ack { .. }))
    );
    assert_eq!(saved(&journal)["quarantined"], false);
}

#[test]
fn old_boot_uncertainty_and_80_cycles_hold_unproven_repeats_but_deliver_one_offs() {
    let _scope =
        crate::scenario_clock::Scope::enter_at(Duration::from_secs(10), 1_000_000).unwrap();
    let (engine, id) = rings(1);
    let clock = IndependentClock::new(1_000, 46 * MINUTE);
    let shared_clock = clock.clone();
    let shared = Arc::clone(&engine);
    let socket = Socket::new(move |request| {
        Some(
            shared
                .lock()
                .unwrap()
                .answer(request.clone(), &shared_clock.sample())
                .unwrap_or_else(|error| refusal(error.code, error.message)),
        )
    });
    let mut journal = Disk::default();
    closed_interval(&mut journal, 27 * MINUTE, 32 * MINUTE);
    let mut state = saved(&journal);
    state["windows"][0]["clock"] = json!("previous-boot");
    state["windows"][0]["wall"] = Value::Null;
    state["windows"][0]["proven_through_us"] = Value::Null;
    journal
        .commit(&serde_json::to_vec(&state).unwrap())
        .unwrap();
    let mut consumer = worker(Disk::default(), journal.clone());
    for cycle in 1..=80 {
        let boot = 1_000 + cycle * 10;
        clock.advance(boot, 46 * MINUTE + cycle * 10);
        availability_at(&mut consumer, cycle * 2 - 1, boot, boot, Availability::Away);
        availability_at(
            &mut consumer,
            cycle * 2,
            boot + 1,
            boot + 1,
            Availability::Available,
        );
    }
    clock.advance(1_802, 46 * MINUTE + 802);
    let now = monotonic_us();
    engine.lock().unwrap().tick(&clock.sample()).unwrap();
    let due = engine
        .lock()
        .unwrap()
        .due(&clock.sample(), stamp(now, 1), true);
    consumer.tick(&socket.path(), Some(&due), now).unwrap();
    assert_eq!(take_offer(&mut consumer).token.key.id, 1);
    assert!(saved(&journal)["windows"].as_array().unwrap().len() <= 64);
    assert_eq!(saved(&journal)["quarantined"], true);
    assert!(journal.load().unwrap().unwrap().len() < 128 * 1024);
    let request = Request::Get { id };
    let value = engine
        .lock()
        .unwrap()
        .answer(request.clone(), &clock.sample())
        .unwrap();
    let pending = PendingEvidence::from_get(&request, &value).unwrap();
    assert!(
        consumer
            .missed
            .plan(&pending, &value["item"], SESSION)
            .is_err()
    );
    let mut reopened = worker(Disk::default(), journal);
    assert!(
        reopened
            .missed
            .plan(&pending, &value["item"], SESSION)
            .is_err()
    );
    assert!(
        socket.requests().iter().all(|request| {
            !matches!(request, Request::SkipRepeat { .. } | Request::Ack { .. })
        })
    );
}
