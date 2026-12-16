//! The real store entry points after a kept rename, with synthetic data only.
#[cfg(test)]
mod tests {
    use pai_update::{
        manifest::hex,
        migration::{people, transaction},
    };
    use ring::hmac;
    use std::{fs, path::Path};
    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
    fn inspect(base: &Path, prefix: &str, key: &[u8; 32]) -> Result<people::Proof> {
        let path = |name: &str| base.join(format!("{prefix}-{name}"));
        Ok(people::inspect(&path("memory"), &path("eyes"), key)?)
    }

    fn token(id: &str, key: &[u8; 32]) -> String {
        let key = hmac::Key::new(hmac::HMAC_SHA256, key);
        let mut mac = hmac::Context::with_key(&key);
        for field in [b"scope".as_slice(), id.as_bytes()] {
            mac.update(&(field.len() as u64).to_be_bytes());
            mac.update(field);
        }
        hex(mac.sign().as_ref())
    }

    #[test]
    fn selective_forget_reaches_both_trees() -> Result<()> {
        use rusqlite::Connection;
        use serde_json::json;
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let base = root.join("var/lib");
        for dir in [
            "root",
            "var/lib/lampos-memory",
            "var/lib/lampos-eyes",
            "var/lib/lampos-setup",
            "var/lib/pai-setup",
            "var/lib/lampos-update",
            "etc/systemd/system",
        ] {
            fs::create_dir_all(root.join(dir))?;
        }
        fs::write(base.join("lampos-setup/done"), b"done")?;
        let db = Connection::open(base.join("lampos-memory/memory-days.sqlite3"))?;
        db.execute_batch(include_str!("../../memory/src/days.sql"))?;
        let mut faces = Vec::new();
        for i in 0..5 {
            let id = if i == 4 {
                "everyone".into()
            } else {
                format!("p-{i:016x}")
            };
            db.execute("INSERT INTO people(person) VALUES(?)", [&id])?;
            if i != 3 {
                db.execute("INSERT INTO entries(person,id,kind,at_unix_ms,day,text,used_unix_ms) VALUES(?,1,'kept',0,'1970-01-01',hex(randomblob(32)),0)",[&id])?;
            }
            if i < 3 {
                faces.push(json!({"id":id,"name":(["First","Second","Third"][i]),"prints":[vec![0.2;128]],"added_unix_s":42}));
            }
        }
        drop(db);
        fs::write(
            base.join("lampos-eyes/people.json"),
            serde_json::to_vec(&json!({"version":1,"people":faces}))?,
        )?;

        fs::set_permissions(
            base.join("lampos-memory"),
            fs::Permissions::from_mode(0o700),
        )?;
        fs::set_permissions(
            base.join("lampos-memory/memory-days.sqlite3"),
            fs::Permissions::from_mode(0o600),
        )?;
        let key = [51; 32];
        let snapshot = inspect(&base, "lampos", &key)?;
        transaction::prepare(&root, 21525, 0)?;
        transaction::put_back(&root, 21525)?;
        assert!(base.join(".pai-rename-21525").is_dir());
        transaction::prepare(&root, 21526, 0)?;
        assert!(!base.join(".pai-rename-21525").exists());
        assert!(!fs::read_dir(&base)?.any(|p| {
            p.unwrap()
                .file_name()
                .as_encoded_bytes()
                .starts_with(b".pai-rename-withdrawn-")
        }));
        transaction::commit(&root, 21526)?;
        assert!(snapshot == inspect(&base, "pai", &key)?);
        assert!(snapshot == inspect(&base, "lampos", &key)?);
        use pai_eyes::who::People;
        use pai_memory::{
            days::Days,
            store::{LocalTime, Options, Person},
        };
        let gallery = base.join("pai-eyes/people.json");
        // Rename the live target.
        let mut renamed: serde_json::Value = serde_json::from_slice(&fs::read(&gallery)?)?;
        renamed["people"][0]["name"] = json!("Changed");
        fs::write(&gallery, serde_json::to_vec(&renamed)?)?;
        let mut eyes = People::open(gallery.clone())
            .map_err(|_| "eyes open")?
            .with_stable_ids(true);
        let id = eyes.id_of("Changed").ok_or("missing seed")?;
        let person = Person::new(&id).ok_or("invalid seed")?;
        let mut memory = Days::open(
            Options {
                dir: base.join("pai-memory"),
                keep_days: 30,
                local: LocalTime::Offset(0),
            },
            1000,
        )
        .map_err(|_| "memory open")?;
        let retained = base.join("lampos-eyes/people.json");
        let saved = fs::read(&retained)?;
        fs::write(&retained, b"{")?;
        assert!(eyes.forget("Changed").is_err());
        assert!(eyes.id_of("Changed").is_some());
        fs::write(&retained, saved)?;
        let lock = fs::File::open(base.join("lampos-memory"))?;
        lock.try_lock()?;
        assert!(memory.forget_person(&person).is_err());
        drop(lock);
        let removed = eyes.forget("Changed").map_err(|_| "eyes forget")?;
        assert!(removed.forgot && removed.unsearched == 0);
        assert_eq!(
            memory
                .forget_person(&person)
                .map_err(|_| "memory forget")?
                .0,
            1
        );
        assert!(!eyes.forget("Changed").map_err(|_| "retry eyes")?.forgot);
        assert_eq!(
            memory.forget_person(&person).map_err(|_| "retry memory")?.0,
            0
        );
        drop(memory);
        drop(eyes);
        let backup = inspect(&base, "lampos", &key)?;
        let live = inspect(&base, "pai", &key)?;

        let target = token(&id, &key);
        let before = serde_json::to_value(&snapshot)?;
        let after = serde_json::to_value(&live)?;
        let old = serde_json::to_value(&backup)?;
        let mut controls = 0;
        for (k, v) in before["scopes"].as_object().unwrap() {
            if k != &target {
                assert!(v == &after["scopes"][k] && v == &old["scopes"][k]);
                controls += 1;
            }
        }
        assert_eq!(controls, 4);
        for (kind, obj, expected) in [
            ("before", before, 1),
            ("live", after, 0),
            ("backup", old, 0),
        ] {
            let account = &obj["scopes"][&target];
            let n = account["kept"].as_u64().unwrap_or(0);
            let f = account["prints"].as_u64().unwrap_or(0);
            println!("COUNT {kind} {n} {f}");
            assert_eq!((n, f), (expected, expected));
        }
        println!("COUNT protected_scopes {controls}");
        Ok(())
    }

