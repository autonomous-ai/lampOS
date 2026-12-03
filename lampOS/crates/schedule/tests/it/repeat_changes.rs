//! #9067: creation reuse, durable skip receipts and fixed missed boundaries.
use super::*;
use lamp_schedule::time::Weekday;

fn daily() -> When {
    When::Daily {
        time: "09:00".into(),
        zone: None,
    }
}

fn interval(minutes: Option<u32>, hours: Option<u32>) -> When {
    When::Every {
        minutes,
        hours,
        from: None,
        to: None,
        zone: None,
    }
}

fn request(e: &Engine<Disk>, text: &str, person: Option<&str>, when: When) -> Request {
    Request::Set {
        guard: guard(e),
        text: text.into(),
        person: person.map(str::to_owned),
        when,
    }
}

fn snapshot(disk: &Disk) -> Value {
    serde_json::from_slice(disk.0.lock().unwrap().bytes.as_ref().unwrap()).unwrap()
}

fn replace(disk: &Disk, value: &Value) {
    disk.0.lock().unwrap().bytes = Some(serde_json::to_vec(value).unwrap());
}

#[test]
fn list_set_clock_trust_belongs_to_its_sample_not_an_earlier_status() {
    let mut e = open(Disk::default(), &now(0));
    let list = || Request::ListSet {
        after_id: 0,
        limit: 8,
        pending_only: true,
        asker: None,
    };
    for (index, trusted) in [false, true].into_iter().enumerate() {
        let mut earlier = now(index as u64 * 2);
        earlier.wall_trusted = !trusted;
        let status = e.answer(Request::Status {}, &earlier).unwrap();
        assert_eq!(status["wall_trusted"], !trusted);
        let mut current = now(index as u64 * 2 + 1);
        current.wall_trusted = trusted;
        let page = e.answer(list(), &current).unwrap();
        assert_eq!(page["wall_trusted"], trusted);
        assert_eq!(page["now_unix_ms"], current.unix_ms);
    }
    let plain = e
        .answer(
            Request::List {
                after_id: 0,
                limit: 8,
                pending_only: true,
            },
            &now(4),
        )
        .unwrap();
    assert!(plain.get("wall_trusted").is_none());
    assert!(plain.get("now_unix_ms").is_none());
}

#[test]
fn repeat_reuse_consumes_a_guard_without_moving_or_refreshing_the_series() {
    for elapsed in [0, 21_000, 59_999, 60_000, 60_001] {
        let disk = Disk::default();
        let mut e = open(disk.clone(), &now(0));
        let first = e
            .answer(request(&e, " Water ", Some(ANN), daily()), &now(0))
            .unwrap();
        let saved = snapshot(&disk)["items"].clone();
        let r = request(&e, "Water", Some(ANN), daily());
        let before = e.revision();
        let again = e.answer(r.clone(), &now(elapsed)).unwrap();
        assert_eq!(again["revision"], before + 1);
        if elapsed <= 60_000 {
            assert_eq!(again["already_set"], true);
            assert_eq!(again["id"], first["id"]);
            assert_eq!(snapshot(&disk)["items"], saved);
            assert_eq!(snapshot(&disk)["next_id"], 2);
            drop(e);
            // Exact receipt replay survives restart, expiry and loss of wall trust.
            let mut later = now(61_000);
            later.wall_trusted = false;
            let mut e = open(disk.clone(), &later);
            assert_eq!(e.answer(r, &later).unwrap(), again);
            later.wall_trusted = true;
            let fresh = e
                .answer(request(&e, "Water", Some(ANN), daily()), &later)
                .unwrap();
            assert_eq!(fresh["id"], 2, "reuse never renews the minute");
        } else {
            assert_eq!(again["id"], 2);
            assert!(again.get("already_set").is_none());
        }
    }
}

