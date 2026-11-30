use super::*;
use crate::{
    Cadence, World,
    read::{Counts, Input, feed},
};
use lamp_bus::Header;
use lamp_msgs::{FaceAttention, TalkingTo};
use serde_json::{Value, json};

const START: u64 = 100_000_000;
const WALL: u64 = 1_900_000_000_000;
const CLOCK: &str = "attention-test-clock";

fn clock(now: u64) -> Clock<'static> {
    Clock {
        boot: Some(CLOCK),
        now_us: now,
        now_unix_ms: WALL + (now - START) / 1_000,
    }
}

fn face(id: &str, facing: Option<bool>, mouth: Option<bool>, known: bool) -> FaceAttention {
    FaceAttention {
        id: id.into(),
        facing_lamp: facing,
        mouth_moving: mouth,
        known,
    }
}

fn sent(value: Value, at: u64, seq: u64) -> Message {
    Message {
        header: Header {
            topic: HumanAttention::TOPIC.into(),
            kind: Kind::Latest,
            enc: lamp_bus::JSON.into(),
            type_name: Some(HumanAttention::TYPE.into()),
            source: HumanAttention::SOURCE.into(),
            boot: "0123456789abcdef".into(),
            seq,
            at_us: at,
            at_unix_ms: WALL + (at - START) / 1_000,
            expires_ms: Some(2_000),
            clock: Some(CLOCK.into()),
        },
        payload: serde_json::to_vec(&value).unwrap(),
        gap: 0,
        publisher_restarted: false,
        expired: false,
    }
}

fn observed(faces: Vec<FaceAttention>, at: u64, seq: u64) -> Message {
    sent(
        serde_json::to_value(HumanAttention {
            observed: true,
            faces,
        })
        .unwrap(),
        at,
        seq,
    )
}

fn positive(at: u64, seq: u64) -> Message {
    observed(vec![face("f1", Some(true), Some(true), true)], at, seq)
}

fn heard(at: u64, seq: u64) -> Message {
    let mut message = sent(
        json!({"text":"private canary words", "finished":false}),
        at,
        seq,
    );
    message.header.topic = Speech::TOPICS[0].into();
    message.header.type_name = Some(Speech::TYPE.into());
    message.header.source = "voice".into();
    message.header.kind = Kind::Event;
    message.header.expires_ms = None;
    message
}

fn take(world: &mut World, input: Input, message: &Message, now: u64) -> Counts {
    let mut counts = Counts::default();
    feed(world, input, message, clock(now), &mut counts);
    counts
}

#[test]
fn unavailable_and_observed_empty_are_distinct_without_legacy_fallback() {
    let mut world = World::with_attention(true);
    let missing = world.snapshot(START, false);
    assert_eq!(missing.attention, Some(AttentionState::Unknown));
    assert_eq!((missing.people_in_view, missing.facing_lamp), (0, 0));
    take(
        &mut world,
        Input::Attention,
        &observed(vec![], START, 1),
        START,
    );
    let empty = world.snapshot(START, false);
    assert_eq!(empty.attention, Some(AttentionState::Observed));
    assert_eq!((empty.people_in_view, empty.known_in_view), (0, 0));
    assert_ne!(missing, empty);
    // A healthy publisher's unchanged empty payload still expires by capture.
    assert_eq!(
        world.snapshot(START + LASTS_US, false).attention,
        Some(AttentionState::Unknown)
    );
    take(
        &mut world,
        Input::Attention,
        &positive(START + LASTS_US + 1, 2),
        START + LASTS_US + 1,
    );
    take(
        &mut world,
        Input::Attention,
        &sent(
            json!({"observed":false,"faces":[]}),
            START + LASTS_US + 2,
            3,
        ),
        START + LASTS_US + 2,
    );
    let unavailable = world.snapshot(START + LASTS_US + 2, false);
    assert_eq!(unavailable.attention, Some(AttentionState::Unknown));
    assert_eq!(
        (
            unavailable.people_in_view,
            unavailable.known_in_view,
            unavailable.facing_lamp
        ),
        (0, 0, 0)
    );
    unavailable.check().unwrap();
}

