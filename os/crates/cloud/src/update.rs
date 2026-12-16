//! The lamp's software update for the app's Lamp 2 page (#2194, Mobile on
//! #1396).
//!
//! lamp-update says it on `update/status` (`pai_msgs::UpdateStatus`): the
//! build the lamp runs, what its round is doing now, and how the last one
//! ended, by the outcome's name only. pai-cloud never reads lamp-update's
//! records, which are root's alone; it answers `update.status` from the
//! bus's kept value.
//!
//! The app's Check for update (#4153, `update.check`) asks `lamp-update
//! serve` for its next round now: one `update/check` on the bus
//! (`pai_msgs::UpdateCheck`), read between rounds. pai-cloud only asks; the
//! round keeps its own lock and quiet moment, so a tap never installs in
//! the middle of a conversation.
//!
//! The lamp's agents (#6240, `engines`): `update.status` gives lamp-update's
//! `engines` as it said them, and `engines.install` (`{"engine":
//! "hermes"}`) asks `lamp-update serve` to install a missing or failed one
//! at its next round: one `update/engine_install` on the bus
//! (`pai_msgs::EngineInstallAsk`), at most one a minute. The install keeps
//! its own rules: never in lamp-update's first round nor in the setup walk,
//! its memory and disk floors, and its freeze while someone speaks.
use pai_bus::{Bus, Publisher};
use pai_msgs::{EngineInstallAsk, UpdateCheck, UpdateStatus};
use serde_json::{Value, json};
use std::time::Instant;

/// `update.check`, refused: lamp-update's round is under way.
pub const RUNNING: &str = "a round is running";
/// `update.check`, refused: one was taken within the last minute.
pub const TOO_SOON: &str = "asked less than a minute ago";
/// `update.check`, refused: no running lamp-update reads checks (it is
/// stopped, older than #4153, or a `serve` that does not act).
pub const NOT_LISTENING: &str = "lamp-update is not listening for a check";

/// The owner's Update now's switch (#7517), in pai-cloud's unit: `on`
/// exactly, and only with [`ENVIRONMENT`] on as well.
pub const NOW_ENVIRONMENT: &str = "PAI_UPDATE_NOW";
/// `update.now`, refused: the setup walk is under way; lamp-update updates
/// by itself once it is done (the first builder on #7517).
pub const WALK: &str = "the lamp is being set up; it updates by itself once setup is done";
/// `update.now`, refused: pai-cloud's mark for lamp-update could not be
/// written, so lamp-update would take the ask as a plain check.
pub const NO_MARK: &str = "the lamp could not mark the ask; try again";

/// `engines.install`, refused: lamp-update says no such agent (an older
/// lamp-update, its switch off, or a name it does not have).
pub const NO_ENGINE: &str = "no such agent on this lamp";
/// `engines.install`, refused: the agent is not missing or failed (there,
/// being installed, waiting for a round already, or off).
pub const NOT_MISSING: &str = "the agent is not missing or failed";
/// `engines.install`, refused: lamp-update says the agent (every engine the
/// lamp's Harness has is said, #6240), but this build has no installer for
/// it: any but Hermes, OpenClaw, Codex, Claude Code, Gemini CLI, Grok and OpenCode.
pub const NOT_INSTALLABLE: &str = "not installable from the app on this build";
/// The agents this build's lamp-update can install when asked: the only
/// ones it has an installer for (`hermes_install`, `openclaw_install`, and
/// Codex's, Claude Code's, Gemini CLI's, Grok's and OpenCode's on a tap, #9646, #9647,
/// #10676, #10734, #10733; lamp-update's `engines::INSTALLABLE`). Not a list of what
/// is shown: `engines` lists whatever Harness has on the lamp.
pub const INSTALLABLE: [&str; 7] = [
    "hermes", "openclaw", "codex", "claude", "gemini", "grok", "opencode",
];
/// Of [`INSTALLABLE`], those installed only on a tap, said `off` when
/// lamp-update will not install them (Codex's and Claude Code's switch,
/// `PAI_CODEX_ON_LAMP`, `PAI_CLAUDE_ON_LAMP`, not `tap`; Gemini CLI and
/// Grok, with no switch, only with OpenClaw off, that is no Harness:
/// `PAI_HARNESS_AT_ONBOARDING` off): `off` is [`NO_ENGINE`], as an agent
/// this lamp does not have.
pub const TAP_ONLY: [&str; 5] = ["codex", "claude", "gemini", "grok", "opencode"];

