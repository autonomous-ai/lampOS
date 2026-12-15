//! Tool result and timer formatting, and requests with another question.
use super::*;
use crate::confirmation::{short_done_line, timer_line};

/// The line itself: each call's `"say"` behind its `"next"`, or none.
#[test]
fn the_short_line_needs_every_call_marked_and_worded() {
    let short = |say: &str| json!({"result": "x", "next": "n", "say": say});
    assert_eq!(short_done_line(&[short("Brighter.")]), Some("Brighter."));
    assert_eq!(
        short_done_line(&[short("Brighter."), short("Brighter.")]),
        Some("Brighter.")
    );
    assert_eq!(
        short_done_line(&[short("Brighter."), short("Quieter.")]),
        Some(SHORT_DONE_TOGETHER)
    );
    assert_eq!(short_done_line(&[]), None);
    assert_eq!(
        short_done_line(&[short("Brighter."), json!({"result": "x"})]),
        None
    );
    assert_eq!(
        short_done_line(&[json!({"result": "x", "say": "Done."})]),
        None
    );
    assert_eq!(short_done_line(&[short(" ")]), None);
    assert_eq!(short_done_line(&[json!({"error": "no"})]), None);
}

/// The clock said on a 12-hour clock (Thirteen's P3 on #4700).
#[test]
fn a_clock_is_said_on_a_12_hour_clock() {
    for (clock, said) in [
        ("07:52", Some("7:52 am")),
        ("19:52", Some("7:52 pm")),
        ("00:05", Some("12:05 am")),
        ("12:30", Some("12:30 pm")),
        ("23:59", Some("11:59 pm")),
        ("24:00", None),
        ("07:60", None),
        ("7:52", None),
        ("seven", None),
    ] {
        assert_eq!(spoken_clock(clock).as_deref(), said, "{clock}");
    }
}

/// The timer's line is its own answer's clock, or none: one `set_timer`,
/// committed, with an HH:MM clock.
#[test]
fn the_timer_line_is_its_own_clock_or_none() {
    let call = |name: &str| net::ToolCall {
        id: "c0".to_owned(),
        name: name.to_owned(),
        args: json!({}),
        extra: None,
    };
    let committed = json!({"status": "committed", "clock": "07:52"});
    assert_eq!(
        timer_line(
            &[call("set_timer")],
            std::slice::from_ref(&committed),
            false
        )
        .as_deref(),
        Some("Timer set. It rings at 7:52 am.")
    );
    assert_eq!(
        timer_line(&[call("set_timer")], std::slice::from_ref(&committed), true).as_deref(),
        Some("I'll remind you at 7:52 am.")
    );
    for (why, calls, told) in [
        (
            "not set",
            vec![call("set_timer")],
            vec![json!({"error": "no"})],
        ),
        (
            "no clock",
            vec![call("set_timer")],
            vec![json!({"status": "committed"})],
        ),
        (
            "not a clock",
            vec![call("set_timer")],
            vec![json!({"status": "committed", "clock": "seven"})],
        ),
        (
            "a reminder",
            vec![call("set_reminder")],
            vec![committed.clone()],
        ),
        (
            "two",
            vec![call("set_timer"), call("set_timer")],
            vec![committed.clone(), committed.clone()],
        ),
    ] {
        for reminded in [false, true] {
            assert_eq!(timer_line(&calls, &told, reminded), None, "{why}");
        }
    }
}

