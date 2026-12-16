use super::*;
use crate::{ActionCaller, ActionOutcome};
use lamp_bus::Bus;
use std::{path::PathBuf, time::Duration};

fn effect() -> ActionEffect {
    ActionEffect {
        effect_result: ActionEffectResult::Applied,
        volume_direction: VolumeDirection::Down,
        speaker_mute: SpeakerMuteChange::Muted,
        ..ActionEffect::unknown(ActionEffectKind::Volume, ActionOrigin::Automatic)
    }
}

fn observation() -> ActionObservation {
    ActionObservation {
        record: ActionRecordKind::Observation,
        server: ActionServer::Actions,
        v2: ActionEvidence {
            observation_seq: 2,
            observed_us: 100,
            effect: effect(),
        },
    }
}

fn receipt() -> ActionDone {
    ActionDone {
        server: ActionServer::Actions,
        caller: ActionCaller::Control,
        operation: "volume_to".into(),
        outcome: ActionOutcome::Done,
        reason: None,
        elapsed_us: 10,
        request_id: 1,
    }
}

fn coverage() -> ActionCoverage {
    ActionCoverage {
        version: 2,
        server: ActionServer::Actions,
        producer_boot: "0123456789abcdef".into(),
        capabilities: vec![ActionCapability::Volume],
        start_us: 1,
        end_us: 200,
        terminal_sequence: 4,
        published: 1,
        queue_dropped: 1,
        publish_failed: 1,
        rejected: 1,
        coverage_failed: 0,
        source_known: true,
        unknown_intervals: 0,
    }
}

struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        Self(PathBuf::from(format!(
            "/tmp/aev-msgs-{}-{}",
            std::process::id(),
            lamp_bus::monotonic_us()
        )))
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn real_bus_old_and_new_publishers_coexist_without_fabricated_command_receipts() {
    let root = Root::new();
    let bus = Bus::new(&root.0).unwrap();
    let mut input = bus
        .subscribe_typed(ActionDone::TOPIC, "new", ActionDone::TYPE)
        .unwrap();
    let mut old = bus
        .publisher_declared(ActionDone::TOPIC, &ActionDone::declaration(), "actions")
        .unwrap();
    let mut new = bus
        .publisher_declared(ActionDone::TOPIC, &ActionDone::declaration(), "actions")
        .unwrap();
    assert!(new.stamp_monotonic_clock());
    old.publish_json(90, &receipt()).unwrap();
    let message = input.recv(Duration::from_secs(1)).unwrap().unwrap();
    assert_eq!(
        ActionDoneV2::from_message(&message).unwrap(),
        ActionDoneV2::Receipt(receipt())
    );
    new.publish_json(100, &observation()).unwrap();
    let message = input.recv(Duration::from_secs(1)).unwrap().unwrap();
    assert!(
        ActionDone::from_message(&message).is_err(),
        "a physical observation is no socket reply"
    );
    assert_eq!(
        ActionDoneV2::from_message(&message).unwrap(),
        ActionDoneV2::Observation(observation())
    );
    assert!(bus.latest(ActionDone::TOPIC).unwrap().is_none());
}

#[test]
fn forwarded_control_receipt_cannot_be_a_second_mixer_effect() {
    let mut forwarded = receipt();
    forwarded.server = ActionServer::Control;
    forwarded.operation = "volume".into();
    assert!(forwarded.check().is_ok());
    let mut duplicated = observation();
    duplicated.server = ActionServer::Control;
    assert!(duplicated.check().is_err());
    assert!(effect().check(ActionServer::Actions).is_ok());
    for server in [ActionServer::Controls, ActionServer::Voice] {
        forwarded.server = server;
        forwarded.operation = "unknown".into();
        assert!(forwarded.check().is_err());
    }
}

#[test]
fn no_change_and_unknown_are_distinct_from_success_and_direction() {
    for (result, direction, valid) in [
        (ActionEffectResult::Applied, VolumeDirection::Down, true),
        (ActionEffectResult::Applied, VolumeDirection::Up, true),
        (
            ActionEffectResult::NoChange,
            VolumeDirection::Unchanged,
            true,
        ),
        (ActionEffectResult::Unknown, VolumeDirection::Unknown, true),
        (
            ActionEffectResult::Applied,
            VolumeDirection::Unchanged,
            false,
        ),
        (ActionEffectResult::Applied, VolumeDirection::Unknown, false),
        (ActionEffectResult::NoChange, VolumeDirection::Down, false),
        (
            ActionEffectResult::Unknown,
            VolumeDirection::Unchanged,
            false,
        ),
    ] {
        let mut value = ActionEffect::unknown(ActionEffectKind::Volume, ActionOrigin::Unknown);
        value.effect_result = result;
        value.volume_direction = direction;
        assert_eq!(value.check(ActionServer::Actions).is_ok(), valid);
    }
    let mut value = effect();
    value.speaker_mute = SpeakerMuteChange::Unmuted;
    assert!(value.check(ActionServer::Actions).is_err());
}

