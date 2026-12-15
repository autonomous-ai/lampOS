//! Light-ASD's crops two ways, side by side on recorded frames: each frame
//! decoded as it comes (`asd::decode_for_faces`, the faces' region) and
//! cropped once its lookahead's frames have come (`Cropper::frame`), against
//! each frame kept as the camera made it and decoded when it is cropped,
//! only in the rows its crops read (`Cropper::frame_jpeg`, as the eyes'
//! crop thread does). Every face's newest crop is compared after every
//! frame, byte for byte, with the time each way spent decoding. Numbers
//! only: no frame or crop is written or kept.
//!
//! `cargo run --release -p lamp-eyes --example asd_rows_read_check -- capture FRAMES_BIN FACES_JSONL`
//! (9 Dec's 25-a-second capture: `frames25.bin`, each frame its stamp (u64)
//! and length (u32), little-endian, then its JPEG; `asd-in/faces.jsonl`, one
//! line a frame in the same order, boxes in the frame's pixels), or
//! `... -- looks DIR [DIR..]` (recordings' look frames, `frames/*.jpg` with
//! `looks.jsonl`: their near faces' boxes, a look every third frame and the
//! boxes held between, the frames 40 ms apart).
use lamp_eyes::asd::{
    Counts, Cropper, FaceBox, Grey, Sound, decode_for_faces, header_size, jpeg_size, to_pixels,
};
use serde_json::Value;
use std::{
    io::{BufRead, Read},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

/// One frame for both croppers.
struct Frame {
    at_us: u64,
    jpeg: Vec<u8>,
    shares: Vec<(u32, FaceBox)>,
    look: bool,
}

#[derive(Default)]
struct Tally {
    frames: u64,
    with_faces: u64,
    compared: u64,
    differ: u64,
    deferred: u64,
    old_us: u128,
    header_us: u128,
}

struct Both {
    old: Cropper,
    new: Cropper,
    new_counts: Arc<Mutex<Counts>>,
    sound: Sound,
    last_look_us: u64,
    tally: Tally,
}

impl Both {
    fn new() -> Self {
        let new_counts = Arc::new(Mutex::new(Counts::default()));
        Self {
            old: Cropper::new(Arc::new(Mutex::new(Counts::default()))),
            new: Cropper::new(new_counts.clone()),
            new_counts,
            sound: Sound::default(),
            last_look_us: 0,
            tally: Tally::default(),
        }
    }

    fn frame(&mut self, frame: Frame) {
        self.tally.frames += 1;
        if frame.shares.is_empty() || frame.shares.len() > lamp_eyes::asd::MOST_FACES {
            return;
        }
        self.tally.with_faces += 1;
        if frame.look {
            self.last_look_us = frame.at_us;
        }
        // As the crop thread did: decoded as it comes.
        let began = Instant::now();
        let decoded = decode_for_faces(&frame.jpeg, &frame.shares);
        self.tally.old_us += began.elapsed().as_micros();
        if let Some(decoded) = &decoded {
            let grey = Grey {
                width: decoded.width,
                height: decoded.height,
                bytes: &decoded.bytes,
            };
            let faces = to_pixels(&frame.shares, decoded.frame.0, decoded.frame.1);
            self.old.frame(
                frame.at_us,
                &grey,
                decoded.origin,
                decoded.frame,
                &faces,
                frame.look,
                self.last_look_us,
                &self.sound,
            );
        }
        // As it does now: kept as it came, decoded at its crop.
        let began = Instant::now();
        let header = header_size(&frame.jpeg);
        self.tally.header_us += began.elapsed().as_micros();
        match header {
            Ok(size) => {
                self.tally.deferred += 1;
                self.new.frame_jpeg(
                    frame.at_us,
                    frame.jpeg,
                    size,
                    &frame.shares,
                    frame.look,
                    self.last_look_us,
                    &self.sound,
                );
            }
            Err(_) => {
                // As the crop thread does: decoded as it comes.
                if let Some(decoded) = self.new.decode_as_it_comes(&frame.jpeg, &frame.shares) {
                    let grey = Grey {
                        width: decoded.width,
                        height: decoded.height,
                        bytes: &decoded.bytes,
                    };
                    let faces = to_pixels(&frame.shares, decoded.frame.0, decoded.frame.1);
                    self.new.frame(
                        frame.at_us,
                        &grey,
                        decoded.origin,
                        decoded.frame,
                        &faces,
                        frame.look,
                        self.last_look_us,
                        &self.sound,
                    );
                }
            }
        }
        let (old, new) = (self.old.newest_crops(), self.new.newest_crops());
        self.tally.compared += old.len().max(new.len()) as u64;
        if old != new {
            self.tally.differ += 1;
        }
    }

    fn say(&self, what: &str) {
        let counts = self.new_counts.lock().expect("counts");
        let t = &self.tally;
        println!(
            "{what}: {} frames, {} with one or two faces, {} kept as they came; newest crops compared after each frame: {} (face-frames), {} frames where they differ; decode ms a frame: as it comes {:.3}, at its crop in its crops' rows {:.3} and its header read as it came {:.3}; at its crop {} decodes: {} cut at the restart markers to the crops' rows, {} whole-width, {} with nothing above them, {} in the faces' whole region (fallback), {} undecoded",
            t.frames,
            t.with_faces,
            t.deferred,
            t.compared,
            t.differ,
            t.old_us as f64 / 1e3 / t.with_faces.max(1) as f64,
            counts.decode_us as f64 / 1e3 / t.with_faces.max(1) as f64,
            t.header_us as f64 / 1e3 / t.with_faces.max(1) as f64,
            counts.decodes,
            counts.by_rows,
            counts.whole_width,
            counts.decodes - counts.by_rows - counts.whole_width,
            counts.whole_region,
            counts.undecoded,
        );
    }
}

fn shares_of(boxes: &[(u32, FaceBox)], size: (usize, usize)) -> Vec<(u32, FaceBox)> {
    let (w, h) = (size.0 as f32, size.1 as f32);
    boxes
        .iter()
        .map(|(id, b)| {
            (
                *id,
                FaceBox {
                    x1: b.x1 / w,
                    y1: b.y1 / h,
                    x2: b.x2 / w,
                    y2: b.y2 / h,
                },
            )
        })
        .collect()
}

fn capture(frames: &str, faces: &str) -> Result<(), String> {
    let mut source =
        std::io::BufReader::new(std::fs::File::open(frames).map_err(|e| e.to_string())?);
    let lines = std::io::BufReader::new(std::fs::File::open(faces).map_err(|e| e.to_string())?);
    let mut both = Both::new();
    for line in lines.lines() {
        let line = line.map_err(|e| e.to_string())?;
        let mut head = [0u8; 12];
        source.read_exact(&mut head).map_err(|e| e.to_string())?;
        let length = u32::from_le_bytes(head[8..12].try_into().expect("4")) as usize;
        let mut jpeg = vec![0u8; length];
        source.read_exact(&mut jpeg).map_err(|e| e.to_string())?;
        let value: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        let at_us = value["at_us"].as_u64().ok_or("at_us")?;
        let look = value["look"].as_u64() == Some(1);
        let boxes: Vec<(u32, FaceBox)> = value["faces"]
            .as_array()
            .ok_or("faces")?
            .iter()
            .filter_map(|face| {
                let f = face.as_array()?;
                let n = |i: usize| f.get(i).and_then(Value::as_f64).map(|v| v as f32);
                Some((
                    n(0)? as u32,
                    FaceBox {
                        x1: n(1)?,
                        y1: n(2)?,
                        x2: n(3)?,
                        y2: n(4)?,
                    },
                ))
            })
            .collect();
        let shares = match jpeg_size(&jpeg) {
            Some(size) => shares_of(&boxes, size),
            None => Vec::new(),
        };
        both.frame(Frame {
            at_us,
            jpeg,
            shares,
            look,
        });
    }
    both.say(frames);
    Ok(())
}

fn looks(dir: &str) -> Result<(), String> {
    let root = PathBuf::from(dir);
    let lines = std::io::BufReader::new(
        std::fs::File::open(root.join("looks.jsonl")).map_err(|e| e.to_string())?,
    );
    let mut both = Both::new();
    let mut held: Vec<(u32, FaceBox)> = Vec::new();
    for (index, line) in lines.lines().enumerate() {
        let line = line.map_err(|e| e.to_string())?;
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(name) = value["frame"].as_str() else {
            continue;
        };
        let Ok(jpeg) = std::fs::read(root.join("frames").join(name)) else {
            continue;
        };
        let look = index % 3 == 0;
        if look {
            // The near faces, the two tallest, as shares of the picture,
            // which keeps the frame's shape.
            let mut near: Vec<(u32, FaceBox)> = value["faces"]
                .as_array()
                .map(|faces| {
                    faces
                        .iter()
                        .enumerate()
                        .filter_map(|(id, face)| {
                            let n = |k: &str| face[k].as_f64().map(|v| v as f32);
                            let (x, y, w, h) = (n("x")?, n("y")?, n("width")?, n("height")?);
                            (h >= lamp_eyes::who::NEAR_ENOUGH).then_some((
                                id as u32 + 1,
                                FaceBox {
                                    x1: x,
                                    y1: y,
                                    x2: x + w,
                                    y2: y + h,
                                },
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default();
            near.sort_by(|a, b| (b.1.y2 - b.1.y1).total_cmp(&(a.1.y2 - a.1.y1)));
            near.truncate(lamp_eyes::asd::MOST_FACES);
            held = near;
        }
        both.frame(Frame {
            at_us: 1_000_000 + index as u64 * 40_000,
            jpeg,
            shares: held.clone(),
            look,
        });
    }
    both.say(dir);
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("capture") if args.len() == 3 => capture(&args[1], &args[2]),
        Some("looks") if args.len() >= 2 => args[1..].iter().try_for_each(|dir| looks(dir)),
        _ => Err(
            "usage: asd_rows_read_check capture FRAMES_BIN FACES_JSONL | looks DIR [DIR..]".into(),
        ),
    }
}
