//! Feedback's bounded schema and strict reader on real, private bus roots.
use lamp_bus::{Bus, Declaration, Header, Kind, Message, Publisher, Subscriber};
use lamp_msgs::{
    Feedback, FeedbackActionSource, FeedbackKind, FeedbackSource, FeedbackTarget, declaration_of,
    feedback_topics, first_topics,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

const WAIT: Duration = Duration::from_secs(5);
const COORDINATOR: &str = "0123456789abcdef0123456789abcdef";
const NEXT_COORDINATOR: &str = "fedcba9876543210fedcba9876543210";
const ACTION_BOOT: &str = "0123456789abcdef";
const NEXT_ACTION_BOOT: &str = "fedcba9876543210";
const FEEDBACK_BOOT: &str = "1111222233334444";
const KINDS: [(FeedbackKind, &str); 4] = [
    (FeedbackKind::ThumbsUp, "thumbs_up"),
    (FeedbackKind::ThumbsDown, "thumbs_down"),
    (FeedbackKind::Correction, "correction"),
    (FeedbackKind::Stop, "stop"),
];
const ACTION_SOURCES: [(FeedbackActionSource, &str); 6] = [
    (FeedbackActionSource::Actions, "actions"),
    (FeedbackActionSource::BodyMood, "body_mood"),
    (FeedbackActionSource::BodyGaze, "body_gaze"),
    (FeedbackActionSource::Tasks, "tasks"),
    (FeedbackActionSource::Say, "say"),
    (FeedbackActionSource::Control, "control"),
];

/// Short, distinct roots avoid Unix socket path limits and parallel-test races.
struct Root(PathBuf);

impl Root {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = PathBuf::from("/tmp").join(format!(
            "fb{:x}-{:x}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn bus(&self) -> Bus {
        Bus::new(&self.0)
            .unwrap()
            .lease(Duration::from_secs(60))
            .rescan_every(Duration::ZERO)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn request(coordinator_boot: &str, request_id: u64) -> FeedbackTarget {
    FeedbackTarget::Request {
        coordinator_boot: coordinator_boot.into(),
        request_id,
    }
}

fn action(source: FeedbackActionSource, publisher_boot: &str, request_id: u64) -> FeedbackTarget {
    FeedbackTarget::Action {
        source,
        publisher_boot: publisher_boot.into(),
        request_id,
    }
}

fn feedback(target: FeedbackTarget) -> Feedback {
    Feedback {
        kind: FeedbackKind::Correction,
        source: FeedbackSource::Voice,
        target,
    }
}

fn message(value: &Feedback) -> Message {
    Message {
        header: Header {
            topic: Feedback::TOPIC.into(),
            kind: Kind::Event,
            enc: lamp_bus::JSON.into(),
            type_name: Some(Feedback::TYPE.into()),
            source: "voice".into(),
            boot: FEEDBACK_BOOT.into(),
            seq: 1,
            at_us: 10,
            at_unix_ms: 1000,
            expires_ms: None,
            clock: None,
        },
        payload: serde_json::to_vec(value).unwrap(),
        gap: 0,
        publisher_restarted: false,
        expired: false,
    }
}

fn subscribe(bus: &Bus) -> Subscriber {
    bus.subscribe_typed(Feedback::TOPIC, "t", Feedback::TYPE)
        .unwrap()
}

fn publisher(bus: &Bus, source: &str) -> Publisher {
    bus.publisher_declared(Feedback::TOPIC, &Feedback::declaration(), source)
        .unwrap()
}

/// Finite traffic is read after each send so a full queue cannot hide a case.
fn transmit(publisher: &mut Publisher, reader: &mut Subscriber, payload: &[u8]) -> Message {
    let sent = publisher
        .publish_bytes(10, lamp_bus::JSON, payload)
        .unwrap();
    assert_eq!((sent.delivered, sent.dropped, sent.removed), (1, 0, 0));
    reader.recv(WAIT).unwrap().expect("one feedback event")
}

fn roundtrip(publisher: &mut Publisher, reader: &mut Subscriber, value: &Feedback) -> Message {
    let received = transmit(publisher, reader, &serde_json::to_vec(value).unwrap());
    assert_eq!(Feedback::from_message(&received).unwrap(), *value);
    received
}

#[test]
fn feedback_is_an_optional_v1_event_without_retention_or_cadence() {
    assert_eq!(Feedback::TYPE, "lamp_msgs/Feedback");
    assert_eq!(Feedback::TOPIC, "feedback/given");
    assert_eq!(Feedback::VERSION, 1);
    assert_eq!(Feedback::MAX_BYTES, 512);
    let declared = Feedback::declaration();
    assert_eq!(declared.type_name, Feedback::TYPE);
    assert_eq!(declared.version, 1);
    assert_eq!(declared.kind, Kind::Event);
    assert_eq!(declared.period_ms, None);
    assert_eq!(declared.lifespan_ms, None);
    assert_eq!(feedback_topics(), vec![(Feedback::TOPIC, declared.clone())]);
    assert_eq!(declaration_of(Feedback::TOPIC), Some(declared));
    assert_eq!(first_topics().len(), 17);
    assert!(
        first_topics()
            .iter()
            .all(|(name, _)| *name != Feedback::TOPIC)
    );
}

#[test]
fn every_kind_source_and_target_serializes_only_the_contract_fields() {
    for (kind, kind_name) in KINDS {
        for (source, source_name) in [
            (FeedbackSource::Voice, "voice"),
            (FeedbackSource::App, "app"),
        ] {
            let mut targets = vec![(
                request(COORDINATOR, u64::MAX),
                json!({"kind":"request", "coordinator_boot":COORDINATOR, "request_id":u64::MAX}),
            )];
            for (action_source, action_name) in ACTION_SOURCES {
                targets.push((
                    action(action_source, ACTION_BOOT, u64::MAX),
                    json!({"kind":"action", "source":action_name, "publisher_boot":ACTION_BOOT, "request_id":u64::MAX}),
                ));
            }
            for (target, expected_target) in targets {
                let value = Feedback {
                    kind,
                    source,
                    target,
                };
                value.check().unwrap();
                let wire = serde_json::to_vec(&value).unwrap();
                assert!(wire.len() <= Feedback::MAX_BYTES);
                assert_eq!(
                    serde_json::from_slice::<Value>(&wire).unwrap(),
                    json!({"kind":kind_name, "source":source_name, "target":expected_target})
                );
                assert_eq!(serde_json::from_slice::<Feedback>(&wire).unwrap(), value);
            }
        }
    }
}

#[test]
fn constructed_targets_require_their_own_boot_format_and_positive_ids() {
    for boot in [
        "",
        ACTION_BOOT,
        "00000000000000000000000000000000",
        "0123456789ABCDEF0123456789ABCDEF",
        "g123456789abcdef0123456789abcdef",
        "0123456789abcdef0123456789abcde",
        "0123456789abcdef0123456789abcdef0",
        "01234567-89ab-cdef-0123-456789abcdef",
        "éééééééééééééééé",
    ] {
        let invalid = feedback(request(boot, 1));
        assert_eq!(invalid.check().unwrap_err().0, "invalid feedback target");
    }
    for boot in [
        "",
        COORDINATOR,
        "0123456789ABCDEF",
        "g123456789abcdef",
        "0123456789abcde",
        "0123456789abcdef0",
        "éééééééé",
    ] {
        assert!(
            feedback(action(FeedbackActionSource::Actions, boot, 1))
                .check()
                .is_err()
        );
    }
    for target in [
        request(COORDINATOR, 0),
        action(FeedbackActionSource::Actions, ACTION_BOOT, 0),
    ] {
        assert!(feedback(target).check().is_err());
    }
    for id in [1, u64::MAX] {
        feedback(request("00000000000000000000000000000001", id))
            .check()
            .unwrap();
        // Unlike the coordinator's BootId, the bus's opaque token can be zero.
        feedback(action(
            FeedbackActionSource::Actions,
            "0000000000000000",
            id,
        ))
        .check()
        .unwrap();
    }
}

#[test]
fn every_required_field_rejects_missing_and_null_values_on_the_bus() {
    let root = Root::new();
    let bus = root.bus();
    let mut reader = subscribe(&bus);
    let mut writer = publisher(&bus, "voice");
    for target in [
        request(COORDINATOR, 1),
        action(FeedbackActionSource::Actions, ACTION_BOOT, 1),
    ] {
        let original = serde_json::to_value(feedback(target)).unwrap();
        let target_fields: Vec<String> = original["target"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        for (nested, fields) in [
            (false, vec!["kind".into(), "source".into(), "target".into()]),
            (true, target_fields),
        ] {
            for field in fields {
                for null in [false, true] {
                    let mut bad = original.clone();
                    let object = if nested {
                        bad["target"].as_object_mut().unwrap()
                    } else {
                        bad.as_object_mut().unwrap()
                    };
                    if null {
                        object.insert(field.clone(), Value::Null);
                    } else {
                        object.remove(&field);
                    }
                    assert!(serde_json::from_value::<Feedback>(bad.clone()).is_err());
                    let received =
                        transmit(&mut writer, &mut reader, &serde_json::to_vec(&bad).unwrap());
                    assert_eq!(
                        Feedback::from_message(&received).unwrap_err().0,
                        "invalid feedback payload"
                    );
                }
            }
        }
    }
}

#[test]
fn unknown_enum_values_are_rejected_without_echoing_supplied_words() {
    let root = Root::new();
    let bus = root.bus();
    let mut reader = subscribe(&bus);
    let mut writer = publisher(&bus, "voice");
    let original = serde_json::to_value(feedback(action(
        FeedbackActionSource::Actions,
        ACTION_BOOT,
        1,
    )))
    .unwrap();
    for path in ["/kind", "/source", "/target/kind", "/target/source"] {
        for unknown in ["private-unrecognized-words", "UNKNOWN", "", "ThumbsUp"] {
            let mut bad = original.clone();
            *bad.pointer_mut(path).unwrap() = json!(unknown);
            assert!(serde_json::from_value::<Feedback>(bad.clone()).is_err());
            let received = transmit(&mut writer, &mut reader, &serde_json::to_vec(&bad).unwrap());
            assert_eq!(
                Feedback::from_message(&received).unwrap_err().to_string(),
                "invalid feedback payload"
            );
        }
    }
}

#[test]
fn malformed_json_invalid_ids_and_boots_are_rejected_on_the_bus() {
    let root = Root::new();
    let bus = root.bus();
    let mut reader = subscribe(&bus);
    let mut writer = publisher(&bus, "voice");
    for payload in [
        b"".as_slice(),
        b"{",
        b"null",
        b"[]",
        b"true",
        b"\xff",
        b"{} {}",
    ] {
        let received = transmit(&mut writer, &mut reader, payload);
        assert_eq!(
            Feedback::from_message(&received).unwrap_err().0,
            "invalid feedback payload"
        );
    }
    for target in [
        request(COORDINATOR, 1),
        action(FeedbackActionSource::Actions, ACTION_BOOT, 1),
    ] {
        let original = serde_json::to_value(feedback(target)).unwrap();
        for bad_id in [
            json!(0),
            json!(-1),
            json!(1.5),
            json!("1"),
            json!(true),
            json!(18446744073709551616.0_f64),
        ] {
            let mut bad = original.clone();
            bad["target"]["request_id"] = bad_id;
            let received = transmit(&mut writer, &mut reader, &serde_json::to_vec(&bad).unwrap());
            assert!(Feedback::from_message(&received).is_err());
        }
        let boot_field = if original["target"]["kind"] == "request" {
            "coordinator_boot"
        } else {
            "publisher_boot"
        };
        for bad_boot in [json!("bad-private-boot"), json!(3), json!(false), json!([])] {
            let mut bad = original.clone();
            bad["target"][boot_field] = bad_boot;
            let received = transmit(&mut writer, &mut reader, &serde_json::to_vec(&bad).unwrap());
            let error = Feedback::from_message(&received).unwrap_err();
            assert!(!error.0.contains("bad-private-boot"));
        }
    }
}

#[test]
fn additive_fields_are_ignored_at_both_levels_and_never_forwarded() {
    let root = Root::new();
    let bus = root.bus();
    let mut reader = subscribe(&bus);
    let mut writer = publisher(&bus, "voice");
    for target in [
        request(COORDINATOR, 1),
        action(FeedbackActionSource::Tasks, ACTION_BOOT, 1),
    ] {
        let expected = feedback(target);
        let mut extra = serde_json::to_value(&expected).unwrap();
        extra["future"] = json!({"text":"private-top-level-sentinel"});
        extra["target"]["future"] = json!({"text":"private-nested-sentinel"});
        assert_eq!(
            serde_json::from_value::<Feedback>(extra.clone()).unwrap(),
            expected
        );
        let received = transmit(
            &mut writer,
            &mut reader,
            &serde_json::to_vec(&extra).unwrap(),
        );
        let parsed = Feedback::from_message(&received).unwrap();
        assert_eq!(parsed, expected);
        assert_eq!(
            serde_json::to_value(&parsed).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
        assert!(!serde_json::to_string(&parsed).unwrap().contains("private"));
    }
}

#[test]
fn payload_bound_counts_all_bytes_before_json_parsing() {
    let root = Root::new();
    let bus = root.bus();
    let mut reader = subscribe(&bus);
    let mut writer = publisher(&bus, "voice");
    let expected = feedback(request(COORDINATOR, 1));
    let mut exact = serde_json::to_vec(&expected).unwrap();
    exact.resize(Feedback::MAX_BYTES, b' ');
    let received = transmit(&mut writer, &mut reader, &exact);
    assert_eq!(Feedback::from_message(&received).unwrap(), expected);
    exact.push(b' ');
    // This is valid JSON; it must still be rejected for its raw byte count.
    assert_eq!(
        serde_json::from_slice::<Feedback>(&exact).unwrap(),
        expected
    );
    let received = transmit(&mut writer, &mut reader, &exact);
    assert_eq!(
        Feedback::from_message(&received).unwrap_err().0,
        "invalid feedback envelope"
    );
    let received = transmit(
        &mut writer,
        &mut reader,
        &vec![b'!'; Feedback::MAX_BYTES + 1],
    );
    assert_eq!(
        Feedback::from_message(&received).unwrap_err().0,
        "invalid feedback envelope"
    );
    let mut extra = serde_json::to_value(&expected).unwrap();
    extra["future"] = json!("é".repeat(Feedback::MAX_BYTES));
    let received = transmit(
        &mut writer,
        &mut reader,
        &serde_json::to_vec(&extra).unwrap(),
    );
    assert_eq!(
        Feedback::from_message(&received).unwrap_err().0,
        "invalid feedback envelope"
    );
}

#[test]
fn synthetic_messages_cannot_bypass_topic_type_kind_encoding_or_header_identity() {
    let original = message(&feedback(request(COORDINATOR, 1)));
    Feedback::from_message(&original).unwrap();
    for change in 0..13 {
        let mut bad = original.clone();
        match change {
            0 => bad.header.topic = "feedback/other".into(),
            1 => bad.header.kind = Kind::Latest,
            2 => bad.header.enc = "JSON".into(),
            3 => bad.header.type_name = None,
            4 => bad.header.type_name = Some("lamp_msgs/Other".into()),
            5 => bad.header.seq = 0,
            6 => bad.header.boot = COORDINATOR.into(),
            7 => bad.header.boot = "0123456789ABCDEF".into(),
            8 => bad.header.boot = "g123456789abcdef".into(),
            9 => bad.header.boot = "éééééééé".into(),
            10 => bad.header.expires_ms = Some(1),
            11 => bad.expired = true,
            12 => bad.header.boot.clear(),
            _ => unreachable!(),
        }
        assert_eq!(
            Feedback::from_message(&bad).unwrap_err().0,
            "invalid feedback envelope",
            "mutation {change}"
        );
    }
    // Counts and timestamps belong to the event, not the target. No subtraction
    // or increment is needed, even at u64::MAX.
    let mut upper = original;
    upper.header.seq = u64::MAX;
    upper.header.boot = "0000000000000000".into();
    Feedback::from_message(&upper).unwrap();
}

#[test]
fn every_kind_source_and_target_roundtrips_on_a_real_bus() {
    let root = Root::new();
    let bus = root.bus();
    let mut reader = subscribe(&bus);
    for (source, header_source) in [
        (FeedbackSource::Voice, "voice"),
        (FeedbackSource::App, "app"),
    ] {
        let mut writer = publisher(&bus, header_source);
        assert_eq!(writer.declaration(), Some(&Feedback::declaration()));
        assert_eq!(
            bus.declaration(Feedback::TOPIC).unwrap(),
            Some(Feedback::declaration())
        );
        for (kind, _) in KINDS {
            for target in [
                request(COORDINATOR, 1),
                action(FeedbackActionSource::Actions, ACTION_BOOT, 1),
            ] {
                let expected = Feedback {
                    kind,
                    source,
                    target,
                };
                let received = roundtrip(&mut writer, &mut reader, &expected);
                assert_eq!(received.header.topic, Feedback::TOPIC);
                assert_eq!(received.header.type_name.as_deref(), Some(Feedback::TYPE));
                assert_eq!(received.header.kind, Kind::Event);
                assert_eq!(received.header.enc, lamp_bus::JSON);
                assert_eq!(received.header.source, header_source);
                assert_eq!(received.header.boot, writer.boot());
                assert_eq!(received.header.expires_ms, None);
                assert!(received.header.seq > 0);
                assert!(bus.latest(Feedback::TOPIC).unwrap().is_none());
            }
        }
        assert_eq!(writer.totals().published, 8);
    }
}

#[test]
fn only_matching_fixed_producers_pass_and_replay_keeps_its_historical_target() {
    let root = Root::new();
    let bus = root.bus();
    let mut reader = subscribe(&bus);
    for header_source in [
        "voice",
        "app",
        "cloud",
        "replay",
        "unknown",
        "voice_copy",
        "actions",
    ] {
        let mut writer = publisher(&bus, header_source);
        for (source, expected_source) in [
            (FeedbackSource::Voice, "voice"),
            (FeedbackSource::App, "app"),
        ] {
            for target in [
                request(COORDINATOR, 1),
                action(FeedbackActionSource::Tasks, ACTION_BOOT, 1),
            ] {
                let expected = Feedback {
                    source,
                    ..feedback(target)
                };
                let received = transmit(
                    &mut writer,
                    &mut reader,
                    &serde_json::to_vec(&expected).unwrap(),
                );
                // Raw recordings/replays remain decodable offline; a live
                // reader must still reject a replay publisher's provenance.
                assert_eq!(received.parse::<Feedback>().unwrap(), expected);
                if header_source == expected_source {
                    assert_eq!(Feedback::from_message(&received).unwrap(), expected);
                } else {
                    assert_eq!(
                        Feedback::from_message(&received).unwrap_err().0,
                        "invalid feedback source"
                    );
                }
            }
        }
    }
    // An otherwise valid real packet with a different encoding is refused.
    let mut writer = publisher(&bus, "voice");
    let expected = feedback(request(COORDINATOR, 1));
    let sent = writer
        .publish_bytes(10, "text", &serde_json::to_vec(&expected).unwrap())
        .unwrap();
    assert_eq!(sent.delivered, 1);
    let received = reader.recv(WAIT).unwrap().expect("wrong encoding packet");
    assert_eq!(
        Feedback::from_message(&received).unwrap_err().0,
        "invalid feedback envelope"
    );
}

#[test]
fn targets_remain_distinct_across_namespaces_and_original_publisher_restarts() {
    let root = Root::new();
    let bus = root.bus();
    let mut reader = subscribe(&bus);
    let mut writer = publisher(&bus, "voice");
    let targets = [
        request(COORDINATOR, 1),
        request(NEXT_COORDINATOR, 1),
        action(FeedbackActionSource::Actions, ACTION_BOOT, 1),
        action(FeedbackActionSource::Tasks, ACTION_BOOT, 1),
        action(FeedbackActionSource::Actions, NEXT_ACTION_BOOT, 1),
    ];
    let mut received_targets = Vec::new();
    for target in targets {
        let expected = feedback(target);
        let received = roundtrip(&mut writer, &mut reader, &expected);
        assert_ne!(received.header.boot, ACTION_BOOT);
        assert_ne!(received.header.boot, NEXT_ACTION_BOOT);
        received_targets.push(Feedback::from_message(&received).unwrap().target);
    }
    for (index, target) in received_targets.iter().enumerate() {
        assert!(
            received_targets[..index]
                .iter()
                .all(|earlier| earlier != target)
        );
    }
    let expected = feedback(request(COORDINATOR, 1));
    let before = roundtrip(&mut writer, &mut reader, &expected);
    drop(writer);
    let mut restarted = publisher(&bus, "voice");
    let after = roundtrip(&mut restarted, &mut reader, &expected);
    assert_ne!(before.header.boot, after.header.boot);
    assert_eq!(after.header.seq, 1);
    assert!(after.publisher_restarted);
    // A restarted feedback/voice worker does not replace the original
    // coordinator target with its own bus publisher's boot.
    assert_eq!(
        Feedback::from_message(&before).unwrap().target,
        Feedback::from_message(&after).unwrap().target
    );
}

#[test]
fn late_subscribers_receive_no_latched_feedback() {
    let root = Root::new();
    let bus = root.bus();
    let mut writer = publisher(&bus, "voice");
    let expected = feedback(request(COORDINATOR, 1));
    assert_eq!(writer.publish_json(10, &expected).unwrap().delivered, 0);
    assert!(bus.latest(Feedback::TOPIC).unwrap().is_none());
    let mut late = subscribe(&bus);
    assert!(late.recv(Duration::from_millis(30)).unwrap().is_none());
    let received = roundtrip(&mut writer, &mut late, &expected);
    assert_eq!(received.header.seq, 2);
    assert!(bus.latest(Feedback::TOPIC).unwrap().is_none());
    let mut later = bus
        .subscribe_typed(Feedback::TOPIC, "later", Feedback::TYPE)
        .unwrap();
    assert!(later.recv(Duration::from_millis(30)).unwrap().is_none());
}

#[test]
fn incompatible_declarations_and_undeclared_generic_packets_are_not_feedback() {
    let root = Root::new();
    let bus = root.bus();
    let mut reader = subscribe(&bus);
    // A typed subscriber may precede the first declaration. Generic JSON is
    // delivered for old bus compatibility, but the Feedback reader rejects it.
    assert!(bus.declaration(Feedback::TOPIC).unwrap().is_none());
    let mut generic = bus
        .publisher(Feedback::TOPIC, Kind::Event, "voice")
        .unwrap();
    let expected = feedback(request(COORDINATOR, 1));
    let received = transmit(
        &mut generic,
        &mut reader,
        &serde_json::to_vec(&expected).unwrap(),
    );
    assert_eq!(received.header.type_name, None);
    assert_eq!(received.parse::<Feedback>().unwrap(), expected);
    assert_eq!(
        Feedback::from_message(&received).unwrap_err().0,
        "invalid feedback envelope"
    );
    drop(generic);
    let mut declared = publisher(&bus, "voice");
    roundtrip(&mut declared, &mut reader, &expected);
    for incompatible in [
        Declaration::new("lamp_msgs/Other", 1, Kind::Event),
        Declaration::new(Feedback::TYPE, 1, Kind::Latest),
    ] {
        let error = bus
            .publisher_declared(Feedback::TOPIC, &incompatible, "voice")
            .err()
            .expect("incompatible declaration");
        assert_eq!(error.kind(), ErrorKind::InvalidData);
    }
    assert_eq!(
        bus.declaration(Feedback::TOPIC).unwrap(),
        Some(Feedback::declaration())
    );
}
