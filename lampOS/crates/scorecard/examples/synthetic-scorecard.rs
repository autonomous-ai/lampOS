//! Counts-only contract fixture for the unchanged fleet-health JS validator.
use lamp_scorecard::{
    journal::{Reducer, Window},
    measurements,
    schedule::Day,
};
use std::io::Write;

fn main() {
    let day = Day {
        date: "2026-11-29".into(),
        start_us: 1_795_910_400_000_000,
        end_us: 1_795_996_800_000_000,
    };
    let reduced = Reducer::new(Window {
        start_us: day.start_us,
        end_us: day.end_us,
    })
    .unwrap()
    .finish()
    .unwrap();
    let bundle =
        measurements::make("fixture-lamp", &day, day.end_us + 10_000_000, reduced).unwrap();
    std::io::stdout().write_all(&bundle.measurements).unwrap();
}
