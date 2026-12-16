//! #7757: what the lamp did, and why, stays on the lamp. `robot/did` and
//! `LampDid` stay local to skills and voice. Voice-eval counts omitted messages. No
//! other part reads it: not the cloud, telemetry, the usage reports, memory,
//! the records or any skill. A part that should is added here on purpose,
//! by the one who adds it, with the reason.
use std::fs;
use std::path::Path;

/// Crates that may name the topic or the type, and why.
const MAY_NAME_IT: &[(&str, &str)] = &[
    ("msgs", "the type and its topic"),
    ("voice", "tells its own lines"),
    ("skills", "tells each outward run it makes"),
    (
        "voice-eval",
        "names the topic only to count a left-out message by it (BUS_TOPICS), never reads one",
    ),
];

const NAMES: &[&str] = &[
    "lamp/did",
    "robot/did",
    "LampDid",
    "did_history",
    "DidHistory",
];

// Only the alias pair and the synthetic transport case are metadata.
// A reader elsewhere in either file must still fail this check.
const ALIAS: &str = r#""lamp/did": "robot/did","#;
const BUS_CASE: &str = r#"("did", "LampDid"),"#;

fn names_activity(text: &str, allowed_line: Option<&str>) -> bool {
    let Some(allowed_line) = allowed_line else {
        return NAMES.iter().any(|name| text.contains(name));
    };
    text.lines()
        .any(|line| line.trim() != allowed_line && NAMES.iter().any(|name| line.contains(name)))
}

fn sources(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            sources(&path, found);
        } else if path
            .extension()
            .is_some_and(|ext| matches!(ext.to_str(), Some("rs" | "toml" | "py" | "sh" | "json")))
        {
            found.push(path);
        }
    }
}

#[test]
fn no_part_that_leaves_the_lamp_or_lasts_reads_what_the_lamp_did() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    // The kit's crates under `sdk/` (pai-bridge) are parts too.
    let kit = fs::read_dir(crates.join("../../sdk"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().join("Cargo.toml").is_file());
    let mut reached = Vec::new();
    for entry in fs::read_dir(&crates).unwrap().flatten().chain(kit) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if MAY_NAME_IT.iter().any(|(allowed, _)| *allowed == name) || !entry.path().is_dir() {
            continue;
        }
        let mut files = Vec::new();
        sources(&entry.path(), &mut files);
        for file in files {
            let text = fs::read_to_string(&file).unwrap_or_default();
            let allowed = (file == crates.join("bus/tests/it/bus.rs")).then_some(BUS_CASE);
            if names_activity(&text, allowed) {
                reached.push(format!("{name}: {}", file.display()));
            }
        }
    }
    assert!(
        reached.is_empty(),
        "a part reads what the lamp did without being named in MAY_NAME_IT: {reached:?}"
    );
    for never in [
        "cloud",
        "records",
        "memory",
        "reports",
        "update",
        "telemetry",
    ] {
        assert!(
            MAY_NAME_IT.iter().all(|(name, _)| *name != never),
            "{never}"
        );
    }
}

/// The skills and the tools' scripts, outside `crates/`, never name them.
#[test]
fn no_skill_or_script_outside_the_crates_names_what_the_lamp_did() {
    let lamp = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut reached = Vec::new();
    for dir in [
        "../skills",
        "../scripts",
        "sdk",
        "tools",
        "../examples",
        "deploy",
        "../training",
    ] {
        let mut files = Vec::new();
        sources(&lamp.join(dir), &mut files);
        for file in files {
            let text = fs::read_to_string(&file).unwrap_or_default();
            let allowed = (file == lamp.join("tools/rename-installed.json")).then_some(ALIAS);
            if names_activity(&text, allowed) {
                reached.push(file.display().to_string());
            }
        }
    }
    assert!(reached.is_empty(), "{reached:?}");
}

#[test]
fn compatibility_metadata_never_exempts_a_reader() {
    for line in [BUS_CASE, ALIAS] {
        assert!(names_activity(line, None));
        assert!(!names_activity(line, Some(line)));
        for name in NAMES {
            assert!(names_activity(&format!("{line}\n{name}"), Some(line)));
            assert!(names_activity(&format!("{line} {name}"), Some(line)));
        }
    }
}
