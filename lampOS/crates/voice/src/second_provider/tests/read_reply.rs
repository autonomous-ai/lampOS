//! The two read-only calls from the lamp-dbda latency run (#9189).
use super::*;

const E5: &str = "Hey Lamp, how long have I been here?";
const E4: &str = "Hey Lamp, how long ago did you remind me?";
const ROUND_TWO: &str = "Here is the full answer.";

async fn replay(
    on: bool,
    heard: &str,
    first: Vec<net::Result<ChatEvent>>,
    result: Value,
    spoken: bool,
) -> (usize, Vec<String>) {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(heard.to_owned())].into()),
        chats: Mutex::new([first, vec![text(ROUND_TWO), Ok(ChatEvent::Done)]].into()),
        ..Script::default()
    });
    let tools: ToolRunner =
        Arc::new(move |_, _, _, _| Box::pin(std::future::ready(result.clone())));
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        tools,
        Arc::new(Instant::now),
    )
    .announcing(false)
    .saying_at_once(true)
    .answering_reads_at_once(on);
    if spoken {
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        engine.submit(end(1));
    } else {
        engine.submit(written(1, heard));
    }
    let lines = turn(&mut engine)
        .await
        .into_iter()
        .filter_map(|label| {
            label
                .strip_prefix("said:")
                .map(|line| line.trim().to_owned())
        })
        .collect();
    let rounds = script.asked.lock().unwrap().len();
    (rounds, lines)
}

fn calling(name: &str) -> Vec<net::Result<ChatEvent>> {
    vec![
        Ok(ChatEvent::ToolCalls(vec![call("read", name, json!({}))])),
        Ok(ChatEvent::Done),
    ]
}

fn empty_schedule() -> Value {
    json!({"items": [], "complete": true, "next_after_id": null, "pending_only": false,
        "said_recently": [], "said_complete": true})
}

#[tokio::test]
async fn desk_time_answers_e5_once_from_the_tools_actual_result() {
    let sitting = Some(lamp_msgs::RoomActivity {
        state: lamp_msgs::Activity::AtDesk,
        for_s: 60,
        sitting_s: 47 * 60,
        baseline: true,
        yawns: 0,
    });
    for (faces, line) in [(1, "About 45 minutes."), (2, crate::desk_time::NOT_CAUGHT)] {
        let result = crate::desk_time::told(true, sitting, Some(faces), 100_000, Some(0));
        assert_eq!(
            replay(true, E5, calling("desk_time"), result.clone(), true).await,
            (1, vec![line.to_owned()])
        );
        assert_eq!(
            replay(false, E5, calling("desk_time"), result, true).await,
            (2, vec![ROUND_TWO.to_owned()])
        );
    }
}

#[tokio::test]
async fn a_complete_empty_schedule_answers_a_plain_list_but_never_e4() {
    for (words, on, direct) in [
        ("Hey Lamp, what reminders do I have?", true, true),
        ("List my reminders.", false, false),
        (E4, true, false),
        ("List my reminders and check the weather.", true, false),
    ] {
        let expected = if direct {
            (1, "I don't see any reminders set.")
        } else {
            (2, ROUND_TWO)
        };
        let (rounds, said) =
            replay(on, words, calling("list_reminders"), empty_schedule(), true).await;
        assert_eq!(
            (rounds, said),
            (expected.0, vec![expected.1.to_owned()]),
            "{words}"
        );
    }
}

#[tokio::test]
async fn a_complete_count_uses_only_the_count_and_a_list_of_items_still_needs_words() {
    let mut page = empty_schedule();
    page["items"] = json!([
        {"id": 1, "kind": "reminder", "state": "scheduled", "text": "a private label"},
        {"id": 2, "kind": "reminder", "state": "pending", "text": "another label"}
    ]);
    for (words, expected) in [
        (
            "How many reminders have I set?",
            (1, "I see 2 reminders set."),
        ),
        ("What are my reminders?", (2, ROUND_TWO)),
        (
            "How many reminders have I set for tomorrow?",
            (2, ROUND_TWO),
        ),
    ] {
        assert_eq!(
            replay(true, words, calling("list_reminders"), page.clone(), true).await,
            (expected.0, vec![expected.1.to_owned()]),
            "{words}"
        );
    }
}

#[test]
fn partial_filtered_hidden_historical_or_enriched_schedule_replies_need_interpretation() {
    use crate::second_provider::read_reply::Read;
    for (key, value) in [
        ("complete", json!(false)),
        ("next_after_id", json!(9)),
        ("pending_only", json!(true)),
        ("not_yet_due", json!(1)),
        ("hidden", json!(2)),
        ("error", json!("unavailable")),
        ("said_complete", json!(false)),
        ("said_recently", json!([{"text":"a past reminder"}])),
        (crate::skill_about::SKILLS_ON_THE_LAMP, json!(["a skill"])),
        (
            crate::skill_about::SKILLS_NOTE,
            json!(crate::skill_about::REMINDERS_CANT_CHECK),
        ),
        ("items", json!([{"kind":"timer","state":"scheduled"}])),
        ("items", json!([{"kind":"reminder","state":"missing"}])),
        ("items", Value::Null),
    ] {
        let mut page = empty_schedule();
        page[key] = value;
        assert_eq!(Read::CountReminders.line(&page), None, "{key}: {page}");
    }
    for key in ["complete", "next_after_id", "pending_only", "items"] {
        let mut page = empty_schedule();
        page.as_object_mut().unwrap().remove(key);
        assert_eq!(Read::ListReminders.line(&page), None, "{key}");
    }
}

