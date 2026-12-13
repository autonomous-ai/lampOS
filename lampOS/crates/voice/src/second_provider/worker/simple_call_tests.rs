//! `LAMP_SIMPLE_CALL`, the product owner on 27 Nov 2026: "we just start with
//! a simple 'hey lamp' + 20s renewing. then we'll slowly add one thing at a
//! time and always make sure the quality is good.", and then "keep it
//! strictly 'Hey Lamp'. reason: false positive. someone may say Lamp or a
//! word similar to it."
//!
//! With the switch a call is only a line whose words open with "Hey Lamp"
//! (or a tap), and a hearing of the name alone never is, at any score. A line
//! begun within 20 s of the end of the lamp's last words is answered whatever
//! the camera, the room, the voices or its length, and every answer renews
//! the window. Any other line is held. Without the switch, as before: on
//! lamp-dbda (stable 16443) 21 lines were answered as "someone is turned to
//! the lamp" between 15:02 and 15:42 that day, with no "Hey Lamp".
use super::*;
use lamp_msgs::SpeakingState::{No, Yes};

const S: u64 = 1_000_000;

/// A heeding as the product's second route judges (`LAMP_SPOKEN_TO`,
/// `LAMP_SAID_TO_ME`), with the switch or without it; the lamp's last words
/// ended `ended_ago_s` before now, or it never spoke.
fn heeding(simple: bool, ended_ago_s: Option<u64>) -> Heeding {
    let mut heeding = Heeding::new(true, false, None, None);
    heeding.as_the_only_voice(false, true, false);
    heeding.hearing_only_said_to_me();
    if simple {
        heeding.taking_simple_calls();
    }
    heeding.said_until_us = ended_ago_s.map(|ago| monotonic_us().saturating_sub(ago * S));
    heeding
}

/// The eyes seeing one face turned to the lamp, facing and looking at it,
/// its mouth read as `speaking` in five looks through the line.
fn one_face(heeding: &mut Heeding, speaking: lamp_msgs::SpeakingState) {
    use lamp_msgs::{Face, Faces, Speaking};
    let eyes = Arc::new(crate::speaking_faces::SpeakingFaces::default());
    let now = Instant::now();
    for look in 0..5u64 {
        let faces = Faces {
            faces: vec![Face {
                pitch: Some(0.05),
                looking: Some(true),
                id: "f1".into(),
                xmin: 0.4,
                ymin: 0.3,
                xmax: 0.5,
                ymax: 0.45,
                confidence: 1.0,
                yaw: Some(0.1),
                facing: Some(true),
                speaking: Some(Speaking {
                    state: speaking,
                    score: 0.0,
                    from: None,
                }),
                follows: None,
            }],
        };
        eyes.look(
            now + Duration::from_millis(200 + look * 400),
            Some((("b", look + 1), &faces)),
        );
    }
    heeding.seeing_speaking_faces(eyes, None);
}

/// The signs of a line: a face turned to the lamp or none, in `room`, with
/// lamp-name's hearings of the name.
fn signs(turned: Option<bool>, room: crate::room_told::Room, names: Vec<(u64, f32)>) -> Signs {
    Signs {
        room,
        going_on: false,
        lamp_asked: false,
        turned,
        names,
        near: false,
        continues_from: None,
        soft_lead_us: 0,
    }
}

/// The signs of a line lamp-name heard the name at, 100 ms into it: its
/// call, whatever its words.
fn call_at(began_us: u64) -> Signs {
    signs(
        None,
        crate::room_told::Room::Unknown,
        vec![(began_us + 100_000, 0.99)],
    )
}

/// The verdict on `heard`, said from `began_us` for 2.2 s (`None`: let out).
fn judged(
    heeding: &mut Heeding,
    request: u64,
    began_us: u64,
    heard: &str,
    signs: Signs,
) -> Option<&'static str> {
    let verdict = heeding.heed_signs(request, (began_us, began_us + 2_200_000), heard, signs);
    *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    verdict
}

/// Out of a conversation, one person facing the lamp, seen speaking a
/// question with no "Hey Lamp": answered without the switch (the facing
/// door), held with it.
#[test]
fn simple_call_holds_a_facing_question_out_of_the_window() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let facing = |simple: bool| {
        let mut heeding = heeding(simple, None);
        one_face(&mut heeding, Yes);
        let now = monotonic_us();
        let signs = signs(Some(true), Room::Unknown, vec![]);
        judged(&mut heeding, 9, now, "What time is it?", signs)
    };
    assert_eq!(facing(false), None, "off: let in by the face");
    assert_eq!(
        facing(true),
        Some(crate::second_provider::SIMPLE_HELD),
        "on: a face is no call"
    );
}

/// The call is lamp-name's own wake for the line (the product owner, 27
/// Nov 2026, rejecting a call read from the transcript): a hearing of the
/// name for the line's own sound, begun within its start
/// (`HEY_AT_THE_START_US`), whatever the words, at the detector's own
/// decision with no score bar of the rule's. "Hey, Lynn." heard at its start
/// calls, at 0.98 and at 0.7; "Hey Lamp, what time is it?" with no hearing is
/// held; a hearing 3 s into the line, past the start, is held; a line with
/// neither a hearing nor a window is held.
#[test]
fn simple_call_the_detectors_start_hearing_is_the_call() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let call = |heard: &str, hearing: Option<(u64, f32)>| {
        let mut heeding = heeding(true, None);
        let now = monotonic_us();
        let names = hearing
            .map(|(into_us, score)| vec![(now + into_us, score)])
            .unwrap_or_default();
        judged(
            &mut heeding,
            9,
            now,
            heard,
            signs(None, Room::Unknown, names),
        )
    };
    let held = Some(crate::second_provider::SIMPLE_HELD);
    assert_eq!(
        call("Hey, Lynn.", Some((100_000, 0.98))),
        None,
        "a start hearing"
    );
    assert_eq!(
        call("Hey, Lynn.", Some((100_000, 0.7))),
        None,
        "no bar of the rule's"
    );
    assert_eq!(
        call("Hey Lamp, what time is it?", None),
        held,
        "words, no hearing"
    );
    assert_eq!(
        call("Hey, Lynn.", Some((3_000_000, 0.98))),
        held,
        "a late hearing"
    );
    assert_eq!(
        call("What time is it?", None),
        held,
        "no hearing, no window"
    );
}

/// In the window, 5 s after the lamp's words: every line is answered, with
/// no face, a face read silent, in a busy room, and a word or two ("Yes.",
/// "Sixty four."). Without the switch a short line a face was read silent
/// through is held.
#[test]
fn simple_call_answers_every_line_in_the_window() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let line = |simple: bool, heard: &str, silent_face: bool, room: Room| {
        let mut heeding = heeding(simple, Some(5));
        if silent_face {
            one_face(&mut heeding, No);
        }
        let turned = silent_face.then_some(true);
        let now = monotonic_us();
        judged(&mut heeding, 9, now, heard, signs(turned, room, vec![]))
    };
    for (heard, silent_face, room) in [
        ("And what about tomorrow?", false, Room::Unknown),
        ("Yes.", false, Room::Unknown),
        ("Sixty four.", false, Room::Quiet),
        ("Yes.", true, Room::Quiet),
        ("Can you make it shorter", true, Room::Busy),
        ("Sixty four.", false, Room::Busy),
    ] {
        assert_eq!(
            line(true, heard, silent_face, room),
            None,
            "{heard}, silent face {silent_face}, {room:?}"
        );
    }
    assert!(
        line(false, "Yes.", true, Room::Quiet).is_some(),
        "off: a short line the face was read silent through is held"
    );
}

/// 25 s after the lamp's last words, no "Hey Lamp": held, face or none.
#[test]
fn simple_call_holds_a_line_past_the_window() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut heeding = heeding(true, Some(25));
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "And what about tomorrow?",
            signs(None, Room::Unknown, vec![])
        ),
        Some(crate::second_provider::SIMPLE_HELD)
    );
}

/// Every answer renews the window: a follow-up 15 s after the lamp's words,
/// its answer, then a follow-up 15 s after that answer (35 s after the
/// first words) are answered; a line 30 s after the last answer is held.
#[test]
fn simple_call_renews_the_window_with_every_answer() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut heeding = heeding(true, Some(15));
    let now = monotonic_us();
    let none = || signs(None, Room::Unknown, vec![]);
    assert_eq!(judged(&mut heeding, 9, now, "And tomorrow?", none()), None);
    // Its answer's words end 5 s from now.
    heeding.lamp_did(crate::second_provider::Did::Said(9, now + 5 * S));
    assert_eq!(
        judged(&mut heeding, 10, now + 20 * S, "And the day after?", none()),
        None
    );
    assert_eq!(
        judged(&mut heeding, 11, now + 50 * S, "And the day after?", none()),
        Some(crate::second_provider::SIMPLE_HELD)
    );
}

/// The lamp's own news opens the window as an answer does: a reply 10 s
/// after it began, 7 s after its words ended, is answered.
#[test]
fn simple_call_answers_a_reply_to_the_lamps_news() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut heeding = heeding(true, None);
    let now = monotonic_us();
    heeding.lamp_did(crate::second_provider::Did::Spoke(now));
    heeding.lamp_did(crate::second_provider::Did::Said(7, now + 3 * S));
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now + 10 * S,
            "Okay, thanks. Remind me later.",
            signs(None, Room::Unknown, vec![])
        ),
        None
    );
}

/// A bare "Hey Lamp." is a call, and its next line within 20 s is answered:
/// after the lamp's "Yes?", and as the line going on from the call before
/// the lamp said anything (`continues_from`).
#[test]
fn simple_call_answers_the_line_after_a_bare_hey_lamp() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let none = || signs(None, Room::Unknown, vec![]);
    // After the lamp's "Yes?".
    let mut heeding = heeding(true, None);
    let now = monotonic_us();
    assert_eq!(
        judged(&mut heeding, 9, now, "Hey Lamp.", call_at(now)),
        None
    );
    heeding.lamp_did(crate::second_provider::Did::Said(9, now + 3 * S));
    assert_eq!(
        judged(&mut heeding, 10, now + 5 * S, "What time is it?", none()),
        None
    );
    // Going on from the call, the lamp still waiting for it.
    let mut heeding = self::heeding(true, None);
    let now = monotonic_us();
    assert_eq!(
        judged(&mut heeding, 9, now, "Hey Lamp.", call_at(now)),
        None
    );
    let goes_on = Signs {
        continues_from: Some(9),
        ..none()
    };
    assert_eq!(
        judged(&mut heeding, 10, now + 2 * S, "What time is it?", goes_on),
        None
    );
}

/// The audit's #6: a face turned to the lamp opens no call. A facing
/// question is held, and a line 5 s after it, with the lamp silent, is held
/// too: no 15 s call was opened by the face.
#[test]
fn simple_call_a_face_opens_no_call() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut heeding = heeding(true, None);
    one_face(&mut heeding, Yes);
    let now = monotonic_us();
    let held = Some(crate::second_provider::SIMPLE_HELD);
    let facing = || signs(Some(true), Room::Quiet, vec![]);
    assert_eq!(
        judged(&mut heeding, 9, now, "What time is it?", facing()),
        held
    );
    assert_eq!(
        judged(&mut heeding, 10, now + 5 * S, "And the weather?", facing()),
        held
    );
}

/// The call's 15 s (`CALL_CARRIES_FOR`, kept): a line 5 s after "Hey Lamp,
/// …", the lamp still silent, is the call's; one 16 s after it is held.
#[test]
fn simple_call_carries_the_call_for_15_s() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let none = || signs(None, Room::Unknown, vec![]);
    let mut heeding = heeding(true, None);
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "Hey Lamp, what's the weather",
            call_at(now)
        ),
        None
    );
    assert_eq!(
        judged(&mut heeding, 10, now + 5 * S, "in Hanoi tomorrow?", none()),
        None
    );
    let mut heeding = self::heeding(true, None);
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "Hey Lamp, what's the weather",
            call_at(now)
        ),
        None
    );
    assert_eq!(
        judged(&mut heeding, 10, now + 16 * S, "And in Hanoi?", none()),
        Some(crate::second_provider::SIMPLE_HELD)
    );
}

/// A turn a computer opened is a call, as a tap is (the Reviewer-lead's
/// P2 1 on #8892: an explicit call the Harness team relies on,
/// `docs/control.md`; the coordinator opens it only within 8 s of
/// `turn.start`). A line in it with no "Hey Lamp" is answered; so is one
/// just after a head tap.
#[test]
fn simple_call_a_computers_turn_and_a_tap_are_calls() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut heeding = heeding(true, None);
    heeding.attention.turn_opened(9);
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "What time is it?",
            signs(None, Room::Unknown, vec![])
        ),
        None
    );
    let mut heeding = self::heeding(true, None);
    let now = monotonic_us();
    // A tap counts for a line it came just before (`TAPPED_BEFORE_US`).
    heeding.attention.head_tapped(now.saturating_sub(100_000));
    assert_eq!(
        judged(
            &mut heeding,
            10,
            now,
            "What time is it?",
            signs(None, Room::Unknown, vec![])
        ),
        None
    );
}

