use super::*;
use lamp_bus::{Header, Now, Publisher};
use lamp_msgs::FaceAttention;
use std::{
    os::unix::net::UnixDatagram,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const CAPTURE: u64 = 10_000_000;
const KERNEL: &str = "attention-test-boot";
const INSTANCE: &str = "0123456789abcdef";

fn face(id: u32, facing: Option<bool>, moving: Option<bool>) -> FaceAttention {
    FaceAttention {
        id: format!("f{id}"),
        facing_lamp: facing,
        mouth_moving: moving,
        known: false,
    }
}

fn positive() -> HumanAttention {
    HumanAttention {
        observed: true,
        faces: vec![
            face(1, Some(false), Some(true)),
            face(2, Some(true), Some(false)),
        ],
    }
}

fn message(value: &HumanAttention, seq: u64, at: u64) -> Message {
    Message {
        header: Header {
            topic: HumanAttention::TOPIC.into(),
            kind: Kind::Latest,
            enc: lamp_bus::JSON.into(),
            type_name: Some(HumanAttention::TYPE.into()),
            source: HumanAttention::SOURCE.into(),
            boot: INSTANCE.into(),
            seq,
            at_us: at,
            at_unix_ms: 1,
            expires_ms: Some(2000),
            clock: Some(KERNEL.into()),
        },
        payload: serde_json::to_vec(value).unwrap(),
        gap: 0,
        publisher_restarted: false,
        expired: false,
    }
}

fn now(at: u64) -> Now<'static> {
    Now {
        unix_ms: 1,
        monotonic_us: at,
        boot_id: Some(KERNEL),
    }
}

fn accept(evidence: &mut Evidence, message: &Message, at: u64) -> bool {
    let valid = evidence.accept(message, &now(at), at);
    if !valid {
        evidence.positive = false;
    }
    valid
}

#[test]
fn conjunction_is_on_one_track_and_every_other_mouth_must_be_known_false() {
    let mut value = positive();
    assert!(visual_overlap(&value));
    value.faces[0].known = true;
    assert!(
        visual_overlap(&value),
        "recognition never determines overlap"
    );
    for facing in [None, Some(true)] {
        value.faces[0].facing_lamp = facing;
        value.faces[1].facing_lamp = Some(false);
        assert!(!visual_overlap(&value), "not a conjunction across tracks");
    }
    value = positive();
    for moving in [None, Some(true)] {
        value.faces[1].mouth_moving = moving;
        assert!(!visual_overlap(&value), "unknown or ambiguous other mouth");
    }
    for moving in [None, Some(false)] {
        value = positive();
        value.faces[0].mouth_moving = moving;
        assert!(!visual_overlap(&value));
    }
    value = positive();
    value.faces[1].facing_lamp = None;
    assert!(
        visual_overlap(&value),
        "silent bystander's pose is immaterial"
    );
    value.faces.pop();
    assert!(!visual_overlap(&value));
    value.faces.clear();
    assert!(!visual_overlap(&value));
    assert!(!visual_overlap(&HumanAttention::default()));
}

#[test]
fn capture_overlap_is_inclusive_and_age_is_strict() {
    let mut evidence = Evidence::default();
    assert!(accept(
        &mut evidence,
        &message(&positive(), 1, CAPTURE),
        CAPTURE
    ));
    assert!(evidence.holds(CAPTURE, CAPTURE, CAPTURE));
    assert!(evidence.holds(CAPTURE - 10, CAPTURE, CAPTURE + FRESH_US - 1));
    assert!(!evidence.holds(CAPTURE - 10, CAPTURE, CAPTURE + FRESH_US));
    assert!(!evidence.holds(CAPTURE + 1, CAPTURE + 2, CAPTURE + 2));
    assert!(!evidence.holds(CAPTURE - 10, CAPTURE - 1, CAPTURE));
    assert!(!evidence.holds(CAPTURE + 1, CAPTURE, CAPTURE));
    assert!(!evidence.holds(CAPTURE, CAPTURE, CAPTURE - 1));
    // Only the latest look counts, even when the older one overlaps the line.
    assert!(accept(
        &mut evidence,
        &message(&positive(), 2, CAPTURE + 10),
        CAPTURE + 10
    ));
    assert!(!evidence.holds(CAPTURE, CAPTURE + 9, CAPTURE + 10));
}

