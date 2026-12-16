//! `PAI_LOOK_BEFORE_WORDS` (lamp-6baf's take-a-look run, 4 Dec 2026):
//! request 153 streamed "Let me look." and then, in the same round with no
//! `take_a_look` call, a description of a picture not yet taken. With the
//! switch, only "Let me look." is said, what came after it is neither said
//! nor kept for the next round, and the round ends in the look: by its
//! call, or asked as the call would ask it. Off, every turn is as before.
use super::*;

/// What request 153's round 1 began with (a blank pad in front of the
/// lamp), and words in the shape of what it went on to say in that round.
const OPENING: &str = "Let me look.";
const INVENTED: &str = " It says \"Tuesday\" in blue ink across the top of the page, with a small drawing of a teapot underneath.";

/// One spoken turn as it went.
#[derive(Debug, Default, PartialEq)]
struct Went {
    /// What was given to the voice, piece by piece.
    said: Vec<String>,
    /// The look asked of the coordinator, with why it was dropped if it was.
    looked: Option<Option<String>>,
    /// The chat rounds asked.
    rounds: usize,
    /// Whether a later round's messages carried the words held.
    held_kept: bool,
}

/// "Hey Lamp, what does this say?" answered by `chats`, round by round,
/// with the switch `on`, the look offered by its call (`by_call`), and the
/// tools answering `{"ok": true}`.
fn spoken_turn(on: bool, by_call: bool, chats: Vec<Vec<net::Result<ChatEvent>>>) -> Went {
    spoken_turn_named(on, by_call, false, chats)
}

/// [`spoken_turn`], the line `named` to a face turned to the lamp
/// (`PAI_NAMED_ALWAYS`): its `not_for_me` is not taken, and the round is
/// asked once more.
fn spoken_turn_named(
    on: bool,
    by_call: bool,
    named: bool,
    chats: Vec<Vec<net::Result<ChatEvent>>>,
) -> Went {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Hey Lamp, what does this say?".to_owned())].into()),
        chats: Mutex::new(chats.into()),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine.announcing(false).looking_before_words(on);
    if by_call {
        engine = engine.looking_by_call();
    }
    if named {
        engine = engine.answering_named_to_a_face(Arc::new(|_| true));
    }
    let mut went = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            engine.submit(start(1));
            engine.submit(audio(1, 1));
            engine.submit(end(1));
            asked_of(&mut engine).await
        });
    let asked = script.asked.lock().unwrap();
    went.rounds = asked.len();
    went.held_kept = asked.iter().skip(1).flatten().any(|message| {
        message
            .words()
            .is_some_and(|words| words.contains("Tuesday") || words.contains("teapot"))
    });
    went
}

/// The turn's said pieces and its look, to its end.
async fn asked_of(engine: &mut Engine) -> Went {
    let mut went = Went::default();
    loop {
        let event = tokio::time::timeout(Duration::from_secs(2), engine.next())
            .await
            .expect("the turn ends");
        match event {
            ProviderOutput::LookAsked { dropped, .. } => went.looked = Some(dropped),
            ProviderOutput::Transcript {
                request: Some(_),
                text,
                ..
            } if !text.is_empty() => went.said.push(text),
            ProviderOutput::TurnComplete { .. } | ProviderOutput::TurnFailed { .. } => {
                return went;
            }
            _ => {}
        }
    }
}

fn look_call() -> net::Result<ChatEvent> {
    Ok(ChatEvent::ToolCalls(vec![call("c1", LOOK_CALL, json!({}))]))
}

