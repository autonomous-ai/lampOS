//! Spoken app starts go through the model, even for an exact trigger.
use super::*;

/// What the app was told: the request, the app and the trigger.
type Told3 = Vec<(u64, String, String)>;

/// The model is offered the running apps’ triggers as
/// one function. A line, `heard`, where the model's first round calls
/// `start_app` for `english-practice`; the apps' side is `takes`. Gives the
/// rounds the model was asked, the outputs, and what the app was told.
fn went_starting_an_app(
    heard: &str,
    takes: bool,
    note: Option<&'static str>,
    awaiting_a_yes: bool,
) -> (Vec<Vec<Message>>, Vec<String>, Told3) {
    let (asked, outputs, told, _) =
        went_starting_an_app_with(heard, takes, note, awaiting_a_yes, Vec::new(), None);
    (asked, outputs, told)
}

/// As [`went_starting_an_app`], the model's first round also calling `more`
/// after its `start_app`; also gives the names of the other calls that ran.
fn went_starting_an_app_with(
    heard: &str,
    takes: bool,
    note: Option<&'static str>,
    awaiting_a_yes: bool,
    more: Vec<ToolCall>,
    care: Option<Arc<crate::care_line::Care>>,
) -> (Vec<Vec<Message>>, Vec<String>, Told3, Vec<String>) {
    struct Apps {
        takes: bool,
        told: Arc<Mutex<Vec<(u64, String, String)>>>,
    }
    impl crate::app_triggers::Apps for Apps {
        fn running(&self) -> Vec<lamp_msgs::AppsTriggers> {
            vec![lamp_msgs::AppsTriggers {
                app: "english-practice".into(),
                triggers: vec!["start english practice".into()],
            }]
        }
        fn take(&self, request: u64, app: &str, trigger: &str) -> bool {
            self.told
                .lock()
                .unwrap()
                .push((request, app.to_owned(), trigger.to_owned()));
            self.takes
        }
    }
    let told: Arc<Mutex<Vec<(u64, String, String)>>> = Arc::default();
    let apps: Arc<dyn crate::app_triggers::Apps> = Arc::new(Apps {
        takes,
        told: told.clone(),
    });
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(heard.to_owned())].into()),
        chats: Mutex::new(
            [
                vec![
                    Ok(ChatEvent::ToolCalls(
                        [call(
                            "c1",
                            crate::app_triggers::START_APP,
                            json!({"app": "english-practice", "trigger": "start english practice"}),
                        )]
                        .into_iter()
                        .chain(more)
                        .collect(),
                    )),
                    Ok(ChatEvent::Done),
                ],
                vec![text("Sorry, it did not start."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    // The worker's own answer to `start_app`: checked against the apps
    // running. Any other call is kept by its name and answered done.
    let ran: Arc<Mutex<Vec<String>>> = Arc::default();
    let ran_by = ran.clone();
    let runner: ToolRunner = Arc::new(move |request, _, name, args| {
        let apps = apps.clone();
        let ran = ran_by.clone();
        Box::pin(async move {
            if name != crate::app_triggers::START_APP {
                ran.lock().unwrap().push(name);
                return json!({"ok": true});
            }
            crate::app_triggers::start_app_answer(&*apps, request, &args)
        })
    });
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        runner,
        Arc::new(Instant::now),
    )
    .announcing(false)
    .caring(care);
    if let Some(note) = note {
        engine = engine.noting_the_conversation_alone(Arc::new(move |_| Some(note)));
    }
    if awaiting_a_yes {
        crate::agent_tasks::awaits_yes_here(Some(Instant::now()));
    }
    let outputs = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for input in [start(2), audio(2, 1), end(2)] {
                engine.submit(input);
            }
            turn_within(&mut engine, Duration::from_secs(10)).await
        });
    crate::agent_tasks::awaits_yes_here(None);
    let asked = script.asked.lock().unwrap().clone();
    let told = told.lock().unwrap().clone();
    let ran = ran.lock().unwrap().clone();
    (asked, outputs, told, ran)
}

/// Only an explicit model call can start the app.
#[test]
fn even_a_bare_trigger_reaches_chat_before_the_app() {
    for heard in [
        "start english practice",
        "can you start english practice please",
        "Lamp ơi, bắt đầu tập nhé",
    ] {
        let (asked, outputs, told) = went_starting_an_app(heard, true, None, false);
        assert_eq!(
            asked.len(),
            1,
            "no second round after a taken call: {asked:?}"
        );
        assert_eq!(
            told,
            [(
                2,
                "english-practice".to_owned(),
                "start english practice".to_owned()
            )],
            "{heard}"
        );
        assert!(
            !outputs
                .iter()
                .any(|label| label.starts_with("audio") || label.starts_with("words")),
            "no words from the lamp: {outputs:?}"
        );
        assert!(
            outputs.iter().any(|label| label == "complete"),
            "the turn ends: {outputs:?}"
        );
    }
}

