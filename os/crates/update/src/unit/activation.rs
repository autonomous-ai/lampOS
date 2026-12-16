//! Link plan for the installed-name transition. The migration journal owns
//! filesystem changes. Never call systemctl enable on every shipped unit:
//! that would enable optional services and arm the wrong boot triggers.

use std::collections::{BTreeMap, BTreeSet};

/// Relative to /etc/systemd/system. All targets are relative to their link.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Links {
    /// Replace the retired unit files with these aliases after saving them.
    pub aliases: BTreeMap<String, String>,
    /// Retire these old dependency links in the same transaction.
    pub retire: BTreeSet<String>,
    /// Only links which were actually enabled on this machine.
    pub enable: BTreeMap<String, String>,
}

fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    text.lines()
        .filter_map(move |line| line.trim().strip_prefix(key))
        .flat_map(str::split_whitespace)
}

fn component(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"@._-".contains(&b))
}

/// Supply the reviewed (old name, canonical name, canonical text) triples
/// for this machine, including installed generated units. Omit unchanged
/// units (notably updater and recovery). Pass the previously verified
/// relative *.wants/* links for these units only. Unknown overrides or
/// nonstandard activation links require explicit handling before switching.
pub fn plan(units: &[(&str, &str, &str)], enabled: &[&str]) -> Result<Links, String> {
    let mut links = Links::default();
    let mut names = BTreeMap::new();
    let mut canonical = BTreeSet::new();
    for &(old, new, _) in units {
        let suffix = old
            .strip_prefix("lamp-")
            .or_else(|| old.strip_prefix("lampos-"));
        let expected = match old {
            "lampos.target" => "pai.target".to_owned(),
            "lampos.slice" => "pai.slice".to_owned(),
            _ => format!(
                "pai-{}",
                suffix.ok_or_else(|| format!("unknown unit {old}"))?
            ),
        };
        if !component(old)
            || old.starts_with("lamp-update")
            || new != expected
            || !matches!(
                old.rsplit_once('.'),
                Some((
                    _,
                    "service" | "socket" | "timer" | "path" | "target" | "slice"
                ))
            )
            || names.insert(old, new).is_some()
            || !canonical.insert(new)
        {
            return Err(format!("invalid or conflicting unit pair {old} -> {new}"));
        }
        // Slice hierarchy follows spelling. The old updater still needs
        // lampos-parts.slice and its parent as real units, never aliases.
        if !old.ends_with(".slice") {
            links.aliases.insert(old.into(), new.into());
        }
    }
    let mut possible = BTreeMap::new();
    for &(old, new, text) in units {
        for key in [
            "After=",
            "Before=",
            "Wants=",
            "Requires=",
            "Conflicts=",
            "PartOf=",
            "Sockets=",
            "Unit=",
            "WantedBy=",
            "Slice=",
            "OnFailure=",
        ] {
            for value in values(text, key) {
                let template = value.replace("@%i.", "@.");
                if names.contains_key(template.as_str()) {
                    return Err(format!("{new} still uses {key}{value}"));
                }
            }
        }
        if let Some(stem) = new.strip_suffix(".socket") {
            let service = if values(text, "Accept=").any(|v| v == "yes") {
                format!("{stem}@.service")
            } else {
                format!("{stem}.service")
            };
            if !canonical.contains(service.as_str()) {
                return Err(format!("{new} missing {service}"));
            }
        }
        if new.ends_with(".timer") || new.ends_with(".path") {
            let triggers: Vec<_> = values(text, "Unit=").collect();
            if triggers.len() != 1 || !canonical.contains(triggers[0]) {
                return Err(format!("{new} missing activation target"));
            }
        }
        for target in values(text, "WantedBy=") {
            if !component(target) {
                return Err(format!("invalid target {target}"));
            }
            let before = names
                .iter()
                .find_map(|(&a, &b)| (b == target).then_some(a))
                .unwrap_or(target);
            possible.insert(
                format!("{before}.wants/{old}"),
                (format!("{target}.wants/{new}"), format!("../{new}")),
            );
        }
    }
    for &link in enabled {
        let (path, to) = possible
            .remove(link)
            .ok_or_else(|| format!("unexpected or duplicate link {link}"))?;
        links.retire.insert(link.into());
        links.enable.insert(path, to);
    }
    Ok(links)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{hermes_gateway, hermes_install::Shown, openclaw_install, tap_install};

    #[test]
    fn aliases_do_not_arm_disabled_services_or_duplicate_the_updater() {
        let units = [
            ("lampos.target", "pai.target", "WantedBy=multi-user.target"),
            (
                "lamp-body-port.service",
                "pai-body-port.service",
                "WantedBy=dev-ttyACM0.device\nExecStart=/opt/lampOS/update/current/lamp-update body-port",
            ),
            ("lamp-app@.service", "pai-app@.service", ""),
            (
                "lamp-setup-wifi.socket",
                "pai-setup-wifi.socket",
                "Accept=yes\nWantedBy=pai.target",
            ),
            ("lamp-setup-wifi@.service", "pai-setup-wifi@.service", ""),
            ("lampos-parts.slice", "pai-parts.slice", ""),
        ];
        let old = [
            "dev-ttyACM0.device.wants/lamp-body-port.service",
            "lampos.target.wants/lamp-setup-wifi.socket",
        ];
        let links = plan(&units, &old).unwrap();
        assert_eq!(links.enable.len(), 2);
        assert_eq!(
            links.enable["pai.target.wants/pai-setup-wifi.socket"],
            "../pai-setup-wifi.socket"
        );
        assert_eq!(
            links.enable["dev-ttyACM0.device.wants/pai-body-port.service"],
            "../pai-body-port.service"
        );
        assert_eq!(links.aliases["lamp-app@.service"], "pai-app@.service");
        assert!(!links.aliases.contains_key("lampos-parts.slice"));
        assert!(plan(&units[..4], &[]).is_err());
        assert!(plan(&units, &["../lamp-app@.service"]).is_err());
        assert!(
            plan(
                &[("lamp-update-back.timer", "pai-update-back.timer", "")],
                &[]
            )
            .is_err()
        );
    }

    #[test]
    fn generated_gateways_follow_control_and_share_the_start_directory() {
        for tasks in [false, true] {
            for one_path in [false, true] {
                let shown = Shown {
                    skills: true,
                    tasks,
                    one_path,
                };
                for (name, text, follows, start) in [
                    (
                        hermes_gateway::UNIT,
                        hermes_gateway::unit_text(shown),
                        tasks,
                        true,
                    ),
                    (
                        openclaw_install::UNIT,
                        openclaw_install::unit_text_for(shown),
                        tasks && one_path,
                        one_path,
                    ),
                ] {
                    let prefix = name.split_once('-').unwrap().0;
                    let control = format!("{prefix}-control.service");
                    for key in ["After=", "PartOf=", "Wants="] {
                        assert_eq!(
                            values(&text, key).any(|v| v == control),
                            follows,
                            "{name} {key}"
                        );
                    }
                    assert!(
                        values(&text, "After=").any(|v| v == format!("{prefix}-cloud.service"))
                    );
                    assert_eq!(
                        values(&text, "RuntimeDirectory=").next(),
                        if start {
                            values(tap_install::START_UNIT_TEXT, "RuntimeDirectory=").next()
                        } else {
                            None
                        }
                    );
                }
            }
        }
    }
}
