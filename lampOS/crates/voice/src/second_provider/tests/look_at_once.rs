//! `LAMP_LOOK_SAYS_AT_ONCE` (lamp-6baf, 11 Dec, request 14: the route's own
//! "Let me look." went to the voice 1647 ms after the words, once the forced
//! round's call came). With the switch, a spoken line the look's force makes
//! call `take_a_look` hears the phrase as its round is asked; the model's
//! call goes on as before; the phrase is never said twice; and a round or a
//! look turn that fails after it never ends in silence. Off, as before.
use super::*;

const LINE: &str = "Hey Lamp, what is this?";
const PHRASE: &str = "Let me look.";
/// How long the forced round takes to its first event, as on lamp-6baf.
const ROUND: Duration = Duration::from_millis(1_600);

/// One turn as it went.
#[derive(Debug, Default)]
struct Went {
    /// What was given to the voice, piece by piece, each with when, from the
    /// line's end.
    said: Vec<(String, Duration)>,
    /// The look asked of the coordinator, with why it was dropped if it was.
    looked: Option<Option<String>>,
    /// Whether the turn ended failed.
    failed: bool,
}

impl Went {
    /// Each piece's words, without the space a later piece begins with.
    fn words(&self) -> Vec<&str> {
        self.said.iter().map(|(words, _)| words.trim()).collect()
    }

    fn first_at(&self) -> Duration {
        self.said
            .first()
            .map(|(_, at)| *at)
            .expect("something said")
    }
}

/// An engine looking by its call, its eye always with a picture, with the
/// switch `on` and `LAMP_LOOK_BEFORE_WORDS` as `before_words`.
fn engine_with(script: Arc<Script>, on: bool, before_words: bool) -> Engine {
    let (engine, _, _) = scripted(script);
    engine
        .announcing(false)
        .looking_by_call()
        .looking(Arc::new(|| Ok(vec![0xFF, 0xD8, 0xFF])))
        .looking_before_words(before_words)
        .saying_looks_at_once(on)
}

/// [`LINE`] heard and answered by `chats`, round by round, its first round
/// [`ROUND`] to its first event, forced to look when `forced`.
fn script(forced: bool, chats: Vec<Vec<net::Result<ChatEvent>>>) -> Arc<Script> {
    script_first_after(forced, ROUND, chats)
}

fn script_first_after(
    forced: bool,
    first: Duration,
    chats: Vec<Vec<net::Result<ChatEvent>>>,
) -> Arc<Script> {
    Arc::new(Script {
        heard: Mutex::new([Ok(LINE.to_owned()), Ok("What time is it?".to_owned())].into()),
        chats: Mutex::new(chats.into()),
        round_after: Mutex::new([first].into()),
        forced: forced.then_some(("what is this", LOOK_CALL)),
        ..Script::default()
    })
}

/// The turn in hand, to its end.
async fn turn_went(engine: &mut Engine) -> Went {
    let from = tokio::time::Instant::now();
    let mut went = Went::default();
    loop {
        let event = tokio::time::timeout(Duration::from_secs(60), engine.next())
            .await
            .expect("the turn ends");
        match event {
            ProviderOutput::LookAsked { dropped, .. } => went.looked = Some(dropped),
            ProviderOutput::Transcript {
                request: Some(_),
                text,
                ..
            } if !text.is_empty() => went.said.push((text, from.elapsed())),
            ProviderOutput::TurnComplete { .. } => return went,
            ProviderOutput::TurnFailed { .. } => {
                went.failed = true;
                return went;
            }
            _ => {}
        }
    }
}

/// A spoken line, `request`, to its turn's end.
async fn spoken(engine: &mut Engine, request: u64) -> Went {
    engine.submit(start(request));
    engine.submit(audio(request, 1));
    engine.submit(end(request));
    turn_went(engine).await
}

/// The look's turn the coordinator sends after the spoken line 1.
fn look_turn(request: u64) -> ProviderInput {
    ProviderInput::Written {
        search: false,
        request,
        session: 1,
        privacy_generation: 1,
        text: crate::speak_up::LOOK_FULL_NOTE.into(),
        look: true,
        quoted: false,
        look_of: None,
    }
}

