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
    ResultRow {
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
                    "requests": [standard.requests, candidate.requests],
                    "spoken": candidate.spoken
                })
            );
        })
        .await;
}
