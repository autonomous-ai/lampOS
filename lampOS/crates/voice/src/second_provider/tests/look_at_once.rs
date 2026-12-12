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
    /// Each `LookAtOnce` the route told, by `taken_back`.
    at_once: Vec<bool>,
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
            ProviderOutput::LookAtOnce { taken_back, .. } => went.at_once.push(taken_back),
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
        begins: false,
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
        // The coordinator is told the phrase is this line's, once.
        assert_eq!(went.at_once, [false], "{went:?}");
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
        assert!(went.at_once.is_empty(), "nothing told: {went:?}");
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

/// What `request`'s turn said, piece by piece, and the look it carried
/// (`LookCarried`), through its end.
async fn carried_and_said(
    engine: &mut Engine,
    request: u64,
) -> (Option<(u64, u64, u64)>, Vec<String>) {
    let (mut carried, mut said) = (None, Vec::new());
    loop {
        match tokio::time::timeout(Duration::from_secs(60), engine.next())
            .await
            .expect("the turn ends")
        {
            ProviderOutput::LookCarried {
                request,
                session,
                look,
            } => carried = Some((request, session, look)),
            ProviderOutput::Transcript {
                request: Some(of),
                text,
                ..
            } if of == request && !text.is_empty() => said.push(text.trim().to_owned()),
            ProviderOutput::TurnComplete { request: of, .. }
            | ProviderOutput::TurnFailed { request: of, .. }
                if of == request =>
            {
                return (carried, said);
            }
            _ => {}
        }
    }
}

/// Waits for `request`'s look phrase, said at once.
async fn phrase_of(engine: &mut Engine, request: u64) {
    loop {
        match tokio::time::timeout(Duration::from_secs(5), engine.next())
            .await
            .expect("the phrase comes")
        {
            ProviderOutput::Transcript {
                request: Some(of),
                text,
                ..
            } if of == request && !text.is_empty() => {
                assert_eq!(text, PHRASE);
                return;
            }
            _ => {}
        }
    }
}

/// An engine as [`engine_with`], the switch on, keeping the look's ask
/// (`LAMP_LOOK_TOLD`, on in the product) and parking a look a newer line
/// begins over (`LAMP_LOOK_OUTLASTS_WORDLESS`).
fn engine_parking(script: Arc<Script>) -> Engine {
    engine_with(script, true, true)
        .telling_looks_what_was_said(true)
        .parking_looks_for_wordless_lines(true)
}

/// The independent review's P2, its sequence: A ("Hey Lamp, what is
/// this?") hears its phrase; 0.8 s on, before A's round 1 has called, B
/// ("What time is it?") begins, and the coordinator, which took the phrase
/// as a look its words asked and parked it, holds it for B (`LookHeld`). A's
/// ask was kept as its phrase was said, so B's begin parks it in the route
/// too, and with `LAMP_LOOK_CARRIES_STILL` B carries A's still, A's words
/// its question, and answers both. Before, the route had nothing parked: A
/// was dropped and B answered alone.
#[tokio::test(start_paused = true)]
async fn a_line_that_cuts_in_before_the_call_carries_the_look() {
    const B: &str = "What time is it?";
    let script = script_first_after(
        true,
        Duration::from_secs(30),
        vec![
            vec![look_call(), Ok(ChatEvent::Done)],
            vec![text("It's a red mug, and it's noon."), Ok(ChatEvent::Done)],
        ],
    );
    let mut engine = engine_parking(script.clone())
        .carrying_parked_looks(carried_still(Arc::new(Mutex::new(77))));
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    phrase_of(&mut engine, 1).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    engine.retire_through(1);
    engine.submit(start(2));
    engine.submit(held(2, 1, 77));
    engine.submit(audio(2, 1));
    engine.submit(end(2));
    let (carried, said) = carried_and_said(&mut engine, 2).await;
    assert_eq!(carried, Some((2, 1, 1)), "B carries A's look");
    assert_eq!(
        said.join(" "),
        "It's a red mug, and it's noon.",
        "both answered"
    );
    let asked = script.asked.lock().unwrap();
    assert_eq!(asked.len(), 2, "A's round 1, then B's");
    let last = format!("{:?}", asked.last().unwrap());
    assert!(last.contains("image"), "B goes with A's still: {last}");
    assert!(last.contains(B), "{last}");
    assert!(
        last.contains("what is this?"),
        "A's words its question: {last}"
    );
    drop(asked);
    assert!(engine.shared.look_parked.lock().unwrap().is_none());
}

