//! Hermes's gateway around a swap of [`PLACE`] (#9007's class; OpenClaw's
//! is `openclaw_install/cutover.rs`, #9008): the gateway runs Hermes from
//! [`PLACE`]. A pin bump over a Hermes folder installs the new Hermes into
//! [`STAGE`] beside it, under a private bind mount of [`STAGE`] on
//! [`PLACE`] (so every absolute path uv and the installer write, shebangs
//! and `pyvenv.cfg` included, names [`PLACE`]), and verifies it there while
//! the gateway still serves. Only then is a running gateway stopped, the
//! two folders swapped by rename ([`swap_in`]) and the gateway started
//! again, before the old Hermes is removed. A staging failure stops
//! nothing. A gateway that was not running is never started here: the
//! keeper (`hermes_gateway::gateway_on`, driven by `gateway_wanted` in
//! lamp-update.service) stays the only one that starts an idle Hermes's
//! gateway. A running gateway is the selected one, so no selection is read
//! here. Nothing to move (Hermes at the pin already, or nothing there)
//! runs nothing on the gateway.

use super::*;
use crate::hermes_gateway::{self, UNIT};

/// What the install did to the gateway and to [`PLACE`].
#[derive(Default)]
pub(super) struct Cut {
    /// The gateway was running, and a stop was asked before the swap.
    stopped: bool,
    /// [`set_aside`] was called: [`PLACE`] may not be the Hermes that ran.
    pub(super) swapping: bool,
    /// [`set_aside`] or [`swap_in`] moved [`PLACE`] whole to [`ASIDE`].
    pub(super) moved: bool,
    /// The Hermes that was in [`PLACE`] is there still, untouched (a
    /// staging failure, or a swap undone): its entry points stay.
    pub(super) kept: bool,
    /// The gateway was started again already ([`Cut::resume`]).
    resumed: bool,
}

impl Cut {
    /// Before [`set_aside`] moves or removes [`PLACE`]: the gateway's state
    /// read, and a running one stopped. A state not read is an error, so
    /// nothing is swapped under a gateway that may run.
    pub(super) fn stop(
        &mut self,
        run: &mut Runner,
        say: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        if !running(run)? {
            return Ok(());
        }
        self.stopped = true;
        run(&["systemctl", "stop", UNIT].map(str::to_owned))
            .map_err(|why| format!("{UNIT} not stopped before {PLACE} is swapped: {why}"))?;
        say(&format!(
            "{UNIT} stopped for the swap: {PLACE} is replaced by Hermes {VERSION}, so nothing runs from it meanwhile"
        ));
        Ok(())
    }

    /// Whether [`Cut::resume`] is to start the gateway: one stopped for the
    /// swap, not started again yet.
    pub(super) fn will_resume(&self) -> bool {
        self.stopped && !self.resumed
    }

    /// Right after the new Hermes's entry points are written: a gateway
    /// stopped for the swap started again now, before the old Hermes is
    /// removed (which can take a while), so the gap is the swap's alone.
    pub(super) fn resume(
        &mut self,
        root: &Path,
        records: &Path,
        run: &mut Runner,
        say: &mut dyn FnMut(&str),
    ) {
        if self.stopped && !self.resumed {
            self.resumed = true;
            start(root, records, run, say);
        }
    }

    /// Once the install is over: after a failure that moved the Hermes the
    /// stopped gateway ran aside, it is put back in [`PLACE`] (with no
    /// gateway stopped, a failure keeps it aside, as before); then a
    /// gateway stopped for the swap is started again when a Hermes is there
    /// to run (the new one, the one put back, or the one never touched),
    /// else said left stopped, unless [`Cut::resume`] started it already.
    /// Whether the old Hermes is in [`PLACE`] (put back, or never moved) is
    /// returned: its entry points stay with it.
    pub(super) fn finish(
        &self,
        root: &Path,
        records: &Path,
        run: &mut Runner,
        failed: bool,
        say: &mut dyn FnMut(&str),
    ) -> bool {
        let back = failed && self.stopped && self.moved && put_back(root, say);
        let kept = back || (failed && self.kept);
        if !self.stopped || self.resumed {
            return kept;
        }
        if failed && self.swapping && !back {
            say(&format!(
                "{UNIT} left stopped: the install failed and the Hermes it ran is not back in {PLACE}; the keeper starts it once Hermes is installed"
            ));
        } else {
            start(root, records, run, say);
        }
        kept
    }
}

/// What lamp-tasks' merge writes in Hermes's `config.yaml` (its
/// `model.provider`, `lamp_tasks::hermes_config::PROVIDER`): the sign the
/// forwarder and the skills are in.
pub(super) const MERGED: &str = "provider: \"custom:lamp\"";
/// How long the gateway's start waits for that merge, at most: it counts in
/// the gap, so a lamp-tasks that does not merge never holds the gateway
/// longer.
pub(super) const MERGE_AT_MOST: std::time::Duration = std::time::Duration::from_secs(20);
/// How often the merge is looked for (a millisecond in tests).
pub(super) const MERGE_EVERY: std::time::Duration = if cfg!(test) {
    std::time::Duration::from_millis(1)
} else {
    std::time::Duration::from_millis(250)
};

/// Whether lamp-tasks runs (`systemctl show`): only a running one is
/// started again by `try-restart`, so only its merge is waited for.
pub(super) fn tasks_running(run: &mut Runner) -> bool {
    run(&[
        "systemctl",
        "show",
        "-p",
        "ActiveState",
        "--value",
        "--",
        "lamp-tasks.service",
    ]
    .map(str::to_owned))
    .is_ok_and(|state| matches!(state.trim(), "active" | "activating" | "reloading"))
}

