//! The independent, operator-started gate job. The update daemon is never
//! asked to change the sandbox it is running inside.
use super::{essentials, payload, review, starts, verify_running};
use crate::{
    fetch::Channel,
    manifest::{self, Manifest},
    migration::{host, setting_paths, transaction},
    records::{self, Build, Records, State},
    regular_file, rollout,
    round::{BODY_UNIT, Config},
    world::Systemd,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

pub(in crate::migration) const ACTIVE: &str = "migration-active.json";
pub(in crate::migration) const HELD: &str = "migration-held.json";
pub(super) const KEPT: &str = "migration-kept.json";
pub(super) const MAX: u64 = 32 * 1024 * 1024;

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
enum Phase {
    Programs,
    // Boot rules may be parked, but not even the first fence write is allowed.
    Parking,
    // Services and stores may have moved. No unit may be published yet.
    Stopping,
    Graph,
    Settings,
    Switch,
    // The barrier is released and the new OS starting: from here the move
    // is kept, a power cut or crash included (the owner's ruling, #9961).
    Started,
}

impl Phase {
    fn before_fence(self) -> bool {
        matches!(self, Self::Programs | Self::Parking)
    }

    /// The switch has run: the stores and the account are renamed. A kept
    /// move's record says `Started` (Reviewer 1 on #11546), and its chosen
    /// return takes every way back a `Switch` job takes.
    fn switched(self) -> bool {
        matches!(self, Self::Switch | Self::Started)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failure: Option<String>,
    #[serde(default)]
    skills: Vec<records::SkillBack>,
    #[serde(default)]
    skill_scratch_owned: bool,
    #[serde(default)]
    held_units: Vec<String>,
    #[serde(default)]
    automatic_retry: bool,
    // The return finished with Body queued: Body, live before the switch,
    // was its one failed check. Automatic migration tries again once Body
    // is live on the old product (`retry_allowed`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    body_only: bool,
    // This forward follows a Body-only return: a second one stops
    // automatic migration for good.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    after_body_only: bool,
    // The person's own return from a kept switch: never tried again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    chosen_return: bool,
    #[serde(default)]
    isolating: bool,
    #[serde(default)]
    isolated: Option<Vec<String>>,
    phase: Phase,
    release: String,
    old: State,
    baseline: host::Baseline,
    #[serde(default)]
    parents: host::Parents,
    running: std::collections::BTreeSet<String>,
    #[serde(default)]
    before: Option<host::health::Before>,
}

fn record(records: &Records, name: &str) -> PathBuf {
    records.folder().join(name)
}

fn finish(records: &Records, name: &str) -> Result<(), String> {
    decide(records, name)?;
    // The decision is already durable. A cleanup error must never undo it.
    if let Err(why) = super::reserve::release(records.folder()) {
        eprintln!("lamp-update: reserve cleanup deferred: {why}");
    }
    Ok(())
}

/// After a return failed its check: a Body that was live before the switch
/// and is the one check still failing lets the return finish with Body
/// queued, as for a Body that was down before (PM ruling on case 5 row 2),
/// so a lamp never waits in updater-only rounds for its Body. Ok only when
/// Body was live before, does not run now, and everything else is confirmed
/// again without it; otherwise the first failure, `why`.
fn body_only_return(
    before: &host::health::Before,
    why: String,
    manager: &mut dyn Systemd,
    confirm: &mut dyn FnMut(&mut dyn Systemd, &host::health::Before) -> Result<(), String>,
) -> Result<(), String> {
    if !before.live.contains(BODY_UNIT) || body_running(manager)? {
        return Err(why);
    }
    confirm(manager, &before.without_body()).map_err(|_| why)
}

/// How a return stands once its files are proven back and the old OS's
/// units are started.
#[derive(Debug, PartialEq)]
enum Back {
    Confirmed,
    /// Body was live before and is not now: the rest confirmed without it
    /// (case 5 row 2).
    BodyQueued(String),
    /// The same rule both ways (the PM, #9961 c7844240544): a health part
    /// not yet reporting, a restart, a unit not started within the wait.
    /// Each is a line and the return stands, never a second reverse,
    /// isolation or hold.
    Said(String),
}

/// Err only while the new OS still runs: the old OS confirmed, or Body
/// queued, or what it did not confirm said.
fn back(
    before: &host::health::Before,
    manager: &mut dyn Systemd,
    confirm: &mut dyn FnMut(&mut dyn Systemd, &host::health::Before) -> Result<(), String>,
) -> Result<Back, String> {
    let Err(why) = confirm(manager, before) else {
        return Ok(Back::Confirmed);
    };
    if body_only_return(before, why.clone(), manager, confirm).is_ok() {
        return Ok(Back::BodyQueued(why));
    }
    starts::legacy_only(manager)?;
    Ok(Back::Said(why))
}

/// Whether the old product's Body runs now.
pub(super) fn body_running(manager: &mut dyn Systemd) -> Result<bool, String> {
    let names = [BODY_UNIT.to_owned()];
    Ok(manager
        .states(&names)?
        .iter()
        .any(|s| s.unit == BODY_UNIT && s.active == "active" && s.sub == "running"))
}

fn decide(records: &Records, name: &str) -> Result<(), String> {
    fs::rename(record(records, ACTIVE), record(records, name))
        .and_then(|()| records::sync_folder(records.folder()))
        .map_err(|_| "cannot persist migration outcome".into())
}

/// How long automatic migration waits after a reversal before the fence.
pub(super) const RETRY_AFTER: Duration = Duration::from_secs(6 * 60 * 60);

/// Whether automatic migration may try again after `migration-reversed.json`.
/// Only a reversal recorded before the fence (Programs or Parking) can be
/// retried. Nothing was stopped and no store moved: the staged programs were
/// taken away, and the failure was a moment's (no quiet moment within the
/// wait, a grant fetch, an agent switched on while staging). Such a reversal
/// waits [`RETRY_AFTER`] from the record's time. A clock behind that time
/// waits too. Any later reversal undid a real switch, and stays for a
/// person, with one exception: a return whose one failed check was a Body
/// that was live before the switch (`body_only`, PM ruling on case 5 row
/// 2). That one waits until `body_live` (Body running on the old product),
/// and [`RETRY_AFTER`] too. A second Body-only return, or the person's own
/// return, is never tried again.
pub(super) fn retry_allowed(
    records: &Records,
    now: std::time::SystemTime,
    body_live: &mut dyn FnMut() -> bool,
) -> bool {
    let path = record(records, "migration-reversed.json");
    let Ok(modified) = fs::symlink_metadata(&path).and_then(|m| m.modified()) else {
        return false;
    };
    let Some(seen) = reversal(records) else {
        return false;
    };
    let waited = now
        .duration_since(modified)
        .is_ok_and(|waited| waited >= RETRY_AFTER);
    let again = seen.phase.before_fence()
        || (seen.body_only && !seen.after_body_only && !seen.chosen_return && body_live());
    waited && again
}

/// What automatic migration reads of `migration-reversed.json`.
#[derive(Deserialize)]
struct Reversal {
    phase: Phase,
    #[serde(default)]
    body_only: bool,
    #[serde(default)]
    after_body_only: bool,
    #[serde(default)]
    chosen_return: bool,
}

/// Whether a forward now follows a Body-only return. A reversal before the
/// fence in between keeps the mark (Reviewer 1).
fn follows_body_only(records: &Records) -> bool {
    reversal(records).is_some_and(|r| r.body_only || r.after_body_only)
}

fn reversal(records: &Records) -> Option<Reversal> {
    regular_file::read(&record(records, "migration-reversed.json"), MAX)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

/// Retry an interrupted cleanup under the same lock as the switch.
pub fn cleanup_completed(records: &Records) -> Result<(), String> {
    if !super::reserve::present(records.folder()) {
        return Ok(());
    }
    let _lock = match records.lock() {
        Ok(lock) => lock,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
        Err(_) => return Err("cannot inspect migration lock".into()),
    };
    if super::absent(&record(records, ACTIVE))
        && [KEPT, HELD, "migration-reversed.json"]
            .iter()
            .any(|name| fs::symlink_metadata(record(records, name)).is_ok_and(|m| m.is_file()))
    {
        records::sync_folder(records.folder()).map_err(|_| "cannot sync migration outcome")?;
        super::reserve::release(records.folder())?;
    }
    Ok(())
}

fn approved(
    route: super::Route,
    config: &Config,
    channel: &mut dyn Channel,
    records: &Records,
    release: &[u8],
) -> Result<(), String> {
    if route == super::Route::Stable {
        super::automatic::policy(config, Some(&crate::manifest::sha256_hex(release)))?;
    }
    rollout::authorize_for(config, records.folder(), channel, release, route.switch())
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

/// After the new OS has started: up to `wait` for the parts to come, then
/// each one still not well is a kept line (the owner's ruling, #9961, 18
/// Dec). Never an error; what was said is returned.
fn settle(sample: impl FnMut() -> Result<(), String>, wait: Duration) -> Vec<String> {
    let Err(issues) = health(sample, wait) else {
        return Vec::new();
    };
    host::health::kept_all(&issues);
    issues.split("; ").map(str::to_owned).collect()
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
        route: super::Route,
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
        approved(route, config, channel, records, self.release.as_bytes())?;
        self.parents.record_units(root, &graph)?;
        self.save(records, Phase::Programs)?;
        host::programs::stage_with_reserve(root, build, &files, config.keep_free)?;
        host::programs::verify(root, build)?;
        let bundle = super::skills::read(&files, build)?;
        drop(files);
        // No quiet moment is waited for (the owner's order, #9961): a noisy
        // room must never keep a lamp from moving. The fence stops the old
        // Voice with the rest, and the move goes.
        approved(route, config, channel, records, self.release.as_bytes())?;
        super::runtime::admit(root, manager)?;
        self.baseline.originals(root)?;
        let (intent, before) = host::health::capture(&self.baseline, &approved_units)?;
        if self.running != intent {
            return Err("activation changed while staging".into());
        }
        let proof = essentials::candidate(&before, &intent)?;
        self.before = Some(before);
        super::reserve::prepare(root, records.folder())?;
        self.parents.create(root)?;
        self.save(records, Phase::Parking)?;
        // Fence stops both generations before transaction::prepare computes
        // the per-person receipts and moves the stores.
        self.baseline.legacy_boot(root, true)?;
        graph.preflight(&approved_units)?;
        self.save(records, Phase::Stopping)?;
        graph.prepare_with(&approved_units, config.keep_free, manager, || {
            self.save(records, Phase::Graph)
        })?;
        self.save(records, Phase::Settings)?;
        let mut next = self.old.clone();
        next.previous = next.installed.replace(Build {
            sequence: build.sequence,
            commit: build.commit.clone(),
        });
        // The kit's stand-in holds BT_3's line. The renamed Controls reads
        // the reset itself from the carried pins (#9865).
        if self.baseline.stand_in_aside() {
            manager.stop(crate::hatv2_buttons::STAND_IN)?;
        }
        self.baseline.install(root, build, &mut next)?;
        // These are ordinary installed files, not model-store links.
        for model in &build.models {
            next.settings
                .insert(model.path.clone(), model.sha256.clone());
        }
        host::programs::verify(root, build)?;
        approved(route, config, channel, records, self.release.as_bytes())?;
        let (steps, backs) = super::skills::plan(root, &bundle, &build.settings, &mut next)?;
        self.baseline.save_launcher(root)?;
        setting_paths::check(root, records.folder(), true)?;
        self.skills = backs;
        self.skill_scratch_owned = true;
        self.save(records, Phase::Switch)?;
        // First prove the moved stores. Overlay the signed product
        // files and persist their receipts before opening either writer.
        let cut = pai_bus::monotonic_us();
        commit(&graph, root, build.sequence, manager, || {
            self.baseline.publish_boot(root)?;
            setting_paths::apply(root, records.folder(), true)?;
            super::runtime::apply(root, true, &self.baseline.rules)?;
            self.baseline.launcher(root, true)?;
            super::skills::install(root, &steps, &bundle, &next)?;
            self.skill_scratch_owned = false;
            self.save(records, Phase::Switch)?;
            records
                .save_state(&next)
                .map_err(|_| "cannot save product state".to_owned())
        })?;
        // The new OS has started (the barrier is released). From here the
        // move is kept, whatever health or units say (the owner's ruling,
        // #9961, 18 Dec): each failure is one line, never a return. Only a
        // failure above, before the new OS starts, puts the old OS back.
        // Saved first, so a power cut in what follows is kept at boot too.
        if let Err(why) = self.save(records, Phase::Started) {
            host::health::kept("the started mark", &why);
        }
        let updater = super::mounts::verify(true)
            .map_err(|why| host::health::kept("the updater's mounts", &why))
            .ok();
        // A new watch has no old activation state to replay on return.
        if self.baseline.add_region_watch
            && let Err(why) = manager.start_unit("pai-region.path")
        {
            host::health::kept("pai-region.path", &why);
        }
        if let Err(why) = starts::replay(
            root,
            &self.baseline.independent(),
            &self.running,
            Some(&proof.live),
            true,
            manager,
        ) {
            host::health::kept("the new OS's units", &why);
        }
        if let Err(why) = starts::harness_manager(root, manager) {
            host::health::kept("Harness at boot", &why);
        }
        // Up to two minutes for the parts to come, then what is still not
        // well is said, part by part.
        if let Some(updater) = updater {
            settle(
                || host::health::verify(&self.baseline, &self.running, &proof, cut, updater),
                Duration::from_secs(120),
            );
        }
        // Why a new unit exited while it started, if one did (#9961).
        super::exits::say(root, cut);
        finish(records, KEPT)
    }

    fn undo(
        &mut self,
        root: &std::path::Path,
        build: &Manifest,
        records: &Records,
        manager: &mut dyn Systemd,
    ) -> Result<(), String> {
        let why = if self.isolating {
            self.failure.clone().ok_or("missing hold reason")?
        } else {
            match self.reverse(root, build, records, manager) {
                Ok(()) => return Ok(()),
                Err(why) => why,
            }
        };
        if super::absent(&record(records, ACTIVE)) {
            return Err(why);
        }
        let skip_retry = self.isolating
            || (self.phase.switched() && transaction::isolation_required(root, build.sequence));
        let retry = super::reserve::release_failed(records.folder(), skip_retry)?;
        let why = if retry {
            match self.reverse(root, build, records, manager) {
                Ok(()) => return Ok(()),
                Err(error) if super::absent(&record(records, ACTIVE)) => return Err(error),
                Err(error) => error,
            }
        } else {
            why
        };
        self.failure = Some(why.clone());
        // Replay can advance past Withdrawing before a later write fails.
        // Only the current journal can authorize isolation.
        if self.phase.switched() && transaction::held_graph(root, build.sequence).is_ok() {
            // Once isolation starts, a cut must not resume normal store recovery.
            self.isolating = true;
            self.save(records, self.phase)?;
            let graph = self.baseline.graph(root, build.sequence)?;
            let prepared = self.isolated.clone();
            let baseline = self.baseline.clone();
            graph.hold_legacy(
                manager,
                prepared.as_deref(),
                || baseline.withdraw_profile(root),
                |stores| {
                    self.baseline.restore(root, build)?;
                    self.baseline.verify_restored(root)?;
                    super::runtime::apply(root, false, &self.baseline.rules)?;
                    let units = self
                        .baseline
                        .originals(root)?
                        .into_keys()
                        .collect::<Vec<_>>();
                    self.held_units = super::held::install(root, stores, &units)?;
                    self.isolated = Some(stores.to_vec());
                    records
                        .save_state(&self.old)
                        .map_err(|_| "cannot restore legacy state")?;
                    self.save(records, self.phase)
                },
            )?;
        }
        let result = self.resume_legacy(root, build, records, manager);
        self.automatic_retry = result.is_err();
        self.save(records, self.phase)?;
        result.map_err(|error| format!("{why}, legacy restart unconfirmed ({error})"))?;
        finish(records, HELD)?;
        Err(format!("{why}, legacy target active, migration held"))
    }

    fn resume_legacy(
        &self,
        root: &std::path::Path,
        build: &Manifest,
        records: &Records,
        manager: &mut dyn Systemd,
    ) -> Result<(), String> {
        self.baseline.verify_restored(root)?;
        if records.legacy_state()? != self.old
            || !super::absent(&root.join("etc/systemd/system/pai.target"))
        {
            return Err("legacy state not restored".into());
        }
        let require_body = essentials::return_requires_body(self.before.as_ref());
        if !self.phase.before_fence() {
            if !self.isolating {
                let graph = self.baseline.graph(root, build.sequence)?;
                if matches!(self.phase, Phase::Stopping | Phase::Graph)
                    && transaction::before_copy(root, build.sequence).is_ok()
                {
                    graph.cancel_partial_fence(manager)?;
                } else {
                    graph.release_reversed(manager, || {
                        super::runtime::apply(root, false, &self.baseline.rules)
                    })?;
                }
            }
            let mut running = self.running.clone();
            let mut units = self.baseline.independent();
            let mut required = self.before.as_ref().map(|b| b.live.clone());
            // Exceptional recovery must bring the physical lamp back even
            // when a required service was dormant at initial capture.
            for name in essentials::UNITS {
                units.insert(name.into());
                running.insert(name.into());
            }
            // Always request all three. Only wait for the workers whose
            // PIDs must span the two fresh ring frames.
            if let Some(live) = &mut required {
                live.extend(essentials::required(require_body).map(String::from));
            }
            for name in &self.held_units {
                running.remove(name);
            }
            // The held way back starts the old OS too: the new roots in the
            // stores' text files go back first, wherever the stores are.
            host::texts::back(root);
            // And the old program folders (Names goal 3), before any old start.
            let result =
                crate::migration::program_links::back_before_old_starts(root).and_then(|()| {
                    starts::replay(root, &units, &running, required.as_ref(), false, manager)
                });
            // A held store stays closed to Harness's agents too.
            let result = result.and_then(|()| {
                if self.isolating {
                    Ok(())
                } else {
                    starts::harness_manager(root, manager)
                }
            });
            if self.isolating {
                result?;
                let stopped: Vec<_> = self
                    .held_units
                    .iter()
                    .filter(|name| !name.contains('@'))
                    .cloned()
                    .collect();
                if !stopped.is_empty() {
                    let states = manager.states(&stopped)?;
                    for name in stopped {
                        if states
                            .iter()
                            .filter(|s| s.unit == name && s.active == "inactive" && s.pid == 0)
                            .count()
                            != 1
                        {
                            return Err("held service not confirmed stopped".into());
                        }
                    }
                }
            }
        }
        if self.phase.before_fence() {
            for name in essentials::UNITS {
                if !require_body && name == BODY_UNIT {
                    manager.start_added(name)?;
                } else {
                    manager.start_unit(name)?;
                }
            }
        }
        // The legacy Controls cannot read BT_3: give the reset back to the
        // kit's stand-in, whose unit the settings restore put back.
        if self.baseline.stand_in_aside() {
            // systemd marked it not-found while it was aside.
            manager.reload()?;
            manager.start_added(crate::hatv2_buttons::STAND_IN)?;
        }
        essentials::verify(root, manager, require_body)?;
        starts::legacy_only(manager)
    }

    fn reverse(
        &mut self,
        root: &std::path::Path,
        build: &Manifest,
        records: &Records,
        manager: &mut dyn Systemd,
    ) -> Result<(), String> {
        self.reverse_files(root, build, records, manager)?;
        if !self.phase.before_fence() {
            super::mounts::verify(false)?;
            let before = self
                .before
                .clone()
                .ok_or("missing legacy health baseline")?;
            let originals = self.baseline.originals(root)?;
            let mut confirm = |manager: &mut dyn Systemd, before: &host::health::Before| {
                self.restart_confirmed(root, manager, before, &originals)
            };
            match back(&before, manager, &mut confirm)? {
                Back::Confirmed => {}
                Back::Said(why) => host::health::returned_all(&why),
                Back::BodyQueued(why) => {
                    eprintln!(
                        "lamp-update: returned with Body queued: {why}{}",
                        if self.after_body_only || self.chosen_return {
                            "; automatic migration stops here for good"
                        } else {
                            "; tried again once Body is live"
                        }
                    );
                    self.body_only = true;
                    self.save(records, self.phase)?;
                }
            }
        }
        finish(records, "migration-reversed.json")
    }

    /// The originals started again, waiting for `before`'s live units, and
    /// the return confirmed against `before` within 120 s.
    fn restart_confirmed(
        &self,
        root: &std::path::Path,
        manager: &mut dyn Systemd,
        before: &host::health::Before,
        originals: &std::collections::BTreeMap<String, String>,
    ) -> Result<(), String> {
        self.restart_originals(root, manager, Some(&before.live))?;
        let mut check = host::health::ReturnCheck::default();
        health(
            || {
                starts::legacy_only(manager)?;
                check.verify(before, originals)
            },
            Duration::from_secs(120),
        )
    }

    fn restart_originals(
        &self,
        root: &std::path::Path,
        manager: &mut dyn Systemd,
        live: Option<&std::collections::BTreeSet<String>>,
    ) -> Result<(), String> {
        // A retry finds the stores back already, past the step that put
        // the new roots back (lamp-dbda, 22108): again before the old OS
        // starts. It does nothing more when they are.
        host::texts::back(root);
        // The old program folders too (Names goal 3, Reviewer 1 on #11623).
        crate::migration::program_links::back_before_old_starts(root)?;
        starts::replay(
            root,
            &self.baseline.independent(),
            &self.running,
            live,
            false,
            manager,
        )?;
        starts::harness_manager(root, manager)?;
        // The legacy Controls cannot read BT_3: the kit's stand-in, put
        // back with the settings, takes the reset again.
        if self.baseline.stand_in_aside() {
            // systemd marked it not-found while it was aside.
            manager.reload()?;
            manager.start_added(crate::hatv2_buttons::STAND_IN)?;
        }
        Ok(())
    }

    fn reverse_files(
        &mut self,
        root: &std::path::Path,
        build: &Manifest,
        records: &Records,
        manager: &mut dyn Systemd,
    ) -> Result<(), String> {
        let sequence = build.sequence;
        let graph = self.baseline.graph(root, sequence)?;
        let baseline = self.baseline.clone();
        let old = self.old.clone();
        let old_state = || {
            records
                .save_state(&old)
                .map_err(|_| "cannot restore product receipt".to_owned())
        };
        if self.phase.switched() && transaction::restore_state(root, sequence).is_ok() {
            // A committed store must never be treated as an unfinished copy.
            // Stop writers and prove both sides before withdrawing anything.
            let mut prepare = || {
                if !self.skill_scratch_owned && !self.skills.is_empty() {
                    super::skills::check_scratch(root, &self.skills)?;
                    self.skill_scratch_owned = true;
                    self.save(records, Phase::Switch)?;
                }
                baseline.withdraw_profile(root)?;
                setting_paths::apply(root, records.folder(), false)?;
                baseline.withdraw_boot(root)?;
                baseline.launcher(root, false)?;
                super::skills::restore(root, &self.skills)
            };
            graph.restore_with_runtime(manager, old_state, Some(&mut prepare), || {
                // Withdrawing still enforces planned absences on replay.
                // Restore boot rules only after Reversed, under the fence.
                baseline.restore(root, build)?;
                super::runtime::apply(root, false, &baseline.rules)
            })?;
        } else if self.phase == Phase::Parking {
            baseline.legacy_boot(root, false)?;
        } else if matches!(self.phase, Phase::Stopping | Phase::Graph)
            && transaction::before_copy(root, sequence).is_ok()
        {
            if self.phase == Phase::Stopping {
                self.baseline.refresh_unpublished(root)?;
            }
            self.baseline.originals(root)?;
            baseline.legacy_boot(root, false)?;
            super::runtime::apply(root, false, &baseline.rules)?;
            graph.cancel_partial_fence(manager)?;
        } else if !self.phase.before_fence() {
            if self.phase == Phase::Settings || self.phase.switched() {
                transaction::check_direction(root, sequence, false)?;
                baseline.withdraw_boot(root)?;
                records
                    .save_state(&old)
                    .map_err(|_| "cannot restore product receipt")?;
            }
            graph.finish_with(false, manager, || {
                // Boot rules must not see either side half populated.
                if self.phase == Phase::Settings || self.phase.switched() {
                    baseline.restore(root, build)?;
                } else {
                    baseline.legacy_boot(root, false)?;
                }
                super::runtime::apply(root, false, &baseline.rules)
            })?;
        }
        if self.phase == Phase::Stopping {
            self.baseline.refresh_unpublished(root)?;
        }
        host::programs::restore(root, build)?;
        self.parents.undo_units(root, &graph)?;
        self.parents.undo(root)?;
        if self.phase.before_fence() {
            // No unit was touched. A concurrent edit that cancelled this
            // attempt belongs to the next admission, not held recovery.
            self.baseline.verify_settings(root)?;
        } else {
            self.baseline.verify_restored(root)?;
        }
        if records.legacy_state()? != self.old {
            return Err("restored product receipt differs".into());
        }
        Ok(())
    }
}

/// Expose only operational fields. Never print the signed envelope, private
/// settings or arbitrary systemctl output from the root-only receipt.
pub fn held_health(folder: &std::path::Path) -> Result<serde_json::Value, String> {
    let data =
        regular_file::read(&folder.join(HELD), MAX).map_err(|_| "no readable held migration")?;
    let job: Job = serde_json::from_slice(&data).map_err(|_| "invalid held migration")?;
    if job.automatic_retry || job.failure.is_none() {
        return Err("inconsistent held migration".into());
    }
    Ok(serde_json::json!({
        "status": "held", "held_units": job.held_units, "automatic_retry": false,
        "failure": if job.isolating { "private store verification or recovery failed" } else { "legacy recovery incomplete" }
    }))
}

/// The only forward entry. No call from ordinary serve, once, or check.
pub fn migrate(
    config: &Config,
    pin: &str,
    channel: &mut dyn Channel,
    manager: &mut dyn Systemd,
) -> Result<(), String> {
    forward(super::Route::Gate, config, pin, channel, manager)
}

/// The forward commit: as clean as a reboot, without the reboot (#9961).
/// The old OS's last processes, held devices and bus go first, then the
/// graph's switch. That switch restarts the updater (`graph.rs`), so it
/// binds the fresh bus folder, never the one set aside (Reviewer 1,
/// #11567). Both generations are stopped here. Never a refusal.
fn commit(
    graph: &crate::migration::graph::Graph<'_>,
    root: &std::path::Path,
    sequence: u64,
    manager: &mut dyn Systemd,
    after_commit: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    super::clean::clean(root, sequence);
    graph.finish_with(true, manager, after_commit)
}

pub(super) fn forward(
    route: super::Route,
    config: &Config,
    pin: &str,
    channel: &mut dyn Channel,
    manager: &mut dyn Systemd,
) -> Result<(), String> {
    let records = Records::new(config.on(&config.records));
    let _lock = super::forward_lock(&records, &crate::world::Statvfs)?;
    if !super::absent(&record(&records, HELD))
        || !super::absent(&record(&records, ACTIVE))
        || !super::absent(&record(&records, KEPT))
    {
        return Err("migration already recorded".into());
    }
    let (old, build, bytes) = review(config, pin, channel, manager, &records, route.switch())?;
    super::mounts::verify(false)?;
    let baseline = host::capture(&config.root, &old)?;
    let (running, before) = host::health::capture(&baseline, &baseline.originals(&config.root)?)?;
    essentials::candidate(&before, &running)?;
    // A forward after a Body-only return gets one try: a second Body-only
    // return stops automatic migration for good.
    let after_body_only = follows_body_only(&records);
    let mut job = Job {
        parents: host::Parents::capture(&config.root)?,
        running,
        before: Some(before),
        old,
        baseline,
        failure: None,
        skills: vec![],
        skill_scratch_owned: false,
        held_units: vec![],
        automatic_retry: true,
        body_only: false,
        after_body_only,
        chosen_return: false,
        isolating: false,
        isolated: None,
        phase: Phase::Programs,
        release: String::from_utf8(bytes).map_err(|_| "bad release encoding")?,
    };
    match job.run(route, config, &build, &records, channel, manager) {
        Ok(()) => Ok(()),
        Err(why) if super::absent(&record(&records, ACTIVE)) => Err(why),
        // The new OS has started: never undone (the owner's ruling, #9961).
        // The record stays, and the next recovery finishes it as kept.
        Err(why) if job.phase == Phase::Started => Err(format!(
            "migration kept after the new OS started; its record waits ({why})"
        )),
        Err(why) => match job.undo(&config.root, &build, &records, manager) {
            Ok(()) => Err(format!("migration failed ({why}), old product restored")),
            Err(failure) => Err(format!(
                "migration failed ({why}), recovery incomplete ({failure}), preserve all store data and migration records"
            )),
        },
    }
}

// Only a fresh optional return enters here, under the updater lock. Refuse
// changed choices before allocating space or handing off to the guard.
/// A chosen return is recorded before anything moves back (Reviewer 4 on
/// #11555): a kept move's record says `Started`, and a return cut partway
/// must be resumed, never kept with its stores half back. Every way back
/// reads `switched()`, so `Switch` takes the same branches.
fn chosen_return(job: &mut Job, records: &Records) -> Result<(), String> {
    job.chosen_return = true;
    let phase = if job.phase == Phase::Started {
        Phase::Switch
    } else {
        job.phase
    };
    job.save(records, phase)
}

fn begin_return(
    root: &std::path::Path,
    records: &Records,
    baseline: &host::Baseline,
    sequence: u64,
) -> Result<(), String> {
    baseline.check_return_controls(root)?;
    if let Some(pending) = baseline.graph(root, sequence)?.pending_units()? {
        pending.check_fresh(root)?;
    }
    setting_paths::check(root, records.folder(), false)?;
    transaction::completed(root, sequence, true)?;
    // An optional reversal must not stop a serving product if staging
    // cannot fit. Capacity is checked again after the writer fence.
    super::reserve::prepare(root, records.folder())?;
    if let Err(why) = transaction::preflight_reverse(root, sequence)
        .and_then(|()| transaction::publish(&record(records, KEPT), &record(records, ACTIVE)))
    {
        if super::absent(&record(records, ACTIVE)) {
            super::reserve::release(records.folder())?;
        }
        return Err(why);
    }
    Ok(())
}

/// Whether a kept move's chosen return can no longer run: the lamp has
/// taken an ordinary update since its move, which [`restore`] refuses
/// ("another build is installed"). Anything missing, unread or unclear
/// answers no, so the old settings stay the return's copy (the PM's
/// ruling, #9961 c7860464150).
pub fn return_gone(config: &Config) -> bool {
    return_gone_at(&config.on(&config.records), &config.key)
}

/// [`return_gone`] from the records folder and the lamp's key, as the
/// settings writer has them (`lamp-update-back apply`).
pub fn return_gone_at(records: &std::path::Path, key: &[u8; 32]) -> bool {
    let records = Records::new(records.to_path_buf());
    let kept = record(&records, KEPT);
    if super::absent(&kept)
        || !super::absent(&record(&records, ACTIVE))
        || !super::absent(&record(&records, HELD))
    {
        return false;
    }
    let Ok(bytes) = regular_file::read(&kept, MAX) else {
        return false;
    };
    let Ok(job) = serde_json::from_slice::<Job>(&bytes) else {
        return false;
    };
    let Ok((build, _)) = manifest::open(job.release.as_bytes(), key) else {
        return false;
    };
    records
        .legacy_state()
        .is_ok_and(|now| updated_since(build.sequence, &build.commit, &job.old, &now))
}

/// [`restore`]'s refusal said the other way: the receipt is not the old
/// OS's own, and a build other than the move's is installed.
fn updated_since(sequence: u64, commit: &str, old: &State, now: &State) -> bool {
    now != old
        && now
            .installed
            .as_ref()
            .is_some_and(|b| b.sequence != sequence || b.commit != commit)
}

/// Offline reversal uses the original signed bytes even after the grant
/// expires. A later ordinary update forbids rewind. Undo inventories live stores.
pub fn restore(config: &Config, pin: &str, manager: &mut dyn Systemd) -> Result<(), String> {
    let records = Records::new(config.on(&config.records));
    let _lock = records.lock().map_err(|_| "update lock unavailable")?;
    let active = record(&records, ACTIVE);
    let kept = record(&records, KEPT);
    let pending = !super::absent(&active);
    if !super::absent(&record(&records, HELD))
        || pending != super::absent(&kept)
        || !super::absent(&record(&records, "self.json"))
        || !super::absent(&record(&records, "journal.json"))
    {
        return Err("missing or ambiguous migration, or update in progress".into());
    }
    // A job interrupted after the new OS started is kept, never migrated
    // back (the owner's ruling, #9961); a kept move's chosen return stays.
    if pending && keep_if_started(&records)? {
        return Err("the new OS had started: the move is kept".into());
    }
    let data = regular_file::read(if pending { &active } else { &kept }, MAX)
        .map_err(|_| "unreadable migration job")?;
    let mut job: Job = serde_json::from_slice(&data).map_err(|_| "invalid migration job")?;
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
        begin_return(&config.root, &records, &job.baseline, build.sequence)?;
        chosen_return(&mut job, &records)?;
    }
    // A manually requested undo can start after normal maintenance resumed.
    // Re-enter the guarded daemon before touching either generation.
    super::guard::ensure(&records, manager)?;
    job.undo(&config.root, &build, &records, manager)
}

/// On boot the sandboxed daemon cannot restore host files itself. Only a
/// recorded, abandoned job can request an independent offline reversal.
/// A lock held by the forward job (including its own restart) means wait.
/// A job interrupted after the new OS started (a power cut or a crash in
/// the settle) is finished as kept, never migrated back (the owner's
/// ruling, #9961). True when the abandoned job was such a one.
fn keep_if_started(records: &Records) -> Result<bool, String> {
    let bytes = regular_file::read(&record(records, ACTIVE), MAX)
        .map_err(|_| "cannot read abandoned migration")?;
    let job: Job =
        serde_json::from_slice(&bytes).map_err(|_| "cannot decode abandoned migration")?;
    // A chosen return is resumed, never kept (Reviewer 4 on #11555).
    if job.phase != Phase::Started || job.chosen_return {
        return Ok(false);
    }
    host::health::kept("the move", "interrupted after the new OS started");
    finish(records, KEPT)?;
    Ok(true)
}

pub fn recover_if_abandoned(config: &Config) -> Result<bool, String> {
    let records = Records::new(config.on(&config.records));
    let active = record(&records, ACTIVE);
    if config.root != std::path::Path::new("/") || super::absent(&active) {
        return Ok(false);
    }
    let Some(pin) = under_abandoned_lock(&records, || {
        if keep_if_started(&records)? {
            return Ok(None);
        }
        let bytes =
            regular_file::read(&active, MAX).map_err(|_| "cannot read abandoned migration")?;
        let job: Job =
            serde_json::from_slice(&bytes).map_err(|_| "cannot decode abandoned migration")?;
        let (build, _) = manifest::open(job.release.as_bytes(), &config.key)
            .map_err(|_| "invalid migration envelope")?;
        verify_running(config, &build)?;
        Ok(Some(manifest::sha256_hex(job.release.as_bytes())))
    })?
    else {
        return Ok(false);
    };
    let Some(pin) = pin else {
        return Ok(true);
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
    Ok(true)
}

fn under_abandoned_lock<T>(
    records: &Records,
    read: impl FnOnce() -> Result<T, String>,
) -> Result<Option<T>, String> {
    let _lock = match records.lock() {
        Ok(lock) => lock,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(None),
        Err(_) => return Err("cannot inspect migration lock".into()),
    };
    if super::absent(&record(records, ACTIVE)) {
        return Ok(None);
    }
    read().map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_return_refuses_changed_controls_before_activation() {
        use std::os::unix::fs::MetadataExt;
        for (kit, agent) in [(true, true), (true, false), (false, false)] {
            let (tmp, mut state, build) = host::tests::fixture();
            let root = tmp.path();
            let units = root.join("etc/systemd/system");
            let old = units.join("lamp-control.service.d");
            if !kit {
                fs::remove_file(old.join("developer.conf")).unwrap();
            }
            if agent {
                records::write_whole(&old.join("agent.conf"),
                    b"[Service]\nEnvironment=LAMP_CONTROL_LOCAL_AGENT=lampagent\nSupplementaryGroups=lamp-agents\nReadWritePaths=/run/lampos-agent\n", 0o644).unwrap();
            }
            let harness = units.join(crate::harness_install::UNIT);
            let prior =
                include_bytes!("../../../tests/fixtures/21233/lamp-update-harness.service.fixture");
            records::write_whole(&harness, prior, 0o644).unwrap();
            let baseline = host::capture(root, &state).unwrap();
            baseline.install(root, &build, &mut state).unwrap();
            baseline.publish_boot(root).unwrap();
            let records = Records::new(root.join("var/lib/lampos-update"));
            let _lock = records.lock().unwrap();
            let kept = record(&records, KEPT);
            let receipt = serde_json::to_vec(&baseline).unwrap();
            fs::write(&kept, &receipt).unwrap();
            let ino = fs::metadata(&kept).unwrap().ino();
            let baseline: host::Baseline = serde_json::from_slice(&receipt).unwrap();
            let current = units.join("pai-control.service.d");
            let dev = current.join("developer.conf");
            let local = current.join("agent.conf");
            let changed = if kit {
                pai_msgs::kit::OFF
            } else {
                pai_msgs::kit::ON
            };
            let gateway = units.join(crate::openclaw_install::UNIT);
            if agent {
                records::write_whole(&harness, crate::harness_install::TEXT.as_bytes(), 0o644)
                    .unwrap();
            }
            let installed = fs::read(&harness).unwrap();
            crate::writer_unit::write(root).unwrap();
            let writer = units.join(crate::writer_unit::UNIT);
            let scratch = units.join(".lamp-update-harness.service.lamp-update");
            let mut cases = vec![
                (
                    &scratch,
                    Some(&crate::harness_install::TEXT[..17]),
                    "unexpected generated installation during return",
                ),
                (
                    &scratch,
                    Some("foreign"),
                    "unexpected generated installation during return",
                ),
                (
                    &gateway,
                    Some("edited"),
                    "unexpected generated installation during return",
                ),
                (&dev, Some(changed), "unexpected control setting"),
                (&dev, None, "unexpected control setting"),
                (&dev, Some("changed"), "unexpected control setting"),
                (&local, Some("changed"), "unexpected control setting"),
            ];
            if kit {
                cases.push((
                    &local,
                    (!agent).then_some(pai_msgs::local_agent::DROPIN_TEXT),
                    "unexpected control setting",
                ));
            }
            let pending = current.join("developer.pending");
            let legacy = old.join("developer.pending");
            for marker in [&pending, &legacy] {
                cases.push((marker, Some("pending"), "control change in progress"));
            }
            for (path, replacement, reason) in cases {
                baseline.check_return_controls(root).unwrap();
                let before = fs::read(path).ok();
                let set = |data: Option<&[u8]>| match data {
                    Some(bytes) => records::write_whole(path, bytes, 0o644).unwrap(),
                    None => fs::remove_file(path).unwrap(),
                };
                set(replacement.map(str::as_bytes));
                assert_eq!(
                    begin_return(root, &records, &baseline, build.sequence).unwrap_err(),
                    reason
                );
                assert_eq!(fs::read(&harness).unwrap(), installed);
                assert!(writer.is_file());
                assert_eq!(fs::metadata(&kept).unwrap().ino(), ino);
                assert_eq!(fs::read(&kept).unwrap(), receipt);
                assert!(!record(&records, ACTIVE).try_exists().unwrap());
                assert!(!units.join(".lampos-rename-fence").try_exists().unwrap());
                assert!(!super::super::reserve::present(records.folder()));
                assert_eq!(
                    fs::read(path).ok().as_deref(),
                    replacement.map(str::as_bytes)
                );
                set(before.as_deref());
            }
        }
    }

    #[test]
    fn a_cut_at_the_kept_decision_cannot_free_space_early_or_reopen_undo() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let records = Records::new(root.join("var/lib/lampos-update"));
        fs::create_dir_all(root.join("etc/systemd/system")).unwrap();
        let lock = records.lock().unwrap();
        fs::write(record(&records, ACTIVE), b"pending").unwrap();
        fs::write(record(&records, "migration-reversed.json"), b"older").unwrap();
        super::super::reserve::prepare(root, records.folder()).unwrap();
        drop(lock);
        cleanup_completed(&records).unwrap();
        assert!(super::super::reserve::present(records.folder()));
        let lock = records.lock().unwrap();
        decide(&records, KEPT).unwrap();
        drop(lock);
        assert!(super::super::reserve::present(records.folder()));
        assert_eq!(under_abandoned_lock(&records, || Ok(1)).unwrap(), None);
        cleanup_completed(&records).unwrap();
        cleanup_completed(&records).unwrap();
        assert!(!super::super::reserve::present(records.folder()));
        assert_eq!(fs::read(record(&records, KEPT)).unwrap(), b"pending");
    }

    #[test]
    fn abandoned_job_is_visible_only_between_lock_owners() {
        let tmp = tempfile::tempdir().unwrap();
        let records = Records::new(tmp.path().to_owned());
        let probe = || under_abandoned_lock(&records, || Ok(1)).unwrap();
        let forward = records.lock().unwrap();
        fs::write(record(&records, ACTIVE), b"saved").unwrap();
        assert_eq!(probe(), None);
        drop(forward);
        assert_eq!(probe(), Some(1));
        let recovery = records.lock().unwrap();
        assert_eq!(probe(), None);
        finish(&records, "migration-reversed.json").unwrap();
        drop(recovery);
        assert_eq!(probe(), None);
    }

    #[test]
    fn interrupted_program_staging_reopens_the_private_record_and_reverses() {
        program_staging(None, true, false);
    }

    #[test]
    fn an_edit_during_quiet_wait_cancels_only_the_staged_programs() {
        program_staging(Some(Phase::Programs), true, false);
    }

    #[test]
    fn edits_after_parking_recover_before_the_first_fence_write() {
        for reopen in [false, true] {
            program_staging(Some(Phase::Parking), reopen, false);
        }
    }

    #[test]
    fn edit_after_stopping_returns_stores_and_replays_original_intent() {
        program_staging(Some(Phase::Stopping), true, false);
    }

    #[test]
    fn enabling_voice_after_preflight_preserves_the_link_and_restarts_voice() {
        program_staging(Some(Phase::Stopping), true, true);
    }

    fn program_staging(cut: Option<Phase>, reopen: bool, enable_voice: bool) {
        use crate::migration::{admission, fence::tests::Manager};
        let stopped = cut == Some(Phase::Stopping);
        let (tmp, old, mut build) = if stopped {
            host::tests::stock()
        } else {
            host::tests::fixture()
        };
        let root = tmp.path().canonicalize().unwrap();
        let (_inputs, _, files, programs) = host::programs::tests::fixture();
        build.files = programs.files;
        let records = Records::new(root.join("var/lib/lampos-update"));
        let _lock = records.lock().unwrap();
        records.save_state(&old).unwrap();
        let baseline = host::capture(&root, &old).unwrap();
        let mut job = Job {
            failure: None,
            skills: vec![],
            skill_scratch_owned: false,
            held_units: vec![],
            automatic_retry: true,
            body_only: false,
            after_body_only: false,
            chosen_return: false,
            isolating: false,
            isolated: None,
            phase: Phase::Programs,
            parents: host::Parents::capture(&root).unwrap(),
            release: "offline test".into(),
            before: None,
            running: Default::default(),
            old: old.clone(),
            baseline,
        };
        let graph = job.baseline.graph(&root, build.sequence).unwrap();
        job.parents.record_units(&root, &graph).unwrap();
        job.save(&records, Phase::Programs).unwrap();
        host::programs::stage(&root, &build, &files).unwrap();
        host::programs::verify(&root, &build).unwrap();
        assert!(admission::settled(&root).is_err());
        job.parents.create(&root).unwrap();
        let units = job.baseline.originals(&root).unwrap();
        if matches!(cut, Some(Phase::Parking | Phase::Stopping)) {
            job.save(&records, Phase::Parking).unwrap();
            job.baseline.legacy_boot(&root, true).unwrap();
        }
        let mut manager = Manager::default();
        let file = root.join("etc/systemd/system/lamp-body-port.service");
        let memory = root.join("var/lib/lampos-memory");
        if stopped {
            fs::create_dir_all(root.join("run/systemd/system")).unwrap();
            fs::create_dir_all(&memory).unwrap();
            fs::write(memory.join("kept"), "original").unwrap();
            manager.start_unit("lamp-voice.service").unwrap();
            job.running.insert("lamp-voice.service".into());
            graph.preflight(&units).unwrap();
            job.save(&records, Phase::Stopping).unwrap();
        }
        let extra = root.join("etc/systemd/system/lampos.target.wants/lamp-unlisted.service");
        let voice_link = extra.with_file_name("lamp-voice.service");
        let unknown = cut == Some(Phase::Parking) && !reopen;
        if unknown {
            fs::create_dir_all(extra.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink("../lamp-unlisted.service", &extra).unwrap();
            assert!(
                graph
                    .preflight(&units)
                    .unwrap_err()
                    .contains("unknown product activation")
            );
        } else if cut.is_some() {
            if enable_voice {
                fs::create_dir_all(voice_link.parent().unwrap()).unwrap();
                std::os::unix::fs::symlink("../lamp-voice.service", &voice_link).unwrap();
            } else {
                fs::write(&file, "# concurrent edit\n").unwrap();
            }
            assert!(job.baseline.originals(&root).is_err());
            if stopped {
                let why = graph
                    .prepare_with(&units, 0, &mut manager, || panic!("publication reached"))
                    .unwrap_err();
                let expected = if enable_voice {
                    "installed activation changed"
                } else {
                    "installed unit changed"
                };
                assert!(why.contains(expected), "{why}");
                assert!(root.join("var/lib/pai-memory/kept").exists());
                assert!(
                    starts::capture(&job.running, &mut manager)
                        .unwrap()
                        .is_empty()
                );
            } else if cut == Some(Phase::Parking) {
                let why = graph.preflight(&units).unwrap_err();
                assert!(why.contains("installed unit changed"), "{why}");
            }
        }
        let mut prior: Job = if reopen {
            drop(job);
            let saved = regular_file::read(&record(&records, ACTIVE), MAX).unwrap();
            serde_json::from_slice(&saved).unwrap()
        } else {
            job
        };
        if stopped {
            prior
                .reverse_files(&root, &build, &records, &mut manager)
                .unwrap();
            assert_eq!(fs::read_to_string(memory.join("kept")).unwrap(), "original");
            // The native guest owns the mount and health checks.
            let live = prior.before.as_ref().map(|b| b.live.clone());
            prior
                .restart_originals(&root, &mut manager, live.as_ref())
                .unwrap();
            assert_eq!(
                starts::capture(&prior.running, &mut manager).unwrap(),
                prior.running
            );
            finish(&records, "migration-reversed.json").unwrap();
        } else {
            prior.undo(&root, &build, &records, &mut manager).unwrap();
        }
        // Only a reversal before the fence lets automatic migration retry,
        // and only after the wait.
        let now = std::time::SystemTime::now();
        assert!(!retry_allowed(&records, now, &mut || true));
        assert_eq!(
            retry_allowed(&records, now + RETRY_AFTER, &mut || true),
            !stopped
        );
        assert!(admission::settled(&root).is_ok());
        assert_eq!(records.legacy_state().unwrap(), old);
        assert!(host::programs::verify(&root, &build).is_err());
        assert!(!root.join("var/lib/pai-setup").exists());
        assert_eq!(root.join("opt/pai").exists(), stopped);
        assert_eq!(
            fs::read(root.join("etc/tmpfiles.d/lampos.conf")).unwrap(),
            prior.baseline.rules
        );
        if unknown {
            assert_eq!(
                fs::read_link(&extra).unwrap(),
                PathBuf::from("../lamp-unlisted.service")
            );
            assert!(host::capture(&root, &old).is_err());
            fs::remove_file(extra).unwrap();
            host::capture(&root, &old).unwrap();
        } else if enable_voice {
            assert_eq!(
                fs::read_link(&voice_link).unwrap(),
                PathBuf::from("../lamp-voice.service")
            );
            let fresh = host::capture(&root, &old).unwrap();
            assert!(
                fresh
                    .enabled
                    .contains(&"lampos.target.wants/lamp-voice.service".to_owned())
            );
            fresh.graph(&root, build.sequence).unwrap();
        } else if cut.is_some() {
            assert_eq!(fs::read_to_string(file).unwrap(), "# concurrent edit\n");
            host::capture(&root, &old).unwrap();
        } else {
            prior.baseline.verify_restored(&root).unwrap();
        }
    }

    #[test]
    fn unreadable_memory_keeps_only_live_data_and_restarts_verified_product() {
        held_memory(false);
    }

    #[test]
    fn unsealable_memory_waits_for_restarting_voice_and_keeps_data_fenced() {
        held_memory(true);
    }

    #[test]
    fn a_return_is_gone_only_once_another_build_than_the_moves_is_installed() {
        let build = |sequence, commit: &str| Build {
            sequence,
            commit: commit.into(),
        };
        let old = State {
            installed: Some(build(21233, "old")),
            ..State::default()
        };
        let at = |installed: Option<Build>| State {
            installed,
            ..State::default()
        };
        // The old OS's own receipt: a return is possible.
        assert!(!updated_since(22335, "moved", &old, &old));
        // The move's own build: still possible.
        assert!(!updated_since(
            22335,
            "moved",
            &old,
            &at(Some(build(22335, "moved")))
        ));
        // Nothing said installed: unclear, so no.
        assert!(!updated_since(22335, "moved", &old, &at(None)));
        // An ordinary update since the move (Nova, 22335 then 22337): gone.
        assert!(updated_since(
            22335,
            "moved",
            &old,
            &at(Some(build(22337, "next")))
        ));
        // The same number from another commit is another build.
        assert!(updated_since(
            22335,
            "moved",
            &old,
            &at(Some(build(22335, "other")))
        ));
    }

    /// Reviewer 1 on #11546: a kept move's record says `Started`, and its
    /// chosen return must still put the stores back under their old names,
    /// as a `Switch` job's does.
    #[test]
    fn a_kept_moves_chosen_return_puts_the_stores_back() {
        use crate::migration::fence::tests::Manager;
        let (tmp, mut state, build) = host::tests::profiled_stock();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("run/systemd/system")).unwrap();
        let old = root.join("var/lib/lampos-memory");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("kept"), b"remembered").unwrap();
        let records = Records::new(root.join("var/lib/lampos-update"));
        let _lock = records.lock().unwrap();
        let mut manager = Manager::default();
        manager.queued = Some(vec![]);
        let baseline = host::capture(&root, &state).unwrap();
        let graph = baseline.graph(&root, build.sequence).unwrap();
        let mut job = Job {
            phase: Phase::Switch,
            failure: None,
            skills: vec![],
            skill_scratch_owned: false,
            held_units: vec![],
            automatic_retry: true,
            body_only: false,
            after_body_only: false,
            chosen_return: false,
            isolating: false,
            isolated: None,
            before: None,
            running: Default::default(),
            parents: host::Parents::capture(&root).unwrap(),
            old: state.clone(),
            release: "offline".into(),
            baseline,
        };
        job.parents.record_units(&root, &graph).unwrap();
        job.parents.create(&root).unwrap();
        job.save(&records, Phase::Switch).unwrap();
        graph
            .prepare(&job.baseline.originals(&root).unwrap(), 0, &mut manager)
            .unwrap();
        job.baseline.install(&root, &build, &mut state).unwrap();
        graph
            .finish_with(true, &mut manager, || {
                setting_paths::apply(&root, records.folder(), true)
            })
            .unwrap();
        // As the forward leaves a kept move: Started, then kept.
        job.save(&records, Phase::Started).unwrap();
        finish(&records, KEPT).unwrap();
        let new = root.join("var/lib/pai-memory");
        assert_eq!(fs::read(new.join("kept")).unwrap(), b"remembered");
        // The chosen return reads the kept record, as `restore` does.
        let bytes = regular_file::read(&record(&records, KEPT), MAX).unwrap();
        let mut kept: Job = serde_json::from_slice(&bytes).unwrap();
        assert!(kept.phase == Phase::Started);
        fs::rename(record(&records, KEPT), record(&records, ACTIVE)).unwrap();
        // Before the first store moves back (Reviewer 4 on #11555): a cut
        // from here is resumed as a return, never kept half back.
        chosen_return(&mut kept, &records).unwrap();
        assert!(!keep_if_started(&records).unwrap());
        assert!(!super::super::absent(&record(&records, ACTIVE)));
        let bytes = regular_file::read(&record(&records, ACTIVE), MAX).unwrap();
        let resumed: Job = serde_json::from_slice(&bytes).unwrap();
        assert!(resumed.chosen_return && resumed.phase == Phase::Switch);
        let mut kept = resumed;
        let _ring = essentials::ring(&root);
        let _ = kept.undo(&root, &build, &records, &mut manager);
        assert_eq!(fs::read(old.join("kept")).unwrap(), b"remembered");
        assert!(!new.exists());
    }

    fn held_memory(bad_link: bool) {
        use crate::migration::fence::tests::Manager;
        use std::os::unix::fs::symlink;
        let (tmp, mut state, build) = host::tests::profiled_stock();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("run/systemd/system")).unwrap();
        let wants = root.join("etc/systemd/system/lampos.target.wants");
        fs::create_dir_all(&wants).unwrap();
        for name in [
            "lamp-memory.service",
            "lamp-voice.service",
            "lamp-expression.service",
            "lamp-body.service",
        ] {
            symlink(format!("../{name}"), wants.join(name)).unwrap();
        }
        let old = root.join("var/lib/lampos-memory");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("kept"), b"forgotten").unwrap();
        let records = Records::new(root.join("var/lib/lampos-update"));
        let _lock = records.lock().unwrap();
        let mut manager = Manager::default();
        manager.queued = Some(vec![]);
        let baseline = host::capture(&root, &state).unwrap();
        let graph = baseline.graph(&root, build.sequence).unwrap();
        let mut job = Job {
            phase: Phase::Switch,
            failure: None,
            skills: vec![],
            skill_scratch_owned: false,
            held_units: vec![],
            automatic_retry: true,
            body_only: false,
            after_body_only: false,
            chosen_return: false,
            isolating: false,
            isolated: None,
            before: bad_link.then(host::health::Before::default),
            running: ["lamp-memory.service".to_owned()].into_iter().collect(),
            parents: host::Parents::capture(&root).unwrap(),
            old: state.clone(),
            release: "offline".into(),
            baseline,
        };
        job.parents.record_units(&root, &graph).unwrap();
        job.parents.create(&root).unwrap();
        job.save(&records, Phase::Switch).unwrap();
        graph
            .prepare(&job.baseline.originals(&root).unwrap(), 0, &mut manager)
            .unwrap();
        job.baseline.install(&root, &build, &mut state).unwrap();
        let profile = root.join("etc/pai/robot.toml");
        let original = fs::read(&profile).unwrap();
        // Keep the old inode allocated even on filesystems that recycle it.
        let _original = fs::File::open(&profile).unwrap();
        // Reviewer 1 on #11567: the updater's restart in the commit binds
        // the fresh bus, so the old one is set aside before it.
        fs::create_dir_all(root.join("run/lampos-bus")).unwrap();
        manager.watch = Some(root.join(format!("run/lampos-bus.before-{}", build.sequence)));
        commit(&graph, &root, build.sequence, &mut manager, || {
            setting_paths::apply(&root, records.folder(), true)
        })
        .unwrap();
        assert!(manager.restarts.iter().any(|u| u == crate::round::OWN_UNIT));
        assert_eq!(
            manager.watched.first(),
            Some(&true),
            "the updater restarted before the old bus was set aside"
        );
        assert_ne!(fs::read(&profile).unwrap(), original);
        let new = root.join("var/lib/pai-memory");
        fs::remove_file(new.join("kept")).unwrap();
        fs::write(new.join("memory-days.sqlite3"), b"unreadable").unwrap();
        if bad_link {
            // A folder deeper than the walk goes: the person's memories
            // cannot be verified (a link no longer is: it is left out).
            let mut deep = new.join("private");
            for _ in 0..130 {
                deep.push("d");
            }
            fs::create_dir_all(&deep).unwrap();
            // Exercise a broad isolation like the pressure cut. The
            // temporary Voice layout is needed even when unrelated
            // programs, timers and sockets also have to stay stopped.
            for store in [
                "pai/voice",
                "pai-apps-state",
                "pai-tasks",
                "pai-schedule",
                "pai-actions",
            ] {
                fs::create_dir_all(root.join("var/lib").join(store)).unwrap();
            }
            manager.fault = 14;
        }
        let _ring = essentials::ring(&root);
        let why = job.undo(&root, &build, &records, &mut manager).unwrap_err();
        assert!(why.contains("migration held"), "{why}");
        assert_eq!(
            fs::read(root.join("etc/lampOS/robot.toml")).unwrap(),
            original
        );
        starts::legacy_only(&mut manager).unwrap();
        // A move by rename has no seal (the owner's rule, #9961): the
        // memories go back under their old name as they are, and the
        // per-person check there holds them, isolated, for review.
        assert!(!new.exists());
        assert!(!old.join("kept").exists());
        assert!(
            job.isolated
                .as_ref()
                .is_some_and(|i| i.iter().any(|s| s == "var/lib/lampos-memory"))
        );
        if bad_link {
            assert!(why.contains("per-person verification failed"), "{why}");
            assert!(job.before.as_ref().unwrap().live.is_empty());
            // Body was not live in this baseline: the return queues it.
            assert!(
                manager
                    .queued
                    .as_ref()
                    .unwrap()
                    .iter()
                    .any(|u| u == BODY_UNIT)
            );
            assert!(super::super::absent(&record(&records, ACTIVE)));
            assert_eq!(manager.fault, 0);
            // 21233's camera socket and template are no longer the move's
            // (#10152): left as found, so not held either; their sandbox
            // never reached the eyes' store.
            assert_eq!(job.held_units.len(), 18, "{:?}", job.held_units);
            assert!(!job.held_units.iter().any(|u| u.contains("eyes-camera")));
            let drop =
                root.join("etc/systemd/system/lamp-voice.service.d/zzzz-lampos-store-held.conf");
            let policy = fs::read_to_string(drop).unwrap();
            assert!(
                policy.contains("TemporaryFileSystem=/var/lib/lampOS/voice/sessions:mode=0700")
            );
            assert!(policy.contains("InaccessiblePaths=-/var/lib/pai/voice"));
            // The held store is kept as found.
            assert!(old.join("private").join("d").is_dir());
        }
        assert_eq!(
            fs::read(old.join("memory-days.sqlite3")).unwrap(),
            b"unreadable"
        );
        assert!(job.held_units.iter().any(|s| s == "lamp-memory.service"));
        let live = starts::capture(&job.baseline.independent(), &mut manager).unwrap();
        assert_eq!(live.len(), 3);
        assert!(!live.contains("lamp-memory.service"));
        assert_eq!(
            held_health(records.folder()).unwrap()["automatic_retry"],
            false
        );
    }

    #[test]
    fn incomplete_cleanup_restarts_only_legacy_and_stops_automatic_recovery() {
        use crate::migration::{admission, fence::tests::Manager};
        let (tmp, old, build) = host::tests::fixture();
        let root = tmp.path().canonicalize().unwrap();
        let records = Records::new(root.join("var/lib/lampos-update"));
        let lock = records.lock().unwrap();
        records.save_state(&old).unwrap();
        let mut job = Job {
            failure: None,
            skills: vec![],
            skill_scratch_owned: false,
            held_units: vec![],
            automatic_retry: true,
            body_only: false,
            after_body_only: false,
            chosen_return: false,
            isolating: false,
            isolated: None,
            phase: Phase::Graph,
            parents: host::Parents::capture(&root).unwrap(),
            release: "offline test".into(),
            before: None,
            running: Default::default(),
            baseline: host::capture(&root, &old).unwrap(),
            old,
        };
        job.save(&records, Phase::Graph).unwrap();
        fs::create_dir_all(root.join("run/systemd/system")).unwrap();
        // Empty program inventory cannot complete withdrawal.
        let mut manager = Manager::default();
        let _ring = essentials::ring(&root);
        let why = job.undo(&root, &build, &records, &mut manager).unwrap_err();
        assert!(why.contains("migration held"), "{why}");
        starts::legacy_only(&mut manager).unwrap();
        let saved: Job =
            serde_json::from_slice(&fs::read(record(&records, HELD)).unwrap()).unwrap();
        assert!(saved.failure.is_some());
        let status = held_health(records.folder()).unwrap();
        assert_eq!(status["automatic_retry"], false);
        assert!(!status.to_string().contains("offline test"));
        assert!(admission::settled(&root).is_err());
        drop(lock);
        assert_eq!(under_abandoned_lock(&records, || Ok(1)).unwrap(), None);
    }

    // A lamp that booted, spoke and updated with a dead Body gets that back.
    // A Body that was live before the switch must come back up.
    #[test]
    fn a_return_queues_a_body_that_was_dead_before_the_switch() {
        for live_before in [false, true] {
            return_with_dead_body(live_before);
        }
    }

    #[test]
    fn a_return_gives_bt3_back_to_the_kits_stand_in() {
        use crate::hatv2_buttons as v2;
        use crate::migration::fence::tests::Manager;
        use std::os::unix::fs::PermissionsExt;
        let (tmp, old, build) = host::tests::fixture();
        let root = tmp.path().canonicalize().unwrap();
        // As a lamp has them, whatever the test's umask.
        let pins = root.join("etc/lampOS/controls/controls-pins.json");
        fs::create_dir_all(pins.parent().unwrap()).unwrap();
        fs::set_permissions(pins.parent().unwrap(), fs::Permissions::from_mode(0o755)).unwrap();
        crate::records::write_whole(
            &pins,
            include_bytes!("../../../../controls/fixtures/privacy-pins-hat-v2.json"),
            0o644,
        )
        .unwrap();
        let kit = fs::read("tests/fixtures/lamp-hatv2-reset.service").unwrap();
        let unit = root.join(&v2::STAND_IN_PATH[1..]);
        crate::records::write_whole(&unit, &kit, 0o644).unwrap();
        let records = Records::new(root.join("var/lib/lampos-update"));
        let _lock = records.lock().unwrap();
        records.save_state(&old).unwrap();
        let mut before = host::health::Before::default();
        before.live.extend(
            [
                "lamp-health.service",
                "lamp-voice.service",
                "lamp-expression.service",
                BODY_UNIT,
            ]
            .map(String::from),
        );
        let baseline = host::capture(&root, &old).unwrap();
        assert!(baseline.stand_in_aside());
        let mut job = Job {
            failure: None,
            skills: vec![],
            skill_scratch_owned: false,
            held_units: vec![],
            automatic_retry: true,
            body_only: false,
            after_body_only: false,
            chosen_return: false,
            isolating: false,
            isolated: None,
            phase: Phase::Graph,
            parents: host::Parents::capture(&root).unwrap(),
            release: "offline test".into(),
            before: Some(before),
            running: Default::default(),
            baseline,
            old,
        };
        job.save(&records, Phase::Graph).unwrap();
        fs::create_dir_all(root.join("run/systemd/system")).unwrap();
        let mut manager = Manager::default();
        manager.queued = Some(vec![]);
        let _ring = essentials::ring(&root);
        let _ = job.undo(&root, &build, &records, &mut manager);
        assert!(
            manager
                .queued
                .as_ref()
                .unwrap()
                .contains(&v2::STAND_IN.to_owned())
        );
        assert_eq!(fs::read(&unit).unwrap(), kit);
    }

    fn return_with_dead_body(live_before: bool) {
        use crate::migration::fence::tests::Manager;
        let (tmp, old, build) = host::tests::fixture();
        let root = tmp.path().canonicalize().unwrap();
        let records = Records::new(root.join("var/lib/lampos-update"));
        let _lock = records.lock().unwrap();
        records.save_state(&old).unwrap();
        let mut before = host::health::Before::default();
        before.live.extend(
            [
                "lamp-health.service",
                "lamp-voice.service",
                "lamp-expression.service",
            ]
            .map(String::from),
        );
        if live_before {
            before.live.insert(BODY_UNIT.into());
        }
        let mut job = Job {
            failure: None,
            skills: vec![],
            skill_scratch_owned: false,
            held_units: vec![],
            automatic_retry: true,
            body_only: false,
            after_body_only: false,
            chosen_return: false,
            isolating: false,
            isolated: None,
            phase: Phase::Graph,
            parents: host::Parents::capture(&root).unwrap(),
            release: "offline test".into(),
            before: Some(before),
            running: Default::default(),
            baseline: host::capture(&root, &old).unwrap(),
            old,
        };
        job.save(&records, Phase::Graph).unwrap();
        fs::create_dir_all(root.join("run/systemd/system")).unwrap();
        let mut manager = Manager::default();
        manager.broken.insert(BODY_UNIT.into());
        manager.queued = Some(vec![]);
        let _ring = essentials::ring(&root);
        let why = job.undo(&root, &build, &records, &mut manager).unwrap_err();
        let voice = ["lamp-voice.service".to_owned()];
        let states = manager.states(&voice).unwrap();
        if live_before {
            assert!(why.contains("legacy restart unconfirmed"), "{why}");
            assert!(super::super::absent(&record(&records, HELD)));
        } else {
            assert!(why.contains("migration held"), "{why}");
            assert!(!why.contains("unconfirmed"), "{why}");
            assert!(!super::super::absent(&record(&records, HELD)));
            assert!(super::super::absent(&record(&records, ACTIVE)));
            assert_eq!(manager.queued.as_deref(), Some(&[BODY_UNIT.to_owned()][..]));
            assert_eq!(states[0].active, "active");
            starts::legacy_only(&mut manager).unwrap();
        }
    }

    /// The PM on #9961 (c7844240544), from Finn's, Nova's and Alex's held
    /// returns on 22218: once the files are back, what the old OS does not
    /// confirm is said and the return stands. Only the new OS still running
    /// refuses.
    #[test]
    fn a_return_stands_whatever_the_old_os_does_not_confirm() {
        use crate::migration::fence::tests::Manager;
        let mut before = host::health::Before::default();
        before.live.extend(
            [
                "lamp-health.service",
                "lamp-voice.service",
                "lamp-setup-reset.service",
            ]
            .map(String::from),
        );
        for why in [
            "previously healthy diagnostic missing or degraded",
            "lamp-voice.service: restart count not zero",
            "required unit did not start: lamp-setup-reset.service",
        ] {
            let mut legacy = Manager::default();
            legacy.start_unit("lampos.target").unwrap();
            let mut confirm = |_: &mut dyn Systemd, _: &host::health::Before| Err(why.to_owned());
            assert_eq!(
                back(&before, &mut legacy, &mut confirm).unwrap(),
                Back::Said(why.into())
            );
            // The new OS still running is the one refusal.
            let mut both = Manager::default();
            both.start_unit("lampos.target").unwrap();
            both.start_unit("pai.target").unwrap();
            let mut confirm = |_: &mut dyn Systemd, _: &host::health::Before| Err(why.to_owned());
            assert_eq!(
                back(&before, &mut both, &mut confirm).unwrap_err(),
                "expected only the legacy target active"
            );
        }
        let mut legacy = Manager::default();
        legacy.start_unit("lampos.target").unwrap();
        let mut confirm = |_: &mut dyn Systemd, _: &host::health::Before| Ok(());
        assert_eq!(
            back(&before, &mut legacy, &mut confirm).unwrap(),
            Back::Confirmed
        );
        // Case 5 row 2 still holds: a Body live before is queued.
        before.live.insert(BODY_UNIT.into());
        let mut dead = Manager::default();
        dead.broken.insert(BODY_UNIT.into());
        let mut confirm = |_: &mut dyn Systemd, b: &host::health::Before| {
            if b.live.contains(BODY_UNIT) {
                Err("essential service not running: lamp-body.service".into())
            } else {
                Ok(())
            }
        };
        assert!(matches!(
            back(&before, &mut dead, &mut confirm).unwrap(),
            Back::BodyQueued(_)
        ));
    }

    /// Case 5, row 2 (PM ruling): a Body live before the switch and dead
    /// after the fence is the one failure the return may finish without.
    #[test]
    fn case5_a_body_only_failure_after_the_fence_finishes_the_return() {
        use crate::migration::fence::tests::Manager;
        let mut before = host::health::Before::default();
        before.live.extend(
            [
                "lamp-health.service",
                "lamp-voice.service",
                "lamp-expression.service",
                BODY_UNIT,
            ]
            .map(String::from),
        );
        let why = || "essential service not running: lamp-body.service".to_owned();
        let seen = std::cell::RefCell::new(Vec::new());
        let mut confirm = |_: &mut dyn Systemd, b: &host::health::Before| {
            seen.borrow_mut().push(b.clone());
            Ok(())
        };
        let mut dead = Manager::default();
        dead.broken.insert(BODY_UNIT.into());
        dead.start_unit(BODY_UNIT).unwrap_err();
        body_only_return(&before, why(), &mut dead, &mut confirm).unwrap();
        assert_eq!(seen.borrow().len(), 1);
        assert!(!seen.borrow()[0].live.contains(BODY_UNIT));
        assert!(seen.borrow()[0].live.contains("lamp-voice.service"));
        // Anything else still failing keeps the first failure.
        let mut failing = |_: &mut dyn Systemd, _: &host::health::Before| Err("voice".into());
        assert_eq!(
            body_only_return(&before, why(), &mut dead, &mut failing).unwrap_err(),
            why()
        );
        // A Body running now: something else failed.
        let mut running = Manager::default();
        running.start_unit(BODY_UNIT).unwrap();
        assert_eq!(
            body_only_return(&before, why(), &mut running, &mut confirm).unwrap_err(),
            why()
        );
        // A Body that was down before already has its own path.
        let mut down_before = before.clone();
        down_before.live.remove(BODY_UNIT);
        assert_eq!(
            body_only_return(&down_before, why(), &mut dead, &mut confirm).unwrap_err(),
            why()
        );
    }

    /// Case 5, row 2 (PM ruling): after a Body-only return, automatic
    /// migration waits for Body and R1's 6 h; a second one, or a person's
    /// own return, stops it for good; any other reversal after the fence
    /// stays for a person.
    #[test]
    fn case5_a_body_only_return_is_tried_again_once_then_stops() {
        let tmp = tempfile::tempdir().unwrap();
        let records = Records::new(tmp.path().canonicalize().unwrap().join("records"));
        fs::create_dir_all(records.folder()).unwrap();
        let now = std::time::SystemTime::now();
        let later = now + RETRY_AFTER + Duration::from_secs(3600);
        let write = |extra: &str| {
            fs::write(
                record(&records, "migration-reversed.json"),
                format!("{{\"phase\":{}{extra}}}", serde_json::json!(Phase::Graph)),
            )
            .unwrap();
        };
        write(",\"body_only\":true");
        assert!(!retry_allowed(&records, now, &mut || true));
        assert!(!retry_allowed(&records, later, &mut || false));
        assert!(retry_allowed(&records, later, &mut || true));
        for stop in [
            ",\"body_only\":true,\"after_body_only\":true",
            ",\"body_only\":true,\"chosen_return\":true",
            "",
        ] {
            write(stop);
            assert!(!retry_allowed(&records, later, &mut || true), "{stop}");
        }
        // The next forward's mark, kept across a reversal before the fence.
        let before_fence = |extra: &str| {
            fs::write(
                record(&records, "migration-reversed.json"),
                format!("{{\"phase\":{}{extra}}}", serde_json::json!(Phase::Parking)),
            )
            .unwrap();
        };
        write(",\"body_only\":true");
        assert!(follows_body_only(&records));
        before_fence(",\"after_body_only\":true");
        assert!(follows_body_only(&records));
        before_fence("");
        assert!(!follows_body_only(&records));
    }

    /// R4's note on #11546: a power cut or crash after the new OS started
    /// (in the settle) is finished as kept at boot, never migrated back. A
    /// job cut before the start still goes to `migrate-back`.
    #[test]
    fn a_job_cut_after_the_start_is_kept_at_recovery() {
        let (tmp, old, _) = host::tests::fixture();
        let root = tmp.path().canonicalize().unwrap();
        let records = Records::new(root.join("var/lib/lampos-update"));
        let _lock = records.lock().unwrap();
        records.save_state(&old).unwrap();
        let mut job = Job {
            failure: None,
            skills: vec![],
            skill_scratch_owned: false,
            held_units: vec![],
            automatic_retry: true,
            body_only: false,
            after_body_only: false,
            chosen_return: false,
            isolating: false,
            isolated: None,
            phase: Phase::Programs,
            parents: host::Parents::capture(&root).unwrap(),
            release: "offline test".into(),
            before: None,
            running: Default::default(),
            baseline: host::capture(&root, &old).unwrap(),
            old,
        };
        // Cut before the start: not this path's to keep.
        job.save(&records, Phase::Switch).unwrap();
        assert!(!keep_if_started(&records).unwrap());
        assert!(!super::super::absent(&record(&records, ACTIVE)));
        // Cut after the start: kept.
        job.save(&records, Phase::Started).unwrap();
        assert!(keep_if_started(&records).unwrap());
        assert!(super::super::absent(&record(&records, ACTIVE)));
        assert!(!super::super::absent(&record(&records, KEPT)));
    }

    #[test]
    fn health_failure_cannot_be_counted_as_a_switch() {
        assert!(health(|| Err("missing".into()), Duration::ZERO).is_err());
        assert!(health(|| Ok(()), Duration::ZERO).is_ok());
    }

    /// The owner's ruling (#9961, 18 Dec): after the new OS has started, a
    /// voice that never reports, or any other part or unit, is said part by
    /// part and the move kept. Lamp-dbda's 22108 move is the case.
    #[test]
    fn after_the_start_a_voice_that_never_reports_keeps_the_move() {
        let mut looks = 0;
        let said = settle(
            || {
                looks += 1;
                Err("voice: previously healthy, now missing or degraded; \
                     expression: previously healthy, now missing or degraded"
                    .into())
            },
            Duration::ZERO,
        );
        assert_eq!(looks, 1);
        assert_eq!(
            said,
            [
                "voice: previously healthy, now missing or degraded",
                "expression: previously healthy, now missing or degraded"
            ]
        );
        assert!(settle(|| Ok(()), Duration::ZERO).is_empty());
    }
}
