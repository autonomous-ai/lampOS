//! Real-bus owner observations, separate from retained gesture delivery.
use lamp_bus::{Bus, Subscriber};
use lamp_controls::{
    engine::{Config, Engine},
    input::{Level, Observation},
    privacy::Monitor,
    touch::{GpioSample, StripSample, TouchConfig, TouchEngine},
};
use lamp_ipc::action_evidence::Reporter;
use lamp_msgs::{
    ActionCapability, ActionCoverage, ActionDone, ActionDoneV2, ActionEffectKind as Kind,
    ActionEffectResult, ActionOrigin, ActionServer, ActionSpeechContext, ActionStopPhase,
    ClockStamp, ControlFault, PrivacySwitch, TouchGesture,
};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

static NEXT: AtomicU64 = AtomicU64::new(0);
struct Rig {
    root: PathBuf,
    bus: Bus,
    events: Subscriber,
    coverage: Subscriber,
}
impl Rig {
    fn new() -> Self {
        let root = PathBuf::from(format!(
            "/tmp/ce-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let bus = Bus::new(&root).unwrap().rescan_every(Duration::ZERO);
        let events = bus
            .subscribe_typed(ActionDone::TOPIC, "evidence_test", ActionDone::TYPE)
            .unwrap();
        let coverage = bus
            .subscribe_typed(ActionCoverage::TOPIC, "coverage_test", ActionCoverage::TYPE)
            .unwrap();
        Self {
            root,
            bus,
            events,
            coverage,
        }
    }
    fn reporter(&self, capability: ActionCapability) -> Reporter {
        Reporter::new(&self.bus, ActionServer::Controls, &[capability]).unwrap()
    }
    fn event(&mut self, kind: Kind) {
        let message = self
            .events
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("owner observation");
        let ActionDoneV2::Observation(value) = ActionDoneV2::from_message(&message).unwrap() else {
            panic!("fabricated receipt")
        };
        assert_eq!(value.server, ActionServer::Controls);
        let effect = value.v2.effect;
        assert_eq!(effect.effect_kind, kind);
        assert_eq!(effect.origin, ActionOrigin::Physical);
        assert_eq!(effect.effect_result, ActionEffectResult::Unknown);
        assert_eq!(effect.speech_context, ActionSpeechContext::Unknown);
        assert_eq!(effect.stop_phase, ActionStopPhase::Unknown);
    }
    fn quiet(&mut self) {
        assert!(
            self.events
                .recv(Duration::from_millis(60))
                .unwrap()
                .is_none()
        );
    }
    fn covered(&mut self, capability: ActionCapability, known: bool, unknown: u64) {
        for _ in 0..5 {
            let message = self
                .coverage
                .recv(Duration::from_secs(2))
                .unwrap()
                .expect("coverage closure");
            let value = ActionCoverage::from_message(&message).unwrap();
            assert_eq!(value.capabilities, vec![capability]);
            if value.source_known == known && value.unknown_intervals == unknown {
                return;
            }
        }
        panic!("expected source coverage did not arrive");
    }
}
impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
fn stamp(at_us: u64, sequence: u64) -> ClockStamp {
    ClockStamp {
        clock_id: "boot".into(),
        at_us,
        sequence,
    }
}
fn privacy(at: u64, seq: u64, closed: bool) -> PrivacySwitch {
    PrivacySwitch {
        stamp: stamp(at, seq),
        reader_session_id: "slide".into(),
        muted: Some(closed),
        fault: None,
    }
}

#[test]
fn privacy_first_repeated_changed_and_recovered_levels_are_distinct() {
    let mut rig = Rig::new();
    let mut monitor = Monitor::new("boot");
    monitor.attach_action_evidence(rig.reporter(ActionCapability::PrivacySlide));
    monitor.observe(1, privacy(1, 1, false)).unwrap();
    monitor.observe(2, privacy(2, 2, false)).unwrap();
    for _ in 0..10 {
        monitor.snapshot(2);
    }
    rig.quiet();
    monitor.observe(3, privacy(3, 3, true)).unwrap();
    rig.event(Kind::PrivacyClose);
    monitor.observe(4, privacy(4, 4, true)).unwrap();
    monitor.observe(5, privacy(5, 5, false)).unwrap();
    rig.event(Kind::PrivacyOpen);
    monitor.fault(ControlFault::Missing);
    rig.covered(ActionCapability::PrivacySlide, false, 1);
    monitor.observe(6, privacy(6, 6, true)).unwrap();
    rig.quiet();
    rig.covered(ActionCapability::PrivacySlide, true, 1);
    monitor.observe(7, privacy(7, 7, false)).unwrap();
    rig.event(Kind::PrivacyOpen);
    rig.quiet();
}

#[test]
fn privacy_rejects_invalid_stale_reader_and_clock_without_movement() {
    let mut rig = Rig::new();
    let mut monitor = Monitor::new("boot");
    monitor.attach_action_evidence(rig.reporter(ActionCapability::PrivacySlide));
    monitor.observe(10, privacy(10, 1, false)).unwrap();
    let mut wrong = privacy(11, 2, true);
    wrong.stamp.clock_id = "other".into();
    assert!(monitor.observe(11, wrong).is_err());
    rig.covered(ActionCapability::PrivacySlide, false, 1);
    monitor.observe(12, privacy(12, 2, true)).unwrap();
    let mut restart = privacy(13, 1, false);
    restart.reader_session_id = "new-reader".into();
    assert!(monitor.observe(13, restart.clone()).is_err());
    restart.stamp = stamp(14, 2);
    monitor.observe(14, restart).unwrap();
    monitor.snapshot(1_000_000);
    rig.covered(ActionCapability::PrivacySlide, false, 3);
    assert!(monitor.observe(1_000_001, privacy(15, 3, true)).is_err());
    assert!(monitor.observe(9, privacy(9, 4, true)).is_err());
    rig.quiet();
}

#[test]
fn button_stop_is_once_per_recognition_not_retained_state_or_invalid_input() {
    let mut rig = Rig::new();
    let mut engine = Engine::new(
        Config {
            enabled: true,
            buttons: vec!["button".into()],
            ..Config::default()
        },
        "boot",
        "controls",
    )
    .unwrap();
    engine.attach_action_evidence(rig.reporter(ActionCapability::ButtonGestures));
    let sample = |at, seq, active| Observation {
        stamp: stamp(at, seq),
        session_id: "gpio".into(),
        buttons: vec![Level {
            name: "button".into(),
            active,
        }],
        head_pads: vec![],
        base_mask: None,
    };
    for (at, seq, active) in [(1, 1, false), (10_001, 2, true), (40_001, 3, false)] {
        engine.ingest(at, sample(at, seq, active)).unwrap();
    }
    assert_eq!(engine.tick(40_001).gestures.len(), 1);
    rig.event(Kind::ButtonStop);
    for _ in 0..20 {
        assert!(engine.tick(40_001).gestures.is_empty());
    }
    assert!(engine.ingest(40_001, sample(40_001, 3, false)).is_err());
    rig.covered(ActionCapability::ButtonGestures, false, 1);
    engine.ingest(50_001, sample(50_001, 4, false)).unwrap();
    rig.covered(ActionCapability::ButtonGestures, true, 1);
    rig.quiet();
}

#[test]
fn head_touch_and_tap_are_each_observed_once_and_state_replay_is_silent() {
    let mut rig = Rig::new();
    let mut engine = TouchEngine::new(
        TouchConfig {
            enabled: true,
            head_pads: vec!["head".into()],
            ..TouchConfig::default()
        },
        "boot",
        "controls",
    )
    .unwrap();
    engine.attach_action_evidence(
        rig.reporter(ActionCapability::HeadGestures),
        Reporter::default(),
    );
    let mut seq = 0;
    let mut kinds = vec![];
    for at in (0..=900_000).step_by(10_000) {
        seq += 1;
        engine
            .ingest_gpio(
                at,
                GpioSample {
                    stamp: stamp(at, seq),
                    session_id: "gpio".into(),
                    primary: None,
                    reset: None,
                    head_pads: vec![Level {
                        name: "head".into(),
                        active: (550_000..750_000).contains(&at),
                    }],
                },
            )
            .unwrap();
        kinds.extend(
            engine
                .tick(at)
                .events
                .into_iter()
                .map(|event| event.gesture),
        );
    }
    assert_eq!(
        kinds.iter().filter(|&&v| v == TouchGesture::Touch).count(),
        1
    );
    assert_eq!(kinds.iter().filter(|&&v| v == TouchGesture::Tap).count(), 1);
    rig.event(Kind::Touch);
    rig.event(Kind::Tap);
    for _ in 0..10 {
        engine.tick(900_000);
    }
    engine.gpio_fault(900_001, ControlFault::Missing);
    rig.covered(ActionCapability::HeadGestures, false, 1);
    rig.quiet();
}

#[test]
fn strip_reports_only_accepted_slides_not_first_contact_or_repeated_levels() {
    let mut rig = Rig::new();
    let mut engine = TouchEngine::new(
        TouchConfig {
            enabled: true,
            strip_pads: Some((0..12).collect()),
            ..TouchConfig::default()
        },
        "boot",
        "controls",
    )
    .unwrap();
    engine.attach_action_evidence(
        Reporter::default(),
        rig.reporter(ActionCapability::StripGestures),
    );
    let mut seq = 0;
    let mut slides = 0;
    for (at, mask) in [(0, 0), (10_000, 0), (20_000, 7), (25_000, 7), (35_000, 7)] {
        seq += 1;
        engine
            .ingest_strip(
                at,
                StripSample {
                    stamp: stamp(at, seq),
                    session_id: "strip".into(),
                    mask,
                },
            )
            .unwrap();
        slides += engine
            .tick(at)
            .events
            .iter()
            .filter(|e| e.gesture == TouchGesture::Slide)
            .count();
    }
    assert_eq!(slides, 0);
    rig.quiet();
    for (at, mask) in [(40_000, 14), (45_000, 14), (50_000, 14), (55_000, 14)] {
        seq += 1;
        engine
            .ingest_strip(
                at,
                StripSample {
                    stamp: stamp(at, seq),
                    session_id: "strip".into(),
                    mask,
                },
            )
            .unwrap();
        slides += engine
            .tick(at)
            .events
            .iter()
            .filter(|e| e.gesture == TouchGesture::Slide)
            .count();
    }
    assert_eq!(slides, 1);
    rig.event(Kind::StripSlide);
    for _ in 0..10 {
        engine.tick(55_000);
    }
    assert!(
        engine
            .ingest_strip(
                55_001,
                StripSample {
                    stamp: stamp(55_001, seq + 1),
                    session_id: "strip".into(),
                    mask: 0xffff
                }
            )
            .is_err()
    );
    rig.covered(ActionCapability::StripGestures, false, 1);
    rig.quiet();
}

#[test]
fn exact_off_child() {
    if std::env::var("CONTROLS_EVIDENCE_OFF_CHILD").is_err() {
        return;
    }
    let root = PathBuf::from(std::env::var("CONTROLS_EVIDENCE_OFF_ROOT").unwrap());
    let reporter = Reporter::from_environment_at(
        ActionServer::Controls,
        &[ActionCapability::PrivacySlide],
        Some(&root),
    );
    assert!(!reporter.enabled());
    let mut monitor = Monitor::new("boot");
    monitor.attach_action_evidence(reporter);
    monitor.observe(1, privacy(1, 1, false)).unwrap();
    monitor.observe(2, privacy(2, 2, true)).unwrap();
    assert!(!root.exists(), "off must not create bus or publisher");
}

#[test]
fn exact_off_creates_no_bus_for_every_non_on_value() {
    for (i, value) in [
        None,
        Some(""),
        Some("off"),
        Some("ON"),
        Some("true"),
        Some("on "),
    ]
    .into_iter()
    .enumerate()
    {
        let root = format!("/tmp/ce-off-{}-{i}", std::process::id());
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "action_evidence::exact_off_child", "--nocapture"])
            .env("CONTROLS_EVIDENCE_OFF_CHILD", "1")
            .env("CONTROLS_EVIDENCE_OFF_ROOT", root)
            .env_remove("LAMP_ACTIONS_DONE");
        if let Some(value) = value {
            command.env("LAMP_ACTIONS_DONE", value);
        }
        assert!(command.status().unwrap().success());
    }
}

