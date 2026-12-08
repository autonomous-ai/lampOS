//! Deterministic ordering through the real serve loop, Bus, Watcher and Judge.
//! No sleeps or renewal worker: this schedule is possible, not an attribution
//! of the first-attempt CI failure in #9748.
use super::*;
use lamp_msgs::{ClockStamp, Room, Voice};
use std::sync::atomic::AtomicU64;

const START: u64 = 1_000_000;

fn privacy(at_us: u64, permitted: bool) -> MicrophonePrivacy {
    MicrophonePrivacy {
        stamp: ClockStamp {
            clock_id: "test-boot".into(),
            at_us,
            sequence: at_us,
        },
        session_id: "0123456789abcdef".into(),
        controller_boot: "0123456789abcdef0123456789abcdef".into(),
        microphone_generation: 1,
        observed_us: at_us,
        expires_at_us: at_us + 50_000,
        permitted,
        physical_muted: Some(!permitted),
        no_slide: false,
    }
}

// The initial permit, if any, is accepted at startup. The next privacy word
// arrives only after the loop-head drain, immediately before proposal recv.
fn proposal_after_drain(initial: bool, arrival: Option<bool>, elapsed_us: u64, expired: bool) {
    let dir = tempfile::Builder::new()
        .prefix("po")
        .tempdir_in("/tmp")
        .unwrap();
    let clock = Arc::new(AtomicU64::new(START));
    let wall = Arc::clone(&clock);
    let mono = Arc::clone(&clock);
    let bus = Bus::new(dir.path())
        .unwrap()
        .boot_id(None)
        .rescan_every(Duration::ZERO)
        .clocks(
            move || wall.load(Ordering::SeqCst) / 1_000,
            move || mono.load(Ordering::SeqCst),
        );
    let mut privacy_writer = bus
        .publisher_declared(
            MicrophonePrivacy::TOPIC,
            &MicrophonePrivacy::declaration(),
            "voice",
        )
        .unwrap();
    if initial {
        privacy_writer
            .publish_json(START, &privacy(START, true))
            .unwrap();
    }
    bus.publisher_declared(VoiceState::TOPIC, &VoiceState::declaration(), "voice")
        .unwrap()
        .publish_json(
            START,
            &VoiceState {
                state: Voice::Resting,
            },
        )
        .unwrap();
    bus.publisher_declared(RoomState::TOPIC, &RoomState::declaration(), "room")
        .unwrap()
        .publish_json(
            START,
            &RoomState {
                state: Room::Quiet,
                another_voice: None,
            },
        )
        .unwrap();
    let mut asks = bus.subscribe(AddonAsk::TOPIC, "policy").unwrap();
    let mut decisions = bus.subscribe(AddonDecision::TOPIC, "test").unwrap();
    let mut proposals = bus
        .publisher_declared(
            AddonProposal::TOPIC,
            &AddonProposal::declaration(),
            "skills",
        )
        .unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let done = Arc::clone(&stop);
    let now = START + elapsed_us;
    let proposal = AddonProposal {
        proposal: now,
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
    let mut waits = 0;
    let report = serve_on(
        Config {
            clock_id: Some("test-boot".into()),
            say_quiet: Some(Duration::from_millis(200)),
            mute_grace_us: 0,
            ..Config::default()
        },
        stop,
        bus,
        || clock.load(Ordering::SeqCst),
        || {
            waits += 1;
            assert_eq!(waits, 1, "exactly one proposal, without retries");
            clock.store(now, Ordering::SeqCst);
            if let Some(permitted) = arrival {
                assert_eq!(
                    privacy_writer
                        .publish_json(now, &privacy(now, permitted))
                        .unwrap()
                        .delivered,
                    1
                );
            }
            if expired {
                // Unstamped Bus envelopes admit through 100 ms (50 ms TTL
                // plus 50 ms grace); 101 ms must not refresh the cache.
                clock.store(now + 101_000, Ordering::SeqCst);
            }
            assert_eq!(proposals.publish_json(now, &proposal).unwrap().delivered, 1);
            done.store(true, Ordering::SeqCst);
        },
    )
    .unwrap();
    assert_eq!(waits, 1);
    let should_ask = arrival == Some(true) && !expired;
    let ask = asks.recv(Duration::ZERO).unwrap();
    let decision = decisions.recv(Duration::ZERO).unwrap();
    if should_ask {
        let ask = ask.expect("the queued fresh permit must be observed before judgment");
        assert!(!String::from_utf8_lossy(&ask.payload).contains("Music is playing."));
        let ask: AddonAsk = ask.parse().unwrap();
        assert_eq!(ask.proposal, proposal.proposal);
        assert!(decision.is_none(), "asking is not a kept decision");
        assert_eq!(report.dropped, 0);
    } else {
        assert!(
            ask.is_none(),
            "closed, unknown or stale privacy must not reach policy"
        );
        let decision: AddonDecision = decision.expect("fail closed").parse().unwrap();
        assert_eq!(decision.proposal, proposal.proposal);
        assert_eq!(decision.choice, "dropped");
        assert_eq!(decision.by, "rule");
        assert_eq!(decision.why, Drop::PrivacyClosed.why());
        assert_eq!(report.dropped, 1);
    }
    assert_eq!(report.kept, 0);
}

#[test]
fn queued_permit_replaces_unknown_at_proposal_time() {
    proposal_after_drain(false, Some(true), 400_000, false);
}

#[test]
fn queued_permit_replaces_stale_at_proposal_time() {
    proposal_after_drain(true, Some(true), 1_000_001, false);
}

#[test]
fn queued_close_supersedes_cached_open_at_proposal_time() {
    proposal_after_drain(true, Some(false), 400_000, false);
}

#[test]
fn unknown_without_an_arrival_stays_closed() {
    proposal_after_drain(false, None, 400_000, false);
}

#[test]
fn stale_without_an_arrival_stays_closed() {
    proposal_after_drain(true, None, 1_000_001, false);
}

#[test]
fn expired_queued_permit_does_not_refresh_unknown_or_stale() {
    for initial in [false, true] {
        proposal_after_drain(initial, Some(true), 1_000_001, true);
    }
}
