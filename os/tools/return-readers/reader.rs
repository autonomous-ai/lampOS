//! Synthetic data only. No runtime services, hardware or network calls.
use pai_eyes::who::People;
use pai_memory::{
    days::Days,
    store::{LocalTime, Options, Person},
};
use serde_json::json;
use std::{fs, path::Path};

const ID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const IDS: [&str; 2] = ["p-0000000000010792", "p-0000000000010793"];
const NOW: u64 = 1797465600000;

fn schedule(dir: &Path, write: bool) {
    use pai_schedule::{
        engine::Engine,
        protocol::{Guard, Request},
        store::Store,
        time::{ClockSample, When},
    };
    let clock = ClockSample {
        unix_ms: NOW as i64,
        boot_ms: 1000,
        boot_id: "fixture".into(),
        wall_trusted: true,
    };
    let mut engine = Engine::open(Store::open(dir).unwrap(), "UTC", &clock, ID).unwrap();
    assert!(engine.set_aside().is_none());
    if write {
        let guard = Guard {
            store_id: engine.store_id().into(),
            revision: engine.revision(),
            request_id: "schedule-1".into(),
        };
        engine
            .answer(
                Request::Set {
                    guard,
                    text: "fixture reminder".into(),
                    when: When::Daily {
                        time: "11:05".into(),
                        zone: None,
                    },
                    person: Some(IDS[1].into()),
                },
                &clock,
            )
            .unwrap();
    }
    let result = engine.answer(Request::Get { id: 1 }, &clock).unwrap();
    assert!(result["item"]["text"] == "fixture reminder");
}

fn tasks(dir: &Path, write: bool) {
    use pai_tasks::{
        engine::{Clock, Engine},
        harness::{EngineKind, Target},
        protocol::{Guard, Request},
        store::Store,
    };
    let clock = Clock {
        boot_id: "fixture".into(),
        monotonic_ms: 1000,
    };
    let target = Target {
        machine_id: ID.into(),
        project: "fixture-project".into(),
        engine: EngineKind::Codex,
    };
    let mut engine = Engine::open(
        Store::open(dir).unwrap(),
        [("desk".into(), target)].into(),
        ID,
        &format!("{:032x}", std::process::id()),
        &clock,
    )
    .unwrap();
    assert!(engine.set_aside().is_none());
    if write {
        let guard = Guard {
            store_id: engine.store_id().into(),
            revision: engine.revision(),
            request_id: "task-1".into(),
        };
        // Prepare only. Never confirm or launch a task.
        engine
            .handle(
                &Request::Prepare {
                    guard,
                    text: "fixture task".into(),
                    target: "desk".into(),
                    session: None,
                    no_news: false,
                    engine: None,
                },
                &clock,
                false,
            )
            .unwrap();
    }
    assert!(
        engine
            .handle(&Request::GetTask { id: 1 }, &clock, false)
            .unwrap()["text"]
            == "fixture task"
    );
}

mod snapshot_cases;

fn snapshots() {
    use pai_schedule::time::ClockSample;
    use pai_tasks::engine::Clock;
    let root = std::env::current_dir().unwrap();
    let mut count = 0;
    for part in ["schedule", "tasks"] {
        for (case, raw, expected) in snapshot_cases::cases(part) {
            let path = root.join(format!("case-{count}"));
            fs::create_dir(&path).unwrap();
            let accepted = if part == "schedule" {
                let mut store = pai_schedule::store::Store::open(&path).unwrap();
                store.commit(raw.as_bytes()).unwrap();
                let now = ClockSample {
                    unix_ms: NOW as i64,
                    boot_ms: 1000,
                    boot_id: "fixture".into(),
                    wall_trusted: true,
                };
                pai_schedule::engine::Engine::open(store, "UTC", &now, ID)
                    .is_ok_and(|e| e.set_aside().is_none())
            } else {
                let mut store = pai_tasks::store::Store::open(&path).unwrap();
                store.commit(raw.as_bytes()).unwrap();
                let now = Clock {
                    boot_id: "fixture".into(),
                    monotonic_ms: 1000,
                };
                pai_tasks::engine::Engine::open(
                    store,
                    Default::default(),
                    ID,
                    "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                    &now,
                )
                .is_ok_and(|e| e.set_aside().is_none())
            };
            assert_eq!(accepted, expected, "{part} {case}");
            count += 1;
        }
    }
    println!("released reader matched {count} snapshot cases");
}

fn main() {
    let mode = std::env::args().nth(1).unwrap();
    if mode == "snapshots" {
        return snapshots();
    }
    #[cfg(feature = "guard")]
    if mode == "guard" {
        pai_update::migration::transaction::move_links::verify_readers(
            &std::env::current_dir().unwrap(),
        )
        .unwrap();
        return;
    }
    let returned = mode == "read-s6";
    assert!(returned || matches!(mode.as_str(), "seed" | "write" | "read"));
    let write = mode == "write";
    let dir = |part: &str| {
        std::env::current_dir()
            .unwrap()
            .join("var/lib")
            .join(format!("{}-{part}", if write { "pai" } else { "lampos" }))
    };
    let mut days = Days::open(
        Options {
            dir: dir("memory"),
            keep_days: 30,
            local: LocalTime::Offset(0),
        },
        NOW,
    )
    .unwrap();
    assert!(days.set_aside().is_none());
    let [first, second] = IDS.map(|id| Person::new(id).unwrap());
    let gallery = dir("eyes/people.json");
    if mode == "seed" {
        days.remember(&first, NOW, "removed fixture").unwrap();
        days.remember(&second, NOW, "initial fixture").unwrap();
        let people:Vec<_>=IDS.iter().zip([("First",0.25_f32),("Second",0.5_f32)]).map(|(id,(name,v))|json!({"id":id,"name":name,"prints":[vec![v;128]],"added_unix_s":42})).collect();
        fs::write(
            &gallery,
            serde_json::to_vec(&json!({"version":1,"people":people})).unwrap(),
        )
        .unwrap();
    }
    let mut eyes = People::open(gallery).unwrap().with_stable_ids(true);
    assert!(eyes.id_of("Second").as_deref() == Some(IDS[1]));
    if mode != "read" && !returned {
        assert!(eyes.id_of("First").as_deref() == Some(IDS[0]));
        assert!(days.kept(&first, 4096).unwrap().len() == 1);
        assert!(days.kept(&second, 4096).unwrap().len() == 1);
        if !write {
            return;
        }
        let result = eyes.forget("First").unwrap();
        assert!(result.forgot && result.unsearched == 0);
        assert!(days.forget_person(&first).unwrap().0 == 1);
        days.remember(&second, NOW, "added fixture").unwrap();
    }
    assert!(eyes.id_of("First").is_none());
    assert!(days.kept(&first, 4096).unwrap().is_empty());
    let kept = days.kept(&second, 4096).unwrap();
    if returned {
        assert!(
            kept.len() == 2
                && ["replacement A", "replacement B"]
                    .iter()
                    .all(|text| kept.iter().any(|k| k.text == *text))
        );
        assert!(eyes.names().len() == 1);
        schedule(&dir("schedule/store"), false);
        return;
    }
    assert!(
        kept.len() == 2
            && ["initial fixture", "added fixture"]
                .iter()
                .all(|s| kept.iter().any(|k| k.text == *s))
    );
    schedule(&dir("schedule/store"), write);
    tasks(&dir("tasks/store"), write);
}
