//! The lamp's default agent chosen in the owner's app (#6492):
//! `engines.default` (`{"engine": "<name>"}`, any engine Harness reports on
//! the lamp: "hermes", "openclaw", "claude", "codex", …), with the same
//! switches as `engines.install` (`LAMP_APP_UPDATE=on` and
//! `LAMP_APP_ENGINES=on`, `crate::update`). lamp-cloud keeps no list of
//! engines: it refuses only an empty or missing name, and hands any other to
//! lamp-tasks' route for the app ([`crate::harness_sign_in::SOCKET`]) as one
//! JSON line, `{"op":"app_engine_default","engine":…}`; lamp-tasks decides
//! whether that engine is on the lamp and keeps the choice, and answers
//! `{"default":…, "chosen_in_app":true}` or a refusal's code
//! (`engine_unknown`, `engine_not_installed`, `engine_default_unsaved`),
//! passed on as the call's error.
//!
//! `update.status`'s `engines` carries the default as lamp-tasks says it
//! (`app_engine_default_state`): `default` and `default_chosen_in_app`,
//! left out when lamp-tasks cannot be reached within its short wait or
//! has none, so the status never fails for it.
//!
//! The default agent's gateway (#9210, the contract agreed with App Only
//! on #9210), in `update.status`'s `engines`, the `engines.default` reply
//! and the heartbeat's `engines` ([`gateway`]): `gateway` is `switching`
//! from the switch until the default's gateway answers, and while that
//! gateway is down or still starting, with `gateway_at_unix_ms`, since
//! when, as lamp-tasks says them (`direct::gateway_said`); `ready`; or
//! `failed` with `gateway_reason`, said here while lamp-tasks says
//! `switching`: `not_installed` when the default's own install `state` is
//! `not_installed` or `failed` (its gateway can't come up until it is
//! installed), `gateway_failed` when its gateway unit
//! (`lamp-openclaw-gateway`, `lamp-hermes-gateway`) is `failed` in systemd,
//! past its start limit, read with `systemctl is-failed` within
//! [`crate::apps::SYSTEMCTL_WAIT`]. All left out when lamp-tasks can't be
//! reached or says no `gateway`. The app's own bound (about 10 min, then
//! "Couldn't switch") adds nothing here.
use serde_json::{Map, Value, json};
use std::path::Path;

/// The call's kind.
pub const KIND: &str = "engines.default";

/// Refused: no agent named (here, before lamp-tasks is asked), or one
/// lamp-tasks does not know.
pub const ENGINE_UNKNOWN: &str = "engine_unknown";
/// Refused by lamp-tasks: the agent is not installed on the lamp.
pub const ENGINE_NOT_INSTALLED: &str = "engine_not_installed";

/// `engines.default` with the app's `data`, asked of lamp-tasks at
/// `socket`: `{"default":…,"chosen_in_app":…}` with the gateway's fields
/// ([`gateway_of`], `engines` the agents' install states as
/// `update.status` gives them, `Null` when it has none), or the refusal's
/// code ([`ENGINE_UNKNOWN`], [`ENGINE_NOT_INSTALLED`], `unreachable`, …).
pub fn choose(socket: &Path, data: &Value, engines: &Value) -> Result<Value, String> {
    // Any name: whether it is on the lamp is lamp-tasks' to say (#6492).
    let engine = data["engine"]
        .as_str()
        .map(str::trim)
        .filter(|engine| !engine.is_empty())
        .ok_or(ENGINE_UNKNOWN)?;
    let said = crate::harness_sign_in::exchange(
        socket,
        &json!({"op": "app_engine_default", "engine": engine}),
    )?;
    let mut reply = json!({
        "default": said.get("default").cloned().unwrap_or(Value::Null),
        "chosen_in_app": said["chosen_in_app"].as_bool().unwrap_or(false),
    });
    if let Some(reply) = reply.as_object_mut() {
        reply.extend(gateway_of(&said, engines, &unit_failed));
    }
    Ok(reply)
}

