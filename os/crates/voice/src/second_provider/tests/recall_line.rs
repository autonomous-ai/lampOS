use super::*;

const ANSWER: &str = "You said your sister's name is Mai.";

/// "What's my sister's name?" with round 1's `names` calls, the tools taking
/// `tool_ms` and round 2 beginning `round_ms` after it is asked; what was
/// said, and whether round 2 was told a line was said.
async fn recall_turn(names: &[&str], tool_ms: u64, round_ms: u64) -> (Vec<String>, bool) {
    let calls = names
        .iter()
        .enumerate()
        .map(|(at, name)| call(&format!("c{at}"), name, json!({"query": "sister"})))
        .collect();
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("What's my sister's name?".to_owned())].into()),
        chats: Mutex::new(
            [
                vec![Ok(ChatEvent::ToolCalls(calls)), Ok(ChatEvent::Done)],
                vec![text(ANSWER), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        round_after: Mutex::new([Duration::ZERO, Duration::from_millis(round_ms)].into()),
        ..Script::default()
    });
    let tools: ToolRunner = Arc::new(move |_, _, _, _| {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(tool_ms)).await;
            json!({"results": ["Sister: Mai"]})
        })
    });
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        tools,
        Arc::new(Instant::now),
    )
    .announcing(false);
    spoken_turn(&mut engine);
    let said = turn_within(&mut engine, Duration::from_secs(10))
        .await
        .into_iter()
        .filter(|label| label.starts_with("said:"))
        .collect();
    let noted = script
        .asked
        .lock()
        .unwrap()
        .iter()
        .flatten()
        .any(|message| {
            message
                .content
                .as_ref()
                .and_then(|content| content.as_str())
                .is_some_and(|content| content.contains("you already said aloud"))
        });
    (said, noted)
}

#[tokio::test(start_paused = true)]
async fn reads_do_not_invent_spoken_progress_or_add_it_to_history() {
    for name in ["recall", "desk_time", "reminder_list"] {
        for (tool, model) in [(2500, 0), (200, 2500), (200, 300)] {
            let (said, noted) = recall_turn(&[name], tool, model).await;
            assert_eq!(said, [format!("said:{ANSWER}")]);
            assert!(!noted);
        }
    }
}

/// A recall covered by the single wait sound can use the remaining turn
/// budget. Without that cue the normal tool deadline still applies.
#[tokio::test(start_paused = true)]
async fn a_recall_covered_by_the_wait_sound_uses_the_turn_budget() {
    for on in [true, false] {
        let waits = Arc::new(Mutex::new(vec![]));
        let script = Arc::new(Script {
            heard: Mutex::new([Ok("What did I ask you yesterday?".to_owned())].into()),
            chats: Mutex::new(
                [
                    vec![
                        Ok(ChatEvent::ToolCalls(vec![call(
                            "c0",
                            crate::remember::RECALL,
                            json!({"about": "yesterday"}),
                        )])),
                        Ok(ChatEvent::Done),
                    ],
                    vec![text(ANSWER), Ok(ChatEvent::Done)],
                ]
                .into(),
            ),
            ..Script::default()
        });
        let seen = waits.clone();
        let tools: ToolRunner = Arc::new(move |request, _, name, args| {
            let call = pai_gemini::ToolCall {
                id: "c0".into(),
                name,
                args,
            };
            seen.lock()
                .unwrap()
                .push(crate::tools::deadline_for(&call, request));
            Box::pin(async move { json!({"found": [{"asked_to_remember": "Daily brief."}]}) })
        });
        let mut engine = Engine::with_clock(
            script,
            Arc::new(|| "SYSTEM".to_owned().into()),
            tools,
            Arc::new(Instant::now),
        )
        .announcing(false)
        .waiting_with_a_sound(on);
        spoken_turn(&mut engine);
        turn_within(&mut engine, Duration::from_secs(10)).await;
        let waits = waits.lock().unwrap().clone();
        assert_eq!(waits.len(), 1, "{on}");
        if on {
            assert!(
                waits[0] > crate::tools::ASK_DEADLINE && waits[0] <= response_policy::BUDGET,
                "{waits:?}"
            );
        } else {
            assert_eq!(waits[0], crate::tools::ASK_DEADLINE);
        }
    }
}