#[test]
fn only_a_single_tracks_facing_and_mouth_with_a_fresh_line_mean_lamp() {
    let cases = [
        (
            vec![face("f1", Some(true), Some(true), false)],
            TalkingTo::Lamp,
        ),
        (
            vec![face("f1", Some(true), Some(false), true)],
            TalkingTo::Unknown,
        ),
        (vec![face("f1", Some(true), None, true)], TalkingTo::Unknown),
        (vec![face("f1", None, Some(true), true)], TalkingTo::Unknown),
        (
            vec![
                face("f1", Some(true), Some(false), true),
                face("f2", Some(false), Some(true), true),
            ],
            TalkingTo::Unknown,
        ),
        (
            vec![
                face("f1", Some(false), Some(true), true),
                face("f2", Some(false), Some(true), true),
            ],
            TalkingTo::Unknown,
        ),
    ];
    for (faces, expected) in cases {
        let mut world = World::with_attention(true);
        take(
            &mut world,
            Input::Attention,
            &observed(faces, START, 1),
            START,
        );
        assert_eq!(world.snapshot(START, false).talking_to, TalkingTo::Unknown);
        let counts = take(&mut world, Input::Heard, &heard(START + 1, 1), START + 1);
        assert_eq!(counts.received, 1);
        let state = world.snapshot(START + 1, false);
        assert_eq!(state.talking_to, expected, "{state:?}");
        state.check().unwrap();
    }
}

#[test]
fn counts_are_from_one_observation_and_never_retain_tracks_or_words() {
    let mut world = World::with_attention(true);
    let value = observed(
        vec![
            face("f4294967295", Some(true), Some(true), true),
            face("f42", None, None, true),
            face("f3", Some(false), Some(false), false),
        ],
        START,
        1,
    );
    take(&mut world, Input::Attention, &value, START);
    take(&mut world, Input::Heard, &heard(START, 1), START);
    // Legacy, independently arriving faces cannot contradict these counts.
    world.faces(&lamp_msgs::Faces { faces: vec![] }, START + 1);
    let state = world.snapshot(START + 1, false);
    assert_eq!(
        (state.people_in_view, state.known_in_view, state.facing_lamp),
        (3, 2, 1)
    );
    state.check().unwrap();
    for text in [serde_json::to_string(&state).unwrap(), format!("{world:?}")] {
        for private in [
            "f4294967295",
            "f42",
            "private canary",
            "mouth_moving",
            "facing_mouth\":",
        ] {
            assert!(!text.contains(private), "{text}");
        }
    }
}

#[test]
fn the_switch_off_preserves_the_legacy_wire_and_ignores_attention() {
    let mut world = World::new();
    let before = world.snapshot(START, false);
    let counts = take(&mut world, Input::Attention, &positive(START, 1), START);
    assert_eq!(counts, Counts::default());
    assert_eq!(world.snapshot(START, false), before);
    assert!(
        !serde_json::to_string(&before)
            .unwrap()
            .contains("attention")
    );
    assert_eq!(world.output_lifetime(START), lamp_msgs::WorldState::LASTS);
}

#[test]
fn invalid_envelopes_clear_positive_evidence_without_poisoning_future_captures() {
    let mut bads = Vec::new();
    let base = positive(START + 1, 2);
    macro_rules! bad {
        ($field:ident, $value:expr) => {{
            let mut m = base.clone();
            m.header.$field = $value;
            bads.push(m);
        }};
    }
    bad!(source, "other".into());
    bad!(topic, "humans/other".into());
    bad!(type_name, None);
    bad!(kind, Kind::Event);
    bad!(enc, "bytes".into());
    bad!(boot, "not-a-publisher".into());
    bad!(seq, 0);
    bad!(at_us, 0);
    bad!(at_us, START + LASTS_US);
    bad!(clock, None);
    bad!(clock, Some("another-kernel-boot".into()));
    bad!(expires_ms, None);
    bad!(expires_ms, Some(2_001));
    for bad in bads {
        let mut world = World::with_attention(true);
        take(&mut world, Input::Attention, &positive(START, 1), START);
        let counts = take(&mut world, Input::Attention, &bad, START + 2);
        assert_eq!(counts.refused, 1, "{:?}", bad.header);
        assert_eq!(
            world.snapshot(START + 2, false).attention,
            Some(AttentionState::Unknown)
        );
        take(
            &mut world,
            Input::Attention,
            &positive(START + 3, 3),
            START + 3,
        );
        assert_eq!(
            world.snapshot(START + 3, false).attention,
            Some(AttentionState::Observed)
        );
    }
    let mut world = World::with_attention(true);
    let mut counts = Counts::default();
    feed(
        &mut world,
        Input::Attention,
        &positive(START, 1),
        Clock {
            boot: None,
            ..clock(START)
        },
        &mut counts,
    );
    assert_eq!(counts.refused, 1);
}

