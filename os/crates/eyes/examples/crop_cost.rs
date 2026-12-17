//! What the eyes' image crops cost on this machine's CPU, each alone: the
//! mouth's mesh crop from the look's picture (`mesh::crop`), the gaze's from
//! the 1280x960 frame (`mesh::crop_full`), and Light-ASD's 112x112 grey crop
//! from the whole grey frame (`asd::crop`) and from the rows a partial
//! decode gives (`asd::crop_rows`), for three made-up faces: one at the
//! desk, a nearer one turned 15 degrees, and one half out of the frame. A
//! made-up frame; no camera, nothing written. Each crop is run `REPS` times
//! (default 300); its median and p95 in microseconds of this thread's own
//! CPU time (a wait for a core is not counted: the Mac is shared), and a
//! SHA-256 of every crop's output, so two builds can be held to the same
//! answers.
//! Not part of the product (the vision program's CPU goal, 18 Dec).
//!
//! `cargo run --release -p pai-eyes --example crop_cost [-- REPS]`
#![allow(unsafe_code)]

use pai_eyes::{
    asd::{self, Centre, Decoded, Grey, RowsRead},
    faces::Face,
    mesh,
    picture::{Frame, Picture},
};
use sha2::{Digest, Sha256};

const WIDTH: usize = 1280;
const HEIGHT: usize = 960;

/// A frame of steady made-up texture (a linear congruential sequence),
/// smoothed a little across so neighbours are alike, as a camera's are.
fn rgb() -> Vec<u8> {
    let mut state = 0x2545_f491_u32;
    let mut last = 0u8;
    (0..WIDTH * HEIGHT * 3)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            last = ((u16::from(last) + u16::from((state >> 24) as u8)) / 2) as u8;
            last
        })
        .collect()
}

/// A face in the picture's pixels, its box at `(x, y)` `size` across and
/// its eyes turned by `degrees`.
fn face(x: f32, y: f32, size: f32, degrees: f32) -> Face {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (cx, cy) = (x + size / 2.0, y + size * 0.4);
    let half = size * 0.25;
    Face {
        score: 0.9,
        x,
        y,
        width: size,
        height: size * 1.2,
        marks: [
            (cx - half * cos, cy - half * sin),
            (cx + half * cos, cy + half * sin),
            (cx, cy + size * 0.2),
            (cx - half * 0.8, cy + size * 0.45),
            (cx + half * 0.8, cy + size * 0.45),
        ],
    }
}

/// This thread's CPU time, in seconds.
fn cpu_s() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a valid pointer to a timespec on this stack.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
}

fn stage<T>(name: &str, reps: usize, mut run: impl FnMut() -> T) {
    let mut times: Vec<f64> = Vec::with_capacity(reps);
    for _ in 0..reps {
        let began = cpu_s();
        std::hint::black_box(run());
        times.push(cpu_s() - began);
    }
    times.sort_by(f64::total_cmp);
    let us = |at: usize| times[at.min(reps - 1)] * 1e6;
    println!(
        "{name:<44} median {:>8.1} us  p95 {:>8.1} us",
        us(reps / 2),
        us(reps * 95 / 100)
    );
}

fn main() {
    let reps: usize = std::env::args()
        .nth(1)
        .map(|n| n.parse().expect("REPS"))
        .unwrap_or(300)
        .max(1);
    let rgb = rgb();
    let picture = Picture::from_rgb(&rgb, WIDTH, HEIGHT).expect("picture");
    let frame = Frame {
        rgb: rgb.clone(),
        width: WIDTH,
        height: HEIGHT,
        scale: 0.25,
    };
    let grey_bytes: Vec<u8> = rgb.chunks_exact(3).map(|p| p[1]).collect();
    let grey = Grey {
        width: WIDTH,
        height: HEIGHT,
        bytes: &grey_bytes,
    };
    let faces = [
        ("desk", face(140.0, 85.0, 40.0, 0.0)),
        ("near, turned 15", face(100.0, 50.0, 90.0, 15.0)),
        ("half out", face(290.0, 200.0, 60.0, -8.0)),
    ];
    let mut digest = Sha256::new();
    for (name, face) in &faces {
        let small = mesh::crop(&picture, face).expect("crop");
        let full = mesh::crop_full(&frame, face).expect("crop_full");
        for value in small.iter().chain(&full) {
            digest.update(value.to_bits().to_le_bytes());
        }
        stage(&format!("mesh::crop, {name}"), reps, || {
            mesh::crop(&picture, face)
        });
        stage(&format!("mesh::crop_full, {name}"), reps, || {
            mesh::crop_full(&frame, face)
        });
        // Light-ASD's centre and half size, in the frame's pixels.
        let c = Centre {
            s: f64::from(face.width.max(face.height)) / 2.0 / 0.25,
            y: f64::from(face.y + face.height / 2.0) / 0.25,
            x: f64::from(face.x + face.width / 2.0) / 0.25,
        };
        let whole = asd::crop(&grey, (0, 0), (WIDTH, HEIGHT), c).expect("asd crop");
        digest.update(&whole);
        stage(&format!("asd::crop (whole grey), {name}"), reps, || {
            asd::crop(&grey, (0, 0), (WIDTH, HEIGHT), c)
        });
        let Some((x0, y0, x1, y1)) = asd::region(WIDTH, HEIGHT, c) else {
            continue;
        };
        let rows = asd::rows_read((WIDTH, HEIGHT), c).expect("rows");
        let (y0, y1) = (y0.max(rows.0), y1.min(rows.1 + 1));
        let mut bytes = Vec::with_capacity((x1 - x0) * (y1 - y0));
        for y in y0..y1 {
            bytes.extend_from_slice(&grey_bytes[y * WIDTH + x0..y * WIDTH + x1]);
        }
        let read = RowsRead {
            decoded: Decoded {
                origin: (x0, y0),
                frame: (WIDTH, HEIGHT),
                width: x1 - x0,
                height: y1 - y0,
                bytes,
            },
            region_rows: (y0, y1),
        };
        let cut = asd::crop_rows(Some(&read), (WIDTH, HEIGHT), c).expect("crop_rows");
        digest.update(&cut);
        stage(&format!("asd::crop_rows, {name}"), reps, || {
            asd::crop_rows(Some(&read), (WIDTH, HEIGHT), c)
        });
    }
    let sum: String = digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    println!("every crop's output, SHA-256: {sum}");
}
