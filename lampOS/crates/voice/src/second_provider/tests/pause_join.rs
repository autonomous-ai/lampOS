//! `LAMP_ENDPOINT_PAUSE_JOIN` (#4449): "I need a gift for my sister." then,
//! after a thinking pause, "She likes reading." Smart Turn ended the first
//! piece at 0.98, and its answer began before the person went on. With the
//! switch the coordinator tells the route the line ended on a confident
//! verdict ([`ProviderInput::PauseJoin`]): its answer's first sound, and
//! any call of its chat, wait for the rest of the grace, so a piece begun
//! in it finds the first piece's words unheard and the route's own join
//! (`LAMP_JOIN_CUT_WORDS`) asks the two as one line. A line begun with the
//! lamp's name is never held as a short sound, with it or without it (#7834).
use super::*;

const FIRST: &str = "I need a gift for my sister.";
const SECOND: &str = "She likes reading.";
const FIRST_ANSWER: &str = "What does she enjoy?";
const SECOND_ANSWER: &str = "A good novel would suit her.";

/// One face seen speaking both, as the join's rule would say it.
const ONE_FACE: Joined = Joined::Same("one face seen speaking both");

fn kept(request: u64) -> ProviderInput {
    ProviderInput::PauseJoin {
        request,
        privacy_generation: 1,
        kept_ms: crate::pause_join::GRACE.as_millis() as u64,
    }
}

/// What a run gave: each output as a short label naming its request, what
/// each chat was asked, the calls run, and the requests unsaid.
struct Run {
    labels: Vec<String>,
    asked: Vec<Vec<Message>>,
    calls: Vec<String>,
    unsaid: Vec<u64>,
}

fn label(event: &ProviderOutput) -> Option<String> {
    match event {
        ProviderOutput::Audio { request, .. } => Some(format!("audio:{request}")),
        ProviderOutput::Transcript {
            request: Some(request),
            text,
            ..
        } if !text.is_empty() => Some(format!("said:{request}:{}", text.trim())),
        ProviderOutput::TurnComplete { request, .. } => Some(format!("complete:{request}")),
        ProviderOutput::TurnFailed { request, .. } => Some(format!("failed:{request}")),
        _ => None,
    }
}

/// Drains the engine's outputs into `labels` for `wait` of the test clock.
async fn drain_for(engine: &mut Engine, labels: &mut Vec<String>, wait: Duration) {
    let until = tokio::time::Instant::now() + wait;
    while let Ok(event) = tokio::time::timeout_at(until, engine.next()).await {
        if let Some(label) = label(&event)
            && labels.last() != Some(&label)
        {
            labels.push(label);
        }
    }
}