/// [`NOW_ENVIRONMENT`] `on` exactly.
pub fn now_from_environment() -> bool {
    pai_env::var(NOW_ENVIRONMENT).is_ok_and(|value| value == "on")
}

/// `update.status`: `{"running": {"sequence", "commit"} | null, "now":
/// "idle" | "checking" | "fetching" | "switching" | "watching" | "unknown",
/// "last": {"outcome", "sequence", "at_unix_ms", "reason"?, "cause"?,
/// "started_at_unix_ms"?} | null, "stale": flag}`, `last` as lamp-update said
/// it (`pai_msgs::UpdateResult`).
/// Before lamp-update has said anything, `now` is `unknown` and the rest
/// null; a value lamp-update could not have said is refused. With
/// `harness` said (#5197), it is given as `pai_msgs::HarnessInstall`.
/// While a round runs, `round` (#5473) gives `{"started_at_unix_ms",
/// "step_started_at_unix_ms", "target"?: {"sequence", "commit"}}`
/// (`pai_msgs::UpdateRound`) as lamp-update said it, for the app's
/// Software update screen: absent when idle, and left out, not the page
/// refused, when its step began before its round. With `engines`
/// (#6240) and lamp-update saying them, `engines`
/// gives each agent by name as `pai_msgs::EngineInstall` (`{"state",
/// "version"?, "reason"?, "at_unix_ms"?}`); one lamp-update could not
/// have said is left out.
pub fn status(kept: Option<pai_bus::Message>, engines: bool) -> Result<Option<Value>, String> {
    let Some(message) = kept else {
        return Ok(Some(json!({
            "running": null,
            "now": "unknown",
            "last": null,
            "stale": false,
        })));
    };
    let status = message
        .parse::<UpdateStatus>()
        .map_err(|_| "lamp-update said something unreadable".to_owned())?;
    if !UpdateStatus::NOW.contains(&status.now.as_str()) {
        return Err("lamp-update said something unreadable".into());
    }
    let mut reply = json!({
        "running": status.running,
        "now": status.now,
        "last": status.last,
        "stale": message.expired,
    });
    // Harness's install (#5197), only when lamp-update says one (its
    // `PAI_HARNESS_AT_ONBOARDING=on`): a value it could not have said is
    // left out, not the whole page refused.
    if let Some(harness) = status.harness.filter(pai_msgs::HarnessInstall::check) {
        reply["harness"] = json!(harness);
    }
    // A refused build (#6266), only one lamp-update could have said: the update
    // that is blocked, its fixed reason, and the app may retry it (`update.check`
    // with `retry` set to `sequence`).
    if let Some(refused) = status.refused.filter(pai_msgs::UpdateRefused::check) {
        reply["refused"] = json!(refused);
    }
    if let Some(retry) = status
        .retry
        .filter(|r| r.cause == "part_unwell" && (1..=2).contains(&r.attempts))
    {
        reply["retry"] = json!(retry);
    }
    if let Some(round) = status.round.filter(|round| {
        status.now != "idle" && round.step_started_at_unix_ms >= round.started_at_unix_ms
    }) {
        reply["round"] = json!(round);
    }
    // The lamp's agents (#6240), only with this side's switch on too.
    if let Some(said) = status.engines.filter(|_| engines) {
        let checked: serde_json::Map<String, Value> = said
            .into_iter()
            .filter(|(_, engine)| engine.check())
            .map(|(name, engine)| (name, json!(engine)))
            .collect();
        reply["engines"] = Value::Object(checked);
    }
    Ok(Some(reply))
}

