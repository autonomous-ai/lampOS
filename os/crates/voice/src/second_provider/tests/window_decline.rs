//! #10684 (the user's ruling, 17 Dec): with `LAMP_SIMPLE_CALL`, a line let
//! out only by the 20 s window is told `DECLINE_NOTE` and offered
//! `not_for_me`, keyed by its request; every other turn keeps `SIMPLE_NOTE`
//! and is offered no decline. On lamp-4ace (15 Dec, scenes R06/R13) a phone
//! call beside the lamp after a reminder had every line answered, each
//! answer renewing the window.
use super::super::worker::{DECLINE_NOTE, SIMPLE_NOTE};
use super::*;

const S: u64 = 1_000_000;

/// The note by request: `DECLINE_NOTE` for `window`, else `SIMPLE_NOTE`.
fn noted(window: u64) -> CallNote {
    Arc::new(move |request, _| {
        Some(if request == window {
            DECLINE_NOTE
        } else {
            SIMPLE_NOTE
        })
    })
}

/// Request 1 (a call, or the lamp's own turn) and request 2 (let out only
/// by the window): only request 2's chat is offered `not_for_me`, and only
/// it is told `DECLINE_NOTE`.
#[tokio::test]
async fn only_the_window_line_is_offered_the_decline() {
    let script = Arc::new(Script {
        heard: Mutex::new(
            [
                Ok("Hey Lamp, remind me at five.".to_owned()),
                Ok("No, I left already.".to_owned()),
            ]
            .into(),
        ),
        chats: Mutex::new(
            [
                vec![text("Done."), Ok(ChatEvent::Done)],
                vec![text("Okay."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine.taking_simple_calls().noting_whether_called(noted(2));
    for request in 1..=2 {
        engine.submit(start(request));
        engine.submit(audio(request, 1));
        engine.submit(end(request));
        turn(&mut engine).await;
    }
    let withheld = script.withheld.lock().unwrap().clone();
    let asked = script.asked.lock().unwrap().clone();
    assert_eq!(withheld.len(), 2, "{withheld:?}");
    assert!(withheld[0].contains(&NOT_FOR_ME), "the call: {withheld:?}");
    assert!(
        !withheld[1].contains(&NOT_FOR_ME),
        "the window line: {withheld:?}"
    );
    assert!(asked[0].contains(&Message::system(SIMPLE_NOTE)));
    assert!(asked[1].contains(&Message::system(DECLINE_NOTE)));
    assert!(!asked[1].contains(&Message::system(SIMPLE_NOTE)));
}

/// Without `LAMP_SIMPLE_CALL` nothing changes: no request's chat has the
/// decline withheld, as `tools.decline` offers it everywhere.
#[tokio::test]
async fn without_the_simple_call_nothing_is_withheld() {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("What time is it?".to_owned())].into()),
        chats: Mutex::new([vec![text("Noon."), Ok(ChatEvent::Done)]].into()),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine.noting_whether_called(noted(2));
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    turn(&mut engine).await;
    // Art 1217b joins #11306: a turn that is no moment withholds only
    // `stay_quiet` (#10683), never the decline.
    assert_eq!(
        *script.withheld.lock().unwrap(),
        [&[crate::say::STAY_QUIET] as &[&str]]
    );
}

/// An early-words chat begun before its line is judged is asked as a turn
/// told `SIMPLE_NOTE` and with no decline; once the line is judged as let out
/// only by the window, its note differs, so the early chat is dropped and
/// the turn is asked again told `DECLINE_NOTE` and offered `not_for_me`.
#[tokio::test(start_paused = true)]
async fn an_early_chat_before_judging_is_not_offered_the_decline() {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("No, I left already.".to_owned())].into()),
        early: Mutex::new([vec![net::Early::EndWords("No, I left already".to_owned())]].into()),
        finish_after: Some(Duration::from_millis(400)),
        first_event_after: Some(Duration::from_millis(600)),
        chats: Mutex::new(
            [
                vec![text("Okay."), Ok(ChatEvent::Done)],
                vec![text("Okay."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let judged = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let read = judged.clone();
    let note: CallNote = Arc::new(move |_, _| {
        Some(if read.load(Ordering::Acquire) {
            DECLINE_NOTE
        } else {
            SIMPLE_NOTE
        })
    });
    let mut engine = engine
        .announcing(false)
        .preparing(true)
        .taking_simple_calls()
        .noting_whether_called(note);
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    // Judged as the final words come, after the early chat was begun.
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        judged.store(true, Ordering::Release);
    });
    turn(&mut engine).await;
    let withheld = script.withheld.lock().unwrap().clone();
    let asked = script.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 2, "the early chat is dropped: {withheld:?}");
    assert!(withheld[0].contains(&NOT_FOR_ME), "early: {withheld:?}");
    assert!(!asked[0].contains(&Message::system(DECLINE_NOTE)));
    assert!(!withheld[1].contains(&NOT_FOR_ME), "final: {withheld:?}");
    assert!(asked[1].contains(&Message::system(DECLINE_NOTE)));
}

/// R06/R13 end to end on the real rule: a reminder played to its end, then
/// a phone line 5 s later is let out only by the window. Its turn, offered
/// `not_for_me` and calling it with no words, says nothing and tells the
/// rule no words, so the window is not renewed: the call's next line,
/// 21 s after the reminder's end, is held.
#[tokio::test]
async fn a_declined_window_line_says_nothing_and_renews_nothing() {
    let _one = crate::provider_worker::tests::one_thread();
    let rule = Arc::new(Mutex::new(super::worker::Heeding::new(
        true, false, None, None,
    )));
    rule.lock().unwrap().taking_simple_calls();
    let now = pai_ipc::monotonic_us();
    // The reminder (the lamp's own turn 97) ended a second ago.
    let reminder_end = now.saturating_sub(S);
    rule.lock().unwrap().lamp_did(Did::Said(97, reminder_end));
    let phone = "No, I left already, see you there.";
    assert_eq!(
        rule.lock()
            .unwrap()
            .heed(98, (now, now + 2 * S), phone, None),
        None
    );
    assert_eq!(rule.lock().unwrap().call_note_for(98), DECLINE_NOTE);

    let script = Arc::new(Script {
        heard: Mutex::new([Ok(phone.to_owned())].into()),
        chats: Mutex::new(
            [vec![
                Ok(ChatEvent::ToolCalls(vec![call(
                    "c1",
                    NOT_FOR_ME,
                    json!({}),
                )])),
                Ok(ChatEvent::Done),
            ]]
            .into(),
        ),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let noting = rule.clone();
    let forward = rule.clone();
    let said: Arc<Mutex<Vec<u64>>> = Arc::default();
    let seen = said.clone();
    let mut engine = engine
        .taking_simple_calls()
        .noting_whether_called(Arc::new(move |request, _| {
            noting.lock().ok().map(|rule| rule.call_note_for(request))
        }))
        .telling_what_it_did(Arc::new(move |did| {
            if let Did::Said(request, _) = did {
                seen.lock().unwrap().push(request);
            }
            forward.lock().unwrap().lamp_did(did);
        }));
    engine.submit(start(98));
    engine.submit(audio(98, 1));
    engine.submit(end(98));
    let out = turn(&mut engine).await;
    assert!(!script.withheld.lock().unwrap()[0].contains(&NOT_FOR_ME));
    assert!(
        !out.iter().any(|label| label.starts_with("said:")),
        "{out:?}"
    );
    assert!(said.lock().unwrap().is_empty(), "no words told the rule");
    let next = reminder_end + 21 * S;
    assert_eq!(
        rule.lock()
            .unwrap()
            .heed(99, (next, next + 2 * S), "Thanks, bye.", None),
        Some(crate::second_provider::SIMPLE_HELD)
    );
}