/// #9641: the product's second route takes the head's taps from the bus
/// (`--head-touch`, [`Heeding::hearing_taps`]), as the Live worker does: a
/// line begun 1 s after a tap is let in; one begun 3 s after it is held.
/// A tap during a line's sound calls that line; one after its end does
/// not, and is kept for the line after it.
#[test]
fn simple_call_a_head_tap_from_the_bus_calls_the_line_after_it() {
    use lamp_msgs::{TouchEvent, TouchGesture, TouchIntent};
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let root = std::path::PathBuf::from(format!("/tmp/lvb-second-taps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let bus = lamp_bus::Bus::new(&root).unwrap();
    // Both take the same tap: each reads the bus on its own.
    let mut soon = heeding(true, None);
    soon.hearing_taps(&root);
    let mut late = heeding(true, None);
    late.hearing_taps(&root);
    let mut during = heeding(true, None);
    during.hearing_taps(&root);
    let mut after = heeding(true, None);
    after.hearing_taps(&root);
    let mut says = bus
        .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
        .unwrap();
    let (_, touches) =
        crate::hand_controls::test_head_touch("boot", lamp_ipc::monotonic_us() - 400_000);
    let mut tap = touches[0].clone();
    tap.gesture = TouchGesture::Tap;
    (tap.when_speaking, tap.when_quiet) = (TouchIntent::Attend, TouchIntent::Attend);
    tap.when_asleep = Some(TouchIntent::Wake);
    tap.released_us = Some(tap.began_us + 200_000);
    tap.observed_us = tap.began_us + 350_000;
    tap.stamp.at_us = tap.observed_us;
    tap.stamp.sequence += 1;
    (tap.active_mask, tap.active_names) = (0, Vec::new());
    tap.check().unwrap();
    says.publish_json(1, &tap).unwrap();
    let released = tap.released_us.unwrap();
    let taken = |heeding: &Heeding| {
        heeding
            .taps
            .as_ref()
            .is_some_and(|taps| taps.lock().unwrap().contains(&released))
    };
    let since = Instant::now();
    while ![&soon, &late, &during, &after].into_iter().all(taken) {
        assert!(
            since.elapsed() < Duration::from_secs(1),
            "the tap was not taken"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let line = |heeding: &mut Heeding, request: u64, began: u64| {
        judged(
            heeding,
            request,
            began,
            "What time is it?",
            signs(None, Room::Unknown, vec![]),
        )
    };
    let held = Some(crate::second_provider::SIMPLE_HELD);
    assert_eq!(line(&mut soon, 10, released + S), None);
    assert_eq!(line(&mut late, 10, released + 3 * S), held);
    // Said from 1 s before the tap for 2.2 s: the tap is in its sound.
    assert_eq!(line(&mut during, 10, released - S), None);
    // Ended 0.8 s before the tap: not this line's, but the next one's.
    assert_eq!(line(&mut after, 10, released - 3 * S), held);
    assert_eq!(line(&mut after, 11, released + S), None);
    std::fs::remove_dir_all(root).unwrap();
}

/// #9641 (the lead): a short press of the primary button is a tap. A line
/// begun 1 s after it is let in with no "Hey Lamp"; one begun 3 s after it
/// is held; a line 1 s after a 2.5 s hold (the mute) is held too.
#[test]
fn simple_call_a_button_press_from_the_bus_calls_the_line_after_it() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use lamp_msgs::TouchEvent;
    let root = std::path::PathBuf::from(format!("/tmp/lvb-second-button-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let bus = lamp_bus::Bus::new(&root).unwrap();
    let mut soon = heeding(true, None);
    soon.hearing_taps(&root);
    let mut late = heeding(true, None);
    late.hearing_taps(&root);
    let mut says = bus
        .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
        .unwrap();
    let now = lamp_ipc::monotonic_us();
    let press = crate::bus_out::test_button_press(now - 300_000, 150_000, 1);
    says.publish_json(1, &press).unwrap();
    let released = press.released_us.unwrap();
    let taken = |heeding: &Heeding| {
        heeding
            .taps
            .as_ref()
            .is_some_and(|taps| taps.lock().unwrap().contains(&released))
    };
    let since = Instant::now();
    while ![&soon, &late].into_iter().all(taken) {
        assert!(
            since.elapsed() < Duration::from_secs(1),
            "the press was not taken"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let line = |heeding: &mut Heeding, request: u64, began: u64| {
        judged(
            heeding,
            request,
            began,
            "What time is it?",
            signs(None, Room::Unknown, vec![]),
        )
    };
    let held = Some(crate::second_provider::SIMPLE_HELD);
    assert_eq!(line(&mut soon, 10, released + S), None);
    assert_eq!(line(&mut late, 10, released + 3 * S), held);
    // A hold, on a bus of its own (so the press above is not read): never
    // taken, and the line after it is held.
    let hold_root = root.join("hold");
    std::fs::create_dir_all(&hold_root).unwrap();
    let mut after_hold = heeding(true, None);
    after_hold.hearing_taps(&hold_root);
    let mut says = lamp_bus::Bus::new(&hold_root)
        .unwrap()
        .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
        .unwrap();
    let now = lamp_ipc::monotonic_us();
    let hold = crate::bus_out::test_button_press(now - 2_600_000, 2_500_000, 2);
    says.publish_json(1, &hold).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let hold_released = hold.released_us.unwrap();
    assert!(
        after_hold
            .taps
            .as_ref()
            .is_some_and(|taps| taps.lock().unwrap().is_empty())
    );
    assert_eq!(line(&mut after_hold, 10, hold_released + S), held);
    std::fs::remove_dir_all(root).unwrap();
}

/// The audit's #28 and #29: no other window keeps a line past 20 s. Said
/// 30 s after the lamp's words, a "Yes." to its question with every other
/// window's sign on (the thread's, a skill's yes, the caller's renewal:
/// `going_on`, `lamp_asked`) is held.
#[test]
fn simple_call_no_other_window_keeps_a_line_past_20_s() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut heeding = heeding(true, Some(30));
    let now = monotonic_us();
    let every_window = Signs {
        going_on: true,
        lamp_asked: true,
        ..signs(None, Room::Quiet, vec![])
    };
    assert_eq!(
        judged(&mut heeding, 9, now, "Yes.", every_window),
        Some(crate::second_provider::SIMPLE_HELD)
    );
}

/// A stop keeps the window (the product owner, 27 Nov 2026: "any
/// conversation has a 20s window so reminder, proactive, chatting, etc."):
/// it runs from the end of the lamp's last words, where the stop cut its
/// answer or what it said after (its "Okay, I'll stop there."). On Fifth's
/// gate on lamp-52e6, after "Okay, okay, never mind." and the lamp's "Okay,
/// I'll stop there.", "So which one is bigger?" was held. After a
/// stop, a line begun 5 s after the lamp's last words, the cut or its
/// acknowledgment, is answered as the conversation going on; one begun 25 s
/// after is held, and so is one with no words; "Hey Lamp" still calls.
#[test]
fn simple_call_a_stop_keeps_the_window_from_the_lamps_last_words() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::attention::Verdict;
    use crate::room_told::Room;
    let none = || signs(None, Room::Unknown, vec![]);
    // The lamp's last words ended `ended_ago_s` before the stop is told:
    // where the stop cut its answer, or its acknowledgment, said after the
    // cut and ended 9 s after it.
    let stopped = |ended_ago_s: u64, acknowledged: bool| {
        let cut_ago_s = ended_ago_s + if acknowledged { 9 } else { 0 };
        let mut heeding = heeding(true, Some(cut_ago_s));
        if acknowledged {
            let ended_us = monotonic_us().saturating_sub(ended_ago_s * S);
            heeding.lamp_did(crate::second_provider::Did::Said(8, ended_us));
        }
        // Told as the next line begins (its Start's `after_stop`).
        heeding.lamp_did(crate::second_provider::Did::Stopped);
        heeding
    };
    let heard = "So which one is bigger?";
    for acknowledged in [false, true] {
        let mut heeding = stopped(5, acknowledged);
        let now = monotonic_us();
        assert_eq!(
            judged(&mut heeding, 9, now, heard, none()),
            None,
            "5 s after, acknowledged {acknowledged}"
        );
        assert_eq!(
            Heeding::simple_verdict(
                &heeding.attention,
                heeding.said_until_us,
                heeding.called_at,
                now,
                heard
            ),
            Verdict::Play(SIMPLE_GOING_ON),
            "5 s after, acknowledged {acknowledged}"
        );
        let mut heeding = stopped(25, acknowledged);
        let now = monotonic_us();
        assert_eq!(
            judged(&mut heeding, 9, now, heard, none()),
            Some(crate::second_provider::SIMPLE_HELD),
            "25 s after, acknowledged {acknowledged}"
        );
        let mut heeding = stopped(5, acknowledged);
        let now = monotonic_us();
        assert_eq!(
            judged(&mut heeding, 9, now, "", none()),
            Some(crate::second_provider::SIMPLE_NO_WORDS),
            "no words, acknowledged {acknowledged}"
        );
        let mut heeding = stopped(25, acknowledged);
        let now = monotonic_us();
        assert_eq!(
            judged(
                &mut heeding,
                10,
                now,
                "Hey Lamp, and tomorrow?",
                call_at(now)
            ),
            None,
            "a call, acknowledged {acknowledged}"
        );
    }
}

/// A stop ends the lamp's words where it cut them: the rest of an answer
/// sent ahead and never played counts for nothing. The stop is told where
/// the product tells it. A hand's Stop is told as the next line begins
/// (`after_stop`): an answer begun 10 s ago and sent 40 s ahead, stopped by
/// a hand 5 s in; the next line, now, is answered as the conversation going
/// on, and one 25 s later is held. A stop said aloud is told at the stop,
/// before its own line, whose words the route counts from the stop: an
/// answer begun 5 s ago and sent 40 s ahead, stopped aloud now, then "Okay,
/// I'll stop there." for 1.5 s; a line 5 s after it is answered, and one 25 s
/// after it is held. Every held line began before the words sent would have
/// ended.
#[test]
fn simple_call_a_stop_ends_the_lamps_words_where_it_cut_them() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::Did;
    let none = || signs(None, Room::Unknown, vec![]);
    let held = Some(crate::second_provider::SIMPLE_HELD);
    // A hand's Stop, told as the next line begins.
    let mut heeding = heeding(true, None);
    let now = monotonic_us();
    heeding.lamp_did(Did::Said(8, now.saturating_sub(10 * S) + 40 * S));
    heeding.lamp_did(Did::Stopped);
    assert_eq!(
        judged(&mut heeding, 9, now, "So which one is bigger?", none()),
        None,
        "the line after a hand's stop"
    );
    assert_eq!(
        judged(&mut heeding, 10, now + 25 * S, "And the other one?", none()),
        held,
        "25 s after it"
    );
    // A stop said aloud, told at the stop, then its own line's words.
    let mut heeding = self::heeding(true, None);
    let now = monotonic_us();
    heeding.lamp_did(Did::Said(8, now.saturating_sub(5 * S) + 40 * S));
    heeding.lamp_did(Did::Stopped);
    let line_until = now + 1_500_000;
    heeding.lamp_did(Did::Said(9, line_until));
    assert_eq!(
        judged(
            &mut heeding,
            10,
            line_until + 5 * S,
            "So which one is bigger?",
            none()
        ),
        None,
        "5 s after the stop's line"
    );
    assert_eq!(
        judged(
            &mut heeding,
            11,
            line_until + 25 * S,
            "And then we went to the market.",
            none()
        ),
        held,
        "25 s after the stop's line"
    );
}

/// A line begun over the lamp's voice cuts it, as a stop does (the
/// coordinator cuts the answer to take the line), and the lamp's words end
/// there: what was sent ahead and never played counts for nothing. A long
/// answer begun 5 s ago and sent 40 s ahead is cut now by talk-over with no
/// words in it, which is not answered. A line 5 s after the cut is answered
/// as the conversation going on, and a room line 25 s after it is held,
/// though it began before the words sent would have ended.
#[test]
fn simple_call_a_cut_in_ends_the_lamps_words_where_it_cut_them() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::{Did, Heard};
    let none = || signs(None, Room::Unknown, vec![]);
    let mut heeding = heeding(true, None);
    let now = monotonic_us();
    heeding.lamp_did(Did::Said(1, now.saturating_sub(5 * S) + 40 * S));
    // The talk-over begins over the lamp's voice, as the route tells it.
    heeding.hear(
        2,
        Heard::Began {
            over_the_lamps_voice: true,
        },
    );
    assert_eq!(
        judged(&mut heeding, 2, now, "", none()),
        Some(crate::second_provider::SIMPLE_NO_WORDS),
        "the talk-over, no words"
    );
    assert_eq!(
        judged(
            &mut heeding,
            3,
            now + 5 * S,
            "So which one is bigger?",
            none()
        ),
        None,
        "5 s after the cut"
    );
    assert_eq!(
        judged(
            &mut heeding,
            4,
            now + 25 * S,
            "And then we went to the market.",
            none()
        ),
        Some(crate::second_provider::SIMPLE_HELD),
        "25 s after the cut"
    );
}

/// The one rule's verdict on a line kept and never judged as the line in
/// hand (a name waiting for the line after it), judged now and changing
/// nothing (`Heeding::simple_lets_out`). On lamp-dbda (28 Nov 08:18, with
/// lamp-name stopped) "Lamp." with no hearing was answered in a held
/// line's place, and played clips chained in through the window it opened.
/// "Lamp." with no hearing and no window is not let out; with lamp-name's
/// hearing at its start it is, and one 3 s in, past the start, is not;
/// begun within 20 s of the lamp's words it is; a line with no words and no
/// hearing is not. Without the switch: always, as before.
#[test]
fn simple_call_a_kept_line_is_let_out_only_as_the_rule_lets_a_line_out() {
    let _one = crate::provider_worker::tests::one_thread();
    let now = monotonic_us();
    let line = (now, now + 600_000);
    assert!(
        !heeding(true, None).simple_lets_out(1, line, "Lamp."),
        "no hearing, no window"
    );
    let mut heard = heeding(true, None);
    heard.attention.name_heard_scored(now + 100_000, 0.99);
    assert!(
        heard.simple_lets_out(1, (now, now + 3_500_000), "Lamp."),
        "lamp-name's hearing at its start"
    );
    let mut late = heeding(true, None);
    late.attention.name_heard_scored(now + 3_000_000, 0.99);
    assert!(
        !late.simple_lets_out(1, (now, now + 3_500_000), "Lamp."),
        "a hearing past its start"
    );
    assert!(
        heeding(true, Some(5)).simple_lets_out(1, line, "Lamp."),
        "within 20 s of the lamp's words"
    );
    assert!(
        !heeding(true, Some(5)).simple_lets_out(1, line, ""),
        "no words, no hearing"
    );
    assert!(
        heeding(false, None).simple_lets_out(1, line, "Lamp."),
        "off: as before"
    );
}

/// #9697: kept names use the words rule too, without losing admission by
/// a tap, a computer's turn, or a conversation window.
mod kept_words_rule {
    use super::*;
    use crate::second_provider::name_rule::{Bars, Path, Refused};
    use crate::second_provider::name_ruler::Ruler;

    fn kept(words: &str, step: Option<f32>, raw: bool) -> (Heeding, Arc<Ruler>, (u64, u64)) {
        let now = monotonic_us();
        let line = (now, now + 600_000);
        let rule = Arc::new(Ruler::unread(Bars::DEFAULT));
        if let Some(score) = step {
            rule.step(now + 100_000, score);
        }
        rule.words(1, words);
        let mut heeding = heeding(true, None);
        heeding.ruling_by_name_words(Arc::clone(&rule));
        if raw {
            heeding.attention.name_heard_scored(now + 100_000, 0.95);
        }
        (heeding, rule, line)
    }

    fn refused_kept_name(replace_line: bool) {
        let (heeding, rule, line) = kept("OK Lamp.", Some(0.95), true);
        assert_eq!(rule.rule(1, line.0), Some((0.95, Err(Refused::OkLamp))));
        assert!(heeding.attention.simple_called_over(1, line.0, line.1));
        assert!(heeding.said_until_us.is_none());
        assert!(heeding.called_at.is_none());
        if replace_line {
            // The next transcript replaces Ruler's latest-line slot. Its
            // opening must not erase request 1's explicit refusal.
            rule.words(2, "Hey Lamp.");
        }
        // The callback can receive a rendered name rather than the raw
        // transcript: its text must not become new name-rule evidence.
        assert!(
            !heeding.simple_lets_out(1, line, "Lamp."),
            "a raw start hearing cannot bypass Refused::OkLamp"
        );
    }

    #[test]
    fn a_kept_name_cannot_bypass_an_explicit_words_rule_refusal() {
        let _one = crate::provider_worker::tests::one_thread();
        refused_kept_name(false);
    }

    #[test]
    fn a_kept_names_refusal_survives_the_next_lines_words() {
        let _one = crate::provider_worker::tests::one_thread();
        refused_kept_name(true);
    }

    #[test]
    fn an_accepted_words_rule_can_admit_a_kept_name_without_a_raw_wake() {
        let _one = crate::provider_worker::tests::one_thread();
        // Below the detector's own bar, but accepted by the line path.
        for replace_line in [false, true] {
            let (heeding, rule, line) = kept("Hey Lamp.", Some(0.62), false);
            assert_eq!(rule.rule(1, line.0), Some((0.62, Ok(Path::Line))));
            assert!(!heeding.attention.simple_called_over(1, line.0, line.1));
            if replace_line {
                rule.words(2, "OK Lamp.");
            }
            assert!(heeding.simple_lets_out(1, line, "Lamp."));
        }
    }

    #[test]
    fn no_steps_cannot_admit_a_kept_name_by_raw_hearing() {
        let _one = crate::provider_worker::tests::one_thread();
        for into_us in [None, Some(100_000), Some(3_000_000)] {
            let (mut heeding, rule, mut line) = kept("Hey Lamp.", None, false);
            line.1 = line.0 + 3_500_000;
            if let Some(into_us) = into_us {
                heeding.attention.name_heard_scored(line.0 + into_us, 0.95);
            }
            assert_eq!(rule.rule(1, line.0), None);
            for replace_line in [false, true] {
                if replace_line {
                    rule.words(2, "OK Lamp.");
                }
                assert!(
                    !heeding.simple_lets_out(1, line, "Lamp."),
                    "hearing {into_us:?}, replaced {replace_line}"
                );
            }
        }
    }

    #[test]
    fn a_kept_names_refusal_preserves_independent_admission() {
        let _one = crate::provider_worker::tests::one_thread();
        // No raw hearing: each admission must stand on its own evidence.
        for admission in ["tap", "control", "window", "carry"] {
            let (mut heeding, rule, line) = kept("OK Lamp.", Some(0.95), false);
            assert_eq!(rule.rule(1, line.0), Some((0.95, Err(Refused::OkLamp))));
            match admission {
                "tap" => heeding
                    .attention
                    .head_tapped(line.0.saturating_sub(100_000)),
                "control" => heeding.attention.turn_opened(1),
                "window" => heeding.said_until_us = Some(line.0.saturating_sub(S)),
                "carry" => heeding.called_at = Some(Instant::now()),
                _ => unreachable!(),
            }
            for replace_line in [false, true] {
                if replace_line {
                    rule.words(2, "Hey Lamp.");
                }
                assert!(
                    heeding.simple_lets_out(1, line, "Lamp."),
                    "{admission}, replaced {replace_line}"
                );
                if matches!(admission, "window" | "carry") {
                    assert!(!heeding.simple_lets_out(1, line, ""));
                }
            }
        }
        let (mut stale_tap, _, line) = kept("OK Lamp.", Some(0.95), false);
        stale_tap
            .attention
            .head_tapped(line.0.saturating_sub(3 * S));
        assert!(!stale_tap.simple_lets_out(1, line, "Lamp."));
        let (mut other_control, _, line) = kept("OK Lamp.", Some(0.95), false);
        other_control.attention.turn_opened(2);
        assert!(!other_control.simple_lets_out(1, line, "Lamp."));
    }

    /// Local admission timing only; run explicitly with --ignored --nocapture.
    /// The baseline is the unchanged raw-name admission used before this repair.
    #[test]
    #[ignore = "local timing measurement; not target-device or acoustic latency"]
    fn kept_call_admission_latency() {
        let _one = crate::provider_worker::tests::one_thread();
        fn elapsed_ns(mut call: impl FnMut() -> bool, count: u32) -> u128 {
            let start = std::time::Instant::now();
            for _ in 0..count {
                assert!(std::hint::black_box(call()));
            }
            start.elapsed().as_nanos()
        }
        for settled in [false, true] {
            let (heeding, rule, line) = kept("Hey Lamp.", Some(0.95), true);
            if settled {
                assert!(rule.rule(1, line.0).unwrap().1.is_ok());
            }
            let baseline = || heeding.attention.simple_called_over(1, line.0, line.1);
            let repaired = || heeding.simple_lets_out(1, line, "Lamp.");
            let cold_before = elapsed_ns(baseline, 1);
            let cold_after = elapsed_ns(repaired, 1);
            let mut before = Vec::new();
            let mut after = Vec::new();
            for _ in 0..31 {
                before.push(elapsed_ns(baseline, 100));
                after.push(elapsed_ns(repaired, 100));
            }
            before.sort_unstable();
            after.sort_unstable();
            eprintln!(
                "ADMISSION_TIMING settled={settled} cold_before_ns={cold_before} cold_after_ns={cold_after} warm_before_ns={} warm_after_ns={} rounds=31 calls_per_round=100",
                before[15] / 100,
                after[15] / 100
            );
        }
    }
}

/// A stop ends the call's carry (kept): "Hey Lamp, …", stopped before the
/// lamp said anything, and a line 5 s after it is held. The carry covers
/// only a line said right after the call, before the lamp spoke.
#[test]
fn simple_call_a_stop_ends_the_calls_carry() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut heeding = heeding(true, None);
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "Hey Lamp, what's the weather",
            call_at(now)
        ),
        None
    );
    heeding.lamp_did(crate::second_provider::Did::Stopped);
    assert_eq!(
        judged(
            &mut heeding,
            10,
            now + 5 * S,
            "in Hanoi tomorrow?",
            signs(None, Room::Unknown, vec![])
        ),
        Some(crate::second_provider::SIMPLE_HELD)
    );
}

