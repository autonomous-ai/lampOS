//! #10683: a moment the lamp's own skill found is a turn for the brain,
//! which says a line, uses a skill, or says nothing; and the journal's one
//! line a moment says which.
use super::*;

/// A moment of Welcome back's, as the say service writes it.
fn moment() -> String {
    crate::say::moment_turn("welcome-back", "They are back at their desk. Say a hello.")
}

/// The moment answered by `chats`: the turn's labels and the tools called.
async fn answered(chats: Vec<Vec<net::Result<ChatEvent>>>) -> (Vec<String>, Vec<String>) {
    let script = Arc::new(Script {
        chats: Mutex::new(chats.into()),
        ..Script::default()
    });
    let (mut engine, calls, _) = scripted(script);
    engine.submit(written(1, &moment()));
    let labels = turn(&mut engine).await;
    let called = calls
        .lock()
        .unwrap()
        .iter()
        .map(|(name, ..)| name.clone())
        .collect();
    (labels, called)
}

#[tokio::test]
async fn a_moment_may_call_a_skill() {
    let asked = call("c1", "use_skill", json!({"skill": "light-show"}));
    let (_, called) = answered(vec![
        vec![Ok(ChatEvent::ToolCalls(vec![asked])), Ok(ChatEvent::Done)],
        vec![Ok(ChatEvent::Done)],
    ])
    .await;
    assert_eq!(called, ["use_skill"]);
}

#[tokio::test]
async fn a_moment_answered_with_nothing_says_nothing() {
    let (labels, called) = answered(vec![vec![Ok(ChatEvent::Done)]]).await;
    assert!(
        !labels.iter().any(|label| label.starts_with("said:")),
        "{labels:?}"
    );
    assert!(called.is_empty());
    let (labels, _) = answered(vec![vec![text("Welcome back."), Ok(ChatEvent::Done)]]).await;
    assert!(
        labels.iter().any(|label| label == "said:Welcome back."),
        "{labels:?}"
    );
}

#[test]
fn the_moment_line_names_the_skill_its_kind_and_the_brains_verdict() {
    use crate::say::MomentKind;
    assert_eq!(
        moment_line("welcome-back", MomentKind::Other, true, &[]),
        "lamp-voice: moment welcome-back [other]: the brain spoke"
    );
    assert_eq!(
        moment_line("stuffy-air", MomentKind::Safety, false, &[]),
        "lamp-voice: moment stuffy-air [safety]: stayed silent"
    );
    assert_eq!(
        moment_line("reminders", MomentKind::Reminder, true, &["use_skill"]),
        "lamp-voice: moment reminders [reminder]: called use_skill"
    );
    assert_eq!(
        moment_no_verdict(
            "welcome-back",
            MomentKind::Other,
            &stopped_why(&Stop::GaveUp)
        ),
        "lamp-voice: moment welcome-back [other]: no verdict (gave_up)"
    );
    assert_eq!(
        crate::say::moment_skill(&moment()),
        Some(("welcome-back", MomentKind::Other))
    );
    assert_eq!(crate::say::moment_skill("Tell them the weather."), None);
}

/// The events of the moment's turn up to its `TurnComplete`: whether it
/// told `Unsaid` and whether any audio came.
async fn told_unsaid(chats: Vec<Vec<net::Result<ChatEvent>>>, hold_chat: bool) -> (bool, bool) {
    let script = Arc::new(Script {
        chats: Mutex::new(chats.into()),
        hold_chat,
        ..Script::default()
    });
    let (mut engine, _, _) = scripted(script);
    engine.submit(written(1, &moment()));
    let (mut unsaid, mut audio) = (false, false);
    loop {
        let event = tokio::time::timeout(BEGIN_WITHIN * 2, engine.next())
            .await
            .expect("the turn ends");
        match event {
            ProviderOutput::Unsaid { request } => {
                assert_eq!(request, 1);
                unsaid = true;
            }
            ProviderOutput::Audio { .. } => audio = true,
            ProviderOutput::TurnComplete { .. } | ProviderOutput::TurnFailed { .. } => break,
            _ => {}
        }
    }
    (unsaid, audio)
}

/// The second HOLD's P1 on #10721: only the brain's own answer, ended
/// whole with no words, tells `Unsaid`; a turn the route gave up on (its
/// first round not begun within `BEGIN_WITHIN`, `Stop::GaveUp`) tells none,
/// so the coordinator never takes it for the brain's silence; nor does an
/// answer with words.
#[tokio::test(start_paused = true)]
async fn only_the_brains_own_empty_answer_tells_unsaid_never_a_turn_given_up() {
    assert_eq!(
        told_unsaid(vec![vec![Ok(ChatEvent::Done)]], false).await,
        (true, false),
        "the brain's empty answer"
    );
    assert_eq!(
        told_unsaid(vec![vec![]], true).await,
        (false, false),
        "a turn given up"
    );
    let (unsaid, audio) = told_unsaid(
        vec![vec![text("Welcome back."), Ok(ChatEvent::Done)]],
        false,
    )
    .await;
    assert!(!unsaid && audio, "an answer with words");
}