/// #9612's re-check P3: a round asked again after a named `not_for_me`
/// (`PAI_NAMED_ALWAYS`: the decline is not taken) starts watching afresh,
/// as the docs say: its "Let me look." and a description are held as round
/// 1's would be, and the look is asked.
#[test]
fn a_round_asked_again_after_a_named_decline_is_watched_afresh() {
    let chats = || {
        vec![
            vec![
                Ok(ChatEvent::ToolCalls(vec![call(
                    "c0",
                    NOT_FOR_ME,
                    json!({}),
                )])),
                Ok(ChatEvent::Done),
            ],
            vec![text(OPENING), text(INVENTED), Ok(ChatEvent::Done)],
        ]
    };
    let on = spoken_turn_named(true, true, true, chats());
    assert_eq!(on.said, [OPENING], "{on:?}");
    assert_eq!(on.looked, Some(None), "{on:?}");
    assert_eq!(on.rounds, 2, "{on:?}");
    assert!(!on.held_kept, "{on:?}");
    // The named decline beside another call: that call never ran, so the
    // round asked again is watched afresh all the same.
    let beside = spoken_turn_named(
        true,
        true,
        true,
        vec![
            vec![
                Ok(ChatEvent::ToolCalls(vec![
                    call("c0", NOT_FOR_ME, json!({})),
                    call("c1", "set_volume", json!({"level": 5})),
                ])),
                Ok(ChatEvent::Done),
            ],
            vec![text(OPENING), text(INVENTED), Ok(ChatEvent::Done)],
        ],
    );
    assert_eq!(beside.said, [OPENING], "{beside:?}");
    assert_eq!(beside.looked, Some(None), "{beside:?}");
    assert_eq!(beside.rounds, 2, "{beside:?}");
}

/// Request 153's shape: "Let me look." and a description, and no call.
/// On: only "Let me look." is said and the look is asked at the round's
/// end, with no further round. Off: the description is said and the round
/// asks no look of its own, as on lamp-6baf.
#[test]
fn a_round_that_says_it_will_look_and_describes_says_only_that_and_looks() {
    let request_153 = || {
        vec![vec![
            text(OPENING),
            text(" It says"),
            text(&INVENTED[" It says".len()..]),
            Ok(ChatEvent::Done),
        ]]
    };
    let on = spoken_turn(true, true, request_153());
    assert_eq!(on.said, [OPENING]);
    assert_eq!(on.looked, Some(None), "the look asked, not dropped");
    assert_eq!(on.rounds, 1, "no round after the look");
    let off = spoken_turn(false, true, request_153());
    assert_eq!(off.said.concat(), format!("{OPENING}{INVENTED}"));
    assert_eq!(off.looked, None);
    assert_eq!(off.rounds, 1);
    // The opening and the description in one piece, as a stream may send.
    let one_piece = spoken_turn(
        true,
        true,
        vec![vec![
            text(&format!("{OPENING}{INVENTED}")),
            Ok(ChatEvent::Done),
        ]],
    );
    assert_eq!(one_piece.said, [OPENING]);
    assert_eq!(one_piece.looked, Some(None));
}

/// The words before a `take_a_look` call in the same round: on, the
/// description after "Let me look." is not said; the call looks either way.
#[test]
fn a_description_before_its_own_look_call_is_not_said() {
    let round = || {
        vec![vec![
            text("Let me take a look — "),
            text("a green teapot on a wooden table."),
            look_call(),
            Ok(ChatEvent::Done),
        ]]
    };
    let on = spoken_turn(true, true, round());
    assert_eq!(on.said, ["Let me take a look —"]);
    assert_eq!(on.looked, Some(None));
    let off = spoken_turn(false, true, round());
    assert!(off.said.concat().contains("green teapot"), "{off:?}");
    assert_eq!(off.looked, Some(None));
    // The model's call alone: the lamp's own "Let me look.", as before.
    let bare = || vec![vec![look_call(), Ok(ChatEvent::Done)]];
    assert_eq!(
        spoken_turn(true, true, bare()),
        spoken_turn(false, true, bare())
    );
}

