//! The resident camera helper's cost while it waits (#10152): its memory and
//! CPU over an idle span, then the same after asks it refuses. Linux only,
//! ignored by default; run on a Linux machine with
//!
//!     cargo test -p pai-eyes --release --test camera_helper_idle -- --ignored --nocapture
//!
//! (`CAMERA_HELPER_IDLE_S` sets the idle span, 300 s unless given). The
//! helper is the built `pai-eyes camera-helper`, on a bus of the test's own;
//! nothing asks it as the eyes, so it never touches a USB device or its
//! kept time.
#![cfg(target_os = "linux")]

use pai_bus::{Bus, service::Client};
use pai_msgs::CameraReauthorize;
use std::{
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// The child's resident and peak memory in KiB (`/proc/<pid>/status`).
fn memory(pid: u32) -> (u64, u64) {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    let field = |key: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|kib| kib.parse().ok())
            .unwrap()
    };
    (field("VmRSS:"), field("VmHWM:"))
}

/// The child's user and system time in clock ticks (`/proc/<pid>/stat`).
fn ticks(pid: u32) -> u64 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    // After the command's name in parentheses: utime and stime are the 12th
    // and 13th fields from there.
    let rest = &stat[stat.rfind(')').unwrap() + 2..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap()
}

/// Each of the child's threads: its name, run time in ns
/// (`/proc/<pid>/task/<tid>/schedstat`) and context switches.
fn threads(pid: u32) -> Vec<(String, u64, u64)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(format!("/proc/{pid}/task")).unwrap() {
        let task = entry.unwrap().path();
        let read = |name: &str| std::fs::read_to_string(task.join(name)).unwrap_or_default();
        let ran = read("schedstat")
            .split_whitespace()
            .next()
            .and_then(|ns| ns.parse().ok())
            .unwrap_or(0);
        let switches = read("status")
            .lines()
            .filter(|line| line.contains("ctxt_switches:"))
            .filter_map(|line| line.split_whitespace().nth(1)?.parse::<u64>().ok())
            .sum();
        found.push((read("comm").trim().to_owned(), ran, switches));
    }
    found.sort();
    found
}

struct Helper(Child);

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
#[ignore = "measures for minutes; run by hand on Linux"]
fn the_resident_helper_costs_little_while_it_waits() {
    let idle_s: u64 = std::env::var("CAMERA_HELPER_IDLE_S")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(300);
    let root = Path::new("/tmp").join(format!("chi{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let helper = Helper(
        Command::new(env!("CARGO_BIN_EXE_pai-eyes"))
            .args(["camera-helper", "--usb", "01da:5875"])
            .env("PAI_BUS_ROOT", &root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let pid = helper.0.id();
    let socket = root.join("camera/reauthorize/request/subs/service.sock");
    let started = Instant::now();
    while !socket.exists() {
        assert!(started.elapsed() < Duration::from_secs(10), "never bound");
        std::thread::sleep(Duration::from_millis(10));
    }
    let bound_ms = started.elapsed().as_millis();
    // Settled: what it holds once bound.
    std::thread::sleep(Duration::from_secs(2));
    let (rss_start, _) = memory(pid);
    let ticks_start = ticks(pid);
    let threads_start = threads(pid);
    let clock = Instant::now();
    std::thread::sleep(Duration::from_secs(idle_s));
    let ticks_idle = ticks(pid) - ticks_start;
    let threads_idle = threads(pid);
    let idle = clock.elapsed().as_secs_f64();
    let (rss_idle, _) = memory(pid);
    // Twenty asks from outside the eyes' unit: each refused by the bus, as
    // the kernel names this test, so nothing is done.
    let bus = Bus::new(&root).unwrap();
    let mut client = Client::new_private(
        &bus,
        CameraReauthorize::NAME,
        CameraReauthorize::STEM,
        "measure",
    )
    .unwrap();
    let mut times = Vec::new();
    for n in 0..20 {
        let asked = Instant::now();
        let error = client
            .call(
                &format!("m{n}"),
                &serde_json::json!({}),
                Duration::from_secs(5),
            )
            .unwrap_err();
        times.push(asked.elapsed().as_secs_f64() * 1e3);
        assert_eq!(
            error.kind(),
            std::io::ErrorKind::PermissionDenied,
            "{error}"
        );
    }
    times.sort_by(f64::total_cmp);
    let (rss_after, hwm) = memory(pid);
    // The ticks' rate, as `getconf` reads it (USER_HZ: 100 on Linux).
    let hz: f64 = Command::new("getconf")
        .arg("CLK_TCK")
        .output()
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(100.0);
    let cpu_pct = ticks_idle as f64 / hz / idle * 100.0;
    println!(
        "camera-helper idle: bound in {bound_ms} ms; RSS {rss_start} KiB settled, {rss_idle} KiB after \
         {idle:.0} s idle, {rss_after} KiB after 20 refused asks (peak {hwm} KiB); CPU {ticks_idle} ticks \
         at {hz} Hz over {idle:.0} s = {cpu_pct:.4}% of a core; refused ask p50 {:.3} ms, max {:.3} ms",
        times[times.len() / 2],
        times[times.len() - 1],
    );
    for (name, ran, switches) in &threads_idle {
        let (was_ran, was_switches) = threads_start
            .iter()
            .find(|(was, _, _)| was == name)
            .map_or((0, 0), |(_, ran, switches)| (*ran, *switches));
        println!(
            "camera-helper idle: thread {name}: ran {:.3} ms, {} context switches over {idle:.0} s",
            (ran - was_ran) as f64 / 1e6,
            switches - was_switches
        );
    }
    assert!(rss_after < 64 * 1024, "{rss_after} KiB");
    drop(helper);
    let _ = std::fs::remove_dir_all(&root);
}