/// A line with no words and no call is never answered, in the window or
/// out (#8875's room noise); a line lamp-name heard the name at the start of
/// is a call whatever came back as its words, none included: "Hey Lamp."
/// that speech to text lost (lamp-74ff, 27 Nov, request 143, heard at 1.000).
#[test]
fn simple_call_a_line_with_no_words_is_answered_only_as_a_call() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut heeding = heeding(true, Some(5));
    let now = monotonic_us();
    assert_eq!(
        judged(&mut heeding, 9, now, "", signs(None, Room::Unknown, vec![])),
        Some(crate::second_provider::SIMPLE_NO_WORDS)
    );
    let mut heeding = self::heeding(true, None);
    let now = monotonic_us();
    assert_eq!(judged(&mut heeding, 10, now, "", call_at(now)), None);
}

/// The audit's #10 and the switches read through
/// [`crate::second_provider::unless_simple`] (the second look, the name
/// note, the room's facts, the cut-in notes and asks, the other language):
/// off with the rule, as set without it.
#[test]
fn simple_call_turns_the_switches_read_through_it_off() {
    use crate::second_provider::unless_simple_with;
    assert_eq!(unless_simple_with(Some("on".into()), true), None);
    assert_eq!(
        unless_simple_with(Some("on".into()), false).as_deref(),
        Some("on")
    );
    assert_eq!(unless_simple_with(None, false), None);
}

/// The window's edges (the Reviewer-lead's P3): a line begun 19 s after the
/// end of the lamp's last words is answered, one begun 21 s after is held.
#[test]
fn simple_call_the_windows_edges_are_19_and_21_s() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let line = |ended_ago_s: u64| {
        let mut heeding = heeding(true, Some(ended_ago_s));
        let now = monotonic_us();
        judged(
            &mut heeding,
            9,
            now,
            "Sixty four.",
            signs(None, Room::Unknown, vec![]),
        )
    };
    assert_eq!(line(19), None, "19 s");
    assert_eq!(line(21), Some(crate::second_provider::SIMPLE_HELD), "21 s");
}

/// A spoken "Stop." in the window is judged as a line, as any line is: let
/// out (the Reviewer-lead's P3). A stop said over the lamp's own voice is
/// the coordinator's spoken stop, unchanged.
#[test]
fn simple_call_a_spoken_stop_in_the_window_is_judged_as_a_line() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut heeding = heeding(true, Some(5));
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "Stop.",
            signs(None, Room::Unknown, vec![])
        ),
        None
    );
}

/// The verdict on `heard`, said over `said` (`None`: let out).
fn judged_over(
    heeding: &mut Heeding,
    request: u64,
    said: (u64, u64),
    heard: &str,
    signs: Signs,
) -> Option<&'static str> {
    let verdict = heeding.heed_signs(request, said, heard, signs);
    *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    verdict
}