#[test]
fn repeat_reuse_compares_exact_trimmed_words_person_and_canonical_specification() {
    let mut e = open(Disk::default(), &now(0));
    let mut equivalent = daily();
    if let When::Daily { zone, .. } = &mut equivalent {
        *zone = Some("Etc/UTC".into());
    }
    e.answer(request(&e, "Drink water", Some(ANN), daily()), &now(0))
        .unwrap();
    assert_eq!(
        e.answer(
            request(&e, " Drink water ", Some(ANN), equivalent),
            &now(21_000)
        )
        .unwrap()["id"],
        1
    );
    for (text, person, when) in [
        ("drink water", Some(ANN), daily()),
        ("Drink  water", Some(ANN), daily()),
        ("Drink water!", Some(ANN), daily()),
        ("Drink water", Some(BO), daily()),
        ("Drink water", None, daily()),
        (
            "Drink water",
            Some(ANN),
            When::Daily {
                time: "10:00".into(),
                zone: None,
            },
        ),
        (
            "Drink water",
            Some(ANN),
            When::Daily {
                time: "09:00".into(),
                zone: Some("Asia/Ho_Chi_Minh".into()),
            },
        ),
        (
            "Drink water",
            Some(ANN),
            When::Weekly {
                weekday: Weekday::Monday,
                time: "09:00".into(),
                zone: None,
            },
        ),
    ] {
        let reply = e
            .answer(request(&e, text, person, when), &now(21_000))
            .unwrap();
        assert!(reply.get("already_set").is_none(), "{reply}");
    }
    assert_eq!(e.counts(&now(21_000)).0, 9);
}

#[test]
fn repeat_reuse_ignores_generated_interval_anchor_and_normalizes_units_and_full_day() {
    let disk = Disk::default();
    let mut e = open(disk.clone(), &now(59_000));
    e.allow_every(true);
    let first = e
        .answer(
            request(&e, "Water", None, interval(Some(60), None)),
            &now(59_000),
        )
        .unwrap();
    let mut equivalent = interval(None, Some(1));
    if let When::Every { from, to, .. } = &mut equivalent {
        *from = Some("08:00".into());
        *to = Some("08:00".into());
    }
    let candidate = lamp_schedule::time::resolve(&equivalent, &now(80_000), "Etc/UTC").unwrap();
    assert_ne!(json!(candidate.unix_ms), first["due_unix_ms"]);
    let again = e
        .answer(request(&e, "Water", None, equivalent), &now(80_000))
        .unwrap();
    assert_eq!(again["id"], first["id"]);
    assert_eq!(again["due_unix_ms"], first["due_unix_ms"]);
    let mut window = interval(Some(60), None);
    if let When::Every { from, to, .. } = &mut window {
        *from = Some("08:00".into());
        *to = Some("18:00".into());
    }
    assert_eq!(
        e.answer(request(&e, "Water", None, window), &now(80_000))
            .unwrap()["id"],
        2
    );
    assert_eq!(
        e.answer(
            request(&e, "Water", None, interval(Some(30), None)),
            &now(80_000)
        )
        .unwrap()["id"],
        3
    );
    drop(e);
    let e = open(disk, &now(80_000));
    assert_eq!(e.counts(&now(80_000)).0, 3);
}

#[test]
fn repeat_reuse_preserves_snoozes_and_deliveries_after_a_calendar_boundary() {
    for snooze in [false, true] {
        let disk = Disk::default();
        let mut e = open(disk.clone(), &now(59_000));
        let when = When::Daily {
            time: "08:01".into(),
            zone: None,
        };
        e.answer(request(&e, "Water", None, when.clone()), &now(59_000))
            .unwrap();
        e.tick(&now(60_000)).unwrap();
        let changed = if snooze {
            Request::Snooze {
                guard: guard(&e),
                id: 1,
                delivery: 1,
                seconds: 300,
                asker: None,
            }
        } else {
            Request::Ack {
                guard: guard(&e),
                id: 1,
                delivery: 1,
            }
        };
        e.answer(changed, &now(60_000)).unwrap();
        let saved = snapshot(&disk)["items"].clone();
        let r = request(&e, "Water", None, when);
        let again = e.answer(r.clone(), &now(61_000)).unwrap();
        assert_eq!(again["already_set"], true);
        assert_eq!(again["delivery"], 2);
        assert_eq!(snapshot(&disk)["items"], saved);
        drop(e);
        assert_eq!(
            open(disk, &now(62_000)).answer(r, &now(62_000)).unwrap(),
            again
        );
    }
}

