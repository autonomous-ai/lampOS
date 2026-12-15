//! What the hand pose net costs on the CPU (the gestures goal): one run of
//! `hands::pose_net` (the 63 features from a hand's 21 points and the net's
//! three layers and softmax), as `hands::pose` makes it for every hand a
//! look finds. Made-up points only: no picture, no model file, nothing
//! written.
//!
//! `cargo run --release -p pai-eyes --example pose_net_cost [-- RUNS]`
//!
//! Prints the median and 99th percentile of a run's time over batches of
//! 1,000 runs, and the share of one core that is at two hands a look and
//! four looks a second.
use pai_eyes::hands::pose_net;
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let runs: usize = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(200_000);
    // A few hundred made-up hands, so no run sees the last one's numbers.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / (1u64 << 24) as f32
    };
    let hands: Vec<[(f32, f32, f32); 21]> = (0..256)
        .map(|_| {
            let mut points = [(0.0, 0.0, 0.0); 21];
            for point in &mut points {
                *point = (
                    400.0 + 200.0 * next(),
                    300.0 + 200.0 * next(),
                    40.0 * next() - 20.0,
                );
            }
            points
        })
        .collect();
    const BATCH: usize = 1_000;
    let mut per_run_ns = Vec::new();
    let mut sum = 0.0f32;
    for batch in 0..runs.div_ceil(BATCH) {
        let began = Instant::now();
        for n in 0..BATCH {
            let points = black_box(&hands[(batch * BATCH + n) % hands.len()]);
            if let Some(features) = pose_net::features(points) {
                sum += black_box(pose_net::chances(&features))[1];
            }
        }
        per_run_ns.push(began.elapsed().as_nanos() as f64 / BATCH as f64);
    }
    per_run_ns.sort_by(f64::total_cmp);
    let at = |share: f64| per_run_ns[((per_run_ns.len() - 1) as f64 * share) as usize];
    let (median, p99) = (at(0.5), at(0.99));
    println!(
        "pose net: {} runs, median {:.2} us a run, p99 {:.2} us; two hands a look at 4 looks/s: {:.4}% of a core (sum {sum:.1})",
        per_run_ns.len() * BATCH,
        median / 1_000.0,
        p99 / 1_000.0,
        median * 8.0 / 1e9 * 100.0,
    );
}
