//! #7027 on the second route: while an agent task's read-back waits, a
//! whole plain yes, heard clear of the lamp's voice on a later request than
//! the prepare, starts the task in code before the chat round begins
//! (`crate::agent_tasks::yes_taken`). On lamp-9adf 2 of 5 such yeses were
//! lost: one to a chat round that never began ("chat round 1 had not begun
//! in 4500 ms; the turn ends unanswered"), one to a model that answered in
//! words with no call. A line that is more than a plain yes ("Yes, but make
//! it six fruits."), a typed one, or one begun over the lamp's voice goes
//! to the model as before, and the task still waits.
use super::*;
use crate::agent_tasks::{self as tasks, tests as fake};

/// The task said back, as the lamp said it in request 1.
const MOON_BACK: &str = "Claude Code will write a two-line poem about the moon on your office computer. Shall I start it?";

/// A task prepared in request 1 through a fake tasks part that answers
/// one status and one confirm after the prepare, read back whole in that
/// request: the place, what the tasks part was sent, and the guards held
/// while the test runs (the shared prepared task and the thread).
struct Prepared {
    place: tasks::Place,
    seen: std::sync::mpsc::Receiver<Value>,
    directory: std::path::PathBuf,
    _one: std::sync::MutexGuard<'static, ()>,
    _thread: crate::provider_worker::tests::OneThread,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        fake::forget_pending();
        tasks::awaits_yes_here(None);
        *crate::thread::THREAD.lock().unwrap() = crate::thread::Thread::new();
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

/// How long a test waits for its fake tasks part: a fixture's bound.
const PEER_WAIT: Duration = Duration::from_secs(10);

fn prepared(tag: &str, after: Vec<(&'static str, Value)>) -> Prepared {
    let one = fake::ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let thread = crate::provider_worker::tests::one_thread();
    fake::forget_pending();
    let directory =
        std::env::temp_dir().join(format!("second-task-yes-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let status = json!({"ok":true,"store_id":"s1","revision":0,"summary":{"session_id":"sess"}});
    let answers = [
        ("request.sock", status),
        (
            "request.sock",
            json!({"ok":true,"id":4,"prepared_digest":"moon","revision":1}),
        ),
    ]
    .into_iter()
    .chain(after)
    .collect();
    let seen = fake::tasks_part(&directory, answers);
    let flags = [tasks::FLAG.to_owned(), directory.display().to_string()];
    let place = tasks::take(&flags).unwrap().0.unwrap();
    let start = pai_gemini::ToolCall {
        id: "c".into(),
        name: tasks::START.into(),
        args: json!({"task": "Write a two-line poem about the moon"}),
    };
    let (told, _) = tasks::run(&place, &start, 1, true, PEER_WAIT);
    assert_eq!(told["prepared"], json!(true), "{told}");
    {
        let now = Instant::now();
        let mut thread = crate::thread::THREAD.lock().unwrap();
        *thread = crate::thread::Thread::new();
        thread.person(
            "Ask Claude Code for a two-line poem about the moon",
            true,
            now,
        );
        thread.lamp(1, MOON_BACK, now);
    }
    // The read-back waits, as `awaits_yes` reads it on this test's thread.
    tasks::awaits_yes_here(Some(Instant::now()));
    Prepared {
        place,
        seen,
        directory,
        _one: one,
        _thread: thread,
    }
}

/// What the tasks part answers for a confirm: its status, then the confirm.
fn confirms() -> Vec<(&'static str, Value)> {
    vec![
        (
            "request.sock",
            json!({"ok":true,"store_id":"s1","revision":1,"summary":{"session_id":"sess"}}),
        ),
        (
            "voice.sock",
            json!({"ok":true,"id":4,"queued":true,"revision":2}),
        ),
    ]
}

/// One turn as it went.
struct Went {
    /// The calls the model's rounds ran, by name.
    ran: Vec<String>,
    /// Every message each chat round was asked with.
    asked: Vec<Vec<Message>>,
    /// The calls kept for a later turn's history (`PAI_HISTORY_KEEPS_CALLS`).
    kept: Vec<Kept>,
}

/// One call kept for a later turn's history: its request, name, arguments
/// and told result.
type Kept = (u64, String, Value, Option<&'static str>);

/// `input`'s line in request 2 (`heard`, spoken unless `written`), answered
/// with the model's `rounds` (or a chat that never begins), the yes and
/// the no taken in code wired as the worker wires them.
fn went(
    ready: &Prepared,
    heard: &str,
    input: impl FnOnce() -> Vec<ProviderInput>,
    rounds: Option<Vec<Vec<net::Result<ChatEvent>>>>,
) -> Went {
    let hold = rounds.is_none();
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(heard.to_owned())].into()),
        chats: Mutex::new(rounds.unwrap_or_else(|| vec![vec![]]).into()),
        hold_chat: hold,
        ..Script::default()
    });
    let calls: Calls = Arc::default();
    let seen = calls.clone();
    let tools: ToolRunner = Arc::new(move |_, heard, name, args| {
        seen.lock().unwrap().push((name, args, heard));
        Box::pin(async { json!({"ok": true}) })
    });
    let kept: Arc<Mutex<Vec<Kept>>> = Arc::default();
    let keep = kept.clone();
    let (yes_place, no_place) = (ready.place.clone(), ready.place.clone());
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        tools,
        Arc::new(Instant::now),
    )
    .announcing(false)
    .taking_a_task_yes(Arc::new(
        move |request, words: &str, person: Option<&str>| {
            tasks::yes_taken(&yes_place, request, words, person)
        },
    ))
    .declining_a_task_waiting(Arc::new(move |request, words: &str| {
        tasks::declined(&no_place, request, words)
    }))
    .keeping_calls_by(Some(Arc::new(
        move |request, name: &str, args: &Value, result| {
            keep.lock()
                .unwrap()
                .push((request, name.to_owned(), args.clone(), result));
        },
    )));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for input in input() {
                engine.submit(input);
            }
            turn_within(&mut engine, Duration::from_secs(10)).await
        });
    let ran = calls
        .lock()
        .unwrap()
        .iter()
        .map(|(name, ..)| name.clone())
        .collect();
    let asked = script.asked.lock().unwrap().clone();
    let kept = kept.lock().unwrap().clone();
    Went { ran, asked, kept }
}

