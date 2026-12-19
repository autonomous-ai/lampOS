//! The opt-in historical recorder's process boundary and actual-binary receipts.
use pai_bus::Bus;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};
const BINARY: &str = env!("CARGO_BIN_EXE_pai-bus");
struct Running(std::process::Child);
impl std::ops::Deref for Running {
    type Target = std::process::Child;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl std::ops::DerefMut for Running {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        static ID: AtomicU64 = AtomicU64::new(0);
        let p = PathBuf::from(format!(
            "/tmp/prc{}_{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        let frozen = p.join("pai-bus");
        fs::copy(BINARY, &frozen).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&frozen, fs::Permissions::from_mode(0o500)).unwrap();
        Self(p)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("retained failed synthetic fixture: {}", self.0.display());
        } else {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
/// The copy made by `Root::new` is written by this process; a child another test of the
/// process forks meanwhile inherits that write descriptor until its exec, and an exec of
/// the copy then fails with "Text file busy". Starting again is the answer the kernel
/// intends; bounded, so a real failure still shows.
fn busy_retried<T>(mut start: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        match start() {
            Err(error)
                if error.kind() == std::io::ErrorKind::ExecutableFileBusy
                    && Instant::now() < until =>
            {
                thread::sleep(Duration::from_millis(10));
            }
            result => return result,
        }
    }
}
fn command(root: &Root) -> Command {
    let mut c = Command::new(root.0.join("pai-bus"));
    c.arg("--root").arg(root.0.join("bus"));
    c
}
fn value(path: PathBuf) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn help_is_before_bus_access_and_invalid_bounds_do_not_create_output() {
    let result = Command::new(BINARY)
        .args(["--root", "not/absolute", "--help"])
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .lines()
            .any(|l| l == "  record-privacy DIR --seconds S [--max-mb N]")
    );
    let root = Root::new();
    for args in [
        vec!["--seconds", "0"],
        vec!["--seconds", "21601"],
        vec!["--seconds", "1.5"],
        vec!["--seconds", "1", "--max-mb", "2049"],
        vec![],
    ] {
        let result = busy_retried(|| {
            command(&root)
                .arg("record-privacy")
                .arg(root.0.join("capture"))
                .args(&args)
                .output()
        })
        .unwrap();
        assert_eq!(result.status.code(), Some(2));
        assert!(!root.0.join("capture").exists());
    }
}

#[test]
fn empty_capture_exits_failure_and_interruption_has_no_final_receipt() {
    let root = Root::new();
    let output = root.0.join("empty");
    let result = busy_retried(|| {
        command(&root)
            .arg("record-privacy")
            .arg(&output)
            .args(["--seconds", "1"])
            .output()
    })
    .unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(value(output.join("receipt.json"))["complete"], false);
    assert!(!output.join("readiness.json").exists());
    let output = root.0.join("killed");
    let child = busy_retried(|| {
        command(&root)
            .arg("record-privacy")
            .arg(&output)
            .args(["--seconds", "10"])
            .spawn()
    })
    .unwrap();
    let mut child = Running(child);
    let until = Instant::now() + Duration::from_secs(5);
    while !output.join("records.jsonl").exists() {
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(5));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!output.join("receipt.json").exists());
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-profile performance gate; debug stop_timeout evidence retained"
)]
fn ten_second_100hz_capture_has_matching_self_hash_and_stop_brackets() {
    scheduled_capture(10, true);
}

#[test]
#[ignore = "75 minute nonblocking host load test; explicit deployment gate"]
fn seventy_five_minute_100hz_capture() {
    scheduled_capture(4_500, true);
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release-profile performance gate; debug stop_timeout evidence retained"
)]
fn ten_second_nonblocking_no_catchup_actual_cadence() {
    scheduled_capture(10, false);
}

