//! Compare actual synthetic STT finals to the intended questions using the
//! corresponding generated streams. Only a successful field fit supplies timing.
use super::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(Clone, Deserialize)]
struct Reading {
    play: u64,
    voice: String,
    script: String,
    #[serde(rename = "final")]
    words: String,
    final_decode_ms: f64,
    end_ms: u64,
    attempts: Vec<Attempt>,
}

#[derive(Clone, Deserialize)]
struct Attempt {
    ready_ms: f64,
    text: String,
    later_voice: bool,
}

#[derive(Deserialize)]
struct Answer {
    play: u64,
    order: String,
    input: String,
    heard: String,
    #[serde(flatten)]
    stream: Stream,
}

fn ledger() -> Value {
    let timeline = std::env::var("LAMP_S0_TIMELINE").unwrap();
    let bytes = std::fs::read(timeline).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(&bytes)),
        "27066eb7a61a1d8366597b7bb06ad8d3c04cc0b1d9a2d63cb1e6238ca62d03cf",
        "expected the frozen holder ledger"
    );
    serde_json::from_slice(&bytes).unwrap()
}

fn fits() -> BTreeMap<(u64, String), Value> {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/s0-provider-replay-9658/phrase-clock-fit.jsonl"
    ))
    .lines()
    .map(|l| {
        let row: Value = serde_json::from_str(l).unwrap();
        (
            (
                row["play"].as_u64().unwrap(),
                row["order"].as_str().unwrap().to_owned(),
            ),
            row,
        )
    })
    .collect()
}

fn readings() -> BTreeMap<(u64, String), Reading> {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/verification/s0-provider-replay-9658/end-readiness.jsonl"
    ))
    .lines()
    .map(|l| {
        let r: Reading = serde_json::from_str(l).unwrap();
        ((r.play, r.voice.clone()), r)
    })
    .collect()
}

#[tokio::test(start_paused = true)]
#[ignore = "requires retained s0 ledger and the matched local STT-to-chat streams"]
async fn replay_recognized_questions() {
    let ledger = ledger();
    let fits = fits();
    let readings = readings();
    let expected: BTreeSet<_> = fits
        .keys()
        .flat_map(|(id, order)| {
            ["script", "Samantha", "Daniel"].map(|voice| (*id, order.clone(), voice.to_owned()))
        })
        .collect();
    assert_eq!((fits.len(), readings.len(), expected.len()), (44, 44, 132));
    let mut seen = BTreeSet::new();
    let captures =
        std::fs::read_to_string(std::env::var("LAMP_S0_RECOGNIZED_STREAMS").unwrap()).unwrap();
    for line in captures.lines() {
        let mut a: Answer = serde_json::from_str(line).unwrap();
        assert!(seen.insert((a.play, a.order.clone(), a.input.clone())));
        let fit = &fits[&(a.play, a.order.clone())];
        let calibrated = fit["excluded"].is_null();
        let reading = &readings[&(
            a.play,
            if a.input == "script" {
                "Samantha".to_owned()
            } else {
                a.input.clone()
            },
        )];
        let intended = a.input == "script";
        assert_eq!(
            a.heard,
            if intended {
                &reading.script
            } else {
                &reading.words
            }
            .as_str()
        );
        let replies: Vec<_> = ledger["replies"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["play"] == a.play)
            .collect();
        let [reply] = replies.as_slice() else {
            panic!("expected unique play")
        };
        let (mut stage, _) = joined_profile(reply, false).unwrap();
        stage.words_to_event = a.stream.pieces[0].at_ms;
        let hold = fit["post_first_delta_hold_ms"].as_u64().unwrap_or(0);
        let speech = fit["fitted_speech_wait_ms"].as_u64().unwrap_or(0);
        for delta in a.stream.pieces.iter_mut().skip(1) {
            delta.at_ms += hold;
        }
        let case = Case {
            id: format!("s0-{}", a.play),
            ask: a.heard.clone(),
            early: a.heard.clone(),
            control: false,
        };
        let corpus = Corpus {
            requests: vec![],
            streams: BTreeMap::from([(a.heard, a.stream)]),
        };
        let field = run(stage, &case, &corpus, None, 4, speech).await;
        assert_eq!(field.early_chats, 0);
        let mut host_packet = None;
        if !intended && calibrated {
            let local = StageRow {
                finalize: reading.final_decode_ms.round() as u64,
                ..stage
            };
            let host = run(local, &case, &corpus, None, 4, speech).await;
            assert_eq!(host.pieces, field.pieces);
            assert_eq!(
                (host.chats, host.tools, host.early_chats),
                (field.chats, field.tools, 0)
            );
            host_packet = host.packet_ms;
        }
        println!(
            "RECOGNIZED {}",
            json!({
                "play":a.play,"order":a.order,"input":a.input,"pieces":field.pieces,"chats":field.chats,
                "fit_exclusion":fit["excluded"],"field_stt_packet_ms":field.packet_ms.filter(|_| calibrated),
                "host_stt_packet_ms":host_packet,"first_content_ms":stage.words_to_event,
                "detector_quiet_ms":stage.quiet,"reference_to_endpoint_ms":reply["reference_to_endpoint_ms"]
            })
        );
    }
    assert_eq!(seen, expected);
}

mod late;
