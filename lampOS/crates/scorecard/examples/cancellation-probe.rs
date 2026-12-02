//! Local process-fixture latency; not an acoustic or lamp-hardware ROW.
use lamp_scorecard::{
    collect::{self, Budget},
    journal::Window,
};
use std::{
    process::Command,
    time::{Duration, Instant},
};

fn main() {
    let implicit = std::env::args().any(|arg| arg == "--implicit");
    let mut samples = Vec::new();
    for _ in 0..20 {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 30"]);
        let stop = Instant::now() + Duration::from_millis(80);
        let result = collect::collect_with_implicit(
            &mut command,
            Window {
                start_us: 1_795_910_400_000_000,
                end_us: 1_795_996_800_000_000,
            },
            &mut Budget::default(),
            implicit,
            || Instant::now() < stop,
        );
        assert!(result.is_err());
        samples.push(Instant::now().saturating_duration_since(stop).as_micros() as u64);
    }
    let first = samples[0];
    let raw = samples.clone();
    samples.sort_unstable();
    println!(
        "{}",
        serde_json::json!({
            "schema":"lamp-scorecard-cancellation-probe/1", "samples":raw.len(),
            "boundary":"scheduled activity instant to collect returned after child-group cleanup",
            "unit":"microseconds", "first":first, "p50":samples[9], "p95":samples[18], "max":samples[19],
            "values":raw, "deviceRow":false, "implicit":implicit
        })
    );
}