/// A wordless line (room sound) begun during the forced round 1, with
/// `LAMP_LOOK_OUTLASTS_WORDLESS`: A's look is parked, not let go, and once
/// the line came to no words the coordinator sends A's look turn on
/// (`look_of`): it takes A's ask, says no look phrase of its own, and
/// answers.
#[tokio::test(start_paused = true)]
async fn a_wordless_line_during_round_1_parks_the_look_and_it_resumes() {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(LINE.to_owned()), Ok(String::new())].into()),
        chats: Mutex::new(
            [
                vec![look_call(), Ok(ChatEvent::Done)],
                vec![
                    text("Let me look. "),
                    text("It's a red mug."),
                    Ok(ChatEvent::Done),
                ],
            ]
            .into(),
        ),
        round_after: Mutex::new([Duration::from_secs(30)].into()),
        forced: Some(("what is this", LOOK_CALL)),
        ..Script::default()
    });
    let mut engine = engine_parking(script.clone());
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(end(1));
    phrase_of(&mut engine, 1).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    engine.retire_through(1);
    engine.submit(start(2));
    engine.submit(audio(2, 1));
    engine.submit(end(2));
    let (_, said) = carried_and_said(&mut engine, 2).await;
    assert!(said.is_empty(), "room sound says nothing: {said:?}");
    assert!(
        engine
            .shared
            .look_parked
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|(ask, _)| ask.request == 1),
        "A's look is parked"
    );
    engine.retire_through(2);
    engine.submit(ProviderInput::Written {
        begins: false,
        search: false,
        request: 3,
        session: 1,
        privacy_generation: 1,
        text: crate::speak_up::LOOK_FULL_NOTE.into(),
        look: true,
        quoted: false,
        look_of: Some(1),
    });
    let went = turn_went(&mut engine).await;
    assert_eq!(went.words(), ["It's a red mug."], "{went:?}");
    assert!(engine.shared.look_parked.lock().unwrap().is_none(), "taken");
    assert_eq!(script.asked.lock().unwrap().len(), 2);
}

/// How a refused turn went: its words, whether it asked a look, said the
/// down line (`DownLineSaid`) and failed.
#[derive(Debug, Default)]
struct Refused {
    said: Vec<String>,
    looked: bool,
    down: bool,
    failed: bool,
    /// Each `LookAtOnce` the route told, by `taken_back`.
    at_once: Vec<bool>,
}

