//! Policy integration through the real loop and Bus, with one controlled clock.
//! Quiet boundaries are tested separately; no sleep establishes readiness here.
use super::*;
use crate::rules::{ASK_WAIT_US, PRIVACY_FRESH_US};
use lamp_msgs::{ClockStamp, Room, Voice};
use std::sync::atomic::AtomicU64;

const START: u64 = 1_000_000;
const PROPOSAL: u64 = 17;
const NOTE: &str = "Music is playing.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    SayNow,
    Wait,
    Shadow,
    None,
    WrongSource,
    WrongAbout,
    WrongProposal,
    Duplicate,
    PrivacyClosed,
    PrivacyStale,
    BeforeDeadline,
    AtDeadline,
    AtLease,
}

impl Case {
    fn ignored(self) -> bool {
        matches!(
            self,
            Self::WrongSource | Self::WrongAbout | Self::WrongProposal
        )
    }

    fn expected(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::SayNow | Self::Duplicate | Self::BeforeDeadline => {
                ("kept", "jev", "the policy said to say it now")
            }
            Self::Wait | Self::WrongSource | Self::WrongAbout | Self::WrongProposal => {
                ("dropped", "jev", Drop::PolicyWait.why())
            }
            Self::Shadow => ("dropped", "jev", Drop::PolicyShadow.why()),
            Self::None | Self::AtDeadline => ("dropped", "rule", Drop::PolicySilent.why()),
            Self::PrivacyClosed | Self::PrivacyStale => {
                ("dropped", "jev", Drop::PrivacyClosed.why())
            }
            Self::AtLease => ("dropped", "rule", Drop::Late.why()),
        }
    }
}

fn publisher(
    bus: &Bus,
    topic: &str,
    declaration: &lamp_bus::Declaration,
    source: &str,
) -> Publisher {
    let mut publisher = bus.publisher_declared(topic, declaration, source).unwrap();
    assert!(publisher.stamp_monotonic_clock());
    publisher
}

fn privacy(at: u64, permitted: bool) -> MicrophonePrivacy {
    MicrophonePrivacy {
        stamp: ClockStamp {
            clock_id: "test-boot".into(),
            at_us: at,
            sequence: if at == START && permitted { 1 } else { 2 },
        },
        session_id: "0123456789abcdef".into(),
        controller_boot: "0123456789abcdef0123456789abcdef".into(),
        microphone_generation: 1,
        observed_us: at,
        expires_at_us: at + 50_000,
        permitted,
        physical_muted: Some(!permitted),
        no_slide: false,
    }
}

fn answer(choice: &str, shadow: bool) -> Decision {
    Decision {
        about: AddonAsk::ABOUT.into(),
        choice: choice.into(),
        probability: 0.8,
        answers: Default::default(),
        by: "jev".into(),
        took_ms: 300,
        shadow,
        request: None,
        task: None,
        arrival: None,
        ask: None,
        proposal: Some(PROPOSAL),
    }
}

fn check_decision(said: &mut Subscriber, case: Case) {
    let message = said
        .recv(Duration::ZERO)
        .unwrap()
        .unwrap_or_else(|| panic!("{case:?}: no terminal decision"));
    assert_eq!(message.header.source, "addons");
    assert!(!String::from_utf8_lossy(&message.payload).contains(NOTE));
    let decision: AddonDecision = message.parse().unwrap();
    let (choice, by, why) = case.expected();
    assert_eq!(decision.proposal, PROPOSAL, "{case:?}: {decision:?}");
    assert_eq!(decision.addon, "evening-glow");
    assert_eq!(decision.act, "say");
    assert_eq!(
        (decision.choice.as_str(), decision.by.as_str()),
        (choice, by),
        "{case:?}: {decision:?}"
    );
    assert!(decision.why.starts_with(why), "{case:?}: {decision:?}");
    assert!(
        said.recv(Duration::ZERO).unwrap().is_none(),
        "{case:?}: extra decision"
    );
}

