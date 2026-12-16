//! Disposable bench only. Build pai-setup in the same profile first.
use super::*;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{os::unix::fs::PermissionsExt, process::Command};

fn seed(root: &Path, tokens: &[String]) {
    let mut words = tokens.iter();
    let base = root.join(BASE);
    for dir in [
        "lampos-memory",
        "lampos-eyes",
        "lampos-update",
        "lampos-setup",
        "pai-setup",
    ] {
        fs::create_dir_all(base.join(dir)).unwrap();
    }
    fs::write(base.join("lampos-setup/done"), b"done").unwrap();
    let db = Connection::open(base.join("lampos-memory/memory-days.sqlite3")).unwrap();
    db.execute_batch(include_str!("../../../memory/src/days.sql"))
        .unwrap();
    let mut faces = vec![];
    for (n, id, name) in [
        (2, "p-0123456789abcdef", "Alpha"),
        (3, "p-fedcba9876543210", "Beta"),
    ] {
        db.execute(
            "INSERT INTO people(person,next_id) VALUES(?,?)",
            rusqlite::params![id, n + 1],
        )
        .unwrap();
        for i in 1..=n {
            db.execute(
                "INSERT INTO entries(person,id,kind,at_unix_ms,day,text,used_unix_ms)
                        VALUES(?,?,'kept',0,'1970-01-01',?,0)",
                rusqlite::params![id, i, words.next().unwrap()],
            )
            .unwrap();
        }
        let mut print = vec![0.0; 128];
        print[n as usize] = 1.0;
        faces.push(json!({"id":id,"name":name,"prints":[print],"added_unix_s":42}));
    }
    fs::write(
        base.join("lampos-eyes/people.json"),
        serde_json::to_vec(&json!({"version":1,"people":faces})).unwrap(),
    )
    .unwrap();
}

fn reset_fixture(root: &Path, tokens: &[String]) {
    let mut plan: Value = serde_json::from_str(include_str!(
        "../../../setup/fixtures/reset-plan-product.json"
    ))
    .unwrap();
    let under = |p: &Value| json!(root.join(p.as_str().unwrap().strip_prefix('/').unwrap()));
    for field in ["marker", "journal"] {
        plan[field] = under(&plan[field]);
    }
    for path in plan["wipe"].as_array_mut().unwrap() {
        *path = under(path);
    }
    plan["stop"] = json!(["/bin/sh", "-c", "exit 0"]);
    plan["reboot"] = plan["stop"].clone();
    plan["detach"] = json!([]);
    let path = root.join("plan.json");
    fs::write(&path, serde_json::to_vec(&plan).unwrap()).unwrap();
    let exe = std::env::current_exe().unwrap();
    let setup = exe.parent().unwrap().parent().unwrap().join("pai-setup");
    let updater = root.join("opt/lampOS/update/current/lamp-update");
    fs::create_dir_all(updater.parent().unwrap()).unwrap();
    fs::write(&updater, r#"#!/bin/sh
set -eu
test "$#" = 1 && test "$1" = retire-rename || exit 64
exec "$PROOF_TEST_BINARY" --ignored --exact migration::transaction::retire::people_reset::retire_fixture
"#).unwrap();
    fs::set_permissions(updater, fs::Permissions::from_mode(0o700)).unwrap();
    let result = Command::new(setup)
        .args(["reset-now", "--enable", "--plan"])
        .arg(path)
        .env("PAI_SETUP_RESET_ROOT", root)
        .env("PROOF_TEST_BINARY", exe)
        .output()
        .unwrap();
    clean(&result.stdout, tokens);
    clean(&result.stderr, tokens);
    assert!(result.status.success());
    assert!(root.join("retired").exists());
}

// The installed CLI fixes the root at /. This adapter runs its private
// implementation under the test root without changing the production CLI.
#[test]
#[ignore = "only invoked by the isolated setup child"]
fn retire_fixture() {
    let Some(path) = std::env::var_os("PAI_SETUP_RESET_ROOT") else {
        return;
    };
    let root = PathBuf::from(path).canonicalize().unwrap();
    assert!(root.join("plan.json").is_file());
    assert_eq!(
        root.parent().unwrap(),
        std::env::temp_dir().canonicalize().unwrap()
    );
    assert_eq!(
        std::env::current_exe().unwrap(),
        PathBuf::from(std::env::var_os("PROOF_TEST_BINARY").unwrap())
    );
    run(&root, || Ok(())).unwrap();
    fs::write(root.join("retired"), b"").unwrap();
}

#[test]
#[ignore = "requires the separately built pai-setup binary"]
fn two_people() {
    // Generate unique text in memory. Never put it in argv, environment or files outside the stores.
    use std::io::Write;
    use std::process::Stdio;
    let tokens: Vec<_> = (0..5)
        .map(|_| {
            let mut bytes = [0; 32];
            SystemRandom::new().fill(&mut bytes).unwrap();
            crate::manifest::hex(&bytes)
        })
        .collect();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "migration::transaction::retire::people_reset::capture",
            "--nocapture",
        ])
        .env("PAI_PROOF_CHILD", "yes")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(tokens.join("\n").as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    clean(&output.stdout, &tokens);
    clean(&output.stderr, &tokens);
    assert!(output.status.success());
    let text = std::str::from_utf8(&output.stdout).unwrap();
    let rows: Vec<_> = text.lines().filter(|l| l.starts_with("COUNT ")).collect();
    assert_eq!(rows.len(), 10);
    for row in rows {
        assert!(row[6..].bytes().all(|b| b.is_ascii_hexdigit() || b == b' '));
        println!("{row}");
    }
    println!("COUNT 5 0");
}