/// `LAMP_HEARD_CALL_TAKES_NEXT_LINE`: scene B of the experience eval on
/// lamp-dbda (build 16977, 30 Nov 23:16:5x), replayed with the journal's own
/// timing, in milliseconds after 1796055400 s on the lamp's clock.
/// - B4: lamp-name heard "Hey Lamp." at 12 960, and no line opened for it.
///   Its question was request 29, 16 210 to 17 580.
/// - B5: "Hi Lamp." was not heard (request 30, 19 770 to 20 790).
/// - B6: "Hi Lamp." was heard at 27 640, 4 380 ms into request 31 (23 260 to
///   28 750), which began with B5's question. Its own question was request
///   32, 30 330 to 32 360.
///
/// Without the switch all four are held, as the journal said: "not "Hey
/// Lamp", and no conversation going on". With it, the two questions are let
/// out as their calls', and the other two are still held.
#[test]
fn simple_call_a_call_heard_with_no_line_of_its_own_takes_the_question_after_its_pause() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    // The run's clock, moved to this process's a minute back.
    let base = monotonic_us().saturating_sub(60 * S);
    let at = |ms: u64| base + ms * 1_000;
    let heard_at = |ms: u64, score: f32| signs(None, Room::Quiet, vec![(at(ms), score)]);
    let none = || signs(None, Room::Quiet, vec![]);
    let held = Some(crate::second_provider::SIMPLE_HELD);
    for on in [false, true] {
        let mut heeding = heeding(true, None);
        if on {
            heeding.taking_the_line_after_a_heard_call();
        }
        let b4 = judged_over(
            &mut heeding,
            29,
            (at(16_210), at(17_580)),
            "What is eight minus two?",
            heard_at(12_960, 0.902),
        );
        let b5 = judged_over(
            &mut heeding,
            30,
            (at(19_770), at(20_790)),
            "Hi Lamp.",
            none(),
        );
        let b5_and_b6 = judged_over(
            &mut heeding,
            31,
            (at(23_260), at(28_750)),
            "How many months are in a year? Hi Lamp.",
            heard_at(27_640, 0.935),
        );
        let b6 = judged_over(
            &mut heeding,
            32,
            (at(30_330), at(32_360)),
            "What is the opposite of up?",
            none(),
        );
        let question = if on { None } else { held };
        assert_eq!(
            (b4, b5, b5_and_b6, b6),
            (question, held, held, question),
            "with the switch {on}"
        );
    }
}

/// `LAMP_HEARD_CALL_TAKES_NEXT_LINE`'s bounds ([`HeardCalls`]):
/// - A call heard with no line of its own takes the first line with words
///   begun within 15 s of it, and none later.
/// - A sound with no words between them doesn't spend it. A line with words
///   does, taken or not.
/// - A hearing in a line's last 2.5 s, past its start, carries to the next
///   line. Not with "OK Lamp" there, and not for a name said further from the
///   line's end.
/// - A hearing at a line's start is that line's own call and carries nothing.
/// - A hearing begun after a line waits, unplaced, for the next: between two
///   lines it is a call with no line of its own; in the next line's sentence,
///   none (Reviewer-four on #9166).
#[test]
fn simple_call_a_heard_call_carries_to_the_first_line_with_words_within_fifteen_seconds() {
    let line = |began_s: u64, ended_s: u64| (began_s * S, ended_s * S);
    let heard_at = |s: u64| [(s * S, 0.9)];
    let question = "What is eight minus two?";
    // No line of its own, 3 s before the question: taken, and spent.
    let mut calls = HeardCalls::default();
    assert_eq!(
        calls.question_of(line(13, 15), question, &heard_at(10)),
        Some(10 * S)
    );
    assert_eq!(calls.pending, None);
    // 16 s on: past the carry.
    assert_eq!(
        HeardCalls::default().question_of(line(26, 28), question, &heard_at(10)),
        None
    );
    // A sound between them spends nothing; the question takes it.
    let mut calls = HeardCalls::default();
    assert_eq!(calls.question_of(line(12, 13), "", &heard_at(10)), None);
    assert_eq!(calls.pending, Some(10 * S));
    assert_eq!(calls.question_of(line(14, 16), question, &[]), Some(10 * S));
    // A line with words is the call's; the one after it is not.
    let mut calls = HeardCalls::default();
    assert_eq!(
        calls.question_of(line(12, 13), "Did you see the build?", &heard_at(10)),
        Some(10 * S)
    );
    assert_eq!(calls.question_of(line(14, 16), question, &[]), None);
    // Ending a line: the next line is its question.
    let mut calls = HeardCalls::default();
    assert_eq!(
        calls.question_of(
            line(20, 25),
            "How many months are in a year? Hi Lamp.",
            &heard_at(24)
        ),
        None
    );
    assert_eq!(calls.question_of(line(27, 29), question, &[]), Some(24 * S));
    // "OK Lamp" ending it, or the name inside a sentence: nothing.
    for (words, ended_s) in [
        ("How many months are in a year? OK Lamp.", 25),
        (
            "I put the lamp on my desk and then went out to get some lunch.",
            30,
        ),
    ] {
        let mut calls = HeardCalls::default();
        assert_eq!(
            calls.question_of(line(20, ended_s), words, &heard_at(24)),
            None
        );
        assert_eq!(calls.pending, None, "{words}");
    }
    // At a line's start: that line's own call, for the one rule.
    let mut calls = HeardCalls::default();
    assert_eq!(
        calls.question_of(line(20, 23), "Hey Lamp, what time is it?", &heard_at(20)),
        None
    );
    assert_eq!(calls.pending, None);
    // Begun after a line, between it and the next: the next line's call.
    let mut calls = HeardCalls::default();
    assert_eq!(
        calls.question_of(line(10, 12), "Did you see the build?", &heard_at(14)),
        None
    );
    assert_eq!(calls.question_of(line(17, 19), question, &[]), Some(14 * S));
    // Begun after a line, inside the next line's sentence: no call, and none
    // for the line after that either.
    let mut calls = HeardCalls::default();
    assert_eq!(
        calls.question_of(line(10, 12), "Did you see the build?", &heard_at(16)),
        None
    );
    assert_eq!(
        calls.question_of(
            line(13, 21),
            "I told the lamp to wake me early and then I slept in.",
            &[]
        ),
        None
    );
    assert_eq!(calls.question_of(line(22, 24), question, &[]), None);
    for ok in ["Okay, Lamp.", "ok lamp", "Fine. OK Lamp"] {
        assert!(ok_lamp_last(ok), "{ok}");
    }
    for not in ["That's okay. Hi Lamp.", "Hey Lamp.", "Okay.", ""] {
        assert!(!ok_lamp_last(not), "{not}");
    }
}

/// Reviewer-four's first P2 on #9166: a stop or a privacy change ends a
/// heard call's carry, as it ends the call's own (`called_at`). A hearing 2 s
/// before a sound with no words waits for its question; ordinary speech 4 s
/// after the hearing is that question with no reset between, and held after
/// a stop or a privacy change.
#[test]
fn simple_call_a_stop_or_a_privacy_change_ends_a_heard_calls_carry() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let base = monotonic_us().saturating_sub(60 * S);
    let at = |ms: u64| base + ms * 1_000;
    for reset in ["none", "stop", "privacy"] {
        let mut heeding = heeding(true, None);
        heeding.taking_the_line_after_a_heard_call();
        assert_eq!(
            judged_over(
                &mut heeding,
                1,
                (at(10_000), at(11_000)),
                "",
                signs(None, Room::Quiet, vec![(at(8_000), 0.95)])
            ),
            Some(crate::second_provider::SIMPLE_NO_WORDS),
            "{reset}"
        );
        match reset {
            "stop" => heeding.lamp_did(crate::second_provider::Did::Stopped),
            "privacy" => heeding.privacy_changed(),
            _ => {}
        }
        let speech = judged_over(
            &mut heeding,
            2,
            (at(12_000), at(14_000)),
            "What time is it?",
            signs(None, Room::Quiet, vec![]),
        );
        let expected = (reset != "none").then_some(crate::second_provider::SIMPLE_HELD);
        assert_eq!(speech, expected, "{reset}");
    }
}

/// Reviewer-four's second P2 on #9166: a hearing whose event comes late is
/// placed against the line it belongs to, so it never makes a call of what a
/// judged line used or ruled out. Name-stays-in-its-line on, as their
/// replays had it, and off.
/// - A: a call at 10 s, a line with words at 12-13 s, and the call's event
///   coming with unrelated speech at 16-17 s. The line at 12 s spent it.
/// - B: "Okay Lamp" judged, its hearing's event coming with later speech, at
///   the line's start or in its last words.
///
/// The same call ending a line, with its event in time, still takes the
/// next line.
#[test]
fn simple_call_a_late_hearing_never_makes_a_call_of_what_a_judged_line_used() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let base = monotonic_us().saturating_sub(60 * S);
    let at = |ms: u64| base + ms * 1_000;
    let with = |names: Vec<(u64, f32)>| signs(None, Room::Quiet, names);
    let held = Some(crate::second_provider::SIMPLE_HELD);
    let lunch = "We should order lunch soon.";
    for stays in [true, false] {
        let rule = || {
            let mut heeding = heeding(true, None);
            heeding.taking_the_line_after_a_heard_call();
            if stays {
                heeding.keeping_the_name_in_its_line();
            }
            heeding
        };
        let mut heeding = rule();
        assert_eq!(
            judged_over(
                &mut heeding,
                1,
                (at(12_000), at(13_000)),
                "Did you see the build?",
                with(vec![])
            ),
            held
        );
        assert_eq!(
            judged_over(
                &mut heeding,
                2,
                (at(16_000), at(17_000)),
                lunch,
                with(vec![(at(10_000), 0.95)])
            ),
            held,
            "A, name stays {stays}"
        );
        for (words, hearing_ms) in [
            ("Okay Lamp.", 10_200),
            ("How are you doing? Okay Lamp.", 13_200),
        ] {
            let mut heeding = rule();
            assert_eq!(
                judged_over(
                    &mut heeding,
                    1,
                    (at(10_000), at(14_000)),
                    words,
                    with(vec![])
                ),
                held
            );
            assert_eq!(
                judged_over(
                    &mut heeding,
                    2,
                    (at(16_000), at(17_000)),
                    lunch,
                    with(vec![(at(hearing_ms), 0.95)])
                ),
                held,
                "B: {words}, name stays {stays}"
            );
        }
        let mut heeding = rule();
        assert_eq!(
            judged_over(
                &mut heeding,
                1,
                (at(10_000), at(14_000)),
                "How are you doing? Hi Lamp.",
                with(vec![(at(13_200), 0.95)])
            ),
            held
        );
        assert_eq!(
            judged_over(
                &mut heeding,
                2,
                (at(16_000), at(17_000)),
                "What is the opposite of up?",
                with(vec![])
            ),
            None,
            "in time, name stays {stays}"
        );
    }
}

/// Reviewer-three on #9166: lines let go from the heard calls' memory leave
/// their end as a mark, and a late hearing begun by then is no call, even
/// with only sounds kept after it, inside the 15 s carry.
/// - An excluded owner: "Okay Lamp." judged at 10-11 s, a line of only
///   punctuation every 0.5 s (no words) until it is let go, then unrelated
///   words with that hearing's event coming late, from 10.1 s.
/// - A spent call with no line of its own: its first line with words at
///   12-13 s, the same sounds, then unrelated words with the event of a
///   hearing at 10 s.
#[test]
fn simple_call_a_line_let_go_from_memory_never_revives_its_hearing() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let base = monotonic_us().saturating_sub(60 * S);
    let at = |ms: u64| base + ms * 1_000;
    let with = |names: Vec<(u64, f32)>| signs(None, Room::Quiet, names);
    let held = Some(crate::second_provider::SIMPLE_HELD);
    let sounds = HEARD_KEPT as u64;
    for (first, from_ms, hearing_ms) in [
        ("Okay Lamp.", 10_000, 10_100),
        ("Did you see the build?", 12_000, 10_000),
    ] {
        let mut heeding = heeding(true, None);
        heeding.taking_the_line_after_a_heard_call();
        heeding.keeping_the_name_in_its_line();
        assert_eq!(
            judged_over(
                &mut heeding,
                1,
                (at(from_ms), at(from_ms + 1_000)),
                first,
                with(vec![])
            ),
            held
        );
        for n in 0..sounds {
            let began = from_ms + 2_000 + n * 500;
            assert_eq!(
                judged_over(
                    &mut heeding,
                    2 + n,
                    (at(began), at(began + 200)),
                    "...",
                    with(vec![])
                ),
                Some(crate::second_provider::SIMPLE_NO_WORDS)
            );
        }
        let last = from_ms + 2_000 + sounds * 500 + 500;
        assert!(last - hearing_ms <= 15_000, "inside the carry");
        assert_eq!(
            judged_over(
                &mut heeding,
                2 + sounds,
                (at(last), at(last + 1_000)),
                "Please pass the notebook.",
                with(vec![(at(hearing_ms), 0.99)])
            ),
            held,
            "after {first}"
        );
    }
    // In the memory itself: the line let go leaves its end as the mark.
    let mut calls = HeardCalls::default();
    calls.question_of((10 * S, 11 * S), "Okay Lamp.", &[]);
    for n in 0..sounds {
        let began = 12 * S + n * S / 2;
        calls.question_of((began, began + S / 5), "...", &[]);
    }
    assert_eq!(calls.forgotten_us, Some(11 * S));
    assert_eq!(calls.placed_before(10 * S + S / 10), None);
}

/// The policy's decision on a line heard (`policy/decisions`, `attention`),
/// published on the bus at `root` as `lamp-policy` publishes it.
fn the_policy_decides(root: &std::path::Path, request: u64, choice: &str) {
    let bus = lamp_bus::Bus::new(root).unwrap();
    let mut out = bus
        .publisher_declared(
            lamp_msgs::Decision::TOPIC,
            &lamp_msgs::Decision::declaration(),
            "policy",
        )
        .unwrap();
    let decision = lamp_msgs::Decision {
        about: crate::policy_ask::ATTENTION.into(),
        choice: choice.into(),
        probability: 0.5,
        answers: Default::default(),
        by: "rule".into(),
        took_ms: 2,
        shadow: true,
        request: Some(request),
        task: None,
        arrival: None,
        ask: None,
        proposal: None,
    };
    let published = out.publish_json(monotonic_us(), &decision).unwrap();
    assert!(published.delivered >= 1, "{published:?}");
}

