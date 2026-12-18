//! Read-only proof of the switched lamp on this boot. Never replace hardware
//! units or quote status text, journal lines, or bus messages in the report.
mod returned;
pub use returned::ReturnCheck;

use super::{Baseline, generated::Variant};
use crate::{hermes_gateway, install, judge, openclaw_install, regular_file, unit, world};
use pai_bus::Bus;
use pai_msgs::{Health, Level};
use pai_robot_file::{PARTS_DIR, Part, RobotFile};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
    time::Duration,
};

const PROPERTIES: &str = "--property=Id,LoadState,FragmentPath,NeedDaemonReload,DropInPaths,ActiveState,SubState,Result,MainPID,NRestarts,ConditionResult,StatusText,ExecMainStartTimestampMonotonic,ExecMainStatus";

fn query(args: &[&str]) -> Result<String, String> {
    world::output_within(
        Command::new("/usr/bin/systemctl")
            .env("LC_ALL", "C")
            .args(["--no-pager", "--plain", "--full"])
            .args(args),
        Duration::from_secs(15),
    )
    .ok_or_else(|| "systemctl query failed or timed out".into())
}

// list-units shows canonical IDs. A compatibility alias of a pai unit
// therefore does not count as a second service.
fn legacy(list: &str) -> bool {
    list.lines()
        .filter_map(|line| line.split_whitespace().next())
        .any(|id| {
            // Check these containers separately, including descendants.
            if matches!(
                id,
                "lampos.slice" | "lampos-parts.slice" | "lampos-voice.slice"
            ) {
                return false;
            }
            let template = id
                .split_once('@')
                .map(|(prefix, _)| format!("{prefix}@.service"));
            include_str!("../original-units.txt")
                .lines()
                .filter_map(|l| l.split_ascii_whitespace().next())
                .any(|name| name == id || template.as_deref() == Some(name))
                || matches!(
                    id,
                    "lamp-openclaw-gateway.service"
                        | "lamp-hermes-gateway.service"
                        | "lamp-skill-start-dir.service"
                )
        })
}

// The fixed updater still runs in lampos-parts.slice. Its parent stays
// active too. A stopped writer can leave an active empty sibling slice.
// cgroup v2 populated accounts for all descendants of a sibling.
fn empty_group(events: &str) -> bool {
    let mut rows = events
        .lines()
        .filter(|row| row.split_ascii_whitespace().next() == Some("populated"));
    rows.next() == Some("populated 0") && rows.next().is_none()
}

fn updater_only(base: &Path, updater: u32) -> std::io::Result<bool> {
    if updater <= 1 {
        return Ok(false);
    }
    let mut group = base.to_owned();
    for next in [
        Some("lampos-parts.slice"),
        Some("lamp-update.service"),
        None,
    ] {
        if !fs::symlink_metadata(&group)?.is_dir() {
            return Ok(false);
        }
        let members = fs::read_to_string(group.join("cgroup.procs"))?;
        if next.is_some() {
            if !members.is_empty() {
                return Ok(false);
            }
        } else if members.trim() != updater.to_string() {
            return Ok(false);
        }
        for entry in fs::read_dir(&group)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Ok(false);
            }
            if kind.is_dir()
                && next.is_none_or(|name| entry.file_name() != name)
                && !empty_group(&fs::read_to_string(entry.path().join("cgroup.events"))?)
            {
                return Ok(false);
            }
        }
        if let Some(name) = next {
            group.push(name);
        }
    }
    Ok(true)
}

fn lamp() -> Result<(), String> {
    if !fs::symlink_metadata("/var/lib/pai-setup/done").is_ok_and(|m| m.is_file()) {
        return Err("setup marker missing".into());
    }
    // The migration staged the full lamp profile. The fallback for a
    // machine with no robot files cannot prove that operation succeeded.
    let robot = RobotFile::installed()
        .map_err(|_| "invalid robot files")?
        .ok_or("missing robot files")?;
    if robot.id != "lamp" {
        return Err("expected a lamp".into());
    }
    for part in Part::ALL {
        if !robot.has(part)
            || !fs::symlink_metadata(Path::new(PARTS_DIR).join(part.as_str()))
                .is_ok_and(|m| m.is_file())
        {
            return Err(format!("missing lamp part or marker: {}", part.as_str()));
        }
    }
    Ok(())
}

fn field<'a>(row: &'a str, key: &str) -> Option<&'a str> {
    let mut values = row
        .lines()
        .filter_map(|l| l.split_once('='))
        .filter_map(|(k, v)| (k == key).then_some(v));
    let first = values.next()?;
    values.next().is_none().then_some(first)
}

fn decision(row: &str, text: &str) -> Result<u32, &'static str> {
    let state = world::parse_show(row).pop().ok_or("missing state")?;
    let name = state.unit.as_str();
    if field(row, "Id") != Some(name) {
        return Err("ambiguous unit identity");
    }
    let active = state.active == "active";
    let sub = state.sub.as_str();
    if state.failed_start() || state.held().is_some() {
        return Err("failed, restarting or held");
    }
    if name == "pai.target" {
        return if active && sub == "active" && state.condition == "yes" {
            Ok(0)
        } else {
            Err("target not active")
        };
    }
    if state.result != "success" {
        return Err("unsuccessful result");
    }
    if !name.ends_with(".service") {
        return if active
            && state.condition == "yes"
            && matches!(
                (name.rsplit_once('.').map(|(_, ext)| ext), sub),
                (Some("timer" | "path"), "waiting" | "running")
                    | (Some("socket"), "listening" | "running")
            ) {
            Ok(0)
        } else {
            Err("activation unit not ready")
        };
    }
    if field(row, "NRestarts") != Some("0") {
        return Err("restart count not zero");
    }
    if state.condition != "yes" {
        return Err("unexpected condition skip");
    }
    if active && sub == "running" && state.pid > 1 && !text.lines().any(|l| l == "Type=oneshot") {
        return Ok(state.pid);
    }
    let once = text.lines().any(|l| l == "Type=oneshot");
    let remains = text.lines().any(|l| l == "RemainAfterExit=yes");
    let may_end = once
        || judge::ENDS_BY_DESIGN.contains(&name)
        || matches!(
            name,
            "pai-addons.service" | "pai-peek.service" | "pai-play.service"
        );
    let ended = if remains {
        active && sub == "exited"
    } else {
        state.ended_cleanly() && sub == "dead"
    };
    if may_end
        && ended
        && field(row, "ExecMainStatus") == Some("0")
        && field(row, "ExecMainStartTimestampMonotonic")
            .and_then(|t| t.parse::<u64>().ok())
            .is_some_and(|t| t > 0)
    {
        return Ok(0);
    }
    Err("no live process or proven clean completion")
}

