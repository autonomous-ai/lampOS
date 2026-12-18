//! The cold-start hand-over (#10766 class C1): a chat with no
//! `start_agent_task` call in its messages is asked with one fixed
//! hand-over before its history, after a note that it is an example, told
//! as a kept start is, on a person's spoken ask only. Nova at 21:43 on
//! 18 Dec: with no hand-over in the history the fast brain answered agent
//! asks itself.
use super::*;

/// What a turn went as: every chat asked, the turn's labels, what was
/// spoken and the calls handed on to the thread.
type Went = (Vec<Vec<Message>>, Vec<String>, Vec<String>, Vec<String>);

/// One spoken turn, `heard` answered with `rounds`, the lamp's own target
/// read (`lamp`, Claude Code its default) or not.
fn asked(lamp: bool, heard: &str, rounds: Vec<Vec<net::Result<ChatEvent>>>) -> Went {
    asked_by(lamp, heard, rounds, None)
}

/// [`asked`]; with `given`, that input is the turn instead of a spoken
/// line (a written note, a reminder).
fn asked_by(
    lamp: bool,
    heard: &str,
    rounds: Vec<Vec<net::Result<ChatEvent>>>,
    given: Option<ProviderInput>,
) -> Went {
    crate::agent_tasks::tests::lamp_engines_here(lamp.then_some(&["claude"][..]));
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(heard.to_owned())].into()),
        chats: Mutex::new(rounds.into()),
        ..Script::default()
    });
    let tools: ToolRunner = Arc::new(|_, _, _, _| {
        Box::pin(async {
            json!({"prepared": true, "task": "Write a poem about tea in a file.", "next": "Say the task back and ask for their yes."})
        })
    });
    let kept: Arc<Mutex<Vec<String>>> = Arc::default();
    let keep = kept.clone();
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        tools,
        Arc::new(Instant::now),
    )
    .announcing(false)
    .keeping_calls_by(Some(Arc::new(move |_, name: &str, args: &Value, _| {
        keep.lock().unwrap().push(format!("{name} {args}"));
    })))
    .saying_reminders(true);
    let labels = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            match given {
                Some(given) => engine.submit(given),
                None => {
                    engine.submit(start(1));
                    engine.submit(audio(1, 1));
                    engine.submit(end(1));
                }
            }
            turn(&mut engine).await
        });
    crate::agent_tasks::tests::lamp_engines_here(None);
    let spoken = script.spoken.lock().unwrap().clone();
    let kept = kept.lock().unwrap().clone();
    (script.asked.lock().unwrap().clone(), labels, spoken, kept)
}

fn saying(words: &str) -> Vec<net::Result<ChatEvent>> {
    vec![text(words), Ok(ChatEvent::Done)]
}

fn starting() -> Vec<net::Result<ChatEvent>> {
    vec![
        Ok(ChatEvent::ToolCalls(vec![call(
            "c0",
            crate::agent_tasks::START,
            json!({"task": "Write a poem about tea in a file."}),
        )])),
        Ok(ChatEvent::Done),
    ]
}

/// The example's messages, as a chat on no messages is asked them, with
/// the lamp's own target read.
fn example() -> Vec<Message> {
    crate::agent_tasks::tests::lamp_engines_here(Some(&["claude"]));
    let example = cold_start_example(&Script::default(), &[], &[]).unwrap();
    crate::agent_tasks::tests::lamp_engines_here(None);
    example
}

/// Whether `messages` hold any of the example.
fn holds_example(messages: &[Message]) -> bool {
    messages.iter().any(|message| {
        message.tool_call_id.as_deref() == Some(COLD_START_ID)
            || [COLD_START_NOTE, COLD_START_ASK, COLD_START_SAID]
                .iter()
                .any(|words| message.words() == Some(words))
            || message
                .tool_calls
                .iter()
                .any(|call| call["id"] == COLD_START_ID)
    })
}

/// With no example due (no lamp target read), the chat is asked exactly
/// as with one less the example: the example is all it adds.
#[test]
fn the_example_is_all_it_adds() {
    let heard = "Hey Lamp, what's two and two?";
    let (none, ..) = asked(false, heard, vec![saying("Four.")]);
    let (with, ..) = asked(true, heard, vec![saying("Four.")]);
    assert_eq!(none.len(), 1);
    assert!(!holds_example(&none[0]), "{:?}", none[0]);
    let mut without = with[0].clone();
    without.drain(1..1 + example().len());
    assert_eq!(
        serde_json::to_string(&none[0]).unwrap(),
        serde_json::to_string(&without).unwrap()
    );
}

