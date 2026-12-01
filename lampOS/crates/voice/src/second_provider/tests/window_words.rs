//! Actual engine/STT/final-admission ordering, with scripted services only.
use super::*;

fn captured_turn(engine: &mut Engine, age_us: u64) {
    engine.submit(start(1));
    let mut packet = audio(1, 1);
    if let ProviderInput::Audio {
        read_completed_at_us,
        ..
    } = &mut packet
    {
        *read_completed_at_us = monotonic_us().saturating_sub(age_us);
    }
    engine.submit(packet);
    engine.submit(end(1));
}

#[tokio::test(start_paused = true)]
async fn window_words_begin_at_speech_end_and_final_changes_keep_the_same_deadline() {
    for (on, age_us, partial, final_words, answer, expected_hold) in [
        (
            true,
            0,
            "Room talk",
            "Room talk",
            crate::window_words::Verdict::Room,
            true,
        ),
        (
            true,
            0,
            "Room",
            "Room talk",
            crate::window_words::Verdict::Room,
            false,
        ),
        (
            true,
            0,
            "",
            "Room talk",
            crate::window_words::Verdict::Room,
            false,
        ),
        (
            true,
            0,
            "And tomorrow?",
            "And tomorrow?",
            crate::window_words::Verdict::Unknown,
            false,
        ),
        (
            false,
            0,
            "Room talk",
            "Room talk",
            crate::window_words::Verdict::Room,
            false,
        ),
        (
            true,
            400_000,
            "Room talk",
            "Room talk",
            crate::window_words::Verdict::Room,
            false,
        ),
    ] {
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(final_words.to_owned())].into()),
            said: Mutex::new([vec![partial.to_owned()]].into()),
            finish_after: Some(Duration::from_millis(400)),
            chats: Mutex::new([vec![text("An answer."), Ok(ChatEvent::Done)]].into()),
            ..Script::default()
        });
        let starts = Arc::new(Mutex::new(Vec::new()));
        let seen = starts.clone();
        let window = crate::window_words::Window::new(
            Arc::new(move |_| {
                seen.lock().unwrap().push(tokio::time::Instant::now());
                Box::pin(async move {
                    tokio::time::sleep(Duration::from_millis(650)).await;
                    Some(answer)
                })
            }),
            Arc::new(|_, _, _| true),
        );
        let judge = window.clone();
        let (engine, _, _) = scripted(script.clone());
        let mut engine = if on {
            engine
                .judging_window_words(window)
                .heeding(Arc::new(move |request, _, words, _, _| {
                    judge
                        .room(request, words)
                        .then_some(crate::window_words::HELD)
                }))
        } else {
            engine
        };
        let end = tokio::time::Instant::now();
        captured_turn(&mut engine, age_us);
        let output = sent(&mut engine).await;
        assert_eq!(
            script.asked.lock().unwrap().is_empty(),
            expected_hold,
            "partial={partial}, on={on}"
        );
        assert!(!output.is_empty());
        let starts = starts.lock().unwrap();
        if !on {
            assert!(starts.is_empty());
        } else if !partial.is_empty() {
            assert_eq!(starts[0], end, "request starts before final STT");
        } else {
            assert_eq!(starts[0] - end, Duration::from_millis(400));
        }
        if on && expected_hold {
            assert!(
                end.elapsed() >= Duration::from_millis(650)
                    && end.elapsed() < Duration::from_millis(660)
            );
        }
    }
}

#[tokio::test(start_paused = true)]
async fn window_words_clear_during_final_stt_cannot_restart_the_old_turn() {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Room talk".into())].into()),
        said: Mutex::new([vec!["Room".into()]].into()),
        finish_after: Some(Duration::from_millis(400)),
        chats: Mutex::new([vec![text("An answer."), Ok(ChatEvent::Done)]].into()),
        ..Script::default()
    });
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    let window = crate::window_words::Window::new(
        Arc::new(move |_| {
            seen.fetch_add(1, Ordering::Relaxed);
            Box::pin(async {
                tokio::time::sleep(Duration::from_millis(650)).await;
                Some(crate::window_words::Verdict::Room)
            })
        }),
        Arc::new(|_, _, _| true),
    );
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine.judging_window_words(window.clone());
    captured_turn(&mut engine, 0);
    tokio::time::sleep(Duration::from_millis(100)).await;
    window.clear();
    let _ = sent(&mut engine).await;
    assert_eq!(count.load(Ordering::Relaxed), 1);
    assert!(!window.room(1, "Room talk"));
}
