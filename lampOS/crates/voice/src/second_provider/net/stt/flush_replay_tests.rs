//! File-only #9658 duplex replay. The service returns deterministic tokens so
//! a resumed sound is observable even though this fixture has no ASR model.
use super::*;
use std::{fs, path::PathBuf};
use tokio_tungstenite::{WebSocketStream, tungstenite::protocol::Role};

#[derive(Deserialize)]
struct Clip {
    clip: String,
    pcm: PathBuf,
    turns: Vec<Turn>,
}

#[derive(Deserialize)]
struct Turn {
    start_ms: i64,
    end_ms: i64,
    long_wait_flush_ms: Option<i64>,
}

fn result(words: &str, sent: usize, finalized: bool) -> Message {
    Message::text(
        serde_json::json!({
            "type":"Results", "is_final":finalized, "speech_final":finalized,
            "from_finalize":finalized, "start":0.0, "duration":sent as f64 / 16000.0,
            "channel":{"alternatives":[{"transcript":words}]}
        })
        .to_string(),
    )
}

async fn arm(pcm: &[u8], opportunity: Option<usize>, on: bool) -> (String, u128, usize, bool) {
    let (near, far) = tokio::io::duplex(1 << 18);
    let server = tokio::spawn(async move {
        let mut socket = WebSocketStream::from_raw_socket(far, Role::Server, None).await;
        let mut received = Vec::new();
        let mut calls = 0;
        let mut resumed = false;
        let mut emitted = 0;
        while let Some(Ok(message)) = socket.next().await {
            match message {
                Message::Binary(bytes) => {
                    let block = received.len() / 320;
                    received.extend_from_slice(&bytes);
                    if block == 0 {
                        socket.send(result("one", 160, false)).await.unwrap();
                    }
                    if !resumed
                        && opportunity.is_some_and(|at| block > at)
                        && level(&bytes) > SOUND_FLOOR_RMS
                    {
                        resumed = true;
                        let preview = if emitted == 0 { "one two" } else { "two" };
                        socket
                            .send(result(preview, received.len() / 2, false))
                            .await
                            .unwrap();
                    }
                }
                Message::Text(text) if text.contains("Finalize") => {
                    calls += 1;
                    let available = 1 + usize::from(resumed);
                    let words = ["one", "two"][emitted..available].join(" ");
                    emitted = available;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    socket
                        .send(result(&words, received.len() / 2, true))
                        .await
                        .unwrap();
                }
                Message::Text(text) if text.contains("CloseStream") => break,
                _ => {}
            }
        }
        (received, calls)
    });
    let mut stream =
        SttStream::start(WebSocketStream::from_raw_socket(near, Role::Client, None).await);
    let mut early = stream.take_early().unwrap();
    for (block, bytes) in pcm.chunks_exact(320).enumerate() {
        let samples: Vec<i16> = bytes
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        stream.send(&samples).unwrap();
        if on && Some(block) == opportunity {
            stream.pause_for(true).unwrap();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        early.try_recv().is_err(),
        "fixture offered words before ordinary End"
    );
    let end = Instant::now();
    let (words, trace) = stream.finish_told(true).await.unwrap();
    let wait = end.elapsed().as_millis();
    let (received, calls) = server.await.unwrap();
    assert_eq!(
        received.as_slice(),
        pcm,
        "the service must receive every frame"
    );
    (
        words,
        wait,
        calls,
        trace.unwrap().contains("words from=flush"),
    )
}

#[tokio::test(start_paused = true)]
#[ignore = "requires the local frozen replay manifest and 16 kHz room PCM"]
async fn long_wait_frozen_duplex_pairs() {
    let manifest = fs::read_to_string(std::env::var("LAMP_FLUSH_REPLAY").unwrap()).unwrap();
    let out = std::env::var("LAMP_FLUSH_RESULTS").unwrap();
    let mut rows = Vec::new();
    for line in manifest.lines() {
        let clip: Clip = serde_json::from_str(line).unwrap();
        let pcm = fs::read(&clip.pcm).unwrap();
        for (index, turn) in clip.turns.iter().enumerate() {
            // turn_end_replay numbers time from the end of its 600 ms lead-in.
            let frame = |ms| usize::try_from((ms + 600) / 10).unwrap();
            let first = frame(turn.start_ms);
            let last = frame(turn.end_ms);
            let samples = &pcm[first * 320..(last + 1) * 320];
            let pause = turn.long_wait_flush_ms.map(|ms| frame(ms) - first);
            let (stock, off_ms, off_calls, _) = arm(samples, pause, false).await;
            let (trial, on_ms, on_calls, reused) = arm(samples, pause, true).await;
            assert_eq!(stock, trial, "{} turn {index}", clip.clip);
            rows.push(
                serde_json::json!({
                    "clip":clip.clip, "turn":index, "flush_ms":turn.long_wait_flush_ms,
                    "end_ms":turn.end_ms, "off_ms":off_ms, "on_ms":on_ms, "off_calls":off_calls,
                    "on_calls":on_calls, "reused":reused, "continuation":stock=="one two",
                })
                .to_string(),
            );
        }
    }
    fs::write(out, rows.join("\n") + "\n").unwrap();
}
