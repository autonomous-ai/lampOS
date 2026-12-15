//! The dim light kit's meter (the Vision goal "95% of the time it sees you
//! in dim light"): a second at a time, how light the camera's picture is and
//! whether the eyes saw a face, from the bus alone. A test tool for a kit;
//! nothing deploys it.
//!
//! It listens to `camera/image` (each frame's `ImageRef`: the file the eyes
//! keep, its size and capture time), `humans/faces/tracked` (each look's
//! faces) and `light/drawn` (the lamp's own light, as the ring drew it). Once a second
//! it reads the newest frame's file named on `camera/image`, decodes its grey
//! (luma) only, in memory, and keeps four numbers of it; the picture is never
//! written, copied or sent anywhere. One tab-separated line a second goes to
//! stdout:
//!
//! `unix_s frames looks looks_face best_conf face_h luma luma_mid luma_p5
//! luma_p95 noise width height light eyes_luma`
//!
//! - `frames`: `camera/image` messages whose capture time falls in the
//!   second (the camera's rate: under 25 if it slows in the dark);
//! - `looks`, `looks_face`: `humans/faces/tracked` messages in the second,
//!   and those with a face; `best_conf` the best face's confidence, and
//!   `face_h` the tallest face's height as a share of the picture (`-` if
//!   none);
//! - `luma`: the mean grey (0 to 255, BT.601 as the JPEG holds it) of the
//!   frame read that second; `luma_mid` of its middle half each way, where a
//!   person at the desk sits; `luma_p5`/`luma_p95` its 5th and 95th
//!   percentile; `noise` its noise, the standard deviation in grey levels
//!   by Immerkaer's estimate (1996: the mean absolute response to a 3x3
//!   Laplacian difference, every second row and column), so the lamp's own
//!   noise in the dark can be set against the offline simulation's; `-`
//!   when no frame was read;
//! - `light`: `on/colour/level` from `light/drawn`, or `-`;
//! - `eyes_luma`: the eyes' own light, the newest `eyes/light` said in the
//!   second (`pai_msgs::EyesLight`, from the picture each look is made
//!   from), or `-` (eyes from before it, or nothing said).
//!
//! `dim_meter [--seconds S] [--bus ROOT]` (S 60 by default; the bus root
//! `/run/lampos-bus` unless given). Run it as `lampos`: `camera/image`'s
//! folder is the eyes' user's.
use pai_bus::Bus;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use zune_jpeg::{
    JpegDecoder,
    zune_core::{colorspace::ColorSpace, options::DecoderOptions},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Default)]
struct Second {
    frames: u32,
    looks: u32,
    looks_face: u32,
    best_conf: Option<f64>,
    face_h: Option<f64>,
    grey: Option<[f64; 5]>,
    eyes_luma: Option<f64>,
    size: Option<(u64, u64)>,
}

fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Mean, middle-half mean, 5th and 95th percentile, and noise of a frame's
/// grey.
fn grey_of(bytes: &[u8]) -> Option<[f64; 5]> {
    let options = DecoderOptions::default()
        .set_max_width(4_096)
        .set_max_height(4_096)
        .jpeg_set_out_colorspace(ColorSpace::Luma);
    let mut decoder = JpegDecoder::new_with_options(bytes, options);
    let grey = decoder.decode().ok()?;
    let (w, h) = decoder.dimensions()?;
    if grey.len() != w * h || w == 0 || h == 0 {
        return None;
    }
    let mut counts = [0u64; 256];
    let mut sum = 0u64;
    let mut mid = 0u64;
    let mut mid_n = 0u64;
    for y in 0..h {
        let inside = y >= h / 4 && y < h * 3 / 4;
        for (x, v) in grey[y * w..(y + 1) * w].iter().enumerate() {
            counts[*v as usize] += 1;
            sum += u64::from(*v);
            if inside && x >= w / 4 && x < w * 3 / 4 {
                mid += u64::from(*v);
                mid_n += 1;
            }
        }
    }
    let n = (w * h) as u64;
    let at = |share: f64| {
        let want = (share * n as f64) as u64;
        let mut seen = 0;
        for (v, c) in counts.iter().enumerate() {
            seen += c;
            if seen > want {
                return v as f64;
            }
        }
        255.0
    };
    // Immerkaer: sigma = sqrt(pi / 2) / (6 (W - 2) (H - 2)) * sum |I * N|,
    // N = [1 -2 1; -2 4 -2; 1 -2 1], here over every second row and column.
    let mut laplace = 0u64;
    let mut cells = 0u64;
    for y in (1..h - 1).step_by(2) {
        for x in (1..w - 1).step_by(2) {
            let p = |dx: usize, dy: usize| i64::from(grey[(y + dy - 1) * w + x + dx - 1]);
            let r = p(0, 0) - 2 * p(1, 0) + p(2, 0) - 2 * p(0, 1) + 4 * p(1, 1) - 2 * p(2, 1)
                + p(0, 2)
                - 2 * p(1, 2)
                + p(2, 2);
            laplace += r.unsigned_abs();
            cells += 1;
        }
    }
    let noise = (std::f64::consts::PI / 2.0).sqrt() * laplace as f64 / (6.0 * cells.max(1) as f64);
    Some([
        sum as f64 / n as f64,
        mid as f64 / mid_n.max(1) as f64,
        at(0.05),
        at(0.95),
        noise,
    ])
}

