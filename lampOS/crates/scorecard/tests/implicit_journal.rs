use lamp_scorecard::{
    implicit::MAX_MARKERS,
    journal::{Reducer, Reduction, Window},
    measurements,
    schedule::Day,
};
use serde_json::{Value, json};

const START: u64 = 1_795_910_400_000_000;
const CALL: &str = "lamp-voice second: request 8: its answer is played: lamp-name heard \"Hey Lamp\" at its start, or a tap or a computer's turn called it";
const WINDOW: &str = "lamp-voice second: request 8: its answer is played: begun within 20 s of the end of the lamp's last words (LAMP_SIMPLE_CALL)";
const CUT: &str = "lamp-voice second: request 8: it began over the lamp's answer, and the model is told so (NOTE)";
const SLIDE: &str =
    "lamp-controls: privacy slide closed, at_us 130000000, change 1, open for 30000 ms";

fn window() -> Window {
    Window {
        start_us: START,
        end_us: START + 86_400_000_000,
    }
}
fn row(unit: &str, message: &str, cursor: impl ToString, at: u64) -> Value {
    json!({ "MESSAGE": message, "__REALTIME_TIMESTAMP": at.to_string(),
        "__MONOTONIC_TIMESTAMP": (at - START + 1_000_000).to_string(),
        "_SYSTEMD_UNIT":format!("{unit}.service"), "SYSLOG_IDENTIFIER":"unrelated",
        "_BOOT_ID":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "_SYSTEMD_INVOCATION_ID":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "_PID":"987654321", "__CURSOR":cursor.to_string(),
        "privateWords":"SYNTHETIC_PRIVATE_CANARY" })
}
fn reduce(rows: &[Value], enabled: bool) -> Reduction {
    let mut reducer = Reducer::with_implicit(window(), enabled).unwrap();
    for row in rows {
        let text = format!("{row}\n");
        for chunk in text.as_bytes().chunks(7) {
            reducer.feed(chunk).unwrap();
        }
    }
    reducer.finish().unwrap()
}
fn counts(reduced: &Reduction) -> ([u64; 6], [u64; 6]) {
    let counts = reduced.implicit.as_ref().unwrap().counts();
    (counts.map(|c| c.events), counts.map(|c| c.unknown))
}

#[test]
fn source_pinned_journal_grammars_keep_unknowns_and_exclude_lookalikes() {
    let fixtures: Value =
        serde_json::from_str(include_str!("fixtures/implicit-journal.json")).unwrap();
    assert_eq!(
        fixtures["sourcePin"],
        "88fde7147bba6cd96628adeb3a113cca65bb9efb"
    );
    for case in fixtures["cases"].as_array().unwrap() {
        let input = row(
            case["unit"].as_str().unwrap(),
            case["message"].as_str().unwrap(),
            "cursor-one",
            START,
        );
        let actual = counts(&reduce(&[input], true));
        assert_eq!(json!(actual.0), case["events"], "{}", case["name"]);
        assert_eq!(json!(actual.1), case["unknown"], "{}", case["name"]);
    }
}

#[test]
fn transport_replays_are_removed_but_reused_request_numbers_are_not_people_ids() {
    let first = row("lamp-voice", CUT, "first-record", START);
    let mut second = first.clone();
    second["__CURSOR"] = json!("second-record");
    // Mute can reuse request 8 without changing the OS boot, invocation or PID.
    // These are two observed journal records, never two proven person cut-ins.
    let result = reduce(&[first.clone(), second, first], true);
    assert_eq!(counts(&result).0[0], 2);
    assert!(counts(&result).1.iter().all(|n| *n >= 1));
}

#[test]
fn twentieth_and_thirtieth_second_receipt_times_do_not_invent_event_joins() {
    for delta in [
        0, 19_999_999, 20_000_000, 20_000_001, 29_999_999, 30_000_000, 30_000_001,
    ] {
        let rows = [
            row("lamp-voice", CALL, "call", START),
            row(
                "lamp-voice",
                "lamp-voice second: request 8 first answer audio 200 ms after the words were heard",
                "audio",
                START,
            ),
            row(
                "lamp-voice",
                &CALL.replace("request 8", "request 9"),
                "next-call",
                START + delta,
            ),
            row("lamp-controls", SLIDE, "slide", START + delta),
        ];
        let (events, unknown) = counts(&reduce(&rows, true));
        assert_eq!((events[2], events[3]), (0, 0));
        assert_eq!((unknown[2], unknown[3]), (3, 2));
    }
}