#[test]
fn closed_shape_and_size_are_checked_before_reducing_any_face() {
    let mut bads = vec![
        json!({"observed":false,"faces":[{"id":"f1","facing_lamp":true,"mouth_moving":true,"known":true}]}),
        json!({"observed":true,"faces":[{"id":"person-canary","facing_lamp":true,"mouth_moving":true,"known":true}]}),
        json!({"observed":true,"faces":[],"name":"private canary"}),
    ];
    let duplicate = face("f1", Some(true), Some(true), true);
    bads.push(
        serde_json::to_value(HumanAttention {
            observed: true,
            faces: vec![duplicate; 2],
        })
        .unwrap(),
    );
    bads.push(
        serde_json::to_value(HumanAttention {
            observed: true,
            faces: (1..=17)
                .map(|n| face(&format!("f{n}"), None, None, false))
                .collect(),
        })
        .unwrap(),
    );
    for bad in bads {
        let mut world = World::with_attention(true);
        take(&mut world, Input::Attention, &positive(START, 1), START);
        let counts = take(
            &mut world,
            Input::Attention,
            &sent(bad, START + 1, 2),
            START + 1,
        );
        assert_eq!(counts.received, 0);
        assert_eq!(counts.refused + counts.unreadable, 1);
        assert_eq!(
            world.snapshot(START + 1, false).attention,
            Some(AttentionState::Unknown)
        );
    }
    let mut long = positive(START, 1);
    long.payload.resize(MOST_BYTES + 1, b' ');
    let mut world = World::with_attention(true);
    assert_eq!(take(&mut world, Input::Attention, &long, START).refused, 1);
}

#[test]
fn exact_deadline_repeats_and_backwards_captures_never_refresh_a_look() {
    let mut world = World::with_attention(true);
    take(&mut world, Input::Attention, &positive(START, 2), START);
    assert_eq!(
        world.snapshot(START + LASTS_US - 1, false).attention,
        Some(AttentionState::Observed)
    );
    assert_eq!(
        world.snapshot(START + LASTS_US, false).attention,
        Some(AttentionState::Unknown)
    );
    assert_eq!(
        take(
            &mut world,
            Input::Attention,
            &positive(START, 3),
            START + LASTS_US
        )
        .late,
        1
    );
    take(
        &mut world,
        Input::Attention,
        &positive(START + LASTS_US + 5, 4),
        START + LASTS_US + 5,
    );
    assert_eq!(
        take(
            &mut world,
            Input::Attention,
            &positive(START + LASTS_US + 4, 5),
            START + LASTS_US + 6
        )
        .late,
        1
    );
    assert_eq!(
        world.snapshot(START + LASTS_US + 6, false).attention,
        Some(AttentionState::Unknown)
    );
}

#[test]
fn a_restarted_eyes_publisher_and_an_unavailable_look_retire_heard_context() {
    let mut world = World::with_attention(true);
    take(&mut world, Input::Attention, &positive(START, 1), START);
    take(&mut world, Input::Heard, &heard(START + 1, 1), START + 1);
    assert_eq!(world.snapshot(START + 1, false).talking_to, TalkingTo::Lamp);
    let mut restarted = positive(START + 2, 1);
    restarted.header.boot = "fedcba9876543210".into();
    restarted.publisher_restarted = true;
    take(&mut world, Input::Attention, &restarted, START + 2);
    assert_eq!(
        world.snapshot(START + 2, false).talking_to,
        TalkingTo::Unknown
    );
    take(&mut world, Input::Heard, &heard(START + 3, 2), START + 3);
    assert_eq!(world.snapshot(START + 3, false).talking_to, TalkingTo::Lamp);
    world.attention.gone(START + 4);
    assert_eq!(
        world.snapshot(START + 4, false).attention,
        Some(AttentionState::Unknown)
    );
    assert_eq!(
        take(&mut world, Input::Attention, &restarted, START + 5).late,
        1
    );
}

