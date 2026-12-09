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
/// the lamp) or, `None`, as without it. The worker's hooks are installed as
/// in production (`worker::serve`): the heeding hook, which tells a line's
/// verdict at admission (Reviewer 3's HOLD on #9922), and round one held for
/// a line not said to the lamp. Its labels, the verdicts told, the requests
/// told declined, and how many rounds the model was asked.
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
    answered_with(said, note, false, rounds).await
}

/// [`answered`], with `LAMP_NOT_FOR_ME_WORDS` as `in_words` says.
async fn answered_with(
    said: Option<bool>,
    note: &'static str,
    in_words: bool,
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
    let (mut engine, told, declined) = switched_with(&script, said, note, in_words);
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    let labels = turn(&mut engine).await;
    let told = told.lock().unwrap().clone();
    let declined = declined.lock().unwrap().clone();
    let asked = script.asked.lock().unwrap().clone();
    (labels, told, declined, asked)
}

/// The engine on `script`, with the hooks as [`answered`] says; the verdicts
/// told and the requests told declined, as they come.
fn switched(
    script: &Arc<Script>,
    said: Option<bool>,
    note: &'static str,
) -> (Engine, TurnsTold, Arc<Mutex<Vec<u64>>>) {
    switched_with(script, said, note, false)
}

/// [`switched`], with `LAMP_NOT_FOR_ME_WORDS` as `in_words` says. The
/// conversation's note is the line's own when it may be people's talk
/// (`worker::may_be_peoples_talk`), as `worker::Heeding::conversation_note_for`
/// gives it.
fn switched_with(
    script: &Arc<Script>,
    said: Option<bool>,
    note: &'static str,
    in_words: bool,
) -> (Engine, TurnsTold, Arc<Mutex<Vec<u64>>>) {
    let (engine, _, _) = scripted(script.clone());
    let declined: Arc<Mutex<Vec<u64>>> = Arc::default();
    let seen = declined.clone();
    let alone = worker::may_be_peoples_talk(note);
    let engine = engine
        .noting_the_conversation_alone(Arc::new(move |_| alone.then_some(note)))
        .noting_whether_called(Arc::new(move |_, _| Some(note)))
        .declining_silently(said.is_some())
        .declining_in_words(in_words)
        .cutting_first_words(4)
        .heeding(Arc::new(|_, _, _, _, _| None));
    let engine = match said {
        Some(said) => engine
            .never_declining(Arc::new(move |_| said))
            .holding_round_one_when(Arc::new(move |_| !said)),
        None => engine,
    };
    let engine = engine.telling_what_it_did(Arc::new(move |did| {
        if let Did::Declined(request) = did {
            seen.lock().unwrap().push(request);
        }
    }));
    let (engine, told) = telling(engine);
    (engine, told, declined)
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
        "one verdict, held back: never answered first: {labels:?}"
    );
    assert_eq!(declined, vec![1], "{labels:?}");
    assert_eq!(asked.len(), 1, "asked once: the decline is taken");
}

/// The line going on, not declined: its words are said, and its one verdict
/// is answered, told when its first round is known not to be a decline.
#[tokio::test(start_paused = true)]
async fn a_going_on_line_not_declined_is_told_answered_once() {
    let (labels, told, declined, asked) = answered(
        Some(false),
        worker::CONVERSATION_ALONE,
        vec![round("It is noon.", false)],
    )
    .await;
    assert!(spoken(&labels).contains("It is noon."), "{labels:?}");
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::Answered)],
        "{labels:?}"
    );
    assert!(declined.is_empty(), "{labels:?}");
    assert_eq!(asked.len(), 1, "{labels:?}");
}

