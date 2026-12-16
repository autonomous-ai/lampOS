use super::super::tests::{Fixture, GEN, KEY, Memory, SECOND, disk_ledger, sample};
use super::*;
use std::fs;

fn run(f: &mut Fixture, lose: Option<u64>) -> Result<Observation, Incomplete> {
    run_at(&f.stage, &f.lock, GEN, |request| {
        assert!(f.stage.join("closed").exists());
        assert!(!matches!(request, Request::Set { .. }));
        f.calls.push(request.name().into());
        let cancelling = if let Request::Cancel { ref guard, id, .. } = request {
            let ledger = disk_ledger(&f.stage);
            assert!(ledger.records.iter().any(|r| matches!(&r.outcome,
                Outcome::Cancelling { id: owned, cancel_revision, cancel_key, .. }
                if *owned == id && *cancel_revision == guard.revision && cancel_key == &guard.request_id)));
            Some(id)
        } else {
            None
        };
        let value = f
            .engine
            .answer(request, &sample())
            .map_err(|_| Incomplete::Snapshot)?;
        if cancelling.is_some() && cancelling == lose {
            return Err(Incomplete::Transport);
        }
        Ok(value)
    })
}

fn extra(f: &mut Fixture) -> u64 {
    let guard = Guard {
        store_id: f.engine.store_id().into(),
        revision: f.engine.revision(),
        request_id: "unrelated".into(),
    };
    f.engine
        .answer(
            Request::Set {
                guard,
                text: "unrelated synthetic fixture".into(),
                when: When::After { seconds: 900 },
                person: None,
            },
            &sample(),
        )
        .unwrap()["id"]
        .as_u64()
        .unwrap()
}

#[test]
fn closes_generation_cancels_exact_item_and_keeps_unrelated_item() {
    let mut f = Fixture::new();
    f.run(KEY, false).unwrap();
    let unrelated = extra(&mut f);
    f.calls.clear();
    let before = f
        .engine
        .answer(Request::Get { id: unrelated }, &sample())
        .unwrap()["item"]
        .clone();
    assert!(run(&mut f, None).unwrap().candidate.is_none());
    assert!(matches!(
        disk_ledger(&f.stage).records[0].outcome,
        Outcome::Done { id: 1, .. }
    ));
    assert_eq!(
        f.engine
            .answer(Request::Get { id: unrelated }, &sample())
            .unwrap()["item"],
        before
    );
    assert_eq!(f.calls.iter().filter(|s| *s == "cancel").count(), 1);
    run(&mut f, None).unwrap();
    assert_eq!(f.calls.iter().filter(|s| *s == "cancel").count(), 1);
    assert_eq!(f.run(SECOND, false), Err(Incomplete::Generation));
}

#[test]
fn lost_creation_reply_is_reconciled_without_another_set() {
    let mut f = Fixture::new();
    assert_eq!(f.run(KEY, true), Err(Incomplete::Transport));
    f.calls.clear();
    run(&mut f, None).unwrap();
    assert_eq!(f.engine.counts(&sample()).0, 0);
    assert!(!f.calls.iter().any(|s| s == "set"));
    assert!(matches!(
        disk_ledger(&f.stage).records[0].outcome,
        Outcome::Done { id: 1, .. }
    ));
}

#[test]
fn lost_cancel_reply_and_partial_completion_are_idempotent() {
    let mut f = Fixture::new();
    f.run(KEY, false).unwrap();
    f.run(SECOND, false).unwrap();
    f.calls.clear();
    assert_eq!(run(&mut f, Some(2)), Err(Incomplete::Transport));
    let ledger = disk_ledger(&f.stage);
    assert!(matches!(ledger.records[0].outcome, Outcome::Done { .. }));
    assert!(matches!(
        ledger.records[1].outcome,
        Outcome::Cancelling { .. }
    ));
    assert_eq!(f.engine.counts(&sample()).0, 0);
    let cancels = f.calls.iter().filter(|s| *s == "cancel").count();
    run(&mut f, None).unwrap();
    assert_eq!(f.calls.iter().filter(|s| *s == "cancel").count(), cancels);
    assert!(
        disk_ledger(&f.stage)
            .records
            .iter()
            .all(|r| matches!(r.outcome, Outcome::Done { .. }))
    );
}