fn genuine(path: &str, text: &str) -> bool {
    regular_file::read(Path::new(path), text.len() as u64).is_ok_and(|b| b == text.as_bytes())
}

// Both stock images keep this hook on the old Voice alias. The move
// does not install image files. Pin the original bytes, even if the
// shipped image catalog later grows other versions.
const VOICE_KEEP: &str = "/etc/systemd/system/lamp-voice.service.d/lamp-fault-keep.conf";
const VOICE_KEEP_SHA: &str = "2543c96ac961514dfd9222d563981be62c9ecb4f87d8b1cab960ef6997c6aabf";
// The new product's own hook, which a round of it leaves on a lamp that
// then returned. The precheck passes it by the shipped catalog; so does
// health, or the next switch returns by itself.
const PAI_VOICE_KEEP: &str = "/etc/systemd/system/pai-voice.service.d/pai-fault-keep.conf";

// systemd merges overrides from the old alias too.
fn known_override(name: &str, path: &str) -> bool {
    known_override_at(Path::new("/"), name, path)
}

fn known_override_at(root: &Path, name: &str, path: &str) -> bool {
    let Some((unit, file)) = path
        .strip_prefix(install::UNITS)
        .and_then(|p| p.split_once(".d/"))
    else {
        return false;
    };
    if unit != name && unit != name.replacen("pai-", "lamp-", 1) {
        return false;
    }
    let full = root.join(&path[1..]);
    let Some(local) = full.to_str() else {
        return false;
    };
    match (name, file) {
        ("pai-voice.service", "pai-fault-keep.conf") if path == PAI_VOICE_KEEP => {
            crate::migration::graph::image_dropin(path, &full)
        }
        ("pai-voice.service", "lamp-fault-keep.conf") if path == VOICE_KEEP => {
            regular_file::read(&full, crate::manifest::MOST_UNIT_BYTES)
                .is_ok_and(|bytes| crate::manifest::sha256_hex(&bytes) == VOICE_KEEP_SHA)
        }
        (_, "exit-note.conf") if install::EXIT_NOTE_UNITS.contains(&name) => {
            genuine(local, install::EXIT_NOTE)
        }
        ("pai-control.service", "agent.conf") => genuine(local, pai_msgs::local_agent::DROPIN_TEXT),
        ("pai-control.service", "developer.conf") => {
            fs::symlink_metadata(&full).is_ok_and(|m| m.is_file())
                && pai_msgs::kit::read(&full, 0).is_ok()
        }
        ("pai-peek.service", "monitor.conf") => {
            genuine(local, "[Service]\nEnvironment=PAI_PEEK=monitor\n")
                || genuine(local, "[Service]\nEnvironment=LAMP_PEEK=monitor\n")
        }
        _ => false,
    }
}

fn clean_skip(row: &str, bridge_off: bool) -> bool {
    field(row, "ActiveState") == Some("inactive")
        && field(row, "SubState") == Some("dead")
        && field(row, "MainPID") == Some("0")
        && field(row, "NRestarts") == Some("0")
        && match (field(row, "ConditionResult"), field(row, "Result")) {
            (Some("yes"), Some("exec-condition")) | (Some("no"), Some("success")) => true,
            // systemd 252 can report both for Bridge's skipped ExecCondition.
            // This pair cannot excuse a legacy one-shot during return.
            (Some("no"), Some("exec-condition")) => bridge_off,
            _ => false,
        }
}

fn bridge_choice(row: &str, enabled: bool) -> Result<(), &'static str> {
    // Even an optional Bridge must not report a kit veto while enabled.
    let consistent = if enabled {
        field(row, "ConditionResult") == Some("yes") && field(row, "Result") == Some("success")
    } else {
        clean_skip(row, true)
    };
    consistent
        .then_some(())
        .ok_or("bridge inconsistent with owner setting")
}

fn loaded(
    name: &str,
    text: &str,
    row: &str,
    genuine: impl FnOnce(&str, &str) -> bool,
) -> Result<(), &'static str> {
    let path = format!("{}{name}", install::UNITS);
    if field(row, "Id") != Some(name)
        || field(row, "LoadState") != Some("loaded")
        || field(row, "FragmentPath") != Some(&path)
        || field(row, "NeedDaemonReload") != Some("no")
        || !genuine(&path, text)
    {
        return Err("missing, changed or stale unit");
    }
    for path in field(row, "DropInPaths")
        .ok_or("unknown overrides")?
        .split_whitespace()
    {
        if !known_override(name, path) {
            return Err("unverified override");
        }
    }
    Ok(())
}

fn check(
    name: &str,
    text: &str,
    row: &str,
    required: bool,
    kit_on: bool,
) -> Result<(), &'static str> {
    loaded(name, text, row, genuine)?;
    if name == "pai-bridge.service" {
        bridge_choice(row, kit_on)?;
        if !kit_on {
            return Ok(());
        }
    }
    if !required {
        return Ok(());
    }
    let pid = decision(row, text)?;
    if pid != 0 {
        let program = unit::linked_program(text, Path::new("/")).ok_or("missing product link")?;
        let expected = Path::new(&program.folder()).join(&program.binary);
        if fs::read_link(format!("/proc/{pid}/exe")).ok().as_ref() != Some(&expected) {
            return Err("wrong or vanished executable");
        }
    }
    Ok(())
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Before {
    pub live: BTreeSet<String>,
    completed: BTreeSet<String>,
    parts: BTreeSet<String>,
}

fn diagnostics(report: &Health) -> Result<BTreeSet<String>, String> {
    report.check().map_err(|_| "invalid health report")?;
    let mut names = BTreeSet::new();
    let mut ok = BTreeSet::new();
    for name in report
        .missing
        .iter()
        .chain(report.items.iter().map(|i| &i.name))
    {
        if name.is_empty() || !names.insert(name) {
            return Err("ambiguous health part".into());
        }
    }
    for item in &report.items {
        // Selftest reports the age of the last run, never a heartbeat.
        // The containing health message must still be fresh on both sides.
        if item.level == Level::Ok && (item.name == "selftest" || item.age_ms <= 5000) {
            ok.insert(item.name.clone());
        }
    }
    Ok(ok)
}

fn health(after: Option<u64>) -> Result<BTreeSet<String>, String> {
    let message = report(after)?;
    diagnostics(&message.parse().map_err(|_| "invalid product health")?)
}

