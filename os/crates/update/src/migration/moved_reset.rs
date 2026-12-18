//! Case 2. Keep every write inside a synthetic root. Only service management,
//! volatile state, reboot and sync are simulated. No agent is ever launched.
use super::{
    BASE, MetadataExt, Path, absent, commit, fs, journal_path, prepare, private_stores, stages,
};
use pai_eyes::who::People;
use pai_memory::{
    days::Days,
    store::{LocalTime, Options, Person},
};
use pai_setup::reset::{self, Effects};
use serde_json::json;
use std::{io, os::unix::fs::PermissionsExt};

const ID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const NOW: u64 = 1797465600000;
const NAMES: [&str; 5] = ["Alpha", "Bravo", "Charlie", "Delta", "Echo"];
const ROWS: u64 = 10_000;
fn person(i: usize) -> String {
    format!("p-{:016}", 10792 + i)
}

struct Offline<'a>(&'a Path);
impl Effects for Offline<'_> {
    fn run(&mut self, _: &[String]) -> io::Result<()> {
        Ok(())
    }
    fn read(&mut self, argv: &[String]) -> io::Result<String> {
        if argv.iter().any(|a| a == "ActiveState") {
            return Ok(argv[5..].iter().map(|_| "inactive\n\n").collect());
        }
        Ok(String::new())
    }
    fn sync(&mut self) {}
    fn force_reboot(&mut self) {
        panic!("unexpected forced reboot")
    }
    fn clear_volatile(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn agent_manager(&mut self) -> Option<String> {
        None
    }
    fn retire_rename(&mut self) -> io::Result<()> {
        super::run(self.0, || Ok(())).map_err(io::Error::other)
    }
    fn remove_installed_skills(&mut self) -> io::Result<usize> {
        reset::remove_installed_skills(&self.0.join(reset::SKILLS.trim_start_matches('/')))
            .map(|v| v.len())
    }
    fn remove_installed_apps(&mut self) -> io::Result<usize> {
        reset::remove_installed_apps(self.0).map(|v| v.len())
    }
    fn forget_agents(&mut self) -> io::Result<usize> {
        reset::forget_agents(self.0)
    }
    fn forget_engine_homes(&mut self) -> io::Result<usize> {
        reset::forget_engine_homes(self.0)
    }
    fn forget_logs(&mut self) -> io::Result<usize> {
        reset::forget_logs(self.0)
    }
}

fn days(dir: &Path) -> Days {
    let d = Days::open(
        Options {
            dir: dir.to_owned(),
            keep_days: 30,
            local: LocalTime::Offset(0),
        },
        NOW,
    )
    .unwrap();
    assert!(d.set_aside().is_none());
    d
}

// Install the real schema before a single bulk transaction. One durable
// commit per row would measure 50,000 writer syncs instead of the move.
fn seed_memory(dir: &Path) {
    drop(days(dir));
    let mut db = rusqlite::Connection::open(dir.join("memory-days.sqlite3")).unwrap();
    let tx = db.transaction().unwrap();
    for i in 0..NAMES.len() {
        tx.execute(
            "INSERT INTO people(person,next_id) VALUES(?1,?2)",
            rusqlite::params![person(i), ROWS + 1],
        )
        .unwrap();
        tx.execute(
            "WITH RECURSIVE n(id) AS (VALUES(1) UNION ALL SELECT id+1 FROM n WHERE id<?1)
   INSERT INTO entries(person,id,kind,at_unix_ms,day,text,used_unix_ms)
   SELECT ?2,id,'kept',?3,'2026-12-17',printf('fixture %s %d %0500d',?2,id,id),?3 FROM n",
            rusqlite::params![ROWS, person(i), NOW],
        )
        .unwrap();
    }
    tx.commit().unwrap();
}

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
    for i in 0..NAMES.len() {
        if write {
            let guard = Guard {
                store_id: engine.store_id().into(),
                revision: engine.revision(),
                request_id: format!("schedule-{i}"),
            };
            engine
                .answer(
                    Request::Set {
                        guard,
                        text: format!("fixture reminder {i}"),
                        when: When::Daily {
                            time: "11:05".into(),
                            zone: None,
                        },
                        person: Some(person(i)),
                    },
                    &clock,
                )
                .unwrap();
        }
        let result = engine
            .answer(Request::Get { id: i as u64 + 1 }, &clock)
            .unwrap();
        assert_eq!(result["item"]["text"], format!("fixture reminder {i}"));
    }
    if !write {
        let guard = Guard {
            store_id: engine.store_id().into(),
            revision: engine.revision(),
            request_id: "forget-1".into(),
        };
        engine
            .answer(
                Request::Forget {
                    guard,
                    person: person(0),
                },
                &clock,
            )
            .unwrap();
        assert!(
            engine
                .answer(Request::Get { id: 1 }, &clock)
                .is_err_and(|e| e.code == "not_found")
        );
    }
}