/// The owner's Auto update (#8769) in `update.status`'s answer: `auto`
/// true unless the off mark setup's change helper keeps
/// (`pai_msgs::AUTO_UPDATE_OFF`, under `root`) is a plain file, as
/// lamp-update reads it. Off, with the last round's end `not-quiet` at a
/// build newer than the one running (lamp-update gives the build that waits
/// for Update now), `available` gives `{"sequence"}`, so the app's banner
/// shows the waiting build.
pub fn add_auto(status: &mut Value, root: &std::path::Path) {
    let off = root.join(pai_msgs::AUTO_UPDATE_OFF.trim_start_matches('/'));
    let on = !std::fs::symlink_metadata(off).is_ok_and(|meta| meta.is_file());
    status["auto"] = json!(on);
    let running = status["running"]["sequence"].as_u64().unwrap_or(0);
    let waiting = status["last"]["sequence"]
        .as_u64()
        .filter(|sequence| *sequence > running);
    if let Some(sequence) = waiting.filter(|_| !on && status["last"]["outcome"] == "not-quiet") {
        status["available"] = json!({ "sequence": sequence });
    }
}

/// Whether `engine` may be installed by the app, as `status` (as [`status`]
/// answers it) says: `not_installed` or `failed`. Refused with
/// [`NO_ENGINE`] when it is not said, [`NOT_INSTALLABLE`] for one this
/// build cannot install ([`INSTALLABLE`]), and [`NOT_MISSING`] otherwise.
pub fn installable(status: &Value, engine: &str) -> Result<(), String> {
    let state = status["engines"][engine]["state"].as_str();
    if state.is_some() && !INSTALLABLE.contains(&engine) {
        return Err(NOT_INSTALLABLE.to_owned());
    }
    // A tap's agent `off` (#9646, #9647, #10676): lamp-update's switch for
    // it is not `tap`, so it is no agent this lamp installs.
    if state == Some("off") && TAP_ONLY.contains(&engine) {
        return Err(NO_ENGINE.to_owned());
    }
    match state {
        Some("not_installed" | "failed") => Ok(()),
        Some(_) => Err(NOT_MISSING.to_owned()),
        None => Err(NO_ENGINE.to_owned()),
    }
}

/// `engines.install`'s reply.
pub fn install_started() -> Value {
    json!({"install": "started"})
}

/// Refused with [`RUNNING`] while `status` (as [`status`] answers it) says a
/// round is under way: anything but `idle` or `unknown`. A stale value
/// counts as it reads; lamp-update's own lock keeps two rounds apart anyway.
pub fn idle(status: &Value) -> Result<(), String> {
    match status["now"].as_str() {
        Some("idle" | "unknown") => Ok(()),
        _ => Err(RUNNING.to_owned()),
    }
}

/// Whether the owner's Update now (#7517) may be asked, as `status` (as
/// [`status`] answers it) and the setup walk say: never during the walk
/// ([`WALK`]); between rounds it starts one; a round waiting for its quiet
/// moment with the new build installed beside is taken over; any other
/// moment of a round, or a round Update now asked for already (a second
/// tap), is [`RUNNING`].
pub fn may_update_now(status: &Value, walk: bool) -> Result<(), String> {
    if walk {
        return Err(WALK.to_owned());
    }
    if idle(status).is_ok() {
        return Ok(());
    }
    let round = &status["round"];
    let waits_for_quiet = status["now"] == "switching"
        && round["waiting"] == pai_msgs::UpdateRound::WAITING_QUIET
        && round["asked"] != pai_msgs::UpdateRound::ASKED_NOW;
    if waits_for_quiet {
        Ok(())
    } else {
        Err(RUNNING.to_owned())
    }
}

/// pai-cloud's mark of the owner's Update now (#7517) at `file`
/// (`pai_msgs::UPDATE_NOW_FILE` on a lamp, in this part's 0700 state
/// folder): `{"at_unix_ms": at}`, written beside and renamed over, 0600.
/// lamp-update takes the `now` check only with it, at most
/// `UpdateCheck::NOW_WITHIN` old.
pub fn mark(file: &std::path::Path, at_unix_ms: u64) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let beside = file.with_extension("new");
    let _ = std::fs::remove_file(&beside);
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&beside)?;
    out.write_all(json!({ "at_unix_ms": at_unix_ms }).to_string().as_bytes())?;
    out.sync_all()?;
    std::fs::rename(&beside, file)
}

