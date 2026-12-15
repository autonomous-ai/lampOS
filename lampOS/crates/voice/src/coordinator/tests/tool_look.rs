//! A skill tool's look (#941): the voice takes the full look for the turn
//! itself, asked in the call's answer, with no spoken phrase. Fixture eyes:
//! an eyes link that notes each look it is asked for (its keeper takes the
//! still from `camera/image` on a lamp, #10152), and a still written to the
//! still's file as the keeper writes it.
use super::*;

/// A still as its keeper writes it (`look_topic::tagged`).
fn still_of(id: u64) -> Vec<u8> {
    let text = format!("lamp-look {id}");
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xfe, 0, text.len() as u8 + 2];
    jpeg.extend_from_slice(text.as_bytes());
    jpeg.extend_from_slice(&[0xff, 0xdb, 0, 2, 0xff, 0xd9]);
    jpeg
}

struct Eyes {
    directory: std::path::PathBuf,
    asked: crate::body_link::AskedLog,
    link: crate::body_link::EyesLink,
    still: std::path::PathBuf,
}

impl Eyes {
    fn new(name: &str) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "lamp-voice-tool-look-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let asked = crate::body_link::AskedLog::default();
        Self {
            link: crate::body_link::EyesLink::on(
                lamp_bus::Bus::new(directory.join("bus")).unwrap(),
            )
            .asking(asked.clone()),
            asked,
            still: directory.join("full-look.jpg"),
            directory,
        }
    }

    /// Every look asked since the last call, by id.
    fn asks(&self) -> Vec<u64> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

