use super::*;
use lamp_schedule::{
    engine::Engine,
    protocol::Guard,
    store::Store,
    time::{ClockSample, When},
};

const KEY: &str = "11111111111111111111111111111111";
const OTHER: &str = "22222222222222222222222222222222";
const WALL: i64 = 1_791_964_800_000;

struct Fixture {
    engine: Engine<Store>,
    now: ClockSample,
    _root: tempfile::TempDir,
    calls: Vec<String>,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let now = ClockSample {
            unix_ms: WALL,
            boot_ms: 0,
            boot_id: "synthetic-boot".into(),
            wall_trusted: true,
        };
        let engine = Engine::open(
            Store::open(&root.path().join("store")).unwrap(),
            "Etc/UTC",
            &now,
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        )
        .unwrap();
        Self {
            engine,
            now,
            _root: root,
            calls: Vec::new(),
        }
    }
    fn guard(&self, key: &str) -> Guard {
        Guard {
            store_id: self.engine.store_id().into(),
            revision: self.engine.revision(),
            request_id: key.into(),
        }
    }
    fn intent(&self) -> Intent {
        Intent {
            store: self.engine.store_id().into(),
            revision: self.engine.revision(),
            key: KEY.into(),
            seconds: 450,
        }
    }
    fn set(&mut self, key: &str, person: Option<String>) -> u64 {
        let request = Request::Set {
            guard: self.guard(key),
            text: "synthetic fixture".into(),
            when: When::After { seconds: 450 },
            person,
        };
        self.engine.answer(request, &self.now).unwrap()["id"]
            .as_u64()
            .unwrap()
    }
    fn read(&mut self, request: Request) -> Result<Value, Incomplete> {
        assert!(matches!(
            request,
            Request::Status {}
                | Request::ListSet {
                    asker: None,
                    pending_only: false,
                    ..
                }
        ));
        self.calls.push(request.name().into());
        self.engine
            .answer(request, &self.now)
            .map_err(|_| Incomplete::Transport)
    }
    fn observe(&mut self, intent: &Intent) -> Result<Observation, Incomplete> {
        observe(intent, |r| self.read(r))
    }
}

#[test]
fn exact_candidate_and_numeric_output() {
    let mut f = Fixture::new();
    let intent = f.intent();
    f.set(KEY, None);
    let result = f.observe(&intent).unwrap();
    assert_eq!(
        result.candidate,
        Some(Candidate {
            id: 1,
            delivery: 1,
            due: (WALL + 450_000) as u64
        })
    );
    assert_eq!(f.calls, ["status", "list_set", "status"]);
    let (out, exit) = output(Ok(result));
    assert_eq!(exit, 0);
    assert_eq!(out["state"], 1);
    assert!(out.as_object().unwrap().values().all(Value::is_u64));
    assert!(!out.to_string().contains(KEY));
}

#[test]
fn later_receipts_and_paged_items_preserve_correlation() {
    let mut f = Fixture::new();
    let intent = f.intent();
    for i in 0..20 {
        f.set(&format!("before-{i}"), None);
    }
    let id = f.set(KEY, None);
    for i in 0..20 {
        f.set(&format!("after-{i}"), None);
    }
    let before = f.engine.revision();
    assert_eq!(f.observe(&intent).unwrap().candidate.unwrap().id, id);
    assert_eq!(f.calls.iter().filter(|s| *s == "list_set").count(), 6);
    assert_eq!(f.engine.revision(), before);
    assert_eq!(f.engine.counts(&f.now).0, 41);
}

#[test]
fn absence_requires_advanced_revision() {
    let mut f = Fixture::new();
    let intent = f.intent();
    assert_eq!(f.observe(&intent), Err(Incomplete::Uncertain));
    f.set(OTHER, None);
    assert_eq!(f.observe(&intent).unwrap().candidate, None);
    assert_eq!(f.engine.counts(&f.now).0, 1);
}

#[test]
fn natural_acknowledgement_leaves_no_active_candidate() {
    let mut f = Fixture::new();
    let intent = f.intent();
    f.set(KEY, None);
    f.now.boot_ms = 450_000;
    f.now.unix_ms += 450_000;
    f.engine.tick(&f.now).unwrap();
    f.engine
        .answer(
            Request::Ack {
                guard: f.guard(OTHER),
                id: 1,
                delivery: 1,
            },
            &f.now,
        )
        .unwrap();
    assert_eq!(f.observe(&intent).unwrap().candidate, None);
}

#[test]
fn snoozed_or_person_owned_item_is_retained_as_incomplete() {
    for personal in [false, true] {
        let mut f = Fixture::new();
        let intent = f.intent();
        f.set(KEY, personal.then(|| "p-1111111111111111".into()));
        if !personal {
            f.now.boot_ms = 450_000;
            f.now.unix_ms += 450_000;
            f.engine.tick(&f.now).unwrap();
            f.engine
                .answer(
                    Request::Snooze {
                        guard: f.guard(OTHER),
                        id: 1,
                        delivery: 1,
                        seconds: 60,
                        asker: None,
                    },
                    &f.now,
                )
                .unwrap();
        }
        let revision = f.engine.revision();
        assert_eq!(f.observe(&intent), Err(Incomplete::Item));
        assert_eq!(f.engine.revision(), revision);
        assert_eq!(f.engine.counts(&f.now).0, 1);
    }
}

