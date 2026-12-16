//! What a dark picture's handling costs the eyes' CPU (`pai_eyes::dark`),
//! timed on whatever runs it: this Mac, or a lamp (the dim light kit runs
//! it there). A picture of the eyes' own size is made in memory, light and
//! dark; no camera, no file, no model.
//!
//! - every look: the picture's luma (`dark::luma`), and whether its light is
//!   due on `eyes/light` (`dark::light_due`);
//! - a lifted look, besides: the lifted copy (`dark::lifted`), and the
//!   lifted picture made by area means of a 1280x960 frame, as the eyes
//!   make it (`dark::AreaMeans`, its buffers kept), over fresh frames in
//!   turn, against the plain lift of the same frames' pictures;
//! - saying the light on `eyes/light` (`dark::LightOut`), once a second,
//!   here on a bus of its own in the temporary folder, with nobody listening;
//! - a look in full light with a face in view, as the look loop makes it
//!   (`main.rs`): the base's path, the detector alone, against the branch's,
//!   which adds the luma, the clocks, whether `eyes/light` is due, what asks
//!   for a print (`dark::print_due`) and `dark::Dark::look`'s order and
//!   counts around the same detector. The detector is a stand-in that finds
//!   one face at no cost, so the difference is the branch's own work a look;
//!   with the saying once a second, it is put as a share of a core at
//!   `LOOKS_IN_TEN_SECONDS`.
//!
//! No detector run and no NPU ask is added: a lifted look takes the plain
//! look's place.
//!
//! `cargo run --release -p pai-eyes --example dark_cost [ROUNDS]` prints
//! each part's median and 95th percentile in microseconds over ROUNDS
//! (2,000 by default).
use pai_eyes::{dark, faces::Face, picture::Picture, who};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Looks in ten seconds with a face in view on lamp-6baf (the eyes' own
/// ten-second lines, 15 Dec 17:23, lamp-vision-evals `data/eyes-cpu-20261215`).
const LOOKS_IN_TEN_SECONDS: f64 = 31.4;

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

    // The lifted picture made by area means of a 1280x960 frame, as a
    // lifted look makes it, into the buffers the look loop keeps
    // (`dark::AreaMeans`). Each round takes the next of FRAMES fresh frames,
    // 3.7 MB each, so the frame read is not one already in the caches, as
    // a camera's next frame is not.
    const FRAMES: usize = 12;
    let frames: Vec<(pai_eyes::picture::Frame, Picture)> = (0..FRAMES)
        .map(|n| {
            let rgb: Vec<u8> = (0..1280 * 960 * 3)
                .map(|index| (((index + n * 131) * 7 % 97) as u32 * 24 / 96) as u8)
                .collect();
            let picture = Picture::from_rgb(&rgb, 1280, 960).expect("a picture");
            let frame = pai_eyes::picture::Frame {
                rgb,
                width: 1280,
                height: 960,
                scale: 0.25,
            };
            (frame, picture)
        })
        .collect();
    let lumas: Vec<f32> = frames
        .iter()
        .map(|(_, picture)| dark::luma(picture))
        .collect();
    assert!(lumas.iter().all(|luma| dark::is_dark(*luma)));
    let mut area = dark::AreaMeans::default();
    let mut next = 0usize;
    let (p50, p95) = time(rounds, || {
        let (frame, picture) = &frames[next % FRAMES];
        let luma = lumas[next % FRAMES];
        next += 1;
        std::hint::black_box(area.lifted(Some(std::hint::black_box(frame)), picture, luma));
    });
    println!(
        "a lifted look's picture by area means of a 1280x960 frame: p50 {p50:.1} us, p95 {p95:.1} us ({FRAMES} fresh frames in turn, the buffers kept)"
    );
    let (p50, p95) = time(rounds, || {
        let (_, picture) = &frames[next % FRAMES];
        let luma = lumas[next % FRAMES];
        next += 1;
        std::hint::black_box(dark::lifted(std::hint::black_box(picture), luma));
    });
    println!(
        "the same frames' plain pictures lifted (PR #10729's lifted look): p50 {p50:.1} us, p95 {p95:.1} us"
    );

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
    let say_p50 = p50;
    drop(out);
    let _ = std::fs::remove_dir_all(&folder);

    // A look in full light with a face, the base's path and the branch's
    // around the same stand-in detector.
    let face = Face {
        score: 0.9,
        x: 130.0,
        y: 60.0,
        width: 48.0,
        height: 56.0,
        marks: [(0.0, 0.0); 5],
    };
    let find = |_: &Picture| -> Result<Vec<Face>, ()> { Ok(vec![face]) };
    let (base_p50, base_p95) = time(rounds, || {
        std::hint::black_box(find(std::hint::black_box(&light)).ok());
    });
    let new_face = who::NewFace::default();
    let printed = std::collections::VecDeque::new();
    let mut looks = dark::Dark::new(Instant::now());
    let mut said: Option<(u64, f32)> = None;
    let (branch_p50, branch_p95) = time(rounds, || {
        let picture = std::hint::black_box(&light);
        let luma = dark::luma(picture);
        let now_s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        if dark::light_due(said, now_s, luma) {
            said = Some((now_s, luma));
        }
        let look_us = pai_ipc::monotonic_us();
        let asking = dark::Asking {
            taking: false,
            looked_for: Some(Instant::now()),
            new_face: &new_face,
            unsure: false,
            refound: false,
            printed: &printed,
        };
        let seen = looks.look(
            picture,
            luma,
            Some(&asking),
            false,
            (Instant::now(), look_us),
            find,
        );
        assert!(matches!(seen, Ok(dark::Looked::Plain(ref faces)) if faces.len() == 1));
        std::hint::black_box(seen.ok());
    });
    let added = (branch_p50 - base_p50).max(0.0);
    println!(
        "a look in full light with a face, as the look loop makes it: the base's path p50 {base_p50:.1} us \
         (p95 {base_p95:.1}), the branch's p50 {branch_p50:.1} us (p95 {branch_p95:.1}): +{added:.1} us a look"
    );
    println!(
        "in full light, at {:.2} looks a second and eyes/light said once a second: {:.3} points of a core",
        LOOKS_IN_TEN_SECONDS / 10.0,
        (added * LOOKS_IN_TEN_SECONDS / 10.0 + say_p50) / 1e6 * 100.0
    );
}
