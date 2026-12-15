//! #9658: an answer's first piece goes to the voice at its `!` or `?`, not
//! when the next piece's whitespace comes, unless a test turns it off
//! (`Engine::cutting_first_at_mark`). The words said are the same either way.
use super::*;

/// The pieces sent to the voice half way between the chat's `!` and the
/// piece after it, and every label of the turn.
async fn first_piece(on: bool) -> (Vec<String>, Vec<String>) {
    // Each chat event comes a second after the last: "Hey" at 1 s, "!" at
    // 2 s, " It's bright." at 3 s.
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("How is it out there?".to_owned())].into()),
        chats: Mutex::new(
            [vec![
                text("Hey"),
                text("!"),
                text(" It's bright."),
                Ok(ChatEvent::Done),
            ]]
            .into(),
        ),
        piece_gap: Some(Duration::from_secs(1)),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .announcing(false)
        .cutting_first_words(4)
        .cutting_first_at_mark(on);
    check_startup_clips(&engine, &script).await;
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    let begun = tokio::time::Instant::now();
    let seen = script.clone();
    let (labels, early) = tokio::join!(
        turn_within(&mut engine, Duration::from_secs(10)),
        async move {
            tokio::time::sleep_until(begun + Duration::from_millis(2_500)).await;
            seen.spoken.lock().unwrap().clone()
        }
    );
    (early, labels)
}

#[tokio::test(start_paused = true)]
async fn the_first_piece_goes_at_its_mark_and_says_the_same_words() {
    let (early_off, off) = first_piece(false).await;
    let (early_on, on) = first_piece(true).await;
    // Off (tests only): "Hey!" waits for the whitespace the next piece brings.
    assert!(early_off.is_empty(), "{early_off:?}");
    // On, as on a lamp: it goes as soon as its "!" is written.
    assert_eq!(early_on, ["Hey!"]);
    let said = |labels: &[String]| -> Vec<String> {
        labels
            .iter()
            .filter(|l| l.starts_with("said:"))
            .cloned()
            .collect()
    };
    assert_eq!(said(&on), said(&off));
    assert_eq!(said(&on), ["said:Hey!", "said: It's bright."]);
}