/// "Let me look." and then other calls, not the look (a look-up): what the
/// round held after it is neither said nor kept in the next round's
/// messages, and the next round, answering from the calls, is said.
#[test]
fn other_calls_let_the_hold_go_for_the_rounds_after() {
    let rounds = || {
        vec![
            vec![
                text(OPENING),
                text(" A green teapot."),
                Ok(ChatEvent::ToolCalls(vec![call(
                    "c1",
                    "light_on",
                    json!({}),
                )])),
                Ok(ChatEvent::Done),
            ],
            vec![text("The light is on."), Ok(ChatEvent::Done)],
        ]
    };
    let on = spoken_turn(true, true, rounds());
    assert_eq!(on.said, [OPENING, " The light is on."]);
    assert_eq!(on.looked, None);
    assert_eq!(on.rounds, 2);
    assert!(!on.held_kept, "the held words are not the lamp's");
    let off = spoken_turn(false, true, rounds());
    assert_eq!(off.said, [OPENING, " A green teapot.", " The light is on."]);
    assert!(off.held_kept);
}

/// An answer that does not open with the lamp's words for a look, a turn
/// where the look is not offered by its call, and a turn the lamp wrote
/// itself (the look's own, with its picture): said as without the switch.
#[test]
fn any_other_turn_is_as_without_the_switch() {
    let answers = [
        vec![
            text("It's ten past four."),
            text(" Anything else?"),
            Ok(ChatEvent::Done),
        ],
        vec![
            text("Let me look that up."),
            text(" It's sunny."),
            Ok(ChatEvent::Done),
        ],
        vec![
            text("Sure, let me look."),
            text(" A green teapot."),
            Ok(ChatEvent::Done),
        ],
    ];
    for answer in answers {
        let on = spoken_turn(true, true, vec![answer.clone_events()]);
        let off = spoken_turn(false, true, vec![answer.clone_events()]);
        assert_eq!(on, off);
        assert_eq!(on.looked, None);
    }
    let request_153 = || vec![vec![text(OPENING), text(INVENTED), Ok(ChatEvent::Done)]];
    assert_eq!(
        spoken_turn(true, false, request_153()),
        spoken_turn(false, false, request_153()),
        "not offered by its call: as before"
    );
    // The look's own turn, which the lamp writes with the picture.
    for on in [false, true] {
        let script = Arc::new(Script {
            chats: Mutex::new(
                [vec![
                    text(OPENING),
                    text(" A red mug with a chipped handle."),
                    Ok(ChatEvent::Done),
                ]]
                .into(),
            ),
            ..Script::default()
        });
        let (engine, _, _) = scripted(script);
        let mut engine = engine
            .announcing(false)
            .looking_before_words(on)
            .looking_by_call();
        let went = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                engine.submit(written(1, "(You are looking now.)"));
                asked_of(&mut engine).await
            });
        assert_eq!(went.said, [OPENING, " A red mug with a chipped handle."]);
    }
}

/// #9612's review, P1: round 1 read the calendar (`service_read`, a linked
/// service) with no words; round 2 said "Let me look." and answered from
/// what was read. That answer is said whole and no look is asked: a photo
/// never follows a service read. A recall (not a service) is the same: the
/// rounds after any call answer from what it found, never held.
#[test]
fn after_a_call_the_rounds_after_it_are_never_held_nor_end_in_a_look() {
    for name in [crate::services::READ, crate::remember::RECALL] {
        let rounds = || {
            vec![
                vec![
                    Ok(ChatEvent::ToolCalls(vec![call("c1", name, json!({}))])),
                    Ok(ChatEvent::Done),
                ],
                vec![
                    text(OPENING),
                    text(" Your next meeting is at three."),
                    Ok(ChatEvent::Done),
                ],
            ]
        };
        let on = spoken_turn(true, true, rounds());
        assert_eq!(
            on.said.concat(),
            format!("{OPENING} Your next meeting is at three."),
            "{name}"
        );
        assert_eq!(on.looked, None, "{name}: no look after a call");
        assert_eq!(on.rounds, 2, "{name}");
        assert_eq!(on, spoken_turn(false, true, rounds()), "{name}: as off");
    }
}

