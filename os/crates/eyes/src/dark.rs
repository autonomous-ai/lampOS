//! A dark picture (docs/eyes.md, "A dark picture"): in an evening room the
//! camera's own exposure runs out and the picture comes dark, and YuNet,
//! trained on pictures in daylight, misses faces it would find in the same
//! picture brightened. So each look's picture has its light measured, its
//! mean luma ([`luma`]), and a look that finds no face in a dark picture
//! ([`wants_second`]) looks once more at the same picture lifted
//! ([`lifted`]), on the NPU only (`npu::Npu::second_look`); a face found
//! there is the look's. A face the first look found is never given up for
//! the second: the lifted picture alone burns out a face lit by a screen in
//! a dark room (MPIIFaceGaze, lamp-vision-evals
//! `data/dim-light-20261215`), so it is only ever looked at after a miss.
//!
//! The light is also said on `eyes/light` ([`LightOut`],
//! [`pai_msgs::EyesLight`]): once a second while the eyes look, and at once
//! when it changes much. One number; no picture.
use crate::{
    faces::Face,
    picture::{HEIGHT, Picture, WIDTH},
};
use std::{collections::BTreeMap, io, time::Duration, time::Instant};

/// A picture whose mean luma is under this is dark: the camera's exposure
/// holds about 120 in office light, and the misses begin under about 15.
pub const DARK_UNDER: f32 = 70.0;
/// A dark picture is lifted to this mean...
pub const LIFT_TO: f32 = 110.0;
/// ...by at most this much: more only lifts the camera's noise.
pub const MOST_GAIN: f32 = 8.0;
/// Under this the picture is black (the first frame after an open, a
/// covered lens): there is nothing to lift, and no second look.
pub const LEAST_LUMA: f32 = 1.0;
/// A face the second look finds counts only from this share of the
/// picture's height (19 pixels of 240): someone at the desk is about 0.2,
/// and the lift otherwise turns up specks a tenth that size, 0.04 to 0.05
/// tall, in empty dark pictures (lamp-vision-evals `data/dim-light-20261215`).
pub const SECOND_LEAST_TALL: f32 = 0.08;

/// The picture's mean luma (BT.601: 0.299 red, 0.587 green, 0.114 blue; 0
/// to 255) over the part the frame fills, from every second row and
/// column: a sixteenth of the cost of every pixel, the same mean within a
/// fraction of a level on a camera picture.
pub fn luma(picture: &Picture) -> f32 {
    let (width, height) = picture.filled;
    let plane = WIDTH * HEIGHT;
    let (blue, green, red) = (
        &picture.planes[..plane],
        &picture.planes[plane..2 * plane],
        &picture.planes[2 * plane..3 * plane],
    );
    let mut sum = 0.0f64;
    let mut count = 0u32;
    for y in (0..height.min(HEIGHT)).step_by(2) {
        let row = y * WIDTH;
        for x in (0..width.min(WIDTH)).step_by(2) {
            let at = row + x;
            sum += f64::from(0.299 * red[at] + 0.587 * green[at] + 0.114 * blue[at]);
            count += 1;
        }
    }
    if count == 0 {
        return 0.0;
    }
    (sum / f64::from(count)) as f32
}

/// Whether a picture of this luma is dark enough to lift.
pub fn is_dark(luma: f32) -> bool {
    (LEAST_LUMA..DARK_UNDER).contains(&luma)
}

/// How much a dark picture of this luma is lifted: to [`LIFT_TO`], at most
/// [`MOST_GAIN`] times.
pub fn gain(luma: f32) -> f32 {
    (LIFT_TO / luma.max(LEAST_LUMA)).min(MOST_GAIN)
}

/// Whether the look's first answer asks for a second look: no face, in a
/// dark picture.
pub fn wants_second(luma: f32, first: &[Face]) -> bool {
    first.is_empty() && is_dark(luma)
}

/// The second look's faces that count: those at least
/// [`SECOND_LEAST_TALL`] of the picture's filled height.
pub fn second_faces(found: Vec<Face>, filled: (usize, usize)) -> Vec<Face> {
    let least = SECOND_LEAST_TALL * filled.1 as f32;
    found
        .into_iter()
        .filter(|face| face.height >= least)
        .collect()
}