#[test]
fn privacy_observation_hot_path_host_latency() {
    let rig = Rig::new();
    for enabled in [false, true] {
        let mut monitor = Monitor::new("boot");
        if enabled {
            monitor.attach_action_evidence(rig.reporter(ActionCapability::PrivacySlide));
        }
        let mut elapsed = Vec::with_capacity(2_000);
        for seq in 1..=2_000 {
            let sample = privacy(seq, seq, seq % 2 == 0);
            let start = std::time::Instant::now();
            monitor.observe(seq, sample).unwrap();
            elapsed.push(start.elapsed().as_nanos());
        }
        let first = elapsed[0];
        elapsed.sort_unstable();
        let p99 = elapsed[elapsed.len() * 99 / 100];
        println!(
            "privacy owner acceptance including validation and reporting: enabled={enabled}, first_ns={first}, p99_ns={p99}, max_ns={}, n=2000; bounded queue may drop under saturation; no device timing",
            elapsed.last().unwrap()
        );
        assert!(p99 < 100_000, "host p99 target <100us");
    }
}

#[test]
fn runtime_switch_child() {
    let Ok(mode) = std::env::var("CONTROLS_EVIDENCE_RUNTIME_CHILD") else {
        return;
    };
    let mut rig = Rig::new();
    let config = Config {
        enabled: true,
        buttons: vec!["button".into()],
        ..Config::default()
    };
    let samples: Vec<_> = [(1, false), (10_001, true), (40_001, false)]
        .into_iter()
        .enumerate()
        .map(|(i, (at, active))| Observation {
            stamp: stamp(at, i as u64 + 1),
            session_id: "gpio".into(),
            buttons: vec![Level {
                name: "button".into(),
                active,
            }],
            head_pads: vec![],
            base_mask: None,
        })
        .collect();
    struct Counted {
        pins: lamp_controls::input::ScriptedPins,
        reads: std::rc::Rc<std::cell::Cell<usize>>,
    }
    impl lamp_controls::input::PinReader for Counted {
        fn read(
            &mut self,
            now: u64,
        ) -> Result<Option<Observation>, lamp_controls::input::InputError> {
            self.reads.set(self.reads.get() + 1);
            self.pins.read(now)
        }
    }
    let reads = std::rc::Rc::new(std::cell::Cell::new(0));
    let pins = Counted {
        pins: lamp_controls::input::ScriptedPins::new(samples).unwrap(),
        reads: reads.clone(),
    };
    if mode == "legacy" {
        let mut service =
            lamp_controls::runtime::Service::new(&rig.bus, config, pins, "boot").unwrap();
        for at in [1, 10_001, 40_001] {
            service.step(|| at);
        }
        if std::env::var("LAMP_ACTIONS_DONE").as_deref() == Ok("on") {
            rig.event(Kind::ButtonStop);
        }
        rig.quiet();
    } else {
        let wiring = serde_json::from_value(serde_json::json!({
            "chip":"/dev/gpiochip0", "buttons":[{"name":"button","line":99,"active_low":true,"pull":"up"}],
            "head_pads":[], "every_ms":10
        })).unwrap();
        let strip: Option<lamp_controls::strip_worker::Worker> = None;
        let mut service = lamp_controls::touch_runtime::Service::new(
            &rig.bus, config, wiring, pins, strip, "boot",
        )
        .unwrap();
        for at in [1, 10_001, 40_001] {
            service.step(|| at);
        }
        if std::env::var("LAMP_ACTIONS_DONE").as_deref() == Ok("on") {
            rig.event(Kind::ButtonStop);
        }
        // TouchEngine represents the same primary gesture, but only the legacy
        // engine owns the action observation. No second observation may follow.
        rig.quiet();
    }
    assert_eq!(reads.get(), 6, "reporting must add no input reads");
}

#[test]
fn runtime_exact_switch_and_touch_compatibility_have_one_button_owner() {
    for mode in ["legacy", "touch"] {
        for value in ["on", "ON", "off"] {
            assert!(
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "action_evidence::runtime_switch_child",
                        "--nocapture"
                    ])
                    .env("CONTROLS_EVIDENCE_RUNTIME_CHILD", mode)
                    .env("LAMP_ACTIONS_DONE", value)
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }
}
