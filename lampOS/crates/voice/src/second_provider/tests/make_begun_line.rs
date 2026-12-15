use super::*;

/// The model's copy of the lamp's own make line, as said on 9adf.
fn copied() -> String {
    format!(
        "I'll make it now. {}",
        crate::make_skill_agent::ONE_PATH_WAITING_LINE
    )
}

/// One written make turn with `rounds`, its history `history`, on the one run path: its said lines in order.
/// The make's agent begins (`agent`), its waiting line due, or not; the
/// make answers after `make_takes`.
async fn a_make_turn(
    request: u64,
    history: Vec<Message>,
    (agent, make_takes): (bool, Duration),
    rounds: Vec<Vec<net::Result<ChatEvent>>>,
) -> Vec<String> {
    let script = Arc::new(Script {
        chats: Mutex::new(rounds.into()),
        ..Script::default()
    });
    let tools: ToolRunner = Arc::new(move |request, _, name, _| {
        Box::pin(async move {
            if name == crate::made_skill::MAKE {
                if agent {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    assert!(crate::make_skill_agent::waiting_due(request));
                }
                tokio::time::sleep(make_takes).await;
            }
            json!({"ok": true})
        })
    });
    let mut engine = Engine::with_clock(
        script,
        Arc::new(move || Told {
            text: "SYSTEM".to_owned(),
            after: None,
            history: history.clone(),
        }),
        tools,
        Arc::new(Instant::now),
    )
    .waiting_on_one_path(Some(Duration::from_secs(60)));
    engine.submit(written(
        request,
        "Also make me a skill called cat joke that tells a joke about cats when I pat your head.",
    ));
    turn(&mut engine)
        .await
        .into_iter()
        .filter(|label| label.starts_with("said:"))
        .map(|label| label.replacen("said: ", "said:", 1))
        .collect()
}

/// Round 1 only a `make_skill` call with `args`, named as it streams with
/// its first argument, then its calls.
fn a_bare_call(args: Value) -> Vec<net::Result<ChatEvent>> {
    let first = args
        .as_object()
        .and_then(|args| args.keys().next().cloned())
        .unwrap_or_default();
    vec![
        Ok(ChatEvent::Calling(crate::made_skill::MAKE.to_owned())),
        Ok(ChatEvent::Argued(crate::made_skill::MAKE.to_owned(), first)),
        Ok(ChatEvent::ToolCalls(vec![call(
            "c1",
            crate::made_skill::MAKE,
            args,
        )])),
        Ok(ChatEvent::Done),
    ]
}

/// Round 1 only a `make_skill` call for a new skill.
fn a_bare_make() -> Vec<net::Result<ChatEvent>> {
    a_bare_call(json!({"request": "cat joke"}))
}

/// lamp-9adf, 18 Nov 11:12 (#7554, request 23): a make asked while another
/// ran was answered with a bare `make_skill` call, no words before it, and
/// the person heard nothing until round 2's reply, 8104 ms after their
/// words. The lamp's own opening ([`crate::make_skill_agent::MAKE_OPENING`])
/// is said as the call is named, once, before the make's answer: with a
/// make that answers fast, one whose agent begins (its waiting line after
/// the opening), and on a history that
/// carries the lamp's own make line.
#[tokio::test]
async fn a_bare_make_skill_call_has_the_lamps_opening_said_first_once() {
    let opening = format!("said:{}", crate::make_skill_agent::MAKE_OPENING);
    let waiting = format!("said:{}", crate::make_skill_agent::ONE_PATH_WAITING_LINE);
    let made = || vec![text("Made cat joke."), Ok(ChatEvent::Done)];
    let plain = || vec![Message::user("Make me a skill that hums at noon.")];
    let fast = (false, Duration::ZERO);
    assert_eq!(
        a_make_turn(7_554_700, plain(), fast, vec![a_bare_make(), made()]).await,
        [opening.clone(), "said:Made cat joke.".into()]
    );
    let slow = (true, Duration::from_millis(400));
    assert_eq!(
        a_make_turn(7_554_701, plain(), slow, vec![a_bare_make(), made()]).await,
        [
            opening.clone(),
            waiting.clone(),
            "said:Made cat joke.".into()
        ]
    );
    let copied_history = vec![
        Message::user("Make me a skill that tells me my first calendar event."),
        Message::assistant(copied()),
    ];
    assert_eq!(
        a_make_turn(7_554_703, copied_history, slow, vec![a_bare_make(), made()]).await,
        [opening.clone(), waiting, "said:Made cat joke.".into()]
    );
    // With no stream event, its calls name it at the round's end.
    let no_stream_event = vec![
        Ok(ChatEvent::ToolCalls(vec![call(
            "c1",
            crate::made_skill::MAKE,
            json!({"request": "cat joke"}),
        )])),
        Ok(ChatEvent::Done),
    ];
    assert_eq!(
        a_make_turn(7_554_704, plain(), fast, vec![no_stream_event, made()]).await,
        [opening, "said:Made cat joke.".into()]
    );
}