/// The picture lifted for a second look, or none if it is not dark: every
/// value multiplied by [`gain`], rounded and held at 255, so each stays a
/// whole number from 0 to 255 as the NPU's bytes need (`npu::frame_bytes`).
/// The spare rows stay black.
pub fn lifted(picture: &Picture, luma: f32) -> Option<Picture> {
    if !is_dark(luma) {
        return None;
    }
    let by = gain(luma);
    let mut lifted = picture.clone();
    for value in &mut lifted.planes {
        *value = (*value * by).round().min(255.0);
    }
    Some(lifted)
}

/// What a second look came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Second {
    /// The NPU answered; this many faces were found.
    Found(usize),
    /// Not asked, or asked and not answered, and why: the NPU not in use
    /// (`off`, `shadow`), its breaker open, it busy or failing. The CPU's
    /// detector is never asked for a second look: 60 ms and more a look on
    /// the lamp.
    NotAsked(String),
}

/// What the dark pictures came to, for the journal's minute line: numbers
/// only.
#[derive(Debug)]
pub struct Counts {
    looks: u32,
    dark: u32,
    lumas: Vec<f32>,
    asked: u32,
    found: u32,
    not_asked: BTreeMap<String, u32>,
    said_at: Instant,
}

/// The dark pictures' journal line comes this often, and not for a minute
/// with no dark picture.
pub const REPORT_EVERY: Duration = Duration::from_secs(60);

impl Counts {
    pub fn new(now: Instant) -> Self {
        Self {
            looks: 0,
            dark: 0,
            lumas: Vec::new(),
            asked: 0,
            found: 0,
            not_asked: BTreeMap::new(),
            said_at: now,
        }
    }

    /// A look was made at a picture of this luma.
    pub fn looked(&mut self, luma: f32) {
        self.looks += 1;
        if is_dark(luma) {
            self.dark += 1;
            if self.lumas.len() < 1_024 {
                self.lumas.push(luma);
            }
        }
    }

    /// A second look came to this.
    pub fn second(&mut self, second: &Second) {
        match second {
            Second::Found(faces) => {
                self.asked += 1;
                self.found += u32::from(*faces > 0);
            }
            Second::NotAsked(why) => *self.not_asked.entry(why.clone()).or_default() += 1,
        }
    }