#[test]
fn unavailable_unknown_and_nonadvancing_captures_replace_a_positive() {
    let mut unknown = positive();
    unknown.faces[1].mouth_moving = None;
    let empty = HumanAttention {
        observed: true,
        faces: vec![],
    };
    for value in [HumanAttention::default(), unknown, empty] {
        let mut evidence = Evidence::default();
        assert!(accept(
            &mut evidence,
            &message(&positive(), 1, CAPTURE),
            CAPTURE
        ));
        assert!(accept(
            &mut evidence,
            &message(&value, 2, CAPTURE + 1),
            CAPTURE + 1
        ));
        assert!(!evidence.holds(CAPTURE, CAPTURE + 2, CAPTURE + 2));
        assert!(accept(
            &mut evidence,
            &message(&positive(), 3, CAPTURE + 2),
            CAPTURE + 2
        ));
        assert!(evidence.holds(CAPTURE, CAPTURE + 2, CAPTURE + 2));
    }
    for at in [0, CAPTURE - 1, CAPTURE, CAPTURE + 2] {
        let mut evidence = Evidence::default();
        accept(&mut evidence, &message(&positive(), 1, CAPTURE), CAPTURE);
        assert!(!accept(
            &mut evidence,
            &message(&positive(), 2, at),
            CAPTURE + 1
        ));
        assert!(!evidence.holds(CAPTURE, CAPTURE + 1, CAPTURE + 1));
    }
}

