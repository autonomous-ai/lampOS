use super::*;
use serde_json::json;

const SECRET: &[u8; 32] = &[21; 32];
const FIRST: &str = "p-0123456789abcdef";
const SECOND: &str = "p-fedcba9876543210";

fn gallery(path: &Path, first: &str, second: &str) {
    let face = |id: &str, name: &str, print: f32| {
        json!({
            "id":id,"name":name,"prints":[vec![print;128]],"added_unix_s":42
        })
    };
    let data = json!({"version":1, "people":[face(first,"Private",1.0),face(second,"Other",0.2)]});
    fs::write(path.join("people.json"), serde_json::to_vec(&data).unwrap()).unwrap();
}

fn memory(path: &Path) {
    let db = Connection::open(path.join("memory-days.sqlite3")).unwrap();
    db.execute_batch(include_str!("../../../../memory/src/days.sql"))
        .unwrap();
    for (person, text) in [
        (FIRST, "hidden fact"),
        (SECOND, "other fact"),
        ("everyone", "shared fact"),
    ] {
        db.execute("INSERT INTO people(person) VALUES(?)", [person])
            .unwrap();
        db.execute(
            "INSERT INTO entries(person,id,kind,at_unix_ms,day,text,used_unix_ms)
                    VALUES(?,1,'kept',0,'1970-01-01',?,0)",
            [person, text],
        )
        .unwrap();
    }
    db.execute("INSERT INTO speakers(rid,speaker) VALUES(3,?)", [FIRST])
        .unwrap();
}

#[test]
fn content_swaps_and_face_swaps_change_the_proof_even_at_identical_counts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let db = root.join("memory-days.sqlite3");
    memory(root);
    gallery(root, FIRST, SECOND);
    let bytes = fs::read(&db).unwrap();
    let original = inspect(root, root, SECRET).unwrap();
    assert_eq!(original.scopes.len(), 3);
    assert!(original.scopes.values().all(|s| s.kept == 1));
    assert_eq!(fs::read(&db).unwrap(), bytes);
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    let json = serde_json::to_string(&original).unwrap();
    for private in [FIRST, SECOND, "Private", "hidden fact", "everyone", "Other"] {
        assert!(!json.contains(private));
        assert!(!format!("{original:?}").contains(private));
    }
    assert_eq!(original, serde_json::from_str::<Proof>(&json).unwrap());
    assert_ne!(original, inspect(root, root, &[22; 32]).unwrap());

    gallery(root, SECOND, FIRST);
    let swapped = inspect(root, root, SECRET).unwrap();
    assert_ne!(original.faces, swapped.faces);
    assert_ne!(original.scopes, swapped.scopes);
    gallery(root, FIRST, SECOND);
    {
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch("UPDATE entries SET text=CASE rid WHEN 1 THEN 'other fact' ELSE 'hidden fact' END WHERE rid IN (1,2)").unwrap();
    }
    let changed = inspect(root, root, SECRET).unwrap();
    assert_eq!(original.faces, changed.faces);
    assert_eq!(
        original
            .scopes
            .iter()
            .filter(|(id, a)| changed.scopes.get(*id) != Some(*a))
            .count(),
        2
    );
}

#[test]
fn no_face_and_no_memory_and_old_name_based_ids_are_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let absent = root.join("missing");
    let no_stores = inspect(&absent, &absent, SECRET).unwrap();
    assert!(no_stores.scopes.is_empty());
    assert!(!absent.exists());

    let legacy = root.join(FIRST);
    fs::create_dir(&legacy).unwrap();
    fs::write(
        legacy.join("kept.jsonl"),
        br#"{"id":1,"at_unix_ms":2,"text":"private"}"#,
    )
    .unwrap();
    let old = inspect(root, &absent, SECRET).unwrap();
    assert_eq!(old.scopes.len(), 1);
    let face =
        json!({"version":1,"people":[{"name":"Chloe","added_unix_s":1,"prints":[vec![0.1;128]]}]});
    fs::write(root.join("people.json"), serde_json::to_vec(&face).unwrap()).unwrap();
    let with_face = inspect(root, root, SECRET).unwrap();
    assert_eq!(with_face.scopes.len(), 2);
    assert!(
        with_face
            .scopes
            .values()
            .any(|a| a.prints == 1 && a.legacy_kept == 0)
    );
    assert!(
        with_face
            .scopes
            .values()
            .any(|a| a.prints == 0 && a.legacy_kept == 1)
    );
    assert!(
        old.scopes
            .iter()
            .all(|(id, account)| with_face.scopes.get(id) == Some(account))
    );
}

