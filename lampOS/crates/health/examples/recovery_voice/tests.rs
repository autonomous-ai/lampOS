use super::*;
use lamp_bus::Header;
use lamp_msgs::{ClockStamp, Voice, VoiceEvent};

const INVOCATION: &str = "0123456789abcdef0123456789abcdef";

fn fixture(at: u64, seq: u64) -> Observation {
    let unit = Unit {
        pid: 42,
        invocation: INVOCATION.into(),
    };
    let timing = VoiceTiming {
        stamp: ClockStamp {
            clock_id: "boot-fixture".into(),
            at_us: at,
            sequence: seq,
        },
        session_id: INVOCATION.into(),
        turn: 0,
        request: 0,
        state: Voice::Resting,
        accepting_input: true,
        event: VoiceEvent::State,
        first_audio_us: None,
    };
    Observation {
        before: unit.clone(),
        after: unit,
        boot: "boot-fixture".into(),
        started_us: at + 10,
        checked_us: at + 50,
        message: Message {
            header: Header {
                topic: VoiceTiming::TOPIC.into(),
                kind: Kind::Latest,
                enc: "json".into(),
                type_name: Some(VoiceTiming::TYPE.into()),
                source: "voice".into(),
                boot: "0123456789abcdef".into(),
                seq,
                at_us: at,
                at_unix_ms: 1,
                expires_ms: Some(500),
                clock: None,
            },
            payload: serde_json::to_vec(&timing).unwrap(),
            expired: true,
            gap: 0,
            publisher_restarted: false,
        },
    }
}

fn change(observation: &mut Observation, edit: impl FnOnce(&mut VoiceTiming)) {
    let mut timing: VoiceTiming = observation.message.parse().unwrap();
    edit(&mut timing);
    observation.message.payload = serde_json::to_vec(&timing).unwrap();
}

#[test]
fn current_idle_voice_with_progress_has_numeric_evidence_despite_wall_expiry() {
    assert_eq!(
        pair(
            point(fixture(1_000_000, 1)).unwrap(),
            point(fixture(1_150_000, 2)).unwrap()
        ),
        Ok((50, 150_040))
    );
}

#[test]
fn service_properties_are_complete_and_unambiguous() {
    let good =
        format!("ActiveState=active\nSubState=running\nMainPID=42\nInvocationID={INVOCATION}\n");
    assert_eq!(unit(&good).unwrap().pid, 42);
    for bad in [
        good.replace("active\n", "inactive\n"),
        good.replace("running", "exited"),
        good.replace("=42", "=0"),
        good.replace(INVOCATION, ""),
        format!("{good}MainPID=42\n"),
        good.replace("MainPID=42\n", ""),
        good.replace(INVOCATION, &"0".repeat(33)),
    ] {
        assert!(unit(&bad).is_err());
    }
}

#[test]
fn session_accepts_only_current_invocation_and_canonical_restart_counter() {
    for suffix in ["", "-1", "-18446744073709551615"] {
        assert!(session_matches(
            &format!("{INVOCATION}{suffix}"),
            INVOCATION
        ));
    }
    for suffix in ["-0", "-01", "-", "-+1", "-1-more", "-18446744073709551616"] {
        assert!(!session_matches(
            &format!("{INVOCATION}{suffix}"),
            INVOCATION
        ));
    }
    let mut observation = fixture(1_000_000, 1);
    change(&mut observation, |t| t.session_id = "old-invocation".into());
    assert_eq!(point(observation).err(), Some(Refusal::Session));
}

#[test]
fn service_restart_during_or_between_reads_is_incomplete() {
    let mut observation = fixture(1_000_000, 1);
    observation.after.pid += 1;
    assert_eq!(point(observation).err(), Some(Refusal::Unit));
    let mut later = point(fixture(1_150_000, 2)).unwrap();
    later.unit.invocation = "f".repeat(32);
    assert_eq!(
        pair(point(fixture(1_000_000, 1)).unwrap(), later),
        Err(Refusal::Progress)
    );
}

#[test]
fn unavailable_capture_and_malformed_timing_are_incomplete() {
    let mut observation = fixture(1_000_000, 1);
    change(&mut observation, |t| t.accepting_input = false);
    assert_eq!(point(observation).err(), Some(Refusal::Input));
    let mut observation = fixture(1_000_000, 1);
    change(&mut observation, |t| t.event = VoiceEvent::Scheduled);
    assert_eq!(point(observation).err(), Some(Refusal::Message));
    let mut observation = fixture(1_000_000, 1);
    observation.message.payload = b"{}".to_vec();
    assert_eq!(point(observation).err(), Some(Refusal::Message));
}

