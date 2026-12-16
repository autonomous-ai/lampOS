//! Test-only process interruptions on Quiet's single-tree fixture. Each row
//! gets its own filesystem. No host updater, guest credentials or live stores.
use super::*;
use crate::manifest::hex;
use std::os::unix::fs::symlink;
#[path = "../../examples/guest/move_people.rs"]
mod fixture;

const SEQ: u64 = 17;
const KEY: [u8; 32] = [7; 32];
const LINKS: [&str; 2] = ["one", "two"];

fn image() -> fixture::Result<(tempfile::TempDir, PathBuf)> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let base = root.join(BASE);
    for name in [
        "lampos-update",
        "lampos-memory",
        "lampos-eyes",
        "lampos-hermes/bin",
        "lampOS/voice/mute",
        "pai",
    ] {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(base.join(name))?;
    }
    fixture::act(&base, "seed-memory")?;
    fixture::act(&base, "seed-eyes")?;
    fs::write(base.join("lampOS/voice/mute/record.json"), b"choice")?;
    fs::write(base.join("lampos-hermes/pkg"), b"tool")?;
    for link in LINKS {
        symlink(
            "/var/lib/lampos-hermes/pkg",
            base.join("lampos-hermes/bin").join(link),
        )?;
    }
    Ok((temp, root))
}

// A rename returning is also the point before the destination sync. Its
// completion precedes the source sync. Test both, even for a shared parent.
fn points(plan: &str) -> Vec<(&str, usize)> {
    let mut rows = vec![(plan, 1)];
    for name in [
        "before-rename",
        "renamed",
        "destination-synced",
        "source-synced",
        "moved",
    ] {
        rows.extend((1..=4).map(|n| (name, n)));
    }
    for name in [
        "link-created",
        "link-before-rename",
        "link-after-rename",
        "link-synced",
    ] {
        rows.extend((1..=LINKS.len()).map(|n| (name, n)));
    }
    rows
}

fn stop(point: &str, mut n: usize) -> impl FnMut(&str) -> Result<(), String> {
    move |event| {
        if event == point {
            n -= 1;
            if n == 0 {
                return Err("fixture cut".into());
            }
        }
        Ok(())
    }
}

fn check_layout(root: &Path) -> Result<(), String> {
    let j = Journal::load(root, SEQ)?;
    assert_eq!(j.items.len(), 4);
    for item in j.items {
        let old = id(&root.join(&item.old))?;
        let new = id(&root.join(&item.new))?;
        assert!(matches!((old, new), (Some(x), None) | (None, Some(x)) if x == item.original));
    }
    Ok(())
}

fn returned(root: &Path) -> fixture::Result<fixture::Capture> {
    let base = root.join(BASE);
    check_layout(root)?;
    for link in LINKS {
        assert_eq!(
            fs::read_link(base.join("lampos-hermes/bin").join(link))?,
            Path::new("/var/lib/lampos-hermes/pkg")
        );
    }
    let journal = Journal::load(root, SEQ)?;
    assert!(journal.phase == Phase::Reversed);
    moves::verify(root, &journal, false)?;
    fixture::snapshot(&base, "lampos", &KEY)
}

#[test]
fn forward_interruptions_preserve_both_people() -> fixture::Result<()> {
    let mut rows = points("planned");
    rows.extend([("verified", 1), ("graph", 1), ("reversing", 1)]);
    forward_cases(rows)
}

fn forward_cases(rows: Vec<(&str, usize)>) -> fixture::Result<()> {
    for (point, n) in rows {
        eprintln!("forward {point} #{n}");
        let (_temp, root) = image()?;
        let before = fixture::snapshot(&root.join(BASE), "lampos", &KEY)?;
        match point {
            "verified" => prepare(&root, SEQ, 0)?,
            "graph" => {
                prepare(&root, SEQ, 0)?;
                pin_graph(&root, SEQ, "graph".into())?;
            }
            "reversing" => {
                prepare(&root, SEQ, 0)?;
                let result = moves::undo(
                    &root,
                    Journal::load(&root, SEQ)?,
                    None::<fn() -> Result<(), String>>,
                    &mut stop("return-plan", 1),
                );
                assert_eq!(result.unwrap_err(), "fixture cut");
            }
            _ => {
                let result = moves::start(&root, SEQ, 0, &mut stop(point, n));
                assert_eq!(result.unwrap_err(), "fixture cut");
            }
        }
        check_layout(&root)?;
        put_back(&root, SEQ)?;
        put_back(&root, SEQ)?;
        assert_eq!(
            serde_json::to_value(before)?,
            serde_json::to_value(returned(&root)?)?
        );
    }
    Ok(())
}

#[test]
fn committed_return_interruptions_preserve_forget_and_new_write() -> fixture::Result<()> {
    let mut rows = points("return-plan");
    rows.extend([("committed", 1), ("restoring", 1), ("reversed", 1)]);
    return_cases(rows)
}