/// An engine with the switch on, keeping the look's ask, saying its down
/// lines, rendered ahead.
async fn engine_down(script: Arc<Script>) -> Engine {
    let engine = engine_with(script, true, true)
        .telling_looks_what_was_said(true)
        .saying_when_down(true);
    engine.render_lines();
    tokio::time::timeout(Duration::from_secs(5), async {
        while engine
            .shared
            .down
            .as_ref()
            .unwrap()
            .limit
            .lock()
            .unwrap()
            .is_none()
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the limit line is rendered ahead");
    engine
}

/// A spoken line, `request`, to its turn's end.
async fn refused(engine: &mut Engine, request: u64) -> Refused {
    engine.submit(start(request));
    engine.submit(audio(request, 1));
    engine.submit(end(request));
    let mut went = Refused::default();
    loop {
        match tokio::time::timeout(Duration::from_secs(10), engine.next())
            .await
            .expect("the turn ends")
        {
            ProviderOutput::Transcript {
                request: Some(of),
                text,
                ..
            } if of == request && !text.is_empty() => went.said.push(text.trim().to_owned()),
            ProviderOutput::LookAsked { .. } => went.looked = true,
            ProviderOutput::LookAtOnce {
                request: of,
                taken_back,
            } if of == request => went.at_once.push(taken_back),
            ProviderOutput::DownLineSaid { request: of } if of == request => went.down = true,
            ProviderOutput::TurnFailed { request: of, .. } if of == request => {
                went.failed = true;
                return went;
            }
            ProviderOutput::TurnComplete { request: of, .. } if of == request => return went,
            _ => {}
        }
    }
}

/// The independent review's P3: a usage limit, or a 4xx, on the forced
/// round 1 after its phrase: the refusal's own line is said (the limit's,
/// told to the coordinator), and no look is asked for it: no `LookAsked`,
/// and the ask kept as the phrase was said is taken back. A 5xx still ends
/// in the look ([`a_round_that_fails_or_never_begins_ends_in_the_look`]).
#[tokio::test]
async fn a_refused_round_says_its_refusal_and_asks_no_look() {
    for (name, error) in [
        ("limit", net::Error::UsageLimit(None)),
        ("4xx", net::Error::Status(401)),
    ] {
        let script = script_first_after(true, Duration::ZERO, vec![vec![Err(error)]]);
        let mut engine = engine_down(script.clone()).await;
        let went = refused(&mut engine, 1).await;
        assert_eq!(went.said, [PHRASE], "{name}: {went:?}");
        assert!(!went.looked, "{name}: no look asked for a refused round");
        assert_eq!(
            went.at_once,
            [false, true],
            "{name}: the coordinator told the phrase, then the look taken back"
        );
        assert!(went.failed, "{name}: the turn fails as a refused one does");
        if name == "limit" {
            assert!(went.down, "the limit's line is said and told");
        }
        assert!(
            engine.shared.look_asked.lock().unwrap().is_none(),
            "{name}: its kept ask is taken back"
        );
        assert_eq!(script.asked.lock().unwrap().len(), 1, "{name}");
    }
}

/// Two lines, the run's first not forced to look and the second forced
/// ([`LINE`]), each refused with `error` before any event.
async fn refused_twice(error: fn() -> net::Error) -> (Refused, Refused) {
    let script = Arc::new(Script {
        heard: Mutex::new(
            [
                Ok("Hey Lamp, what time is it?".to_owned()),
                Ok(LINE.to_owned()),
            ]
            .into(),
        ),
        chats: Mutex::new([vec![Err(error())], vec![Err(error())]].into()),
        forced: Some(("what is this", LOOK_CALL)),
        ..Script::default()
    });
    let mut engine = engine_down(script).await;
    let first = refused(&mut engine, 1).await;
    engine.retire_through(1);
    (first, refused(&mut engine, 2).await)
}

/// The second review's P2: a refusal after the phrase whose own line says
/// nothing (the can't-answer line said to the line before, not due again):
/// the lamp says "I couldn't get a good look.", never the phrase and then
/// silence, and asks no look.
#[tokio::test]
async fn a_refusal_saying_nothing_after_the_phrase_says_it_could_not_look() {
    let (first, went) = refused_twice(|| net::Error::Status(401)).await;
    assert!(first.said.is_empty() && first.failed, "{first:?}");
    assert_eq!(
        went.said,
        [PHRASE.to_owned(), COULD_NOT_LOOK.to_owned()],
        "{went:?}"
    );
    assert_eq!(went.at_once, [false, true], "{went:?}");
    assert!(!went.looked);
    assert!(!went.failed, "answered");
}

/// The third review's P3: the usage limit known (its line said to the run's
/// first line) and `LAMP_LIMIT_LOCAL_ASKS` off: a line the force makes look
/// hears no phrase at once, its chat is refused, and it hears nothing more,
/// as #7362 rules for every later ask; never "Let me look." and a
/// could-not-look line.
#[tokio::test]
async fn a_known_limit_says_no_phrase_at_once() {
    let (first, went) = refused_twice(|| net::Error::UsageLimit(None)).await;
    assert!(first.down && first.said.is_empty(), "{first:?}");
    assert!(went.said.is_empty(), "{went:?}");
    assert!(went.at_once.is_empty(), "nothing told: {went:?}");
    assert!(went.down && went.failed, "as #7362 rules: {went:?}");
    assert!(!went.looked);
}

/// The independent review's P3: the look phrase said at once marks only
/// its own line's look. A later line the force does not make look, whose
/// model calls the look, hears "Let me look." after its call, and its look
/// turn's own leading phrase is said, as without the switch.
#[tokio::test(start_paused = true)]
async fn a_later_unforced_look_keeps_its_own_phrase() {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(LINE.to_owned()), Ok("Can you see my pen?".to_owned())].into()),
        chats: Mutex::new(
            [
                vec![look_call(), Ok(ChatEvent::Done)],
                vec![
                    text("Let me look. "),
                    text("It's a red mug."),
                    Ok(ChatEvent::Done),
                ],
                vec![look_call(), Ok(ChatEvent::Done)],
                vec![
                    text("Let me look. "),
                    text("It's a pen."),
                    Ok(ChatEvent::Done),
                ],
            ]
            .into(),
        ),
        round_after: Mutex::new([ROUND].into()),
        forced: Some(("what is this", LOOK_CALL)),
        ..Script::default()
    });
    let mut engine = engine_with(script, true, true);
    let went = spoken(&mut engine, 1).await;
    assert_eq!(went.words(), [PHRASE]);
    assert!(went.first_at() < ROUND, "said at once: {went:?}");
    engine.retire_through(1);
    engine.submit(look_turn(2));
    assert_eq!(turn_went(&mut engine).await.words(), ["It's a red mug."]);
    engine.retire_through(2);
    let went = spoken(&mut engine, 3).await;
    assert_eq!(went.words(), [PHRASE], "after its call: {went:?}");
    engine.retire_through(3);
    engine.submit(look_turn(4));
    let went = turn_went(&mut engine).await;
    assert_eq!(went.words(), [PHRASE, "It's a pen."], "its own: {went:?}");
}

