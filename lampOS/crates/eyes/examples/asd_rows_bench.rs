//! What `LAMP_EYES_ASD_ROWS` (`asd::decode_rows_for_faces`) costs and
//! changes against Light-ASD's decode now (`asd::decode_for_faces`), on
//! recorded camera frames; numbers only, nothing written. Not part of the
//! product (docs/verification/eyes-decode-cost-20261211/).
//!
//! - `looks DIR...`: each look frame of a `--record on` recording
//!   (`DIR/looks.jsonl`, `DIR/frames/`) with a near face (0.10 of the
//!   picture tall, the two largest), decoded now, with `on` and with
//!   `tight`, each way's best of `REPS` (5) runs, the ways in turn; whether
//!   `on`'s region is the same bytes, and each face's crop at its look's
//!   box against now's.
//! - `crops DIR on|tight`: a 25-a-second recording as `lamp-eyes-replay
//!   --asd` reads it (`frames.bin`, `faces.jsonl`, `mfcc.f32`) through two
//!   croppers, one decoding as now and one with the switch, every crop of
//!   every second read compared.
//!
//! `cargo run --release -p lamp-eyes --example asd_rows_bench -- looks DIR...`
use lamp_eyes::{
    asd::{self, Centre, Counts, Cropper, Decoded, FaceBox, Grey, MfccRecord, Sound},
    npu::asd::MFCC,
};
use std::{
    io::{BufRead, BufReader, Read},
    sync::{Arc, Mutex},
    time::Instant,
};

fn grey(decoded: &Decoded) -> Grey<'_> {
    Grey {
        width: decoded.width,
        height: decoded.height,
        bytes: &decoded.bytes,
    }
}

/// The near faces of one look, as shares of the picture.
fn near_faces(look: &serde_json::Value) -> Vec<(u32, FaceBox)> {
    let mut near: Vec<(f64, FaceBox)> = look["faces"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|face| {
            let (x, y, w, h) = (
                face["x"].as_f64()?,
                face["y"].as_f64()?,
                face["width"].as_f64()?,
                face["height"].as_f64()?,
            );
            (h >= 0.10).then_some((
                h,
                FaceBox {
                    x1: x as f32,
                    y1: y as f32,
                    x2: (x + w) as f32,
                    y2: (y + h) as f32,
                },
            ))
        })
        .collect();
    near.sort_by(|a, b| b.0.total_cmp(&a.0));
    near.into_iter()
        .take(2)
        .enumerate()
        .map(|(id, (_, face))| (id as u32, face))
        .collect()
}

#[derive(Default)]
struct Looks {
    frames: u64,
    now_s: f64,
    on_s: f64,
    tight_s: f64,
    on_same: u64,
    by_rows: u64,
    crops: u64,
    on_crop_most: u32,
    tight_crop_most: u32,
    size: (usize, usize),
}