fn report(after: Option<u64>) -> Result<pai_bus::Message, String> {
    let bus = Bus::new(if after.is_some() {
        "/run/pai-bus"
    } else {
        "/run/lampos-bus"
    })
    .map_err(|_| "bus unavailable")?;
    let message = if after.is_some() {
        bus.latest(Health::TOPIC)
    } else {
        bus.previous_health()
    }
    .ok()
    .flatten();
    checked_report(message, after)
}

fn checked_report(
    message: Option<pai_bus::Message>,
    after: Option<u64>,
) -> Result<pai_bus::Message, String> {
    message
        .filter(|m| {
            !m.expired
                && after.is_none_or(|cut| {
                    m.header.at_us > cut && m.header.at_us <= pai_bus::monotonic_us()
                })
                && m.header.source == "health"
                && m.header.type_name.as_deref() == Some(Health::TYPE)
                && m.header.expires_ms == Health::declaration().lifespan_ms
        })
        .ok_or_else(|| "no fresh product health".into())
}

/// The owner's ruling (#9961, 18 Dec): once the new OS has started, the
/// move is kept, whatever health or units say. Each failed unit or
/// degraded part is one line in the journal, never a return.
pub(crate) fn kept(what: &str, why: &str) {
    eprintln!("lamp-update: the move is kept; {what}: {why}");
}

/// A return whose files are proven back: each issue the old OS has in
/// coming back is one line, and the return stands (#9961 c7844240544).
pub(crate) fn returned_all(issues: &str) {
    for issue in issues.split("; ") {
        eprintln!("lamp-update: returned; the old OS did not confirm: {issue}");
    }
}

/// [`verify`]'s issues, one `<unit or part>: <why>` each, as [`kept`] lines.
pub(crate) fn kept_all(issues: &str) {
    for issue in issues.split("; ") {
        match issue.split_once(": ") {
            Some((what, why)) => kept(what, why),
            None => kept("health", issue),
        }
    }
}

fn candidate(old: &str) -> String {
    old.replacen("lampos-", "pai-", 1)
        .replacen("lamp-", "pai-", 1)
}

impl Before {
    /// This baseline without Body: neither its unit nor its health part.
    /// For a return whose one failed check is a Body that was live before
    /// the switch (PM ruling on case 5 row 2): the rest is confirmed as
    /// before, and Body is queued.
    pub fn without_body(&self) -> Self {
        let mut rest = self.clone();
        rest.live.remove(crate::round::BODY_UNIT);
        rest.completed.remove(crate::round::BODY_UNIT);
        rest.parts.remove("body");
        rest
    }

    fn required(&self, name: &str) -> bool {
        matches!(name, "pai.target" | "pai-health.service")
            || self
                .live
                .iter()
                .chain(&self.completed)
                .any(|old| candidate(old) == name)
    }

    /// The previously healthy parts now missing or degraded.
    fn missing<'a>(&'a self, now: &BTreeSet<String>) -> Vec<&'a String> {
        self.parts.iter().filter(|p| !now.contains(*p)).collect()
    }

    fn compare(&self, now: &BTreeSet<String>) -> Result<(), String> {
        if self.parts.is_subset(now) {
            Ok(())
        } else {
            Err("previously healthy diagnostic missing or degraded".into())
        }
    }
}

// Capture intent and health from the same systemd sample. Only keep names,
// never diagnostic messages or process status text, in the private receipt.
pub fn capture(
    baseline: &Baseline,
    originals: &super::Units,
) -> Result<(BTreeSet<String>, Before), String> {
    let names = baseline.independent();
    let mut args = vec!["show", "--all", PROPERTIES];
    args.extend(names.iter().map(String::as_str));
    let shown = query(&args)?;
    let (wanted, mut before) = snapshot(baseline, originals, &shown)?;
    before.parts = health(None)?;
    Ok((wanted, before))
}

fn snapshot(
    baseline: &Baseline,
    originals: &super::Units,
    shown: &str,
) -> Result<(BTreeSet<String>, Before), String> {
    let mut left = baseline.independent();
    let mut wanted = baseline.enabled_units();
    let mut before = Before::default();
    for row in shown.trim().split("\n\n") {
        let old = field(row, "Id").ok_or("missing product identity")?;
        if !left.remove(old) || field(row, "LoadState") != Some("loaded") {
            return Err(format!("unknown, duplicate or unloaded unit: {old}"));
        }
        let state = world::parse_show(row)
            .pop()
            .ok_or("missing product state")?;
        match state.active.as_str() {
            "active" | "reloading" | "activating" => {
                wanted.insert(old.to_owned());
            }
            "inactive" | "failed" | "deactivating" => (),
            _ => return Err(format!("unknown activation state: {old}")),
        }
        let text = originals.get(old).ok_or("missing original unit")?;
        if state.running() && state.held().is_none() && !state.failed_start() {
            before.live.insert(old.to_owned());
        } else if state.ended_cleanly()
            && decision(&row.replacen(old, &candidate(old), 1), text).is_ok()
        {
            before.completed.insert(old.to_owned());
        }
    }
    if !left.is_empty() || !before.live.contains("lamp-health.service") {
        return Err("incomplete product observation".into());
    }
    loop {
        let mut next = BTreeSet::new();
        for name in wanted.iter().map(String::as_str).chain(["lampos.target"]) {
            for edge in originals
                .get(name)
                .ok_or("missing wanted unit")?
                .lines()
                .filter_map(|line| line.strip_prefix("Wants="))
                .flat_map(str::split_ascii_whitespace)
            {
                if originals.contains_key(edge) && !wanted.contains(edge) {
                    next.insert(edge.to_owned());
                }
            }
        }
        if next.is_empty() {
            break;
        }
        wanted.extend(next);
    }
    before.completed.retain(|name| wanted.contains(name));
    Ok((wanted, before))
}

// A skipped gateway never appears in list-units --state=failed. Select
// from the saved links, never from what happens to be running now.
fn selected(
    variants: &[Variant],
    enabled: &[String],
) -> Result<BTreeMap<&'static str, &'static str>, String> {
    let mut gateways = BTreeMap::new();
    for link in enabled {
        let Some(old) = link.strip_prefix("multi-user.target.wants/") else {
            continue;
        };
        if !matches!(
            old,
            "lamp-hermes-gateway.service" | "lamp-openclaw-gateway.service"
        ) {
            continue;
        }
        let (_, name, text) = variants
            .iter()
            .map(|v| v.unit())
            .find(|v| v.0 == old)
            .ok_or("missing saved gateway variant")?;
        gateways.insert(name, text);
    }
    Ok(gateways)
}

