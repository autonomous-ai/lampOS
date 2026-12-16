//! Hermes's gateway around a swap of [`PLACE`] (#9007's class; OpenClaw's
//! is `openclaw_install/cutover.rs`, #9008): the gateway runs Hermes from
//! [`PLACE`]. A pin bump over a Hermes folder installs the new Hermes into
//! [`STAGE`] beside it, under a private bind mount of [`STAGE`] on
//! [`PLACE`] (so every absolute path uv and the installer write, shebangs
//! and `pyvenv.cfg` included, names [`PLACE`]), and verifies it there while
//! the gateway still serves. Only then is a running gateway stopped,
//! Hermes's own state (its sessions, memories, skills: everything in its
//! home but the checkout) carried into the staged tree, the two folders
//! swapped by rename ([`swap_in`]) and the gateway started
//! again, before the old Hermes is removed. A staging failure stops
//! nothing. A gateway that was not running is never started here: the
//! keeper (`hermes_gateway::gateway_on`, driven by `gateway_wanted` in
//! lamp-update.service) stays the only one that starts an idle Hermes's
//! gateway. A running gateway is the selected one, so no selection is read
//! here. Nothing to move (Hermes at the pin already, or nothing there)
//! runs nothing on the gateway.

use super::*;
use crate::hermes_gateway::{self, UNIT};
use lamp_bus::files as at;
use std::{ffi::OsStr, os::fd::OwnedFd};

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
    // `lampos`'s file, read by handle from [`PLACE`]'s home: a regular file
    // only, never through a link, never waited on, 1 MiB at most.
    let merged = || {
        home_at(root, PLACE)
            .and_then(|home| at::read_regular_at(&home, OsStr::new("config.yaml"), 1 << 20))
            .ok()
            .flatten()
            .is_some_and(|bytes| String::from_utf8_lossy(&bytes).contains(MERGED))
    };
    let began = std::time::Instant::now();
    let mut waited = std::time::Duration::ZERO;
    loop {
        if merged() {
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

/// The entries of Hermes's home that are its code and the runtime built for
/// it, taken from the staged tree, never carried: the installer's checkout
/// ([`CHECKOUT`]), `tools` (the pinned uv and the Python it installed) and
/// `installs` (PM's dependency environments). The staging verify checked
/// these with the new code; the old pin's would run it on the old pin's
/// dependencies. PM's opt-out record (`installs/*/declined-packages.json`)
/// is not carried either: the lamp's installs always pass the same
/// `--skip-*` flags, so the staged record is the same.
const CODE: [&str; 3] = ["hermes-agent", "tools", "installs"];
/// Endings of a stopped gateway's runtime markers (`gateway.lock`,
/// `gateway.pid`, `gateway.sock` and other locks): never carried. They name
/// a process that is gone; a pid carried could match another process and
/// read as a gateway still running. They stay with the old tree, removed
/// with it.
const RUNTIME: [&str; 3] = [".lock", ".pid", ".sock"];

/// Whether a top-level entry of Hermes's home is the user's state, carried
/// across a swap: everything but [`CODE`] and [`RUNTIME`] markers (its
/// sessions in `state.db`, `memories/`, `skills/`, `SOUL.md`, `cron/`,
/// `kanban.db`, `.env`, `config.yaml`).
fn carried(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    !CODE.contains(&name.as_ref()) && !RUNTIME.iter().any(|end| name.ends_with(end))
}

/// `/var/lib`, root's, opened by its path: [`PLACE`], [`STAGE`] and
/// [`ASIDE`] are reached from it by handle, and so is everything in them,
/// never through a link.
fn lib(root: &Path) -> std::io::Result<OwnedFd> {
    at::dir(&on(root, "/var/lib"))
}

/// The name of `tree` ([`PLACE`], [`STAGE`] or [`ASIDE`]) in `/var/lib`.
fn named(tree: &str) -> &OsStr {
    Path::new(tree).file_name().unwrap_or_default()
}

/// `tree` itself, by handle from `/var/lib`, never through a link.
fn tree_at(root: &Path, tree: &str) -> std::io::Result<OwnedFd> {
    at::dir_at(&lib(root)?, named(tree))
}

/// Hermes's home in `tree` (`.hermes` under it), by handle, never through
/// a link.
fn home_at(root: &Path, tree: &str) -> std::io::Result<OwnedFd> {
    at::dir_at(&tree_at(root, tree)?, OsStr::new(".hermes"))
}

/// Hermes's own state carried from `from`'s home to `to`'s by rename (one
/// file system), each [`carried`] entry replacing the one there (`to`'s is
/// a fresh one). Partway refused, the entries carried go back, so `from`
/// is whole again. The names carried are returned.
fn carry(root: &Path, from: &str, to: &str) -> Result<Vec<std::ffi::OsString>, String> {
    // Each home by handle, never through a link: one put in a home's place
    // is refused, and nothing outside the two homes is moved or removed.
    let old = match home_at(root, from) {
        Ok(old) => old,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Hermes's home in {from} not opened: {error}")),
    };
    let new =
        home_at(root, to).map_err(|error| format!("Hermes's home in {to} not opened: {error}"))?;
    let mut names: Vec<_> = at::names_at(&old)
        .map_err(|error| format!("Hermes's home in {from} not read: {error}"))?
        .into_iter()
        .filter(|name| carried(name))
        .collect();
    names.sort();
    let mut moved = Vec::new();
    for name in names {
        // Whatever is there, a folder with all it holds or a link as a link.
        let cleared = at::remove_tree_at(&new, &name);
        if let Err(error) = cleared.and_then(|()| at::rename_at(&old, &name, &new, &name)) {
            let back = carry_back(root, to, from, &moved);
            return Err(format!(
                "Hermes's {} not carried from {from} to {to}: {error}; {}",
                name.to_string_lossy(),
                match back {
                    Ok(()) => format!("the {} carried before it put back", moved.len()),
                    Err(why) => why,
                }
            ));
        }
        moved.push(name);
    }
    Ok(moved)
}

/// The `names` [`carry`] moved, renamed back from `from`'s home to `to`'s,
/// where they are missing (none replaced there).
fn carry_back(
    root: &Path,
    from: &str,
    to: &str,
    names: &[std::ffi::OsString],
) -> Result<(), String> {
    let opened = home_at(root, from).and_then(|here| Ok((here, home_at(root, to)?)));
    let (here, there) = opened.map_err(|error| {
        format!("Hermes's state not put back in {to}, still in {from}: {error}")
    })?;
    let mut refused = Vec::new();
    for name in names {
        if at::kind_at(&there, name).is_ok_and(|kind| kind.is_some()) {
            continue;
        }
        if let Err(error) = at::rename_at(&here, name, &there, name) {
            refused.push(format!("{}: {error}", name.to_string_lossy()));
        }
    }
    match refused.is_empty() {
        true => Ok(()),
        false => Err(format!(
            "Hermes's state not all put back in {to}, still in {from}: {}",
            refused.join(", ")
        )),
    }
}

/// Written at the top of the tree that ran (outside its home, so never
/// carried) before its state is carried, and taken out once the carry is
/// undone: a tree that has it may lack state its staged tree holds.
/// Hermes's gateway's unit has `ConditionPathExists=!` on it in [`PLACE`]
/// (`hermes_gateway::UNIT_TEXT`): no start, at boot, by the keeper or by
/// hand, runs a Hermes stripped of its state, which would write a fresh
/// `state.db` there that [`carry_back`] then keeps over the user's.
pub(crate) const CARRYING: &str = ".lampos-carrying";

/// Whether `tree` is marked as carrying ([`CARRYING`]): one look by
/// handle, a link there counted as a mark.
pub(crate) fn carrying(root: &Path, tree: &str) -> bool {
    tree_at(root, tree)
        .and_then(|tree| at::kind_at(&tree, OsStr::new(CARRYING)))
        .is_ok_and(|kind| kind.is_some())
}

/// What a carry from `to` into `from` moved, taken back after the swap
/// failed later or was cut off, when `to` says a carry began ([`CARRYING`]):
/// every [`carried`] entry of `from`'s home that `to`'s lacks (a fresh entry
/// of the new Hermes the old one lacks goes with them). No carry begun,
/// nothing is moved; no `from` (the tree gone), the mark alone is taken out.
pub(super) fn take_back(root: &Path, from: Option<&str>, to: &str) -> Result<(), String> {
    if !carrying(root, to) {
        return Ok(());
    }
    if let Some((from, home)) = from.and_then(|from| Some((from, home_at(root, from).ok()?))) {
        if home_at(root, to).is_err() {
            return Err(format!("Hermes's state not put back: no {to}/.hermes"));
        }
        let mut names: Vec<_> = at::names_at(&home)
            .map_err(|error| format!("Hermes's state in {from} not read: {error}"))?
            .into_iter()
            .filter(|name| carried(name))
            .collect();
        names.sort();
        carry_back(root, from, to, &names)?;
    }
    tree_at(root, to)
        .and_then(|tree| at::unlink_at(&tree, OsStr::new(CARRYING)))
        .map_err(|error| format!("{to}/{CARRYING} not removed: {error}"))
}

/// The staged Hermes swapped in, the gateway down: Hermes's own state
/// ([`carried`]: its sessions, memories, skills, soul, cron jobs, config)
/// carried from [`PLACE`]'s home into [`STAGE`]'s, then [`PLACE`] renamed
/// to [`ASIDE`] and [`STAGE`] to [`PLACE`], renames in `/var/lib` (one file
/// system). Anything refused is undone, the state included, so [`PLACE`]
/// holds the Hermes that ran, whole. Whether the swap was made is said.
pub(super) fn swap_in(root: &Path, say: &mut dyn FnMut(&str)) -> Result<(), String> {
    let lib = lib(root).map_err(|error| format!("/var/lib not opened: {error}"))?;
    let (place, aside, stage) = (named(PLACE), named(ASIDE), named(STAGE));
    if home_at(root, STAGE).is_err() {
        return Err(format!("no Hermes home in {STAGE} to carry its state into"));
    }
    // The mark is made new in [`PLACE`], by its handle: never a file that was
    // there, never through a link.
    let unmark = || {
        let _ = tree_at(root, PLACE).and_then(|tree| at::unlink_at(&tree, OsStr::new(CARRYING)));
    };
    tree_at(root, PLACE)
        .and_then(|tree| at::create_new_at(&tree, OsStr::new(CARRYING), 0o600))
        .map_err(|error| format!("{PLACE}/{CARRYING} not written: {error}"))?;
    let moved = carry(root, PLACE, STAGE).inspect_err(|_| unmark())?;
    let undo = |why: String| match carry_back(root, STAGE, PLACE, &moved) {
        Ok(()) => {
            unmark();
            format!("{why}; Hermes's state put back")
        }
        Err(not) => format!("{why}; {not}"),
    };
    if let Err(error) = at::rename_at(&lib, place, &lib, aside) {
        return Err(undo(format!("{PLACE} not moved aside: {error}")));
    }
    if let Err(error) = at::rename_at(&lib, stage, &lib, place) {
        return Err(match at::rename_at(&lib, aside, &lib, place) {
            Ok(()) => undo(format!(
                "{STAGE} not moved to {PLACE}: {error}; the Hermes that ran put back"
            )),
            Err(back) => format!(
                "{STAGE} not moved to {PLACE}: {error}; the Hermes that ran not put back: {back}"
            ),
        });
    }
    say(&format!(
        "{PLACE} swapped for the Hermes staged in {STAGE}, with Hermes's own state carried ({}): the one before moved aside to {ASIDE}",
        moved
            .iter()
            .map(|name| name.to_string_lossy())
            .collect::<Vec<_>>()
            .join(", ")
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

/// [`ASIDE`] renamed back to [`PLACE`], Hermes's state carried into the
/// failed tree taken back first, then that tree removed (a link as a link).
fn put_back(root: &Path, say: &mut dyn FnMut(&str)) -> bool {
    let place = on(root, PLACE);
    let aside = on(root, ASIDE);
    if fs::symlink_metadata(&aside).is_err() {
        return false;
    }
    // Hermes's state, carried into the tree that failed, goes back first:
    // that tree is removed.
    if let Err(why) = take_back(root, Some(PLACE), ASIDE) {
        say(&format!(
            "the install failed, and the Hermes moved aside to {ASIDE} not put back in {PLACE}: {why}"
        ));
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
