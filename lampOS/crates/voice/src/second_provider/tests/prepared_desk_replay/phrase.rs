use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Deserialize)]
struct Piece {
    text: String,
    at_ms: u64,
}

#[derive(Clone, Deserialize)]
struct Stream {
    pieces: Vec<Piece>,
    stop: String,
}

impl Stream {
    fn enqueue(&self, script: &Script) {
        assert_eq!(self.stop, "stop", "incomplete frozen generation");
        assert!(!self.pieces.is_empty(), "stream had no content");
        let mut last = self.pieces[0].at_ms;
        let mut events = Vec::new();
        let mut gaps = Vec::new();
        for piece in &self.pieces {
            gaps.push(Duration::from_millis(
                piece.at_ms.checked_sub(last).unwrap(),
            ));
            events.push(text(&piece.text));
            last = piece.at_ms;
        }
        gaps.push(Duration::ZERO);
        events.push(Ok(ChatEvent::Done));
        script.chats.lock().unwrap().push_back(events);
        script.recorded_gaps.lock().unwrap().push_back(gaps);
    }
}

#[derive(Deserialize)]
struct Case {
    id: String,
    ask: String,
    early: String,
    control: bool,
}

#[derive(Deserialize)]
struct Corpus {
    requests: Vec<Case>,
    streams: BTreeMap<String, Stream>,
}

#[derive(Serialize)]
struct Outcome {
    #[serde(skip)]
    first_phrase_ms: Option<u64>,
    packet_ms: Option<u64>,
    complete_ms: u64,
    pieces: Vec<String>,
    tts_requests: usize,
    chats: usize,
    early_chats: usize,
    tools: usize,
}

async fn run(
    row: StageRow,
    case: &Case,
    corpus: &Corpus,
    early_ms: Option<u64>,
    words: usize,
    speech_ms: u64,
) -> Outcome {
    run_with_interim(row, case, corpus, early_ms, words, speech_ms, None).await
}

/// Feed the ordinary Nova End interim while Finalize is outstanding. Its
/// provisional answer stays private even when the eventual question changes.
#[derive(Clone, Copy)]
struct EndInterim<'a> {
    words: &'a str,
    called_question: bool,
    after_end_ms: u64,
    measured_stream: Option<&'a Stream>,
}