/// `LAMP_VOICE_ASK_POLICY` (#9152 step 4): with each line's verdict put
/// beside the policy's decision on it, every verdict is the one the simple
/// call gives without it, even when the policy chose the opposite and its
/// decision came first. A call, the lines in the 20 s window, a line with
/// no words, a line past the window and a question with no call: nothing
/// the person hears changes, and each line is put side by side all the
/// same.
#[test]
fn simple_call_the_policy_beside_it_changes_no_verdict() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let root = std::path::PathBuf::from(format!("/tmp/sc-beside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    // Each line: when the lamp's words ended, what was heard, whether
    // lamp-name heard the call in it, and the room.
    let lines = [
        (None, "Hey Lamp, what's the weather?", true, Room::Unknown),
        (Some(5), "And what about tomorrow?", false, Room::Unknown),
        (Some(5), "Yes.", false, Room::Busy),
        (Some(5), "", false, Room::Unknown),
        (Some(25), "And what about tomorrow?", false, Room::Unknown),
        (None, "What time is it?", false, Room::Quiet),
    ];
    let judge = |heeding: &mut Heeding, heard: &str, call: bool, room: Room| {
        let began = monotonic_us();
        let signs = if call {
            call_at(began)
        } else {
            signs(None, room, vec![])
        };
        judged(heeding, 9, began, heard, signs)
    };
    let alone: Vec<_> = lines
        .iter()
        .map(|&(ended_ago_s, heard, call, room)| {
            judge(&mut heeding(true, ended_ago_s), heard, call, room)
        })
        .collect();
    assert_eq!(alone[1], None, "a line in the window is answered");
    assert_eq!(
        alone[4],
        Some(crate::second_provider::SIMPLE_HELD),
        "a line past the window is held"
    );
    for (&(ended_ago_s, heard, call, room), alone) in lines.iter().zip(&alone) {
        let mut heeding = heeding(true, ended_ago_s);
        assert!(heeding.beside_the_policy(&root));
        // The policy chose the opposite of the voice, before it judged.
        the_policy_decides(
            &root,
            9,
            if alone.is_none() {
                "stay_quiet"
            } else {
                "answer"
            },
        );
        assert_eq!(judge(&mut heeding, heard, call, room), *alone, "{heard:?}");
        let beside = heeding.policy_ask.as_ref().unwrap();
        let began = Instant::now();
        while beside.counts() != (1, 0) && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            beside.counts(),
            (1, 0),
            "{heard:?}: side by side, and they differ"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// Lamp-name heard "Hey Lamp." at 12 960 with no line of its own, and the
/// next line with words, request 29 "What is eight minus two?" from 16 210,
/// is that call's question (scene B4, as in
/// [`simple_call_a_call_heard_with_no_line_of_its_own_takes_the_question_after_its_pause`]).
/// With `beside_the_policy` on, request 29 is judged once, and the shadow's
/// counts after that one line are returned.
fn b4_beside_the_policy(
    heard_call_takes_next: bool,
    choice: &str,
    dir: &str,
) -> (Option<&'static str>, (u32, u32)) {
    use crate::room_told::Room;
    let root = std::path::PathBuf::from(format!("/tmp/{dir}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let base = monotonic_us().saturating_sub(60 * S);
    let at = |ms: u64| base + ms * 1_000;
    let mut heeding = heeding(true, None);
    if heard_call_takes_next {
        heeding.taking_the_line_after_a_heard_call();
    }
    assert!(heeding.beside_the_policy(&root));
    the_policy_decides(&root, 29, choice);
    let verdict = judged_over(
        &mut heeding,
        29,
        (at(16_210), at(17_580)),
        "What is eight minus two?",
        signs(None, Room::Quiet, vec![(at(12_960), 0.902)]),
    );
    let beside = heeding.policy_ask.as_ref().unwrap();
    let began = Instant::now();
    while beside.counts().0 < 1 && began.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let counts = beside.counts();
    let _ = std::fs::remove_dir_all(&root);
    (verdict, counts)
}

/// `LAMP_VOICE_ASK_POLICY` with `LAMP_HEARD_CALL_TAKES_NEXT_LINE`: the verdict
/// put beside the policy's is the final one, after the heard call let the
/// line out, never the one rule's own hold before it (the Reviewer on #9164
/// and #9166). The policy chose to answer: they agree only if the shadow saw
/// the line let out. Before the override it would have been held, and they
/// would differ.
#[test]
fn simple_call_the_policy_is_put_beside_the_final_verdict_after_a_heard_call() {
    let _one = crate::provider_worker::tests::one_thread();
    let (verdict, counts) = b4_beside_the_policy(true, "answer", "sc-beside-final");
    assert_eq!(verdict, None, "the heard call's question is let out");
    assert_eq!(counts, (1, 1), "the shadow saw the final verdict, let out");
}

/// `LAMP_VOICE_ASK_POLICY` alone, with `LAMP_HEARD_CALL_TAKES_NEXT_LINE` off:
/// the same line stays held by the one rule, and that hold is what the policy
/// is put beside. Nothing else about the line changes.
#[test]
fn simple_call_the_policy_beside_a_held_line_without_the_heard_call() {
    let _one = crate::provider_worker::tests::one_thread();
    let (verdict, counts) = b4_beside_the_policy(false, "stay_quiet", "sc-beside-plain");
    assert_eq!(
        verdict,
        Some(crate::second_provider::SIMPLE_HELD),
        "without the switch the line is held"
    );
    assert_eq!(counts, (1, 1), "the shadow saw the hold");
}

/// An unnamed follow-up is offered an app's tools only in answer to the
/// lamp's own question (the First builder on #7570, 7 Dec 12:52: "a stray
/// 'forty five minutes' changing a plan is real harm"). In the 20 s window,
/// "Forty five minutes." after "Your plan is set." is answered but marked
/// unasked; after "How long should each workout be?" it is not; a "Hey Lamp"
/// line is never marked.
#[test]
fn simple_call_an_unnamed_follow_up_is_unasked_unless_the_lamp_asked() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let marked = |lamp_said: &str, called: bool| {
        let mut thread = crate::thread::Thread::new();
        let at = Instant::now() - Duration::from_secs(8);
        thread.person("Hey Lamp, plan my workouts.", true, at);
        thread.lamp(8, lamp_said, at);
        *crate::thread::THREAD.lock().unwrap() = thread;
        let mut heeding = heeding(true, Some(5));
        let now = monotonic_us();
        let signs = if called {
            call_at(now)
        } else {
            signs(None, Room::Unknown, vec![])
        };
        let verdict = judged(&mut heeding, 9, now, "Forty five minutes.", signs);
        *crate::thread::THREAD.lock().unwrap() = crate::thread::Thread::new();
        assert_eq!(verdict, None, "{lamp_said}: answered in the window");
        heeding.unasked_follow_up(9)
    };
    assert!(marked("Your plan is set.", false), "the lamp asked nothing");
    assert!(
        !marked("How long should each workout be?", false),
        "the lamp asked"
    );
    assert!(!marked("Your plan is set.", true), "\"Hey Lamp\" is a call");
}

/// `LAMP_NAME_WORDS_SHADOW` (#9697): a line with lamp-name's hearing at its
/// start is counted with what its words began with, and its verdict is the
/// one rule's, the same with the shadow off. A line with no hearing at its
/// start counts nothing. (A near hearing comes from the bus's `name/near`;
/// which of the two is counted is `name_words::hearing`'s own test.)
#[test]
fn simple_call_the_words_shadow_counts_a_start_hearing_and_changes_no_verdict() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::name_words::{Band, Began};
    let call = |shadow: bool, heard: &str, hearing: Option<(u64, f32)>| {
        let mut heeding = heeding(true, None);
        if shadow {
            // No bus here: near hearings cannot be read, and it says so.
            assert!(!heeding.shadowing_name_words());
        }
        let now = monotonic_us();
        let names = hearing
            .map(|(into_us, score)| vec![(now + into_us, score)])
            .unwrap_or_default();
        // As the route notes a line's own words before the rule.
        crate::second_provider::name_words::raw(9, heard);
        let verdict = judged(
            &mut heeding,
            9,
            now,
            heard,
            signs(None, Room::Unknown, names),
        );
        (verdict, heeding.name_words_last)
    };
    let held = Some(crate::second_provider::SIMPLE_HELD);
    for (heard, hearing, verdict, counted) in [
        (
            "Hey Lamp, what time is it?",
            Some((100_000, 0.97)),
            None,
            Some((9, (Band::Bar, 0.97), Began::GreetingLamp, true)),
        ),
        (
            "Hey, Lynn.",
            Some((100_000, 0.98)),
            None,
            Some((9, (Band::Bar, 0.98), Began::GreetingAnotherName, true)),
        ),
        (
            "OK Lamp, turn the light on.",
            Some((1_500_000, 0.91)),
            None,
            Some((9, (Band::Bar, 0.91), Began::OkLamp, true)),
        ),
        ("Hey Lamp, what time is it?", None, held, None),
        ("Hey, Lynn.", Some((3_000_000, 0.98)), held, None),
    ] {
        assert_eq!(
            call(true, heard, hearing),
            (verdict, counted),
            "{heard:?} {hearing:?}"
        );
        assert_eq!(
            call(false, heard, hearing),
            (verdict, None),
            "off: {heard:?} {hearing:?}"
        );
    }
}

/// `LAMP_NAME_WORDS_SHADOW` with `LAMP_NAME_NEAR` (Reviewer 1 on #9714): the
/// speech to text wrote "Hey Light, what time is it?", lamp-name heard near
/// at 0.62, and the first word was made the name before the rule
/// (`named_near`), so the rule's words are "Hey Lamp, …". The shadow counts
/// what the line's own words began with, another name: a word mended by the
/// hearing is no second sign beside it. With nothing noted for the request,
/// it counts the rule's words.
#[test]
fn simple_call_the_words_shadow_counts_the_words_as_written_not_as_mended() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::name_words::{self, Band, Began};
    let counted = |request: u64| {
        let mut heeding = heeding(true, None);
        assert!(!heeding.shadowing_name_words());
        heeding.name_words_near = Some(0.62);
        let now = monotonic_us();
        let verdict = judged(
            &mut heeding,
            request,
            now,
            "Hey Lamp, what time is it?",
            signs(None, Room::Unknown, Vec::new()),
        );
        (verdict, heeding.name_words_last)
    };
    let held = Some(crate::second_provider::SIMPLE_HELD);
    name_words::raw(41, "Hey Light, what time is it?");
    assert_eq!(name_words::raw_began(41), Some(Began::GreetingAnotherName));
    assert_eq!(
        counted(41),
        (
            held,
            Some((41, (Band::Near, 0.62), Began::GreetingAnotherName, false))
        )
    );
    // Another request's note is not this one's.
    assert_eq!(name_words::raw_began(42), None);
    assert_eq!(
        counted(42),
        (
            held,
            Some((42, (Band::Near, 0.62), Began::GreetingLamp, false))
        )
    );
}

/// A line judged with the words rule (`LAMP_NAME_WORDS`): lamp-name's steps
/// in its window (each `(us into the line, score)`), the hearing lamp-name
/// itself said, if any, the line's own words, and its wake segment's second
/// read when one came back.
fn ruled_by_the_words(
    steps: &[(u64, f32)],
    said: Option<f32>,
    heard: &str,
    segment: Option<&str>,
) -> Option<&'static str> {
    use crate::room_told::Room;
    use crate::second_provider::name_rule::{Bars, Read, opening};
    let rule = Arc::new(crate::second_provider::name_ruler::Ruler::unread(
        Bars::FROZEN,
    ));
    let mut heeding = heeding(true, None);
    heeding.ruling_by_name_words(Arc::clone(&rule));
    let now = monotonic_us();
    for (into_us, score) in steps {
        rule.step(now + into_us, *score);
    }
    if let Some(words) = segment {
        rule.with_ruled(|ruled, bars| {
            ruled.sound(9, &vec![1; 16_000 * 3], now + 2_700_000);
            let due = ruled.due(bars, std::time::Instant::now());
            assert_eq!(due.len(), 1, "one segment to read");
            ruled.back(due[0].0, Read::Back(opening(words)));
        });
    }
    // As the route notes a line's own words before the rule.
    rule.words(9, heard);
    let names = said
        .map(|score| vec![(now + 100_000, score)])
        .unwrap_or_default();
    judged(
        &mut heeding,
        9,
        now,
        heard,
        signs(None, Room::Unknown, names),
    )
}

/// `LAMP_NAME_WORDS` (#9697), every path of the frozen rule at the line's
/// verdict: a hearing under lamp-name's bar is a call by the words, and one
/// at it that passes no path is none.
#[test]
fn simple_call_the_words_rule_opens_a_call_by_each_of_its_paths() {
    let _one = crate::provider_worker::tests::one_thread();
    let called: Option<&'static str> = None;
    let held = Some(crate::second_provider::SIMPLE_HELD);
    let rise = |top: f32| vec![(500_000, 0.35_f32.min(top)), (580_000, top)];
    // (steps' top, lamp-name's own hearing, the line's words, the segment's
    // read) -> the verdict
    for (top, said, heard, segment, verdict) in [
        // Sure by sound, whatever the words.
        (0.9995, Some(0.9995), "What time is it?", None, called),
        // The line's own words, from 0.1: lamp-name itself said nothing.
        (0.12, None, "Hey Lamp, what time is it?", None, called),
        (0.5, None, "Hi Lam, what time is it?", None, called),
        (0.95, Some(0.95), "Okay, hello Lamp.", None, called),
        // A vowel-only word and the name, from 0.5.
        (0.55, None, "A lamp, what time is it?", None, called),
        (0.45, None, "A lamp, what time is it?", None, held),
        // The segment's second read: the call's words from 0.3…
        (
            0.35,
            None,
            "Halem, what time is it?",
            Some("Hey Lamp."),
            called,
        ),
        // …a greeting from 0.7…
        (0.75, None, "Halem, what time is it?", Some("Hey."), called),
        (0.65, None, "Halem, what time is it?", Some("Hey."), held),
        // …one or two words from 0.8.
        (0.85, None, "Halem, what time is it?", Some("Halem"), called),
        // The second read's "OK Lamp" overrules neither a line whose own
        // words open with the call nor a sure hearing (the first builder's
        // ruling on #9732).
        (
            0.95,
            Some(0.95),
            "Hey Lamp, turn the light on.",
            Some("Okay Lamp"),
            called,
        ),
        (0.75, None, "Halem, what time is it?", Some("Halem"), held),
    ] {
        assert_eq!(
            ruled_by_the_words(&rise(top), said, heard, segment),
            verdict,
            "{top} {heard:?} {segment:?}"
        );
    }
}

/// `LAMP_NAME_WORDS` (#9697), every refusal: a hearing at lamp-name's own
/// bar, a call today, is none when no path holds; "OK Lamp" in the line's
/// own read is never one, nor in the second read where that read decides;
/// and words alone, with no step of lamp-name's, open nothing.
#[test]
fn simple_call_the_words_rule_turns_down_a_hearing_that_passes_no_path() {
    let _one = crate::provider_worker::tests::one_thread();
    let held = Some(crate::second_provider::SIMPLE_HELD);
    let rise = |top: f32| vec![(500_000, 0.35_f32.min(top)), (580_000, top)];
    for (top, said, heard, segment) in [
        // 0.9 to under 0.999 with other words, another name, or a read
        // that opens nothing.
        (0.95, Some(0.95), "What time is the meeting?", None),
        (0.998, Some(0.998), "Hey Lynn, are you coming?", None),
        (
            0.95,
            Some(0.95),
            "What time is the meeting?",
            Some("What time is"),
        ),
        (0.95, Some(0.95), "What time is the meeting?", Some("")),
        // OK Lamp: the line's own words, even at a sure score; the
        // segment's read under it.
        (0.9995, Some(0.9995), "OK Lamp, turn the light on.", None),
        (0.95, Some(0.95), "OK Lamp, turn the light on.", None),
        (
            0.95,
            Some(0.95),
            "OK Lamp, turn the light on.",
            Some("Hey Lamp"),
        ),
        (
            0.95,
            Some(0.95),
            "What time is the meeting?",
            Some("Okay Lamp"),
        ),
        // Under every bar.
        (0.09, None, "Hey Lamp, what time is it?", None),
    ] {
        assert_eq!(
            ruled_by_the_words(&rise(top), said, heard, segment),
            held,
            "{top} {heard:?} {segment:?}"
        );
    }
    // No step of lamp-name's at all: the words open nothing, and a hearing
    // lamp-name said with no step read (run without --steps) is no call.
    assert_eq!(
        ruled_by_the_words(&[], None, "Hey Lamp, what time is it?", None),
        held
    );
    assert_eq!(
        ruled_by_the_words(&[], Some(0.97), "Hey Lamp, what time is it?", None),
        held
    );
    // A step outside the line's window (0.3 s before it to 2.5 s after its
    // start) is not its hearing.
    assert_eq!(
        ruled_by_the_words(&[(2_600_000, 0.9995)], None, "What time is it?", None),
        held
    );
}

/// The switch off: today's verdicts, the same lines as above. lamp-name's
/// own hearing is the call whatever the words, and words with no hearing
/// are none.
#[test]
fn simple_call_without_the_words_rule_the_verdicts_are_todays() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let held = Some(crate::second_provider::SIMPLE_HELD);
    let today = |said: Option<f32>, heard: &str| {
        let mut heeding = heeding(true, None);
        let now = monotonic_us();
        let names = said
            .map(|score| vec![(now + 100_000, score)])
            .unwrap_or_default();
        judged(
            &mut heeding,
            9,
            now,
            heard,
            signs(None, Room::Unknown, names),
        )
    };
    for (said, heard, verdict) in [
        (Some(0.95), "What time is the meeting?", None),
        (Some(0.998), "Hey Lynn, are you coming?", None),
        (Some(0.95), "OK Lamp, turn the light on.", None),
        (Some(0.9995), "OK Lamp, turn the light on.", None),
        (None, "Hey Lamp, what time is it?", held),
        (None, "A lamp, what time is it?", held),
    ] {
        assert_eq!(today(said, heard), verdict, "{said:?} {heard:?}");
    }
}

