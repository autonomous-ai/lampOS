//! What the mood read's own work costs on this machine's CPU (#1671, CLAUDE.md
//! rule 7): the look thread's copy of the face's square from the frame at its
//! own size (`expression::cut_full`) for a face at the desk (250, 300 and 350
//! of the frame's pixels) and at the largest it copies (`CUT_MOST`, 448); the
//! seems thread's resize of that square to the model's 224 (`Cut::bytes`);
//! and the friend's judgement of one read against a full sitting of
//! `friend::CALM_MOST` reads (`Friend::see`, which judges). Made-up numbers:
//! a frame of steady texture and glances of a calm face; no camera, no
//! model, no pai-npu, nothing written. Each stage run `REPS` times; its
//! median, p99 and most in microseconds. This machine's figures, not a
//! lamp's.
//!
//! `cargo run --release -p pai-eyes --example friend_cost [-- REPS]`
use pai_eyes::{
    expression,
    faces::Face,
    friend::{self, Friend, Glance},
    picture::Frame,
};
use std::hint::black_box;
use std::time::Instant;

const WIDTH: usize = 1280;
const HEIGHT: usize = 960;
/// The frame's shrink to the detector's picture (1280 to 320).
const SCALE: f32 = 0.25;

/// A frame of steady made-up texture (a linear congruential sequence).
fn frame() -> Frame {
    let mut state = 0x2545_f491_u32;
    let rgb = (0..WIDTH * HEIGHT * 3)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    Frame {
        rgb,
        width: WIDTH,
        height: HEIGHT,
        scale: SCALE,
    }
}

/// A face `side` of the frame's pixels tall and wide, in the middle, as the
/// picture's detector gives it (in the picture's pixels).
fn face(side: f32) -> Face {
    let small = side * SCALE;
    let (x, y) = (160.0 - small / 2.0, 120.0 - small / 2.0);
    Face {
        score: 0.9,
        x,
        y,
        width: small,
        height: small,
        marks: [
            (x + 0.3 * small, y + 0.4 * small),
            (x + 0.7 * small, y + 0.4 * small),
            (x + 0.5 * small, y + 0.6 * small),
            (x + 0.35 * small, y + 0.8 * small),
            (x + 0.65 * small, y + 0.8 * small),
        ],
    }
}

/// A calm glance at `at_us`, a little different each time.
fn glance(at_us: u64, n: u64) -> Glance {
    let wobble = (n % 7) as f32 * 0.01;
    Glance {
        at_us,
        groups: Some([0.05 + wobble, 0.05, 0.05, 0.85 - wobble]),
        eyes: 0.1 + wobble,
        jaw: 0.05,
        look: (0.0, 0.05),
        yaw: 2.0 + wobble,
        centre: (640.0, 480.0),
        height: 300.0,
        id: Some(1),
    }
}

/// The median, p99 and most of `times` (microseconds).
fn line(name: &str, mut times: Vec<f64>) {
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
    println!(
        "{name}: {} runs, p50 {:.1} us, p99 {:.1} us, most {:.1} us",
        times.len(),
        at(0.5),
        at(0.99),
        times[times.len() - 1]
    );
}

fn main() {
    let reps: usize = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(2000);
    let frame = frame();
    for side in [250.0, 300.0, 350.0, expression::CUT_MOST as f32] {
        let face = face(side);
        let mut copy = Vec::with_capacity(reps);
        let mut resize = Vec::with_capacity(reps);
        for _ in 0..reps {
            let began = Instant::now();
            let cut =
                black_box(expression::cut_full(&frame, &face)).expect("a face within CUT_MOST");
            copy.push(began.elapsed().as_secs_f64() * 1e6);
            let began = Instant::now();
            black_box(cut.bytes());
            resize.push(began.elapsed().as_secs_f64() * 1e6);
        }
        line(
            &format!("cut_full, a {side:.0}-pixel face (the look thread)"),
            copy,
        );
        line(
            &format!("Cut::bytes, the {side:.0} square to 224 (the seems thread)"),
            resize,
        );
    }
    // A full sitting, then one read a time against it, as the seems thread
    // does every 2 s at most.
    let mut sitting = Friend::new();
    let mut at = 0u64;
    for n in 0..friend::CALM_MOST as u64 {
        at += 2_000_000;
        sitting.see(glance(at, n));
    }
    assert_eq!(sitting.len(), friend::CALM_MOST);
    let mut see = Vec::with_capacity(reps);
    for n in 0..reps as u64 {
        at += 2_000_000;
        let g = glance(at, n);
        let began = Instant::now();
        black_box(sitting.see(black_box(g)));
        see.push(began.elapsed().as_secs_f64() * 1e6);
    }
    line(
        &format!(
            "Friend::see, a read against a sitting of {} reads (the seems thread)",
            sitting.len()
        ),
        see,
    );
}