/// The first piece, ended on a confident verdict (the coordinator's
/// `PauseJoin`, sent before its `End` as the coordinator queues it, and
/// whether or not the route has the switch: off it is
/// ignored), its chat answering `first` (text, or a call); then, `gap`
/// after its end, the second piece, which `same` says one person said or
/// not. The route has the switch `on`, and the second route's join as the
/// product runs it.
async fn two_pieces(
    on: bool,
    gap: Duration,
    same: Joined,
    first: Vec<net::Result<ChatEvent>>,
) -> Run {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(FIRST.to_owned()), Ok(SECOND.to_owned())].into()),
        chats: Mutex::new(
            [
                first,
                vec![text(SECOND_ANSWER), Ok(ChatEvent::Done)],
                vec![text("Timer set."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    let (engine, calls, now) = scripted(script.clone());
    let unsaid: Arc<Mutex<Vec<u64>>> = Arc::default();
    let unsaying = unsaid.clone();
    let mut engine = engine
        .announcing(false)
        .joining_cut_words(Arc::new(move |_, _| same.clone()))
        .unsaying_joined(Arc::new(move |request| {
            unsaying.lock().unwrap().push(request)
        }))
        .joining_pauses(on);
    let mut labels = Vec::new();
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(kept(1));
    engine.submit(end(1));
    drain_for(&mut engine, &mut labels, gap).await;
    *now.lock().unwrap() += gap;
    engine.submit(start(2));
    engine.retire_through(1);
    engine.submit(audio(2, 1));
    engine.submit(end(2));
    loop {
        let event = tokio::time::timeout(Duration::from_secs(10), engine.next())
            .await
            .expect("request 2's turn ends");
        if let Some(label) = label(&event)
            && labels.last() != Some(&label)
        {
            labels.push(label);
        }
        if matches!(event, ProviderOutput::TurnComplete { request: 2, .. }) {
            break;
        }
    }
    let asked = script.asked.lock().unwrap().clone();
    let calls = calls.lock().unwrap().iter().map(|c| c.0.clone()).collect();
    let unsaid = unsaid.lock().unwrap().clone();
    Run {
        labels,
        asked,
        calls,
        unsaid,
    }
}

fn answered() -> Vec<net::Result<ChatEvent>> {
    vec![text(FIRST_ANSWER), Ok(ChatEvent::Done)]
}

fn joined() -> Message {
    Message::user(format!("{FIRST} {SECOND}"))
}

/// (a) The second piece begun 1.0 s after the first ended, one person
/// saying both: the two are asked as one line, and the first answer, its
/// chat already begun, never plays, says no word and leaves the thread.
/// Off (as before), the first answer plays at once and the second piece
/// is asked alone.
#[tokio::test(start_paused = true)]
async fn a_piece_begun_in_the_grace_is_joined_and_the_first_answer_never_plays() {
    let on = two_pieces(true, Duration::from_millis(1_000), ONE_FACE, answered()).await;
    assert_eq!(
        on.asked.last().unwrap().last(),
        Some(&joined()),
        "{:?}",
        on.asked
    );
    assert!(
        !on.labels
            .iter()
            .any(|l| l == "audio:1" || l.starts_with("said:1:")),
        "nothing of the dropped first answer goes out: {:?}",
        on.labels
    );
    assert!(
        on.labels.contains(&format!("said:2:{SECOND_ANSWER}"))
            && on.labels.contains(&"audio:2".to_owned()),
        "{:?}",
        on.labels
    );
    assert_eq!(on.unsaid, [1], "the dropped answer leaves the thread");

    let off = two_pieces(false, Duration::from_millis(1_000), ONE_FACE, answered()).await;
    let first_audio = off.labels.iter().position(|l| l == "audio:1");
    assert!(
        first_audio.is_some(),
        "off: the first answer plays: {:?}",
        off.labels
    );
    assert_eq!(
        off.asked.last().unwrap().last(),
        Some(&Message::user(SECOND)),
        "off: the second piece is asked alone"
    );
}

/// With nothing in the grace the answer plays as before, no sooner than
/// the grace's end; a piece begun after it (2.0 s) is a new turn, asked
/// alone, the first answer kept.
#[tokio::test(start_paused = true)]
async fn after_the_grace_the_answer_plays_and_the_next_piece_is_a_new_turn() {
    let began = tokio::time::Instant::now();
    let run = two_pieces(true, Duration::from_millis(2_000), ONE_FACE, answered()).await;
    assert!(
        run.labels.starts_with(&[
            format!("said:1:{FIRST_ANSWER}"),
            "audio:1".to_owned(),
            "complete:1".to_owned()
        ]),
        "{:?}",
        run.labels
    );
    assert_eq!(
        run.asked.last().unwrap().last(),
        Some(&Message::user(SECOND))
    );
    assert!(run.unsaid.is_empty());
    assert!(tokio::time::Instant::now() - began >= Duration::from_millis(2_000));
}

/// The answer's first sound waits for the grace, measured from when the
/// coordinator told the route; off, it goes out at once. The added wait is
/// the grace less the time the answer took anyway.
#[tokio::test(start_paused = true)]
async fn the_answer_waits_only_for_the_rest_of_the_grace() {
    for on in [false, true] {
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(FIRST.to_owned())].into()),
            chats: Mutex::new([answered()].into()),
            ..Script::default()
        });
        let (engine, _, _) = scripted(script);
        let mut engine = engine.announcing(false).joining_pauses(on);
        let began = tokio::time::Instant::now();
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        engine.submit(kept(1));
        engine.submit(end(1));
        let first_sound = loop {
            let event = tokio::time::timeout(Duration::from_secs(5), engine.next())
                .await
                .expect("the answer comes");
            if matches!(event, ProviderOutput::Audio { request: 1, .. }) {
                break tokio::time::Instant::now() - began;
            }
        };
        if on {
            assert!(first_sound >= crate::pause_join::GRACE, "{first_sound:?}");
            assert!(
                first_sound < crate::pause_join::GRACE + Duration::from_millis(50),
                "{first_sound:?}"
            );
        } else {
            assert!(
                first_sound < Duration::from_millis(50),
                "off: {first_sound:?}"
            );
        }
    }
}

fn timer_call() -> Vec<net::Result<ChatEvent>> {
    vec![
        Ok(ChatEvent::ToolCalls(vec![call(
            "c1",
            "set_timer",
            json!({"minutes": 5}),
        )])),
        Ok(ChatEvent::Done),
    ]
}