fn spoken_line() -> Vec<ProviderInput> {
    vec![start(2), audio(2, 1), end(2)]
}

/// The ops the tasks part was sent, waiting for at least `least` of them.
fn ops(ready: &Prepared, least: usize) -> Vec<String> {
    let mut ops: Vec<String> = Vec::new();
    while ops.len() < least {
        match ready.seen.recv_timeout(PEER_WAIT) {
            Ok(line) => ops.push(line["op"].as_str().unwrap().to_owned()),
            Err(_) => break,
        }
    }
    ops.extend(
        ready
            .seen
            .try_iter()
            .map(|line| line["op"].as_str().unwrap().to_owned()),
    );
    ops
}

fn told_yes(went: &Went) -> bool {
    went.asked
        .iter()
        .flatten()
        .filter_map(|message| message.content.as_ref().and_then(Value::as_str))
        .any(|content| content.contains("handed over") && content.contains(tasks::CONFIRM))
}

/// Shape A: "Yes." heard whole after the read-back, and the chat round
/// never begins, so the turn ends unanswered. The task is started all the
/// same, once, before the round was asked.
#[test]
fn a_plain_yes_starts_the_task_though_the_chat_round_never_begins() {
    let ready = prepared("a", confirms());
    let went = went(&ready, "Yes.", spoken_line, None);
    assert!(went.ran.is_empty(), "{:?}", went.ran);
    assert_eq!(
        ops(&ready, 4),
        ["status", "prepare", "status", "confirm"],
        "started once"
    );
    assert_eq!(fake::pending_id(), None, "nothing waits after it");
}

