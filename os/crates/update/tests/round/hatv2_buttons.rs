//! #9865: the HAT v2 kit's reset stand-in, `lamp-hatv2-reset`, moved aside
//! by a round whose Controls reads BT_3 itself, and put back and started
//! again with a build put back.
use super::*;

const STAND_IN: &str = "etc/systemd/system/lamp-hatv2-reset.service";
const KIT_UNIT: &str = include_str!("../fixtures/lamp-hatv2-reset.service");
const PINS: &str = "etc/lampOS/controls/controls-pins.json";

/// A HAT v2 lamp's own pins, with HAT v2's buttons as an update gives them
/// (`with_buttons`) or without. No head pads: the test lamp's voice reads
/// none (head_touch.rs has a v2 lamp with them).
fn v2_pins(with_buttons: bool) -> String {
    let mut pins = serde_json::json!({
        "chip": "/dev/gpiochip0",
        "buttons": [],
        "head_pads": [],
        "every_ms": 5,
        "privacy": {"chip": "/dev/gpiochip1", "line": 9, "active_low": false, "pull": "up"}
    });
    if with_buttons {
        pins["button_chip"] = pai_update::hatv2_buttons::button_chip();
    }
    format!("{}\n", serde_json::to_string_pretty(&pins).unwrap())
}

/// lamp-4ace with the kit's stand-in and `pins`, which its Controls reads
/// (`--pins`, as every lamp's does), offered build 2 with a new Controls;
/// `voice` is build 2's voice.
fn v2_lamp(pins: &str, stand_in: &str, voice: &str) -> Lamp {
    let mut lamp = Lamp::new();
    for (path, text) in [(PINS, pins), (STAND_IN, stand_in)] {
        let at = lamp.root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    reads_pins(&lamp);
    lamp.publish(
        2,
        &[
            ("lamp-voice", voice),
            ("lamp-turn-end", "turn-end 1"),
            ("lamp-body", "body 1"),
            ("lamp-controls", "controls 2"),
        ],
        &[],
    );
    lamp
}

/// The lamp's Controls unit given `--pins` (the test lamp's names none).
fn reads_pins(lamp: &Lamp) {
    let unit = lamp.root.join("etc/systemd/system/lamp-controls.service");
    let text = fs::read_to_string(&unit).unwrap();
    let exec = text
        .lines()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    fs::write(&unit, text.replace(exec, &format!("{exec} --pins /{PINS}"))).unwrap();
}

/// The stand-in holds BT_3's line: a round whose Controls is left pins
/// naming BT_3 stops it and moves its unit aside into the records'
/// `aside/` folder, never deleted, before the build's Controls starts.
#[test]
fn a_round_whose_controls_reads_bt3_moves_the_kits_stand_in_aside() {
    let mut lamp = v2_lamp(&v2_pins(true), KIT_UNIT, "voice 2");
    assert_eq!(lamp.round(), Outcome::Switched(2), "{:?}", lamp.said);
    assert!(!lamp.root.join(STAND_IN).exists());
    assert_eq!(
        fs::read_to_string(lamp.records().join("aside/lamp-hatv2-reset.service")).unwrap(),
        KIT_UNIT
    );
    let calls = lamp.calls();
    let stopped = calls
        .iter()
        .position(|call| call == "stop lamp-hatv2-reset.service")
        .unwrap_or_else(|| panic!("{calls:?}"));
    let controls = calls
        .iter()
        .position(|call| call == "restart lamp-controls.service")
        .unwrap_or_else(|| panic!("{calls:?}"));
    assert!(stopped < controls, "{calls:?}");
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("is moved aside to") && line.contains("reading BT_3")),
        "{:?}",
        lamp.said
    );
}

/// A build put back puts the stand-in back where it was, with its text,
/// and starts it again: the old Controls doesn't read BT_3.
#[test]
fn a_build_put_back_puts_the_stand_in_back_and_starts_it() {
    let mut lamp = v2_lamp(&v2_pins(true), KIT_UNIT, "voice 2, which crashes");
    let outcome = lamp.round();
    assert!(matches!(outcome, Outcome::RolledBack { .. }), "{outcome:?}");
    assert_eq!(
        fs::read_to_string(lamp.root.join(STAND_IN)).unwrap(),
        KIT_UNIT
    );
    let calls = lamp.calls();
    assert!(
        calls
            .iter()
            .any(|call| call == "stop lamp-hatv2-reset.service"),
        "{calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|call| call == "start lamp-hatv2-reset.service"),
        "{calls:?}"
    );
    assert!(
        lamp.records()
            .join("aside/lamp-hatv2-reset.service")
            .exists()
    );
    assert!(
        lamp.said
            .iter()
            .any(|line| line == "lamp-hatv2-reset.service is started again (#9865)"),
        "{:?}",
        lamp.said
    );
}