    #[test]
    fn retained_legacy_and_tiers_are_selective_and_reject_links() -> Result<()> {
        use pai_memory::store::{LocalTime, Options, Person, Store};
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir()?;
        let base = temp.path().canonicalize()?.join("var/lib");
        fs::create_dir_all(&base)?;
        let mut live = Store::open(
            Options {
                dir: base.join("pai-memory"),
                keep_days: 30,
                local: LocalTime::Offset(0),
            },
            1000,
        )?;
        let old = base.join("lampos-memory");
        let tiers = old.join("memory-tiers.d");
        let target = "p-0000000000000000";
        let rules = "r-0000000000000000";
        let other = "p-0000000000000001";
        let person = Person::new(target).unwrap();
        live.forget_person(&person)?;
        assert!(!old.exists());
        let outside = base.join("unrelated");
        fs::create_dir_all(outside.join(target))?;
        symlink(&outside, &old)?;
        assert!(live.forget_person(&person).is_err());
        assert!(outside.join(target).is_dir());
        fs::remove_file(&old)?;
        fs::create_dir_all(&tiers)?;
        let mirror = tiers.join("mirror.sqlite3");
        let db = rusqlite::Connection::open(&mirror)?;
        db.execute_batch("CREATE TABLE map(scope TEXT); CREATE TABLE nights(scope TEXT);")?;
        for scope in [target, rules, other] {
            fs::create_dir(old.join(scope))?;
            fs::write(old.join(scope).join("kept.jsonl"), b"")?;
            for suffix in ["", ".forget-key", "-journal", ".lock"] {
                fs::write(tiers.join(format!("{scope}.sqlite3{suffix}")), b"")?;
            }
            db.execute("INSERT INTO map VALUES(?)", [scope])?;
            db.execute("INSERT INTO nights VALUES(?)", [scope])?;
        }
        drop(db);
        live.forget_person(&person)?;
        let db = rusqlite::Connection::open(mirror)?;
        for scope in [target, rules, other] {
            let kept = scope == other;
            assert_eq!(old.join(scope).join("kept.jsonl").exists(), kept);
            for suffix in ["", ".forget-key", "-journal", ".lock"] {
                assert_eq!(
                    tiers.join(format!("{scope}.sqlite3{suffix}")).exists(),
                    kept
                );
            }
            for table in ["map", "nights"] {
                let count: u64 = db.query_row(
                    &format!("SELECT count(*) FROM {table} WHERE scope=?"),
                    [scope],
                    |r| r.get(0),
                )?;
                assert_eq!(count, u64::from(kept));
            }
        }
        Ok(())
    }