/// Shape B: "Yes." heard, and the model answers in words with no call. The
/// task is started in code, once, and the round is told so.
#[test]
fn a_plain_yes_starts_the_task_though_the_model_calls_nothing() {
    let ready = prepared("b", confirms());
    let went = went(
        &ready,
        "Yes.",
        spoken_line,
        Some(vec![vec![
            text("Sure, I'm giving that to Claude Code. I'll tell you when it's done."),
            Ok(ChatEvent::Done),
        ]]),
    );
    assert!(went.ran.is_empty(), "{:?}", went.ran);
    assert!(told_yes(&went), "the round is told it was handed over");
    assert_eq!(ops(&ready, 4), ["status", "prepare", "status", "confirm"]);
    assert_eq!(fake::pending_id(), None);
}

/// c0a4 (ROW c0a4-5, L4s en): a yes taken in code kept nothing for the
/// next turn's history, and "how far is it?" got `calls=none` and "How far
/// is what?" (#7930). The yes is kept as the model's own confirm would be,
/// told as handed over and pointing a bare "how far is it" at
/// `check_agent_task`; a yes left to the model keeps nothing here.
#[test]
fn a_yes_taken_in_code_is_kept_as_a_handed_over_confirm_for_the_next_turn() {
    let ready = prepared("kept", confirms());
    let yes = went(
        &ready,
        "Yes, please.",
        spoken_line,
        Some(vec![vec![
            text("On it. I'll tell you when it's done."),
            Ok(ChatEvent::Done),
        ]]),
    );
    assert_eq!(ops(&ready, 4), ["status", "prepare", "status", "confirm"]);
    assert_eq!(
        yes.kept,
        [(
            2,
            tasks::CONFIRM.to_owned(),
            json!({}),
            Some(crate::second_provider::TASK_HANDED_OVER)
        )],
        "kept once, bare, told as handed over"
    );
    assert!(crate::second_provider::TASK_HANDED_OVER.contains(tasks::CHECK));
    assert!(crate::second_provider::TASK_HANDED_OVER.contains("how far is it"));
    // A repeated ask in the same words starts a new task (#10207).
    assert!(crate::second_provider::TASK_HANDED_OVER.contains(tasks::START));
    assert!(crate::second_provider::TASK_HANDED_OVER.contains("same words"));
    // #10672: earlier work check_agent_task does not list is recall's.
    assert!(
        crate::second_provider::TASK_HANDED_OVER
            .contains("call check_agent_task, or recall for earlier work it does not list.")
    );
    assert!(crate::second_provider::TASK_HANDED_OVER.len() < 256);
    drop(ready);

    let ready = prepared("kept-more", confirms());
    let more = went(
        &ready,
        "Yes, but make it six fruits.",
        spoken_line,
        Some(vec![vec![text("Six fruits it is."), Ok(ChatEvent::Done)]]),
    );
    assert!(more.kept.is_empty(), "{:?}", more.kept);
}

/// A plain "No." drops the task in code (#6582) before the round: nothing
/// is confirmed, the tasks part is asked to cancel it, and nothing waits.
#[test]
fn a_plain_no_drops_the_task_in_code() {
    let ready = prepared(
        "no",
        vec![
            (
                "request.sock",
                json!({"ok":true,"store_id":"s1","revision":1,"summary":{"session_id":"sess"}}),
            ),
            ("request.sock", json!({"ok":true,"revision":2})),
        ],
    );
    let went = went(&ready, "No.", spoken_line, None);
    assert!(went.ran.is_empty(), "{:?}", went.ran);
    assert_eq!(ops(&ready, 4), ["status", "prepare", "status", "cancel"]);
    assert_eq!(fake::pending_id(), None);
}

/// More than a plain yes goes to the model, as before: nothing is started
/// in code, and the task still waits for the model's confirm.
#[test]
fn a_yes_with_more_in_it_goes_to_the_model() {
    let ready = prepared("more", confirms());
    let went = went(
        &ready,
        "Yes, but make it six fruits.",
        spoken_line,
        Some(vec![vec![text("Six fruits it is."), Ok(ChatEvent::Done)]]),
    );
    assert!(!went.asked.is_empty(), "the model is asked");
    assert!(!told_yes(&went));
    assert_eq!(ops(&ready, 2), ["status", "prepare"], "nothing confirmed");
    assert_eq!(fake::pending_id(), Some(4));
}

