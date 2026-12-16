//! What one publish costs the publisher's thread: CPU microseconds a call,
//! by the thread's own clock (`CLOCK_THREAD_CPUTIME_ID`), and wall
//! microseconds. Only the public API, so the same file measures any build
//! of the bus.
//!
//! By default it publishes a `camera/image`-sized message (an `ImageRef`
//! with its digest, about 250 bytes) on a kept (`latest`) topic, 25 a
//! second as the eyes do, to two subscribers that read on a thread of their
//! own, for 20 s: the periodic looks at `subs/` and the entry's refresh fall
//! on the calls they fall on, as on the lamp.
//!
//!     cargo run --release -p pai-bus --example publish_cost -- [--root DIR]
//!         [--rate 25] [--seconds 20] [--subscribers 2] [--kind latest|event]
//!
//! `--rate 0` publishes back to back (`--count` calls, 20000 by default).
//! The root is made under the temporary folder and removed after, unless
//! `--root` names one (it must be short: a socket's path is at most 103
//! bytes). One line of results, numbers only.
use pai_bus::{Bus, Declaration, Kind};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

fn thread_cpu_ns() -> u64 {
    let at = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
    at.tv_sec as u64 * 1_000_000_000 + at.tv_nsec as u64
}

fn percentile(sorted: &[f64], share: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let at = ((sorted.len() - 1) as f64 * share).round() as usize;
    sorted[at]
}

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let (mut root, mut rate, mut seconds, mut count, mut subscribers, mut kind) =
        (None, 25.0f64, 20.0f64, 20_000usize, 2usize, Kind::Latest);
    while let Some(arg) = args.next() {
        let mut value = || args.next().expect("a value after the flag");
        match arg.as_str() {
            "--root" => root = Some(PathBuf::from(value())),
            "--rate" => rate = value().parse().expect("--rate N"),
            "--seconds" => seconds = value().parse().expect("--seconds N"),
            "--count" => count = value().parse().expect("--count N"),
            "--subscribers" => subscribers = value().parse().expect("--subscribers N"),
            "--kind" => {
                kind = match value().as_str() {
                    "latest" => Kind::Latest,
                    "event" => Kind::Event,
                    other => panic!("--kind latest or event, not {other}"),
                }
            }
            other => panic!("unknown argument {other}"),
        }
    }
    let made_root = root.is_none();
    let root = root.unwrap_or_else(|| PathBuf::from(format!("/tmp/pcost-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)?;
    let bus = Bus::new(&root)?;
    let topic = "camera/image";
    let declaration = Declaration::new("lamp_msgs/ImageRef", 1, kind)
        .every(Duration::from_millis(500))
        .lasting(Duration::from_secs(2));
    let mut out = bus.publisher_declared(topic, &declaration, "eyes")?;

    // Subscribers that read everything, on a thread of their own.
    let stop = Arc::new(AtomicBool::new(false));
    let mut readers = Vec::new();
    for index in 0..subscribers {
        let mut sub = bus.subscribe(topic, &format!("bench{index}"))?;
        let stop = Arc::clone(&stop);
        readers.push(thread::spawn(move || {
            let mut got = 0u64;
            while !stop.load(Ordering::Relaxed) {
                if let Ok(Some(_)) = sub.recv(Duration::from_millis(50)) {
                    got += 1;
                }
            }
            got
        }));
    }

    let message = serde_json::json!({
        "path": "/run/lampos-eyes-image/camera.jpg",
        "width": 1280,
        "height": 960,
        "encoding": "jpeg",
        "stamp": 1_797_000_000.123_456f64,
        "sha256": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
    });
    let calls = if rate > 0.0 {
        (rate * seconds).round() as usize
    } else {
        count
    };
    let period = (rate > 0.0).then(|| Duration::from_secs_f64(1.0 / rate));
    let (mut cpu_us, mut wall_us) = (Vec::with_capacity(calls), Vec::with_capacity(calls));
    let began = Instant::now();
    let (mut delivered, mut dropped) = (0usize, 0usize);
    for call in 0..calls {
        if let Some(period) = period {
            let due = began + period * call as u32;
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                thread::sleep(wait);
            }
        }
        let (cpu0, wall0) = (thread_cpu_ns(), Instant::now());
        let published = out.publish_json(call as u64 + 1, &message)?;
        let wall = wall0.elapsed();
        let cpu = thread_cpu_ns().saturating_sub(cpu0);
        cpu_us.push(cpu as f64 / 1e3);
        wall_us.push(wall.as_secs_f64() * 1e6);
        delivered += published.delivered;
        dropped += published.dropped;
    }
    stop.store(true, Ordering::Relaxed);
    let got: u64 = readers.into_iter().map(|one| one.join().unwrap_or(0)).sum();
    drop(out);
    if made_root {
        let _ = std::fs::remove_dir_all(&root);
    }
    let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len().max(1) as f64;
    let cpu_mean = mean(&cpu_us);
    let wall_mean = mean(&wall_us);
    cpu_us.sort_by(f64::total_cmp);
    wall_us.sort_by(f64::total_cmp);
    println!(
        "publish_cost kind={} rate={} calls={} subscribers={} delivered={} dropped={} read={} \
         cpu_us mean={:.2} p50={:.2} p95={:.2} | wall_us mean={:.2} p50={:.2} p95={:.2} \
         | at {}/s: {:.3} points of a core",
        if kind == Kind::Latest {
            "latest"
        } else {
            "event"
        },
        rate,
        calls,
        subscribers,
        delivered,
        dropped,
        got,
        cpu_mean,
        percentile(&cpu_us, 0.5),
        percentile(&cpu_us, 0.95),
        wall_mean,
        percentile(&wall_us, 0.5),
        percentile(&wall_us, 0.95),
        if rate > 0.0 { rate } else { 25.0 },
        cpu_mean * if rate > 0.0 { rate } else { 25.0 } / 1e4,
    );
    Ok(())
}
