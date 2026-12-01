//! Keep npm and the new package's first run outside the gateway interruption.
//! systemd checks the same advisory lock before every start (including PartOf
//! jobs). A synchronous stop drains any start that already passed that check.

use super::*;
use std::time::Instant;

const SWITCH_LOCK: &str = "openclaw-switch.lock";
const LISTEN_WITHIN: Duration = Duration::from_secs(180);

#[derive(PartialEq, Eq)]
enum OnUnknown {
    TryRunning,
    ResumeAfterStop,
    WaitForSelection,
}

pub(super) struct Cutover<'a> {
    root: &'a Path,
    read_selection: &'a mut dyn FnMut() -> Gateway,
    pub(super) previous: bool,
    pub(super) accepted: bool,
    on_unknown: OnUnknown,
    stopped_at: Option<Instant>,
    gate: Option<fs::File>,
    handoff: Option<fs::File>,
    pub(super) tasks_merge_requested: bool,
    stage: Option<staged::Staged>,
    activation: Option<activation::Activation>,
    displaced_home: bool,
    old_scripts: Vec<(&'static str, String)>,
}

impl<'a> Cutover<'a> {
    pub(super) fn new(root: &'a Path, read_selection: &'a mut dyn FnMut() -> Gateway) -> Self {
        // A previous package can have a different layout or lockfile.
        let previous = on(root, NODE).is_file()
            && (on(root, OPENCLAW).is_file() || on(root, PREFIX).join("bin/openclaw").is_file())
            && on(root, NS).is_file()
            && on(root, WRAPPER).is_file();
        Self {
            root,
            read_selection,
            previous,
            accepted: false,
            on_unknown: OnUnknown::TryRunning,
            stopped_at: None,
            gate: None,
            handoff: None,
            tasks_merge_requested: false,
            stage: None,
            activation: None,
            displaced_home: false,
            old_scripts: Vec::new(),
        }
    }

    /// Every installer read, including verification and rollback, observes an
    /// explicit switch away. A later missing reply cannot undo that decision.
    pub(super) fn selection(&mut self) -> Gateway {
        let selection = (self.read_selection)();
        if selection == Gateway::NotWanted {
            self.on_unknown = OnUnknown::WaitForSelection;
        }
        selection
    }

    pub(super) fn keep_entry_points(&self, run: &mut Runner) -> bool {
        self.previous
            || (self.stopped_at.is_none()
                && unit_path(self.root).is_file()
                && run(&MAIN_PID.map(str::to_owned)).is_ok_and(|pid| has_main_pid(&pid)))
    }

    pub(super) fn activate(
        &mut self,
        staged: staged::Staged,
        uid: &str,
        records: &Path,
        run: &mut Runner,
        say: &mut dyn FnMut(&str),
    ) -> Result<bool, String> {
        if self.previous {
            for path in [NS, WRAPPER] {
                let text = fs::read_to_string(on(self.root, path))
                    .map_err(|e| format!("save previous {path}: {e}"))?;
                self.old_scripts.push((path, text));
            }
        }
        // A previous round may have written the unit but failed to reload
        // systemd. Its ExecCondition must be loaded before the first stop.
        let loaded = run(&[
            "systemctl",
            "show",
            "-p",
            "NeedDaemonReload",
            "--value",
            "--",
            UNIT,
        ]
        .map(str::to_owned))?;
        if loaded.trim() != "no" {
            run(&["systemctl", "daemon-reload"].map(str::to_owned))?;
        }
        // Keep both guards local until a stop is authorized. On a deferral
        // they drop before the staged npm tree is removed.
        let handoff = Self::lock_handoff(records)?;
        let gate = lock_named(records, SWITCH_LOCK, "OpenClaw switch")?;
        let running = running_before_switch(run)?;
        let selection = self.selection();
        if running && selection == Gateway::Unknown {
            say(
                "OpenClaw's package switch deferred: the gateway is running and lamp-tasks has not confirmed the selection",
            );
            return Ok(false);
        }
        self.on_unknown = if running && selection == Gateway::Wanted {
            OnUnknown::ResumeAfterStop
        } else {
            OnUnknown::WaitForSelection
        };
        staged
            .begin_switch()
            .map_err(|e| format!("protect staged package before switching: {e}"))?;
        self.handoff = Some(handoff);
        self.gate = Some(gate);
        self.stage = Some(staged);
        self.stopped_at = Some(Instant::now());
        say(&format!(
            "{UNIT}: staged Node, npm, plugin and --version verified; stopping for the package switch (previously running: {running})"
        ));
        run(&["systemctl", "stop", UNIT].map(str::to_owned))
            .map_err(|e| format!("stop {UNIT} before switching packages: {e}"))?;
        ensure_home(self.root, uid, run, say, &mut self.displaced_home)?;
        let started = Instant::now();
        self.activation
            .insert(activation::Activation::open(self.root)?)
            .switch()?;
        say(&format!(
            "{UNIT}: switched the complete Node and npm directories in {} ms",
            started.elapsed().as_millis()
        ));
        Ok(true)
    }