/// A "Yes." begun over the lamp's own voice may be its own words heard
/// back: never taken in code, so the task still waits.
#[test]
fn a_yes_over_the_lamps_voice_is_not_taken_in_code() {
    let ready = prepared("over", confirms());
    let over = || {
        let mut began = start(2);
        if let ProviderInput::Start {
            over_the_lamps_voice,
            ..
        } = &mut began
        {
            *over_the_lamps_voice = true;
        }
        vec![began, audio(2, 1), end(2)]
    };
    let went = went(
        &ready,
        "Yes.",
        over,
        Some(vec![vec![text("Okay."), Ok(ChatEvent::Done)]]),
    );
    assert!(!told_yes(&went));
    assert_eq!(ops(&ready, 2), ["status", "prepare"], "nothing confirmed");
    assert_eq!(fake::pending_id(), Some(4));
}

/// A "Yes." typed in the app is the model's to judge, never taken in code.
#[test]
fn a_typed_yes_is_not_taken_in_code() {
    let ready = prepared("typed", confirms());
    let went = went(
        &ready,
        "",
        || vec![written(2, "Yes.")],
        Some(vec![vec![text("Okay."), Ok(ChatEvent::Done)]]),
    );
    assert!(!told_yes(&went));
    assert_eq!(ops(&ready, 2), ["status", "prepare"], "nothing confirmed");
    assert_eq!(fake::pending_id(), Some(4));
}

/// c0a4 ROW c0a4-6 (#7930): while work handed over is open, a spoken line
/// is told so beside its words (`noting_open_work`), asked off the
/// runtime's thread; with nothing handed over, the note is never asked.
#[test]
fn a_line_is_told_the_work_still_open() {
    let _thread = crate::provider_worker::tests::one_thread();
    for handed in [false, true] {
        if handed {
            tasks::handed_over(
                "70",
                "Research houseplants for a dark bedroom",
                None,
                String::new(),
            );
        } else {
            tasks::forget_handed("70");
        }
        let script = Arc::new(Script {
            heard: Mutex::new([Ok("Hey Lamp, how far is it?".to_owned())].into()),
            chats: Mutex::new(vec![vec![text("Let me see."), Ok(ChatEvent::Done)]].into()),
            ..Script::default()
        });
        let asked_for: Arc<Mutex<Vec<u64>>> = Arc::default();
        let asking = asked_for.clone();
        let tools: ToolRunner = Arc::new(|_, _, _, _| Box::pin(async { json!({"ok": true}) }));
        let mut engine = Engine::with_clock(
            script.clone(),
            Arc::new(|| "SYSTEM".to_owned().into()),
            tools,
            Arc::new(Instant::now),
        )
        .announcing(false)
        .noting_open_work(Arc::new(move |request| {
            asking.lock().unwrap().push(request);
            Some("(OPEN-WORK-NOTE)".to_owned())
        }));
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                for input in spoken_line() {
                    engine.submit(input);
                }
                turn_within(&mut engine, Duration::from_secs(10)).await
            });
        let told = script
            .asked
            .lock()
            .unwrap()
            .iter()
            .flatten()
            .filter_map(|message| message.content.as_ref().and_then(Value::as_str))
            .any(|content| content.contains("(OPEN-WORK-NOTE)"));
        assert_eq!(told, handed, "handed over: {handed}");
        assert_eq!(asked_for.lock().unwrap().len(), usize::from(handed));
    }
    tasks::forget_handed("70");
    *crate::thread::THREAD.lock().unwrap() = crate::thread::Thread::new();
}

