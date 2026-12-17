//! HAT v2's buttons (#9865): BT_2, the primary button, on `/dev/gpiochip1`
//! line 12, and BT_3, the reset, on line 5, both pulled up and LOW when
//! pressed. Controls reads them from its pins file's `button_chip` (#11342),
//! which the factory kit never wrote: an update gives it to a HAT v2 lamp's
//! own pins ([`give`]), and the round moves the kit's stand-in for the
//! reset, `lamp-hatv2-reset`, aside once the Controls it starts reads BT_3
//! itself: its executable reads `button_chip` ([`reads_button_chip`]) and
//! its pins name BT_3 ([`reads_bt3`]). The stand-in holds BT_3's line, so
//! Controls' request would fail beside it. A later round to a Controls that
//! cannot read `button_chip` writes the stand-in back and starts it again.
//!
//! A lamp is HAT v2 when its pins name v2's slide section exactly (lampOS's
//! own v2 way, since #9964), or when the kit's dev drop-in is on it
//! ([`kit_dev_drop_in`]): that drop-in copies the kit's pins
//! ([`KIT_PINS`]) over Controls' before each start, so those gain the
//! section too, or the next start would undo it.
use serde_json::{Map, Value, json};
use std::{fs, path::Path};

/// The kit's reset stand-in: held 5 s and let go, a factory reset, until
/// lampOS reads BT_3. Installed by `hatv2-setup.sh`, enabled in
/// `multi-user.target`.
pub const STAND_IN: &str = "lamp-hatv2-reset.service";
/// Where the kit puts it.
pub const STAND_IN_PATH: &str = "/etc/systemd/system/lamp-hatv2-reset.service";
/// The kit's pins, which its dev drop-in copies over Controls' before each
/// start (`head_touch::hatv2_dev_privacy`).
pub const KIT_PINS: &str = "/etc/lampOS/controls/controls-pins-hatv2.json";
/// Where the kit's dev drop-in is, for the old units and the renamed.
const KIT_DROP_INS: [&str; 2] = [
    "etc/systemd/system/lamp-controls.service.d/zz-hatv2-dev.conf",
    "etc/systemd/system/pai-controls.service.d/zz-hatv2-dev.conf",
];

/// The stand-in's command, as the kit's unit runs it.
const STAND_IN_COMMAND: &str = "ExecStart=/usr/bin/python3 /usr/local/libexec/lamp-hatv2-reset.py";

/// The slide as HAT v2's pins name it, and no other board's: v1's slide on
/// the same line is active-low (`docs/privacy-switch.md`, #9865).
fn v2_privacy() -> Value {
    json!({"chip": "/dev/gpiochip1", "line": 9, "active_low": false, "pull": "up"})
}

/// The section an update gives a HAT v2 lamp's own pins.
pub fn button_chip() -> Value {
    json!({
        "chip": "/dev/gpiochip1",
        "buttons": [{"name": "primary", "line": 12, "active_low": true, "pull": "up"}],
        "reset": {"name": "reset", "line": 5, "active_low": true, "pull": "up"}
    })
}

/// Whether `pins`, a lamp's own pins object, are a HAT v2 lamp's with no
/// button yet: v2's slide section, exactly, or `v2` (the kit's dev drop-in
/// is on the lamp); no `button_chip`, no `reset`, no button; and its hand
/// inputs on another chip than the buttons'. Never a v1 lamp's, whose slide
/// is active-low (and whose PL12 is held low and PL5 floats).
pub fn wants_buttons(pins: &Map<String, Value>, v2: bool) -> bool {
    (v2 || pins.get("privacy") == Some(&v2_privacy()))
        && !pins.contains_key("button_chip")
        && !pins.contains_key("reset")
        && pins
            .get("buttons")
            .is_none_or(|buttons| buttons.as_array().is_some_and(Vec::is_empty))
        && pins
            .get("chip")
            .and_then(Value::as_str)
            .is_some_and(|chip| chip != "/dev/gpiochip1")
}

/// [`button_chip`] given to `pins` when [`wants_buttons`]: whether it was.
pub fn give(pins: &mut Map<String, Value>, v2: bool) -> bool {
    if !wants_buttons(pins, v2) {
        return false;
    }
    pins.insert("button_chip".into(), button_chip());
    true
}

/// The pins file `text` with [`button_chip`] given, written as install
/// writes a lamp's own object (pretty JSON, a newline at the end); `None`
/// when it is no JSON object or gains nothing.
pub fn given_text(text: &str, v2: bool) -> Option<String> {
    let Ok(Value::Object(mut pins)) = serde_json::from_str::<Value>(text) else {
        return None;
    };
    if !give(&mut pins, v2) {
        return None;
    }
    let mut text = serde_json::to_string_pretty(&Value::Object(pins)).ok()?;
    text.push('\n');
    Some(text)
}

/// Whether the kit's dev drop-in is on the lamp under `root`: its `[Unit]`
/// and its two copies, as `hatv2-setup.sh` wrote them. Only the kit writes
/// it, and only on a HAT v2 lamp.
pub fn kit_dev_drop_in(root: &Path) -> bool {
    KIT_DROP_INS.iter().any(|path| {
        fs::read_to_string(root.join(path))
            .is_ok_and(|text| crate::head_touch::hatv2_dev_copies(&text))
    })
}