/// #7679 (`LAMP_MAKE_QUEUE`): a bare make asked while another is under way
/// waits its turn, so the lamp's "I'll make it now" is never said before
/// it: the one line is the model's "I'll make the gold one next". Idle
/// again, the opening is said as before.
#[tokio::test]
async fn a_bare_make_while_another_is_made_says_no_opening_only_its_next_line() {
    let opening = format!("said:{}", crate::make_skill_agent::MAKE_OPENING);
    let next = || vec![text("I'll make the gold one next."), Ok(ChatEvent::Done)];
    let plain = || vec![Message::user("And another: check the gold price at six.")];
    let fast = (false, Duration::ZERO);
    crate::make_queue::clear_for_test();
    assert!(matches!(
        crate::make_queue::admit(
            7_679_100,
            crate::make_queue::Asker::default(),
            "bitcoin price".into(),
            Instant::now(),
            Box::new(|| crate::tools::ToolAnswer::plain(json!({}))),
        ),
        crate::make_queue::Admitted::Run
    ));
    assert_eq!(
        a_make_turn(7_679_101, plain(), fast, vec![a_bare_make(), next()]).await,
        ["said:I'll make the gold one next."]
    );
    crate::make_queue::clear_for_test();
    assert_eq!(
        a_make_turn(7_679_102, plain(), fast, vec![a_bare_make(), next()]).await,
        [opening, "said:I'll make the gold one next.".into()]
    );
}

/// The model's own opening before its call is said once, and the lamp's
/// never beside it; a round with no call says no opening, nor does a
/// `make_skill` call that makes nothing new (a remove, a run, a yes: the
/// function says nothing first for those).
#[tokio::test]
async fn a_make_with_the_models_opening_says_it_once_and_no_call_says_none() {
    let made = || vec![text("Made cat joke."), Ok(ChatEvent::Done)];
    let plain = || vec![Message::user("Make me a skill that hums at noon.")];
    {
        let request = 7_554_710;
        let mut round = vec![text("Sure, I'll make it now. ")];
        round.extend(a_bare_make());
        assert_eq!(
            a_make_turn(
                request,
                plain(),
                (false, Duration::ZERO),
                vec![round, made()]
            )
            .await,
            ["said:Sure, I'll make it now.", "said:Made cat joke."]
        );
    }
    assert_eq!(
        a_make_turn(
            7_554_712,
            plain(),
            (false, Duration::ZERO),
            vec![vec![
                text("Which cat joke should it tell?"),
                Ok(ChatEvent::Done)
            ]]
        )
        .await,
        ["said:Which cat joke should it tell?"]
    );
    for (request, args) in [
        (7_554_713, json!({crate::made_remove::REMOVE: "cat joke"})),
        (7_554_714, json!({crate::made_run::RUN: "cat joke"})),
        (7_554_715, json!({crate::made_list::LIST: true})),
    ] {
        let removed = vec![text("Remove cat joke?"), Ok(ChatEvent::Done)];
        assert_eq!(
            a_make_turn(
                request,
                plain(),
                (false, Duration::ZERO),
                vec![a_bare_call(args), removed]
            )
            .await,
            ["said:Remove cat joke?"]
        );
    }
}

