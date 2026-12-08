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
