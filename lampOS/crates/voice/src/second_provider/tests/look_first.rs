//! `LAMP_LOOK_BEFORE_WORDS` (lamp-6baf's take-a-look run, 4 Dec 2026):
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