fn looks(dirs: &[String], reps: usize) {
    let mut all = Looks::default();
    let (mut on_cut, mut tight_cut) = (Vec::new(), Vec::new());
    for dir in dirs {
        let lines = std::fs::read_to_string(format!("{dir}/looks.jsonl")).expect("looks.jsonl");
        for line in lines.lines() {
            let look: serde_json::Value = serde_json::from_str(line).expect("a look");
            let Some(frame) = look["frame"].as_str() else {
                continue;
            };
            let faces = near_faces(&look);
            if faces.is_empty() {
                continue;
            }
            let Ok(jpeg) = std::fs::read(format!("{dir}/frames/{frame}")) else {
                continue;
            };
            // Each way's best of `reps`, the three in turn.
            let mut ways = [f64::MAX; 3];
            for round in 0..reps {
                for k in 0..3 {
                    let way = (k + round) % 3;
                    let began = Instant::now();
                    match way {
                        0 => {
                            std::hint::black_box(asd::decode_for_faces(&jpeg, &faces));
                        }
                        1 => {
                            std::hint::black_box(asd::decode_rows_for_faces(
                                &jpeg,
                                &faces,
                                false,
                                &mut on_cut,
                            ));
                        }
                        _ => {
                            std::hint::black_box(asd::decode_rows_for_faces(
                                &jpeg,
                                &faces,
                                true,
                                &mut tight_cut,
                            ));
                        }
                    }
                    ways[way] = ways[way].min(began.elapsed().as_secs_f64());
                }
            }
            let now = asd::decode_for_faces(&jpeg, &faces).expect("decoded now");
            let (on, why) = asd::decode_rows_for_faces(&jpeg, &faces, false, &mut on_cut);
            let on = on.expect("decoded with on");
            let (tight, _) = asd::decode_rows_for_faces(&jpeg, &faces, true, &mut tight_cut);
            let tight = tight.expect("decoded with tight");
            all.frames += 1;
            all.now_s += ways[0];
            all.on_s += ways[1];
            all.tight_s += ways[2];
            all.by_rows += u64::from(why.is_none());
            all.on_same += u64::from(
                (on.origin, on.width, on.height, &on.bytes)
                    == (now.origin, now.width, now.height, &now.bytes),
            );
            all.size = now.frame;
            let (fw, fh) = (now.frame.0 as f32, now.frame.1 as f32);
            for (_, face) in &faces {
                let (x1, y1, x2, y2) = (face.x1 * fw, face.y1 * fh, face.x2 * fw, face.y2 * fh);
                let c = Centre {
                    s: f64::from((y2 - y1).max(x2 - x1)) / 2.0,
                    y: f64::from(y1 + y2) / 2.0,
                    x: f64::from(x1 + x2) / 2.0,
                };
                let crop = |d: &Decoded| asd::crop(&grey(d), d.origin, d.frame, c);
                let Some(reference) = crop(&now) else {
                    continue;
                };
                all.crops += 1;
                let most = |other: Option<Vec<u8>>| {
                    other.map_or(u32::MAX, |other| {
                        reference
                            .iter()
                            .zip(&other)
                            .map(|(a, b)| u32::from(a.abs_diff(*b)))
                            .max()
                            .unwrap_or(0)
                    })
                };
                all.on_crop_most = all.on_crop_most.max(most(crop(&on)));
                all.tight_crop_most = all.tight_crop_most.max(most(crop(&tight)));
            }
        }
    }
    let ms = |s: f64| s / all.frames.max(1) as f64 * 1000.0;
    println!(
        "{} look frames {}x{} with a near face: now {:.3} ms, on {:.3} ms ({:.1}% less), tight {:.3} ms ({:.1}% less); on: {} by their rows, {} regions the same bytes; {} crops at the look's box, largest difference on {}, tight {}",
        all.frames,
        all.size.0,
        all.size.1,
        ms(all.now_s),
        ms(all.on_s),
        (1.0 - all.on_s / all.now_s) * 100.0,
        ms(all.tight_s),
        (1.0 - all.tight_s / all.now_s) * 100.0,
        all.by_rows,
        all.on_same,
        all.crops,
        all.on_crop_most,
        all.tight_crop_most,
    );
}

/// The recording's sound: its start and its frames.
fn read_mfcc(dir: &str) -> (u64, Vec<[f32; MFCC]>) {
    let bytes = std::fs::read(format!("{dir}/mfcc.f32")).expect("mfcc.f32");
    let start = u64::from_le_bytes(bytes[..8].try_into().expect("8 bytes"));
    let frames = bytes[8..]
        .chunks_exact(4 * MFCC)
        .map(|frame| {
            let mut values = [0f32; MFCC];
            for (value, four) in values.iter_mut().zip(frame.chunks_exact(4)) {
                *value = f32::from_le_bytes(four.try_into().expect("4 bytes"));
            }
            values
        })
        .collect();
    (start, frames)
}

