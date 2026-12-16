//! The look's picture decoded at half scale (`look_decode`, #8964) against
//! the whole-frame decode it replaces, beside two equally good pictures of
//! the same frame that show what the models' own noise is, on recorded
//! frames: `look_half_check YUNET MESH SFACE EVERY DIR...`, each DIR a
//! `--record on` recording (its `looks.jsonl` and `frames/`). Numbers only:
//! nothing is written or shown.
//!
//! For each look frame with a near face:
//! - the decode's time, best of 3: zune-jpeg's whole frame and its shrink
//!   (`Picture::from_jpeg_full`, the look before) against
//!   `look_decode::picture` (half scale), and that plus the face's region at
//!   the frame's size, as a print check decodes it (`LookPixels::align`);
//! - every EVERY-th, the models (on the CPU, standing in for the NPU's) on
//!   the picture before (A) and on three others: H, the half-scale picture
//!   (the change); T, libjpeg-turbo's whole frame shrunk as before (another
//!   decoder); S, zune's whole frame shrunk by the next pixel each way (the
//!   same decode, another of the sixteen pixels each picture pixel stands
//!   for). T and S are as right as A, so how far they move from A is the
//!   noise a change of decode makes in any case.
//!
//!   Against A, each says: the frames whose count of near faces differs,
//!   the largest face's IoU and its five marks' shift, the mesh's mouth
//!   openness from its own picture's crop, and the print of its face aligned
//!   at the frame's size from its own marks (as the known hold aligns it),
//!   as a likeness to A's.
use pai_eyes::{
    faces::{Detector, Face},
    look_decode::{self, LookPixels},
    mesh::{self, Mesh},
    picture::{Frame, HEIGHT, Picture, WIDTH},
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

/// The frame shrunk as `Picture::from_rgb` shrinks it, but from the pixel
/// one up and one left of the one it takes: as right a picture as A's.
fn shifted(frame: &Frame, like: &Picture) -> Picture {
    let mut planes = vec![0.0f32; 3 * WIDTH * HEIGHT];
    for y in 0..like.filled.1 {
        let from_y = (((y as f32 + 0.5) / frame.scale) as usize)
            .saturating_sub(1)
            .min(frame.height - 1);
        for x in 0..like.filled.0 {
            let from_x = (((x as f32 + 0.5) / frame.scale) as usize)
                .saturating_sub(1)
                .min(frame.width - 1);
            let at = (from_y * frame.width + from_x) * 3;
            for plane in 0..3 {
                planes[plane * WIDTH * HEIGHT + y * WIDTH + x] =
                    f32::from(frame.rgb[at + 2 - plane]);
            }
        }
    }
    Picture {
        planes,
        filled: like.filled,
    }
}

/// One other picture's agreement with A's.
#[derive(Default)]
struct Against {
    differ: usize,
    lost: usize,
    iou: Stats,
    shift: Stats,
    mouth: Stats,
    print: Stats,
}

impl Against {
    fn lines(&self, name: &str) -> String {
        [
            format!(
                "  {name}: near-face count differs in {}, no face here where A has one {}",
                self.differ, self.lost
            ),
            self.iou.line(&format!("{name}: largest face IoU")),
            self.shift
                .line(&format!("{name}: five marks' shift, picture px")),
            self.mouth.line(&format!("{name}: mouth openness |change|")),
            self.print.line(&format!("{name}: print likeness to A's")),
        ]
        .join("\n")
    }
}

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 6 {
        return Err("usage: look_half_check YUNET MESH SFACE EVERY DIR...".into());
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
        let (mut t_before, mut t_half, mut t_print, mut t_turbo) = (
            Stats::default(),
            Stats::default(),
            Stats::default(),
            Stats::default(),
        );
        let mut mouth_a = Stats::default();
        let mut print_a_moves = Stats::default();
        let mut others: [Against; 3] = Default::default();
        let (mut frames, mut modelled, mut not_scaled, mut wholes) = (0usize, 0usize, 0u32, 0u32);
        let mut previous_print: Option<Vec<f32>> = None;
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
            let (t, _) = best(|| std::hint::black_box(Picture::from_jpeg_full(&jpeg)).is_ok());
            t_before.push(t);
            let (t, half) = best(|| look_decode::picture(&jpeg));
            t_half.push(t);
            let Ok((half, scaled)) = half else { continue };
            not_scaled += u32::from(!scaled);
            let (t, turbo) = best(|| look_decode::picture_at(&jpeg, |_, _| 1));
            t_turbo.push(t);
            let Ok((turbo, _)) = turbo else { continue };
            let faces_a = detector.find(&before).unwrap_or_default();
            // A print check's look: the picture, and the face's region at
            // the frame's size its print is aligned from.
            if let Some(a) = largest(&faces_a) {
                let (t, pixels) = best(|| {
                    let mut pixels = LookPixels::new(&jpeg);
                    let _ = std::hint::black_box(look_decode::picture(&jpeg));
                    let _ = pixels.align(before.filled, &a.marks, true);
                    pixels
                });
                t_print.push(t);
                wholes += pixels.wholes;
            }
            if k % every != 0 {
                continue;
            }
            modelled += 1;
            let tall = before.filled.1 as f32;
            let mouth = |crop: Option<Vec<f32>>, mesher: &mut Mesh| {
                crop.and_then(|c| mesher.landmarks_of(c).ok())
                    .and_then(|l| mesh::mouth_open(&l))
            };
            let print = |aligned: Option<Vec<f32>>| aligned.and_then(|a| recogniser.print(&a).ok());
            let Some(a) = largest(&faces_a) else { continue };
            let open_a = mouth(mesh::crop(&before, a), &mut mesher);
            if let Some(o) = open_a {
                mouth_a.push(f64::from(o));
            }
            let print_a = print(who::align_full(&frame, &a.marks));
            if let (Some(p), Some(q)) = (&print_a, &previous_print) {
                print_a_moves.push(f64::from(who::likeness(p, q)));
            }
            previous_print = print_a.clone();
            let shift_picture = shifted(&frame, &before);
            for (other, picture) in others.iter_mut().zip([&half, &turbo, &shift_picture]) {
                let faces = detector.find(picture).unwrap_or_default();
                if near(&faces, tall) != near(&faces_a, tall) {
                    other.differ += 1;
                }
                let Some(b) = largest(&faces) else {
                    other.lost += 1;
                    continue;
                };
                other.iou.push(iou(a, b));
                other.shift.push(shift(a, b));
                if let (Some(o), Some(n)) = (open_a, mouth(mesh::crop(picture, b), &mut mesher)) {
                    other.mouth.push(f64::from((n - o).abs()));
                }
                // Aligned at the frame's size from its own marks, through
                // the region as the look reads it.
                if let (Some(p0), Some(p1)) = (
                    &print_a,
                    print(LookPixels::new(&jpeg).align(picture.filled, &b.marks, true)),
                ) {
                    other.print.push(f64::from(who::likeness(p0, &p1)));
                }
            }
        }
        println!(
            "== {} ({frames} look frames with a near face; models on {modelled}, every {every}th)",
            dir.display()
        );
        println!(
            "{}",
            t_before.line("decode before (zune whole + shrink), ms")
        );
        println!("{}", t_half.line("decode now (half-scale picture), ms"));
        println!(
            "{}",
            t_print.line("decode now at a print check (picture + the face's region), ms")
        );
        println!(
            "{}",
            t_turbo.line("libjpeg-turbo whole + shrink (T's decode), ms")
        );
        println!(
            "  pictures not at half scale (zune's whole frame for want of libjpeg-turbo's) {not_scaled}; print regions read from a whole frame {wholes}"
        );
        println!("{}", mouth_a.line("A: mouth openness"));
        println!(
            "{}",
            print_a_moves
                .line("A: print likeness to the last modelled frame's (the person moving)")
        );
        for (other, name) in others.iter().zip([
            "H (half scale, the change)",
            "T (libjpeg-turbo whole, noise)",
            "S (the next pixel, noise)",
        ]) {
            println!("{}", other.lines(name));
        }
    }
    Ok(())
}
