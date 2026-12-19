//! What the body in view costs the eyes, per run, on this machine. The eyes
//! fit each look's own picture (`pai_eyes::bodies::from_picture`): that is
//! the added work, timed on the pictures the look's decode makes of these
//! frames (the look's decode itself is not added). For comparison, each
//! frame of a capture decoded by libjpeg-turbo's DCT scaling (a quarter of 1280 by 960)
//! and fitted into MoveNet's 192 by 192 (`pai_eyes::bodies::input`), the
//! whole of the eyes' added work but the call on `npu/body` (its input
//! attached). And the look's copy of its picture for the body's thread, on
//! the look's own thread. Numbers only: no frame is kept or shown.
//!
//! ```text
//! cargo run --release -p pai-eyes --example body_cost -- FRAMES.bin
//! ```
//!
//! FRAMES.bin: frames one after another, each a little-endian u32 length
//! and the camera's own JPEG.
use std::time::Instant;

/// This thread's CPU time, µs: what the run costs the processor, apart from
/// a busy machine's waits.
fn cpu_us() -> f64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a valid pointer to a timespec, as the call takes.
    #[allow(unsafe_code)]
    unsafe {
        libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now)
    };
    now.tv_sec as f64 * 1e6 + now.tv_nsec as f64 / 1e3
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: body_cost FRAMES.bin");
    let data = std::fs::read(&path).expect("frames");
    let mut frames = Vec::new();
    let mut at = 0;
    while at + 4 <= data.len() {
        let n = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        frames.push(&data[at + 4..at + 4 + n]);
        at += 4 + n;
    }
    let mut decode_us = Vec::new();
    let mut fit_us = Vec::new();
    let mut cpu_total_us = Vec::new();
    let mut size = (0, 0);
    // Twice over: the first pass warms the caches, the second is timed.
    for pass in 0..2 {
        for jpeg in &frames {
            let c0 = cpu_us();
            let t0 = Instant::now();
            let (w, h, rgb) =
                pai_eyes::asd::decode_rgb_scaled(jpeg, pai_eyes::bodies::SIDE).expect("decoded");
            let t1 = Instant::now();
            let input = pai_eyes::bodies::fit(&rgb, w, h);
            let t2 = Instant::now();
            let c2 = cpu_us();
            assert_eq!(input.rgb.len(), 192 * 192 * 3);
            if pass == 1 {
                size = (w, h);
                decode_us.push((t1 - t0).as_secs_f64() * 1e6);
                fit_us.push((t2 - t1).as_secs_f64() * 1e6);
                cpu_total_us.push(c2 - c0);
            }
        }
    }
    // The eyes' own path: the look's picture (not timed: the look makes it
    // anyway), then its fit.
    let pictures: Vec<_> = frames
        .iter()
        .map(|jpeg| pai_eyes::picture::Picture::from_jpeg(jpeg).expect("a picture"))
        .collect();
    let mut look_fit_cpu = Vec::new();
    for pass in 0..2 {
        for picture in &pictures {
            let c0 = cpu_us();
            let input = pai_eyes::bodies::from_picture(picture).expect("fitted");
            let c1 = cpu_us();
            assert_eq!(input.rgb.len(), 192 * 192 * 3);
            if pass == 1 {
                look_fit_cpu.push(c1 - c0);
            }
        }
    }
    // The look's copy of its picture for the body's thread (its planes, about
    // a megabyte of floats), on the look's own thread.
    let mut copy_cpu = Vec::new();
    for pass in 0..2 {
        for picture in &pictures {
            let c0 = cpu_us();
            let copy = std::hint::black_box(picture.clone());
            let c1 = cpu_us();
            drop(copy);
            if pass == 1 {
                copy_cpu.push(c1 - c0);
            }
        }
    }
    let p = |v: &mut Vec<f64>, q: f64| {
        v.sort_by(f64::total_cmp);
        v[((v.len() - 1) as f64 * q) as usize]
    };
    let mut total: Vec<f64> = decode_us.iter().zip(&fit_us).map(|(a, b)| a + b).collect();
    let mean_cpu = cpu_total_us.iter().sum::<f64>() / cpu_total_us.len() as f64;
    println!(
        "{} frames decoded at {}x{}: decode p50 {:.0} us p95 {:.0}; fit p50 {:.0} us p95 {:.0}; total p50 {:.0} us p95 {:.0}; this thread's CPU p50 {:.0} us, mean {:.0} us",
        frames.len(),
        size.0,
        size.1,
        p(&mut decode_us, 0.5),
        p(&mut decode_us, 0.95),
        p(&mut fit_us, 0.5),
        p(&mut fit_us, 0.95),
        p(&mut total, 0.5),
        p(&mut total, 0.95),
        p(&mut cpu_total_us, 0.5),
        mean_cpu,
    );
    let mean_look = look_fit_cpu.iter().sum::<f64>() / look_fit_cpu.len() as f64;
    println!(
        "the eyes' path, the look's own picture fitted: CPU p50 {:.0} us, p95 {:.0}, mean {:.0} us a run",
        p(&mut look_fit_cpu, 0.5),
        p(&mut look_fit_cpu, 0.95),
        mean_look
    );
    let mean_copy = copy_cpu.iter().sum::<f64>() / copy_cpu.len() as f64;
    println!(
        "the look's copy of its picture for the body's thread: CPU p50 {:.0} us, p95 {:.0}, mean {:.0} us a run",
        p(&mut copy_cpu, 0.5),
        p(&mut copy_cpu, 0.95),
        mean_copy
    );
}
