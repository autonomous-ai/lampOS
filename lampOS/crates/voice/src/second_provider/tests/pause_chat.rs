//! The pause's private work passes through ordinary final admission. A correction
//! or a continuation must never speak the discarded reply.
use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct Row {
    play: u64,
    voice: String,
    order: String,
    end_ms: u64,
    words: String,
    end_interim: String,
    events: Vec<(f64, String, Option<String>)>,
    final_ms: u64,
    first_ms: u64,
    pieces: Vec<String>,
}

struct ResultRow {
    after_words: u64,
    spoken: Vec<String>,
    requests: usize,
    selected: Vec<Message>,
}

async fn run(row: &Row, arm: &str) -> ResultRow {
    let (tx, rx) = mpsc::unbounded_channel();
    let mut answers = VecDeque::new();
    let answer = |words: &str| {
        // A guess kept for the line (its words in their case, punctuation aside)
        // answers as the line; any other is the sentinel, never to be spoken.
        let mut events: Vec<_> =
            if super::super::cased_words(words) == super::super::cased_words(&row.words) {
                row.pieces.iter().map(|piece| text(piece)).collect()
            } else {
                vec![text("Discarded private answer.")]
            };
        events.push(Ok(ChatEvent::Done));
        events
    };
    let mut held = None;
    if arm == "pause" {
        for (_, _, offer) in &row.events {
            match offer {
                Some(w) => {
                    answers.push_back(answer(w));
                    held = Some(w.as_str());
                }
                None => held = None,
            }
        }
    }
    if arm != "ordinary" && !row.end_interim.is_empty() && held != Some(&row.end_interim) {
        answers.push_back(answer(&row.end_interim));
    }
    answers.push_back(answer(&row.words));
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(row.words.clone())].into()),
        live_early: Mutex::new(Some(rx)),
        finish_after: Some(Duration::from_millis(row.final_ms)),
        first_event_after: Some(Duration::from_millis(row.first_ms)),
        chats: Mutex::new(answers),
        ..Script::default()
    });
    let (engine, calls, _) = scripted(script.clone());
    let mut engine = engine
        .announcing(false)
        .cutting_first_words(4)
        .taking_simple_calls()
        .noting_whether_called(Arc::new(|_, _| Some(worker::SIMPLE_NOTE)))
        .preparing(arm != "ordinary");
    check_startup_clips(&engine, &script).await;
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    let first = row.events.first().map_or(row.end_ms as f64, |e| e.0);
    let origin =
        tokio::time::Instant::now() - Duration::from_millis((first as u64).saturating_sub(10));
    if arm == "pause" {
        for (at, kind, offer) in &row.events {
            tokio::time::sleep_until(origin + Duration::from_micros((at * 1000.0).round() as u64))
                .await;
            let event = match (kind.as_str(), offer) {
                ("offer", Some(w)) => net::Early::PauseWords(w.clone()),
                ("withdraw", None) => net::Early::Resumed,
                _ => panic!("bad replay event"),
            };
            tx.send(event).unwrap();
            tokio::task::yield_now().await;
        }
    }
    tokio::time::sleep_until(origin + Duration::from_millis(row.end_ms)).await;
    assert!(script.spoken.lock().unwrap().is_empty());
    assert!(calls.lock().unwrap().is_empty());
    engine.submit(end(1));
    if arm != "ordinary" && !row.end_interim.is_empty() {
        let words = row.end_interim.clone();
        let end = if arm == "end_fixed_note" {
            net::Early::EndWords(words)
        } else {
            net::Early::Words(words)
        };
        tx.send(end).unwrap();
    }
    let mut elapsed = None;
    loop {
        match tokio::time::timeout(Duration::from_secs(15), engine.next())
            .await
            .expect("a completed reply")
        {
            ProviderOutput::Stages {
                words_ms: Some(words),
                chat_ms: Some(first),
                ..
            } => {
                elapsed = Some(
                    first
                        .checked_sub(words)
                        .expect("first event reported after final admission"),
                );
            }
            ProviderOutput::TurnComplete { .. } => break,
            ProviderOutput::TurnFailed { .. } => panic!("failed turn"),
            _ => {}
        }
    }
    assert!(calls.lock().unwrap().is_empty());
    let asked = script.asked.lock().unwrap();
    ResultRow {
        after_words: elapsed.expect("words and first chat event"),
        spoken: script.spoken.lock().unwrap().clone(),
        requests: asked.len(),
        selected: asked.last().expect("selected request").clone(),
    }
}

