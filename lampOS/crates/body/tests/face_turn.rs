//! Synthetic bus-to-final-target evidence; these numbers are not calibration.
use lamp_body::face_turn::{Binding, Envelope, Episode, Inbox};
use lamp_bus::Bus;
use lamp_msgs::{
    CallAdmission, CallAdmissionEvent, ClockStamp, FaceEpoch, FaceEvidence, FaceEvidenceFace,
    MicrophonePrivacy,
};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

#[test]
fn admitted_call_gets_one_post_call_face_then_permanently_stops() {
    let root = std::path::Path::new("/tmp").join(format!("face-turn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let clock = Arc::new(AtomicU64::new(100_000));
    let read_clock = clock.clone();
    let bus = Bus::new(&root)
        .unwrap()
        .boot_id(Some("synthetic-boot"))
        .clocks(|| 1000, move || read_clock.load(Ordering::Relaxed));
    let mut input = Inbox::on(
        &bus,
        Some(Binding {
            unit: "synthetic".into(),
            measured_at: "synthetic".into(),
            calibration_id: "synthetic".into(),
            camera_binding: "synthetic".into(),
            device: "/synthetic".into(),
            standing_pose: [1000, 1000, 2000, 1000, 1000],
            pitch: 1100,
            pitch_bounds: [900, 1200],
            yaw_bounds: [1800, 2200],
            yaw_mapping: 100,
        }),
    )
    .unwrap();
    let mut privacy = bus
        .publisher_declared(
            MicrophonePrivacy::TOPIC,
            &MicrophonePrivacy::declaration(),
            "voice",
        )
        .unwrap();
    assert!(privacy.stamp_monotonic_clock());
    let mut privacy_seq = 0;
    let mut permit = |at_us| {
        privacy_seq += 1;
        privacy
            .publish_json(
                at_us,
                &MicrophonePrivacy {
                    stamp: ClockStamp {
                        clock_id: "synthetic-boot".into(),
                        at_us,
                        sequence: privacy_seq,
                    },
                    session_id: privacy.boot().into(),
                    controller_boot: "11111111111111111111111111111111".into(),
                    microphone_generation: 1,
                    observed_us: at_us,
                    expires_at_us: at_us + 50_000,
                    permitted: true,
                    physical_muted: Some(false),
                    no_slide: false,
                },
            )
            .unwrap();
    };
    permit(100_000);
    let mut eyes = bus
        .publisher_declared(FaceEvidence::TOPIC, &FaceEvidence::declaration(), "eyes")
        .unwrap();
    let mut voice = bus
        .publisher_declared(CallAdmission::TOPIC, &CallAdmission::declaration(), "voice")
        .unwrap();
    assert!(eyes.stamp_monotonic_clock());
    assert!(voice.stamp_monotonic_clock());
    let eyes_boot = eyes.boot().to_owned();
    let face = |at_us, sequence, x| FaceEvidence {
        capture: ClockStamp {
            clock_id: "synthetic-boot".into(),
            at_us,
            sequence,
        },
        epoch_started_us: 1,
        ready_us: at_us,
        eyes_epoch: format!("{eyes_boot}/1"),
        face_count: 1,
        face: Some(FaceEvidenceFace { x, y: 0.5 }),
    };
    let before = face(90_000, 1, 1.0);
    let mut epochs = bus
        .publisher_declared(FaceEpoch::TOPIC, &FaceEpoch::declaration(), "eyes")
        .unwrap();
    assert!(epochs.stamp_monotonic_clock());
    epochs
        .publish_json(
            1,
            &FaceEpoch {
                camera_binding: "synthetic".into(),
                stamp: ClockStamp {
                    clock_id: "synthetic-boot".into(),
                    at_us: 1,
                    sequence: 1,
                },
                eyes_epoch: before.eyes_epoch.clone(),
                open: true,
                opened_us: None,
            },
        )
        .unwrap();
    eyes.publish_json(90_000, &before).unwrap();
    let mut episode = Episode::default();
    let envelope = Envelope {
        safe: true,
        settled: true,
        current: [1000.0, 2000.0],
        hold: [1000.0, 2000.0],
        home_yaw: 2000.0,
        low: [900.0, 1800.0],
        high: [1200.0, 2200.0],
    };
    let _ = episode.step(input.poll(100_000), envelope);
    voice
        .publish_json(
            100_000,
            &CallAdmission {
                stamp: ClockStamp {
                    clock_id: "synthetic-boot".into(),
                    at_us: 100_000,
                    sequence: 1,
                },
                session_id: voice.boot().into(),
                request: 1,
                event: CallAdmissionEvent::HeyLamp,
            },
        )
        .unwrap();
    let target = episode.step(input.poll(100_000), envelope).unwrap();
    assert_eq!(target, [1100.0, 2000.0]);
    let after = FaceEvidence {
        capture: ClockStamp {
            at_us: 110_000,
            sequence: 2,
            ..before.capture.clone()
        },
        ready_us: 110_000,
        ..before.clone()
    };
    clock.store(110_000, Ordering::Relaxed);
    eyes.publish_json(110_000, &after).unwrap();
    let pitched = Envelope {
        settled: false,
        current: [1050.0, 2000.0],
        hold: [1050.0, 2000.0],
        ..envelope
    };
    let turned = episode.step(input.poll(110_000), pitched).unwrap();
    assert_eq!(turned, [1100.0, 2070.0]);
    let next = FaceEvidence {
        capture: ClockStamp {
            at_us: 120_000,
            sequence: 3,
            ..after.capture.clone()
        },
        face: Some(FaceEvidenceFace { x: 0.0, y: 0.5 }),
        ready_us: 120_000,
        ..after
    };
    clock.store(120_000, Ordering::Relaxed);
    eyes.publish_json(120_000, &next).unwrap();
    assert_eq!(episode.step(input.poll(120_000), pitched), Some(turned));
    assert_eq!(
        episode.step(input.poll(600_000), pitched),
        Some(pitched.hold)
    );
    assert!(episode.holding());
    assert_eq!(
        episode.step(input.poll(600_001), pitched),
        Some(pitched.hold)
    );
    drop(input);
    drop(eyes);
    drop(voice);
    drop(bus);
    std::fs::remove_dir_all(root).unwrap();
}
