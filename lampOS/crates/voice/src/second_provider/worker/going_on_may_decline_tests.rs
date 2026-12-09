//! `LAMP_GOING_ON_MAY_DECLINE` (#9697 goal 2), the worker's half, with
//! `LAMP_SIMPLE_CALL`: the line let out only as begun within 20 s of the
//! lamp's words (`SIMPLE_GOING_ON`) is told the conversation's note, with its
//! exemptions, and may be declined; a decline of it renews nothing. Every
//! other line keeps `SIMPLE_NOTE` and is never declined. Without the switch,
//! every note, tool and decline is as today.
use super::*;

const S: u64 = 1_000_000;

/// A heeding as the product's second route judges with `LAMP_SIMPLE_CALL`,
/// the switch `on` or not; the lamp's last words ended `ended_ago_s` ago.
fn heeding(on: bool, ended_ago_s: Option<u64>) -> Heeding {
    let mut heeding = Heeding::new(true, false, None, None);
    heeding.as_the_only_voice(false, true, false);
    heeding.hearing_only_said_to_me();
    heeding.taking_simple_calls();
    heeding.taking_the_line_after_a_heard_call();
    if on {
        heeding.letting_going_on_decline();
    }
    heeding.said_until_us = ended_ago_s.map(|ago| monotonic_us().saturating_sub(ago * S));
    heeding
}

fn signs(names: Vec<(u64, f32)>) -> Signs {
    Signs {
        room: crate::room_told::Room::Unknown,
        going_on: false,
        lamp_asked: false,
        turned: None,
        names,
        near: false,
        continues_from: None,
        soft_lead_us: 0,
    }
}

/// The verdict on `heard` said from `began_us` for 2.2 s (`None`: let out).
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

/// What a line was told and whether its decline is taken: (the
/// conversation's note, the call note, never declined, round one held).
fn told(heeding: &Heeding, request: u64) -> (Option<&'static str>, &'static str, bool, bool) {
    (
        heeding.conversation_note_for(request),
        heeding.call_note_for(request),
        heeding.never_declined(request),
        heeding.holds_round_one(request),
    )
}

/// The line going on (5 s after the lamp's words, no "Hey Lamp"): with the
/// switch, told the conversation's note and declinable, its round one held;
/// without it, `SIMPLE_NOTE` and nothing else, as today.
#[test]
fn a_going_on_line_is_told_the_conversations_note_and_may_be_declined() {
    let _one = crate::provider_worker::tests::one_thread();
    for on in [true, false] {
        let mut heeding = heeding(on, Some(5));
        let now = monotonic_us();
        assert_eq!(
            judged(
                &mut heeding,
                9,
                now,
                "And what about tomorrow?",
                signs(vec![])
            ),
            None
        );
        let want = if on {
            (Some(CONVERSATION_ALONE), SIMPLE_NOTE, false, true)
        } else {
            (None, SIMPLE_NOTE, false, false)
        };
        assert_eq!(told(&heeding, 9), want, "switch {on}");
    }
}

/// The exemptions of `conversation_note_for`, kept: a going-on line asking
/// for the lamp's own work, or begun over its answer, is said to the lamp:
/// `SIMPLE_NOTE`, never declined.
#[test]
fn a_going_on_line_asking_its_work_or_begun_over_it_is_said_to_the_lamp() {
    let _one = crate::provider_worker::tests::one_thread();
    let mut heeding = heeding(true, Some(5));
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "Remember that my favourite colour is green.",
            signs(vec![])
        ),
        None
    );
    assert_eq!(told(&heeding, 9), (None, SIMPLE_NOTE, true, true));
    let mut heeding = self::heeding(true, Some(1));
    heeding.hear(
        10,
        crate::second_provider::Heard::Began {
            over_the_lamps_voice: true,
        },
    );
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            10,
            now,
            "Can you say that again?",
            signs(vec![])
        ),
        None
    );
    assert_eq!(told(&heeding, 10).0, None, "begun over the lamp's answer");
    assert!(heeding.never_declined(10));
}

