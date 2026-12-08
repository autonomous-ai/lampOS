//! Metadata-only replay of the production rule and optional Sure veto.
//! stdin: id<TAB>score<TAB>line fields<TAB>segment fields (no transcript).
//! Each opening: class,word_count,greeting,name_in_first3,sk1,sk2,edits.
#![allow(dead_code)]
#[path = "../../../crates/voice/src/second_provider/name_rule.rs"]
mod name_rule;
use name_rule::{Bars, Class, Opening, decide, veto_sure_for_another_name};
use std::io::{self, BufRead};

fn opening(value: &str) -> Opening {
    let fields: Vec<_> = value.split(',').collect();
    assert_eq!(fields.len(), 7);
    let class = match fields[0] {
        "GreetingLamp" => Class::GreetingLamp,
        "GreetingLamOrLamb" => Class::GreetingLamOrLamb,
        "OkLamp" => Class::OkLamp,
        "GreetingAnotherName" => Class::GreetingAnotherName,
        "Other" => Class::Other,
        "NoWords" => Class::NoWords,
        _ => panic!("invalid class"),
    };
    Opening::of(
        class,
        fields[1].parse().unwrap(),
        fields[2] == "1",
        fields[3] == "1",
        fields[4],
        fields[5],
    )
    .edits(fields[6].parse().ok())
}

fn main() {
    let bench = std::env::args().any(|arg| arg == "--bench");
    let rows: Vec<_> = io::stdin()
        .lock()
        .lines()
        .map(|row| {
            let row = row.unwrap();
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(fields.len(), 4);
            (
                fields[0].to_owned(),
                fields[1].parse::<f32>().unwrap(),
                opening(fields[2]),
                opening(fields[3]),
            )
        })
        .collect();
    for (id, score, line, segment) in &rows {
        let baseline = decide(*score, Some(line), Some(segment), &Bars::DEFAULT);
        for enabled in [false, true] {
            let result = veto_sure_for_another_name(baseline, Some(line), enabled);
            let result = match result {
                Ok(path) => path.as_str().to_owned(),
                Err(why) => format!("no:{}", why.as_str()),
            };
            println!("{id}\t{}\t{result}", if enabled { "on" } else { "off" });
        }
    }
    if bench {
        use std::{hint::black_box, time::Instant};
        // Paired batches; includes the baseline decision in both arms, excludes
        // parsing, locks, journal I/O and dispatch. Not a device latency test.
        let mut timings = [Vec::new(), Vec::new()];
        for batch in 0..201 {
            for enabled in if batch % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            } {
                let start = Instant::now();
                for _ in 0..100 {
                    for (_, score, line, segment) in &rows {
                        let result = decide(
                            black_box(*score),
                            black_box(Some(line)),
                            black_box(Some(segment)),
                            black_box(&Bars::DEFAULT),
                        );
                        let _ = black_box(veto_sure_for_another_name(
                            result,
                            Some(line),
                            black_box(enabled),
                        ));
                    }
                }
                timings[usize::from(enabled)]
                    .push(start.elapsed().as_nanos() as f64 / (100 * rows.len()) as f64);
            }
        }
        for (enabled, mut samples) in timings.into_iter().enumerate() {
            let first = samples.remove(0);
            samples.sort_by(f64::total_cmp);
            eprintln!(
                "enabled={enabled} ns/eval first_batch={first:.2} p50_batch={:.2} p99_batch={:.2} max_batch={:.2}",
                samples[100], samples[197], samples[199]
            );
        }
    }
}
