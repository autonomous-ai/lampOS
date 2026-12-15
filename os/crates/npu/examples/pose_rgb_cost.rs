//! What lamp-npu's side of the eyes' body (`faces::POSE_OP`) costs its CPU per
//! run, apart from the NPU's own run and the socket: the input taken as a
//! picture (`Service::pose_rgb`'s copy), cut to MoveNet's input
//! (`image::crop`, the whole 192 square) and MoveNet's four 48 by 48 maps
//! decoded (`head::named("movenet")`). Wall time on this machine, the median
//! and 95th percentile of 2,000 runs after 2,000 to warm up. Numbers only.
//!
//! ```text
//! cargo run --release -p pai-npu --example pose_rgb_cost
//! ```
use pai_npu::{engine::Input, head, image};
use std::time::Instant;

fn main() {
    let input = Input {
        width: 192,
        height: 192,
        planar: false,
        half: false,
        raw: None,
    };
    let rgb: Vec<u8> = (0..192 * 192 * 3).map(|i| (i % 251) as u8).collect();
    let movenet = head::named("movenet").expect("MoveNet's head");
    let mut points = [(0.0f32, 0.0f32, 0.0f32); 17];
    for (k, point) in points.iter_mut().enumerate() {
        *point = (0.2 + 0.03 * k as f32, 0.3 + 0.02 * k as f32, 0.6);
    }
    let outputs = head::movenet_maps(&points, 48);
    let mut took = Vec::new();
    for pass in 0..2 {
        for _ in 0..2000 {
            let began = Instant::now();
            let picture = image::Picture {
                rgb: rgb.clone(),
                width: 192,
                height: 192,
            };
            let region = image::Region::whole(192, 192, input);
            let frame = image::crop(&picture, region, input);
            let found = movenet.decode(&outputs, input).expect("decoded");
            std::hint::black_box((frame, found.score));
            if pass == 1 {
                took.push(began.elapsed().as_secs_f64() * 1e6);
            }
        }
    }
    took.sort_by(f64::total_cmp);
    println!(
        "lamp-npu's CPU for one body, apart from the NPU's run: p50 {:.0} us, p95 {:.0} us",
        took[took.len() / 2],
        took[took.len() * 95 / 100]
    );
}
