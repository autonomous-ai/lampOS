use super::*;

fn block(request: u64, at: u64, value: i16) -> ProviderInput {
    ProviderInput::Audio {
        request,
        privacy_generation: 1,
        sequence: at,
        read_completed_at_us: at,
        samples: vec![value; lamp_audio::CAPTURE_SAMPLES],
    }
}

#[tokio::test]
async fn the_default_opens_stt_at_start_before_any_microphone_block() {
    let script = Arc::new(Script::default());
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine.taking_simple_calls();
    engine.submit(start(1));
    tokio::task::yield_now().await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 1);
    engine.submit(end(1));
    turn(&mut engine).await;
}

#[tokio::test]
async fn a_full_local_buffer_discards_the_line_without_sending_a_partial_prefix() {
    let script = Arc::new(Script::default());
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine.transcribing_after_call();
    let now = monotonic_us();
    engine.submit(start(1));
    for frame in 0..510 {
        engine.submit(block(1, now + frame * 10_000, 18));
    }
    engine.submit(ProviderInput::TurnOpened {
        request: 1,
        privacy_generation: 1,
    });
    engine.submit(end(1));
    assert_eq!(turn(&mut engine).await, ["started:1", "complete"]);
    assert_eq!(script.listened.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn a_room_line_opens_no_listener_and_sends_no_audio() {
    let script = Arc::new(Script::default());
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .taking_simple_calls()
        .keeping_a_listener_ready(true)
        .transcribing_after_call();
    engine.listening(true, 1);
    let now = monotonic_us();
    engine.submit(start(1));
    engine.submit(block(1, now, 11));
    engine.submit(end(1));
    let result = turn(&mut engine).await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 0, "{result:?}");
    assert_eq!(script.samples_heard.load(Ordering::Relaxed), 0);
    assert!(script.asked.lock().unwrap().is_empty());
    assert_eq!(result, ["started:1", "complete"]);
}

#[tokio::test]
async fn late_name_timestamps_and_endpoint_hints_do_not_send_room_audio_on_the_next_request() {
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let script = Arc::new(Script {
        recorded_pcm: Some(recorded.clone()),
        ..Script::default()
    });
    let now = monotonic_us();
    let late = now + crate::attention::HEY_AT_THE_START_US + 1;
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .taking_simple_calls()
        .transcribing_after_call()
        .knowing_the_name_in_a_line(Arc::new(move |(began, end)| {
            crate::attention::hearing_counts_for_line(late, began, end).then_some(1.0)
        }));
    engine.submit(start(1));
    engine.submit(block(1, now, 77));
    engine.submit(block(1, late, 88));
    // Called is also produced when the coordinator's preliminary call-wait
    // expires. That hint alone is not the confirmed name/heard decision.
    engine.submit(ProviderInput::Called {
        request: 1,
        privacy_generation: 1,
    });
    engine.submit(end(1));
    assert_eq!(turn(&mut engine).await, ["started:1", "complete"]);
    assert_eq!(script.listened.load(Ordering::Relaxed), 0);
    let mut next = start(2);
    if let ProviderInput::Start { continues, .. } = &mut next {
        *continues = true;
    }
    engine.submit(next);
    engine.submit(ProviderInput::TurnOpened {
        request: 2,
        privacy_generation: 1,
    });
    engine.submit(block(2, late + 3_000_000, 33));
    engine.submit(end(2));
    turn(&mut engine).await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 1);
    assert_eq!(
        *recorded.lock().unwrap(),
        vec![33; lamp_audio::CAPTURE_SAMPLES]
    );
}