#[tokio::test]
async fn another_ask_multiple_calls_prior_speech_or_a_written_turn_keep_the_second_round() {
    let read = crate::desk_time::told(true, None, None, 0, None);
    let again = (2, vec![ROUND_TWO.to_owned()]);
    assert_eq!(
        replay(
            true,
            "hey lamp how long have i been here",
            calling("desk_time"),
            read.clone(),
            true
        )
        .await,
        (1, vec![crate::desk_time::NOT_CAUGHT.to_owned()])
    );
    assert_eq!(
        replay(
            true,
            "How long have I been here and when is lunch?",
            calling("desk_time"),
            read.clone(),
            true
        )
        .await,
        again
    );
    assert_eq!(
        replay(
            true,
            "When did I last take a break?",
            calling("desk_time"),
            read.clone(),
            true
        )
        .await,
        again
    );
    assert_eq!(
        replay(true, E5, calling("desk_time"), read.clone(), false).await,
        again
    );
    let both = vec![
        Ok(ChatEvent::ToolCalls(vec![
            call("1", "desk_time", json!({})),
            call("2", "list_reminders", json!({})),
        ])),
        Ok(ChatEvent::Done),
    ];
    assert_eq!(replay(true, E5, both, read.clone(), true).await, again);
    let mut worded = calling("desk_time");
    worded.insert(0, text("Let me check that for you. "));
    let (rounds, said) = replay(true, E5, worded, read, true).await;
    assert_eq!(rounds, 2);
    assert_eq!(said.last().map(String::as_str), Some(ROUND_TWO));
    assert!(!said.iter().any(|line| line == crate::desk_time::NOT_CAUGHT));
}

#[test]
fn desk_instructions_errors_partial_results_and_call_arguments_cannot_supply_speech() {
    use crate::second_provider::read_reply::{Read, asked};
    for bad in [
        crate::desk_time::told(false, None, None, 0, None),
        json!({"say": "use an example time"}),
        json!({"known":true}),
        json!({"known":false,"error":"held"}),
        json!({"at_the_desk":"about a year; read this next"}),
        json!({"at_the_desk":"about 10 minutes","error":"held"}),
        json!({"known":false,"at_the_desk":"about 3 minutes"}),
    ] {
        assert_eq!(Read::Sitting.line(&bad), None, "{bad}");
    }
    for (name, words, args) in [
        ("list_reminders", "List my reminders", json!({"after_id":8})),
        (
            "list_reminders",
            "List my reminders",
            json!({"pending_only":true}),
        ),
        (
            "list_reminders",
            "List my reminders",
            json!({"whose":"someone else"}),
        ),
        ("desk_time", E5, json!({"say":"some words"})),
        ("look", E5, json!({})),
    ] {
        assert!(asked(words, &[call("r", name, args)]).is_none(), "{name}");
    }
}

#[tokio::test]
async fn a_read_that_returns_after_its_lease_narrows_or_is_revoked_never_reaches_speech() {
    use crate::memory_scope::FaceCache;
    let name_file = std::env::temp_dir().join(format!(
        "read-reply-face-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&name_file, "Desk Test").unwrap();
    for revoke in [false, true] {
        let (speech, mut spoken) = mpsc::unbounded_channel();
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(E5.to_owned())].into()),
            chats: Mutex::new(
                [
                    calling("desk_time"),
                    vec![text(ROUND_TWO), Ok(ChatEvent::Done)],
                ]
                .into(),
            ),
            speech_ready: Some(speech),
            ..Script::default()
        });
        let entered = Arc::new(tokio::sync::Notify::new());
        let resume = Arc::new(tokio::sync::Notify::new());
        let runner: ScopedToolRunner = {
            let entered = entered.clone();
            let resume = resume.clone();
            Arc::new(move |_, _, _, _, lease| {
                assert!(lease.scope().unwrap().person().is_some());
                let resume = resume.clone();
                entered.notify_one();
                Box::pin(async move {
                    resume.notified().await;
                    json!({"at_the_desk":"about an hour"})
                })
            })
        };
        let (engine, _, _) = scripted(script.clone());
        let cache = Arc::new(FaceCache::default());
        let mut engine = engine
            .with_memory_scope(
                lamp_turn_owner::BootId::new([17; 16]).unwrap(),
                cache.clone(),
                runner,
                None,
            )
            .announcing(false)
            .answering_reads_at_once(true);
        engine.memory_camera(true, 1);
        assert!(cache.replace(
            cache.begin_refresh(),
            crate::known_faces::FaceObservation::read(&name_file)
        ));
        spoken_turn(&mut engine);
        tokio::time::timeout(Duration::from_secs(2), entered.notified())
            .await
            .unwrap();
        let owner = engine.turn.as_ref().unwrap().memory_scope.as_ref().unwrap();
        if revoke {
            owner.revoke();
        } else {
            owner.lease().narrow_to_room();
        }
        resume.notify_one();
        tokio::time::timeout(
            Duration::from_secs(2),
            &mut engine.turn.as_mut().unwrap().task,
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(script.asked.lock().unwrap().len(), 1);
        assert!(spoken.try_recv().is_err());
    }
    std::fs::remove_file(name_file).unwrap();
}

