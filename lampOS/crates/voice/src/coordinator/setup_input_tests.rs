use super::*;
use crate::provider_worker::SetupCapture;

fn frame(sequence: u64, at: u64) -> ObservedAudio {
    ObservedAudio {
        sequence,
        captured_at_us: at,
        capture_span_us: None,
        samples: [0; 160],
    }
}
fn clear_audio() -> (PlaybackMask, Vec<ObservedAudio>) {
    let mut mask = PlaybackMask::new(crate::options::TurnTaking::V1Baseline);
    let audio = vec![frame(1, 1_010_000), frame(2, 1_020_000)];
    for frame in &audio {
        mask.remember_read(
            frame.sequence,
            frame.captured_at_us - 10_000,
            frame.captured_at_us,
            frame.captured_at_us,
        )
        .unwrap();
    }
    (mask, audio)
}

#[test]
fn setup_person_input_needs_exact_sent_capture_and_current_privacy_once() {
    let (mask, audio) = clear_audio();
    let mut proof = SetupInputProof::from_audio(&mask, &audio, (7, 9)).unwrap();
    let capture = proof.capture;
    assert!(!proof.take((7, 9), capture), "no marker sent");
    proof.sent = true;
    assert!(!proof.take((8, 9), capture), "microphone privacy changed");
    assert!(!proof.take((7, 10), capture), "camera privacy changed");
    assert!(!proof.take(
        (7, 9),
        SetupCapture {
            last_read_us: capture.last_read_us + 1,
            ..capture
        }
    ));
    assert!(proof.take((7, 9), capture));
    assert!(!proof.take((7, 9), capture), "duplicate delayed transcript");
}

#[test]
fn setup_person_input_cannot_join_unknown_mixed_or_noncontiguous_audio() {
    let (mut mask, audio) = clear_audio();
    for invalid in [
        frame(4, 1_030_000),
        frame(3, 1_020_000),
        frame(3, 1_030_000),
    ] {
        let mut proof = SetupInputProof::from_audio(&mask, &audio, (7, 9)).unwrap();
        proof.observe(&mask, &invalid);
        proof.sent = true;
        assert!(!proof.take((7, 9), proof.capture));
    }
    let mut proof = SetupInputProof::from_audio(&mask, &audio, (7, 9)).unwrap();
    mask.remember_read(3, 1_020_000, 1_030_000, 1_030_000)
        .unwrap();
    proof.sent = true;
    proof.observe(&mask, &frame(3, 1_030_000));
    assert!(!proof.take((7, 9), proof.capture), "input after sealed End");
    assert!(SetupInputProof::from_audio(&mask, &[], (7, 9)).is_none());
}

#[test]
fn setup_proof_cannot_be_manufactured_from_a_disabled_playback_mask() {
    let (_, audio) = clear_audio();
    let mask = PlaybackMask::new(crate::options::TurnTaking::VadOnly);
    let mut proof = SetupInputProof::from_audio(&mask, &audio, (7, 9)).unwrap();
    proof.sent = true;
    assert!(!proof.take((7, 9), proof.capture));
}

#[test]
#[ignore = "host microbenchmark; run alone, not an acoustic latency measurement"]
fn setup_endpoint_proof_cost() {
    let mut mask = PlaybackMask::new(crate::options::TurnTaking::V1Baseline);
    for sequence in 1..=80 {
        let at = 1_000_000 + sequence * 1_000;
        mask.remember_read(sequence, at - 1_000, at, at).unwrap();
    }
    let prefix = [frame(79, 1_079_000)];
    let proof = SetupInputProof::from_audio(&mask, &prefix, (7, 9)).unwrap();
    let final_block = frame(80, 1_080_000);
    let mut costs = Vec::with_capacity(10_000);
    for _ in 0..10_000 {
        let mut current = std::hint::black_box(proof);
        let start = std::time::Instant::now();
        current.observe(
            std::hint::black_box(&mask),
            std::hint::black_box(&final_block),
        );
        costs.push(start.elapsed().as_nanos());
        assert!(std::hint::black_box(current.clear));
    }
    let first = costs[0];
    costs.sort_unstable();
    eprintln!(
        "setup endpoint proof, host debug, 10000 samples: first_ns={first} p50_ns={} p95_ns={} max_ns={}",
        costs[5_000], costs[9_500], costs[9_999]
    );
    assert!(
        costs[9_500] < 1_000_000,
        "endpoint check p95 budget is 1 ms"
    );
}

#[test]
fn setup_proof_marker_precedes_end_once_and_cannot_grow_a_full_terminal_queue() {
    let (_, mut reply, _) = super::tests::active_reply();
    let (mask, audio) = clear_audio();
    let proof = SetupInputProof::from_audio(&mask, &audio, (7, 9)).unwrap();
    let mut queue = VecDeque::new();
    reply.setup_input = Some(proof);
    queue_setup_input(&mut queue, &mut reply, 7, 2, true);
    queue_setup_input(&mut queue, &mut reply, 7, 2, true);
    queue_input_end(&mut queue, &reply, 7, 2, false, false).unwrap();
    assert_eq!(queue.len(), 2);
    assert!(
        matches!(queue.pop_front(), Some(ProviderInput::SetupInput { capture, .. })
        if capture == proof.capture)
    );
    assert!(matches!(queue.pop_front(), Some(ProviderInput::End { .. })));

    reply.setup_input = Some(proof);
    for _ in 0..2 {
        queue.push_back(ProviderInput::Audio {
            request: reply.owner.turn(),
            privacy_generation: 7,
            sequence: 1,
            read_completed_at_us: 1_010_000,
            capture_span_us: None,
            samples: vec![1; 160],
        });
    }
    queue_setup_input(&mut queue, &mut reply, 7, 2, true);
    assert!(!reply.setup_input.unwrap().sent);
    queue_input_end(&mut queue, &reply, 7, 2, false, false).unwrap();
    assert_eq!(queue.len(), 3);
    assert!(
        !queue
            .iter()
            .any(|input| matches!(input, ProviderInput::SetupInput { .. }))
    );
}

#[test]
fn idle_start_controls_are_forwarded_on_each_person_turn_without_starting_the_walk() {
    use crate::onboarding::{self, walk_v2};
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            walk_v2::set_state(None);
            onboarding::set_under_way(false);
        }
    }
    let _reset = Reset;
    onboarding::set_under_way(false);
    onboarding::set_updating(None);
    let state = walk_v2::StateLines {
        explicit_start_required: true,
        walk_id: Some(71),
        evidence_generation: 9,
        ..Default::default()
    };
    walk_v2::set_state(Some(state.clone()));
    let (mut owner, mut reply, _) = super::tests::active_reply();
    let mut queue = VecDeque::new();
    let mut told = None;
    for expected_turn in 1..=2 {
        tell_walk(&mut queue, &mut told, Some(&reply), 7, true, None);
        let Some(ProviderInput::WalkUnderWay {
            request,
            on,
            state: sent,
            ..
        }) = queue.pop_front()
        else {
            panic!("idle controls were not forwarded");
        };
        assert_eq!(request, reply.owner.turn());
        assert_eq!(request, expected_turn);
        assert!(!on);
        assert_eq!(sent.as_deref(), Some(&state));
        tell_walk(&mut queue, &mut told, Some(&reply), 7, true, None);
        assert!(queue.is_empty(), "one update per turn");
        owner.cancel_turn(now(), reply.owner).unwrap();
        reply.owner = owner.admit(now(), AdmittedInput::NewTurn).unwrap();
    }
    assert!(!onboarding::under_way_now());
}
