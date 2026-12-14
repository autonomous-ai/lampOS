//! `LAMP_SECOND_NAME_CARRIES`: a line that is only the lamp's name waits for
//! the line after it, which is then said by it. In a played round on
//! lamp-4ace on 22 Oct, "Lamp, I need a gift for my sister … What should I
//! get her?" with a pause after "Lamp," came as pieces: the name's piece
//! (heard as "Life." or "Louvre,", or as the name with more) was held, as a
//! short sound or as said to nobody, and each piece after it as said to
//! nobody, so the whole request was lost.
use super::*;

/// A coordinator call is not a words-rule acceptance. Neither the joined
/// name nor the held-name look may admit a following line when both lines
/// are rejected by the real words rule and no conversation has opened.
#[tokio::test(start_paused = true)]
async fn a_words_rule_refused_called_name_does_not_admit_the_next_line() {
    use crate::second_provider::{name_rule, name_ruler, worker::Heeding};
    let _one = crate::provider_worker::tests::one_thread();
    let mut outcomes = Vec::new();
    for (looks, joined) in [(false, true), (true, true), (false, false), (true, false)] {
        let played = script(&["OK Lamp.", "What time is it?"]);
        let rule = Arc::new(name_ruler::Ruler::unread(name_rule::Bars::FROZEN));
        rule.step(NAME_HEARD_US, 0.95);
        let mut heeding = Heeding::new(true, false, None, None);
        heeding.as_the_only_voice(true, false);
        heeding.hearing_only_said_to_me();
        heeding.taking_simple_calls();
        heeding.ruling_by_name_words(Arc::clone(&rule));
        let heeding = Arc::new(Mutex::new(heeding));
        let heed = Arc::clone(&heeding);
        let kept = Arc::clone(&heeding);
        let verdicts = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&verdicts);
        let (engine, now) = lamp_said(
            &played,
            true,
            &Judged::default(),
            Some(if joined {
                ONE_FACE
            } else {
                Joined::Not("two voices".to_owned())
            }),
            &Kept::default(),
        );
        let mut engine = engine
            .taking_simple_calls()
            .judging_call_words(true)
            .joining_a_called_names_line(true)
            .looking_at_its_name(looks)
            .ruling_by_name_words(Arc::clone(&rule))
            .heeding(Arc::new(move |request, window, words, continues, lead| {
                let verdict = heed
                    .lock()
                    .unwrap()
                    .heed_led(request, window, words, continues, lead);
                seen.lock().unwrap().push((request, verdict));
                verdict
            }))
            .judging_kept_lines(Arc::new(move |request, window, words| {
                kept.lock().unwrap().simple_lets_out(request, window, words)
            }));
        say_the_name(&mut engine, true, true);
        let gap = Duration::from_millis(2_000);
        tokio::time::sleep(gap).await;
        *now.lock().unwrap() += gap;
        assert_eq!(
            rule.rule(1, NAME_READ_US),
            Some((0.95, Err(name_rule::Refused::OkLamp)))
        );
        engine.submit(start(2));
        engine.submit(audio_at(2, NAME_READ_US + 2_000_000));
        engine.submit(ended(2, false));
        turn_within(&mut engine, Duration::from_secs(8)).await;
        assert!(verdicts.lock().unwrap().contains(&(2, Some(SIMPLE_HELD))));
        outcomes.push((looks, joined, asked(&played).len()));
        *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    }
    assert!(
        outcomes.iter().all(|(_, _, asks)| *asks == 0),
        "{outcomes:?}"
    );
}

/// Accepted raw name words still open a joined line. A distinct successor
/// with an independent accepted call opens after a refused name too.
#[tokio::test(start_paused = true)]
async fn words_rule_keeps_accepted_joined_and_independent_calls() {
    use crate::second_provider::{name_rule, name_ruler, worker::Heeding};
    let _one = crate::provider_worker::tests::one_thread();
    let mut outcomes = Vec::new();
    for (looks, joined) in [(false, true), (true, true), (false, false), (true, false)] {
        let first = if joined { "Hey Lamp." } else { "OK Lamp." };
        let second = if joined {
            "What time is it?"
        } else {
            "Hey Lamp, what time is it?"
        };
        let played = script(&[first, second]);
        let rule = Arc::new(name_ruler::Ruler::unread(name_rule::Bars::FROZEN));
        rule.step(NAME_HEARD_US, 0.95);
        let mut heeding = Heeding::new(true, false, None, None);
        heeding.as_the_only_voice(true, false);
        heeding.hearing_only_said_to_me();
        heeding.taking_simple_calls();
        heeding.ruling_by_name_words(Arc::clone(&rule));
        let heeding = Arc::new(Mutex::new(heeding));
        let heed = Arc::clone(&heeding);
        let kept = Arc::clone(&heeding);
        let verdicts = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&verdicts);
        let (engine, now) = lamp_said(
            &played,
            true,
            &Judged::default(),
            Some(if joined {
                ONE_FACE
            } else {
                Joined::Not("two voices".to_owned())
            }),
            &Kept::default(),
        );
        let mut engine = engine
            .taking_simple_calls()
            .judging_call_words(true)
            .joining_a_called_names_line(true)
            .looking_at_its_name(looks)
            .ruling_by_name_words(Arc::clone(&rule))
            .heeding(Arc::new(move |request, window, words, continues, lead| {
                let verdict = heed
                    .lock()
                    .unwrap()
                    .heed_led(request, window, words, continues, lead);
                seen.lock().unwrap().push((request, verdict));
                verdict
            }))
            .judging_kept_lines(Arc::new(move |request, window, words| {
                kept.lock().unwrap().simple_lets_out(request, window, words)
            }));
        say_the_name(&mut engine, true, true);
        let gap = Duration::from_millis(2_000);
        tokio::time::sleep(gap).await;
        *now.lock().unwrap() += gap;
        assert_eq!(rule.rule(1, NAME_READ_US).unwrap().1.is_ok(), joined);
        if !joined {
            rule.step(NAME_READ_US + 2_100_000, 0.95);
        }
        engine.submit(start(2));
        engine.submit(audio_at(2, NAME_READ_US + 2_000_000));
        engine.submit(ended(2, false));
        turn_within(&mut engine, Duration::from_secs(8)).await;
        assert!(verdicts.lock().unwrap().contains(&(2, None)));
        outcomes.push((looks, joined, asked(&played).len()));
        *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    }
    assert!(
        outcomes.iter().all(|(_, _, asks)| *asks == 1),
        "{outcomes:?}"
    );
}

/// Product and below-detector-bar controls for the refused-name fixture.
/// The producer gate is covered in lamp-name; no Called is injected below it.
#[tokio::test(start_paused = true)]
async fn refused_name_product_and_under_bar_controls() {
    use crate::second_provider::{name_rule, name_ruler, worker::Heeding};
    let _one = crate::provider_worker::tests::one_thread();
    let mut outcomes = Vec::new();
    for (words_rule, score, called, expected) in [
        (false, 0.95, true, 1),
        (false, 0.3, false, 0),
        (true, 0.3, false, 0),
    ] {
        let (looks, joined) = (true, true);
        let played = script(&["OK Lamp.", "What time is it?"]);
        let rule = Arc::new(name_ruler::Ruler::unread(name_rule::Bars::FROZEN));
        rule.step(NAME_HEARD_US, score);
        let mut heeding = Heeding::new(true, false, None, None);
        heeding.as_the_only_voice(true, false);
        heeding.hearing_only_said_to_me();
        heeding.taking_simple_calls();
        if words_rule {
            heeding.ruling_by_name_words(Arc::clone(&rule));
        }
        let heeding = Arc::new(Mutex::new(heeding));
        let heed = Arc::clone(&heeding);
        let kept = Arc::clone(&heeding);
        let verdicts = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&verdicts);
        let (engine, now) = lamp_said(
            &played,
            true,
            &Judged::default(),
            Some(if joined {
                ONE_FACE
            } else {
                Joined::Not("two voices".to_owned())
            }),
            &Kept::default(),
        );
        let engine = engine
            .taking_simple_calls()
            .judging_call_words(true)
            .joining_a_called_names_line(true)
            .looking_at_its_name(looks)
            .heeding(Arc::new(move |request, window, words, continues, lead| {
                let verdict = heed
                    .lock()
                    .unwrap()
                    .heed_led(request, window, words, continues, lead);
                seen.lock().unwrap().push((request, verdict));
                verdict
            }))
            .judging_kept_lines(Arc::new(move |request, window, words| {
                kept.lock().unwrap().simple_lets_out(request, window, words)
            }));
        let mut engine = if words_rule {
            engine.ruling_by_name_words(Arc::clone(&rule))
        } else {
            engine
        };
        say_the_name(&mut engine, called, true);
        let gap = Duration::from_millis(2_000);
        tokio::time::sleep(gap).await;
        *now.lock().unwrap() += gap;
        if words_rule {
            assert_eq!(
                rule.rule(1, NAME_READ_US),
                Some((score, Err(name_rule::Refused::OkLamp)))
            );
        }
        engine.submit(start(2));
        engine.submit(audio_at(2, NAME_READ_US + 2_000_000));
        engine.submit(ended(2, false));
        turn_within(&mut engine, Duration::from_secs(8)).await;
        assert!(verdicts.lock().unwrap().contains(&(2, Some(SIMPLE_HELD))));
        outcomes.push((words_rule, score, called, asked(&played).len(), expected));
        *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    }
    assert!(
        outcomes
            .iter()
            .all(|(_, _, _, asks, expected)| asks == expected),
        "{outcomes:?}"
    );
}

/// When the first sound of the name's line was read, by this process's
/// clock, and when the name was heard in it, as `lamp-name` dates it.
const NAME_READ_US: u64 = 1_000_000;
const NAME_HEARD_US: u64 = 1_100_000;

/// What the rule was asked of each line: its request, window and words.
type Judged = Arc<Mutex<Vec<(u64, (u64, u64), String)>>>;
/// Each line kept for the one-speaker check before it was judged: its
/// request and window.
type Kept = Arc<Mutex<Vec<(u64, (u64, u64))>>>;

/// One face seen speaking both, as the rule would say it.
const ONE_FACE: Joined = Joined::Same("one face seen speaking both");

/// [`lamp_said`], one person shown to have said both.
fn lamp(script: &Arc<Script>, on: bool, judged: &Judged) -> (Engine, Arc<Mutex<Instant>>) {
    lamp_said(script, on, judged, Some(ONE_FACE), &Kept::default())
}

/// The engine as the lamp runs it: short sounds checked, the switch as
/// given, a rule that holds a line whose words don't begin with the name,
/// and `said` for whether one person said the name and the line after it
/// (none: nothing tells it). The name note is the worker's own reading of
/// it (`worker::Heeding::note_the_name`): given when the rule's window for
/// the line takes in the name's hearing.
fn lamp_said(
    script: &Arc<Script>,
    on: bool,
    judged: &Judged,
    said: Option<Joined>,
    kept: &Kept,
) -> (Engine, Arc<Mutex<Instant>>) {
    let (engine, _, now) = scripted(script.clone());
    let seen = judged.clone();
    let windows = judged.clone();
    let mut engine = engine.checking_sounds(true).carrying_the_name(on);
    if let Some(said) = said {
        let kept = kept.clone();
        engine = engine.telling_one_speaker(
            Arc::new(move |_, _| said.clone()),
            Arc::new(move |request, window| kept.lock().unwrap().push((request, window))),
        );
    }
    let engine = engine
        .heeding(Arc::new(move |request, window, words, _, _| {
            seen.lock()
                .unwrap()
                .push((request, window, words.to_owned()));
            (!crate::attention::begins_with_the_name(words))
                .then_some(crate::attention::NOT_SPOKEN_TO)
        }))
        .noting_the_name(Arc::new(move |request| {
            windows
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|(judged, _, _)| *judged == request)
                .filter(|(_, (began, ended), _)| {
                    *began <= NAME_HEARD_US + crate::called::BEFORE_US && NAME_HEARD_US <= *ended
                })
                .map(|_| crate::called::NOTE)
        }));
    (engine, now)
}

fn script(heard: &[&str]) -> Arc<Script> {
    Arc::new(Script {
        heard: Mutex::new(heard.iter().map(|line| Ok((*line).to_owned())).collect()),
        chats: Mutex::new(
            heard
                .iter()
                .map(|_| vec![text("Yes?"), Ok(ChatEvent::Done)])
                .collect(),
        ),
        ..Script::default()
    })
}

/// A line's sound, first read at `at_us`.
fn audio_at(request: u64, at_us: u64) -> ProviderInput {
    ProviderInput::Audio {
        request,
        privacy_generation: 1,
        sequence: 1,
        read_completed_at_us: at_us,
        samples: vec![0; lamp_audio::CAPTURE_SAMPLES],
    }
}

fn ended(request: u64, sound: bool) -> ProviderInput {
    ProviderInput::End {
        request,
        privacy_generation: 1,
        sound,
        cut_in: false,
    }
}

/// The name's line: its sound, the coordinator's `Called` when `called`,
/// and its end, marked as a short sound when `sound`.
fn say_the_name(engine: &mut Engine, called: bool, sound: bool) {
    engine.submit(start(1));
    engine.submit(audio_at(1, NAME_READ_US));
    if called {
        engine.submit(ProviderInput::Called {
            request: 1,
            privacy_generation: 1,
        });
    }
    engine.submit(ended(1, sound));
}

/// The line after it, `after` its end on both clocks: the runtime's and
/// the engine's, which the kept sound reads.
async fn say_after(engine: &mut Engine, now: &Arc<Mutex<Instant>>, after: Duration) {
    tokio::time::sleep(after).await;
    *now.lock().unwrap() += after;
    engine.submit(start(2));
    engine.submit(audio_at(2, NAME_READ_US + after.as_micros() as u64));
    engine.submit(ended(2, false));
}

fn asked(script: &Script) -> Vec<Vec<Message>> {
    script.asked.lock().unwrap().clone()
}

fn last_words(asked: &[Message]) -> Option<&Message> {
    asked.last()
}

