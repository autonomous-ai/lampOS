//! Offline conversation for tools/virtual-lamp/rebuild-proof.py. The driver
//! scripts recognition, model, TTS, playback and cross-service events. No host devices.
use super::super::worker::Heeding;
use super::*;
use std::path::Path;

const STORY: &str = "Once upon a time.";
const TIMER: &str = "Stretch";
const READBACK: &str = "Send a note to Ann saying hello.";
const SECOND: u64 = 1_000_000;

fn exchange(socket: &Path, request: Value) -> Value {
    lamp_schedule::client::exchange(socket, &request, Instant::now() + Duration::from_secs(5))
        .expect("local service reply")
}

fn report(step: &str, input: &str, outcome: &str, reason: &str) {
    println!(
        "PROOF {}",
        json!({"step":step,"input":input,"outcome":outcome,"reason":reason})
    );
}

// Same synthetic frames and scores as check 9. Time in 10 ms capture
// blocks, independent of how quickly the host can push them.
fn detector_edges(over: bool) -> (u64, u64) {
    use crate::activity::{Activity, ObservedAudio, TurnDetector};
    let mut detector = TurnDetector::default().with_end_silence(60).unwrap();
    detector.keep_first_words(true);
    let mut trigger = None;
    let base = lamp_ipc::monotonic_us();
    for tick in 0..350_u64 {
        let voiced = tick < 100;
        let frame = ObservedAudio {
            sequence: tick + 1,
            captured_at_us: base + tick * 10_000,
            samples: [if voiced { 222 } else { 0 }; lamp_audio::CAPTURE_SAMPLES],
        };
        detector.lamp_silent(!over);
        match detector.push(frame, if voiced { 1.0 } else { 0.0 }) {
            Activity::Start(_) => trigger = Some((tick + 1) * 10),
            Activity::End(_) => return (trigger.unwrap(), (tick + 1 - 100) * 10),
            Activity::Fault(why) => panic!("{why}"),
            _ => {}
        }
    }
    panic!("no detector endpoint")
}

thread_local! {
    static ORIGIN: std::cell::Cell<Option<(u64, Instant)>> = const { std::cell::Cell::new(None) };
}

pub(super) fn first_packet(id: u64) {
    let at = Instant::now();
    ORIGIN.with(|slot| {
        if let Some((want, start)) = slot.get()
            && id == want
        {
            slot.set(None);
            println!("LAT {id} {}", at.duration_since(start).as_nanos());
        }
    });
}

fn spoken(engine: &mut Engine, id: u64, over: bool) {
    engine.submit(start_marked(id, over, false, false));
    engine.submit(audio(id, 1));
    ORIGIN.with(|slot| slot.set(Some((id, Instant::now()))));
    engine.submit(end(id));
}

async fn answer(engine: &mut Engine, id: u64, line: &str) -> Vec<String> {
    spoken(engine, id, false);
    let out = turn_within(engine, Duration::from_secs(10)).await;
    assert!(out.contains(&format!("heard:{line}")), "{out:?}");
    assert!(
        out.iter().any(|s| s.starts_with("audio:")) && out.last().unwrap() == "complete",
        "{out:?}"
    );
    out
}

// Start a never-ending speech stream, then revoke it at the virtual
// speaker boundary. Observe both the packets and the stream lifetime.
async fn interrupt(engine: &mut Engine, script: &Script, id: u64) {
    spoken(engine, id, false);
    loop {
        match engine.next().await {
            ProviderOutput::Audio {
                request, samples, ..
            } => {
                assert_eq!(request, id);
                assert_eq!(samples[0], 7);
                break;
            }
            ProviderOutput::TurnComplete { .. } | ProviderOutput::TurnFailed { .. } => {
                panic!("story never reached the speaker")
            }
            _ => {}
        }
    }
    engine.retire_through(id);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(engine.try_output().is_none(), "stale output after cut");
    assert_eq!(Arc::strong_count(&script.token), 1, "speech still running");
}

