//! The fast camera stream end to end on recorded frames, off the lamp
//! (#10152): a stand-in for the eyes says each frame on `camera/image` at
//! the camera's rate (written beside the file, renamed over it, then said,
//! as `lamp_eyes::camera_image` does), and one stream of lamp-control's
//! `Camera` takes them at the rate and size asked. Numbers only: no picture
//! is written anywhere but the stand-in's file in a temporary folder, which
//! is removed at the end, and none is shown.
//!
//! ```text
//! cargo run --release -p lamp-control --example camera_topic_replay -- FRAMES_DIR [SECONDS] [SIZE] [FPS]
//! ```
//!
//! Prints the frames a second sent, the bytes a frame, the header's
//! `age_ms` (capture to send) and the process's CPU with and without the
//! stream (the stand-in eyes alone first, the same span).
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use lamp_control::camera::{Camera, Sink};
use serde_json::Value;

/// The process's CPU time so far, user and system, as `ps` reads it.
fn cpu() -> Duration {
    let output = std::process::Command::new("ps")
        .args(["-o", "time=", "-p", &std::process::id().to_string()])
        .output()
        .ok();
    let text = output
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_default();
    // [[dd-]hh:]mm:ss.ss
    let mut seconds = 0.0;
    for part in text.split(':') {
        seconds = seconds * 60.0 + part.parse::<f64>().unwrap_or(0.0);
    }
    Duration::from_secs_f64(seconds)
}

fn spread(values: &mut [f64]) -> String {
    if values.is_empty() {
        return "none".to_owned();
    }
    values.sort_by(f64::total_cmp);
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let at = |share: f64| values[((values.len() - 1) as f64 * share).round() as usize];
    format!("mean {mean:.1} p50 {:.1} p95 {:.1}", at(0.5), at(0.95))
}