fn return_cases(rows: Vec<(&str, usize)>) -> fixture::Result<()> {
    for (point, n) in rows {
        eprintln!("return {point} #{n}");
        let (_temp, root) = image()?;
        let base = root.join(BASE);
        let snap = |side| fixture::snapshot(&base, side, &KEY);
        let before = snap("lampos")?;
        prepare(&root, SEQ, 0)?;
        pin_graph(&root, SEQ, "graph".into())?;
        commit(&root, SEQ)?;
        let live = snap("pai")?;
        fixture::act(&base, "forget-memory")?;
        fixture::act(&base, "forget-eyes")?;
        let forgot = snap("pai")?;
        fixture::act(&base, "write")?;
        let written = snap("pai")?;
        if point != "committed" {
            reverse::run(&root, SEQ, false, |_| Ok(()))?;
            match point {
                "restoring" => (),
                "reversed" => withdraw(&root, SEQ, Some(|| Ok(())))?,
                _ => {
                    let result = moves::undo(
                        &root,
                        Journal::load(&root, SEQ)?,
                        Some(|| Ok(())),
                        &mut stop(point, n),
                    );
                    assert_eq!(result.unwrap_err(), "fixture cut");
                }
            }
        }
        check_layout(&root)?;
        if point != "reversed" {
            reverse::run(&root, SEQ, false, |_| Ok(()))?;
            authorize_restore(&root, SEQ, false)?;
            withdraw(&root, SEQ, Some(|| Ok(())))?;
        }
        withdraw(&root, SEQ, Some(|| panic!("repeated restore")))?;
        fixture::verify(&[before, live, forgot, written, returned(&root)?])?;
        retire::withdrawn(&root, SEQ)?;
        retire::withdrawn(&root, SEQ)?;
        assert!(Journal::load(&root, SEQ)?.retired());
    }
    Ok(())
}

// The observer is local to the test thread and disarms before recovery.
// Distinguish all three Verified writes and the stripped Reversed receipt.
thread_local! {
    static CUT: std::cell::Cell<Option<(&'static str, bool)>> = const { std::cell::Cell::new(None) };
}

pub(super) fn decision(j: &Journal, after: bool) -> Result<(), String> {
    let name = match j.phase {
        Phase::Moving => "moving",
        Phase::Verified if j.accounts.is_some() => "accounts",
        Phase::Verified if j.graph.is_some() => "graph",
        Phase::Verified => "verified",
        Phase::Committed => "committed",
        Phase::Restoring => "restoring",
        Phase::Withdrawing => "withdrawing",
        Phase::Reversing => "reversing",
        Phase::Reversed if j.retired() => "retired",
        Phase::Reversed => "reversed",
        _ => return Ok(()),
    };
    if CUT.get() == Some((name, after)) {
        CUT.set(None);
        return Err("journal cut".into());
    }
    Ok(())
}

fn through_decisions(root: &Path, failed: bool) -> Result<(), String> {
    prepare(root, SEQ, 0)?;
    pin_graph(root, SEQ, "a".repeat(64))?;
    accounts(root, SEQ, true, true)?;
    if failed {
        return put_back(root, SEQ);
    }
    commit(root, SEQ)?;
    reverse::run(root, SEQ, true, |_| Ok(()))?;
    authorize_restore(root, SEQ, true)?;
    withdraw(root, SEQ, Some(|| Ok(())))?;
    retire::withdrawn(root, SEQ)
}

#[test]
fn journal_decisions() -> fixture::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    for name in [
        "moving",
        "verified",
        "graph",
        "accounts",
        "committed",
        "restoring",
        "withdrawing",
        "reversing",
        "reversed",
        "retired",
    ] {
        for after in [false, true] {
            eprintln!("journal {name} after={after}");
            let (_temp, root) = image()?;
            let etc = root.join("etc");
            fs::create_dir(&etc)?;
            fs::write(etc.join("nsswitch.conf"), "passwd: files\ngroup: files\n")?;
            let originals = [
                (
                    "passwd",
                    "lampos:x:996:990::/var/lib/lampos:/bin/false\nlampos-memory:x:995:991::/nonexistent:/bin/false\n",
                ),
                ("group", "lampos:x:990:lampos\nlampos-memory:x:991:\n"),
                (
                    "shadow",
                    "lampos:!:21100:0:99999:7:::\nlampos-memory:*:21100::::::\n",
                ),
                ("gshadow", "lampos:!::lampos\nlampos-memory:!::\n"),
            ];
            for (file, data) in originals {
                fs::write(etc.join(file), data)?;
                fs::set_permissions(etc.join(file), fs::Permissions::from_mode(0o600))?;
            }
            let snap = || fixture::snapshot(&root.join(BASE), "lampos", &KEY);
            let before = snap()?;
            CUT.set(Some((name, after)));
            let result = through_decisions(&root, name == "reversing");
            assert_eq!(result.unwrap_err(), "journal cut");
            assert_eq!(CUT.get(), None);
            if name == "moving" && !after {
                before_copy(&root, SEQ)?;
            } else {
                let j = Journal::load(&root, SEQ)?;
                match j.phase {
                    Phase::Committed | Phase::Restoring | Phase::Withdrawing => {
                        reverse::run(&root, SEQ, true, |_| Ok(()))?;
                        authorize_restore(&root, SEQ, true)?;
                        withdraw(&root, SEQ, Some(|| Ok(())))?;
                    }
                    Phase::Reversed => (),
                    _ => put_back(&root, SEQ)?,
                }
                if !j.retired() {
                    returned(&root)?;
                }
                retire::withdrawn(&root, SEQ)?;
                assert!(Journal::load(&root, SEQ)?.retired());
            }
            for (file, data) in originals {
                assert!(fs::read(etc.join(file))? == data.as_bytes());
            }
            assert!(serde_json::to_value(before)? == serde_json::to_value(snap()?)?);
        }
    }
    Ok(())
}

#[test]
fn link_staging() -> fixture::Result<()> {
    let mut rows = vec![];
    for name in ["link-before-create", "link-before-sync"] {
        rows.extend((1..=LINKS.len()).map(|n| (name, n)));
    }
    forward_cases(rows.clone())?;
    return_cases(rows)
}