#[test]
fn only_the_playback_owner_can_report_speaking_context_or_stop_phase() {
    assert_eq!(
        serde_json::to_value(ActionSpeechContext::EndedWithin30s).unwrap(),
        "ended_within_30s"
    );
    let mut value = ActionEffect::unknown(ActionEffectKind::Tap, ActionOrigin::Physical);
    value.speech_context = ActionSpeechContext::Speaking;
    assert!(value.check(ActionServer::Controls).is_err());
    assert!(value.check(ActionServer::Voice).is_err());
    value.effect_kind = ActionEffectKind::PlaybackTap;
    assert!(value.check(ActionServer::Voice).is_ok());
    value.stop_phase = ActionStopPhase::CancellationAccepted;
    assert!(value.check(ActionServer::Voice).is_err());
    value.effect_kind = ActionEffectKind::Stop;
    assert!(value.check(ActionServer::Voice).is_ok());
    assert!(value.check(ActionServer::Control).is_err());
}

#[test]
fn coverage_requires_a_closed_accounted_prefix_and_correct_capabilities() {
    assert!(coverage().check().is_ok());
    let mut value = coverage();
    value.terminal_sequence = 5;
    assert!(
        value.check().is_err(),
        "an open or silently lost observation is no closure"
    );
    value = coverage();
    value.published = u64::MAX;
    assert!(value.check().is_err());
    value = coverage();
    value.capabilities.push(ActionCapability::Volume);
    assert!(value.check().is_err());
    value.capabilities = vec![ActionCapability::HeadGestures];
    assert!(value.check().is_err());
    value = coverage();
    value.version = 1;
    assert!(value.check().is_err());
}

#[test]
fn v2_packet_bounds_leave_the_v1_reader_cap_unchanged() {
    let mut value = observation();
    value.v2.observation_seq = u64::MAX;
    value.v2.observed_us = u64::MAX;
    assert!(serde_json::to_vec(&value).unwrap().len() <= ActionDone::MAX_BYTES);
    assert_eq!(ActionDone::MAX_BYTES, 512);
    let mut value = coverage();
    value.start_us = u64::MAX;
    value.end_us = u64::MAX;
    value.published = u64::MAX;
    value.terminal_sequence = u64::MAX;
    value.queue_dropped = 0;
    value.publish_failed = 0;
    value.rejected = 0;
    value.coverage_failed = u64::MAX;
    value.unknown_intervals = u64::MAX;
    assert!(value.check().is_ok());
    assert!(serde_json::to_vec(&value).unwrap().len() <= ActionCoverage::MAX_BYTES);
}

#[test]
fn real_bus_readers_reject_replay_false_clocks_and_unknown_record_kinds_without_words() {
    let root = Root::new();
    let bus = Bus::new(&root.0).unwrap();
    let mut input = bus
        .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
        .unwrap();
    let mut publisher = bus
        .publisher_declared(ActionDone::TOPIC, &ActionDone::declaration(), "actions")
        .unwrap();
    publisher.stamp_monotonic_clock();
    publisher.publish_json(100, &observation()).unwrap();
    let message = input.recv(Duration::from_secs(1)).unwrap().unwrap();
    for mutate in 0..7 {
        let mut bad = message.clone();
        match mutate {
            0 => bad.header.source = "replay".into(),
            1 => bad.header.clock = None,
            2 => bad.header.clock = Some("private words".into()),
            3 => bad.header.at_us = 101,
            4 => bad.header.boot = "PRIVATE".into(),
            5 => bad.header.seq = 0,
            _ => {
                let mut raw = serde_json::to_value(observation()).unwrap();
                raw["record"] = "PRIVATE".into();
                bad.payload = serde_json::to_vec(&raw).unwrap();
            }
        }
        let error = ActionDoneV2::from_message(&bad).unwrap_err().to_string();
        assert!(!error.contains("PRIVATE") && !error.contains("private words"));
    }
    let mut raw = serde_json::to_value(observation()).unwrap();
    raw["private"] = "PRIVATE".into();
    let mut additive = message;
    additive.payload = serde_json::to_vec(&raw).unwrap();
    let decoded = ActionDoneV2::from_message(&additive).unwrap();
    assert!(!serde_json::to_string(&decoded).unwrap().contains("PRIVATE"));
}

#[test]
fn real_bus_coverage_names_the_observation_epoch_and_never_latches() {
    let root = Root::new();
    let bus = Bus::new(&root.0).unwrap();
    let mut input = bus
        .subscribe_typed(ActionCoverage::TOPIC, "test", ActionCoverage::TYPE)
        .unwrap();
    let mut publisher = bus
        .publisher_declared(
            ActionCoverage::TOPIC,
            &ActionCoverage::declaration(),
            "actions",
        )
        .unwrap();
    publisher.stamp_monotonic_clock();
    publisher.publish_json(200, &coverage()).unwrap();
    let message = input.recv(Duration::from_secs(1)).unwrap().unwrap();
    assert_eq!(ActionCoverage::from_message(&message).unwrap(), coverage());
    assert!(bus.latest(ActionCoverage::TOPIC).unwrap().is_none());
    let mut bad = message.clone();
    bad.header.source = "control".into();
    assert!(ActionCoverage::from_message(&bad).is_err());
    let mut bad = message;
    bad.header.at_us = 201;
    assert!(ActionCoverage::from_message(&bad).is_err());
}
