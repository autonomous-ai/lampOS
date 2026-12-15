//! What a dark picture's handling costs the eyes' CPU (`pai_eyes::dark`),
//! timed on whatever runs it: this Mac, or a lamp (the dim light kit runs
//! it there). A picture of the eyes' own size is made in memory, light and
//! dark; no camera, no file, no model.
//!
//! - every look: the picture's luma (`dark::luma`), and whether its light is
//!   due on `eyes/light` (`dark::light_due`);
//! - a lifted look, besides: the lifted copy (`dark::lifted`);
//! - saying the light on `eyes/light` (`dark::LightOut`), once a second,
//!   here on a bus of its own in the temporary folder, with nobody listening.
//!
//! No detector run and no NPU ask is added: a lifted look takes the plain
//! look's place.
//!
//! `cargo run --release -p pai-eyes --example dark_cost [ROUNDS]` prints
//! each part's median and 95th percentile in microseconds over ROUNDS
//! (2,000 by default).
use pai_eyes::{dark, picture::Picture};
use std::time::{Duration, Instant};

fn picture(level: u8) -> Picture {
    let rgb: Vec<u8> = (0..320 * 240 * 3)
        .map(|index| ((index * 7 % 97) as u32 * u32::from(level) / 96) as u8)
        .collect();
    Picture::from_rgb(&rgb, 320, 240).expect("a picture")
}

fn time(rounds: usize, mut work: impl FnMut()) -> (f64, f64) {
    let mut took: Vec<Duration> = (0..rounds)
        .map(|_| {
            let began = Instant::now();
            work();
            began.elapsed()
        })
        .collect();
    took.sort();
    let us = |at: usize| took[at.min(took.len() - 1)].as_secs_f64() * 1e6;
    (us(rounds / 2), us(rounds * 95 / 100))
}

fn main() {
    let rounds: usize = std::env::args()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(2_000);
    let light = picture(240);
    let dim = picture(24);
    let (light_luma, dim_luma) = (dark::luma(&light), dark::luma(&dim));
    assert!(!dark::is_dark(light_luma) && dark::is_dark(dim_luma));
    println!("pictures: light luma {light_luma:.1}, dark luma {dim_luma:.1}; {rounds} rounds each");

    let (p50, p95) = time(rounds, || {
        let luma = dark::luma(std::hint::black_box(&light));
        std::hint::black_box(dark::light_due(Some((0, 120.0)), 500_000, luma));
    });
    println!("every look: luma and light due: p50 {p50:.1} us, p95 {p95:.1} us");

    let (p50, p95) = time(rounds, || {
        let luma = dark::luma(std::hint::black_box(&dim));
        std::hint::black_box(dark::lifted(&dim, luma));
    });
    println!("a lifted look: luma and the lifted copy: p50 {p50:.1} us, p95 {p95:.1} us");

    let folder = std::env::temp_dir().join(format!("dark-cost-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    let bus = pai_bus::Bus::new(folder.join("bus")).expect("a bus");
    let mut out = dark::LightOut::on(&bus).expect("eyes/light");
    let mut at = 0u64;
    let (p50, p95) = time(rounds, || {
        at += 1;
        out.looked(at * 1_000_000, at, 40.0).expect("said");
    });
    println!("saying eyes/light: p50 {p50:.1} us, p95 {p95:.1} us");
    drop(out);
    let _ = std::fs::remove_dir_all(&folder);
}