/// "Lamp." and a line the rule would hold, begun 1.2 s after its end: the
/// line is let out as said by the name, judged with the name's window and
/// told the name note, and the name itself gets no answer. At 1.2 s the
/// name's words already begin the line (the kept sound, `KeptSound`); at
/// 2 s, past its 1.5 s, this route puts them before it. A name misheard,
/// with the coordinator's `Called`, carries the same, "Lamp, " before the
/// line; and so does the name with more, its words before the line.
#[tokio::test(start_paused = true)]
async fn a_line_after_the_lamps_name_alone_is_said_by_it() {
    let note = Message::system(crate::called::NOTE);
    for (name, called, after, asked_as) in [
        ("Lamp.", false, 1_200, "Lamp. I need a gift for my sister."),
        ("Lamp.", false, 2_000, "Lamp. I need a gift for my sister."),
        (
            "Hey lamp",
            false,
            2_000,
            "Hey lamp I need a gift for my sister.",
        ),
        ("Life.", true, 1_200, "Lamp, I need a gift for my sister."),
        ("Louvre,", true, 2_400, "Lamp, I need a gift for my sister."),
        (
            "Lamp. So",
            true,
            2_000,
            "Lamp. So I need a gift for my sister.",
        ),
    ] {
        let played = script(&[name, "I need a gift for my sister."]);
        let judged = Judged::default();
        let (mut engine, now) = lamp(&played, true, &judged);
        say_the_name(&mut engine, called, true);
        say_after(&mut engine, &now, Duration::from_millis(after)).await;
        let heard = turn(&mut engine).await;
        assert_eq!(
            heard.last().unwrap(),
            "complete",
            "{name} {after}: {heard:?}"
        );
        let asked = asked(&played);
        assert_eq!(asked.len(), 1, "{name} {after}: the name got no answer");
        assert_eq!(
            last_words(&asked[0]),
            Some(&Message::user(asked_as)),
            "{name} {after}"
        );
        assert!(asked[0].contains(&note), "{name} {after}: {:?}", asked[0]);
        assert!(
            !asked[0].contains(&Message::system(crate::provider_worker::CALLED_NOTE)),
            "{name} {after}: not asked as a call"
        );
        let judged = judged.lock().unwrap().clone();
        assert_eq!(judged.len(), 1, "{name} {after}: the name is never judged");
        let (request, (began, _), words) = &judged[0];
        assert_eq!((*request, *began), (2, NAME_READ_US), "{name} {after}");
        assert_eq!(words, asked_as, "{name} {after}");
    }
    // Both lines are kept for the one-speaker check, each with its own
    // window, the name's first.
    let played = script(&["Lamp.", "I need a gift for my sister."]);
    let (judged, kept) = (Judged::default(), Kept::default());
    let (mut engine, now) = lamp_said(&played, true, &judged, Some(ONE_FACE), &kept);
    say_the_name(&mut engine, false, true);
    say_after(&mut engine, &now, Duration::from_millis(2_000)).await;
    turn(&mut engine).await;
    assert_eq!(
        kept.lock().unwrap().clone(),
        [
            (1, (NAME_READ_US, NAME_READ_US)),
            (2, (NAME_READ_US + 2_000_000, NAME_READ_US + 2_000_000))
        ]
    );
}

/// "Lamp." alone, or "Hey Lamp", and nothing after: answered as a call,
/// told so ([`crate::provider_worker::CALLED_NOTE`]), no sooner than 2.5 s
/// after its end, and never held as the short sound its end marks. So is a
/// line the coordinator heard as the name (`Called`): a name misheard as a
/// short word, or none, is asked as the name; more words as they are.
#[tokio::test(start_paused = true)]
async fn the_lamps_name_alone_is_answered_as_a_call_after_the_wait() {
    let called = Message::system(crate::provider_worker::CALLED_NOTE);
    for (name, coordinator_called, asked_as) in [
        ("Lamp.", false, "Lamp."),
        ("hey, LAMP!", false, "hey, LAMP!"),
        ("Lamp", true, "Lamp"),
        ("Life.", true, super::super::CALLED_WORDS),
        ("Month.", true, super::super::CALLED_WORDS),
        ("", true, super::super::CALLED_WORDS),
        ("Lamp. So", true, "Lamp. So"),
    ] {
        let alone = script(&[name]);
        let judged = Judged::default();
        let (mut engine, _) = lamp(&alone, true, &judged);
        say_the_name(&mut engine, coordinator_called, true);
        tokio::time::sleep(Duration::from_millis(2_400)).await;
        assert!(asked(&alone).is_empty(), "{name:?}: still waiting at 2.4 s");
        assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
        let asked = asked(&alone);
        assert_eq!(asked.len(), 1, "{name:?}");
        assert_eq!(asked[0][asked[0].len() - 2], called, "{name:?}");
        assert_eq!(last_words(&asked[0]), Some(&Message::user(asked_as)));
    }
}

/// A short sound that doesn't begin with the name is still held at once
/// without the coordinator's `Called`: a sound, a word that isn't the name,
/// "So I"; and a line that begins with the name and goes on past 3 words
/// is answered at once, no wait.
#[tokio::test(start_paused = true)]
async fn a_short_sound_that_is_no_name_is_still_held() {
    for (heard, called, sound) in [
        ("Hmm.", false, true),
        ("Life.", false, true),
        ("So I", false, true),
    ] {
        let held = script(&[heard]);
        let judged = Judged::default();
        let (mut engine, _) = lamp(&held, true, &judged);
        say_the_name(&mut engine, called, sound);
        assert_eq!(
            turn_within(&mut engine, Duration::from_millis(100))
                .await
                .last()
                .unwrap(),
            "complete",
            "{heard}: no wait"
        );
        assert!(asked(&held).is_empty(), "{heard}");
    }
    let asks = script(&["Lamp, what time is it?"]);
    let judged = Judged::default();
    let (mut engine, _) = lamp(&asks, true, &judged);
    say_the_name(&mut engine, false, false);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(asked(&asks).len(), 1, "asked at once");
    turn(&mut engine).await;
}