/// With no hand-over in the history: right after the system message the
/// note, then one exchange, the person's line, the call with `where` only,
/// `TASK_PREPARED`, then the read-back of the ask's words.
#[test]
fn a_cold_start_is_asked_with_one_example_after_its_note() {
    let told = example();
    assert_eq!(told.len(), 5, "{told:?}");
    assert_eq!(told[0], Message::system(COLD_START_NOTE));
    assert_eq!(told[1], Message::user(COLD_START_ASK));
    let calls = &told[2].tool_calls;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["id"], COLD_START_ID);
    assert_eq!(calls[0]["function"]["name"], crate::agent_tasks::START);
    let args: Value =
        serde_json::from_str(calls[0]["function"]["arguments"].as_str().unwrap()).unwrap();
    assert_eq!(args, json!({"where": "lamp"}));
    assert_eq!(
        told[3],
        Message::tool(COLD_START_ID.to_owned(), TASK_PREPARED)
    );
    assert_eq!(told[4], Message::assistant(COLD_START_SAID.to_owned()));
    // The read-back says the ask's own words back.
    assert!(COLD_START_SAID.starts_with("The city library's opening hours this week"));
    assert!(COLD_START_ASK.contains("the city library's opening hours this week"));

    let (asked, ..) = asked(
        true,
        "Hey Lamp, build me a website about tea.",
        vec![saying("Okay.")],
    );
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0][0], Message::system("SYSTEM"));
    assert_eq!(asked[0][1..6], told[..]);
    let examples = asked[0]
        .iter()
        .filter(|message| {
            message
                .tool_calls
                .iter()
                .any(|call| call["id"] == COLD_START_ID)
        })
        .count();
    assert_eq!(examples, 1);
    // The note sits right before the example's person's line.
    let note = asked[0]
        .iter()
        .position(|message| message.words() == Some(COLD_START_NOTE))
        .unwrap();
    assert_eq!(asked[0][note + 1], Message::user(COLD_START_ASK));
}

/// A real start in the messages, kept from an earlier turn or this turn's
/// own round, and the example is gone; so too when the function is not
/// declared or no lamp target is read.
#[test]
fn a_real_start_drops_the_example() {
    crate::agent_tasks::tests::lamp_engines_here(Some(&["claude"]));
    let (args, result) = kept_start(
        &json!({"task": "Write a poem about tea in a file.", "where": "lamp"}),
        &json!({"prepared": true}),
        false,
        None,
    )
    .unwrap();
    let mut kept = vec![Message::system("SYSTEM")];
    kept.extend(worker::messages_told(crate::thread::Recent {
        written: None,
        person: "Hey Lamp, write a poem about tea in a file.".to_owned(),
        lamp: "A poem about tea in a file. Shall I start it?".to_owned(),
        room: false,
        cut: false,
        calls: vec![crate::thread::KeptCall {
            id: format!("{}3-0", crate::thread::KEPT_CALL_ID),
            name: crate::agent_tasks::START.to_owned(),
            args,
            result,
        }],
    }));
    kept.push(Message::user("Hey Lamp, now make a website about it."));
    let script = Script::default();
    assert!(cold_start_example(&script, &[], &kept).is_none());
    assert!(cold_start_example(&script, &[], &kept[..1]).is_some());
    assert!(cold_start_example(&script, &[crate::agent_tasks::START], &kept[..1]).is_none());
    let undeclared = Script {
        undeclared: &[crate::agent_tasks::START],
        ..Script::default()
    };
    assert!(cold_start_example(&undeclared, &[], &kept[..1]).is_none());
    crate::agent_tasks::tests::lamp_engines_here(Some(&[]));
    assert!(cold_start_example(&script, &[], &kept[..1]).is_none());
    crate::agent_tasks::tests::lamp_engines_here(None);

    // This turn's own start in round 1: round 2 is asked without it.
    let (asked, ..) = asked(
        true,
        "Hey Lamp, write a poem about tea in a file.",
        vec![
            starting(),
            saying("A poem about tea in a file. Shall I start it?"),
        ],
    );
    assert_eq!(asked.len(), 2);
    assert!(holds_example(&asked[0]));
    assert!(!holds_example(&asked[1]), "{:?}", asked[1]);
}

/// The example is in the chat's request only: never heard, said, spoken or
/// kept as a call for a later turn's history or the memory.
#[test]
fn the_example_never_reaches_the_transcript_memory_or_voice() {
    let (asked, labels, spoken, kept) = asked(
        true,
        "Hey Lamp, write a poem about tea in a file.",
        vec![
            starting(),
            saying("A poem about tea in a file. Shall I start it?"),
        ],
    );
    assert!(holds_example(&asked[0]));
    let example_words = [
        COLD_START_NOTE,
        COLD_START_ASK,
        COLD_START_SAID,
        COLD_START_ID,
        TASK_PREPARED,
        "library",
    ];
    for label in &labels {
        assert!(
            !example_words.iter().any(|words| label.contains(words)),
            "{label}"
        );
    }
    for line in &spoken {
        assert!(
            !example_words.iter().any(|words| line.contains(words)),
            "{line}"
        );
    }
    // The turn's own start is kept, with who and where only; the example's
    // never.
    assert_eq!(kept, [format!("{} {{}}", crate::agent_tasks::START)]);
    assert!(
        labels.iter().any(|label| label.starts_with("said:A poem")),
        "{labels:?}"
    );
}

