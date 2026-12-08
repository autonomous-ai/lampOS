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

/// The provider records the final raw transcript before asking the worker's
/// decision hook; the guard requires no manually injected line classification.
#[tokio::test(start_paused = true)]
async fn sure_line_veto_sees_the_providers_current_raw_line_before_dispatch() {
    for enabled in [false, true] {
        let script = Arc::new(Script {
            heard: Mutex::new([Ok("Hey Lynn, are you coming?".to_owned())].into()),
            chats: Mutex::new([vec![text("Yes."), Ok(ChatEvent::Done)]].into()),
            ..Script::default()
        });
        let rule = Arc::new(Ruler::unread(Bars::DEFAULT).vetoing_sure_for_another_name(enabled));
        rule.step(10_500_000, 0.9996);
        let checked = Arc::new(AtomicBool::new(false));
        let (engine, _, _) = scripted(script.clone());
        let mut engine = engine
            .ruling_by_name_words(Arc::clone(&rule))
            .heeding(Arc::new({
                let checked = Arc::clone(&checked);
                move |request, (began, _), _, _, _| {
                    let expected = if enabled {
                        Err(Refused::SureAnotherName)
                    } else {
                        Ok(Path::Sure)
                    };
                    assert_eq!(rule.rule(request, began), Some((0.9996, expected)));
                    checked.store(true, Ordering::SeqCst);
                    expected.err().map(|_| crate::second_provider::SIMPLE_HELD)
                }
            }));
        engine.submit(start(1));
        engine.submit(audio_at(1, 1, 10_000_000));
        engine.submit(end(1));
        assert_eq!(turn(&mut engine).await.last().unwrap(), "complete");
        assert!(checked.load(Ordering::SeqCst));
        assert_eq!(script.asked.lock().unwrap().is_empty(), enabled);
        assert_eq!(
            script.listened.load(Ordering::Relaxed),
            1,
            "no second STT read"
        );
    }
}
