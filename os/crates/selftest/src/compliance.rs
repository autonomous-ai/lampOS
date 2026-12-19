//! Passive bring-up check. Do not issue any commands to a robot or
//! overwrite the last complete factory or field report.
use pai_bus::Bus;
use pai_msgs::{Health, Level, Light, PartResult, Verdict};
use pai_robot_file::{Part, RobotFile};
use std::{
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) fn check(bus: &Bus) -> PartResult {
    match inspect(bus) {
        Ok(errors) if errors.is_empty() => PartResult::new("parts", Verdict::Pass, ""),
        Ok(errors) => PartResult::new("parts", Verdict::Fail, &errors.join(", ")),
        Err(why) => PartResult::new("parts", Verdict::NotChecked, &why),
    }
}

fn inspect(bus: &Bus) -> Result<Vec<String>, String> {
    let robot = RobotFile::installed()
        .map_err(|e| format!("robot.toml: {e}"))?
        .ok_or("no installed robot.toml")?;
    let units = running()?;
    snapshot(bus, &robot, &units)
}

fn snapshot(bus: &Bus, robot: &RobotFile, units: &[String]) -> Result<Vec<String>, String> {
    let message = bus
        .latest(Health::TOPIC)
        .map_err(|e| e.to_string())?
        .ok_or("no robot/health report")?;
    if message.expired || message.header.source != "health" {
        return Err("no current robot/health from health".into());
    }
    let health = message.parse::<Health>().map_err(|e| e.to_string())?;
    health.check().map_err(|e| e.to_string())?;
    let mut errors = compare(robot, &health, units);
    // The light is a worker inside voice. A voice heartbeat alone
    // cannot prove that the worker is alive.
    if robot.has(Part::Light) {
        let light = bus.latest(Light::TOPICS[1]).map_err(|e| e.to_string())?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?;
        if !light.is_some_and(|m| {
            !m.expired
                && m.header.source == "ring"
                && now
                    .checked_sub(Duration::from_millis(m.header.at_unix_ms))
                    .is_some_and(|age| age <= pai_selftest::ring::STATE_FRESH)
                && m.parse::<Light>().is_ok_and(|state| state.check().is_ok())
        }) {
            errors.push("light has no fresh light/state".into());
        }
    }
    Ok(errors)
}

fn running() -> Result<Vec<String>, String> {
    let output = Command::new("/usr/bin/timeout")
        .args([
            "-k",
            "1",
            "3",
            "/usr/bin/systemctl",
            "list-units",
            "--type=service",
            "--state=running",
            "--plain",
            "--no-legend",
            "--no-pager",
            "--full",
        ])
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("cannot list running services: {e}"))?;
    if !output.status.success() {
        return Err(format!("cannot list running services: {}", output.status));
    }
    parse_units(std::str::from_utf8(&output.stdout).map_err(|e| e.to_string())?)
}

fn parse_units(text: &str) -> Result<Vec<String>, String> {
    let mut units = Vec::new();
    for line in text.lines().filter(|s| !s.trim().is_empty()) {
        let mut fields = line.split_whitespace();
        let name = fields.next().unwrap_or_default();
        if !name.ends_with(".service") || fields.nth(2) != Some("running") {
            return Err("unexpected systemctl service list".into());
        }
        units.push(name.to_owned());
    }
    if units.is_empty() {
        return Err("systemctl returned no running services".into());
    }
    Ok(units)
}

fn compare(robot: &RobotFile, health: &Health, units: &[String]) -> Vec<String> {
    let mut errors = Vec::new();
    for part in Part::ALL {
        if robot.has(part) {
            let owner = if part == Part::Light {
                "voice"
            } else {
                part.as_str()
            };
            if health.missing.iter().any(|p| p == owner)
                || !health.items.iter().any(|item| {
                    item.name == owner && item.level != Level::Stale && item.age_ms < 5000
                })
            {
                errors.push(format!("{} has no fresh {owner} diagnostic", part.as_str()));
            }
        } else {
            // A leftover service from before the rename still drives hardware.
            for unit in units.iter().filter(|unit| runs_part(unit, part)) {
                errors.push(format!("undeclared {unit} is running"));
            }
        }
    }
    errors
}