fn tasks(dir: &Path) {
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
    {
        let guard = Guard {
            store_id: engine.store_id().into(),
            revision: engine.revision(),
            request_id: "task-1".into(),
        };
        let prepared = engine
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
        let confirm = Request::Confirm {
            guard: Guard {
                store_id: engine.store_id().into(),
                revision: engine.revision(),
                request_id: "confirm-1".into(),
            },
            id: 1,
            prepared_digest: prepared["prepared_digest"].as_str().unwrap().into(),
            session_id: engine.session_id().into(),
        };
        engine.handle(&confirm, &clock, true).unwrap();
        // Persist Attempting, then stop before invoking an external worker.
        assert_eq!(engine.begin_launch(&clock).unwrap().unwrap().task_id, 1);
    }
}

fn snapshot(path: &Path) -> serde_json::Value {
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let bytes: Vec<u8> = db
        .query_row("SELECT snapshot FROM state WHERE singleton=1", [], |r| {
            r.get(0)
        })
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn check_rows(path: &Path, forgotten: bool) {
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    for i in 0..NAMES.len() {
        let n: u64 = db
            .query_row(
                "SELECT count(*) FROM entries WHERE person=?1",
                [person(i)],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, if forgotten && i == 0 { 0 } else { ROWS });
    }
}

fn no_personal_files(dir: &Path) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        assert!(
            entry.file_type().unwrap().is_dir(),
            "leftover at {:?}",
            entry.path()
        );
        no_personal_files(&entry.path());
    }
}

