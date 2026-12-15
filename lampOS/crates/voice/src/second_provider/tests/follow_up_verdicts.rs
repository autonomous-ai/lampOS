//! Admission, interruption and carry under the ordinary follow-up policy.
use super::*;

#[tokio::test(start_paused = true)]
async fn interrupting_an_admitted_line_does_not_repeat_its_verdict() {
    for action in ["retire", "stop", "replace"] {
        let script = Arc::new(Script {
            heard: Mutex::new([Ok("What time is it?".to_owned())].into()),
            chats: Mutex::new([vec![text("Well, ")]].into()),
            hold_chat: true,
            ..Script::default()
        });
        let (engine, _, _) = scripted(script);
        let (mut engine, told) = telling(engine.heeding(Arc::new(|_, _, _, _, _| None)));
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        engine.submit(end(1));
        tokio::time::sleep(Duration::from_secs(2)).await;
        let expected = [(1, lamp_msgs::TurnVerdict::Answered)];
        assert_eq!(
            *told.lock().unwrap(),
            expected,
            "{action} before interruption"
        );
        match action {
            "retire" => engine.retire_through(1),
            "stop" => engine.stop_through(1),
            _ => engine.submit(start(2)),
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(
            *told.lock().unwrap(),
            expected,
            "{action} after interruption"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_held_line_never_restarts_the_cut_answer_or_repeats_its_verdict() {
    let round = |words: &str| {
        let mut events: Vec<_> = words.split_inclusive(' ').map(text).collect();
        events.push(Ok(ChatEvent::Done));
        events
    };
    let chats = [
        round("Well, it is a fine one."),
        round("Hold it up close to my light and I'll tell you."),
    ];
    let script = Arc::new(Script {
        heard: Mutex::new(
            [
                Ok("Any".to_owned()),
                Ok("Can you tell me what this is?".to_owned()),
            ]
            .into(),
        ),
        chats: Mutex::new(chats.into()),
        round_after: Mutex::new([Duration::from_secs(10)].into()),
        piece_gap: Some(Duration::from_millis(40)),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let engine = engine
        .noting_the_conversation_alone(Arc::new(move |request| {
            (request == 1).then_some(worker::CONVERSATION_ALONE)
        }))
        .noting_whether_called(Arc::new(|_, _| Some(worker::CONVERSATION_ALONE)))
        .cutting_first_words(4)
        .heeding(Arc::new(|request, _, _, _, _| {
            (request == 2).then_some("held by the one rule")
        }));
    let (mut engine, told) = telling(engine);
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    tokio::time::sleep(Duration::from_secs(2)).await;
    engine.submit(start(2));
    engine.retire_through(1);
    engine.submit(audio(2, 1));
    engine.submit(end(2));
    loop {
        let event = tokio::time::timeout(Duration::from_secs(30), engine.next())
            .await
            .expect("request 2's turn ends");
        if matches!(event, ProviderOutput::TurnComplete { request: 2, .. }) {
            break;
        }
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let told = told.lock().unwrap().clone();

    let spoken = script.spoken.lock().unwrap().concat();
    assert!(!spoken.contains("Hold it up close"), "{spoken:?}");
    assert_eq!(script.asked.lock().unwrap().len(), 1, "no replay chat");
    assert_eq!(
        told.iter()
            .filter(|(id, _)| *id == 1)
            .copied()
            .collect::<Vec<_>>(),
        [(1, lamp_msgs::TurnVerdict::Answered)]
    );
}