#[test]
fn repeat_reuse_uses_durable_boot_age_and_trusted_legacy_or_reboot_fallback() {
    let disk = Disk::default();
    let mut e = open(disk.clone(), &now(0));
    e.answer(request(&e, "Water", None, daily()), &now(0))
        .unwrap();
    drop(e);
    let mut corrected = now(21_000);
    corrected.unix_ms -= 86_400_000;
    let mut e = open(disk.clone(), &corrected);
    assert_eq!(
        e.answer(request(&e, "Water", None, daily()), &corrected)
            .unwrap()["already_set"],
        true
    );
    corrected.boot_ms = 60_001;
    corrected.unix_ms = WALL + 21_000;
    assert_eq!(
        e.answer(request(&e, "Water", None, daily()), &corrected)
            .unwrap()["id"],
        2
    );

    for legacy in [false, true] {
        let disk = Disk::default();
        let mut e = open(disk.clone(), &now(0));
        e.answer(request(&e, "Water", None, daily()), &now(0))
            .unwrap();
        drop(e);
        if legacy {
            let mut saved = snapshot(&disk);
            saved["items"][0]
                .as_object_mut()
                .unwrap()
                .remove("created_boot");
            replace(&disk, &saved);
        }
        let mut rebooted = now(21_000);
        rebooted.boot_id = "boot-b".into();
        rebooted.boot_ms = 100;
        rebooted.wall_trusted = false;
        let mut e = open(disk, &rebooted);
        assert_eq!(
            e.answer(request(&e, "Water", None, daily()), &rebooted)
                .unwrap_err()
                .code,
            "bad_time"
        );
        rebooted.wall_trusted = true;
        assert_eq!(
            e.answer(request(&e, "Water", None, daily()), &rebooted)
                .unwrap()["already_set"],
            true
        );
    }
}

#[test]
fn repeat_reuse_finds_an_item_outside_a_page_even_when_the_store_is_full() {
    let disk = Disk::default();
    let mut e = open(disk.clone(), &now(0));
    for n in 0..MAX_ITEMS {
        e.answer(
            request(&e, &format!("Reminder {n}"), None, daily()),
            &now(0),
        )
        .unwrap();
    }
    let before = snapshot(&disk)["items"].clone();
    let got = e
        .answer(request(&e, "Reminder 127", None, daily()), &now(21_000))
        .unwrap();
    assert_eq!(got["id"], 128);
    assert_eq!(got["already_set"], true);
    assert_eq!(snapshot(&disk)["items"], before);
    assert_eq!(snapshot(&disk)["next_id"], 129);
}

#[test]
fn repeat_reuse_leaves_old_duplicates_alone_and_cannot_resurrect_a_cancelled_item() {
    let disk = Disk::default();
    let mut e = open(disk.clone(), &now(0));
    e.answer(request(&e, "Water", None, daily()), &now(0))
        .unwrap();
    drop(e);
    let mut saved = snapshot(&disk);
    let mut old_duplicate = saved["items"][0].clone();
    old_duplicate["id"] = json!(2);
    old_duplicate["request_id"] = json!("legacy-duplicate");
    saved["items"].as_array_mut().unwrap().push(old_duplicate);
    saved["next_id"] = json!(3);
    saved["revision"] = json!(2);
    saved["last_receipt"] = Value::Null;
    replace(&disk, &saved);
    let mut e = open(disk.clone(), &now(21_000));
    let r = request(&e, "Water", None, daily());
    assert_eq!(e.answer(r.clone(), &now(21_000)).unwrap()["id"], 1);
    assert_eq!(snapshot(&disk)["items"], saved["items"]);
    for id in [1, 2] {
        e.answer(
            Request::Cancel {
                guard: guard(&e),
                id,
                asker: None,
            },
            &now(21_000),
        )
        .unwrap();
    }
    assert_eq!(e.answer(r, &now(21_000)).unwrap_err().code, "conflict");
    assert_eq!(
        e.answer(request(&e, "Water", None, daily()), &now(21_000))
            .unwrap()["id"],
        3
    );
}

