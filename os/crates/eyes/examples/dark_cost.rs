//! What a dark picture's handling costs the eyes' CPU (`pai_eyes::dark`),
//! timed on whatever runs it: this Mac, or a lamp (the dim light kit runs
//! it there). A picture of the eyes' own size is made in memory, light and
//! dark; no camera, no file, no model.
//!
//! - every look: the picture's luma (`dark::luma`), and whether its light is
//!   due on `eyes/light` (`dark::light_due`);
//! - a dark look that found no face, besides: the lift (`dark::lifted`), the
//!   NPU's bytes (`npu::frame_bytes`), the ask's bytes through a local
//!   socket and the answer's back (245,760 out, 53,760 in, as `faces`
//!   sends them), and the twelve outputs decoded (`faces::decode`). The
//!   NPU's own run, and lamp-npu's side of the ask, are not here: lamp-npu's
//!   process, measured on the lamp.
//!
//! `cargo run --release -p pai-eyes --example dark_cost [ROUNDS]` prints
//! each part's median and 95th percentile in microseconds over ROUNDS
//! (2,000 by default).
use pai_eyes::{
    dark, faces,
    npu::frame_bytes,
    picture::{HEIGHT, Picture, WIDTH},
};
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

fn picture(level: u8) -> Picture {
    let rgb: Vec<u8> = (0..320 * 240 * 3)
        .map(|index| ((index * 7 % 97) as u32 * u32::from(level) / 96) as u8)
        .collect();
    Picture::from_rgb(&rgb, 320, 240).expect("a picture")
}

/// The twelve outputs of a picture with no face, as the NPU's answer
/// decodes to.
fn nothing() -> Vec<Vec<f32>> {
    let mut outputs = Vec::new();
    for per_cell in [1usize, 1, 4, 10] {
        for stride in [8usize, 16, 32] {
            outputs.push(vec![
                0.0f32;
                (WIDTH / stride) * (HEIGHT / stride) * per_cell
            ]);
        }
    }
    outputs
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
    println!("dark look: luma and lift: p50 {p50:.1} us, p95 {p95:.1} us");

    let lifted = dark::lifted(&dim, dim_luma).expect("dark");
    let (p50, p95) = time(rounds, || {
        std::hint::black_box(frame_bytes(std::hint::black_box(&lifted)));
    });
    println!("dark look: the NPU's bytes: p50 {p50:.1} us, p95 {p95:.1} us");

    let (mut ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    let echo = std::thread::spawn(move || {
        let mut ask = vec![0u8; WIDTH * HEIGHT * 3];
        let answer = vec![0u8; 53_760];
        while theirs.read_exact(&mut ask).is_ok() {
            if theirs.write_all(&answer).is_err() {
                break;
            }
        }
    });
    let bytes = frame_bytes(&lifted);
    let mut answer = vec![0u8; 53_760];
    let (p50, p95) = time(rounds, || {
        ours.write_all(&bytes).expect("sent");
        ours.read_exact(&mut answer).expect("answered");
    });
    println!(
        "dark look: the ask's bytes out and the answer's back: p50 {p50:.1} us, p95 {p95:.1} us"
    );
    drop(ours);
    let _ = echo.join();

    let outputs = nothing();
    let (p50, p95) = time(rounds, || {
        std::hint::black_box(
            faces::decode(std::hint::black_box(&outputs), faces::LEAST_SCORE).ok(),
        );
    });
    println!("dark look: the answer decoded: p50 {p50:.1} us, p95 {p95:.1} us");
}