fn clean(data: &[u8], tokens: &[String]) {
    for token in tokens {
        for part in token.as_bytes().chunks_exact(16) {
            assert!(!data.windows(part.len()).any(|window| window == part));
        }
    }
}

#[test]
#[ignore = "invoked through the output checker"]
fn capture() {
    if std::env::var("PAI_PROOF_CHILD").as_deref() != Ok("yes") {
        return;
    }
    let tokens: Vec<String> = std::io::stdin().lines().map(|x| x.unwrap()).collect();
    assert_eq!(tokens.len(), 5);
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    seed(&root, &tokens);
    let mut secret = [0; 32];
    SystemRandom::new().fill(&mut secret).unwrap();
    let scan = |old| people_at(&root, old, &secret).unwrap();
    let identities = |prefix: &str| {
        ["memory", "eyes"].map(|dir| {
            id(&root.join(BASE).join(format!("{prefix}-{dir}")))
                .unwrap()
                .unwrap()
        })
    };
    let originals = identities("lampos");
    let before = scan(true);
    assert!(scan(false) == people::Proof::default());
    prepare(&root, 17, 0).unwrap();
    clean(&fs::read(journal_path(&root)).unwrap(), &tokens);
    put_back(&root, 17).unwrap();
    clean(&fs::read(journal_path(&root)).unwrap(), &tokens);
    prepare(&root, 18, 0).unwrap();
    clean(&fs::read(journal_path(&root)).unwrap(), &tokens);
    commit(&root, 18).unwrap();
    clean(&fs::read(journal_path(&root)).unwrap(), &tokens);
    assert_eq!(originals, identities("lampos"));
    for (old, new) in originals.into_iter().zip(identities("pai")) {
        assert_ne!(old, new);
    }
    let backup = scan(true);
    let live = scan(false);
    assert!(before == backup && before == live);
    assert!(!stages(&root, Some(18)).unwrap().is_empty());
    reset_fixture(&root, &tokens);
    for old in [true, false] {
        assert!(scan(old) == people::Proof::default());
    }
    let base = root.join(BASE);
    for gone in [
        "lampos-memory",
        "lampos-eyes",
        "pai-eyes/people.json",
        "pai-setup/done",
        "lampos-setup/done",
        "pai-setup/reset.json",
    ] {
        assert!(!base.join(gone).try_exists().unwrap());
    }
    assert_eq!(fs::read_dir(base.join("pai-memory")).unwrap().count(), 0);
    assert!(stages(&root, None).unwrap().is_empty() && !journal_path(&root).exists());
    assert!(put_back(&root, 18).is_err());
    for proof in [before, live, backup] {
        let data = serde_json::to_value(proof).unwrap();
        let mut rows: Vec<_> = data["scopes"].as_object().unwrap().values().collect();
        rows.sort_by_key(|r| r["kept"].as_u64().unwrap());
        assert!(rows.len() == 2 && rows[0]["kept"] == 2 && rows[1]["kept"] == 3);
        for row in rows {
            assert!(row["prints"] == 1);
            println!(
                "COUNT {} 1 {}",
                row["kept"],
                row["digest"].as_str().unwrap()
            );
        }
        println!("COUNT 1 2 {}", data["faces"].as_str().unwrap());
    }
    println!("COUNT 0 0 0 0 0");
}
