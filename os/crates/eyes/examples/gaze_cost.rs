//! What the gaze thread's own work costs on this machine's CPU, stage by
//! stage, for one offer (`gaze_worker`): the mesh's crop cut from a
//! 1280x960 frame (`mesh::crop_full`) and made bytes (`npu::crop_bytes`),
//! the crop and the answer through a local socket as the ask sends them,
//! the features and the head-and-iris read (`gaze::features`, `gaze::Blend`
//! with no model), and the model's patch (`gaze::patch`) and its bytes
//! through the socket; then an offer's sum as bf37b5b21e made it (a patch
//! each look), and as this head does with no model answering (a patch each
//! `gaze_worker::PROBE_EVERY`) and with one. A made-up frame and face at
//! the desk (eyes 20 of the picture's pixels apart, 80 of the frame's); no
//! camera, no lamp-npu, nothing written. Each stage run `REPS` times; its
//! median and p95 in microseconds. Not part of the product (#10797's cost,
//! 16 Dec).
//!
//! `cargo run --release -p pai-eyes --example gaze_cost [-- REPS]`
use pai_eyes::{
    faces::Face,
    gaze::{self, Reader},
    mesh, npu,
    picture::Frame,
};
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

const WIDTH: usize = 1280;
const HEIGHT: usize = 960;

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
        scale: 0.25,
    }
}

/// A face at the desk in the 320x240 picture: eyes 20 px apart.
fn face() -> Face {
    Face {
        score: 0.9,
        x: 140.0,
        y: 85.0,
        width: 40.0,
        height: 50.0,
        marks: [
            (150.0, 100.0),
            (170.0, 100.0),
            (160.0, 112.0),
            (152.0, 122.0),
            (168.0, 122.0),
        ],
    }
}

/// A level face's points, as the mesh would give them (gaze_worker's tests).
fn points() -> Vec<f32> {
    let mut out = vec![128.0f32; mesh::LANDMARKS * 3];
    let mut set = |at: usize, p: [f32; 3]| out[at * 3..at * 3 + 3].copy_from_slice(&p);
    for (at, x, y) in [
        (33, 98.0, 100.0),
        (133, 118.0, 100.0),
        (263, 158.0, 100.0),
        (362, 138.0, 100.0),
        (159, 108.0, 97.0),
        (145, 108.0, 103.0),
        (386, 148.0, 97.0),
        (374, 148.0, 103.0),
        (468, 108.0, 100.0),
        (473, 148.0, 100.0),
    ] {
        set(at, [x, y, 0.0]);
    }
    out
}

/// `bytes` out and `answer` bytes back through a socket pair, the other end
/// on its own thread, as an ask's exchange moves them.
fn through(writer: &mut UnixStream, bytes: &[u8], answer: usize) -> Vec<u8> {
    writer.write_all(bytes).expect("write");
    let mut back = vec![0u8; answer];
    writer.read_exact(&mut back).expect("read");
    back
}

fn stage<T>(name: &str, reps: usize, mut run: impl FnMut() -> T) -> f64 {
    let mut times: Vec<Duration> = Vec::with_capacity(reps);
    for _ in 0..reps {
        let began = Instant::now();
        std::hint::black_box(run());
        times.push(began.elapsed());
    }
    times.sort();
    let us = |at: usize| times[at.min(reps - 1)].as_secs_f64() * 1e6;
    let (median, p95) = (us(reps / 2), us(reps * 95 / 100));
    println!("{name:<34} median {median:>8.0} us  p95 {p95:>8.0} us");
    median
}

fn main() {
    let reps: usize = std::env::args()
        .nth(1)
        .map(|n| n.parse().expect("REPS"))
        .unwrap_or(200)
        .max(1);
    let (frame, face, landmarks) = (frame(), face(), points());
    let crop = mesh::crop_full(&frame, &face).expect("crop");
    let crop_bytes = npu::crop_bytes(&crop);
    let patch = gaze::patch(&frame, &face, 0.0).expect("patch");
    let features = gaze::features(&landmarks).expect("features");
    // The other end: reads what each ask sends and answers its size.
    let (mut here, mut there) = UnixStream::pair().expect("pair");
    let sizes = [
        (crop_bytes.len(), mesh::LANDMARKS * 3 * 4),
        (patch.len(), 8),
    ];
    let biggest = crop_bytes.len().max(patch.len());
    std::thread::spawn(move || {
        let mut buffer = vec![0u8; biggest];
        loop {
            for (asked, answer) in sizes {
                if there.read_exact(&mut buffer[..asked]).is_err() {
                    return;
                }
                if there.write_all(&vec![0u8; answer]).is_err() {
                    return;
                }
            }
        }
    });
    println!("gaze_cost: {reps} runs a stage, a {WIDTH}x{HEIGHT} frame, eyes 80 px apart in it");
    let crop_us = stage("mesh::crop_full (256x256 f32)", reps, || {
        mesh::crop_full(&frame, &face)
    });
    let bytes_us = stage("npu::crop_bytes of it", reps, || npu::crop_bytes(&crop));
    let (mut exchange, mut patch_through) = (0.0, 0.0);
    // The two exchanges alternate on the pair, as the thread reads them.
    for _ in 0..reps {
        let began = Instant::now();
        std::hint::black_box(through(&mut here, &crop_bytes, mesh::LANDMARKS * 3 * 4));
        exchange += began.elapsed().as_secs_f64() * 1e6;
        let began = Instant::now();
        std::hint::black_box(through(&mut here, &patch, 8));
        patch_through += began.elapsed().as_secs_f64() * 1e6;
    }
    let (exchange, patch_through) = (exchange / reps as f64, patch_through / reps as f64);
    println!(
        "{:<34} mean   {exchange:>8.0} us",
        "crop out, points back (socket)"
    );
    let features_us = stage("gaze::features", reps, || gaze::features(&landmarks));
    let head = stage("gaze::Blend, no model", reps, || {
        gaze::Blend.read(&gaze::Look {
            landmarks: &landmarks,
            face: &face,
            frame: &frame,
            model: None,
        })
    });
    let patch_us = stage("gaze::patch (224x224, f64 warp)", reps, || {
        gaze::patch(&frame, &face, features.head_yaw)
    });
    println!(
        "{:<34} mean   {patch_through:>8.0} us",
        "patch out, angles back (socket)"
    );
    let blend = stage("gaze::Blend, with a model's angles", reps, || {
        gaze::Blend.read(&gaze::Look {
            landmarks: &landmarks,
            face: &face,
            frame: &frame,
            model: Some([0.05, -0.02]),
        })
    });
    // An offer's CPU here, at four a second, as a share of one core.
    let share = |us: f64| us * 4.0 / 1e4;
    let mesh = crop_us + bytes_us + exchange + features_us;
    let patch_all = patch_us + patch_through;
    // bf37b5b21e cut the patch each look, answered or not.
    let before = mesh + patch_all + head;
    // This head, no model answering: a patch each PROBE_EVERY (5 s, 20 looks).
    let product = mesh + head + patch_all / 20.0;
    let with_model = mesh + patch_all + blend;
    println!(
        "an offer, as bf37b5b21e (patch each look):   {before:>7.0} us, {:.2}% of a core",
        share(before)
    );
    println!(
        "an offer, this head, no model (the product): {product:>7.0} us, {:.2}% of a core",
        share(product)
    );
    println!(
        "an offer, this head, the model answering:    {with_model:>7.0} us, {:.2}% of a core",
        share(with_model)
    );
}
