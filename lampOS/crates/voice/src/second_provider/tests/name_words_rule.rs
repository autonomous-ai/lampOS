//! `LAMP_NAME_WORDS` (#9697) in the engine: a wake segment's second read
//! belongs to its turn. Reviewer-three's P2 on #9732: a read whose stream
//! was still opening, or whose queue was full, went on to send the turn's
//! captured sound after a stop, a mute or a privacy change. Here each of
//! the engine's own paths that ends a turn is taken while the read is held
//! up, and not one sample may go afterwards.
use super::*;
use crate::second_provider::name_rule::{Bars, Path, Refused};
use crate::second_provider::name_ruler::Ruler;

/// A spoken turn, request 1, whose name's score rose to 0.62 half a second
/// in, with 1.5 s of its sound given: its wake segment's second read is
/// asked for on a stream of its own, the second one opened. That stream
/// opens after `opens_after`, and its queue is full while `full`.
async fn a_turn_whose_second_read_is_held_up(
    opens_after: Option<Duration>,
    full: bool,
) -> (Engine, Arc<Script>, Arc<Ruler>) {
    a_turn_whose_second_read_is_held_up_carrying(opens_after, full, false).await
}

/// The same, with `LAMP_SECOND_NAME_CARRIES` as `carries`.
async fn a_turn_whose_second_read_is_held_up_carrying(
    opens_after: Option<Duration>,
    full: bool,
    carries: bool,
) -> (Engine, Arc<Script>, Arc<Ruler>) {
    let script = Arc::new(Script {
        heard: Mutex::new(VecDeque::from([Ok("What time is it?".to_owned())])),
        listen_after: Mutex::new(VecDeque::from([None, opens_after])),
        later_queues_full: Arc::new(AtomicBool::new(full)),
        ..Script::default()
    });
    let rule = Arc::new(Ruler::unread(Bars::DEFAULT));
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .carrying_the_name(carries)
        .ruling_by_name_words(rule.clone());
    engine.privacy((true, 1, true, 1));
    engine.submit(start(1));
    // The turn's own stream opens first.
    tokio::time::sleep(Duration::from_millis(1)).await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 1);
    let began = 10_000_000;
    rule.step(began + 500_000, 0.62);
    for frame in 0..150 {
        engine.submit(audio_at(1, frame + 1, began + frame * 10_000));
    }
    assert_eq!(
        script.listened.load(Ordering::Relaxed),
        2,
        "the second read's stream was asked for"
    );
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(second_reads_samples(&script), 0, "held up so far");
    (engine, script, rule)
}

/// The samples the second read's stream took.
fn second_reads_samples(script: &Script) -> usize {
    script.samples_each.lock().unwrap()[1].load(Ordering::SeqCst)
}

/// Each way the engine ends a turn or closes the microphone, taken while
/// the second read's stream is still opening and while its queue is full:
/// the read sends nothing afterwards, though the stream then opens and its
/// queue empties, and its result is no evidence. Left alone, the same read
/// sends its segment.
#[tokio::test(start_paused = true)]
async fn a_second_read_held_up_sends_nothing_after_the_engines_stop_or_privacy_paths() {
    for full in [false, true] {
        for how in [
            "left alone",
            "stop_through",
            "retire_through",
            "the next turn begun",
            "a mute",
            "a privacy close",
            "a privacy generation change",
            "the engine dropped",
        ] {
            let opens_after = (!full).then_some(Duration::from_millis(50));
            let (engine, script, rule) =
                a_turn_whose_second_read_is_held_up(opens_after, full).await;
            let mut engine = Some(engine);
            match how {
                "stop_through" => engine.as_mut().unwrap().stop_through(1),
                "retire_through" => engine.as_mut().unwrap().retire_through(1),
                "the next turn begun" => engine.as_mut().unwrap().submit(start(2)),
                "a mute" => engine.as_mut().unwrap().privacy((true, 1, false, 1)),
                "a privacy close" => engine.as_mut().unwrap().privacy((false, 2, false, 2)),
                "a privacy generation change" => {
                    engine.as_mut().unwrap().privacy((true, 2, true, 2));
                }
                "the engine dropped" => drop(engine.take()),
                _ => {}
            }
            // The stream opens, and its queue empties.
            script.later_queues_full.store(false, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(500)).await;
            let sent = second_reads_samples(&script);
            if how == "left alone" {
                // From the turn's first sound, 9.99 s, to 0.45 s after the
                // first step at 0.3 (10.5 s).
                assert_eq!(sent, 16 * 960, "full queue {full}");
                assert_eq!(
                    rule.rule(1, 10_000_000),
                    Some((0.62, Err(Refused::NoPath))),
                    "the script's second read has no words"
                );
                continue;
            }
            assert_eq!(
                sent, 0,
                "{how}, full queue {full}: the turn's sound was sent after it"
            );
            // Its result restores nothing, and nothing is waited for.
            let began = tokio::time::Instant::now();
            rule.settle(1, 10_000_000).await;
            assert_eq!(began.elapsed(), Duration::ZERO, "{how}");
            rule.with_ruled(|ruled, _| {
                ruled.back(
                    10_500_000,
                    crate::second_provider::name_rule::Read::Back(
                        crate::second_provider::name_rule::opening("Hey Lamp"),
                    ),
                );
            });
            assert_eq!(
                rule.rule(1, 10_000_000),
                Some((0.62, Err(Refused::NoPath))),
                "{how}, full queue {full}"
            );
            assert_eq!(rule.missed(), (0, 0), "{how}");
            drop(engine);
        }
    }
}

