//! Limits on the extra proposal observation, using the real Bus receiver.
use super::*;
use crate::rules::{PRIVACY_FRESH_US, Reading};
use lamp_msgs::ClockStamp;
use std::cell::Cell;

const START: u64 = 1_000_000;

fn privacy(permitted: bool) -> MicrophonePrivacy {
    MicrophonePrivacy {
        stamp: ClockStamp {
            clock_id: "test-boot".into(),
            at_us: START,
            sequence: 1,
        },
        session_id: "0123456789abcdef".into(),
        controller_boot: "0123456789abcdef0123456789abcdef".into(),
        microphone_generation: 1,
        observed_us: START,
        expires_at_us: START + 50_000,
        permitted,
        physical_muted: Some(!permitted),
        no_slide: false,
    }
}

fn bus() -> (tempfile::TempDir, Bus) {
    let root = tempfile::Builder::new()
        .prefix("pb")
        .tempdir_in("/tmp")
        .unwrap();
    let bus = Bus::new(root.path())
        .unwrap()
        .boot_id(None)
        .rescan_every(Duration::ZERO)
        .clocks(|| START / 1_000, || START);
    (root, bus)
}

#[test]
fn elapsed_deadline_refuses_cached_open_and_leaves_queued_close_for_next_pass() {
    let (_root, bus) = bus();
    let mut lamp = [bus.subscribe(MicrophonePrivacy::TOPIC, "addons").unwrap()];
    let mut writer = bus
        .publisher_declared(
            MicrophonePrivacy::TOPIC,
            &MicrophonePrivacy::declaration(),
            "voice",
        )
        .unwrap();
    assert_eq!(
        writer
            .publish_json(START, &privacy(false))
            .unwrap()
            .delivered,
        1
    );
    let mut watcher = Watcher::default();
    watcher.privacy(&privacy(true), START);
    let (situation, at) = proposal_situation(
        &mut lamp,
        &mut watcher,
        || START,
        Instant::now(),
        PROPOSAL_MESSAGES,
    )
    .unwrap();
    assert_eq!(at, START);
    assert_eq!(situation.privacy_closed, None);
    assert_eq!(lamp[0].statistics().received, 0);
    let message = lamp[0].recv(Duration::ZERO).unwrap().unwrap();
    take(&mut watcher, &message, START);
    assert_eq!(
        watcher.situation(START).privacy_closed,
        Some(Reading::new(true, START))
    );
}

#[test]
fn message_limit_refuses_partial_open_before_a_queued_close() {
    let (_root, bus) = bus();
    let mut lamp = [bus.subscribe(MicrophonePrivacy::TOPIC, "addons").unwrap()];
    let mut writer = bus
        .publisher_declared(
            MicrophonePrivacy::TOPIC,
            &MicrophonePrivacy::declaration(),
            "voice",
        )
        .unwrap();
    for permitted in [true, true, false] {
        assert_eq!(
            writer
                .publish_json(START, &privacy(permitted))
                .unwrap()
                .delivered,
            1
        );
    }
    let mut watcher = Watcher::default();
    let (situation, _) = proposal_situation(
        &mut lamp,
        &mut watcher,
        || START,
        Instant::now() + Duration::from_secs(5),
        2,
    )
    .unwrap();
    assert_eq!(lamp[0].statistics().received, 2);
    assert_eq!(situation.privacy_closed, None);
    let (situation, _) = proposal_situation(
        &mut lamp,
        &mut watcher,
        || START,
        Instant::now() + Duration::from_secs(5),
        PROPOSAL_MESSAGES,
    )
    .unwrap();
    assert_eq!(lamp[0].statistics().received, 3);
    assert_eq!(situation.privacy_closed, Some(Reading::new(true, START)));
}

#[test]
fn freshness_and_proposal_age_use_the_time_after_observation() {
    let (_root, bus) = bus();
    let mut lamp = [bus.subscribe(MicrophonePrivacy::TOPIC, "addons").unwrap()];
    bus.publisher_declared(
        MicrophonePrivacy::TOPIC,
        &MicrophonePrivacy::declaration(),
        "voice",
    )
    .unwrap()
    .publish_json(START, &privacy(true))
    .unwrap();
    let mut watcher = Watcher::default();
    let calls = Cell::new(0);
    let later = START + PRIVACY_FRESH_US + 1;
    let (situation, at) = proposal_situation(
        &mut lamp,
        &mut watcher,
        || {
            let call = calls.get();
            calls.set(call + 1);
            if call == 0 { START } else { later }
        },
        Instant::now() + Duration::from_secs(5),
        PROPOSAL_MESSAGES,
    )
    .unwrap();
    assert_eq!(calls.get(), 2);
    assert_eq!(at, later);
    assert_eq!(situation.privacy_closed, Some(Reading::new(false, START)));
    let mut proposal = AddonProposal {
        proposal: START,
        addon: "evening-glow".into(),
        version: "1.0.0".into(),
        act: "say".into(),
        why: "music".into(),
        sure: 0.6,
        holds_ms: 30_000,
        light: None,
        gesture: None,
        mood: None,
        note: Some("Music is playing.".into()),
    };
    assert_eq!(
        Judge::default().judge(&proposal, at - START, &situation, at),
        Verdict::Dropped(Drop::PrivacyClosed)
    );
    proposal.holds_ms = 1_000;
    assert_eq!(
        Judge::default().judge(&proposal, at - START, &situation, at),
        Verdict::Dropped(Drop::Late)
    );
}