fn scheduled_capture(seconds: u64, catch_up: bool) {
    let root = Root::new();
    let directory = root.0.join("capture");
    let bus = Bus::new(root.0.join("bus")).unwrap();
    let begin = Instant::now();
    let child = busy_retried(|| {
        command(&root)
            .arg("record-privacy")
            .arg(&directory)
            .args(["--seconds", &(seconds + 10).to_string(), "--max-mb", "1024"])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
    })
    .unwrap();
    let mut child = Running(child);
    println!(
        "privacy load recorder_pid={} directory={} seconds={seconds}",
        child.id(),
        directory.display()
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while bus.subscribers("voice/privacy").unwrap().is_empty() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    let listener = bus.subscribers("voice/privacy").unwrap().pop().unwrap();
    let socket = root
        .0
        .join("bus/voice/privacy/subs")
        .join(format!("{}.sock", listener.socket));
    let sender = std::os::unix::net::UnixDatagram::unbound().unwrap();
    sender.set_nonblocking(true).unwrap();
    let mut send_failures = 0_u64;
    let boot = "0123456789abcdef";
    let clock = pai_bus::kernel_boot_id().unwrap();
    let mut ready_ms = None;
    let mut stopped_at = None;
    let mut seq = 0;
    let playing = Instant::now();
    let mut max_lateness_us = 0_u128;
    let mut min_interval_us = u128::MAX;
    let mut last_send: Option<Instant> = None;
    let mut catchup_frames = 0_u64;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(
                status.success(),
                "recorder exit {status}; send_failures={send_failures} max_lateness_us={max_lateness_us} min_interval_us={min_interval_us} catchup_frames={catchup_frames}; receipt={:?}",
                fs::read_to_string(directory.join("receipt.json"))
            );
            break;
        }
        assert!(
            playing.elapsed() < Duration::from_secs(seconds + 15),
            "recorder failed to finish"
        );
        seq += 1;
        let sent_at = Instant::now();
        max_lateness_us = max_lateness_us.max(
            playing
                .elapsed()
                .saturating_sub(Duration::from_millis((seq - 1) * 10))
                .as_micros(),
        );
        if let Some(previous) = last_send {
            let interval = sent_at.saturating_duration_since(previous).as_micros();
            min_interval_us = min_interval_us.min(interval);
            if interval < 5_000 {
                catchup_frames += 1;
            }
        }
        last_send = Some(sent_at);
        let now = pai_bus::monotonic_us();
        let payload = json!({"stamp":{"clock_id":clock,"at_us":now,"sequence":seq},"session_id":boot,"controller_boot":"0123456789abcdef0123456789abcdef","microphone_generation":2,"observed_us":now,"expires_at_us":now+50_000,"permitted":true,"physical_muted":false});
        let wall = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let header = json!({"topic":"voice/privacy","kind":"latest","enc":"json","source":"voice","boot":boot,"seq":seq,"at_us":now,"at_unix_ms":wall,"expires_ms":50,"type":"pai_msgs/MicrophonePrivacy"});
        if let Err(error) = sender.send_to(format!("{header}\n{payload}").as_bytes(), &socket) {
            if stopped_at.is_some()
                && matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                )
            {
                let status = child.wait().unwrap();
                assert!(
                    status.success(),
                    "recorder exit {status}; send_failures={send_failures} max_lateness_us={max_lateness_us} min_interval_us={min_interval_us} catchup_frames={catchup_frames}; receipt={:?}",
                    fs::read_to_string(directory.join("receipt.json"))
                );
                break;
            }
            send_failures += 1;
        }
        if ready_ms.is_none() && directory.join("readiness.json").exists() {
            ready_ms = Some(begin.elapsed().as_millis());
        }
        if stopped_at.is_none() && playing.elapsed() >= Duration::from_secs(seconds) {
            fs::write(directory.join("STOP"), b"").unwrap();
            stopped_at = Some(Instant::now());
        }
        let next = if catch_up {
            playing + Duration::from_millis(seq * 10)
        } else {
            sent_at + Duration::from_millis(10)
        };
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            thread::sleep(wait);
        }
    }
    assert_eq!(send_failures, 0, "nonblocking sender lost datagrams");
    let stop_ms = stopped_at.unwrap().elapsed().as_millis();
    let receipt = value(directory.join("receipt.json"));
    let ready = value(directory.join("readiness.json"));
    assert_eq!(receipt["stop_reason"], "stop");
    assert_eq!(receipt["complete"], true);
    assert_eq!(receipt["ready_at"], ready["ready_at"]);
    assert_eq!(
        receipt["executable_sha256"],
        format!(
            "{:x}",
            Sha256::digest(fs::read(root.0.join("pai-bus")).unwrap())
        )
    );
    use std::io::BufRead;
    let mut reader =
        std::io::BufReader::new(fs::File::open(directory.join("records.jsonl")).unwrap());
    let mut line = String::new();
    let mut hash = Sha256::new();
    let mut count = 0_u64;
    let mut previous = None;
    let mut first_at = None;
    let mut last_at = 0;
    let mut age = 0;
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap() == 0 {
            break;
        }
        assert!(line.ends_with('\n'));
        hash.update(line.as_bytes());
        let row: Value = serde_json::from_str(&line).unwrap();
        let seq = row["header"]["seq"].as_u64().unwrap();
        if let Some(previous) = previous {
            assert_eq!(seq, previous + 1);
        }
        previous = Some(seq);
        count += 1;
        last_at = row["header"]["at_us"].as_u64().unwrap();
        first_at.get_or_insert(last_at);
        age = age.max(
            row["received"]["monotonic_us"]
                .as_u64()
                .unwrap()
                .saturating_sub(last_at),
        );
    }
    assert_eq!(receipt["records_sha256"], format!("{:x}", hash.finalize()));
    assert!(
        count >= seconds * if catch_up { 95 } else { 50 },
        "scheduled100Hz capture retained {count} rows"
    );
    assert_eq!(count, receipt["rows"].as_u64().unwrap());
    assert!(first_at.unwrap() <= receipt["ready_at"]["monotonic_us"].as_u64().unwrap());
    assert!(
        last_at
            > receipt["stop_requested_at"]["monotonic_us"]
                .as_u64()
                .unwrap()
    );
    println!(
        "privacy capture nonblocking local Mac metrics: catch_up={catch_up} send_failures=0 rows={count} ready_ms={} stop_finalize_ms={stop_ms} max_receive_age_us={age} producer_max_lateness_us={max_lateness_us} min_interval_us={min_interval_us} catchup_frames={catchup_frames} bytes={} records_sha256={}",
        ready_ms.unwrap(),
        receipt["bytes"],
        receipt["records_sha256"]
    );
    assert!(ready_ms.unwrap() < 5_000);
    assert!(stop_ms < 4_000);
}