/// Reviewer-two's 1 on #4449: no call runs inside the grace. The first
/// piece's chat calls `set_timer` at once; the second piece, begun in the
/// grace, drops it, and the timer never runs. With nothing in the grace it
/// runs at the grace's end; off it runs at once, as before.
#[tokio::test(start_paused = true)]
async fn a_call_of_the_first_piece_never_runs_inside_the_grace() {
    let on = two_pieces(true, Duration::from_millis(1_000), ONE_FACE, timer_call()).await;
    assert!(
        on.calls.is_empty(),
        "the half request never acts: {:?}",
        on.calls
    );
    assert_eq!(on.asked.last().unwrap().last(), Some(&joined()));

    let after = two_pieces(true, Duration::from_millis(2_000), ONE_FACE, timer_call()).await;
    assert_eq!(after.calls, ["set_timer"], "past the grace the call runs");

    let off = two_pieces(false, Duration::from_millis(1_000), ONE_FACE, timer_call()).await;
    assert_eq!(off.calls, ["set_timer"], "off: it runs at once");
}

/// Reviewer-two's 2 on #4449: only the same person's pieces are joined,
/// by the route's own join and its guards. Sixth's P2 on #4916: "What time
/// is it?" and another person speaking 1 s after it, not joined: the
/// second line is asked alone, but the first, whose answer the grace kept
/// back and the cut dropped, is still answered, first, in the second's
/// answer (the model told its words), never lost. The first answer itself
/// never plays (it was cut short unheard).
#[tokio::test(start_paused = true)]
async fn pieces_said_by_two_people_are_not_joined_and_the_first_is_still_answered() {
    let run = two_pieces(
        true,
        Duration::from_millis(1_000),
        Joined::Not("two voices (cosine 0.12)".to_owned()),
        answered(),
    )
    .await;
    let last = run.asked.last().unwrap();
    assert_eq!(last.last(), Some(&Message::user(SECOND)), "{last:?}");
    assert!(
        !run.asked
            .iter()
            .any(|asked| asked.last() == Some(&joined())),
        "{:?}",
        run.asked
    );
    assert!(
        last.contains(&Message::system(crate::pause_join::earlier_line(FIRST))),
        "the first line is answered first: {last:?}"
    );
    assert!(
        !run.labels.contains(&"audio:1".to_owned()),
        "{:?}",
        run.labels
    );
    assert!(
        run.labels.contains(&"audio:2".to_owned()),
        "{:?}",
        run.labels
    );
    // Past the grace, or with the switch off, nothing is told: the cut is
    // the route's as before.
    for (on, gap) in [(true, 2_000), (false, 1_000)] {
        let run = two_pieces(
            on,
            Duration::from_millis(gap),
            Joined::Not("two voices (cosine 0.12)".to_owned()),
            answered(),
        )
        .await;
        assert!(
            !format!("{:?}", run.asked).contains("someone asked you something"),
            "{on} {gap}: {:?}",
            run.asked
        );
    }
}

/// A line ended as a short sound, heard as `heard`, with the switch `on`
/// and a rule `heed` judging its words: whether it was answered.
async fn sound_answered(on: bool, heard: &str, heed: Heed) -> bool {
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(heard.to_owned())].into()),
        chats: Mutex::new([vec![text("Yes?"), Ok(ChatEvent::Done)]].into()),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .announcing(false)
        .checking_sounds(true)
        .heeding(heed)
        .joining_pauses(on);
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    engine.submit(ProviderInput::End {
        request: 1,
        privacy_generation: 1,
        sound: true,
        cut_in: false,
    });
    let labels = turn(&mut engine).await;
    let asked = script.asked.lock().unwrap().len();
    asked > 0 && labels.iter().any(|label| label.starts_with("audio:"))
}

fn letting_all_out() -> Heed {
    Arc::new(|_, _, _, _, _| None)
}

/// (b), Reviewer-two's 3 on #4449: "Lamp, can you tell me", four words
/// past the name, ended as a short sound, is answered, with the switch and
/// since #7834 without it. The name later in a line (a television's "the
/// lamp is…") or not set off ("Lamp is broken") is still held, and so is a
/// sound with no name; the name's carry ([`NAME_FIRST_MORE`]) is
/// unchanged.
#[tokio::test(start_paused = true)]
async fn a_line_begun_with_the_name_is_never_held_as_a_short_sound() {
    for named in ["Lamp, can you tell me", "Hey Lamp, can you tell me what"] {
        assert!(
            sound_answered(true, named, letting_all_out()).await,
            "{named}"
        );
        assert!(
            sound_answered(false, named, letting_all_out()).await,
            "off: {named}"
        );
    }
    for unnamed in [
        "and the lamp is on sale now",
        "Lamp is broken again today",
        "¿Qué pasa con eso?",
    ] {
        assert!(
            !sound_answered(true, unnamed, letting_all_out()).await,
            "{unnamed}"
        );
    }
    assert_eq!(NAME_FIRST_MORE, 3, "the name's carry is unchanged");
}