/// #7930 (Heron's P2 3): the open-work note is last in the turn's notes:
/// with another note winning (a task waiting for a yes), the tasks part
/// is never asked for the open work.
#[test]
fn the_open_work_is_not_read_when_another_note_wins() {
    let _thread = crate::provider_worker::tests::one_thread();
    tasks::handed_over(
        "70",
        "Research houseplants for a dark bedroom",
        None,
        String::new(),
    );
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Hey Lamp, how far is it?".to_owned())].into()),
        chats: Mutex::new(vec![vec![text("Let me see."), Ok(ChatEvent::Done)]].into()),
        ..Script::default()
    });
    let asked_for: Arc<Mutex<Vec<u64>>> = Arc::default();
    let asking = asked_for.clone();
    let tools: ToolRunner = Arc::new(|_, _, _, _| Box::pin(async { json!({"ok": true}) }));
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        tools,
        Arc::new(Instant::now),
    )
    .announcing(false)
    .noting_a_task_waiting(Arc::new(|_, _| Some("(TASK-WAITING)".to_owned())))
    .noting_open_work(Arc::new(move |request| {
        asking.lock().unwrap().push(request);
        Some("(OPEN-WORK-NOTE)".to_owned())
    }));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for input in spoken_line() {
                engine.submit(input);
            }
            turn_within(&mut engine, Duration::from_secs(10)).await
        });
    let contents: Vec<String> = script
        .asked
        .lock()
        .unwrap()
        .iter()
        .flatten()
        .filter_map(|message| message.content.as_ref().and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    assert!(
        contents.iter().any(|c| c.contains("(TASK-WAITING)")),
        "{contents:?}"
    );
    assert!(
        !contents.iter().any(|c| c.contains("(OPEN-WORK-NOTE)")),
        "{contents:?}"
    );
    assert!(
        asked_for.lock().unwrap().is_empty(),
        "the open work read anyway"
    );
    tasks::forget_handed("70");
    *crate::thread::THREAD.lock().unwrap() = crate::thread::Thread::new();
}

/// The second HOLD on #11542 (P2-1): a task their plain yes started in code
/// is a call that acts (`Carried::called`). "Yes." starts it, round 1's
/// search is still under way, and "Okay.", let out 1.5 s later, cuts it:
/// the yes is never joined and asked again. "Okay." is asked alone, and
/// the task was started once.
#[test]
fn a_yes_whose_task_started_in_code_is_never_joined_to_the_line_that_cuts_it() {
    let ready = prepared("cut", confirms());
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Yes.".to_owned()), Ok("Okay.".to_owned())].into()),
        chats: Mutex::new(
            [
                vec![
                    Ok(ChatEvent::ToolCalls(vec![call(
                        "c1",
                        "web_search",
                        json!({"query": "moon"}),
                    )])),
                    Ok(ChatEvent::Done),
                ],
                vec![text("Sure."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    let (searching, searched) = std::sync::mpsc::channel();
    let tools: ToolRunner = Arc::new(move |_, _, name, _| {
        let searching = searching.clone();
        Box::pin(async move {
            if name == "web_search" {
                let _ = searching.send(());
                tokio::time::sleep(Duration::from_secs(30)).await;
            }
            json!({"ok": true})
        })
    });
    let now = Arc::new(Mutex::new(Instant::now()));
    let clock = now.clone();
    let yes_place = ready.place.clone();
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        tools,
        Arc::new(move || *clock.lock().unwrap()),
    )
    .announcing(false)
    .taking_a_task_yes(Arc::new(
        move |request, words: &str, person: Option<&str>| {
            tasks::yes_taken(&yes_place, request, words, person)
        },
    ))
    .joining_cut_words(Arc::new(|_, _| Joined::Same("the same voice said both")));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for input in spoken_line() {
                engine.submit(input);
            }
            let until = std::time::Instant::now() + PEER_WAIT;
            while searched.try_recv().is_err() {
                assert!(std::time::Instant::now() < until, "no search");
                let _ = tokio::time::timeout(Duration::from_millis(20), engine.next()).await;
            }
            *now.lock().unwrap() += Duration::from_millis(1_500);
            engine.submit(start(3));
            engine.retire_through(2);
            engine.submit(audio(3, 1));
            engine.submit(end(3));
            loop {
                let event = tokio::time::timeout(Duration::from_secs(2), engine.next())
                    .await
                    .expect("the third line's turn ends");
                if matches!(event, ProviderOutput::TurnComplete { request: 3, .. }) {
                    break;
                }
            }
        });
    let asked = script.asked.lock().unwrap().clone();
    assert_eq!(
        asked.last().and_then(|chat| chat.last()),
        Some(&Message::user("Okay.")),
        "not joined: {asked:?}"
    );
    assert_eq!(
        ops(&ready, 4),
        ["status", "prepare", "status", "confirm"],
        "started once"
    );
}