fn ready(name: &str) -> bool {
    match name {
        hermes_gateway::UNIT => {
            // The same probe as ExecStartPost, with no proxy or curl config.
            world::output_within(
                Command::new("/usr/bin/curl").args([
                    "-q",
                    "--noproxy",
                    "*",
                    "-fs",
                    "-m",
                    "2",
                    "-o",
                    "/dev/null",
                    "-w",
                    "%{http_code}",
                    hermes_gateway::HEALTH_URL,
                ]),
                Duration::from_secs(3),
            )
            .is_some_and(|s| s == "200")
        }
        openclaw_install::UNIT => std::net::TcpStream::connect_timeout(
            &([127, 0, 0, 1], openclaw_install::PORT).into(),
            Duration::from_secs(2),
        )
        .is_ok(),
        _ => false,
    }
}

fn gateway(
    name: &str,
    text: &str,
    row: Option<&str>,
    matches: impl FnOnce(&str, &str) -> bool,
    probe: impl FnOnce(&str) -> bool,
) -> Result<(), &'static str> {
    let row = row.ok_or("selected gateway absent")?;
    loaded(name, text, row, matches)?;
    if decision(row, text)? <= 1 || !probe(name) {
        return Err("selected gateway not ready");
    }
    Ok(())
}

fn observed(variants: &[Variant]) -> BTreeMap<&'static str, &'static str> {
    install::PRODUCT
        .iter()
        .copied()
        .filter(|(name, _)| {
            *name == "pai.target"
                || (name.starts_with("pai-")
                    && !name.ends_with(".slice")
                    && !name.contains('@')
                    && !matches!(*name, "pai-selftest.service" | "pai-records.service"))
        })
        .chain(variants.iter().filter(|v| **v == Variant::Start).map(|v| {
            let (_, name, text) = v.unit();
            (name, text)
        }))
        .collect()
}

/// One observation after the selected units have started. The caller
/// owns the startup deadline, repeated samples and recovery decision.
/// What the new OS is checked against, from the baseline taken before
/// the switch: no I/O, so [`judge`] can be tried on its own.
struct Plan<'a> {
    units: BTreeMap<&'static str, &'static str>,
    gateways: BTreeMap<&'static str, &'static str>,
    enabled: Vec<&'static str>,
    idle: BTreeSet<String>,
    before: &'a Before,
    region_watch: bool,
}

impl<'a> Plan<'a> {
    /// The plan, and what could not be planned, as issues.
    fn of(
        baseline: &Baseline,
        running: &BTreeSet<String>,
        before: &'a Before,
    ) -> (Self, Vec<String>) {
        let mut issues = Vec::new();
        let mut idle = BTreeSet::new();
        for old in baseline.independent().difference(running) {
            match old
                .strip_prefix("lamp-")
                .or_else(|| old.strip_prefix("lampos-"))
            {
                Some(suffix) => {
                    idle.insert(format!("pai-{suffix}"));
                }
                None => issues.push(format!("{old}: bad saved activation name")),
            }
        }
        let enabled = selected(&baseline.variants, &baseline.enabled)
            .map_err(|why| issues.push(format!("gateway activation: {why}")))
            .map(|found| found.into_keys().collect())
            .unwrap_or_default();
        let gateways = baseline
            .variants
            .iter()
            .map(|v| v.unit())
            .filter(|(old, _, _)| old.ends_with("-gateway.service") && running.contains(*old))
            .map(|(_, name, text)| (name, text))
            .collect();
        let plan = Self {
            units: observed(&baseline.variants),
            gateways,
            enabled,
            idle,
            before,
            region_watch: baseline.add_region_watch,
        };
        (plan, issues)
    }
}

/// What [`verify`] reads from the running lamp, each read's failure kept.
struct Seen {
    lamp: Result<(), String>,
    list: Result<String, String>,
    updater_alone: bool,
    shown: Result<String, String>,
    kit: Result<bool, String>,
    /// Each enabled gateway's activation link, whether it points at it.
    links: BTreeMap<&'static str, bool>,
    parts: Result<BTreeSet<String>, String>,
}

/// Every check after the new OS has started, each one said and none
/// stopping the next (the owner's ruling, #9961: the move is kept whatever
/// they say, so each must be in the journal). `loaded`, `check` and
/// `gateway` look at one unit's row; the product's are [`loaded`],
/// [`check`] and [`gateway`].
fn judge(
    plan: &Plan,
    seen: &Seen,
    loaded: impl Fn(&str, &str, &str) -> Result<(), &'static str>,
    check: impl Fn(&str, &str, &str, bool, bool) -> Result<(), &'static str>,
    gateway: impl Fn(&str, &str, Option<&str>, bool) -> Result<(), &'static str>,
) -> Vec<String> {
    let mut issues = Vec::new();
    if let Err(why) = &seen.lamp {
        issues.push(format!("lamp markers: {why}"));
    }
    let kit_on = match &seen.kit {
        Ok(on) => *on,
        Err(why) => {
            issues.push(format!("kit choice: {why}"));
            false
        }
    };
    match &seen.list {
        Ok(list) => {
            let live: Vec<&str> = list
                .lines()
                .filter_map(|row| row.split_whitespace().next())
                .collect();
            if !live.contains(&"pai.target") {
                issues.push("pai.target: absent from live graph".into());
            }
            if legacy(list) {
                issues.push("legacy product unit: still present in live graph".into());
            }
            for name in live.iter().filter(|name| plan.idle.contains(**name)) {
                issues.push(format!("{name}: previously dormant unit is live"));
            }
        }
        Err(why) => issues.push(format!("live units: {why}")),
    }
    if !seen.updater_alone {
        issues.push("legacy slice: cannot prove only the verified updater remains in it".into());
    }
    if !plan.units.contains_key("pai.target") {
        issues.push("pai.target: missing product target".into());
    }
    let mut rows = BTreeMap::new();
    match &seen.shown {
        Ok(shown) => {
            for row in shown.trim().split("\n\n") {
                match field(row, "Id") {
                    None => issues.push("unit with no ID".into()),
                    Some(id) => {
                        if rows.insert(id, row).is_some() {
                            issues.push(format!("{id}: duplicate or aliased unit"));
                        }
                    }
                }
            }
        }
        Err(why) => issues.push(format!("unit states: {why}")),
    }
    for name in &plan.enabled {
        if !seen.links.get(name).copied().unwrap_or(false) {
            issues.push(format!("{name}: missing or redirected gateway activation"));
        }
    }
    let read = seen.shown.is_ok();
    for (&name, &text) in &plan.gateways {
        if let Err(why) = gateway(
            name,
            text,
            rows.get(name).copied(),
            plan.before.required(name),
        ) {
            issues.push(format!("{name}: {why}"));
        }
    }
    for (&name, &text) in plan.units.iter().filter(|_| read) {
        if let Err(reason) = rows.get(name).ok_or("not loaded").and_then(|row| {
            if plan.idle.contains(name) {
                loaded(name, text, row)?;
                return (field(row, "ActiveState") == Some("inactive")
                    && field(row, "MainPID").is_none_or(|pid| pid == "0")
                    && field(row, "Result").is_none_or(|result| result == "success"))
                .then_some(())
                .ok_or("dormant member changed state");
            }
            let required =
                plan.before.required(name) || (plan.region_watch && name == "pai-region.path");
            check(name, text, row, required, kit_on)
        }) {
            issues.push(format!("{name}: {reason}"));
        }
    }
    match &seen.parts {
        // Each part by name: after a move it is said, not judged.
        Ok(now) => {
            for part in plan.before.missing(now) {
                issues.push(format!(
                    "{part}: previously healthy, now missing or degraded"
                ));
            }
        }
        Err(why) => issues.push(format!("health: {why}")),
    }
    issues
}

