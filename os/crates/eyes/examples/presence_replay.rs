//! What the eyes would have said on `room/presence` over a lamp run, from
//! that run's bus recording (`pai-bus record`): each look's faces off
//! `humans/faces/tracked` and each body run off `humans/bodies/tracked`,
//! fed to the eyes' own [`pai_eyes::away::Away`] as `bus_out` feeds them,
//! the loop turning each 100 ms. A measuring tool for the presence goal
//! (`lamp-vision-evals` `data/presence-body-20261216`; its outputs behind
//! #11135's figures are in that PR's pre-release asset `lampos-rows-11135`);
//! nothing deploys it.
//!
//! ```text
//! cargo run --release -p pai-eyes --example presence_replay -- REC_DIR [--faces-only] > replay.jsonl
//! ```
//!
//! One line each time the eyes would have said `room/presence` (once a
//! second, and at once on a change): `at_us` (the recording's monotonic
//! clock), `at_unix_ms` (the same moment on the wall clock, from the
//! recording's own pairs of both), `someone`, `someone_now` and `nobody_s`.
//! The voice's turns are not in a recording, so presence here is by face
//! and body only. The picture's light comes from `eyes/light` when the
//! recording holds it (a run on a dark picture is no look at the room,
//! `Away::lit`); without it the pictures count as lit. The faces are the published ones, clamped to the picture:
//! a face cut by the picture's edge is judged near by its cut height here,
//! by its own on the lamp. A body counts as the eyes count it (a sure one,
//! [`pai_eyes::bodies::sure`], while someone is there,
//! [`pai_eyes::away::Away::body_run`], which also ends a pause once
//! runs find nobody); a frame the recorded lamp's own gate
//! left unrun can't be replayed.
use std::io::{BufRead, BufReader, Write};

use base64::Engine;
use pai_eyes::{away, bodies};
use pai_msgs::Bodies;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Line {
    header: Option<Header>,
    payload_b64: Option<String>,
}

#[derive(Deserialize)]
struct Header {
    at_us: u64,
    at_unix_ms: u64,
}

enum Event {
    /// A look, with its tallest face that counts.
    Look(Option<f32>),
    /// A body run, sure or not.
    Body(bool),
    /// The picture's mean luma, from `eyes/light`.
    Light(f32),
}

/// Each message of a recorded topic's file: its monotonic and wall-clock
/// times and its payload's bytes.
fn messages(path: &std::path::Path) -> Vec<(u64, u64, Vec<u8>)> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<Line>(&line).ok())
        .filter_map(|line| {
            let (header, payload) = (line.header?, line.payload_b64?);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(payload)
                .ok()?;
            Some((header.at_us, header.at_unix_ms, bytes))
        })
        .collect()
}

/// A look's tallest face that counts (`bus_out::saw`), from its published
/// boxes.
fn tallest(faces: &Value) -> Option<f32> {
    faces
        .get("faces")?
        .as_array()?
        .iter()
        .filter_map(|face| {
            let number = |key: &str| face.get(key).and_then(Value::as_f64).map(|v| v as f32);
            let (top, bottom) = (number("ymin")?, number("ymax")?);
            let tall = bottom.min(1.0) - top.max(0.0);
            (tall > 0.0 && away::face_counts(number("confidence").unwrap_or(0.0), tall))
                .then_some(tall)
        })
        .max_by(f32::total_cmp)
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let folder = std::path::PathBuf::from(
        arguments
            .next()
            .expect("usage: presence_replay REC_DIR [--faces-only]"),
    );
    let faces_only = arguments.any(|argument| argument == "--faces-only");
    let mut events: Vec<(u64, u64, Event)> = messages(&folder.join("humans_faces_tracked.jsonl"))
        .into_iter()
        .filter_map(|(at, unix, bytes)| {
            let faces: Value = serde_json::from_slice(&bytes).ok()?;
            Some((at, unix, Event::Look(tallest(&faces))))
        })
        .collect();
    if !faces_only {
        events.extend(
            messages(&folder.join("humans_bodies_tracked.jsonl"))
                .into_iter()
                .filter_map(|(at, unix, bytes)| {
                    let said: Bodies = serde_json::from_slice(&bytes).ok()?;
                    Some((at, unix, Event::Body(said.bodies.iter().any(bodies::sure))))
                }),
        );
    }
    events.extend(
        messages(&folder.join("eyes_light.jsonl"))
            .into_iter()
            .filter_map(|(at, unix, bytes)| {
                // `eyes/light`'s `luma` (pai_msgs::EyesLight on main; this
                // kit build's msgs lack the type).
                let light: Value = serde_json::from_slice(&bytes).ok()?;
                Some((at, unix, Event::Light(light.get("luma")?.as_f64()? as f32)))
            }),
    );
    events.sort_by_key(|(at, _, _)| *at);
    let (Some(first), Some(last)) = (events.first(), events.last()) else {
        eprintln!("presence_replay: no looks in {}", folder.display());
        std::process::exit(1);
    };
    let (first, last) = (first.0, last.0);
    // The wall clock less the monotonic one, in µs: the median of the
    // recording's own pairs.
    let mut offsets: Vec<i128> = events
        .iter()
        .map(|(at, unix, _)| i128::from(*unix) * 1_000 - i128::from(*at))
        .collect();
    offsets.sort_unstable();
    let offset = offsets[offsets.len() / 2];
    let mut judge = away::Away::default();
    let out = std::io::stdout();
    let mut out = out.lock();
    let mut next = 0;
    let mut tick = first;
    // The loop turns each 100 ms, past the last message until the eyes
    // would stop saying anything.
    while tick <= last + away::BLIND_AFTER_US + 1_000_000 {
        while let Some((at, _, event)) = events.get(next).filter(|(at, _, _)| *at <= tick) {
            match event {
                Event::Look(face) => judge.looked(*at, *face),
                Event::Body(sure) => judge.body_run(*at, *sure),
                Event::Light(luma) => judge.lit(*luma),
            }
            next += 1;
        }
        if let Some(now) = judge.say(tick) {
            let at_unix_ms = (i128::from(tick) + offset) / 1_000;
            let _ = writeln!(
                out,
                "{}",
                serde_json::json!({
                    "at_us": tick,
                    "at_unix_ms": at_unix_ms as i64,
                    "someone": now.someone,
                    "someone_now": now.someone_now,
                    "nobody_s": now.nobody_s,
                })
            );
        }
        tick += 100_000;
    }
}