/// Every other line keeps `SIMPLE_NOTE` and is never declined, with the
/// switch: a call, a line in the call's 15 s before the lamp spoke
/// (`SIMPLE_AFTER_THE_CALL`), a heard call's question (`SIMPLE_HEARD_CALL`),
/// and the lamp's own turn. Without it, the same notes, and no hook.
#[test]
fn every_other_line_keeps_the_simple_note_and_is_never_declined() {
    let _one = crate::provider_worker::tests::one_thread();
    for on in [true, false] {
        let said = (None, SIMPLE_NOTE, on, false);
        // A call.
        let mut heeding = heeding(on, None);
        let now = monotonic_us();
        assert_eq!(
            judged(
                &mut heeding,
                9,
                now,
                "Hey Lamp, what time is it?",
                signs(vec![(now + 100_000, 0.99)])
            ),
            None
        );
        assert_eq!(told(&heeding, 9), said, "a call, switch {on}");
        // The call's carry: the next line 2 s later, the lamp silent.
        assert_eq!(
            judged(&mut heeding, 10, now + 2 * S, "In Hanoi.", signs(vec![])),
            None
        );
        assert_eq!(told(&heeding, 10), said, "after the call, switch {on}");
        // A heard call with no line of its own, then its question.
        let mut heeding = self::heeding(on, None);
        let now = monotonic_us();
        let base = now.saturating_sub(30 * S);
        assert_eq!(
            judged(
                &mut heeding,
                11,
                base,
                "Something else entirely.",
                signs(vec![])
            ),
            Some(crate::second_provider::SIMPLE_HELD)
        );
        assert_eq!(
            judged(
                &mut heeding,
                12,
                base + 5 * S,
                "What is eight minus two?",
                signs(vec![(base + 3 * S, 0.95)])
            ),
            None
        );
        assert_eq!(
            told(&heeding, 12),
            said,
            "a heard call's question, switch {on}"
        );
        // The lamp's own turn.
        let mut heeding = self::heeding(on, None);
        crate::attention::own_request().store(13, std::sync::atomic::Ordering::Release);
        let now = monotonic_us();
        let verdict = judged(&mut heeding, 13, now, "Time for water.", signs(vec![]));
        crate::attention::own_request().store(0, std::sync::atomic::Ordering::Release);
        assert_eq!(verdict, None);
        assert_eq!(told(&heeding, 13), said, "the lamp's own turn, switch {on}");
    }
}

/// A declined going-on line renews nothing: the lamp's words still end where
/// they did, so a line 21 s after them is held; and what its let-out
/// changed is put back. Without the switch the worker is told no decline
/// (the engine says none), and nothing changes either.
#[test]
fn a_declined_going_on_line_renews_nothing() {
    let _one = crate::provider_worker::tests::one_thread();
    let mut heeding = heeding(true, Some(15));
    let before = heeding.said_until_us;
    let now = monotonic_us();
    assert_eq!(
        judged(&mut heeding, 9, now, "Did you see the game?", signs(vec![])),
        None
    );
    heeding.lamp_did(crate::second_provider::Did::Declined(9));
    assert_eq!(heeding.said_until_us, before, "said_until_us unchanged");
    assert!(heeding.before_let_out.is_none(), "taken by the decline");
    assert_eq!(
        judged(
            &mut heeding,
            10,
            now + 6 * S,
            "No, it was on late.",
            signs(vec![])
        ),
        Some(crate::second_provider::SIMPLE_HELD),
        "21 s after the lamp's words: no window renewed"
    );
    // A call let out after the going-on line leaves nothing for an older
    // decline to undo.
    let mut heeding = self::heeding(true, Some(5));
    let now = monotonic_us();
    assert_eq!(
        judged(&mut heeding, 9, now, "And tomorrow?", signs(vec![])),
        None
    );
    assert_eq!(
        judged(
            &mut heeding,
            10,
            now + S,
            "Hey Lamp, what time is it?",
            signs(vec![(now + S + 100_000, 0.99)])
        ),
        None
    );
    assert!(heeding.before_let_out.is_none(), "a call is never undone");
    assert!(
        heeding.never_declined(9),
        "an older line, judged before the call: its decline is not taken"
    );
}

