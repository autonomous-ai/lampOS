//! The independent, operator-started gate job. The update daemon is never
//! asked to change the sandbox it is running inside.
use super::{payload, review, verify_running};
use crate::{
    fetch::Channel,
    manifest::{self, Manifest},
    migration::{host, transaction},
    records::{self, Build, Records, State},
    regular_file, rollout,
    round::Config,
    world::Systemd,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

pub(in crate::migration) const ACTIVE: &str = "migration-active.json";
const KEPT: &str = "migration-kept.json";
const MAX: u64 = 32 * 1024 * 1024;

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
enum Phase {
    Programs,
    Graph,
    Settings,
    Switch,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    phase: Phase,
    release: String,
    old: State,
    baseline: host::Baseline,
}

fn record(records: &Records, name: &str) -> PathBuf {
    records.folder().join(name)
}

fn finish(records: &Records, name: &str) -> Result<(), String> {
    fs::rename(record(records, ACTIVE), record(records, name))
        .and_then(|()| records::sync_folder(records.folder()))
        .map_err(|_| "cannot persist migration outcome".into())
}

fn approved(
    config: &Config,
    channel: &mut dyn Channel,
    records: &Records,
    release: &[u8],
) -> Result<(), String> {
    rollout::authorize_for(
        config,
        records.folder(),
        channel,
        release,
        rollout::Purpose::GateSwitch,
    )
    .map_err(String::from)
}

fn health(mut sample: impl FnMut() -> Result<(), String>, wait: Duration) -> Result<(), String> {
    let until = Instant::now() + wait;
    loop {
        match sample() {
            Ok(()) => return Ok(()),
            Err(why) if Instant::now() >= until => return Err(why),
            Err(_) => std::thread::sleep(Duration::from_secs(2)),
        }
    }
}

impl Job {
    fn save(&mut self, records: &Records, phase: Phase) -> Result<(), String> {
        self.phase = phase;
        let bytes = serde_json::to_vec(self).map_err(|_| "cannot encode migration baseline")?;
        if bytes.len() as u64 > MAX {
            return Err("migration record too large".into());
        }
        records::write_whole(&record(records, ACTIVE), &bytes, 0o600)
            .map_err(|_| "cannot persist migration baseline".into())
    }

    // Called with the updater lock held, including during the post-start check.
    fn run(
        &mut self,
        config: &Config,
        build: &Manifest,
        records: &Records,
        channel: &mut dyn Channel,
        manager: &mut dyn Systemd,
    ) -> Result<(), String> {
        let root = &config.root;
        let graph = self.baseline.graph(root, build.sequence)?;
        let approved_units = self.baseline.originals(root)?;
        let files = payload::fetch(records.folder(), build, channel, config.keep_free)?;
        approved(config, channel, records, self.release.as_bytes())?;
        self.save(records, Phase::Programs)?;
        host::programs::stage(root, build, files.path())?;
        host::programs::verify(root, build)?;
        drop(files);
        approved(config, channel, records, self.release.as_bytes())?;
        self.save(records, Phase::Graph)?;
        // Fence stops both generations before transaction::prepare computes
        // the per-person receipts. Originals stay in place.
        graph.prepare(&approved_units, config.keep_free, manager)?;
        self.save(records, Phase::Settings)?;
        let mut next = self.old.clone();
        next.previous = next.installed.replace(Build {
            sequence: build.sequence,
            commit: build.commit.clone(),
        });
        self.baseline.install(root, build, &mut next)?;
        host::programs::verify(root, build)?;
        approved(config, channel, records, self.release.as_bytes())?;
        self.save(records, Phase::Switch)?;
        records
            .save_state(&next)
            .map_err(|_| "cannot save product state")?;
        // Commit checks every copy and person again before releasing writers.
        graph.finish(true, manager)?;
        super::mounts::verify(true)?;
        manager.start_unit("pai.target")?;
        health(
            || host::health::verify(&self.baseline),
            Duration::from_secs(120),
        )?;
        finish(records, KEPT)
    }

    fn undo(
        &self,
        config: &Config,
        build: &Manifest,
        records: &Records,
        manager: &mut dyn Systemd,
    ) -> Result<(), String> {
        let root = &config.root;
        let sequence = build.sequence;
        let graph = self.baseline.graph(root, sequence)?;
        let settings = || {
            self.baseline.restore(root, build)?;
            records
                .save_state(&self.old)
                .map_err(|_| "cannot restore product receipt".to_owned())
        };
        if self.phase == Phase::Switch && transaction::restore_state(root, sequence).is_ok() {
            // A committed store must never be treated as an unfinished copy.
            // Stop writers and prove both sides before withdrawing anything.
            graph.restore_verified(manager, settings)?;
        } else if self.phase == Phase::Graph && transaction::before_copy(root, sequence).is_ok() {
            self.baseline.originals(root)?;
            graph.cancel_partial_fence(manager)?;
        } else if self.phase != Phase::Programs {
            if matches!(self.phase, Phase::Settings | Phase::Switch) {
                transaction::check_direction(root, sequence, false)?;
                settings()?;
            }
            graph.finish(false, manager)?;
        }
        host::programs::restore(root, build)?;
        self.baseline.verify_restored(root)?;
        if records.legacy_state()? != self.old {
            return Err("restored product receipt differs".into());
        }
        if self.phase != Phase::Programs {
            super::mounts::verify(false)?;
            manager.start_unit("lampos.target")?;
        }
        finish(records, "migration-reversed.json")
    }
}

/// The only forward entry. No call from ordinary serve, once, or check.
pub fn migrate(
    config: &Config,
    pin: &str,
    channel: &mut dyn Channel,
    manager: &mut dyn Systemd,
) -> Result<(), String> {
    let records = Records::new(config.on(&config.records));
    let _lock = records.lock().map_err(|_| "update lock unavailable")?;
    if !super::absent(&record(&records, ACTIVE)) || !super::absent(&record(&records, KEPT)) {
        return Err("migration already recorded".into());
    }
    let (old, build, bytes) = review(config, pin, channel, manager, &records)?;
    super::mounts::verify(false)?;
    let baseline = host::capture(&config.root, &old)?;
    let mut job = Job {
        old,
        baseline,
        phase: Phase::Programs,
        release: String::from_utf8(bytes).map_err(|_| "bad release encoding")?,
    };
    match job.run(config, &build, &records, channel, manager) {
        Ok(()) => Ok(()),
        Err(why) if super::absent(&record(&records, ACTIVE)) => Err(why),
        Err(why) => match job.undo(config, &build, &records, manager) {
            Ok(()) => Err(format!("migration failed ({why}), old product restored")),
            Err(failure) => Err(format!(
                "migration failed ({why}), recovery incomplete ({failure}), retain both copies"
            )),
        },
    }
}

/// Offline reversal uses the original signed bytes even after the grant
/// expires. A later ordinary update or changed live store forbids rewind.
pub fn restore(config: &Config, pin: &str, manager: &mut dyn Systemd) -> Result<(), String> {
    let records = Records::new(config.on(&config.records));
    let _lock = records.lock().map_err(|_| "update lock unavailable")?;
    let active = record(&records, ACTIVE);
    let kept = record(&records, KEPT);
    let pending = !super::absent(&active);
    if pending != super::absent(&kept)
        || !super::absent(&record(&records, "self.json"))
        || !super::absent(&record(&records, "journal.json"))
    {
        return Err("missing or ambiguous migration, or update in progress".into());
    }
    let data = regular_file::read(if pending { &active } else { &kept }, MAX)
        .map_err(|_| "unreadable migration job")?;
    let job: Job = serde_json::from_slice(&data).map_err(|_| "invalid migration job")?;
    let bytes = job.release.as_bytes();
    if manifest::sha256_hex(bytes) != pin {
        return Err("wrong migration release".into());
    }
    let (build, _) = manifest::open(bytes, &config.key).map_err(|_| "invalid recorded release")?;
    verify_running(config, &build)?;
    super::confirmed_bridge(&records, &job.old, build.sequence)?;
    let state = records.legacy_state()?;
    if state != job.old
        && !state
            .installed
            .as_ref()
            .is_some_and(|b| b.sequence == build.sequence && b.commit == build.commit)
    {
        return Err("another build is installed".into());
    }
    if !pending {
        transaction::completed(&config.root, build.sequence, true)?;
        transaction::publish(&kept, &active)?;
    }
    // A manually requested undo can start after normal maintenance resumed.
    // Re-enter the guarded daemon before touching either generation.
    if !pending {
        manager.restart(crate::round::OWN_UNIT)?;
    }
    job.undo(config, &build, &records, manager)
}

/// On boot the sandboxed daemon cannot restore host files itself. Only a
/// recorded, abandoned job can request an independent offline reversal.
/// A lock held by the forward job (including its own restart) means wait.
pub fn recover_if_abandoned(config: &Config) -> Result<(), String> {
    let records = Records::new(config.on(&config.records));
    let active = record(&records, ACTIVE);
    if config.root != std::path::Path::new("/") || super::absent(&active) {
        return Ok(());
    }
    let pin = {
        let _lock = match records.lock() {
            Ok(lock) => lock,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
            Err(_) => return Err("cannot inspect migration lock".into()),
        };
        if super::absent(&active) {
            return Ok(());
        }
        let bytes =
            regular_file::read(&active, MAX).map_err(|_| "cannot read abandoned migration")?;
        let job: Job =
            serde_json::from_slice(&bytes).map_err(|_| "cannot decode abandoned migration")?;
        let (build, _) = manifest::open(job.release.as_bytes(), &config.key)
            .map_err(|_| "invalid migration envelope")?;
        verify_running(config, &build)?;
        manifest::sha256_hex(job.release.as_bytes())
    };
    crate::world::output_within(
        std::process::Command::new("/usr/bin/systemd-run").args([
            "--no-block",
            "--collect",
            "--unit=physical-migration-recovery",
            "/opt/lampOS/update/current/lamp-update",
            "migrate-back",
            "--release-sha256",
            &pin,
        ]),
        Duration::from_secs(10),
    )
    .ok_or("cannot queue independent migration recovery")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn health_failure_cannot_be_counted_as_a_switch() {
        assert!(health(|| Err("missing".into()), Duration::ZERO).is_err());
        assert!(health(|| Ok(()), Duration::ZERO).is_ok());
    }
}
