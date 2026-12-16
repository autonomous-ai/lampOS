//! Scene-D fixture contract: real services, private stores and an injected clock.
//! No lamp, microphone, playback or room material is used by these tests.
use super::*;
use lamp_schedule::protocol::{Guard, Request};
use lamp_schedule::time::When;

const LABEL: &str = "synthetic timer fixture";
const KEY: &str = "11111111111111111111111111111111";
const SECONDS: u64 = 450;

fn schedule() -> Schedule {
    let schedule = Schedule::new();
    // The socket path exists at bind, before listen. Direct callers need a
    // successful read before their first mutation, including on a busy host.
    wait(|| {
        client::exchange(
            &schedule.socket,
            &json!({"op":"status"}),
            Instant::now() + Duration::from_secs(1),
        )
        .is_ok_and(|reply| reply["ok"] == true)
    });
    schedule
}

fn guard(schedule: &Schedule, key: &str) -> Guard {
    let status = ask(&schedule.socket, json!({"op":"status"}));
    Guard {
        store_id: status["store_id"].as_str().unwrap().into(),
        revision: status["revision"].as_u64().unwrap(),
        request_id: key.into(),
    }
}

fn fixture(guard: Guard) -> Request {
    Request::Set {
        guard,
        text: LABEL.into(),
        when: When::After { seconds: SECONDS },
        person: None,
    }
}

fn send(schedule: &Schedule, request: &Request) -> Value {
    ask(&schedule.socket, serde_json::to_value(request).unwrap())
}

fn item(schedule: &Schedule) -> Value {
    let reply = ask(&schedule.socket, json!({"op":"get","id":1}));
    assert_eq!(reply["ok"], true);
    reply["item"].clone()
}