/// `LAMP_NAME_WORDS` (#9697): no hearing opens a call without a line the
/// voice took, at any score. A call lamp-name heard with no line of its own,
/// which `LAMP_HEARD_CALL_TAKES_NEXT_LINE` makes the next line's, is none
/// with the rule on, sure or not; with the rule off it is that line's call.
#[test]
fn simple_call_with_the_words_rule_a_hearing_in_no_line_opens_no_call() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::name_rule::Bars;
    let base = monotonic_us().saturating_sub(60 * S);
    let at = |ms: u64| base + ms * 1_000;
    let held = Some(crate::second_provider::SIMPLE_HELD);
    for score in [0.902, 0.9995] {
        for ruled in [false, true] {
            let mut heeding = heeding(true, None);
            heeding.taking_the_line_after_a_heard_call();
            if ruled {
                let rule = Arc::new(crate::second_provider::name_ruler::Ruler::unread(
                    Bars::DEFAULT,
                ));
                // The hearing's own steps, 3.2 s before the line: in no line.
                rule.step(at(12_960), score);
                heeding.ruling_by_name_words(rule);
            }
            let question = judged_over(
                &mut heeding,
                29,
                (at(16_210), at(17_580)),
                "What is eight minus two?",
                signs(None, Room::Quiet, vec![(at(12_960), score)]),
            );
            assert_eq!(
                question,
                if ruled { held } else { None },
                "{score} with the rule {ruled}"
            );
        }
    }
}

/// `LAMP_NAME_QUIET` (#9697): with the words rule, a hearing in no line
/// that the coordinator's quiet path ruled a call is one, as lamp-name's
/// own is without the rule: the next line with words is its question.
/// Without a quiet call the same line is held; without the words rule a
/// quiet call is none; and a stop or a privacy change after it spends it.
#[test]
fn simple_call_a_quiet_call_in_no_line_takes_the_next_line_only_with_the_words_rule() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::name_rule::Bars;
    let base = monotonic_us().saturating_sub(60 * S);
    let at = |ms: u64| base + ms * 1_000;
    let held = Some(crate::second_provider::SIMPLE_HELD);
    for (ruled, quiet, cleared, verdict) in [
        (true, true, false, None),
        (true, false, false, held),
        (false, true, false, held),
        (true, true, true, held),
    ] {
        let mut heeding = heeding(true, None);
        heeding.taking_the_line_after_a_heard_call();
        if ruled {
            let rule = Arc::new(crate::second_provider::name_ruler::Ruler::unread(
                Bars::DEFAULT,
            ));
            rule.step(at(12_960), 0.93);
            heeding.ruling_by_name_words(rule);
        }
        if quiet {
            heeding.quiet_heard.push((at(12_960), 0.93));
        }
        if cleared {
            heeding.heard_calls.clear(at(14_000));
        }
        // lamp-name's own hearing is not said here (`signs`): with the rule
        // off it would make the call by itself.
        let question = judged_over(
            &mut heeding,
            29,
            (at(16_210), at(17_580)),
            "What is eight minus two?",
            signs(None, Room::Quiet, Vec::new()),
        );
        assert_eq!(
            question, verdict,
            "rule {ruled} quiet {quiet} cleared {cleared}"
        );
        assert!(heeding.quiet_heard.is_empty() || !ruled);
    }
}

/// A quiet call opens nothing by itself: with no line cut after it (the
/// lamp asleep or muted: the voice cuts none then), nothing is judged, and
/// the first line begun more than 15 s after it is held as any line is.
#[test]
fn simple_call_a_quiet_call_with_no_line_in_15_s_opens_nothing() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::name_rule::Bars;
    let base = monotonic_us().saturating_sub(60 * S);
    let at = |ms: u64| base + ms * 1_000;
    for (began_ms, verdict) in [
        (27_900, None),
        (28_100, Some(crate::second_provider::SIMPLE_HELD)),
    ] {
        let mut heeding = heeding(true, None);
        heeding.taking_the_line_after_a_heard_call();
        heeding.ruling_by_name_words(Arc::new(crate::second_provider::name_ruler::Ruler::unread(
            Bars::DEFAULT,
        )));
        heeding.quiet_heard.push((at(13_000), 0.9995));
        let question = judged_over(
            &mut heeding,
            29,
            (at(began_ms), at(began_ms + 1_400)),
            "What is eight minus two?",
            signs(None, Room::Quiet, Vec::new()),
        );
        assert_eq!(question, verdict, "begun at {began_ms} ms");
    }
}

/// The quiet path's calls come from `name/quiet` on a real bus, dated by
/// their `ago_ms`; with no subscriber ([`Heeding::taking_quiet_calls`] not
/// called) a message there is never read.
#[test]
fn simple_call_quiet_calls_are_read_from_the_bus_only_when_taken() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::second_provider::name_rule::Bars;
    let root = std::path::PathBuf::from(format!("/tmp/lnq-{}", std::process::id()));
    for taken in [true, false] {
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut heeding = heeding(true, None);
        heeding.ruling_by_name_words(Arc::new(crate::second_provider::name_ruler::Ruler::unread(
            Bars::DEFAULT,
        )));
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let names = bus
            .subscribe_typed(
                lamp_msgs::NameHeard::TOPIC,
                "second",
                lamp_msgs::NameHeard::TYPE,
            )
            .unwrap();
        heeding.bus = Some((lamp_bus::Bus::new(&root).unwrap(), names));
        if taken {
            heeding.taking_quiet_calls().unwrap();
        }
        let mut calls = bus
            .publisher_declared(
                lamp_msgs::NameHeard::QUIET_TOPIC,
                &lamp_msgs::NameHeard::declaration(),
                "voice",
            )
            .unwrap();
        let now = monotonic_us();
        calls
            .publish_json(
                now,
                &lamp_msgs::NameHeard {
                    score: 0.93,
                    ago_ms: 2_400,
                },
            )
            .unwrap();
        let read = heeding.quiet_calls();
        if taken {
            assert_eq!(read.len(), 1);
            assert_eq!(read[0].1, 0.93);
            let ago = monotonic_us().saturating_sub(read[0].0);
            assert!((2_400_000..2_900_000).contains(&ago), "{ago}");
        } else {
            assert!(read.is_empty());
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// `LAMP_NAME_WORDS` at its defaults: the second read's two loose paths are
/// off, so a greeting or a short read opens nothing at any score under
/// sure, and the read's own "Hey Lamp" still does.
#[test]
fn simple_call_the_words_rules_defaults_leave_the_two_loose_paths_off() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::name_rule::{Bars, Read, opening};
    let held = Some(crate::second_provider::SIMPLE_HELD);
    // The line's own words are two, under `line_high`'s three
    // (`name_rule::HIGH_WORDS_LEAST`), so only the second read's paths are
    // tried here, at any score under sure.
    for (top, segment, verdict) in [
        (0.94, "Hey.", held),
        (0.998, "Hey, what", held),
        (0.99, "Halem", held),
        (0.84, "Hail am", held),
        (0.35, "Hey Lamp.", None),
    ] {
        let rule = Arc::new(crate::second_provider::name_ruler::Ruler::unread(
            Bars::DEFAULT,
        ));
        let mut heeding = heeding(true, None);
        heeding.ruling_by_name_words(Arc::clone(&rule));
        let now = monotonic_us();
        rule.step(now + 500_000, 0.32);
        rule.step(now + 580_000, top);
        rule.with_ruled(|ruled, bars| {
            ruled.sound(9, &vec![1; 16_000 * 3], now + 2_700_000);
            let due = ruled.due(bars, std::time::Instant::now());
            assert_eq!(due.len(), 1);
            ruled.back(due[0].0, Read::Back(opening(segment)));
        });
        rule.words(9, "Halem, what?");
        assert_eq!(
            judged(
                &mut heeding,
                9,
                now,
                "Halem, what?",
                signs(None, Room::Unknown, vec![(now + 100_000, top)]),
            ),
            verdict,
            "{top} {segment:?}"
        );
    }
}

/// `LAMP_NAME_WORDS_BARS`' seventh bar (#9697): in a line the voice took, a
/// hearing at that bar whose segment's second read opens nearly as the
/// call ("Hay lamp") is a call. Under the bar, with a far read, with six
/// bars, or with the hearing outside the line's window, the line is held.
#[test]
fn simple_call_a_segment_read_nearly_the_call_opens_one_only_from_the_seventh_bar() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::name_rule::{Bars, Read, opening};
    let held = Some(crate::second_provider::SIMPLE_HELD);
    let seven = "0.999,0.1,0.5,0.3,off,off,0.9";
    let six = "0.999,0.1,0.5,0.3,off,off";
    for (bars, top, segment, before_ms, verdict) in [
        (seven, 0.94, "Hay lamp", 0, None),
        (seven, 0.9, "Hey lump, what", 0, None),
        (seven, 0.89, "Hay lamp", 0, held),
        (seven, 0.94, "Hey Dan", 0, held),
        (seven, 0.94, "OK Lamp", 0, held),
        (six, 0.94, "Hay lamp", 0, held),
        // The same hearing 3.2 s before the line's first sound: in no line.
        (seven, 0.94, "Hay lamp", 3_700, held),
    ] {
        let rule = Arc::new(crate::second_provider::name_ruler::Ruler::unread(
            Bars::from(Some(bars)).unwrap(),
        ));
        let mut heeding = heeding(true, None);
        heeding.ruling_by_name_words(Arc::clone(&rule));
        let now = monotonic_us();
        let line = now + before_ms * 1_000;
        rule.step(now + 500_000, 0.32);
        rule.step(now + 580_000, top);
        rule.with_ruled(|ruled, bars| {
            ruled.sound(9, &vec![1; 16_000 * 3], now + 2_700_000);
            let due = ruled.due(bars, std::time::Instant::now());
            assert_eq!(due.len(), 1);
            ruled.back(due[0].0, Read::Back(opening(segment)));
        });
        rule.words(9, "Halem, what time is it?");
        assert_eq!(
            judged(
                &mut heeding,
                9,
                line,
                "Halem, what time is it?",
                signs(None, Room::Unknown, vec![(now + 100_000, top)]),
            ),
            verdict,
            "{bars} {top} {segment:?} {before_ms}"
        );
    }
}