async fn run_with_interim(
    row: StageRow,
    case: &Case,
    corpus: &Corpus,
    early_ms: Option<u64>,
    words: usize,
    speech_ms: u64,
    end_interim: Option<EndInterim<'_>>,
) -> Outcome {
    let ms = Duration::from_millis;
    let (send, early) = mpsc::unbounded_channel();
    let script = Arc::new(Script {
        heard: Mutex::new([Ok(case.ask.clone())].into()),
        live_early: Mutex::new(Some(early)),
        finish_after: Some(ms(row.finalize)),
        first_event_after: Some(ms(row.words_to_event)),
        speech_after: Some(ms(speech_ms)),
        ..Default::default()
    });
    corpus.streams[&case.early].enqueue(&script);
    let (engine, tools, _) = scripted(script.clone());
    let mut engine = engine
        .announcing(false)
        .taking_simple_calls()
        .cutting_first_words(words)
        .noting_whether_called(Arc::new(|_, _| Some(worker::SIMPLE_NOTE)));
    if end_interim.is_some() {
        engine = engine.preparing(true);
    }
    Arc::get_mut(&mut engine.shared).unwrap().called_question =
        end_interim.is_none_or(|offer| offer.called_question);
    engine.submit(start(1));
    engine.submit(audio(1, 1));
    if case.control && early_ms.is_some() {
        send.send(net::Early::Words(case.early.clone())).unwrap();
        // The opening's provisional words are superseded before the full ask ends.
        tokio::time::sleep(ms(750)).await;
        send.send(net::Early::Resumed).unwrap();
        engine.submit(audio(1, 2));
        tokio::time::sleep(ms(240)).await;
    }
    let origin = tokio::time::Instant::now();
    if !case.control
        && let Some(at) = early_ms.filter(|at| *at < row.quiet)
    {
        tokio::time::sleep_until(origin + ms(at)).await;
        send.send(net::Early::Words(case.early.clone())).unwrap();
    }
    tokio::time::sleep_until(origin + ms(row.quiet)).await;
    assert!(tools.lock().unwrap().is_empty());
    assert!(script.spoken.lock().unwrap().is_empty());
    let mut early_chats = script.asked.lock().unwrap().len();
    // Anything newly dispatched after the final receives its own full-question stream.
    script.chats.lock().unwrap().clear();
    script.recorded_gaps.lock().unwrap().clear();
    if let Some(interim) = end_interim {
        // Unless the available words survive admission, the private stream
        // would give a visibly wrong answer. The final uses its own stream.
        if let Some(stream) = interim.measured_stream {
            script
                .round_after
                .lock()
                .unwrap()
                .push_back(ms(stream.pieces[0].at_ms));
            stream.enqueue(&script);
        } else {
            corpus.streams[interim.words].enqueue(&script);
        }
    } else {
        corpus.streams[&case.ask].enqueue(&script);
    }
    engine.submit(end(1));
    if let Some(interim) = end_interim {
        assert!(interim.after_end_ms + 1 < row.finalize);
        tokio::time::sleep(ms(interim.after_end_ms)).await;
        send.send(net::Early::Words(interim.words.to_owned()))
            .unwrap();
        let remaining = row.finalize - interim.after_end_ms - 1;
        if interim.measured_stream.is_some() {
            tokio::time::sleep_until(origin + ms(row.quiet + row.finalize - 1)).await;
        } else {
            tokio::time::sleep(ms(remaining.min(row.finalize / 2))).await;
        }
        assert!(script.spoken.lock().unwrap().is_empty());
        assert!(tools.lock().unwrap().is_empty());
        early_chats = script.asked.lock().unwrap().len();
        // The next dispatch after Finalize must see its own stream even when
        // admission declined to start the provisional request.
        script.chats.lock().unwrap().clear();
        script.recorded_gaps.lock().unwrap().clear();
        script.round_after.lock().unwrap().clear();
        corpus.streams[&case.ask].enqueue(&script);
    }
    let mut packet_ms = None;
    let mut first_phrase_ms = None;
    let mut spoken = Vec::new();
    tokio::time::timeout(ms(20000), async {
        loop {
            match engine.next().await {
                ProviderOutput::Audio { .. } => {
                    packet_ms.get_or_insert(origin.elapsed().as_millis() as u64);
                }
                ProviderOutput::Transcript {
                    request: Some(1),
                    text,
                    ..
                } if !text.is_empty() => {
                    first_phrase_ms.get_or_insert(origin.elapsed().as_millis() as u64);
                    spoken.push(text);
                }
                ProviderOutput::TurnComplete { .. } => break,
                _ => {}
            }
        }
    })
    .await
    .expect("turn must complete");
    if let Some(first) = packet_ms {
        assert!(first >= row.quiet + row.finalize);
    }
    let result = Outcome {
        first_phrase_ms,
        packet_ms,
        complete_ms: origin.elapsed().as_millis() as u64,
        pieces: spoken,
        tts_requests: script.spoken.lock().unwrap().len(),
        chats: script.asked.lock().unwrap().len(),
        early_chats,
        tools: tools.lock().unwrap().len(),
    };
    assert_eq!(result.tools, 0);
    if case.control && early_ms.is_some() {
        assert_eq!((result.early_chats, result.chats), (1, 2));
    }
    result
}