/// The lamp's opening is its first audio as the call is named: here the
/// round never ends, nor does the make run.
#[tokio::test]
async fn a_bare_make_skill_call_has_its_first_audio_before_the_round_ends() {
    let script = Arc::new(Script {
        chats: Mutex::new(
            [vec![
                Ok(ChatEvent::Calling(crate::made_skill::MAKE.to_owned())),
                Ok(ChatEvent::Argued(
                    crate::made_skill::MAKE.to_owned(),
                    crate::make_skill_local::REQUEST.to_owned(),
                )),
            ]]
            .into(),
        ),
        hold_chat: true,
        ..Script::default()
    });
    let ran = Arc::new(Mutex::new(Vec::new()));
    let runs = ran.clone();
    let tools: ToolRunner = Arc::new(move |_, _, name, _| {
        runs.lock().unwrap().push(name);
        Box::pin(async { json!({"ok": true}) })
    });
    let mut engine = Engine::with_clock(
        script,
        Arc::new(|| "SYSTEM".to_owned().into()),
        tools,
        Arc::new(Instant::now),
    );
    engine.submit(written(
        7_554_720,
        "Also make me a skill called cat joke that tells a joke about cats.",
    ));
    let first = loop {
        match tokio::time::timeout(Duration::from_secs(3), engine.next())
            .await
            .expect("the lamp's opening is said before the round ends")
        {
            ProviderOutput::Transcript {
                request: Some(7_554_720),
                text,
                ..
            } if !text.is_empty() => break text,
            _ => {}
        }
    };
    assert_eq!(first, crate::make_skill_agent::MAKE_OPENING);
    assert!(ran.lock().unwrap().is_empty(), "the make has not run");
}

/// Round 1 only a `make_skill` call with `args`, its first argument
/// streamed as `first` (`None`: no stream event), then its calls.
fn a_streamed_call(first: Option<&str>, args: Value) -> Vec<net::Result<ChatEvent>> {
    let mut round = Vec::new();
    if let Some(first) = first {
        round.push(Ok(ChatEvent::Calling(crate::made_skill::MAKE.to_owned())));
        round.push(Ok(ChatEvent::Argued(
            crate::made_skill::MAKE.to_owned(),
            first.to_owned(),
        )));
    }
    round.push(Ok(ChatEvent::ToolCalls(vec![call(
        "c1",
        crate::made_skill::MAKE,
        args,
    )])));
    round.push(Ok(ChatEvent::Done));
    round
}

/// The stream and the whole calls read one rule for a new make: the
/// call's arguments name its `request`, whatever else it carries. The
/// same call gets the same opening on either path; a stream whose first
/// argument was another's keeps its decision when its whole calls name a
/// `request` after it.
#[tokio::test]
async fn the_stream_and_the_whole_calls_agree_on_a_new_make() {
    let opening = format!("said:{}", crate::make_skill_agent::MAKE_OPENING);
    let plain = || vec![Message::user("Make me a skill that hums at noon.")];
    let next = || vec![text("Done."), Ok(ChatEvent::Done)];
    let fast = (false, Duration::ZERO);
    let request = crate::make_skill_local::REQUEST;
    let beside = json!({"request": "cat joke", "approve_id": "a1"});
    let removed = json!({crate::made_remove::REMOVE: "cat joke"});
    for (at, (first, args, opened)) in [
        (Some(request), json!({"request": "cat joke"}), true),
        (None, json!({"request": "cat joke"}), true),
        (Some(request), beside.clone(), true),
        (None, beside.clone(), true),
        (Some(crate::made_remove::REMOVE), removed.clone(), false),
        (None, removed, false),
        (Some(crate::skill_write_yes::APPROVE_ID), beside, false),
    ]
    .into_iter()
    .enumerate()
    {
        let said = a_make_turn(
            7_554_730 + at as u64,
            plain(),
            fast,
            vec![a_streamed_call(first, args.clone()), next()],
        )
        .await;
        let expected: Vec<String> = if opened {
            vec![opening.clone(), "said:Done.".into()]
        } else {
            vec!["said:Done.".into()]
        };
        assert_eq!(said, expected, "{first:?} {args}");
    }
}