/// `update.check`'s reply: `status` with `"check": "started"`.
pub fn started(mut status: Value) -> Value {
    status["check"] = json!("started");
    status
}

/// pai-cloud's side of `update.check`: when it last asked, and its
/// publisher on `update/check`, made at first use.
#[derive(Default)]
pub struct Checks {
    last: Option<Instant>,
    publisher: Option<Publisher>,
    /// The lamp's agents asked for (#6240).
    engines: bool,
    /// When the app's last install ask was taken, and its publisher on
    /// `update/engine_install`, made at first use.
    install_last: Option<Instant>,
    install_publisher: Option<Publisher>,
    /// Where the owner's Update now is marked (#7517), with its switch on:
    /// none, `update.now` is not answered.
    now_mark: Option<std::path::PathBuf>,
}

impl Checks {
    /// Checks with the lamp's agents' switch (#6240) as given.
    pub fn with_engines(engines: bool) -> Self {
        Self {
            engines,
            ..Self::default()
        }
    }

    /// The same checks, with the owner's Update now marked at `mark`
    /// (#7517, [`NOW_ENVIRONMENT`] on).
    pub fn with_now(mut self, mark: std::path::PathBuf) -> Self {
        self.now_mark = Some(mark);
        self
    }

    /// Whether the owner's Update now's switch is on.
    pub fn now(&self) -> bool {
        self.now_mark.is_some()
    }

    /// The owner's Update now (#7517): its mark written, then one
    /// `update/check` with `now` on `bus`. Not held to the minute between
    /// checks: lamp-update takes each mark once, and a round runs one at a
    /// time. Refused with [`NO_MARK`] when the mark can't be written and
    /// [`NOT_LISTENING`] when no running lamp-update reads it.
    pub fn ask_now(
        &mut self,
        bus: Option<&Bus>,
        now: Instant,
        at_unix_ms: u64,
    ) -> Result<(), String> {
        let mark_file = self.now_mark.clone().ok_or(NOT_LISTENING)?;
        let bus = bus.ok_or(NOT_LISTENING)?;
        mark(&mark_file, at_unix_ms).map_err(|_| NO_MARK.to_owned())?;
        let publisher = self.check_publisher(bus)?;
        let check = UpdateCheck {
            retry: None,
            now: Some(true),
        };
        let published = publisher
            .publish_json(pai_ipc::monotonic_us(), &check)
            .map_err(|_| NOT_LISTENING.to_owned())?;
        if published.delivered == 0 {
            return Err(NOT_LISTENING.to_owned());
        }
        self.last = Some(now);
        Ok(())
    }

    /// The publisher on `update/check`, made at first use.
    fn check_publisher(&mut self, bus: &Bus) -> Result<&mut Publisher, String> {
        Ok(match &mut self.publisher {
            Some(publisher) => publisher,
            empty => empty.insert(
                bus.publisher_declared(
                    UpdateCheck::TOPIC,
                    &UpdateCheck::declaration(),
                    crate::lamp::SOURCE,
                )
                .map_err(|_| NOT_LISTENING.to_owned())?,
            ),
        })
    }

    /// Whether the lamp's agents' switch is on.
    pub fn engines(&self) -> bool {
        self.engines
    }