#[tokio::test(start_paused = true)]
#[ignore = "set LAMP_PHRASE_STREAMS to the frozen synthetic host chat corpus"]
async fn compare_first_phrase_on_prepared_chat() {
    let path = std::env::var("LAMP_PHRASE_STREAMS").unwrap();
    let corpus: Corpus = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let profiles = if let Ok(joined) = std::env::var("LAMP_S0_TIMELINE") {
        let report: serde_json::Value =
            serde_json::from_slice(&std::fs::read(joined).unwrap()).unwrap();
        assert_eq!(report["segment"], "s0");
        let room = report["room_export_present"].as_bool().unwrap();
        report["replies"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .filter_map(|(i, r)| match joined_profile(r, room) {
                Ok((timing, clock)) => Some((i as u64, clock, timing)),
                Err(reason) => {
                    eprintln!("s0-phrase row={i} excluded={reason}");
                    None
                }
            })
            .collect::<Vec<_>>()
    } else {
        DESK_ROWS
            .into_iter()
            .map(|(id, quiet, words, event, audio)| {
                (
                    id,
                    "prior_desk_detector",
                    StageRow::from_offsets(quiet, words, event, audio),
                )
            })
            .collect()
    };
    eprintln!("phrase replay: {} eligible timing profiles", profiles.len());
    for (profile, clock, row) in profiles {
        for case in &corpus.requests {
            let calibration = run(row, case, &corpus, None, 4, 0).await;
            // The desk event-to-audio duration already includes first-phrase assembly.
            // Use only the remaining time for the TTS fixture, in both arms.
            let unprepared = row.quiet + row.finalize + row.words_to_event;
            let assembly = calibration
                .packet_ms
                .map(|at| at.saturating_sub(unprepared));
            let speech_ms = assembly.and_then(|ms| row.event_to_audio.checked_sub(ms));
            for early_ms in [500, 1000] {
                let off = run(
                    row,
                    case,
                    &corpus,
                    Some(early_ms),
                    4,
                    speech_ms.unwrap_or(0),
                )
                .await;
                let on = run(
                    row,
                    case,
                    &corpus,
                    Some(early_ms),
                    3,
                    speech_ms.unwrap_or(0),
                )
                .await;
                assert_eq!(off.chats, on.chats);
                assert_eq!(off.early_chats, on.early_chats);
                let normalize = |parts: &[String]| {
                    parts
                        .join(" ")
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                assert_eq!(normalize(&off.pieces), normalize(&on.pieces), "{}", case.id);
                println!(
                    "PHRASE {}",
                    serde_json::json!({
                        "id": case.id, "profile":profile, "clock":clock, "early_ms":early_ms, "speech_ms":speech_ms,
                        "assembly_ms":assembly, "off":off, "on":on
                    })
                );
            }
        }
    }
}

/// Hold synthesis and backend waits fixed while the words of the two
/// generated replies vary. Only the baseline calibrates the synthesis delay.
#[tokio::test(start_paused = true)]
#[ignore = "paired host replay of generated direct-answer instructions"]
async fn compare_answer_openings_at_fixed_synthesis_delay() {
    let baseline: Corpus = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/first-phrase-9658/streams.json"
    )))
    .unwrap();
    let candidate: Corpus = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/answer-opening-9658/streams.json"
    )))
    .unwrap();
    assert_eq!(baseline.requests.len(), candidate.requests.len());
    for (profile, quiet, words, event, audio) in DESK_ROWS {
        let row = StageRow::from_offsets(quiet, words, event, audio);
        for (case, other) in baseline.requests.iter().zip(&candidate.requests) {
            assert_eq!(
                (&case.id, &case.ask, &case.early, case.control),
                (&other.id, &other.ask, &other.early, other.control)
            );
            let ordinary = run(row, case, &baseline, None, 4, 0).await;
            let assembly = ordinary
                .packet_ms
                .unwrap()
                .saturating_sub(row.quiet + row.finalize + row.words_to_event);
            let Some(speech_ms) = row.event_to_audio.checked_sub(assembly) else {
                println!(
                    "OPENING-SKIP {profile} {} assembly_exceeds_profile",
                    case.id
                );
                continue;
            };
            for early_ms in [500, 1000] {
                let original = run(row, case, &baseline, Some(early_ms), 4, speech_ms).await;
                let prompted = run(row, other, &candidate, Some(early_ms), 4, speech_ms).await;
                assert_eq!(
                    (original.chats, original.early_chats),
                    (prompted.chats, prompted.early_chats)
                );
                println!(
                    "OPENING {}",
                    serde_json::json!({
                        "id": case.id, "profile": profile, "early_ms": early_ms, "speech_ms": speech_ms,
                        "original": original, "candidate": prompted
                    })
                );
            }
        }
    }
}