fn snapshot_item(schedule: &Schedule) -> Value {
    let db = rusqlite::Connection::open_with_flags(
        schedule.root.path().join("data/schedule.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let bytes: Vec<u8> = db
        .query_row("SELECT snapshot FROM state WHERE singleton = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    let snapshot: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(snapshot["items"].as_array().unwrap().len(), 1);
    snapshot["items"][0].clone()
}

fn without_request_id(mut item: Value) -> Value {
    // The only intentionally different per-item field: the fixture chooses its
    // key before sending; Actions generates one while handling the call.
    let key = item.as_object_mut().unwrap().remove("request_id").unwrap();
    let key = key.as_str().unwrap();
    assert_eq!(key.len(), 32);
    assert!(key.bytes().all(|c| c.is_ascii_hexdigit()));
    item
}

fn due(schedule: &Schedule) -> lamp_msgs::ScheduleDue {
    let bus = lamp_bus::Bus::new(schedule.root.path().join("b")).unwrap();
    let mut found = None;
    wait(|| {
        found = bus
            .latest(lamp_msgs::ScheduleDue::TOPIC)
            .unwrap()
            .and_then(|m| {
                let due: lamp_msgs::ScheduleDue = serde_json::from_slice(&m.payload).unwrap();
                (due.ready && due.pending == 1).then_some(due)
            });
        found.is_some()
    });
    found.unwrap()
}

#[test]
fn guarded_fixture_matches_room_actions_timer_storage_visibility_and_delivery() {
    // Cover both the kit's existing caller and a spoken request with no known
    // setter. A known person's request is deliberately tested separately.
    for caller in [json!({"everyone":true}), json!({})] {
        let direct = schedule();
        let spoken = schedule();
        let actions = Actions::new(Some(spoken.adapter()));
        let reply = actions.call_as("set_timer", json!({"text":LABEL,"seconds":SECONDS}), caller);
        assert_eq!(reply["result"]["status"], "committed");
        let committed = send(&direct, &fixture(guard(&direct, KEY)));
        assert_eq!(committed["ok"], true);
        assert_eq!(item(&direct)["request_id"], KEY);

        assert_eq!(
            without_request_id(snapshot_item(&direct)),
            without_request_id(snapshot_item(&spoken)),
        );
        assert_eq!(
            without_request_id(item(&direct)),
            without_request_id(item(&spoken))
        );
        for schedule in [&direct, &spoken] {
            let stored = snapshot_item(schedule);
            assert!(stored.get("person").is_none());
            assert_eq!(item(schedule)["kind"], "timer");
            assert_eq!(item(schedule)["text"], LABEL);
            assert_eq!(item(schedule)["due_unix_ms"], WALL + 450_000);
            assert_eq!(item(schedule)["delivery"], 1);
            assert_eq!(item(schedule)["repeat"], Value::Null);
            // Room and unrelated known-person readers both see the room timer.
            for asker in [json!({}), json!({"person":"p-2222222222222222"})] {
                let page = ask(&schedule.socket, json!({"op":"list_set","asker":asker}));
                assert_eq!(page["items"].as_array().unwrap().len(), 1);
                assert_eq!(page["items"][0]["set_by_room"], true);
            }
            *schedule.clock.0.lock().unwrap() = sample(449_999);
            assert_eq!(item(schedule)["state"], "scheduled");
            *schedule.clock.0.lock().unwrap() = sample(450_000);
            assert_eq!(item(schedule)["state"], "pending");
        }
        let a = due(&direct);
        let b = due(&spoken);
        assert_eq!(
            serde_json::to_value(&a.oldest).unwrap(),
            serde_json::to_value(&b.oldest).unwrap()
        );
        assert_eq!((a.pending, a.waiting_for_clock), (1, 0));
        assert_eq!((b.pending, b.waiting_for_clock), (1, 0));
        let notice = a.oldest.unwrap();
        assert_eq!(
            (notice.id, notice.delivery, notice.due_unix_ms),
            (1, 1, WALL + 450_000)
        );
        assert!(!notice.late);
        assert_eq!(
            without_request_id(item(&direct)),
            without_request_id(item(&spoken))
        );
        for schedule in [&direct, &spoken] {
            let ack = send(
                schedule,
                &Request::Ack {
                    guard: guard(schedule, "33333333333333333333333333333333"),
                    id: 1,
                    delivery: 1,
                },
            );
            assert_eq!(ack["ok"], true);
            assert_eq!(
                ask(&schedule.socket, json!({"op":"get","id":1}))["error"],
                "not_found"
            );
        }
    }
}

#[test]
fn a_known_persons_timer_keeps_its_setter_instead_of_matching_the_room_fixture() {
    let schedule = schedule();
    let actions = Actions::new(Some(schedule.adapter()));
    let person = "p-1111111111111111";
    let reply = actions.call_as(
        "set_timer",
        json!({"text":LABEL,"seconds":SECONDS}),
        json!({"asker":{"person":person},"setter":person}),
    );
    assert_eq!(reply["result"]["status"], "committed");
    assert_eq!(snapshot_item(&schedule)["person"], person);
    let page = ask(
        &schedule.socket,
        json!({"op":"list_set","asker":{"person":person}}),
    );
    assert_eq!(page["items"][0]["set_by_room"], false);
}

#[test]
fn committed_key_survives_a_lost_reply_and_a_later_mutation_receipt() {
    let schedule = schedule();
    let request = fixture(guard(&schedule, KEY));
    // Send once, establish the commit through a separate read, then lose the
    // original connection without reading its reply. Closing before commit can
    // instead make the server discard an unread request, which is a different case.
    let mut stream = UnixStream::connect(&schedule.socket).unwrap();
    writeln!(stream, "{}", serde_json::to_string(&request).unwrap()).unwrap();
    wait(|| ask(&schedule.socket, json!({"op":"status"}))["items"] == 1);
    drop(stream);
    let before = item(&schedule);
    assert_eq!(before["request_id"], KEY);
    let other = send(
        &schedule,
        &fixture(guard(&schedule, "44444444444444444444444444444444")),
    );
    assert_eq!(other["ok"], true);
    let status = ask(&schedule.socket, json!({"op":"status"}));
    assert_eq!(
        status["last_receipt"]["request_id"],
        "44444444444444444444444444444444"
    );
    assert_eq!(item(&schedule), before);
    let page = ask(&schedule.socket, json!({"op":"list","limit":1}));
    assert_eq!(page["items"][0]["request_id"], KEY);
    assert_eq!(page["next_after_id"], 1);
    let next = ask(
        &schedule.socket,
        json!({"op":"list","limit":1,"after_id":1}),
    );
    assert_eq!(
        next["items"][0]["request_id"],
        "44444444444444444444444444444444"
    );
    assert_eq!(next["next_after_id"], Value::Null);
}

#[test]
fn no_item_at_equal_revision_can_still_commit_but_an_advanced_guard_cannot() {
    for advance in [false, true] {
        let schedule = schedule();
        let original = fixture(guard(&schedule, KEY));
        assert_eq!(ask(&schedule.socket, json!({"op":"status"}))["items"], 0);
        if advance {
            assert_eq!(
                send(
                    &schedule,
                    &fixture(guard(&schedule, "55555555555555555555555555555555"))
                )["ok"],
                true
            );
        }
        let before = ask(&schedule.socket, json!({"op":"list"}));
        let reply = send(&schedule, &original);
        if advance {
            assert_eq!(reply["error"], "conflict");
            assert_eq!(ask(&schedule.socket, json!({"op":"list"})), before);
        } else {
            assert_eq!(reply["ok"], true);
            assert_eq!(item(&schedule)["request_id"], KEY);
        }
    }
}
