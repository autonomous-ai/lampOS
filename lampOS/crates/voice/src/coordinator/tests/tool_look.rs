//! A skill tool's look (#941): the voice takes the full look for the turn
//! itself, asked in the call's answer, with no spoken phrase. Fixture eyes:
//! a datagram socket standing for the eyes' permit socket, and a still
//! written to the full look's file as the eyes write it.
use super::*;
use std::os::unix::net::UnixDatagram;

/// A still as the eyes write it (`lamp_eyes::full_look::tagged`).
fn still_of(id: u64) -> Vec<u8> {
    let text = format!("lamp-look {id}");
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xfe, 0, text.len() as u8 + 2];
    jpeg.extend_from_slice(text.as_bytes());
    jpeg.extend_from_slice(&[0xff, 0xdb, 0, 2, 0xff, 0xd9]);
    jpeg
}

struct Eyes {
    directory: std::path::PathBuf,
    socket: UnixDatagram,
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
        let permit = directory.join("permit.sock");
        let socket = UnixDatagram::bind(&permit).unwrap();
        socket.set_nonblocking(true).unwrap();
        Self {
            link: crate::body_link::EyesLink::to(permit).unwrap(),
            socket,
            still: directory.join("full-look.jpg"),
            directory,
        }
    }

    /// Every ask the eyes were sent, by id.
    fn asks(&self) -> Vec<u64> {
        let mut got = [0u8; 64];
        let mut asks = Vec::new();
        while let Ok(length) = self.socket.recv(&mut got) {
            let ask: Value = serde_json::from_slice(&got[..length]).unwrap();
            asks.push(ask["look_full"].as_u64().unwrap());
        }
        asks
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
/// call, so a round 1 that takes 16 s (a resend after a lost link) still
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

/// The Reviewer-lead's P2 on #9684: a look parked, gone on in a gap, and
/// parked again by the next wordless line keeps its first park's time, so
/// all its waits together stay within [`crate::sight::PARKED_LOOK_WAITS`]
/// however the lines come; another look parked counts from its own park.
/// [`park_look`] records the first park itself (the Reviewer-lead's P3 on
/// #9684: a test that bites when that record is lost).
#[test]
fn a_look_parked_again_keeps_its_first_wait() {
    let second = 1_000_000_u64;
    let waits = crate::sight::PARKED_LOOK_WAITS.as_micros() as u64;
    let mut first = None;
    // Turn 5, a wordless line, parks turn 4's look at 0; it is over at
    // 5 s, and the look goes on.
    let mut parked = park_look(&mut first, 4, 5, 0);
    assert_eq!(parked.since_us, 0);
    assert_eq!(parked.step(None, 5 * second), Parked::GoesOn);
    // Turn 6 begins at 6 s, before the look turn: parked again, from 0.
    let mut parked = park_look(&mut first, 4, 6, 6 * second);
    assert_eq!(parked.since_us, 0);
    assert_eq!(parked.step(Some((6, false)), 10 * second), Parked::Waits);
    assert_eq!(
        parked.step(Some((6, false)), waits + 1),
        Parked::Dropped("the lines that parked it did not end in time")
    );
    // A newer look, turn 9, parked at 20 s counts from there, and is the
    // one kept from then on.
    assert_eq!(
        park_look(&mut first, 9, 10, 20 * second).since_us,
        20 * second
    );
    assert_eq!(
        park_look(&mut first, 9, 11, 25 * second).since_us,
        20 * second
    );
}

/// `LAMP_LOOK_OUTLASTS_WORDLESS` (lamp-6baf, 7 Dec, the look set in a busy
/// office: 13 of 36 looks said "Let me look." and were dropped by room sound
/// that came to no words). A look parked by a newer line goes on once that
/// line, and any begun after it, ends with nothing played; a line that plays
/// drops it, and so do lines that outlast the wait.
#[test]
fn a_parked_look_goes_on_after_lines_that_play_nothing() {
    let second = 1_000_000_u64;
    // A wordless line (turn 5) over turn 4's look, then a second one: the
    // look waits for both, and goes on once nothing is in hand.
    let mut parked = ParkedLook::new(4, 5, 0);
    assert_eq!(parked.step(Some((5, false)), second), Parked::Waits);
    assert_eq!(parked.step(Some((6, false)), 2 * second), Parked::Waits);
    assert_eq!(parked.step(None, 3 * second), Parked::GoesOn);
    // A line that plays an answer drops it, even once it is over.
    let mut parked = ParkedLook::new(4, 5, 0);
    assert_eq!(
        parked.step(Some((5, true)), second),
        Parked::Dropped("a line begun before it was answered")
    );
    assert_eq!(
        parked.step(None, 2 * second),
        Parked::Dropped("a line begun before it was answered")
    );
    // Lines that outlast the wait drop it.
    let mut parked = ParkedLook::new(4, 5, 0);
    let late = crate::sight::PARKED_LOOK_WAITS.as_micros() as u64 + 1;
    assert_eq!(
        parked.step(Some((5, false)), late),
        Parked::Dropped("the lines that parked it did not end in time")
    );
    // The look's own turn in hand is no other line: it waits.
    let mut parked = ParkedLook::new(4, 5, 0);
    assert_eq!(parked.step(Some((4, true)), second), Parked::Waits);
    assert_eq!(parked.step(None, 2 * second), Parked::GoesOn);
}

/// `LAMP_LOOK_ANSWER_OUTLASTS` (the Reviewer-lead's P3 on #9896): a look's
/// answer turn cut before any of it played parks the look, cut again it
/// parks it again, and once it was first cut more than
/// `sight::LOOK_ANSWER_OUTLASTS_FOR` before, a cut drops it instead. A turn
/// that played, or another turn, is no cut of it; a look's answer turn sent
/// again keeps when it was first cut, a newer look's starts afresh.
#[test]
fn a_look_answer_cut_for_too_long_is_dropped() {
    let second = 1_000_000_u64;
    let limit = crate::sight::LOOK_ANSWER_OUTLASTS_FOR.as_micros() as u64;
    let mut answer = LookAnswer::committed(None, 4, 5);
    // Some of it played, another turn, or none: no cut.
    assert_eq!(answer.cut(Some((5, true)), second), AnswerCut::Not);
    assert_eq!(answer.cut(Some((6, false)), second), AnswerCut::Not);
    assert_eq!(answer.cut(None, second), AnswerCut::Not);
    assert_eq!(
        answer.cut(Some((5, false)), second),
        AnswerCut::Parks { look: 4, answer: 5 }
    );
    // Sent again as turn 7, cut again just within the limit: parked.
    let mut again = LookAnswer::committed(Some(answer), 4, 7);
    assert_eq!(
        again.cut(Some((7, false)), second + limit),
        AnswerCut::Parks { look: 4, answer: 7 }
    );
    // Sent again as turn 9, cut past it: dropped.
    let mut late = LookAnswer::committed(Some(again), 4, 9);
    assert_eq!(
        late.cut(Some((9, false)), second + limit + 1),
        AnswerCut::TooLong { look: 4, answer: 9 }
    );
    // Cut once more within the limit, its lines then run past it: the look
    // is dropped as it would go on, not only at a cut.
    let mut again = LookAnswer::committed(Some(late), 4, 12);
    assert_eq!(
        again.cut(Some((12, false)), second),
        AnswerCut::Parks {
            look: 4,
            answer: 12
        }
    );
    assert_eq!(parked_goes_on(4, false, Some(again), second + limit), None);
    assert_eq!(
        parked_goes_on(4, false, Some(again), second + limit + 1),
        Some(ANSWER_CUT_TOO_LONG)
    );
    // A newer look's answer starts its own count.
    let mut newer = LookAnswer::committed(Some(late), 10, 11);
    assert_eq!(
        newer.cut(Some((11, false)), 10 * limit),
        AnswerCut::Parks {
            look: 10,
            answer: 11
        }
    );
}

/// `LAMP_LOOK_ANSWER_OUTLASTS` is in effect only with
/// `LAMP_LOOK_OUTLASTS_WORDLESS` and a full look, whose still goes again
/// with the look's turn (the re-review's P3 on #9896).
#[test]
fn a_cut_answer_s_look_is_parked_only_with_a_full_look() {
    assert!(answer_outlasts(true, true, true));
    assert!(!answer_outlasts(true, true, false), "no full look");
    assert!(!answer_outlasts(true, false, true));
    assert!(!answer_outlasts(false, true, true));
}

/// `LAMP_LOOK_ANSWER_OUTLASTS` (the Reviewer-lead's P3s on #9896): a cut
/// answer's look is parked by the line that cut it, unless a newer look is
/// wanted or parked (overtaken) or it was first cut too long ago, each
/// dropped and said; and a parked look about to go on is dropped too when
/// its answer was first cut too long ago, checked as it goes on and not
/// only at a cut (first cut at 0 s, cut again at 29.9 s, lines on to 45 s),
/// or when a newer look is wanted.
#[test]
fn a_cut_answer_s_look_is_parked_unless_overtaken_or_cut_too_long_ago() {
    let second = 1_000_000_u64;
    let limit = crate::sight::LOOK_ANSWER_OUTLASTS_FOR.as_micros() as u64;
    let parks = AnswerCut::Parks { look: 4, answer: 5 };
    // Parked by the line, turn 6.
    let mut trace = SessionState::default();
    let mut parked = None;
    park_cut_answer(parks, 6, &mut parked, None, &mut trace, second).unwrap();
    assert_eq!(parked, Some(ParkedLook::new(4, 6, second)));
    assert_eq!(trace.len(), 1);
    assert_eq!(trace[0]["kind"], "look_answer_parked");
    assert_eq!(trace[0]["answer"], 5);
    // A newer look wanted, or one parked: overtaken, dropped and said.
    for (wanted, older) in [
        (Some((8, second)), None),
        (None, Some(ParkedLook::new(7, 6, second))),
    ] {
        let mut trace = SessionState::default();
        let mut parked = older;
        park_cut_answer(parks, 9, &mut parked, wanted, &mut trace, second).unwrap();
        assert_eq!(parked, older, "the newer one stays");
        assert_eq!(trace.len(), 1);
        assert_eq!(trace[0]["kind"], "look_dropped");
        assert_eq!(trace[0]["turn"], 4);
        assert_eq!(trace[0]["by"], "answer");
        assert_eq!(trace[0]["why"], ANSWER_CUT_OVERTAKEN);
    }
    // First cut too long ago: dropped and said, nothing parked.
    let mut trace = SessionState::default();
    let mut parked = None;
    park_cut_answer(
        AnswerCut::TooLong { look: 4, answer: 5 },
        6,
        &mut parked,
        None,
        &mut trace,
        second,
    )
    .unwrap();
    assert_eq!(parked, None);
    assert_eq!(trace[0]["kind"], "look_dropped");
    assert_eq!(trace[0]["why"], ANSWER_CUT_TOO_LONG);
    // Going on: its answer first cut at 1 s, cut again just within the
    // limit; its lines over past it, the look is dropped, not sent.
    let mut answer = LookAnswer::committed(None, 4, 5);
    answer.cut(Some((5, false)), second);
    let mut answer = LookAnswer::committed(Some(answer), 4, 7);
    assert!(matches!(
        answer.cut(Some((7, false)), second + limit - 100_000),
        AnswerCut::Parks { .. }
    ));
    assert_eq!(parked_goes_on(4, false, Some(answer), second + limit), None);
    assert_eq!(
        parked_goes_on(4, false, Some(answer), second + limit + 1),
        Some(ANSWER_CUT_TOO_LONG)
    );
    // Another look's answer, or none: only a newer look wanted drops it.
    assert_eq!(parked_goes_on(8, false, Some(answer), 10 * limit), None);
    assert_eq!(parked_goes_on(8, false, None, 10 * limit), None);
    assert_eq!(
        parked_goes_on(8, true, None, second),
        Some(PARKED_LOOK_OVERTAKEN)
    );
}

/// The Reviewer-lead's P2 on #9684: a push on the body (#2904) drops the
/// search's held look whether it is wanted now or parked by a newer line,
/// since a parked one would be wanted again once that line ends; a look
/// that is not the held one stays.
#[test]
fn a_push_drops_the_held_look_wanted_or_parked() {
    let parked = |turn| Some(ParkedLook::new(turn, turn + 1, 0));
    // Wanted, the held one: dropped.
    assert_eq!(pushed_looks(Some(4), Some((4, 0)), None), (true, false));
    // Parked, the held one: dropped too.
    assert_eq!(pushed_looks(Some(4), None, parked(4)), (false, true));
    // A newer look wanted and the held one parked: only the parked one.
    assert_eq!(
        pushed_looks(Some(4), Some((6, 0)), parked(4)),
        (false, true)
    );
    // Not the held look, or none held: nothing.
    assert_eq!(
        pushed_looks(Some(3), Some((4, 0)), parked(4)),
        (false, false)
    );
    assert_eq!(pushed_looks(None, Some((4, 0)), parked(4)), (false, false));
}
