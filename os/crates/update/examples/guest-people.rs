//! S2/S4. Run as root in a fresh synthetic guest with the writers stopped.
//! Only this checker's state under /root is written. Never print a store error.
use pai_update::{
    manifest::{hex, sha256_hex},
    migration::people,
};
use ring::{
    hmac,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAIN: &str = "d86a6caf7df5ef1be1acd571d712d86485a83050";
const STATE: &str = "var/lib/lampos-update/state.json";
const RECEIPT: &str = "var/lib/lampos-update/rename-data.json";
const FENCE: &str = "etc/systemd/system/.lampos-rename-fence";
const BASELINE: &str = "root/s2-baseline";
const KEPT: &str = "root/s2-committed";

#[track_caller]
fn require(ok: bool) -> Result<()> {
    if !ok {
        return Err(format!("check failed at {}", std::panic::Location::caller().line()).into());
    }
    Ok(())
}

fn absent(path: &Path) -> Result<()> {
    require(fs::symlink_metadata(path).is_err_and(|e| e.kind() == io::ErrorKind::NotFound))
}

fn save(path: &Path, data: &[u8]) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(data)?;
    file.sync_all()?;
    fs::File::open(path.parent().ok_or("parent")?)?.sync_all()?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Baseline {
    key: [u8; 32],
    originals: [(u64, u64); 2],
    seal: String,
}

fn identity(base: &Path, prefix: &str) -> Result<[(u64, u64); 2]> {
    let dir = |name: &str| -> Result<_> {
        let m = base.join(format!("{prefix}-{name}")).symlink_metadata()?;
        require(m.is_dir())?;
        Ok((m.dev(), m.ino()))
    };
    Ok([dir("memory")?, dir("eyes")?])
}

fn inspect(base: &Path, prefix: &str, key: &[u8; 32]) -> Result<people::Proof> {
    let path = |name: &str| base.join(format!("{prefix}-{name}"));
    Ok(people::inspect(&path("memory"), &path("eyes"), key)?)
}

// Reproduce only the anonymous scope token for the shared rows.
fn shared(key: &[u8; 32]) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, key);
    let mut mac = hmac::Context::with_key(&key);
    for field in [b"scope".as_slice(), b"everyone"] {
        mac.update(&(field.len() as u64).to_be_bytes());
        mac.update(field);
    }
    hex(mac.sign().as_ref())
}

fn report(proof: &people::Proof, key: &[u8; 32]) -> Result<Vec<String>> {
    let value = serde_json::to_value(proof)?;
    let scopes = value["scopes"].as_object().ok_or("scopes")?;
    let shared = shared(key);
    require(scopes.contains_key(&shared))?;
    let mut rows = Vec::new();
    let mut linked = 0;
    let mut individual = 0;
    for (scope, row) in scopes {
        let n = row["kept"].as_u64().ok_or("count")?;
        let prints = row["prints"].as_u64().ok_or("prints")?;
        let digest = row["digest"].as_str().ok_or("digest")?;
        let kind = if scope == &shared {
            "shared"
        } else {
            individual += usize::from(n > 0);
            linked += usize::from(prints > 0);
            "person"
        };
        rows.push(format!("{kind} {n} {prints} {digest}"));
    }
    require(individual >= 2 && linked >= 2)?;
    let faces = value["faces"].as_str().ok_or("gallery")?;
    rows.push(format!("gallery 1 {linked} {faces}"));
    Ok(rows)
}

