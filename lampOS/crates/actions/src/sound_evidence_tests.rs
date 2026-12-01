//! Real Unix bus observations from the sole mixer owner. No device required.
use super::*;
use lamp_bus::{Bus, Subscriber};
use lamp_msgs::{ActionCapability, ActionDone, ActionDoneV2, ActionServer};

#[derive(Default)]
struct MeasuredMixer {
    raw: u8,
    gets: usize,
    probes: usize,
    sets: usize,
    unreadable: bool,
    probe_fails: bool,
    fail_readback: bool,
    fail_set: bool,
    applied: Option<u8>,
}
impl Mixer for MeasuredMixer {
    fn diagnostic_get(&mut self) -> io::Result<u8> {
        self.probes += 1;
        if self.probe_fails {
            Err(io::Error::new(io::ErrorKind::TimedOut, "probe timeout"))
        } else {
            Ok(self.raw)
        }
    }
    fn get(&mut self) -> io::Result<u8> {
        self.gets += 1;
        if self.unreadable || (self.fail_readback && self.sets > 0) {
            Err(io::Error::other("read failed"))
        } else {
            Ok(self.raw)
        }
    }
    fn set(&mut self, to: u8) -> io::Result<()> {
        self.sets += 1;
        self.raw = self.applied.unwrap_or(to);
        if self.fail_set {
            Err(io::Error::other("partial set failed"))
        } else {
            Ok(())
        }
    }
}

struct Rig {
    volume: Volume<MeasuredMixer>,
    input: Subscriber,
    _root: tempfile::TempDir,
}
impl Rig {
    fn new(raw: u8) -> Self {
        let root = tempfile::Builder::new()
            .prefix("ave-")
            .tempdir_in("/tmp")
            .unwrap();
        let bus = Bus::new(root.path()).unwrap();
        let input = bus
            .subscribe_typed(ActionDone::TOPIC, "t", ActionDone::TYPE)
            .unwrap();
        let reporter =
            Reporter::new(&bus, ActionServer::Actions, &[ActionCapability::Volume]).unwrap();
        Self {
            volume: Volume::new(
                MeasuredMixer {
                    raw,
                    ..Default::default()
                },
                100,
            )
            .reporting(reporter),
            input,
            _root: root,
        }
    }
    fn effect(&mut self) -> ActionEffect {
        let wire = self
            .input
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("owner observation");
        assert!(
            ActionDone::from_message(&wire).is_err(),
            "never a legacy receipt"
        );
        let ActionDoneV2::Observation(observation) = ActionDoneV2::from_message(&wire).unwrap()
        else {
            panic!("expected owner observation");
        };
        let text = String::from_utf8(wire.payload).unwrap();
        for forbidden in [
            "raw",
            "result_text",
            "request_id",
            "My speaker",
            "My volume",
        ] {
            assert!(!text.contains(forbidden), "word-free: {text}");
        }
        let effect = observation.v2.effect;
        assert_eq!(effect.effect_kind, ActionEffectKind::Volume);
        assert_eq!(
            effect.speech_context,
            lamp_msgs::ActionSpeechContext::Unknown
        );
        effect
    }
    fn check(&mut self, direction: VolumeDirection, mute: SpeakerMuteChange, origin: ActionOrigin) {
        let effect = self.effect();
        assert_eq!(effect.volume_direction, direction);
        assert_eq!(effect.speaker_mute, mute);
        assert_eq!(effect.origin, origin);
        assert_eq!(
            effect.effect_result,
            match direction {
                VolumeDirection::Unknown => ActionEffectResult::Unknown,
                VolumeDirection::Unchanged => ActionEffectResult::NoChange,
                _ => ActionEffectResult::Applied,
            }
        );
    }
}