/// The ordinary endpoint can hide a real change in phrase boundaries. Choose
/// a row where the chat is still streaming when the final words are confirmed.
#[tokio::test(start_paused = true)]
async fn three_word_first_phrase_can_advance_a_packet() {
    let ask = "Hey Lamp, what is it like outside?".to_owned();
    let case = Case {
        id: "mechanism".into(),
        ask: ask.clone(),
        early: ask.clone(),
        control: false,
    };
    let pieces = [
        (0, "It is warm "),
        (75, "and sunny in "),
        (210, "Hanoi today."),
    ]
    .into_iter()
    .map(|(at_ms, s)| Piece {
        at_ms,
        text: s.into(),
    })
    .collect();
    let corpus = Corpus {
        requests: vec![],
        streams: BTreeMap::from([(
            ask,
            Stream {
                pieces,
                stop: "stop".into(),
            },
        )]),
    };
    let (_, quiet, words, event, audio) = DESK_ROWS[0];
    let profile = StageRow::from_offsets(quiet, words, event, audio);
    let four = run(profile, &case, &corpus, Some(500), 4, 546).await;
    let three = run(profile, &case, &corpus, Some(500), 3, 546).await;
    assert_eq!(four.pieces, ["It is warm and", " sunny in Hanoi today."]);
    assert_eq!(three.pieces, ["It is warm", " and sunny in Hanoi today."]);
    assert_eq!(four.packet_ms.unwrap() - three.packet_ms.unwrap(), 75);
}

/// Replay each frozen question on the backend profile from its own s0 play.
/// Offer a perfect early transcript only when the stock production text gate accepts it.
#[tokio::test(start_paused = true)]
#[ignore = "requires retained s0 ledger and frozen synthetic chat streams"]
async fn replay_s0_matching_question_and_gate() {
    let corpus: Corpus = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/first-phrase-9658/streams.json"
    )))
    .unwrap();
    let judged: Vec<serde_json::Value> = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/first-phrase-9658/quality.json"
    )))
    .unwrap();
    let path = std::env::var("LAMP_S0_TIMELINE").unwrap();
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(report["segment"], "s0");
    let replies = report["replies"].as_array().unwrap();
    for case in corpus.requests.iter().filter(|c| !c.control) {
        let play: u64 = case.id.strip_prefix("s0-").unwrap().parse().unwrap();
        let eligible = called_question::whole(&case.ask);
        let own: Vec<_> = replies.iter().filter(|r| r["play"] == play).collect();
        let row = match own.as_slice() {
            [r] if r["cue_status"] == "reported_absent" => joined_profile(r, false),
            [] => Err("no_answered_verdict"),
            [_] => Err("cue_present_or_unknown"),
            _ => Err("multiple_verdicts"),
        };
        let (row, _) = match row {
            Ok(profile) => profile,
            Err(reason) => {
                println!(
                    "MATCHED {}",
                    serde_json::json!({ "play":play, "eligible":eligible, "excluded":reason })
                );
                continue;
            }
        };
        let cal = run(row, case, &corpus, None, 4, 0).await;
        let speech_ms = cal
            .packet_ms
            .and_then(|p| p.checked_sub(row.quiet + row.finalize + row.words_to_event))
            .and_then(|assembly| row.event_to_audio.checked_sub(assembly));
        let Some(speech_ms) = speech_ms else {
            println!(
                "MATCHED {}",
                serde_json::json!({ "play":play, "eligible":eligible, "excluded":"uncalibrated_speech" })
            );
            continue;
        };
        let off = run(row, case, &corpus, None, 4, speech_ms).await;
        let verdict = judged.iter().find(|j| j["id"] == case.id).unwrap();
        let same_pieces = serde_json::json!(off.pieces) == verdict["pieces_both"];
        let both_pass = ["claude", "codex"]
            .iter()
            .all(|j| verdict[*j]["both"] == "pass");
        for early in [500, 1000] {
            let on = run(row, case, &corpus, eligible.then_some(early), 4, speech_ms).await;
            assert_eq!(off.pieces, on.pieces, "play {play}");
            assert_eq!(off.tools, on.tools);
            assert_eq!(off.tts_requests, on.tts_requests);
            println!(
                "MATCHED {}",
                serde_json::json!({
                    "play":play, "eligible":eligible, "arrival_ms":early, "off_ms":off.packet_ms,
                    "on_ms":on.packet_ms, "early_chats":on.early_chats,
                    "chats_off":off.chats, "chats_on":on.chats, "speech_ms":speech_ms,
                    "matches_judged_pieces":same_pieces, "both_judges_pass":same_pieces && both_pass
                })
            );
        }
    }
}

