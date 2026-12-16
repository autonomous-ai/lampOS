use super::super::tests::{Fixture, GEN, KEY, SECOND, disk_ledger};
use super::*;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

#[test]
fn preparation_is_durable_before_creation_and_cannot_replace_history() {
    let mut f = Fixture::new();
    let ledger = disk_ledger(&f.stage);
    assert_eq!(ledger.version, 2);
    assert_eq!(ledger.generation, GEN);
    assert!(ledger.records.is_empty());
    assert_eq!(fs::metadata(&f.stage).unwrap().mode() & 0o7777, 0o700);
    assert_eq!(
        fs::metadata(f.stage.join("generation")).unwrap().mode() & 0o7777,
        0o600
    );
    f.run(KEY, false).unwrap();
    let before = fs::read(f.stage.join("intents/schedule.sqlite3")).unwrap();
    for generation in [GEN, SECOND] {
        assert_eq!(
            run_locked(&f.stage, generation, lock(&f.lock).unwrap()),
            Err(Incomplete::Storage)
        );
        assert_eq!(
            fs::read(f.stage.join("intents/schedule.sqlite3")).unwrap(),
            before
        );
    }
}

#[test]
fn preexisting_partial_directory_and_link_are_retained() {
    let f = Fixture::new();
    let partial = f.root.path().join("partial");
    fs::create_dir(&partial).unwrap();
    fs::write(partial.join("evidence"), b"synthetic").unwrap();
    assert_eq!(
        run_locked(&partial, GEN, lock(&f.lock).unwrap()),
        Err(Incomplete::Storage)
    );
    assert_eq!(fs::read(partial.join("evidence")).unwrap(), b"synthetic");
    let link = f.root.path().join("link");
    symlink(&partial, &link).unwrap();
    assert_eq!(
        run_locked(&link, GEN, lock(&f.lock).unwrap()),
        Err(Incomplete::Storage)
    );
    assert!(!partial.join("generation").exists());
}

#[test]
fn incomplete_preparation_or_missing_snapshot_makes_no_creation_call() {
    for fault in 0..3 {
        let mut f = Fixture::new();
        match fault {
            0 => fs::remove_file(f.stage.join("generation")).unwrap(),
            1 => fs::remove_dir_all(f.stage.join("intents")).unwrap(),
            _ => {
                let db =
                    rusqlite::Connection::open(f.stage.join("intents/schedule.sqlite3")).unwrap();
                db.execute("DELETE FROM state", []).unwrap();
            }
        }
        assert!(f.run(KEY, false).is_err());
        assert!(f.calls.is_empty());
        assert_eq!(
            run_locked(&f.stage, GEN, lock(&f.lock).unwrap()),
            Err(Incomplete::Storage)
        );
    }
}

#[test]
fn preparation_keeps_the_callers_shared_lock() {
    let f = Fixture::new();
    let parent = lock(&f.lock).unwrap();
    let held = restoration::shared_lock(&f.lock, &parent).unwrap();
    let stage = f.root.path().join("fresh");
    run_locked(&stage, GEN, held).unwrap();
    assert!(matches!(lock(&f.lock), Err(Incomplete::Busy)));
    let held = restoration::shared_lock(&f.lock, &parent).unwrap();
    assert_eq!(run_locked(&stage, GEN, held), Err(Incomplete::Storage));
    assert!(matches!(lock(&f.lock), Err(Incomplete::Busy)));
    drop(parent);
    assert!(lock(&f.lock).is_ok());
}

#[test]
fn invalid_generation_and_unsuitable_parent_create_no_stage() {
    let f = Fixture::new();
    let stage = f.root.path().join("unused");
    assert_eq!(
        run_locked(&stage, "bad", lock(&f.lock).unwrap()),
        Err(Incomplete::Input)
    );
    assert!(!stage.exists());
    let parent = f.root.path().join("public");
    fs::create_dir(&parent).unwrap();
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(
        run_locked(&parent.join("stage"), GEN, lock(&f.lock).unwrap()),
        Err(Incomplete::Storage)
    );
    assert!(!parent.join("stage").exists());
}

#[test]
fn prepared_output_is_distinct_from_restoration() {
    let (receipt, exit) = output(Ok(()));
    assert_eq!(exit, 0);
    assert_eq!(
        receipt,
        json!({"version":1,"state":3,"code":0,"revision":0,"id":0,"delivery":0,"due_unix_ms":0})
    );
    assert_eq!(
        output(Err(Incomplete::Storage)),
        super::super::super::output(Err(Incomplete::Storage))
    );
}