/// The same caller (#9697 goal 2), through the product's own
/// prints (the join's, `LAMP_JOIN_SAME_VOICE`): a stand-in printer makes A's
/// voice of a line whose first sample is 1, B's of -1.
mod same_caller {
    use super::*;
    use crate::second_provider::Heard;
    use crate::second_provider::same_caller::HELD;

    #[derive(Default)]
    struct Voice(std::collections::VecDeque<(u64, Result<Vec<f32>, String>)>);
    impl crate::same_voice::Printer for Voice {
        fn ask(&mut self, request: u64, samples: &[i16]) -> bool {
            let print = if samples[0] > 0 {
                vec![1.0, 0.0]
            } else {
                vec![0.0, 1.0]
            };
            self.0.push_back((request, Ok(print)));
            true
        }
        fn answer(&mut self) -> Option<(u64, Result<Vec<f32>, String>)> {
            self.0.pop_front()
        }
    }

    /// The product's heeding: the simple rule, with the caller checked
    /// (`checked`) or not, and the join's prints.
    fn checked(caller: bool) -> Heeding {
        let mut heeding = heeding(true, Some(5));
        heeding.checking_the_voice_for_the_join(Box::new(Voice::default()));
        if caller {
            heeding.checking_the_caller();
        }
        heeding
    }

    /// A line of `seconds` in `voice`, heard with the lamp quiet, then
    /// judged, `request` × 4 s on: a "Hey Lamp" call, or a line in the
    /// going-on window.
    fn line(
        heeding: &mut Heeding,
        request: u64,
        voice: i16,
        seconds: f32,
        call: bool,
    ) -> Option<&'static str> {
        heeding.hear(
            request,
            Heard::Began {
                over_the_lamps_voice: false,
            },
        );
        heeding.hear(
            request,
            Heard::Samples(&vec![voice; (seconds * 16_000.0) as usize]),
        );
        heeding.hear(request, Heard::Ended);
        // Each line 4 s after the one before, all in the window.
        let now = monotonic_us() + (request - 1) * 4 * S;
        if call {
            judged(
                heeding,
                request,
                now,
                "Hey Lamp, what time is it?",
                call_at(now),
            )
        } else {
            judged(
                heeding,
                request,
                now,
                "And what about tomorrow?",
                signs(None, crate::room_told::Room::Unknown, vec![]),
            )
        }
    }

    #[test]
    fn another_voice_than_the_callers_is_held_and_the_callers_goes_on() {
        let _one = crate::provider_worker::tests::one_thread();
        let mut heeding = checked(true);
        assert_eq!(line(&mut heeding, 1, 1, 3.0, true), None, "A's call");
        assert_eq!(
            line(&mut heeding, 2, -1, 3.0, false),
            Some(HELD),
            "B, going on"
        );
        assert_eq!(line(&mut heeding, 3, 1, 3.0, false), None, "A, going on");
        assert_eq!(
            line(&mut heeding, 4, -1, 0.8, false),
            None,
            "B in a line too short to print: it stands"
        );
    }

    #[test]
    fn unchecked_nothing_is_held() {
        let _one = crate::provider_worker::tests::one_thread();
        let mut unchecked = checked(false);
        assert!(!unchecked.gates_by_caller());
        assert_eq!(line(&mut unchecked, 1, 1, 3.0, true), None);
        assert_eq!(line(&mut unchecked, 2, -1, 3.0, false), None);
    }

    #[test]
    fn a_call_in_another_voice_is_a_call_and_its_own_caller() {
        let _one = crate::provider_worker::tests::one_thread();
        let mut heeding = checked(true);
        assert_eq!(line(&mut heeding, 1, 1, 3.0, true), None, "A's call");
        assert_eq!(line(&mut heeding, 2, -1, 3.0, true), None, "B's own call");
        assert_eq!(
            line(&mut heeding, 3, -1, 3.0, false),
            None,
            "B going on after B's call: B is the caller"
        );
        assert_eq!(
            line(&mut heeding, 4, 1, 3.0, false),
            Some(HELD),
            "A, now another"
        );
    }

    #[test]
    fn with_no_prints_on_the_lamp_nothing_is_held() {
        let _one = crate::provider_worker::tests::one_thread();
        let mut heeding = heeding(true, Some(5));
        heeding.checking_the_caller();
        assert_eq!(line(&mut heeding, 1, 1, 3.0, true), None);
        assert_eq!(line(&mut heeding, 2, -1, 3.0, false), None);
    }

    /// The PM's ruling (#9697 c7648286688): the gate gets its own prints.
    /// Under the product's own settings (`LAMP_SAME_VOICE_FOR=services`,
    /// `LAMP_PRIVATE_ROOM=on`, the simple call, so no join by voice) no child
    /// was started, every line read "no prints on this lamp", and B going on
    /// after A's call stood (GOAL-RUN 1 and the A/B on lamp-dbda, 12 Dec).
    /// Through the worker's own setup, as `serve` calls it: the child starts
    /// for the gate alone, B is held, A goes on, and no other reader sees a
    /// print. With services linked and not in the private room: the same.
    #[test]
    fn under_the_products_settings_the_gate_has_its_own_prints() {
        let _one = crate::provider_worker::tests::one_thread();
        let start =
            |_: PathBuf| Ok(Box::new(Voice::default()) as Box<dyn crate::same_voice::Printer>);
        for (private, services_on) in [(true, true), (false, false), (false, true)] {
            crate::person::set_private_room_for_test(Some(private));
            let mut checked = heeding(true, Some(5));
            checked.checking_the_caller();
            let heeding = Arc::new(Mutex::new(checked));
            let model = Some(PathBuf::from("/nonexistent/model.onnx"));
            let printing =
                checking_the_voice_for(&heeding, model.clone(), true, (true, services_on), start);
            // Under the simple call the join reads no voice (`join_same_voice`).
            let printing =
                checking_the_voice_for_the_join(&heeding, printing, (false, model), start);
            // Not private with a service on: the services' prints, with
            // nothing linked; the gate has every line printed all the same
            // (Reviewer 1's P2 on #10372), as `serve` sets it.
            if printing == Printing::ForServices {
                let gate = heeding.lock().unwrap().gates_by_caller();
                services_prints_while(
                    &mut heeding.lock().unwrap(),
                    crate::services::Linked::told(false),
                    prints_every_line(false, false, gate),
                );
            }
            crate::person::set_private_room_for_test(None);
            let mut heeding = heeding.lock().unwrap();
            assert_eq!(
                line(&mut heeding, 1, 1, 3.0, true),
                None,
                "{private} {services_on}: A's call"
            );
            assert_eq!(
                line(&mut heeding, 2, -1, 3.0, false),
                Some(HELD),
                "{private} {services_on}: B, going on, is held ({printing:?})"
            );
            assert_eq!(
                line(&mut heeding, 3, 1, 3.0, false),
                None,
                "{private} {services_on}: A, going on"
            );
            if printing == Printing::ForTheGate {
                assert!(
                    heeding.services_voices().is_none(),
                    "the services' judge sees no print"
                );
            }
            assert!(heeding.voices.is_none(), "no other rule's print");
        }
    }

    /// The PM's ruling on Reviewer 1's P2 on #10372: the caller's print does
    /// not outlive a privacy change. A's call, then a mute or the camera
    /// closed: B going on after it is not judged against A's voice (no
    /// caller's print), and a new call begins a caller afresh.
    #[test]
    fn a_privacy_change_lets_the_callers_print_go() {
        let _one = crate::provider_worker::tests::one_thread();
        let mut heeding = checked(true);
        assert_eq!(line(&mut heeding, 1, 1, 3.0, true), None, "A's call");
        assert_eq!(line(&mut heeding, 2, -1, 3.0, false), Some(HELD), "B held");
        heeding.privacy_changed();
        assert_eq!(
            heeding
                .kept_voices()
                .and_then(|voices| voices.like_asker(2)),
            None,
            "no caller's print past it"
        );
        assert_eq!(line(&mut heeding, 3, 1, 3.0, true), None, "A calls again");
        assert_eq!(
            line(&mut heeding, 4, -1, 3.0, false),
            Some(HELD),
            "B held again"
        );
    }

    #[test]
    fn the_caller_is_checked_with_the_simple_rule_only() {
        let switches = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| (*value).to_owned())
            }
        };
        let read = |pairs: &'static [(&'static str, &'static str)]| {
            let mut heeding = Heeding::new(true, false, None, None);
            heeding_by_switches(&mut heeding, &switches(pairs));
            heeding.gates_by_caller()
        };
        assert!(read(&[("LAMP_SIMPLE_CALL", "on")]));
        assert!(!read(&[]));
    }
}

/// #9697, a guard (Core Loop's read on #10380): under `LAMP_SIMPLE_CALL`,
/// were the lamp asking again on an unclear line (`asking_again`, set by
/// hand here: the product's `unless_simple` strips `--ask-unclear` under the
/// simple call today), a line the one rule holds as no call gets no reply of
/// any kind. Without the guard attention still records it as unclear
/// (another script, or a number alone) though the simple verdict set that
/// hold aside, so the route would send `Unclear` and the coordinator would
/// say "Sorry?". A line let out in the window keeps its record.
#[test]
fn simple_call_a_held_line_is_never_left_unclear_for_the_coordinator_to_ask_again() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let going_on = || Signs {
        room: Room::Quiet,
        going_on: true,
        lamp_asked: false,
        turned: None,
        names: Vec::new(),
        near: false,
        continues_from: None,
        soft_lead_us: 0,
    };
    let now = monotonic_us();
    let said = (now.saturating_sub(2 * S), now.saturating_sub(S));
    for (request, heard) in [(1, "नमस्ते, आप कैसे हैं?"), (2, "47")] {
        // No answer of the lamp's within 20 s: the one rule holds the line.
        let mut heeding = heeding(true, None);
        heeding.asking_again(false);
        assert_eq!(
            judged_over(&mut heeding, request, said, heard, going_on()),
            Some(crate::second_provider::SIMPLE_HELD),
            "{heard:?}"
        );
        assert_eq!(
            heeding.unclear(request),
            None,
            "{heard:?}: held by the simple call, so nothing asks again"
        );
        // Inside the window (the lamp's words ended 5 s before): let out as
        // the conversation going on, its unclear record kept, as before.
        let mut inside = self::heeding(true, Some(5));
        inside.asking_again(false);
        assert!(
            judged_over(&mut inside, request, said, heard, going_on()).is_none(),
            "{heard:?}: let out in the window"
        );
        assert!(
            inside.unclear(request).is_some(),
            "{heard:?}: a line let out keeps its unclear record, as before"
        );
    }
}

