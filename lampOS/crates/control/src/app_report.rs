//! Keep the existing `log.send` refusal for apps installed by earlier builds.
//! No report is stored or sent.
use crate::app_yes::{self, Place};
use crate::protocol::{Error, ErrorCode};
use serde_json::Value;

/// The legacy error text is part of the wire response.
pub const OFF: &str = "reports are not sent from this lamp yet (LAMP_DOCTOR_REPORT)";

fn refuse(re: u64, code: ErrorCode, why: &str) -> Value {
    crate::protocol::refused(Some(re), &Error::new(code, why))
}

/// Recheck the installed grants before returning the unavailable response.
pub fn answer(place: &Place<'_>, name: &str, re: u64) -> Value {
    let holds = app_yes::installed(place.apps, name).is_some_and(|manifest| {
        manifest
            .grants
            .iter()
            .any(|grant| grant == lamp_skills::app_package::REPORT_GRANT)
    });
    if !holds {
        return refuse(re, ErrorCode::NoGrant, "not granted: report");
    }
    // At each call, whatever the app was installed with: `report` beside a
    // grant that reads what a person says or does sends nothing.
    let held = app_yes::installed(place.apps, name)
        .map(|manifest| manifest.grants)
        .unwrap_or_default();
    if let Some(why) = lamp_skills::app_package::report_refused(&held) {
        return refuse(re, ErrorCode::NoGrant, why);
    }
    refuse(re, ErrorCode::Off, OFF)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lampos-report-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn install(apps: &std::path::Path, name: &str, grants: Value) {
        let dir = apps.join(name).join("current");
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = json!({
            "format": 2, "kind": "app", "name": name, "title": "T", "version": "1.0.0",
            "min_build": 1, "runtime": {"name": "python", "entry": "src/main.py"},
            "grants": grants, "triggers": [], "settings": [], "files": []
        });
        std::fs::write(dir.join("lamp-skill.json"), manifest.to_string()).unwrap();
    }

    #[test]
    fn reports_are_unavailable_and_grants_are_still_checked() {
        let apps = folder("apps");
        let state = folder("state");
        install(&apps, "doctor", json!(["turns", "report"]));
        install(&apps, "plain", json!(["turns"]));
        let place = Place {
            apps: &apps,
            state: Some(&state),
        };
        let denied = answer(&place, "plain", 1);
        assert!(
            denied.to_string().contains("not granted: report"),
            "{denied}"
        );
        let off = answer(&place, "doctor", 1);
        assert!(off.to_string().contains(OFF), "{off}");
        // At each call: an app whose manifest holds `report` beside a reader
        // (installed by an older lamp, say) is refused before anything is read.
        install(&apps, "reader", json!(["turns", "report", "hear"]));
        let beside = answer(&place, "reader", 1);
        assert!(
            beside.to_string().contains("report can't be held beside"),
            "{beside}"
        );
        assert!(std::fs::read_dir(&state).unwrap().next().is_none());
        let _ = std::fs::remove_dir_all(apps);
        let _ = std::fs::remove_dir_all(state);
    }
}