    /// Every [`REPORT_EVERY`], the line, and the counts begin again; none
    /// for a minute without a dark picture.
    pub fn report(&mut self, now: Instant) -> Option<String> {
        if now.saturating_duration_since(self.said_at) < REPORT_EVERY {
            return None;
        }
        let counts = std::mem::replace(self, Self::new(now));
        if counts.dark == 0 {
            return None;
        }
        let mut lumas = counts.lumas;
        lumas.sort_by(f32::total_cmp);
        let median = lumas.get(lumas.len() / 2).copied().unwrap_or(0.0);
        let not_asked = if counts.not_asked.is_empty() {
            String::new()
        } else {
            format!(
                ", not asked: {}",
                counts
                    .not_asked
                    .iter()
                    .map(|(why, n)| format!("{n} {why}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        Some(format!(
            "dark pictures: {} of {} looks under {DARK_UNDER} (luma median {median:.1}); {} second looks, {} found a face{not_asked}",
            counts.dark, counts.looks, counts.asked, counts.found
        ))
    }
}

/// When the light is said again: a second after it last was.
pub const SAY_EVERY_US: u64 = 1_000_000;
/// At once when it moves this far from what was last said: a fifth of it,
/// and at least this many levels.
pub const CHANGE_SHARE: f32 = 0.2;
pub const CHANGE_LEAST: f32 = 3.0;

/// Whether the light is due to be said at `now_us`, after `said` (when, and
/// what) since the camera opened: the first look, a second on, or a real
/// change.
pub fn light_due(said: Option<(u64, f32)>, now_us: u64, luma: f32) -> bool {
    match said {
        None => true,
        Some((at_us, last)) => {
            now_us.saturating_sub(at_us) >= SAY_EVERY_US
                || (luma - last).abs() >= (CHANGE_SHARE * last).max(CHANGE_LEAST)
        }
    }
}

/// The light, said on `eyes/light` ([`pai_msgs::EyesLight`]).
pub struct LightOut {
    out: pai_bus::Publisher,
    said: Option<(u64, f32)>,
}

impl LightOut {
    /// On `bus`, declaring `eyes/light`.
    pub fn on(bus: &pai_bus::Bus) -> io::Result<Self> {
        let out = bus.publisher_declared(
            pai_msgs::EyesLight::TOPIC,
            &pai_msgs::EyesLight::declaration(),
            crate::bus_out::SOURCE,
        )?;
        Ok(Self { out, said: None })
    }

    /// On the bus the environment names, when the eyes' bus is on
    /// (`LAMP_BUS=on`); none otherwise, or when it can't be used (said once).
    pub fn from_environment() -> Option<Self> {
        if std::env::var(crate::bus_out::ENVIRONMENT).ok().as_deref() != Some("on") {
            return None;
        }
        pai_bus::Bus::from_environment()
            .and_then(|bus| Self::on(&bus))
            .map_err(|error| {
                eprintln!(
                    "lamp-eyes: {} is not said: {error}",
                    pai_msgs::EyesLight::TOPIC
                )
            })
            .ok()
    }

    /// A look was made at a picture of this luma, at `now_us`: said if due.
    pub fn looked(&mut self, now_us: u64, luma: f32) -> io::Result<()> {
        if !light_due(self.said, now_us, luma) {
            return Ok(());
        }
        let light = pai_msgs::EyesLight {
            luma: (luma.clamp(0.0, 255.0) * 10.0).round() / 10.0,
        };
        self.out.publish_json(now_us, &light)?;
        self.said = Some((now_us, luma));
        Ok(())
    }

    /// The camera closed: nothing is said, and the last runs out in 3 s;
    /// the next open says its first look's light at once.
    pub fn closed(&mut self) {
        self.said = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of one grey, `value` in each plane, the frame filling
    /// 320 by 240 of it.
    fn grey(value: f32) -> Picture {
        let mut planes = vec![0.0f32; 3 * WIDTH * HEIGHT];
        for plane in 0..3 {
            for y in 0..240 {
                for x in 0..WIDTH {
                    planes[plane * WIDTH * HEIGHT + y * WIDTH + x] = value;
                }
            }
        }
        Picture {
            planes,
            filled: (WIDTH, 240),
        }
    }

    fn face() -> Face {
        Face {
            score: 0.9,
            x: 100.0,
            y: 60.0,
            width: 40.0,
            height: 48.0,
            marks: [(0.0, 0.0); 5],
        }
    }

    #[test]
    fn the_luma_is_the_filled_pictures_mean_and_the_spare_rows_do_not_count() {
        assert!((luma(&grey(120.0)) - 120.0).abs() < 0.01);
        assert!((luma(&grey(10.0)) - 10.0).abs() < 0.01);
        // Pure red, green and blue weigh as BT.601 has them.
        let mut red = grey(0.0);
        for value in &mut red.planes[2 * WIDTH * HEIGHT..] {
            *value = 255.0;
        }
        // The spare rows are black in a real picture: blacken them again.
        for y in 240..HEIGHT {
            for x in 0..WIDTH {
                red.planes[2 * WIDTH * HEIGHT + y * WIDTH + x] = 0.0;
            }
        }
        assert!((luma(&red) - 0.299 * 255.0).abs() < 0.05);
        let none = Picture {
            planes: vec![0.0; 3 * WIDTH * HEIGHT],
            filled: (0, 0),
        };
        assert_eq!(luma(&none), 0.0);
    }

    /// The face a first look found is always the look's: a second look is
    /// asked only after a miss.
    #[test]
    fn a_first_looks_face_is_never_given_up_for_a_second_look() {
        for luma in [0.5, 5.0, 20.0, 69.9, 70.0, 120.0] {
            assert!(!wants_second(luma, &[face()]), "{luma}");
        }
    }

    #[test]
    fn a_second_look_only_when_the_picture_is_dark_and_no_face_was_found() {
        assert!(wants_second(5.0, &[]));
        assert!(wants_second(69.9, &[]));
        assert!(wants_second(LEAST_LUMA, &[]));
        // Normal light: never, and no lifted picture is made.
        for luma in [70.0, 95.0, 120.0, 200.0] {
            assert!(!wants_second(luma, &[]), "{luma}");
            assert!(lifted(&grey(luma), luma).is_none(), "{luma}");
        }
        // Black: nothing to lift.
        assert!(!wants_second(0.5, &[]));
        assert!(lifted(&grey(0.5), 0.5).is_none());
    }

    #[test]
    fn the_gain_lifts_to_110_and_never_past_eight_times() {
        assert!((gain(55.0) - 2.0).abs() < 1e-6);
        assert!((gain(22.0) - 5.0).abs() < 1e-6);
        assert_eq!(gain(13.75), 8.0);
        assert_eq!(gain(5.0), MOST_GAIN);
        assert_eq!(gain(1.0), MOST_GAIN);
        let up = lifted(&grey(10.0), 10.0).unwrap();
        // 10 times 8, not 110: the cap holds.
        assert_eq!(up.planes[0], 80.0);
        assert_eq!(up.filled, (WIDTH, 240));
    }

    #[test]
    fn a_second_looks_speck_is_not_a_face_and_someone_at_the_desk_is() {
        let mut speck = face();
        speck.height = 11.0;
        let mut desk = face();
        desk.height = 48.0;
        let kept = second_faces(vec![speck, desk], (WIDTH, 240));
        assert_eq!(kept, vec![desk]);
        let mut edge = face();
        edge.height = 0.08 * 240.0;
        assert_eq!(second_faces(vec![edge], (WIDTH, 240)).len(), 1);
    }

    #[test]
    fn a_lifted_picture_stays_whole_numbers_held_at_255_with_its_spare_rows_black() {
        let mut picture = grey(30.0);
        picture.planes[5] = 7.0;
        picture.planes[6] = 200.0;
        let luma = 30.0;
        let up = lifted(&picture, luma).unwrap();
        let by = gain(luma);
        assert_eq!(up.planes[5], (7.0 * by).round());
        assert_eq!(up.planes[6], 255.0);
        assert!(
            up.planes
                .iter()
                .all(|v| v.fract() == 0.0 && (0.0..=255.0).contains(v))
        );
        assert!((0..3).all(|plane| {
            up.planes[plane * WIDTH * HEIGHT + 240 * WIDTH..(plane + 1) * WIDTH * HEIGHT]
                .iter()
                .all(|v| *v == 0.0)
        }));
    }

    #[test]
    fn the_light_is_said_at_once_then_each_second_or_on_a_real_change() {
        assert!(light_due(None, 0, 120.0));
        let said = Some((1_000_000, 100.0));
        assert!(!light_due(said, 1_500_000, 104.0));
        assert!(light_due(said, 2_000_000, 100.0));
        // A fifth of 100 is a real change; less is not.
        assert!(light_due(said, 1_200_000, 79.0));
        assert!(!light_due(said, 1_200_000, 81.0));
        // In the dark a change of three levels is.
        let dark = Some((1_000_000, 8.0));
        assert!(light_due(dark, 1_100_000, 11.0));
        assert!(!light_due(dark, 1_100_000, 10.0));
    }

    #[test]
    fn the_minute_line_counts_dark_looks_and_second_looks_and_names_nobody() {
        let start = Instant::now();
        let mut counts = Counts::new(start);
        counts.looked(120.0);
        counts.looked(12.0);
        counts.looked(8.0);
        counts.second(&Second::Found(1));
        counts.second(&Second::Found(0));
        counts.second(&Second::NotAsked("busy".into()));
        assert_eq!(counts.report(start + Duration::from_secs(30)), None);
        let line = counts.report(start + REPORT_EVERY).unwrap();
        assert_eq!(
            line,
            "dark pictures: 2 of 3 looks under 70 (luma median 12.0); 2 second looks, 1 found a face, not asked: 1 busy"
        );
        // A minute with no dark picture says nothing.
        counts.looked(120.0);
        assert_eq!(counts.report(start + 2 * REPORT_EVERY), None);
    }
}