/// Off, as today: `not_for_me` is not offered with `LAMP_SIMPLE_CALL`, and
/// is kept only with the switch; the switch is nothing without the rule.
#[test]
fn not_for_me_is_offered_with_the_simple_call_only_with_the_switch() {
    assert!(
        decline_offered(true, false, false),
        "no simple call: as the flags say"
    );
    assert!(
        !decline_offered(true, true, false),
        "simple call, no switch: as today"
    );
    assert!(decline_offered(true, true, true), "the switch keeps it");
    assert!(
        !decline_offered(false, true, true),
        "never offered where the flags don't"
    );
    use crate::second_provider::going_on_may_decline_with as with;
    assert!(with(true, Some("on")));
    assert!(!with(false, Some("on")), "nothing without LAMP_SIMPLE_CALL");
    assert!(!with(true, Some("yes")) && !with(true, None));
}

/// A heeding with `LAMP_GOING_ON_MAY_DECLINE` on, and
/// `LAMP_GOING_ON_CUT_IN_MAY_DECLINE` as `cut_in` says, while the lamp is
/// still speaking for `speaks_for_s` more: the next line heard begins over
/// its answer.
fn speaking(cut_in: bool, speaks_for_s: u64) -> Heeding {
    let mut heeding = heeding(true, None);
    if cut_in {
        heeding.letting_going_on_cut_ins_decline();
    }
    heeding.said_until_us = Some(monotonic_us() + speaks_for_s * S);
    heeding
}

fn begins_over(heeding: &mut Heeding, request: u64) {
    heeding.hear(
        request,
        crate::second_provider::Heard::Began {
            over_the_lamps_voice: true,
        },
    );
}

/// The window chain (#9697, Seventh's census on #9784): room talk going on
/// over the lamp's answer cuts it and is let out only as begun within 20 s
/// of its words. Without the cut-in switch it is said to the lamp and never
/// declined, so its answer renews the window for the next line of the same
/// talk. With it, it is told `CUT_IN_GOING_ON_NOTE`, may be declined, its
/// round one waits, and a decline renews nothing: the lamp's words ended
/// where the line cut them, and the talk's next line 21 s after is held.
#[test]
fn room_talk_over_the_lamps_answer_may_be_declined_and_the_chain_ends() {
    let _one = crate::provider_worker::tests::one_thread();
    for cut_in in [false, true] {
        let mut heeding = speaking(cut_in, 4);
        begins_over(&mut heeding, 9);
        let cut_at = heeding.said_until_us.unwrap();
        assert!(cut_at <= monotonic_us(), "the line cut the lamp's words");
        let now = monotonic_us();
        assert_eq!(
            judged(
                &mut heeding,
                9,
                now,
                "Yeah, and then he moved the deadline again.",
                signs(vec![])
            ),
            None,
            "let out as the conversation going on, switch {cut_in}"
        );
        if !cut_in {
            assert_eq!(
                told(&heeding, 9),
                (None, SIMPLE_NOTE, true, true),
                "said to the lamp, as today"
            );
            continue;
        }
        assert_eq!(
            told(&heeding, 9),
            (Some(CUT_IN_GOING_ON_NOTE), SIMPLE_NOTE, false, true)
        );
        heeding.lamp_did(crate::second_provider::Did::Declined(9));
        assert_eq!(heeding.said_until_us, Some(cut_at), "nothing renewed");
        assert_eq!(
            judged(
                &mut heeding,
                10,
                cut_at + 21 * S,
                "Did he say why?",
                signs(vec![])
            ),
            Some(crate::second_provider::SIMPLE_HELD),
            "21 s after the cut: the chain ends"
        );
    }
}

/// A chain of three: a going-on line begun after the lamp's words and one
/// begun over its next answer, both room talk. With the cut-in switch each
/// is declinable; neither renews the window when declined.
#[test]
fn a_chain_of_going_on_lines_each_may_be_declined_with_the_cut_in_switch() {
    let _one = crate::provider_worker::tests::one_thread();
    let mut heeding = heeding(true, Some(5));
    heeding.letting_going_on_cut_ins_decline();
    let ended = heeding.said_until_us;
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "Are you coming to lunch?",
            signs(vec![])
        ),
        None
    );
    assert_eq!(
        told(&heeding, 9),
        (Some(CONVERSATION_ALONE), SIMPLE_NOTE, false, true),
        "begun after the lamp's words: the conversation's note, as with #9922"
    );
    heeding.lamp_did(crate::second_provider::Did::Declined(9));
    assert_eq!(heeding.said_until_us, ended);
    // Then the lamp speaks again (an answer to something else) and the talk
    // goes on over it.
    heeding.said_until_us = Some(monotonic_us() + 3 * S);
    begins_over(&mut heeding, 10);
    let cut_at = heeding.said_until_us;
    assert_eq!(
        judged(
            &mut heeding,
            10,
            monotonic_us(),
            "Sure, give me ten minutes.",
            signs(vec![])
        ),
        None
    );
    assert_eq!(
        told(&heeding, 10),
        (Some(CUT_IN_GOING_ON_NOTE), SIMPLE_NOTE, false, true)
    );
    heeding.lamp_did(crate::second_provider::Did::Declined(10));
    assert_eq!(heeding.said_until_us, cut_at, "the second renews nothing");
}

