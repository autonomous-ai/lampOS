//! Read-only proof of the switched lamp on this boot. Never replace hardware
//! units or quote status text, journal lines, or bus messages in the report.
use super::{Baseline, generated::Variant};
use crate::{hermes_gateway, install, judge, openclaw_install, regular_file, unit, world};
use pai_bus::Bus;
use pai_msgs::{Health, Level};
use pai_robot_file::{PARTS_DIR, Part, RobotFile};
use std::{collections::BTreeMap, fs, path::Path, process::Command, time::Duration};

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
            (id.starts_with("lamp-") || id.starts_with("lampos-") || id == "lampos.target")
                && !matches!(
                    id,
                    "lamp-update.service"
                        | "lamp-update-apply.service"
                        | "lamp-update-back.service"
                        | "lamp-update-back.timer"
                        | "lampos-parts.slice"
                )
        })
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

// Pairing, local speech and developer access are optional. Required setup
// files, hardware and programs must never be excused as condition skips.
fn optional(text: &str) -> Result<bool, &'static str> {
    for path in text
        .lines()
        .filter_map(|l| l.strip_prefix("ConditionPathExists="))
    {
        match path {
            "!/var/lib/pai-setup/done" => return Ok(true),
            "/etc/pai/setup/backend.json"
            | "/etc/pai/voice/credential"
            | "/etc/pai/voice/own/phonon.voice"
            | "/etc/wpa_supplicant/wpa_supplicant-wlan0.conf.lamp-previous"
                if !Path::new(path)
                    .try_exists()
                    .map_err(|_| "condition unreadable")? =>
            {
                return Ok(true);
            }
            _ => {}
        }
    }
    Ok(false)
}

fn field<'a>(row: &'a str, key: &str) -> Option<&'a str> {
    let mut values = row
        .lines()
        .filter_map(|l| l.split_once('='))
        .filter_map(|(k, v)| (k == key).then_some(v));
    let first = values.next()?;
    values.next().is_none().then_some(first)
}

