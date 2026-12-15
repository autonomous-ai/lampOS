use super::*;
use std::{
    os::unix::net::UnixDatagram,
    sync::atomic::{AtomicU64, Ordering},
};

struct Fixture {
    root: std::path::PathBuf,
    bus: Bus,
}
impl Fixture {
    fn new() -> Self {
        static ID: AtomicU64 = AtomicU64::new(0);
        let root = std::path::PathBuf::from(format!(
            "/tmp/ph{}_{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        let bus = Bus::new(&root)
            .unwrap()
            .boot_id(Some("6a1c2b3d-5e6f-4a7b-8c9d-0e1f2a3b4c5d"))
            .clocks(|| 100_000, || 100_000_000)
            .rescan_every(Duration::ZERO);
        Self { root, bus }
    }
    fn send(&self, subscriber: &Subscriber, seq: u64, wall: u64, clock: Option<&str>, kind: &str) {
        let header = serde_json::json!({"topic":"voice/privacy","kind":"latest","enc":"json","source":"voice","boot":"0123456789abcdef","seq":seq,"at_us":100_000_000,"at_unix_ms":wall,"expires_ms":50,"type":kind,"clock":clock});
        let path = self
            .root
            .join("voice/privacy/subs")
            .join(subscriber.socket_name());
        UnixDatagram::unbound()
            .unwrap()
            .send_to(format!("{header}\n{{}}").as_bytes(), path)
            .unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!(
                "retained failed synthetic unit fixture: {}; receipt={:?}",
                self.root.display(),
                fs::read_to_string(self.root.join("capture/receipt.json"))
            );
        } else {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

#[test]
fn atomic_receipt_bytes_permissions_and_replacement_match_the_streamed_format() {
    let f = Fixture::new();
    fs::create_dir_all(&f.root).unwrap();
    let path = f.root.join("checkpoint.json");
    for durable in [false, true] {
        let value = serde_json::json!({
            "schema": "lamp-privacy-history-receipt/1", "final": durable,
            "rows": 77_242, "complete": false, "ready_at": null,
            "counters": {"gaps": 14, "expired": 21_473}
        });
        let mut streamed = Vec::new();
        serde_json::to_writer(&mut streamed, &value).unwrap();
        streamed.push(b'\n');
        atomic_json(&path, &value, durable).unwrap();
        assert_eq!(fs::read(&path).unwrap(), streamed);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!path.with_extension("tmp").exists());
    }
}

#[test]
fn failed_receipt_serialization_or_temporary_claim_never_replaces_a_prior_receipt() {
    struct Refuse;
    impl Serialize for Refuse {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(<S::Error as serde::ser::Error>::custom("synthetic refusal"))
        }
    }
    let f = Fixture::new();
    fs::create_dir_all(&f.root).unwrap();
    let path = f.root.join("checkpoint.json");
    fs::write(&path, b"previous receipt\n").unwrap();
    assert!(atomic_json(&path, &Refuse, false).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"previous receipt\n");
    assert!(!path.with_extension("tmp").exists());
    fs::write(path.with_extension("tmp"), b"existing temporary\n").unwrap();
    assert!(atomic_json(&path, &serde_json::json!({"rows": 1}), true).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"previous receipt\n");
    assert_eq!(
        fs::read(path.with_extension("tmp")).unwrap(),
        b"existing temporary\n"
    );
}

#[test]
fn expired_middle_is_retained_only_by_history_and_has_exact_counters() {
    let f = Fixture::new();
    let mut live = f
        .bus
        .subscribe_typed("voice/privacy", "live", "lamp_msgs/MicrophonePrivacy")
        .unwrap();
    let mut history = Subscriber::privacy_history(&f.bus).unwrap();
    for sub in [&live, &history] {
        for (seq, wall) in [(1, 100_000), (2, 99_000), (3, 100_000)] {
            f.send(sub, seq, wall, None, "lamp_msgs/MicrophonePrivacy");
        }
    }
    let mut saved = Vec::new();
    for _ in 0..3 {
        let row = history.recv(Duration::from_secs(1)).unwrap().unwrap();
        saved.push((row.header.seq, row.gap, row.expired));
    }
    assert_eq!(saved, vec![(1, 0, false), (2, 0, true), (3, 0, false)]);
    assert_eq!(
        live.recv(Duration::from_secs(1))
            .unwrap()
            .unwrap()
            .header
            .seq,
        1
    );
    let last = live.recv(Duration::from_secs(1)).unwrap().unwrap();
    assert_eq!((last.header.seq, last.gap), (3, 0));
    let mut counts = Counters::default();
    counts.update(&history);
    assert_eq!(
        (
            counts.raw_datagrams,
            counts.admitted_datagrams,
            counts.received,
            counts.expired,
            counts.gaps
        ),
        (3, 2, 3, 1, 0)
    );
    assert!(counts.clean());
}

#[test]
fn actual_gap_wrong_type_and_foreign_clock_remain_visible() {
    let f = Fixture::new();
    let mut h = Subscriber::privacy_history(&f.bus).unwrap();
    f.send(
        &h,
        1,
        100_000,
        Some("foreign"),
        "lamp_msgs/MicrophonePrivacy",
    );
    let first = h.recv(Duration::from_secs(1)).unwrap().unwrap();
    assert!(first.expired);
    assert_eq!(
        h.capture().metadata.as_ref().unwrap().clock_status,
        "other_boot"
    );
    f.send(&h, 3, 100_000, None, "lamp_msgs/MicrophonePrivacy");
    assert_eq!(h.recv(Duration::from_secs(1)).unwrap().unwrap().gap, 1);
    f.send(&h, 4, 100_000, None, "wrong/Type");
    assert!(h.recv(Duration::ZERO).unwrap().is_none());
    let mut counts = Counters::default();
    counts.update(&h);
    assert_eq!(
        (counts.raw_datagrams, counts.wrong_type, counts.gaps),
        (3, 1, 1)
    );
    assert!(!counts.clean());
}

#[test]
fn bounded_output_cap_and_write_error_do_not_claim_rows() {
    let f = Fixture::new();
    fs::create_dir_all(&f.root).unwrap();
    let mut o = Output {
        file: Some(fresh_file(&f.root.join("out")).unwrap()),
        hash: Sha256::new(),
        bytes: 0,
        rows: 0,
        first: None,
        last: None,
        executable_sha256: String::new(),
        ready_at: None,
        stop_requested_at: None,
    };
    assert!(!o.append(b"12345", 4).unwrap());
    assert_eq!(o.rows, 0);
    assert!(o.append(b"1234", 4).unwrap());
    assert_eq!(o.rows, 1);
    o.file = Some(File::open(f.root.join("out")).unwrap());
    assert!(o.append(b"5", 10).is_err());
    assert_eq!(o.rows, 1);
}

#[test]
fn fresh_directory_and_duration_bounds_are_enforced() {
    let f = Fixture::new();
    assert!(record(&f.bus, &f.root.join("bad"), 0, 1).is_err());
    fs::create_dir_all(f.root.join("exists")).unwrap();
    assert!(record(&f.bus, &f.root.join("exists"), 1, 1).is_err());
}

fn valid_payload(seq: u64) -> serde_json::Value {
    serde_json::json!({"stamp":{"clock_id":"6a1c2b3d-5e6f-4a7b-8c9d-0e1f2a3b4c5d","at_us":100_000_000,"sequence":seq},"session_id":"0123456789abcdef","controller_boot":"0123456789abcdef0123456789abcdef","microphone_generation":2,"observed_us":99_990_000,"expires_at_us":100_040_000,"permitted":true,"physical_muted":false})
}
fn datagram(seq: u64, payload: serde_json::Value) -> Vec<u8> {
    let at_us = payload["stamp"]["at_us"].as_u64().unwrap();
    let header = serde_json::json!({"topic":"voice/privacy","kind":"latest","enc":"json","source":"voice","boot":"0123456789abcdef","seq":seq,"at_us":at_us,"at_unix_ms":at_us/1000,"expires_ms":50,"type":"lamp_msgs/MicrophonePrivacy"});
    format!("{header}\n{payload}").into_bytes()
}
fn wait_socket(f: &Fixture) -> std::path::PathBuf {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(entries) = fs::read_dir(f.root.join("voice/privacy/subs"))
            && let Some(path) = entries
                .flatten()
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|x| x == "sock"))
        {
            return path;
        }
        assert!(Instant::now() < until, "recorder did not bind");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn wait_file(path: &Path) {
    let until = Instant::now() + Duration::from_secs(5);
    while !path.exists() {
        assert!(Instant::now() < until, "missing {}", path.display());
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn full_capture_ready_stop_hash_and_expired_metadata_are_bound() {
    let f = Fixture::new();
    fs::create_dir_all(&f.root).unwrap();
    let directory = f.root.join("capture");
    let destination = directory.clone();
    let clock = std::sync::Arc::new(AtomicU64::new(100_000_000));
    let wall = clock.clone();
    let mono = clock.clone();
    let bus = f.bus.clone().clocks(
        move || wall.load(Ordering::SeqCst) / 1000,
        move || mono.load(Ordering::SeqCst),
    );
    let worker = std::thread::spawn(move || record(&bus, &destination, 10, 1));
    let socket = wait_socket(&f);
    let send = UnixDatagram::unbound().unwrap();
    assert!(!directory.join("readiness.json").exists());
    send.send_to(&datagram(1, valid_payload(1)), &socket)
        .unwrap();
    wait_file(&directory.join("readiness.json"));
    let ready = read_json(&directory.join("readiness.json"));
    assert_eq!(ready["rows"], 1);
    assert_eq!(ready["final"], false);
    assert_eq!(ready["complete"], false);
    let mut old = datagram(2, valid_payload(2));
    let text = String::from_utf8(old)
        .unwrap()
        .replace("\"at_unix_ms\":100000", "\"at_unix_ms\":99000");
    old = text.into_bytes();
    send.send_to(&old, &socket).unwrap();
    fresh_file(&directory.join("STOP")).unwrap();
    // Keep sending contiguous rows until the STOP acknowledgement is durable.
    for seq in 3..40 {
        if directory.join("receipt.json").exists() {
            break;
        }
        let now = 100_000_000 + (seq - 2) * 10_000;
        clock.store(now, Ordering::SeqCst);
        let mut p = valid_payload(seq);
        p["stamp"]["at_us"] = serde_json::json!(now);
        p["observed_us"] = serde_json::json!(now - 10_000);
        p["expires_at_us"] = serde_json::json!(now + 40_000);
        if send.send_to(&datagram(seq, p), &socket).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let complete = worker.join().unwrap().unwrap();
    assert!(
        complete,
        "receipt={:?}",
        read_json(&directory.join("receipt.json"))
    );
    let receipt = read_json(&directory.join("receipt.json"));
    assert_eq!(receipt["complete"], true);
    assert_eq!(receipt["stop_reason"], "stop");
    assert_eq!(receipt["ready_at"], ready["ready_at"]);
    assert!(receipt["stop_requested_at"].is_object());
    assert_eq!(receipt["executable_sha256"], ready["executable_sha256"]);
    assert_eq!(
        receipt["records_sha256"],
        hash_file(&directory.join("records.jsonl"), 1_048_576)
            .unwrap()
            .0
    );
    let lines = fs::read_to_string(directory.join("records.jsonl")).unwrap();
    let rows: Vec<serde_json::Value> = lines
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    // Equality with receipt is valid clock evidence; equality with STOP is
    // separately refused. A genuine post witness must fit the whole chain.
    assert_eq!(
        rows[0]["header"]["at_us"],
        rows[0]["received"]["monotonic_us"]
    );
    assert!(
        rows.iter()
            .all(|row| row["header"]["at_us"].as_u64().unwrap()
                <= row["received"]["monotonic_us"].as_u64().unwrap())
    );
    assert!(
        rows.last().unwrap()["header"]["at_us"].as_u64().unwrap()
            > receipt["stop_requested_at"]["monotonic_us"]
                .as_u64()
                .unwrap()
    );
    assert_eq!(rows[1]["header"]["seq"], 2);
    assert_eq!(rows[1]["expired"], true);
    assert_eq!(rows[1]["clock_status"], "unclocked");
    assert_eq!(rows[1]["origin"], "datagram");
    assert_eq!(receipt["counters"]["expired"], 1);
    assert_eq!(receipt["rows"].as_u64().unwrap(), rows.len() as u64);
    assert_eq!(receipt["counters"]["raw_datagrams"], receipt["rows"]);
}

#[test]
fn unknown_payload_fields_never_reach_the_archive_or_readiness() {
    let f = Fixture::new();
    fs::create_dir_all(&f.root).unwrap();
    let directory = f.root.join("capture");
    let destination = directory.clone();
    let bus = f.bus.clone();
    let worker = std::thread::spawn(move || record(&bus, &destination, 5, 1));
    let socket = wait_socket(&f);
    let mut payload = valid_payload(1);
    payload["private_text"] = serde_json::json!("DO_NOT_PERSIST");
    UnixDatagram::unbound()
        .unwrap()
        .send_to(&datagram(1, payload), socket)
        .unwrap();
    assert!(!worker.join().unwrap().unwrap());
    assert!(
        fs::read(directory.join("records.jsonl"))
            .unwrap()
            .is_empty()
    );
    assert!(!directory.join("readiness.json").exists());
    let receipt = read_json(&directory.join("receipt.json"));
    assert_eq!(receipt["stop_reason"], "invalid_payload");
    assert_eq!(receipt["counters"]["invalid_payload"], 1);
    assert!(
        !fs::read_to_string(directory.join("receipt.json"))
            .unwrap()
            .contains("DO_NOT_PERSIST")
    );
}

#[test]
fn actual_loss_is_an_incomplete_capture_not_latest_repair() {
    let f = Fixture::new();
    fs::create_dir_all(&f.root).unwrap();
    let directory = f.root.join("capture");
    let destination = directory.clone();
    let bus = f.bus.clone();
    let worker = std::thread::spawn(move || record(&bus, &destination, 5, 1));
    let socket = wait_socket(&f);
    let send = UnixDatagram::unbound().unwrap();
    send.send_to(&datagram(1, valid_payload(1)), &socket)
        .unwrap();
    send.send_to(&datagram(3, valid_payload(3)), &socket)
        .unwrap();
    assert!(!worker.join().unwrap().unwrap());
    let receipt = read_json(&directory.join("receipt.json"));
    assert_eq!(receipt["counters"]["gaps"], 1);
    assert_eq!(receipt["complete"], false);
}

#[test]
fn latest_provenance_restart_and_malformed_are_not_hidden() {
    let f = Fixture::new();
    let mut h = Subscriber::privacy_history(&f.bus).unwrap();
    fs::write(
        f.root.join("voice/privacy/latest"),
        datagram(1, valid_payload(1)),
    )
    .unwrap();
    let first = h.recv(Duration::ZERO).unwrap().unwrap();
    assert_eq!(first.header.seq, 1);
    assert_eq!(h.capture().metadata.as_ref().unwrap().origin, "latest");
    assert_eq!(h.capture().latest, 1);
    assert_eq!(h.capture().raw_datagrams, 0);
    let changed = String::from_utf8(datagram(2, valid_payload(2)))
        .unwrap()
        .replace("0123456789abcdef\"", "fedcba9876543210\"");
    let socket = f.root.join("voice/privacy/subs").join(h.socket_name());
    let sender = UnixDatagram::unbound().unwrap();
    sender.send_to(changed.as_bytes(), &socket).unwrap();
    assert!(h.recv(Duration::ZERO).unwrap().unwrap().publisher_restarted);
    sender.send_to(b"malformed", &socket).unwrap();
    assert!(h.recv(Duration::ZERO).unwrap().is_none());
    assert_eq!(h.malformed(), 1);
}

#[test]
fn stop_without_post_witness_is_incomplete_and_symlink_is_not_followed() {
    let f = Fixture::new();
    fs::create_dir_all(&f.root).unwrap();
    let directory = f.root.join("capture");
    let destination = directory.clone();
    let bus = f.bus.clone();
    let worker = std::thread::spawn(move || record(&bus, &destination, 10, 1));
    let socket = wait_socket(&f);
    UnixDatagram::unbound()
        .unwrap()
        .send_to(&datagram(1, valid_payload(1)), socket)
        .unwrap();
    wait_file(&directory.join("readiness.json"));
    fresh_file(&directory.join("STOP")).unwrap();
    let complete = worker.join().unwrap().unwrap();
    assert!(
        !complete,
        "receipt={:?}",
        read_json(&directory.join("receipt.json"))
    );
    assert_eq!(
        read_json(&directory.join("receipt.json"))["stop_reason"],
        "stop_timeout"
    );
    std::os::unix::fs::symlink(directory.join("STOP"), f.root.join("link")).unwrap();
    assert!(read_regular(&f.root.join("link")).is_err());
}

#[test]
fn required_nullable_field_and_header_lease_cannot_be_omitted() {
    let mut p = valid_payload(1);
    p.as_object_mut().unwrap().remove("physical_muted");
    assert!(serde_json::from_value::<Privacy>(p).is_err());
    let bytes = datagram(1, valid_payload(1));
    let (header, payload_bytes) = crate::wire::split("voice/privacy", &bytes).unwrap();
    let mut message = Message {
        header,
        payload: payload_bytes.to_vec(),
        gap: 0,
        publisher_restarted: false,
        expired: false,
    };
    assert!(payload(&message).is_some());
    message.header.expires_ms = None;
    assert!(payload(&message).is_none());
}

#[test]
fn payload_clock_text_and_padding_are_not_archived() {
    for clock in ["arbitrary_text", "123456789012345678901234567890123456"] {
        let mut p = valid_payload(1);
        p["stamp"]["clock_id"] = serde_json::json!(clock);
        let bytes = datagram(1, p);
        let (header, payload_bytes) = crate::wire::split("voice/privacy", &bytes).unwrap();
        let message = Message {
            header,
            payload: payload_bytes.to_vec(),
            gap: 0,
            publisher_restarted: false,
            expired: false,
        };
        assert!(payload(&message).is_none());
    }
    let bytes = datagram(1, valid_payload(1));
    let (header, payload_bytes) = crate::wire::split("voice/privacy", &bytes).unwrap();
    let mut message = Message {
        header,
        payload: payload_bytes.to_vec(),
        gap: 0,
        publisher_restarted: false,
        expired: false,
    };
    message.payload.extend(vec![b' '; 4096]);
    assert!(payload(&message).is_none());
}

/// Explicit fixture generator for the independent schema checker, not a load
/// benchmark: virtual clocks advance 20 seconds while the producer may wait.
#[test]
#[ignore = "writes a retained fixture only to explicitly supplied PRIVACY_CAPTURE_FIXTURE"]
fn retained_virtual_twenty_second_fixture() {
    let destination = std::path::PathBuf::from(
        std::env::var_os("PRIVACY_CAPTURE_FIXTURE").expect("explicit fixture path"),
    );
    assert!(!destination.exists());
    let f = Fixture::new();
    let clock = std::sync::Arc::new(AtomicU64::new(100_000_000));
    let wall = clock.clone();
    let mono = clock.clone();
    let bus = f.bus.clone().clocks(
        move || 1_800_000_000_000 + wall.load(Ordering::SeqCst) / 1000,
        move || mono.load(Ordering::SeqCst),
    );
    let target = destination.clone();
    let worker = std::thread::spawn(move || record(&bus, &target, 30, 8));
    let socket = wait_socket(&f);
    let sender = UnixDatagram::unbound().unwrap();
    let send = |seq: u64| {
        let now = 100_000_000 + (seq - 1) * 10_000;
        clock.store(now, Ordering::SeqCst);
        let mut p = valid_payload(seq);
        p["stamp"]["at_us"] = serde_json::json!(now);
        p["observed_us"] = serde_json::json!(now);
        p["expires_at_us"] = serde_json::json!(now + 50_000);
        let header = serde_json::json!({"topic":"voice/privacy","kind":"latest","enc":"json","source":"voice","boot":"0123456789abcdef","seq":seq,"at_us":now,"at_unix_ms":1_800_000_000_000+now/1000,"expires_ms":50,"type":"lamp_msgs/MicrophonePrivacy"});
        let bytes = format!("{header}\n{p}");
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            match sender.send_to(bytes.as_bytes(), &socket) {
                Ok(_) => break,
                Err(error) => {
                    assert!(Instant::now() < until, "fixture send failed: {error}");
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
    };
    send(1);
    wait_file(&destination.join("readiness.json"));
    for seq in 2..=2004 {
        send(seq);
    }
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let rows = fs::read(destination.join("records.jsonl"))
            .unwrap()
            .iter()
            .filter(|b| **b == b'\n')
            .count();
        if rows == 2004 {
            break;
        }
        assert!(Instant::now() < until, "fixture did not drain");
        std::thread::sleep(Duration::from_millis(10));
    }
    fresh_file(&destination.join("STOP")).unwrap();
    for seq in 2005..2020 {
        if destination.join("receipt.json").exists() {
            break;
        }
        if !socket.exists() {
            break;
        }
        send(seq);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(worker.join().unwrap().unwrap());
    let receipt = read_json(&destination.join("receipt.json"));
    assert!(
        receipt["stop_requested_at"]["monotonic_us"]
            .as_u64()
            .unwrap()
            - receipt["ready_at"]["monotonic_us"].as_u64().unwrap()
            >= 20_000_000
    );
    println!(
        "retained synthetic schema fixture: {}",
        destination.display()
    );
}

#[test]
fn equal_microsecond_frame_does_not_acknowledge_stop() {
    let f = Fixture::new();
    fs::create_dir_all(&f.root).unwrap();
    let directory = f.root.join("capture");
    let target = directory.clone();
    let bus = f.bus.clone();
    let worker = std::thread::spawn(move || record(&bus, &target, 10, 1));
    let socket = wait_socket(&f);
    let sender = UnixDatagram::unbound().unwrap();
    sender
        .send_to(&datagram(1, valid_payload(1)), &socket)
        .unwrap();
    wait_file(&directory.join("readiness.json"));
    fresh_file(&directory.join("STOP")).unwrap();
    for seq in 2..=5 {
        sender
            .send_to(&datagram(seq, valid_payload(seq)), &socket)
            .unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    let complete = worker.join().unwrap().unwrap();
    let receipt = read_json(&directory.join("receipt.json"));
    assert!(!complete, "{receipt}");
    assert_eq!(receipt["stop_reason"], "stop_timeout");
    assert_eq!(
        receipt["last"]["at_us"],
        receipt["stop_requested_at"]["monotonic_us"]
    );
    assert_eq!(receipt["rows"], 5);
}

// Regression from Reviewer 3 c7532852103. Queue the future-dated frame
// before creating STOP; the same monotonic clock has not reached its stamp.

#[test]
fn pre_stop_queued_future_frame_cannot_acknowledge_stop() {
    let f = Fixture::new();
    fs::create_dir_all(&f.root).unwrap();
    let directory = f.root.join("capture");
    let target = directory.clone();
    let (blocked_tx, blocked_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let release_rx = std::sync::Mutex::new(release_rx);
    let samples = AtomicU64::new(0);
    // Calls: start, first validation, ready_at, readiness receipt end, second validation.
    // Pause in second validation AFTER readiness, queue seq3, then create STOP.
    let bus = f.bus.clone().clocks(
        || 100_000,
        move || {
            let call = samples.fetch_add(1, Ordering::SeqCst) + 1;
            if call == 5 {
                blocked_tx.send(()).unwrap();
                release_rx
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
            }
            100_000_000
        },
    );
    let worker = std::thread::spawn(move || record(&bus, &target, 10, 1));
    let socket = wait_socket(&f);
    let sender = UnixDatagram::unbound().unwrap();
    sender
        .send_to(&datagram(1, valid_payload(1)), &socket)
        .unwrap();
    wait_file(&directory.join("readiness.json"));
    sender
        .send_to(&datagram(2, valid_payload(2)), &socket)
        .unwrap();
    blocked_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut p = valid_payload(3);
    p["stamp"]["at_us"] = serde_json::json!(100_001_000);
    p["observed_us"] = serde_json::json!(100_001_000);
    p["expires_at_us"] = serde_json::json!(100_051_000);
    sender.send_to(&datagram(3, p), &socket).unwrap();
    fresh_file(&directory.join("STOP")).unwrap();
    release_tx.send(()).unwrap();
    let accepted = worker.join().unwrap().unwrap();
    let receipt = read_json(&directory.join("receipt.json"));
    println!("pre-STOP queued frame: accepted={accepted}, receipt={receipt}");
    assert!(!accepted, "future frame certified STOP: {receipt}");
    assert_eq!(receipt["stop_reason"], "integrity");
    assert_eq!(receipt["stop_requested_at"]["monotonic_us"], 100_000_000);
    assert_eq!(receipt["end"]["monotonic_us"], 100_000_000);
    assert_eq!(receipt["last"]["at_us"], 100_001_000);
    assert_eq!(receipt["counters"]["unknown_clock"], 1);
}

#[test]
fn even_one_microsecond_future_is_clock_invalid_before_readiness() {
    for clocked_header in [false, true] {
        let f = Fixture::new();
        fs::create_dir_all(&f.root).unwrap();
        let directory = f.root.join("capture");
        let target = directory.clone();
        let bus = f.bus.clone();
        let worker = std::thread::spawn(move || record(&bus, &target, 10, 1));
        let socket = wait_socket(&f);
        let mut p = valid_payload(1);
        p["stamp"]["at_us"] = serde_json::json!(100_000_001);
        p["observed_us"] = serde_json::json!(100_000_001);
        p["expires_at_us"] = serde_json::json!(100_050_001);
        let mut bytes = datagram(1, p);
        if clocked_header {
            let split = bytes.iter().position(|b| *b == b'\n').unwrap();
            let mut header: serde_json::Value = serde_json::from_slice(&bytes[..split]).unwrap();
            header["clock"] = serde_json::json!("6a1c2b3d-5e6f-4a7b-8c9d-0e1f2a3b4c5d");
            let payload = bytes[split + 1..].to_vec();
            bytes = serde_json::to_vec(&header).unwrap();
            bytes.push(b'\n');
            bytes.extend(payload);
        }
        UnixDatagram::unbound()
            .unwrap()
            .send_to(&bytes, socket)
            .unwrap();
        let accepted = worker.join().unwrap().unwrap();
        let receipt = read_json(&directory.join("receipt.json"));
        assert!(!accepted, "{receipt}");
        assert_eq!(receipt["stop_reason"], "integrity");
        assert_eq!(receipt["counters"]["unknown_clock"], 1);
        assert_eq!(receipt["rows"], 1);
        assert!(!directory.join("readiness.json").exists());
    }
}