#[test]
fn repeat_reuse_storage_failure_is_uncertain_and_reopening_never_duplicates() {
    for committed in [false, true] {
        let disk = Disk::default();
        let mut e = open(disk.clone(), &now(0));
        e.answer(request(&e, "Water", None, daily()), &now(0))
            .unwrap();
        let r = request(&e, "Water", None, daily());
        if committed {
            disk.0.lock().unwrap().after_commit = true;
        } else {
            disk.0.lock().unwrap().fail = true;
        }
        assert_eq!(
            e.answer(r.clone(), &now(21_000)).unwrap_err().code,
            "storage"
        );
        assert!(e.failed());
        drop(e);
        let mut e = open(disk, &now(21_000));
        assert_eq!(e.answer(r, &now(21_000)).unwrap()["already_set"], true);
        assert_eq!(e.counts(&now(21_000)).0, 1);
    }
}

#[test]
fn repeat_reuse_never_bypasses_stale_or_wrong_store_guards() {
    let mut e = open(Disk::default(), &now(0));
    let first = request(&e, "Water", None, daily());
    let reply = e.answer(first.clone(), &now(0)).unwrap();
    assert_eq!(e.answer(first.clone(), &now(21_000)).unwrap(), reply);
    let mut concurrent = first;
    if let Request::Set { guard, .. } = &mut concurrent {
        guard.request_id = "independent-call".into();
    }
    assert_eq!(
        e.answer(concurrent, &now(21_000)).unwrap_err().code,
        "conflict"
    );
    let mut wrong_store = request(&e, "Water", None, daily());
    if let Request::Set { guard, .. } = &mut wrong_store {
        guard.store_id = "f".repeat(32);
    }
    assert_eq!(
        e.answer(wrong_store, &now(21_000)).unwrap_err().code,
        "bad_guard"
    );
    assert_eq!(e.counts(&now(21_000)).0, 1);
}

#[test]
fn legacy_repeat_reuse_never_treats_a_future_creation_as_recent() {
    let disk = Disk::default();
    let mut e = open(disk.clone(), &now(0));
    e.answer(request(&e, "Water", None, daily()), &now(0))
        .unwrap();
    drop(e);
    let mut saved = snapshot(&disk);
    saved["items"][0]
        .as_object_mut()
        .unwrap()
        .remove("created_boot");
    replace(&disk, &saved);
    let mut corrected = now(21_000);
    corrected.unix_ms = WALL - 1;
    let mut e = open(disk, &corrected);
    assert_eq!(
        e.answer(request(&e, "Water", None, daily()), &corrected)
            .unwrap()["id"],
        2
    );
    corrected.boot_ms -= 1;
    assert_eq!(
        e.answer(Request::Status {}, &corrected).unwrap_err().code,
        "clock"
    );
}

#[test]
fn a_previous_writer_may_drop_reuse_metadata_but_the_consumed_guard_stays_stale() {
    let disk = Disk::default();
    let mut e = open(disk.clone(), &now(0));
    e.answer(request(&e, "Water", None, daily()), &now(0))
        .unwrap();
    let reused = request(&e, "Water", None, daily());
    e.answer(reused.clone(), &now(21_000)).unwrap();
    drop(e);
    let mut saved = snapshot(&disk);
    // The previous reader rejects the new receipt shape and ignores optional
    // item metadata. Its next write keeps the committed revision and item.
    saved["last_receipt"] = Value::Null;
    saved["items"][0]
        .as_object_mut()
        .unwrap()
        .remove("created_boot");
    replace(&disk, &saved);
    let mut e = open(disk, &now(22_000));
    assert_eq!(e.answer(reused, &now(22_000)).unwrap_err().code, "conflict");
    assert_eq!(
        e.answer(request(&e, "Water", None, daily()), &now(22_000))
            .unwrap()["already_set"],
        true
    );
    assert_eq!(e.counts(&now(22_000)).0, 1);
}

