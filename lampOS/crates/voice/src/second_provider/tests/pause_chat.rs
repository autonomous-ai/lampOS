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
    #[serde(default)]
    offsets: Option<Vec<u64>>,
    #[serde(default)]
    synthesis_us: u64,
    pieces: Vec<String>,
}

struct ResultRow {
    after_words: u64,
    audio_after_words: u64,
    speech_lead_us: Option<u64>,
    spoken: Vec<String>,
    requests: usize,
    selected: Vec<Message>,
}

async fn run(row: &Row, arm: &str) -> ResultRow {
    let (tx, rx) = mpsc::unbounded_channel();
    let mut answers = VecDeque::new();
    let answer = |words: &str| {
        let mut events: Vec<_> = if words == row.words {
            row.pieces.iter().map(|piece| text(piece)).collect()
        } else {
            vec![text("Discarded private answer.")]
        };
        events.push(Ok(ChatEvent::Done));
        events
    };
    let mut held = None;
    let before_end = matches!(arm, "pause" | "quiet_end");
    if before_end {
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
        replay_offsets: row.offsets.clone(),
        speech_after: Some(Duration::from_micros(row.synthesis_us)),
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
        .preparing(arm != "ordinary")
        .measuring_provider_stages(row.offsets.is_some());
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    let first = row.events.first().map_or(row.end_ms as f64, |e| e.0);
    let origin =
        tokio::time::Instant::now() - Duration::from_millis((first as u64).saturating_sub(10));
    if before_end {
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
        let end = if matches!(arm, "end_fixed_note" | "quiet_end") {
            net::Early::EndWords(words)
        } else {
            net::Early::Words(words)
        };
        tx.send(end).unwrap();
    }
    let mut elapsed = None;
    let mut audio_after_words = None;
    loop {
        match tokio::time::timeout(Duration::from_secs(15), engine.next())
            .await
            .expect("a completed reply")
        {
            ProviderOutput::Stages {
                words_ms: Some(words),
                chat_ms: Some(first),
                audio_ms: Some(audio),
                ..
            } => {
                audio_after_words = audio.checked_sub(words);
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
    // Both marks belong to this scripted engine and use the same monotonic clock.
    // An earlier or missing speech call cannot establish a preparation interval.
    let speech_lead_us = script
        .first_socket_ask
        .get()
        .zip(script.first_speech_ask.get())
        .and_then(|(socket, speech)| speech.checked_duration_since(*socket))
        .map(|elapsed| elapsed.as_micros() as u64);
    ResultRow {
        speech_lead_us,
        audio_after_words: audio_after_words.expect("audio stage"),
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
        ("what time is it", false, 2),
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
            offsets: None,
            synthesis_us: 0,
            pieces: vec!["It is noon.".into()],
        };
        let off = run(&row, "ordinary").await;
        let on = run(&row, "pause").await;
        assert_eq!(on.selected, off.selected);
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

#[tokio::test]
#[ignore = "requires the pinned token and synthesis cadence fixture"]
async fn paired_end_only_packets() {
    let data = std::fs::read_to_string(std::env::var("LAMP_END_PACKET_CASES").unwrap()).unwrap();
    let rows: Vec<Row> = data
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 84);
    // Two independent turns may wait for their fixture services at the same time.
    futures_util::stream::iter(rows)
        .for_each_concurrent(2, |row| async move {
            let (standard, candidate) = if row.order == "ascending" {
                (run(&row, "end").await, run(&row, "end_fixed_note").await)
            } else {
                let candidate = run(&row, "end_fixed_note").await;
                (run(&row, "end").await, candidate)
            };
            assert_eq!(standard.selected, candidate.selected);
            assert_eq!(standard.spoken, candidate.spoken);
            println!(
                "END_PACKETS {}",
                json!({
                    "play": row.play, "voice": row.voice, "order": row.order,
                    "packet_ms": [standard.audio_after_words, candidate.audio_after_words],
                    "first_text_ms": [standard.after_words, candidate.after_words],
                    "speech_lead_us": [standard.speech_lead_us, candidate.speech_lead_us],
                    "requests": [standard.requests, candidate.requests],
                    "spoken": candidate.spoken
                })
            );
        })
        .await;
}

/// Both arms keep the same End, final words and final call scope.
#[tokio::test]
#[ignore = "requires the bounded quiet-preview replay fixture"]
async fn paired_quiet_preview_packets() {
    let data = std::fs::read_to_string(std::env::var("LAMP_QUIET_PREVIEW_CASES").unwrap()).unwrap();
    let rows: Vec<Row> = data
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows.len(), 84);
    futures_util::stream::iter(rows)
        .for_each_concurrent(2, |row| async move {
            let (control, candidate) = if row.order == "ascending" {
                (
                    run(&row, "end_fixed_note").await,
                    run(&row, "quiet_end").await,
                )
            } else {
                let candidate = run(&row, "quiet_end").await;
                (run(&row, "end_fixed_note").await, candidate)
            };
            assert_eq!(control.selected, candidate.selected);
            assert_eq!(control.spoken, candidate.spoken);
            println!(
                "QUIET_PACKETS {}",
                json!({
                    "play":row.play,"voice":row.voice,"order":row.order,
                    "packet_ms":[control.audio_after_words,candidate.audio_after_words],
                    "requests":[control.requests,candidate.requests],"spoken":candidate.spoken,
                })
            );
        })
        .await;
}

/// First-content qualification of a candidate local service. Use the real chat
/// client and declarations, and take call scope from the admitted fixture turn.
#[tokio::test]
#[ignore = "requires a pinned local model and synthetic replay inputs"]
async fn measure_declared_local_chat() {
    let port: u16 = std::env::var("LAMP_TEST_LOCAL_CHAT_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let character = include_str!("../../../../../deploy/character/lamp.txt").trim_end();
    let chat = net::Chat::own_compatible(
        &format!("http://127.0.0.1:{port}/v1"),
        "desk-model",
        "synthetic",
        Arc::new(super::super::probe::cache::functions),
        None,
    )
    .unwrap();
    let data = std::fs::read_to_string(std::env::var("LAMP_END_PACKET_CASES").unwrap()).unwrap();
    let mut rows: Vec<Row> = data
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 84);
    for row in &mut rows {
        // No field service waits in the request builder. The real model is
        // timed only after the engine has selected the final conversation.
        row.first_ms = 10;
        row.final_ms = 5;
        row.synthesis_us = 0;
        row.offsets = None;
        row.events.clear();
        row.end_ms = 10;
        let mut messages = run(row, "end_fixed_note").await.selected;
        let system = messages
            .iter_mut()
            .find(|m| m.role == "system" && m.words() == Some("SYSTEM"))
            .unwrap();
        *system = Message::system(format!(
            "{character}\n\nSynthetic room. Friday 11 December 2026, 06:35 in Ho Chi Minh City. No screen or calendar observation."
        ));
        assert!(
            messages
                .iter()
                .any(|m| m.words().is_some_and(|s| s.contains(worker::SIMPLE_NOTE)))
        );
        // Some local templates accept only a single leading system message.
        // Coalesce adjacent leading system text only, retaining its order and role.
        if std::env::var("LAMP_TEST_COALESCE_SYSTEM").as_deref() == Ok("1") {
            let count = messages.iter().take_while(|m| m.role == "system").count();
            if count > 1 {
                let text = messages[..count]
                    .iter()
                    .map(|m| m.words().unwrap())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                messages.splice(..count, [Message::system(text)]);
            }
        }
        let roles: Vec<_> = messages.iter().map(|m| m.role).collect();
        let body = chat.body(&messages);
        let tools = body["tools"].as_array().unwrap();
        assert!(!tools.is_empty());
        let start = Instant::now();
        let mut first_ms = None;
        let mut first_call_ms = None;
        let mut chunks = Vec::new();
        let mut calls = Vec::new();
        let mut done = false;
        let result = tokio::time::timeout(Duration::from_secs(90), async {
            let mut stream = chat.send(&messages).await?;
            while let Some(event) = stream.next().await? {
                match event {
                    ChatEvent::Text(piece) => {
                        if !piece.trim().is_empty() {
                            first_ms.get_or_insert_with(|| start.elapsed().as_millis());
                        }
                        chunks.push((start.elapsed().as_millis(), piece));
                    }
                    ChatEvent::Calling(_) | ChatEvent::Argued(_, _) => {
                        first_call_ms.get_or_insert_with(|| start.elapsed().as_millis());
                    }
                    ChatEvent::ToolCalls(items) => {
                        first_call_ms.get_or_insert_with(|| start.elapsed().as_millis());
                        calls.extend(items.into_iter().map(|item| item.name));
                    }
                    ChatEvent::Done => done = true,
                    _ => {}
                }
            }
            Ok::<_, net::Error>(stream.stopped_at_length())
        })
        .await;
        let status = match result {
            Ok(Ok(false)) if done => "complete",
            Ok(Ok(true)) => "length",
            Ok(Ok(false)) => "incomplete",
            Ok(Err(_)) => "provider_error",
            Err(_) => "timeout",
        };
        println!(
            "LOCAL_DECLARED {}",
            json!({
                "voice":row.voice,"order":row.order,"play":row.play,
                "request_bytes":serde_json::to_vec(&body).unwrap().len(),"tools":tools.len(),
                "first_text_ms":first_ms,"first_call_ms":first_call_ms,"total_ms":start.elapsed().as_millis(),
                "status":status,"chunks":chunks,"calls":calls,"roles":roles,
            })
        );
    }
}