/// Pins that leave BT_3 to the stand-in (none given yet), and a unit at
/// its path that is not the kit's own, are left running where they are: a
/// lamp never ends with neither reading its reset.
#[test]
fn the_stand_in_stays_while_controls_does_not_read_bt3_or_when_it_is_not_the_kits() {
    for (pins, unit) in [
        (v2_pins(false), KIT_UNIT.to_owned()),
        (
            v2_pins(true),
            KIT_UNIT.replace("lamp-hatv2-reset.py", "my-reset.py"),
        ),
    ] {
        let mut lamp = v2_lamp(&pins, &unit, "voice 2");
        assert_eq!(lamp.round(), Outcome::Switched(2), "{:?}", lamp.said);
        assert_eq!(fs::read_to_string(lamp.root.join(STAND_IN)).unwrap(), unit);
        assert!(
            !lamp
                .calls()
                .iter()
                .any(|call| call.ends_with("lamp-hatv2-reset.service")),
            "{:?}",
            lamp.calls()
        );
        assert!(
            !lamp
                .records()
                .join("aside/lamp-hatv2-reset.service")
                .exists()
        );
    }
}

/// A v1 lamp (its slide active-low, no kit drop-in) keeps its pins and
/// gains no button_chip, whatever unit sits at the stand-in's path; and
/// pins with a button_chip already keep theirs as they are.
#[test]
fn a_v1_lamp_and_pins_with_button_chip_already_are_left() {
    let v1 = v2_pins(false).replace("\"active_low\": false", "\"active_low\": true");
    let mut lamp = v2_lamp(&v1, KIT_UNIT, "voice 2");
    assert_eq!(lamp.round(), Outcome::Switched(2), "{:?}", lamp.said);
    assert_eq!(lamp.read(&format!("/{PINS}")), v1);
    assert!(lamp.root.join(STAND_IN).exists());
    let own = v2_pins(true).replace("\"line\": 12", "\"line\": 13");
    let mut lamp = v2_lamp(&own, KIT_UNIT, "voice 2");
    assert_eq!(lamp.round(), Outcome::Switched(2), "{:?}", lamp.said);
    assert_eq!(lamp.read(&format!("/{PINS}")), own);
}

/// #9865, Reviewer-lead's P2-1 on #11361, with the old names: a v2 lamp's
/// own pins have no button_chip on the lamp, and a build carrying the pins
/// (settings on) and the same Controls is what gives it them. Controls is
/// in the switch only as the reader of those pins, and the stand-in is
/// moved on the merged text this round plans, never the file as it is.
#[test]
fn a_v2_lamps_own_pins_given_button_chip_by_the_round_move_the_stand_in_aside() {
    let (mut lamp, _) = lamp_with_settings();
    let own = v2_pins(false);
    for (path, text) in [(PINS, own.as_str()), (STAND_IN, KIT_UNIT)] {
        let at = lamp.root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    reads_pins(&lamp);
    let product = v2_pins(false)
        .replace(
            "\"buttons\": []",
            "\"buttons\": [{\"name\": \"primary\", \"line\": 99}]",
        )
        .replace("\"active_low\": false", "\"active_low\": true");
    publish_settings(
        &mut lamp,
        2,
        vec![Setting::new(&format!("/{PINS}"), &product)],
    );
    assert_eq!(lamp.round(), Outcome::Switched(2), "{:?}", lamp.said);
    let calls = lamp.calls();
    let at = |name: &str| {
        calls
            .iter()
            .position(|call| call == name)
            .unwrap_or_else(|| panic!("{name}: {calls:?}"))
    };
    assert!(
        at("stop lamp-hatv2-reset.service") < at("restart lamp-controls.service"),
        "{calls:?}"
    );
    assert!(!lamp.root.join(STAND_IN).exists());
    assert_eq!(
        fs::read_to_string(lamp.records().join("aside/lamp-hatv2-reset.service")).unwrap(),
        KIT_UNIT
    );
    assert!(
        pai_update::hatv2_buttons::reads_bt3(&lamp.read(&format!("/{PINS}"))),
        "{}",
        lamp.read(&format!("/{PINS}"))
    );
}