#[test]
fn equal_revision_absence_remains_pending_then_advanced_absence_completes() {
    let mut f = Fixture::new();
    let mut memory = Memory::default();
    let result = create(&mut memory, GEN, KEY, |request| {
        if matches!(request, Request::Set { .. }) {
            return Err(Incomplete::Transport);
        }
        f.engine
            .answer(request, &sample())
            .map_err(|_| Incomplete::Snapshot)
    });
    assert_eq!(result, Err(Incomplete::Transport));
    let mut read = |request| {
        assert!(matches!(
            request,
            Request::Status {} | Request::ListSet { .. }
        ));
        f.engine
            .answer(request, &sample())
            .map_err(|_| Incomplete::Snapshot)
    };
    assert_eq!(
        restore(&mut memory, GEN, &mut read),
        Err(Incomplete::Uncertain)
    );
    assert!(matches!(
        load(&memory, GEN).unwrap().records[0].outcome,
        Outcome::Pending
    ));
    extra(&mut f);
    restore(&mut memory, GEN, |request| {
        assert!(!matches!(
            request,
            Request::Set { .. } | Request::Cancel { .. }
        ));
        f.engine
            .answer(request, &sample())
            .map_err(|_| Incomplete::Snapshot)
    })
    .unwrap();
    assert_eq!(f.engine.counts(&sample()).0, 1);
    assert!(matches!(
        load(&memory, GEN).unwrap().records[0].outcome,
        Outcome::Done {
            id: 0,
            delivery: 0,
            due_unix_ms: 0,
            ..
        }
    ));
}

#[test]
fn changed_delivery_is_retained_without_cancellation() {
    let mut f = Fixture::new();
    f.run(KEY, false).unwrap();
    let mut now = sample();
    now.boot_ms = 450_000;
    now.unix_ms += 450_000;
    f.engine.tick(&now).unwrap();
    let guard = Guard {
        store_id: f.engine.store_id().into(),
        revision: f.engine.revision(),
        request_id: "user-snooze".into(),
    };
    f.engine
        .answer(
            Request::Snooze {
                guard,
                id: 1,
                delivery: 1,
                seconds: 60,
                asker: None,
            },
            &now,
        )
        .unwrap();
    f.calls.clear();
    let result = run_at(&f.stage, &f.lock, GEN, |request| {
        assert!(!matches!(
            request,
            Request::Set { .. } | Request::Cancel { .. }
        ));
        f.engine
            .answer(request, &now)
            .map_err(|_| Incomplete::Snapshot)
    });
    assert_eq!(result, Err(Incomplete::Item));
    assert!(matches!(
        disk_ledger(&f.stage).records[0].outcome,
        Outcome::Owned { delivery: 1, .. }
    ));
    assert_eq!(
        f.engine.answer(Request::Get { id: 1 }, &now).unwrap()["item"]["delivery"],
        2
    );
}

#[test]
fn concurrent_mutation_after_get_leaves_cancellation_guarded() {
    let mut f = Fixture::new();
    f.run(KEY, false).unwrap();
    let mut inserted = false;
    let stage = f.stage.clone();
    let held = f.lock.clone();
    let result = run_at(&stage, &held, GEN, |request| {
        if matches!(request, Request::Cancel { .. }) && !inserted {
            extra(&mut f);
            inserted = true;
        }
        f.engine
            .answer(request, &sample())
            .map_err(|_| Incomplete::Snapshot)
    });
    assert_eq!(result, Err(Incomplete::Snapshot));
    assert_eq!(f.engine.counts(&sample()).0, 2);
    assert!(matches!(
        disk_ledger(&f.stage).records[0].outcome,
        Outcome::Cancelling { .. }
    ));
    run(&mut f, None).unwrap();
    assert_eq!(f.engine.counts(&sample()).0, 1);
    assert_eq!(
        f.engine.answer(Request::Get { id: 2 }, &sample()).unwrap()["item"]["request_id"],
        "unrelated"
    );
}

#[test]
fn cancellation_intent_and_done_commit_uncertainty_keep_exact_ownership() {
    for fail_on in [3, 4] {
        for durable in [false, true] {
            let mut f = Fixture::new();
            let mut memory = Memory {
                fail_on,
                durable_on_failure: durable,
                ..Memory::default()
            };
            create(&mut memory, GEN, KEY, |r| {
                f.engine
                    .answer(r, &sample())
                    .map_err(|_| Incomplete::Snapshot)
            })
            .unwrap();
            let mut cancels = 0;
            let mut rpc = |request| {
                assert!(!matches!(request, Request::Set { .. }));
                if matches!(request, Request::Cancel { .. }) {
                    cancels += 1;
                }
                f.engine
                    .answer(request, &sample())
                    .map_err(|_| Incomplete::Snapshot)
            };
            assert_eq!(
                restore(&mut memory, GEN, &mut rpc),
                Err(Incomplete::Storage)
            );
            restore(&mut memory, GEN, &mut rpc).unwrap();
            assert_eq!(cancels, 1);
            assert_eq!(f.engine.counts(&sample()).0, 0);
            assert!(matches!(
                load(&memory, GEN).unwrap().records[0].outcome,
                Outcome::Done { .. }
            ));
        }
    }
}