    #[test]
    fn a_reused_name_cannot_forget_the_other_identity() -> Result<()> {
        use pai_eyes::who::People;
        use pai_msgs::known::person_id;
        use serde_json::json;
        let temp = tempfile::tempdir()?;
        let base = temp.path().canonicalize()?.join("var/lib");
        let reused = person_id("Shared");
        let records = json!({"version":1,"people":[
            {"name":"Renamed","id":reused,"added_unix_s":1,"prints":[vec![0.2;128]]},
            {"name":"Shared","added_unix_s":2,"prints":[vec![0.3;128]]}
        ]});
        for dir in ["lampos-eyes", "pai-eyes"] {
            fs::create_dir_all(base.join(dir))?;
            fs::write(
                base.join(dir).join("people.json"),
                serde_json::to_vec(&records)?,
            )?;
        }
        let mut live = People::open(base.join("pai-eyes/people.json"))
            .map_err(|_| "live")?
            .with_stable_ids(true);
        let second = live.id_of("Shared").ok_or("missing ID")?;
        assert!(second != reused);
        assert!(live.forget("Renamed").map_err(|_| "first removal")?.forgot);
        let path = base.join("lampos-eyes/people.json");
        let read = || {
            People::open(path.clone())
                .map(|p| p.with_stable_ids(true))
                .map_err(|_| "backup")
        };
        assert!(read()?.id_of("Shared") == Some(second));
        assert!(read()?.id_of("Renamed").is_none());
        assert!(live.forget("Shared").map_err(|_| "second removal")?.forgot);
        assert!(read()?.names().is_empty());
        Ok(())
    }
}

#[test]
fn pending_photos_before_and_after_confirmation() -> Result<(), Box<dyn std::error::Error>> {
    pending_photo(false, false)?;
    pending_photo(true, false)?;
    pending_photo(true, true)
}