    /// Puts one install ask for `engine` on `bus` at `now` for lamp-update
    /// (#6240). Refused with [`TOO_SOON`] within
    /// [`EngineInstallAsk::AGAIN_AFTER`] of the last one taken, and with
    /// [`NOT_LISTENING`] when no running lamp-update reads it; that one
    /// does not count as asked.
    pub fn ask_install(
        &mut self,
        bus: Option<&Bus>,
        engine: &str,
        now: Instant,
    ) -> Result<(), String> {
        if self
            .install_last
            .is_some_and(|last| now.saturating_duration_since(last) < EngineInstallAsk::AGAIN_AFTER)
        {
            return Err(TOO_SOON.to_owned());
        }
        let bus = bus.ok_or(NOT_LISTENING)?;
        let publisher = match &mut self.install_publisher {
            Some(publisher) => publisher,
            empty => empty.insert(
                bus.publisher_declared(
                    EngineInstallAsk::TOPIC,
                    &EngineInstallAsk::declaration(),
                    crate::lamp::SOURCE,
                )
                .map_err(|_| NOT_LISTENING.to_owned())?,
            ),
        };
        let ask = EngineInstallAsk {
            engine: engine.to_owned(),
        };
        let published = publisher
            .publish_json(pai_ipc::monotonic_us(), &ask)
            .map_err(|_| NOT_LISTENING.to_owned())?;
        if published.delivered == 0 {
            return Err(NOT_LISTENING.to_owned());
        }
        self.install_last = Some(now);
        Ok(())
    }