/// lamp-tasks' merge waited for in the new Hermes's `config.yaml`
/// ([`MERGED`]), [`MERGE_AT_MOST`] at most, `pause` between looks. Said
/// either way.
pub(super) fn await_merge(root: &Path, say: &mut dyn FnMut(&str), pause: &mut dyn FnMut()) {
    let config = on(root, &format!("{HERMES_HOME}/config.yaml"));
    let began = std::time::Instant::now();
    let mut waited = std::time::Duration::ZERO;
    loop {
        if fs::read_to_string(&config).is_ok_and(|text| text.contains(MERGED)) {
            say(&format!(
                "Hermes's settings merged by lamp-tasks in {} ms: {UNIT} starts with them",
                began.elapsed().as_millis()
            ));
            return;
        }
        if waited >= MERGE_AT_MOST {
            say(&format!(
                "Hermes's settings not merged by lamp-tasks in {} s: {UNIT} starts without the lamp's provider until lamp-tasks merges them",
                MERGE_AT_MOST.as_secs()
            ));
            return;
        }
        pause();
        waited += MERGE_EVERY;
    }
}

/// The staged Hermes swapped in, the gateway down: [`PLACE`] renamed to
/// [`ASIDE`] and [`STAGE`] to [`PLACE`], two renames in `/var/lib` (one
/// file system). The second refused, the first is undone, so [`PLACE`]
/// holds the Hermes that ran. Whether the swap was made is said.
pub(super) fn swap_in(root: &Path, say: &mut dyn FnMut(&str)) -> Result<(), String> {
    let (place, aside, stage) = (on(root, PLACE), on(root, ASIDE), on(root, STAGE));
    fs::rename(&place, &aside).map_err(|error| format!("{PLACE} not moved aside: {error}"))?;
    if let Err(error) = fs::rename(&stage, &place) {
        let undone = fs::rename(&aside, &place);
        return Err(format!(
            "{STAGE} not moved to {PLACE}: {error}; the Hermes that ran {}",
            match undone {
                Ok(()) => "put back".to_owned(),
                Err(error) => format!("not put back: {error}"),
            }
        ));
    }
    say(&format!(
        "{PLACE} swapped for the Hermes staged in {STAGE}: the one before moved aside to {ASIDE}"
    ));
    Ok(())
}

/// Whether the gateway runs as systemd says it: `active`, `activating`,
/// `reloading` or `deactivating` (a process still there). Read with
/// `systemctl show`, as OpenClaw's cutover does: `is-active`'s exit status
/// can't tell `inactive` from a read that failed.
fn running(run: &mut Runner) -> Result<bool, String> {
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
    .map_err(|why| format!("{UNIT}'s state not read before {PLACE} is swapped: {why}"))?;
    Ok(matches!(
        state.trim(),
        "active" | "activating" | "reloading" | "deactivating"
    ))
}

/// [`ASIDE`] renamed back to [`PLACE`], what the failed install left there
/// removed first (a link as a link).
fn put_back(root: &Path, say: &mut dyn FnMut(&str)) -> bool {
    let place = on(root, PLACE);
    let aside = on(root, ASIDE);
    if fs::symlink_metadata(&aside).is_err() {
        return false;
    }
    let cleared = match fs::symlink_metadata(&place) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(&place),
        Ok(_) => fs::remove_file(&place),
        Err(_) => Ok(()),
    };
    match cleared.and_then(|()| fs::rename(&aside, &place)) {
        Ok(()) => {
            say(&format!(
                "the install failed: the Hermes moved aside to {ASIDE} put back in {PLACE}, its entry points kept"
            ));
            true
        }
        Err(error) => {
            say(&format!(
                "the install failed, and the Hermes moved aside to {ASIDE} not put back in {PLACE}: {error}"
            ));
            false
        }
    }
}

/// The gateway started again, as `hermes_gateway::gateway_on` starts it:
/// under [`hermes_gateway::START_LOCK`], still enabled (the keeper takes
/// [`hermes_gateway::WANTS`] out when Hermes stops being the lamp's agent),
/// and only with OpenClaw's gateway down. Otherwise left stopped, and said.
fn start(root: &Path, records: &Path, run: &mut Runner, say: &mut dyn FnMut(&str)) {
    let Some(_start) = hermes_gateway::start_lock(records) else {
        say(&format!(
            "{UNIT} left stopped after the swap: another agent gateway's start is under way, and one runs at a time; the keeper starts it at its next look"
        ));
        return;
    };
    if !hermes_gateway::enabled(root) {
        say(&format!(
            "{UNIT} left stopped after the swap: it is no longer enabled, so Hermes is not the lamp's agent now"
        ));
        return;
    }
    let openclaw = crate::openclaw_install::UNIT;
    let openclaw_there =
        fs::symlink_metadata(root.join(crate::writer_unit::FOLDER).join(openclaw)).is_ok();
    if openclaw_there {
        let state = run(&[
            "systemctl",
            "show",
            "-p",
            "ActiveState",
            "--value",
            "--",
            openclaw,
        ]
        .map(str::to_owned))
        .ok();
        if !hermes_gateway::down(state.as_deref().map(str::trim)) {
            say(&format!(
                "{UNIT} left stopped after the swap: {openclaw} runs, and one agent gateway runs at a time; the keeper starts it at its next look"
            ));
            return;
        }
    }
    match run(&["systemctl", "start", UNIT].map(str::to_owned)) {
        Ok(_) => say(&format!("{UNIT} started after the swap: it ran before it")),
        Err(why) => say(&format!("{UNIT} not started after the swap: {why}")),
    }
}