#[test]
fn tier_owner_and_fingerprint_key_must_match_before_verification() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let tiers = root.join("memory-tiers.d");
    fs::create_dir(&tiers).unwrap();
    let path = tiers.join(format!("{FIRST}.sqlite3"));
    let key_path = tiers.join(format!("{FIRST}.sqlite3.forget-key"));
    let key = [123; 32];
    let check = hex(hmac::sign(
        &hmac::Key::new(hmac::HMAC_SHA256, &key),
        b"memory-tiers fingerprint key check v1",
    )
    .as_ref());
    {
        let db = Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE records(id INTEGER); CREATE TABLE facts(active INTEGER);
           CREATE TABLE meta(one INTEGER,owner TEXT); CREATE TABLE settings(name TEXT, value TEXT);
           INSERT INTO records VALUES(1); INSERT INTO facts VALUES(1),(0);",
        )
        .unwrap();
        db.execute("INSERT INTO meta VALUES(1,?)", [FIRST]).unwrap();
        db.execute(
            "INSERT INTO settings VALUES('fingerprint_key_check',?)",
            [check],
        )
        .unwrap();
    }
    assert!(inspect(root, root, SECRET).is_err());
    fs::write(&key_path, key).unwrap();
    let proof = inspect(root, root, SECRET).unwrap();
    assert!(
        proof
            .scopes
            .values()
            .any(|a| a.tier_records == 1 && a.tier_facts == 1)
    );
    fs::write(&key_path, [0; 32]).unwrap();
    assert!(inspect(root, root, SECRET).is_err());
    fs::write(&key_path, key).unwrap();
    Connection::open(&path)
        .unwrap()
        .execute("UPDATE meta SET owner=?", [SECOND])
        .unwrap();
    assert!(inspect(root, root, SECRET).is_err());
}

#[test]
fn ambiguous_faces_pending_recovery_and_foreign_links_are_refused_without_data() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    gallery(root, FIRST, FIRST);
    let why = inspect(root, root, SECRET).unwrap_err();
    assert_eq!(why, "per-person verification failed");
    gallery(root, FIRST, SECOND);
    memory(root);
    let journal = root.join("memory-days.sqlite3-journal");
    fs::write(&journal, "private").unwrap();
    assert_eq!(inspect(root, root, SECRET).unwrap_err(), why);
    assert_eq!(fs::read_to_string(journal).unwrap(), "private");
    let link = root.join("private");
    std::os::unix::fs::symlink(root, &link).unwrap();
    assert_eq!(inspect(&link, root, SECRET).unwrap_err(), why);
}

#[test]
fn the_eyes_optional_familiar_score_is_checked_without_repair() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    gallery(root, FIRST, SECOND);
    let path = root.join("people.json");
    let mut data: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(inspect(root, root, SECRET).is_ok());
    for (value, valid) in [
        (json!(null), true),
        (json!(0.75), true),
        (json!("invalid"), false),
        (json!(false), false),
    ] {
        data["people"][0]["familiar"] = value;
        let bytes = serde_json::to_vec(&data).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert_eq!(inspect(root, root, SECRET).is_ok(), valid);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }
}

#[test]
fn live_reopen_can_rewrite_the_search_index_but_not_a_person_or_face() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    memory(root);
    gallery(root, FIRST, SECOND);
    let before = inspect(root, root, SECRET).unwrap();
    let reopen = || Connection::open(root.join("memory-days.sqlite3")).unwrap();
    reopen()
        .execute_batch(include_str!("../../../../memory/src/days.sql"))
        .unwrap();
    let after = inspect(root, root, SECRET).unwrap();
    assert_ne!(before, after);
    assert_eq!(before.check_after_boot(&after), Ok(true));
    assert_eq!(after.check_after_boot(&after), Ok(false));
    let mut missing = after.clone();
    missing.days = None;
    assert!(before.check_after_boot(&missing).is_err());
    let mut changed = after.clone();
    changed.mirror = Some("different".into());
    assert!(before.check_after_boot(&changed).is_err());
    gallery(root, SECOND, FIRST);
    assert!(
        before
            .check_after_boot(&inspect(root, root, SECRET).unwrap())
            .is_err()
    );
    gallery(root, FIRST, SECOND);
    reopen()
        .execute("UPDATE entries SET text='replacement' WHERE rid=1", [])
        .unwrap();
    assert!(
        before
            .check_after_boot(&inspect(root, root, SECRET).unwrap())
            .is_err()
    );
}