#[test]
fn missing_ledger_and_wrong_generation_never_claim_completion() {
    let f = Fixture::new();
    fs::remove_dir_all(f.stage.join("intents")).unwrap();
    assert_eq!(
        run_at(&f.stage, &f.lock, SECOND, |_| panic!("no rpc")),
        Err(Incomplete::Generation)
    );
    assert!(!f.stage.join("closed").exists());
    assert_eq!(
        run_at(&f.stage, &f.lock, GEN, |_| panic!("no rpc")),
        Err(Incomplete::Storage)
    );
    assert!(f.stage.join("closed").exists());
    assert!(!f.stage.join("intents").exists());
    let mut memory = Memory::default();
    assert_eq!(
        restore(&mut memory, GEN, |_| panic!("no rpc")),
        Err(Incomplete::Storage)
    );
}

#[test]
fn restoration_is_serialized_with_creator_and_persists_closure() {
    let mut f = Fixture::new();
    f.run(KEY, false).unwrap();
    let mut ledger = disk_ledger(&f.stage);
    let held = lock(&f.lock).unwrap();
    assert_eq!(run(&mut f, None), Err(Incomplete::Busy));
    assert!(!f.stage.join("closed").exists());
    drop(held);
    run(&mut f, None).unwrap();
    assert!(f.stage.join("closed").metadata().unwrap().len() == 0);
    ledger.version = 1;
    let mut memory = Memory {
        bytes: Some(serde_json::to_vec(&ledger).unwrap()),
        ..Memory::default()
    };
    let loaded = load(&memory, GEN).unwrap();
    assert_eq!(loaded.version, 2);
    save(&mut memory, &loaded).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(memory.bytes.as_ref().unwrap()).unwrap()["version"],
        2
    );
    // A closed marker from the existing shell put-back can be mode 0644.
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(f.stage.join("closed"), fs::Permissions::from_mode(0o644)).unwrap();
    run(&mut f, None).unwrap();
}

#[test]
fn retained_cancellation_and_completion_revisions_bound_later_reads() {
    let mut f = Fixture::new();
    f.run(KEY, false).unwrap();
    extra(&mut f);
    let mut memory = Memory {
        bytes: Some(serde_json::to_vec(&disk_ledger(&f.stage)).unwrap()),
        ..Memory::default()
    };
    assert_eq!(
        restore(&mut memory, GEN, |request| {
            if matches!(request, Request::Cancel { .. }) {
                return Err(Incomplete::Transport);
            }
            f.engine
                .answer(request, &sample())
                .map_err(|_| Incomplete::Snapshot)
        }),
        Err(Incomplete::Transport)
    );
    assert!(matches!(
        load(&memory, GEN).unwrap().records[0].outcome,
        Outcome::Cancelling {
            cancel_revision: 2,
            ..
        }
    ));
    assert_eq!(
        restore(&mut memory, GEN, |request| {
            assert!(!matches!(request, Request::Cancel { .. }));
            let mut reply = f.engine.answer(request, &sample()).unwrap();
            reply["revision"] = json!(1);
            Ok(reply)
        }),
        Err(Incomplete::Snapshot)
    );
    restore(&mut memory, GEN, |request| {
        f.engine
            .answer(request, &sample())
            .map_err(|_| Incomplete::Snapshot)
    })
    .unwrap();
    assert!(matches!(
        load(&memory, GEN).unwrap().records[0].outcome,
        Outcome::Done {
            completed_revision: 3,
            ..
        }
    ));
    for (store, revision) in [(f.engine.store_id().to_owned(), 2), (GEN.into(), 3)] {
        assert_eq!(
            restore(&mut memory, GEN, |request| {
                assert!(matches!(request, Request::Status {}));
                Ok(json!({"ok":true,"store_id":store,"revision":revision}))
            }),
            Err(Incomplete::Snapshot)
        );
    }
}

