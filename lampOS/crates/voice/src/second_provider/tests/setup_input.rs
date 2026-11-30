use super::*;
use crate::provider_worker::SetupCapture;

struct WalkSwitch;
impl WalkSwitch {
    fn on() -> Self {
        crate::onboarding::walk_v2::set_on_for_test(true);
        Self
    }
}
impl Drop for WalkSwitch {
    fn drop(&mut self) {
        crate::onboarding::walk_v2::set_on_for_test(false);
        crate::onboarding::walk_v2::set_state(None);
        crate::onboarding::set_under_way(false);
    }
}

fn captured(request: u64, sequence: u64) -> ProviderInput {
    ProviderInput::Audio {
        request,
        privacy_generation: 1,
        sequence,
        read_completed_at_us: 1_000_000 + sequence * 10_000,
        samples: vec![1; lamp_audio::CAPTURE_SAMPLES],
    }
}
fn proof(request: u64) -> ProviderInput {
    ProviderInput::SetupInput {
        request,
        privacy_generation: 1,
        camera_generation: 1,
        capture: SetupCapture {
            first_read_us: 1_010_000,
            last_read_us: 1_020_000,
        },
    }
}
async fn person_words(engine: &mut Engine) -> Vec<(u64, SetupCapture, String)> {
    let mut words = Vec::new();
    loop {
        match tokio::time::timeout(Duration::from_secs(2), engine.next())
            .await
            .unwrap()
        {
            ProviderOutput::PersonTranscript {
                request,
                privacy_generation,
                capture,
                text,
            } => {
                assert_eq!(privacy_generation, 1);
                words.push((request, capture, text));
            }
            ProviderOutput::TurnComplete { .. } => return words,
            ProviderOutput::TurnFailed { .. } => panic!("scripted input failed"),
            _ => {}
        }
    }
}

#[tokio::test]
async fn setup_words_have_the_original_capture_join_only_after_input_checks() {
    let _switch = WalkSwitch::on();
    for mode in 0..8 {
        let script = Arc::new(Script {
            heard: Mutex::new([Ok("Hey Lamp, try again.".to_owned())].into()),
            chats: Mutex::new([vec![text("Okay."), Ok(ChatEvent::Done)]].into()),
            ..Script::default()
        });
        let (mut engine, _, _) = scripted(script);
        engine.privacy((true, 1, true, 1));
        let mut begin = start(1);
        if mode == 3
            && let ProviderInput::Start {
                over_the_lamps_voice,
                ..
            } = &mut begin
        {
            *over_the_lamps_voice = true;
        }
        engine.submit(begin);
        engine.submit(captured(1, 1));
        engine.submit(captured(1, 2));
        if mode == 4 {
            engine
                .turn
                .as_ref()
                .unwrap()
                .audio
                .as_ref()
                .unwrap()
                .try_send(LinePart::Sound(vec![1; 160], false, 0))
                .unwrap();
        }
        if mode != 1 {
            let mut marker = proof(1);
            if mode == 2
                && let ProviderInput::SetupInput { capture, .. } = &mut marker
            {
                capture.first_read_us -= 1;
            }
            if mode == 6
                && let ProviderInput::SetupInput {
                    camera_generation, ..
                } = &mut marker
            {
                *camera_generation = 2;
            }
            engine.submit(marker);
        }
        engine.submit(end(1));
        if mode == 5 {
            engine.privacy((true, 1, false, 2));
            engine.privacy((true, 1, true, 3));
        }
        if mode == 7 {
            engine.privacy((false, 2, true, 1));
            engine.privacy((true, 3, true, 1));
        }
        let words = person_words(&mut engine).await;
        assert_eq!(words.len(), usize::from(mode == 0), "mode {mode}");
        if mode == 0 {
            assert_eq!(words[0].0, 1);
            assert_eq!(words[0].2, "Hey Lamp, try again.");
        }
    }
}

