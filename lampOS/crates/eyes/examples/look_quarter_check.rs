//! The look's decode at a DCT scale with the face's own pixels decoded where
//! read (`look_decode`, #8964) against the whole-frame decode before it, on
//! recorded frames: `look_quarter_check YUNET MESH SFACE EVERY DIR...`, each
//! DIR a `--record on` recording (its `looks.jsonl` and `frames/`). Numbers
//! only: nothing is written or shown.
//!
//! For each look frame with a near face (every EVERY-th for the models):
//! - the decode's time, best of 3, the two ways in turn: zune-jpeg's whole
//!   frame and its shrink (`Picture::from_jpeg_full`, the look before)
//!   against `look_decode::picture` plus the region the mesh and the print
//!   read (`LookPixels`);
//! - the detector (YuNet on the CPU, standing in for the NPU's) on both
//!   pictures: near faces found, the largest's IoU, its five marks' shift;
//! - the mesh (Face Mesh V2 on the CPU) on the largest face: its mouth
//!   openness from the crop as before, from the region at the same face (the
//!   pixels' part alone), and from the region at the face found in the new
//!   picture (all of the change);
//! - the print (SFace on the CPU, aligned at the frame's size, as the known
//!   hold aligns it): its likeness between before and the region, at the
//!   same marks and at the new picture's.
use lamp_eyes::{
    faces::{Detector, Face},
    look_decode::{self, LookPixels},
    mesh::{self, Mesh},
    picture::Picture,
    who::{self, Recogniser},
};
use serde_json::Value;
use std::{io::BufRead, path::Path, time::Instant};

fn best<T>(mut run: impl FnMut() -> T) -> (f64, T) {
    let mut fastest = f64::MAX;
    let mut kept = None;
    for _ in 0..3 {
        let began = Instant::now();
        let out = run();
        fastest = fastest.min(began.elapsed().as_secs_f64() * 1e3);
        kept = Some(out);
    }
    (fastest, kept.expect("three runs"))
}

#[derive(Default)]
struct Stats(Vec<f64>);
impl Stats {
    fn push(&mut self, v: f64) {
        if v.is_finite() {
            self.0.push(v);
        }
    }
    fn line(&self, name: &str) -> String {
        let mut s = self.0.clone();
        if s.is_empty() {
            return format!("  {name}: n 0");
        }
        s.sort_by(f64::total_cmp);
        let q = |p: f64| s[((s.len() - 1) as f64 * p).round() as usize];
        let mean = s.iter().sum::<f64>() / s.len() as f64;
        format!(
            "  {name}: n {} mean {:.4} p5 {:.4} p50 {:.4} p95 {:.4} max {:.4}",
            s.len(),
            mean,
            q(0.05),
            q(0.5),
            q(0.95),
            s[s.len() - 1]
        )
    }
}

fn largest(faces: &[Face]) -> Option<&Face> {
    faces.iter().max_by(|a, b| a.height.total_cmp(&b.height))
}

fn iou(a: &Face, b: &Face) -> f64 {
    let across = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let down = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    let shared = across.max(0.0) * down.max(0.0);
    f64::from(shared / (a.width * a.height + b.width * b.height - shared))
}

fn shift(a: &Face, b: &Face) -> f64 {
    let sum: f32 = a
        .marks
        .iter()
        .zip(&b.marks)
        .map(|(p, q)| (p.0 - q.0).hypot(p.1 - q.1))
        .sum();
    f64::from(sum / 5.0)
}