#[test]
fn relative_commands_reuse_reads_and_report_actual_noops_and_mute_transitions() {
    use {
        ActionOrigin::Unknown as Command,
        SpeakerMuteChange::{Muted, Unchanged, Unmuted},
        VolumeDirection::{Down, Up},
    };
    let mut rig = Rig::new(50);
    rig.volume.up();
    rig.check(Up, Unchanged, Command);
    rig.volume.down();
    rig.check(Down, Unchanged, Command);
    rig.volume.mute();
    rig.check(Down, Muted, Command);
    rig.volume.mute();
    rig.check(VolumeDirection::Unchanged, Unchanged, Command);
    rig.volume.unmute();
    rig.check(Up, Unmuted, Command);
    rig.volume.unmute();
    rig.check(VolumeDirection::Unchanged, Unchanged, Command);
    assert_eq!(
        (
            rig.volume.mixer.gets,
            rig.volume.mixer.sets,
            rig.volume.mixer.probes
        ),
        (10, 4, 0)
    );
    rig.volume.mixer.raw = 100;
    rig.volume.up();
    rig.check(VolumeDirection::Unchanged, Unchanged, Command);
    rig.volume.mixer.raw = 10;
    rig.volume.down();
    rig.check(VolumeDirection::Unchanged, Unchanged, Command);
}

#[test]
fn absolute_sets_probe_fresh_raw_including_external_changes_and_equal_targets() {
    let mut rig = Rig::new(50);
    for (external, target, direction, mute) in [
        (80, 60, VolumeDirection::Down, SpeakerMuteChange::Unchanged),
        (20, 60, VolumeDirection::Up, SpeakerMuteChange::Unchanged),
        (
            60,
            60,
            VolumeDirection::Unchanged,
            SpeakerMuteChange::Unchanged,
        ),
        (60, 0, VolumeDirection::Down, SpeakerMuteChange::Muted),
        (0, 30, VolumeDirection::Up, SpeakerMuteChange::Unmuted),
    ] {
        rig.volume.mixer.raw = external;
        rig.volume.to_share(target).unwrap();
        rig.check(direction, mute, ActionOrigin::Unknown);
    }
    assert_eq!((rig.volume.mixer.gets, rig.volume.mixer.probes), (5, 5));
}

#[test]
fn cap_reversal_retry_release_and_restore_are_owner_observations() {
    let mut rig = Rig::new(80);
    rig.volume.set_limit(Some(20)).unwrap();
    rig.check(
        VolumeDirection::Down,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Automatic,
    );
    rig.volume.set_limit(Some(20)).unwrap();
    rig.check(
        VolumeDirection::Unchanged,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Automatic,
    );
    rig.volume.set_limit(None).unwrap();
    rig.check(
        VolumeDirection::Up,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Automatic,
    );
    rig.volume.set_limit(Some(20)).unwrap();
    rig.effect();
    rig.volume.mixer.raw = 80;
    rig.volume.up();
    rig.check(
        VolumeDirection::Down,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Unknown,
    );
    rig.volume.mixer.raw = 80;
    rig.volume.unmute();
    rig.check(
        VolumeDirection::Down,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Unknown,
    );
    // #9048 preserves the requested 100 under the cap; its release restores
    // that level, and the following absolute restore lowers it to 40.
    assert_eq!(rig.volume.set_limit(None).unwrap().raw, 100);
    rig.check(
        VolumeDirection::Up,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Automatic,
    );
    assert_eq!(rig.volume.restore(40).unwrap(), 40);
    rig.check(
        VolumeDirection::Down,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Automatic,
    );
    rig.volume.restore(40).unwrap();
    rig.check(
        VolumeDirection::Unchanged,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Automatic,
    );
    assert_eq!(
        rig.volume.mixer.probes, 2,
        "only absolute restore adds probes"
    );
}