fn pending_photo(rename: bool, reuse: bool) -> Result<(), Box<dyn std::error::Error>> {
    use pai_eyes::{photo::Unconfirmeds, who::People};
    use std::fs;
    let temp = tempfile::tempdir()?;
    let base = temp.path().canonicalize()?.join("var/lib");
    let live = base.join("pai-eyes/people.json");
    let old = base.join("lampos-eyes/people.json");
    for file in [&live, &old] {
        fs::create_dir_all(file.parent().unwrap())?;
        let mut photos = Unconfirmeds::open(Unconfirmeds::beside(file));
        for name in ["Pending", "Confirmed", "Other"] {
            photos.add(name, vec![0.2; 128], 1)?;
        }
    }
    let mut gallery = People::open(live.clone())
        .map_err(|_| "gallery")?
        .with_stable_ids(true);
    let mut photos = Unconfirmeds::open(Unconfirmeds::beside(&live));
    let path = Unconfirmeds::beside(&old);
    let original = fs::read(&path)?;
    fs::write(&path, b"{")?;
    assert!(gallery.forget("Pending").is_err());
    assert!(fs::read(&path)? == b"{");
    fs::write(&path, original)?;
    assert!(photos.let_go("Pending")?);
    gallery.forget("Pending").map_err(|_| "pending")?;
    assert_eq!(Unconfirmeds::open(path.clone()).len(), 2);
    let confirmed = photos.confirmed("Confirmed")?.unwrap();
    gallery
        .remember("Confirmed", confirmed.prints(), 2)
        .map_err(|_| "confirm")?;
    let mut current = "Confirmed";
    if rename {
        let id = gallery.id_of(current);
        gallery
            .remember_one_replacing("Changed", confirmed.prints(), 3, true, false)
            .map_err(|_| "rename")?;
        current = "Changed";
        assert!(gallery.id_of(current) == id && id.is_some());
    }
    if reuse {
        let prior = fs::read(&path)?;
        gallery
            .remember("Confirmed", confirmed.prints(), 4)
            .map_err(|_| "duplicate")?;
        assert!(gallery.forget(current).is_err());
        assert!(fs::read(&path)? == prior);
        // Reuse the original name with a different print. Forgetting this
        // second person must not take the original pending photograph.
        gallery
            .remember("Confirmed", vec![vec![-0.2; 128]], 4)
            .map_err(|_| "reuse")?;
        assert!(
            gallery
                .forget("Confirmed")
                .map_err(|_| "forget reuse")?
                .forgot
        );
        assert_eq!(Unconfirmeds::open(path.clone()).len(), 2);
    }
    assert!(gallery.forget(current).map_err(|_| "forget")?.forgot);
    assert!(Unconfirmeds::open(path).names() == ["Other"]);
    assert!(photos.names() == ["Other"]);
    Ok(())
}

#[test]
fn set_aside_only_and_ambiguous_identity() -> Result<(), Box<dyn std::error::Error>> {
    use pai_eyes::who::{People, SET_ASIDE, set_aside_count};
    use serde_json::json;
    use std::fs;
    let temp = tempfile::tempdir()?;
    let base = temp.path().canonicalize()?.join("var/lib");
    let live = base.join("pai-eyes/people.json");
    let old = base.join("lampos-eyes/people.json");
    for file in [&live, &old] {
        fs::create_dir_all(file.parent().unwrap())?;
        let records = json!({"version":1,"people":[
            {"name":"Ann","prints":[vec![0.2;128]],"added_unix_s":1},
            {"name":"Cy","prints":"new shape","added_unix_s":1},
            {"name":"Di","prints":"new shape","added_unix_s":1}]});
        fs::write(file, serde_json::to_vec(&records)?)?;
        People::open(file.clone()).map_err(|_| "opening")?;
        assert_eq!(set_aside_count(file), 2);
    }
    let mut people = People::open(live.clone()).map_err(|_| "live")?;
    assert!(people.forget("cy").map_err(|_| "aside")?.forgot);
    for file in [&live, &old] {
        assert_eq!(set_aside_count(file), 1);
        for entry in fs::read_dir(file.parent().unwrap().join(SET_ASIDE))? {
            assert!(!fs::read_to_string(entry?.path())?.contains("Cy"));
        }
    }
    let conflict = old.parent().unwrap().join(SET_ASIDE).join("conflict.json");
    let records = json!({"people":[{"name":"Di","id":"p-0000000000000001"}]});
    let data = serde_json::to_vec(&records)?;
    fs::write(&conflict, &data)?;
    assert!(people.forget("Di").is_err());
    assert!(fs::read(conflict)? == data);
    assert_eq!(set_aside_count(&live), 1);
    Ok(())
}
