//! #9865: the HAT v2 kit's reset stand-in, `lamp-hatv2-reset`, moved aside
//! by a round whose Controls reads BT_3 itself, put back and started again
//! with a build put back, and written back by a later round whose Controls
//! cannot read `button_chip`.
use super::*;

const STAND_IN: &str = "etc/systemd/system/lamp-hatv2-reset.service";
const STAND_IN_UNIT: &str = "lamp-hatv2-reset.service";
/// A Controls from #11342 on: its executable names `button_chip`.
const READS_BUTTON_CHIP: &str = "controls 2, which reads button_chip";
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

/// lamp-4ace with the kit's stand-in, running, and `pins`, which its
/// Controls reads (`--pins`, as every lamp's does), offered build 2 with a
/// new Controls that reads `button_chip`; `voice` is build 2's voice.
fn v2_lamp(pins: &str, stand_in: &str, voice: &str) -> Lamp {
    v2_lamp_with(pins, stand_in, voice, READS_BUTTON_CHIP)
}

/// [`v2_lamp`] with build 2's Controls `controls`.
fn v2_lamp_with(pins: &str, stand_in: &str, voice: &str, controls: &str) -> Lamp {
    let mut lamp = Lamp::new();
    for (path, text) in [(PINS, pins), (STAND_IN, stand_in)] {
        let at = lamp.root.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    reads_pins(&lamp);
    running(&mut lamp, STAND_IN_UNIT);
    lamp.publish(
        2,
        &[
            ("lamp-voice", voice),
            ("lamp-turn-end", "turn-end 1"),
            ("lamp-body", "body 1"),
            ("lamp-controls", controls),
        ],
        &[],
    );
    lamp
}

/// `unit` running, as systemd would say, with no call recorded.
fn running(lamp: &mut Lamp, unit: &str) {
    lamp.systemd.units.insert(
        unit.to_owned(),
        Running {
            active: "active".into(),
            sub: "running".into(),
            pid: 4242,
            ..Running::default()
        },
    );
}

/// What reads BT_3, the reset, on the lamp as the fixture leaves it: the
/// kit's stand-in, at its path and running; and Controls, running an
/// executable that reads `button_chip`, on pins that name BT_3.
fn bt3_readers(lamp: &Lamp) -> Vec<&'static str> {
    let active = |unit: &str| {
        lamp.systemd
            .units
            .get(unit)
            .is_some_and(|running| running.active == "active")
    };
    let mut readers = Vec::new();
    if lamp.root.join(STAND_IN).exists() && active(STAND_IN_UNIT) {
        readers.push("the stand-in");
    }
    let unit = lamp.read("/etc/systemd/system/lamp-controls.service");
    let program = unit::program(&unit)
        .or_else(|| unit::linked_program(&unit, &lamp.root))
        .unwrap();
    let binary = lamp
        .root
        .join(program.folder().trim_start_matches('/'))
        .join(&program.binary);
    if active("lamp-controls.service")
        && pai_update::hatv2_buttons::reads_button_chip(&binary)
        && pai_update::hatv2_buttons::reads_bt3(&lamp.read(&format!("/{PINS}")))
    {
        readers.push("Controls");
    }
    readers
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
    for (pins, unit, controls) in [
        (v2_pins(false), KIT_UNIT.to_owned(), READS_BUTTON_CHIP),
        (
            v2_pins(true),
            KIT_UNIT.replace("lamp-hatv2-reset.py", "my-reset.py"),
            READS_BUTTON_CHIP,
        ),
        // Pins naming BT_3, and a Controls before #11342, which reads past
        // them (#11361's later-round P2).
        (v2_pins(true), KIT_UNIT.to_owned(), "controls 2"),
    ] {
        let mut lamp = v2_lamp_with(&pins, &unit, "voice 2", controls);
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
        // A person's unit there is not the round's to judge: only the kit's.
        if unit == KIT_UNIT {
            assert_eq!(bt3_readers(&lamp), ["the stand-in"], "{controls}");
        }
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
/// (settings on) and a Controls that reads them is what gives it them. The
/// stand-in is moved on the merged text this round plans, never the file
/// as it is.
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
    publish_settings_with_controls(
        &mut lamp,
        2,
        vec![Setting::new(&format!("/{PINS}"), &product)],
        READS_BUTTON_CHIP,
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

/// The calls of the round just run, then forgotten.
fn round_calls(lamp: &Lamp) -> Vec<String> {
    std::mem::take(&mut *lamp.calls.borrow_mut())
}

/// Where `name` is in `calls`.
fn at(calls: &[String], name: &str) -> usize {
    calls
        .iter()
        .position(|call| call == name)
        .unwrap_or_else(|| panic!("{name}: {calls:?}"))
}

/// Build 3, with build 1's Controls (before #11342) or a newer one; the
/// other parts as build 2's, but `voice`.
fn publish_third(lamp: &mut Lamp, voice: &str, controls: &str) {
    lamp.publish(
        3,
        &[
            ("lamp-voice", voice),
            ("lamp-turn-end", "turn-end 1"),
            ("lamp-body", "body 1"),
            ("lamp-controls", controls),
        ],
        &[],
    );
}

/// #11361's later-round P2 (the Reviewer-lead and Reviewer 3): two rounds
/// that each switch. Build 2's Controls reads `button_chip`, so the
/// stand-in is moved aside; build 3 (a promote put back, or stable 21233
/// again) carries build 1's Controls, which reads past the section. The
/// stand-in is written back from `aside/` and started once that Controls
/// is restarted: one reader of BT_3 after each switch, never none and
/// never two. A build 3 whose Controls reads `button_chip` too leaves it
/// aside.
#[test]
fn a_later_round_to_a_controls_without_button_chip_writes_the_stand_in_back() {
    for controls in ["controls 1", "controls 3, which reads button_chip"] {
        let mut lamp = v2_lamp(&v2_pins(true), KIT_UNIT, "voice 2");
        assert_eq!(bt3_readers(&lamp), ["the stand-in"]);
        assert_eq!(lamp.round(), Outcome::Switched(2), "{:?}", lamp.said);
        assert!(!lamp.root.join(STAND_IN).exists());
        assert_eq!(bt3_readers(&lamp), ["Controls"], "{:?}", lamp.said);
        round_calls(&lamp);
        lamp.said.clear();
        publish_third(&mut lamp, "voice 2", controls);
        assert_eq!(lamp.round(), Outcome::Switched(3), "{:?}", lamp.said);
        let calls = round_calls(&lamp);
        assert_eq!(
            fs::read_to_string(lamp.records().join("aside/lamp-hatv2-reset.service")).unwrap(),
            KIT_UNIT
        );
        if controls != "controls 1" {
            assert!(!lamp.root.join(STAND_IN).exists());
            assert!(
                !calls.iter().any(|call| call.ends_with(STAND_IN_UNIT)),
                "{calls:?}"
            );
            assert_eq!(bt3_readers(&lamp), ["Controls"]);
            continue;
        }
        assert_eq!(
            fs::read_to_string(lamp.root.join(STAND_IN)).unwrap(),
            KIT_UNIT
        );
        let start = at(&calls, "start lamp-hatv2-reset.service");
        assert!(
            at(&calls, "restart lamp-controls.service") < start,
            "{calls:?}"
        );
        assert!(at(&calls, "reset-failed lamp-hatv2-reset.service") < start);
        assert_eq!(bt3_readers(&lamp), ["the stand-in"], "{:?}", lamp.said);
        assert!(
            lamp.said.iter().any(|line| line
                .starts_with("/etc/systemd/system/lamp-hatv2-reset.service is put back from ")
                && line.contains("doesn't read button_chip")),
            "{:?}",
            lamp.said
        );
    }
}

/// The same later round put back (its voice crashes): the stand-in it
/// wrote back is stopped and taken away again before build 2's Controls,
/// which reads BT_3, is restarted. Its copy stays in `aside/`; one reader.
#[test]
fn a_later_round_put_back_takes_the_stand_in_away_again() {
    let mut lamp = v2_lamp(&v2_pins(true), KIT_UNIT, "voice 2");
    assert_eq!(lamp.round(), Outcome::Switched(2), "{:?}", lamp.said);
    round_calls(&lamp);
    publish_third(&mut lamp, "voice 3, which crashes", "controls 1");
    let outcome = lamp.round();
    assert!(matches!(outcome, Outcome::RolledBack { .. }), "{outcome:?}");
    let calls = round_calls(&lamp);
    let started = at(&calls, "start lamp-hatv2-reset.service");
    let stopped = at(&calls, "stop lamp-hatv2-reset.service");
    assert!(started < stopped, "{calls:?}");
    let restarted = calls
        .iter()
        .rposition(|call| call == "restart lamp-controls.service")
        .unwrap();
    assert!(stopped < restarted, "{calls:?}");
    assert!(!lamp.root.join(STAND_IN).exists());
    assert_eq!(
        fs::read_to_string(lamp.records().join("aside/lamp-hatv2-reset.service")).unwrap(),
        KIT_UNIT
    );
    assert_eq!(bt3_readers(&lamp), ["Controls"], "{:?}", lamp.said);
    assert!(
        lamp.said.iter().any(|line| line
            .starts_with("/etc/systemd/system/lamp-hatv2-reset.service is taken away again")),
        "{:?}",
        lamp.said
    );
}