#[test]
fn heard_evidence_has_its_own_freshness_and_does_not_accept_sound_scores_as_words() {
    let mut world = World::with_attention(true);
    take(&mut world, Input::Heard, &heard(START, 1), START);
    take(
        &mut world,
        Input::Attention,
        &positive(START + 1_000_000, 1),
        START + 1_000_000,
    );
    assert_eq!(
        world.snapshot(START + 1_000_000, false).talking_to,
        TalkingTo::Lamp
    );
    assert_eq!(
        world.output_lifetime(START + 1_500_000),
        Duration::from_millis(500)
    );
    assert_eq!(
        world.snapshot(START + LASTS_US, false).talking_to,
        TalkingTo::Unknown
    );
    assert_eq!(
        world.snapshot(START + LASTS_US, false).attention,
        Some(AttentionState::Observed)
    );
    let mut empty = heard(START + LASTS_US + 1, 2);
    empty.payload = serde_json::to_vec(&json!({"text":"", "finished":false})).unwrap();
    take(&mut world, Input::Heard, &empty, START + LASTS_US + 1);
    assert_eq!(
        world.snapshot(START + LASTS_US + 1, false).talking_to,
        TalkingTo::Unknown
    );
    let mut foreign = heard(START + LASTS_US + 2, 3);
    foreign.header.source = "ears".into();
    let counts = take(&mut world, Input::Heard, &foreign, START + LASTS_US + 2);
    assert_eq!((counts.received, counts.refused), (0, 1));
    assert_eq!(
        world.snapshot(START + LASTS_US + 2, false).talking_to,
        TalkingTo::Unknown
    );
    // Legacy voice/heard lacks a kernel stamp: explicitly bounded by both
    // existing local monotonic and wall timestamps, never acoustic time.
    let mut legacy = heard(START + LASTS_US + 3, 4);
    legacy.header.clock = None;
    assert_eq!(
        take(&mut world, Input::Heard, &legacy, START + LASTS_US + 3).received,
        1
    );
    legacy.header.at_unix_ms = WALL - 5_000;
    legacy.header.seq += 1;
    legacy.header.at_us += 1;
    assert_eq!(
        take(&mut world, Input::Heard, &legacy, START + LASTS_US + 4).late,
        1
    );
}

#[test]
fn fresh_unchanged_counts_renew_a_short_lease_but_stale_evidence_does_not() {
    let mut world = World::with_attention(true);
    let mut cadence = Cadence::default();
    let now = START + LASTS_US - 40_000;
    take(&mut world, Input::Attention, &positive(START, 1), now);
    let lasting = world.output_lifetime(now);
    assert_eq!(lasting, Duration::from_millis(40));
    assert!(
        cadence
            .take_for(world.snapshot(now, false), now, lasting)
            .is_some()
    );
    let later = now + 10_000;
    let lasting = world.output_lifetime(later);
    assert!(
        cadence
            .take_for(world.snapshot(later, false), later, lasting)
            .is_none()
    );
    take(&mut world, Input::Attention, &positive(later, 2), later);
    let lasting = world.output_lifetime(later);
    assert_eq!(lasting, Duration::from_secs(2));
    assert!(
        cadence
            .take_for(world.snapshot(later, false), later, lasting)
            .is_some()
    );
    let expired = later + LASTS_US;
    let state = world.snapshot(expired, false);
    assert_eq!(state.attention, Some(AttentionState::Unknown));
    assert!(
        cadence
            .take_for(state, expired, world.output_lifetime(expired))
            .is_some()
    );
}