    fn lock_handoff(records: &Path) -> Result<fs::File, String> {
        crate::hermes_schedule::openclaw_handoff_lock(
            records,
            rustix::fs::FlockOperation::LockExclusive,
        )
        .map_err(|e| format!("lock gateway handoff: {e}"))
    }

    pub(super) fn serving_or_deferred(&mut self) {
        self.handoff.take();
    }

    pub(super) fn allow_start(&mut self) {
        self.gate.take();
    }

    /// An unanswered selection preserves the service state we observed before
    /// our own stop. Installed files alone never authorize a cold start.
    pub(super) fn may_start(&self, selection: Gateway) -> bool {
        selection == Gateway::Wanted
            || (selection == Gateway::Unknown && self.on_unknown == OnUnknown::ResumeAfterStop)
    }

    /// Maintenance of unchanged pins can restart an already running service.
    pub(super) fn may_try_restart(&mut self) -> bool {
        match self.selection() {
            Gateway::Wanted => true,
            Gateway::Unknown => self.on_unknown == OnUnknown::TryRunning,
            Gateway::NotWanted => false,
        }
    }

    /// Returns true for a serving gateway, false when an explicit selection
    /// handed it back to the keeper. Only the former needs another listener check.
    pub(super) fn verify_started(
        &mut self,
        run: &mut Runner,
        say: &mut dyn FnMut(&str),
    ) -> Result<bool, String> {
        let began = Instant::now();
        for check in 0..=LISTEN_WITHIN.as_secs() / SETTLE_EVERY.as_secs() {
            if self.selection() == Gateway::NotWanted {
                say(&format!(
                    "{UNIT}: selection changed during startup; the gateway keeper follows the new selection"
                ));
                return Ok(false);
            }
            if listening(run) {
                if let Some(start) = self.stopped_at {
                    say(&format!(
                        "{UNIT}: active and listening on {PORT}, {} ms since the install requested stop",
                        start.elapsed().as_millis()
                    ));
                }
                return Ok(true);
            }
            let remaining = LISTEN_WITHIN.saturating_sub(began.elapsed());
            if remaining.is_zero() {
                break;
            }
            if check < LISTEN_WITHIN.as_secs() / SETTLE_EVERY.as_secs() {
                std::thread::sleep(SETTLE_SLEEP.min(remaining));
            }
        }
        Err(format!(
            "{UNIT} did not become active and listen on {PORT} within {} s",
            LISTEN_WITHIN.as_secs()
        ))
    }

    pub(super) fn recover(&mut self, run: &mut Runner, records: &Path, say: &mut dyn FnMut(&str)) {
        if self.stopped_at.is_none() {
            return;
        }
        if let Err(why) = self.restore(run, records, say) {
            // On an I/O failure the previous tree may still be in the stage.
            // Retain it for diagnosis instead of deleting the only good copy.
            // With every exchange reversed it holds only the candidate: it is
            // discarded, so a later try finds no leftover (c0a4, #9007).
            let reversed = self
                .activation
                .as_ref()
                .is_none_or(activation::Activation::restored);
            if !reversed && let Some(stage) = &mut self.stage {
                match stage.retain() {
                    Ok(path) => say(&format!(
                        "OpenClaw recovery files kept at {}",
                        path.display()
                    )),
                    Err(e) => say(&format!(
                        "OpenClaw recovery files remain at {}: {e}",
                        stage.path.display()
                    )),
                }
            }
            say(&format!(
                "{UNIT}: previous runtime recovery incomplete: {why}"
            ));
        } else if self.previous {
            say(&format!(
                "{UNIT}: previous runtime kept; its start follows the current agent selection"
            ));
        }
    }