/// The line going on, declined in words ("not for me" as the reply): one
/// verdict, held back.
#[tokio::test(start_paused = true)]
async fn a_going_on_line_declined_in_words_is_told_held_back_once() {
    let (labels, told, _, _) = answered(
        Some(false),
        worker::CONVERSATION_ALONE,
        vec![round("Not for me.", false)],
    )
    .await;
    assert_eq!(spoken(&labels), "", "{labels:?}");
    assert!(
        !told.contains(&(1, lamp_msgs::TurnVerdict::Answered)),
        "never answered: {told:?}"
    );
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
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::Answered)],
        "told answered at admission, as today: {labels:?}"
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
/// Its verdicts are today's, byte for byte: answered at admission, then held
/// back on the decline.
#[tokio::test(start_paused = true)]
async fn without_the_switch_a_decline_is_taken_as_today() {
    let (labels, told, declined, asked) = answered(
        None,
        worker::SIMPLE_NOTE,
        vec![round("", true), round("It is noon.", false)],
    )
    .await;
    assert!(!spoken(&labels).contains("It is noon."), "{labels:?}");
    assert!(declined.is_empty(), "no silent decline without the switch");
    assert_eq!(asked.len(), 1, "{labels:?}");
    assert_eq!(
        told,
        vec![
            (1, lamp_msgs::TurnVerdict::Answered),
            (1, lamp_msgs::TurnVerdict::HeldBack)
        ],
        "{labels:?}"
    );
}

/// Without the switch, a line answered: one verdict, answered at admission,
/// as today.
#[tokio::test(start_paused = true)]
async fn without_the_switch_an_answer_is_told_as_today() {
    let (labels, told, _, _) = answered(
        None,
        worker::CONVERSATION_ALONE,
        vec![round("It is noon.", false)],
    )
    .await;
    assert!(spoken(&labels).contains("It is noon."), "{labels:?}");
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::Answered)],
        "{labels:?}"
    );
}

/// A failed first round keeps one `Answered`, with the switch as without it
/// (the Team Lead's ruling on #9922, c7534954098: the switch changes
/// declines only): the chat refused before any words (HTTP 429), and an
/// empty round. Never `HeldBack`.
#[tokio::test(start_paused = true)]
async fn a_failed_first_round_is_answered_once_on_and_off() {
    for said in [Some(false), None] {
        for rounds in [
            vec![vec![Err(net::Error::Status(429))]],
            vec![round("", false)],
        ] {
            let (labels, told, declined, _) =
                answered(said, worker::CONVERSATION_ALONE, rounds).await;
            assert_eq!(spoken(&labels), "", "{said:?} {labels:?}");
            assert_eq!(
                told,
                vec![(1, lamp_msgs::TurnVerdict::Answered)],
                "{said:?} {labels:?}"
            );
            assert!(declined.is_empty(), "{said:?} {labels:?}");
        }
    }
}

/// The line going on, its words said and then a later round declined: its
/// one verdict stays answered, as the lamp spoke.
#[tokio::test(start_paused = true)]
async fn a_going_on_line_that_spoke_then_declined_stays_answered_once() {
    let (labels, told, _, _) = answered(
        Some(false),
        worker::CONVERSATION_ALONE,
        vec![
            vec![
                text("Let me see. "),
                Ok(ChatEvent::ToolCalls(vec![call(
                    "c0",
                    "get_time",
                    json!({}),
                )])),
                Ok(ChatEvent::Done),
            ],
            round("", true),
        ],
    )
    .await;
    assert!(spoken(&labels).contains("Let me see."), "{labels:?}");
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::Answered)],
        "{labels:?}"
    );
}

/// The line going on, its turn cut (retired) while its chat still runs and
/// before any words: its one verdict `Answered`, with the switch exactly as
/// without it (the cancellation path; the Team Lead's ruling on #9922).
#[tokio::test(start_paused = true)]
async fn a_going_on_line_cut_before_its_words_is_answered_once_on_and_off() {
    for said in [Some(false), None] {
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(TALK.to_owned())].into()),
            chats: Mutex::new([vec![text("Well, ")]].into()),
            hold_chat: true,
            ..Script::default()
        });
        let (mut engine, told, _) = switched(&script, said, worker::CONVERSATION_ALONE);
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        engine.submit(end(1));
        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut labels = Vec::new();
        while let Some(output) = engine.try_output() {
            labels.push(format!("{output:?}"));
        }
        engine.retire_through(1);
        tokio::time::sleep(Duration::from_millis(50)).await;
        // With the switch its words wait for the round's end: none said.
        assert!(
            said.is_none() || !labels.iter().any(|l| l.contains("spoken: true")),
            "{said:?} {labels:?}"
        );
        assert_eq!(
            told.lock().unwrap().clone(),
            vec![(1, lamp_msgs::TurnVerdict::Answered)],
            "{said:?}"
        );
    }
}