#[tokio::test]
async fn a_pause_chat_needs_the_exact_final_user_text_and_the_same_prompt() {
    for (guess, withdrawn, requests) in [
        ("What time is it?", false, 1),
        // #9658, 12 Dec: Nova's interim often lacks the final's punctuation; the same
        // words in the same case are the same text (11 Dec's three-arm kept none).
        ("What time is it", false, 1),
        ("What time, is it", false, 1),
        ("what time is it", false, 2),
        ("What time is it now?", false, 2),
        ("What time is it?", true, 2),
    ] {
        let mut events = vec![(200.0, "offer".into(), Some(guess.to_owned()))];
        if withdrawn {
            events.push((310.0, "withdraw".into(), None));
        }
        let row = Row {
            play: 1,
            voice: String::new(),
            order: String::new(),
            end_ms: 600,
            words: "What time is it?".into(),
            end_interim: String::new(),
            events,
            final_ms: 320,
            first_ms: 500,
            pieces: vec!["It is noon.".into()],
        };
        let off = run(&row, "ordinary").await;
        let on = run(&row, "pause").await;
        // The same prompt, but for the user's line, which may be the interim's
        // text: the same words in the same case, its punctuation aside.
        let (on_user, on_rest) = on.selected.split_last().unwrap();
        let (off_user, off_rest) = off.selected.split_last().unwrap();
        assert_eq!(on_rest, off_rest);
        let words = |m: &Message| super::super::cased_words(m.words().unwrap_or_default());
        assert_eq!(words(on_user), words(off_user));
        assert_eq!(on.spoken, ["It is noon."]);
        assert_eq!(on.requests, requests);
        if requests == 1 {
            assert!(off.after_words >= on.after_words + 300);
        }
    }
}

#[tokio::test]
#[ignore = "requires the paired synthetic pause and chat replay"]
async fn paired_pause_chat_host_replay() {
    let data = std::fs::read_to_string(std::env::var("LAMP_PAUSE_REPLAY").unwrap()).unwrap();
    let rows: Vec<Row> = data
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let ids: std::collections::BTreeSet<_> =
        rows.iter().map(|r| (r.play, &r.voice, &r.order)).collect();
    assert_eq!((ids.len(), rows.len()), (88, 88));
    // Each pair has its own engine. Real monotonic production stage clocks measure
    // admitted first text even if private chat had already received it.
    futures_util::stream::iter(rows).for_each_concurrent(16, |row| async move {
        let ordinary = run(&row, "ordinary").await;
        for arm in ["end", "end_fixed_note", "pause"] {
            let tested = run(&row, arm).await;
            assert_eq!(tested.spoken, ordinary.spoken);
            assert_eq!(tested.selected, ordinary.selected);
            println!("PAUSE {}", json!({"play":row.play,"voice":row.voice,"order":row.order,"arm":arm,
                "ordinary_words_to_first_ms":ordinary.after_words,"words_to_first_ms":tested.after_words,
                "chats":tested.requests,"spoken":tested.spoken}));
        }
    }).await;
}

#[tokio::test(start_paused = true)]
async fn pause_chat_refreshes_memory_on_a_case_sensitive_correction() {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Tell us about it".to_owned())].into()),
        early: Mutex::new([vec![net::Early::PauseWords("Tell US about it".to_owned())]].into()),
        finish_after: Some(Duration::from_millis(300)),
        chats: Mutex::new(
            [
                vec![text("Discarded."), Ok(ChatEvent::Done)],
                vec![text("Final."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .announcing(false)
        .preparing(true)
        .remembering(Arc::new(|_, words, _| {
            Some(if words.contains("US") {
                "MEMORY A".to_owned()
            } else {
                "MEMORY B".to_owned()
            })
        }));
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    assert!(turn(&mut engine).await.contains(&"said:Final.".to_owned()));
    let asked = script.asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert!(asked[0].contains(&Message::system("MEMORY A")));
    assert!(asked[1].contains(&Message::system("MEMORY B")));
    assert!(!asked[1].contains(&Message::system("MEMORY A")));
}

/// #9658, 12 Dec: an End-words chat (`LAMP_SECOND_PAUSE_CHAT=end`) on a simple-call
/// line is kept when the final words differ from its interim only in punctuation,
/// and dropped when a word or its case differs.
#[tokio::test(start_paused = true)]
async fn an_end_words_chat_is_kept_when_only_the_punctuation_differs() {
    for (early, final_words, asked) in [
        ("Hey Lamp what time is it", "Hey Lamp, what time is it?", 1),
        ("What time is it", "What time is it?", 1),
        ("what time is it", "What time is it?", 2),
        ("What time is", "What time is it?", 2),
    ] {
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(final_words.to_owned())].into()),
            early: Mutex::new([vec![net::Early::EndWords(early.to_owned())]].into()),
            finish_after: Some(Duration::from_millis(400)),
            first_event_after: Some(Duration::from_millis(600)),
            chats: Mutex::new(
                [
                    vec![text("It's noon."), Ok(ChatEvent::Done)],
                    vec![text("It's noon."), Ok(ChatEvent::Done)],
                ]
                .into(),
            ),
            ..Script::default()
        });
        let (engine, _, _) = scripted(script.clone());
        let note: CallNote = Arc::new(|_, _| Some(super::super::worker::SIMPLE_NOTE));
        let mut engine = engine
            .announcing(false)
            .preparing(true)
            .taking_simple_calls()
            .noting_whether_called(note);
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        engine.submit(end(1));
        assert!(
            turn(&mut engine)
                .await
                .contains(&"said:It's noon.".to_owned())
        );
        assert_eq!(
            script.asked.lock().unwrap().len(),
            asked,
            "{early:?} then {final_words:?}"
        );
    }
}