/// Whether Controls may be given BT_3 on the lamp under `root`: no unit at
/// [`STAND_IN_PATH`], or the kit's own, which a round moves aside. A unit
/// of a person's there keeps BT_3, and Controls is not given it: its
/// request would fail beside it.
pub fn stand_in_allows(root: &Path) -> bool {
    match fs::read_to_string(root.join(STAND_IN_PATH.trim_start_matches('/'))) {
        Ok(text) => is_stand_in(&text),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Whether the pins file `text` has Controls read BT_3 as its reset: a
/// `button_chip` whose `reset` is chip 1 line 5. A file that isn't JSON
/// reads it not.
pub fn reads_bt3(text: &str) -> bool {
    let Ok(pins) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let section = &pins["button_chip"];
    section["chip"] == "/dev/gpiochip1" && section["reset"]["line"] == 5
}

/// The field Controls' pins reader knows since #11342, named in its
/// executable's own bytes: serde's derive keeps each field's name there
/// (its duplicate-field error and the field list), and no Controls before
/// #11342 has the word anywhere, its sources nor what they link.
const BUTTON_CHIP_FIELD: &[u8] = b"button_chip";

/// Whether the Controls executable at `path` reads `button_chip`, so BT_3
/// as its reset when its pins name it (#11342): the field's name is in its
/// bytes ([`BUTTON_CHIP_FIELD`]). A build before #11342 (stable 21233 among
/// them) reads past the section, and BT_3 stays unread unless the kit's
/// stand-in holds it. An executable that cannot be read reads it not.
pub fn reads_button_chip(path: &Path) -> bool {
    fs::read(path).is_ok_and(|bytes| {
        bytes
            .windows(BUTTON_CHIP_FIELD.len())
            .any(|window| window == BUTTON_CHIP_FIELD)
    })
}

/// Whether `text` is the kit's stand-in unit: its own command, word for
/// word. Any other unit at its path is a person's, and is left.
pub fn is_stand_in(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .any(|line| line == STAND_IN_COMMAND)
        && text
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with("ExecStart="))
            .count()
            == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v2_pins() -> Map<String, Value> {
        json!({
            "chip": "/dev/gpiochip0",
            "buttons": [],
            "head_pads": [{"name": "head-4", "line": 98, "active_low": true, "pull": "up"}],
            "every_ms": 5,
            "privacy": v2_privacy()
        })
        .as_object()
        .unwrap()
        .clone()
    }

    #[test]
    fn a_hat_v2_lamps_own_pins_gain_its_buttons_once() {
        let mut pins = v2_pins();
        assert!(give(&mut pins, false));
        assert_eq!(pins["button_chip"], button_chip());
        assert!(reads_bt3(&Value::Object(pins.clone()).to_string()));
        // Once is all.
        assert!(!give(&mut pins, false));
    }

    #[test]
    fn v1_pins_and_pins_with_any_button_are_left() {
        let mut v1 = v2_pins();
        v1["privacy"]["active_low"] = json!(true);
        let mut button = v2_pins();
        button["buttons"] =
            json!([{"name": "primary", "line": 99, "active_low": true, "pull": "up"}]);
        let mut reset = v2_pins();
        reset.insert(
            "reset".into(),
            json!({"name": "reset", "line": 100, "active_low": true, "pull": "up"}),
        );
        let mut chip_one = v2_pins();
        chip_one["chip"] = json!("/dev/gpiochip1");
        let mut no_slide = v2_pins();
        no_slide.remove("privacy");
        for (why, mut pins) in [
            ("v1", v1),
            ("button", button),
            ("reset", reset),
            ("chip one", chip_one),
            ("no slide", no_slide),
        ] {
            let before = pins.clone();
            assert!(!give(&mut pins, false), "{why}");
            assert_eq!(pins, before, "{why}");
        }
    }

    /// The kit's dev drop-in says HAT v2 where its pins' slide is the kit's
    /// active-low copy; nothing else does.
    #[test]
    fn the_kits_pins_gain_the_buttons_only_with_its_drop_in() {
        let mut kit = v2_pins();
        kit["privacy"]["active_low"] = json!(true);
        let text = Value::Object(kit).to_string();
        assert!(given_text(&text, false).is_none());
        let given = given_text(&text, true).unwrap();
        assert!(reads_bt3(&given));
        assert!(given.ends_with("}\n"));
        assert!(given_text(&given, true).is_none());
        assert!(given_text("[1]", true).is_none());
    }

    #[test]
    fn bt3_is_read_only_from_button_chips_reset_on_chip_one_line_five() {
        let mut pins = v2_pins();
        assert!(!reads_bt3(&Value::Object(pins.clone()).to_string()));
        give(&mut pins, false);
        let mut other = pins.clone();
        other["button_chip"]["reset"]["line"] = json!(6);
        assert!(!reads_bt3(&Value::Object(other).to_string()));
        assert!(!reads_bt3("not json"));
    }

    #[test]
    fn only_the_kits_stand_in_is_known() {
        let kit = include_str!("../tests/fixtures/lamp-hatv2-reset.service");
        assert!(is_stand_in(kit));
        assert!(!is_stand_in(
            &kit.replace("lamp-hatv2-reset.py", "other.py")
        ));
        assert!(!is_stand_in(&format!("{kit}ExecStart=/bin/true\n")));
    }

    /// #11361's later-round P2: a Controls whose executable names the field
    /// reads BT_3; one without it (any before #11342), or none, reads it not.
    #[test]
    fn a_controls_reads_button_chip_only_when_its_executable_names_the_field() {
        let folder = tempfile::tempdir().unwrap();
        let newer = folder.path().join("pai-controls");
        let older = folder.path().join("lamp-controls");
        fs::write(&newer, b"\x7fELF..duplicate field `button_chip`..").unwrap();
        fs::write(&older, b"\x7fELF..duplicate field `buttons`..button_chi").unwrap();
        assert!(reads_button_chip(&newer));
        assert!(!reads_button_chip(&older));
        assert!(!reads_button_chip(&folder.path().join("missing")));
    }
}
