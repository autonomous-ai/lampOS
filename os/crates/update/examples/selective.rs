//! Bench only. Reproduce the selective-forget gap on synthetic stores.
//! The test asserts reproduction of the gap, not a passing privacy gate.
fn main() {}

#[cfg(test)]
mod tests {
    use pai_update::{
        manifest::hex,
        migration::{people, transaction},
    };
    use ring::hmac;
    use serde_json::Value;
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
    fn reproduces_selective_forget_gap() -> Result<()> {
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
        transaction::commit(&root, 21525)?;
        assert!(snapshot == inspect(&base, "pai", &key)?);
        assert!(snapshot == inspect(&base, "lampos", &key)?);
        use pai_eyes::who::People;
        use pai_memory::{
            days::Days,
            store::{LocalTime, Options, Person},
        };
        let gallery = base.join("pai-eyes/people.json");
        let mut eyes = People::open(gallery.clone())
            .map_err(|_| "eyes open")?
            .with_stable_ids(true);
        let id = eyes.id_of("First").ok_or("missing seed")?;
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
        let removed = eyes.forget("First").map_err(|_| "eyes forget")?;
        assert!(removed.forgot && removed.unsearched == 0);
        assert_eq!(
            memory
                .forget_person(&person)
                .map_err(|_| "memory forget")?
                .0,
            1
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
                assert!(v == &after["scopes"][k]);
                controls += 1;
            }
        }
        assert_eq!(controls, 4);
        for (kind, obj, expected) in [
            ("before", before, 1),
            ("live", after, 0),
            ("backup", old, 1),
        ] {
            let account = &obj["scopes"][&target];
            let n = account["kept"].as_u64().unwrap_or(0);
            let f = account["prints"].as_u64().unwrap_or(0);
            println!("COUNT {kind} {n} {f}");
            assert_eq!((n, f), (expected, expected));
        }
        assert!(snapshot == backup);
        Ok(())
    }
}
