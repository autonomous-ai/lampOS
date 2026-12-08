//! Host-only sensitivity replay of the nine complete, cue-free stage rows on
//! #9658 (comment 7514697368). The ask is synthetic in every row. Neither early
//! final timing nor eligibility was captured on the lamp.
use super::*;

mod phrase;

const ASK: &str = "Hey Lamp, what time is it?";
const ANSWER: &str = "It is noon.";

const DESK_ROWS: [(u64, u64, u64, u64, u64); 9] = [
    (158, 600, 269, 1734, 2355),
    (159, 1200, 275, 1152, 1575),
    (161, 1500, 301, 1469, 1900),
    (174, 1200, 232, 1329, 1688),
    (212, 1500, 272, 1326, 1700),
    (215, 400, 276, 1428, 2117),
    (224, 1500, 309, 1737, 2344),
    (225, 1500, 238, 1454, 1894),
    (452, 1500, 266, 1279, 1922),
];

#[derive(Clone, Copy)]
struct StageRow {
    quiet: u64,
    finalize: u64,
    words_to_event: u64,
    event_to_audio: u64,
}

impl StageRow {
    fn from_offsets(quiet: u64, words: u64, event: u64, audio: u64) -> Self {
        Self {
            quiet,
            finalize: words,
            words_to_event: event - words,
            event_to_audio: audio - event,
        }
    }

    async fn replay(self, on: bool, early_at: u64) -> u64 {
        let ms = Duration::from_millis;
        let (send, early) = mpsc::unbounded_channel();
        let script = Arc::new(Script {
            heard: Mutex::new([Ok(ASK.into())].into()),
            live_early: Mutex::new(Some(early)),
            finish_after: Some(ms(self.finalize)),
            first_event_after: Some(ms(self.words_to_event)),
            speech_after: Some(ms(self.event_to_audio)),
            chats: Mutex::new([vec![text(ANSWER), Ok(ChatEvent::Done)]].into()),
            ..Default::default()
        });
        let (engine, tools, _) = scripted(script.clone());
        let mut engine = engine
            .announcing(false)
            .taking_simple_calls()
            .noting_whether_called(Arc::new(|_, _| Some(worker::SIMPLE_NOTE)));
        Arc::get_mut(&mut engine.shared).unwrap().called_question = on;
        engine.submit(start(1));
        engine.submit(audio(1, 1));
        let started = tokio::time::Instant::now();
        if on && early_at < self.quiet {
            tokio::time::sleep_until(started + ms(early_at)).await;
            send.send(net::Early::Words(ASK.into())).unwrap();
        }
        tokio::time::sleep_until(started + ms(self.quiet)).await;
        assert!(script.spoken.lock().unwrap().is_empty());
        assert!(tools.lock().unwrap().is_empty());
        engine.submit(end(1));
        let mut first_audio = None;
        tokio::time::timeout(ms(8000), async {
            loop {
                match engine.next().await {
                    ProviderOutput::Audio { .. } => {
                        first_audio.get_or_insert(started.elapsed().as_millis() as u64);
                    }
                    ProviderOutput::TurnComplete { .. } => break,
                    _ => {}
                }
            }
        })
        .await
        .unwrap();
        let first = first_audio.unwrap();
        assert!(first >= self.quiet + self.finalize);
        assert_eq!(script.asked.lock().unwrap().len(), 1);
        assert_eq!(*script.spoken.lock().unwrap(), [ANSWER]);
        first
    }
}

#[tokio::test(start_paused = true)]
async fn desk_rows_replay_preparation_at_two_final_arrival_times() {
    for (turn, quiet, words, event, audio) in DESK_ROWS {
        let row = StageRow::from_offsets(quiet, words, event, audio);
        let off = row.replay(false, 0).await;
        assert!(off.abs_diff(quiet + audio) <= 20);
        for early_at in [500, 1000] {
            let on = row.replay(true, early_at).await;
            let room = if early_at < quiet {
                (quiet + words - early_at).min(row.words_to_event)
            } else {
                0
            };
            assert!(
                (off - room).abs_diff(on) <= 20,
                "{turn}: off {off}, on {on}, room {room}"
            );
            eprintln!("desk-prepare turn={turn} final_ms={early_at} off_ms={off} on_ms={on}");
        }
    }
}