fn trial(owner: usize) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let base = root.join(BASE);
    let old = |part: &str| base.join(format!("lampos-{part}"));
    let new = |part: &str| base.join(format!("pai-{part}"));
    for part in ["update", "setup", "memory", "eyes", "schedule", "tasks"] {
        fs::create_dir_all(old(part)).unwrap();
        fs::set_permissions(old(part), fs::Permissions::from_mode(0o700)).unwrap();
    }
    for part in ["schedule/store", "tasks/store"] {
        fs::create_dir(old(part)).unwrap();
        fs::set_permissions(old(part), fs::Permissions::from_mode(0o700)).unwrap();
    }
    fs::create_dir(base.join("pai")).unwrap();
    fs::create_dir(new("setup")).unwrap();
    fs::write(old("setup/done"), b"done").unwrap();
    fs::write(old("update/unrelated"), b"keep").unwrap();
    seed_memory(&old("memory"));
    let people: Vec<_> = NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut print = [0.0_f32; 128];
            print[i] = 1.0;
            json!({"id": person(i), "name": name, "prints": [print.as_slice()], "added_unix_s": 42})
        })
        .collect();
    fs::write(
        old("eyes/people.json"),
        serde_json::to_vec(&json!({"version":1,"people":people})).unwrap(),
    )
    .unwrap();
    let (mut plan, _) = reset::read(include_bytes!(
        "../../../setup/fixtures/reset-plan-product.json"
    ))
    .unwrap();
    // The reset plan owns the names. Require a unique owner record
    // beside the gallery and a separate pending write in the wipe set.
    let gallery = Path::new("/var/lib/pai-eyes/people.json");
    let mut records = plan.wipe.iter().filter(|p| {
        p.parent() == gallery.parent()
            && p.file_stem()
                .is_some_and(|s| s.as_encoded_bytes().starts_with(b"owner-"))
            && p.extension().is_some_and(|s| s == "json")
    });
    let live = records.next().unwrap();
    assert!(records.next().is_none());
    let pending = live.with_extension("json.new");
    assert!(plan.wipe.contains(&pending));
    let relative = |p: &Path| format!("eyes/{}", p.file_name().unwrap().to_str().unwrap());
    let print = relative(live);
    let staged = relative(&pending);
    let mut voice_print = vec![0.0_f32; 192];
    voice_print[owner] = 1.0;
    let voice = serde_json::to_vec(&json!({
        "owner": person(owner), "print": voice_print, "lines": 4,
        "speech_ms": 6000, "declined": false, "at_unix_ms": NOW
    }))
    .unwrap();
    fs::write(old(&print), &voice).unwrap();
    fs::set_permissions(old(&print), fs::Permissions::from_mode(0o600)).unwrap();
    schedule(&old("schedule/store"), true);
    tasks(&old("tasks/store"));
    let paths = [
        "memory/memory-days.sqlite3",
        "eyes/people.json",
        print.as_str(),
        "schedule/store/schedule.sqlite3",
        "tasks/store/tasks.sqlite3",
    ];
    let identity = |p: &Path| {
        let m = fs::metadata(p).unwrap();
        (
            m.dev(),
            m.ino(),
            m.len(),
            ring::digest::digest(&ring::digest::SHA256, &fs::read(p).unwrap())
                .as_ref()
                .to_vec(),
        )
    };
    let before = paths.map(|p| identity(&old(p)));
    assert!(before[0].2 > 25_000_000);
    prepare(&root, 17, 0).unwrap();
    commit(&root, 17).unwrap();
    assert_eq!(paths.map(|p| identity(&new(p))), before);
    assert!(
        private_stores::remaining_originals(&root)
            .unwrap()
            .is_empty()
    );
    check_rows(&new(paths[0]), false);
    let mut faces = People::open(new(paths[1])).unwrap().with_stable_ids(true);
    for (i, name) in NAMES.iter().enumerate() {
        assert_eq!(faces.id_of(name), Some(person(i)));
    }
    assert_eq!(fs::read(new(paths[2])).unwrap(), voice);
    let reminders = snapshot(&new(paths[3]));
    for i in 0..NAMES.len() {
        assert_eq!(reminders["items"][i]["person"], person(i));
    }
    assert_eq!(
        snapshot(&new(paths[4]))["tasks"][0]["dispatch"]["state"],
        "attempting"
    );
    schedule(&new("schedule/store"), false);
    let remaining = snapshot(&new(paths[3]));
    assert_eq!(remaining["items"].as_array().unwrap().len(), 4);
    for i in 1..NAMES.len() {
        assert_eq!(remaining["items"][i - 1]["person"], person(i));
    }
    let forgotten = faces.forget(NAMES[0]).unwrap();
    assert!(forgotten.forgot && forgotten.unsearched == 0);
    assert_eq!(
        days(&new("memory"))
            .forget_person(&Person::new(&person(0)).unwrap())
            .unwrap()
            .0,
        ROWS
    );
    check_rows(&new(paths[0]), true);
    let faces = People::open(new(paths[1])).unwrap().with_stable_ids(true);
    assert!(faces.id_of(NAMES[0]).is_none());
    for (i, name) in NAMES.iter().enumerate().skip(1) {
        assert_eq!(faces.id_of(name), Some(person(i)));
    }
    // Keep a live owner print even for the forgotten owner, as if the
    // separate voice cleanup had been interrupted before consuming the event.
    assert_eq!(fs::read(new(paths[2])).unwrap(), voice);
    // The reset must also take a pending print write left by a cut.
    fs::write(new(&staged), &voice).unwrap();
    for path in plan
        .wipe
        .iter_mut()
        .chain([&mut plan.marker, &mut plan.journal])
    {
        *path = root.join(path.strip_prefix("/").unwrap());
    }
    assert!(plan.marker.exists() && journal_path(&root).exists());
    let mut effects = Offline(&root);
    let steps = reset::reset(&plan, &mut effects).unwrap();
    assert!(steps.contains(&reset::Step::JournalRemoved));
    for p in [&plan.marker, &plan.journal, &journal_path(&root)] {
        assert!(absent(p).unwrap());
    }
    assert!(
        private_stores::remaining_originals(&root)
            .unwrap()
            .is_empty()
    );
    assert!(stages(&root, None).unwrap().is_empty());
    for part in ["memory", "eyes", "tasks", "schedule", "setup"] {
        no_personal_files(&new(part));
    }
    assert_eq!(fs::read(old("update/unrelated")).unwrap(), b"keep");
    assert!(reset::resume(&plan, &mut effects).unwrap().is_empty());
    eprintln!(
        "owner {}: {} memory bytes, five faces and reminders, attempting task, forget and reset passed",
        owner + 1,
        before[0].2
    );
}

#[test]
fn reset_after_moving_a_large_household() {
    for owner in 0..NAMES.len() {
        trial(owner);
    }
}