#[test]
fn raw_readback_survives_target_validation_and_permission_rejection() {
    let mut rig = Rig::new(80);
    rig.volume.mixer.applied = Some(60);
    assert!(rig.volume.set_limit(Some(20)).is_err());
    assert_eq!(
        rig.volume.observed(),
        None,
        "permission cache still rejects above cap"
    );
    rig.check(
        VolumeDirection::Down,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Automatic,
    );
    rig.volume.mixer.applied = None;
    rig.volume.set_limit(Some(20)).unwrap();
    rig.check(
        VolumeDirection::Down,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Automatic,
    );
    rig.volume.set_limit(None).unwrap();
    rig.effect();
    rig.volume.mixer.applied = Some(1);
    assert!(
        matches!(rig.volume.mute(), Outcome::Done(_)),
        "legacy one-point tolerance"
    );
    rig.check(
        VolumeDirection::Down,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Unknown,
    );
    rig.volume.mixer.applied = Some(0);
    assert!(
        rig.volume.restore(1).is_err(),
        "restore cannot confirm silence"
    );
    rig.check(
        VolumeDirection::Down,
        SpeakerMuteChange::Muted,
        ActionOrigin::Automatic,
    );
}

#[test]
fn failed_or_missing_endpoints_stay_unknown_without_cached_desired_values() {
    let mut rig = Rig::new(50);
    rig.volume.level().unwrap();
    rig.volume.mixer.probe_fails = true;
    assert_eq!(
        rig.volume.to_share(70).unwrap().raw,
        70,
        "probe failure does not fail command"
    );
    rig.check(
        VolumeDirection::Unknown,
        SpeakerMuteChange::Unknown,
        ActionOrigin::Unknown,
    );
    rig.volume.mixer.probe_fails = false;
    rig.volume.mixer.fail_readback = true;
    assert!(matches!(rig.volume.up(), Outcome::Failed(_)));
    rig.check(
        VolumeDirection::Unknown,
        SpeakerMuteChange::Unknown,
        ActionOrigin::Unknown,
    );
    rig.volume.mixer.fail_readback = false;
    rig.volume.mixer.fail_set = true;
    assert!(rig.volume.to_share(20).is_err());
    assert_eq!(
        rig.volume.mixer.raw, 20,
        "partial mutation has no verified endpoint"
    );
    rig.check(
        VolumeDirection::Unknown,
        SpeakerMuteChange::Unknown,
        ActionOrigin::Unknown,
    );
    rig.volume.mixer.fail_set = false;
    rig.volume.mixer.fail_readback = true;
    assert!(rig.volume.to_share(30).is_err());
    rig.check(
        VolumeDirection::Unknown,
        SpeakerMuteChange::Unknown,
        ActionOrigin::Unknown,
    );
    rig.volume.mixer.fail_readback = false;
    assert!(rig.volume.set_limit(Some(0)).is_err());
    rig.check(
        VolumeDirection::Unknown,
        SpeakerMuteChange::Unknown,
        ActionOrigin::Automatic,
    );
}

#[test]
fn off_preserves_read_counts_and_permission_cache_identity() {
    let mut volume = Volume::new(
        MeasuredMixer {
            raw: 50,
            ..Default::default()
        },
        100,
    );
    assert!(!volume.evidence.enabled());
    volume.to_share(60).unwrap();
    volume.restore(40).unwrap();
    volume.up();
    volume.set_limit(Some(20)).unwrap();
    volume.set_limit(None).unwrap();
    assert_eq!(
        (volume.mixer.gets, volume.mixer.probes, volume.mixer.sets),
        (8, 0, 5)
    );
    assert_eq!(volume.observation().sequence, Some(8));
    assert!(volume.pending_effect.is_none());
}

#[test]
fn production_probe_deadline_is_separate_from_command_budget() {
    // Exercise the exact process timeout used by Amixer, without a real mixer
    // or global PATH mutations. exec leaves one child to kill and reap.
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "exec sleep 1"]);
    let started = Instant::now();
    let error = run_mixer(command, DIAGNOSTIC_WAIT, Duration::from_millis(1)).unwrap_err();
    let elapsed = started.elapsed();
    eprintln!(
        "diagnostic subprocess timeout: budget_us={} elapsed_us={} (spawn, scheduling and reap included)",
        DIAGNOSTIC_WAIT.as_micros(),
        elapsed.as_micros()
    );
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert_eq!(DIAGNOSTIC_WAIT, Duration::from_millis(20));
    assert_eq!(AMIXER_WAIT, Duration::from_millis(800));
    assert!(
        elapsed < Duration::from_millis(200),
        "timeout unexpectedly borrowed command budget: {elapsed:?}"
    );
}

