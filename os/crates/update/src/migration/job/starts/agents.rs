//! Offline agent matrix. Use real store moves and replay with simulated systemd.
use super::*;
use crate::migration::{
    fence::{Fence, tests::Manager},
    transaction,
};
use std::os::unix::fs::MetadataExt;

fn exercise(installed: &[&str], live: &[&str], busy: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    for dir in [
        "etc/systemd/system",
        "run/systemd/system",
        "var/lib/lampos-update",
    ] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    let base = root.join("var/lib");
    let engines = ["hermes", "openclaw", "claude", "codex"];
    let mut files = Vec::new();
    for engine in installed {
        let home = base.join(format!("lampos-{engine}"));
        fs::create_dir_all(home.join("bin")).unwrap();
        fs::write(home.join("bin/tool"), engine).unwrap();
        if live.contains(engine) {
            fs::create_dir(home.join("state")).unwrap();
            fs::write(home.join("state/task"), b"in progress").unwrap();
        }
        files.push((*engine, home.metadata().unwrap().ino()));
    }
    let gateway = |name: &str| format!("lamp-{name}-gateway.service");
    let units: BTreeSet<_> = installed
        .iter()
        .filter(|e| matches!(**e, "hermes" | "openclaw"))
        .map(|e| gateway(e))
        .collect();
    let mut pairs = std::collections::BTreeMap::new();
    if units.is_empty() {
        pairs.insert("lamp-control.service".into(), "pai-control.service".into());
    }
    for name in &units {
        pairs.insert(name.clone(), name.replacen("lamp-", "pai-", 1));
    }
    let fence = Fence::new(&root, 17, &pairs).unwrap();
    let mut manager = Manager::default();
    for engine in live {
        manager.start_unit(&gateway(engine)).unwrap();
    }
    let running = capture(&units, &mut manager).unwrap();
    assert_eq!(running.len(), live.len());
    if busy {
        // Keep the task file open while the gateway still reports a PID after stop.
        use std::io::Write;
        let mut task = fs::File::options()
            .write(true)
            .open(base.join("lampos-hermes/state/task"))
            .unwrap();
        manager.fault = 4;
        assert_eq!(
            fence.prepare(0, &mut manager).unwrap_err(),
            "product writer or trigger not stopped"
        );
        fence.armed().unwrap();
        assert!(!base.join("pai-hermes").exists());
        task.write_all(b"final checkpoint").unwrap();
        task.sync_all().unwrap();
        drop(task);
        manager.fault = 0;
    }
    fence.prepare(0, &mut manager).unwrap();
    fence.pin_graph("a".repeat(64)).unwrap();
    fence.finish(true, &mut manager).unwrap();
    for forward in [true, false] {
        if !forward {
            fence.rearm(&mut manager).unwrap();
            transaction::reverse::run(&root, 17, false, |_| Ok(())).unwrap();
            transaction::withdraw(&root, 17, Some(|| Ok(()))).unwrap();
            fence.release(&mut manager).unwrap();
        }
        // #11546: added units are queued starts; the test systemd takes
        // them only with a queue, as starts.rs's own tests give it.
        manager.queued = Some(Vec::new());
        start(&root, &units, &running, forward, &mut manager).unwrap();
        let (prefix, other) = if forward {
            ("pai", "lampos")
        } else {
            ("lampos", "pai")
        };
        for engine in engines {
            let home = base.join(format!("{prefix}-{engine}"));
            // #11523: forward leaves the old name as a link to the new home;
            // a return takes it away.
            let left = base.join(format!("{other}-{engine}"));
            assert!(
                !left.try_exists().unwrap()
                    || (forward
                        && left.symlink_metadata().unwrap().file_type().is_symlink()
                        && fs::canonicalize(&left).unwrap() == fs::canonicalize(&home).unwrap()),
                "{}",
                left.display()
            );
            assert_eq!(home.try_exists().unwrap(), installed.contains(&engine));
            if let Some((_, ino)) = files.iter().find(|(e, _)| *e == engine) {
                assert_eq!(home.metadata().unwrap().ino(), *ino);
                assert_eq!(fs::read_to_string(home.join("bin/tool")).unwrap(), engine);
                assert_eq!(
                    home.join("state").try_exists().unwrap(),
                    live.contains(&engine)
                );
                if live.contains(&engine) {
                    let task = home.join("state/task");
                    let want = if !forward {
                        "later"
                    } else if busy {
                        "final checkpoint"
                    } else {
                        "in progress"
                    };
                    assert_eq!(fs::read_to_string(&task).unwrap(), want);
                    if forward {
                        fs::write(task, b"later").unwrap();
                    }
                }
            }
        }
        for engine in ["hermes", "openclaw"] {
            let old = gateway(engine);
            let new = old.replacen("lamp-", "pai-", 1);
            let both = BTreeSet::from([old.clone(), new.clone()]);
            let found = capture(&both, &mut manager).unwrap();
            let expected = if live.contains(&engine) {
                BTreeSet::from([if forward { new } else { old }])
            } else {
                BTreeSet::new()
            };
            assert_eq!(found, expected);
        }
    }
}

#[test]
fn none() {
    exercise(&[], &[], false);
}
#[test]
fn hermes_only() {
    exercise(&["hermes"], &["hermes"], false);
}
#[test]
fn openclaw_only() {
    exercise(&["openclaw"], &["openclaw"], false);
}
#[test]
fn both() {
    exercise(&["hermes", "openclaw"], &["hermes", "openclaw"], false);
}
#[test]
fn openclaw_never_configured() {
    exercise(&["openclaw"], &[], false);
}
#[test]
fn claude_code_and_codex() {
    exercise(&["claude", "codex"], &[], false);
}
#[test]
fn busy_agent() {
    exercise(&["hermes"], &["hermes"], true);
}