/// One ask or more, as the person's words say it (#2135, Reviewer-three's
/// P2s on #4726 and #4729): a clause with no word of a light, the volume or
/// a timer, a question after the first clause, or more clauses than calls is
/// more; "too" meaning "very", two changes both called, a reminder's own
/// "and", a thanks after, or a decimal point are not; a second ask joined by
/// a comma is, and so is one beside a clause that took two calls.
#[test]
fn a_line_asks_more_with_a_clause_its_calls_did_not_answer() {
    let calls = |names: &[&str]| -> Vec<net::ToolCall> {
        names
            .iter()
            .map(|name| call("c0", name, json!({})))
            .collect()
    };
    let reminder = |text: &str| {
        vec![call(
            "c0",
            "set_timer",
            json!({"text": text, "seconds": 60}),
        )]
    };
    for (one, called) in [
        ("Make it brighter.", calls(&["light_brighter"])),
        ("Remind me in two minutes to stretch.", reminder("stretch")),
        ("Set a timer for one minute", calls(&["set_timer"])),
        ("Hey Lamp, warmer please.", calls(&["light_warmer"])),
        ("Can you turn it down?", calls(&["volume_down"])),
        ("It's too bright.", calls(&["light_dimmer"])),
        ("Too dark in here.", calls(&["light_brighter"])),
        (
            "Make it warmer and brighter.",
            calls(&["light_warmer", "light_brighter"]),
        ),
        (
            "Dim it a bit and make it warmer.",
            calls(&["light_dimmer", "light_warmer"]),
        ),
        (
            "Remind me in an hour to take out the trash and recycling.",
            reminder("Take out the trash and recycling"),
        ),
        ("Make it warmer. Thanks!", calls(&["light_warmer"])),
        ("Set a timer for 2.5 minutes.", calls(&["set_timer"])),
        ("Okay, set a timer for five minutes.", calls(&["set_timer"])),
        (
            "Lamp, make it a little warmer, thank you.",
            calls(&["light_warmer"]),
        ),
        (
            "Lamp, make it warmer, thank you so much.",
            calls(&["light_warmer"]),
        ),
        ("Make it cozy.", calls(&["light_warmer", "light_dimmer"])),
        (
            "Set a timer for two and a half minutes.",
            calls(&["set_timer"]),
        ),
        ("Set a timer for an hour and a half.", calls(&["set_timer"])),
        (
            "Remind me in one and a half hours to call.",
            reminder("call"),
        ),
        // The lamp called, its name set off however it was heard: candidate
        // 9276 on lamp-4ace heard macOS `say`'s "Hey Lamp" as "Amen.",
        // "Hey, Lynn." and "Hey, man." (the first builder on #4710, 21:4x).
        ("Amen. Make it warmer. Then", calls(&["light_warmer"])),
        ("Hey, Lynn. It's too bright.", calls(&["light_dimmer"])),
        ("Hey, man. Make it warmers.", calls(&["light_warmer"])),
        ("Hey Lynn, it's too bright.", calls(&["light_dimmer"])),
        (
            "Hey Lynn, make it warmer. Thanks!",
            calls(&["light_warmer"]),
        ),
        (
            "Okay Lamb, set a timer for five minutes.",
            calls(&["set_timer"]),
        ),
        ("Hello, make it warmer.", calls(&["light_warmer"])),
        ("hey lamb, make it warmer.", calls(&["light_warmer"])),
        ("Okay lam, make it brighter.", calls(&["light_brighter"])),
    ] {
        assert!(!asks_more(one, &called), "{one}");
    }
    for more in [
        "Brighter, and is it sunny?",
        "Set a timer for ten minutes. What's the weather?",
        "Dim the light, then tell me a joke.",
        "Make it warmer, also how are you?",
        "Dim the light, tell me a joke.",
        "Make it warmer, what's the weather?",
        "Make it warmer and brighter.",
        "Make it warmer, how warm is it outside?",
        "What's the weather and make it warmer.",
        "Set a timer for two minutes and a half and tell me a joke.",
        "Hey Lynn, what's the weather?",
        "Hey Lynn, make it warmer, what's the weather?",
        "Hey there Lynn, make it warmer.",
        // Never past the line's first word, before a question mark, or a
        // word of an ask (Reviewer-three's P3 on #4789).
        "Make it warmer. Okay music.",
        "Weather? Make it warmer.",
        "Music, and make it warmer.",
    ] {
        assert!(asks_more(more, &calls(&["light_warmer"])), "{more}");
    }
    // One clause taking two calls never covers a question beside it
    // (Reviewer-three's P2 on #4729).
    for more in [
        "Make it cozy and what's the weather?",
        "Make it cozy, what's on my calendar today?",
        "Set the reading light and tell me a joke.",
    ] {
        assert!(
            asks_more(more, &calls(&["light_warmer", "light_dimmer"])),
            "{more}"
        );
    }
}

/// Known miss of the set-off name heuristic (Reviewer-two on #4789): the
/// first word after a greeting is treated as the lamp's name, even when
/// "weather" could be another ask. Pin that tradeoff explicitly; this
/// follow-up does not change which requests are judged to ask more.
#[test]
fn a_set_off_weather_after_a_greeting_is_a_known_missed_extra_ask() {
    assert!(!asks_more(
        "Okay weather, make it warmer.",
        &[call("c0", "light_warmer", json!({}))],
    ));
}