#[test]
fn payload_contract_and_size_are_checked_before_using_the_verdict() {
    let mut duplicate = positive();
    duplicate.faces[1].id = duplicate.faces[0].id.clone();
    let mut invalid_id = positive();
    invalid_id.faces[0].id = "f01".into();
    let mut overfull = positive();
    overfull.faces = (1..=17)
        .map(|id| face(id, Some(false), Some(false)))
        .collect();
    let mut unavailable = positive();
    unavailable.observed = false;
    let mut payloads = vec![b"{broken".to_vec(), vec![b' '; MAX_PAYLOAD + 1]];
    payloads.extend(
        [duplicate, invalid_id, overfull, unavailable].map(|v| serde_json::to_vec(&v).unwrap()),
    );
    payloads.push(br#"{"observed":true,"faces":[],"name":"extra"}"#.to_vec());
    for payload in payloads {
        let mut evidence = Evidence::default();
        accept(&mut evidence, &message(&positive(), 1, CAPTURE), CAPTURE);
        let mut bad = message(&positive(), 2, CAPTURE + 1);
        bad.payload = payload;
        assert!(!accept(&mut evidence, &bad, CAPTURE + 1));
        assert!(!evidence.holds(CAPTURE, CAPTURE + 1, CAPTURE + 1));
    }
    let mut bounded = message(&positive(), 1, CAPTURE);
    bounded.payload.resize(MAX_PAYLOAD, b' ');
    assert!(accept(&mut Evidence::default(), &bounded, CAPTURE));
    bounded.payload.push(b' ');
    assert!(!accept(&mut Evidence::default(), &bounded, CAPTURE));
}

#[test]
fn envelope_clock_expiry_and_restart_fail_closed_then_recover() {
    let base = message(&positive(), 1, CAPTURE);
    let mut cases = Vec::new();
    let mut add = |change: fn(&mut Message)| {
        let mut changed = base.clone();
        change(&mut changed);
        cases.push(changed);
    };
    add(|v| v.expired = true);
    add(|v| v.header.source = "foreign".into());
    add(|v| v.header.topic = "other/topic".into());
    add(|v| v.header.type_name = None);
    add(|v| v.header.type_name = Some("lamp_msgs/Other".into()));
    add(|v| v.header.kind = Kind::Event);
    add(|v| v.header.enc = "none".into());
    add(|v| v.header.clock = None);
    add(|v| v.header.clock = Some("other-kernel".into()));
    add(|v| v.header.expires_ms = None);
    add(|v| v.header.expires_ms = Some(2001));
    add(|v| v.header.expires_ms = Some(1999));
    for bad in cases {
        assert!(
            !accept(&mut Evidence::default(), &bad, CAPTURE),
            "{:?}",
            bad.header
        );
    }
    let mut evidence = Evidence::default();
    assert!(accept(&mut evidence, &base, CAPTURE));
    let mut replacement = message(&positive(), 1, CAPTURE + 1);
    replacement.header.boot = "fedcba9876543210".into();
    assert!(!accept(&mut evidence, &replacement, CAPTURE + 1));
    assert!(!evidence.holds(CAPTURE, CAPTURE + 1, CAPTURE + 1));
    replacement.header.seq = 2;
    replacement.header.at_us += 1;
    assert!(accept(&mut evidence, &replacement, CAPTURE + 2));
    assert!(evidence.holds(CAPTURE, CAPTURE + 2, CAPTURE + 2));
}

#[test]
fn drain_counts_every_packet_and_never_makes_a_sixty_fifth_receive() {
    for available in [0, 1, 63, 64, 65, 1000] {
        let mut calls = 0;
        let result = drain(|| {
            calls += 1;
            if calls <= available {
                Ok(5)
            } else {
                Err(rustix::io::Errno::AGAIN)
            }
        });
        assert_eq!(calls, (available + 1).min(MAX_MESSAGES));
        assert_eq!(result.is_ok(), available < MAX_MESSAGES);
    }
    let mut calls = 0;
    assert!(
        drain(|| {
            calls += 1;
            Err(rustix::io::Errno::INTR)
        })
        .is_err()
    );
    assert_eq!(calls, 1);
}

struct Fixture {
    root: PathBuf,
    bus: Bus,
    publisher: Option<Publisher>,
    reader: Reader,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = PathBuf::from(format!(
            "/tmp/wa-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        let bus = Bus::new(&root)
            .unwrap()
            .boot_id(Some(KERNEL))
            .clocks(|| 1, || CAPTURE + 1000)
            .rescan_every(Duration::ZERO);
        let reader = Reader::new(&bus).unwrap();
        let mut publisher = bus
            .publisher_declared(
                HumanAttention::TOPIC,
                &HumanAttention::declaration(),
                HumanAttention::SOURCE,
            )
            .unwrap();
        assert!(publisher.stamp_monotonic_clock());
        Self {
            root,
            bus,
            publisher: Some(publisher),
            reader,
        }
    }

    fn publish(&mut self, value: &HumanAttention, at: u64) {
        self.publisher
            .as_mut()
            .unwrap()
            .publish_json(at, value)
            .unwrap();
    }

    fn holds(&mut self, at: u64) -> bool {
        self.reader.holds(CAPTURE - 10, at, at)
    }

    fn raw(&self, bytes: &[u8]) {
        let directory = self.root.join(HumanAttention::TOPIC).join("subs");
        let socket = fs::read_dir(directory)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let sender = UnixDatagram::unbound().unwrap();
        sender.set_nonblocking(true).unwrap();
        sender.send_to(bytes, socket).unwrap();
    }

    fn replace_latest(&self, message: &Message) {
        let mut wire = serde_json::to_vec(&message.header).unwrap();
        wire.push(b'\n');
        wire.extend_from_slice(&message.payload);
        fs::write(self.root.join(HumanAttention::TOPIC).join("latest"), wire).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.publisher.take();
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn real_bus_latest_unavailable_and_fresh_recovery() {
    let mut fixture = Fixture::new();
    assert!(!fixture.holds(CAPTURE));
    fixture.publish(&positive(), CAPTURE);
    assert!(fixture.holds(CAPTURE));
    assert!(
        fixture.holds(CAPTURE + 1),
        "unchanged retained positive is still fresh"
    );
    fixture.publish(&HumanAttention::default(), CAPTURE + 2);
    assert!(!fixture.holds(CAPTURE + 2));
    assert!(!fixture.holds(CAPTURE + 3));
    fixture.publish(&positive(), CAPTURE + 4);
    assert!(fixture.holds(CAPTURE + 4));
    assert!(!fixture.holds(CAPTURE + 4 + FRESH_US));
    assert!(fixture.reader.bytes.iter().all(|byte| *byte == 0));
}

#[test]
fn real_bus_malformed_traffic_does_not_reuse_an_older_retained_positive() {
    let mut fixture = Fixture::new();
    fixture.publish(&positive(), CAPTURE);
    assert!(fixture.holds(CAPTURE));
    fixture.raw(b"not a bus envelope");
    assert!(!fixture.holds(CAPTURE + 1));
    assert!(
        !fixture.holds(CAPTURE + 2),
        "old latest must stay invalidated"
    );
    fixture.publish(&positive(), CAPTURE + 3);
    assert!(fixture.holds(CAPTURE + 3));
    fixture
        .publisher
        .as_mut()
        .unwrap()
        .publish_bytes(CAPTURE + 4, lamp_bus::JSON, b"{broken")
        .unwrap();
    assert!(!fixture.holds(CAPTURE + 4));
    assert!(!fixture.holds(CAPTURE + 5));
    fixture.publish(&positive(), CAPTURE + 6);
    assert!(fixture.holds(CAPTURE + 6));
}

#[test]
fn real_bus_source_gone_restart_and_foreign_sources_are_unknown() {
    let mut fixture = Fixture::new();
    fixture.publish(&positive(), CAPTURE);
    assert!(fixture.holds(CAPTURE));
    fixture.publisher.take();
    assert!(
        !fixture.holds(CAPTURE + 1),
        "retained value is not a live source"
    );
    let mut replacement = fixture
        .bus
        .publisher_declared(
            HumanAttention::TOPIC,
            &HumanAttention::declaration(),
            HumanAttention::SOURCE,
        )
        .unwrap();
    replacement.stamp_monotonic_clock();
    replacement.publish_json(CAPTURE + 2, &positive()).unwrap();
    fixture.publisher = Some(replacement);
    assert!(
        !fixture.holds(CAPTURE + 2),
        "first capture after restart is unknown"
    );
    fixture.publish(&positive(), CAPTURE + 3);
    assert!(fixture.holds(CAPTURE + 3));
    let foreign = fixture
        .bus
        .publisher_declared(
            HumanAttention::TOPIC,
            &HumanAttention::declaration(),
            "foreign",
        )
        .unwrap();
    assert!(!fixture.holds(CAPTURE + 4), "ambiguous live sources");
    drop(foreign);
    assert!(
        !fixture.holds(CAPTURE + 5),
        "source loss never revives cached proof"
    );
    fixture.publish(&positive(), CAPTURE + 6);
    assert!(fixture.holds(CAPTURE + 6));
}

#[test]
fn real_bus_retained_invalid_envelopes_and_declarations_are_unknown() {
    let mut fixture = Fixture::new();
    fixture.publish(&positive(), CAPTURE);
    assert!(fixture.holds(CAPTURE));
    let retained = fixture.bus.latest(HumanAttention::TOPIC).unwrap().unwrap();
    for change in [
        (|v: &mut Message| v.header.clock = None) as fn(&mut Message),
        |v| v.header.clock = Some("foreign-kernel".into()),
        |v| v.header.boot = "bad".into(),
        |v| v.header.seq = 0,
        |v| v.header.kind = Kind::Event,
        |v| v.header.at_us = CAPTURE - FRESH_US,
        |v| v.header.source = "foreign".into(),
    ] {
        let mut bad = retained.clone();
        change(&mut bad);
        fixture.replace_latest(&bad);
        assert!(!fixture.holds(CAPTURE));
    }
    let mut declaration = HumanAttention::declaration();
    declaration.version += 1;
    fs::write(
        fixture.root.join(HumanAttention::TOPIC).join("declaration"),
        serde_json::to_vec(&declaration).unwrap(),
    )
    .unwrap();
    fixture.replace_latest(&retained);
    assert!(!fixture.holds(CAPTURE));
}

/// Host-only probe: reports thread CPU and wall time for Reader::holds,
/// including bounded socket drain, latest/declaration/liveness I/O, decoding,
/// contract check and scratch clearing. Publication/construction are excluded.
/// No target-lamp latency or hard realtime claim; run explicitly with nocapture.
#[test]
#[ignore = "explicit host timing probe, not a scheduling-sensitive quality gate"]
fn host_first_and_repeated_decision_cost() {
    fn cpu_ns() -> i128 {
        let t = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
        i128::from(t.tv_sec) * 1_000_000_000 + i128::from(t.tv_nsec)
    }
    let mut fixture = Fixture::new();
    fixture.publish(&positive(), CAPTURE);
    let mut wall = Vec::new();
    let mut cpu = Vec::new();
    for _ in 0..101 {
        let start_cpu = cpu_ns();
        let start_wall = Instant::now();
        assert!(fixture.holds(CAPTURE));
        wall.push(start_wall.elapsed().as_nanos());
        cpu.push(cpu_ns() - start_cpu);
    }
    eprintln!(
        "window_attention holds first: cpu={} ns wall={} ns",
        cpu[0], wall[0]
    );
    wall.remove(0);
    cpu.remove(0);
    wall.sort_unstable();
    cpu.sort_unstable();
    eprintln!(
        "window_attention holds 100 repeated: cpu median={} ns max={} ns; wall median={} ns max={} ns",
        cpu[50], cpu[99], wall[50], wall[99]
    );
}

#[test]
fn invalid_same_boot_high_sequence_cannot_poison_valid_recovery() {
    for change in [
        (|v: &mut Message| v.header.source = "foreign".into()) as fn(&mut Message),
        |v| v.header.type_name = Some("lamp_msgs/Other".into()),
        |v| v.payload = b"{broken".to_vec(),
        |v| v.header.at_us = u64::MAX,
    ] {
        let mut evidence = Evidence::default();
        assert!(accept(
            &mut evidence,
            &message(&positive(), 1, CAPTURE),
            CAPTURE
        ));
        let mut bad = message(&positive(), u64::MAX, CAPTURE + 1);
        change(&mut bad);
        assert!(!accept(&mut evidence, &bad, CAPTURE + 1));
        assert_eq!(evidence.sequence, 1);
        assert!(!evidence.holds(CAPTURE, CAPTURE + 1, CAPTURE + 1));
        assert!(accept(
            &mut evidence,
            &message(&positive(), 2, CAPTURE + 2),
            CAPTURE + 2
        ));
        assert!(evidence.holds(CAPTURE, CAPTURE + 2, CAPTURE + 2));
    }
}

#[test]
fn real_bus_nonadvancing_datagram_clears_but_retained_reread_does_not() {
    let mut fixture = Fixture::new();
    fixture.publish(&positive(), CAPTURE);
    assert!(fixture.holds(CAPTURE));
    assert!(fixture.holds(CAPTURE + 1));
    let wire = fs::read(fixture.root.join(HumanAttention::TOPIC).join("latest")).unwrap();
    fixture.raw(&wire);
    assert!(!fixture.holds(CAPTURE + 2));
    assert!(!fixture.holds(CAPTURE + 3));
    fixture.publish(&positive(), CAPTURE + 4);
    assert!(fixture.holds(CAPTURE + 4));
}

#[test]
fn real_bus_invalid_high_sequence_allows_the_next_valid_capture() {
    let mut fixture = Fixture::new();
    fixture.publish(&positive(), CAPTURE);
    assert!(fixture.holds(CAPTURE));
    let mut bad = fixture.bus.latest(HumanAttention::TOPIC).unwrap().unwrap();
    bad.header.seq = u64::MAX;
    bad.header.type_name = Some("lamp_msgs/Other".into());
    fixture.replace_latest(&bad);
    assert!(!fixture.holds(CAPTURE + 1));
    assert_eq!(fixture.reader.evidence.sequence, 1);
    fixture.publish(&positive(), CAPTURE + 2);
    assert!(fixture.holds(CAPTURE + 2));
}

#[test]
fn overflow_resynchronization_retires_the_kept_positive_before_recovery() {
    let mut fixture = Fixture::new();
    fixture.publish(&positive(), CAPTURE);
    assert!(fixture.holds(CAPTURE));
    // The drain bound is tested independently above. Here exercise its
    // recovery marker against the real retained file and publisher.
    fixture.reader.resync = true;
    fixture.reader.evidence.positive = false;
    assert!(!fixture.holds(CAPTURE + 1));
    assert!(!fixture.holds(CAPTURE + 2));
    fixture.publish(&positive(), CAPTURE + 3);
    assert!(fixture.holds(CAPTURE + 3));
}

#[test]
fn real_bus_final_clock_recheck_rejects_a_capture_that_ages_during_io() {
    let mut fixture = Fixture::new();
    let reads = std::sync::Arc::new(AtomicU64::new(0));
    let advancing = reads.clone();
    let bus = fixture.bus.clone().clocks(
        || 1,
        move || {
            // Bus::latest and Evidence::accept see a fresh capture; the
            // final Reader boundary sees the clock after simulated slow I/O.
            if advancing.fetch_add(1, Ordering::Relaxed) >= 2 {
                CAPTURE + FRESH_US
            } else {
                CAPTURE + 1
            }
        },
    );
    fixture.reader = Reader::new(&bus).unwrap();
    fixture.publish(&positive(), CAPTURE);
    reads.store(0, Ordering::Relaxed);
    assert!(!fixture.holds(CAPTURE + 1));
    assert!(!fixture.reader.evidence.positive);
    assert!(reads.load(Ordering::Relaxed) >= 3);
}