/// #7698 (lamp-06c1, 18 Nov): a short sound with a word in it, not heard as
/// a short word, said while the lamp waits for a yes or no of its own
/// asking (`a_yes_held`; here a task read back), is the person's reply and
/// is judged as a line, whatever its words. With nothing waiting it is
/// held as before.
#[tokio::test(start_paused = true)]
async fn a_short_sound_while_the_lamp_waits_for_a_yes_is_judged_as_a_line() {
    let reply = "Yes, and Ada too";
    crate::agent_tasks::awaits_yes_here(Some(std::time::Instant::now()));
    let waiting = sound_answered(false, reply, letting_all_out()).await;
    crate::agent_tasks::awaits_yes_here(None);
    assert!(waiting, "a yes waits");
    assert!(
        !sound_answered(false, reply, letting_all_out()).await,
        "nothing waits"
    );
}

/// #4701's `LAMP_NAME_REPEAT_NOT_A_CALL` with (b): a line that opens with
/// the name but repeats the line before's end is no call by the rule, and
/// (b) never makes it one: (b) only lifts the short-sound hold, the rule
/// still judges the words. The rule here is the product's own
/// ([`crate::attention::Attention`], the repeat switch on), told the line
/// before, "I told her, lamp, turn it off.", and judging "Lamp, turn it
/// off, she said." begun 0.3 s after it. A line that is a call stays one.
#[tokio::test(start_paused = true)]
async fn a_repeated_name_stays_no_call_with_both_switches() {
    use crate::attention::{Attention, Verdict};
    use crate::room_told::Room;
    const S: u64 = 1_000_000;
    let judged_with = |before: &'static str, repeat: bool| -> Heed {
        Arc::new(move |_, _, words, _, _| {
            let mut attention = Attention::default();
            attention.speak_when_spoken_to(true);
            attention.ignore_name_in_passing(true);
            attention.count_stand_alone_ins(true);
            attention.not_calling_on_a_repeat(repeat);
            attention.began_at(70, 7, 10 * S);
            attention.heard(before);
            attention.ended(70, 11 * S + 200_000);
            attention.first_output_busy(70, Room::Busy, false, false, None);
            attention.began_at(71, 7, 11 * S + 500_000);
            attention.heard(words);
            attention.ended(71, 13 * S);
            match attention.first_output_busy(71, Room::Busy, false, false, None) {
                Some(Verdict::Hold(why)) => Some(why),
                _ => None,
            }
        })
    };
    let repeat = "Lamp, turn it off, she said.";
    let before = "I told her, lamp, turn it off.";
    assert!(
        !sound_answered(true, repeat, judged_with(before, true)).await,
        "both switches: the repeat stays no call"
    );
    assert!(
        sound_answered(true, repeat, judged_with(before, false)).await,
        "the repeat switch off: the name at its start is a call, and (b) lets it out"
    );
    assert!(
        sound_answered(
            true,
            "Lamp, what time is it?",
            judged_with("I need to finish the report.", true)
        )
        .await,
        "both switches: a call after an unrelated line is answered"
    );
}

/// Lines said 1.0 s apart, each in the grace of the one before, every one
/// but the last ended on a confident verdict ([`kept`]): `heard` their
/// words, `chats` each chat's answer in order, `same` whether one person
/// said a pair, `setup` the engine's other switches. The route has the
/// switch on and the second route's join, until the last line's turn ends.
async fn lines_in_the_grace(
    heard: &[&str],
    chats: Vec<Vec<net::Result<ChatEvent>>>,
    same: SameSpeaker,
    setup: impl FnOnce(Engine) -> Engine,
) -> Run {
    let gaps = vec![Duration::from_millis(1_000); heard.len().saturating_sub(1)];
    lines_apart(heard, &gaps, chats, None, move |engine| {
        setup(
            engine
                .joining_cut_words(same)
                .unsaying_joined(Arc::new(|_| {})),
        )
    })
    .await
}

/// [`lines_in_the_grace`] with each line begun `gaps` after the end of the
/// one before, each chat's first event `slow` on the test's clock, and
/// `setup` installing the join itself (or not).
async fn lines_apart(
    heard: &[&str],
    gaps: &[Duration],
    chats: Vec<Vec<net::Result<ChatEvent>>>,
    slow: Option<Duration>,
    setup: impl FnOnce(Engine) -> Engine,
) -> Run {
    let script = Arc::new(Script {
        heard: Mutex::new(heard.iter().map(|words| Ok((*words).to_owned())).collect()),
        chats: Mutex::new(chats.into()),
        first_event_after: slow,
        ..Script::default()
    });
    let (engine, calls, now) = scripted(script.clone());
    let mut engine = setup(engine.announcing(false).joining_pauses(true));
    let last = heard.len() as u64;
    let mut labels = Vec::new();
    for request in 1..=last {
        if request > 1 {
            let gap = gaps[request as usize - 2];
            drain_for(&mut engine, &mut labels, gap).await;
            *now.lock().unwrap() += gap;
        }
        engine.submit(start(request));
        if request > 1 {
            engine.retire_through(request - 1);
        }
        engine.submit(audio(request, 1));
        if request < last {
            engine.submit(kept(request));
        }
        engine.submit(end(request));
    }
    loop {
        let event = tokio::time::timeout(Duration::from_secs(10), engine.next())
            .await
            .expect("the last line's turn ends");
        if let Some(label) = label(&event)
            && labels.last() != Some(&label)
        {
            labels.push(label);
        }
        if matches!(event, ProviderOutput::TurnComplete { request, .. } if request == last) {
            break;
        }
    }
    let asked = script.asked.lock().unwrap().clone();
    let calls = calls.lock().unwrap().iter().map(|c| c.0.clone()).collect();
    Run {
        labels,
        asked,
        calls,
        unsaid: Vec::new(),
    }
}

