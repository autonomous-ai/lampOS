//! Offline: the words rule's own `Steps` and `decide` over kept scores and
//! kept reads (`LAMP_NAME_WORDS`, #9697), to put the product's verdicts
//! beside the bench's. It opens no device and no connection.
//!
//! ```text
//! cargo run --release -p lamp-voice --example name_rule_replay -- CASES.tsv [BARS]
//! ```
//!
//! A line of `CASES.tsv` a hearing's window, tab-separated:
//! `ID  FROM_S  TO_S  STEPS  LINE  SEGMENT`. `STEPS` is `T_S:SCORE` joined by
//! commas, in the order lamp-name gave them (`-` for none). `LINE` and
//! `SEGMENT` are a read as the probe's row holds it,
//! `CLASS,WORDS,GREETING_FIRST,NAME_IN_FIRST_3,SK1,SK2`, or `-` for none. No
//! read holds a word.
//!
//! A line out for each: `ID  SCORE  SEGMENT_AT_S  VERDICT  SEGMENT_READ`,
//! where `VERDICT` is the path, `closed_ok_lamp` for a sure call its line's
//! words then close, or the refusal; `SEGMENT_READ` whether the product
//! would have asked for the second read (`asked`, `sure`, `under`).
#![allow(clippy::print_stdout, clippy::print_stderr)]

use lamp_voice::second_provider::name_rule::{
    Bars, Class, Opening, Path, Refused, SEGMENT_AFTER_US, Steps, decide, reads_the_segment,
};
use std::process::ExitCode;

fn read(text: &str) -> Result<Option<Opening>, String> {
    if text == "-" {
        return Ok(None);
    }
    let parts: Vec<&str> = text.split(',').collect();
    let [class, words, greeting, name, first, second] = parts[..] else {
        return Err(format!("not a read: {text}"));
    };
    let class = match class {
        "GreetingLamp" => Class::GreetingLamp,
        "GreetingLamOrLamb" => Class::GreetingLamOrLamb,
        "OkLamp" => Class::OkLamp,
        "GreetingAnotherName" => Class::GreetingAnotherName,
        "Other" => Class::Other,
        "NoWords" => Class::NoWords,
        _ => return Err(format!("not a class: {class}")),
    };
    let words = words.parse().map_err(|_| format!("not a count: {words}"))?;
    Ok(Some(Opening::of(
        class,
        words,
        greeting == "1",
        name == "1",
        first,
        second,
    )))
}

fn micros(seconds: &str) -> Result<u64, String> {
    seconds
        .parse::<f64>()
        .map(|seconds| (seconds * 1e6).round() as u64)
        .map_err(|_| format!("not a time: {seconds}"))
}

fn case(line: &str, bars: &Bars) -> Result<String, String> {
    let parts: Vec<&str> = line.split('\t').collect();
    let [id, from, to, scores, line_read, segment_read] = parts[..] else {
        return Err(format!("not a case: {line}"));
    };
    let (from, to) = (micros(from)?, micros(to)?);
    let mut steps = Steps::default();
    // What the voice knows when the segment's sound is whole: asked for then
    // unless the hearing is already sure.
    let mut asked: Option<bool> = None;
    let mut began: Option<u64> = None;
    for step in scores.split(',').filter(|step| *step != "-") {
        let (at, score) = step.split_once(':').ok_or(format!("not a step: {step}"))?;
        let at = micros(at)?;
        if let Some(segment) = began
            && asked.is_none()
            && at >= segment + SEGMENT_AFTER_US
        {
            asked = steps
                .best(from, to)
                .map(|best| reads_the_segment(best, bars));
        }
        let score: f32 = score.parse().map_err(|_| format!("not a score: {score}"))?;
        if let Some(segment) = steps.push(at, score, bars)
            && began.is_none()
            && (from..=to).contains(&segment)
        {
            began = Some(segment);
        }
    }
    let score = steps.best(from, to).unwrap_or(0.0);
    let segment_at = steps.segment(from, to);
    if segment_at.is_some() && asked.is_none() {
        asked = Some(reads_the_segment(score, bars));
    }
    let line_read = read(line_read)?;
    let segment_read = read(segment_read)?.filter(|_| asked == Some(true));
    // Sure opens at once and waits for no read; the line's own words then
    // close it when they open with "OK Lamp".
    let verdict = if bars.sure.is_some_and(|sure| score >= sure) {
        if line_read.is_some_and(|read| read.class == Class::OkLamp) {
            "closed_ok_lamp"
        } else {
            Path::Sure.as_str()
        }
    } else {
        match decide(score, line_read.as_ref(), segment_read.as_ref(), bars) {
            Ok(path) => path.as_str(),
            Err(Refused::OkLamp) => "ok_lamp",
            Err(Refused::NoPath) => "no_path",
            Err(Refused::NoLine) => "no_line",
            Err(Refused::SureAnotherName) => "sure_another_name",
        }
    };
    Ok(format!(
        "{id}\t{score:.4}\t{}\t{verdict}\t{}",
        segment_at.map_or("-".to_owned(), |at| format!("{:.2}", at as f64 / 1e6)),
        match (segment_at, asked) {
            (Some(_), Some(true)) => "asked",
            (Some(_), _) => "sure",
            (None, _) => "under",
        }
    ))
}

fn main() -> ExitCode {
    let mut given = std::env::args().skip(1);
    let Some(cases) = given.next() else {
        eprintln!("usage: name_rule_replay CASES.tsv [BARS]");
        return ExitCode::from(2);
    };
    let bars = match Bars::from(given.next().as_deref()) {
        Ok(bars) => bars,
        Err(why) => {
            eprintln!("name_rule_replay: {why}");
            return ExitCode::from(2);
        }
    };
    let text = match std::fs::read_to_string(&cases) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("name_rule_replay: {cases}: {error}");
            return ExitCode::from(1);
        }
    };
    for line in text.lines().filter(|line| !line.is_empty()) {
        match case(line, &bars) {
            Ok(told) => println!("{told}"),
            Err(why) => {
                eprintln!("name_rule_replay: {why}");
                return ExitCode::from(1);
            }
        }
    }
    ExitCode::SUCCESS
}