/// The stand-in eyes: each frame of `frames` in turn, 40 ms apart, until
/// `stop`.
fn eyes(bus: lamp_bus::Bus, file: PathBuf, frames: Arc<Vec<Vec<u8>>>, stop: Arc<AtomicBool>) {
    let mut out = bus
        .publisher_declared(
            lamp_msgs::ImageRef::TOPIC,
            &lamp_msgs::ImageRef::declaration(),
            lamp_control::camera_topic::EYES_SOURCE,
        )
        .unwrap();
    out.expires_after(Some(Duration::from_secs(2)));
    let beside = file.with_extension("jpg.new");
    let started = Instant::now();
    let mut index = 0usize;
    while !stop.load(Ordering::SeqCst) {
        let frame = &frames[index % frames.len()];
        let size = lamp_control::camera_topic::jpeg_size(frame).unwrap();
        std::fs::write(&beside, frame).unwrap();
        std::fs::rename(&beside, &file).unwrap();
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64();
        out.publish_json(
            lamp_ipc::monotonic_us(),
            &lamp_msgs::ImageRef {
                path: file.to_str().unwrap().to_owned(),
                width: size.0,
                height: size.1,
                encoding: "jpeg".to_owned(),
                stamp,
            },
        )
        .unwrap();
        index += 1;
        let next = started + Duration::from_millis(40) * index as u32;
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let source = PathBuf::from(&arguments[0]);
    let seconds: u64 = arguments.get(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let size = arguments.get(2).cloned();
    let fps: u8 = arguments.get(3).and_then(|s| s.parse().ok()).unwrap_or(25);
    let mut names: Vec<_> = std::fs::read_dir(&source)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|name| name.extension().is_some_and(|ext| ext == "jpg"))
        .collect();
    names.sort();
    let frames: Arc<Vec<Vec<u8>>> = Arc::new(
        names
            .iter()
            .map(|name| std::fs::read(name).unwrap())
            .filter(|frame| lamp_control::camera_topic::jpeg_size(frame).is_some())
            .collect(),
    );
    // Short: a bus's socket path is at most 103 bytes (run with TMPDIR=/tmp
    // on a Mac).
    let folder = std::env::temp_dir().join(format!("ctr-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let bus = lamp_bus::Bus::new(folder.join("bus")).unwrap();
    let topic = lamp_control::camera_topic::Topic::at(bus.clone(), &folder).unwrap();
    let span = Duration::from_secs(seconds);

    // The stand-in eyes alone, for the CPU that is theirs.
    let stop = Arc::new(AtomicBool::new(false));
    let alone = {
        let (bus, file, frames, stop) = (
            bus.clone(),
            topic.file().to_path_buf(),
            frames.clone(),
            stop.clone(),
        );
        std::thread::spawn(move || eyes(bus, file, frames, stop))
    };
    let before = cpu();
    std::thread::sleep(span);
    let eyes_alone = cpu() - before;
    stop.store(true, Ordering::SeqCst);
    alone.join().unwrap();

    // The eyes and one stream.
    let got: Arc<Mutex<Vec<(Instant, Value, usize)>>> = Arc::default();
    let into = got.clone();
    let sink: Sink = Arc::default();
    let _ = sink.set(Arc::new(
        move |_client: &str, _media, _turn: Option<u64>, frame: &[u8]| {
            let length = u32::from_be_bytes(frame[..4].try_into().unwrap()) as usize;
            let header: Value = serde_json::from_slice(&frame[4..4 + length]).unwrap();
            into.lock()
                .unwrap()
                .push((Instant::now(), header, frame.len() - 4 - length));
            true
        },
    ));
    let sight = folder.join("sight.jpg");
    let mut camera = Camera::new(sight, Arc::new(|| false))
        .marking(Arc::new(|_, _| {}), Arc::new(|_| Some(Instant::now())))
        .fast(topic.clone(), sink);
    let stop = Arc::new(AtomicBool::new(false));
    let running = {
        let (bus, file, frames, stop) = (
            bus.clone(),
            topic.file().to_path_buf(),
            frames.clone(),
            stop.clone(),
        );
        std::thread::spawn(move || eyes(bus, file, frames, stop))
    };
    std::thread::sleep(Duration::from_millis(500));
    let asked = Instant::now();
    let events: lamp_control::parts::Events = Arc::new(|_, event| eprintln!("event: {event}"));
    let answer = camera
        .stream("c_1", true, Some(fps), size.as_deref(), events)
        .unwrap();
    let before = cpu();
    std::thread::sleep(span);
    let with_stream = cpu() - before;
    camera.end("c_1");
    stop.store(true, Ordering::SeqCst);
    running.join().unwrap();
    let _ = std::fs::remove_dir_all(&folder);

    let got = got.lock().unwrap();
    let first_ms = got
        .first()
        .map(|(at, _, _)| at.duration_since(asked).as_secs_f64() * 1_000.0);
    let late: Vec<_> = got
        .iter()
        .filter(|(at, _, _)| at.duration_since(asked) >= Duration::from_secs(2))
        .collect();
    let rate = late.len().saturating_sub(1) as f64
        / late.last().zip(late.first()).map_or(1.0, |(last, first)| {
            last.0.duration_since(first.0).as_secs_f64().max(0.001)
        });
    let mut bytes: Vec<f64> = got.iter().map(|(_, _, n)| *n as f64 / 1_000.0).collect();
    let mut ages: Vec<f64> = got
        .iter()
        .filter_map(|(_, header, _)| header["age_ms"].as_f64())
        .collect();
    let sizes: std::collections::BTreeSet<String> = got
        .iter()
        .map(|(_, header, _)| format!("{}x{}", header["width"], header["height"]))
        .collect();
    println!(
        "{}: {} source frames; answer {answer}",
        Path::new(&source).display(),
        frames.len()
    );
    println!(
        "  sent {} frames in {seconds} s, {rate:.1} a second after the first 2 s, first after {:.0} ms, sizes {sizes:?}",
        got.len(),
        first_ms.unwrap_or(f64::NAN)
    );
    println!("  kB a frame {}", spread(&mut bytes));
    println!("  age_ms {}", spread(&mut ages));
    println!(
        "  CPU, % of one core: the stand-in eyes alone {:.1}, with the stream {:.1}, the stream's {:.1}",
        eyes_alone.as_secs_f64() / span.as_secs_f64() * 100.0,
        with_stream.as_secs_f64() / span.as_secs_f64() * 100.0,
        (with_stream.as_secs_f64() - eyes_alone.as_secs_f64()) / span.as_secs_f64() * 100.0
    );
}