fn runs_part(unit: &str, part: Part) -> bool {
    let Some(name) = unit
        .strip_prefix("pai-")
        .or_else(|| unit.strip_prefix("lamp-"))
        .and_then(|name| name.strip_suffix(".service"))
    else {
        return false;
    };
    name == part.as_str()
        || match part {
            // The camera helper (#10152), and an older build's per-ask
            // template instances.
            Part::Eyes => name == "eyes-camera-helper" || name.starts_with("eyes-camera@"),
            Part::Body => name == "body-port",
            Part::Air => name == "air-clock",
            _ => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_msgs::HealthItem;

    fn reports(parts: &[&str]) -> Health {
        Health {
            level: Level::Ok,
            message: String::new(),
            items: parts
                .iter()
                .map(|name| HealthItem {
                    name: name.to_string(),
                    level: Level::Ok,
                    age_ms: 0,
                    message: String::new(),
                })
                .collect(),
            missing: vec![],
            quiet_ms: 0,
        }
    }

    fn sample(tables: &str) -> RobotFile {
        RobotFile::parse(
            &format!("id = \"sample\"\nname = \"Sample\"\n[voice]\n{tables}"),
            "See robot.toml for my parts.",
        )
        .unwrap()
    }

    #[test]
    fn service_listing_is_exact_and_fails_closed() {
        assert!(parse_units("").is_err());
        assert!(parse_units("Failed to connect to bus").is_err());
        let units = parse_units(
            "pai-health.service loaded active running pai-body.service\n\
             lamp-body-helper.service loaded active running Helper",
        )
        .unwrap();
        let robot = sample("");
        let health = reports(&["voice"]);
        assert!(compare(&robot, &health, &units).is_empty());
        let leaks = parse_units(
            "lamp-eyes-camera@42.service loaded active running Camera\n\
             pai-body.service loaded active running Arm",
        )
        .unwrap();
        let errors = compare(&robot, &health, &leaks);
        assert_eq!(errors.len(), 2);
        assert!(errors.iter().any(|e| e.contains("pai-body.service")));
        assert!(
            errors
                .iter()
                .any(|e| e.contains("lamp-eyes-camera@42.service"))
        );
    }

    #[test]
    fn undeclared_services_are_detected_under_both_names() {
        let robot = sample("");
        let health = reports(&["voice"]);
        for prefix in ["pai", "lamp"] {
            for name in [
                "body",
                "eyes-camera-helper",
                "eyes-camera@42",
                "body-port",
                "air-clock",
                "controls",
            ] {
                let unit = format!("{prefix}-{name}.service");
                let expected = format!("undeclared {unit} is running");
                assert_eq!(compare(&robot, &health, &[unit]), [expected]);
            }
            for name in [
                "voice",
                "body-helper",
                "eyes-camera-helper@42",
                "air-clockwork",
            ] {
                let unit = format!("{prefix}-{name}.service");
                assert!(compare(&robot, &health, &[unit]).is_empty());
            }
        }
    }

    #[test]
    fn missing_silent_and_stopped_parts_do_not_pass() {
        let robot = sample("[ears]\n[eyes]\n[body]");
        let mut health = reports(&["voice", "ears", "eyes", "body"]);
        assert!(compare(&robot, &health, &[]).is_empty());
        health.items[0].level = Level::Stale;
        health.items[1].level = Level::Error;
        health.items[1].age_ms = 5000;
        health.items[2].level = Level::Warn;
        health.items.pop();
        health.missing.push("body".to_string());
        let errors = compare(&robot, &health, &[]);
        assert_eq!(errors.len(), 3);
        for part in ["voice", "ears", "body"] {
            assert!(errors.iter().any(|error| error.starts_with(part)));
        }
    }

    #[test]
    fn lamp_requires_the_ring_in_addition_to_its_voice_owner() {
        let dir = std::env::temp_dir().join(format!("cts-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let bus = Bus::new(&dir).unwrap();
        let robot = sample("[light]");
        assert!(snapshot(&bus, &robot, &[]).is_err());
        let mut health = bus
            .publisher_declared(Health::TOPIC, &Health::declaration(), "health")
            .unwrap();
        health.publish_json(1, &reports(&["voice"])).unwrap();
        assert_eq!(
            snapshot(&bus, &robot, &[]).unwrap(),
            ["light has no fresh light/state"]
        );
        let mut ring = bus
            .publisher_declared(Light::TOPICS[1], &Light::declaration(), "ring")
            .unwrap();
        ring.publish_json(2, &Light::new(true, "warm", 3).unwrap())
            .unwrap();
        assert!(snapshot(&bus, &robot, &[]).unwrap().is_empty());
        assert!(bus.latest(pai_msgs::SelfTest::TOPIC).unwrap().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