/// #9697, the fresh 100 (c7648706993): a bare call ("Hey Lamp", a pause,
/// then the question) whose own line the speech to text wrote as one or two
/// other words is refused by the words rule even heard at 0.9 or more, so no
/// call is let out and the question after the pause is held. With
/// `LAMP_HEARD_CALL_TAKES_NEXT_LINE`, the refused bare call is kept as a
/// call no line took: the line itself is still not answered, but the next
/// line with words within 15 s is its question. Under lamp-name's 0.9, on a
/// line of another name, on one of three words or more, for a question begun
/// past 15 s, and for a bare call said within 20 s of the end of a line of
/// words (a room's remark follows its talk), nothing carries.
#[test]
fn simple_call_a_bare_call_refused_on_its_words_still_carries_its_question() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::name_rule::Bars;
    use crate::second_provider::name_ruler::Ruler;
    let base = monotonic_us().saturating_sub(120 * S);
    let at = |ms: u64| base + ms * 1_000;
    let none = || signs(None, Room::Quiet, vec![]);
    let held = Some(crate::second_provider::SIMPLE_HELD);
    for (score, bare, question_at, talk_before, carries) in [
        (0.92, "Hey.", 3_800, None, true),
        (0.9, "Hey.", 3_800, None, true),
        (0.8999, "Hey.", 3_800, None, false),
        (0.963, "Okay then.", 3_800, None, true),
        (0.92, "Hey.", 3_800, Some(25_000), true),
        (0.85, "Hey.", 3_800, None, false),
        (0.943, "Hey Robert.", 3_800, None, false),
        (0.95, "So what time is", 3_800, None, false),
        (0.95, "A short remark", 3_800, None, false),
        (0.92, "Hey.", 17_000, None, false),
        // Within 20 s of a line of words: a room's remark.
        (0.92, "Hey.", 3_800, Some(13_800), false),
        (0.951, "Okay then.", 3_800, Some(1_700), false),
    ] {
        let rule = Arc::new(Ruler::unread(
            Bars::from(Some("0.999,0.3,0.5,0.1,off,off,0.9")).unwrap(),
        ));
        let mut heeding = heeding(true, None);
        heeding.ruling_by_name_words(Arc::clone(&rule));
        heeding.taking_the_line_after_a_heard_call();
        // The room's line before it, ended `talk_before` ms before the bare
        // call began, held as talk.
        if let Some(ago) = talk_before {
            let ended = 60_000 - ago;
            rule.words(8, "We should move the review");
            assert_eq!(
                judged_over(
                    &mut heeding,
                    8,
                    (at(ended - 2_000), at(ended)),
                    "We should move the review",
                    none(),
                ),
                held
            );
        }
        rule.step(at(60_500), score);
        // Its second read came back as the line's own few words, as on the
        // fresh 100: no read missing, so nothing is kept `unread`.
        rule.with_ruled(|ruled, bars| {
            ruled.sound(9, &vec![1; 16_000 * 3], at(62_700));
            let due = ruled.due(bars, std::time::Instant::now());
            assert_eq!(due.len(), 1, "one segment to read");
            ruled.back(
                due[0].0,
                crate::second_provider::name_rule::Read::Back(
                    crate::second_provider::name_rule::opening(bare),
                ),
            );
        });
        rule.words(9, bare);
        let call = judged_over(
            &mut heeding,
            9,
            (at(60_000), at(60_800)),
            bare,
            signs(None, Room::Quiet, vec![(at(60_500), score)]),
        );
        rule.words(10, "What time is it?");
        let question = judged_over(
            &mut heeding,
            10,
            (at(60_000 + question_at), at(60_000 + question_at + 1_200)),
            "What time is it?",
            none(),
        );
        let case =
            format!("{score} {bare:?} question at {question_at} ms, talk before {talk_before:?}");
        assert_eq!(call, held, "the bare call itself is not answered: {case}");
        assert_eq!(question, if carries { None } else { held }, "{case}");
    }
}

/// #9697 (Hear's c7651339360): a bare call is kept for its question only
/// when its own line is held. Said within 20 s of the end of the lamp's
/// words, the window lets the line out as the conversation going on and
/// answers it, and its next line is inside the window too: kept as well, it
/// changed no answer, but it printed a keep the counts read as the carry's.
/// Fails before the fix: the keep came before the one rule's verdict.
#[test]
fn simple_call_a_bare_call_the_window_lets_out_is_not_kept() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::name_rule::Bars;
    use crate::second_provider::name_ruler::Ruler;
    let base = monotonic_us().saturating_sub(120 * S);
    let at = |ms: u64| base + ms * 1_000;
    // (the lamp's words ended this long before the bare call, kept?)
    for (lamp_ago_s, kept) in [(5, false), (25, true)] {
        let rule = Arc::new(Ruler::unread(
            Bars::from(Some("0.999,0.3,0.5,0.1,off,off,0.9")).unwrap(),
        ));
        // `heeding`'s words end is counted back from now; the call is 60 s ago.
        let mut heeding = heeding(true, Some(60 + lamp_ago_s));
        heeding.ruling_by_name_words(Arc::clone(&rule));
        heeding.taking_the_line_after_a_heard_call();
        rule.step(at(60_500), 0.92);
        rule.with_ruled(|ruled, bars| {
            ruled.sound(9, &vec![1; 16_000 * 3], at(62_700));
            let due = ruled.due(bars, std::time::Instant::now());
            assert_eq!(due.len(), 1, "one segment to read");
            ruled.back(
                due[0].0,
                crate::second_provider::name_rule::Read::Back(
                    crate::second_provider::name_rule::opening("Hey."),
                ),
            );
        });
        rule.words(9, "Hey.");
        let call = judged_over(
            &mut heeding,
            9,
            (at(60_000), at(60_800)),
            "Hey.",
            signs(None, Room::Quiet, vec![(at(60_500), 0.92)]),
        );
        let answered = call.is_none();
        assert_eq!(
            answered, !kept,
            "the window answers it only when the lamp spoke within 20 s"
        );
        assert_eq!(
            heeding.heard_calls.was_a_bare_call(at(60_000)),
            kept,
            "lamp's words {lamp_ago_s} s before: kept only when the line is held"
        );
    }
}

/// An existing call already admits this line: it must not create another carry.
#[test]
fn simple_call_a_bare_call_admitted_by_an_earlier_call_is_not_kept() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let (mut heeding, _rule, line) = bare_control_ready(true);
    // A valid earlier hearing with no worded line of its own.
    assert_eq!(
        heeding.heard_calls.question_of(
            (line.0 - 400_000, line.0 - 200_000),
            "",
            &[(line.0 - 2 * S, 0.92)]
        ),
        None
    );
    assert_eq!(heeding.heard_calls.pending, Some(line.0 - 2 * S));
    assert_eq!(
        judged_over(
            &mut heeding,
            9,
            line,
            "Hey.",
            signs(None, Room::Quiet, vec![(line.0 + 500_000, 0.92)])
        ),
        None,
        "the earlier heard call admits this line as its question"
    );
    assert!(
        !heeding.heard_calls.was_a_bare_call(line.0),
        "an admitted line must not create a second carry"
    );
}

fn bare_control_ready(
    carries: bool,
) -> (
    Heeding,
    Arc<crate::second_provider::name_ruler::Ruler>,
    (u64, u64),
) {
    use crate::second_provider::name_rule::{Bars, Read, opening};
    use crate::second_provider::name_ruler::Ruler;
    let began = monotonic_us().saturating_sub(60 * S);
    let rule = Arc::new(Ruler::unread(
        Bars::from(Some("0.999,0.3,0.5,0.1,off,off,0.9")).unwrap(),
    ));
    rule.step(began + 500_000, 0.92);
    rule.with_ruled(|ruled, bars| {
        ruled.sound(9, &vec![1; 16_000 * 3], began + 2_700_000);
        let due = ruled.due(bars, std::time::Instant::now());
        assert_eq!(due.len(), 1);
        ruled.back(due[0].0, Read::Back(opening("Hey.")));
    });
    rule.words(9, "Hey.");
    let mut heeding = heeding(true, None);
    heeding.ruling_by_name_words(Arc::clone(&rule));
    if carries {
        heeding.taking_the_line_after_a_heard_call();
    }
    (heeding, rule, (began, began + 800_000))
}

#[test]
fn simple_call_bare_permission_is_single_use_and_cleared_by_stop_or_privacy() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    for reset in ["none", "stop", "privacy", "off"] {
        let (mut heeding, rule, line) = bare_control_ready(reset != "off");
        assert_eq!(
            judged_over(
                &mut heeding,
                9,
                line,
                "Hey.",
                signs(None, Room::Quiet, vec![(line.0 + 500_000, 0.92)])
            ),
            Some(crate::second_provider::SIMPLE_HELD)
        );
        assert_eq!(heeding.heard_calls.was_a_bare_call(line.0), reset != "off");
        match reset {
            "stop" => heeding.lamp_did(crate::second_provider::Did::Stopped),
            "privacy" => heeding.privacy_changed(),
            _ => {}
        }
        // A sound without words leaves the permission for the question.
        assert_eq!(
            heeding
                .heard_calls
                .question_of((line.0 + S, line.0 + 2 * S), "", &[]),
            None
        );
        rule.words(10, "What time is it?");
        let answer = judged_over(
            &mut heeding,
            10,
            (line.0 + 3_800_000, line.0 + 4_600_000),
            "What time is it?",
            signs(None, Room::Quiet, vec![]),
        );
        assert_eq!(
            answer,
            if reset == "none" {
                None
            } else {
                Some(crate::second_provider::SIMPLE_HELD)
            },
            "{reset}"
        );
        assert!(heeding.heard_calls.pending.is_none(), "{reset}");
        assert_eq!(
            heeding.heard_calls.question_of(
                (line.0 + 6 * S, line.0 + 7 * S),
                "Another question.",
                &[]
            ),
            None
        );
    }
}

#[test]
fn simple_call_bare_quiet_boundary_requires_known_history() {
    for (gap, quiet) in [(19_999_999, false), (20_000_000, true), (20_000_001, true)] {
        let began = 30 * S;
        let end = began - gap;
        let mut calls = HeardCalls::default();
        calls.question_of((end - S, end), "Room words.", &[]);
        assert_eq!(calls.quiet_before(began, BARE_CALL_QUIET_BEFORE_US), quiet);
        let forgotten = HeardCalls {
            forgotten_us: Some(end),
            ..HeardCalls::default()
        };
        assert_eq!(
            forgotten.quiet_before(began, BARE_CALL_QUIET_BEFORE_US),
            quiet
        );
    }
    let mut calls = HeardCalls::default();
    calls.clear(30 * S);
    calls.keep_a_refused_bare_call(29 * S);
    assert!(
        calls.pending.is_none(),
        "a late old call cannot cross the clear"
    );
}

/// This fixture also checks the real journal under --nocapture: neither
/// case may emit the bare-carry-use line, since the question calls itself.
#[test]
fn simple_call_bare_independent_question_uses_its_own_call() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    for carries in [false, true] {
        let (mut heeding, rule, line) = bare_control_ready(carries);
        assert_eq!(
            judged_over(
                &mut heeding,
                9,
                line,
                "Hey.",
                signs(None, Room::Quiet, vec![(line.0 + 500_000, 0.92)])
            ),
            Some(crate::second_provider::SIMPLE_HELD)
        );
        let began = line.0 + 3_800_000;
        rule.step(began + 100_000, 0.95);
        rule.words(10, "Hey Lamp, what time is it?");
        assert_eq!(
            judged_over(
                &mut heeding,
                10,
                (began, began + S),
                "Hey Lamp, what time is it?",
                signs(None, Room::Quiet, vec![(began + 100_000, 0.95)])
            ),
            None
        );
        assert!(heeding.attention.simple_called_over(10, began, began + S));
        assert!(heeding.heard_calls.pending.is_none());
    }
}

#[test]
fn simple_call_bare_eligibility_uses_original_request_words() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut outcomes = Vec::new();
    for (original, expected) in [("", false), ("A longer room remark", false), ("Hey.", true)] {
        let (mut heeding, rule, line) = bare_control_ready(true);
        rule.words(9, original);
        // The callback can carry rendered words; they are not evidence
        // that the original request was a one- or two-word bare call.
        assert_eq!(
            judged_over(
                &mut heeding,
                9,
                line,
                "Hey.",
                signs(None, Room::Quiet, vec![(line.0 + 500_000, 0.92)])
            ),
            Some(crate::second_provider::SIMPLE_HELD)
        );
        outcomes.push((heeding.heard_calls.was_a_bare_call(line.0), expected));
    }
    assert!(
        outcomes.iter().all(|(kept, expected)| kept == expected),
        "{outcomes:?}"
    );
}

#[test]
#[ignore = "local admission timing; not target-device or acoustic latency"]
fn simple_call_bare_admission_latency() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    for carries in [false, true] {
        let mut times = Vec::new();
        for _ in 0..101 {
            let (mut heeding, _rule, line) = bare_control_ready(carries);
            let signs = signs(None, Room::Quiet, vec![(line.0 + 500_000, 0.92)]);
            let start = std::time::Instant::now();
            let result = judged_over(&mut heeding, 9, line, "Hey.", signs);
            times.push(start.elapsed().as_nanos());
            assert_eq!(result, Some(crate::second_provider::SIMPLE_HELD));
            assert_eq!(heeding.heard_calls.was_a_bare_call(line.0), carries);
        }
        let first = times.remove(0);
        times.sort_unstable();
        eprintln!(
            "BARE_ADMISSION_TIMING carries={carries} first_ns={first} median_ns={} repeated_requests=100 setup_excluded=true",
            times[50]
        );
    }
}