fn check(root: &Path, phase: &str) -> Result<Vec<String>> {
    let base = root.join("var/lib");
    let installed: Value = serde_json::from_slice(&fs::read(root.join(STATE))?)?;
    let build = &installed["installed"];
    if phase == "before" {
        require(build["sequence"] == 21233)?;
    } else if phase != "copied" {
        require(build["sequence"] == 21525 && build["commit"] == MAIN)?;
    }
    let baseline = root.join(BASELINE);
    let kept = root.join(KEPT);
    let receipt = root.join(RECEIPT);
    let fence = root.join(FENCE);
    if phase == "before" {
        absent(&receipt)?;
        absent(&fence)?;
        absent(&kept)?;
        for dir in ["pai-memory", "pai-eyes"] {
            absent(&base.join(dir))?;
        }
        let mut key = [0; 32];
        SystemRandom::new().fill(&mut key).map_err(|_| "random")?;
        require(base.join("lampos-setup/done").is_file())?;
        let originals = identity(&base, "lampos")?;
        let before = inspect(&base, "lampos", &key)?;
        let rows = report(&before, &key)?;
        let seal = sha256_hex(&serde_json::to_vec(&before)?);
        save(
            &baseline,
            &serde_json::to_vec(&Baseline {
                key,
                originals,
                seal,
            })?,
        )?;
        return Ok(rows);
    }
    let state: Baseline = serde_json::from_slice(&fs::read(baseline)?)?;
    if phase == "reset" {
        require(fs::read_to_string(kept)? == state.seal)?;
        absent(&receipt)?;
        absent(&fence)?;
        for path in [
            "lampos-memory",
            "lampos-eyes",
            "pai-eyes/people.json",
            "pai-eyes/people.json.new",
            "pai-eyes/people.json.repair.new",
            "pai-eyes/people.json.from-photos",
            "pai-eyes/people.json.from-photos.new",
            "pai-setup/reset.json",
            "pai-setup/done",
            "lampos-setup/done",
            "lampos-update/.rename-data.json.lamp-update",
        ] {
            absent(&base.join(path))?;
        }
        for entry in fs::read_dir(&base)? {
            require(
                !entry?
                    .file_name()
                    .as_encoded_bytes()
                    .starts_with(b".pai-rename"),
            )?;
        }
        for prefix in ["lampos", "pai"] {
            require(inspect(&base, prefix, &state.key)? == people::Proof::default())?;
        }
        require(fs::read_dir(base.join("pai-memory"))?.next().is_none())?;
        return Ok(vec![
            "live 0 0".into(),
            "backup 0 0".into(),
            "withdrawn 0 0".into(),
        ]);
    }
    let journal: Value = serde_json::from_slice(&fs::read(&receipt)?)?;
    require(journal["version"] == 1 && journal["sequence"] == 21525)?;
    require(base.join("pai-setup/done").is_file())?;
    if phase == "copied" {
        require(journal["phase"] == "Verified" && fence.is_file())?;
    } else {
        require(phase == "kept" && journal["phase"] == "Committed")?;
        absent(&fence)?;
    }
    require(identity(&base, "lampos")? == state.originals)?;
    for (old, new) in state.originals.into_iter().zip(identity(&base, "pai")?) {
        require(old != new)?;
    }
    let old = inspect(&base, "lampos", &state.key)?;
    let live = inspect(&base, "pai", &state.key)?;
    require(old == live && sha256_hex(&serde_json::to_vec(&old)?) == state.seal)?;
    let mut rows = vec![];
    for (label, proof) in [("live", &live), ("backup", &old)] {
        for row in report(proof, &state.key)? {
            rows.push(format!("{label} {row}"));
        }
    }
    if phase == "kept" {
        save(&kept, state.seal.as_bytes())?;
    }
    Ok(rows)
}

fn main() {
    let phase = std::env::args().nth(1).unwrap_or_default();
    if fs::read_to_string("/proc/sys/kernel/hostname").is_ok_and(|s| s.trim() == "m3-trusted-test")
        && let Ok(rows) = check(Path::new("/"), &phase)
    {
        for row in rows {
            println!("COUNT {phase} {row}");
        }
    } else {
        std::process::exit(1);
    }
}

#[test]
fn requires_kept_data_and_both_erasures() -> Result<()> {
    use pai_update::migration::transaction;
    use rusqlite::Connection;
    use serde_json::json;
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
    let install = |sequence: u64, commit: &str| {
        fs::write(
            root.join(STATE),
            json!({"installed":{"sequence":sequence,"commit":commit}}).to_string(),
        )
    };
    install(21233, "prior")?;
    let before = check(&root, "before")?;
    assert_eq!(before.len(), 6);
    transaction::prepare(&root, 21525, 0)?;
    install(21525, MAIN)?;
    assert!(check(&root, "kept").is_err());
    assert!(check(&root, "reset").is_err());
    transaction::commit(&root, 21525)?;
    install(21436, MAIN)?;
    assert!(check(&root, "kept").is_err());
    install(21525, "wrong")?;
    assert!(check(&root, "kept").is_err());
    install(21525, MAIN)?;
    let gallery = base.join("pai-eyes/people.json");
    let bytes = fs::read(&gallery)?;
    fs::write(&gallery, [bytes.as_slice(), b" "].concat())?;
    assert!(check(&root, "kept").is_err());
    fs::write(&gallery, bytes)?;
    let rows = check(&root, "kept")?;
    for (label, part) in ["live", "backup"].into_iter().zip(rows.chunks_exact(6)) {
        for (row, original) in part.iter().zip(&before) {
            assert!(row == &format!("{label} {original}"));
        }
    }
    // Simulate incomplete outcomes to exercise the observer. Only a real
    // installed reset on the disposable guest is evidence for S4.
    fs::remove_file(root.join(RECEIPT))?;
    for f in [
        "lampos-setup/done",
        "pai-setup/done",
        "pai-eyes/people.json",
    ] {
        fs::remove_file(base.join(f))?;
    }
    assert!(check(&root, "reset").is_err());
    for dir in ["lampos-memory", "lampos-eyes"] {
        fs::remove_dir_all(base.join(dir))?;
    }
    assert!(check(&root, "reset").is_err());
    fs::remove_file(base.join("pai-memory/memory-days.sqlite3"))?;
    let withdrawn = base.join(".pai-rename-withdrawn-left");
    fs::create_dir(&withdrawn)?;
    assert!(check(&root, "reset").is_err());
    fs::remove_dir(withdrawn)?;
    assert!(check(&root, "reset").is_err());
    fs::remove_dir_all(base.join(".pai-rename-21525"))?;
    assert_eq!(check(&root, "reset")?.len(), 3);
    Ok(())
}