/// Compare the existing ordinary-End preparation path with its own baseline,
/// retaining the same frozen utterance and synthesis in all three arms.
#[tokio::test(start_paused = true)]
#[ignore = "requires retained s0 ledger and frozen synthetic chat streams"]
async fn replay_s0_end_interim() {
    let corpus: Corpus = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/first-phrase-9658/streams.json"
    )))
    .unwrap();
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(std::env::var("LAMP_S0_TIMELINE").unwrap()).unwrap())
            .unwrap();
    assert_eq!(report["segment"], "s0");
    let wrong = corpus.requests.iter().find(|c| c.id == "s0-26").unwrap();
    let other = corpus.requests.iter().find(|c| c.id == "s0-35").unwrap();
    for case in corpus.requests.iter().filter(|c| !c.control) {
        let play: u64 = case.id.strip_prefix("s0-").unwrap().parse().unwrap();
        let matching: Vec<_> = report["replies"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["play"] == play)
            .collect();
        let [reply] = matching.as_slice() else {
            continue;
        };
        let Ok((row, _)) = joined_profile(reply, false) else {
            continue;
        };
        if reply["cue_status"] != "reported_absent" {
            continue;
        }
        let cal = run(row, case, &corpus, None, 4, 0).await;
        let Some(speech_ms) = cal
            .packet_ms
            .and_then(|p| p.checked_sub(row.quiet + row.finalize + row.words_to_event))
            .and_then(|a| row.event_to_audio.checked_sub(a))
        else {
            continue;
        };
        let off = run(row, case, &corpus, None, 4, speech_ms).await;
        let changed = if case.ask == wrong.ask {
            &other.ask
        } else {
            &wrong.ask
        };
        for (condition, interim) in [("same", &case.ask), ("changed", changed)] {
            for called_question in [false, true] {
                let offer = EndInterim {
                    words: interim,
                    called_question,
                    after_end_ms: 1,
                    measured_stream: None,
                };
                let on =
                    run_with_interim(row, case, &corpus, None, 4, speech_ms, Some(offer)).await;
                assert_eq!(off.pieces, on.pieces, "play {play}, {condition}");
                assert_eq!(off.tools, on.tools);
                println!(
                    "INTERIM {}",
                    serde_json::json!({
                        "play":play,"condition":condition,"called_question":called_question,"final_ms":row.finalize,
                        "off_ms":off.packet_ms,"on_ms":on.packet_ms,"chats_before_final":on.early_chats,
                        "chats_off":off.chats,"chats_on":on.chats
                    })
                );
            }
        }
    }
}