/// Seventh's P3 on #4916: A's "What time is it?" is cut in its grace by
/// B's line, another person's, so B's answer is told A's words first; B,
/// whose answer the grace keeps back too, goes on 1 s later. B's two
/// pieces are joined, and A's words are still told first in their answer,
/// kept with B's words in flight, not lost to B's second cut.
#[tokio::test(start_paused = true)]
async fn earlier_words_told_first_stay_in_flight_through_a_later_cut() {
    const THIRD: &str = "Mostly mysteries.";
    let run = lines_in_the_grace(
        &[FIRST, SECOND, THIRD],
        vec![
            answered(),
            vec![text(SECOND_ANSWER), Ok(ChatEvent::Done)],
            vec![text("A mystery, then."), Ok(ChatEvent::Done)],
        ],
        Arc::new(|before, _| {
            if before == 1 {
                Joined::Not("two voices (cosine 0.12)".to_owned())
            } else {
                ONE_FACE
            }
        }),
        |engine| engine,
    )
    .await;
    let last = run.asked.last().unwrap();
    assert_eq!(
        last.last(),
        Some(&Message::user(format!("{SECOND} {THIRD}"))),
        "{last:?}"
    );
    assert!(
        last.contains(&Message::system(crate::pause_join::earlier_line(FIRST))),
        "A's words are still answered first: {last:?}"
    );
    assert!(
        !last
            .iter()
            .any(|message| message.role == "user"
                && format!("{message:?}").contains("What does she")),
        "{last:?}"
    );
    assert!(
        !run.labels.iter().any(|l| l == "audio:1" || l == "audio:2"),
        "{:?}",
        run.labels
    );
}

/// A call run, and the person whose scope it ran in (none: the room's).
type RanIn = (String, Option<String>);

/// Seventh's P2 on #4916: a guest off camera says "Remember my birthday is
/// in May." and the owner, in view, speaks in its grace, not joined. The
/// owner's line is told the guest's words first, and its `remember` runs
/// in the room's scope, never the owner's. Without the guest's words, the
/// same line's `remember` runs as the owner's. On the real clock: the
/// face cache's sightings are.
#[tokio::test]
async fn earlier_words_told_first_are_kept_as_the_rooms() {
    use crate::memory_scope::{FaceCache, GAP, ScopeLease};
    const GUEST: &str = "Remember my birthday is in May.";
    const OWNER: &str = "What time is it?";
    let remember = || {
        vec![
            vec![text("Happy to."), Ok(ChatEvent::Done)],
            vec![
                Ok(ChatEvent::ToolCalls(vec![call(
                    "k1",
                    crate::remember::REMEMBER,
                    json!({"fact": "birthday is in May"}),
                )])),
                Ok(ChatEvent::Done),
            ],
            vec![text("Kept. It is noon."), Ok(ChatEvent::Done)],
        ]
    };
    let run = |heard: &'static [&'static str], chats| async move {
        let path = std::env::temp_dir().join(format!(
            "pause-join-scope-{}-{}",
            std::process::id(),
            heard.len()
        ));
        std::fs::write(&path, "Maya").unwrap();
        let cache = Arc::new(FaceCache::holding_gaps(Some(GAP)));
        let seen = crate::known_faces::FaceObservation::read(&path).unwrap();
        let scopes: Arc<Mutex<Vec<RanIn>>> = Arc::default();
        let ran = scopes.clone();
        let runner: ScopedToolRunner = Arc::new(move |_, _, name: String, _, lease: ScopeLease| {
            let person = lease
                .scope()
                .and_then(|scope| scope.person())
                .map(str::to_owned);
            ran.lock().unwrap().push((name, person));
            Box::pin(async { json!({"ok": true}) })
        });
        let outcome = lines_in_the_grace(
            heard,
            chats,
            Arc::new(|_, _| Joined::Not("two voices (cosine 0.12)".to_owned())),
            move |engine| {
                let mut engine = engine.with_memory_scope(
                    lamp_turn_owner::BootId::new([9; 16]).unwrap(),
                    cache.clone(),
                    runner,
                    None,
                );
                engine.memory_camera(true, 1);
                // The owner's face in view, known, the guest off camera.
                cache.replace_seen(cache.begin_refresh(), Some(seen), Some(1));
                engine
            },
        )
        .await;
        std::fs::remove_file(&path).unwrap();
        let scopes = scopes.lock().unwrap().clone();
        (outcome, scopes)
    };
    let (told, scopes) = run(&[GUEST, OWNER], remember()).await;
    assert!(
        told.asked
            .iter()
            .any(|asked| asked.contains(&Message::system(crate::pause_join::earlier_line(GUEST)))),
        "{:?}",
        told.asked
    );
    assert_eq!(
        scopes,
        [(crate::remember::REMEMBER.to_owned(), None)],
        "the guest's words are kept as the room's"
    );
    // The owner's own line alone: its keep is the owner's.
    let mut alone = remember();
    alone.remove(0);
    let (_, scopes) = run(&[OWNER], alone).await;
    assert_eq!(scopes.len(), 1, "{scopes:?}");
    assert!(scopes[0].1.is_some(), "{scopes:?}");
}

