//! Kept switch and explicit post-commit restore in a disposable guest.
//! The marker, compiled envelope pin, signature, updater and grant checks
//! are shared with guest-rollback. No command here ships with lamp-update.
#[path = "guest/common.rs"]
mod common;
#[path = "guest/health.rs"]
mod health;
#[path = "guest/programs.rs"]
mod programs;
#[path = "guest/settings.rs"]
mod settings;

use common::{Guest, mounts, proof};
use pai_update::{
    manifest::{self, Manifest},
    migration::{catalog, people::Proof},
    records::{self, Build, State},
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Baseline {
    candidate: Build,
    boot: String,
    enabled: Vec<String>,
    inventory: String,
    key: [u8; 32],
    people: Proof,
    state: State,
    rules: Vec<u8>,
    store_dropin: bool,
}

fn boot() -> Result<String, String> {
    let value =
        fs::read_to_string("/proc/sys/kernel/random/boot_id").map_err(|_| "cannot read boot id")?;
    if value.trim().len() != 36 {
        return Err("invalid boot id".into());
    }
    Ok(value)
}

fn target(build: &Manifest) -> Build {
    Build {
        sequence: build.sequence,
        commit: build.commit.clone(),
    }
}

fn advance(mut state: State, build: &Manifest) -> Result<State, String> {
    let old = state.installed.as_ref().ok_or("unrecorded baseline")?;
    if old.sequence >= build.sequence
        || state.startup.is_some()
        || state.systemd_owed
        || !state.settings_writing.is_empty()
        || state.refusal(build.sequence).is_some()
    {
        return Err("baseline is not ready for this candidate".into());
    }
    state.previous = state.installed.replace(target(build));
    Ok(state)
}

fn inventory(units: &std::collections::BTreeMap<String, String>) -> Result<String, String> {
    Ok(manifest::sha256_hex(
        &serde_json::to_vec(units).map_err(|_| "unit inventory")?,
    ))
}

fn baseline_graph(
    root: &Path,
    old: &Baseline,
) -> Result<pai_update::migration::graph::Graph<'static>, String> {
    let mut graph = catalog::graph(root, old.candidate.sequence, &old.enabled, &[])?;
    for unit in settings::additions(
        old.state
            .installed
            .as_ref()
            .ok_or("missing baseline")?
            .sequence,
    ) {
        graph = graph.adding_unit(unit)?;
    }
    Ok(graph.with_exit_notes())
}

fn keep(guest: &mut Guest) -> Result<(), String> {
    let root = Path::new("/");
    let path = guest.records.folder().join("guest-baseline.json");
    if !fs::symlink_metadata(&path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        return Err("a baseline already exists".into());
    }
    let (key, people) = guest.fresh()?;
    let state = guest.records.peek_state();
    let mut next = advance(state.clone(), &guest.build)?;
    settings::check_old(root)?;
    let enabled = catalog::enabled(root)?;
    if !enabled
        .iter()
        .any(|p| p == "multi-user.target.wants/lampos.target")
        || !Path::new("/var/lib/lampos-setup/done").is_file()
    {
        return Err("guest must have completed setup and enabled the old target".into());
    }
    let approved = settings::originals(root, &state, Some(&guest.build))?;
    let mut old = Baseline {
        store_dropin: false,
        candidate: target(&guest.build),
        boot: boot()?,
        enabled,
        inventory: inventory(&approved)?,
        key,
        people,
        state,
        rules: fs::read("/etc/tmpfiles.d/lampos.conf").map_err(|_| "cannot preserve boot rules")?,
    };
    let graph = baseline_graph(root, &old)?;
    old.store_dropin = graph.check_dropins()?;
    let graph = graph.with_store_dropin(old.store_dropin);
    mounts(0, false)?;
    programs::stage(root, &guest.build, &guest.files)?;
    programs::verify(root, &guest.build)?;
    if old
        .state
        .installed
        .as_ref()
        .is_some_and(|b| b.sequence == 21233)
    {
        programs::eyes(root, &guest.build, true)?;
    }
    records::write_whole(
        &path,
        &serde_json::to_vec(&old).map_err(|_| "baseline encoding")?,
        0o600,
    )
    .map_err(|_| "baseline record")?;
    guest.admit()?;
    graph.prepare(&approved, 256 * 1024 * 1024, &mut guest.manager)?;
    if proof("pai", &key)? != old.people || proof("lampos", &key)? != old.people {
        return Err("private proof mismatch while fenced".into());
    }
    settings::install(root, &guest.build, &mut next, &old.rules)?;
    guest.admit()?;
    guest
        .records
        .save_state(&next)
        .map_err(|_| "candidate state")?;
    graph.finish_with(true, &mut guest.manager, || {
        settings::after_commit(root, &next)
    })?;
    mounts(0, true)?;
    eprintln!(
        "committed product {} from {:?}; reboot required before verification",
        guest.build.sequence,
        old.state.installed.as_ref().map(|b| b.sequence)
    );
    Ok(())
}

