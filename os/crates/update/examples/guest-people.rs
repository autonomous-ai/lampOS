//! Disposable ARM64 guests only. No migration or update entry points here.
use pai_eyes::who::People;
use pai_memory::{
    days::Days,
    store::{LocalTime, Options, Person},
};
use pai_update::{manifest::hex, migration::people};
use ring::hmac;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    process::{Command, ExitCode},
    time::{SystemTime, UNIX_EPOCH},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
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

fn act(base: &Path, action: &str) -> Result<()> {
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

fn snapshot(base: &Path, prefix: &str, key: &[u8; 32]) -> Result<Value> {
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
        rows.push(if row.is_null() {
            json!([0, 0, null])
        } else {
            json!([row["kept"], row["prints"], row["digest"]])
        });
    }
    Ok(json!(rows))
}

fn isolated(host: &str, interfaces: &[String], receipt: bool) -> bool {
    matches!(host, "m3-trusted-test" | "lamp-f3a7") && interfaces == ["lo"] && receipt
}

fn run() -> Result<()> {
    if !cfg!(all(target_os = "linux", target_arch = "aarch64"))
        || !isolated(
            fs::read_to_string("/proc/sys/kernel/hostname")?.trim(),
            &fs::read_dir("/sys/class/net")?
                .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
                .collect::<std::io::Result<Vec<_>>>()?,
            fs::symlink_metadata("/opt/pai-bench/receipt.json")
                .is_ok_and(|m| m.is_file() && m.len() > 0),
        )
        || fs::read_to_string("/run/pai-guest-rollback")?.trim() != "synthetic stores only"
        || !Command::new("systemd-detect-virt")
            .args(["--vm", "--quiet"])
            .status()?
            .success()
    {
        return Err("guest required".into());
    }
    let base = Path::new("/var/lib");
    let action = std::env::args().nth(1).ok_or("action")?;
    if matches!(action.as_str(), "lampos" | "pai") {
        let mut key = [0; 32];
        std::io::stdin().read_exact(&mut key)?;
        writeln!(std::io::stdout(), "{}", snapshot(base, &action, &key)?)?;
        return Ok(());
    }
    let prefix = if action.starts_with("seed-") {
        "lampos"
    } else {
        "pai"
    };
    let part = if action.ends_with("-eyes") {
        "eyes"
    } else {
        "memory"
    };
    let dir = base.join(format!("{prefix}-{part}"));
    let meta = fs::symlink_metadata(&dir)?;
    use std::os::unix::fs::MetadataExt;
    let uid = String::from_utf8(Command::new("id").arg("-u").output()?.stdout)?;
    if !meta.is_dir() || uid.trim() == "0" || uid.trim().parse::<u32>()? != meta.uid() {
        return Err("run as the store owner".into());
    }
    act(base, &action)
}
fn main() -> ExitCode {
    if run().is_ok() {
        ExitCode::SUCCESS
    } else {
        eprintln!("guest fixture refused or incomplete");
        ExitCode::FAILURE
    }
}

#[test]
fn two_scopes_one_deleted_one_extended() -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let temp = tempfile::tempdir()?;
    let base = temp.path().canonicalize()?.join("var/lib");
    for name in ["lampos-memory", "lampos-eyes", "pai-memory", "pai-eyes"] {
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
    for file in ["memory/memory-days.sqlite3", "eyes/people.json"] {
        fs::copy(
            base.join(format!("lampos-{file}")),
            base.join(format!("pai-{file}")),
        )?;
    }
    assert_eq!(before, get("pai")?);
    for row in [0, 1] {
        assert_eq!(before[row][0], 1);
        assert_eq!(before[row][1], 1);
    }
    act(&base, "forget-memory")?;
    act(&base, "forget-eyes")?;
    let after = get("pai")?;
    assert_eq!(after, get("lampos")?);
    assert_eq!(after[0][0], 0);
    assert_eq!(after[0][1], 0);
    assert_eq!(after[1], before[1]);
    act(&base, "write")?;
    let live = get("pai")?;
    assert_eq!(live[0], after[0]);
    assert_eq!(live[1][0], 2);
    assert_eq!(live[1][1], 1);
    assert_ne!(live[1][2], before[1][2]);
    assert_eq!(after, get("lampos")?);
    Ok(())
}

#[test]
fn synthetic_identity_requires_a_receipt_and_only_loopback() {
    for host in ["lamp-f3a7", "m3-trusted-test"] {
        assert!(isolated(host, &["lo".into()], true));
        assert!(!isolated(host, &["lo".into(), "eth0".into()], true));
        assert!(!isolated(host, &["lo".into()], false));
    }
    assert!(!isolated("other", &["lo".into()], true));
}
