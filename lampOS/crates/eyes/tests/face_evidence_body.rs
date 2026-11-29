//! Real producer and serialized bus into the body consumer. All counts and
//! calibration below are synthetic controls, never a physical lamp binding.
use lamp_body::face_turn::{Binding, Envelope, Episode, Inbox};
use lamp_bus::Bus;
use lamp_camera::{DriverTimestamp, TimestampDomain, TimestampPoint};
use lamp_eyes::{
    face_evidence::{Capture, Open, Producer},
    faces::Face,
};
use lamp_msgs::{CallAdmission, CallAdmissionEvent, ClockStamp, MicrophonePrivacy};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

#[test]
fn captured_face_reaches_body_once_through_the_actual_producer() {
    let root = std::path::PathBuf::from(format!("/tmp/feb-{}", std::process::id()));
    let clock = Arc::new(AtomicU64::new(90_000));
    let clock_read = clock.clone();
    let bus = Bus::new(&root)
        .unwrap()
        .boot_id(Some("synthetic-boot"))
        .clocks(|| 1_000, move || clock_read.load(Ordering::SeqCst));
    let mut inbox = Inbox::on(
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
    let mut producer = Producer::on(&bus, true, Some("synthetic-boot"))
        .unwrap()
        .unwrap();
    let mut voice = bus
        .publisher_declared(CallAdmission::TOPIC, &CallAdmission::declaration(), "voice")
        .unwrap();
    assert!(voice.stamp_monotonic_clock());
    let mut privacy = bus
        .publisher_declared(
            MicrophonePrivacy::TOPIC,
            &MicrophonePrivacy::declaration(),
            "voice",
        )
        .unwrap();
    assert!(privacy.stamp_monotonic_clock());
    let mut privacy_sequence = 0;
    let mut permit = |now| {
        privacy_sequence += 1;
        privacy
            .publish_json(
                now,
                &MicrophonePrivacy {
                    stamp: ClockStamp {
                        clock_id: "synthetic-boot".into(),
                        at_us: now,
                        sequence: privacy_sequence,
                    },
                    session_id: privacy.boot().into(),
                    controller_boot: "11111111111111111111111111111111".into(),
                    microphone_generation: 1,
                    observed_us: now,
                    expires_at_us: now + 50_000,
                    permitted: true,
                    physical_muted: Some(false),
                    no_slide: false,
                },
            )
            .unwrap();
    };
    let open = Open {
        at_us: 1_000,
        epoch: 1,
        hold: Some(1),
    };
    assert!(producer.opened("synthetic", open, Some(1)).unwrap());
    let capture = |at_us, sequence| Capture {
        timestamp: Some(DriverTimestamp {
            micros: at_us,
            domain: TimestampDomain::HostMonotonic,
            point: TimestampPoint::StartOfExposure,
        }),
        sequence,
        epoch: 1,
        hold: Some(1),
    };
    // Establish the source generation without proposing any face.
    assert!(
        producer
            .saw(capture(90_000, 1), open, Some(1), &[], (100, 100), 90_000)
            .unwrap()
    );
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
    assert!(episode.step(inbox.poll(90_000), envelope).is_none());
    clock.store(100_000, Ordering::SeqCst);
    permit(100_000);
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
    assert_eq!(
        episode.step(inbox.poll(100_000), envelope),
        Some([1100.0, 2000.0])
    );
    let face = Face {
        score: 0.9,
        x: 80.0,
        y: 40.0,
        width: 20.0,
        height: 20.0,
        marks: [(0.0, 0.0); 5],
    };
    clock.store(110_000, Ordering::SeqCst);
    assert!(
        producer
            .saw(
                capture(105_000, 2),
                open,
                Some(1),
                &[face],
                (100, 100),
                110_000
            )
            .unwrap()
    );
    let pitched = Envelope {
        settled: false,
        current: [1050.0, 2000.0],
        hold: [1050.0, 2000.0],
        ..envelope
    };
    let locked = episode
        .step(inbox.poll(110_000), pitched)
        .expect("actual capture accepted by body");
    assert_eq!(locked[0], 1100.0);
    assert!(locked[1] > 2000.0 && locked[1] <= 2200.0, "{locked:?}");
    // A later opposite face is not a new invitation to keep tracking.
    clock.store(120_000, Ordering::SeqCst);
    assert!(
        producer
            .saw(
                capture(115_000, 3),
                open,
                Some(1),
                &[Face { x: 0.0, ..face }],
                (100, 100),
                120_000
            )
            .unwrap()
    );
    assert_eq!(episode.step(inbox.poll(120_000), pitched), Some(locked));
    clock.store(600_000, Ordering::SeqCst);
    permit(600_000);
    let holding = Envelope {
        hold: locked,
        ..pitched
    };
    assert_eq!(episode.step(inbox.poll(600_000), holding), Some(locked));
    assert!(episode.holding());

    // A fresh episode with no face before its pitch settles must never
    // add a second yaw motion when an actual later detection arrives.
    clock.store(700_000, Ordering::SeqCst);
    permit(700_000);
    assert!(
        producer
            .saw(capture(700_000, 4), open, Some(1), &[], (100, 100), 700_000)
            .unwrap()
    );
    voice
        .publish_json(
            700_000,
            &CallAdmission {
                stamp: ClockStamp {
                    clock_id: "synthetic-boot".into(),
                    at_us: 700_000,
                    sequence: 2,
                },
                session_id: voice.boot().into(),
                request: 2,
                event: CallAdmissionEvent::HeyLamp,
            },
        )
        .unwrap();
    assert_eq!(
        episode.step(inbox.poll(700_000), envelope),
        Some([1100.0, 2000.0])
    );
    clock.store(710_000, Ordering::SeqCst);
    assert_eq!(
        episode.step(inbox.poll(710_000), pitched),
        Some([1100.0, 2000.0])
    );
    let settled = Envelope {
        settled: true,
        current: [1100.0, 2000.0],
        hold: [1100.0, 2000.0],
        ..envelope
    };
    clock.store(720_000, Ordering::SeqCst);
    assert_eq!(
        episode.step(inbox.poll(720_000), settled),
        Some(settled.hold)
    );
    assert!(episode.holding());
    clock.store(730_000, Ordering::SeqCst);
    assert!(
        producer
            .saw(
                capture(725_000, 5),
                open,
                Some(1),
                &[face],
                (100, 100),
                730_000
            )
            .unwrap()
    );
    assert_eq!(
        episode.step(inbox.poll(730_000), settled),
        Some(settled.hold)
    );
    // Queue a valid post-call face, then invalidate the actual camera before
    // body reads it. Lifecycle is drained first, so the queued face cannot turn.
    clock.store(800_000, Ordering::SeqCst);
    permit(800_000);
    assert!(
        producer
            .saw(capture(800_000, 6), open, Some(1), &[], (100, 100), 800_000)
            .unwrap()
    );
    voice
        .publish_json(
            800_000,
            &CallAdmission {
                stamp: ClockStamp {
                    clock_id: "synthetic-boot".into(),
                    at_us: 800_000,
                    sequence: 3,
                },
                session_id: voice.boot().into(),
                request: 3,
                event: CallAdmissionEvent::HeyLamp,
            },
        )
        .unwrap();
    assert_eq!(
        episode.step(inbox.poll(800_000), envelope),
        Some([1100.0, 2000.0])
    );
    clock.store(810_000, Ordering::SeqCst);
    assert!(
        producer
            .saw(
                capture(805_000, 7),
                open,
                Some(1),
                &[face],
                (100, 100),
                810_000
            )
            .unwrap()
    );
    assert!(producer.close(810_000).unwrap());
    assert_eq!(
        episode.step(inbox.poll(810_000), pitched),
        Some(pitched.hold)
    );
    assert!(episode.holding());

    let reopened = Open {
        at_us: 820_000,
        epoch: 2,
        ..open
    };
    clock.store(820_000, Ordering::SeqCst);
    assert!(producer.opened("synthetic", reopened, Some(1)).unwrap());
    assert!(
        !producer
            .saw(
                capture(805_000, 7),
                reopened,
                Some(1),
                &[face],
                (100, 100),
                820_000
            )
            .unwrap()
    );
    assert_eq!(
        episode.step(inbox.poll(820_000), pitched),
        Some(pitched.hold)
    );
    clock.store(830_000, Ordering::SeqCst);
    assert!(
        producer
            .saw(
                Capture {
                    epoch: 2,
                    ..capture(825_000, 8)
                },
                reopened,
                Some(1),
                &[face],
                (100, 100),
                830_000
            )
            .unwrap()
    );
    assert_eq!(
        episode.step(inbox.poll(830_000), pitched),
        Some(pitched.hold)
    );

    // New epoch evidence alone never revives the retired call; a new call
    // can use a new capture from that same explicitly opened generation.
    clock.store(840_000, Ordering::SeqCst);
    permit(840_000);
    voice
        .publish_json(
            840_000,
            &CallAdmission {
                stamp: ClockStamp {
                    clock_id: "synthetic-boot".into(),
                    at_us: 840_000,
                    sequence: 4,
                },
                session_id: voice.boot().into(),
                request: 4,
                event: CallAdmissionEvent::HeyLamp,
            },
        )
        .unwrap();
    assert_eq!(
        episode.step(inbox.poll(840_000), envelope),
        Some([1100.0, 2000.0])
    );
    clock.store(850_000, Ordering::SeqCst);
    assert!(
        producer
            .saw(
                Capture {
                    epoch: 2,
                    ..capture(845_000, 9)
                },
                reopened,
                Some(1),
                &[face],
                (100, 100),
                850_000
            )
            .unwrap()
    );
    let next_target = episode.step(inbox.poll(850_000), pitched).unwrap();
    assert!(next_target[1] > 2000.0);

    // A different physical port or negotiated image size cannot borrow the
    // previous camera's measured yaw mapping, even with genuine fresh frames.
    assert!(producer.close(851_000).unwrap());
    clock.store(852_000, Ordering::SeqCst);
    let other = Open {
        at_us: 852_000,
        epoch: 3,
        ..open
    };
    assert!(producer.opened("different-camera", other, Some(1)).unwrap());
    let fresh = Capture {
        epoch: 3,
        ..capture(855_000, 10)
    };
    clock.store(860_000, Ordering::SeqCst);
    assert!(producer.captured(fresh, Some(1), 860_000).unwrap());
    assert!(
        producer
            .saw(fresh, other, Some(1), &[face], (100, 100), 860_000)
            .unwrap()
    );
    permit(860_000);
    voice
        .publish_json(
            860_000,
            &CallAdmission {
                stamp: ClockStamp {
                    clock_id: "synthetic-boot".into(),
                    at_us: 860_000,
                    sequence: 5,
                },
                session_id: voice.boot().into(),
                request: 5,
                event: CallAdmissionEvent::HeyLamp,
            },
        )
        .unwrap();
    assert!(
        Episode::default()
            .step(inbox.poll(860_000), envelope)
            .is_none()
    );

    drop(privacy);
    drop(inbox);
    drop(voice);
    drop(producer);
    drop(bus);
    std::fs::remove_dir_all(root).unwrap();
}