#[test]
fn exact_age_limit_future_and_other_boot_are_incomplete() {
    let mut observation = fixture(1_000_000, 1);
    observation.checked_us = 1_499_999;
    assert!(point(observation).is_ok());
    for at in [499_999, 1_000_051] {
        let mut observation = fixture(1_000_000, 1);
        change(&mut observation, |t| t.stamp.at_us = at);
        assert_eq!(point(observation).err(), Some(Refusal::Clock));
    }
    let mut observation = fixture(1_000_000, 1);
    observation.checked_us = 1_500_000;
    assert_eq!(point(observation).err(), Some(Refusal::Clock));
    for header in [false, true] {
        let mut observation = fixture(1_000_000, 1);
        if header {
            observation.message.header.clock = Some("old-boot".into());
        } else {
            change(&mut observation, |t| t.stamp.clock_id = "old-boot".into());
        }
        assert_eq!(point(observation).err(), Some(Refusal::Clock));
    }
}

#[test]
fn wrong_envelope_is_incomplete() {
    for field in 0..6 {
        let mut observation = fixture(1_000_000, 1);
        let h = &mut observation.message.header;
        match field {
            0 => h.source = "other".into(),
            1 => h.type_name = None,
            2 => h.kind = Kind::Event,
            3 => h.expires_ms = None,
            4 => h.seq = 0,
            _ => h.enc = "other".into(),
        }
        assert_eq!(point(observation).err(), Some(Refusal::Message));
    }
}

#[test]
fn duplicate_reversed_and_replaced_publisher_are_incomplete() {
    for field in 0..6 {
        let mut second = point(fixture(1_150_000, 2)).unwrap();
        match field {
            0 => second.sequence = 1,
            1 => second.timing.stamp.sequence = 1,
            2 => second.timing.stamp.at_us = 1_000_000,
            3 => second.publisher = "f".repeat(16),
            4 => second.timing.session_id.push_str("-1"),
            _ => second.timing.stamp.at_us = 1_000_050,
        }
        assert_eq!(
            pair(point(fixture(1_000_000, 1)).unwrap(), second),
            Err(Refusal::Progress)
        );
    }
}

#[test]
fn clock_reversal_and_total_span_are_incomplete() {
    let mut observation = fixture(1_000_000, 1);
    observation.started_us = observation.checked_us + 1;
    assert_eq!(point(observation).err(), Some(Refusal::Clock));
    assert_eq!(
        pair(
            point(fixture(1_000_000, 1)).unwrap(),
            point(fixture(3_000_000, 2)).unwrap()
        ),
        Err(Refusal::Clock)
    );
}

struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Self {
        static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nonce = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "voice-ready-{}-{nonce}-{}",
            std::process::id(),
            lamp_ipc::monotonic_us()
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn bus(&self) -> Bus {
        Bus::new(&self.0)
            .unwrap()
            .clocks(|| 1, || 1_100_000)
            .boot_id(Some("boot-fixture"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn tree(path: &std::path::Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(path).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            found.extend(tree(&entry.path()));
        } else {
            found.insert(entry.path(), std::fs::read(entry.path()).unwrap());
        }
    }
    found
}

#[test]
fn real_bus_read_brackets_identity_and_keeps_all_files_unchanged() {
    let scratch = Scratch::new();
    let bus = scratch.bus();
    let observation = fixture(1_000_000, 1);
    let timing: VoiceTiming = observation.message.parse().unwrap();
    let mut publisher = bus
        .publisher_declared(VoiceTiming::TOPIC, &VoiceTiming::declaration(), "voice")
        .unwrap();
    publisher.publish_json(1_000_000, &timing).unwrap();
    let before = tree(&scratch.0);
    let mut reads = 0;
    let got = observe(&bus, || {
        reads += 1;
        // The second read occurs after latest was consumed.
        Ok(observation.before.clone())
    })
    .unwrap();
    assert_eq!(reads, 2);
    assert_eq!(got.timing.stamp.at_us, 1_000_000);
    assert_eq!(tree(&scratch.0), before);

    reads = 0;
    let result = observe(&bus, || {
        reads += 1;
        let mut unit = observation.before.clone();
        if reads == 2 {
            unit.pid += 1;
        }
        Ok(unit)
    });
    assert_eq!(result.err(), Some(Refusal::Unit));
    assert_eq!(tree(&scratch.0), before);
}

#[test]
fn missing_bus_and_failed_identity_reads_remain_incomplete() {
    let scratch = Scratch::new();
    let bus = scratch.bus();
    let expected = fixture(1_000_000, 1).before;
    assert_eq!(
        observe(&bus, || Ok(expected.clone())).err(),
        Some(Refusal::Read)
    );
    assert_eq!(
        observe(&bus, || Err(Refusal::Read)).err(),
        Some(Refusal::Read)
    );
    assert!(tree(&scratch.0).is_empty());
}
