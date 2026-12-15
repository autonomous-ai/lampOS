use super::*;
/// `LAMP_ENDPOINT_PAUSE_JOIN` (#4449): only a line a confident verdict
/// ended, with the switch, is kept back, for the rest of the grace from
/// when its speech ended (the block that ended it less the 400 ms the
/// commit waited); off, any other end, an offline turn, or a queue at its
/// bound (the End's slot) sends nothing.
#[test]
fn only_a_confident_end_keeps_its_answer_back_for_the_grace() {
    let end = |basis| crate::activity::EndpointDecision {
        basis,
        silence_ms: 400,
        probability: Some(0.98),
        fallback: None,
        verdict: None,
        short_asks: 0,
        speech_ms: None,
        rechecked_from: None,
        unfinished_wait_ms: None,
    };
    let (confident, other) = (end("model_complete"), end("silence_fallback"));
    let note = |on, decision, local_only, queued| {
        pause_join_note(
            on,
            decision,
            7,
            local_only,
            3,
            (10_000_000, 10_150_000),
            (queued, 64),
        )
    };
    // Speech ended at 9.6 s; told at 10.15 s: 950 ms of the 1.5 s are left.
    assert!(matches!(
        note(true, Some(&confident), false, 63),
        Some((
            ProviderInput::PauseJoin {
                request: 7,
                privacy_generation: 3,
                kept_ms: 950,
            },
            9_600_000
        ))
    ));
    assert!(note(false, Some(&confident), false, 0).is_none(), "off");
    assert!(note(true, Some(&other), false, 0).is_none());
    assert!(note(true, None, false, 0).is_none());
    assert!(note(true, Some(&confident), true, 0).is_none(), "offline");
    assert!(
        note(true, Some(&confident), false, 64).is_none(),
        "the End's slot"
    );
}

/// The same caller (#9697 goal 2): the line's speech goes before its
/// end only with the one simple rule, never for a local-only turn, and never into
/// the End's last slot; its numbers are the detector's speech blocks.
#[test]
fn the_voiced_note_goes_only_with_the_simple_rule_and_a_free_slot() {
    let levels: VecDeque<(u64, u8)> = [(1_000_000, 30), (1_010_000, 90), (1_020_000, 60)]
        .into_iter()
        .collect();
    let note = |on, local_only, queued| {
        voiced_note(on, &levels, 1_800_000, 7, local_only, 3, (queued, 64))
    };
    assert!(matches!(
        note(true, false, 0),
        Some(ProviderInput::Voiced {
            request: 7,
            privacy_generation: 3,
            blocks: 3,
            span_ms: 800,
            median: 60,
            upper_tenth: 90,
        })
    ));
    assert!(
        note(false, false, 0).is_none(),
        "without the simple rule nothing more is sent"
    );
    assert!(
        note(true, true, 0).is_none(),
        "a local-only turn's request never went out"
    );
    assert!(note(true, false, 64).is_none(), "the End keeps its slot");
    assert!(
        matches!(
            voiced_note(true, &VecDeque::new(), 1_800_000, 7, false, 3, (0, 64)),
            Some(ProviderInput::Voiced {
                blocks: 0,
                span_ms: 0,
                median: 0,
                upper_tenth: 0,
                ..
            })
        ),
        "no speech block: none voiced"
    );
}