/// #9612's re-review, P1: "What's on my calendar, and what's this I'm
/// holding?" The model reads the calendar (`service_read`) and then calls
/// the look itself in the next round. That look is asked, the switch on or
/// off: only the look the route asks for "Let me look." with no call is
/// never asked after a call.
#[test]
fn a_look_called_after_a_service_read_is_asked_on_and_off() {
    let rounds = || {
        vec![
            vec![
                Ok(ChatEvent::ToolCalls(vec![call(
                    "c1",
                    crate::services::READ,
                    json!({}),
                )])),
                Ok(ChatEvent::Done),
            ],
            vec![
                text(OPENING),
                Ok(ChatEvent::ToolCalls(vec![call("c2", LOOK_CALL, json!({}))])),
                Ok(ChatEvent::Done),
            ],
        ]
    };
    for on in [false, true] {
        let went = spoken_turn(on, true, rounds());
        assert_eq!(
            went.looked,
            Some(None),
            "on={on}: the look asked, not dropped"
        );
        assert_eq!(went.said, [OPENING], "on={on}");
    }
}

/// #9612's review, P2: the hold is per round. A round asked again (a
/// skill-choice retry, the retry after a named not_for_me) starts watching
/// afresh, so its whole answer is never held for the last round's "Let me
/// look."; and none is made once any round has called something.
#[test]
fn every_round_starts_watching_again_and_none_after_a_call() {
    let mut first = look_first_for_round(true, false).unwrap();
    assert_eq!(first.piece(OPENING.into()).as_deref(), Some(OPENING));
    assert!(first.said(), "the round that said it would look");
    let mut again = look_first_for_round(true, false).unwrap();
    assert!(!again.said());
    assert_eq!(
        again.piece("It's a mug on the desk.".into()).as_deref(),
        Some("It's a mug on the desk."),
        "the round asked again is not held"
    );
    assert!(look_first_for_round(true, true).is_none(), "after a call");
    assert!(look_first_for_round(false, false).is_none(), "off");
}

/// #9612's review, P3: a plain "Let me look." with no call is asked as the
/// look call would ask it, so its look turn gets what a call's does: the
/// head-still note after the look's question (and, with `PAI_LOOK_TOLD`
/// and `PAI_LOOK_KEPT_WITH_ASK`, the asked line, as a call with no
/// arguments). The look turn is the one the coordinator then writes.
#[test]
fn a_plain_let_me_look_gets_the_look_calls_head_still_note() {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Hey Lamp, what does this say?".to_owned())].into()),
        chats: Mutex::new(
            [
                vec![text(OPENING), text(INVENTED), Ok(ChatEvent::Done)],
                vec![text("It says Tuesday."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .announcing(false)
        .looking_before_words(true)
        .looking_by_call()
        .looking(Arc::new(|| Ok(vec![0xFF, 0xD8, 0xFF])));
    let went = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            engine.submit(start(1));
            engine.submit(audio(1, 1));
            engine.submit(end(1));
            let spoken = asked_of(&mut engine).await;
            engine.submit(ProviderInput::Written {
                moment: false,
                search: false,
                request: 2,
                session: 1,
                privacy_generation: 1,
                text: crate::speak_up::LOOK_FULL_NOTE.into(),
                look: true,
                look_of: None,
                quoted: false,
                news: false,
            });
            asked_of(&mut engine).await;
            spoken
        });
    assert_eq!(went.said, [OPENING]);
    assert_eq!(went.looked, Some(None));
    let asked = script.asked.lock().unwrap();
    assert_eq!(
        asked[1].last(),
        Some(&Message::user_seeing(
            format!(
                "{}{}",
                crate::speak_up::LOOK_FULL_NOTE,
                super::super::HEAD_STILL_NOTE
            ),
            &[0xFF, 0xD8, 0xFF]
        ))
    );
}

/// A round's scripted events, again (`net::Result` is not `Clone`).
trait CloneEvents {
    fn clone_events(&self) -> Vec<net::Result<ChatEvent>>;
}

impl CloneEvents for Vec<net::Result<ChatEvent>> {
    fn clone_events(&self) -> Vec<net::Result<ChatEvent>> {
        self.iter()
            .map(|event| match event {
                Ok(ChatEvent::Text(piece)) => text(piece),
                Ok(ChatEvent::Done) => Ok(ChatEvent::Done),
                other => panic!("not scripted here: {other:?}"),
            })
            .collect()
    }
}