/// While the microphone is not allowed the engine keeps no sound for a
/// second read, and after it is allowed again only a new turn's is read.
#[tokio::test(start_paused = true)]
async fn while_muted_no_sound_is_kept_for_a_second_read() {
    let script = Arc::new(Script::default());
    let rule = Arc::new(Ruler::unread(Bars::DEFAULT));
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine.ruling_by_name_words(rule.clone());
    engine.privacy((true, 1, false, 1));
    rule.step(10_500_000, 0.62);
    rule.sound(
        &(script.clone() as Arc<dyn Services>),
        1,
        &vec![3; 16_000 * 2],
        11_500_000,
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 0);
    engine.privacy((true, 2, true, 2));
    rule.step(20_500_000, 0.62);
    rule.sound(
        &(script.clone() as Arc<dyn Services>),
        2,
        &vec![3; 16_000 * 2],
        21_500_000,
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(script.listened.load(Ordering::Relaxed), 1);
    assert_eq!(rule.rule(2, 20_000_000), Some((0.62, Err(Refused::NoPath))));
    let _ = Path::Sure;
}

/// Reviewer-three's remaining P2 on #9732: with `LAMP_SECOND_NAME_CARRIES`
/// (on in the product) a turn the coordinator called, ended and with its
/// words not back is kept running for its coming name, not dropped, when it
/// is retired or the next turn begins. Its second read ends at that
/// boundary all the same: nothing of its sound is sent afterwards, and its
/// result is no evidence. The turn's own words are still kept coming.
#[tokio::test(start_paused = true)]
async fn a_turn_kept_for_its_coming_name_still_loses_its_second_read_when_retired() {
    for full in [false, true] {
        for how in ["left alone", "retire_through", "the next turn begun"] {
            let opens_after = (!full).then_some(Duration::from_millis(50));
            let (mut engine, script, rule) =
                a_turn_whose_second_read_is_held_up_carrying(opens_after, full, true).await;
            // Called and ended, and no yield: its words are not back.
            engine.submit(ProviderInput::Called {
                request: 1,
                privacy_generation: 1,
            });
            engine.submit(end(1));
            match how {
                "retire_through" => engine.retire_through(1),
                "the next turn begun" => engine.submit(start(2)),
                _ => {}
            }
            if how != "left alone" {
                assert_eq!(
                    engine.superseded.as_ref().map(|turn| turn.request),
                    Some(1),
                    "{how}: the turn is kept for its coming name, not dropped"
                );
            }
            script.later_queues_full.store(false, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(500)).await;
            let sent = second_reads_samples(&script);
            if how == "left alone" {
                assert_eq!(sent, 16 * 960, "full queue {full}");
                continue;
            }
            assert_eq!(
                sent, 0,
                "{how}, full queue {full}: the turn's sound was sent after it"
            );
            rule.with_ruled(|ruled, _| {
                ruled.back(
                    10_500_000,
                    crate::second_provider::name_rule::Read::Back(
                        crate::second_provider::name_rule::opening("Hey Lamp"),
                    ),
                );
            });
            assert_eq!(
                rule.rule(1, 10_000_000),
                Some((0.62, Err(Refused::NoPath))),
                "{how}, full queue {full}"
            );
            assert_eq!(rule.missed(), (0, 0), "{how}");
        }
    }
}

/// #9697, 11 Dec (lamp-dbda, DAY yw play 267, request 98: 0.997 in its
/// window, no words back, no `Called`, and no rule line): a line whose
/// words came back empty is a call when the words rule makes its hearing
/// one, by the second read of its wake segment or the sure path only, and
/// it is asked as the name. A read of no words or of other words, or
/// nothing heard in its window, leaves it a sound, as before.
#[tokio::test(start_paused = true)]
async fn a_line_of_no_words_is_a_call_only_when_the_words_rule_makes_it_one() {
    for (read, score, called) in [
        ("Hey Lamp", Some(0.62), true),
        ("", Some(0.62), false),
        ("What time is it?", Some(0.62), false),
        ("", Some(0.9995), true),
        ("Hey Lamp", None, false),
    ] {
        let script = Arc::new(Script {
            heard: Mutex::new(VecDeque::from([Ok(String::new()), Ok(read.to_owned())])),
            chats: Mutex::new(
                [vec![text("Yes?"), Ok(ChatEvent::Done)]]
                    .into_iter()
                    .collect(),
            ),
            ..Script::default()
        });
        let rule = Arc::new(Ruler::unread(Bars::DEFAULT));
        let (engine, _, _) = scripted(script.clone());
        let mut engine = engine.ruling_by_name_words(rule.clone());
        engine.privacy((true, 1, true, 1));
        engine.submit(start(1));
        tokio::time::sleep(Duration::from_millis(1)).await;
        let began = 10_000_000;
        if let Some(score) = score {
            rule.step(began + 500_000, score);
        }
        for frame in 0..150 {
            engine.submit(audio_at(1, frame + 1, began + frame * 10_000));
        }
        engine.submit(end(1));
        let heard = turn_within(&mut engine, Duration::from_secs(5)).await;
        let asked = script.asked.lock().unwrap().clone();
        let case = format!("read {read:?} at {score:?}: {heard:?}");
        if called {
            assert_eq!(asked.len(), 1, "{case}");
            assert_eq!(
                asked[0].last(),
                Some(&Message::user(crate::second_provider::CALLED_WORDS)),
                "{case}"
            );
        } else {
            assert!(asked.is_empty(), "{case}: {asked:?}");
        }
    }
}

/// Builder 4's pre-read on #10175 (point 3), the PM's condition for
/// shipping the rule: a line the conversation's window lets out already
/// (`Engine::telling_the_window`) waits for no second read, since the one
/// rule plays it whatever the read says. The same line outside the window
/// still waits for its read, here one whose stream never opens: 3 s.
#[tokio::test(start_paused = true)]
async fn a_line_the_window_lets_out_waits_for_no_second_read() {
    for in_window in [true, false] {
        let script = Arc::new(Script {
            heard: Mutex::new(VecDeque::from([Ok("What time is it?".to_owned())])),
            listen_after: Mutex::new(VecDeque::from([None, Some(Duration::from_secs(60))])),
            ..Script::default()
        });
        let rule = Arc::new(Ruler::unread(Bars::DEFAULT));
        let (engine, _, _) = scripted(script.clone());
        let asked: Arc<Mutex<Vec<u64>>> = Arc::default();
        let seen = asked.clone();
        let mut engine = engine
            .ruling_by_name_words(rule.clone())
            .heeding(Arc::new(move |request, _, _, _, _| {
                seen.lock().unwrap().push(request);
                None
            }))
            .telling_the_window(Arc::new(move |_, words| {
                in_window && words.chars().any(char::is_alphanumeric)
            }));
        engine.privacy((true, 1, true, 1));
        engine.submit(start(1));
        tokio::time::sleep(Duration::from_millis(1)).await;
        let began = 10_000_000;
        rule.step(began + 500_000, 0.62);
        for frame in 0..150 {
            engine.submit(audio_at(1, frame + 1, began + frame * 10_000));
        }
        let ended = tokio::time::Instant::now();
        engine.submit(end(1));
        let mut waited = None;
        for _ in 0..400 {
            tokio::time::sleep(Duration::from_millis(10)).await;
            if !asked.lock().unwrap().is_empty() {
                waited = Some(ended.elapsed());
                break;
            }
        }
        let waited = waited.expect("the line was heeded");
        if in_window {
            assert!(
                waited < Duration::from_millis(200),
                "in the window: {waited:?}"
            );
        } else {
            assert!(
                waited >= Duration::from_millis(2_500),
                "outside it: {waited:?}"
            );
        }
        drop(engine);
    }
}