#[test]
fn absent_invalid_or_oversized_record_identity_is_unknown_not_a_new_event() {
    for cursor in [
        Value::Null,
        json!([]),
        json!(["one", "two"]),
        json!(42),
        json!(""),
        json!("line\nbreak"),
        json!("x".repeat(513)),
    ] {
        let mut input = row("lamp-voice", CUT, "valid", START);
        input["__CURSOR"] = cursor;
        assert_eq!(counts(&reduce(&[input], true)).0[0], 0);
    }
    let mut absent = row("lamp-voice", CUT, "valid", START);
    absent.as_object_mut().unwrap().remove("__CURSOR");
    let (events, unknown) = counts(&reduce(&[absent], true));
    assert_eq!((events[0], unknown[0]), (0, 2));
}

#[test]
fn half_open_days_and_unit_ownership_bound_literal_markers() {
    let mut before = row("lamp-voice", WINDOW, "before", START);
    before["__REALTIME_TIMESTAMP"] = json!((START - 1).to_string());
    let end = window().end_us;
    let result = reduce(
        &[
            before,
            row("lamp-voice", WINDOW, "start", START),
            row("lamp-voice", WINDOW, "last", end - 1),
            row("lamp-voice", WINDOW, "end", end),
            row("lamp-cloud", WINDOW, "wrong-unit", end),
        ],
        true,
    );
    assert_eq!(counts(&result).0[5], 2);
    assert_eq!(
        counts(&reduce(&[row("lamp-cloud", WINDOW, "wrong", START)], true)).0,
        [0; 6]
    );
}

#[test]
fn marker_capacity_never_evicts_a_key_and_recounts_an_old_record() {
    let mut reducer = Reducer::with_implicit(window(), true).unwrap();
    for index in 0..MAX_MARKERS + 1 {
        reducer
            .feed(format!("{}\n", row("lamp-voice", CUT, index, START)).as_bytes())
            .unwrap();
    }
    reducer
        .feed(format!("{}\n", row("lamp-voice", CUT, 0, START)).as_bytes())
        .unwrap();
    let (events, unknown) = counts(&reducer.finish().unwrap());
    assert_eq!((events[0], unknown[0]), (MAX_MARKERS as u64, 2));
}

#[test]
fn unknown_fields_private_strings_and_numeric_overflow_cannot_be_saved_as_events() {
    let mut rows = vec![row("lamp-voice", WINDOW, "private-cursor-canary", START)];
    for message in [
        format!("{CUT}\nSYNTHETIC_PRIVATE_CANARY"),
        format!("{CUT} suffix"),
        CUT.replace("request 8", "request 18446744073709551616"),
    ] {
        rows.push(row("lamp-voice", &message, message.len(), START));
    }
    let reduced = reduce(&rows, true);
    assert_eq!(counts(&reduced).0[0], 0);
    let day = Day {
        date: "2026-11-29".into(),
        start_us: START,
        end_us: window().end_us,
    };
    let bundle = measurements::make("fixture-lamp", &day, day.end_us + 1_000_000, reduced).unwrap();
    for bytes in [&bundle.measurements, &bundle.source] {
        let text = std::str::from_utf8(bytes).unwrap();
        for private in [
            "SYNTHETIC_PRIVATE_CANARY",
            "private-cursor-canary",
            "987654321",
            "aaaaaaaa",
            "bbbbbbbb",
            "MESSAGE",
            "lamp-voice second",
            "request 8",
        ] {
            assert!(!text.contains(private), "private input escaped: {private}");
        }
    }
    let envelope = measurements::validate(&bundle.measurements, &bundle.source).unwrap();
    assert_eq!(envelope.records.len(), 8);
    assert!(
        envelope.records[2..]
            .iter()
            .all(|row| !row.complete && row.duration_seconds == Some(None) && row.unknown > 0)
    );
}

#[test]
fn disabled_extension_preserves_legacy_reduction_and_empty_enabled_scan_is_unknown() {
    let rows = [row("lamp-voice", WINDOW, "first", START)];
    let off = reduce(&rows, false);
    let mut on = reduce(&rows, true);
    assert!(off.implicit.is_none());
    on.implicit.take();
    assert_eq!(
        serde_json::to_value(off).unwrap(),
        serde_json::to_value(on).unwrap()
    );
    assert_eq!(counts(&reduce(&[], true)), ([0; 6], [1; 6]));
}

#[test]
fn malformed_input_does_not_turn_missing_coverage_into_zero() {
    let mut reducer = Reducer::with_implicit(window(), true).unwrap();
    reducer.feed(b"{malformed}\n").unwrap();
    assert_eq!(counts(&reducer.finish().unwrap()), ([0; 6], [2; 6]));
}