/// What the cut-in switch leaves said to the lamp: a cut-in asking for its
/// own work, and a call begun over its answer. The note it gives tells the
/// model a stop, a wait, a repeat or a reply about what it was saying is for
/// it ("Sorry, can you say that last part again?", lamp-52e6, 24 Oct).
#[test]
fn the_cut_in_switch_keeps_own_work_and_calls_said_to_the_lamp() {
    let _one = crate::provider_worker::tests::one_thread();
    let mut heeding = speaking(true, 4);
    begins_over(&mut heeding, 9);
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "Remember that my favourite colour is green.",
            signs(vec![])
        ),
        None
    );
    assert_eq!(told(&heeding, 9), (None, SIMPLE_NOTE, true, true));
    let mut heeding = speaking(true, 4);
    begins_over(&mut heeding, 10);
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            10,
            now,
            "Hey Lamp, stop.",
            signs(vec![(now + 100_000, 0.99)])
        ),
        None
    );
    assert_eq!(
        told(&heeding, 10),
        (None, SIMPLE_NOTE, true, false),
        "a call over the answer: never declined"
    );
    for words in [
        "stop",
        "wait",
        "say something again",
        "what you were just saying",
    ] {
        assert!(CUT_IN_GOING_ON_NOTE.contains(words), "{words}");
    }
    assert!(CUT_IN_GOING_ON_NOTE.contains("not_for_me"));
}

/// The cut-in switch is nothing without `LAMP_GOING_ON_MAY_DECLINE`: `on`
/// exactly, and only with it; a heeding told it alone keeps every exemption.
#[test]
fn the_cut_in_switch_is_nothing_without_the_going_on_switch() {
    use crate::second_provider::going_on_cut_in_may_decline_with as with;
    assert!(with(true, Some("on")));
    assert!(!with(false, Some("on")));
    assert!(!with(true, Some("yes")) && !with(true, None));
    let _one = crate::provider_worker::tests::one_thread();
    let mut heeding = heeding(false, None);
    heeding.letting_going_on_cut_ins_decline();
    heeding.said_until_us = Some(monotonic_us() + 4 * S);
    begins_over(&mut heeding, 9);
    let now = monotonic_us();
    assert_eq!(
        judged(&mut heeding, 9, now, "And the other one?", signs(vec![])),
        None
    );
    assert_eq!(told(&heeding, 9), (None, SIMPLE_NOTE, false, false));
}

/// A heeding with `LAMP_GOING_ON_MAY_DECLINE` on and
/// `LAMP_GOING_ON_FOLLOW_UP_NOTE` as `note` says; the lamp's last words ended
/// `ended_ago_s` ago.
fn told_where(note: bool, ended_ago_s: Option<u64>) -> Heeding {
    let mut heeding = heeding(true, ended_ago_s);
    if note {
        heeding.telling_going_on_follow_ups();
    }
    heeding
}

