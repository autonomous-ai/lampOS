use super::{hex, people};
use pai_eyes::who::People;
use pai_memory::{
    days::Days,
    store::{LocalTime, Options, Person},
};
use ring::hmac;
use serde_json::json;
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
pub(super) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const IDS: [&str; 2] = ["p-0000000000010792", "p-0000000000010793"];

fn memory(base: &Path, prefix: &str, now: u64) -> Result<Days> {
    Days::open(
        Options {
            dir: base.join(format!("{prefix}-memory")),
            keep_days: 30,
            local: LocalTime::Offset(0),
        },
        now,
    )
    .map_err(|_| "memory open".into())
}

pub(super) fn act(base: &Path, action: &str) -> Result<()> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
    let person = |i: usize| Person::new(IDS[i]).ok_or("invalid scope");
    match action {
        "seed-eyes" => {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(base.join("lampos-eyes/people.json"))?;
            // Exactly representable f32 prints survive the gallery writer's round trip.
            let faces: Vec<_> = IDS
                .iter()
                .zip([("First", 0.25_f32), ("Second", 0.5_f32)])
                .map(|(id, (name, print))| {
                    json!({
                        "id":id, "name":name, "prints":[vec![print;128]], "added_unix_s":42
                    })
                })
                .collect();
            file.write_all(&serde_json::to_vec(&json!({"version":1,"people":faces}))?)?;
            file.sync_all()?;
        }
        "seed-memory" | "write" => {
            let seed = action == "seed-memory";
            let mut days = memory(base, if seed { "lampos" } else { "pai" }, now)?;
            for i in (if seed { 0 } else { 1 })..2 {
                let mut opaque = [0; 24];
                fs::File::open("/dev/urandom")?.read_exact(&mut opaque)?;
                days.remember(&person(i)?, now, &hex(&opaque))
                    .map_err(|_| "write")?;
            }
        }
        "forget-eyes" => {
            let mut eyes = People::open(base.join("pai-eyes/people.json"))
                .map_err(|_| "eyes")?
                .with_stable_ids(true);
            if eyes.id_of("First").as_deref() != Some(IDS[0]) {
                return Err("wrong fixture".into());
            }
            let result = eyes.forget("First").map_err(|_| "eyes forget")?;
            if !result.forgot || result.unsearched != 0 {
                return Err("incomplete".into());
            }
        }
        "forget-memory" => {
            if memory(base, "pai", now)?
                .forget_person(&person(0)?)
                .map_err(|_| "memory forget")?
                .0
                != 1
            {
                return Err("incomplete".into());
            }
        }
        _ => return Err("bad action".into()),
    }
    Ok(())
}