#[test]
fn cleared_lines_cannot_return_from_queued_events() {
    for boundary in 0..5 {
        let mut world = World::with_attention(true);
        take(&mut world, Input::Attention, &positive(START, 1), START);
        take(&mut world, Input::Heard, &heard(START + 1, 1), START + 1);
        match boundary {
            0 => {
                take(
                    &mut world,
                    Input::Attention,
                    &sent(json!({"observed":false,"faces":[]}), START + 3, 2),
                    START + 3,
                );
            }
            1 => {
                take(
                    &mut world,
                    Input::Attention,
                    &observed(vec![], START + 3, 2),
                    START + 3,
                );
            }
            2 => world.attention.gone(START + 3),
            3 => world.voice_gone(START + 3),
            _ => {
                let mut restarted = positive(START + 3, 1);
                restarted.header.boot = "fedcba9876543210".into();
                take(&mut world, Input::Attention, &restarted, START + 3);
            }
        }
        let mut next = positive(START + 4, 3);
        if boundary == 4 {
            next.header.boot = "fedcba9876543210".into();
        }
        take(&mut world, Input::Attention, &next, START + 4);
        assert_eq!(
            take(&mut world, Input::Heard, &heard(START + 2, 2), START + 4).late,
            1
        );
        assert_eq!(
            world.snapshot(START + 4, false).talking_to,
            TalkingTo::Unknown
        );
        take(&mut world, Input::Heard, &heard(START + 5, 3), START + 5);
        assert_eq!(world.snapshot(START + 5, false).talking_to, TalkingTo::Lamp);
    }
}

#[test]
fn refused_attention_retires_queued_heard_through_the_trusted_read_time() {
    let mut refused = Vec::new();
    let base = positive(START + 3, 2);
    let mut foreign = base.clone();
    foreign.header.source = "foreign".into();
    refused.push(foreign);
    let mut unstamped = base.clone();
    unstamped.header.clock = None;
    refused.push(unstamped);
    let mut future = base.clone();
    future.header.at_us = START + LASTS_US;
    refused.push(future);
    let mut repeated = base.clone();
    repeated.header.at_us = START;
    refused.push(repeated);
    let mut malformed = base.clone();
    malformed.payload = b"{not json".to_vec();
    refused.push(malformed);
    let mut oversized = base;
    oversized.payload.resize(MOST_BYTES + 1, b' ');
    refused.push(oversized);
    for bad in refused {
        let mut world = World::with_attention(true);
        take(&mut world, Input::Attention, &positive(START, 1), START);
        take(&mut world, Input::Heard, &heard(START + 1, 1), START + 1);
        assert_eq!(world.snapshot(START + 1, false).talking_to, TalkingTo::Lamp);
        let counts = take(&mut world, Input::Attention, &bad, START + 10);
        assert_eq!(counts.refused + counts.late + counts.unreadable, 1);
        take(
            &mut world,
            Input::Attention,
            &positive(START + 12, 3),
            START + 12,
        );
        // It arrived after the refusal, but was captured before that read.
        let queued = take(&mut world, Input::Heard, &heard(START + 8, 2), START + 12);
        assert_eq!(queued.late, 1, "refused envelope: {:?}", bad.header);
        assert_eq!(
            world.snapshot(START + 12, false).talking_to,
            TalkingTo::Unknown
        );
        // A bogus future timestamp must not poison the next real line.
        take(&mut world, Input::Heard, &heard(START + 13, 3), START + 13);
        assert_eq!(
            world.snapshot(START + 13, false).talking_to,
            TalkingTo::Lamp
        );
    }
}

#[test]
fn a_gap_may_supply_counts_but_cannot_assume_no_retirement_was_skipped() {
    let mut world = World::with_attention(true);
    take(&mut world, Input::Attention, &positive(START, 1), START);
    take(&mut world, Input::Heard, &heard(START + 1, 1), START + 1);
    let mut after_gap = positive(START + 4, 4);
    after_gap.gap = 2;
    take(&mut world, Input::Attention, &after_gap, START + 4);
    let state = world.snapshot(START + 4, false);
    assert_eq!(state.attention, Some(AttentionState::Observed));
    assert_eq!((state.people_in_view, state.facing_lamp), (1, 1));
    assert_eq!(state.talking_to, TalkingTo::Unknown);
    assert_eq!(
        take(&mut world, Input::Heard, &heard(START + 3, 2), START + 4).late,
        1
    );
    take(&mut world, Input::Heard, &heard(START + 5, 3), START + 5);
    assert_eq!(world.snapshot(START + 5, false).talking_to, TalkingTo::Lamp);
}