fn look_call() -> net::Result<ChatEvent> {
    Ok(ChatEvent::ToolCalls(vec![call(
        "c1",
        LOOK_CALL,
        json!({"question": "what is this?"}),
    )]))
}

/// Request 14's shape: the forced round calls the look 1.6 s on. With the
/// switch the phrase is said before that round's first event, once, and the
/// call looks as before; with or without `LAMP_LOOK_BEFORE_WORDS`.
#[tokio::test(start_paused = true)]
async fn a_forced_line_hears_the_phrase_as_its_round_is_asked() {
    for before_words in [true, false] {
        let script = script(true, vec![vec![look_call(), Ok(ChatEvent::Done)]]);
        let mut engine = engine_with(script.clone(), true, before_words);
        let went = spoken(&mut engine, 1).await;
        assert_eq!(went.words(), [PHRASE], "{went:?}");
        assert!(went.first_at() < ROUND, "before the round began: {went:?}");
        assert_eq!(went.looked, Some(None), "the call looks: {went:?}");
        assert!(!went.failed);
        assert_eq!(script.asked.lock().unwrap().len(), 1, "no round after it");
    }
}

/// A line the force does not make look, and the switch off, are as before:
/// "Let me look." only once the model's call came.
#[tokio::test(start_paused = true)]
async fn a_line_not_forced_and_the_switch_off_say_it_after_the_call() {
    for (forced, on) in [(false, true), (true, false)] {
        let script = script(forced, vec![vec![look_call(), Ok(ChatEvent::Done)]]);
        let mut engine = engine_with(script, on, true);
        let went = spoken(&mut engine, 1).await;
        assert_eq!(went.words(), [PHRASE], "forced {forced}, on {on}");
        assert!(
            went.first_at() >= ROUND,
            "forced {forced}, on {on}: {went:?}"
        );
        assert_eq!(went.looked, Some(None));
    }
}

/// The model's own "Let me look." beside its call is never a second one:
/// held with `LAMP_LOOK_BEFORE_WORDS`, dropped as a leading look phrase
/// without it.
#[tokio::test(start_paused = true)]
async fn the_rounds_own_phrase_is_never_said_twice() {
    for before_words in [true, false] {
        let script = script(
            true,
            vec![vec![
                text("Let me look. "),
                look_call(),
                Ok(ChatEvent::Done),
            ]],
        );
        let mut engine = engine_with(script, true, before_words);
        let went = spoken(&mut engine, 1).await;
        assert_eq!(went.words(), [PHRASE], "before_words {before_words}");
        assert_eq!(went.looked, Some(None));
    }
}

/// The look turn after the phrase said at once opens with no look phrase of
/// its own (tonight's "Let me look. Let me look."); off, as before.
#[tokio::test(start_paused = true)]
async fn the_look_turn_after_it_does_not_say_it_again() {
    for on in [true, false] {
        let script = script(
            true,
            vec![
                vec![look_call(), Ok(ChatEvent::Done)],
                vec![
                    text("Let me look. "),
                    text("It's a red mug."),
                    Ok(ChatEvent::Done),
                ],
            ],
        );
        let mut engine = engine_with(script, on, true);
        let _ = spoken(&mut engine, 1).await;
        engine.retire_through(1);
        engine.submit(look_turn(2));
        let went = turn_went(&mut engine).await;
        if on {
            assert_eq!(went.words(), ["It's a red mug."], "{went:?}");
        } else {
            assert_eq!(went.words(), [PHRASE, "It's a red mug."], "{went:?}");
        }
    }
}

/// The forced round answers with no look call, with or without
/// `LAMP_LOOK_BEFORE_WORDS`: its words are held (never words before the
/// picture after the phrase, in any language) and the look is asked as the
/// call would ask it; an empty round too.
#[tokio::test(start_paused = true)]
async fn a_round_with_no_look_call_still_looks_after_the_phrase() {
    for before_words in [true, false] {
        for round in [
            vec![text("Sure, let me take a look at it."), Ok(ChatEvent::Done)],
            vec![text("It's a red mug."), Ok(ChatEvent::Done)],
            vec![Ok(ChatEvent::Done)],
        ] {
            let mut engine = engine_with(script(true, vec![round]), true, before_words);
            let went = spoken(&mut engine, 1).await;
            assert_eq!(went.words(), [PHRASE], "{before_words}: {went:?}");
            assert_eq!(
                went.looked,
                Some(None),
                "{before_words}: asked as the call would"
            );
        }
    }
}

