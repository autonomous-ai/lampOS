//! A causal one-offer comparison. End knows whether the detector still
//! heard sound after the recorded audio submitted to each preview decode.
use super::*;

mod concurrent;

fn at_end(reading: &Reading, covered_only: bool) -> Option<(usize, u64)> {
    reading
        .attempts
        .iter()
        .enumerate()
        .filter(|(_, a)| {
            a.ready_ms <= reading.end_ms as f64
                && !a.text.trim().is_empty()
                && (!covered_only || !a.later_voice)
        })
        .max_by(|(_, a), (_, b)| a.ready_ms.total_cmp(&b.ready_ms))
        .map(|(i, _)| (i, 1))
}

fn covered_or_late(reading: &Reading, finalize: u64) -> Option<(usize, u64)> {
    at_end(reading, true).or_else(|| {
        reading
            .attempts
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                !a.later_voice && !a.text.trim().is_empty() && a.ready_ms > reading.end_ms as f64
            })
            .map(|(i, a)| (i, (a.ready_ms - reading.end_ms as f64).ceil() as u64))
            .filter(|(_, at)| *at + 1 < finalize)
            .min_by_key(|(_, at)| *at)
    })
}

#[derive(Deserialize)]
struct Preview {
    attempt: usize,
    #[serde(flatten)]
    answer: Answer,
}

#[tokio::test(start_paused = true)]
#[ignore = "requires the measured provisional streams and the s0 holder ledger"]
async fn replay_late_interims() {
    let ledger = ledger();
    let fits = fits();
    let readings = readings();
    let concurrent = concurrent::observations();
    let path = std::env::var("LAMP_S0_PREVIEW_STREAMS").unwrap();
    let mut previews = BTreeMap::new();
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let p: Preview = serde_json::from_str(line).unwrap();
        let a = p.answer;
        let key = (a.play, a.input.clone());
        assert_eq!(a.heard, readings[&key].attempts[p.attempt].text);
        assert!(
            previews
                .insert((key, a.order, p.attempt), a.stream)
                .is_none()
        );
    }
    let mut seen = BTreeSet::new();
    let finals = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/s0-provider-replay-9658/recognized-streams.jsonl"
    ));
    for line in finals.lines() {
        let mut a: Answer = serde_json::from_str(line).unwrap();
        if a.input == "script" {
            continue;
        }
        let key = (a.play, a.input.clone());
        let reading = &readings[&key];
        let fit = &fits[&(a.play, a.order.clone())];
        let calibrated = fit["excluded"].is_null();
        let hold = fit["post_first_delta_hold_ms"].as_u64().unwrap_or(0);
        let speech = fit["fitted_speech_wait_ms"].as_u64().unwrap_or(0);
        let condition = |stream: &mut Stream| {
            for d in stream.pieces.iter_mut().skip(1) {
                d.at_ms += hold;
            }
        };
        condition(&mut a.stream);
        let case = Case {
            id: format!("s0-{}", a.play),
            ask: a.heard.clone(),
            early: a.heard.clone(),
            control: false,
        };
        let reply = ledger["replies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["play"] == a.play)
            .unwrap();
        let (mut field, _) = joined_profile(reply, false).unwrap();
        field.words_to_event = a.stream.pieces[0].at_ms;
        let corpus = Corpus {
            requests: vec![],
            streams: BTreeMap::from([(a.heard, a.stream)]),
        };
        let host_ms = reading.final_decode_ms.round() as u64;
        let mut actual;
        let (reading, clocks) = if let Some(rows) = &concurrent {
            actual = reading.clone();
            let (off, on) = concurrent::apply(rows, &mut actual, &a.order);
            (&actual, vec![("two_threads", off, on)])
        } else {
            (
                reading,
                vec![
                    ("s0", field.finalize, field.finalize),
                    ("host", host_ms, host_ms),
                ],
            )
        };
        for (clock, ordinary_finalize, finalize) in clocks {
            let stage = StageRow { finalize, ..field };
            let ordinary_stage = StageRow {
                finalize: ordinary_finalize,
                ..stage
            };
            let ordinary = run(ordinary_stage, &case, &corpus, None, 4, speech).await;
            for (arm, choice) in [
                ("at_end", at_end(reading, false)),
                ("covered_or_late", covered_or_late(reading, finalize)),
            ] {
                if concurrent.is_some() && arm == "at_end" {
                    continue;
                }
                let mut preview =
                    choice.map(|(i, _)| previews[&(key.clone(), a.order.clone(), i)].clone());
                if let Some(s) = preview.as_mut() {
                    condition(s);
                }
                let offer = choice.map(|(i, at)| EndInterim {
                    words: &reading.attempts[i].text,
                    called_question: true,
                    after_end_ms: at,
                    measured_stream: preview.as_ref(),
                });
                let on = run_with_interim(stage, &case, &corpus, None, 4, speech, offer).await;
                assert_eq!(on.tools, 0);
                let reused = on.early_chats == 1 && on.chats == 1;
                if !reused {
                    assert_eq!(on.pieces, ordinary.pieces);
                }
                assert!(
                    on.packet_ms
                        .is_none_or(|p| p >= stage.quiet + stage.finalize)
                );
                assert!(seen.insert((a.play, a.input.clone(), a.order.clone(), clock, arm)));
                println!(
                    "LATE {}",
                    json!({
                      "play":a.play,"voice":a.input,"order":a.order,"clock":clock,"arm":arm,"attempt":choice.map(|p|p.0),
                      "arrival_ms_after_end":choice.map(|p|p.1),"finalize_ms":finalize,"reused":reused,
                      "chats":on.chats,"early_chats":on.early_chats,"pieces":on.pieces,"same_pieces":on.pieces==ordinary.pieces,
                      "off_ms":ordinary.packet_ms.filter(|_|calibrated),"on_ms":on.packet_ms.filter(|_|calibrated),
                      "reference_to_endpoint_ms":reply["reference_to_endpoint_ms"],"detector_quiet_ms":stage.quiet
                    })
                );
            }
        }
    }
    assert_eq!(seen.len(), if concurrent.is_some() { 88 } else { 352 });
}
