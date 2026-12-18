//! Synthetic stores only. No bridge, microphone or agent process.
use super::{Kept, Store, forget_if};
use pai_eyes::who::People;
use pai_memory::{
    days::Days,
    store::{LocalTime, Options, Person},
};
use pai_update::migration::{people, transaction};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::Path,
};
const ID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const NOW: u64 = 1797465600000;
const N: u64 = 10_000;
const NAMES: [&str; 5] = ["Alpha", "Bravo", "Charlie", "Delta", "Echo"];
fn scope(i: usize) -> String {
    format!("p-{:016}", 10792 + i)
}
fn mkdir(p: &Path) {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(p)
        .unwrap();
}
fn memory(dir: &Path) -> Days {
    let d = Days::open(
        Options {
            dir: dir.into(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        },
        NOW,
    )
    .unwrap();
    assert!(d.set_aside().is_none());
    d
}
fn schedule(dir: &Path, stage: u8) {
    use pai_schedule::{
        engine::Engine,
        protocol::{Guard, Request},
        store::Store,
        time::{ClockSample, When},
    };
    let now = ClockSample {
        unix_ms: NOW as i64,
        boot_ms: 1000,
        boot_id: "fixture".into(),
        wall_trusted: true,
    };
    let mut e = Engine::open(Store::open(dir).unwrap(), "UTC", &now, ID).unwrap();
    assert!(e.set_aside().is_none());
    for i in 0..5 {
        let guard = Guard {
            store_id: e.store_id().into(),
            revision: e.revision(),
            request_id: format!("r-{stage}-{i}"),
        };
        let text = format!("test-{i}");
        if stage == 0 {
            e.answer(
                Request::Set {
                    guard,
                    text: text.clone(),
                    when: When::Daily {
                        time: "11:05".into(),
                        zone: None,
                    },
                    person: Some(scope(i)),
                },
                &now,
            )
            .unwrap();
        } else if stage == 2 && i == 0 {
            e.answer(
                Request::Forget {
                    guard,
                    person: scope(i),
                },
                &now,
            )
            .unwrap();
        }
        let r = e.answer(Request::Get { id: i as u64 + 1 }, &now);
        if stage >= 2 && i == 0 {
            assert!(r.err().is_some_and(|e| e.code == "not_found"));
        } else {
            assert!(r.unwrap()["item"]["text"] == text);
        }
    }
}
fn task(dir: &Path, stage: u64) -> Value {
    use pai_tasks::{
        engine::{Clock, Engine},
        harness::{EngineKind, LaunchOutcome, Target},
        protocol::{Guard, Request},
        store::Store,
    };
    let now = Clock {
        boot_id: "fixture".into(),
        monotonic_ms: 1000 + stage,
    };
    let target = Target {
        machine_id: ID.into(),
        project: "fixture-project".into(),
        engine: EngineKind::Codex,
    };
    let mut e = Engine::open(
        Store::open(dir).unwrap(),
        [("desk".into(), target)].into(),
        ID,
        &format!("{:032x}", stage + 1),
        &now,
    )
    .unwrap();
    assert!(e.set_aside().is_none());
    let get = Request::GetTask { id: 1 };
    if stage == 0 {
        let guard = Guard {
            store_id: e.store_id().into(),
            revision: e.revision(),
            request_id: "task-1".into(),
        };
        e.handle(
            &Request::Prepare {
                guard,
                text: "synthetic".into(),
                target: "desk".into(),
                session: None,
                no_news: false,
                engine: None,
            },
            &now,
            false,
        )
        .unwrap();
        let prepared_digest = e.handle(&get, &now, false).unwrap()["prepared_digest"]
            .as_str()
            .unwrap()
            .to_string();
        let guard = Guard {
            store_id: e.store_id().into(),
            revision: e.revision(),
            request_id: "task-2".into(),
        };
        e.handle(
            &Request::Confirm {
                guard,
                id: 1,
                prepared_digest,
                session_id: e.session_id().into(),
            },
            &now,
            true,
        )
        .unwrap();
        assert_eq!(e.begin_launch(&now).unwrap().unwrap().task_id, 1);
        e.finish_launch(
            1,
            LaunchOutcome::Created {
                agent_id: "11111111-1111-4111-8111-111111111111".into(),
            },
            &now,
        )
        .unwrap();
    }
    let mut t = e.handle(&get, &now, false).unwrap();
    // Engine::open records one new service session per reopen. Compare the
    // full reply including the expected revision advance and stable store ID.
    t["revision"] = json!(t["revision"].as_u64().unwrap().checked_sub(stage).unwrap());
    assert!(t["task"]["dispatch"]["state"] == "accepted");
    assert_eq!(e.watched(&now).len(), 1);
    t
}
#[test]
fn move_people_forget_one() {
    for owner in 0..5 {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let base = root.join("var/lib");
        for name in [
            "lampos-update",
            "lampos-eyes",
            "lampos-memory",
            "lampos-schedule/store",
            "lampos-tasks/store",
            "pai",
        ] {
            mkdir(&base.join(name));
        }
        let mem = base.join("lampos-memory");
        let eyes = base.join("lampos-eyes");
        for i in 0..5 {
            let folder = mem.join(scope(i));
            mkdir(&folder);
            let mut file =
                std::io::BufWriter::new(fs::File::create(folder.join("kept.jsonl")).unwrap());
            for id in 1..=N {
                writeln!(
                    file,
                    "{}",
                    json!({"id":id,"text":format!("{i}-{id}-{}","x".repeat(280)),"at_unix_ms":NOW})
                )
                .unwrap();
            }
            file.flush().unwrap();
        }
        drop(memory(&mem));
        let bytes = fs::metadata(mem.join("memory-days.sqlite3")).unwrap().len();
        assert!(bytes > 10_000_000);
        let faces:Vec<_>=(0..5).map(|i|json!({"id":scope(i),"name":NAMES[i],"prints":[vec![(i+1)as f32/8.;128]],"added_unix_s":42})).collect();
        fs::write(
            eyes.join("people.json"),
            serde_json::to_vec(&json!({"version":1,"people":faces})).unwrap(),
        )
        .unwrap();
        let voice = |dir: &Path| Store {
            path: dir.join(Path::new(super::PATH).file_name().unwrap()),
            uid: fs::metadata(dir).unwrap().uid(),
        };
        let mut print = vec![0f32; 192];
        print[owner] = 1.;
        voice(&eyes)
            .write(&Kept {
                owner: scope(owner),
                print: print.clone(),
                lines: 2,
                speech_ms: 3200,
                declined: false,
                at_unix_ms: NOW,
            })
            .unwrap();
        schedule(&base.join("lampos-schedule/store"), 0);
        let pending = task(&base.join("lampos-tasks/store"), 0);
        let proof = |m: &Path, e: &Path| {
            serde_json::to_value(people::inspect(m, e, &[7; 32]).unwrap()).unwrap()
        };
        let before = proof(&mem, &eyes);
        let parts = ["memory", "eyes", "schedule", "tasks"];
        let ino = parts.map(|p| {
            fs::metadata(base.join(format!("lampos-{p}")))
                .unwrap()
                .ino()
        });
        transaction::prepare(&root, 21648, 0).unwrap();
        transaction::commit(&root, 21648).unwrap();
        for (p, n) in parts.iter().zip(ino) {
            // #11523 (train 7.2): the old name is left as a link to the new.
            assert_eq!(
                fs::read_link(base.join(format!("lampos-{p}"))).unwrap(),
                Path::new(&format!("pai-{p}"))
            );
            assert_eq!(
                n,
                fs::metadata(base.join(format!("pai-{p}"))).unwrap().ino()
            );
        }
        let mem = base.join("pai-memory");
        let eyes = base.join("pai-eyes");
        assert!(before == proof(&mem, &eyes));
        let store = voice(&eyes);
        let check = || {
            assert!(
                store
                    .read()
                    .is_some_and(|k| k.owner == scope(owner) && k.print == print)
            )
        };
        check();
        schedule(&base.join("pai-schedule/store"), 1);
        assert!(pending == task(&base.join("pai-tasks/store"), 1));
        let mut gallery = People::open(eyes.join("people.json"))
            .unwrap()
            .with_stable_ids(true);
        let mut d = memory(&mem);
        let person = |i| Person::new(&scope(i)).unwrap();
        for (i, name) in NAMES.into_iter().enumerate() {
            assert!(gallery.id_of(name) == Some(scope(i)));
            assert!(!d.kept(&person(i), 16384).unwrap().is_empty());
        }
        assert_eq!(d.forget_person(&person(0)).unwrap().0, N);
        drop(d);
        let result = gallery.forget(NAMES[0]).unwrap();
        assert!(result.forgot && result.unsearched == 0);
        drop(gallery);
        forget_if(
            &store,
            (json!({"forgotten":true}), true),
            Some(&scope(0)),
            &[scope(owner)],
        );
        if owner == 0 {
            assert!(!store.path.try_exists().unwrap());
        } else {
            check();
        }
        schedule(&base.join("pai-schedule/store"), 2);
        schedule(&base.join("pai-schedule/store"), 3);
        assert!(pending == task(&base.join("pai-tasks/store"), 2));
        let after = proof(&mem, &eyes);
        let rows = before["scopes"].as_object().unwrap();
        assert_eq!(
            rows.values()
                .filter(|r| r["kept"] == N && r["prints"] == 1)
                .count(),
            5
        );
        assert_eq!(
            rows.iter()
                .filter(|(key, v)| after["scopes"][key.as_str()] == **v && v["kept"] == N)
                .count(),
            4
        );
        let gallery = People::open(eyes.join("people.json"))
            .unwrap()
            .with_stable_ids(true);
        let d = memory(&mem);
        for (i, name) in NAMES.into_iter().enumerate() {
            assert!(gallery.id_of(name) == if i == 0 { None } else { Some(scope(i)) });
            assert_eq!(d.kept(&person(i), 16384).unwrap().is_empty(), i == 0);
        }
        let retained = after["scopes"].as_object().unwrap();
        assert_eq!(
            retained
                .values()
                .filter(|r| r["kept"] == N && r["prints"] == 1)
                .count(),
            4
        );
        assert_eq!(
            retained
                .values()
                .map(|r| r["kept"].as_u64().unwrap())
                .sum::<u64>(),
            4 * N
        );
        assert_eq!(
            retained
                .values()
                .map(|r| r["prints"].as_u64().unwrap())
                .sum::<u64>(),
            4
        );
        println!(
            "trial {} bytes {bytes}, 50000 -> 40000, faces and reminders 5 -> 4, task 1",
            owner + 1
        );
    }
}
