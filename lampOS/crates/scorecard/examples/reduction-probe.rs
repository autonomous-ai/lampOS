//! Local parser workload; no journal access or claim about lamp responsiveness.
use lamp_scorecard::journal::{Reducer, Window};
use std::time::{Duration, Instant};

fn main() {
    let enabled = std::env::args().any(|arg| arg == "--implicit");
    let mut trials = Vec::new();
    for _ in 0..3 {
        let began = Instant::now();
        let mut reducer = Reducer::with_implicit(
            Window {
                start_us: 1_795_910_400_000_000,
                end_us: 1_795_996_800_000_000,
            },
            enabled,
        )
        .unwrap();
        let initialized_us = began.elapsed().as_micros();
        let mut bytes = 0;
        let mut read_chunk = Vec::with_capacity(8192);
        let mut worst_chunk = Duration::ZERO;
        for index in 0..100_000 {
            let line = format!(
                "{{\"MESSAGE\":\"lamp-voice second: request 8: its answer is played: begun within 20 s of the end of the lamp's last words (LAMP_SIMPLE_CALL)\",\"_SYSTEMD_UNIT\":\"lamp-voice.service\",\"__REALTIME_TIMESTAMP\":\"1795910400000000\",\"__CURSOR\":\"synthetic-{index:08}\"}}\n"
            );
            bytes += line.len();
            for piece in line.as_bytes().chunks(8192 - read_chunk.len()) {
                read_chunk.extend_from_slice(piece);
                if read_chunk.len() == 8192 {
                    let chunk_at = Instant::now();
                    reducer.feed(&read_chunk).unwrap();
                    worst_chunk = worst_chunk.max(chunk_at.elapsed());
                    read_chunk.clear();
                }
            }
        }
        reducer.feed(&read_chunk).unwrap();
        let result = reducer.finish().unwrap();
        trials.push(serde_json::json!({"bytes":bytes,"initUs":initialized_us,
            "elapsedUs":began.elapsed().as_micros(),"maxChunkUs":worst_chunk.as_micros(),
            "implicit":result.implicit}));
    }
    println!(
        "{}",
        serde_json::json!({"schema":"lamp-scorecard-parser-probe/1","implicit":enabled,"trials":trials,"deviceRow":false})
    );
}