/// Sensitivity to a successful private STT confirmation. Zero final wait is
/// conditional on a reusable confirmation already being available at ordinary
/// End. The separate PCM replay measures how often that condition holds.
#[tokio::test(start_paused = true)]
async fn desk_rows_replay_prepared_chat_and_already_confirmed_words() {
    for (turn, quiet, words, event, audio) in DESK_ROWS {
        let ordinary = StageRow::from_offsets(quiet, words, event, audio);
        let confirmed = StageRow {
            finalize: 0,
            ..ordinary
        };
        let baseline = ordinary.replay(false, 0).await;
        let confirmed_only = confirmed.replay(false, 0).await;
        assert!(confirmed_only.abs_diff(baseline - words) <= 20);
        for early_at in [500, 1000] {
            let prepared_only = ordinary.replay(true, early_at).await;
            let both = confirmed.replay(true, early_at).await;
            assert!(both <= confirmed_only + 20 && both <= prepared_only + 20);
            let expected = if early_at < quiet {
                quiet.max(early_at + ordinary.words_to_event) + ordinary.event_to_audio
            } else {
                quiet + ordinary.words_to_event + ordinary.event_to_audio
            };
            assert!(
                both.abs_diff(expected) <= 20,
                "turn={turn} both={both} expected={expected}"
            );
            eprintln!(
                "desk-confirm turn={turn} early_ms={early_at} off_ms={baseline} confirmed_ms={confirmed_only} prepared_ms={prepared_only} both_ms={both}"
            );
        }
    }
}

/// Run the same engine against a numeric join-timeline JSON report supplied
/// by the holder. Input routes may lack a unique origin or contain a cue;
/// skipped profiles remain visible beside the synthetic replay results.
#[tokio::test(start_paused = true)]
#[ignore = "requires the numeric s0 timeline JSON"]
async fn replay_joined_s0_desk_profiles() {
    replay_s0_profiles(false).await;
}

/// Repeat the packet-time sensitivity on independently matched detector rows
/// even when a room ledger is present but the acoustic measurement abstained.
#[tokio::test(start_paused = true)]
#[ignore = "requires the numeric s0 timeline JSON"]
async fn replay_joined_s0_detector_profiles() {
    replay_s0_profiles(true).await;
}

async fn replay_s0_profiles(detector_only: bool) {
    let path =
        std::env::var("LAMP_S0_TIMELINE").expect("set LAMP_S0_TIMELINE to the joiner's JSON");
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(report["segment"], "s0");
    let room_present = report["room_export_present"].as_bool().unwrap() && !detector_only;
    let replies = report["replies"].as_array().unwrap();
    for (n, r) in replies.iter().enumerate() {
        let profile = joined_profile(r, room_present);
        let (ordinary, clock) = match profile {
            Ok(x) => x,
            Err(reason) => {
                eprintln!("s0-host row={n} excluded={reason}");
                continue;
            }
        };
        let confirmed = StageRow {
            finalize: 0,
            ..ordinary
        };
        let off = ordinary.replay(false, 0).await;
        let confirmed_only = confirmed.replay(false, 0).await;
        let expected =
            ordinary.quiet + ordinary.finalize + ordinary.words_to_event + ordinary.event_to_audio;
        assert!(
            off.abs_diff(expected) <= 20,
            "s0 row {n}: baseline replay diverged"
        );
        for early in [500, 1000] {
            let prepared = ordinary.replay(true, early).await;
            let both = confirmed.replay(true, early).await;
            assert!(both <= confirmed_only + 20 && both <= prepared + 20);
            eprintln!(
                "s0-host row={n} clock={clock} early_ms={early} off_ms={off} confirmed_ms={confirmed_only} prepared_ms={prepared} both_ms={both}"
            );
        }
    }
}