/// Twelve's P3 on #7990: words cut short in their pause's grace and told
/// first as another person's (`LAMP_ENDPOINT_PAUSE_JOIN`) are not told
/// again as a split line's (`LAMP_MAKE_NO_ASKS`, #7976), even when nothing
/// told the two lines apart.
#[tokio::test(start_paused = true)]
async fn words_told_first_in_the_grace_are_not_told_again_as_a_split() {
    crate::make_no_asks::set_here(Some(true));
    let run = lines_in_the_grace(
        &[FIRST, SECOND],
        vec![answered(), vec![text(SECOND_ANSWER), Ok(ChatEvent::Done)]],
        Arc::new(|_, _| {
            Joined::Not("no voice check, and no one face was seen speaking both".to_owned())
        }),
        |engine| engine,
    )
    .await;
    crate::make_no_asks::set_here(None);
    let last = run.asked.last().unwrap();
    assert!(
        last.contains(&Message::system(crate::pause_join::earlier_line(FIRST))),
        "told first: {last:?}"
    );
    assert!(
        !last.iter().any(|message| message
            .words()
            .is_some_and(|words| words.contains(crate::make_no_asks::SPLIT_NEXT))),
        "never told again as a split: {last:?}"
    );
}

/// #9070 (lamp-c0a4, 30 Nov): the three pieces of "Hey Lamp, make a skill:
/// when I say desk check, say all good here" as speech to text wrote the
/// first two, said about 1.0 s apart.
const DESK_CHECK: [&str; 3] = [
    "Hey, Lamp. Make a skill.",
    "When I say desk check",
    "say all good here.",
];

/// The three pieces, each in the grace of the one before, one face seen
/// speaking them all; the route's pause join `on` or off, as `on` says.
async fn desk_check(on: bool) -> Run {
    lines_in_the_grace(
        &DESK_CHECK,
        vec![
            vec![text("What should it do?"), Ok(ChatEvent::Done)],
            vec![text("What should desk check do?"), Ok(ChatEvent::Done)],
            vec![text("All right."), Ok(ChatEvent::Done)],
        ],
        Arc::new(|_, _| ONE_FACE),
        move |engine| engine.joining_pauses(on),
    )
    .await
}

/// #9070: with the switch, three pieces each in the grace of the one
/// before reach the model as one line carrying all three, and neither
/// earlier piece's answer plays. Off, as the product unit runs the route
/// today, each piece is asked alone and the first two answers play.
#[tokio::test(start_paused = true)]
async fn three_pieces_in_the_grace_reach_the_model_as_one_line() {
    let off = desk_check(false).await;
    assert_eq!(off.asked.len(), 3, "off: {:?}", off.asked);
    assert_eq!(
        off.asked.last().unwrap().last(),
        Some(&Message::user(DESK_CHECK[2])),
        "off: the tail is asked alone"
    );
    assert!(
        off.labels.contains(&"audio:1".to_owned()),
        "{:?}",
        off.labels
    );

    let run = desk_check(true).await;
    assert_eq!(
        run.asked.last().unwrap().last(),
        Some(&Message::user(DESK_CHECK.join(" "))),
        "{:?}",
        run.asked
    );
    assert!(
        !run.labels.iter().any(|l| l == "audio:1" || l == "audio:2"),
        "{:?}",
        run.labels
    );
}