impl Drop for Eyes {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn a_tool_s_look_asks_the_eyes_once_with_no_phrase_and_its_still_goes_with_the_look() {
    let mut eyes = Eyes::new("still");
    let mut look = crate::sight::Look::new(Some(eyes.still.clone()));
    let mut wanted = None;
    let mut opening = None;
    let mut trace = SessionState::default();
    let turn = 4;
    // The skill's answer reached the model: the look is the turn's, and the
    // eyes are asked, with nothing said yet.
    record_tool_look(look.full(), turn, Some(turn), None, &mut wanted, &mut trace).unwrap();
    let (of, asked_us) = wanted.unwrap();
    assert_eq!(of, turn);
    ask_for_still(&mut look, Some(&mut eyes.link), turn, 1, &mut trace).unwrap();
    // The model then says it will look, as it is told to: nothing more is
    // asked, and the look's wait still counts from the tool.
    record_look_intent(
        true,
        Some(turn),
        "Let me take a look.",
        None,
        None,
        &mut opening,
        &mut wanted,
        &mut trace,
    )
    .unwrap();
    record_tool_look(look.full(), turn, Some(turn), None, &mut wanted, &mut trace).unwrap();
    assert_eq!(wanted, Some((turn, asked_us)));
    ask_for_still(&mut look, Some(&mut eyes.link), turn, 2, &mut trace).unwrap();
    let asks = eyes.asks();
    assert_eq!(asks.len(), 1, "{asks:?}");
    assert!(!look.due(Duration::from_millis(500)));
    // The eyes write its still: the look goes with it and the note.
    std::fs::write(&eyes.still, still_of(asks[0])).unwrap();
    assert!(look.due(Duration::from_millis(500)));
    assert_eq!(look.turn(), (crate::speak_up::LOOK_FULL_NOTE, true));
}

#[test]
fn a_tool_s_look_with_no_still_tells_the_model_it_could_not_see() {
    let mut eyes = Eyes::new("none");
    let mut look = crate::sight::Look::new(Some(eyes.still.clone()));
    let mut wanted = None;
    let mut trace = SessionState::default();
    record_tool_look(look.full(), 6, Some(6), None, &mut wanted, &mut trace).unwrap();
    ask_for_still(&mut look, Some(&mut eyes.link), 6, 1, &mut trace).unwrap();
    assert_eq!(eyes.asks().len(), 1);
    assert!(!look.due(crate::sight::STILL_WAIT - Duration::from_millis(1)));
    assert!(look.due(crate::sight::STILL_WAIT));
    let (note, with_picture) = look.turn();
    assert!(!with_picture);
    assert!(note.contains("could not see"), "{note}");
    assert!(note.contains("never guess"), "{note}");
}

#[test]
fn a_tool_s_look_is_taken_only_with_a_full_look_and_only_for_the_turn_in_hand() {
    let mut trace = SessionState::default();
    let mut wanted = None;
    // `LAMP_LOOK_FULL` off: the model's phrase is the look, as before.
    record_tool_look(false, 3, Some(3), None, &mut wanted, &mut trace).unwrap();
    assert_eq!(trace.len(), 0);
    // A turn already over, or a reminder's: dropped, and each says so
    // (the first builder's 23:16 P3 on #1146).
    record_tool_look(true, 3, Some(4), None, &mut wanted, &mut trace).unwrap();
    record_tool_look(true, 3, None, None, &mut wanted, &mut trace).unwrap();
    record_tool_look(true, 3, Some(3), Some(3), &mut wanted, &mut trace).unwrap();
    assert!(wanted.is_none());
    assert_eq!(trace.len(), 3);
    record_tool_look(true, 3, Some(3), Some(2), &mut wanted, &mut trace).unwrap();
    assert_eq!(wanted.map(|(turn, _)| turn), Some(3));
    assert_eq!(trace.len(), 4);
}

/// #9612's re-review (P1): a look call in a turn whose model called a
/// linked service first stands. "What's on my calendar, and what's this I'm
/// holding?" calls `service_read`, then `take_a_look`; the second route
/// reports the service call before the round's look call, and the look is
/// still the turn's. Dropping it left "Let me look." with nothing after.
#[test]
fn a_tool_s_look_after_the_turn_called_a_linked_service_stands() {
    let mut trace = SessionState::default();
    let mut wanted = None;
    let mut service_turn = None;
    service_called(&mut service_turn, &mut wanted, None, 7, &mut trace).unwrap();
    assert_eq!(service_turn, Some(7));
    assert!(record_tool_look(true, 7, Some(7), None, &mut wanted, &mut trace).unwrap());
    assert_eq!(wanted.map(|(turn, _)| turn), Some(7));
    assert_eq!(trace.last().unwrap()["kind"], "look_asked");
}

/// `LAMP_LOOK_SAYS_AT_ONCE` (the independent review's P3s): the second route
/// says "Let me look." as the forced round 1 is asked, and the look its
/// words ask is the one the round's call asks after it: one look, no tool's
/// look beside it ([`renew_words_look`]); its wait to begin counts from the
/// call, so a round 1 that takes 16 s still
/// looks, where counted from the phrase it was dropped and the phrase was
/// left with nothing after it; and its still, asked 16 s before, is asked
/// again so the look finds it fresh (the second review's P3). A call 2 s
/// after the phrase keeps the still the phrase asked: asked once.
#[test]
fn a_look_said_at_once_is_one_look_whose_wait_counts_from_its_call() {
    let mut eyes = Eyes::new("at-once");
    let mut look = crate::sight::Look::new(Some(eyes.still.clone()));
    let (mut wanted, mut opening) = (None, None);
    let mut trace = SessionState::default();
    let turn = 14;
    record_look_intent(
        true,
        Some(turn),
        "Let me look.",
        None,
        None,
        &mut opening,
        &mut wanted,
        &mut trace,
    )
    .unwrap();
    let (_, phrase_us) = wanted.expect("its words ask the look");
    ask_for_still(&mut look, Some(&mut eyes.link), turn, phrase_us, &mut trace).unwrap();
    let call_us = phrase_us + 16_000_000;
    assert!(renew_words_look(&mut wanted, &mut look, turn, call_us));
    assert!(
        !record_tool_look(look.full(), turn, Some(turn), None, &mut wanted, &mut trace).unwrap(),
        "no tool's look beside it"
    );
    assert_eq!(wanted, Some((turn, call_us)));
    ask_for_still(&mut look, Some(&mut eyes.link), turn, call_us, &mut trace).unwrap();
    let asks = eyes.asks();
    assert_eq!(asks.len(), 2, "its still is asked again: {asks:?}");
    assert_eq!(
        look.asked_for(turn),
        Some(asks[1]),
        "the fresh one is the look's"
    );
    let within = crate::sight::LOOK_BEGINS_WITHIN.as_micros() as u64;
    let ends = call_us + 300_000;
    assert!(
        ends - phrase_us > within,
        "counted from the phrase, dropped"
    );
    assert!(ends - call_us <= within, "counted from its call, it goes");
    assert!(
        !renew_words_look(&mut wanted, &mut look, turn + 1, ends),
        "another turn's ask renews nothing"
    );
    assert_eq!(wanted, Some((turn, call_us)));
    // A call 2 s after the phrase: the still the phrase asked goes with it.
    let turn = 15;
    record_look_intent(
        true,
        Some(turn),
        "Let me look.",
        None,
        None,
        &mut opening,
        &mut wanted,
        &mut trace,
    )
    .unwrap();
    let (_, phrase_us) = wanted.unwrap();
    ask_for_still(&mut look, Some(&mut eyes.link), turn, phrase_us, &mut trace).unwrap();
    assert!(renew_words_look(
        &mut wanted,
        &mut look,
        turn,
        phrase_us + 2_000_000
    ));
    ask_for_still(&mut look, Some(&mut eyes.link), turn, phrase_us, &mut trace).unwrap();
    assert_eq!(eyes.asks().len(), 1, "asked once");
}

/// `LAMP_LOOK_SAYS_AT_ONCE` (the independent review's P3): the turn whose
/// round 1 was refused after the phrase, told taken back, takes no look: the
/// look its words asked is dropped and says so, so no still is sent. A look
/// its call asked (`look_held`) stands, and so does another turn's.
#[test]
fn a_look_taken_back_takes_no_still() {
    let (mut wanted, mut opening) = (None, None);
    let mut trace = SessionState::default();
    let said = |turn, opening: &mut _, wanted: &mut _, trace: &mut _| {
        record_look_intent(
            true,
            Some(turn),
            "Let me look.",
            None,
            None,
            opening,
            wanted,
            trace,
        )
        .unwrap();
    };
    said(14, &mut opening, &mut wanted, &mut trace);
    taken_back_look(&mut wanted, None, 14, &mut trace).unwrap();
    assert!(wanted.is_none());
    let row = trace.last().unwrap();
    assert_eq!(row["kind"], "look_dropped");
    assert_eq!(row["by"], "words");
    assert_eq!(
        row["why"],
        "its round was refused before its look was asked"
    );
    said(15, &mut opening, &mut wanted, &mut trace);
    taken_back_look(&mut wanted, Some((15, 1, true)), 15, &mut trace).unwrap();
    assert_eq!(
        wanted.map(|(turn, _)| turn),
        Some(15),
        "a call's look stands"
    );
    taken_back_look(&mut wanted, None, 16, &mut trace).unwrap();
    assert_eq!(
        wanted.map(|(turn, _)| turn),
        Some(15),
        "another turn's stands"
    );
}
