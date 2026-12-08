//! `LAMP_GOING_ON_MAY_DECLINE` (#9697 goal 2), the engine's half: a line let
//! out only as the conversation going on, told `worker::CONVERSATION_ALONE`,
//! may be declined, and its decline says nothing, as `LAMP_DECLINE_SILENT`
//! makes it; a line said to the lamp ([`Engine::never_declining`]) is asked
//! once more on its `not_for_me`, told [`SAID_TO_IT_ANSWER`], and answered.
use super::*;

/// What was heard on the line answered in these tests.
const TALK: &str = "That lamp is cute, where did you get it?";

/// One spoken line told `note`, answered by `rounds`, with the engine as the
/// switch sets it (`said`: the never-declining hook says the line was said to
/// the lamp) or, `None`, as without it. Its labels, the verdicts told, the
/// requests told declined, and how many rounds the model was asked.
async fn answered(
    said: Option<bool>,
    note: &'static str,
    rounds: Vec<Vec<net::Result<ChatEvent>>>,
) -> (
    Vec<String>,
    Vec<(u64, lamp_msgs::TurnVerdict)>,
    Vec<u64>,
    Vec<Vec<Message>>,
) {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(TALK.to_owned())].into()),
        chats: Mutex::new(rounds.into()),
        piece_gap: Some(Duration::from_millis(40)),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let declined: Arc<Mutex<Vec<u64>>> = Arc::default();
    let seen = declined.clone();
    let alone = note == worker::CONVERSATION_ALONE;
    let engine = engine
        .noting_the_conversation_alone(Arc::new(move |_| {
            alone.then_some(worker::CONVERSATION_ALONE)
        }))
        .noting_whether_called(Arc::new(move |_, _| Some(note)))
        .declining_silently(said.is_some())
        .cutting_first_words(4);
    let engine = match said {
        Some(said) => engine.never_declining(Arc::new(move |_| said)),
        None => engine,
    };
    let engine = engine.telling_what_it_did(Arc::new(move |did| {
        if let Did::Declined(request) = did {
            seen.lock().unwrap().push(request);
        }
    }));
    let (mut engine, told) = telling(engine);
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    let labels = turn(&mut engine).await;
    let told = told.lock().unwrap().clone();
    let declined = declined.lock().unwrap().clone();
    let asked = script.asked.lock().unwrap().clone();
    (labels, told, declined, asked)
}

/// A round streaming `words`, a word a piece, then `not_for_me` if
/// `declined`.
fn round(words: &str, declined: bool) -> Vec<net::Result<ChatEvent>> {
    let mut events: Vec<_> = words.split_inclusive(' ').map(text).collect();
    if declined {
        events.push(Ok(ChatEvent::ToolCalls(vec![call(
            "c1",
            NOT_FOR_ME,
            json!({}),
        )])));
    }
    events.push(Ok(ChatEvent::Done));
    events
}

fn spoken(labels: &[String]) -> String {
    labels
        .iter()
        .filter_map(|label| label.strip_prefix("said:"))
        .collect::<Vec<_>>()
        .concat()
}

/// The line going on, declined with words streamed before the call: nothing
/// said, held back, and the worker told it was declined, so it renews
/// nothing (`worker::Heeding::lamp_did`).
#[tokio::test(start_paused = true)]
async fn a_going_on_line_declined_says_nothing() {
    let (labels, told, declined, asked) = answered(
        Some(false),
        worker::CONVERSATION_ALONE,
        vec![round("Sure, I'll stay out of it.", true)],
    )
    .await;
    assert_eq!(spoken(&labels), "", "{labels:?}");
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::HeldBack)],
        "{labels:?}"
    );
    assert_eq!(declined, vec![1], "{labels:?}");
    assert_eq!(asked.len(), 1, "asked once: the decline is taken");
}

/// A line said to the lamp (a call, the call's carry, a heard call's
/// question, the lamp's own turn: all told `worker::SIMPLE_NOTE`), declined:
/// not taken. The model is asked once more, told [`SAID_TO_IT_ANSWER`], and
/// its answer is said; it is not told held back, nor the worker a decline.
#[tokio::test(start_paused = true)]
async fn a_calls_decline_is_answered() {
    let (labels, told, declined, asked) = answered(
        Some(true),
        worker::SIMPLE_NOTE,
        vec![round("", true), round("It is noon.", false)],
    )
    .await;
    assert!(spoken(&labels).contains("It is noon."), "{labels:?}");
    assert!(
        !told.contains(&(1, lamp_msgs::TurnVerdict::HeldBack)),
        "not told held back: {told:?}"
    );
    assert!(declined.is_empty(), "{labels:?}");
    assert_eq!(asked.len(), 2, "{labels:?}");
    assert!(
        asked[1].contains(&Message::tool(
            "c1".to_owned(),
            SAID_TO_IT_ANSWER.to_owned()
        )),
        "{:?}",
        asked[1]
    );
}

/// Without the switch, as today: no hook, and a decline is taken at once.
#[tokio::test(start_paused = true)]
async fn without_the_switch_a_decline_is_taken_as_today() {
    let (labels, _, declined, asked) = answered(
        None,
        worker::SIMPLE_NOTE,
        vec![round("", true), round("It is noon.", false)],
    )
    .await;
    assert!(!spoken(&labels).contains("It is noon."), "{labels:?}");
    assert!(declined.is_empty(), "no silent decline without the switch");
    assert_eq!(asked.len(), 1, "{labels:?}");
}