fn decision(row: &str, text: &str, skip: bool) -> Result<u32, &'static str> {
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
    if skip && state.skipped_by_condition() && sub == "dead" {
        return Ok(0);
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

// systemd merges overrides from the old alias too. Only the reserved
// exit hook and exact settings written by the product are acceptable.
fn known_override(name: &str, path: &str) -> bool {
    let Some((unit, file)) = path
        .strip_prefix(install::UNITS)
        .and_then(|p| p.split_once(".d/"))
    else {
        return false;
    };
    if unit != name && unit != name.replacen("pai-", "lamp-", 1) {
        return false;
    }
    match (name, file) {
        (_, "exit-note.conf") if install::EXIT_NOTE_UNITS.contains(&name) => {
            genuine(path, install::EXIT_NOTE)
        }
        ("pai-control.service", "agent.conf") => genuine(path, pai_msgs::local_agent::DROPIN_TEXT),
        ("pai-control.service", "developer.conf") => {
            fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
                && pai_msgs::kit::read(Path::new(path), 0).is_ok()
        }
        ("pai-peek.service", "monitor.conf") => {
            genuine(path, "[Service]\nEnvironment=PAI_PEEK=monitor\n")
                || genuine(path, "[Service]\nEnvironment=LAMP_PEEK=monitor\n")
        }
        _ => false,
    }
}

// With an explicit Off, systemd reports an ExecCondition skip. A failed
// check, pending change or stopped service is not evidence of that choice.
fn bridge_off(row: &str) -> bool {
    field(row, "ActiveState") == Some("inactive")
        && field(row, "SubState") == Some("dead")
        && field(row, "MainPID") == Some("0")
        && field(row, "NRestarts") == Some("0")
        && matches!(
            (field(row, "ConditionResult"), field(row, "Result")),
            (Some("yes"), Some("exec-condition")) | (Some("no"), Some("success"))
        )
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

fn check(name: &str, text: &str, row: &str) -> Result<(), &'static str> {
    loaded(name, text, row, genuine)?;
    if name == "pai-bridge.service" {
        let flag = Path::new(pai_msgs::kit::FLAG);
        if flag
            .with_file_name("developer.pending")
            .try_exists()
            .map_err(|_| "kit state unreadable")?
        {
            return Err("kit change pending");
        }
        if !pai_msgs::kit::read(flag, 0).map_err(|_| "invalid kit state")? {
            return if bridge_off(row) {
                Ok(())
            } else {
                Err("bridge inconsistent with owner setting")
            };
        }
    }
    let pid = decision(row, text, optional(text)?)?;
    if pid != 0 {
        let program = unit::linked_program(text, Path::new("/")).ok_or("missing product link")?;
        let expected = Path::new(&program.folder()).join(&program.binary);
        if fs::read_link(format!("/proc/{pid}/exe")).ok().as_ref() != Some(&expected) {
            return Err("wrong or vanished executable");
        }
    }
    Ok(())
}

fn diagnostics(report: &Health, text: &str) -> Result<(), String> {
    report.check().map_err(|_| "invalid health report")?;
    let command = text
        .lines()
        .find_map(|line| line.strip_prefix("ExecStart="))
        .ok_or("missing health command")?;
    let mut expected = command
        .split_ascii_whitespace()
        .zip(command.split_ascii_whitespace().skip(1))
        .filter_map(|(flag, name)| (flag == "--expect").then_some(name))
        .peekable();
    if expected.peek().is_none() {
        return Err("health unit has no expected parts".into());
    }
    for name in expected {
        let mut items = report.items.iter().filter(|i| i.name == name);
        if !items
            .next()
            .is_some_and(|i| i.level == Level::Ok && i.age_ms <= 5000)
            || items.next().is_some()
        {
            return Err(format!("missing or unhealthy diagnostic: {name}"));
        }
    }
    if report.level != Level::Ok || report.quiet_ms != 0 || !report.missing.is_empty() {
        return Err("health not OK".into());
    }
    Ok(())
}

fn health(text: &str) -> Result<(), String> {
    let bus = Bus::new("/run/pai-bus").map_err(|_| "bus unavailable")?;
    let message = bus
        .latest(Health::TOPIC)
        .ok()
        .flatten()
        .filter(|m| {
            !m.expired
                && m.header.source == "health"
                && m.header.type_name.as_deref() == Some(Health::TYPE)
                && m.header.expires_ms == Health::declaration().lifespan_ms
        })
        .ok_or("no fresh robot/health")?;
    diagnostics(&message.parse().map_err(|_| "invalid robot/health")?, text)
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
    if decision(row, text, false)? <= 1 || !probe(name) {
        return Err("selected gateway not ready");
    }
    Ok(())
}

/// One observation after the selected units have started. The caller
/// owns the startup deadline, repeated samples and recovery decision.
pub fn verify(
    baseline: &Baseline,
    running: &std::collections::BTreeSet<String>,
) -> Result<(), String> {
    lamp()?;
    let list = query(&[
        "list-units",
        "--no-legend",
        "--state=active,activating,reloading,deactivating,failed",
    ])?;
    if !list
        .lines()
        .any(|line| line.split_whitespace().next() == Some("pai.target"))
    {
        return Err("pai.target absent from live graph".into());
    }
    if legacy(&list) {
        return Err("legacy product unit still present in live graph".into());
    }
    // Socket templates and timer jobs do not run continuously. Check
    // their activation units, and reject any failed triggered instance.
    let mut issues = Vec::new();
    if list.lines().any(|l| {
        l.trim_start().starts_with("pai-") && l.split_whitespace().nth(2) == Some("failed")
    }) {
        issues.push("failed product units in live graph".to_owned());
    }
    let units: BTreeMap<_, _> = install::PRODUCT
        .iter()
        .copied()
        .filter(|(name, _)| {
            *name == "pai.target"
                || (name.starts_with("pai-")
                    && !name.ends_with(".slice")
                    && !name.contains('@')
                    && !matches!(*name, "pai-selftest.service" | "pai-records.service"))
        })
        .collect();
    if !units.contains_key("pai.target") {
        return Err("missing product target".into());
    }
    let mut idle = std::collections::BTreeSet::new();
    for old in baseline.independent().difference(running) {
        let suffix = old
            .strip_prefix("lamp-")
            .or_else(|| old.strip_prefix("lampos-"))
            .ok_or("bad saved activation name")?;
        idle.insert(format!("pai-{suffix}"));
    }
    if list
        .lines()
        .filter_map(|row| row.split_whitespace().next())
        .any(|name| idle.contains(name))
    {
        return Err("previously dormant unit is live".into());
    }
    let enabled = selected(&baseline.variants, &baseline.enabled)?;
    let gateways: BTreeMap<_, _> = baseline
        .variants
        .iter()
        .map(|v| v.unit())
        .filter(|(old, _, _)| old.ends_with("-gateway.service") && running.contains(*old))
        .map(|(_, name, text)| (name, text))
        .collect();
    let mut args = vec!["show", "--all", PROPERTIES];
    args.extend(units.keys().chain(gateways.keys()).copied());
    let shown = query(&args)?;
    let mut rows = BTreeMap::new();
    for row in shown.trim().split("\n\n") {
        let id = field(row, "Id").ok_or("unit with no ID")?;
        if rows.insert(id, row).is_some() {
            return Err("duplicate or aliased unit".into());
        }
    }
    for &name in enabled.keys() {
        let link = format!("{}multi-user.target.wants/{name}", install::UNITS);
        if !fs::read_link(link).is_ok_and(|p| {
            p == Path::new("..").join(name) || p == Path::new(install::UNITS).join(name)
        }) {
            return Err(format!("{name}: missing or redirected gateway activation"));
        }
    }
    for (&name, &text) in &gateways {
        gateway(name, text, rows.get(name).copied(), genuine, ready)
            .map_err(|why| format!("{name}: {why}"))?;
    }
    for (&name, &text) in &units {
        if let Err(reason) = rows.get(name).ok_or("not loaded").and_then(|row| {
            if idle.contains(name) {
                loaded(name, text, row, genuine)?;
                return (field(row, "ActiveState") == Some("inactive")
                    && field(row, "MainPID").is_none_or(|pid| pid == "0")
                    && field(row, "Result").is_none_or(|result| result == "success"))
                .then_some(())
                .ok_or("dormant member changed state");
            }
            check(name, text, row)
        }) {
            issues.push(format!("{name}: {reason}"));
        }
    }
    if let Err(reason) = health(
        units
            .get("pai-health.service")
            .ok_or("missing health unit")?,
    ) {
        issues.push(reason);
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(legacy("lamp-update-fake.service loaded active running"));
        assert!(legacy("lampos.target loaded active active"));
        assert!(legacy("lampos-setup-done.path loaded active waiting"));
        assert!(!legacy("lampos-parts.slice loaded active active"));
    }

    #[test]
    fn repeated_properties_or_unreviewed_overrides_do_not_prove_health() {
        assert!(decision(&format!("{RUN}\nId=pai-body.service"), "", false).is_err());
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
    fn setup_requirements_are_not_optional_after_migration() {
        for path in [
            "/etc/pai/setup/serve.json",
            "/etc/pai/setup/reset-plan.json",
            "/var/lib/pai-setup/done",
        ] {
            assert!(!optional(&format!("ConditionPathExists={path}")).unwrap());
        }
        assert!(optional("ConditionPathExists=!/var/lib/pai-setup/done").unwrap());
    }

    #[test]
    fn a_disabled_bridge_needs_a_clean_condition_skip() {
        let off = DEAD
            .replace("waking", "bridge")
            .replace("success", "exec-condition");
        assert!(bridge_off(&off));
        assert!(bridge_off(
            &DEAD.replace("waking", "bridge").replace("=yes", "=no")
        ));
        assert!(!bridge_off(&off.replace("exec-condition", "exit-code")));
        assert!(!bridge_off(&off.replace("NRestarts=0", "NRestarts=1")));
        assert!(!bridge_off(&off.replace("MainPID=0", "MainPID=42")));
        assert!(!bridge_off(&RUN.replace("body", "bridge")));
    }

    #[test]
    fn a_substitute_fragment_cannot_prove_health() {
        let row = format!(
            "{RUN}\nLoadState=loaded\nFragmentPath=/run/systemd/system/pai-body.service\nNeedDaemonReload=no\nDropInPaths="
        );
        assert_eq!(
            check("pai-body.service", "", &row),
            Err("missing, changed or stale unit")
        );
    }

    #[test]
    fn the_target_and_activation_units_must_be_live() {
        let target = "Id=pai.target\nActiveState=active\nSubState=active\nConditionResult=yes";
        assert_eq!(decision(target, "", false), Ok(0));
        assert!(decision(&target.replace("=active", "=inactive"), "", false).is_err());
        let socket = "Id=pai-eyes-camera.socket\nActiveState=active\nSubState=listening\nConditionResult=yes\nResult=success";
        assert_eq!(decision(socket, "", false), Ok(0));
        assert!(decision(&socket.replace("listening", "dead"), "", false).is_err());
    }

    #[test]
    fn no_credit_for_restart_hold_or_an_absent_device() {
        assert_eq!(decision(RUN, "", false), Ok(32));
        assert!(decision(&RUN.replace("NRestarts=0", "NRestarts=1"), "", false).is_err());
        assert!(decision(&RUN.replace("MainPID=32", "MainPID=0"), "", false).is_err());
        assert!(
            decision(
                &format!("{RUN}\nStatusText={}private", judge::HELD),
                "",
                false
            )
            .is_err()
        );
        let skipped = DEAD.replace("waking", "body").replace("=yes", "=no");
        assert!(decision(&skipped, "", false).is_err());
        assert_eq!(decision(&skipped.replace("body", "cloud"), "", true), Ok(0));
        assert!(decision(&DEAD.replace("waking", "cloud"), "", true).is_err());
    }

    #[test]
    fn a_clean_exit_needs_evidence_that_the_program_ran() {
        assert!(decision(DEAD, "", false).is_err());
        let ran = format!("{DEAD}\nExecMainStartTimestampMonotonic=456");
        assert_eq!(decision(&ran, "", false), Ok(0));
        assert!(decision(&ran.replace("waking", "voice"), "", false).is_err());
        assert!(decision(&ran.replace("Status=0", "Status=2"), "", false).is_err());
    }

    #[test]
    fn even_an_ok_report_must_have_every_expected_part() {
        let command = "ExecStart=health --expect body --expect voice";
        let mut report = Health {
            level: Level::Ok,
            message: String::new(),
            items: Vec::new(),
            missing: Vec::new(),
            quiet_ms: 0,
        };
        for name in ["body", "voice"] {
            assert!(diagnostics(&report, command).is_err());
            report.items.push(HealthItem {
                name: name.into(),
                level: Level::Ok,
                message: String::new(),
                age_ms: 1,
            });
        }
        assert!(diagnostics(&report, command).is_ok());
        report.items[0].age_ms = 6000;
        assert!(diagnostics(&report, command).is_err());
    }
}