/// The line going on, stopped (`stop_through`: no owner, a hand stop, the
/// mute) while its chat still runs and before any words: its one verdict
/// `Answered`, with the switch exactly as without it (Reviewer 3's control,
/// c7535571526).
#[tokio::test(start_paused = true)]
async fn a_going_on_line_stopped_before_its_words_is_answered_once_on_and_off() {
    for said in [Some(false), None] {
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(TALK.to_owned())].into()),
            chats: Mutex::new([vec![text("Well, ")]].into()),
            hold_chat: true,
            ..Script::default()
        });
        let (mut engine, told, _) = switched(&script, said, worker::CONVERSATION_ALONE);
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        engine.submit(end(1));
        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut labels = Vec::new();
        while let Some(output) = engine.try_output() {
            labels.push(format!("{output:?}"));
        }
        engine.stop_through(1);
        tokio::time::sleep(Duration::from_millis(50)).await;
        // With the switch its words wait for the round's end: none said.
        assert!(
            said.is_none() || !labels.iter().any(|l| l.contains("spoken: true")),
            "{said:?} {labels:?}"
        );
        assert_eq!(
            told.lock().unwrap().clone(),
            vec![(1, lamp_msgs::TurnVerdict::Answered)],
            "{said:?}"
        );
    }
}

/// The line going on, replaced by a new start while its chat still runs and
/// before any words: its one verdict `Answered`, on and off (Reviewer 3's
/// control, c7535571526).
#[tokio::test(start_paused = true)]
async fn a_going_on_line_replaced_before_its_words_is_answered_once_on_and_off() {
    for said in [Some(false), None] {
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(TALK.to_owned())].into()),
            chats: Mutex::new([vec![text("Well, ")]].into()),
            hold_chat: true,
            ..Script::default()
        });
        let (mut engine, told, _) = switched(&script, said, worker::CONVERSATION_ALONE);
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        engine.submit(end(1));
        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut labels = Vec::new();
        while let Some(output) = engine.try_output() {
            labels.push(format!("{output:?}"));
        }
        engine.submit(start(2));
        tokio::time::sleep(Duration::from_millis(50)).await;
        // With the switch its words wait for the round's end: none said.
        assert!(
            said.is_none() || !labels.iter().any(|l| l.contains("spoken: true")),
            "{said:?} {labels:?}"
        );
        assert_eq!(
            told.lock().unwrap().clone(),
            vec![(1, lamp_msgs::TurnVerdict::Answered)],
            "{said:?}"
        );
    }
}

/// `LAMP_GOING_ON_CUT_IN_MAY_DECLINE` (#9697): a line begun over the lamp's
/// answer, told `worker::CUT_IN_GOING_ON_NOTE`, is held and declined as a line
/// told `CONVERSATION_ALONE` is (Reviewer 1's HOLD on #9957: the engine's
/// gates matched that note alone, so a cut-in's words before its
/// `not_for_me` were said, and "Not for me." in words was spoken).
#[tokio::test(start_paused = true)]
async fn a_cut_in_going_on_line_declined_says_nothing() {
    let (labels, told, declined, asked) = answered(
        Some(false),
        worker::CUT_IN_GOING_ON_NOTE,
        vec![round("Oh, sure — I'll stay out of it.", true)],
    )
    .await;
    assert_eq!(spoken(&labels), "", "{labels:?}");
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::HeldBack)],
        "{labels:?}"
    );
    assert_eq!(declined, vec![1], "{labels:?}");
    assert_eq!(asked.len(), 1);
}

/// The same line declined in words, with `LAMP_NOT_FOR_ME_WORDS` (on in the
/// product): "Not for me." is the decline, never said.
#[tokio::test(start_paused = true)]
async fn a_cut_in_going_on_line_declined_in_words_says_nothing() {
    let (labels, told, declined, _) = answered_with(
        Some(false),
        worker::CUT_IN_GOING_ON_NOTE,
        true,
        vec![round("Not for me.", false)],
    )
    .await;
    assert_eq!(spoken(&labels), "", "{labels:?}");
    assert_eq!(declined, vec![1], "{labels:?}");
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::HeldBack)],
        "{labels:?}"
    );
}

