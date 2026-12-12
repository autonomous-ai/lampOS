use super::*;
use lamp_schedule::{engine::Engine, time::ClockSample};
use std::{
    fs, io,
    os::unix::fs::{PermissionsExt, symlink},
};

pub(super) const GEN: &str = "99999999999999999999999999999999";
pub(super) const KEY: &str = "11111111111111111111111111111111";
pub(super) const SECOND: &str = "22222222222222222222222222222222";

pub(super) fn sample() -> ClockSample {
    ClockSample {
        unix_ms: 1_791_964_800_000,
        boot_ms: 0,
        boot_id: "fixture-create-test".into(),
        wall_trusted: true,
    }
}

pub(super) fn disk_ledger(stage: &Path) -> Ledger {
    let db = rusqlite::Connection::open_with_flags(
        stage.join("intents/schedule.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let bytes: Vec<u8> = db
        .query_row("SELECT snapshot FROM state WHERE singleton = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains(LABEL));
    serde_json::from_slice(&bytes).unwrap()
}

pub(super) struct Fixture {
    pub(super) root: tempfile::TempDir,
    pub(super) stage: std::path::PathBuf,
    pub(super) lock: std::path::PathBuf,
    pub(super) engine: Engine<Store>,
    pub(super) calls: Vec<String>,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let root = tempfile::tempdir_in("/private/tmp")
            .or_else(|_| tempfile::tempdir_in("/tmp"))
            .unwrap();
        let stage = root.path().join("stage");
        fs::create_dir(&stage).unwrap();
        fs::set_permissions(&stage, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(stage.join("generation"), format!("{GEN}\n")).unwrap();
        fs::set_permissions(stage.join("generation"), fs::Permissions::from_mode(0o600)).unwrap();
        let engine = Engine::open(
            Store::open(&root.path().join("engine")).unwrap(),
            "Etc/UTC",
            &sample(),
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        )
        .unwrap();
        let lock = root.path().join("putback.lock");
        Self {
            root,
            stage,
            lock,
            engine,
            calls: Vec::new(),
        }
    }
    pub(super) fn run(&mut self, key: &str, lost_reply: bool) -> Result<Observation, Incomplete> {
        run_at(&self.stage, &self.lock, GEN, key, |request| {
            self.calls.push(request.name().into());
            let setting = matches!(&request, Request::Set { .. });
            if let Request::Set {
                ref guard,
                ref text,
                ref when,
                ref person,
            } = request
            {
                let ledger = disk_ledger(&self.stage);
                let r = ledger.records.last().unwrap();
                assert_eq!(
                    (&r.store, r.revision, &r.key),
                    (&guard.store_id, guard.revision, &guard.request_id)
                );
                assert!(matches!(r.outcome, Outcome::Pending));
                assert_eq!(text, LABEL);
                assert_eq!(when, &When::After { seconds: SECONDS });
                assert_eq!(person, &None);
            }
            let response = self
                .engine
                .answer(request, &sample())
                .map_err(|_| Incomplete::Snapshot)?;
            if setting && lost_reply {
                return Err(Incomplete::Transport);
            }
            Ok(response)
        })
    }
}

#[test]
fn durable_intent_precedes_set_and_owned_receipt_follows_readback() {
    let mut f = Fixture::new();
    let observed = f.run(KEY, false).unwrap();
    assert_eq!(observed.candidate.unwrap().id, 1);
    let ledger = disk_ledger(&f.stage);
    assert_eq!(ledger.generation, GEN);
    assert_eq!(ledger.records.len(), 1);
    assert!(matches!(
        ledger.records[0].outcome,
        Outcome::Owned {
            id: 1,
            delivery: 1,
            ..
        }
    ));
    assert_eq!(f.calls.iter().filter(|s| *s == "set").count(), 1);
    let before = f.calls.len();
    assert_eq!(f.run(KEY, false), Err(Incomplete::Storage));
    assert_eq!(f.calls.len(), before);
    assert_eq!(f.run(SECOND, false).unwrap().candidate.unwrap().id, 2);
}

#[test]
fn lost_set_reply_keeps_pending_and_never_repeats_the_mutation() {
    let mut f = Fixture::new();
    assert_eq!(f.run(KEY, true), Err(Incomplete::Transport));
    assert!(matches!(
        disk_ledger(&f.stage).records[0].outcome,
        Outcome::Pending
    ));
    let calls = f.calls.len();
    assert_eq!(f.run(KEY, false), Err(Incomplete::Storage));
    assert_eq!(f.run(SECOND, false), Err(Incomplete::Storage));
    assert_eq!(f.calls.len(), calls);
    let ledger = disk_ledger(&f.stage);
    let r = &ledger.records[0];
    let intent = Intent {
        store: r.store.clone(),
        key: r.key.clone(),
        revision: r.revision,
        seconds: r.seconds,
    };
    let found = observe(&intent, |req| {
        f.engine
            .answer(req, &sample())
            .map_err(|_| Incomplete::Snapshot)
    })
    .unwrap();
    assert_eq!(found.candidate.unwrap().id, 1);
    assert_eq!(f.engine.counts(&sample()).0, 1);
}

#[test]
fn lock_busy_and_closed_or_changed_generation_make_no_calls() {
    let mut f = Fixture::new();
    let held = lock(&f.lock).unwrap();
    assert_eq!(f.run(KEY, false), Err(Incomplete::Busy));
    drop(held);
    fs::write(f.stage.join("closed"), []).unwrap();
    assert_eq!(f.run(KEY, false), Err(Incomplete::Generation));
    fs::remove_file(f.stage.join("closed")).unwrap();
    fs::write(f.stage.join("generation"), format!("{SECOND}\n")).unwrap();
    assert_eq!(f.run(KEY, false), Err(Incomplete::Generation));
    assert!(f.calls.is_empty());
    assert!(!f.stage.join("intents").exists());
}

#[test]
fn links_and_public_stage_or_generation_are_refused() {
    for fault in 0..5 {
        let mut f = Fixture::new();
        match fault {
            0 => {
                let real = f.root.path().join("real-stage");
                fs::rename(&f.stage, &real).unwrap();
                symlink(real, &f.stage).unwrap();
            }
            1 => fs::set_permissions(&f.stage, fs::Permissions::from_mode(0o755)).unwrap(),
            2 => fs::set_permissions(
                f.stage.join("generation"),
                fs::Permissions::from_mode(0o644),
            )
            .unwrap(),
            3 => {
                let real = f.root.path().join("real-generation");
                fs::rename(f.stage.join("generation"), &real).unwrap();
                symlink(real, f.stage.join("generation")).unwrap();
            }
            _ => {
                let target = f.root.path().join("target");
                fs::write(&target, "unchanged").unwrap();
                symlink(target, &f.lock).unwrap();
            }
        }
        assert!(f.run(KEY, false).is_err(), "fault {fault}");
        assert!(f.calls.is_empty());
    }
}

#[derive(Default)]
pub(super) struct Memory {
    pub(super) bytes: Option<Vec<u8>>,
    pub(super) commits: usize,
    pub(super) fail_on: usize,
    pub(super) durable_on_failure: bool,
}
impl Persistence for Memory {
    fn load(&self) -> io::Result<Option<Vec<u8>>> {
        Ok(self.bytes.clone())
    }
    fn commit(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.commits += 1;
        let fail = self.commits == self.fail_on;
        if !fail || self.durable_on_failure {
            self.bytes = Some(bytes.into());
        }
        if fail {
            Err(io::Error::other("synthetic commit failure"))
        } else {
            Ok(())
        }
    }
}

#[test]
fn intent_commit_failure_sends_no_set_even_when_it_became_durable() {
    for durable in [false, true] {
        let mut f = Fixture::new();
        let mut memory = Memory {
            fail_on: 1,
            durable_on_failure: durable,
            ..Memory::default()
        };
        let result = create(&mut memory, GEN, KEY, |req| {
            assert!(matches!(req, Request::Status {}));
            f.engine
                .answer(req, &sample())
                .map_err(|_| Incomplete::Snapshot)
        });
        assert_eq!(result, Err(Incomplete::Storage));
        assert_eq!(f.engine.counts(&sample()).0, 0);
        if durable {
            assert_eq!(
                create(&mut memory, GEN, KEY, |_| panic!("no retry")),
                Err(Incomplete::Storage)
            );
        }
    }
}

#[test]
fn owned_commit_failure_keeps_the_original_operation_unique() {
    for durable in [false, true] {
        let mut f = Fixture::new();
        let mut memory = Memory {
            fail_on: 2,
            durable_on_failure: durable,
            ..Memory::default()
        };
        let result = create(&mut memory, GEN, KEY, |req| {
            f.engine
                .answer(req, &sample())
                .map_err(|_| Incomplete::Snapshot)
        });
        assert_eq!(result, Err(Incomplete::Storage));
        assert_eq!(f.engine.counts(&sample()).0, 1);
        assert_eq!(
            create(&mut memory, GEN, KEY, |_| panic!("no retry")),
            Err(Incomplete::Storage)
        );
    }
}

#[test]
fn malformed_or_full_ledger_is_not_replaced() {
    let mut memory = Memory {
        bytes: Some(b"{}".to_vec()),
        ..Memory::default()
    };
    assert_eq!(
        create(&mut memory, GEN, KEY, |_| panic!("no rpc")),
        Err(Incomplete::Storage)
    );
    assert_eq!(memory.bytes.as_deref(), Some(b"{}".as_slice()));
    let records = (0..LIMIT)
        .map(|i| Record {
            store: "a".repeat(32),
            key: format!("{i:032x}"),
            revision: i as u64,
            seconds: SECONDS,
            outcome: Outcome::Owned {
                id: i as u64 + 1,
                delivery: 1,
                due_unix_ms: 10,
            },
        })
        .collect();
    save(
        &mut memory,
        &Ledger {
            version: 1,
            generation: GEN.into(),
            records,
        },
    )
    .unwrap();
    assert_eq!(
        create(&mut memory, GEN, KEY, |_| panic!("no rpc")),
        Err(Incomplete::Storage)
    );
}

#[test]
fn bad_commit_readback_keeps_evidence() {
    let mut f = Fixture::new();
    let mut memory = Memory::default();
    let result = create(&mut memory, GEN, KEY, |req| {
        let setting = matches!(req, Request::Set { .. });
        let mut value = f
            .engine
            .answer(req, &sample())
            .map_err(|_| Incomplete::Snapshot)?;
        if setting {
            value["id"] = json!(999);
        }
        Ok(value)
    });
    assert_eq!(result, Err(Incomplete::Item));
    assert!(matches!(
        load(&memory, GEN).unwrap().records[0].outcome,
        Outcome::Pending
    ));
    assert_eq!(f.engine.counts(&sample()).0, 1);
}

#[test]
fn changed_store_or_regressed_revision_does_not_start_another_operation() {
    for store_id in [
        "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ] {
        let mut f = Fixture::new();
        f.run(KEY, false).unwrap();
        f.engine = Engine::open(
            Store::open(&f.root.path().join("replacement")).unwrap(),
            "Etc/UTC",
            &sample(),
            store_id,
        )
        .unwrap();
        f.calls.clear();
        assert_eq!(f.run(SECOND, false), Err(Incomplete::Storage));
        assert_eq!(f.calls, ["status"]);
        assert_eq!(f.engine.counts(&sample()).0, 0);
        assert_eq!(disk_ledger(&f.stage).records.len(), 1);
    }
}

#[test]
#[ignore = "private subprocess entry point, invoked by process_death_releases_lock_and_retains_pending_intent"]
fn child_holds_creation_after_intent() {
    let root = std::path::PathBuf::from(
        std::env::var_os("LAMP_CREATE_FIXTURE_TEST_ROOT").expect("private test root"),
    );
    let result = run_at(
        &root.join("stage"),
        &root.join("putback.lock"),
        GEN,
        KEY,
        |request| {
            match request {
                Request::Status {} => Ok(
                    json!({"ok":true,"store_id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","revision":0}),
                ),
                Request::Set { .. } => {
                    // Parent kills this test process at the uncertain-transmission
                    // boundary. No real Schedule socket or service is contacted.
                    assert!(matches!(
                        disk_ledger(&root.join("stage")).records[0].outcome,
                        Outcome::Pending
                    ));
                    fs::write(root.join("set-started"), b"1\n").unwrap();
                    loop {
                        std::thread::park();
                    }
                }
                _ => panic!("unexpected read after suspended Set"),
            }
        },
    );
    panic!("child must be killed at its Set boundary: {result:?}");
}

#[test]
fn process_death_releases_lock_and_retains_pending_intent() {
    use std::process::{Child, Command, Stdio};
    struct KillOnDrop(Child);
    impl Drop for KillOnDrop {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut f = Fixture::new();
    let mut child = KillOnDrop(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "creation::tests::child_holds_creation_after_intent",
                "--ignored",
            ])
            .env("LAMP_CREATE_FIXTURE_TEST_ROOT", f.root.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let end = Instant::now() + Duration::from_secs(10);
    while !f.root.path().join("set-started").exists() {
        assert!(Instant::now() < end, "child did not reach its Set boundary");
        assert!(child.0.try_wait().unwrap().is_none(), "child ended early");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(matches!(lock(&f.lock), Err(Incomplete::Busy)));
    child.0.kill().unwrap();
    assert!(!child.0.wait().unwrap().success());
    let held = lock(&f.lock).unwrap();
    assert!(matches!(
        disk_ledger(&f.stage).records[0].outcome,
        Outcome::Pending
    ));
    fs::write(f.stage.join("closed"), []).unwrap();
    drop(held);
    assert_eq!(f.run(SECOND, false), Err(Incomplete::Generation));
    assert!(f.calls.is_empty());
}
