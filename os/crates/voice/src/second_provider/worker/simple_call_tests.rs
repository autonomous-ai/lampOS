//! `LAMP_SIMPLE_CALL`, the product owner on 27 Nov 2026: "we just start with
//! a simple 'hey lamp' + 20s renewing. then we'll slowly add one thing at a
//! time and always make sure the quality is good.", and then "keep it
//! strictly 'Hey Lamp'. reason: false positive. someone may say Lamp or a
//! word similar to it."
//!
//! Either the detector or an opening "Hey Lamp" calls the lamp. A line
//! begun within 20 s of the end of the lamp's last words is answered whatever
//! the camera, the room, the voices or its length, and every answer renews
//! the window. Any other line is held. Without the switch, as before: on
//! lamp-dbda (stable 16443) 21 lines were answered as "someone is turned to
//! the lamp" between 15:02 and 15:42 that day, with no "Hey Lamp".
use super::*;
use pai_msgs::SpeakingState::{No, Yes};

const S: u64 = 1_000_000;

/// A heeding as the product's second route judges (`LAMP_SPOKEN_TO`,
/// `LAMP_SAID_TO_ME`), with the switch or without it; the lamp's last words
/// ended `ended_ago_s` before now, or it never spoke.
fn heeding(simple: bool, ended_ago_s: Option<u64>) -> Heeding {
    let mut heeding = Heeding::new(true, false, None, None);
    heeding.as_the_only_voice(true, false);
    heeding.hearing_only_said_to_me();
    if simple {
        heeding.taking_simple_calls();
    }
    heeding.said_until_us = ended_ago_s.map(|ago| monotonic_us().saturating_sub(ago * S));
    heeding
}