#[test]
fn shared_restoration_keeps_callers_lock_through_return_and_failure() {
    let mut f = Fixture::new();
    f.run(KEY, false).unwrap();
    let caller = lock(&f.lock).unwrap();
    let held = shared_lock(&f.lock, &caller).unwrap();
    run_locked(&f.stage, GEN, held, |request| {
        assert!(matches!(lock(&f.lock), Err(Incomplete::Busy)));
        f.engine
            .answer(request, &sample())
            .map_err(|_| Incomplete::Snapshot)
    })
    .unwrap();
    assert!(matches!(lock(&f.lock), Err(Incomplete::Busy)));
    assert_eq!(f.engine.counts(&sample()).0, 0);
    let held = shared_lock(&f.lock, &caller).unwrap();
    assert_eq!(
        run_locked(&f.stage, SECOND, held, |_| panic!("no rpc")),
        Err(Incomplete::Generation)
    );
    assert!(matches!(lock(&f.lock), Err(Incomplete::Busy)));
    drop(caller);
    assert!(lock(&f.lock).is_ok());
}

#[test]
fn shared_lock_checks_exact_descriptor_and_current_path() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let caller = lock(&f.lock).unwrap();
    let other = lock(&f.root.path().join("other.lock")).unwrap();
    assert!(matches!(
        shared_lock(&f.lock, &other),
        Err(Incomplete::Storage)
    ));
    assert!(matches!(
        shared_lock(&f.lock, &File::open("/dev/null").unwrap()),
        Err(Incomplete::Storage)
    ));
    let reopened = lock_file(&f.lock, false).unwrap();
    assert!(matches!(
        shared_lock(&f.lock, &reopened),
        Err(Incomplete::Busy)
    ));
    fs::rename(&f.lock, f.root.path().join("original.lock")).unwrap();
    assert!(matches!(
        shared_lock(&f.lock, &caller),
        Err(Incomplete::Storage)
    ));
    assert!(!f.lock.exists());
    let replacement = lock(&f.lock).unwrap();
    assert!(matches!(
        shared_lock(&f.lock, &caller),
        Err(Incomplete::Storage)
    ));
    drop(replacement);
    fs::remove_file(&f.lock).unwrap();
    symlink(f.root.path().join("original.lock"), &f.lock).unwrap();
    assert!(matches!(
        shared_lock(&f.lock, &caller),
        Err(Incomplete::Storage)
    ));
    assert!(!f.stage.join("closed").exists());
}

#[test]
#[ignore = "subprocess entry point, invoked by the parent control"]
fn child_holds_inherited_lock() {
    let root = std::path::PathBuf::from(std::env::var_os("LAMP_SHARED_LOCK_TEST_ROOT").unwrap());
    let _held = shared_lock(&root.join("putback.lock"), &std::io::stdin()).unwrap();
    fs::write(root.join("shared-lock-held"), b"1\n").unwrap();
    loop {
        std::thread::park();
    }
}

#[test]
fn child_death_keeps_inherited_lock_with_caller() {
    use std::process::{Child, Command, Stdio};
    struct KillOnDrop(Child);
    impl Drop for KillOnDrop {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let f = Fixture::new();
    let caller = lock(&f.lock).unwrap();
    let mut child = KillOnDrop(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "creation::restoration::tests::child_holds_inherited_lock",
                "--ignored",
            ])
            .env("LAMP_SHARED_LOCK_TEST_ROOT", f.root.path())
            .stdin(Stdio::from(caller.try_clone().unwrap()))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let end = Instant::now() + Duration::from_secs(10);
    while !f.root.path().join("shared-lock-held").exists() {
        assert!(Instant::now() < end, "child did not inherit the held lock");
        assert!(child.0.try_wait().unwrap().is_none(), "child ended early");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(matches!(lock(&f.lock), Err(Incomplete::Busy)));
    child.0.kill().unwrap();
    assert!(!child.0.wait().unwrap().success());
    assert!(matches!(lock(&f.lock), Err(Incomplete::Busy)));
    drop(caller);
    assert!(lock(&f.lock).is_ok());
}

#[test]
fn prepared_generation_without_a_timer_restores_without_schedule_calls() {
    let mut f = Fixture::new();
    let observation = run_at(&f.stage, &f.lock, GEN, |_| panic!("empty stage has no rpc")).unwrap();
    assert_eq!(
        observation,
        Observation {
            revision: 0,
            candidate: None
        }
    );
    assert!(f.stage.join("closed").exists());
    assert!(disk_ledger(&f.stage).records.is_empty());
    assert_eq!(f.run(KEY, false), Err(Incomplete::Generation));
}