/// Round 1 refused as malformed (400) with the example in it is asked
/// once more without it, and the answer is said; a sign-in refusal (401)
/// is not asked again for it.
#[test]
fn a_round_refused_with_the_example_is_asked_again_without_it() {
    let (asked, labels, ..) = asked(
        true,
        "Hey Lamp, what's two and two?",
        vec![vec![Err(net::Error::Status(400))], saying("Four.")],
    );
    assert_eq!(asked.len(), 2);
    assert!(holds_example(&asked[0]));
    assert!(!holds_example(&asked[1]), "{:?}", asked[1]);
    assert!(
        labels.iter().any(|label| label.starts_with("said:Four")),
        "{labels:?}"
    );

    let (signed_out, ..) = self::asked(
        true,
        "Hey Lamp, what's two and two?",
        vec![vec![Err(net::Error::Status(401))]],
    );
    assert_eq!(signed_out.len(), 1);

    let (unprocessable, ..) = self::asked(
        true,
        "Hey Lamp, what's two and two?",
        vec![vec![Err(net::Error::Status(422))], saying("Four.")],
    );
    assert_eq!(unprocessable.len(), 2);
    assert!(holds_example(&unprocessable[0]));
    assert!(!holds_example(&unprocessable[1]));
}

/// A quoted line's round 1 declares no functions and goes without the
/// example: refused with a 400, it is not asked again for it.
#[test]
fn a_quoted_round_refused_is_not_asked_again_for_the_example() {
    let quoted = ProviderInput::Written {
        search: false,
        request: 1,
        session: 1,
        privacy_generation: 1,
        text: "(An add-on says: the kettle is done.)".into(),
        look: false,
        quoted: true,
        news: false,
        look_of: None,
    };
    let (asked, ..) = asked_by(
        true,
        "",
        vec![vec![Err(net::Error::Status(400))], saying("Done.")],
        Some(quoted),
    );
    assert_eq!(asked.len(), 1);
    assert!(!holds_example(&asked[0]));
}

/// Only a person's spoken ask is shown the example: never a written turn
/// (a hello, a "Sorry?", task news) nor a reminder.
#[test]
fn only_a_spoken_ask_is_shown_the_example() {
    for given in [
        written(
            1,
            "(Your agent finished the task: the report is in your folder.)",
        ),
        reminder(1, "Call the dentist"),
    ] {
        let (asked, ..) = asked_by(true, "", vec![saying("Okay.")], Some(given));
        assert!(!asked.is_empty());
        assert!(asked.iter().all(|asked| !holds_example(asked)), "{asked:?}");
    }
}

/// Round 1 calling a function other than the start: round 2 still holds
/// the example, with no start yet in its messages.
#[test]
fn a_round_with_another_call_keeps_the_example() {
    let (asked, ..) = asked(
        true,
        "Hey Lamp, a bit louder.",
        vec![
            vec![
                Ok(ChatEvent::ToolCalls(vec![call(
                    "c0",
                    "volume_up",
                    json!({}),
                )])),
                Ok(ChatEvent::Done),
            ],
            saying("Louder now."),
        ],
    );
    assert_eq!(asked.len(), 2);
    assert!(holds_example(&asked[0]));
    assert!(holds_example(&asked[1]));
}

/// A chat begun on the line's early words (`Prepared::begin`) is asked
/// with the example, and stands as round 1.
#[tokio::test(start_paused = true)]
async fn a_chat_begun_on_early_words_is_asked_with_the_example() {
    crate::agent_tasks::tests::lamp_engines_here(Some(&["claude"]));
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("What time is it?".to_owned())].into()),
        early: Mutex::new([vec![net::Early::Words("what time is it".to_owned())]].into()),
        finish_after: Some(Duration::from_millis(400)),
        first_event_after: Some(Duration::from_millis(600)),
        chats: Mutex::new([saying("It's noon.")].into()),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine.preparing(true);
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    let labels = turn_within(&mut engine, Duration::from_secs(5)).await;
    crate::agent_tasks::tests::lamp_engines_here(None);
    let asked = script.asked.lock().unwrap();
    assert_eq!(asked.len(), 1, "{labels:?}");
    // The early words: the chat begun ahead stood as round 1.
    assert_eq!(asked[0].last(), Some(&Message::user("what time is it")));
    assert!(holds_example(&asked[0]));
}