/// The eyes seeing one face turned to the lamp, facing and looking at it,
/// its mouth read as `speaking` in five looks through the line.
fn one_face(heeding: &mut Heeding, speaking: pai_msgs::SpeakingState) {
    use pai_msgs::{Face, Faces, Speaking};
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

#[test]
fn simple_call_removes_the_decline_tool() {
    assert!(!decline_offered(true, true));
    assert!(decline_offered(true, false));
    assert!(!decline_offered(false, false));
}

#[test]
fn admitted_lines_keep_the_simple_note_without_holding_round_one() {
    let _one = crate::provider_worker::tests::one_thread();
    let now = monotonic_us();
    let quiet = || signs(None, crate::room_told::Room::Unknown, vec![]);
    let check = |h: &Heeding, id| {
        assert_eq!(h.conversation_note_for(id), None, "request {id}");
        assert_eq!(h.call_note_for(id), SIMPLE_NOTE, "request {id}");
        assert!(!h.holds_round_one(id), "request {id}");
    };

    let mut follow = heeding(true, Some(5));
    assert_eq!(judged(&mut follow, 8, now, "And tomorrow?", quiet()), None);
    // Let out only by the window: told it may not be for the lamp (#10684),
    // still with no round 1 held.
    assert_eq!(follow.conversation_note_for(8), None);
    assert_eq!(follow.call_note_for(8), DECLINE_NOTE);
    assert!(!follow.holds_round_one(8));

    let mut call = heeding(true, None);
    assert_eq!(
        judged(
            &mut call,
            9,
            now,
            "Hey Lamp, what time is it?",
            call_at(now)
        ),
        None
    );
    check(&call, 9);
    assert_eq!(
        judged(&mut call, 10, now + 3 * S, "In Hanoi.", quiet()),
        None
    );
    check(&call, 10);

    let mut own = heeding(true, None);
    let owner = crate::attention::own_request();
    let previous = owner.swap(13, std::sync::atomic::Ordering::AcqRel);
    let verdict = judged(&mut own, 13, now, "Time for water.", quiet());
    owner.store(previous, std::sync::atomic::Ordering::Release);
    assert_eq!(verdict, None);
    check(&own, 13);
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

/// Explicit address and the detector are independent routes into a turn.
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
        None,
        "direct greeting despite a missing detector score"
    );
    assert_eq!(call("HEY, lamp!", None), None);
    for unrelated in [
        "I said hey Lamp",
        "Hey Lynn",
        "Hey, Mom",
        "Hey lamps",
        "The lamp is on",
        "Lamp",
    ] {
        assert_eq!(call(unrelated, None), held, "{unrelated}");
    }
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

/// 46 s after the lamp's last words, no "Hey Lamp": held, face or none.
#[test]
fn simple_call_holds_a_line_past_the_window() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let mut heeding = heeding(true, Some(46));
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
/// first words) are answered; a line 46 s after the last answer is held.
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
        judged(&mut heeding, 11, now + 51 * S, "And the day after?", none()),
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
/// `docs/control.md`; the coordinator applies the ordinary reply
/// window after `turn.start`). A line in it with no "Hey Lamp" is answered; so is one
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
/// line begun 1 s after a tap is let in; one begun 3 s after it is also admitted.
/// A tap during a line's sound calls that line; one after its end does
/// not, and is kept for the line after it.
#[test]
fn simple_call_a_head_tap_from_the_bus_calls_the_line_after_it() {
    use pai_msgs::{TouchEvent, TouchGesture, TouchIntent};
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let root = std::path::PathBuf::from(format!("/tmp/lvb-second-taps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let bus = pai_bus::Bus::new(&root).unwrap();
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
        crate::hand_controls::test_head_touch("boot", pai_ipc::monotonic_us() - 400_000);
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
    assert_eq!(line(&mut late, 10, released + 3 * S), None);
    // Said from 1 s before the tap for 2.2 s: the tap is in its sound.
    assert_eq!(line(&mut during, 10, released - S), None);
    // Ended 0.8 s before the tap: not this line's, but the next one's.
    assert_eq!(line(&mut after, 10, released - 3 * S), held);
    assert_eq!(line(&mut after, 11, released + S), None);
    std::fs::remove_dir_all(root).unwrap();
}

/// #9641 (the lead): a short press of the primary button is a tap. A line
/// begun 1 s after it is let in with no "Hey Lamp"; one begun 9 s after it
/// is held; a line 1 s after a 2.5 s hold (the mute) is held too.
#[test]
fn simple_call_a_button_press_from_the_bus_calls_the_line_after_it() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use pai_msgs::TouchEvent;
    let root = std::path::PathBuf::from(format!("/tmp/lvb-second-button-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let bus = pai_bus::Bus::new(&root).unwrap();
    let mut soon = heeding(true, None);
    soon.hearing_taps(&root);
    let mut late = heeding(true, None);
    late.hearing_taps(&root);
    let mut says = bus
        .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
        .unwrap();
    let now = pai_ipc::monotonic_us();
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
    assert_eq!(line(&mut late, 10, released + 9 * S), held);
    // A hold, on a bus of its own (so the press above is not read): never
    // taken, and the line after it is held.
    let hold_root = root.join("hold");
    std::fs::create_dir_all(&hold_root).unwrap();
    let mut after_hold = heeding(true, None);
    after_hold.hearing_taps(&hold_root);
    let mut says = pai_bus::Bus::new(&hold_root)
        .unwrap()
        .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
        .unwrap();
    let now = pai_ipc::monotonic_us();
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

/// A live memory thread and a pending question cannot extend the follow-up window.
#[test]
fn simple_call_holds_a_reply_after_thirty_seconds_even_with_an_open_thread() {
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

/// A stop keeps the conversation open for its ordinary duration:
/// it runs from the end of the lamp's last words, where the stop cut its
/// answer or what it said after (its "Okay, I'll stop there."). On Fifth's
/// gate on lamp-52e6, after "Okay, okay, never mind." and the lamp's "Okay,
/// I'll stop there.", "So which one is bigger?" was held. After a
/// stop, a line begun 5 s after the lamp's last words, the cut or its
/// acknowledgment, is answered as the conversation going on; one begun 46 s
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
        let mut heeding = stopped(46, acknowledged);
        let now = monotonic_us();
        assert_eq!(
            judged(&mut heeding, 9, now, heard, none()),
            Some(crate::second_provider::SIMPLE_HELD),
            "46 s after, acknowledged {acknowledged}"
        );
        let mut heeding = stopped(5, acknowledged);
        let now = monotonic_us();
        assert_eq!(
            judged(&mut heeding, 9, now, "", none()),
            Some(crate::second_provider::SIMPLE_NO_WORDS),
            "no words, acknowledged {acknowledged}"
        );
        let mut heeding = stopped(46, acknowledged);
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
/// on, and one 46 s later is held. A stop said aloud is told at the stop,
/// before its own line, whose words the route counts from the stop: an
/// answer begun 5 s ago and sent 40 s ahead, stopped aloud now, then "Okay,
/// I'll stop there." for 1.5 s; a line 5 s after it is answered, and one 46 s
/// after it is held. Counting the unplayed tail would have admitted each
/// held line.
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
        judged(&mut heeding, 10, now + 46 * S, "And the other one?", none()),
        held,
        "46 s after it"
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
            line_until + 46 * S,
            "And then we went to the market.",
            none()
        ),
        held,
        "46 s after the stop's line"
    );
}

/// A line begun over the lamp's voice cuts it, as a stop does (the
/// coordinator cuts the answer to take the line), and the lamp's words end
/// there: what was sent ahead and never played counts for nothing. A long
/// answer begun 5 s ago and sent 40 s ahead is cut now by talk-over with no
/// words in it, which is not answered. A line 5 s after the cut is answered
/// as the conversation going on, and a room line 46 s after it is held,
/// even though counting the unplayed tail would have admitted it.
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
            now + 46 * S,
            "And then we went to the market.",
            none()
        ),
        Some(crate::second_provider::SIMPLE_HELD),
        "46 s after the cut"
    );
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
fn simple_call_holds_an_uncalled_line_begun_21_s_after_the_lamps_last_words() {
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
    assert_eq!(line(21), Some(crate::second_provider::SIMPLE_HELD));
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

/// A name heard outside the request cannot start a new conversation.
#[test]
fn simple_call_a_hearing_outside_a_line_or_at_its_end_does_not_admit_the_next_line() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let base = monotonic_us().saturating_sub(60 * S);
    let at = |ms: u64| base + ms * 1_000;
    let held = Some(crate::second_provider::SIMPLE_HELD);
    let mut heeding = heeding(true, None);
    // #9166, build 16977. The name starts 4.38 s into a sentence.
    assert_eq!(
        judged_over(
            &mut heeding,
            31,
            (at(23_260), at(28_750)),
            "How many months are in a year? Hi Lamp.",
            signs(None, Room::Quiet, vec![(at(27_640), 0.935)]),
        ),
        held
    );
    assert_eq!(
        judged_over(
            &mut heeding,
            32,
            (at(30_330), at(32_360)),
            "What is the opposite of up?",
            signs(None, Room::Quiet, vec![]),
        ),
        held
    );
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

/// #10684 (the user's ruling, 17 Dec): a line let out only by the 20 s
/// window (no "Hey Lamp", not in a call's carry) is told [`DECLINE_NOTE`],
/// whatever the lamp's words were: no word of them is read, and the model
/// sees in the history whether the lamp asked. A "Hey Lamp" line, a line in
/// a call's carry and the lamp's own turn keep [`SIMPLE_NOTE`]. The note is
/// keyed by request: no other request is ever told it, and the newest line
/// judged replaces it, as the rule's other marks are.
#[test]
fn simple_call_a_line_let_out_only_by_the_window_is_told_the_decline_note() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    let quiet = || signs(None, Room::Unknown, vec![]);
    let told = |lamp_said: &str, called: bool| {
        let mut thread = crate::thread::Thread::new();
        let at = Instant::now() - Duration::from_secs(8);
        thread.person("Hey Lamp, remind me at five.", true, at);
        thread.lamp(8, lamp_said, at);
        *crate::thread::THREAD.lock().unwrap() = thread;
        let mut heeding = heeding(true, Some(5));
        let now = monotonic_us();
        let signs = if called { call_at(now) } else { quiet() };
        let verdict = judged(
            &mut heeding,
            9,
            now,
            "No, I said Tuesday, not Monday.",
            signs,
        );
        *crate::thread::THREAD.lock().unwrap() = crate::thread::Thread::new();
        assert_eq!(verdict, None, "{lamp_said}: answered in the window");
        heeding.call_note_for(9)
    };
    assert_eq!(
        told("It's five o'clock: call the bank.", false),
        DECLINE_NOTE
    );
    assert_eq!(
        told("Which day should I move it to?", false),
        DECLINE_NOTE,
        "the model reads whether the lamp asked"
    );
    assert_eq!(
        told("It's five o'clock: call the bank.", true),
        SIMPLE_NOTE,
        "\"Hey Lamp\" is a call"
    );

    // Keyed by request: a call after a window line, then a line in the
    // call's carry.
    let mut h = heeding(true, Some(5));
    let now = monotonic_us();
    assert_eq!(
        judged(&mut h, 20, now, "No, I left already.", quiet()),
        None
    );
    assert_eq!(h.call_note_for(20), DECLINE_NOTE, "the window line");
    assert_eq!(h.call_note_for(21), SIMPLE_NOTE, "not yet judged");
    assert_eq!(
        judged(
            &mut h,
            21,
            now + S,
            "Hey Lamp, what time is it?",
            call_at(now + S)
        ),
        None
    );
    assert_eq!(judged(&mut h, 22, now + 4 * S, "In Hanoi.", quiet()), None);
    assert_eq!(h.call_note_for(20), SIMPLE_NOTE, "replaced by newer lines");
    assert_eq!(h.call_note_for(21), SIMPLE_NOTE, "the call");
    assert_eq!(h.call_note_for(22), SIMPLE_NOTE, "in the call's carry");
    assert_eq!(h.call_note_for(23), SIMPLE_NOTE, "a turn never judged");

    // The lamp's own turn.
    let mut own = heeding(true, Some(5));
    let owner = crate::attention::own_request();
    let previous = owner.swap(30, std::sync::atomic::Ordering::AcqRel);
    let verdict = judged(&mut own, 30, now, "Time for water.", quiet());
    owner.store(previous, std::sync::atomic::Ordering::Release);
    assert_eq!(verdict, None);
    assert_eq!(own.call_note_for(30), SIMPLE_NOTE);
}

/// `not_for_me` is declared once, first, under `LAMP_SIMPLE_CALL`; the
/// engine withholds it per request (`second_provider::withheld`).
#[test]
fn simple_call_declares_the_decline_once() {
    let names = |tools: Vec<pai_gemini::Tool>| -> Vec<String> {
        tools.into_iter().map(|tool| tool.name).collect()
    };
    assert_eq!(
        names(decline_declared(Vec::new())),
        [crate::tools::NOT_FOR_ME]
    );
    assert_eq!(
        names(decline_declared(vec![crate::tools::not_for_me()])),
        [crate::tools::NOT_FOR_ME]
    );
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
        ("Hey Lamp, what time is it?", None, None, None),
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

/// A near score is diagnostic. A similar opening stays unchanged.
#[test]
fn simple_call_the_words_shadow_never_mends_the_words() {
    let _one = crate::provider_worker::tests::one_thread();
    use crate::room_told::Room;
    use crate::second_provider::name_words::{self, Band, Began};
    let counted = |request: u64, heard: &str| {
        let mut heeding = heeding(true, None);
        assert!(!heeding.shadowing_name_words());
        heeding.name_words_near = Some(0.62);
        let now = monotonic_us();
        let verdict = judged(
            &mut heeding,
            request,
            now,
            heard,
            signs(None, Room::Unknown, Vec::new()),
        );
        (verdict, heeding.name_words_last)
    };
    let held = Some(crate::second_provider::SIMPLE_HELD);
    name_words::raw(41, "Hey Light, what time is it?");
    assert_eq!(name_words::raw_began(41), Some(Began::GreetingAnotherName));
    assert_eq!(
        counted(41, "Hey Light, what time is it?"),
        (
            held,
            Some((41, (Band::Near, 0.62), Began::GreetingAnotherName, false))
        )
    );
    // Another request's note is not this one's.
    assert_eq!(name_words::raw_began(42), None);
    assert_eq!(
        counted(42, "Hey Lamp, what time is it?"),
        (
            None,
            Some((42, (Band::Near, 0.62), Began::GreetingLamp, true))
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
/// an explicit greeting still calls without a step.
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
        (0.09, None, "Hi Lam, what time is it?", None),
    ] {
        assert_eq!(
            ruled_by_the_words(&rise(top), said, heard, segment),
            held,
            "{top} {heard:?} {segment:?}"
        );
    }
    // Explicit address still works when the detector misses.
    for score in [None, Some(0.97)] {
        assert_eq!(
            ruled_by_the_words(&[], score, "Hey Lamp, what time is it?", None),
            None
        );
    }
    // A step outside the line's window (0.3 s before it to 2.5 s after its
    // start) is not its hearing.
    assert_eq!(
        ruled_by_the_words(&[(2_600_000, 0.9995)], None, "What time is it?", None),
        held
    );
}

/// The switch off: today's verdicts, the same lines as above. lamp-name's
/// own hearing and an explicit greeting independently call.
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
        (None, "Hey Lamp, what time is it?", None),
        (None, "A lamp, what time is it?", held),
    ] {
        assert_eq!(today(said, heard), verdict, "{said:?} {heard:?}");
    }
}

/// A hearing with no line opens no call, with or without the words rule.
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
            assert_eq!(question, held, "{score} with the rule {ruled}");
        }
    }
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
    fn caller_similarity_never_vetoes_a_stop() {
        let _one = crate::provider_worker::tests::one_thread();
        for over in [false, true] {
            let mut heeding = checked(true);
            assert_eq!(line(&mut heeding, 1, 1, 3.0, true), None);
            // Keep the call's name hearing outside the second line.
            let began = monotonic_us() + 4 * S;
            heeding.said_until_us = Some(began - S);
            heeding.hear(
                2,
                Heard::Began {
                    over_the_lamps_voice: over,
                },
            );
            heeding.hear(2, Heard::Samples(&vec![-1; 3 * 16_000]));
            heeding.hear(2, Heard::Ended);
            assert_eq!(
                judged(
                    &mut heeding,
                    2,
                    began,
                    "Stop.",
                    signs(None, crate::room_told::Room::Unknown, vec![]),
                ),
                None,
                "over playback: {over}"
            );
        }
    }

    #[test]
    fn both_voices_can_follow_up() {
        let _one = crate::provider_worker::tests::one_thread();
        let mut heeding = checked(true);
        assert_eq!(line(&mut heeding, 1, 1, 3.0, true), None, "A's call");
        assert_eq!(line(&mut heeding, 2, -1, 3.0, false), None, "B, going on");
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
        assert_eq!(line(&mut heeding, 4, 1, 3.0, false), None, "A, now another");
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
    /// for the gate alone, both voices go on, and no other reader sees a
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
                    prints_every_line(false, gate),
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
                None,
                "{private} {services_on}: B, going on, is admitted ({printing:?})"
            );
            assert_eq!(
                line(&mut heeding, 3, 1, 3.0, false),
                None,
                "{private} {services_on}: A, going on"
            );
            assert_eq!(
                heeding.caller_of(2),
                crate::second_provider::same_caller::Caller::Like(0.0)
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
        assert_eq!(line(&mut heeding, 2, -1, 3.0, false), None, "B admitted");
        assert!(matches!(
            heeding.caller_of(2),
            crate::second_provider::same_caller::Caller::Like(_)
        ));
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
            None,
            "B after a new call"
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

#[test]
fn simple_call_uses_the_installed_robots_full_name_without_a_detector_score() {
    let _one = crate::provider_worker::tests::one_thread();
    crate::call_name::reachy();
    for (line, admitted) in [
        ("Hey Reachy Mini, what time is it?", true),
        ("Hi, Reachy Mini!", true),
        ("Hello Reachy Mini", true),
        ("Hey Lamp, what time is it?", false),
        ("Hey Reachy Miniature", false),
        ("Tell me about Hello Reachy Mini", false),
        ("Reachy Mini, what time is it?", false),
    ] {
        let verdict = judged(
            &mut heeding(true, None),
            9,
            monotonic_us(),
            line,
            signs(None, crate::room_told::Room::Unknown, vec![]),
        );
        assert_eq!(verdict.is_none(), admitted, "{line}: {verdict:?}");
    }
}

/// The start's wiring (#10684): with `LAMP_SIMPLE_CALL` the spoken turns'
/// functions declare `not_for_me` (texts' never do), and the engine's call
/// note is the rule's, which `a_declined_window_line_says_nothing_and_renews_nothing`
/// (`second_provider::tests::window_decline`) runs end to end.
#[test]
fn simple_call_the_start_declares_the_decline_for_spoken_turns() {
    const SOURCE: &str = include_str!("../worker.rs");
    let at = SOURCE
        .find("let spoken_declare = if crate::second_provider::simple_call_on() {")
        .expect("spoken turns declare the decline under the simple call");
    assert!(
        SOURCE[at..]
            .trim_start_matches(|c| c != '\n')
            .trim_start()
            .starts_with("with_decline_declared(spoken_declare)")
    );
    assert!(SOURCE.contains(".map(|heeding| heeding.call_note_for(request))"));
}