    fn restore(
        &mut self,
        run: &mut Runner,
        records: &Path,
        say: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        if self.handoff.is_none() {
            self.handoff = Some(Self::lock_handoff(records)?);
        }
        if let Some(activation) = &mut self.activation {
            if self.gate.is_none() {
                self.gate = Some(lock_named(records, SWITCH_LOCK, "OpenClaw rollback")?);
                run(&["systemctl", "stop", UNIT].map(str::to_owned))?;
            }
            activation.rollback()?;
            for (path, text) in &self.old_scripts {
                write_root_file(self.root, path, text, 0o755)?;
            }
        }
        if self.displaced_home {
            let live = on(self.root, PLACE);
            let saved = on(self.root, ASIDE);
            if fs::symlink_metadata(&live).is_ok() {
                rustix::fs::renameat_with(
                    rustix::fs::CWD,
                    &saved,
                    rustix::fs::CWD,
                    &live,
                    rustix::fs::RenameFlags::EXCHANGE,
                )
                .map_err(|e| format!("restore original {PLACE}: {e}"))?;
            } else {
                fs::rename(&saved, &live).map_err(|e| format!("restore original {PLACE}: {e}"))?;
            }
        }
        if self.previous && self.tasks_merge_requested {
            if let Err(why) =
                run(&["systemctl", "try-restart", "lamp-tasks.service"].map(str::to_owned))
            {
                say(&format!(
                    "lamp-tasks could not reconcile the restored OpenClaw package: {why}"
                ));
            }
            // lamp-tasks owns this merge and preserves concurrent config edits.
            // The old package may predate the candidate's search plugin.
            if !on(self.root, SEARXNG_DIR).is_dir() {
                for _ in 0..SEARCH_MERGE_AT_MOST.as_secs() / SETTLE_EVERY.as_secs() {
                    if !names_searxng(self.root) {
                        break;
                    }
                    std::thread::sleep(SETTLE_SLEEP);
                }
                if names_searxng(self.root) {
                    say(
                        "lamp-tasks has not removed the old search path; checking the restored gateway's startup",
                    );
                }
            }
        }
        self.allow_start();
        if !self.previous {
            return Ok(());
        }
        let Some(_start) = hermes_gateway::start_lock(records) else {
            // The other gateway is changing. The keeper rechecks selection.
            return Ok(());
        };
        if self.selection() != Gateway::NotWanted {
            reset_failed(run)?;
            let at_start = self.selection();
            if self.may_start(at_start) && hermes_down(run) && !hermes_gateway::enabled(self.root) {
                run(&["systemctl", "start", UNIT].map(str::to_owned))?;
                drop(_start);
                self.verify_started(run, say)?;
            }
        }
        Ok(())
    }
}

pub(super) fn listening(run: &mut Runner) -> bool {
    gateway_active(run)
        && run(&["ss", "-Hltn", &format!("sport = :{PORT}")].map(str::to_owned))
            .is_ok_and(|s| !s.trim().is_empty())
}

/// A failed state read must never authorize stopping a possibly serving gateway.
pub(super) fn running_before_switch(run: &mut Runner) -> Result<bool, String> {
    let state = run(&[
        "systemctl",
        "show",
        "-p",
        "ActiveState",
        "--value",
        "--",
        UNIT,
    ]
    .map(str::to_owned))
    .map_err(|e| format!("read {UNIT} state before its package switch: {e}"))?;
    match state.trim() {
        "active" | "activating" | "reloading" => Ok(true),
        "inactive" | "failed" | "deactivating" => Ok(false),
        other => Err(format!(
            "cannot establish {UNIT} state before stopping it: {other:?}"
        )),
    }
}

fn ensure_home(
    root: &Path,
    uid: &str,
    run: &mut Runner,
    say: &mut dyn FnMut(&str),
    displaced: &mut bool,
) -> Result<(), String> {
    let place = on(root, PLACE);
    let fresh = !place.is_dir();
    if let Ok(meta) = fs::symlink_metadata(&place)
        && (!meta.is_dir() || meta.uid().to_string() != uid)
    {
        let aside = on(root, ASIDE);
        // A foreign home cannot supply this user's state or mount targets.
        // Preserve it whole, and refuse to overwrite an existing backup.
        if fs::symlink_metadata(&aside).is_ok() {
            return Err(format!(
                "cannot preserve foreign {PLACE}: {ASIDE} already exists"
            ));
        }
        fs::rename(&place, &aside).map_err(|e| format!("preserve {PLACE} at {ASIDE}: {e}"))?;
        *displaced = true;
        say(&format!("previous {PLACE} preserved at {ASIDE}"));
    }
    for folder in [PLACE, STATE] {
        run(&[
            "install", "-d", "-o", USER, "-g", USER, "-m", "0700", folder,
        ]
        .map(str::to_owned))
        .map_err(|why| format!("{folder} not made {USER}'s: {why}"))?;
    }
    if fresh || *displaced {
        crate::records::sync_parent(&place)
            .map_err(|e| format!("persist the new OpenClaw home: {e}"))?;
    }
    Ok(())
}