#[test]
fn owner_bookkeeping_latency_excludes_backend_and_publisher_io() {
    let mut rig = Rig::new(50);
    let mut samples = Vec::with_capacity(1000);
    for _ in 0..1000 {
        let started = Instant::now();
        rig.volume.observing(ActionOrigin::Unknown, false, |owner| {
            owner.pending_effect.as_mut().unwrap().read(Some(50));
        });
        samples.push(started.elapsed().as_nanos());
        rig.effect();
    }
    let first = samples[0];
    samples.sort_unstable();
    let p99 = samples[989];
    eprintln!(
        "owner begin/classify/finish enqueue ns: first={first} p50={} p99={p99} max={}; excludes mixer and async bus publication",
        samples[499], samples[999]
    );
    assert!(p99 < 100_000, "owner bookkeeping p99 >= 100us");
}

#[test]
fn restore_retries_report_each_attempt_and_stuck_write_is_proven_no_change() {
    struct Retry {
        raw: u8,
        attempts: usize,
    }
    impl Mixer for Retry {
        fn diagnostic_get(&mut self) -> io::Result<u8> {
            Ok(self.raw)
        }
        fn get(&mut self) -> io::Result<u8> {
            Ok(self.raw)
        }
        fn set(&mut self, to: u8) -> io::Result<()> {
            self.attempts += 1;
            self.raw = to;
            if self.attempts == 1 {
                Err(io::Error::other("partial write"))
            } else {
                Ok(())
            }
        }
    }
    let mut rig = Rig::new(80);
    let mut retry = Volume::new(
        Retry {
            raw: 80,
            attempts: 0,
        },
        100,
    )
    .reporting(rig.volume.evidence.clone());
    assert_eq!(
        retry
            .restore_within(40, Duration::from_millis(100), Duration::ZERO)
            .unwrap(),
        40
    );
    assert_eq!(retry.mixer.attempts, 2);
    rig.check(
        VolumeDirection::Unknown,
        SpeakerMuteChange::Unknown,
        ActionOrigin::Automatic,
    );
    rig.check(
        VolumeDirection::Unchanged,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Automatic,
    );
    rig.volume.mixer.applied = Some(80);
    assert!(matches!(rig.volume.down(), Outcome::Failed(_)));
    rig.check(
        VolumeDirection::Unchanged,
        SpeakerMuteChange::Unchanged,
        ActionOrigin::Unknown,
    );
}

#[test]
fn source_coverage_tracks_actual_reader_loss_and_recovery() {
    let mut rig = Rig::new(50);
    let bus = Bus::new(rig._root.path()).unwrap();
    let mut coverage = bus
        .subscribe_typed(
            lamp_msgs::ActionCoverage::TOPIC,
            "c",
            lamp_msgs::ActionCoverage::TYPE,
        )
        .unwrap();
    let await_state = |input: &mut Subscriber, known: bool| {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let wire = input
                .recv(deadline.saturating_duration_since(Instant::now()))
                .unwrap()
                .expect("coverage heartbeat");
            let sample = lamp_msgs::ActionCoverage::from_message(&wire).unwrap();
            if sample.source_known == known {
                return sample;
            }
            assert!(Instant::now() < deadline);
        }
    };
    assert!(!await_state(&mut coverage, false).source_known);
    rig.volume.up();
    rig.effect();
    let known = await_state(&mut coverage, true);
    assert_eq!(known.capabilities, [ActionCapability::Volume]);
    rig.volume.mixer.unreadable = true;
    rig.volume.down();
    rig.effect();
    let lost = await_state(&mut coverage, false);
    assert!(lost.unknown_intervals > known.unknown_intervals);
    rig.volume.mixer.unreadable = false;
    rig.volume.down();
    rig.effect();
    assert!(await_state(&mut coverage, true).source_known);
}