#[test]
fn duplicate_correlation_keys_do_not_select_an_item() {
    let mut f = Fixture::new();
    let intent = f.intent();
    f.set(KEY, None);
    f.set(OTHER, None);
    f.set(KEY, None);
    assert_eq!(f.observe(&intent), Err(Incomplete::Item));
    assert_eq!(f.engine.counts(&f.now).0, 3);
}

#[test]
fn changed_store_or_revision_is_incomplete() {
    for change_store in [false, true] {
        let mut f = Fixture::new();
        let intent = f.intent();
        f.set(KEY, None);
        let result = observe(&intent, |r| {
            let page = matches!(r, Request::ListSet { .. });
            let mut v = f.read(r)?;
            if page {
                if change_store {
                    v["store_id"] = json!("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
                } else {
                    v["revision"] = json!(f.engine.revision() + 1);
                }
            }
            Ok(v)
        });
        assert_eq!(result, Err(Incomplete::Snapshot));
    }
}

#[test]
fn changed_final_status_is_incomplete() {
    let mut f = Fixture::new();
    let intent = f.intent();
    f.set(KEY, None);
    let mut statuses = 0;
    let result = observe(&intent, |r| {
        if matches!(r, Request::Status {}) {
            statuses += 1;
            if statuses == 2 {
                f.set(OTHER, None);
            }
        }
        f.read(r)
    });
    assert_eq!(result, Err(Incomplete::Snapshot));
    assert_eq!(f.engine.counts(&f.now).0, 2);
}

#[test]
fn missing_metadata_partial_page_or_bad_cursor_is_incomplete() {
    for fault in 0..6 {
        let mut f = Fixture::new();
        let intent = f.intent();
        f.set(KEY, None);
        let result = observe(&intent, |r| {
            let page = matches!(r, Request::ListSet { .. });
            let mut v = f.read(r)?;
            if page {
                match fault {
                    0 => {
                        v["items"][0].as_object_mut().unwrap().remove("request_id");
                    }
                    1 => {
                        v.as_object_mut().unwrap().remove("next_after_id");
                    }
                    2 => v["items"] = json!([]),
                    3 => v["next_after_id"] = json!(0),
                    4 => v["items"][0]["id"] = json!(0),
                    _ => v["items"][0]["request_id"] = Value::Null,
                }
            }
            Ok(v)
        });
        assert_eq!(result, Err(Incomplete::Snapshot), "fault {fault}");
    }
}

#[test]
fn changed_candidate_fields_are_incomplete() {
    for (field, value) in [
        ("due_unix_ms", json!(WALL + 451_000)),
        ("kind", json!("reminder")),
        ("repeat", json!({"kind":"daily"})),
        ("delivery", json!(2)),
        ("set_by_room", json!(false)),
    ] {
        let mut f = Fixture::new();
        let intent = f.intent();
        f.set(KEY, None);
        let result = observe(&intent, |r| {
            let page = matches!(r, Request::ListSet { .. });
            let mut v = f.read(r)?;
            if page {
                v["items"][0][field] = value.clone();
            }
            Ok(v)
        });
        assert_eq!(result, Err(Incomplete::Item), "{field}");
    }
}

#[test]
fn one_item_pages_are_bounded_and_complete_at_capacity() {
    let mut f = Fixture::new();
    let intent = f.intent();
    for i in 0..MAX_ITEMS - 1 {
        f.set(&format!("other-{i}"), None);
    }
    f.set(KEY, None);
    let result = observe(&intent, |mut r| {
        if let Request::ListSet { ref mut limit, .. } = r {
            *limit = 1;
        }
        f.read(r)
    })
    .unwrap();
    assert_eq!(result.candidate.unwrap().id, MAX_ITEMS as u64);
    assert_eq!(f.calls.len(), MAX_ITEMS + 2);
}

#[test]
fn transport_failure_is_not_an_absence_result() {
    let f = Fixture::new();
    let result = observe(&f.intent(), |_| Err(Incomplete::Transport));
    let (out, exit) = output(result);
    assert_eq!(
        (out["state"].as_u64(), out["code"].as_u64(), exit),
        (Some(0), Some(2), 3)
    );
}

#[test]
fn input_requires_exact_numeric_intent() {
    let args: Vec<String> = ["aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "0", KEY, "450"]
        .map(str::to_owned)
        .into();
    assert!(arguments(&args).is_ok());
    for (slot, value) in [
        (0, "Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        (1, "01"),
        (1, "-1"),
        (1, "18446744073709551616"),
        (2, "short"),
        (3, "0"),
        (3, "31536001"),
    ] {
        let mut bad = args.clone();
        bad[slot] = value.into();
        assert!(matches!(arguments(&bad), Err(Incomplete::Input)));
    }
    assert!(matches!(arguments(&args[..3]), Err(Incomplete::Input)));
}
