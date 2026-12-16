//! Offline guest comparison. Only projected unit states and diagnostic
//! levels cross boots. No journal, status text, personal data or proof key.
use super::*;
use crate::{Baseline, boot, common, inventory};
use pai_update::{migration::catalog, records::Records};
use serde::{Deserialize, Serialize};
use std::io::Read;

const SOURCE: &str = "0fc31b4f00d76bf4515e4f5b325a021fb2c1c261";
type Map<T> = BTreeMap<String, T>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    boot: String,
    inventory: String,
    units: Map<State>,
    parts: Map<Level>,
    fixed: Map<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    runtime: String,
    ready: bool,
    restarts: u32,
    issue: Option<String>,
}

pub(super) const FIXED: [&str; 6] = [
    "lamp-update.service",
    "lamp-update-apply.service",
    "lamp-update-back.service",
    "lamp-update-back.timer",
    // The installed ramlog drop-in still requests this image-owned pair.
    "lamp-journal-setup.timer",
    "lamp-journal-setup.service",
];

fn fixed(texts: &mut Map<String>) -> Result<Map<String>, String> {
    let mut hashes = Map::new();
    for name in FIXED {
        let path = Path::new(install::UNITS).join(name);
        let text = fs::read_to_string(path).map_err(|_| format!("missing {name}"))?;
        hashes.insert(
            name.to_owned(),
            pai_update::manifest::sha256_hex(text.as_bytes()),
        );
        texts.insert(name.to_owned(), text);
    }
    Ok(hashes)
}

fn pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    include_str!("../../src/migration/original-units.txt")
        .lines()
        .map(|line| {
            let mut row = line.split_whitespace();
            (row.next().unwrap(), row.next().unwrap())
        })
        .chain(FIXED.into_iter().map(|name| (name, name)))
}

// A persistent hourly timer need not have fired at the sample time.
// Before systemd evaluates ConditionPathExists, ConditionResult can be
// "no". Only accept this with the exact config, a waiting timer and no
// invocation. A real skip or a failed execution is never an idle success.
fn records_idle(row: &str, timer: &str) -> bool {
    field(timer, "LoadState") == Some("loaded")
        && field(timer, "ActiveState") == Some("active")
        && field(timer, "SubState") == Some("waiting")
        && field(timer, "LastTriggerUSecMonotonic") == Some("0")
        && field(timer, "Result") == Some("success")
        && field(row, "ConditionTimestampMonotonic") == Some("0")
        && field(row, "ExecMainStartTimestampMonotonic") == Some("0")
        && field(row, "NRestarts") == Some("0")
        && field(row, "ExecMainStatus") == Some("0")
        && field(row, "ActiveState") == Some("inactive")
        && field(row, "SubState") == Some("dead")
        && field(row, "Result") == Some("success")
        && field(row, "LoadState") == Some("loaded")
}

fn records_config(after: bool) -> bool {
    let name = if after {
        "/etc/pai/records.json"
    } else {
        "/etc/lampOS/records.json"
    };
    let expected = include_bytes!("../../../../deploy/product/settings/records.json").as_slice();
    let Ok(data) = fs::read(name) else {
        return false;
    };
    fs::symlink_metadata(name).is_ok_and(|m| m.is_file())
        && if after {
            data == expected
        } else {
            pai_update::manifest::sha256_hex(&data)
                == "bc562a9a25409d58a84f70cae57b24cc102c3cf0de8f8f4c28b992b1a3ce5074"
        }
}

fn project(row: &str, name: &str, text: &str, after: bool) -> State {
    let mut s = State {
        runtime: String::new(),
        ready: false,
        restarts: 0,
        issue: None,
    };
    let path = format!("{}{name}", install::UNITS);
    let problem = if !genuine(&path, text) {
        Some("fragment absent or bytes differ")
    } else if name.contains('@') {
        s.runtime = "template".into();
        s.ready = true;
        None
    } else if field(row, "Id") != Some(name) {
        Some("missing or wrong unit ID")
    } else if !matches!(field(row, "LoadState"), Some("loaded" | "bad-setting")) {
        Some("not loaded")
    } else if field(row, "FragmentPath") != Some(&path) {
        Some("wrong fragment path")
    } else if field(row, "NeedDaemonReload") != Some("no") {
        Some("stale manager state")
    } else if after && !FIXED.contains(&name) {
        check_overrides(Path::new("/"), name, row).err()
    } else {
        None
    };
    s.issue = problem.map(str::to_owned);
    if name.contains('@') {
        return s;
    }
    let mut fields = Vec::new();
    for key in [
        "LoadState",
        "ActiveState",
        "SubState",
        "Result",
        "ConditionResult",
        "ExecMainStatus",
    ] {
        let value = field(row, key).unwrap_or("-");
        if !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            s.issue = Some("invalid state".into());
            return s;
        }
        fields.push(value);
    }
    s.runtime = fields.join("/");
    if let Some(unit) = world::parse_show(row).pop() {
        if unit.held().is_some() {
            s.runtime.push_str("/held");
        }
        s.restarts = unit.restarts;
        if unit.active == "active"
            && unit.sub == "running"
            && name.ends_with(".service")
            && !FIXED.contains(&name)
        {
            let program = unit::linked_program(text, Path::new("/"));
            if !program.is_some_and(|p| {
                fs::read_link(format!("/proc/{}/exe", unit.pid)).ok()
                    == Some(Path::new(&p.folder()).join(p.binary))
            }) {
                s.issue = Some("wrong or vanished executable".into());
            }
        }
    }
    s.ready = (decision(row, text, false).is_ok() && field(row, "LoadState") == Some("loaded"))
        || (name.ends_with(".slice") && field(row, "ActiveState") == Some("active"));
    s
}

