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
