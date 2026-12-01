//! The actual engine and publisher, with scripted STT/chat/TTS and a real bus.
use super::*;
use lamp_bus::Bus;
use lamp_msgs::{Feedback, FeedbackKind, FeedbackSource, FeedbackTarget};

struct Root(std::path::PathBuf);
impl Root {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        Self(std::path::Path::new("/tmp").join(format!(
            "fb{}x{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )))
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn setup(script: Arc<Script>, root: &Root, on: bool, held: bool) -> (Engine, Bus) {
    let bus = Bus::new(&root.0).unwrap();
    let (built, _, _) = scripted(script);
    let rule = Arc::new(Mutex::new(super::super::worker::Heeding::new(
        true,
        false,
        Some(&root.0),
        None,
    )));
    {
        let mut rule = rule.lock().unwrap();
        rule.as_the_only_voice(false, true, false);
        rule.hearing_only_said_to_me();
        rule.taking_simple_calls();
    }
    let judge = rule.clone();
    let mut engine = built
        .announcing(false)
        .taking_simple_calls()
        .ending_spoken_stops(true)
        .telling_what_it_did(Arc::new(move |did| rule.lock().unwrap().lamp_did(did)))
        .heeding(Arc::new(move |request, said, heard, from, lead| {
            if held && request != 41 {
                Some("the existing rule held it")
            } else {
                judge
                    .lock()
                    .unwrap()
                    .heed_led(request, said, heard, from, lead)
            }
        }));
    if let Some(observer) = crate::feedback::Observer::start(
        on.then_some("on"),
        Some(&root.0),
        lamp_turn_owner::BootId::new([7; 16]).unwrap(),
        true,
    )
    .unwrap()
    {
        engine = engine.giving_feedback(observer);
    }
    engine.privacy((true, 1, true, 1));
    // Simple-call uses the detector's bus wake, never the transcript's
    // spelling of "Hey Lamp". Give the first turn a real declared wake.
    // The event's wall clock has millisecond resolution. Model a detector
    // result already ten milliseconds old so converting that timestamp
    // cannot put it after this fixture's near-instantaneous speech end.
    let mut name = bus
        .publisher_declared(
            lamp_msgs::NameHeard::TOPIC,
            &lamp_msgs::NameHeard::declaration(),
            "name",
        )
        .unwrap();
    name.publish_json(
        monotonic_us(),
        &lamp_msgs::NameHeard {
            score: 1.0,
            ago_ms: 10,
        },
    )
    .unwrap();
    (engine, bus)
}

fn input(engine: &mut Engine, request: u64, over: bool) {
    engine.submit(start_marked(request, over, false, false));
    engine.submit(ProviderInput::Audio {
        request,
        privacy_generation: 1,
        sequence: 1,
        read_completed_at_us: monotonic_us(),
        samples: vec![0; lamp_audio::CAPTURE_SAMPLES],
    });
    engine.submit(end(request));
}

fn script(words: &str) -> Arc<Script> {
    Arc::new(Script {
        heard: Mutex::new([Ok("Hey Lamp, what time is it?".into()), Ok(words.into())].into()),
        chats: Mutex::new(
            [
                vec![text("It is noon."), Ok(ChatEvent::Done)],
                vec![text("Understood."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    })
}

async fn first_answer(engine: &mut Engine) {
    input(engine, 41, false);
    let result = turn(engine).await;
    assert!(
        result.iter().any(|line| line.starts_with("audio:")),
        "first turn must really answer: {result:?}"
    );
}

#[tokio::test]
async fn admitted_final_correction_and_stop_publish_only_a_kind_for_the_last_answer() {
    let _thread = thread_held();
    for (words, kind) in [
        (
            "No, I meant PRIVATE_CORRECTION_SUFFIX.",
            FeedbackKind::Correction,
        ),
        ("That's wrong.", FeedbackKind::Correction),
        ("Stop.", FeedbackKind::Stop),
    ] {
        let root = Root::new();
        let script = script(words);
        let (mut engine, bus) = setup(script.clone(), &root, true, false);
        let mut listener = bus
            .subscribe_typed(Feedback::TOPIC, "test", Feedback::TYPE)
            .unwrap();
        input(&mut engine, 41, false);
        let answer = turn(&mut engine).await;
        assert!(
            answer.contains(&"said:It is noon.".to_owned()),
            "{answer:?}"
        );
        input(&mut engine, 99, kind == FeedbackKind::Stop);
        let result = turn(&mut engine).await;
        let message = listener
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("feedback from actual voice adapter");
        let event = Feedback::from_message(&message).unwrap();
        assert_eq!(
            event,
            Feedback {
                kind,
                source: FeedbackSource::Voice,
                target: FeedbackTarget::Request {
                    coordinator_boot: "07".repeat(16),
                    request_id: 41,
                }
            }
        );
        let encoded = serde_json::to_string(&event).unwrap();
        assert!(!encoded.contains("PRIVATE") && !encoded.contains(words));
        assert!(
            listener.recv(Duration::from_millis(30)).unwrap().is_none(),
            "one observation per input"
        );
        if kind == FeedbackKind::Stop {
            assert!(
                result.contains(&"stop:99".to_owned()),
                "accepted stop fast path: {result:?}"
            );
            assert_eq!(
                script.asked.lock().unwrap().len(),
                1,
                "no extra chat for accepted stop"
            );
        } else {
            assert_eq!(
                script.asked.lock().unwrap().len(),
                2,
                "feedback does not consume the correction"
            );
        }
    }
}

#[tokio::test]
async fn a_held_quiet_skill_stop_still_stops_but_only_an_admitted_one_publishes_feedback() {
    let _thread = thread_held();
    for held in [false, true] {
        let root = Root::new();
        let script = script("Stop.");
        let (mut engine, bus) = setup(script.clone(), &root, true, held);
        let mut listener = bus
            .subscribe_typed(Feedback::TOPIC, "test", Feedback::TYPE)
            .unwrap();
        first_answer(&mut engine).await;
        // Let the real queued answer and the ordinary stop's three-second
        // tail end. The feedback target's twenty-second window stays open.
        let after_tail = engine.shared.said_until_us.load(Ordering::Relaxed)
            + crate::spoken_stop::JUST_AFTER.as_micros() as u64
            + 100_000;
        tokio::time::sleep(Duration::from_micros(
            after_tail.saturating_sub(monotonic_us()),
        ))
        .await;
        let ran_at = Instant::now();
        crate::made_run::ran_here("feedback-test-skill", ran_at);
        assert!(crate::made_run::still_under_way(
            "feedback-test-skill",
            ran_at,
            Instant::now()
        ));
        input(&mut engine, 99, false);
        let result = turn(&mut engine).await;
        assert!(result.contains(&"stop:99".to_owned()), "{held}: {result:?}");
        assert!(
            result.contains(&format!("said:{}", crate::spoken_stop::LINE)),
            "the fixed stop reply is preserved: {held}: {result:?}"
        );
        assert_eq!(script.asked.lock().unwrap().len(), 1, "no stop chat");
        assert!(!crate::made_run::still_under_way(
            "feedback-test-skill",
            ran_at,
            Instant::now()
        ));
        // Positive completion waits for the real publisher's event, as the
        // other adapter test does. This is a bounded functional rendezvous,
        // not a 100 ms latency assertion about a separately scheduled thread.
        let message = listener
            .recv(if held {
                Duration::from_millis(100)
            } else {
                Duration::from_secs(2)
            })
            .unwrap();
        if held {
            assert!(message.is_none(), "a held quiet stop is not feedback");
        } else {
            let event = Feedback::from_message(&message.expect("admitted quiet stop")).unwrap();
            assert_eq!(event.kind, FeedbackKind::Stop);
            assert_eq!(
                event.target,
                FeedbackTarget::Request {
                    coordinator_boot: "07".repeat(16),
                    request_id: 41,
                }
            );
        }
    }
}

#[tokio::test]
async fn feedback_installation_after_shared_state_is_cloned_leaves_voice_working() {
    let _thread = thread_held();
    let root = Root::new();
    let script = script("That's wrong.");
    let (engine, bus) = setup(script.clone(), &root, false, false);
    let shared = engine.shared.clone();
    let observer = crate::feedback::Observer::start(
        Some("on"),
        Some(&root.0),
        lamp_turn_owner::BootId::new([7; 16]).unwrap(),
        true,
    )
    .unwrap()
    .unwrap();
    let mut engine = engine.giving_feedback(observer);
    assert!(Arc::ptr_eq(&shared, &engine.shared));
    assert!(shared.feedback.is_none());
    let mut listener = bus
        .subscribe_typed(Feedback::TOPIC, "test", Feedback::TYPE)
        .unwrap();
    first_answer(&mut engine).await;
    input(&mut engine, 99, false);
    let result = turn(&mut engine).await;
    assert!(
        result.iter().any(|line| line.starts_with("audio:")),
        "{result:?}"
    );
    assert_eq!(script.asked.lock().unwrap().len(), 2);
    assert!(listener.recv(Duration::from_millis(100)).unwrap().is_none());
}

#[tokio::test]
async fn off_held_empty_final_and_typed_inputs_publish_no_feedback() {
    let _thread = thread_held();
    for (on, held, written, words) in [
        (false, false, false, "That's wrong."),
        (true, true, false, "That's wrong."),
        (true, false, true, "That's wrong."),
        (true, false, false, ""),
    ] {
        let root = Root::new();
        let script = script(words);
        let (mut engine, bus) = setup(script.clone(), &root, on, held);
        let mut listener = bus.subscribe(Feedback::TOPIC, "test").unwrap();
        first_answer(&mut engine).await;
        if written {
            engine.submit(super::written(99, words));
        } else {
            input(&mut engine, 99, false);
        }
        turn(&mut engine).await;
        assert!(listener.recv(Duration::from_millis(30)).unwrap().is_none());
        if !on {
            assert!(bus.publishers(Feedback::TOPIC).unwrap().is_empty());
        }
    }
}

#[tokio::test]
async fn a_correction_without_any_answer_is_not_bound_to_a_request_by_guessing() {
    let _thread = thread_held();
    let root = Root::new();
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Hey Lamp, that's wrong.".into())].into()),
        chats: Mutex::new([vec![text("What should I change?"), Ok(ChatEvent::Done)]].into()),
        ..Script::default()
    });
    let (mut engine, bus) = setup(script, &root, true, false);
    let mut listener = bus
        .subscribe_typed(Feedback::TOPIC, "test", Feedback::TYPE)
        .unwrap();
    input(&mut engine, 99, false);
    turn(&mut engine).await;
    assert!(listener.recv(Duration::from_millis(30)).unwrap().is_none());
}

#[tokio::test]
async fn privacy_and_forget_remove_a_real_answer_as_a_future_feedback_target() {
    let _thread = thread_held();
    for private in [false, true] {
        let root = Root::new();
        let script = script("Hey Lamp, that's wrong.");
        let (mut engine, bus) = setup(script, &root, true, false);
        let mut listener = bus
            .subscribe_typed(Feedback::TOPIC, "test", Feedback::TYPE)
            .unwrap();
        first_answer(&mut engine).await;
        if private {
            engine.privacy((false, 2, false, 2));
            engine.privacy((true, 3, true, 3));
        } else {
            crate::thread::THREAD.lock().unwrap().forget();
        }
        input(&mut engine, 99, false);
        turn(&mut engine).await;
        assert!(listener.recv(Duration::from_millis(30)).unwrap().is_none());
    }
}

#[tokio::test]
async fn an_echo_and_a_stop_recovered_only_from_interim_words_are_not_feedback() {
    let _thread = thread_held();
    for interim_only in [false, true] {
        let root = Root::new();
        let echo = "No, I meant the meeting is next Thursday at noon and the room is upstairs.";
        let script = Arc::new(Script {
            heard: Mutex::new(
                [
                    Ok("Hey Lamp, tell me the plan.".into()),
                    Ok(if interim_only {
                        String::new()
                    } else {
                        echo.into()
                    }),
                ]
                .into(),
            ),
            said: Mutex::new(
                [
                    vec![],
                    if interim_only {
                        vec!["Stop.".into()]
                    } else {
                        vec![]
                    },
                ]
                .into(),
            ),
            chats: Mutex::new(
                [
                    vec![text(echo), Ok(ChatEvent::Done)],
                    vec![text("Understood."), Ok(ChatEvent::Done)],
                ]
                .into(),
            ),
            ..Script::default()
        });
        let (engine, bus) = setup(script, &root, true, false);
        let mut engine = engine.holding_own_echo(true);
        let mut listener = bus
            .subscribe_typed(Feedback::TOPIC, "test", Feedback::TYPE)
            .unwrap();
        first_answer(&mut engine).await;
        input(&mut engine, 99, true);
        let result = turn(&mut engine).await;
        if interim_only {
            assert!(result.contains(&"stop:99".to_owned()), "{result:?}");
        }
        assert!(
            listener.recv(Duration::from_millis(30)).unwrap().is_none(),
            "{interim_only}: {result:?}"
        );
    }
}

#[tokio::test]
async fn removing_a_correction_shaped_echo_does_not_turn_the_remaining_request_into_feedback() {
    let _thread = thread_held();
    let root = Root::new();
    let script = script("No, I meant Thursday. Please dim the light a little.");
    *script.chats.lock().unwrap().front_mut().unwrap() =
        vec![text("No, I meant Thursday."), Ok(ChatEvent::Done)];
    let (engine, bus) = setup(script.clone(), &root, true, false);
    let mut engine = engine.holding_own_echo(true);
    let mut listener = bus
        .subscribe_typed(Feedback::TOPIC, "test", Feedback::TYPE)
        .unwrap();
    first_answer(&mut engine).await;
    input(&mut engine, 99, true);
    turn(&mut engine).await;
    assert_eq!(
        script.asked.lock().unwrap().len(),
        2,
        "the remaining request is still answered"
    );
    assert!(listener.recv(Duration::from_millis(30)).unwrap().is_none());
}

#[tokio::test]
async fn privacy_or_a_forget_while_final_stt_is_in_flight_invalidates_its_snapshot() {
    let _thread = thread_held();
    for private in [false, true] {
        let root = Root::new();
        let gate = Arc::new(FinishGate::default());
        let script = Arc::new(Script {
            heard: Mutex::new(
                [
                    Ok("Hey Lamp, what time is it?".into()),
                    Ok("That's wrong.".into()),
                ]
                .into(),
            ),
            finish_gate: Some(gate.clone()),
            chats: Mutex::new(
                [
                    vec![text("It is noon."), Ok(ChatEvent::Done)],
                    vec![text("Understood."), Ok(ChatEvent::Done)],
                ]
                .into(),
            ),
            ..Script::default()
        });
        let (mut engine, bus) = setup(script, &root, true, false);
        let mut listener = bus
            .subscribe_typed(Feedback::TOPIC, "test", Feedback::TYPE)
            .unwrap();
        input(&mut engine, 41, false);
        tokio::time::timeout(Duration::from_secs(2), gate.entered.notified())
            .await
            .unwrap();
        gate.resume.notify_one();
        let first = turn(&mut engine).await;
        assert!(
            first.iter().any(|line| line.starts_with("audio:")),
            "{first:?}"
        );
        input(&mut engine, 99, false);
        tokio::time::timeout(Duration::from_secs(2), gate.entered.notified())
            .await
            .unwrap();
        if private {
            engine.privacy((false, 2, false, 2));
            engine.privacy((true, 3, true, 3));
        } else {
            crate::thread::THREAD.lock().unwrap().forget();
        }
        gate.resume.notify_one();
        turn(&mut engine).await;
        assert!(listener.recv(Duration::from_millis(30)).unwrap().is_none());
    }
}