/// #9070: the joined chain still carries the make to the model: its line
/// holds "make a skill" with what the skill does, and round 1 is offered
/// `make_skill` (`make_offered=y`), on the route's own services. The
/// joined line has three sentences, so `LAMP_MAKE_SKILL_ASKED` does not
/// force the call (`make_ask=n`: its rule is one sentence): whether to
/// make it is the model's, with all the words.
#[tokio::test(start_paused = true)]
async fn the_joined_chain_still_carries_make_a_skill_to_the_model() {
    let run = desk_check(true).await;
    let last = run.asked.last().unwrap();
    let said = last
        .last()
        .and_then(Message::words)
        .unwrap_or_default()
        .to_owned();
    assert!(
        said.contains("Make a skill.")
            && said.contains("desk check")
            && said.contains("say all good here"),
        "{said:?}"
    );
    let services = Script::default();
    let line = crate::second_provider::round_one_line(
        3,
        last,
        |name| services.declares(last, &[], name),
        None,
    );
    assert!(line.contains("make_offered=y"), "{line}");
    eprintln!("{line}");
}

/// The pieces of `heard` with lamp-06c1's gaps, 1252 ms and 2938 ms from
/// each piece's end to the next one's start, the model slow to answer as on
/// the lamp, and the route built as `serve` builds it with
/// `LAMP_SIMPLE_CALL`, `LAMP_JOIN_CUT_WORDS` and `LAMP_JOIN_SAME_VOICE` on in
/// the product's private room, `LAMP_ENDPOINT_PAUSE_JOIN` as `pause_join`
/// says: the join and its reading of the voice installed by `serve`'s own
/// gates, its verdict the rule's own ([`Heeding::joined_at_a_cut`]) on the
/// pieces judged with no face in view in `room`, lamp-name hearing "Hey
/// Lamp" at the first piece's start, and each piece heard in `voices`
/// (none: too short for a print).
async fn simple_call_dictation(
    name: &str,
    heard: &[&str],
    (pause_join, room): (bool, crate::room_told::Room),
    voices: &'static [i16],
) -> Run {
    use crate::second_provider::worker;
    let judged = [
        "Hey Lamp, make a skill.",
        "When I say desk check,",
        "say all good here.",
    ];
    let gaps = [Duration::from_millis(1_252), Duration::from_millis(2_938)];
    let mut chats = vec![
        vec![text("What should it do?"), Ok(ChatEvent::Done)],
        vec![text("What should desk check do?"), Ok(ChatEvent::Done)],
        vec![text("All right."), Ok(ChatEvent::Done)],
    ];
    let pieces = heard.len();
    chats.truncate(pieces);
    lines_apart(
        heard,
        &gaps[..pieces - 1],
        chats,
        Some(Duration::from_millis(3_000)),
        |engine| {
            let (heeding, engine) = worker::tests::judged_hearing_with(
                name,
                &vec![Some(0); pieces],
                room,
                &judged[..pieces],
                &[1],
                |heeding| {
                    let engine = worker::taking_simple_calls_with(engine, heeding);
                    if worker::joins_cut_words(true, true, pause_join) {
                        worker::joining_cut_words_with(engine, heeding, None, pause_join)
                    } else {
                        engine
                    }
                },
            );
            if worker::tests::reading_the_voice_as_serve_does(&heeding, pause_join) {
                worker::tests::hearing_voices(&mut heeding.lock().unwrap(), voices, false);
            }
            engine.joining_pauses(pause_join)
        },
    )
    .await
}

/// #9070 (lamp-06c1, 1 Dec, Mac-played, no face in view): the same three
/// pieces with the lamp's gaps under `LAMP_SIMPLE_CALL` with
/// `LAMP_ENDPOINT_PAUSE_JOIN`, the first said "Hey Lamp", each too short for
/// a print: the three are asked as one line, and neither earlier answer
/// plays.
#[tokio::test(start_paused = true)]
async fn with_simple_call_three_pieces_said_in_the_dark_reach_the_model_as_one_line() {
    use crate::room_told::Room::Unknown;
    let run = simple_call_dictation("pjs", &DESK_CHECK, (true, Unknown), &[]).await;
    assert_eq!(
        run.asked.last().unwrap().last(),
        Some(&Message::user(DESK_CHECK.join(" "))),
        "{:?}",
        run.asked
    );
    assert!(
        !run.labels.iter().any(|l| l == "audio:1" || l == "audio:2"),
        "{:?}",
        run.labels
    );
}

