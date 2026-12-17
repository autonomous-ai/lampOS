//! Install only while both generations are stopped. The migration barrier
//! can then be removed without exposing an unverified store on a later boot.
use crate::{private_stores, records, regular_file};
use std::{collections::BTreeSet, fs, io, path::Path};

const DROP: &str = "zzzz-lampos-store-held.conf";
const BAD: &str = "cannot isolate held migration stores";

fn affected(unit: &str, path: &str) -> bool {
    let Some(name) = unit.strip_prefix("lamp-") else {
        return false;
    };
    let part = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches('@');
    // StateDirectory, EnvironmentFile and LoadCredential are prepared by
    // systemd itself. A mount restriction inside the child is too late.
    if path.strip_prefix("var/lib/lampos-") == Some(part) {
        return true;
    }
    match path {
        "var/lib/lampos-output-caps" => part == "actions",
        "var/lib/lampos-eyes" => part == "eyes-camera",
        "var/lib/lampos-skills-state"
        | "var/lib/lampOS/skills"
        | "var/lib/lampOS/skills-dev"
        | "etc/lampOS/skills/store-key.pub" => matches!(
            part,
            "skills" | "skills-manage" | "skill-start-dir" | "apps-manage" | "apps-start"
        ),
        "var/lib/lampOS/voice" => matches!(part, "records" | "skills-manage"),
        "var/lib/lampOS/consent" => part == "seen",
        "var/lib/lampOS/selftest" => part == "selftest",
        "etc/lampOS/person" => part == "skills",
        "etc/lampOS/zone.env" => part == "schedule",
        "etc/lampOS/setup/backend.json" => matches!(part, "cloud" | "seen" | "services"),
        "etc/lampOS/skills/store.env" => part == "cloud",
        "etc/lampOS/policy/jev.key" | "etc/lampos/decisions.key" => part == "policy",
        "var/lib/lampos-agents" | "var/lib/lampos-codex" | "var/lib/lampos-claude" => {
            matches!(part, "control" | "hermes-gateway" | "openclaw-gateway")
        }
        p if p.starts_with("var/lib/lampos-openclaw") => {
            matches!(part, "control" | "openclaw-gateway")
        }
        p if p.starts_with("var/lib/lampos-hermes") => matches!(part, "control" | "hermes-gateway"),
        p if p.starts_with("var/lib/private/lampapp-")
            || p.starts_with("var/lib/lampos-apps-")
            || p == "opt/lampOS/apps" =>
        {
            part.starts_with("app") || matches!(part, "npu" | "control" | "cloud")
        }
        p if p.starts_with("etc/lampOS/setup/") || p.starts_with("var/lib/lampos-setup/") => {
            part.starts_with("setup")
        }
        _ => false,
    }
}

fn write(root: &Path, unit: &str, text: &str) -> Result<(), String> {
    let mut dir = root.to_owned();
    for name in ["etc", "systemd", "system"] {
        dir.push(name);
        if !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
            return Err(BAD.into());
        }
    }
    dir.push(format!("{unit}.d"));
    match records::create_folder(&dir, 0o755) {
        Ok(()) => records::sync_parent(&dir).map_err(|_| BAD)?,
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists
                && fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) => {}
        Err(_) => return Err(BAD.into()),
    }
    let path = dir.join(DROP);
    match regular_file::read(&path, text.len() as u64) {
        Ok(bytes) if bytes == text.as_bytes() => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            records::write_whole(&path, text.as_bytes(), 0o644).map_err(|_| BAD.into())
        }
        _ => Err(BAD.into()),
    }
}

