//! Synthetic counts-only output for the independently pinned #9158 consumer.
//! No journal, Bus, identity file, state directory or device is opened.
use lamp_scorecard::{
    journal::{Reducer, Window},
    measurements,
    schedule::Day,
};
use serde_json::{Value, json};
use std::io::Write;

fn main() {
    let day = Day {
        date: "2026-11-29".into(),
        start_us: 1_795_910_400_000_000,
        end_us: 1_795_996_800_000_000,
    };
    let mut reducer = Reducer::with_implicit(
        Window {
            start_us: day.start_us,
            end_us: day.end_us,
        },
        true,
    )
    .unwrap();
    let fixtures: Value =
        serde_json::from_str(include_str!("../tests/fixtures/implicit-journal.json")).unwrap();
    for (index, case) in fixtures["cases"].as_array().unwrap().iter().enumerate() {
        let row = json!({ "MESSAGE":case["message"], "_SYSTEMD_UNIT":format!("{}.service", case["unit"].as_str().unwrap()),
            "__REALTIME_TIMESTAMP":(day.start_us + index as u64).to_string(), "__CURSOR":format!("synthetic-record-{index}"),
            "_BOOT_ID":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "private":"SYNTHETIC_PRIVATE_CANARY" });
        reducer.feed(format!("{row}\n").as_bytes()).unwrap();
    }
    let bundle = measurements::make(
        "fixture-lamp",
        &day,
        day.end_us + 1_000_000,
        reducer.finish().unwrap(),
    )
    .unwrap();
    std::io::stdout().write_all(&bundle.measurements).unwrap();
}