#[test]
fn repeat_reuse_rejects_forged_receipts_and_ignores_bad_optional_clock_metadata() {
    let disk = Disk::default();
    let mut e = open(disk.clone(), &now(0));
    e.answer(request(&e, "Water", None, daily()), &now(0))
        .unwrap();
    let r = request(&e, "Water", None, daily());
    e.answer(r.clone(), &now(21_000)).unwrap();
    drop(e);
    let original = snapshot(&disk);
    for (pointer, value) in [
        ("/last_receipt/request/text", json!("water")),
        ("/last_receipt/request/person", json!(ANN)),
        ("/last_receipt/request/when/time", json!("10:00")),
        ("/last_receipt/response/id", json!(2)),
        ("/last_receipt/response/delivery", json!(2)),
        ("/last_receipt/response/acknowledged", json!(true)),
    ] {
        let mut saved = original.clone();
        let (parent, field) = pointer.rsplit_once('/').unwrap();
        saved.pointer_mut(parent).unwrap()[field] = value;
        replace(&disk, &saved);
        let mut e = open(disk.clone(), &now(22_000));
        assert_eq!(e.counts(&now(22_000)).0, 1);
        assert_eq!(
            e.answer(r.clone(), &now(22_000)).unwrap_err().code,
            "conflict"
        );
    }
    for metadata in [
        Value::Null,
        json!({"boot_id":"","boot_ms":0}),
        json!("future metadata"),
    ] {
        let mut saved = original.clone();
        saved["items"][0]["created_boot"] = metadata;
        replace(&disk, &saved);
        let mut e = open(disk.clone(), &now(22_000));
        assert_eq!(
            e.answer(request(&e, "Water", None, daily()), &now(22_000))
                .unwrap()["already_set"],
            true
        );
    }
}

fn skip(e: &Engine<Disk>, id: u64, delivery: u64, through_unix_ms: u64) -> Request {
    Request::SkipRepeat {
        guard: guard(e),
        id,
        delivery,
        through_unix_ms,
    }
}

#[test]
fn skip_repeat_advances_only_through_the_fixed_boundary_and_replays_after_restart() {
    let disk = Disk::default();
    let mut e = open(disk.clone(), &now(0));
    e.allow_every(true);
    let first = e
        .answer(
            request(&e, "Water", None, interval(Some(15), None)),
            &now(0),
        )
        .unwrap();
    let through = first["due_unix_ms"].as_u64().unwrap();
    let later = now(65 * 60_000);
    e.tick(&later).unwrap();
    let r = skip(&e, 1, 1, through);
    let response = e.answer(r.clone(), &later).unwrap();
    assert_eq!(response["skipped"], true);
    assert_eq!(response["delivery"], 2);
    assert_eq!(response["due_unix_ms"], through + 15 * 60_000);
    assert!(response.get("acknowledged").is_none());
    assert!(snapshot(&disk).get("said").is_none());
    assert!(dropped_late(&disk).is_empty());
    drop(e);
    let mut e = open(disk.clone(), &now(70 * 60_000));
    assert_eq!(e.answer(r.clone(), &now(70 * 60_000)).unwrap(), response);
    assert_eq!(get(&mut e, &now(70 * 60_000), 1)["delivery"], 2);
    e.answer(
        Request::Cancel {
            guard: guard(&e),
            id: 1,
            asker: None,
        },
        &now(70 * 60_000),
    )
    .unwrap();
    assert_eq!(e.answer(r, &now(70 * 60_000)).unwrap_err().code, "conflict");
    assert_eq!(e.counts(&now(70 * 60_000)).0, 0);
}