/// Fit this frozen reply to both observed output boundaries. The fitted
/// wait includes any delay before the phrase that the fixture cannot identify.
async fn fit_phrase_clock(
    stage: StageRow,
    case: &Case,
    (frozen, fresh): (&Corpus, &Corpus),
    ordinary: &Outcome,
    reply: &serde_json::Value,
    phrase_record: &serde_json::Value,
) -> serde_json::Value {
    use serde_json::json;
    if phrase_record["reason"] != "observed" {
        return json!({"excluded":phrase_record["reason"]});
    }
    let get = |v: &serde_json::Value| v.as_u64().expect("numeric timestamp");
    let round_ms = |us: u64| (us + 500) / 1000;
    let decision = get(&reply["marks_us"]["endpoint"]);
    let packet = get(&reply["marks_us"]["answer_packet"]);
    let phrase = get(&phrase_record["first_output_phrase_us"]);
    assert_eq!(
        phrase - decision,
        get(&phrase_record["decision_to_phrase_us"])
    );
    assert_eq!(packet - phrase, get(&phrase_record["phrase_to_packet_us"]));
    let target_phrase = stage.quiet + round_ms(phrase - decision);
    let field_tail = round_ms(packet - phrase);
    let field_packet = stage.quiet + round_ms(packet - decision);
    let waiting = |words_to_event| StageRow {
        words_to_event,
        ..stage
    };
    let original_phrase = ordinary.first_phrase_ms.unwrap();
    let free = run(stage, case, frozen, None, 4, 0).await;
    let free_phrase = free.first_phrase_ms.unwrap();
    let tail = field_tail.checked_sub(free.packet_ms.unwrap() - free_phrase);
    let Some(after) = tail else {
        return json!({"excluded":"field_tail_shorter_than_engine_minimum","previous_phrase_ms":original_phrase,"field_phrase_ms":target_phrase});
    };
    // Retain the observed first-event clock. Insert a synthetic wait after
    // the first delta; its location is an experiment, not a field observation.
    let Some(hold) = target_phrase.checked_sub(free_phrase) else {
        return json!({"excluded":"field_phrase_earlier_than_frozen_stream","previous_phrase_ms":original_phrase,"field_phrase_ms":target_phrase});
    };
    let after_first = |corpus: &Corpus| {
        let mut stream = corpus.streams[&case.ask].clone();
        for piece in stream.pieces.iter_mut().skip(1) {
            piece.at_ms += hold;
        }
        Corpus {
            requests: vec![],
            streams: BTreeMap::from([(case.ask.clone(), stream)]),
        }
    };
    let delayed = after_first(frozen);
    let fitted = run(stage, case, &delayed, None, 4, after).await;
    if fitted.first_phrase_ms != Some(target_phrase) {
        return json!({"excluded":"delaying_remaining_tokens_did_not_reproduce_phrase","previous_phrase_ms":original_phrase,"field_phrase_ms":target_phrase});
    }
    assert!(fitted.packet_ms.unwrap().abs_diff(field_packet) <= 1);
    assert_eq!(ordinary.pieces, fitted.pieces);
    let first = fresh.streams[&case.ask].pieces[0].at_ms;
    let unheld = run(stage, case, frozen, None, 4, after).await;
    let retained = run(waiting(first), case, &after_first(fresh), None, 4, after).await;
    let local = run(waiting(first), case, fresh, None, 4, after).await;
    assert_eq!(unheld.pieces, fitted.pieces);
    assert_eq!(retained.pieces, local.pieces);
    assert_eq!((local.chats, local.tools, local.early_chats), (1, 0, 0));
    json!({
        "field_phrase_ms":target_phrase,"field_packet_ms":field_packet,"field_phrase_to_packet_us":packet-phrase,
        "previous_phrase_ms":ordinary.first_phrase_ms,"previous_packet_ms":ordinary.packet_ms,
        "post_first_delta_hold_ms":hold,"fitted_speech_wait_ms":after,
        "remove_hold_only_packet_ms":unheld.packet_ms,"local_keep_hold_packet_ms":retained.packet_ms,
        "fitted_phrase_ms":fitted.first_phrase_ms,"fitted_packet_ms":fitted.packet_ms,
        "local_phrase_ms":local.first_phrase_ms,"local_packet_ms":local.packet_ms,"same_pieces":local.pieces==fitted.pieces,
        "complete_question":reply["receipt"]=="complete_question","reference_to_endpoint_ms":reply["reference_to_endpoint_ms"],
        "detector_quiet_ms":stage.quiet,"room_ms":reply["total_ms"],"direct_room":reply["qualified"]
    })
}