/// The default as lamp-tasks at `socket` says it, put in `status`'s
/// `engines` (`default`, `default_chosen_in_app`) with its gateway
/// ([`gateway_of`]); nothing when there is no `engines`, lamp-tasks is not
/// reached, or it has no default.
pub fn add_to(status: &mut Value, socket: &Path) {
    add_with(status, socket, &unit_failed);
}

/// [`add_to`], with `failed` saying whether a gateway unit is `failed`.
fn add_with(status: &mut Value, socket: &Path, failed: &dyn Fn(&str) -> bool) {
    let Some(engines) = status.get("engines").filter(|engines| engines.is_object()) else {
        return;
    };
    let Ok(said) =
        crate::harness_sign_in::exchange(socket, &json!({"op": "app_engine_default_state"}))
    else {
        return;
    };
    let Some(default) = said["default"].as_str().filter(|e| !e.trim().is_empty()) else {
        return;
    };
    let gateway = gateway_of(&said, engines, failed);
    let Some(engines) = status["engines"].as_object_mut() else {
        return;
    };
    engines.insert("default".into(), default.into());
    if let Some(chosen) = said["chosen_in_app"].as_bool() {
        engines.insert("default_chosen_in_app".into(), chosen.into());
    }
    engines.extend(gateway);
}

/// The default's gateway as lamp-tasks at `socket` says it now
/// ([`gateway_of`], `engines` the agents' install states), for the
/// heartbeat: empty when lamp-tasks can't be reached or has no default.
pub fn gateway(socket: &Path, engines: &Value) -> Map<String, Value> {
    crate::harness_sign_in::exchange(socket, &json!({"op": "app_engine_default_state"}))
        .map(|said| gateway_of(&said, engines, &unit_failed))
        .unwrap_or_default()
}

/// The gateway's fields for the app (#9210, this module's head) from
/// lamp-tasks' answer `said` (`default`, `gateway`, `gateway_at_unix_ms`)
/// and `engines`, the agents' install states by name: `gateway` and, with
/// `switching`, `gateway_at_unix_ms` when lamp-tasks gives it; with
/// `failed`, `gateway_reason`. `failed` says whether a gateway unit is
/// `failed` in systemd, asked only while lamp-tasks says `switching` and
/// the default is installed. Empty for a `gateway` lamp-tasks could not
/// have said, or none.
pub fn gateway_of(
    said: &Value,
    engines: &Value,
    failed: &dyn Fn(&str) -> bool,
) -> Map<String, Value> {
    let mut fields = Map::new();
    match said["gateway"].as_str() {
        Some("ready") => {
            fields.insert("gateway".into(), "ready".into());
        }
        Some("switching") => {
            let default = said["default"].as_str().unwrap_or_default();
            let reason = if matches!(
                engines[default]["state"].as_str(),
                Some("not_installed" | "failed")
            ) {
                Some(GATEWAY_NOT_INSTALLED)
            } else if gateway_unit(default).is_some_and(failed) {
                Some(GATEWAY_FAILED)
            } else {
                None
            };
            if let Some(reason) = reason {
                fields.insert("gateway".into(), "failed".into());
                fields.insert("gateway_reason".into(), reason.into());
            } else {
                fields.insert("gateway".into(), "switching".into());
                if let Some(at) = said["gateway_at_unix_ms"].as_u64() {
                    fields.insert("gateway_at_unix_ms".into(), at.into());
                }
            }
        }
        _ => {}
    }
    fields
}

/// `gateway_reason`: the default agent itself is not installed, or its
/// last install failed.
pub const GATEWAY_NOT_INSTALLED: &str = "not_installed";
/// `gateway_reason`: the default's gateway unit is `failed` in systemd.
pub const GATEWAY_FAILED: &str = "gateway_failed";

