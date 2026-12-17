//! `LAMP_RECALL_CHECKING_LINE` (#9784): a spoken turn whose round 1 only
//! recalls, reads the desk time or lists reminders, with no words of its
//! own, says one short line if nothing is said `APP_WAIT_LINE_AFTER` after
//! the person's words ended, over the reads or the round after them; never
//! for a quick turn, a turn that calls anything else, or with the switch off.
use super::*;

const ANSWER: &str = "You said your sister's name is Mai.";

/// "What's my sister's name?" with round 1's `names` calls, the tools taking
/// `tool_ms` and round 2 beginning `round_ms` after it is asked; what was
/// said, and whether round 2 was told a line was said.
async fn recall_turn(on: bool, names: &[&str], tool_ms: u64, round_ms: u64) -> (Vec<String>, bool) {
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
    .announcing(false)
    .saying_while_recalling(on);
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

fn line_then_answer(said: &[String]) -> bool {
    said.len() == 2
        && RECALL_LINES
            .iter()
            .any(|line| said[0] == format!("said:{line}"))
        && said[1] == format!("said: {ANSWER}")
}

/// A slow recall: the line is said over it, and round 2 is told so.
#[tokio::test(start_paused = true)]
async fn a_slow_recall_is_said_over_once() {
    let (said, noted) = recall_turn(true, &["recall"], 2_500, 0).await;
    assert!(line_then_answer(&said), "{said:?}");
    assert!(noted);
}

/// A quick recall and a slow round after it: the line is said as round 2
/// waits, before the answer, the silence timed from the person's words.
#[tokio::test(start_paused = true)]
async fn a_quick_recall_with_a_slow_round_after_it_is_said_over_once() {
    let (said, _) = recall_turn(true, &["recall"], 200, 2_500).await;
    assert!(line_then_answer(&said), "{said:?}");
}

/// A quick recall and a quick round after it: nothing but the answer (the
/// first piece's label has no leading space).
#[tokio::test(start_paused = true)]
async fn a_quick_recall_turn_says_no_line() {
    let (said, noted) = recall_turn(true, &["recall"], 200, 300).await;
    assert_eq!(said, [format!("said:{ANSWER}")]);
    assert!(!noted);
}

/// A slow desk time, reminder list, or both beside a recall: the line is
/// said over them, and round 2 is told so.
#[tokio::test(start_paused = true)]
async fn a_slow_desk_time_or_reminder_list_is_said_over_once() {
    for names in [
        &[crate::desk_time::NAME][..],
        &[crate::tools::reminders_asked::LIST][..],
        &[
            crate::remember::RECALL,
            crate::desk_time::NAME,
            crate::tools::reminders_asked::LIST,
        ][..],
    ] {
        let (said, noted) = recall_turn(true, names, 2_500, 0).await;
        assert!(line_then_answer(&said), "{names:?}: {said:?}");
        assert!(noted, "{names:?}");
    }
}

/// A remember, another tool beside a read, or the switch off: no line,
/// however slow.
#[tokio::test(start_paused = true)]
async fn no_recall_line_for_other_calls_or_off() {
    for (why, on, names) in [
        ("remember", true, &["remember"][..]),
        (
            "recall beside another tool",
            true,
            &["recall", "get_weather"][..],
        ),
        (
            "desk time beside another tool",
            true,
            &[crate::desk_time::NAME, "get_weather"][..],
        ),
        (
            "reminder list beside another tool",
            true,
            &[crate::tools::reminders_asked::LIST, "get_weather"][..],
        ),
        ("off", false, &["recall"][..]),
        ("desk time off", false, &[crate::desk_time::NAME][..]),
    ] {
        let (said, noted) = recall_turn(on, names, 2_500, 2_500).await;
        assert_eq!(said, [format!("said:{ANSWER}")], "{why}");
        assert!(!noted, "{why}");
    }
}

/// #11006: the recall the line is due over waits up to the turn's bound
/// (`CUE_AFTER` and the bound after the wait's sound, from the words), not
/// [`crate::tools::ASK_DEADLINE`]; with the switch off, nothing said or due,
/// it waits as before.
#[tokio::test(start_paused = true)]
async fn a_recall_the_line_is_due_over_waits_for_the_turns_bound() {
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
        .saying_while_recalling(on);
        spoken_turn(&mut engine);
        turn_within(&mut engine, Duration::from_secs(10)).await;
        let waits = waits.lock().unwrap().clone();
        assert_eq!(waits.len(), 1, "{on}");
        if on {
            assert!(
                waits[0] > crate::tools::ASK_DEADLINE
                    && waits[0] <= CUE_AFTER + BEGIN_WITHIN_AFTER_CUE,
                "{waits:?}"
            );
        } else {
            assert_eq!(waits[0], crate::tools::ASK_DEADLINE);
        }
    }
}