fn near(faces: &[Face], tall: f32) -> usize {
    faces
        .iter()
        .filter(|f| f.height / tall >= who::NEAR_ENOUGH)
        .count()
}

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 6 {
        return Err("usage: look_quarter_check YUNET MESH SFACE EVERY DIR...".into());
    }
    let detector = Detector::load(Path::new(&args[1]))?;
    let mut mesher = Mesh::load(Path::new(&args[2]))?;
    let recogniser = Recogniser::load(Path::new(&args[3]))?;
    let every: usize = args[4].parse()?;
    for dir in &args[5..] {
        let dir = Path::new(dir);
        let looks: Vec<Value> =
            std::io::BufReader::new(std::fs::File::open(dir.join("looks.jsonl"))?)
                .lines()
                .map_while(Result::ok)
                .filter_map(|l| serde_json::from_str::<Value>(&l).ok())
                .filter(|v| !v["near"].is_null() && v["frame"].is_string())
                .collect();
        let names = [
            "decode before (zune whole + shrink), ms",
            "decode now (picture at a DCT scale + the face's region), ms",
            "  of it the picture, ms",
            "largest face IoU, before against now",
            "largest face five marks' shift, picture px",
            "mouth openness, before",
            "mouth openness |change|, region pixels at the same face",
            "mouth openness |change|, the new picture's face",
            "print likeness, region pixels at the same marks",
            "print likeness, the new picture's marks",
            "decode at 1/2 then nearest (the picture alone), ms",
            "1/2: largest face IoU",
            "1/2: five marks' shift, picture px",
            "1/2: mouth openness |change|, its face",
            "1/2: print likeness, its marks",
        ];
        let mut stats: Vec<Stats> = names.iter().map(|_| Stats::default()).collect();
        let (mut frames, mut same_count, mut differ, mut only_before, mut only_now, mut wholes) =
            (0usize, 0usize, 0usize, 0usize, 0usize, 0u32);
        let mut half_differ = 0usize;
        for (k, look) in looks.iter().enumerate() {
            let Ok(jpeg) = std::fs::read(
                dir.join("frames")
                    .join(look["frame"].as_str().unwrap_or("")),
            ) else {
                continue;
            };
            let Ok((before, frame)) = Picture::from_jpeg_full(&jpeg) else {
                continue;
            };
            frames += 1;
            // The decode's time, the two ways in turn, for the faces the
            // recording found (the near one's mesh and print).
            let tall = before.filled.1 as f32;
            let (t_before, _) =
                best(|| std::hint::black_box(Picture::from_jpeg_full(&jpeg)).is_ok());
            stats[0].push(t_before);
            let (t_picture, now) = best(|| look_decode::picture(&jpeg));
            let finer = |w: usize, h: usize| (look_decode::denominator(w, h) / 2).max(1);
            let (t_half, half) = best(|| look_decode::picture_at(&jpeg, finer));
            stats[10].push(t_half);
            let Ok((now, _)) = now else { continue };
            // The region the near face's mesh and print read, decoded alone.
            let faces = detector.find(&before).unwrap_or_default();
            let fsize = (frame.width, frame.height);
            let rect = largest(&faces).and_then(|face| {
                let m = look_decode::frame_rect(mesh::footprint(face, None)?, fsize, false)?;
                let a = look_decode::frame_rect(
                    who::align_footprint(&face.marks, Some(frame.scale))?,
                    fsize,
                    true,
                )?;
                Some((m.0.min(a.0), m.1.min(a.1), m.2.max(a.2), m.3.max(a.3)))
            });
            let mut cut = Vec::new();
            let (t_region, used) = best(|| match rect {
                Some(rect) => (
                    1u32,
                    u32::from(look_decode::region(&jpeg, rect, &mut cut).is_err()),
                ),
                None => (0, 0),
            });
            stats[1].push(t_picture + if rect.is_some() { t_region } else { 0.0 });
            stats[2].push(t_picture);
            wholes += used.1;
            if k % every != 0 {
                continue;
            }
            let (Ok(faces_before), Ok(faces_now)) = (detector.find(&before), detector.find(&now))
            else {
                continue;
            };
            if let (Ok((half, _)), Some(a)) = (&half, largest(&faces_before))
                && let Ok(faces_half) = detector.find(half)
                && let Some(c) = largest(&faces_half)
            {
                if near(&faces_half, tall) != near(&faces_before, tall) {
                    half_differ += 1;
                }
                stats[11].push(iou(a, c));
                stats[12].push(shift(a, c));
                let mouth = |crop: Option<Vec<f32>>, mesher: &mut Mesh| {
                    crop.and_then(|c| mesher.landmarks_of(c).ok())
                        .and_then(|l| mesh::mouth_open(&l))
                };
                if let (Some(o), Some(n)) = (
                    mouth(mesh::crop(&before, a), &mut mesher),
                    mouth(mesh::crop(half, c), &mut mesher),
                ) {
                    stats[13].push(f64::from((n - o).abs()));
                }
                let print =
                    |aligned: Option<Vec<f32>>| aligned.and_then(|a| recogniser.print(&a).ok());
                if let (Some(p0), Some(p1)) = (
                    print(who::align_full(&frame, &a.marks)),
                    print(LookPixels::new(&jpeg).align(half.filled, &c.marks, true)),
                ) {
                    stats[14].push(f64::from(who::likeness(&p0, &p1)));
                }
            }
            if near(&faces_before, tall) == near(&faces_now, tall) {
                same_count += 1;
            } else {
                differ += 1;
            }
            let (Some(a), Some(b)) = (largest(&faces_before), largest(&faces_now)) else {
                only_before += usize::from(largest(&faces_before).is_some());
                only_now += usize::from(largest(&faces_now).is_some());
                continue;
            };
            stats[3].push(iou(a, b));
            stats[4].push(shift(a, b));
            let mouth = |crop: Option<Vec<f32>>, mesher: &mut Mesh| {
                crop.and_then(|c| mesher.landmarks_of(c).ok())
                    .and_then(|l| mesh::mouth_open(&l))
            };
            let open_before = mouth(mesh::crop(&before, a), &mut mesher);
            let open_same = mouth(
                LookPixels::new(&jpeg).mesh_crop(before.filled, a, false),
                &mut mesher,
            );
            let open_now = mouth(
                LookPixels::new(&jpeg).mesh_crop(now.filled, b, false),
                &mut mesher,
            );
            if let Some(o) = open_before {
                stats[5].push(f64::from(o));
                if let Some(s) = open_same {
                    stats[6].push(f64::from((s - o).abs()));
                }
                if let Some(n) = open_now {
                    stats[7].push(f64::from((n - o).abs()));
                }
            }
            let print = |aligned: Option<Vec<f32>>| aligned.and_then(|a| recogniser.print(&a).ok());
            if let Some(p_before) = print(who::align_full(&frame, &a.marks)) {
                if let Some(p) = print(LookPixels::new(&jpeg).align(before.filled, &a.marks, true))
                {
                    stats[8].push(f64::from(who::likeness(&p_before, &p)));
                }
                if let Some(p) = print(LookPixels::new(&jpeg).align(now.filled, &b.marks, true)) {
                    stats[9].push(f64::from(who::likeness(&p_before, &p)));
                }
            }
        }
        println!(
            "== {} ({frames} look frames with a near face; models on every {every}th)",
            dir.display()
        );
        for (name, s) in names.iter().zip(&stats) {
            println!("{}", s.line(name));
        }
        println!(
            "  near faces found: the same number in {same_count}, another in {differ}; a face only before {only_before}, only now {only_now}; whole frames read for want of a region {wholes}; at 1/2 another number in {half_differ}"
        );
    }
    Ok(())
}