fn through(case: Case) {
    let dir = tempfile::Builder::new()
        .prefix("pa")
        .tempdir_in("/tmp")
        .unwrap();
    let clock = Arc::new(AtomicU64::new(START));
    let wall = Arc::clone(&clock);
    let mono = Arc::clone(&clock);
    let bus = Bus::new(dir.path())
        .unwrap()
        .boot_id(Some("test-boot"))
        .rescan_every(Duration::ZERO)
        .clocks(
            move || wall.load(Ordering::SeqCst) / 1_000,
            move || mono.load(Ordering::SeqCst),
        );
    let mut asks = bus.subscribe(AddonAsk::TOPIC, "policy").unwrap();
    let mut said = bus.subscribe(AddonDecision::TOPIC, "test").unwrap();
    // Seed genuinely fresh state at frozen START; keep each publisher's boot.
    // Expired startup/latest handling and the proposal-wait gap are not tested.
    let mut privacy_writer = publisher(
        &bus,
        MicrophonePrivacy::TOPIC,
        &MicrophonePrivacy::declaration(),
        "voice",
    );
    privacy_writer
        .publish_json(START, &privacy(START, true))
        .unwrap();
    let mut pause = publisher(&bus, Pause::TOPIC, &Pause::declaration(), "keeper");
    pause.publish_json(START, &Pause { paused: false }).unwrap();
    let mut mute = publisher(&bus, VoiceMute::TOPIC, &VoiceMute::declaration(), "voice");
    mute.publish_json(
        START,
        &VoiceMute {
            muted: false,
            reason: None,
            muted_by: None,
            control: false,
            hears_name: false,
        },
    )
    .unwrap();
    let mut voice = publisher(&bus, VoiceState::TOPIC, &VoiceState::declaration(), "voice");
    voice
        .publish_json(
            START,
            &VoiceState {
                state: Voice::Resting,
            },
        )
        .unwrap();
    let mut room = publisher(&bus, RoomState::TOPIC, &RoomState::declaration(), "voice");
    room.publish_json(
        START,
        &RoomState {
            state: Room::Quiet,
            another_voice: None,
        },
    )
    .unwrap();
    let mut proposals = publisher(
        &bus,
        AddonProposal::TOPIC,
        &AddonProposal::declaration(),
        "skills",
    );
    let mut policy = publisher(&bus, Decision::TOPIC, &Decision::declaration(), "policy");
    let mut impostor = publisher(
        &bus,
        Decision::TOPIC,
        &Decision::declaration(),
        "not_policy",
    );
    let proposal = AddonProposal {
        proposal: PROPOSAL,
        addon: "evening-glow".into(),
        version: "1.0.0".into(),
        act: "say".into(),
        why: "music".into(),
        sure: 0.6,
        holds_ms: if case == Case::AtLease { 1_000 } else { 30_000 },
        light: None,
        gesture: None,
        mood: None,
        note: Some(NOTE.into()),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let done = Arc::clone(&stop);
    let mut phase = 0;
    let report = serve_on(
        Config {
            clock_id: Some("test-boot".into()),
            say_quiet: Some(Duration::ZERO),
            run_for: Some(Duration::from_secs(5)),
            ..Config::default()
        },
        stop,
        bus,
        || clock.load(Ordering::SeqCst),
        || {
            phase += 1;
            match phase {
                1 => {
                    // This hook follows actual state ingestion, not subscription readiness.
                    assert_eq!(
                        proposals.publish_json(START, &proposal).unwrap().delivered,
                        1
                    );
                }
                2 => {
                    let message = asks.recv(Duration::ZERO).unwrap().unwrap_or_else(|| {
                        panic!(
                            "{case:?}: no ask; decision: {:?}",
                            said.recv(Duration::ZERO)
                        )
                    });
                    assert_eq!(message.header.source, "addons");
                    let wire: serde_json::Value = serde_json::from_slice(&message.payload).unwrap();
                    assert!(wire.get("note").is_none(), "{wire}");
                    assert!(!String::from_utf8_lossy(&message.payload).contains(NOTE));
                    let ask: AddonAsk = message.parse().unwrap();
                    assert_eq!(ask.proposal, PROPOSAL);
                    assert_eq!(
                        (ask.addon.as_str(), ask.why.as_str()),
                        ("evening-glow", "music")
                    );
                    assert_eq!(ask.sure, proposal.sure);
                    assert!(
                        asks.recv(Duration::ZERO).unwrap().is_none(),
                        "duplicate ask"
                    );
                    assert!(
                        said.recv(Duration::ZERO).unwrap().is_none(),
                        "asking is not a verdict"
                    );
                    let elapsed = match case {
                        Case::None | Case::BeforeDeadline => ASK_WAIT_US - 1,
                        Case::AtDeadline => ASK_WAIT_US,
                        Case::AtLease => 1_000_000,
                        Case::PrivacyStale => PRIVACY_FRESH_US + 1,
                        _ => 0,
                    };
                    let at = START + elapsed;
                    clock.store(at, Ordering::SeqCst);
                    if matches!(case, Case::PrivacyClosed | Case::BeforeDeadline) {
                        // Both messages arrive before the next loop-head state drain.
                        // Only privacy needs renewal just before the 3 s deadline.
                        assert_eq!(
                            privacy_writer
                                .publish_json(at, &privacy(at, case != Case::PrivacyClosed))
                                .unwrap()
                                .delivered,
                            1
                        );
                    }
                    if case != Case::None {
                        let mut reply = answer(
                            if case == Case::Wait {
                                "wait"
                            } else {
                                "say_now"
                            },
                            case == Case::Shadow,
                        );
                        if case == Case::WrongAbout {
                            reply.about = "attention".into();
                        }
                        if case == Case::WrongProposal {
                            reply.proposal = Some(PROPOSAL + 1);
                        }
                        let writer = if case == Case::WrongSource {
                            &mut impostor
                        } else {
                            &mut policy
                        };
                        assert_eq!(writer.publish_json(at, &reply).unwrap().delivered, 1);
                    }
                }
                3 if case.ignored() || case == Case::None => {
                    assert!(
                        said.recv(Duration::ZERO).unwrap().is_none(),
                        "{case:?}: premature verdict"
                    );
                    if case == Case::None {
                        // The unanswered ask survives through deadline - 1 us.
                        clock.store(START + ASK_WAIT_US, Ordering::SeqCst);
                    } else {
                        // A valid WAIT must decide this same ask after the invalid SAY_NOW.
                        assert_eq!(
                            policy
                                .publish_json(START, &answer("wait", false))
                                .unwrap()
                                .delivered,
                            1
                        );
                    }
                }
                3 => {
                    check_decision(&mut said, case);
                    if case == Case::Duplicate {
                        assert_eq!(
                            policy
                                .publish_json(START, &answer("wait", false))
                                .unwrap()
                                .delivered,
                            1
                        );
                    } else {
                        done.store(true, Ordering::SeqCst);
                    }
                }
                4 if case.ignored() || case == Case::None || case == Case::Duplicate => {
                    if case == Case::Duplicate {
                        assert!(
                            said.recv(Duration::ZERO).unwrap().is_none(),
                            "duplicate answer decided twice"
                        );
                    } else {
                        check_decision(&mut said, case);
                    }
                    done.store(true, Ordering::SeqCst);
                }
                _ => panic!("{case:?}: unexpected phase {phase}"),
            }
            if phase >= 3 {
                assert!(
                    asks.recv(Duration::ZERO).unwrap().is_none(),
                    "{case:?}: extra ask"
                );
            }
        },
    )
    .unwrap();
    let phases = if case.ignored() || matches!(case, Case::None | Case::Duplicate) {
        4
    } else {
        3
    };
    assert_eq!(phase, phases, "{case:?}: watchdog ended before completion");
    assert!(done.load(Ordering::SeqCst));
    let kept = u64::from(case.expected().0 == "kept");
    assert_eq!(
        report,
        Report {
            kept,
            dropped: 1 - kept,
            ..Report::default()
        },
        "{case:?}"
    );
    assert!(asks.recv(Duration::ZERO).unwrap().is_none());
    assert!(said.recv(Duration::ZERO).unwrap().is_none());
}

#[test]
fn a_say_is_asked_of_the_policy_and_kept_or_dropped_by_its_answer() {
    for case in [Case::SayNow, Case::Wait, Case::Shadow, Case::None] {
        through(case);
    }
}

#[test]
fn unrelated_answers_leave_the_ask_pending_and_duplicates_do_not_decide_twice() {
    for case in [
        Case::WrongSource,
        Case::WrongAbout,
        Case::WrongProposal,
        Case::Duplicate,
    ] {
        through(case);
    }
}

#[test]
fn a_policy_yes_still_checks_privacy_and_both_deadlines() {
    for case in [
        Case::PrivacyClosed,
        Case::PrivacyStale,
        Case::BeforeDeadline,
        Case::AtDeadline,
        Case::AtLease,
    ] {
        through(case);
    }
}
