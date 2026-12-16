//! What the eyes would have said each second about whether anyone is at the
//! lamp, from a recording's looks (`lamp-eyes --record on`'s `looks.jsonl`,
//! or a replay's): `room/presence` from [`pai_eyes::away::Away`] and
//! `room/activity` from [`pai_eyes::activity::Judge`], the eyes' own code,
//! fed each look's faces as `bus_out` feeds them. A measuring tool for the
//! presence goal; nothing deploys it.
//!
//! ```text
//! cargo run --release -p pai-eyes --example presence_signals -- LOOKS.jsonl > signals.jsonl
//! ```
//!
//! One line per whole second from the first look: `at_us`, the second's end
//! on the recording's clock, `presence` (`someone`, or null while the eyes
//! would say nothing), `someone_now`, `activity` (the state, or null) and `stood_up`
//! (whether `room/stood_up` was said in that second). The voice's
//! answered turns are not in a recording, so presence here is by face only.
//! Marks are not recorded, so every face is given a level head: the
//! activity's away and at-desk states do not read the pitch.
use std::io::{BufRead, BufReader, Write};

use pai_eyes::{activity, away::Away, faces::Face};
use serde::Deserialize;

#[derive(Deserialize)]
struct Line {
    at_us: u64,
    picture: [usize; 2],
    faces: Vec<FaceBox>,
}

#[derive(Deserialize)]
struct FaceBox {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    score: f32,
}

fn face(b: &FaceBox, picture: [usize; 2]) -> Face {
    let (w, h) = (picture[0] as f32, picture[1] as f32);
    let (x, y, width, height) = (b.x * w, b.y * h, b.width * w, b.height * h);
    let (left, right) = (x + width * 0.3, x + width * 0.7);
    Face {
        score: b.score,
        x,
        y,
        width,
        height,
        marks: [
            (left, y + height * 0.35),
            (right, y + height * 0.35),
            (x + width * 0.5, y + height * 0.55),
            (left, y + height * 0.75),
            (right, y + height * 0.75),
        ],
    }
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: presence_signals LOOKS.jsonl");
    let file = std::fs::File::open(&path).expect("looks file");
    let mut away = Away::default();
    let mut judge = activity::Judge::default();
    let out = std::io::stdout();
    let mut out = out.lock();
    let mut next: Option<u64> = None;
    // `room/stood_up` said since the last second's end (polled at each look
    // and each second's end, as `bus_out` polls it each turn of the loop).
    let mut stood = false;
    let emit = |away: &Away,
                judge: &mut activity::Judge,
                at: u64,
                stood: &mut bool,
                out: &mut dyn Write| {
        *stood |= judge.stood_up(at).is_some();
        let said = away.now(at);
        let presence = said.map(|p| p.someone);
        let someone_now = said.and_then(|p| p.someone_now);
        let activity = judge.now(at).map(|a| a.state);
        let _ = writeln!(
            out,
            "{}",
            serde_json::json!({"at_us": at, "presence": presence, "someone_now": someone_now, "activity": activity, "stood_up": *stood})
        );
        *stood = false;
    };
    for line in BufReader::new(file).lines() {
        let line = line.expect("read");
        if line.trim().is_empty() {
            continue;
        }
        let look: Line = serde_json::from_str(&line).expect("a look line");
        let boundary = *next.get_or_insert(look.at_us + 1_000_000);
        let mut at = boundary;
        while look.at_us >= at {
            emit(&away, &mut judge, at, &mut stood, &mut out);
            at += 1_000_000;
        }
        next = Some(at);
        let found: Vec<Face> = look.faces.iter().map(|b| face(b, look.picture)).collect();
        // As `bus_out::saw`: the faces with some width in the picture that
        // count (sure, or near by the detector's own height), their height
        // clamped to the picture.
        let tallest = look
            .faces
            .iter()
            .filter(|b| b.x.max(0.0) < (b.x + b.width).min(1.0))
            .filter(|b| pai_eyes::away::face_counts(b.score, b.height))
            .map(|b| (b.y + b.height).min(1.0) - b.y.max(0.0))
            .filter(|tall| *tall > 0.0)
            .max_by(f32::total_cmp);
        away.looked(look.at_us, tallest);
        judge.looked(
            look.at_us,
            &activity::Look::all(&found, (look.picture[0], look.picture[1])),
        );
        stood |= judge.stood_up(look.at_us).is_some();
    }
    if let Some(at) = next {
        emit(&away, &mut judge, at, &mut stood, &mut out);
    }
}