#[test]
fn skip_repeat_refuses_one_offs_stale_deliveries_bad_boundaries_and_untrusted_time() {
    for when in [
        When::After { seconds: 60 },
        When::At {
            time: "08:01".into(),
            day: None,
            zone: None,
            fold: None,
        },
    ] {
        let mut e = open(Disk::default(), &now(0));
        e.answer(request(&e, "Water", None, when), &now(0)).unwrap();
        e.tick(&now(60_000)).unwrap();
        assert_eq!(
            e.answer(skip(&e, 1, 1, (WALL + 60_000) as u64), &now(60_000))
                .unwrap_err()
                .code,
            "bad_request"
        );
    }
    let disk = Disk::default();
    let mut e = open(disk.clone(), &now(0));
    e.answer(request(&e, "Water", None, daily()), &now(0))
        .unwrap();
    assert_eq!(
        e.answer(skip(&e, 1, 1, (WALL + HOUR as i64) as u64), &now(0))
            .unwrap_err()
            .code,
        "stale_delivery"
    );
    let at = now(HOUR);
    e.tick(&at).unwrap();
    let before = snapshot(&disk);
    for boundary in [
        0,
        (at.unix_ms - 1) as u64,
        (at.unix_ms + 1) as u64,
        lamp_schedule::time::MAX_UNIX_MS as u64 + 1,
        u64::MAX,
    ] {
        assert_eq!(
            e.answer(skip(&e, 1, 1, boundary), &at).unwrap_err().code,
            "bad_time"
        );
        assert_eq!(snapshot(&disk), before);
    }
    assert_eq!(
        e.answer(skip(&e, 1, 2, at.unix_ms as u64), &at)
            .unwrap_err()
            .code,
        "stale_delivery"
    );
    let mut untrusted = at.clone();
    untrusted.wall_trusted = false;
    assert_eq!(
        e.answer(skip(&e, 1, 1, at.unix_ms as u64), &untrusted)
            .unwrap_err()
            .code,
        "bad_time"
    );
}

#[test]
fn skip_repeat_clears_a_snooze_but_preserves_the_original_cadence() {
    let mut e = open(Disk::default(), &now(0));
    e.allow_every(true);
    e.answer(
        request(&e, "Water", None, interval(Some(15), None)),
        &now(0),
    )
    .unwrap();
    e.tick(&now(15 * 60_000)).unwrap();
    e.answer(
        Request::Snooze {
            guard: guard(&e),
            id: 1,
            delivery: 1,
            seconds: 3600,
            asker: None,
        },
        &now(15 * 60_000),
    )
    .unwrap();
    let at = now(75 * 60_000);
    e.tick(&at).unwrap();
    let response = e.answer(skip(&e, 1, 2, at.unix_ms as u64), &at).unwrap();
    assert_eq!(response["delivery"], 3);
    assert_eq!(response["due_unix_ms"], WALL + 90 * 60_000);
    assert_eq!(get(&mut e, &at, 1)["snoozed"], false);
}

#[test]
fn skip_repeat_commit_then_sync_failure_recovers_without_skipping_again() {
    let disk = Disk::default();
    let mut e = open(disk.clone(), &now(0));
    e.answer(request(&e, "Water", None, daily()), &now(0))
        .unwrap();
    let at = now(HOUR);
    e.tick(&at).unwrap();
    let r = skip(&e, 1, 1, at.unix_ms as u64);
    disk.0.lock().unwrap().after_commit = true;
    assert_eq!(e.answer(r.clone(), &at).unwrap_err().code, "storage");
    drop(e);
    let mut e = open(disk, &at);
    let response = e.answer(r, &at).unwrap();
    assert_eq!(response["skipped"], true);
    assert_eq!(response["delivery"], 2);
    assert_eq!(response["due_unix_ms"], at.unix_ms + 86_400_000);
}