fn baseline(guest: &Guest) -> Result<Baseline, String> {
    let path = guest.records.folder().join("guest-baseline.json");
    let old: Baseline =
        serde_json::from_slice(&fs::read(path).map_err(|_| "missing guest baseline")?)
            .map_err(|_| "bad guest baseline")?;
    if old.candidate != target(&guest.build) || old.state.installed.is_none() {
        return Err("wrong candidate for baseline".into());
    }
    Ok(old)
}

fn verify(guest: &Guest, compare: bool) -> Result<(), String> {
    let old = baseline(guest)?;
    if boot()? == old.boot || guest.records.peek_state().installed.as_ref() != Some(&old.candidate)
    {
        return Err("no reboot into the signed candidate".into());
    }
    programs::verify(Path::new("/"), &guest.build)?;
    if old
        .state
        .installed
        .as_ref()
        .is_some_and(|b| b.sequence == 21233)
    {
        programs::eyes(Path::new("/"), &guest.build, false)?;
    }
    mounts(0, true)?;
    let health = if compare {
        health::delta::compare(&old)
    } else {
        health::verify()
    };
    if let Err(reason) = &health {
        eprintln!("product health: {reason}");
    }
    if proof("lampos", &old.key)? != old.people {
        return Err("retained backup changed across reboot".into());
    }
    let physical_change = old.people.check_after_boot(&proof("pai", &old.key)?)?;
    eprintln!("verified backup, scopes and face links; live days file changed: {physical_change}");
    health?;
    eprintln!("reboot, product health and retained per-person proofs verified");
    Ok(())
}

fn restore(guest: &mut Guest, interrupt: bool) -> Result<(), String> {
    let old = baseline(guest)?;
    let root = Path::new("/");
    let current = guest.records.peek_state();
    if interrupt && current.installed.as_ref() != Some(&old.candidate) {
        return Err("cut requires a committed candidate".into());
    }
    if current.installed.as_ref() != Some(&old.candidate) && current != old.state {
        return Err("a different update has taken over".into());
    }
    if guest
        .records
        .journal()
        .map_err(|_| "cannot check journal")?
        .is_some()
    {
        return Err("an update round is pending".into());
    }
    let graph = baseline_graph(root, &old)?.with_store_dropin(old.store_dropin);
    graph.restore_verified(&mut guest.manager, || {
        settings::restore(root, &guest.build, &old.rules)?;
        // The withdrawal journal and both rule renames are durable. Leave
        // the candidate receipt and the fence intact for a fresh process.
        if interrupt {
            eprintln!("guest restore interrupted after boot rules, before state");
            std::process::exit(86);
        }
        guest
            .records
            .save_state(&old.state)
            .map_err(|_| "restore baseline state".into())
    })?;
    mounts(0, false)?;
    if inventory(&settings::originals(root, &old.state, Some(&guest.build))?)? != old.inventory
        || catalog::enabled(root)? != old.enabled
        || guest.records.peek_state() != old.state
        || proof("lampos", &old.key)? != old.people
        || fs::read("/etc/tmpfiles.d/lampos.conf").map_err(|_| "missing restored rules")?
            != old.rules
    {
        return Err("restored baseline differs".into());
    }
    eprintln!(
        "restored product {:?}, unchanged per-person proof, units, rules and enablement; updater remains at level 17",
        old.state.installed.as_ref().map(|b| b.sequence)
    );
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str).filter(|_| args.len() == 1) {
        Some("preflight") => {
            common::synthetic()?;
            let records = records::Records::new(pai_update::install::RECORDS.into());
            let _lock = records.lock().map_err(|_| "update lock unavailable")?;
            settings::originals(Path::new("/"), &records.peek_state(), None)?;
            Ok(())
        }
        Some("keep") => keep(&mut Guest::open()?),
        Some("capture") => health::delta::capture(),
        Some("compare") => verify(&Guest::open()?, true),
        Some("verify") => verify(&Guest::open()?, false),
        Some("restore") => restore(&mut Guest::open()?, false),
        Some("restore-cut") => restore(&mut Guest::open()?, true),
        _ => {
            Err("expected preflight, capture, keep, compare, verify, restore-cut or restore".into())
        }
    }
}

#[test]
fn state_requires_a_newer_candidate_and_retains_the_previous_identity() {
    let build: Manifest = serde_json::from_value(serde_json::json!({
        "schema":1,"channel":"lamp-voice","sequence":21436,"commit":"a".repeat(40),
        "files_url":"file:///opt/pai-bench/build/","files":[],"units":[]
    }))
    .unwrap();
    assert!(advance(State::default(), &build).is_err());
    let original = Some(Build {
        sequence: 21233,
        commit: "b".repeat(40),
    });
    let old = State {
        installed: original.clone(),
        ..Default::default()
    };
    let updated = advance(old, &build).unwrap();
    assert_eq!(updated.previous, original);
    assert_eq!(updated.installed, Some(target(&build)));
    assert!(advance(updated, &build).is_err());
}
