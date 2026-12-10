//! `LAMP_WINDOW_NAME_HEARD` (#9995): one word let out only by the 20 s
//! window, in which lamp-name heard its name, is held as the name misheard.

use super::*;

const S: u64 = 1_000_000;

fn heeding(on: bool, ended_ago_s: Option<u64>) -> Heeding {
    let mut heeding = Heeding::new(true, false, None, None);
    heeding.as_the_only_voice(false, true, false);
    heeding.hearing_only_said_to_me();
    heeding.taking_simple_calls();
    heeding.taking_the_line_after_a_heard_call();
    if on {
        heeding.holding_a_heard_name_in_the_window();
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

/// The line `heard`, begun now and 0.8 s long, with lamp-name's hearings
/// at `names` (offset from its start, score).
fn judged(
    heeding: &mut Heeding,
    request: u64,
    heard: &str,
    names: &[(u64, f32)],
) -> Option<&'static str> {
    let began_us = monotonic_us();
    let names = names
        .iter()
        .map(|(after, score)| (began_us + after, *score))
        .collect();
    let verdict = heeding.heed_signs(request, (began_us, began_us + 800_000), heard, signs(names));
    *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    verdict
}

/// The line `heard` in the window, with the words rule
/// (`LAMP_NAME_WORDS`): lamp-name's steps rise to `top` 0.5 s into it and
/// it says a hearing of `top`, as `simple_call_tests::ruled_by_the_words`.
fn ruled_in_the_window(on: bool, top: f32, heard: &str) -> Option<&'static str> {
    use crate::second_provider::name_rule::Bars;
    let rule = Arc::new(crate::second_provider::name_ruler::Ruler::unread(
        Bars::FROZEN,
    ));
    let mut heeding = heeding(on, Some(5));
    heeding.ruling_by_name_words(Arc::clone(&rule));
    let now = monotonic_us();
    rule.step(now + 500_000, 0.35);
    rule.step(now + 580_000, top);
    rule.words(9, heard);
    let verdict = heeding.heed_signs(
        9,
        (now, now + 800_000),
        heard,
        signs(vec![(now + 100_000, top)]),
    );
    *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    verdict
}

/// Finn's case (#9995, Seventh 08:32): the name heard by lamp-name but
/// written as another word, which the words rule turns down as a call, in
/// the window. With the switch it is held; off, it is let out as the
/// conversation going on, as before.
#[test]
fn a_heard_name_written_as_one_other_word_in_the_window_is_held() {
    let _one = crate::provider_worker::tests::one_thread();
    for word in ["Lump.", "Lam?", "Glamp."] {
        assert_eq!(
            ruled_in_the_window(true, 0.95, word),
            Some(SIMPLE_WINDOW_NAME),
            "{word:?}"
        );
        assert_eq!(
            ruled_in_the_window(false, 0.95, word),
            None,
            "off: {word:?}"
        );
    }
    // Two words, or a hearing under the name note's least score (0.9):
    // answered, switch on.
    assert_eq!(ruled_in_the_window(true, 0.95, "Lump, thanks."), None);
    assert_eq!(ruled_in_the_window(true, 0.85, "Lump."), None);
}

/// Without the words rule, lamp-name's hearing at a line's start is the
/// call whatever its words: the line is let out as a call, never as the
/// window's, and the switch does not touch it.
#[test]
fn without_the_words_rule_a_heard_one_word_line_is_a_call_as_before() {
    let _one = crate::provider_worker::tests::one_thread();
    let mut on = heeding(true, Some(5));
    let mut off = heeding(false, Some(5));
    assert_eq!(judged(&mut on, 9, "Lump.", &[(400_000, 0.95)]), None);
    assert_eq!(judged(&mut off, 9, "Lump.", &[(400_000, 0.95)]), None);
}

/// Only that: a one-word reply lamp-name heard no name in ("Yes.",
/// "Lamb."), or a line of more than one word, is answered as the
/// conversation going on, switch on.
#[test]
fn a_reply_with_no_heard_name_or_more_words_is_still_answered() {
    let _one = crate::provider_worker::tests::one_thread();
    let cases: [(&str, &[(u64, f32)]); 3] = [
        ("Yes.", &[]),
        ("Lamb.", &[]),
        ("Lump, thanks.", &[(400_000, 0.95)]),
    ];
    for (words, names) in cases {
        let mut heeding = heeding(true, Some(5));
        assert_eq!(judged(&mut heeding, 9, words, names), None, "{words:?}");
    }
}

/// Outside the window the switch adds nothing: the line is held as before,
/// for the one rule's own reason.
#[test]
fn outside_the_window_the_switch_adds_nothing() {
    let _one = crate::provider_worker::tests::one_thread();
    let mut on = heeding(true, None);
    let mut off = heeding(false, None);
    let on = judged(&mut on, 9, "Lump.", &[(400_000, 0.95)]);
    assert_ne!(on, Some(SIMPLE_WINDOW_NAME));
    assert_eq!(on, judged(&mut off, 9, "Lump.", &[(400_000, 0.95)]));
}

#[test]
fn one_word_is_one_word_and_nothing_more() {
    for one in ["Lump.", "Lam?", "Lamp's", "  yes  "] {
        assert!(one_word(one), "{one:?}");
    }
    for not in ["", "...", "Lump, thanks.", "Hi Lamp"] {
        assert!(!one_word(not), "{not:?}");
    }
}
