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