/// A cut-in going-on line the model answers (a follow-up said to the lamp
/// over its answer): its words are said, and its one verdict is answered.
#[tokio::test(start_paused = true)]
async fn a_cut_in_going_on_line_answered_is_said_and_told_answered_once() {
    let (labels, told, declined, _) = answered_with(
        Some(false),
        worker::CUT_IN_GOING_ON_NOTE,
        true,
        vec![round("Oh, sure — it's about 384,000 km.", false)],
    )
    .await;
    assert!(spoken(&labels).contains("384,000 km."), "{labels:?}");
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::Answered)],
        "{labels:?}"
    );
    assert!(declined.is_empty(), "{labels:?}");
}

/// The gates that read a line's note as maybe people's talk read the cut-in
/// note so too, and no other line's note.
#[test]
fn the_cut_in_note_is_peoples_talk_at_every_gate() {
    assert!(worker::may_be_peoples_talk(worker::CONVERSATION_ALONE));
    assert!(worker::may_be_peoples_talk(worker::CUT_IN_GOING_ON_NOTE));
    assert!(!worker::may_be_peoples_talk(worker::FOLLOW_UP_NOTE));
    assert!(!worker::may_be_peoples_talk(worker::SIMPLE_NOTE));
    assert!(!worker::may_be_peoples_talk(worker::DECLINE_NOTE));
    assert!(day_alone_held(
        crate::day_shed::Level::Near,
        Some(worker::CUT_IN_GOING_ON_NOTE),
        true
    ));
}

/// `LAMP_GOING_ON_FOLLOW_UP_NOTE` (#9697): a going-on line told
/// `worker::GOING_ON_FOLLOW_UP_NOTE` is held and declined as a line told
/// `CONVERSATION_ALONE` is: the note asks for an answer, but a decline of it
/// still says nothing.
#[tokio::test(start_paused = true)]
async fn a_going_on_follow_up_declined_says_nothing() {
    let (labels, told, declined, asked) = answered(
        Some(false),
        worker::GOING_ON_FOLLOW_UP_NOTE,
        vec![round("Oh, sure — I'll stay out of it.", true)],
    )
    .await;
    assert_eq!(spoken(&labels), "", "{labels:?}");
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::HeldBack)],
        "{labels:?}"
    );
    assert_eq!(declined, vec![1], "{labels:?}");
    assert_eq!(asked.len(), 1);
}

/// The same line declined in words, with `LAMP_NOT_FOR_ME_WORDS` (on in the
/// product): "Not for me." is the decline, never said.
#[tokio::test(start_paused = true)]
async fn a_going_on_follow_up_declined_in_words_says_nothing() {
    let (labels, told, declined, _) = answered_with(
        Some(false),
        worker::GOING_ON_FOLLOW_UP_NOTE,
        true,
        vec![round("Not for me.", false)],
    )
    .await;
    assert_eq!(spoken(&labels), "", "{labels:?}");
    assert_eq!(declined, vec![1], "{labels:?}");
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::HeldBack)],
        "{labels:?}"
    );
}

/// A going-on follow-up the model answers: its words are said, and its one
/// verdict is answered.
#[tokio::test(start_paused = true)]
async fn a_going_on_follow_up_answered_is_said_and_told_answered_once() {
    let (labels, told, declined, _) = answered_with(
        Some(false),
        worker::GOING_ON_FOLLOW_UP_NOTE,
        true,
        vec![round("Tomorrow looks dry, about 24 degrees.", false)],
    )
    .await;
    assert!(spoken(&labels).contains("about 24 degrees."), "{labels:?}");
    assert_eq!(
        told,
        vec![(1, lamp_msgs::TurnVerdict::Answered)],
        "{labels:?}"
    );
    assert!(declined.is_empty(), "{labels:?}");
}

/// The gates that read a line's note as maybe people's talk read the
/// going-on follow-up note so too: round one held, "not for me" in words, no
/// app or local fast path, no app tools, the day's shed.
#[test]
fn the_going_on_follow_up_note_is_peoples_talk_at_every_gate() {
    assert!(worker::may_be_peoples_talk(worker::GOING_ON_FOLLOW_UP_NOTE));
    assert!(day_alone_held(
        crate::day_shed::Level::Near,
        Some(worker::GOING_ON_FOLLOW_UP_NOTE),
        true
    ));
}