/// The follow-up goal's predicted model decline (#9697): a person's own
/// follow-up 5 s after the lamp's answer, let out as going on, was told the
/// conversation's note, which leads with people near talking to each other,
/// and the model's `not_for_me` left it unanswered. With the switch it is
/// told `GOING_ON_FOLLOW_UP_NOTE` in its place, still declinable, its round
/// one held; declined, it renews nothing. Without it, as with #9922.
#[test]
fn a_going_on_follow_up_is_told_where_it_came_and_may_still_be_declined() {
    let _one = crate::provider_worker::tests::one_thread();
    for note in [false, true] {
        let mut heeding = told_where(note, Some(5));
        let ended = heeding.said_until_us;
        let now = monotonic_us();
        assert_eq!(
            judged(
                &mut heeding,
                9,
                now,
                "And what about tomorrow?",
                signs(vec![])
            ),
            None
        );
        let want = if note {
            GOING_ON_FOLLOW_UP_NOTE
        } else {
            CONVERSATION_ALONE
        };
        assert_eq!(
            told(&heeding, 9),
            (Some(want), SIMPLE_NOTE, false, true),
            "switch {note}"
        );
        heeding.lamp_did(crate::second_provider::Did::Declined(9));
        assert_eq!(
            heeding.said_until_us, ended,
            "nothing renewed, switch {note}"
        );
    }
}

/// What the switch leaves as it was: a going-on line asking for the lamp's
/// own work is said to it; one begun over the lamp's answer is said to it,
/// or with `LAMP_GOING_ON_CUT_IN_MAY_DECLINE` told `CUT_IN_GOING_ON_NOTE`;
/// a call is never declined.
#[test]
fn the_follow_up_note_keeps_own_work_cut_ins_and_calls_as_they_were() {
    let _one = crate::provider_worker::tests::one_thread();
    let mut heeding = told_where(true, Some(5));
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "Remember that my favourite colour is green.",
            signs(vec![])
        ),
        None
    );
    assert_eq!(told(&heeding, 9), (None, SIMPLE_NOTE, true, true));
    for cut_in in [false, true] {
        let mut heeding = speaking(cut_in, 4);
        heeding.telling_going_on_follow_ups();
        begins_over(&mut heeding, 10);
        let now = monotonic_us();
        assert_eq!(
            judged(
                &mut heeding,
                10,
                now,
                "And what about tomorrow?",
                signs(vec![])
            ),
            None
        );
        let want = if cut_in {
            (Some(CUT_IN_GOING_ON_NOTE), SIMPLE_NOTE, false, true)
        } else {
            (None, SIMPLE_NOTE, true, true)
        };
        assert_eq!(
            told(&heeding, 10),
            want,
            "begun over, cut-in switch {cut_in}"
        );
    }
    let mut heeding = told_where(true, None);
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            11,
            now,
            "Hey Lamp, what time is it?",
            signs(vec![(now + 100_000, 0.99)])
        ),
        None
    );
    assert_eq!(
        told(&heeding, 11),
        (None, SIMPLE_NOTE, true, false),
        "a call: never declined"
    );
}

/// The note asks for an answer and leaves the decline for a line plainly not
/// for the lamp; it names nobody (no sensor says who spoke) and does not
/// lead with people near talking to each other.
#[test]
fn the_follow_up_note_asks_for_an_answer_and_names_nobody() {
    for words in [
        "follow-up",
        "answer it",
        "not_for_me",
        "plainly said to someone else",
    ] {
        assert!(GOING_ON_FOLLOW_UP_NOTE.contains(words), "{words}");
    }
    assert!(!GOING_ON_FOLLOW_UP_NOTE.contains("the person you were just talking with"));
    assert!(!GOING_ON_FOLLOW_UP_NOTE.contains("talking to each other"));
    assert!(may_be_peoples_talk(GOING_ON_FOLLOW_UP_NOTE));
}

/// The switch is nothing without `LAMP_GOING_ON_MAY_DECLINE`: `on` exactly,
/// and only with it; a heeding told it alone tells the line nothing.
#[test]
fn the_follow_up_note_is_nothing_without_the_going_on_switch() {
    use crate::second_provider::going_on_follow_up_note_with as with;
    assert!(with(true, Some("on")));
    assert!(!with(false, Some("on")));
    assert!(!with(true, Some("yes")) && !with(true, None));
    let _one = crate::provider_worker::tests::one_thread();
    let mut heeding = heeding(false, Some(5));
    heeding.telling_going_on_follow_ups();
    let now = monotonic_us();
    assert_eq!(
        judged(
            &mut heeding,
            9,
            now,
            "And what about tomorrow?",
            signs(vec![])
        ),
        None
    );
    assert_eq!(told(&heeding, 9), (None, SIMPLE_NOTE, false, false));
}