/// The look turn after the phrase said at once that calls the look again
/// with nothing said (its own turn cannot take another): it says it could
/// not look, never silence after the phrase. Off, nothing is said, as
/// before.
#[tokio::test(start_paused = true)]
async fn a_look_turn_calling_the_look_with_nothing_said_says_it_could_not_look() {
    for on in [true, false] {
        let script = script(
            true,
            vec![
                vec![look_call(), Ok(ChatEvent::Done)],
                vec![look_call(), Ok(ChatEvent::Done)],
            ],
        );
        let mut engine = engine_with(script, on, true);
        let _ = spoken(&mut engine, 1).await;
        engine.retire_through(1);
        engine.submit(look_turn(2));
        let went = turn_went(&mut engine).await;
        if on {
            assert_eq!(went.words(), [COULD_NOT_LOOK], "{went:?}");
        } else {
            assert!(went.said.is_empty(), "off: {went:?}");
        }
    }
}

/// The second review's P3: the look turn's answer still held by the watch
/// for its own look phrase as its round ends (an opening that may yet be
/// one, "Let me take a") goes through that watch at the round's end
/// (`look_at_once::LookSaid::finish`) and is said, not lost to "I couldn't
/// get a good look."
#[tokio::test(start_paused = true)]
async fn a_look_turns_words_held_to_its_rounds_end_are_said() {
    let script = script(
        true,
        vec![
            vec![look_call(), Ok(ChatEvent::Done)],
            vec![text("Let me take a"), Ok(ChatEvent::Done)],
        ],
    );
    let mut engine = engine_with(script, true, true);
    let _ = spoken(&mut engine, 1).await;
    engine.retire_through(1);
    engine.submit(look_turn(2));
    let went = turn_went(&mut engine).await;
    assert_eq!(went.words(), ["Let me take a"], "{went:?}");
}