fn levels(report: &Health) -> Result<Map<Level>, String> {
    report.check().map_err(|_| "invalid health")?;
    let mut parts = Map::new();
    for item in &report.items {
        if parts.insert(item.name.clone(), item.level).is_some() {
            return Err("duplicate diagnostic".into());
        }
    }
    for name in &report.missing {
        if parts.insert(name.clone(), Level::Stale).is_some() {
            return Err("ambiguous missing diagnostic".into());
        }
    }
    parts.insert("@overall".into(), report.level);
    Ok(parts)
}

fn report(after: bool) -> Result<Map<Level>, String> {
    let (exe, bus) = if after {
        ("/opt/pai/health/current/pai-health", "/run/pai-bus")
    } else {
        ("/opt/lampOS/health/current/lamp-health", "/run/lampos-bus")
    };
    let out = Command::new("/usr/bin/timeout")
        .args(["15", exe, "show", "--bus-root", bus, "--json"])
        .output()
        .map_err(|_| "cannot run health")?;
    if !matches!(out.status.code(), Some(0..=3)) {
        return Err("health command failed".into());
    }
    #[derive(Deserialize)]
    struct Report {
        health: Health,
    }
    let result: Report =
        serde_json::from_slice(&out.stdout).map_err(|_| "no readable health report")?;
    levels(&result.health)
}

fn collect(texts: &Map<String>, after: bool) -> Result<Map<State>, String> {
    let properties = format!("{PROPERTIES},ConditionTimestampMonotonic,LastTriggerUSecMonotonic");
    let mut args = vec!["show", "--all", properties.as_str()];
    args.extend(
        texts
            .keys()
            .filter(|n| !n.contains('@'))
            .map(String::as_str),
    );
    let raw = query(&args)?;
    let mut rows = BTreeMap::new();
    for row in raw.trim().split("\n\n") {
        let id = field(row, "Id").ok_or("unit without id")?;
        if rows.insert(id, row).is_some() {
            return Err("duplicate unit id".into());
        }
    }
    Ok(texts
        .iter()
        .map(|(name, text)| {
            let row = rows.get(name.as_str()).copied().unwrap_or("");
            let mut state = project(row, name, text, after);
            if matches!(
                name.as_str(),
                "lamp-records.service" | "pai-records.service"
            ) {
                let timer = if after {
                    "pai-records.timer"
                } else {
                    "lamp-records.timer"
                };
                if !records_config(after) {
                    state.issue = Some("missing or changed records configuration".into());
                } else if rows
                    .get(timer)
                    .is_some_and(|timer| records_idle(row, timer))
                {
                    state.ready = true;
                    state.runtime.push_str("/awaiting-first-trigger");
                } else if !state.ready {
                    state.issue = Some("records skipped, failed or not settled".into());
                }
            }
            (name.clone(), state)
        })
        .collect())
}

pub fn capture() -> Result<(), String> {
    common::synthetic()?;
    let records = Records::new(install::RECORDS.into());
    let _lock = records.lock().map_err(|_| "update lock unavailable")?;
    if !records
        .peek_state()
        .installed
        .is_some_and(|b| b.sequence == 21233 && b.commit == SOURCE)
    {
        return Err("expected stock 21233".into());
    }
    let mut originals = catalog::originals(Path::new("/"))?;
    let digest = inventory(&originals)?;
    let fixed = fixed(&mut originals)?;
    let snapshot = Snapshot {
        boot: boot()?,
        inventory: digest,
        fixed,
        units: collect(&originals, false)?,
        parts: report(false)?,
    };
    println!(
        "{}",
        serde_json::to_string(&snapshot).map_err(|_| "snapshot encoding")?
    );
    Ok(())
}

fn worse(old: &State, new: &State) -> bool {
    new.restarts > old.restarts
        || new.issue.is_some()
        || old.issue.is_some()
        || (!new.ready && (old.ready || old.runtime != new.runtime))
}