fn crops(dir: &str, tight: bool) {
    let (start, mfcc) = read_mfcc(dir);
    let mut frames =
        BufReader::new(std::fs::File::open(format!("{dir}/frames.bin")).expect("frames.bin"));
    let mut faces =
        BufReader::new(std::fs::File::open(format!("{dir}/faces.jsonl")).expect("faces.jsonl"))
            .lines();
    let counts = || Arc::new(Mutex::new(Counts::default()));
    let (mut now_cropper, mut rows_cropper) = (Cropper::new(counts()), Cropper::new(counts()));
    let mut sound = Sound::default();
    let (mut fed, mut last) = (0usize, 0u64);
    let mut cut = Vec::new();
    let (mut seconds, mut all, mut differ, mut pixels, mut most, mut sum) =
        (0u64, 0u64, 0u64, 0u64, 0u32, 0u64);
    loop {
        let mut head = [0u8; 12];
        if frames.read_exact(&mut head).is_err() {
            break;
        }
        let at = u64::from_le_bytes(head[..8].try_into().expect("8 bytes"));
        let length = u32::from_le_bytes(head[8..].try_into().expect("4 bytes")) as usize;
        let mut jpeg = vec![0u8; length];
        frames.read_exact(&mut jpeg).expect("a frame");
        let line = faces.next().expect("a faces line").expect("read");
        let line: serde_json::Value = serde_json::from_str(&line).expect("json");
        assert_eq!(
            line["at_us"].as_u64(),
            Some(at),
            "faces.jsonl against frames.bin"
        );
        if at.saturating_sub(last) > asd::RING_US {
            now_cropper.line_over();
            rows_cropper.line_over();
        }
        last = at;
        while fed < mfcc.len() && start + fed as u64 * asd::MFCC_FRAME_US <= at {
            let end = (fed + 10).min(mfcc.len());
            sound.push(&MfccRecord {
                at_us: start + fed as u64 * asd::MFCC_FRAME_US,
                line: 0,
                frames: mfcc[fed..end].to_vec(),
            });
            fed = end;
        }
        let near: Vec<(u32, FaceBox)> = line["faces"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|face| {
                let v: Vec<f64> = face.as_array()?.iter().filter_map(|n| n.as_f64()).collect();
                (v.len() == 5).then(|| {
                    (
                        v[0] as u32,
                        FaceBox {
                            x1: v[1] as f32,
                            y1: v[2] as f32,
                            x2: v[3] as f32,
                            y2: v[4] as f32,
                        },
                    )
                })
            })
            .collect();
        if near.is_empty() {
            continue;
        }
        let (fw, fh) = asd::jpeg_size(&jpeg).expect("a size");
        let shares: Vec<(u32, FaceBox)> = near
            .iter()
            .map(|(id, b)| {
                (
                    *id,
                    FaceBox {
                        x1: b.x1 / fw as f32,
                        y1: b.y1 / fh as f32,
                        x2: b.x2 / fw as f32,
                        y2: b.y2 / fh as f32,
                    },
                )
            })
            .collect();
        let look = line["look"].as_u64() != Some(0);
        let now = asd::decode_for_faces(&jpeg, &shares).expect("decoded now");
        let (rows, _) = asd::decode_rows_for_faces(&jpeg, &shares, tight, &mut cut);
        let rows = rows.expect("decoded by rows");
        let pixels_near = asd::to_pixels(&shares, fw, fh);
        let a = now_cropper.frame(
            at,
            &grey(&now),
            now.origin,
            now.frame,
            &pixels_near,
            look,
            at,
            &sound,
        );
        let b = rows_cropper.frame(
            at,
            &grey(&rows),
            rows.origin,
            rows.frame,
            &pixels_near,
            look,
            at,
            &sound,
        );
        assert_eq!(a.len(), b.len(), "the same seconds read");
        for (x, y) in a.iter().zip(&b) {
            assert_eq!((x.id, x.end_us), (y.id, y.end_us));
            seconds += 1;
            for (p, q) in x.crops.chunks(112 * 112).zip(y.crops.chunks(112 * 112)) {
                all += 1;
                let mut changed = false;
                for (u, v) in p.iter().zip(q) {
                    let d = u32::from(u.abs_diff(*v));
                    changed |= d > 0;
                    pixels += u64::from(d > 0);
                    most = most.max(d);
                    sum += u64::from(d);
                }
                differ += u64::from(changed);
            }
        }
    }
    println!(
        "{}: {seconds} seconds read, {all} crops: {differ} differ ({pixels} pixels), largest difference {most}, mean {:.6}",
        if tight { "tight" } else { "on" },
        sum as f64 / (all.max(1) * 112 * 112) as f64
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let reps = std::env::var("REPS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(5);
    match args.first().map(String::as_str) {
        Some("looks") if args.len() > 1 => looks(&args[1..], reps),
        Some("crops") if args.len() == 3 => crops(&args[1], args[2] == "tight"),
        _ => eprintln!("asd_rows_bench looks DIR... | crops DIR on|tight"),
    }
}