pub fn verify(
    baseline: &Baseline,
    running: &BTreeSet<String>,
    before: &Before,
    cut: u64,
    updater: u32,
) -> Result<(), String> {
    let (plan, mut issues) = Plan::of(baseline, running, before);
    let mut args = vec!["show", "--all", PROPERTIES];
    args.extend(plan.units.keys().chain(plan.gateways.keys()).copied());
    let seen = Seen {
        lamp: lamp(),
        list: query(&[
            "list-units",
            "--no-legend",
            "--state=active,activating,reloading,deactivating",
        ]),
        updater_alone: matches!(
            updater_only(Path::new("/sys/fs/cgroup/lampos.slice"), updater),
            Ok(true)
        ),
        shown: query(&args),
        // Read after sampling systemd: a pending change or stale drop-in
        // cannot authorize a skipped Bridge.
        kit: baseline.settings.verify_kit(Path::new("/")),
        links: plan
            .enabled
            .iter()
            .map(|&name| {
                let link = format!("{}multi-user.target.wants/{name}", install::UNITS);
                let ok = fs::read_link(link).is_ok_and(|p| {
                    p == Path::new("..").join(name) || p == Path::new(install::UNITS).join(name)
                });
                (name, ok)
            })
            .collect(),
        parts: health(Some(cut)),
    };
    issues.extend(judge(
        &plan,
        &seen,
        |name, text, row| loaded(name, text, row, genuine),
        check,
        |name, text, row, required| {
            if required {
                gateway(name, text, row, genuine, ready)
            } else {
                loaded(name, text, row.ok_or("gateway absent")?, genuine)
            }
        },
    ));
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lamp after the start where every check passes, for [`judge`].
    fn judged(before: &Before, change: impl FnOnce(&mut Plan, &mut Seen)) -> Vec<String> {
        let gateway = "pai-hermes-gateway.service";
        let mut plan = Plan {
            units: [
                ("pai.target", ""),
                ("pai-voice.service", ""),
                ("pai-records.timer", ""),
            ]
            .into(),
            gateways: [(gateway, "")].into(),
            enabled: vec![gateway],
            idle: ["pai-records.timer".to_owned()].into(),
            before,
            region_watch: false,
        };
        let mut seen = Seen {
            lamp: Ok(()),
            list: Ok(
                "pai.target loaded active active\npai-voice.service loaded active running\n".into(),
            ),
            updater_alone: true,
            shown: Ok(format!(
                "Id=pai.target\n\nId=pai-voice.service\n\nId=pai-records.timer\nActiveState=inactive\n\nId={gateway}\n"
            )),
            kit: Ok(false),
            links: [(gateway, true)].into(),
            parts: Ok(["voice".to_owned(), "expression".to_owned()].into()),
        };
        change(&mut plan, &mut seen);
        let stale = |name: &str| {
            if name.starts_with("stale-") {
                Err("missing, changed or stale unit")
            } else {
                Ok(())
            }
        };
        judge(
            &plan,
            &seen,
            |name, _, _| stale(name),
            |name, _, _, _, _| stale(name),
            |name, _, row, _| {
                row.ok_or("selected gateway absent")
                    .and_then(|_| stale(name))
            },
        )
    }

    fn before() -> Before {
        let mut before = Before::default();
        before.live.insert("lamp-voice.service".into());
        before
            .parts
            .extend(["voice", "expression"].map(String::from));
        before
    }

    /// The Lead's item 2 on #9961: every check after the start is said,
    /// one issue each, and none stops the next. Each becomes a kept line.
    #[test]
    fn every_check_after_the_start_is_said_and_none_stops_the_next() {
        let before = before();
        assert!(judged(&before, |_, _| ()).is_empty());
        let one = |change: &dyn Fn(&mut Plan, &mut Seen), said: &str| {
            let issues = judged(&before, |plan, seen| change(plan, seen));
            assert!(issues.iter().any(|i| i == said), "{said} not in {issues:?}");
        };
        // The lamp's own markers.
        one(
            &|_, s| s.lamp = Err("setup marker missing".into()),
            "lamp markers: setup marker missing",
        );
        // A legacy unit still in the live graph.
        one(
            &|_, s| {
                s.list = Ok(
                    "pai.target loaded active active\nlamp-voice.service loaded active running\n"
                        .into(),
                )
            },
            "legacy product unit: still present in live graph",
        );
        // The updater not alone in the old slice.
        one(
            &|_, s| s.updater_alone = false,
            "legacy slice: cannot prove only the verified updater remains in it",
        );
        // A dormant unit gone live.
        one(
            &|_, s| {
                s.list = Ok(
                    "pai.target loaded active active\npai-records.timer loaded active waiting\n"
                        .into(),
                )
            },
            "pai-records.timer: previously dormant unit is live",
        );
        // A duplicate or aliased unit.
        one(
            &|_, s| s.shown = Ok("Id=pai.target\n\nId=pai.target\n".into()),
            "pai.target: duplicate or aliased unit",
        );
        // A redirected gateway activation link.
        one(
            &|_, s| s.links = [("pai-hermes-gateway.service", false)].into(),
            "pai-hermes-gateway.service: missing or redirected gateway activation",
        );
        // loaded() failing on a unit.
        one(
            &|p, s| {
                p.units.insert("stale-unit.service", "");
                let shown = s.shown.clone().unwrap();
                s.shown = Ok(format!("{shown}\nId=stale-unit.service\n"));
            },
            "stale-unit.service: missing, changed or stale unit",
        );
        // The product target absent from the live graph.
        one(
            &|_, s| s.list = Ok(String::new()),
            "pai.target: absent from live graph",
        );
        // The voice part never reporting.
        one(
            &|_, s| s.parts = Ok(["expression".to_owned()].into()),
            "voice: previously healthy, now missing or degraded",
        );
        // systemd unreadable: said, and the health parts still judged.
        let issues = judged(&before, |_, s| {
            s.shown = Err("systemctl failed".into());
            s.parts = Ok(BTreeSet::new());
        });
        assert!(issues.contains(&"unit states: systemctl failed".to_owned()));
        assert!(issues.contains(&"voice: previously healthy, now missing or degraded".to_owned()));
        // Everything at once: each is said, none stops the next.
        let all = judged(&before, |p, s| {
            s.lamp = Err("setup marker missing".into());
            s.list = Ok("lamp-voice.service loaded active running\npai-records.timer loaded active waiting\n".into());
            s.updater_alone = false;
            s.shown = Ok("Id=pai.target\n\nId=pai.target\n\nId=stale-unit.service\n".into());
            p.units.insert("stale-unit.service", "");
            s.links = [("pai-hermes-gateway.service", false)].into();
            s.parts = Ok(BTreeSet::new());
        });
        for said in [
            "lamp markers: setup marker missing",
            "pai.target: absent from live graph",
            "legacy product unit: still present in live graph",
            "pai-records.timer: previously dormant unit is live",
            "legacy slice: cannot prove only the verified updater remains in it",
            "pai.target: duplicate or aliased unit",
            "pai-hermes-gateway.service: missing or redirected gateway activation",
            "pai-hermes-gateway.service: selected gateway absent",
            "stale-unit.service: missing, changed or stale unit",
            "voice: previously healthy, now missing or degraded",
            "expression: previously healthy, now missing or degraded",
        ] {
            assert!(all.iter().any(|i| i == said), "{said} not in {all:?}");
        }
    }

    #[test]
    fn every_previously_healthy_part_missing_is_named() {
        let mut before = Before::default();
        before
            .parts
            .extend(["voice", "body", "selftest"].map(String::from));
        let now = ["voice".to_owned()].into();
        assert_eq!(before.missing(&now), ["body", "selftest"]);
        assert!(
            before
                .missing(&["voice", "body", "selftest"].map(String::from).into())
                .is_empty()
        );
    }

    #[test]
    fn without_body_keeps_everything_but_body() {
        let mut before = Before::default();
        before
            .live
            .extend(["lamp-voice.service", crate::round::BODY_UNIT].map(String::from));
        before.completed.insert(crate::round::BODY_UNIT.into());
        before.parts.extend(["voice", "body"].map(String::from));
        let rest = before.without_body();
        assert_eq!(rest.live, ["lamp-voice.service".to_owned()].into());
        assert!(rest.completed.is_empty());
        assert_eq!(rest.parts, ["voice".to_owned()].into());
        assert!(rest.compare(&["voice".to_owned()].into()).is_ok());
        assert!(before.compare(&["voice".to_owned()].into()).is_err());
    }
    use pai_msgs::HealthItem;

    const RUN: &str = "Id=pai-body.service\nActiveState=active\nSubState=running\nMainPID=32\nConditionResult=yes\nResult=success\nNRestarts=0";
    const DEAD: &str = "Id=pai-waking.service\nActiveState=inactive\nSubState=dead\nMainPID=0\nConditionResult=yes\nResult=success\nNRestarts=0\nExecMainStatus=0";

    #[test]
    fn selected_gateway_requires_its_loaded_variant_live_pid_and_ready_endpoint() {
        let variants = [Variant::Hermes(true), Variant::OnePath(true)];
        for variant in variants {
            let (old, name, text) = variant.unit();
            let links = [format!("multi-user.target.wants/{old}")];
            let required = selected(&variants, &links).unwrap();
            assert_eq!(required.len(), 1);
            assert_eq!(required[name], text);
            let run = format!(
                "Id={name}\nActiveState=active\nSubState=running\nMainPID=42\nConditionResult=yes\nResult=success\nNRestarts=0\nLoadState=loaded\nFragmentPath=/etc/systemd/system/{name}\nNeedDaemonReload=no\nDropInPaths="
            );
            let test = |row: Option<&str>, ok: bool| {
                gateway(
                    name,
                    text,
                    row,
                    |_, actual| actual == text,
                    |n| n == name && ok,
                )
            };
            assert!(test(None, true).is_err());
            let skipped = run
                .replace("active", "inactive")
                .replace("running", "dead")
                .replace("=42", "=0")
                .replace("=yes", "=no");
            assert!(test(Some(&skipped), true).is_err());
            assert!(test(Some(&run.replace("loaded", "not-found")), true).is_err());
            assert!(test(Some(&run), false).is_err());
            assert!(gateway(name, text, Some(&run), |_, _| false, |_| true).is_err());
            test(Some(&run), true).unwrap();
        }
    }

    #[test]
    fn installed_but_disabled_gateway_does_not_have_to_run() {
        let variants = [Variant::Hermes(false), Variant::OpenClaw, Variant::Start];
        let links = ["multi-user.target.wants/lamp-skill-start-dir.service".into()];
        assert!(selected(&variants, &links).unwrap().is_empty());
        assert!(
            selected(
                &[],
                &["multi-user.target.wants/lamp-hermes-gateway.service".into()]
            )
            .is_err()
        );
    }

    #[test]
    fn only_the_fixed_chain_can_keep_legacy_ids() {
        assert!(!legacy(
            "pai-body.service loaded active running\nlamp-update.service loaded active running\nlamp-update-back.timer loaded active waiting"
        ));
        assert!(legacy("  lamp-body.service loaded active running"));
        assert!(!legacy("lamp-update-fake.service loaded active running"));
        assert!(!legacy(
            "lamp-resize-once.service loaded failed failed\nsmartmontools.service loaded failed failed\nrpc_pipefs.mount loaded failed failed"
        ));
        assert!(legacy("lamp-app@weather.service loaded active running"));
        assert!(legacy("lampos.target loaded active active"));
        assert!(legacy("lampos-setup-done.path loaded active waiting"));
        assert!(!legacy("lampos-parts.slice loaded active active"));
    }

    #[test]
    fn active_legacy_containers_require_the_verified_updater_alone() {
        let list = "lampos.slice loaded active active\nlampos-parts.slice loaded active active\nlampos-voice.slice loaded active active\nlamp-update.service loaded active running";
        assert!(!legacy(list));
        assert!(legacy(&format!(
            "{list}\nlamp-voice.service loaded active running"
        )));
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        let parts = base.join("lampos-parts.slice");
        let service = parts.join("lamp-update.service");
        let voice = base.join("lampos-voice.slice");
        fs::create_dir_all(&service).unwrap();
        fs::create_dir(&voice).unwrap();
        for dir in [base, &parts] {
            fs::write(dir.join("cgroup.procs"), "").unwrap();
        }
        fs::write(service.join("cgroup.procs"), "42\n").unwrap();
        let check = || matches!(updater_only(base, 42), Ok(true));
        assert!(!check());
        let events = voice.join("cgroup.events");
        for invalid in ["", "populated 1", "populated 0\npopulated 1", "frozen 0"] {
            fs::write(&events, invalid).unwrap();
            assert!(!check());
        }
        fs::write(&events, "populated 0\nfrozen 0\n").unwrap();
        assert!(check());
        assert!(!updater_only(base, 41).unwrap());
        for dir in [base, &parts, &service] {
            let file = dir.join("cgroup.procs");
            let original = fs::read(&file).unwrap();
            fs::write(&file, "42\n43\n").unwrap();
            assert!(!check());
            fs::write(&file, original).unwrap();
            let extra = dir.join("leftover");
            fs::create_dir(&extra).unwrap();
            fs::write(extra.join("cgroup.events"), "populated 1\n").unwrap();
            assert!(!check());
            fs::write(extra.join("cgroup.events"), "populated 0\n").unwrap();
            assert!(check());
        }
    }

    #[test]
    fn only_the_shipped_voice_fault_hook_on_the_legacy_alias_is_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let file = root.join(&VOICE_KEEP[1..]);
        let name = "pai-voice.service";
        let check = || known_override_at(root, name, VOICE_KEEP);
        let stock = fs::read("tests/fixtures/21233/lamp-fault-keep.conf.fixture").unwrap();
        let shipped = crate::image::shipped_from(crate::image::SHIPPED).unwrap();
        assert!(!shipped.is_empty());
        for paths in shipped.values() {
            assert!(paths[VOICE_KEEP].iter().any(|sha| sha == VOICE_KEEP_SHA));
        }
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        assert!(!check());
        fs::write(&file, &stock).unwrap();
        let exit = "/etc/systemd/system/pai-voice.service.d/exit-note.conf";
        let note = root.join(&exit[1..]);
        fs::create_dir_all(note.parent().unwrap()).unwrap();
        fs::write(&note, install::EXIT_NOTE).unwrap();
        let both = || {
            [VOICE_KEEP, exit]
                .iter()
                .all(|path| known_override_at(root, name, path))
        };
        assert!(both());
        fs::write(&note, "changed").unwrap();
        assert!(!both());
        fs::write(&note, install::EXIT_NOTE).unwrap();
        assert!(!known_override_at(root, "pai-body.service", VOICE_KEEP));
        // The new product's own hook from a round before a return, as
        // shipped (`robots/lamp/rootfs`) and no other bytes.
        if let Some(rootfs) = crate::repo_file::path("robots/lamp/rootfs") {
            let own = root.join(&PAI_VOICE_KEEP[1..]);
            fs::create_dir_all(own.parent().unwrap()).unwrap();
            fs::write(&own, "[Service]\n").unwrap();
            assert!(!known_override_at(root, name, PAI_VOICE_KEEP));
            fs::copy(rootfs.join(&PAI_VOICE_KEEP[1..]), &own).unwrap();
            assert!(known_override_at(root, name, PAI_VOICE_KEEP));
            assert!(!known_override_at(root, "pai-body.service", PAI_VOICE_KEEP));
            fs::remove_file(&own).unwrap();
        }
        for other in [
            VOICE_KEEP.replace("lamp-voice", "pai-voice"),
            VOICE_KEEP.replace("/etc/", "/run/"),
            VOICE_KEEP.replace("lamp-fault", "other-fault"),
        ] {
            let copy = root.join(&other[1..]);
            fs::create_dir_all(copy.parent().unwrap()).unwrap();
            fs::write(copy, &stock).unwrap();
            assert!(!known_override_at(root, name, &other));
        }
        fs::write(&file, &stock[1..]).unwrap();
        assert!(!check());
        let copy = root.join("copy");
        fs::write(&copy, stock).unwrap();
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(copy, &file).unwrap();
        assert!(!check());
    }

    #[test]
    fn repeated_properties_or_unreviewed_overrides_do_not_prove_health() {
        assert!(decision(&format!("{RUN}\nId=pai-body.service"), "").is_err());
        assert!(!known_override("pai-body.service", pai_msgs::kit::FLAG));
        assert!(!known_override(
            "pai-control.service",
            "/run/systemd/system/pai-control.service.d/developer.conf"
        ));
        assert!(!known_override(
            "pai-control.service",
            "/etc/systemd/system/pai-control.service.d/extra.conf"
        ));
    }

    #[test]
    fn repeated_checks_include_the_generated_start_directory() {
        let (old, name, text) = Variant::Start.unit();
        assert_eq!(observed(&[Variant::Start])[name], text);
        assert!(!observed(&[]).contains_key(name));
        let before = Before {
            live: BTreeSet::from([old.into()]),
            ..Before::default()
        };
        assert!(before.required(name));
        let dead = format!(
            "{}\nExecMainStartTimestampMonotonic=32",
            DEAD.replace("pai-waking.service", name)
        );
        let live = dead
            .replace("=inactive", "=active")
            .replace("=dead", "=exited");
        assert_eq!(decision(&live, text), Ok(0));
        assert!(decision(&dead, text).is_err());
    }

    #[test]
    fn a_disabled_bridge_needs_a_clean_condition_skip() {
        let off = DEAD
            .replace("waking", "bridge")
            .replace("success", "exec-condition");
        let bookworm = off.replace("ConditionResult=yes", "ConditionResult=no");
        assert!(bridge_choice(&bookworm, false).is_ok());
        assert!(bridge_choice(&bookworm, true).is_err());
        assert!(bridge_choice(&RUN.replace("body", "bridge"), true).is_ok());
        let path_skip = DEAD.replace("waking", "bridge").replace("=yes", "=no");
        assert!(bridge_choice(&off, false).is_ok());
        assert!(bridge_choice(&path_skip, false).is_ok());
        assert!(bridge_choice(&path_skip, true).is_err());
        assert!(bridge_choice(&off, true).is_err());
        for invalid in [
            bookworm.replace("ConditionResult=no", "ConditionResult=unknown"),
            bookworm.replace("exec-condition", "exit-code"),
            bookworm.replace("MainPID=0", "MainPID=42"),
            bookworm.replace("NRestarts=0", "NRestarts=1"),
            bookworm.replace("inactive", "failed"),
            bookworm.replace("dead", "running"),
            off.replace("exec-condition", "exit-code"),
            off.replace("NRestarts=0", "NRestarts=1"),
            off.replace("MainPID=0", "MainPID=42"),
            RUN.replace("body", "bridge"),
        ] {
            assert!(bridge_choice(&invalid, false).is_err());
        }
    }

    #[test]
    fn a_substitute_fragment_cannot_prove_health() {
        let row = format!(
            "{RUN}\nLoadState=loaded\nFragmentPath=/run/systemd/system/pai-body.service\nNeedDaemonReload=no\nDropInPaths="
        );
        assert_eq!(
            check("pai-body.service", "", &row, true, true),
            Err("missing, changed or stale unit")
        );
    }

    #[test]
    fn the_target_and_activation_units_must_be_live() {
        let target = "Id=pai.target\nActiveState=active\nSubState=active\nConditionResult=yes";
        assert_eq!(decision(target, ""), Ok(0));
        assert!(decision(&target.replace("=active", "=inactive"), "").is_err());
        let socket = "Id=pai-eyes-camera.socket\nActiveState=active\nSubState=listening\nConditionResult=yes\nResult=success";
        assert_eq!(decision(socket, ""), Ok(0));
        assert!(decision(&socket.replace("listening", "dead"), "").is_err());
    }

    #[test]
    fn no_credit_for_restart_hold_or_an_absent_device() {
        assert_eq!(decision(RUN, ""), Ok(32));
        assert!(decision(&RUN.replace("NRestarts=0", "NRestarts=1"), "").is_err());
        assert!(decision(&RUN.replace("MainPID=32", "MainPID=0"), "").is_err());
        assert!(decision(&format!("{RUN}\nStatusText={}private", judge::HELD), "").is_err());
        let skipped = DEAD.replace("waking", "body").replace("=yes", "=no");
        assert!(decision(&skipped, "").is_err());
        assert!(decision(&skipped.replace("body", "cloud"), "").is_err());
        assert!(decision(&DEAD.replace("waking", "cloud"), "").is_err());
    }

    #[test]
    fn a_clean_exit_needs_evidence_that_the_program_ran() {
        assert!(decision(DEAD, "").is_err());
        let ran = format!("{DEAD}\nExecMainStartTimestampMonotonic=456");
        assert_eq!(decision(&ran, ""), Ok(0));
        assert!(decision(&ran.replace("waking", "voice"), "").is_err());
        assert!(decision(&ran.replace("Status=0", "Status=2"), "").is_err());
    }

    #[test]
    fn intent_survives_failure_and_restart_without_promoting_them_to_healthy() {
        let (root, state, _) = super::super::tests::fixture();
        let mut baseline = super::super::capture(root.path(), &state).unwrap();
        let mut originals = baseline.originals(root.path()).unwrap();
        baseline.variants.push(Variant::OpenClaw);
        originals.insert(Variant::OpenClaw.unit().0.into(), String::new());
        for part in ["air-clock", "body", "control", "health"] {
            baseline
                .enabled
                .push(format!("lampos.target.wants/lamp-{part}.service"));
        }
        let rows = baseline
            .independent()
            .iter()
            .map(|name| {
                let (active, sub) = match name.as_str() {
                    "lamp-health.service" | "lamp-voice.service" => ("active", "running"),
                    "lamp-air-clock.service" => ("failed", "failed"),
                    "lamp-body.service" => ("activating", "auto-restart"),
                    _ => ("inactive", "dead"),
                };
                format!("Id={name}\nLoadState=loaded\nActiveState={active}\nSubState={sub}")
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let (intent, before) = snapshot(&baseline, &originals, &rows).unwrap();
        for part in [
            "air-clock",
            "body",
            "control",
            "apps-folders",
            "voice",
            "waking",
        ] {
            assert!(intent.contains(&format!("lamp-{part}.service")));
        }
        assert!(!intent.contains(Variant::OpenClaw.unit().0));
        assert!(before.required("pai-voice.service"));
        assert!(!before.required("pai-air-clock.service"));
        assert!(!before.required("pai-body.service"));
        assert!(
            snapshot(
                &baseline,
                &originals,
                &rows.replace("Id=lamp-body.service", "Id=lamp-health.service")
            )
            .is_err()
        );
    }

    #[test]
    fn selftest_age_is_since_the_run_and_does_not_expire_the_result() {
        for age_ms in [4000, 60000] {
            let mut report = Health {
                level: Level::Ok,
                message: String::new(),
                missing: vec![],
                quiet_ms: 0,
                items: vec![HealthItem {
                    name: "selftest".into(),
                    level: Level::Ok,
                    message: String::new(),
                    age_ms,
                }],
            };
            let before = Before {
                parts: diagnostics(&report).unwrap(),
                ..Before::default()
            };
            report.items[0].age_ms = 65000;
            assert!(before.compare(&diagnostics(&report).unwrap()).is_ok());
            report.level = Level::Error;
            report.items[0].level = Level::Error;
            assert!(before.compare(&diagnostics(&report).unwrap()).is_err());
            report.level = Level::Ok;
            report.items.clear();
            assert!(before.compare(&diagnostics(&report).unwrap()).is_err());
        }
    }

    #[test]
    fn only_previously_ok_parts_must_stay_fresh_and_ok() {
        let mut report = Health {
            level: Level::Warn,
            message: String::new(),
            missing: vec!["eyes".into()],
            quiet_ms: 0,
            items: vec![
                HealthItem {
                    name: "air".into(),
                    level: Level::Warn,
                    message: String::new(),
                    age_ms: 1,
                },
                HealthItem {
                    name: "voice".into(),
                    level: Level::Ok,
                    message: String::new(),
                    age_ms: 1,
                },
            ],
        };
        let before = Before {
            parts: diagnostics(&report).unwrap(),
            ..Before::default()
        };
        assert_eq!(before.parts, BTreeSet::from(["voice".into()]));
        assert!(before.compare(&diagnostics(&report).unwrap()).is_ok());
        report.items[1].age_ms = 6000;
        assert!(before.compare(&diagnostics(&report).unwrap()).is_err());
        report.items[1].age_ms = 1;
        report.items[1].level = Level::Warn;
        assert!(before.compare(&diagnostics(&report).unwrap()).is_err());
        report.items.pop();
        assert!(before.compare(&diagnostics(&report).unwrap()).is_err());
        report.items.push(report.items[0].clone());
        assert!(diagnostics(&report).is_err());
    }
}