fn dash(value: Option<f64>, places: usize) -> String {
    value.map_or("-".into(), |v| format!("{v:.places$}"))
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut seconds = 60u64;
    let mut root = "/run/lampos-bus".to_string();
    let mut i = 1;
    while i < args.len() {
        match (args[i].as_str(), args.get(i + 1)) {
            ("--seconds", Some(v)) => seconds = v.parse()?,
            ("--bus", Some(v)) => root = v.clone(),
            _ => return Err("usage: dim_meter [--seconds S] [--bus ROOT]".into()),
        }
        i += 2;
    }
    let bus = Bus::new(root)?;
    let mut images = bus.subscribe("camera/image", "dim_meter")?;
    let mut faces = bus.subscribe("humans/faces/tracked", "dim_meter")?;
    let mut light = bus.subscribe("light/drawn", "dim_meter")?;
    let mut eyes_light = bus.subscribe("eyes/light", "dim_meter")?;
    let mut light_now = "-".to_string();
    let mut table: BTreeMap<u64, Second> = BTreeMap::new();
    let mut read_in: Option<u64> = None;
    let until = Instant::now() + Duration::from_secs(seconds);
    println!(
        "unix_s\tframes\tlooks\tlooks_face\tbest_conf\tface_h\tluma\tluma_mid\tluma_p5\tluma_p95\tnoise\twidth\theight\tlight\teyes_luma"
    );
    let mut printed_to = now_s();
    while Instant::now() < until {
        if let Some(message) = images.recv(Duration::from_millis(20))?
            && let Ok(image) = message.json()
        {
            let stamp = image["stamp"].as_f64().unwrap_or(0.0);
            let second = if stamp > 0.0 {
                stamp as u64
            } else {
                message.header.at_unix_ms / 1_000
            };
            table.entry(second).or_default().frames += 1;
            // One frame read a second: the newest when the second's first
            // message comes.
            let now = now_s();
            if read_in != Some(now)
                && let Some(path) = image["path"].as_str()
                && let Ok(bytes) = std::fs::read(path)
            {
                let entry = table.entry(now).or_default();
                entry.grey = grey_of(&bytes);
                entry.size = Some((
                    image["width"].as_u64().unwrap_or(0),
                    image["height"].as_u64().unwrap_or(0),
                ));
                read_in = Some(now);
            }
        }
        while let Some(message) = faces.recv(Duration::ZERO)? {
            let Ok(look) = message.json() else { continue };
            let entry = table.entry(message.header.at_unix_ms / 1_000).or_default();
            entry.looks += 1;
            let list = look["faces"].as_array().cloned().unwrap_or_default();
            if !list.is_empty() {
                entry.looks_face += 1;
            }
            for face in list {
                let conf = face["confidence"].as_f64().unwrap_or(0.0);
                let tall =
                    face["ymax"].as_f64().unwrap_or(0.0) - face["ymin"].as_f64().unwrap_or(0.0);
                entry.best_conf = Some(entry.best_conf.map_or(conf, |b: f64| b.max(conf)));
                entry.face_h = Some(entry.face_h.map_or(tall, |b: f64| b.max(tall)));
            }
        }
        while let Some(message) = light.recv(Duration::ZERO)? {
            if let Ok(state) = message.json() {
                light_now = format!(
                    "{}/{}/{}",
                    if state["on"].as_bool().unwrap_or(false) {
                        "on"
                    } else {
                        "off"
                    },
                    state["colour"].as_str().unwrap_or("?"),
                    state["level"].as_u64().unwrap_or(0)
                );
            }
        }
        while let Some(message) = eyes_light.recv(Duration::ZERO)? {
            if let Ok(said) = message.json()
                && let Some(luma) = said["luma"].as_f64()
            {
                table
                    .entry(message.header.at_unix_ms / 1_000)
                    .or_default()
                    .eyes_luma = Some(luma);
            }
        }
        // A second is printed once two have passed, so its late looks and
        // frames are in.
        let now = now_s();
        while printed_to + 2 < now {
            let s = table.remove(&printed_to).unwrap_or_default();
            let g = s.grey;
            let (w, h) = s.size.unwrap_or((0, 0));
            println!(
                "{printed_to}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{w}\t{h}\t{light_now}\t{}",
                s.frames,
                s.looks,
                s.looks_face,
                dash(s.best_conf, 3),
                dash(s.face_h, 3),
                dash(g.map(|g| g[0]), 1),
                dash(g.map(|g| g[1]), 1),
                dash(g.map(|g| g[2]), 0),
                dash(g.map(|g| g[3]), 0),
                dash(g.map(|g| g[4]), 2),
                dash(s.eyes_luma, 1),
            );
            printed_to += 1;
        }
        table.retain(|second, _| *second >= printed_to);
    }
    Ok(())
}