/// #7911 (Twelve's HOLD on #7926): the schema lists `given_name` before
/// `request`, so a named make may stream it first. It is a new make's
/// argument too: the opening is said once, as for a `request` first,
/// on the stream and on the whole calls alike.
#[tokio::test]
async fn a_make_whose_first_argument_is_its_given_name_is_opened() {
    let opening = format!("said:{}", crate::make_skill_agent::MAKE_OPENING);
    let plain = || {
        vec![Message::user(
            "Make a skill called evening rate that hums at noon.",
        )]
    };
    let next = || vec![text("Done."), Ok(ChatEvent::Done)];
    let fast = (false, Duration::ZERO);
    let named = json!({
        crate::make_skill_local::GIVEN_NAME: "evening rate",
        "request": "hum at noon"
    });
    for (at, first) in [Some(crate::make_skill_local::GIVEN_NAME), None]
        .into_iter()
        .enumerate()
    {
        let said = a_make_turn(
            7_911_730 + at as u64,
            plain(),
            fast,
            vec![a_streamed_call(first, named.clone()), next()],
        )
        .await;
        assert_eq!(
            said,
            vec![opening.clone(), "said:Done.".into()],
            "{first:?}"
        );
    }
    // `given_name` first decides nothing: the next argument does.
    assert_eq!(
        crate::make_skill_local::new_make_argument(crate::make_skill_local::GIVEN_NAME),
        None
    );
    assert_eq!(
        crate::make_skill_local::new_make_argument(crate::make_skill_local::REQUEST),
        Some(true)
    );
    assert_eq!(
        crate::make_skill_local::new_make_argument(crate::made_remove::REMOVE),
        Some(false)
    );
}

/// #7911 (Heron's HOLD on #7926): `given_name` sorts first in the schema,
/// so it streams first in any call that carries it. A remove with it, or
/// it alone with no `request`, is no new make: nothing is said first, on
/// the stream and on the whole calls alike.
#[tokio::test]
async fn a_given_name_without_a_request_opens_no_make() {
    let plain = || vec![Message::user("Remove the one called evening rate.")];
    let next = || vec![text("Done."), Ok(ChatEvent::Done)];
    let fast = (false, Duration::ZERO);
    let given = crate::make_skill_local::GIVEN_NAME;
    let removed = json!({given: "evening rate", crate::made_remove::REMOVE: "evening rate"});
    let alone = json!({given: "evening rate"});
    for (at, (first, args)) in [
        (Some(given), removed.clone()),
        (None, removed),
        (Some(given), alone.clone()),
        (None, alone),
    ]
    .into_iter()
    .enumerate()
    {
        let said = a_make_turn(
            7_911_740 + at as u64,
            plain(),
            fast,
            vec![a_streamed_call(first, args.clone()), next()],
        )
        .await;
        assert_eq!(said, vec!["said:Done.".to_owned()], "{first:?} {args}");
    }
}

/// #7554's P3: the opening is one of the lamp's fixed lines, said in the
/// owner's language and from its clip rendered ahead as the worker
/// starts, so its first audio never waits on the voice: here the voice
/// never answers it.
#[tokio::test]
async fn the_make_opening_is_said_in_the_owners_language_from_its_clip() {
    use crate::language::{Language, fixed_in};
    let english = crate::make_skill_agent::MAKE_OPENING;
    let words = fixed_in(Some(Language::Japanese), english);
    assert_ne!(words, english);
    assert!(crate::language::is_fixed(english));
    let script = Arc::new(Script {
        chats: Mutex::new(
            [
                a_bare_make(),
                vec![text("Made cat joke."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    let tools: ToolRunner = Arc::new(|_, _, _, _| Box::pin(async { json!({"ok": true}) }));
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        tools,
        Arc::new(Instant::now),
    )
    .in_language(Some(Language::Japanese))
    .rendering_make_opening(true);
    engine.render_lines();
    tokio::time::timeout(Duration::from_secs(2), async {
        while engine.shared.fixed_clips.kept(english).is_none() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the opening is rendered ahead");
    let (_release, stuck) = tokio::sync::oneshot::channel::<()>();
    *script.speech_hold.lock().unwrap() = Some((words, stuck));
    engine.submit(written(
        7_554_740,
        "Also make me a skill called cat joke that tells a joke about cats.",
    ));
    let out = turn(&mut engine).await;
    let said: Vec<String> = out
        .iter()
        .filter(|o| o.starts_with("said:"))
        .map(|o| o.replacen("said: ", "said:", 1))
        .collect();
    assert_eq!(
        said,
        [format!("said:{words}"), "said:Made cat joke.".into()]
    );
    let at = out
        .iter()
        .position(|o| *o == format!("said:{words}"))
        .unwrap();
    assert_eq!(out[at + 1], format!("audio:{}", words.len()), "{out:?}");
}