/// A short line begun with the name ("Lamp. So", held as a short sound in
/// the played round, the rest of the request then held for no name) waits
/// as the name alone does: the rest, 1.0 s later, is asked as one named
/// line, the short line's words before its own. With nothing after it, the
/// short line is answered as it is, not as a call. "So I", with no name
/// and no `Called`, is held at once as before, and so is the rest.
#[tokio::test(start_paused = true)]
async fn a_short_line_begun_with_the_name_carries_it_too() {
    let played = script(&["Lamp. So", "I have a meeting at three, any tips?"]);
    let judged = Judged::default();
    let (mut engine, now) = lamp(&played, true, &judged);
    say_the_name(&mut engine, false, true);
    say_after(&mut engine, &now, Duration::from_millis(1_000)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let asked_once = asked(&played);
    assert_eq!(asked_once.len(), 1, "the short line got no answer");
    assert_eq!(
        last_words(&asked_once[0]),
        Some(&Message::user(
            "Lamp. So I have a meeting at three, any tips?"
        ))
    );
    assert!(asked_once[0].contains(&Message::system(crate::called::NOTE)));
    let judged = judged.lock().unwrap().clone();
    assert_eq!(judged.len(), 1, "the short line is never judged");
    assert_eq!((judged[0].0, (judged[0].1).0), (2, NAME_READ_US));
    // Nothing after it: answered as it is, no sooner than 2.5 s.
    let alone = script(&["Lamp, can"]);
    let judged = Judged::default();
    let (mut engine, _) = lamp(&alone, true, &judged);
    say_the_name(&mut engine, false, true);
    tokio::time::sleep(Duration::from_millis(2_400)).await;
    assert!(asked(&alone).is_empty(), "still waiting at 2.4 s");
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let asked_alone = asked(&alone);
    assert_eq!(
        last_words(&asked_alone[0]),
        Some(&Message::user("Lamp, can"))
    );
    assert!(
        !asked_alone[0].contains(&Message::system(crate::provider_worker::CALLED_NOTE)),
        "not a call"
    );
    // No name, no `Called`: as before.
    let played = script(&["So I", "have a meeting at three, any tips?"]);
    let judged = Judged::default();
    let (mut engine, now) = lamp(&played, true, &judged);
    say_the_name(&mut engine, false, true);
    assert_eq!(
        turn_within(&mut engine, Duration::from_millis(100))
            .await
            .last()
            .unwrap(),
        "complete",
        "held at once"
    );
    say_after(&mut engine, &now, Duration::from_millis(1_000)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    assert!(asked(&played).is_empty());
    let judged = judged.lock().unwrap().clone();
    assert_eq!(
        judged
            .last()
            .map(|(request, (began, _), words)| (*request, *began, words.as_str())),
        Some((
            2,
            NAME_READ_US + 1_000_000,
            "have a meeting at three, any tips?"
        ))
    );
}

/// The name answered as a call once its wait is over: a line begun 3 s
/// after its end is not said by it, and the rule holds it as its own.
#[tokio::test(start_paused = true)]
async fn a_line_past_the_wait_is_not_said_by_the_name() {
    let played = script(&["Lamp.", "I need a gift for my sister."]);
    let judged = Judged::default();
    let (mut engine, now) = lamp(&played, true, &judged);
    say_the_name(&mut engine, false, true);
    tokio::time::sleep(Duration::from_millis(2_400)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    say_after(&mut engine, &now, Duration::from_millis(600)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let asked = asked(&played);
    assert_eq!(asked.len(), 1, "only the call: {asked:?}");
    assert_eq!(last_words(&asked[0]), Some(&Message::user("Lamp.")));
    let judged = judged.lock().unwrap().clone();
    assert_eq!(
        judged
            .last()
            .map(|(request, (began, _), words)| (*request, *began, words.as_str())),
        Some((2, NAME_READ_US + 600_000, "I need a gift for my sister."))
    );
}

/// Not in another session, nor after a stop: the newer line drops the
/// name's request, as any newer line does, and is judged as its own.
#[tokio::test(start_paused = true)]
async fn a_name_is_never_carried_across_sessions_or_a_stop() {
    for (session, after_stop) in [(2, false), (1, true)] {
        let played = script(&["Lamp.", "I need a gift for my sister."]);
        let judged = Judged::default();
        let (mut engine, now) = lamp(&played, true, &judged);
        say_the_name(&mut engine, false, true);
        tokio::time::sleep(Duration::from_millis(2_000)).await;
        *now.lock().unwrap() += Duration::from_millis(2_000);
        engine.submit(ProviderInput::Start {
            request: 2,
            session,
            privacy_generation: 1,
            continues: false,
            continues_cut_off: false,
            over_the_lamp: false,
            after_stop,
            follows_on: false,
            over_the_lamps_voice: false,
            heard_of_cut: None,
            soft_lead_us: 0,
        });
        engine.submit(audio_at(2, 3_000_000));
        engine.submit(ended(2, false));
        assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
        assert!(asked(&played).is_empty(), "{session} {after_stop}");
    }
}

/// Not without a sign of one speaker (El's P1s): two faces, two voices,
/// a busy or unknown room with nothing else, or no rule to tell it. The
/// line after the name is judged as its own, with its own words and
/// window, and held as it would be; the name, dropped by it, is answered
/// in its held place as words cut short are, as the name ("Lamp." for a
/// name misheard).
#[tokio::test(start_paused = true)]
async fn a_name_carries_only_on_a_sign_of_one_speaker() {
    for (name, called, said, asked_as) in [
        (
            "Lamp.",
            false,
            Some(Joined::Not("two faces were seen speaking them".to_owned())),
            Some("Lamp."),
        ),
        (
            "Life.",
            true,
            Some(Joined::Not("two voices (cosine 0.12)".to_owned())),
            Some("Lamp."),
        ),
        ("Lamp. So", false, None, Some("Lamp. So")),
        (
            "Lamp.",
            false,
            Some(Joined::NoSecond("no sign of a second person".to_owned())),
            None,
        ),
    ] {
        let played = script(&[name, "I need a gift for my sister."]);
        let judged = Judged::default();
        let (mut engine, now) = lamp_said(&played, true, &judged, said.clone(), &Kept::default());
        say_the_name(&mut engine, called, true);
        say_after(&mut engine, &now, Duration::from_millis(2_000)).await;
        assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
        let judged = judged.lock().unwrap().clone();
        let asked = asked(&played);
        match asked_as {
            Some(asked_as) => {
                assert_eq!(
                    judged.last().map(|(request, (began, _), words)| (
                        *request,
                        *began,
                        words.as_str()
                    )),
                    Some((2, NAME_READ_US + 2_000_000, "I need a gift for my sister.")),
                    "{name} {said:?}: judged as its own"
                );
                assert_eq!(asked.len(), 1, "{name} {said:?}");
                assert_eq!(
                    last_words(&asked[0]),
                    Some(&Message::user(asked_as)),
                    "{name} {said:?}: the name in the held line's place"
                );
                // It is told words came after it, never which, and asks.
                assert!(
                    asked[0].contains(&Message::system(
                        crate::second_provider::worker::NAME_THEN_HELD
                    )),
                    "{name} {said:?}: told words came after the name"
                );
                assert!(
                    !asked[0]
                        .iter()
                        .any(|message| format!("{message:?}").contains("gift for my sister")),
                    "{name} {said:?}: the held words are never told"
                );
            }
            None => {
                assert_eq!(
                    last_words(&asked[0]),
                    Some(&Message::user("Lamp. I need a gift for my sister.")),
                    "no sign of a second person, as the rule says it in a quiet room"
                );
                assert!(
                    !asked[0].contains(&Message::system(
                        crate::second_provider::worker::NAME_THEN_HELD
                    )),
                    "carried: nothing was held"
                );
            }
        }
    }
}

/// `LAMP_SIMPLE_CALL` (the product owner: the words decide nothing). On
/// lamp-dbda (28 Nov 08:18, lamp-name stopped) "Lamp." with no hearing of
/// lamp-name's, and nothing the lamp said within 20 s, was answered in the
/// place of the line after it, held as not shown said by it; the lamp's
/// answer opened its window and played clips chained in through it for two
/// hours. A name is answered in a held line's place only when the one rule
/// lets the name's own line out, judged with its own window: with no
/// hearing, nothing is answered, no words are told and no window opens;
/// with lamp-name's hearing at its start, the name is still answered there.
#[tokio::test(start_paused = true)]
async fn with_simple_call_a_name_is_answered_in_a_held_place_only_when_its_line_is_let_out() {
    for heard_the_name in [false, true] {
        let played = script(&["Lamp.", "I need a gift for my sister."]);
        let judged = Judged::default();
        let (engine, now) = lamp_said(
            &played,
            true,
            &judged,
            Some(Joined::Not(
                "no voice check, and no one face was seen speaking both".to_owned(),
            )),
            &Kept::default(),
        );
        let kept: Arc<Mutex<Vec<(u64, u64, String)>>> = Arc::default();
        let asked_kept = kept.clone();
        let said: Arc<Mutex<Vec<u64>>> = Arc::default();
        let seen = said.clone();
        let mut engine = engine
            .taking_simple_calls()
            .judging_kept_lines(Arc::new(move |request, (began, _), words| {
                asked_kept
                    .lock()
                    .unwrap()
                    .push((request, began, words.to_owned()));
                heard_the_name
            }))
            .telling_what_it_did(Arc::new(move |did| {
                if let Did::Said(request, _) = did {
                    seen.lock().unwrap().push(request);
                }
            }));
        say_the_name(&mut engine, false, true);
        say_after(&mut engine, &now, Duration::from_millis(2_000)).await;
        assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
        let asked = asked(&played);
        let said = said.lock().unwrap().clone();
        if !heard_the_name {
            assert!(asked.is_empty(), "nothing answered: {asked:?}");
            assert!(said.is_empty(), "no words told, no window: {said:?}");
        }
        assert_eq!(
            *kept.lock().unwrap(),
            [(1, NAME_READ_US, "Lamp.".to_owned())],
            "{heard_the_name}: the name's own line judged by the rule"
        );
        if heard_the_name {
            assert_eq!(asked.len(), 1, "a call: {asked:?}");
            assert_eq!(
                last_words(&asked[0]),
                Some(&Message::user("Lamp.")),
                "the name in the held line's place"
            );
            assert!(!said.is_empty(), "its answer is the lamp's words");
        }
    }
}

/// `LAMP_SIMPLE_CALL` with no rule installed to judge a kept line (the
/// Reviewer-lead's P3 on #8892: a judge dropped by a builder that came too
/// late would let kept names pass again): it fails closed. "Lamp.", then a
/// line held as not shown said by it, answers nothing and tells no words.
#[tokio::test(start_paused = true)]
async fn with_simple_call_and_no_judge_a_kept_name_is_never_answered_in_a_held_place() {
    let played = script(&["Lamp.", "I need a gift for my sister."]);
    let judged = Judged::default();
    let (engine, now) = lamp_said(
        &played,
        true,
        &judged,
        Some(Joined::Not(
            "no voice check, and no one face was seen speaking both".to_owned(),
        )),
        &Kept::default(),
    );
    let said: Arc<Mutex<Vec<u64>>> = Arc::default();
    let seen = said.clone();
    let mut engine = engine
        .taking_simple_calls()
        .telling_what_it_did(Arc::new(move |did| {
            if let Did::Said(request, _) = did {
                seen.lock().unwrap().push(request);
            }
        }));
    say_the_name(&mut engine, false, true);
    say_after(&mut engine, &now, Duration::from_millis(2_000)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let asked = asked(&played);
    assert!(asked.is_empty(), "nothing answered: {asked:?}");
    let said = said.lock().unwrap().clone();
    assert!(said.is_empty(), "no words told, no window: {said:?}");
}

/// El's P2: the coordinator's call whose words are not back when the next
/// line begins is kept running for them, its newer owner's authority
/// retiring it first or not, and the line is said by it once they come
/// within 2.5 s of its end. The call itself says nothing. Words later than
/// that carry nothing, and the line is judged as its own.
#[tokio::test(start_paused = true)]
async fn a_calls_words_back_after_the_next_line_began_still_carry() {
    for (retired, back_after, carried) in
        [(false, 600, true), (true, 600, true), (true, 3_000, false)]
    {
        let played = Arc::new(Script {
            finish_after: Some(Duration::from_millis(back_after)),
            ..Arc::into_inner(script(&["Life.", "I need a gift for my sister."])).unwrap()
        });
        let judged = Judged::default();
        let (mut engine, now) = lamp(&played, true, &judged);
        say_the_name(&mut engine, true, true);
        tokio::time::sleep(Duration::from_millis(300)).await;
        *now.lock().unwrap() += Duration::from_millis(300);
        if retired {
            engine.retire_through(1);
        }
        engine.submit(start(2));
        engine.submit(audio_at(2, NAME_READ_US + 300_000));
        engine.submit(ended(2, false));
        let heard = turn_within(&mut engine, Duration::from_secs(5)).await;
        assert_eq!(heard.last().unwrap(), "complete", "{retired} {back_after}");
        assert!(
            !heard.iter().any(|label| label == "heard:Life."),
            "{retired} {back_after}: the call says nothing: {heard:?}"
        );
        let asked = asked(&played);
        if carried {
            assert_eq!(asked.len(), 1, "{retired} {back_after}");
            assert_eq!(
                last_words(&asked[0]),
                Some(&Message::user("Lamp, I need a gift for my sister.")),
                "{retired} {back_after}"
            );
            let judged = judged.lock().unwrap().clone();
            assert_eq!((judged[0].0, (judged[0].1).0), (2, NAME_READ_US));
        } else {
            assert!(asked.is_empty(), "{retired} {back_after}: {asked:?}");
        }
    }
}

/// #9697, Core Loop's case (c7613845236): the coordinator's call, its words
/// still out on a slow link, then a line with no words 3 s after it, past
/// the call's 2.5 s; the call's words back 6 s after it. The call is
/// answered once, in the wordless line's place. A line with words of its own
/// there is judged as its own, and the late words go nowhere.
#[tokio::test(start_paused = true)]
async fn a_calls_words_back_late_go_to_a_wordless_line_after_it_and_are_answered_once() {
    for (second, answered) in [("", true), ("I need a gift for my sister.", false)] {
        let played = Arc::new(Script {
            finish_after: Some(Duration::from_millis(6_000)),
            ..Arc::into_inner(script(&["Hey Lamp, what's the weather?", second])).unwrap()
        });
        let judged = Judged::default();
        let (mut engine, now) = lamp(&played, true, &judged);
        say_the_name(&mut engine, true, false);
        tokio::time::sleep(Duration::from_millis(3_000)).await;
        *now.lock().unwrap() += Duration::from_millis(3_000);
        engine.retire_through(1);
        engine.submit(start(2));
        engine.submit(audio_at(2, NAME_READ_US + 3_000_000));
        engine.submit(ended(2, false));
        let heard = turn_within(&mut engine, Duration::from_secs(15)).await;
        assert_eq!(heard.last().unwrap(), "complete", "{second:?}: {heard:?}");
        let asked = asked(&played);
        if answered {
            assert_eq!(asked.len(), 1, "{second:?}: answered once: {asked:?}");
            assert_eq!(
                last_words(&asked[0]),
                Some(&Message::user("Hey Lamp, what's the weather?")),
                "{second:?}"
            );
        } else {
            assert!(
                !asked.iter().any(|asked| last_words(asked)
                    == Some(&Message::user("Hey Lamp, what's the weather?"))),
                "{second:?}: the late words carried to a line with words: {asked:?}"
            );
        }
    }
}

/// With the switch off, as before: the name misheard ("Life.", with the
/// coordinator's `Called`) and marked a short sound is held at once, and
/// the line 2 s after it is held as said to nobody, the request lost as in
/// the played round; "Lamp.", a short word, is asked at once, marked or
/// not, told it was a call only with `Called`.
#[tokio::test(start_paused = true)]
async fn with_the_switch_off_nothing_changes() {
    let played = script(&["Life.", "I need a gift for my sister."]);
    let judged = Judged::default();
    let (mut engine, now) = lamp(&played, false, &judged);
    say_the_name(&mut engine, true, true);
    assert_eq!(
        turn_within(&mut engine, Duration::from_millis(100))
            .await
            .last()
            .unwrap(),
        "complete"
    );
    say_after(&mut engine, &now, Duration::from_millis(2_000)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    assert!(asked(&played).is_empty());
    let judged = judged.lock().unwrap().clone();
    assert_eq!(
        judged
            .last()
            .map(|(request, (began, _), words)| (*request, *began, words.as_str())),
        Some((2, NAME_READ_US + 2_000_000, "I need a gift for my sister."))
    );
    for (called, sound) in [(false, false), (true, false), (false, true)] {
        let at_once = script(&["Lamp."]);
        let judged = Judged::default();
        let (mut engine, _) = lamp(&at_once, false, &judged);
        say_the_name(&mut engine, called, sound);
        tokio::time::sleep(Duration::from_millis(100)).await;
        let asked = asked(&at_once);
        assert_eq!(asked.len(), 1, "{called} {sound}: asked at once");
        assert_eq!(
            asked[0].contains(&Message::system(crate::provider_worker::CALLED_NOTE)),
            called
        );
        turn(&mut engine).await;
    }
}

/// `LAMP_REST_THROUGH_SOUNDS=on`, asleep for the night (#4285): B on
/// lamp-06c1 at 03:20 on 4 Nov, "Lamp." alone, was answered as a call once
/// its wait was over, and the answer woke the lamp fully, where a bare name
/// should only stir it. Held back now, with the name carried and without;
/// a line going on from the name, or begun with it, is still asked, and
/// awake the name alone is answered as a call, as before.
#[tokio::test(start_paused = true)]
async fn asleep_for_the_night_the_lamps_name_alone_is_held_back() {
    let night = |asleep: bool| -> crate::second_provider::NightRest { Arc::new(move || asleep) };
    for (name, coordinator_called, carries) in [
        ("Lamp.", false, true),
        ("hey, LAMP!", false, true),
        ("Lamp", true, true),
        ("Life.", true, true),
        ("", true, true),
        ("Lamp.", false, false),
        ("Lamp.", true, false),
    ] {
        let alone = script(&[name]);
        let judged = Judged::default();
        let (engine, _) = lamp(&alone, carries, &judged);
        let mut engine = engine.resting_through_sounds(night(true));
        say_the_name(&mut engine, coordinator_called, true);
        // Carried, the name alone waits the stir's hold for the line after
        // it ([`NIGHT_NAME_CARRIES_FOR`]).
        tokio::time::sleep(Duration::from_millis(4_900)).await;
        assert_eq!(
            turn(&mut engine).await.last().unwrap(),
            "complete",
            "{name:?} {carries}"
        );
        assert!(asked(&alone).is_empty(), "{name:?} {carries}: answered");
    }
    // Going on from the name, within its wait: said by it and asked.
    let played = script(&["Lamp.", "What time is it?"]);
    let judged = Judged::default();
    let (engine, now) = lamp(&played, true, &judged);
    let mut engine = engine.resting_through_sounds(night(true));
    say_the_name(&mut engine, false, true);
    say_after(&mut engine, &now, Duration::from_millis(1_200)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let asked_once = asked(&played);
    assert_eq!(asked_once.len(), 1, "the line after the name is asked");
    assert_eq!(
        last_words(&asked_once[0]),
        Some(&Message::user("Lamp. What time is it?"))
    );
    // Begun with the name, in one line: asked at once.
    let asks = script(&["Lamp, what time is it?"]);
    let judged = Judged::default();
    let (engine, _) = lamp(&asks, true, &judged);
    let mut engine = engine.resting_through_sounds(night(true));
    say_the_name(&mut engine, false, false);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(asked(&asks).len(), 1, "asked at once");
    turn(&mut engine).await;
    // Awake (or no such state): the name alone is answered as a call.
    let called = Message::system(crate::provider_worker::CALLED_NOTE);
    let alone = script(&["Lamp."]);
    let judged = Judged::default();
    let (engine, _) = lamp(&alone, true, &judged);
    let mut engine = engine.resting_through_sounds(night(false));
    say_the_name(&mut engine, false, true);
    tokio::time::sleep(Duration::from_millis(2_400)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let asked = asked(&alone);
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains(&called), "{:?}", asked[0]);
}

/// The reviewer's P2 on #4285: "Lamp." alone, held back asleep for the
/// night, stirs the lamp, and the person, seeing its head lift, asks "What
/// time is it?" 3.5 s later, past [`NAME_CARRIES_FOR`]. The name's window
/// stays open for the stir's hold ([`NIGHT_NAME_CARRIES_FOR`],
/// `lamp_expression::STIR_HOLD_US`), so the line is said by it and asked,
/// "Lamp." before it, and its answer wakes the lamp. Begun past 5 s, the
/// line is judged as its own and held, as before. Another person's line
/// inside 5 s is judged as its own and held, and the name is still not
/// answered in its place: that answer would wake the lamp.
#[tokio::test(start_paused = true)]
async fn asleep_for_the_night_a_held_name_carries_for_the_stirs_hold() {
    let night = || -> crate::second_provider::NightRest { Arc::new(|| true) };
    // The same person, 3.5 s after the name: said by it and asked.
    let played = script(&["Lamp.", "What time is it?"]);
    let judged = Judged::default();
    let (engine, now) = lamp(&played, true, &judged);
    let mut engine = engine.resting_through_sounds(night());
    say_the_name(&mut engine, false, true);
    say_after(&mut engine, &now, Duration::from_millis(3_500)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let asked_once = asked(&played);
    assert_eq!(asked_once.len(), 1, "the line after the held name is asked");
    assert_eq!(
        last_words(&asked_once[0]),
        Some(&Message::user("Lamp. What time is it?"))
    );
    // Past the stir's hold, 6 s after the name: judged as its own, held.
    let played = script(&["Lamp.", "What time is it?"]);
    let judged = Judged::default();
    let (engine, now) = lamp(&played, true, &judged);
    let mut engine = engine.resting_through_sounds(night());
    say_the_name(&mut engine, false, true);
    tokio::time::sleep(Duration::from_millis(5_500)).await;
    *now.lock().unwrap() += Duration::from_millis(5_500);
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    say_after(&mut engine, &now, Duration::from_millis(500)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    assert!(asked(&played).is_empty(), "{:?}", asked(&played));
    assert_eq!(
        judged
            .lock()
            .unwrap()
            .last()
            .map(|(request, (began, _), words)| (*request, *began, words.clone())),
        Some((2, NAME_READ_US + 500_000, "What time is it?".to_owned()))
    );
    // Another person, 3.5 s after the name: judged as its own and held,
    // and the name is not answered in its place.
    let played = script(&["Lamp.", "What time is it?"]);
    let judged = Judged::default();
    let (engine, now) = lamp_said(
        &played,
        true,
        &judged,
        Some(Joined::Not("two voices (cosine 0.12)".to_owned())),
        &Kept::default(),
    );
    let mut engine = engine.resting_through_sounds(night());
    say_the_name(&mut engine, false, true);
    say_after(&mut engine, &now, Duration::from_millis(3_500)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    assert!(asked(&played).is_empty(), "{:?}", asked(&played));
    assert_eq!(
        judged
            .lock()
            .unwrap()
            .last()
            .map(|(request, (began, _), words)| (*request, *began, words.clone())),
        Some((2, NAME_READ_US + 3_500_000, "What time is it?".to_owned()))
    );
}

/// `LAMP_NAME_ALONE_LOOKS=on` (#9784): by day, the lamp's name alone is
/// held back as at night, so its reply never lands on the question said
/// after a pause (Finn, 9 Dec: 10 of B-9820's 102 known bad moments in
/// 2.792 scene-hours, #9784 c7537861290). The lamp
/// only looks. "What time is it?" 3.5 s after the name, past
/// [`NAME_CARRIES_FOR`], is said by it and asked; the name alone, or with a
/// wordless sound after it, is never answered; with the switch off it is
/// answered as a call after 2.5 s, as before.
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_the_lamps_name_alone_is_held_and_the_question_after_it_answered() {
    // The name alone, by day: held back, not asked, through the stir's hold.
    for (name, coordinator_called) in [("Lamp.", false), ("Hey Lamp", false), ("Lamp", true)] {
        let alone = script(&[name]);
        let judged = Judged::default();
        let (engine, _) = lamp(&alone, true, &judged);
        let mut engine = engine.looking_at_its_name(true);
        say_the_name(&mut engine, coordinator_called, true);
        tokio::time::sleep(Duration::from_millis(4_900)).await;
        assert_eq!(
            turn(&mut engine).await.last().unwrap(),
            "complete",
            "{name:?}"
        );
        assert!(asked(&alone).is_empty(), "{name:?}: answered");
    }
    // The question 3.5 s after the name: said by it and asked once.
    let played = script(&["Lamp.", "What time is it?"]);
    let judged = Judged::default();
    let (engine, now) = lamp(&played, true, &judged);
    let mut engine = engine.looking_at_its_name(true);
    say_the_name(&mut engine, false, true);
    say_after(&mut engine, &now, Duration::from_millis(3_500)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let asked_once = asked(&played);
    assert_eq!(asked_once.len(), 1, "the line after the held name is asked");
    assert_eq!(
        last_words(&asked_once[0]),
        Some(&Message::user("Lamp. What time is it?"))
    );
    // A sound with no words after the name: nothing is asked.
    let wordless = script(&["Lamp.", ""]);
    let judged = Judged::default();
    let (engine, now) = lamp(&wordless, true, &judged);
    let mut engine = engine.looking_at_its_name(true);
    say_the_name(&mut engine, false, true);
    say_after(&mut engine, &now, Duration::from_millis(1_500)).await;
    // Still only the name: it waits again, a look and no reply.
    turn_within(&mut engine, Duration::from_secs(6)).await;
    assert!(asked(&wordless).is_empty(), "{:?}", asked(&wordless));
    // Off: the name alone is answered as a call after the 2.5 s wait.
    let called = Message::system(crate::provider_worker::CALLED_NOTE);
    let alone = script(&["Lamp."]);
    let judged = Judged::default();
    let (engine, _) = lamp(&alone, true, &judged);
    let mut engine = engine.looking_at_its_name(false);
    say_the_name(&mut engine, false, true);
    tokio::time::sleep(Duration::from_millis(2_400)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let asked = asked(&alone);
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains(&called), "{:?}", asked[0]);
}

/// The Reviewer-lead's HOLD on #9941: with `LAMP_NAME_ALONE_LOOKS=on`, the
/// name said again 2 s into the held name's wait ("Lamp?") waits again, a
/// look and no reply, and the question 3 s after it is said by it: one
/// answer, to the question. Off, the name said again is answered, as before.
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_a_name_said_again_waits_again() {
    async fn line(
        engine: &mut Engine,
        now: &Arc<Mutex<Instant>>,
        request: u64,
        at_ms: u64,
        after: Duration,
    ) {
        tokio::time::sleep(after).await;
        *now.lock().unwrap() += after;
        engine.submit(start(request));
        engine.submit(audio_at(request, NAME_READ_US + at_ms * 1_000));
        engine.submit(ended(request, true));
    }
    for looks in [true, false] {
        let played = script(&["Lamp.", "Lamp?", "What time is it?"]);
        let judged = Judged::default();
        let (engine, now) = lamp(&played, true, &judged);
        let mut engine = engine.looking_at_its_name(looks);
        say_the_name(&mut engine, false, true);
        line(&mut engine, &now, 2, 2_000, Duration::from_millis(2_000)).await;
        line(&mut engine, &now, 3, 5_000, Duration::from_millis(3_000)).await;
        tokio::time::sleep(Duration::from_millis(6_000)).await;
        let asked = asked(&played);
        if looks {
            assert_eq!(asked.len(), 1, "{asked:?}");
            assert!(
                last_words(&asked[0])
                    .and_then(Message::words)
                    .is_some_and(|words| words.ends_with("What time is it?")),
                "{asked:?}"
            );
        } else {
            assert!(
                asked.iter().any(|ask| last_words(ask)
                    .and_then(Message::words)
                    .is_some_and(|words| !words.contains("What time is it?"))),
                "off: the name said again is answered, {asked:?}"
            );
        }
    }
}

/// The Reviewer-lead's HOLD at 59add16cf5: the name said again as a call
/// lamp-name heard ("Life.", `Called`), not the bare name, also waits
/// again, so the question 3 s after it is said by it: one answer, to the
/// question. Off, the repeat is answered, as before.
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_a_called_repeat_waits_again() {
    for looks in [true, false] {
        let played = script(&["Lamp.", "Life.", "What time is it?"]);
        let judged = Judged::default();
        let (engine, now) = lamp(&played, true, &judged);
        let mut engine = engine.looking_at_its_name(looks);
        say_the_name(&mut engine, false, true);
        tokio::time::sleep(Duration::from_millis(2_000)).await;
        *now.lock().unwrap() += Duration::from_millis(2_000);
        engine.submit(start(2));
        engine.submit(audio_at(2, NAME_READ_US + 2_000_000));
        engine.submit(ProviderInput::Called {
            request: 2,
            privacy_generation: 1,
        });
        engine.submit(ended(2, true));
        tokio::time::sleep(Duration::from_millis(3_000)).await;
        *now.lock().unwrap() += Duration::from_millis(3_000);
        engine.submit(start(3));
        engine.submit(audio_at(3, NAME_READ_US + 5_000_000));
        engine.submit(ended(3, true));
        tokio::time::sleep(Duration::from_millis(6_000)).await;
        let asked = asked(&played);
        if looks {
            assert_eq!(asked.len(), 1, "{asked:?}");
            assert!(
                last_words(&asked[0])
                    .and_then(Message::words)
                    .is_some_and(|words| words.ends_with("What time is it?")),
                "{asked:?}"
            );
        } else {
            assert!(
                asked.iter().any(|ask| last_words(ask)
                    .and_then(Message::words)
                    .is_some_and(|words| !words.contains("What time is it?"))),
                "off: the called repeat is answered, {asked:?}"
            );
        }
    }
}

/// #9995 (Finn, 9-10 Dec: 5 of B-9941's 11 talk-overs on a misheard name came
/// through the 20 s window): with `LAMP_SIMPLE_CALL`, a line begun within
/// 20 s of the lamp's words is let out as the conversation going on, with no
/// call. The rule here lets every line with words out, as that window does.
/// A bare "Lamp." lamp-name did not call still only gets the look, and the
/// question 3.5 s after it is said by it: one answer, to the question. A
/// one-word reply that is not the name ("Yes.") is still answered.
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_a_bare_name_let_out_by_the_window_is_held() {
    fn in_the_window(engine: Engine) -> Engine {
        engine
            .taking_simple_calls()
            .heeding(Arc::new(|_, _, _, _, _| None))
            .looking_at_its_name(true)
    }
    let played = script(&["Lamp.", "What time is it?"]);
    let judged = Judged::default();
    let (engine, now) = lamp(&played, true, &judged);
    let mut engine = in_the_window(engine);
    say_the_name(&mut engine, false, true);
    say_after(&mut engine, &now, Duration::from_millis(3_500)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let first = asked(&played);
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(
        last_words(&first[0])
            .and_then(Message::words)
            .is_some_and(|words| words.ends_with("What time is it?")),
        "{first:?}"
    );
    let reply = script(&["Yes."]);
    let judged = Judged::default();
    let (engine, _) = lamp(&reply, true, &judged);
    let mut engine = in_the_window(engine);
    engine.submit(start(1));
    engine.submit(audio_at(1, NAME_READ_US));
    engine.submit(ended(1, false));
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    assert_eq!(asked(&reply).len(), 1, "the reply is answered");
}

/// Finn, 10 Dec (#9941 + #10037 on 19145, scene B): with
/// `LAMP_SIMPLE_CALL`, the rule carries the line after a call only from a
/// call it let out, and the name held with the look is never let out, so
/// the question 2 s after "Hey Lamp" was held as no call (30 of 40 calls
/// not answered, against 13 without the switch). The rule here holds every
/// line as no call. With the switch, a question said by a called name is
/// the call's, let out and asked; said by a name lamp-name never called, it
/// stays held. With the switch off, nothing changes: the rule's hold stands,
/// by day and at night with `LAMP_REST_THROUGH_SOUNDS`, whose stir also
/// holds the name (the Reviewer-lead's P2-1 on #9941).
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_with_simple_call_the_line_after_a_held_call_is_the_calls() {
    for (looks, called, night) in [
        (true, true, false),
        (true, false, false),
        (false, true, false),
        (false, true, true),
    ] {
        let played = script(&["Lamp.", "What time is it?"]);
        let judged = Judged::default();
        let (engine, now) = lamp(&played, true, &judged);
        let mut engine = engine
            .taking_simple_calls()
            .heeding(Arc::new(|_, _, _, _, _| {
                Some(crate::second_provider::SIMPLE_HELD)
            }))
            .looking_at_its_name(looks)
            .resting_through_sounds(Arc::new(move || night));
        say_the_name(&mut engine, called, true);
        say_after(&mut engine, &now, Duration::from_millis(2_000)).await;
        turn_within(&mut engine, Duration::from_secs(6)).await;
        let asked = asked(&played);
        if looks && called {
            assert_eq!(asked.len(), 1, "the call's line is asked: {asked:?}");
            assert!(
                last_words(&asked[0])
                    .and_then(Message::words)
                    .is_some_and(|words| words.ends_with("What time is it?")),
                "{asked:?}"
            );
        } else {
            assert!(
                asked.iter().all(|ask| !last_words(ask)
                    .and_then(Message::words)
                    .is_some_and(|words| words.contains("What time is it?"))),
                "looks {looks}, called {called}, night {night}: the question stays held, {asked:?}"
            );
        }
    }
}

/// The Reviewer-lead's P2-3 on #9941 (8d2d34ec3f): "Hey Lamp" called and
/// held with the look, then "Lamp?" at 2 s that lamp-name did not hear,
/// then the question: the repeat keeps the first call, so the question is
/// still the call's under `LAMP_SIMPLE_CALL` and asked once.
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_with_simple_call_an_uncalled_repeat_keeps_the_call() {
    let played = script(&["Lamp.", "Lamp?", "What time is it?"]);
    let judged = Judged::default();
    let (engine, now) = lamp(&played, true, &judged);
    let mut engine = engine
        .taking_simple_calls()
        .heeding(Arc::new(|_, _, _, _, _| {
            Some(crate::second_provider::SIMPLE_HELD)
        }))
        .looking_at_its_name(true);
    say_the_name(&mut engine, true, true);
    for (request, at_ms) in [(2, 2_000), (3, 4_000)] {
        let after = Duration::from_millis(2_000);
        tokio::time::sleep(after).await;
        *now.lock().unwrap() += after;
        engine.submit(start(request));
        engine.submit(audio_at(request, NAME_READ_US + at_ms * 1_000));
        engine.submit(ended(request, request == 2));
    }
    turn_within(&mut engine, Duration::from_secs(6)).await;
    let asked = asked(&played);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        last_words(&asked[0])
            .and_then(Message::words)
            .is_some_and(|words| words.ends_with("What time is it?")),
        "{asked:?}"
    );
}

/// Alex, 10 Dec (#9941 + #10037 on 19145, scene B): the held name's wait
/// ran out with no line taken 22 times, while the question after it had
/// begun inside the wait; its Start came only after the wait. With the
/// switch, a held name is kept [`LATE_START_GRACE`] past its wait: a line
/// whose Start comes then, its first sound inside the wait, is said by the
/// name and, called under `LAMP_SIMPLE_CALL`, let out and asked once. Its
/// first sound past the wait, it is not said by the name: asked as its own
/// line, through the held call's carry. With the
/// switch off, the name is answered at its wait's end and nothing is kept.
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_a_question_begun_in_the_wait_whose_start_comes_late_is_the_names() {
    for (sound_at_ms, said_by_it) in [(2_000_u64, true), (6_000, false)] {
        let played = script(&["Lamp.", "What time is it?"]);
        let judged = Judged::default();
        let (engine, now) = lamp(&played, true, &judged);
        let mut engine = engine
            .taking_simple_calls()
            .heeding(Arc::new(|_, _, _, _, _| {
                Some(crate::second_provider::SIMPLE_HELD)
            }))
            .looking_at_its_name(true);
        say_the_name(&mut engine, true, true);
        // The held name's turn runs to its end: its wait runs out, a look.
        turn_within(&mut engine, Duration::from_secs(7)).await;
        // The Start comes 1 s after the held name's wait ran out.
        let late = Duration::from_millis(1_000);
        tokio::time::sleep(late).await;
        *now.lock().unwrap() += NIGHT_NAME_CARRIES_FOR + late;
        engine.submit(start(2));
        engine.submit(audio_at(2, NAME_READ_US + sound_at_ms * 1_000));
        engine.submit(ended(2, false));
        turn_within(&mut engine, Duration::from_secs(6)).await;
        let asked = asked(&played);
        assert_eq!(asked.len(), 1, "asked once: {asked:?}");
        let words = last_words(&asked[0]).and_then(Message::words);
        assert_eq!(
            words.is_some_and(|words| words.starts_with("Lamp")),
            said_by_it,
            "first sound at {sound_at_ms} ms: said by the name? {asked:?}"
        );
    }
}

/// On a lamp the join of one person's two lines is seldom shown (Finn, Nova
/// and Alex, 10 Dec: 0-4 carried per block, with or without the switch), so
/// without the switch the question after "Hey Lamp" is answered through the
/// call let out at the name's wait's end. With the switch the held call
/// keeps that carry: a line 10 s after a called name held with the look,
/// not joined to it, is let out under `LAMP_SIMPLE_CALL` and asked. After
/// an uncalled name, or past the call's 15 s, it stays held. A stop ends
/// the carry, and at night a stirred call keeps none (the Reviewer-lead's
/// P2s (F) and (G)).
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_a_held_call_keeps_its_carry_for_a_line_not_joined() {
    // The Reviewer-lead's P2s on #10141: the carry is judged from the
    // line's first sound, as the rule's is. A 3 s line begun 14 s after the
    // wait's end (19 here, less the 5 s slept short below) is the call's,
    // and one begun 16 s after is not; nor does a Start 2 s late count
    // against a first sound 14 s in.
    for (called, after_s, long_s, late_s, stop, night, asked_it) in [
        (true, 10_u64, 0_u64, 0_u64, false, false, true),
        (false, 10, 0, 0, false, false, false),
        (true, 25, 0, 0, false, false, false),
        (true, 10, 0, 0, true, false, false),
        (true, 10, 0, 0, false, true, false),
        (true, 19, 3, 0, false, false, true),
        (true, 21, 3, 0, false, false, false),
        (true, 21, 0, 2, false, false, true),
        (true, 23, 0, 2, false, false, false),
    ] {
        let played = script(&["Lamp.", "What time is it?"]);
        let judged = Judged::default();
        let (engine, now) = lamp(&played, true, &judged);
        let mut engine = engine
            .taking_simple_calls()
            .heeding(Arc::new(|_, _, _, _, _| {
                Some(crate::second_provider::SIMPLE_HELD)
            }))
            .looking_at_its_name(true)
            .resting_through_sounds(Arc::new(move || night));
        say_the_name(&mut engine, called, true);
        turn_within(&mut engine, Duration::from_secs(7)).await;
        // Past the held name's wait and its grace: never joined to it.
        let later = Duration::from_secs(after_s) - NIGHT_NAME_CARRIES_FOR;
        tokio::time::sleep(later).await;
        *now.lock().unwrap() += Duration::from_secs(after_s);
        engine.submit(ProviderInput::Start {
            request: 2,
            session: 1,
            privacy_generation: 1,
            continues: false,
            continues_cut_off: false,
            over_the_lamp: false,
            after_stop: stop,
            follows_on: false,
            over_the_lamps_voice: false,
            heard_of_cut: None,
            soft_lead_us: 0,
        });
        tokio::time::sleep(Duration::from_secs(long_s)).await;
        *now.lock().unwrap() += Duration::from_secs(long_s);
        engine.submit(audio_at(2, NAME_READ_US + (after_s - late_s) * 1_000_000));
        engine.submit(ended(2, false));
        turn_within(&mut engine, Duration::from_secs(6)).await;
        let asked = asked(&played);
        let the_question = asked.iter().any(|ask| {
            last_words(ask)
                .and_then(Message::words)
                .is_some_and(|words| words.ends_with("What time is it?"))
        });
        assert_eq!(
            the_question, asked_it,
            "called {called}, {after_s} s after, {long_s} s long, Start {late_s} s late, stop {stop}, night {night}: {asked:?}"
        );
    }
}

/// Nova, 11 Dec 13:1x (scene B, `LAMP_NAME_ALONE_LOOKS` on): "Hey Lamp."
/// was called and held with the look, and the question began 2.6 s into
/// its 4.6 s wait. Not shown said by the name (no voice check, no face),
/// it found no carry yet, since the carry was set only at the wait's end,
/// and it was held: 4 of 20 answered against 11 without the switch. The
/// held call's carry runs from the hold: a line begun inside the wait and
/// not joined to a called name is the call's, let out and asked; after an
/// uncalled name, or at night, it stays held.
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_a_line_begun_in_a_held_calls_wait_not_joined_is_the_calls() {
    for (called, night, asked_it) in [
        (true, false, true),
        (false, false, false),
        (true, true, false),
    ] {
        let played = script(&["Lamp.", "What time is it?"]);
        let judged = Judged::default();
        let (engine, now) = lamp_said(
            &played,
            true,
            &judged,
            Some(Joined::Not(
                "no voice check, and no one face was seen speaking both".to_owned(),
            )),
            &Kept::default(),
        );
        let mut engine = engine
            .taking_simple_calls()
            .heeding(Arc::new(|_, _, _, _, _| {
                Some(crate::second_provider::SIMPLE_HELD)
            }))
            .looking_at_its_name(true)
            .resting_through_sounds(Arc::new(move || night));
        say_the_name(&mut engine, called, true);
        say_after(&mut engine, &now, Duration::from_millis(2_600)).await;
        turn_within(&mut engine, Duration::from_secs(6)).await;
        let asked = asked(&played);
        let the_question = asked.iter().any(|ask| {
            last_words(ask)
                .and_then(Message::words)
                .is_some_and(|words| words.ends_with("What time is it?"))
        });
        assert_eq!(
            the_question, asked_it,
            "called {called}, night {night}: {asked:?}"
        );
    }
}

/// The Reviewer-lead's P2 on #10141: a spoken stop ("Stop.", said just
/// after the lamp's answer) ends a held call's carry as a hand's does. The
/// question 3 s after it, still inside the call's 15 s, stays held under
/// `LAMP_SIMPLE_CALL`; the one before the stop was the call's and asked.
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_a_spoken_stop_ends_a_held_calls_carry() {
    let played = script(&["Lamp.", "What time is it?", "Stop.", "And the date?"]);
    let judged = Judged::default();
    let (engine, now) = lamp(&played, true, &judged);
    let mut engine = engine
        .taking_simple_calls()
        .ending_spoken_stops(true)
        .heeding(Arc::new(|_, _, _, _, _| {
            Some(crate::second_provider::SIMPLE_HELD)
        }))
        .looking_at_its_name(true);
    say_the_name(&mut engine, true, true);
    turn_within(&mut engine, Duration::from_secs(7)).await;
    let mut at_s = 5_u64;
    for (request, next_s) in [(2, 8_u64), (3, 9), (4, 12)] {
        let later = Duration::from_secs(next_s - at_s);
        at_s = next_s;
        tokio::time::sleep(later).await;
        *now.lock().unwrap() += later;
        engine.submit(start(request));
        engine.submit(audio_at(request, NAME_READ_US + next_s * 1_000_000));
        engine.submit(ended(request, false));
        turn_within(&mut engine, Duration::from_secs(6)).await;
    }
    let asked = asked(&played);
    let asked_words = |end: &str| {
        asked.iter().any(|ask| {
            last_words(ask)
                .and_then(Message::words)
                .is_some_and(|words| words.ends_with(end))
        })
    };
    assert!(
        asked_words("What time is it?"),
        "the call's line: {asked:?}"
    );
    assert!(
        !asked_words("And the date?"),
        "after the stop, held: {asked:?}"
    );
}

/// The voice's window for a name held back at night is the stir's hold in
/// `lamp-expression`, which this crate does not depend on outside tests.
#[test]
fn a_held_names_window_is_the_stirs_hold() {
    assert_eq!(
        NIGHT_NAME_CARRIES_FOR,
        Duration::from_micros(lamp_expression::STIR_HOLD_US)
    );
}

/// Only Expression's own state naming `resting_through_sounds` says the
/// night's sleep rests through sounds: not its plain `asleep`, nor another
/// source's.
#[test]
fn only_expressions_state_says_it_rests_through_sounds() {
    let read = |source: &str, names: &[&str], at_us: u64| {
        let root = std::env::temp_dir().join(format!(
            "rest-through-sounds-{}-{source}-{}-{at_us}",
            std::process::id(),
            names.len()
        ));
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let mut out = bus
            .publisher(
                lamp_msgs::ExpressionState::TOPIC,
                lamp_bus::Kind::Latest,
                source,
            )
            .unwrap();
        let state = lamp_msgs::ExpressionState {
            stamp: lamp_msgs::ClockStamp {
                clock_id: "boot".into(),
                at_us,
                sequence: 1,
            },
            enabled: true,
            turn: None,
            request: None,
            behaviours: names.iter().map(|name| (*name).to_owned()).collect(),
            missing: vec![],
            warnings: vec![],
            body: true,
            light: true,
            asleep: Some(true),
        };
        out.publish_json(at_us, &state).unwrap();
        let message = bus
            .latest(lamp_msgs::ExpressionState::TOPIC)
            .unwrap()
            .unwrap();
        let _ = std::fs::remove_dir_all(root);
        crate::second_provider::rests_through_sounds(&message)
    };
    let now = lamp_ipc::monotonic_us();
    let resting = ["asleep", crate::second_provider::RESTING_THROUGH_SOUNDS];
    assert!(read("expression", &resting, now));
    assert!(!read("expression", &["asleep"], now));
    assert!(!read("someone", &resting, now));
}

/// What counts as the name alone: [`net::key_terms::NAME`] in any case and
/// with any punctuation, "hey" or "ok" before it at most.
#[test]
fn only_the_name_is_the_name_alone() {
    use super::super::name_alone;
    for alone in [
        "Lamp.",
        "lamp",
        "LAMP!",
        "Hey Lamp.",
        "hey, lamp?",
        "OK lamp",
        "Okay, Lamp.",
    ] {
        assert!(name_alone(alone), "{alone}");
    }
    for not in [
        "",
        "Hey.",
        "Life.",
        "Lamp, hi.",
        "Lamp lamp",
        "Hi Lamp",
        "Lamp's on.",
        "Lamp, what time is it?",
    ] {
        assert!(!name_alone(not), "{not}");
    }
}

/// A short line begun with the name: the name first, set off as a call,
/// at most 3 words after it, and no question it ends ("Lamp?" is still the
/// name alone).
#[test]
fn a_short_line_begun_with_the_name_is_told_apart() {
    use super::super::name_first;
    for short in [
        "Lamp.",
        "Hey Lamp",
        "Lamp. So",
        "Lamp, can",
        "Hey Lamp, what's",
        "Lamp, what's the",
        "OK lamp, um, so",
        "Lamp?",
        "Lamp. So.",
        "Lamp, thanks.",
    ] {
        assert!(name_first(short), "{short}");
    }
    for not in [
        "",
        "So I",
        "Life.",
        "Lamp is broken.",
        "Lamp's on.",
        "Lamp, what time is it?",
        "Hey Lamp, what's the time?",
        "I need the lamp.",
        "Lamp, stop.",
        "Lamp, wait",
        "Hey Lamp, never mind",
        "Lamp, lights off.",
        "Lamp, what?",
        "Lamp, music on!",
    ] {
        assert!(!name_first(not), "{not}");
    }
}

/// El's P2: a whole short command begun with the name is answered at once,
/// never held 2.5 s for a line after it: a stop ("Lamp, stop."), with the
/// coordinator's `Called` too, and a sentence ended past the name ("Lamp,
/// lights off."). "Lamp. So" still waits. (A stop is done by the stop
/// words before any of this; a line marked a short sound that isn't one
/// of the short words is held as before.)
#[tokio::test(start_paused = true)]
async fn a_whole_short_command_is_answered_at_once() {
    for (heard, called) in [
        ("Lamp, stop.", false),
        ("Lamp, stop.", true),
        ("Lamp, lights off.", false),
    ] {
        let at_once = script(&[heard]);
        let judged = Judged::default();
        let (mut engine, _) = lamp(&at_once, true, &judged);
        say_the_name(&mut engine, called, false);
        tokio::time::sleep(Duration::from_millis(100)).await;
        let asked = asked(&at_once);
        assert_eq!(asked.len(), 1, "{heard} {called}: asked at once");
        assert_eq!(last_words(&asked[0]), Some(&Message::user(heard)));
        turn(&mut engine).await;
    }
    let waits = script(&["Lamp. So"]);
    let judged = Judged::default();
    let (mut engine, _) = lamp(&waits, true, &judged);
    say_the_name(&mut engine, false, true);
    tokio::time::sleep(Duration::from_millis(2_400)).await;
    assert!(asked(&waits).is_empty(), "\"Lamp. So\" still waits");
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    assert_eq!(asked(&waits).len(), 1);
}

/// El's P3: the name's words, waiting as words cut short because the line
/// after it was not shown to be its person's, are never joined to that
/// line, even when the join itself sees no sign of a second person: the
/// line let out is asked with its own words alone, as it is when it is
/// said by the name and begins with it already.
#[tokio::test(start_paused = true)]
async fn a_refused_names_words_are_never_joined_to_the_line() {
    let line = "Lamp, what's the weather in Hanoi tomorrow?";
    for refused in [true, false] {
        let played = script(&["Lamp. So", line]);
        let judged = Judged::default();
        let said = if refused {
            Joined::Not("one face in view at each, but not both in a quiet room".to_owned())
        } else {
            ONE_FACE
        };
        let (engine, now) = lamp_said(&played, true, &judged, Some(said), &Kept::default());
        let mut engine = engine.joining_cut_words(Arc::new(|_, _| {
            Joined::NoSecond("no sign of a second person: 1 face in view at each".to_owned())
        }));
        say_the_name(&mut engine, false, true);
        say_after(&mut engine, &now, Duration::from_millis(2_000)).await;
        assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
        let asked = asked(&played);
        assert_eq!(asked.len(), 1, "{refused}");
        assert_eq!(
            last_words(&asked[0]),
            Some(&Message::user(line)),
            "{refused}"
        );
    }
}

/// With `LAMP_JOIN_CUT_WORDS` too: a chain goes on across a carried name.
/// "Lamp." alone, then "I've been tired lately." said by it, then "Like,
/// every afternoon," and "why?", each begun while the one before was still
/// being answered, are asked as one named line, the name's words first.
#[tokio::test(start_paused = true)]
async fn a_request_in_pieces_after_the_name_is_asked_as_one_named_line() {
    let pieces = [
        "Lamp.",
        "I've been tired lately.",
        "Like, every afternoon,",
        "why?",
    ];
    let searching_chat = || {
        vec![
            Ok(ChatEvent::ToolCalls(vec![call(
                "c",
                "web_search",
                json!({"query": "tired"}),
            )])),
            Ok(ChatEvent::Done),
        ]
    };
    let played = Arc::new(Script {
        heard: Mutex::new(pieces.iter().map(|line| Ok((*line).to_owned())).collect()),
        chats: Mutex::new(
            [
                searching_chat(),
                searching_chat(),
                vec![text("Maybe your sleep."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    // A search under way for each piece but the last: none of its answer
    // is heard before the next piece begins.
    let (searching, searched) = std::sync::mpsc::channel();
    let runner: ToolRunner = Arc::new(move |_, _, _, _| {
        let searching = searching.clone();
        Box::pin(async move {
            let _ = searching.send(());
            std::future::pending::<()>().await;
            json!({})
        })
    });
    let now = Arc::new(Mutex::new(Instant::now()));
    let clock = now.clone();
    let mut engine = Engine::with_clock(
        played.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        runner,
        Arc::new(move || *clock.lock().unwrap()),
    )
    .checking_sounds(true)
    .carrying_the_name(true)
    .telling_one_speaker(Arc::new(|_, _| ONE_FACE), Arc::new(|_, _| {}))
    .joining_cut_words(Arc::new(|_, _| ONE_FACE))
    .heeding(Arc::new(|_, _, _, _, _| None));
    say_the_name(&mut engine, false, true);
    say_after(&mut engine, &now, Duration::from_millis(1_200)).await;
    for request in 3..=4 {
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while searched.try_recv().is_err() {
            assert!(
                std::time::Instant::now() < until,
                "no search before {request}"
            );
            let _ = tokio::time::timeout(Duration::from_millis(20), engine.next()).await;
        }
        *now.lock().unwrap() += Duration::from_millis(1_500);
        engine.submit(start(request));
        engine.retire_through(request - 1);
        engine.submit(audio_at(request, NAME_READ_US + request * 1_500_000));
        engine.submit(ended(request, false));
    }
    loop {
        let event = tokio::time::timeout(Duration::from_secs(5), engine.next())
            .await
            .expect("the last piece's turn ends");
        if matches!(event, ProviderOutput::TurnComplete { request: 4, .. }) {
            break;
        }
    }
    let asked = asked(&played);
    assert_eq!(asked.len(), 3, "the name got no answer of its own");
    assert_eq!(
        last_words(&asked[0]),
        Some(&Message::user("Lamp. I've been tired lately."))
    );
    assert_eq!(
        last_words(&asked[2]),
        Some(&Message::user(
            "Lamp. I've been tired lately. Like, every afternoon, why?"
        ))
    );
}

/// Reviewer-three's P2 (23 Oct): a line said by the name goes on only from
/// the name, never from a line before it, often the end of other talk.
/// "yeah, I'll send it after lunch", still being answered, then "Lamp."
/// and "what's on my calendar?", one face seen speaking each: the named
/// line is asked without the talk before the name.
#[tokio::test(start_paused = true)]
async fn a_line_said_by_the_name_never_goes_on_from_talk_before_the_name() {
    let played = Arc::new(Script {
        heard: Mutex::new(
            [
                Ok("yeah, I'll send it after lunch".to_owned()),
                Ok("Lamp.".to_owned()),
                Ok("what's on my calendar?".to_owned()),
            ]
            .into(),
        ),
        chats: Mutex::new(
            [
                vec![
                    Ok(ChatEvent::ToolCalls(vec![call(
                        "c",
                        "web_search",
                        json!({"query": "lunch"}),
                    )])),
                    Ok(ChatEvent::Done),
                ],
                vec![text("A meeting at three."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    let (searching, searched) = std::sync::mpsc::channel();
    let runner: ToolRunner = Arc::new(move |_, _, _, _| {
        let searching = searching.clone();
        Box::pin(async move {
            let _ = searching.send(());
            std::future::pending::<()>().await;
            json!({})
        })
    });
    let now = Arc::new(Mutex::new(Instant::now()));
    let clock = now.clone();
    let mut engine = Engine::with_clock(
        played.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        runner,
        Arc::new(move || *clock.lock().unwrap()),
    )
    .checking_sounds(true)
    .carrying_the_name(true)
    .telling_one_speaker(Arc::new(|_, _| ONE_FACE), Arc::new(|_, _| {}))
    .joining_cut_words(Arc::new(|_, _| ONE_FACE))
    .heeding(Arc::new(|_, _, _, _, _| None));
    engine.submit(start(1));
    engine.submit(audio_at(1, NAME_READ_US / 5));
    engine.submit(ended(1, false));
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while searched.try_recv().is_err() {
        assert!(std::time::Instant::now() < until, "no search for the talk");
        let _ = tokio::time::timeout(Duration::from_millis(20), engine.next()).await;
    }
    *now.lock().unwrap() += Duration::from_millis(1_000);
    engine.submit(start(2));
    engine.retire_through(1);
    engine.submit(audio_at(2, NAME_READ_US));
    engine.submit(ended(2, true));
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    *now.lock().unwrap() += Duration::from_millis(1_200);
    engine.submit(start(3));
    engine.retire_through(2);
    engine.submit(audio_at(3, NAME_READ_US + 1_200_000));
    engine.submit(ended(3, false));
    loop {
        let event = tokio::time::timeout(Duration::from_secs(5), engine.next())
            .await
            .expect("the named line's turn ends");
        if matches!(event, ProviderOutput::TurnComplete { request: 3, .. }) {
            break;
        }
    }
    let asked = asked(&played);
    assert_eq!(
        last_words(asked.last().unwrap()),
        Some(&Message::user("Lamp. what's on my calendar?"))
    );
}

/// #4226 (busy_cook's c11 on lamp-4ace, played again on lamp-c0a4 on 29
/// Oct): a short sound held with no words, then "Lamp, I want to cook
/// something new this weekend." 1 s after it. The held sound goes first in
/// the line's stream, but the line is judged from its own first sound: the
/// name said at its start is at its start, not seconds into it from when
/// the held sound began.
#[tokio::test(start_paused = true)]
async fn a_sound_carried_with_no_name_leaves_the_line_dated_from_its_own_start() {
    let played = script(&["", "Lamp, I want to cook something new this weekend."]);
    let judged = Judged::default();
    let (mut engine, now) = lamp(&played, true, &judged);
    say_the_name(&mut engine, false, true);
    tokio::time::sleep(Duration::from_millis(100)).await;
    say_after(&mut engine, &now, Duration::from_millis(1_000)).await;
    loop {
        let event = tokio::time::timeout(Duration::from_secs(5), engine.next())
            .await
            .expect("the line after's turn ends");
        if matches!(event, ProviderOutput::TurnComplete { request: 2, .. }) {
            break;
        }
    }
    let windows = judged.lock().unwrap().clone();
    let (_, window, words) = windows
        .iter()
        .find(|(request, _, _)| *request == 2)
        .expect("the line after is judged");
    assert_eq!(words, "Lamp, I want to cook something new this weekend.");
    assert_eq!(window.0, NAME_READ_US + 1_000_000, "{windows:?}");
}

/// Each line's soft lead as the rule was given it: its request and lead.
type Leads = Arc<Mutex<Vec<(u64, u64)>>>;

/// [`lamp`], each line's soft lead kept as the rule was given it: the same
/// rule, given again.
fn lamp_leads(
    script: &Arc<Script>,
    judged: &Judged,
    leads: &Leads,
) -> (Engine, Arc<Mutex<Instant>>) {
    let (engine, now) = lamp(script, true, judged);
    let (seen, given) = (judged.clone(), leads.clone());
    let engine = engine.heeding(Arc::new(move |request, window, words, _, lead| {
        seen.lock()
            .unwrap()
            .push((request, window, words.to_owned()));
        given.lock().unwrap().push((request, lead));
        (!crate::attention::begins_with_the_name(words)).then_some(crate::attention::NOT_SPOKEN_TO)
    }));
    (engine, now)
}

/// A line's Start, its sound begun `lead_us` before its usual start.
fn start_led(request: u64, lead_us: u64) -> ProviderInput {
    let mut start = start(request);
    if let ProviderInput::Start { soft_lead_us, .. } = &mut start {
        *soft_lead_us = lead_us;
    }
    start
}

async fn completed(engine: &mut Engine, request: u64) {
    loop {
        let event = tokio::time::timeout(Duration::from_secs(5), engine.next())
            .await
            .expect("the line's turn ends");
        if matches!(event, ProviderOutput::TurnComplete { request: done, .. } if done == request) {
            break;
        }
    }
}

/// #4226: a line's soft lead (`Start`'s `soft_lead_us`) reaches the rule
/// only while the line is judged from its own first sound: a line alone,
/// or one after a short sound carried with no name in it. A line said by
/// the lamp's name before it, its window that line's, is given none: the
/// lead says nothing of where the name's line began.
#[tokio::test(start_paused = true)]
async fn a_lines_soft_lead_reaches_the_rule_only_from_its_own_first_sound() {
    const LEAD: u64 = 300_000;
    let played = script(&["Lamp, what time is it?"]);
    let (judged, leads) = (Judged::default(), Leads::default());
    let (mut engine, _) = lamp_leads(&played, &judged, &leads);
    engine.submit(start_led(1, LEAD));
    engine.submit(audio_at(1, NAME_READ_US));
    engine.submit(ended(1, false));
    completed(&mut engine, 1).await;
    assert_eq!(leads.lock().unwrap().clone(), [(1, LEAD)]);
    // After a short sound carried with no name heard: its own first sound.
    // After the lamp's name alone, carried at 1.2 s or put before the line
    // at 2 s: the name's line's, so none.
    for (first, after, lead) in [("", 1_000, LEAD), ("Lamp.", 1_200, 0), ("Lamp.", 2_000, 0)] {
        let line = if first.is_empty() {
            "Lamp, I want to cook something new this weekend."
        } else {
            "I want to cook something new this weekend."
        };
        let played = script(&[first, line]);
        let (judged, leads) = (Judged::default(), Leads::default());
        let (mut engine, now) = lamp_leads(&played, &judged, &leads);
        say_the_name(&mut engine, false, true);
        if first.is_empty() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let after = Duration::from_millis(after);
        tokio::time::sleep(after).await;
        *now.lock().unwrap() += after;
        engine.submit(start_led(2, LEAD));
        engine.submit(audio_at(2, NAME_READ_US + after.as_micros() as u64));
        engine.submit(ended(2, false));
        completed(&mut engine, 2).await;
        let given = leads.lock().unwrap().clone();
        assert_eq!(
            given.iter().find(|(request, _)| *request == 2),
            Some(&(2, lead)),
            "{first:?} {after:?}: {given:?}"
        );
    }
}

/// #4886: "Lamp, go to sleep." in one breath, cut after "Lamp," by the
/// coordinator's pause, its words back as the name alone, and the line
/// after it begun 100 ms after its end: the line's speech to text hears the
/// call's sound first, as a wordless piece's is (#1712), since its own
/// 0.7 s alone came back empty on lamp-52e6. The name is still carried by
/// its rule, and the line is asked with its whole words, never as a call.
#[tokio::test(start_paused = true)]
async fn the_line_after_a_bare_call_hears_the_calls_sound_first() {
    let frame = lamp_audio::CAPTURE_SAMPLES;
    let played = script(&["Lamp", "Lamp, go to sleep."]);
    let judged = Judged::default();
    let (mut engine, now) = lamp(&played, true, &judged);
    say_the_name(&mut engine, true, true);
    say_after(&mut engine, &now, Duration::from_millis(100)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    assert_eq!(
        played.samples_heard.load(Ordering::Relaxed),
        3 * frame,
        "the call's own frame, then the line's stream: the call's frame first, then its own"
    );
    let asked = asked(&played);
    assert_eq!(asked.len(), 1, "the call got no answer of its own");
    assert_eq!(
        last_words(&asked[0]),
        Some(&Message::user("Lamp, go to sleep."))
    );
    assert!(asked[0].contains(&Message::system(crate::called::NOTE)));
    assert!(!asked[0].contains(&Message::system(crate::provider_worker::CALLED_NOTE)));
}

/// #8073, nothing waiting for an answer: a line the coordinator ended as
/// only the lamp's name (`Called`) with words past the name is judged by
/// its words with `LAMP_CALL_WORDS_OVER_WAIT`, as the same line with no
/// `Called` is: "Lamp, thanks." and "Lamp, yes." wait for the line after
/// them and are asked as they are, never told `CALLED_NOTE`; "Lamp, stop."
/// is asked at once. A bare "Lamp." and a name misheard ("Life.") are
/// still calls. With the switch off, "Lamp, thanks." and "Lamp, yes." are
/// told the model as calls, as before.
#[tokio::test(start_paused = true)]
async fn a_calls_words_past_the_name_are_judged_by_their_words() {
    let called = Message::system(crate::provider_worker::CALLED_NOTE);
    for (heard, on, waits, asked_as, told_a_call) in [
        ("Lamp, thanks.", true, true, "Lamp, thanks.", false),
        ("Lamp, yes.", true, true, "Lamp, yes.", false),
        ("Lamp, stop.", true, false, "Lamp, stop.", false),
        ("Lamp.", true, true, "Lamp.", true),
        ("Life.", true, true, super::super::CALLED_WORDS, true),
        ("Lamp, thanks.", false, true, "Lamp, thanks.", true),
        ("Lamp, yes.", false, true, "Lamp, yes.", true),
    ] {
        let played = script(&[heard]);
        let judged = Judged::default();
        let (engine, _) = lamp(&played, true, &judged);
        let mut engine = engine.judging_call_words(on);
        say_the_name(&mut engine, true, false);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            asked(&played).is_empty(),
            waits,
            "{heard} {on}: waits for the line after it"
        );
        let heard_back = turn_within(&mut engine, Duration::from_secs(3)).await;
        assert_eq!(heard_back.last().unwrap(), "complete");
        let asked = asked(&played);
        assert_eq!(asked.len(), 1, "{heard} {on}");
        assert_eq!(
            last_words(&asked[0]),
            Some(&Message::user(asked_as)),
            "{heard} {on}"
        );
        assert_eq!(
            asked[0].contains(&called),
            told_a_call,
            "{heard} {on}: {:?}",
            asked[0]
        );
    }
}

/// #8114, the Reviewer-lead's P2 on #8398: with a wordless call judged by
/// its own words, as the worker always asks
/// (`Engine::judging_a_wordless_call_by_its_words`), a wordless call's
/// put-in "Lamp." never reaches the rule through the name's carry. A room
/// line begun 2 s after it, one person shown to have said both, is judged by
/// its own words and held; an engine not asked for it judges it as "Lamp.
/// <its words>", as before. A name the person said ("Hey lamp") still goes
/// before the line it carries.
#[tokio::test(start_paused = true)]
async fn a_wordless_calls_put_in_name_never_carries_to_the_rule() {
    let line = "I need a gift for my sister.";
    for (name, called, own, judged_as, answered) in [
        ("", true, true, line, false),
        ("", true, false, "Lamp. I need a gift for my sister.", true),
        (
            "Hey lamp",
            false,
            true,
            "Hey lamp I need a gift for my sister.",
            true,
        ),
    ] {
        let played = script(&[name, line]);
        let judged = Judged::default();
        let (engine, now) = lamp(&played, true, &judged);
        let mut engine = if own {
            engine.judging_a_wordless_call_by_its_words()
        } else {
            engine
        };
        say_the_name(&mut engine, called, true);
        say_after(&mut engine, &now, Duration::from_millis(2_000)).await;
        assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
        let judged = judged.lock().unwrap().clone();
        assert_eq!(
            judged
                .last()
                .map(|(request, _, words)| (*request, words.as_str())),
            Some((2, judged_as)),
            "{name:?} {own}"
        );
        let asked = asked(&played);
        assert_eq!(
            asked
                .iter()
                .any(|asked| format!("{asked:?}").contains("gift for my sister")),
            answered,
            "{name:?} {own}: {asked:?}"
        );
    }
}

/// `LAMP_NAME_ALONE_GREETED=on` (#9995). The code's own behaviour, shown
/// here, not what was heard on a lamp: a line in the 20 s window gets no
/// `Called` (no call's wait ends it), so a greeted name alone is answered at
/// once. Played with no `Called`, "Hi Lamp.", "Hello, Lamp.", "Oh hi Lamp"
/// and "Hi Lamb.", each a line and not a short sound, are held with the
/// switch, a look and no reply, and the question 3.5 s after it is said by
/// it and asked once. A greeting with a question in it is asked as it is, at
/// once; "Lamb." and "Okay, lamb." are answered as themselves. Off, "Hi
/// Lamp." is answered at once, before the question, as before. Seventh's
/// 5 window cases on Finn (of B-9941's 11) had heard word counts 3, 2, 2,
/// 1, 1 (oc_dbg.py over the B1 blocks); their text was not kept. The two
/// 1-word cases are a misheard name this switch does not catch; whether the
/// 2-3-word ones were greeted names is not known.
#[tokio::test(start_paused = true)]
async fn greeting_its_name_a_greeted_name_in_the_window_waits_for_the_question() {
    let words = |ask: &[Message]| {
        last_words(ask)
            .and_then(Message::words)
            .map(str::to_owned)
            .unwrap_or_default()
    };
    for name in ["Hi Lamp.", "Hello, Lamp.", "Oh hi Lamp", "Hi Lamb."] {
        // The greeted name alone: held, not asked, through the stir's hold.
        let alone = script(&[name]);
        let judged = Judged::default();
        let (engine, _) = lamp(&alone, true, &judged);
        let mut engine = engine.looking_at_its_name(true).greeting_its_name(true);
        say_the_name(&mut engine, false, false);
        tokio::time::sleep(Duration::from_millis(4_900)).await;
        assert_eq!(
            turn(&mut engine).await.last().unwrap(),
            "complete",
            "{name:?}"
        );
        assert!(asked(&alone).is_empty(), "{name:?}: answered");
        // The question 3.5 s after it: said by it, asked once.
        let played = script(&[name, "What time is it?"]);
        let judged = Judged::default();
        let (engine, now) = lamp(&played, true, &judged);
        let mut engine = engine.looking_at_its_name(true).greeting_its_name(true);
        say_the_name(&mut engine, false, false);
        say_after(&mut engine, &now, Duration::from_millis(3_500)).await;
        assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
        let asked = asked(&played);
        assert_eq!(asked.len(), 1, "{name:?}: {asked:?}");
        assert!(
            words(&asked[0]).ends_with("What time is it?"),
            "{name:?}: {asked:?}"
        );
    }
    // A greeting with a question in it: asked as it is, at once.
    let whole = script(&["Hi Lamp, what time is it?"]);
    let judged = Judged::default();
    let (engine, _) = lamp(&whole, true, &judged);
    let mut engine = engine.looking_at_its_name(true).greeting_its_name(true);
    say_the_name(&mut engine, false, false);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
    let asked_whole = asked(&whole);
    assert_eq!(asked_whole.len(), 1, "{asked_whole:?}");
    assert_eq!(words(&asked_whole[0]), "Hi Lamp, what time is it?");
    // An answer that is food, or an everyday word and food ("chicken or
    // lamb?"), in the window as the rule lets it out: answered as itself, at
    // once, switch on (the Reviewer-lead's P2-1 on #10037).
    for answer in ["Lamb.", "Okay, lamb.", "Oh, lamb."] {
        let played = script(&[answer]);
        let judged = Judged::default();
        let (engine, _) = lamp(&played, true, &judged);
        let mut engine = engine
            .taking_simple_calls()
            .heeding(Arc::new(|_, _, _, _, _| None))
            .looking_at_its_name(true)
            .greeting_its_name(true);
        say_the_name(&mut engine, false, false);
        tokio::time::sleep(Duration::from_millis(500)).await;
        let asked = asked(&played);
        assert_eq!(asked.len(), 1, "{answer:?}: answered within 0.5 s");
        assert_eq!(words(&asked[0]), answer);
    }
    // Off: "Hi Lamp." is answered at once, before any question after it.
    let played = script(&["Hi Lamp."]);
    let judged = Judged::default();
    let (engine, _) = lamp(&played, true, &judged);
    let mut engine = engine.looking_at_its_name(true).greeting_its_name(false);
    say_the_name(&mut engine, false, false);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(
        asked(&played).len(),
        1,
        "off: answered within 0.5 s, before the question"
    );
    assert_eq!(words(&asked(&played)[0]), "Hi Lamp.");
}

/// [`greeted_name_alone`]: the name after a calling greeting, said once or
/// twice or heard as "Lamb" after one, is the name alone; any other word is
/// not, nor "Lamb" bare or after "ok", "okay" or "oh".
#[test]
fn a_greeted_name_is_the_name_alone_and_nothing_more_is() {
    for alone in [
        "Lamp.",
        "Hey Lamp",
        "Hi Lamp.",
        "Hello, Lamp.",
        "Oh hi Lamp",
        "Hi Lamb.",
        "Hello Lamp, Lamp.",
    ] {
        assert!(greeted_name_alone(alone), "{alone:?}");
    }
    for not in [
        "Hi Lamp, what time is it?",
        "Hello there",
        "Hi",
        "Lamp is broken.",
        "Hi there Lamp",
        "Turn the lamp off.",
        "Hello hello hi hey Lamp",
        "",
        // Food, and everyday words before it (the Reviewer-lead's P2-1).
        "Lamb.",
        "Lamb!",
        "Lamb, lamb.",
        "Okay, lamb.",
        "Ok lamb",
        "Oh, lamb.",
        "Oh. Lamb?",
    ] {
        assert!(!greeted_name_alone(not), "{not:?}");
    }
}

/// Seventh's ROW FAIL on Finn (#9784, 10 Dec 15:35: scene B answered 6 of 40
/// with `LAMP_NAME_ALONE_LOOKS` against 20 of 40 without). `LAMP_SIMPLE_CALL`,
/// "Hey Lamp." heard by lamp-name, the question 2 s after it, and nothing
/// shows one person said both (a voice from a speaker, no face): the
/// question is judged as its own and held, and the name is answered in its
/// place, as with the switch off; the look holds only a name nothing came
/// after. With one face seen speaking both, the question is said by it,
/// either way.
#[tokio::test(start_paused = true)]
async fn looking_at_its_name_a_heard_call_is_still_answered_in_a_held_lines_place() {
    for (looks, one_face) in [(false, false), (true, false), (false, true), (true, true)] {
        let played = script(&["Hey Lamp.", "What time is it?"]);
        let judged = Judged::default();
        let (engine, now) = lamp_said(
            &played,
            true,
            &judged,
            Some(if one_face {
                ONE_FACE
            } else {
                Joined::Not("no voice check, and no one face was seen speaking both".to_owned())
            }),
            &Kept::default(),
        );
        let mut engine = engine
            .taking_simple_calls()
            .looking_at_its_name(looks)
            .judging_kept_lines(Arc::new(|_, _, _| true));
        say_the_name(&mut engine, true, true);
        say_after(&mut engine, &now, Duration::from_millis(2_000)).await;
        turn_within(&mut engine, Duration::from_secs(8)).await;
        let asked = asked(&played);
        assert_eq!(
            asked.len(),
            1,
            "looks {looks}, one face {one_face}: {asked:?}"
        );
        let expected = if one_face {
            "Hey Lamp. What time is it?"
        } else {
            "Hey Lamp."
        };
        assert_eq!(
            last_words(&asked[0]).and_then(Message::words),
            Some(expected),
            "looks {looks}, one face {one_face}"
        );
    }
}

/// `LAMP_CALLED_NAME_JOINS` (#9784, the PM 16:38): under `LAMP_SIMPLE_CALL`,
/// "Hey Lamp." lamp-name heard, the question 2 s after it, and nothing
/// shows one person said both (a voice from a speaker, no face seen): on,
/// the question is said by the name and asked; off, only the name is
/// answered in its place (Finn, 10 Dec, scene B: the question lost). Two
/// faces seen speaking them, the name's own line not let out as a call, or
/// the lamp asleep for the night: as off, or nothing.
#[tokio::test(start_paused = true)]
async fn with_simple_call_a_called_names_line_takes_a_question_nothing_tells_apart() {
    use crate::second_provider::{
        NOTHING_KEPT_OF_THE_ROOM, NOTHING_TELLS_ONE_SPEAKER, ROOM_NOT_KNOWN_QUIET,
        TWO_FACES_SPEAKING,
    };
    // The worker's whys (`same_speaker`, `no_second_person`): what was
    // missing, then the last sign.
    const MISSING: &str = "no voice check, and no one face was seen speaking both";
    // For want of a sign: the room, with no face in view, not known to be quiet.
    let no_sign = || {
        Joined::Not(format!(
            "{MISSING}; no face in view at request 1's end, no face in view at request 2's{ROOM_NOT_KNOWN_QUIET}"
        ))
    };
    let no_room = || Joined::Not(format!("{MISSING}; {NOTHING_KEPT_OF_THE_ROOM} 1"));
    let no_check = || Joined::Not(NOTHING_TELLS_ONE_SPEAKER.to_owned());
    // Signs of a second person (Reviewer 3's HOLD on #10108).
    let two_faces = || Joined::Not(TWO_FACES_SPEAKING.to_owned());
    let another = || {
        Joined::Not(format!(
            "{MISSING}; another voice or two faces speaking in the conversation (request 3)"
        ))
    };
    let two_in_view = || {
        Joined::Not(format!(
            "{MISSING}; 2 faces in view at request 1's end, 1 face in view at request 2's"
        ))
    };
    let busy = || {
        Joined::Not(format!(
            "{MISSING}; no face in view at request 1's end, no face in view at request 2's, in a busy room"
        ))
    };
    // One face in view at each (`one_speaker`, #10173): in a room not known
    // to be quiet, the want of a sign; in a busy one, a sign of a second.
    const ONE_EACH: &str = "no sign of a second person: 1 face in view at request 1's end, 1 face in view at request 2's, no other voice heard and no two faces seen speaking in the conversation";
    let one_each_not_known = || Joined::Not(format!("{ONE_EACH}{ROOM_NOT_KNOWN_QUIET}"));
    let one_each_busy = || Joined::Not(format!("{ONE_EACH}, but not both in a quiet room"));
    let night = |asleep: bool| -> crate::second_provider::NightRest { Arc::new(move || asleep) };
    const JOINED: Option<&str> = Some("Hey Lamp. What time is it?");
    const NAME: Option<&str> = Some("Hey Lamp.");
    // (switch, the one-speaker verdict, the name's line let out, asleep, asked)
    type Case = (bool, fn() -> Joined, bool, bool, Option<&'static str>);
    let cases: [Case; 14] = [
        (false, no_sign, true, false, NAME),
        (true, no_sign, true, false, JOINED),
        (true, one_each_not_known, true, false, JOINED),
        (true, one_each_busy, true, false, NAME),
        (true, no_room, true, false, JOINED),
        (true, no_check, true, false, JOINED),
        (true, two_faces, true, false, NAME),
        (true, another, true, false, NAME),
        (true, two_in_view, true, false, NAME),
        (true, busy, true, false, NAME),
        (
            true,
            || Joined::Not("two voices (cosine 0.12)".to_owned()),
            true,
            false,
            NAME,
        ),
        (true, no_sign, false, false, None),
        (true, no_sign, true, true, None),
        (false, || ONE_FACE, true, false, JOINED),
    ];
    for (on, said, let_out, asleep, expected) in cases {
        let played = script(&["Hey Lamp.", "What time is it?"]);
        let judged = Judged::default();
        let (engine, now) = lamp_said(&played, true, &judged, Some(said()), &Kept::default());
        let mut engine = engine
            .taking_simple_calls()
            .joining_a_called_names_line(on)
            .judging_kept_lines(Arc::new(move |_, _, _| let_out));
        if asleep {
            engine = engine.resting_through_sounds(night(true));
        }
        say_the_name(&mut engine, true, true);
        say_after(&mut engine, &now, Duration::from_millis(2_000)).await;
        turn_within(&mut engine, Duration::from_secs(8)).await;
        let asked = asked(&played);
        let case = format!("on {on}, {:?}, let out {let_out}, asleep {asleep}", said());
        match expected {
            Some(words) => {
                assert_eq!(asked.len(), 1, "{case}: {asked:?}");
                assert_eq!(
                    last_words(&asked[0]).and_then(Message::words),
                    Some(words),
                    "{case}"
                );
            }
            None => assert!(asked.is_empty(), "{case}: {asked:?}"),
        }
    }
}

/// `LAMP_NAME_ALONE_LOOKS` with `LAMP_CALLED_NAME_JOINS` (#10173, Core Loop):
/// under `LAMP_SIMPLE_CALL`, a called "Hey Lamp." alone gets the look and no
/// reply, and the question said after it, with nothing that shows a second
/// person (a voice from a speaker, no face seen), is said by it and asked
/// once, as one line. At 2 s, inside the carry, and at 3.5 s, past the 2.5 s
/// carry but inside the look's 5 s hold: scene B's gaps on Finn ran 2.86 to
/// 6.67 s (median 3.48 s, #9784). The look alone held these questions on
/// Alex, 10 Dec (#9784: 20 of 22 begun in the wait held); the join is what
/// keeps the call. Two faces seen speaking: the question is not joined, and
/// the name, held by the look, is not answered either.
#[tokio::test(start_paused = true)]
async fn looking_and_joining_a_called_name_takes_the_question_after_it_without_a_reply() {
    use crate::second_provider::{ROOM_NOT_KNOWN_QUIET, TWO_FACES_SPEAKING};
    const MISSING: &str = "no voice check, and no one face was seen speaking both";
    let no_sign = || {
        Joined::Not(format!(
            "{MISSING}; no face in view at request 1's end, no face in view at request 2's{ROOM_NOT_KNOWN_QUIET}"
        ))
    };
    let two_faces = || Joined::Not(TWO_FACES_SPEAKING.to_owned());
    // (the one-speaker verdict, the question's gap after the name, asked)
    type Case = (fn() -> Joined, u64, Option<&'static str>);
    let cases: [Case; 4] = [
        (no_sign, 2_000, Some("Hey Lamp. What time is it?")),
        (no_sign, 3_500, Some("Hey Lamp. What time is it?")),
        (two_faces, 2_000, None),
        (two_faces, 3_500, None),
    ];
    for (said, gap_ms, expected) in cases {
        let played = script(&["Hey Lamp.", "What time is it?"]);
        let judged = Judged::default();
        let (engine, now) = lamp_said(&played, true, &judged, Some(said()), &Kept::default());
        let mut engine = engine
            .taking_simple_calls()
            .looking_at_its_name(true)
            .joining_a_called_names_line(true)
            .judging_kept_lines(Arc::new(|_, _, _| true));
        say_the_name(&mut engine, true, true);
        let case = format!("{:?}, gap {gap_ms} ms", said());
        // One ask in all, the joined line: nothing was asked for the name
        // alone, so no "Yes?" landed on the question.
        say_after(&mut engine, &now, Duration::from_millis(gap_ms)).await;
        turn_within(&mut engine, Duration::from_secs(8)).await;
        let asked = asked(&played);
        match expected {
            Some(words) => {
                assert_eq!(asked.len(), 1, "{case}: {asked:?}");
                assert_eq!(
                    last_words(&asked[0]).and_then(Message::words),
                    Some(words),
                    "{case}"
                );
            }
            None => assert!(
                asked.iter().all(|ask| {
                    last_words(ask).and_then(Message::words) != Some("Hey Lamp. What time is it?")
                }),
                "{case}: joined: {asked:?}"
            ),
        }
    }
}

/// Builder 4's busy-room finding on lamp-dbda (#9697, 11 Dec: of 165
/// answers written, 55 never played, 37 of them with a wordless line next)
/// at the bare call: a wordless room sound 1.5 s after "Hey Lamp." does not
/// use up the call. With the look and the join, the question begun 2 s
/// after that sound (3.5 s after the name, inside the look's 5 s hold) is
/// still said by the name and asked once, as one line; the sound is never
/// answered.
#[tokio::test(start_paused = true)]
async fn looking_and_joining_a_wordless_sound_after_the_call_keeps_it_for_the_question() {
    use crate::second_provider::ROOM_NOT_KNOWN_QUIET;
    const MISSING: &str = "no voice check, and no one face was seen speaking both";
    async fn line(
        engine: &mut Engine,
        now: &Arc<Mutex<Instant>>,
        request: u64,
        after: Duration,
        since_us: u64,
        sound: bool,
    ) -> u64 {
        tokio::time::sleep(after).await;
        *now.lock().unwrap() += after;
        let at_us = since_us + after.as_micros() as u64;
        engine.submit(start(request));
        engine.submit(audio_at(request, at_us));
        engine.submit(ended(request, sound));
        at_us
    }
    let played = script(&["Hey Lamp.", "", "What time is it?"]);
    let judged = Judged::default();
    let no_sign = Joined::Not(format!(
        "{MISSING}; no face in view at request 1's end, no face in view at request 2's{ROOM_NOT_KNOWN_QUIET}"
    ));
    let (engine, now) = lamp_said(&played, true, &judged, Some(no_sign), &Kept::default());
    let mut engine = engine
        .taking_simple_calls()
        .looking_at_its_name(true)
        .joining_a_called_names_line(true)
        .judging_kept_lines(Arc::new(|_, _, _| true));
    say_the_name(&mut engine, true, true);
    let at = line(
        &mut engine,
        &now,
        2,
        Duration::from_millis(1_500),
        NAME_READ_US,
        true,
    )
    .await;
    line(
        &mut engine,
        &now,
        3,
        Duration::from_millis(2_000),
        at,
        false,
    )
    .await;
    turn_within(&mut engine, Duration::from_secs(8)).await;
    let asked = asked(&played);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(
        last_words(&asked[0]).and_then(Message::words),
        Some("Hey Lamp. What time is it?")
    );
}

/// A retained decision alone cannot overrule an unknown speaker verdict.
/// Check both ways of resolving the original admission independently.
#[tokio::test(start_paused = true)]
async fn words_rule_keeps_the_decision_but_respects_an_unknown_speaker_verdict() {
    use crate::second_provider::{name_rule, name_ruler, worker::Heeding};
    let _one = crate::provider_worker::tests::one_thread();
    let mut outcomes = Vec::new();
    for (case, first, score, settled, expected) in [
        ("evaluated", "Hey Lamp.", Some(0.95), false, true),
        ("settled", "Hey Lamp.", Some(0.95), true, true),
        ("refused", "OK Lamp.", Some(0.95), false, false),
        ("no_steps", "Hey Lamp.", None, false, false),
        ("empty", "", Some(0.95), false, false),
        ("retired", "Hey Lamp.", Some(0.95), true, false),
        ("private", "Hey Lamp.", Some(0.95), true, false),
        ("privacy_reopened", "Hey Lamp.", Some(0.95), true, false),
        ("stopped", "Hey Lamp.", Some(0.95), true, false),
    ] {
        let (looks, joined) = (true, false);
        let second = "What time is it?";
        let played = script(&[first, second]);
        let rule = Arc::new(name_ruler::Ruler::unread(name_rule::Bars::FROZEN));
        if let Some(score) = score {
            rule.step(NAME_HEARD_US, score);
        }
        let mut heeding = Heeding::new(true, false, None, None);
        heeding.as_the_only_voice(true, false);
        heeding.hearing_only_said_to_me();
        heeding.taking_simple_calls();
        heeding.ruling_by_name_words(Arc::clone(&rule));
        let heeding = Arc::new(Mutex::new(heeding));
        let heed = Arc::clone(&heeding);
        let kept = Arc::clone(&heeding);
        let verdicts = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&verdicts);
        let (engine, now) = lamp_said(
            &played,
            true,
            &Judged::default(),
            Some(if joined {
                ONE_FACE
            } else {
                Joined::Not("no voice check, and no one face was seen speaking both".to_owned())
            }),
            &Kept::default(),
        );
        let mut engine = engine
            .taking_simple_calls()
            .judging_call_words(true)
            .joining_a_called_names_line(true)
            .looking_at_its_name(looks)
            .ruling_by_name_words(Arc::clone(&rule))
            .heeding(Arc::new(move |request, window, words, continues, lead| {
                let verdict = heed
                    .lock()
                    .unwrap()
                    .heed_led(request, window, words, continues, lead);
                seen.lock().unwrap().push((request, verdict));
                verdict
            }))
            .judging_kept_lines(Arc::new(move |request, window, words| {
                kept.lock().unwrap().simple_lets_out(request, window, words)
            }));
        say_the_name(&mut engine, true, true);
        let gap = Duration::from_millis(2_000);
        tokio::time::sleep(gap).await;
        *now.lock().unwrap() += gap;
        if settled {
            assert!(rule.rule(1, NAME_READ_US).unwrap().1.is_ok());
        }
        match case {
            "retired" => rule.retire(1),
            "private" => rule.privacy(true, true),
            "privacy_reopened" => {
                rule.privacy(true, true);
                rule.privacy(false, true);
            }
            _ => {}
        }
        if case != "stopped" {
            assert_eq!(
                rule.kept_call(1, NAME_READ_US) == Some(true),
                expected,
                "{case}"
            );
        }
        let mut next = start(2);
        if let ProviderInput::Start { after_stop, .. } = &mut next {
            *after_stop = case == "stopped";
        }
        engine.submit(next);
        engine.submit(audio_at(2, NAME_READ_US + 2_000_000));
        engine.submit(ended(2, false));
        turn_within(&mut engine, Duration::from_secs(8)).await;
        assert!(verdicts.lock().unwrap().contains(&(2, Some(SIMPLE_HELD))));
        let asks = asked(&played);
        let question_asked = asks.iter().any(|ask| {
            last_words(ask)
                .and_then(Message::words)
                .is_some_and(|words| words.ends_with("What time is it?"))
        });
        outcomes.push((case, question_asked, false));
        *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    }
    assert!(
        outcomes
            .iter()
            .all(|(_, asked, expected)| asked == expected),
        "{outcomes:?}"
    );
}

/// M2: use the worker's active rule, not a stubbed play decision.
fn m2_call(played: &Arc<Script>, score: f32) -> (Engine, Arc<Mutex<Instant>>) {
    use crate::second_provider::{name_rule, name_ruler, worker::Heeding};
    let bars = name_rule::Bars::from(Some("0.999,0.3,0.5,0.1,off,off,0.9")).unwrap();
    let rule = Arc::new(name_ruler::Ruler::unread(bars));
    rule.step(NAME_HEARD_US, score);
    let mut heed = Heeding::new(true, false, None, None);
    heed.as_the_only_voice(true, false);
    heed.hearing_only_said_to_me();
    heed.taking_simple_calls();
    heed.ruling_by_name_words(Arc::clone(&rule));
    let heed = Arc::new(Mutex::new(heed));
    let kept = Arc::clone(&heed);
    let (engine, now) = lamp_said(
        played,
        true,
        &Judged::default(),
        Some(Joined::Not(format!(
            "no voice check, and no one face was seen speaking both; {} 1",
            crate::second_provider::NOTHING_KEPT_OF_THE_ROOM
        ))),
        &Kept::default(),
    );
    (
        engine
            .taking_simple_calls()
            .judging_call_words(true)
            .joining_a_called_names_line(true)
            .looking_at_its_name(true)
            .ruling_by_name_words(rule)
            .heeding(Arc::new(move |request, window, words, continues, lead| {
                heed.lock()
                    .unwrap()
                    .heed_led(request, window, words, continues, lead)
            }))
            .judging_kept_lines(Arc::new(move |request, window, words| {
                kept.lock().unwrap().simple_lets_out(request, window, words)
            })),
        now,
    )
}

/// #10460 c7671208613 and c7671383700. Synthetic greetings reproduce
/// the measured best steps and raw word counts, never a person's words.
#[tokio::test(start_paused = true)]
async fn m2_daytime_names_get_one_fixed_answer_after_the_wait() {
    let _one = crate::provider_worker::tests::one_thread();
    for (row, score, count) in [
        ("w55", 0.999875, 3),
        ("w128", 0.959886, 2),
        ("w288", 0.999437, 2),
        ("w308", 0.999989, 2),
        ("w363", 0.989586, 3),
        ("w381", 0.996536, 2),
        ("t29", 0.9999995, 3),
        ("t98", 0.990514, 2),
        ("t223", 0.955711, 2),
        ("t251", 0.984358, 2),
        ("t268", 0.999964, 3),
        ("t278", 0.999991, 2),
    ] {
        let played = script(&[if count == 3 {
            "Hey Lamp, Lamp."
        } else {
            "Hey Lamp."
        }]);
        let (engine, _) = m2_call(&played, score);
        let (mut engine, told) = telling(engine);
        say_the_name(&mut engine, true, true);
        tokio::time::sleep(Duration::from_millis(4800)).await;
        assert!(played.spoken.lock().unwrap().is_empty(), "{row}");
        let events = turn_within(&mut engine, Duration::from_millis(400)).await;
        assert!(
            events.iter().any(|e| e.starts_with("audio:")),
            "{row} {events:?}"
        );
        assert_eq!(played.spoken.lock().unwrap().concat(), "Yes?", "{row}");
        assert!(asked(&played).is_empty(), "{row}");
        assert_eq!(
            *told.lock().unwrap(),
            [(1, lamp_msgs::TurnVerdict::Answered)],
            "{row}"
        );
        *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    }
}

#[tokio::test(start_paused = true)]
async fn m2_pause_22_and_23_answer_the_question_without_acknowledging_the_name() {
    let _one = crate::provider_worker::tests::one_thread();
    for (row, gap, question, called) in [
        (22, 3094, "What time is it in London?", true),
        (22, 3094, "What time is it in London?", false),
        (23, 3262, "What time is it?", true),
        (23, 3262, "What time is it?", false),
    ] {
        let played = script(&["Hey Lamp.", question]);
        *played.chats.lock().unwrap() = [vec![text("Noon."), Ok(ChatEvent::Done)]].into();
        let (engine, now) = m2_call(&played, 0.95);
        let (mut engine, told) = telling(engine);
        say_the_name(&mut engine, called, true);
        say_after(&mut engine, &now, Duration::from_millis(gap)).await;
        let events = turn_within(&mut engine, Duration::from_secs(8)).await;
        let asks = asked(&played);
        assert_eq!(asks.len(), 1, "{row}");
        assert!(
            last_words(&asks[0])
                .and_then(Message::words)
                .is_some_and(|s| s.ends_with(question)),
            "{row}"
        );
        assert!(events.iter().any(|e| e == "said:Noon."), "{row} {events:?}");
        assert!(!events.iter().any(|e| e == "said:Yes?"), "{row}");
        assert_eq!(
            *told.lock().unwrap(),
            [(2, lamp_msgs::TurnVerdict::Answered)],
            "{row}"
        );
        *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    }
}

#[tokio::test(start_paused = true)]
async fn m2_daytime_ack_requires_active_admission_and_daylight() {
    let _one = crate::provider_worker::tests::one_thread();
    for (first, score, night) in [
        ("Hey Lamp.", 0.95, true),
        ("OK Lamp.", 0.95, false),
        ("Hey Lamp.", 0.12, false),
        ("", 1.0, false),
    ] {
        let played = script(&[first]);
        let (engine, _) = m2_call(&played, score);
        let mut engine = engine.resting_through_sounds(Arc::new(move || night));
        say_the_name(&mut engine, true, true);
        let events = turn_within(&mut engine, Duration::from_secs(8)).await;
        assert!(
            !events.iter().any(|e| e.starts_with("audio:")),
            "{first} {events:?}"
        );
        assert!(asked(&played).is_empty());
        *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
    }
}

/// #10491: neither the refused question nor its successor can borrow
/// a name, even if the coordinator had marked it Called.
#[tokio::test(start_paused = true)]
async fn m2_refused_join_cannot_reopen_on_either_line() {
    use crate::second_provider::{NOTHING_KEPT_OF_THE_ROOM, TWO_FACES_SPEAKING};
    let _one = crate::provider_worker::tests::one_thread();
    let missing = "no voice check, and no one face was seen speaking both";
    for called in [false, true] {
        for (enabled, reason) in [
            (true, Joined::Not(TWO_FACES_SPEAKING.into())),
            (true, Joined::Not("two voices (cosine 0.12)".into())),
            (
                true,
                Joined::Not(format!(
                    "{missing}; another voice or two faces speaking in the conversation (request 3)"
                )),
            ),
            (
                true,
                Joined::Not(format!(
                    "{missing}; 2 faces in view at request 1's end, 1 face in view at request 2's"
                )),
            ),
            (
                true,
                Joined::Not(format!(
                    "{missing}; no face in view at request 1's end, no face in view at request 2's, in a busy room"
                )),
            ),
            (true, Joined::Not("unknown".into())),
            (
                true,
                Joined::Coming(Box::new(Joined::Not(format!(
                    "{missing}; {NOTHING_KEPT_OF_THE_ROOM} 1"
                )))),
            ),
            (
                false,
                Joined::Not(format!("{missing}; {NOTHING_KEPT_OF_THE_ROOM} 1")),
            ),
        ] {
            let played = script(&["Hey Lamp.", "The desk is ready.", "We can start now."]);
            let (engine, now) = m2_call(&played, 0.95);
            let engine = engine
                .joining_a_called_names_line(enabled)
                .telling_one_speaker(Arc::new(move |_, _| reason.clone()), Arc::new(|_, _| {}));
            let (mut engine, told) = telling(engine);
            say_the_name(&mut engine, called, true);
            say_after(&mut engine, &now, Duration::from_millis(3094)).await;
            turn_within(&mut engine, Duration::from_secs(8)).await;
            engine.submit(start(3));
            engine.submit(audio_at(3, NAME_READ_US + 7_000_000));
            engine.submit(ended(3, false));
            turn_within(&mut engine, Duration::from_secs(8)).await;
            assert!(asked(&played).is_empty());
            assert_eq!(
                *told.lock().unwrap(),
                [
                    (2, lamp_msgs::TurnVerdict::HeldBack),
                    (3, lamp_msgs::TurnVerdict::HeldBack)
                ]
            );
            *crate::room_told::room().lock().unwrap() = crate::room_told::RoomTold::new();
        }
    }
}

/// `LAMP_NAME_WORDS` (#9697; lamp-dbda, 11 Dec, DAY yw play 398, requests
/// 158 and 159: the name heard at 0.987 in the name's line, the line said
/// by it ruled no call on its own empty words). The line said by the name
/// is ruled with the name's own words before its own, as its window
/// already begins with the name's line. A name whose own words aren't the
/// call ("Life.", the coordinator's call), or a line not shown to be said
/// by the same person, keeps the line's own words.
#[tokio::test(start_paused = true)]
async fn the_words_rule_reads_a_line_said_by_the_name_with_the_names_own_words() {
    use crate::second_provider::name_rule::{Bars, Path, Refused};
    use crate::second_provider::name_ruler::Ruler;
    for (name, called, then, said, ruled) in [
        ("Hey Lamp.", false, "", Some(ONE_FACE), Ok(Path::Line)),
        (
            "Hey Lamp.",
            false,
            "What time is it?",
            Some(ONE_FACE),
            Ok(Path::Line),
        ),
        (
            "Life.",
            true,
            "What time is it?",
            Some(ONE_FACE),
            Err(Refused::NoPath),
        ),
        (
            "Hey Lamp.",
            false,
            "What time is it?",
            None,
            Err(Refused::NoPath),
        ),
    ] {
        let played = script(&[name, then]);
        let judged = Judged::default();
        let (engine, now) = lamp_said(&played, true, &judged, said.clone(), &Kept::default());
        let rule = Arc::new(Ruler::unread(Bars::DEFAULT));
        let mut engine = engine.ruling_by_name_words(rule.clone());
        say_the_name(&mut engine, called, false);
        say_after(&mut engine, &now, Duration::from_millis(1_200)).await;
        turn(&mut engine).await;
        // The name's hearing, in the window the line said by it is ruled
        // with: from the name's line's first sound.
        rule.step(NAME_HEARD_US, 0.62);
        assert_eq!(
            rule.rule(2, NAME_READ_US),
            Some((0.62, ruled)),
            "{name} then {then:?}, one speaker {}",
            said.is_some()
        );
    }
}