#[tokio::test]
async fn a_new_turn_or_privacy_change_revokes_setup_posting_authority() {
    let _switch = WalkSwitch::on();
    let (mut engine, _, _) = scripted(Arc::new(Script::default()));
    engine.privacy((true, 1, true, 1));
    engine.submit(start(1));
    engine.submit(captured(1, 1));
    engine.submit(captured(1, 2));
    engine.submit(proof(1));
    let turn = SpokenTurn {
        request: 1,
        session: 1,
        privacy_generation: 1,
        captured: true,
        setup_words: Some(setup_words_digest("start setup")),
        enrollment_generation: crate::remember_speaker::generation(),
        confirmation_generation: None,
    };
    assert!(setup_authorized(&engine.shared, turn));
    assert_ne!(
        turn.setup_words,
        Some(setup_words_digest("old words start setup"))
    );
    engine.privacy((true, 1, false, 2));
    engine.privacy((true, 1, true, 3));
    assert!(!setup_authorized(&engine.shared, turn));
    engine.submit(start(2));
    assert!(!setup_authorized(&engine.shared, turn));
    assert!(engine.shared.setup_authority.lock().unwrap().is_none());
}

#[tokio::test]
async fn unproved_start_words_cannot_arm_a_later_setup_confirmation() {
    use crate::onboarding::{self, walk_v2};
    let _switch = WalkSwitch::on();
    for (words, mode) in ["start setup", "Hey Lamp, redo the setup"]
        .into_iter()
        .flat_map(|words| (0..3).map(move |mode| (words, mode)))
    {
        walk_v2::set_state(None);
        onboarding::set_under_way(false);
        onboarding::set_updating(None);
        let state = walk_v2::StateLines {
            which: "Setup is idle.".into(),
            explicit_start_required: true,
            walk_id: Some(71),
            evidence_generation: 9,
            talk: walk_v2::talk_lines(onboarding::Step::WhereYouSit, 6, None),
            ..Default::default()
        };
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(words.to_owned())].into()),
            chats: Mutex::new([vec![text("Okay."), Ok(ChatEvent::Done)]].into()),
            ..Script::default()
        });
        let (mut engine, _, _) = scripted(script);
        engine.privacy((true, 1, true, 1));
        engine.submit(start(1));
        engine.submit(ProviderInput::WalkUnderWay {
            request: 1,
            privacy_generation: 1,
            on: false,
            updating: None,
            state: Some(Box::new(state)),
        });
        engine.submit(captured(1, 1));
        engine.submit(captured(1, 2));
        if mode != 0 {
            engine.submit(proof(1));
        }
        engine.submit(end(1));
        person_words(&mut engine).await;
        if mode == 2 {
            engine.privacy((true, 1, false, 2));
            engine.privacy((true, 1, true, 3));
        }
        let mut posted = None;
        let answer = walk_v2::talk_words("yes", |value| posted = Some(value.clone()));
        assert_eq!(answer.is_some(), mode == 1, "{words}: mode {mode}");
        assert_eq!(
            posted.as_ref().is_some_and(|value| value["redo"] == true),
            mode == 1
        );
        assert!(
            !onboarding::under_way_now(),
            "the worker cannot start the runner itself"
        );
    }
}

#[tokio::test]
async fn setup_input_marker_has_no_authority_with_walk_v2_off() {
    crate::onboarding::walk_v2::set_on_for_test(false);
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Hey Lamp, try again.".to_owned())].into()),
        chats: Mutex::new([vec![text("Okay."), Ok(ChatEvent::Done)]].into()),
        ..Script::default()
    });
    let (mut engine, _, _) = scripted(script);
    engine.privacy((true, 1, true, 1));
    engine.submit(start(1));
    engine.submit(captured(1, 1));
    engine.submit(captured(1, 2));
    engine.submit(proof(1));
    assert!(engine.shared.setup_authority.lock().unwrap().is_none());
    engine.submit(end(1));
    assert!(person_words(&mut engine).await.is_empty());
}

#[test]
fn correlated_setup_output_is_retired_with_its_own_input_request() {
    let output = ProviderOutput::PersonTranscript {
        request: 7,
        privacy_generation: 2,
        capture: SetupCapture {
            first_read_us: 10,
            last_read_us: 20,
        },
        text: "retry".to_owned(),
    };
    assert_eq!(output_request(&output), Some(7));
    let decoded: ProviderOutput =
        serde_json::from_str(&serde_json::to_string(&output).unwrap()).unwrap();
    assert!(matches!(
        decoded,
        ProviderOutput::PersonTranscript { request: 7, .. }
    ));
}