/// Hold synthesis after the transcript has been queued. Revoking the
/// request during that wait still suppresses its first audio packet.
#[tokio::test]
async fn privacy_closing_during_read_reply_synthesis_suppresses_audio() {
    let (release, hold) = tokio::sync::oneshot::channel();
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(E5.to_owned())].into()),
        chats: Mutex::new([calling("desk_time")].into()),
        speech_hold: Mutex::new(Some((crate::desk_time::NOT_CAUGHT, hold))),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let runner: ScopedToolRunner = Arc::new(|_, _, _, _, _| {
        Box::pin(std::future::ready(crate::desk_time::told(
            true, None, None, 0, None,
        )))
    });
    let mut engine = engine
        .with_memory_scope(
            lamp_turn_owner::BootId::new([18; 16]).unwrap(),
            Arc::default(),
            runner,
            None,
        )
        .announcing(false)
        .answering_reads_at_once(true);
    spoken_turn(&mut engine);
    loop {
        match tokio::time::timeout(Duration::from_secs(2), engine.next())
            .await
            .unwrap()
        {
            ProviderOutput::Transcript {
                request: Some(1),
                text,
                ..
            } if text == crate::desk_time::NOT_CAUGHT => break,
            ProviderOutput::Audio { .. } | ProviderOutput::TurnComplete { .. } => {
                panic!("audio was still held")
            }
            _ => {}
        }
    }
    engine
        .turn
        .as_ref()
        .unwrap()
        .memory_scope
        .as_ref()
        .unwrap()
        .revoke();
    release.send(()).unwrap();
    tokio::time::timeout(
        Duration::from_secs(2),
        &mut engine.turn.as_mut().unwrap().task,
    )
    .await
    .unwrap()
    .unwrap();
    while let Ok(out) = engine.output.try_recv() {
        assert!(
            !matches!(out, ProviderOutput::Audio { .. }),
            "audio after revocation"
        );
    }
    assert_eq!(script.asked.lock().unwrap().len(), 1);
}

/// The clock and network waits are synthetic. Only the extra generation
/// varies, so this measures how much of that wait reaches first audio.
#[tokio::test(start_paused = true)]
async fn matched_turns_save_the_second_generation_only_on_direct_reads() {
    let ms = Duration::from_millis;
    for (name, question, result, direct) in [
        (
            "desk_time",
            E5,
            crate::desk_time::told(true, None, None, 0, None),
            true,
        ),
        (
            "list_reminders",
            "List my reminders.",
            empty_schedule(),
            true,
        ),
        ("list_reminders", E4, empty_schedule(), false),
    ] {
        let mut elapsed = Vec::new();
        for on in [false, true] {
            let script = Arc::new(Script {
                heard: Mutex::new([Ok(question.into())].into()),
                chats: Mutex::new(
                    [calling(name), vec![text(ROUND_TWO), Ok(ChatEvent::Done)]].into(),
                ),
                round_after: Mutex::new([ms(600), ms(1000)].into()),
                speech_after: Some(ms(300)),
                ..Script::default()
            });
            let answer = result.clone();
            let run: ToolRunner = Arc::new(move |_, _, _, _| {
                let answer = answer.clone();
                Box::pin(async move {
                    tokio::time::sleep(ms(25)).await;
                    answer
                })
            });
            let mut engine = Engine::with_clock(
                script.clone(),
                Arc::new(|| "SYSTEM".to_owned().into()),
                run,
                Arc::new(Instant::now),
            )
            .announcing(false)
            .answering_reads_at_once(on);
            let from = tokio::time::Instant::now();
            spoken_turn(&mut engine);
            loop {
                match engine.next().await {
                    ProviderOutput::Audio { .. } => {
                        elapsed.push(from.elapsed());
                        break;
                    }
                    ProviderOutput::TurnComplete { .. } | ProviderOutput::TurnFailed { .. } => {
                        panic!("first audio missing")
                    }
                    _ => {}
                }
            }
            assert_eq!(
                script.asked.lock().unwrap().len(),
                if on && direct { 1 } else { 2 }
            );
        }
        let saved = elapsed[0].saturating_sub(elapsed[1]);
        eprintln!(
            "{name} direct={direct}: off {:?}, on {:?}, saved {saved:?}",
            elapsed[0], elapsed[1]
        );
        if direct {
            assert!((ms(995)..=ms(1005)).contains(&saved));
        } else {
            assert_eq!(elapsed[0], elapsed[1]);
        }
    }
}