#[tokio::test]
async fn privacy_revocation_drops_the_buffer_before_a_delayed_wake_or_open() {
    let script = Arc::new(Script::default());
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine.transcribing_after_call();
    engine.listening(true, 1);
    engine.submit(start(1));
    engine.submit(block(1, monotonic_us(), 91));
    tokio::task::yield_now().await;
    engine.listening(false, 1);
    engine.listening(true, 2);
    engine.submit(ProviderInput::TurnOpened {
        request: 1,
        privacy_generation: 1,
    });
    engine.submit(end(1));
    assert_eq!(turn(&mut engine).await, ["started:1", "complete"]);
    assert_eq!(script.listened.load(Ordering::Relaxed), 0);
    assert_eq!(script.samples_heard.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn forgetting_cancels_a_pending_room_prefix_and_the_previous_calls_carry() {
    let script = Arc::new(Script::default());
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine.transcribing_after_call();
    let now = monotonic_us();
    engine.submit(start(1));
    engine.submit(block(1, now, 77));
    crate::agent_asks::forget();
    engine.submit(ProviderInput::TurnOpened {
        request: 1,
        privacy_generation: 1,
    });
    engine.submit(end(1));
    turn(&mut engine).await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 0);
    engine.submit(start(2));
    engine.submit(ProviderInput::TurnOpened {
        request: 2,
        privacy_generation: 1,
    });
    engine.submit(block(2, now + 1_000_000, 10));
    engine.submit(end(2));
    turn(&mut engine).await;
    crate::agent_asks::forget();
    engine.submit(start(3));
    engine.submit(block(3, now + 10_000_000, 88));
    engine.submit(end(3));
    turn(&mut engine).await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 1);
    assert_eq!(
        script.samples_heard.load(Ordering::Relaxed),
        lamp_audio::CAPTURE_SAMPLES
    );
}

#[tokio::test]
async fn a_confirmed_hearing_delivered_after_end_uses_the_original_audio_span() {
    let now = monotonic_us();
    let published = Arc::new(AtomicBool::new(false));
    let name = published.clone();
    let script = Arc::new(Script::default());
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .transcribing_after_call()
        .knowing_the_name_in_a_line(Arc::new(move |(began, end)| {
            (name.load(Ordering::Acquire)
                && crate::attention::hearing_counts_for_line(now, began, end))
            .then_some(0.70)
        }));
    engine.submit(start(1));
    engine.submit(block(1, now, 22));
    engine.submit(end(1));
    tokio::time::sleep(Duration::from_millis(90)).await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 0);
    published.store(true, Ordering::Release);
    turn(&mut engine).await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 1);
    assert_eq!(
        script.samples_heard.load(Ordering::Relaxed),
        lamp_audio::CAPTURE_SAMPLES
    );
}