fn severity(level: Level) -> u8 {
    match level {
        Level::Ok => 0,
        Level::Warn => 1,
        Level::Error => 2,
        Level::Stale => 3,
    }
}

pub fn compare(old: &Baseline) -> Result<(), String> {
    lamp()?;
    let before: Snapshot = serde_json::from_reader(std::io::stdin().take(1024 * 1024))
        .map_err(|_| "invalid baseline JSON")?;
    if !old
        .state
        .installed
        .as_ref()
        .is_some_and(|b| b.sequence == 21233 && b.commit == SOURCE)
        || before.boot == boot()?
        || before.inventory != old.inventory
        || before.units.len() != pairs().count()
    {
        return Err("wrong baseline image or inventory".into());
    }
    let mut texts: Map<_> = install::PRODUCT
        .iter()
        .filter(|(n, _)| n.starts_with("pai"))
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect();
    let fixed = fixed(&mut texts)?;
    let now = collect(&texts, true)?;
    let list = query(&[
        "list-units",
        "--no-legend",
        "--state=active,activating,reloading,deactivating,failed",
    ])?;
    let mut failures = Vec::new();
    if legacy(&list) {
        failures.push("legacy product still live".to_string());
    }
    for (a, b) in pairs() {
        let left = before.units.get(a).ok_or("incomplete baseline")?;
        let right = now.get(b).ok_or("missing candidate unit")?;
        let bad = worse(left, right) || before.fixed.get(a) != fixed.get(b);
        eprintln!(
            "{a} | {left:?} | {b} | {right:?} | {}",
            if bad { "FAIL" } else { "ok" }
        );
        if bad {
            failures.push(b.to_string())
        }
    }
    let parts = report(true)?;
    for name in before
        .parts
        .keys()
        .chain(parts.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        let a = before.parts.get(name);
        let b = parts.get(name);
        if !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"@_-./ ".contains(&c))
        {
            return Err("invalid part name".into());
        }
        let bad = match (a, b) {
            (Some(x), Some(y)) => severity(*y) > severity(*x),
            (None, Some(Level::Ok)) => false,
            _ => true,
        };
        eprintln!(
            "health {name} | {a:?} | {b:?} | {}",
            if bad { "FAIL" } else { "ok" }
        );
        if bad {
            failures.push(format!("health {name}"))
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "guest regression or unverified unit: {}",
            failures.join(", ")
        ))
    }
}

#[test]
fn identical_hardware_failure_is_allowed_but_stale_and_lost_units_fail() {
    let state = |runtime: &str, ready, issue: Option<&str>| State {
        runtime: runtime.into(),
        ready,
        restarts: 0,
        issue: issue.map(str::to_owned),
    };
    let failed = state("loaded/failed/failed/exit-code/yes/1", false, None);
    let running = state("loaded/active/running/success/yes/0", true, None);
    assert!(!worse(&failed, &failed));
    let invalid = state("bad-setting/inactive/dead/success/no/0", false, None);
    assert!(!worse(&invalid, &invalid));
    assert!(worse(&running, &invalid));
    assert!(!worse(&failed, &running));
    assert!(worse(&running, &failed));
    assert!(worse(&failed, &state("inactive/dead", false, None)));
    for reason in ["stale manager state", "not loaded", "wrong fragment path"] {
        assert!(worse(&failed, &state(&failed.runtime, false, Some(reason))));
    }
    let units: BTreeMap<_, _> = pairs().collect();
    assert_eq!(units.len(), 67);
    for name in FIXED {
        assert_eq!(units[name], name);
    }
    assert_eq!(units["lamp-policy.service"], "pai-policy.service");
    assert_eq!(units["lamp-seen.service"], "pai-seen.service");
    assert_eq!(units["lampos-setup-done.path"], "pai-setup-done.path");
}

#[test]
fn records_waiting_for_first_trigger_is_not_a_skipped_or_failed_run() {
    let row = "LoadState=loaded\nActiveState=inactive\nSubState=dead\nResult=success\nConditionResult=no\nNRestarts=0\nExecMainStatus=0\nConditionTimestampMonotonic=0\nExecMainStartTimestampMonotonic=0";
    let timer = "LoadState=loaded\nActiveState=active\nSubState=waiting\nResult=success\nLastTriggerUSecMonotonic=0";
    assert!(records_idle(row, timer));
    assert!(!records_idle(
        row,
        &timer.replace("Monotonic=0", "Monotonic=100")
    ));
    for key in [
        "ConditionTimestampMonotonic",
        "ExecMainStartTimestampMonotonic",
        "ExecMainStatus",
        "NRestarts",
    ] {
        assert!(!records_idle(
            &row.replace(&format!("{key}=0"), &format!("{key}=1")),
            timer
        ));
    }
    assert!(!records_idle(&row.replace("success", "exit-code"), timer));
    assert!(!records_idle(row, &timer.replace("waiting", "dead")));
}