fn joined_profile(
    r: &serde_json::Value,
    room_present: bool,
) -> Result<(StageRow, &'static str), &'static str> {
    if r["warnings"]
        .as_array()
        .ok_or("missing_quality_flags")?
        .iter()
        .any(|w| {
            w.as_str().is_some_and(|s| {
                s.starts_with("conflicting_")
                    || matches!(
                        s,
                        "ambiguous_identity"
                            | "ambiguous_chat_round"
                            | "inconsistent_output_order"
                            | "heard_before_decision"
                    )
            })
        })
    {
        return Err("conflicting_evidence");
    }
    if r["cue_status"] == "present" {
        return Err("cue_present");
    }
    let elapsed = &r["route_offsets_ms"];
    let words = elapsed["words_ms"].as_u64().ok_or("missing_words_offset")?;
    let event = elapsed["chat_first_ms"]
        .as_u64()
        .ok_or("missing_stream_event")?;
    let audio = elapsed["first_answer_audio_ms"]
        .as_u64()
        .ok_or("missing_audio_offset")?;
    let words_to_event = event
        .checked_sub(words)
        .ok_or("overlapping_or_invalid_route_order")?;
    let event_to_audio = audio.checked_sub(event).ok_or("invalid_audio_order")?;
    let (quiet, finalize, clock) = if room_present {
        if r["qualified"] != true {
            return Err("outside_quality_group");
        }
        if r["cue_status"] != "reported_absent" {
            return Err("cue_unknown");
        }
        let marks = &r["marks_us"];
        let endpoint = marks["endpoint"].as_u64().ok_or("missing_endpoint")?;
        let last = marks["last_input"].as_u64().ok_or("missing_room_input")?;
        let wait = endpoint
            .checked_sub(last)
            .ok_or("endpoint_before_last_sound")?
            .div_ceil(1000);
        let final_at = marks["final_words"].as_u64();
        if marks["chat_sent"]
            .as_u64()
            .is_some_and(|sent| sent < final_at.unwrap_or(endpoint))
        {
            return Err("observed_prepared_dispatch");
        }
        match final_at {
            Some(stamp) => (
                wait,
                stamp
                    .checked_sub(endpoint)
                    .ok_or("final_before_endpoint")?
                    .div_ceil(1000),
                "room_to_endpoint",
            ),
            // Preserve this origin assumption in every output row. It is
            // never used to fill a missing mark in the field timeline.
            None => (wait, words, "room_endpoint_assume_route_origin"),
        }
    } else {
        let wait = r["detector_quiet_ms"]
            .as_u64()
            .ok_or("missing_detector_quiet")?;
        // A numeric-only K row omits a null cue. Neither cue absence nor
        // reply quality can be inferred until the ledger arrives.
        (wait, words, "detector_proxy_unqualified")
    };
    // The fixture has a bounded post-End wait. Long measured routes keep
    // their original row, without passing through an artificial timeout.
    // The historical words-to-event span also contains the dispatch delay.
    // The fixture assigns the entire span to a single chat service wait.
    if Duration::from_millis(words_to_event) >= BEGIN_WITHIN {
        return Err("meets_or_exceeds_fixture_chat_deadline");
    }
    if audio > 7000
        || finalize > 7000
        || event_to_audio + words_to_event + finalize > 7000
        || quiet > 30000
    {
        return Err("outside_replay_window");
    }
    Ok((
        StageRow {
            quiet,
            finalize,
            words_to_event,
            event_to_audio,
        },
        clock,
    ))
}

#[test]
fn joined_profiles_keep_assumed_origins_and_exclusions_visible() {
    let mut row = serde_json::json!({
        "warnings":[],"qualified":true,"cue_status":"reported_absent","detector_quiet_ms":400,
        "marks_us":{"last_input":1_000_000,"endpoint":1_600_000,"final_words":1_880_500},
        "route_offsets_ms":{"words_ms":260,"chat_first_ms":900,"first_answer_audio_ms":1400}
    });
    let mut slow = row.clone();
    slow["route_offsets_ms"] = serde_json::json!({
        "words_ms": 421, "chat_first_ms": 3720, "first_answer_audio_ms": 4102
    });
    assert_eq!(
        joined_profile(&slow, false).err(),
        Some("meets_or_exceeds_fixture_chat_deadline")
    );
    let (ordinary, clock) = joined_profile(&row, true).unwrap();
    assert_eq!(
        (ordinary.quiet, ordinary.finalize, clock),
        (600, 281, "room_to_endpoint")
    );
    assert_eq!(
        (ordinary.words_to_event, ordinary.event_to_audio),
        (640, 500)
    );
    row["marks_us"]["final_words"] = serde_json::Value::Null;
    let (assumed, clock) = joined_profile(&row, true).unwrap();
    assert_eq!(
        (assumed.finalize, clock),
        (260, "room_endpoint_assume_route_origin")
    );
    row["cue_status"] = "unknown".into();
    assert_eq!(joined_profile(&row, true).err(), Some("cue_unknown"));
    let (proxy, clock) = joined_profile(&row, false).unwrap();
    assert_eq!((proxy.quiet, clock), (400, "detector_proxy_unqualified"));
    row["cue_status"] = "present".into();
    assert_eq!(joined_profile(&row, false).err(), Some("cue_present"));
    row["cue_status"] = "reported_absent".into();
    row["marks_us"]["chat_sent"] = 1_200_000.into();
    assert_eq!(
        joined_profile(&row, true).err(),
        Some("observed_prepared_dispatch")
    );
}

/// Ground the availability and timing of an early offer in the frozen
/// scripted PCM probe. All ordinary End boundaries stay on the PCM clock.
/// Backend durations still come from the separate historical desk profiles.
#[tokio::test(start_paused = true)]
#[ignore = "host timing replay of the frozen causal transcript probe"]
async fn replay_causal_scripted_offers() {
    #[derive(serde::Deserialize)]
    struct Clip {
        id: String,
        detector_quiet_ms: u64,
        one_ms: Option<u64>,
        two_ms: Option<u64>,
    }
    let clips: Vec<Clip> = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/causal-transcript-9658/offers.json"
    )))
    .unwrap();
    assert_eq!(clips.len(), 32);
    for clip in clips {
        for (profile, _, words, event, audio) in DESK_ROWS {
            let stages = StageRow::from_offsets(clip.detector_quiet_ms, words, event, audio);
            let off = stages.replay(false, 0).await;
            let mut measured = [off; 2];
            for (value, offer) in measured.iter_mut().zip([clip.one_ms, clip.two_ms]) {
                if let Some(at) = offer {
                    assert!(at < stages.quiet);
                    *value = stages.replay(true, at).await;
                }
            }
            println!(
                "causal-offer {} {} {} {} {}",
                clip.id, profile, off, measured[0], measured[1]
            );
        }
    }
}