/// The gateway unit lamp-update keeps for `engine`: OpenClaw's and
/// Hermes's only; any other engine has none here.
fn gateway_unit(engine: &str) -> Option<&'static str> {
    match engine {
        "openclaw" => Some("lamp-openclaw-gateway.service"),
        "hermes" => Some("lamp-hermes-gateway.service"),
        _ => None,
    }
}

/// Whether systemd says `unit` is `failed`, within
/// [`crate::apps::SYSTEMCTL_WAIT`]; no answer in time is not failed.
fn unit_failed(unit: &str) -> bool {
    crate::apps::output_within(
        lamp_apps::effects::SYSTEMCTL,
        &["is-failed", "--", unit],
        crate::apps::SYSTEMCTL_WAIT,
    )
    .is_some_and(|said| said.trim() == "failed")
}

/// What the app shows for a refusal's `error`.
pub fn message_for(error: &str) -> &'static str {
    match error {
        ENGINE_UNKNOWN => "That isn't an agent this lamp knows.",
        ENGINE_NOT_INSTALLED => "That engine isn't installed on the lamp.",
        "engine_default_unsaved" => "The lamp could not keep that choice. Try again.",
        error if error.starts_with("not on this lamp: ") => {
            "Choosing the lamp's agent from the app is not turned on for this lamp."
        }
        _ => "The lamp could not be reached just now. Try again in a moment.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_sign_in::tests::{folder, tasks};

    /// #6492: the engine goes to lamp-tasks as `app_engine_default`; its
    /// answer comes back; any engine name goes, a third one ("codex") as
    /// "hermes" (no list of engines here); an empty or missing name is
    /// refused before lamp-tasks is asked; lamp-tasks' refusal passes
    /// through; no socket, unreachable.
    #[test]
    fn the_default_is_handed_to_lamp_tasks_and_its_refusals_passed_on() {
        let dir = folder("ed");
        let asked = tasks(
            &dir,
            vec![
                r#"{"ok":true,"default":"hermes","chosen_in_app":true}"#,
                r#"{"ok":true,"default":"codex","chosen_in_app":true}"#,
                r#"{"ok":false,"error":"engine_not_installed"}"#,
            ],
        );
        let socket = dir.join("app.sock");
        assert_eq!(
            choose(&socket, &json!({"engine": "hermes"}), &Value::Null),
            Ok(json!({"default": "hermes", "chosen_in_app": true}))
        );
        assert_eq!(
            serde_json::from_str::<Value>(&asked.recv().unwrap()).unwrap(),
            json!({"op": "app_engine_default", "engine": "hermes"})
        );
        assert_eq!(
            choose(&socket, &json!({"engine": " codex "}), &Value::Null),
            Ok(json!({"default": "codex", "chosen_in_app": true}))
        );
        assert_eq!(
            serde_json::from_str::<Value>(&asked.recv().unwrap()).unwrap(),
            json!({"op": "app_engine_default", "engine": "codex"})
        );
        for data in [
            json!({"engine": ""}),
            json!({"engine": "  "}),
            json!({}),
            json!({"engine": 1}),
        ] {
            assert_eq!(
                choose(&socket, &data, &Value::Null),
                Err(ENGINE_UNKNOWN.to_owned()),
                "{data}"
            );
        }
        assert_eq!(
            choose(&socket, &json!({"engine": "openclaw"}), &Value::Null),
            Err(ENGINE_NOT_INSTALLED.to_owned())
        );
        assert_eq!(
            serde_json::from_str::<Value>(&asked.recv().unwrap()).unwrap(),
            json!({"op": "app_engine_default", "engine": "openclaw"})
        );
        assert!(asked.try_recv().is_err(), "an empty name was forwarded");
        assert_eq!(
            message_for(ENGINE_NOT_INSTALLED),
            "That engine isn't installed on the lamp."
        );
        assert_eq!(
            choose(
                &dir.join("none.sock"),
                &json!({"engine": "hermes"}),
                &Value::Null
            ),
            Err(crate::harness_sign_in::UNREACHABLE.to_owned())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #9210: lamp-tasks' `switching` and its time, and `ready`, go into
    /// `update.status`'s `engines` and the `engines.default` reply as it
    /// says them; no `gateway` said, none added.
    #[test]
    fn the_gateway_and_its_time_join_the_status_and_the_reply() {
        let dir = folder("edg");
        let _asked = tasks(
            &dir,
            vec![
                r#"{"ok":true,"default":"hermes","chosen_in_app":true,"gateway":"switching","gateway_at_unix_ms":1796007879145}"#,
                r#"{"ok":true,"default":"hermes","chosen_in_app":true,"gateway":"ready"}"#,
                r#"{"ok":true,"default":"openclaw","chosen_in_app":true,"gateway":"switching","gateway_at_unix_ms":1796007879145}"#,
            ],
        );
        let socket = dir.join("app.sock");
        let installed =
            json!({"hermes": {"state": "installed"}, "openclaw": {"state": "installed"}});
        let never = |_: &str| false;
        let mut switching = json!({ "engines": installed });
        add_with(&mut switching, &socket, &never);
        assert_eq!(switching["engines"]["gateway"], "switching");
        assert_eq!(
            switching["engines"]["gateway_at_unix_ms"],
            1_796_007_879_145_u64
        );
        assert!(switching["engines"].get("gateway_reason").is_none());
        let mut ready = json!({ "engines": installed });
        add_with(&mut ready, &socket, &never);
        assert_eq!(ready["engines"]["gateway"], "ready");
        assert!(ready["engines"].get("gateway_at_unix_ms").is_none());
        let reply = choose(&socket, &json!({"engine": "openclaw"}), &installed).unwrap();
        assert_eq!(
            reply,
            json!({"default": "openclaw", "chosen_in_app": true, "gateway": "switching",
                "gateway_at_unix_ms": 1_796_007_879_145_u64})
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #9210: while lamp-tasks says `switching`, the default not installed
    /// or failed is `failed`/`not_installed`; its gateway unit `failed` in
    /// systemd is `failed`/`gateway_failed`, asked of that agent's unit
    /// only; `ready` never asks systemd; any other word is left out.
    #[test]
    fn a_switch_that_cannot_end_is_said_failed_with_its_reason() {
        let switching = |default: &str| json!({"default": default, "gateway": "switching", "gateway_at_unix_ms": 5});
        let engines =
            |state: &str| json!({"openclaw": {"state": state}, "hermes": {"state": "installed"}});
        let asked = std::cell::RefCell::new(Vec::new());
        let failed = |unit: &str| {
            asked.borrow_mut().push(unit.to_owned());
            unit == "lamp-openclaw-gateway.service"
        };
        let never = |_: &str| false;
        for state in ["not_installed", "failed"] {
            assert_eq!(
                Value::Object(gateway_of(&switching("openclaw"), &engines(state), &never)),
                json!({"gateway": "failed", "gateway_reason": "not_installed"}),
                "{state}"
            );
        }
        assert_eq!(
            Value::Object(gateway_of(
                &switching("openclaw"),
                &engines("installed"),
                &failed
            )),
            json!({"gateway": "failed", "gateway_reason": "gateway_failed"})
        );
        assert_eq!(
            Value::Object(gateway_of(
                &switching("hermes"),
                &engines("installed"),
                &failed
            )),
            json!({"gateway": "switching", "gateway_at_unix_ms": 5})
        );
        for state in ["installing", "waiting", "frozen"] {
            assert_eq!(
                gateway_of(&switching("hermes"), &engines(state), &never)["gateway"],
                "switching",
                "{state}"
            );
        }
        assert_eq!(
            *asked.borrow(),
            [
                "lamp-openclaw-gateway.service",
                "lamp-hermes-gateway.service"
            ]
        );
        let ready = json!({"default": "openclaw", "gateway": "ready"});
        assert_eq!(
            Value::Object(gateway_of(&ready, &engines("installed"), &failed)),
            json!({"gateway": "ready"})
        );
        assert_eq!(asked.borrow().len(), 2, "ready asked systemd");
        for said in [json!({"default": "openclaw"}), json!({"gateway": "down"})] {
            assert!(
                gateway_of(&said, &Value::Null, &failed).is_empty(),
                "{said}"
            );
        }
        // Another engine has no unit here: switching, never gateway_failed.
        assert_eq!(
            gateway_of(&switching("codex"), &Value::Null, &|_: &str| true)["gateway"],
            "switching"
        );
    }

    /// #9210 (Fifth's HOLD on #9578): a switch to an agent the lamp has,
    /// its record `absent` (an install from before the records) and its
    /// gateway not started yet, is `switching`, never `not_installed`, as
    /// lamp-update's `engines` tell it.
    #[test]
    fn a_switch_to_an_installed_agent_with_an_absent_record_is_switching() {
        use lamp_update::{engines::Engines, hermes_install, openclaw_install};
        let root = tempfile::tempdir().unwrap();
        let records = tempfile::tempdir().unwrap();
        for command in [hermes_install::HERMES, openclaw_install::OPENCLAW] {
            let at = root.path().join(command.trim_start_matches('/'));
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, "").unwrap();
        }
        let absent = json!({"install": "absent", "revision": 1, "at_unix_ms": 1});
        for name in [
            hermes_install::RECORD,
            lamp_update::engines::OPENCLAW_RECORD,
        ] {
            std::fs::write(records.path().join(name), absent.to_string()).unwrap();
        }
        assert_eq!(
            hermes_install::record(records.path()).unwrap().install,
            "absent"
        );
        let told = Engines {
            root: root.path().to_owned(),
            hermes_on: true,
            openclaw_on: true,
            ..Engines::default()
        }
        .read(records.path());
        let engines = serde_json::to_value(told).unwrap();
        for default in ["hermes", "openclaw"] {
            assert_eq!(engines[default]["state"], "installed", "{engines}");
            let said = json!({"default": default, "gateway": "switching", "gateway_at_unix_ms": 5});
            assert_eq!(
                Value::Object(gateway_of(&said, &engines, &|_: &str| false)),
                json!({"gateway": "switching", "gateway_at_unix_ms": 5}),
                "{default}"
            );
        }
    }

    /// #6492: the default is put in `engines` when lamp-tasks says one,
    /// left out when it says none or cannot be reached, and never added
    /// where there is no `engines`.
    #[test]
    fn the_default_joins_the_engines_only_when_lamp_tasks_says_one() {
        let dir = folder("eds");
        let asked = tasks(
            &dir,
            vec![
                r#"{"ok":true,"default":"openclaw","chosen_in_app":false}"#,
                r#"{"ok":true,"default":null,"chosen_in_app":false}"#,
            ],
        );
        let socket = dir.join("app.sock");
        let engines = || json!({"engines": {"hermes": {"state": "installed"}}});
        let mut status = engines();
        add_to(&mut status, &socket);
        assert_eq!(status["engines"]["default"], "openclaw");
        assert_eq!(status["engines"]["default_chosen_in_app"], false);
        assert_eq!(
            serde_json::from_str::<Value>(&asked.recv().unwrap()).unwrap(),
            json!({"op": "app_engine_default_state"})
        );
        let mut none = engines();
        add_to(&mut none, &socket);
        assert_eq!(none, engines());
        let mut unreached = engines();
        add_to(&mut unreached, &dir.join("none.sock"));
        assert_eq!(unreached, engines());
        let mut without = json!({"now": "idle"});
        add_to(&mut without, &socket);
        assert_eq!(without, json!({"now": "idle"}));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