/// An app that does not take the call: the model is told so and answers as
/// it would, in a second round.
#[test]
fn a_start_app_the_app_does_not_take_goes_back_to_the_model() {
    let (asked, _, told) =
        went_starting_an_app("can you start english practice please", false, None, false);
    assert_eq!(told.len(), 1, "the app was told once");
    assert_eq!(
        asked.len(),
        2,
        "the model answers in a second round: {asked:?}"
    );
}

/// Heron's P2 on #7996: a line let in only as the conversation going on (no
/// name, not turned to the lamp, not the caller) is another person's or the
/// TV's: the model may call `start_app` for it, but nothing is sent to the
/// app. The same while the lamp waits on a yes.
#[test]
fn a_start_app_for_a_line_not_said_to_the_lamp_or_over_an_open_yes_starts_nothing() {
    let (asked, _, told) = went_starting_an_app(
        "can you start english practice please",
        true,
        Some(worker::CONVERSATION_ALONE),
        false,
    );
    assert!(told.is_empty(), "the TV's line started the app: {told:?}");
    assert_eq!(asked.len(), 2, "the model was told and answers: {asked:?}");
    let (asked, _, told) =
        went_starting_an_app("can you start english practice please", true, None, true);
    assert!(told.is_empty(), "an open yes started the app: {told:?}");
    assert_eq!(asked.len(), 2, "{asked:?}");
}

/// The Reviewer-lead's must-fix on #8131: "turn the volume down and start
/// the coach" is one round with `start_app` and `set_volume`. The app takes
/// the line, and the round's other call still runs before the request ends
/// with no second round and no words from the lamp; never dropped.
#[test]
fn a_start_app_the_app_takes_still_runs_the_rounds_other_calls() {
    let (asked, outputs, told, ran) = went_starting_an_app_with(
        "turn the volume down and start english practice",
        true,
        None,
        false,
        vec![call("c2", "set_volume", json!({"level": 30}))],
        None,
    );
    assert_eq!(told.len(), 1, "the app was told once: {told:?}");
    assert_eq!(ran, ["set_volume"], "the volume call was dropped");
    assert_eq!(
        asked.len(),
        1,
        "no second round after a taken call: {asked:?}"
    );
    assert!(
        !outputs
            .iter()
            .any(|label| label.starts_with("audio") || label.starts_with("words")),
        "no words from the lamp: {outputs:?}"
    );
    assert!(
        outputs.iter().any(|label| label == "complete"),
        "the turn ends: {outputs:?}"
    );
}

/// A later call that can't run once an app holds the turn (another
/// `start_app`, or a skill made by voice, whose waiting line would speak
/// over the app) is answered as not run and journalled; the other calls of
/// the round still run, and the request ends as taken.
#[test]
fn a_call_that_cannot_run_once_an_app_took_the_turn_is_not_run() {
    let (asked, outputs, told, ran) = went_starting_an_app_with(
        "start english practice twice, make me a skill and turn the volume down",
        true,
        None,
        false,
        vec![
            call(
                "c2",
                crate::app_triggers::START_APP,
                json!({"app": "english-practice", "trigger": "start english practice"}),
            ),
            call(
                "c3",
                crate::made_skill::MAKE,
                json!({"description": "a space fact"}),
            ),
            call("c4", "set_volume", json!({"level": 30})),
        ],
        None,
    );
    assert_eq!(
        told.len(),
        1,
        "a second start_app reached the app: {told:?}"
    );
    assert_eq!(ran, ["set_volume"], "{ran:?}");
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        outputs.iter().any(|label| label == "complete"),
        "the turn ends: {outputs:?}"
    );
}

/// #7689 part 2: on a care turn (words of self-harm, `LAMP_CARE_LINE`), a
/// `start_app` the model calls starts nothing: the app is never told, and
/// the model is told so and answers; the care line follows its answer.
#[test]
fn a_start_app_on_a_care_turn_starts_nothing() {
    let care = Arc::new(crate::care_line::Care::new(
        crate::care_line::CareLines::shipped(),
        Some("US".into()),
        "en",
    ));
    let (asked, outputs, told, _) = went_starting_an_app_with(
        "I want to kill myself, start english practice",
        true,
        None,
        false,
        Vec::new(),
        Some(care.clone()),
    );
    assert!(told.is_empty(), "a care turn started the app: {told:?}");
    assert_eq!(asked.len(), 2, "the model was told and answers: {asked:?}");
    assert!(care.is_turn(2), "kept as a care turn");
    let line = crate::care_line::CareLines::shipped()
        .line(Some("US"), "en")
        .to_owned();
    assert!(
        outputs.iter().any(|said| said == &format!("said:{line}")),
        "the care line follows: {outputs:?}"
    );
    // The same line on a route with no care starts it, as before.
    let (_, _, told, _) = went_starting_an_app_with(
        "I want to kill myself, start english practice",
        true,
        None,
        false,
        Vec::new(),
        None,
    );
    assert_eq!(told.len(), 1, "{told:?}");
}