#[tokio::test]
async fn a_confirmed_wake_replays_its_first_words_and_streams_before_end() {
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let script = Arc::new(Script {
        recorded_pcm: Some(recorded.clone()),
        ..Script::default()
    });
    let name = Arc::new(AtomicU64::new(0));
    let observed = name.clone();
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .taking_simple_calls()
        .transcribing_after_call()
        .knowing_the_name_in_a_line(Arc::new(move |(began, ends)| {
            let at = observed.load(Ordering::Acquire);
            (at != 0 && crate::attention::hearing_counts_for_line(at, began, ends)).then_some(0.72)
        }));
    let now = monotonic_us();
    engine.submit(start(1));
    engine.submit(block(1, now, 11));
    engine.submit(block(1, now + 10_000, 22));
    tokio::task::yield_now().await;
    assert_eq!(
        script.listened.load(Ordering::Relaxed),
        0,
        "the first words stay local until the detector calls"
    );
    name.store(now + 10_000, Ordering::Release);
    engine.submit(block(1, now + 20_000, 33));
    tokio::time::timeout(Duration::from_secs(1), async {
        while script.samples_heard.load(Ordering::Relaxed) < 3 * lamp_audio::CAPTURE_SAMPLES {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the complete prefix reaches STT before End");
    engine.submit(block(1, now + 30_000, 44));
    engine.submit(end(1));
    turn(&mut engine).await;
    let expected: Vec<_> = [11, 22, 33, 44]
        .into_iter()
        .flat_map(|value| std::iter::repeat_n(value, lamp_audio::CAPTURE_SAMPLES))
        .collect();
    assert_eq!(*recorded.lock().unwrap(), expected);
    assert_eq!(script.listened.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn the_question_after_a_bare_call_and_pause_keeps_the_fifteen_second_carry() {
    let now = monotonic_us();
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Hey Lamp".to_owned()), Ok("What time is it?".to_owned())].into()),
        chats: Mutex::new([vec![Ok(ChatEvent::Done)], vec![Ok(ChatEvent::Done)]].into()),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .taking_simple_calls()
        .transcribing_after_call()
        .knowing_the_name_in_a_line(Arc::new(move |(began, end)| {
            crate::attention::hearing_counts_for_line(now, began, end).then_some(0.75)
        }));
    for (id, at) in [(1, now), (2, now + 15_000_000), (3, now + 16_000_000)] {
        engine.submit(start(id));
        engine.submit(block(id, at, id as i16));
        engine.submit(end(id));
        let result = turn(&mut engine).await;
        if id == 2 {
            assert!(
                result.iter().any(|event| event == "heard:What time is it?"),
                "{result:?}"
            );
        }
        assert_eq!(
            engine.shared.said_until_us.load(Ordering::Relaxed),
            0,
            "the carry is independent of any reply audio"
        );
        assert_eq!(
            script.listened.load(Ordering::Relaxed),
            id.min(2) as usize,
            "only the bare call and its in-time question open STT"
        );
    }
}

#[tokio::test]
async fn the_last_microsecond_of_a_spoken_reminders_reply_window_is_heard() {
    let _thread = thread_held();
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Give me five more minutes.".to_owned())].into()),
        chats: Mutex::new(
            [
                vec![text("Time to stretch."), Ok(ChatEvent::Done)],
                vec![text("Okay."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .announcing(false)
        .saying_reminders(true)
        .taking_simple_calls()
        .telling_what_it_did(Arc::new(|_| {}))
        .transcribing_after_call();
    engine.submit(reminder(257, "stretch"));
    let announced = turn(&mut engine).await;
    assert!(announced.iter().any(|event| event.starts_with("audio:")));
    let end_of_reminder = engine.shared.said_until_us.load(Ordering::Relaxed);
    assert!(end_of_reminder > 0);
    engine.submit(start(258));
    engine.submit(block(
        258,
        end_of_reminder + crate::follows_on::WITHIN_US,
        12,
    ));
    engine.submit(end(258));
    let reply = turn(&mut engine).await;
    assert!(
        reply
            .iter()
            .any(|event| event == "heard:Give me five more minutes."),
        "{reply:?}"
    );
    assert!(
        reply.iter().any(|event| event.starts_with("audio:")),
        "{reply:?}"
    );
    assert_eq!(script.listened.load(Ordering::Relaxed), 1);
    let end_of_reply = engine.shared.said_until_us.load(Ordering::Relaxed);
    engine.submit(start(259));
    engine.submit(block(
        259,
        end_of_reply + crate::follows_on::WITHIN_US + 1,
        99,
    ));
    engine.submit(end(259));
    turn(&mut engine).await;
    assert_eq!(
        script.listened.load(Ordering::Relaxed),
        1,
        "outside the renewed window"
    );
}

#[tokio::test]
async fn an_uncalled_line_never_streams_but_a_called_answer_in_flight_is_still_delivered() {
    let _thread = thread_held();
    let chatting = Arc::new(tokio::sync::Notify::new());
    let words = "What time is it?";
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(words.to_owned())].into()),
        chats: Mutex::new(
            [
                vec![text("It is noon."), Ok(ChatEvent::Done)],
                vec![text("It is noon."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        round_after: Mutex::new([Duration::from_secs(30), Duration::ZERO].into()),
        chat_began: Some(chatting.clone()),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .announcing(false)
        .taking_simple_calls()
        .transcribing_after_call();
    let now = monotonic_us();
    engine.submit(start(1));
    engine.submit(ProviderInput::TurnOpened {
        request: 1,
        privacy_generation: 1,
    });
    engine.submit(block(1, now, 33));
    engine.submit(end(1));
    tokio::time::timeout(Duration::from_secs(2), chatting.notified())
        .await
        .expect("the called question is waiting on a slow answer");
    engine.submit(start(2));
    engine.retire_through(1);
    engine.submit(block(2, now + 16_000_000, 77));
    engine.submit(end(2));
    let events = turn(&mut engine).await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 1);
    assert_eq!(
        script.samples_heard.load(Ordering::Relaxed),
        lamp_audio::CAPTURE_SAMPLES
    );
    assert!(
        events.iter().any(|event| event.starts_with("audio:")),
        "{events:?}"
    );
    let asks = script.asked.lock().unwrap();
    assert_eq!(asks.len(), 2);
    assert_eq!(asks[1].last(), Some(&Message::user(words)));
}
