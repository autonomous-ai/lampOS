use super::*;
use std::{collections::BTreeMap, fs, path::Path};

/// `deploy/product/`, as the publisher reads it.
fn product() -> BTreeMap<String, String> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    fs::read_dir(folder)
        .unwrap()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().unwrap().is_file())
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, fs::read_to_string(entry.path()).unwrap_or_default())
        })
        .collect()
}

fn linked(part: &str) -> Option<(String, String)> {
    Some((format!("/opt/lampOS/{part}/"), format!("lamp-{part}")))
}

#[test]
fn names_of_a_parts_other_units_are_known_and_nothing_else_is() {
    assert_eq!(kind("lamp-setup-wifi@.service"), Some(Kind::Template));
    assert_eq!(kind("lamp-setup-wifi.socket"), Some(Kind::Socket));
    assert_eq!(kind("lamp-records.timer"), Some(Kind::Timer));
    for name in [
        "lamp-voice.service",
        "lampos.target",
        "lampos-parts.slice",
        "lampos-setup-done.path",
        "lamp-x@1.service",
        "lamp-@.service",
        "lamp-X.socket",
        "../lamp-x.timer",
        "lamp-x.timer.d",
    ] {
        assert_eq!(kind(name), None, "{name}");
    }
}

#[test]
fn each_shipped_template_socket_and_timer_belongs_to_its_part_or_none() {
    let product = product();
    let found: BTreeMap<&str, Option<(String, String)>> = product
        .iter()
        .filter(|(name, _)| kind(name).is_some())
        .map(|(name, text)| {
            let part = part(name, text, |unit| product.get(unit).map(String::as_str));
            (name.as_str(), part)
        })
        .collect();
    let current = |part: &str| Some((format!("/opt/pai/{part}/"), format!("pai-{part}")));
    let expected = BTreeMap::from([
        // The Store apps' templates (#7956): named `pai-<x>`, so a round carries them with the apps-manage part.
        ("pai-app-net@.service", current("apps-manage")),
        ("pai-app@.service", current("apps-manage")),
        ("pai-apps-manage.socket", current("apps-manage")),
        ("pai-apps-manage@.service", current("apps-manage")),
        ("pai-eyes-camera.socket", current("eyes")),
        ("pai-eyes-camera@.service", current("eyes")),
        ("pai-keeper-restart.socket", None),
        ("pai-keeper-restart@.service", None),
        ("pai-records.timer", current("records")),
        ("pai-selftest.timer", current("selftest")),
        ("pai-setup-change.socket", current("setup")),
        ("pai-setup-change@.service", current("setup")),
        ("pai-setup-keys.socket", current("setup")),
        ("pai-setup-keys@.service", current("setup")),
        ("pai-setup-wifi.socket", current("setup")),
        ("pai-setup-wifi@.service", current("setup")),
        ("pai-skills-manage.socket", current("skills")),
        ("pai-skills-manage@.service", current("skills")),
        ("lamp-update-back.timer", None),
    ]);
    assert_eq!(found, expected);
}

#[test]
fn what_a_socket_or_timer_starts_is_its_named_unit_else_its_own_name() {
    assert_eq!(
        starts("lamp-a.socket", "[Socket]\nAccept=yes\n").as_deref(),
        Some("lamp-a@.service")
    );
    assert_eq!(
        starts("lamp-a.socket", "[Socket]\nAccept=no\n").as_deref(),
        Some("lamp-a.service")
    );
    assert_eq!(
        starts("lamp-a.socket", "[Socket]\nService=lamp-b.service\n").as_deref(),
        Some("lamp-b.service")
    );
    assert_eq!(
        starts("lamp-a.timer", "[Timer]\nOnCalendar=hourly\n").as_deref(),
        Some("lamp-a.service")
    );
    assert_eq!(
        starts(
            "lamp-a.timer",
            "[Timer]\nUnit=lamp-b.service\nUnit=lamp-c.service\n"
        )
        .as_deref(),
        Some("lamp-c.service")
    );
    // As systemd reads it, with spaces around `=`.
    assert_eq!(
        starts("lamp-a.timer", "[Timer]\nUnit = lamp-b.service\n").as_deref(),
        Some("lamp-b.service")
    );
    assert_eq!(
        starts("lamp-a.socket", "[Socket]\nAccept = yes\n").as_deref(),
        Some("lamp-a@.service")
    );
    // A boolean in any case; a key only of the unit's own section.
    assert_eq!(
        starts("lamp-a.socket", "[Socket]\nAccept=Yes\n").as_deref(),
        Some("lamp-a@.service")
    );
    assert_eq!(
        starts(
            "lamp-a.timer",
            "[Install]\nUnit=lamp-b.service\n[Timer]\nOnCalendar=hourly\n"
        )
        .as_deref(),
        Some("lamp-a.service")
    );
    assert_eq!(
        starts("lamp-a.socket", "[Socket]\n#Accept=yes\n").as_deref(),
        Some("lamp-a.service")
    );
    // Something that is not a part's unit is not followed.
    assert_eq!(
        starts("lamp-a.timer", "[Timer]\nUnit=lampos.target\n"),
        None
    );
    assert_eq!(starts("lamp-a.timer", "[Timer]\nUnit=\n"), None);
    assert_eq!(starts("lamp-a@.service", "[Service]\n"), None);
}

#[test]
fn a_socket_or_timer_whose_unit_is_not_there_or_not_linked_has_no_part() {
    let pinned = "[Service]\nExecStart=/opt/lampOS/a/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/lamp-a\n";
    assert_eq!(part("lamp-a.timer", "[Timer]\n", |_| None), None);
    assert_eq!(part("lamp-a.timer", "[Timer]\n", |_| Some(pinned)), None);
    assert_eq!(
        part("lamp-a.timer", "[Timer]\n", |_| Some(
            "[Service]\nExecStart=/opt/lampOS/a/current/lamp-a run\n"
        )),
        linked("a")
    );
}

#[test]
fn a_socket_belongs_to_a_part_only_through_a_template_and_a_timer_only_through_a_service() {
    let linked_text = "[Service]\nExecStart=/opt/lampOS/a/current/lamp-a run\n";
    // One listener handed to a running service: never restarted by a round.
    assert_eq!(
        part("lamp-a.socket", "[Socket]\n", |_| Some(linked_text)),
        None
    );
    assert_eq!(
        part("lamp-a.socket", "[Socket]\nAccept=yes\n", |name| (name
            == "lamp-a@.service")
            .then_some(linked_text)),
        linked("a")
    );
    assert_eq!(
        part("lamp-a.timer", "[Timer]\nUnit=lamp-a@.service\n", |_| Some(
            linked_text
        )),
        None
    );
}