/// Drive the full generated stream through ordinary admission, preserving each
/// play's original endpoint, finalization and calibrated synthesis waits.
#[tokio::test(start_paused = true)]
#[ignore = "requires the retained s0 ledger and measured local chat streams"]
async fn replay_s0_measured_chat_clock() {
    #[derive(Deserialize)]
    struct Capture {
        order: String,
        play: u64,
        first_after_load: bool,
        #[serde(flatten)]
        stream: Stream,
    }
    let path = std::env::var("LAMP_S0_TIMELINE").unwrap();
    let ledger: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let replies = ledger["replies"].as_array().unwrap();
    let corpus: Corpus = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/first-phrase-9658/streams.json"
    )))
    .unwrap();
    let measured: Vec<serde_json::Value> = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/s0-provider-replay-9658/matched-questions.json"
    )))
    .unwrap();
    let captures = std::fs::read_to_string(std::env::var("LAMP_S0_CHAT_CLOCK").unwrap()).unwrap();
    let phrases: Option<serde_json::Value> = std::env::var_os("LAMP_S0_OUTPUT_PHRASE")
        .map(|p| serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap());
    let mut seen = std::collections::BTreeSet::new();
    for line in captures.lines() {
        let capture: Capture = serde_json::from_str(line).unwrap();
        assert!(seen.insert((capture.order.clone(), capture.play)));
        let evidence: Vec<_> = replies
            .iter()
            .filter(|r| r["play"] == capture.play)
            .collect();
        let [reply] = evidence.as_slice() else {
            panic!("expected unique play")
        };
        assert_eq!(reply["cue_status"], "reported_absent");
        let (stage, _) = joined_profile(reply, false).unwrap();
        let matched = measured
            .iter()
            .find(|r| r["play"] == capture.play && r["arrival_ms"] == 500)
            .unwrap();
        let voice_ms = matched["speech_ms"].as_u64().unwrap();
        let id = format!("s0-{}", capture.play);
        let case = corpus.requests.iter().find(|c| c.id == id).unwrap();
        assert_eq!(case.early, case.ask);
        let first = capture.stream.pieces[0].at_ms;
        let fresh = Corpus {
            requests: vec![],
            streams: BTreeMap::from([(case.ask.clone(), capture.stream)]),
        };
        let ordinary = run(stage, case, &corpus, None, 4, voice_ms).await;
        assert_eq!(serde_json::json!(ordinary.packet_ms), matched["off_ms"]);
        let floor = run(
            StageRow {
                words_to_event: 0,
                ..stage
            },
            case,
            &corpus,
            None,
            4,
            voice_ms,
        )
        .await;
        assert_eq!(floor.pieces, ordinary.pieces);
        assert_eq!(
            floor.packet_ms.unwrap() + stage.words_to_event,
            ordinary.packet_ms.unwrap()
        );
        let local = run(
            StageRow {
                words_to_event: first,
                ..stage
            },
            case,
            &fresh,
            None,
            4,
            voice_ms,
        )
        .await;
        assert_eq!(
            (ordinary.chats, local.chats, local.early_chats, local.tools),
            (1, 1, 0, 0)
        );
        if let Some(phrases) = &phrases {
            let matched_phrases: Vec<_> = phrases["rows"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| {
                    ["play", "request", "verdict_seq"]
                        .iter()
                        .all(|k| p[*k] == reply[*k])
                })
                .collect();
            let [phrase] = matched_phrases.as_slice() else {
                panic!("expected one phrase ledger identity")
            };
            let mut result =
                fit_phrase_clock(stage, case, (&corpus, &fresh), &ordinary, reply, phrase).await;
            result["play"] = capture.play.into();
            result["order"] = capture.order.clone().into();
            result["prior_judges_pass"] = matched["both_judges_pass"].clone();
            println!("PHRASE_CLOCK {result}");
        }
        println!(
            "CHAT_CLOCK {}",
            serde_json::json!({
                "order":capture.order,"play":capture.play,"first_after_load":capture.first_after_load,
                "historical_words_to_event_ms":stage.words_to_event,"local_first_content_ms":first,
                "ordinary_packet_ms":ordinary.packet_ms,"zero_wait_packet_ms":floor.packet_ms,
                "local_packet_ms":local.packet_ms,"same_spoken_pieces":ordinary.pieces==local.pieces,
                "two_judges_pass_frozen":matched["both_judges_pass"],
                "complete_question":reply["receipt"]=="complete_question",
                "reference_to_endpoint_ms":reply["reference_to_endpoint_ms"],"detector_quiet_ms":stage.quiet,
                "measured_room_ms":reply["total_ms"],"room_qualified":reply["qualified"]
            })
        );
    }
    let expected: std::collections::BTreeSet<_> = measured
        .iter()
        .filter(|r| r["arrival_ms"] == 500 && r["off_ms"].is_number())
        .flat_map(|r| {
            ["ascending", "descending"].map(|order| (order.to_owned(), r["play"].as_u64().unwrap()))
        })
        .collect();
    assert_eq!(seen, expected);
}

mod recognized;