pub(super) fn identity(base: &Path, prefix: &str, part: &str) -> Result<u64> {
    use std::os::unix::fs::MetadataExt;
    let other = match prefix {
        "lampos" => "pai",
        "pai" => "lampos",
        _ => return Err("bad side".into()),
    };
    if !matches!(fs::symlink_metadata(base.join(format!("{other}-{part}"))),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound)
    {
        return Err("second store name".into());
    }
    let meta = fs::symlink_metadata(base.join(format!("{prefix}-{part}")))?;
    if !meta.is_dir() {
        return Err("missing store".into());
    }
    Ok(meta.ino())
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Capture {
    side: String,
    roots: String,
    rows: [(u64, u64, Option<String>); 2],
}

pub(super) fn verify(stages: &[Capture]) -> Result<()> {
    let [before, live, forgot, written, returned] = stages else {
        return Err("missing stage".into());
    };
    let digest = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    for (stage, side) in stages.iter().zip(["lampos", "pai", "pai", "pai", "lampos"]) {
        if stage.side != side
            || stage.roots != before.roots
            || !digest(&stage.roots)
            || stage
                .rows
                .iter()
                .any(|(_, _, d)| d.as_deref().is_some_and(|s| !digest(s)))
        {
            return Err("changed root or invalid capture".into());
        }
    }
    if before
        .rows
        .iter()
        .any(|(m, f, d)| (*m, *f) != (1, 1) || d.is_none())
        || before.rows[0].2 == before.rows[1].2
        || before.rows != live.rows
        || forgot.rows[0].0 != 0
        || forgot.rows[0].1 != 0
        || forgot.rows[0].2.is_none()
        || forgot.rows[0].2 == live.rows[0].2
        || forgot.rows[1] != live.rows[1]
        || written.rows[0] != forgot.rows[0]
        || written.rows[1].0 != 2
        || written.rows[1].1 != 1
        || written.rows[1].2.is_none()
        || written.rows[1].2 == forgot.rows[1].2
        || returned.rows != written.rows
    {
        return Err("people mismatch".into());
    }
    Ok(())
}

pub(super) fn snapshot(base: &Path, prefix: &str, key: &[u8; 32]) -> Result<Capture> {
    let roots = [
        identity(base, prefix, "memory")?,
        identity(base, prefix, "eyes")?,
    ];
    let dir = |part: &str| base.join(format!("{prefix}-{part}"));
    for part in ["memory/memory-days.sqlite3", "eyes/people.json"] {
        if !fs::symlink_metadata(dir(part))?.is_file() {
            return Err("missing fixture".into());
        }
    }
    let proof = serde_json::to_value(people::inspect(&dir("memory"), &dir("eyes"), key)?)?;
    let key = hmac::Key::new(hmac::HMAC_SHA256, key);
    let mut rows = Vec::new();
    for id in IDS {
        let mut mac = hmac::Context::with_key(&key);
        for field in [b"scope".as_slice(), id.as_bytes()] {
            mac.update(&(field.len() as u64).to_be_bytes());
            mac.update(field);
        }
        let row = &proof["scopes"][hex(mac.sign().as_ref())];
        if row["kept"] == 0 {
            // A forget keeps the generation and a service-record tombstone.
            // Check both explicitly rather than accepting any two related rows.
            if row["related"] != 2
                || [
                    "inactive",
                    "exchanges",
                    "observations",
                    "legacy_kept",
                    "legacy_exchanges",
                    "tier_records",
                    "tier_facts",
                ]
                .iter()
                .any(|field| row[*field] != 0)
            {
                return Err("unexpected remaining content".into());
            }
            let db = rusqlite::Connection::open_with_flags(
                dir("memory/memory-days.sqlite3"),
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                    | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
            )?;
            let markers:bool=db.query_row("SELECT (SELECT count(*) FROM people WHERE person=?1)=1 AND (SELECT count(*) FROM service_records_forgot WHERE person=?1)=1",[id],|r|r.get(0))?;
            if !markers {
                return Err("missing forget markers".into());
            }
        }
        rows.push(json!([row["kept"], row["prints"], row["digest"]]));
    }
    let mut mac = hmac::Context::with_key(&key);
    mac.update(b"guest-move-roots");
    for inode in roots {
        mac.update(&inode.to_be_bytes());
    }
    Ok(Capture {
        side: prefix.into(),
        roots: hex(mac.sign().as_ref()),
        rows: serde_json::from_value(json!(rows))?,
    })
}

#[test]
fn two_scopes_one_deleted_one_extended() -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let temp = tempfile::tempdir()?;
    let base = temp.path().canonicalize()?.join("var/lib");
    for name in ["lampos-memory", "lampos-eyes"] {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(base.join(name))?;
    }
    act(&base, "seed-memory")?;
    act(&base, "seed-eyes")?;
    assert!(act(&base, "seed-eyes").is_err());
    let get = |prefix| snapshot(&base, prefix, &[7; 32]);
    let before = get("lampos")?;
    let transfer = |from: &str, to: &str| -> Result<()> {
        for part in ["memory", "eyes"] {
            fs::rename(
                base.join(format!("{from}-{part}")),
                base.join(format!("{to}-{part}")),
            )?;
        }
        Ok(())
    };
    transfer("lampos", "pai")?;
    let live = get("pai")?;
    fs::create_dir(base.join("lampos-memory"))?;
    assert!(get("pai").is_err());
    fs::remove_dir(base.join("lampos-memory"))?;
    std::os::unix::fs::symlink("missing", base.join("lampos-eyes"))?;
    assert!(get("pai").is_err());
    fs::remove_file(base.join("lampos-eyes"))?;
    act(&base, "forget-memory")?;
    act(&base, "forget-eyes")?;
    let forgot = get("pai")?;
    act(&base, "write")?;
    let written = get("pai")?;
    transfer("pai", "lampos")?;
    let mut stages = [before, live, forgot, written, get("lampos")?];

    verify(&stages)?;
    stages[4].rows[0] = stages[0].rows[0].clone();
    assert!(verify(&stages).is_err());
    stages[4].rows = stages[2].rows.clone();
    assert!(verify(&stages).is_err());
    stages[4] = get("lampos")?;
    stages[3].roots = "0".repeat(64);
    assert!(verify(&stages).is_err());
    Ok(())
}