/// The forced round not begun in time, or failed before any word: after the
/// phrase it ends in the look, asked as the call would ask it, never in
/// silence or a failed turn. Off, the turn ends unanswered or failed, with
/// nothing said, as before.
#[tokio::test(start_paused = true)]
async fn a_round_that_fails_or_never_begins_ends_in_the_look() {
    let late = || {
        script_first_after(
            true,
            Duration::from_secs(30),
            vec![vec![look_call(), Ok(ChatEvent::Done)]],
        )
    };
    let failed = || script(true, vec![vec![Err(net::Error::Status(503))]]);
    for (name, script) in [("late", late()), ("failed", failed())] {
        let mut engine = engine_with(script, true, true);
        let went = spoken(&mut engine, 1).await;
        assert_eq!(went.words(), [PHRASE], "{name}: {went:?}");
        assert_eq!(went.looked, Some(None), "{name}: the look is asked");
        assert!(!went.failed, "{name}");
    }
    for (name, script) in [("late", late()), ("failed", failed())] {
        let mut engine = engine_with(script, false, true);
        let went = spoken(&mut engine, 1).await;
        assert!(went.said.is_empty(), "{name} off: {went:?}");
        assert_eq!(went.looked, None, "{name} off");
    }
}

/// The look turn after the phrase that fails before any word, or says
/// nothing but a look phrase of its own, says it could not look; off, the
/// one fails in silence and the other says the phrase again, as before.
#[tokio::test(start_paused = true)]
async fn the_look_turn_after_it_never_ends_in_silence() {
    let could_not = || COULD_NOT_LOOK.to_owned();
    for on in [true, false] {
        for (name, look_round) in [
            ("failed", vec![Err(net::Error::Transport("read"))]),
            ("only the phrase", vec![text(PHRASE), Ok(ChatEvent::Done)]),
        ] {
            let script = script(
                true,
                vec![vec![look_call(), Ok(ChatEvent::Done)], look_round],
            );
            let mut engine = engine_with(script, on, true);
            let _ = spoken(&mut engine, 1).await;
            engine.retire_through(1);
            engine.submit(look_turn(2));
            let went = turn_went(&mut engine).await;
            match (on, name) {
                (true, _) => assert_eq!(went.words(), [could_not()], "{name}: {went:?}"),
                (false, "failed") => {
                    assert!(went.said.is_empty() && went.failed, "{name} off: {went:?}");
                }
                (false, _) => assert_eq!(went.words(), [PHRASE], "{name} off: {went:?}"),
            }
        }
    }
}

/// A newer line cutting the forced turn after its phrase: the cut turn says
/// nothing more (no could-not-look into a turn the person took), and the
/// newer line is answered.
#[tokio::test(start_paused = true)]
async fn a_newer_line_after_the_phrase_is_answered() {
    let script = script_first_after(
        true,
        Duration::from_secs(30),
        vec![
            vec![look_call(), Ok(ChatEvent::Done)],
            vec![text("It's noon."), Ok(ChatEvent::Done)],
        ],
    );
    let mut engine = engine_with(script, true, true);
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    loop {
        match tokio::time::timeout(Duration::from_secs(5), engine.next())
            .await
            .expect("the phrase comes")
        {
            ProviderOutput::Transcript {
                request: Some(1),
                text,
                ..
            } if !text.is_empty() => {
                assert_eq!(text, PHRASE);
                break;
            }
            _ => {}
        }
    }
    engine.retire_through(1);
    engine.submit(start(2));
    engine.submit(audio(2, 1));
    engine.submit(end(2));
    let mut said = Vec::new();
    loop {
        match tokio::time::timeout(Duration::from_secs(60), engine.next())
            .await
            .expect("the newer line ends")
        {
            ProviderOutput::Transcript {
                request: Some(request),
                text,
                ..
            } if !text.is_empty() => said.push((request, text)),
            ProviderOutput::TurnComplete { request: 2, .. } => break,
            _ => {}
        }
    }
    assert_eq!(said, [(2, "It's noon.".to_owned())]);
}