    /// Puts one check on `bus` at `now` for lamp-update. Refused with
    /// [`TOO_SOON`] within [`UpdateCheck::AGAIN_AFTER`] of the last one
    /// taken, and with [`NOT_LISTENING`] when no running lamp-update reads
    /// it; that one does not count as asked.
    pub fn ask(
        &mut self,
        bus: Option<&Bus>,
        now: Instant,
        retry: Option<u64>,
    ) -> Result<(), String> {
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < UpdateCheck::AGAIN_AFTER)
        {
            return Err(TOO_SOON.to_owned());
        }
        let bus = bus.ok_or(NOT_LISTENING)?;
        let publisher = self.check_publisher(bus)?;
        let published = publisher
            .publish_json(pai_ipc::monotonic_us(), &UpdateCheck { retry, now: None })
            .map_err(|_| NOT_LISTENING.to_owned())?;
        if published.delivered == 0 {
            return Err(NOT_LISTENING.to_owned());
        }
        self.last = Some(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn auto_update_is_on_unless_the_off_mark_is_there() {
        let root = tempfile::tempdir().unwrap();
        let mut status = json!({"now": "idle"});
        add_auto(&mut status, root.path());
        assert_eq!(status["auto"], json!(true));
        let off = root
            .path()
            .join(pai_msgs::AUTO_UPDATE_OFF.trim_start_matches('/'));
        std::fs::create_dir_all(off.parent().unwrap()).unwrap();
        std::fs::write(&off, "off\n").unwrap();
        add_auto(&mut status, root.path());
        assert_eq!(status["auto"], json!(false));
        assert_eq!(status["now"], json!("idle"));
        assert_eq!(status.get("available"), None);
        // Off, a newer build waiting for Update now is given.
        let waiting = |outcome: &str, sequence: u64| {
            json!({"now": "idle", "running": {"sequence": 10, "commit": "a"},
                "last": {"outcome": outcome, "sequence": sequence, "at_unix_ms": 1}})
        };
        let mut status = waiting("not-quiet", 12);
        add_auto(&mut status, root.path());
        assert_eq!(status["available"], json!({"sequence": 12}));
        for (outcome, sequence) in [("not-quiet", 10), ("up-to-date", 12)] {
            let mut status = waiting(outcome, sequence);
            add_auto(&mut status, root.path());
            assert_eq!(status.get("available"), None, "{outcome} {sequence}");
        }
        std::fs::remove_file(&off).unwrap();
        let mut status = waiting("not-quiet", 12);
        add_auto(&mut status, root.path());
        assert_eq!(status.get("available"), None, "on: nothing waits");
    }

    #[test]
    fn update_now_starts_a_round_or_takes_over_a_wait_for_quiet_and_nothing_else() {
        assert_eq!(may_update_now(&json!({"now": "idle"}), false), Ok(()));
        assert_eq!(may_update_now(&json!({"now": "unknown"}), false), Ok(()));
        assert_eq!(
            may_update_now(&json!({"now": "idle"}), true),
            Err(WALK.to_owned())
        );
        let waiting = json!({"now": "switching", "round": {"waiting": "quiet"}});
        assert_eq!(may_update_now(&waiting, false), Ok(()));
        for busy in [
            json!({"now": "switching", "round": {"waiting": "quiet", "asked": "now"}}),
            json!({"now": "switching", "round": {"waiting": "give_way", "asked": "now"}}),
            json!({"now": "switching", "round": {}}),
            json!({"now": "fetching", "round": {}}),
            json!({"now": "watching"}),
            json!({"now": "restoring"}),
        ] {
            assert_eq!(
                may_update_now(&busy, false),
                Err(RUNNING.to_owned()),
                "{busy}"
            );
        }
    }

    #[test]
    fn the_update_now_mark_is_written_whole_and_for_its_owner_alone() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("update-now");
        mark(&file, 42).unwrap();
        mark(&file, 43).unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "{\"at_unix_ms\":43}"
        );
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(!file.with_extension("new").exists());
    }

    #[test]
    fn a_check_is_refused_while_a_round_runs_and_taken_between_rounds() {
        for now in ["idle", "unknown"] {
            assert_eq!(idle(&json!({"now": now})), Ok(()), "{now}");
        }
        for now in ["checking", "fetching", "switching", "watching", "restoring"] {
            assert_eq!(idle(&json!({"now": now})), Err(RUNNING.to_owned()));
        }
        assert_eq!(
            started(json!({"now": "idle", "running": null})),
            json!({"now": "idle", "running": null, "check": "started"})
        );
    }

    fn kept(bus: &Bus) -> Option<pai_bus::Message> {
        bus.latest(UpdateStatus::TOPIC).unwrap()
    }

    /// #6240: `engines` is given only with this side's switch on and
    /// lamp-update saying them; one it could not have said is left out.
    #[test]
    fn the_engines_are_given_only_with_the_switch_and_checked() {
        let root = tempfile::tempdir().unwrap();
        let bus = Bus::new(root.path()).unwrap();
        let mut says = bus
            .publisher_declared(UpdateStatus::TOPIC, &UpdateStatus::declaration(), "update")
            .unwrap();
        let engine = |state: &str, reason: Option<&str>| pai_msgs::EngineInstall {
            state: state.into(),
            version: None,
            reason: reason.map(str::to_owned),
            at_unix_ms: Some(5),
        };
        let idle = UpdateStatus {
            running: None,
            now: "idle".into(),
            last: None,
            harness: None,
            round: None,
            retry: None,
            refused: None,
            engines: Some(std::collections::BTreeMap::from([
                ("hermes".into(), engine("failed", Some("no_memory"))),
                ("other".into(), engine("failed", Some("/var/lib/x"))),
            ])),
        };
        says.publish_json(0, &idle).unwrap();
        let off = status(kept(&bus), false).unwrap().unwrap();
        assert!(off.get("engines").is_none(), "{off}");
        let on = status(kept(&bus), true).unwrap().unwrap();
        assert_eq!(
            on["engines"],
            json!({"hermes": {"state": "failed", "reason": "no_memory", "at_unix_ms": 5}}),
            "{on}"
        );
        assert_eq!(installable(&on, "hermes"), Ok(()));
        assert_eq!(installable(&on, "other"), Err(NO_ENGINE.to_owned()));
        assert_eq!(installable(&off, "hermes"), Err(NO_ENGINE.to_owned()));
        for state in ["off", "waiting", "installing", "frozen", "installed"] {
            let told = json!({"engines": {"hermes": {"state": state}}});
            assert_eq!(installable(&told, "hermes"), Err(NOT_MISSING.to_owned()));
        }
        let missing = json!({"engines": {"hermes": {"state": "not_installed"}}});
        assert_eq!(installable(&missing, "hermes"), Ok(()));
        // OpenClaw, as Hermes since its installer landed (#6226; V2's ask
        // on #6240, 12 Nov): missing or failed may be installed.
        for state in ["not_installed", "failed"] {
            let told = json!({"engines": {"openclaw": {"state": state}}});
            assert_eq!(installable(&told, "openclaw"), Ok(()), "{state}");
        }
        for state in ["off", "waiting", "installing", "frozen", "installed"] {
            let told = json!({"engines": {"openclaw": {"state": state}}});
            assert_eq!(
                installable(&told, "openclaw"),
                Err(NOT_MISSING.to_owned()),
                "{state}"
            );
        }
        assert_eq!(installable(&missing, "openclaw"), Err(NO_ENGINE.to_owned()));
        // An engine said that this build cannot install: refused plainly.
        let told = json!({"engines": {"other": {"state": "not_installed"}}});
        assert_eq!(installable(&told, "other"), Err(NOT_INSTALLABLE.to_owned()));
        // An engine Harness has on the lamp (#6240, the lead's rule of 12
        // Nov), missing or there: listed, never installed from the app.
        for state in ["not_installed", "installed"] {
            let told = json!({"engines": {
                "hermes": {"state": "installed"},
                "cursor": {"state": state},
            }});
            assert_eq!(
                installable(&told, "cursor"),
                Err("not installable from the app on this build".to_owned()),
                "{state}"
            );
        }
        // Codex, Claude Code, Gemini CLI, Grok and OpenCode, installed on a tap
        // (#9646, #9647, #10676, #10734, #10733): as OpenClaw, missing or failed may
        // be installed; `off` (lamp-update's switch not `tap`) is no agent
        // this lamp installs.
        for engine in ["codex", "claude", "gemini", "grok", "opencode"] {
            for state in ["not_installed", "failed"] {
                let told = json!({"engines": {engine: {"state": state}}});
                assert_eq!(installable(&told, engine), Ok(()), "{engine} {state}");
            }
            let told = json!({"engines": {engine: {"state": "off"}}});
            assert_eq!(installable(&told, engine), Err(NO_ENGINE.to_owned()));
        }
        // None said: none given, with the switch on.
        says.publish_json(
            0,
            &UpdateStatus {
                retry: None,
                refused: None,
                engines: None,
                ..idle
            },
        )
        .unwrap();
        assert!(
            status(kept(&bus), true)
                .unwrap()
                .unwrap()
                .get("engines")
                .is_none()
        );
        assert_eq!(install_started(), json!({"install": "started"}));
    }

    /// #6240: one install ask a minute reaches lamp-update, with the engine
    /// named; a sooner one is refused, and one nobody reads is not counted.
    #[test]
    fn an_install_ask_reaches_lamp_update_at_most_once_a_minute() {
        let root = tempfile::tempdir().unwrap();
        let bus = Bus::new(root.path()).unwrap();
        let mut checks = Checks::with_engines(true);
        assert!(checks.engines() && !Checks::default().engines());
        let now = Instant::now();
        assert_eq!(
            checks.ask_install(None, "hermes", now),
            Err(NOT_LISTENING.to_owned())
        );
        assert_eq!(
            checks.ask_install(Some(&bus), "hermes", now),
            Err(NOT_LISTENING.to_owned())
        );
        let mut update = bus
            .subscribe_typed(EngineInstallAsk::TOPIC, "update", EngineInstallAsk::TYPE)
            .unwrap();
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(checks.ask_install(Some(&bus), "hermes", now), Ok(()));
        let heard = update.recv(Duration::from_secs(1)).unwrap().unwrap();
        assert_eq!(heard.parse::<EngineInstallAsk>().unwrap().engine, "hermes");
        let soon = now + EngineInstallAsk::AGAIN_AFTER - Duration::from_millis(1);
        assert_eq!(
            checks.ask_install(Some(&bus), "hermes", soon),
            Err(TOO_SOON.to_owned())
        );
        // The update check keeps its own minute.
        assert!(checks.last.is_none());
    }

    /// One check a minute reaches lamp-update; a sooner ask is refused and
    /// sends nothing; an ask nobody reads is refused and not counted.
    #[test]
    fn a_check_reaches_lamp_update_at_most_once_a_minute() {
        let root = tempfile::tempdir().unwrap();
        let bus = Bus::new(root.path()).unwrap();
        let mut checks = Checks::default();
        let now = Instant::now();
        assert_eq!(checks.ask(None, now, None), Err(NOT_LISTENING.to_owned()));
        assert_eq!(
            checks.ask(Some(&bus), now, None),
            Err(NOT_LISTENING.to_owned())
        );
        let mut update = bus
            .subscribe_typed(UpdateCheck::TOPIC, "update", UpdateCheck::TYPE)
            .unwrap();
        // A publisher already made finds a new subscriber at its next look.
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(checks.ask(Some(&bus), now, None), Ok(()));
        let heard = update.recv(Duration::from_secs(1)).unwrap().unwrap();
        assert_eq!(
            heard.parse::<UpdateCheck>().unwrap(),
            UpdateCheck::default()
        );
        let soon = now + UpdateCheck::AGAIN_AFTER - Duration::from_millis(1);
        assert_eq!(checks.ask(Some(&bus), soon, None), Err(TOO_SOON.to_owned()));
        assert!(update.recv(Duration::from_millis(100)).unwrap().is_none());
        assert_eq!(
            checks.ask(Some(&bus), now + UpdateCheck::AGAIN_AFTER, None),
            Ok(())
        );
        assert!(update.recv(Duration::from_secs(1)).unwrap().is_some());
    }

    /// The owner's retry of a refused build (#6266) reaches lamp-update in the
    /// check, and a plain check carries none.
    #[test]
    fn a_retry_travels_in_the_check() {
        let root = tempfile::tempdir().unwrap();
        let bus = Bus::new(root.path()).unwrap();
        let mut checks = Checks::default();
        let mut update = bus
            .subscribe_typed(UpdateCheck::TOPIC, "update", UpdateCheck::TYPE)
            .unwrap();
        std::thread::sleep(Duration::from_millis(250));
        let now = Instant::now();
        assert_eq!(checks.ask(Some(&bus), now, Some(12226)), Ok(()));
        let heard = update.recv(Duration::from_secs(1)).unwrap().unwrap();
        assert_eq!(
            heard.parse::<UpdateCheck>().unwrap(),
            UpdateCheck {
                retry: Some(12226),
                now: None
            }
        );
    }

    /// `status` says the refused build lamp-update says, by its fixed name, and
    /// leaves out one whose name lamp-update could not have said.
    #[test]
    fn the_status_says_the_blocked_update_and_why() {
        let said = |reason: &str| {
            let mut status = UpdateStatus {
                running: None,
                now: "idle".into(),
                last: None,
                harness: None,
                round: None,
                retry: Some(pai_msgs::UpdateRetry {
                    sequence: 12226,
                    cause: reason.into(),
                    attempts: 2,
                }),
                refused: Some(pai_msgs::UpdateRefused {
                    sequence: 12226,
                    reason: reason.into(),
                    at_unix_ms: 5,
                }),
                engines: None,
            };
            status.running = None;
            status
        };
        let folder = tempfile::tempdir().unwrap();
        let bus = Bus::new(folder.path()).unwrap();
        let mut publisher = bus
            .publisher_declared(UpdateStatus::TOPIC, &UpdateStatus::declaration(), "update")
            .unwrap();
        for (reason, kept) in [
            ("held", true),
            ("part_unwell", true),
            ("a path /etc/x", false),
        ] {
            publisher
                .publish_json(pai_ipc::monotonic_us(), &said(reason))
                .unwrap();
            let message = bus
                .subscribe_typed(UpdateStatus::TOPIC, "cloud", UpdateStatus::TYPE)
                .unwrap()
                .latest()
                .unwrap();
            let reply = status(message, false).unwrap().unwrap();
            assert_eq!(reply.get("retry").is_some(), reason == "part_unwell");
            assert_eq!(reply.get("refused").is_some(), kept, "{reason}: {reply}");
            if kept {
                assert_eq!(
                    reply["refused"],
                    json!({"sequence": 12226, "reason": reason, "at_unix_ms": 5})
                );
            }
        }
    }
}