// Exercise the real one-use gate. There is deliberately no send transport.
fn confirm(readback: &str, yes: &str) {
    use crate::services::{Pending, Turn, WRITE, began_in, gate, plain_yes, said_in};
    let now = Instant::now();
    let mut kept = Pending::new("s1", 8, now, READBACK, "ann");
    kept.service = "gmail".into();
    let mut pending = Some(kept);
    said_in(&mut pending, 8, readback, now);
    began_in(&mut pending, now + Duration::from_secs(12));
    let turn = Turn {
        heard: true,
        owner: Some("ann"),
        sends: true,
        seen_owner: true,
        plain_yes: plain_yes(yes),
        ..Turn::default()
    };
    assert!(turn.plain_yes);
    let send = lamp_gemini::ToolCall {
        id: "c1".into(),
        name: WRITE.into(),
        args: json!({"service":"gmail","send_id":"s1","said":"send"}),
    };
    let at = now + Duration::from_secs(13);
    assert_eq!(
        gate(&mut pending, &send, 9, &turn, at).unwrap().args["send_id"],
        "s1"
    );
    assert!(
        gate(&mut pending, &send, 10, &turn, at).is_err(),
        "replayed consent"
    );
}

async fn due(root: &Path, id: u64) -> String {
    let bus = lamp_bus::Bus::new(root.join("bus")).unwrap();
    loop {
        if let Some(msg) = bus.latest(lamp_msgs::ScheduleDue::TOPIC).unwrap()
            && !msg.expired
        {
            let state: lamp_msgs::ScheduleDue = serde_json::from_slice(&msg.payload).unwrap();
            state.check().unwrap();
            if let Some(notice) = state.oldest {
                assert!(state.enabled && state.ready);
                assert_eq!(notice.id, id);
                let actual = exchange(
                    &root.join("schedule/call.sock"),
                    json!({"op":"get","id":id}),
                );
                assert_eq!(actual["store_id"], state.store_id);
                let item = &actual["item"];
                assert_eq!(item["id"], id);
                assert_eq!(item["delivery"], notice.delivery);
                assert_eq!(item["state"], "pending");
                assert_eq!(item["text"], TIMER);
                return item["text"].as_str().unwrap().to_owned();
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
#[ignore = "run tools/virtual-lamp/rebuild-proof.py with isolated product programs"]
async fn rebuild_conversation() {
    let root = std::path::PathBuf::from(std::env::var_os("PROOF_ROOT").unwrap());
    let lines = [
        "Hey Lamp, are you there?",
        "Hey Lamp, set a timer for two seconds to stretch.",
        "How long was that?",
        "Could you pass the tea?",
        "Hey Lamp, tell me a story.",
        "Hey Lamp, tell it again.",
        "Stop.",
        "Hey Lamp, send a note to Ann saying hello.",
        "Yes.",
    ];
    let say = |line: &str| vec![text(line), Ok(ChatEvent::Done)];
    let script = Arc::new(Script {
        heard: Mutex::new(
            lines
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != 6)
                .map(|(_, s)| Ok(s.to_string()))
                .collect(),
        ),
        chats: Mutex::new(
            [
                say("I am here."),
                vec![
                    Ok(ChatEvent::ToolCalls(vec![call(
                        "timer",
                        "set_timer",
                        json!({"text":TIMER,"seconds":2}),
                    )])),
                    Ok(ChatEvent::Done),
                ],
                say("Timer set."),
                say("Two seconds."),
                say(STORY),
                say(STORY),
                say(READBACK),
                say("Thank you."),
            ]
            .into(),
        ),
        endless: Some(STORY),
        ..Script::default()
    });
    let socket = root.join("actions/call.sock");
    let committed = Arc::new(Mutex::new(None));
    let receipt = committed.clone();
    let tools: ToolRunner = Arc::new(move |id, heard, name, args| {
        assert_eq!(id, 2);
        assert!(heard);
        assert_eq!(name, "set_timer");
        let reply = exchange(
            &socket,
            json!({"op":"call","name":name,"args":args,"caller":{"asker":{"owner":true}}}),
        );
        let result = reply["result"].clone();
        assert_eq!(result["status"], "committed", "{reply}");
        assert!(
            receipt
                .lock()
                .unwrap()
                .replace(result["id"].as_u64().unwrap())
                .is_none(),
            "duplicate tool"
        );
        Box::pin(async move { result })
    });
    let mut rule = Heeding::new(true, false, None, None);
    rule.as_the_only_voice(true, false);
    rule.hearing_only_said_to_me();
    rule.taking_simple_calls();
    let rule = Arc::new(Mutex::new(rule));
    let judge = rule.clone();
    let base = lamp_ipc::monotonic_us();
    let verdicts = Arc::new(Mutex::new(Vec::new()));
    let record = verdicts.clone();
    // Virtual seconds. Playback ends below are committed only after audio.
    let starts = [0, 4, 25, 48, 52, 56, 57, 62, 76];
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(|| "SYSTEM".to_owned().into()),
        tools,
        Arc::new(Instant::now),
    )
    .announcing(false)
    .taking_simple_calls()
    .telling_cut_ins(true)
    .saying_reminders(true)
    .saying_reminders_fixed(true)
    .heeding(Arc::new(move |id, _, heard, from, _| {
        let start = base + starts[id as usize - 1] * SECOND;
        let held = judge
            .lock()
            .unwrap()
            .heed(id, (start, start + SECOND), heard, from);
        record.lock().unwrap().push((id, held));
        held
    }));
    let played = |id, seconds: u64| {
        rule.lock()
            .unwrap()
            .lamp_did(Did::Said(id, base + seconds * SECOND))
    };
    println!(
        "FRAMES {} {}",
        detector_edges(false).1,
        detector_edges(true).0
    );
    answer(&mut engine, 1, lines[0]).await;
    played(1, 2);
    report(
        "call",
        lines[0],
        "answered",
        "opening address admitted, audio emitted",
    );
    answer(&mut engine, 2, lines[1]).await;
    let timer = committed.lock().unwrap().expect("timer missing");
    played(2, 6);
    report(
        "tool",
        lines[1],
        "answered",
        "set_timer committed by Actions and Schedule",
    );
    answer(&mut engine, 3, lines[2]).await;
    played(3, 27);
    report(
        "follow-up",
        lines[2],
        "answered",
        "19 s after playback, no new call",
    );
    spoken(&mut engine, 4, false);
    let room = turn(&mut engine).await;
    assert_eq!(
        room,
        [
            "started:4".to_owned(),
            format!("heard:{}", lines[3]),
            "complete".into()
        ]
    );
    let held = verdicts
        .lock()
        .unwrap()
        .iter()
        .find(|v| v.0 == 4)
        .unwrap()
        .1
        .unwrap();
    report(
        "room",
        lines[3],
        "held",
        &format!("21 s after playback: {held}"),
    );
    interrupt(&mut engine, &script, 5).await;
    report(
        "interrupt",
        lines[4],
        "interrupted",
        "first audio then retirement, no stale packets",
    );
    interrupt(&mut engine, &script, 6).await;
    // Use the same marked overlap and stop handler as the product stop test.
    let (_, stop, _, _) = told_at_a_spoken_stop(lines[6], true, None).await;
    assert!(
        stop.contains(&format!("said:{}", crate::spoken_stop::LINE))
            && stop.iter().any(|x| x.starts_with("audio:")),
        "{stop:?}"
    );
    report(
        "stop",
        &format!("{} / {}", lines[5], lines[6]),
        "answered",
        "cut playback and received the spoken stop acknowledgement",
    );
    let prompt = answer(&mut engine, 8, lines[7]).await;
    played(8, 64);
    let yes = answer(&mut engine, 9, lines[8]).await;
    let extract = |out: &[String], tag: &str| {
        out.iter()
            .filter_map(|s| s.strip_prefix(tag))
            .collect::<Vec<_>>()
            .join(" ")
    };
    confirm(&extract(&prompt, "said:"), &extract(&yes, "heard:"));
    report(
        "confirmation",
        &format!("{} / {}", lines[7], lines[8]),
        "answered",
        "read-back authorized once, replay refused, nothing sent",
    );
    let words = tokio::time::timeout(Duration::from_secs(10), due(&root, timer))
        .await
        .expect("no schedule/due");
    // Deliver at the virtual deadline. Unknown lateness requires a model
    // turn, whereas a single on-time timer uses the product's fixed line.
    // A pending timer at the last speech frame. Apply the production
    // quiet test on fresh capture ticks until the fixed line can start.
    let pause = Instant::now();
    let mut tick = tokio::time::interval(Duration::from_millis(10));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    while !crate::coordinator::latency_reminder_quiet(pause.elapsed().as_micros() as u64) {
        tick.tick().await;
    }
    ORIGIN.with(|slot| slot.set(Some((10, pause))));
    engine.submit(ProviderInput::Reminder {
        request: 10,
        session: 1,
        privacy_generation: 1,
        text: words.clone(),
        late: false,
        late_by_ms: Some(0),
        also: Vec::new(),
        again: false,
        ids: Vec::new(),
        timer: true,
    });
    let ring = turn(&mut engine).await;
    let line = format!("{} {words}", crate::language::ring_words(None, true));
    assert_eq!(
        ring,
        [
            "started:10".to_owned(),
            format!("said:{line}"),
            format!("audio:{}", line.len()),
            "generated".into(),
            "complete".into(),
        ]
    );
    report(
        "reminder",
        &words,
        "answered",
        "fresh schedule/due, matching pending delivery, reminder audio",
    );
    assert!(script.chats.lock().unwrap().is_empty());
    assert!(script.heard.lock().unwrap().is_empty());
}

/// A slow greeting would reach the speaker during the request. Let the
/// engine handle the new Start itself: no test-side cancellation or trim.
#[tokio::test(start_paused = true)]
#[ignore = "run tools/virtual-lamp/rebuild-proof.py"]
async fn name_pause_request() {
    use crate::activity::{Activity, ObservedAudio, TurnDetector};
    const ASK: &str = "What is two plus two?";
    const ANSWER: &str = "Four.";
    let trace = ListenTrace::default();
    let script = Arc::new(Script {
        listen_trace: Some(trace.clone()),
        heard: Mutex::new([Ok("Lamp.".into()), Ok(ASK.into())].into()),
        reply_for: Some(|words| if words == ASK { ANSWER } else { "Yes?" }),
        first_event_after: Some(Duration::from_millis(500)),
        ..Script::default()
    });
    let mut detector = TurnDetector::default().with_end_silence(60).unwrap();
    detector.keep_first_words(true);
    let mut rule = Heeding::new(true, false, None, None);
    rule.as_the_only_voice(true, false);
    rule.hearing_only_said_to_me();
    rule.taking_simple_calls();
    let judge = Mutex::new(rule);
    let base = lamp_ipc::monotonic_us();
    let (engine, _, clock) = scripted(script.clone());
    let mut engine = engine
        .announcing(false)
        .taking_simple_calls()
        .carrying_the_name(true)
        .telling_one_speaker(
            Arc::new(|_, _| Joined::Same("one person")),
            Arc::new(|_, _| {}),
        )
        .heeding(Arc::new(move |id, window, heard, _, _| {
            judge.lock().unwrap().heed_with_detection(
                id,
                window,
                heard,
                (id == 1).then_some(base + 100_000),
            )
        }));
    let mut id = 0;
    let mut audio_out = Vec::new();
    let mut said = Vec::new();
    let mut completed = false;
    // 10 ms blocks: 400 ms name, 900 ms quiet, 1 s question. Advance
    // both clocks, then observe through the old wait and any late reply.
    for tick in 0..800_u64 {
        let sample = match tick {
            0..40 => 111,
            130..230 => 222,
            _ => 0,
        };
        if tick < 300 {
            let frame = ObservedAudio {
                sequence: tick + 1,
                captured_at_us: base + tick * 10_000,
                samples: [sample; lamp_audio::CAPTURE_SAMPLES],
            };
            detector.lamp_silent(true);
            let event = detector.push(frame, if sample == 0 { 0.0 } else { 1.0 });
            let ended = matches!(event, Activity::End(_));
            let frames = match event {
                Activity::Start(frames) => {
                    id += 1;
                    engine.submit(start(id));
                    frames
                }
                Activity::Continue(frame) | Activity::End(frame) => vec![frame],
                Activity::Quiet => vec![],
                Activity::Fault(why) => panic!("{why}"),
            };
            for frame in frames {
                engine.submit(ProviderInput::Audio {
                    request: id,
                    privacy_generation: 1,
                    sequence: frame.sequence,
                    read_completed_at_us: frame.captured_at_us,
                    samples: frame.samples.to_vec(),
                });
            }
            if ended {
                if id == 1 {
                    engine.submit(ProviderInput::Called {
                        request: id,
                        privacy_generation: 1,
                    });
                }
                engine.submit(end(id));
            }
        }
        let step = Duration::from_millis(10);
        *clock.lock().unwrap() += step;
        tokio::time::advance(step).await;
        tokio::task::yield_now().await;
        while let Some(out) = engine.try_output() {
            match out {
                ProviderOutput::Audio {
                    request, samples, ..
                } => {
                    assert_eq!(sample, 0, "lamp spoke over person at {} ms", tick * 10);
                    audio_out.push((request, samples));
                }
                ProviderOutput::Transcript {
                    request: Some(request),
                    text,
                    ..
                } if !text.is_empty() => said.push((request, text)),
                ProviderOutput::TurnComplete { request: 2, .. } => completed = true,
                ProviderOutput::TurnFailed { reason, .. } => panic!("{reason:?}"),
                _ => {}
            }
        }
    }
    assert_eq!(id, 2, "two separate utterances");
    let trace = trace.lock().unwrap();
    let stream = |index| {
        trace
            .iter()
            .filter(|(s, _)| *s == index)
            .flat_map(|(_, pcm)| pcm.iter().copied())
            .filter(|v| *v != 0)
            .collect::<Vec<_>>()
    };
    let name = stream(0);
    let request = stream(1);
    assert!(name.contains(&111));
    assert!(
        request.contains(&222) && !request.contains(&111),
        "request STT has {} call samples and {} request samples",
        request.iter().filter(|s| **s == 111).count(),
        request.iter().filter(|s| **s == 222).count()
    );
    let asked = script.asked.lock().unwrap();
    assert_eq!(
        asked
            .last()
            .and_then(|round| round.iter().rev().find(|m| m.role == "user"))
            .and_then(Message::words),
        Some(ASK)
    );
    assert!(completed);
    assert_eq!(said, [(2, ANSWER.to_owned())]);
    // One scripted answer spans a full packet and a final partial packet.
    let sample = ANSWER.len() as i16;
    assert_eq!(audio_out, [(2, vec![sample; 960]), (2, vec![sample; 540])]);
    report(
        "name_pause_request",
        "Lamp. / 900 ms quiet / What is two plus two?",
        "answered",
        "only the request answered, no overlap or carried call audio or text",
    );
}

#[tokio::test(start_paused = true)]
#[ignore = "run tools/virtual-lamp/rebuild-proof.py"]
async fn slow_answer() {
    let mut engine = waiting(
        Some(Duration::from_secs(3)),
        vec![vec![text("It is noon."), Ok(ChatEvent::Done)]],
    )
    .announcing(false);
    // One sample per cached cue makes each emitted sound unambiguous.
    wait_clip_ready(&engine, true);
    let start = tokio::time::Instant::now();
    spoken_turn(&mut engine);
    let mut cues = Vec::new();
    let mut answered = false;
    loop {
        match engine.next().await {
            ProviderOutput::Audio {
                request: 1,
                spoken: true,
                ..
            } => answered = true,
            ProviderOutput::Audio {
                request: 1,
                spoken: false,
                samples,
                ..
            } => {
                assert!(!answered, "cue after speech started");
                assert_eq!(samples.len(), 1);
                cues.push(start.elapsed());
            }
            ProviderOutput::TurnComplete { request: 1, .. } => break,
            ProviderOutput::TurnFailed { .. } => panic!("slow answer failed"),
            _ => {}
        }
    }
    assert!(answered);
    assert_eq!(cues, [Duration::from_millis(1500)]);
    report(
        "slow_answer",
        "What time is it?",
        "answered",
        "one cue at 1500 ms, none after speech began",
    );
}

#[tokio::test]
#[ignore = "run tools/virtual-lamp/rebuild-proof.py"]
async fn failed_tool() {
    const ASK: &str = "Set a timer for five minutes.";
    const FAILURE: &str = "I couldn't set the timer.";
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(ASK.into())].into()),
        chats: Mutex::new(
            [
                vec![
                    Ok(ChatEvent::ToolCalls(vec![call(
                        "timer",
                        "set_timer",
                        json!({"seconds":300}),
                    )])),
                    Ok(ChatEvent::Done),
                ],
                vec![text(FAILURE), Ok(ChatEvent::Done)],
                vec![text("Timer set."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        ..Script::default()
    });
    let tools: ToolRunner = Arc::new(|_, heard, name, _| {
        assert!(heard);
        assert_eq!(name, "set_timer");
        Box::pin(async { json!({"ok":false,"error":"schedule unavailable"}) })
    });
    let mut engine = Engine::new(script.clone(), Told::default, tools).announcing(false);

    let out = answer(&mut engine, 1, ASK).await;
    let asked = script.asked.lock().unwrap();
    assert_eq!(asked.len(), 2, "unexpected extra confirmation round");
    assert!(asked[1].iter().any(|m| {
        m.role == "tool"
            && m.content
                .as_ref()
                .unwrap()
                .to_string()
                .contains("schedule unavailable")
    }));
    assert_eq!(script.spoken.lock().unwrap().as_slice(), [FAILURE]);
    assert_eq!(
        out.iter().filter(|s| s.starts_with("said:")).count(),
        1,
        "{out:?}"
    );
    report(
        "failed_tool",
        ASK,
        "failure spoken once",
        "one failed timer result and no second confirmation",
    );
}

#[tokio::test]
#[ignore = "run tools/virtual-lamp/rebuild-proof.py"]
async fn cut_history() {
    const FIRST: &str = "Once a keeper lived by the sea.";
    const REST: &str = "Every night he climbed the stairs.";
    let script = Arc::new(Script {
        heard: Mutex::new([Ok("Tell me a story.".into()), Ok("Who was he?".into())].into()),
        chats: Mutex::new(
            [
                vec![text(&format!("{FIRST} ")), text(REST), Ok(ChatEvent::Done)],
                vec![text("A keeper named Tom."), Ok(ChatEvent::Done)],
            ]
            .into(),
        ),
        endless: Some(REST),
        ..Script::default()
    });
    let thread = Arc::new(Mutex::new(crate::thread::Thread::new()));
    let history = thread.clone();
    let mut engine = Engine::with_clock(
        script.clone(),
        Arc::new(move || Told {
            text: "SYSTEM".into(),
            after: None,
            history: history
                .lock()
                .unwrap()
                .recent(Instant::now(), Duration::from_secs(300), 6)
                .into_iter()
                .flat_map(|e| [Message::user(e.person), Message::assistant(e.lamp)])
                .collect(),
        }),
        Arc::new(|_, _, _, _| panic!("unexpected tool")),
        Arc::new(Instant::now),
    )
    .telling_cut_ins(true)
    .announcing(false);
    spoken_turn(&mut engine);
    let mut played = 0;
    loop {
        match engine.next().await {
            ProviderOutput::Transcript {
                request: None,
                text,
                finished,
            } => thread
                .lock()
                .unwrap()
                .person(&text, finished, Instant::now()),
            ProviderOutput::Transcript {
                request: Some(1),
                text,
                ..
            } if !text.is_empty() => {
                thread
                    .lock()
                    .unwrap()
                    .lamp(1, &format!("{} ", text.trim()), Instant::now())
            }
            ProviderOutput::Audio {
                request: 1,
                spoken: true,
                samples,
                ..
            } => {
                if played == 1500 {
                    break;
                } // next piece queued, not played
                played += samples.len();
                assert!(played <= 1500);
            }
            ProviderOutput::TurnComplete { .. } | ProviderOutput::TurnFailed { .. } => {
                panic!("story finished before interruption")
            }
            _ => {}
        }
    }
    let mut next = start_marked(2, true, false, false);
    if let ProviderInput::Start { heard_of_cut, .. } = &mut next {
        *heard_of_cut = Some(crate::said_as_heard::HeardOfCut {
            request: 1,
            samples: played as u64,
        });
    }
    super::super::worker::keep_heard(&mut thread.lock().unwrap(), &engine, &next);
    engine.retire_through(1);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(engine.try_output().is_none(), "stale output after cut");
    assert_eq!(Arc::strong_count(&script.token), 1, "story still streaming");
    engine.submit(next);
    engine.submit(audio(2, 1));
    engine.submit(end(2));
    let mut answered = false;
    loop {
        match engine.next().await {
            ProviderOutput::Audio { request: 1, .. } => panic!("old audio after cut"),
            ProviderOutput::Audio {
                request: 2,
                spoken: true,
                ..
            } => answered = true,
            ProviderOutput::TurnComplete { request: 2, .. } => break,
            ProviderOutput::TurnFailed { .. } => panic!("follow-up failed"),
            _ => {}
        }
    }
    assert!(answered);
    let asked = script.asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    let prefix = asked[1]
        .iter()
        .find(|m| m.role == "assistant")
        .and_then(Message::words)
        .unwrap();
    // Playback stopped on a sentence boundary, with no partial next word.
    assert_eq!(prefix, FIRST);
    report("cut_history", "Who was he?", "answered", prefix);
}

/// The stock stop check retires audio before running an independent stop.
/// Also feed its two lines to one engine with a live endless story.
#[tokio::test]
#[ignore = "virtual lamp latency"]
async fn stop_latency() {
    let script = Arc::new(Script {
        heard: Mutex::new(
            [
                Ok("Hey Lamp, tell it again.".to_owned()),
                Ok("Stop.".to_owned()),
            ]
            .into(),
        ),
        chats: Mutex::new([vec![text(STORY), Ok(ChatEvent::Done)]].into()),
        endless: Some(STORY),
        ..Script::default()
    });
    let (engine, _, _) = scripted(script.clone());
    let mut engine = engine
        .announcing(false)
        .taking_simple_calls()
        .ending_spoken_stops(true);
    spoken(&mut engine, 1, false);
    loop {
        match engine.next().await {
            ProviderOutput::Audio {
                request: 1,
                spoken: true,
                samples,
                ..
            } if !samples.is_empty() => break,
            ProviderOutput::TurnComplete { .. } | ProviderOutput::TurnFailed { .. } => {
                panic!("story not playing")
            }
            _ => {}
        }
    }
    assert!(Arc::strong_count(&script.stream_live) > 1);
    let begin = Instant::now();
    engine.submit(start_marked(2, true, false, false));
    engine.retire_through(1);
    engine.submit(audio(2, 1));
    engine.submit(end(2));
    tokio::time::timeout(Duration::from_secs(2), async {
        while Arc::strong_count(&script.stream_live) > 1 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("old stream released");
    let cut = begin.elapsed();
    let mut ack = false;
    let mut heard = false;
    loop {
        match engine.next().await {
            ProviderOutput::Audio { request: 1, .. } => panic!("stale audio"),
            ProviderOutput::Transcript {
                request: None,
                text,
                ..
            } => heard |= text.trim() == "Stop.",
            ProviderOutput::Audio {
                request: 2,
                spoken: true,
                ..
            } => ack = true,
            ProviderOutput::TurnComplete { request: 2, .. } => break,
            ProviderOutput::TurnFailed { .. } => panic!("stop failed"),
            _ => {}
        }
    }
    assert!(ack && heard && script.asked.lock().unwrap().len() == 1);
    println!("LAT stop {}", cut.as_nanos());
}