/// #9070 with `LAMP_ENDPOINT_PAUSE_JOIN` off under `LAMP_SIMPLE_CALL`, as
/// the product unit runs: nothing changes. In a quiet room with nobody in
/// view, where the join would take the pieces as one person's, and in one
/// voice, `serve`'s gates install neither the join nor its reading of the
/// voice, and the route runs as simple call alone did before: the same asks
/// and the same outputs, each piece asked apart, never the three as one
/// line.
#[tokio::test(start_paused = true)]
async fn with_simple_call_and_the_switch_off_nothing_changes() {
    use crate::room_told::Room::Quiet;
    use crate::second_provider::worker;
    let off = simple_call_dictation("pjo", &DESK_CHECK, (false, Quiet), &[100, 100, 100]).await;
    let before = lines_apart(
        &DESK_CHECK,
        &[Duration::from_millis(1_252), Duration::from_millis(2_938)],
        vec![
            vec![text("What should it do?"), Ok(ChatEvent::Done)],
            vec![text("What should desk check do?"), Ok(ChatEvent::Done)],
            vec![text("All right."), Ok(ChatEvent::Done)],
        ],
        Some(Duration::from_millis(3_000)),
        |engine| {
            let heeding = Arc::new(Mutex::new(worker::tests::judged_saying(
                "pjb",
                &[Some(0); 3],
                crate::room_told::Room::Unknown,
                &DESK_CHECK,
                None,
            )));
            worker::taking_simple_calls_with(engine, &heeding).joining_pauses(false)
        },
    )
    .await;
    assert_eq!(off.asked, before.asked);
    assert_eq!(off.labels, before.labels);
    assert_eq!(off.calls, before.calls);
    assert!(
        !off.asked
            .iter()
            .any(|asked| asked.last() == Some(&Message::user(DESK_CHECK.join(" ")))),
        "{:?}",
        off.asked
    );
    assert_eq!(
        off.asked.last().unwrap().last(),
        Some(&Message::user(DESK_CHECK[2])),
        "{:?}",
        off.asked
    );
}

/// The first builder's ask on #9070 (c7300124074): under `LAMP_SIMPLE_CALL`
/// with `LAMP_ENDPOINT_PAUSE_JOIN`, "Hey Lamp, make a skill." and then, 1252
/// ms after it, well within the join's 3 s, a second piece in another voice
/// (its print under 0.30 against the first, made by the join's own reading
/// of the voice as `serve` sets it up) are never joined: the second is
/// asked alone, the first's words told first as another person's, never
/// lost. In the first's voice the same two are asked as one line.
#[tokio::test(start_paused = true)]
async fn with_simple_call_a_second_voice_within_three_seconds_is_never_joined() {
    use crate::room_told::Room::Unknown;
    let two = &DESK_CHECK[..2];
    let joined = Message::user(two.join(" "));
    let other = simple_call_dictation("pjv", two, (true, Unknown), &[100, 25]).await;
    let last = other.asked.last().unwrap();
    assert_eq!(last.last(), Some(&Message::user(DESK_CHECK[1])), "{last:?}");
    assert!(
        !other
            .asked
            .iter()
            .any(|asked| asked.last() == Some(&joined)),
        "{:?}",
        other.asked
    );
    assert!(
        last.contains(&Message::system(crate::pause_join::earlier_line(
            DESK_CHECK[0]
        ))),
        "the first piece's words are told first: {last:?}"
    );
    let same = simple_call_dictation("pjw", two, (true, Unknown), &[100, 100]).await;
    assert_eq!(
        same.asked.last().unwrap().last(),
        Some(&joined),
        "{:?}",
        same.asked
    );
}

/// #9070: under `LAMP_SIMPLE_CALL`, where the join runs only with
/// `LAMP_ENDPOINT_PAUSE_JOIN`, only a line the one rule let out is joined.
/// A held line that cuts a piece short in its grace, one face seen speaking
/// both, is not joined: its own words are never asked, and the cut piece's
/// are answered in its place, as simple call answers them. Without simple
/// call the face joins the same held line, as before.
#[tokio::test(start_paused = true)]
async fn under_simple_call_a_held_line_is_never_joined() {
    let run = |simple: bool| {
        lines_in_the_grace(
            &[FIRST, SECOND],
            vec![answered(), vec![text(SECOND_ANSWER), Ok(ChatEvent::Done)]],
            Arc::new(|_, _| ONE_FACE),
            move |engine| {
                let engine = engine.heeding(Arc::new(|request, _, _, _, _| {
                    (request == 2).then_some(crate::second_provider::SIMPLE_HELD)
                }));
                if simple {
                    engine.taking_simple_calls()
                } else {
                    engine
                }
            },
        )
    };
    let held = run(true).await;
    assert!(
        !held
            .asked
            .iter()
            .any(|asked| format!("{asked:?}").contains(SECOND)),
        "{:?}",
        held.asked
    );
    assert_eq!(
        held.asked.last().unwrap().last(),
        Some(&Message::user(FIRST)),
        "{:?}",
        held.asked
    );
    let before = run(false).await;
    assert_eq!(
        before.asked.last().unwrap().last(),
        Some(&joined()),
        "{:?}",
        before.asked
    );
}