pub(super) fn install(
    root: &Path,
    stores: &[String],
    units: &[String],
) -> Result<Vec<String>, String> {
    if stores.is_empty() {
        return Ok(vec![]);
    }
    let mut paths = BTreeSet::new();
    for old in stores {
        let new = private_stores::renamed_path(old).ok_or(BAD)?;
        // These inputs are read by the manager or are mandatory for
        // calibrated motion and the configured voice. Never use stale ones.
        if old.starts_with("etc/systemd/")
            || matches!(
                old.as_str(),
                "var/lib/lampos-setup/done"
                    | "etc/lampOS/body/lamp.env"
                    | "etc/lampOS/voice"
                    | "etc/lampOS/robot.toml"
            )
        {
            return Err(BAD.into());
        }
        if old.starts_with("var/lib/private/") {
            // Do not put private application names in a public drop-in.
            paths.insert("var/lib/private".to_owned());
        } else {
            paths.insert(old.clone());
            paths.insert(new);
        }
    }
    let mut held = BTreeSet::new();
    for unit in units {
        if matches!(unit.as_str(), "lampos.target" | "lampos.slice") {
            continue;
        }
        if !unit.starts_with("lamp-") && !unit.starts_with("lampos-")
            || unit.starts_with("lamp-update")
            || unit.contains("..")
            || !unit
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@._-".contains(&b))
        {
            return Err(BAD.into());
        }
        if !unit.ends_with(".service")
            && !unit.ends_with(".timer")
            && !unit.ends_with(".socket")
            && !unit.ends_with(".path")
        {
            continue;
        }
        let essential = matches!(
            unit.as_str(),
            "lamp-voice.service"
                | "lamp-body.service"
                | "lamp-expression.service"
                | "lamp-health.service"
        );
        if !essential && stores.iter().any(|path| affected(unit, path)) {
            // The condition survives reboot even if someone moves the job
            // receipt. Its own persistent drop-in is the inhibition marker.
            write(
                root,
                unit,
                &format!(
                    "[Unit]\nDescription=Migration held - {unit} private store unverified\nConditionPathExists=!/etc/systemd/system/{unit}.d/{DROP}\n"
                ),
            )?;
            held.insert(unit.clone());
        } else if unit.ends_with(".service") {
            let mut text = String::from("[Service]\n");
            for path in &paths {
                match (unit.as_str(), path.as_str()) {
                    // The stock binary creates only sessions/$INVOCATION_ID.
                    // tmpfiles ran outside this empty mount. Nested mounts
                    // supply its private parents in the service namespace
                    // (an ExecStartPre mount would vanish before ExecStart).
                    ("lamp-voice.service", "var/lib/lampOS/voice") => {
                        for suffix in ["", "/sessions", "/mute", "/onboarding"] {
                            text.push_str(&format!(
                                "TemporaryFileSystem=/{path}{suffix}:mode=0700\n"
                            ));
                        }
                    }
                    ("lamp-voice.service", "var/lib/lampOS/light") => {
                        text.push_str(&format!("TemporaryFileSystem=/{path}:mode=0700\n"))
                    }
                    ("lamp-body.service", "var/lib/lampos-body") => text.push_str(
                        "StateDirectory=\nTemporaryFileSystem=/var/lib/lampos-body:mode=0755\n",
                    ),
                    _ => text.push_str(&format!("InaccessiblePaths=-/{path}\n")),
                }
            }
            write(root, unit, &text)?;
        }
    }
    Ok(held.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistent_hold_keeps_voice_body_and_expression_without_private_data() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = root.join("etc/systemd/system");
        fs::create_dir_all(&dir).unwrap();
        let units = [
            "lamp-memory.service",
            "lamp-eyes.service",
            "lamp-voice.service",
            "lamp-body.service",
            "lamp-expression.service",
            "lamp-health.service",
            "lampos.target",
        ]
        .map(String::from);
        let stores = [
            "var/lib/lampos-eyes",
            "var/lib/lampos-memory",
            "var/lib/lampOS/voice",
        ]
        .map(String::from);
        for _ in 0..2 {
            let held = install(root, &stores, &units).unwrap();
            assert_eq!(held, ["lamp-eyes.service", "lamp-memory.service"]);
        }
        let read = |name: &str| {
            fs::read_to_string(dir.join(format!("lamp-{name}.service.d/{DROP}"))).unwrap()
        };
        for name in ["memory", "eyes"] {
            assert!(read(name).contains("ConditionPathExists=!"));
        }
        for name in ["voice", "body", "expression", "health"] {
            let text = read(name);
            assert!(text.contains("InaccessiblePaths=-/var/lib/lampos-eyes\n"));
            assert!(text.contains("InaccessiblePaths=-/var/lib/pai-memory\n"));
            assert!(!text.contains("ConditionPathExists"));
        }
        // Keep the installed Voice policy. The hold only isolates its stores.
        assert!(!read("voice").contains("Environment="));
        let voice = read("voice");
        let stock = include_str!("../../../tests/fixtures/21233/lampos.conf.fixture");
        let mut count = 0;
        for line in stock
            .lines()
            .filter(|line| line.starts_with("d /var/lib/lampOS/voice"))
        {
            let path = line.split_whitespace().nth(1).unwrap();
            assert!(voice.contains(&format!("TemporaryFileSystem={path}:mode=0700\n")));
            count += 1;
        }
        assert_eq!(count, 4);
        assert!(voice.contains("InaccessiblePaths=-/var/lib/pai/voice\n"));
        let path = dir.join("lamp-memory.service.d").join(DROP);
        fs::write(&path, "foreign").unwrap();
        assert!(install(root, &stores, &units).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "foreign");
    }

    #[test]
    fn hold_templates_and_activation_sources_before_any_manager_access() {
        for (store, units) in [
            (
                "var/lib/lampos-eyes",
                ["lamp-eyes-camera.socket", "lamp-eyes-camera@.service"],
            ),
            (
                "var/lib/lampos-skills-state",
                ["lamp-skills-manage.socket", "lamp-skills-manage@.service"],
            ),
            (
                "var/lib/private/lampapp-demo",
                ["lamp-app@.service", "lamp-app-net@.service"],
            ),
            (
                "etc/lampOS/setup/backend.json",
                ["lamp-services.service", "lamp-cloud.service"],
            ),
            (
                "var/lib/lampOS/voice",
                ["lamp-records.timer", "lamp-records.service"],
            ),
        ] {
            for unit in units {
                assert!(affected(unit, store), "{unit}");
            }
        }
        assert!(!affected("lamp-tasks.service", "var/lib/lampos-memory"));
    }

    #[test]
    fn unrecognized_paths_and_linked_directories_are_never_used() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let units = ["lamp-memory.service".to_owned()];
        let dir = root.join("etc/systemd/system");
        fs::create_dir_all(&dir).unwrap();
        assert!(install(root, &["../bad".into()], &units).is_err());
        std::os::unix::fs::symlink(root, dir.join("lamp-memory.service.d")).unwrap();
        assert!(install(root, &["var/lib/lampos-memory".into()], &units).is_err());
        assert!(!root.join(DROP).exists());
    }
}
