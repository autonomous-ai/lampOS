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

#[test]
fn face_turn_receipt_follows_actual_simple_admission_not_detector_or_followup() {
    let _one = crate::provider_worker::tests::one_thread();
    use lamp_msgs::{CallAdmission, CallAdmissionEvent};
    let root = std::path::PathBuf::from(format!(
        "/tmp/s3c-{}-{}",
        std::process::id(),
        lamp_ipc::monotonic_us()
    ));
    let bus = lamp_bus::Bus::new(&root)
        .unwrap()
        .boot_id(Some("test-host"));
    let mut input = bus
        .subscribe_typed(CallAdmission::TOPIC, "test", CallAdmission::TYPE)
        .unwrap();
    let mut body_input = lamp_body::face_turn::Inbox::on(
        &bus,
        Some(lamp_body::face_turn::Binding {
            unit: "synthetic".into(),
            measured_at: "synthetic".into(),
            calibration_id: "synthetic".into(),
            camera_binding: "synthetic".into(),
            device: "/synthetic".into(),
            standing_pose: [1000, 1000, 2000, 1000, 1000],
            pitch: 1100,
            pitch_bounds: [900, 1200],
            yaw_bounds: [1800, 2200],
            yaw_mapping: 100,
        }),
    )
    .unwrap();
    let mut privacy = bus
        .publisher_declared(
            lamp_msgs::MicrophonePrivacy::TOPIC,
            &lamp_msgs::MicrophonePrivacy::declaration(),
            "voice",
        )
        .unwrap();
    let permit = |publisher: &mut lamp_bus::Publisher| {
        let at_us = monotonic_us();
        publisher
            .publish_json(
                at_us,
                &lamp_msgs::MicrophonePrivacy {
                    stamp: lamp_msgs::ClockStamp {
                        clock_id: "test-host".into(),
                        at_us,
                        sequence: publisher.totals().published + 1,
                    },
                    session_id: publisher.boot().into(),
                    controller_boot: "11111111111111111111111111111111".into(),
                    microphone_generation: 1,
                    observed_us: at_us,
                    expires_at_us: at_us + 50_000,
                    permitted: true,
                    physical_muted: Some(false),
                    no_slide: false,
                },
            )
            .unwrap();
    };
    let mut episode = lamp_body::face_turn::Episode::default();
    let envelope = lamp_body::face_turn::Envelope {
        safe: true,
        settled: true,
        current: [1000.0, 2000.0],
        hold: [1000.0, 2000.0],
        home_yaw: 2000.0,
        low: [900.0, 1800.0],
        high: [1200.0, 2200.0],
    };
    let mut rule = heeding(true, None);
    rule.face_turn_calls = Some(crate::call_out::CallOut::on_bus(&bus).unwrap());
    assert!(
        input.recv(Duration::ZERO).unwrap().is_none(),
        "no admission yet"
    );
    let now = monotonic_us();
    let mut eyes = bus
        .publisher_declared(
            lamp_msgs::FaceEvidence::TOPIC,
            &lamp_msgs::FaceEvidence::declaration(),
            "eyes",
        )
        .unwrap();
    assert!(eyes.stamp_monotonic_clock());
    let epoch = format!("{}/1", eyes.boot());
    let mut lifecycle = bus
        .publisher_declared(
            lamp_msgs::FaceEpoch::TOPIC,
            &lamp_msgs::FaceEpoch::declaration(),
            "eyes",
        )
        .unwrap();
    assert!(lifecycle.stamp_monotonic_clock());
    lifecycle
        .publish_json(
            1,
            &lamp_msgs::FaceEpoch {
                camera_binding: "synthetic".into(),
                stamp: lamp_msgs::ClockStamp {
                    clock_id: "test-host".into(),
                    at_us: 1,
                    sequence: 1,
                },
                eyes_epoch: epoch.clone(),
                open: true,
                opened_us: None,
            },
        )
        .unwrap();
    eyes.publish_json(
        now,
        &lamp_msgs::FaceEvidence {
            capture: lamp_msgs::ClockStamp {
                clock_id: "test-host".into(),
                at_us: now - 1000,
                sequence: 1,
            },
            epoch_started_us: 1,
            ready_us: now,
            eyes_epoch: epoch,
            face_count: 0,
            face: None,
        },
    )
    .unwrap();
    permit(&mut privacy);
    assert!(
        episode
            .step(body_input.poll(monotonic_us()), envelope)
            .is_none()
    );
    assert_eq!(
        judged(&mut rule, 10, now, "What time is it?", call_at(now)),
        None
    );
    let packet = input
        .recv(Duration::from_secs(1))
        .unwrap()
        .expect("admitted call receipt");
    let call = packet.parse::<CallAdmission>().unwrap();
    assert_eq!(call.event, CallAdmissionEvent::HeyLamp);
    assert_eq!(call.request, 10);
    assert_eq!(call.session_id, packet.header.boot);
    assert_eq!(call.stamp.sequence, packet.header.seq);
    assert_eq!(call.stamp.clock_id, "test-host");
    assert!(call.stamp.at_us >= now);
    permit(&mut privacy);
    assert_eq!(
        episode.step(body_input.poll(monotonic_us()), envelope),
        Some([1100.0, 2000.0]),
        "actual admission reaches body target consumer"
    );
    let first_delivery_us = monotonic_us() - call.stamp.at_us;
    assert_eq!(
        judged(&mut rule, 10, now, "What time is it?", call_at(now)),
        None
    );
    rule.said_until_us = Some(monotonic_us());
    let next = monotonic_us() + 3_000_000;
    assert_eq!(
        judged(
            &mut rule,
            11,
            next,
            "And tomorrow?",
            signs(None, crate::room_told::Room::Unknown, vec![])
        ),
        None
    );
    assert!(input.recv(Duration::from_millis(20)).unwrap().is_none());
    rule.lamp_did(crate::second_provider::Did::Stopped);
    let cancelled = input
        .recv(Duration::from_secs(1))
        .unwrap()
        .expect("stop receipt")
        .parse::<CallAdmission>()
        .unwrap();
    assert_eq!(cancelled.event, CallAdmissionEvent::Cancelled);
    assert_eq!(cancelled.request, 10);
    permit(&mut privacy);
    assert_eq!(
        episode.step(body_input.poll(monotonic_us()), envelope),
        Some(envelope.hold)
    );
    assert!(episode.holding());

    // Time the real bounded publisher and serialized body consumer after first
    // use. The synthetic camera and immediate poll exclude motor/camera latency.
    let mut repeated_us = Vec::new();
    for request in 20..40 {
        let at = monotonic_us();
        eyes.publish_json(
            at,
            &lamp_msgs::FaceEvidence {
                capture: lamp_msgs::ClockStamp {
                    clock_id: "test-host".into(),
                    at_us: at,
                    sequence: request,
                },
                epoch_started_us: 1,
                ready_us: at,
                eyes_epoch: format!("{}/1", eyes.boot()),
                face_count: 0,
                face: None,
            },
        )
        .unwrap();
        permit(&mut privacy);
        let admitted = monotonic_us();
        rule.face_turn_calls
            .as_mut()
            .unwrap()
            .admitted(request, true, admitted);
        let message = input.recv(Duration::from_secs(1)).unwrap().unwrap();
        assert_eq!(message.parse::<CallAdmission>().unwrap().request, request);
        permit(&mut privacy);
        assert_eq!(
            episode.step(body_input.poll(monotonic_us()), envelope),
            Some([1100.0, 2000.0])
        );
        repeated_us.push(monotonic_us() - admitted);
    }
    repeated_us.sort_unstable();
    eprintln!(
        "caller gaze host admission to body target: first_us={first_delivery_us}, warm_n=20 warm_p95_us={}",
        repeated_us[18]
    );
    drop(rule);
    drop(body_input);
    drop(eyes);
    drop(lifecycle);
    drop(privacy);
    drop(input);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn face_turn_observer_does_not_change_verdicts_or_start_for_computer_call() {
    let _one = crate::provider_worker::tests::one_thread();
    use lamp_msgs::{CallAdmission, CallAdmissionEvent};
    let root = std::path::PathBuf::from(format!(
        "/tmp/s3o-{}-{}",
        std::process::id(),
        lamp_ipc::monotonic_us()
    ));
    let bus = lamp_bus::Bus::new(&root)
        .unwrap()
        .boot_id(Some("test-host"));
    let mut input = bus
        .subscribe_typed(CallAdmission::TOPIC, "test", CallAdmission::TYPE)
        .unwrap();
    let mut observed = heeding(true, None);
    let mut off = heeding(true, None);
    observed.face_turn_calls = Some(crate::call_out::CallOut::on_bus(&bus).unwrap());
    let now = monotonic_us();
    for rule in [&mut observed, &mut off] {
        rule.attention.turn_opened(21);
    }
    let result = judged(
        &mut observed,
        21,
        now,
        "Hello",
        signs(None, crate::room_told::Room::Unknown, vec![]),
    );
    assert_eq!(
        result,
        judged(
            &mut off,
            21,
            now,
            "Hello",
            signs(None, crate::room_told::Room::Unknown, vec![])
        )
    );
    let packet = input
        .recv(Duration::from_secs(1))
        .unwrap()
        .expect("computer call fence");
    assert_eq!(
        packet.parse::<CallAdmission>().unwrap().event,
        CallAdmissionEvent::OtherCall
    );
    for rule in [&mut observed, &mut off] {
        rule.lamp_did(crate::second_provider::Did::Stopped);
        rule.said_until_us = None;
    }
    let later = now + 30 * S;
    assert_eq!(
        judged(
            &mut observed,
            22,
            later,
            "Hey Lamp",
            signs(None, crate::room_told::Room::Unknown, vec![])
        ),
        judged(
            &mut off,
            22,
            later,
            "Hey Lamp",
            signs(None, crate::room_told::Room::Unknown, vec![])
        )
    );
    assert_eq!(
        input
            .recv(Duration::from_secs(1))
            .unwrap()
            .unwrap()
            .parse::<CallAdmission>()
            .unwrap()
            .event,
        CallAdmissionEvent::Cancelled
    );
    assert!(
        input.recv(Duration::from_millis(20)).unwrap().is_none(),
        "transcript alone is not an admitted name call"
    );
    drop(observed);
    drop(input);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn face_turn_kept_line_is_observed_only_at_its_actual_admission_gate() {
    let _one = crate::provider_worker::tests::one_thread();
    use lamp_msgs::{CallAdmission, CallAdmissionEvent};
    let root = std::path::PathBuf::from(format!(
        "/tmp/s3k-{}-{}",
        std::process::id(),
        lamp_ipc::monotonic_us()
    ));
    let bus = lamp_bus::Bus::new(&root)
        .unwrap()
        .boot_id(Some("test-host"));
    let mut input = bus
        .subscribe_typed(CallAdmission::TOPIC, "test", CallAdmission::TYPE)
        .unwrap();
    let mut rule = heeding(true, None);
    rule.face_turn_calls = Some(crate::call_out::CallOut::on_bus(&bus).unwrap());
    let now = monotonic_us();
    rule.attention.name_heard_scored(now + 100_000, 0.99);
    let span = (now, now + 2_200_000);
    assert!(rule.simple_lets_out(30, span, "Hey Lynn"));
    assert!(
        input.recv(Duration::ZERO).unwrap().is_none(),
        "predicate isn't admission"
    );
    assert!(rule.admitting_kept_line(30, span, "Hey Lynn"));
    assert_eq!(
        input
            .recv(Duration::from_secs(1))
            .unwrap()
            .unwrap()
            .parse::<CallAdmission>()
            .unwrap()
            .event,
        CallAdmissionEvent::HeyLamp
    );
    assert!(rule.admitting_kept_line(30, span, "Hey Lynn"));
    assert!(
        input.recv(Duration::from_millis(20)).unwrap().is_none(),
        "one receipt per request"
    );
    drop(rule);
    drop(input);
    std::fs::remove_dir_all(root).unwrap();
}
