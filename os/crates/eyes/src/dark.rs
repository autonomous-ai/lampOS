//! A dark picture (docs/eyes.md, "A dark picture"): in an evening room the
//! camera's own exposure runs out and the picture comes dark, and YuNet,
//! trained on pictures in daylight, misses faces it would find in the same
//! picture brightened. So each look's picture has its light measured, its
//! mean luma ([`luma`]), and the looks take turns ([`Lift`]): after a look
//! that found no face in a dark picture, the next looks at its picture
//! lifted ([`lifted`]), and goes on lifting while that finds a face; one
//! that finds none hands back to the plain picture. Each look is still one
//! detector run, on the NPU or the CPU as before: lamp-npu takes one `faces`
//! run each 100 ms, so a second ask after a miss would only be refused. A
//! plain look's face is never given up for the lift: the lifted picture
//! alone burns out a face lit by a screen in a dark room (MPIIFaceGaze,
//! lamp-vision-evals `data/dim-light-20261215`), so it is only looked at
//! after a miss.
//!
//! The light is also said on `eyes/light` ([`LightOut`],
//! [`pai_msgs::EyesLight`]): once each second of the clock while the eyes
//! look, and at once when it changes much. One number; no picture.
use crate::{
    faces::Face,
    picture::{HEIGHT, Picture, WIDTH},
};
use std::{io, time::Duration, time::Instant};

/// A picture whose mean luma is under this is dark: the camera's exposure
/// holds about 120 in office light, and the misses begin under about 15.
pub const DARK_UNDER: f32 = 70.0;
/// A dark picture is lifted to this mean...
pub const LIFT_TO: f32 = 110.0;
/// ...by at most this much: more only lifts the camera's noise.
pub const MOST_GAIN: f32 = 8.0;
/// Under this the picture is black (the first frame after an open, a
/// covered lens): there is nothing to lift.
pub const LEAST_LUMA: f32 = 1.0;
/// A face a lifted look finds counts only from this share of the picture's
/// height (19 pixels of 240): someone at the desk is about 0.2, and the lift
/// otherwise turns up specks a fifth to a quarter of that, 0.04 to 0.05 tall,
/// in empty dark pictures (lamp-vision-evals `data/dim-light-20261215`).
pub const LIFTED_LEAST_TALL: f32 = 0.08;

/// The picture's mean luma (BT.601: 0.299 red, 0.587 green, 0.114 blue; 0
/// to 255) over the part the frame fills, from every second row and
/// column: a quarter of the cost of every pixel, the same mean within a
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

/// A lifted look's faces that count: those at least [`LIFTED_LEAST_TALL`]
/// of the picture's filled height.
pub fn lifted_faces(found: Vec<Face>, filled: (usize, usize)) -> Vec<Face> {
    let least = LIFTED_LEAST_TALL * filled.1 as f32;
    found
        .into_iter()
        .filter(|face| face.height >= least)
        .collect()
}

/// The picture lifted, or none if it is not dark: every value multiplied by
/// [`gain`], rounded and held at 255, so each stays a whole number from 0
/// to 255 as the NPU's bytes need (`npu::frame_bytes`). The spare rows stay
/// black. One pass makes the copy, each value multiplied, rounded and held
/// (a copy, then a pass over it, took 0.79 ms on lamp-6baf).
pub fn lifted(picture: &Picture, luma: f32) -> Option<Picture> {
    if !is_dark(luma) {
        return None;
    }
    let by = gain(luma);
    let planes = picture
        .planes
        .iter()
        .map(|value| (value * by).round().min(255.0))
        .collect();
    Some(Picture {
        planes,
        filled: picture.filled,
    })
}

/// While a print is due (a recognition check, the sitter's print), a plain
/// look is made at least this often, so the print can be read: a lifted
/// look gives none. While someone is being remembered, every look is plain.
pub const PLAIN_FOR_PRINT_EVERY_US: u64 = 500_000;

/// Whether a print is due before a look, for [`Lift::now`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintDue {
    /// No print is due: the order alone decides.
    No,
    /// A check or the sitter's print is due: a plain look at least each
    /// [`PLAIN_FOR_PRINT_EVERY_US`].
    Soon,
    /// Someone is being remembered: every look plain.
    EveryLook,
}

/// Which picture the next look is made from: the plain one, or, after a
/// look that found no face in a dark picture, the same lifted, kept while it
/// finds a face, unless a print is due. One picture a look, one detector
/// run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lift {
    next: bool,
    /// When the last plain look was made, on the monotonic clock.
    plain_at_us: Option<u64>,
}

impl Lift {
    /// Whether this look, at a picture of this luma, at `now_us`, is made
    /// from the picture lifted: only in the dark, only when the last look
    /// asked, and not when a print is due and a plain look is owed
    /// ([`PrintDue`]): recognition, remembering and the sitter's print wait
    /// for a plain look, never for long.
    pub fn now(&self, luma: f32, due: PrintDue, now_us: u64) -> bool {
        let plain_owed = match due {
            PrintDue::No => false,
            PrintDue::EveryLook => true,
            PrintDue::Soon => self
                .plain_at_us
                .is_none_or(|at| now_us.saturating_sub(at) >= PLAIN_FOR_PRINT_EVERY_US),
        };
        self.next && is_dark(luma) && !plain_owed
    }

    /// The look just made at `now_us`, at this luma, lifted or not, found a
    /// face or none: whether the next is lifted. In normal light, never. A
    /// plain look's face keeps the plain picture; a plain miss in the dark
    /// tries the lift; a lifted face keeps the lift; a lifted miss goes back.
    pub fn looked(&mut self, luma: f32, lifted: bool, found: bool, now_us: u64) {
        if !lifted {
            self.plain_at_us = Some(now_us);
        }
        self.next = is_dark(luma) && (lifted == found);
    }

    /// The camera closed or reopened: the next look is plain.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// One look, as the eyes make it (`main.rs`'s look loop) at `now_us`: at the
/// plain picture, or at it lifted when `lift` asks for it at this luma with
/// this print due, through `find` (the NPU's detector or the CPU's, as for
/// any look). Its faces (a lifted look's held to [`LIFTED_LEAST_TALL`]),
/// and whether it was lifted: a lifted look's faces go to no print, no
/// remembering and no sitter's print (a lifted crop is not the person's
/// face as the prints know it). The order and the counts are kept.
pub fn look<E>(
    picture: &Picture,
    luma: f32,
    due: PrintDue,
    now_us: u64,
    lift: &mut Lift,
    counts: &mut Counts,
    find: impl FnOnce(&Picture) -> Result<Vec<Face>, E>,
) -> (Result<Vec<Face>, E>, bool) {
    let lifted_picture = if lift.now(luma, due, now_us) {
        lifted(picture, luma)
    } else {
        None
    };
    let was_lifted = lifted_picture.is_some();
    let found = find(lifted_picture.as_ref().unwrap_or(picture)).map(|found| {
        if was_lifted {
            lifted_faces(found, picture.filled)
        } else {
            found
        }
    });
    if let Ok(faces) = &found {
        lift.looked(luma, was_lifted, !faces.is_empty(), now_us);
        counts.looked(luma, was_lifted, !faces.is_empty());
    }
    (found, was_lifted)
}

/// What the dark pictures came to, for the journal's minute line: numbers
/// only.
#[derive(Debug)]
pub struct Counts {
    looks: u32,
    dark: u32,
    lumas: Vec<f32>,
    plain_found: u32,
    lifted: u32,
    lifted_found: u32,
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
            plain_found: 0,
            lifted: 0,
            lifted_found: 0,
            said_at: now,
        }
    }

    /// A look was made at a picture of this luma, lifted or not, and found a
    /// face or none.
    pub fn looked(&mut self, luma: f32, lifted: bool, found: bool) {
        self.looks += 1;
        if !is_dark(luma) {
            return;
        }
        self.dark += 1;
        if self.lumas.len() < 1_024 {
            self.lumas.push(luma);
        }
        if lifted {
            self.lifted += 1;
            self.lifted_found += u32::from(found);
        } else {
            self.plain_found += u32::from(found);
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
        Some(format!(
            "dark pictures: {} of {} looks under {DARK_UNDER} (luma median {median:.1}); {} plain, {} found a face; {} lifted, {} found a face",
            counts.dark,
            counts.looks,
            counts.dark - counts.lifted,
            counts.plain_found,
            counts.lifted,
            counts.lifted_found
        ))
    }
}

/// At once when it moves this far from what was last said: a fifth of it,
/// and at least this many levels.
pub const CHANGE_SHARE: f32 = 0.2;
pub const CHANGE_LEAST: f32 = 3.0;

/// Whether the light is due to be said in the clock's second `now_s`, after
/// `said` (the second it was last said in, and what) since the camera
/// opened: the first look, the first look of each new second of the clock,
/// or a real change. Once each second of the clock, not each second since
/// the last: at 3 looks a second, a second since the last fell 1.33 s on
/// about half the times, and one second in seven went without (lamp-6baf,
/// 15 Dec).
pub fn light_due(said: Option<(u64, f32)>, now_s: u64, luma: f32) -> bool {
    match said {
        None => true,
        Some((at_s, last)) => {
            now_s != at_s || (luma - last).abs() >= (CHANGE_SHARE * last).max(CHANGE_LEAST)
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

    /// A look was made at a picture of this luma, at `now_us` (monotonic),
    /// in the clock's second `now_s`: said if due.
    pub fn looked(&mut self, now_us: u64, now_s: u64, luma: f32) -> io::Result<()> {
        if !light_due(self.said, now_s, luma) {
            return Ok(());
        }
        let light = pai_msgs::EyesLight {
            luma: (luma.clamp(0.0, 255.0) * 10.0).round() / 10.0,
        };
        self.out.publish_json(now_us, &light)?;
        self.said = Some((now_s, luma));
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

    /// A plain look's face is never given up for the lift: the next look
    /// stays plain, at any light.
    #[test]
    fn a_plain_looks_face_keeps_the_plain_picture() {
        for luma in [0.5, 5.0, 20.0, 69.9, 70.0, 120.0] {
            let mut lift = Lift::default();
            lift.looked(luma, false, true, 0);
            assert!(!lift.now(luma, PrintDue::No, 0), "{luma}");
        }
    }

    /// The lift is only ever used in a dark picture, after a plain look
    /// found no face; a lifted face keeps it, a lifted miss hands back.
    #[test]
    fn the_lift_comes_only_after_a_dark_miss_and_stays_while_it_finds() {
        let mut lift = Lift::default();
        assert!(!lift.now(20.0, PrintDue::No, 0), "the first look is plain");
        lift.looked(20.0, false, false, 0);
        assert!(
            lift.now(20.0, PrintDue::No, 0),
            "a dark miss: the next is lifted"
        );
        lift.looked(20.0, true, true, 0);
        assert!(
            lift.now(18.0, PrintDue::No, 0),
            "a lifted face keeps the lift"
        );
        lift.looked(18.0, true, false, 0);
        assert!(
            !lift.now(18.0, PrintDue::No, 0),
            "a lifted miss: back to plain"
        );
        lift.looked(18.0, false, false, 0);
        assert!(lift.now(18.0, PrintDue::No, 0));
        // The light comes back: plain at once, whatever was asked.
        assert!(!lift.now(90.0, PrintDue::No, 0));
        lift.looked(90.0, false, false, 0);
        assert!(
            !lift.now(20.0, PrintDue::No, 0),
            "normal light asks no lift"
        );
        // Black: nothing to lift.
        lift.looked(0.5, false, false, 0);
        assert!(!lift.now(0.5, PrintDue::No, 0));
        lift.looked(20.0, false, false, 0);
        lift.reset();
        assert!(
            !lift.now(20.0, PrintDue::No, 0),
            "a closed camera starts plain"
        );
    }

    /// No lifted copy in normal light or for a black picture.
    #[test]
    fn no_lifted_picture_in_normal_light_or_for_black() {
        for luma in [70.0, 95.0, 120.0, 200.0] {
            assert!(lifted(&grey(luma), luma).is_none(), "{luma}");
        }
        assert!(lifted(&grey(0.5), 0.5).is_none());
        assert!(lifted(&grey(69.0), 69.0).is_some());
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
    fn a_lifted_looks_speck_is_not_a_face_and_someone_at_the_desk_is() {
        let mut speck = face();
        speck.height = 11.0;
        let mut desk = face();
        desk.height = 48.0;
        let kept = lifted_faces(vec![speck, desk], (WIDTH, 240));
        assert_eq!(kept, vec![desk]);
        let mut edge = face();
        edge.height = 0.08 * 240.0;
        assert_eq!(lifted_faces(vec![edge], (WIDTH, 240)).len(), 1);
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
    fn the_light_is_said_once_each_second_of_the_clock_or_on_a_real_change() {
        assert!(light_due(None, 0, 120.0));
        let said = Some((1_000, 100.0));
        assert!(!light_due(said, 1_000, 104.0), "the same second");
        assert!(light_due(said, 1_001, 100.0), "the next second");
        // A fifth of 100 is a real change; less is not.
        assert!(light_due(said, 1_000, 79.0));
        assert!(!light_due(said, 1_000, 81.0));
        // In the dark a change of three levels is.
        let dark = Some((1_000, 8.0));
        assert!(light_due(dark, 1_000, 11.0));
        assert!(!light_due(dark, 1_000, 10.0));
    }

    /// A fake detector for the look loop: it sees a face only in a picture
    /// whose mean is at least `needs`, and says which picture it was given.
    fn sees_from(
        needs: f32,
        given: &std::cell::RefCell<Vec<f32>>,
    ) -> impl Fn(&Picture) -> Result<Vec<Face>, ()> + '_ {
        move |picture: &Picture| {
            let mean = luma(picture);
            given.borrow_mut().push(mean);
            Ok(if mean >= needs {
                vec![face()]
            } else {
                Vec::new()
            })
        }
    }

    /// The look loop's wiring (`look`), with a fake detector: a dark sitter
    /// the plain picture misses is found from the next look on, by the
    /// lift, and kept; the plain picture is what a face found plain keeps;
    /// normal light never asks for a lift; one detector run a look.
    #[test]
    fn the_look_loop_lifts_after_a_dark_miss_and_keeps_what_finds() {
        let start = Instant::now();
        let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
        let given = std::cell::RefCell::new(Vec::new());
        let dark = grey(12.0);
        let light = luma(&dark);
        // A detector that needs a mean of 60: the plain dark picture is not
        // enough, the lifted one (12 times 8, 96) is.
        let find = sees_from(60.0, &given);
        let (first, lifted_look) =
            look(&dark, light, PrintDue::No, 0, &mut lift, &mut counts, &find);
        assert_eq!(
            (first.unwrap().len(), lifted_look),
            (0, false),
            "the first look is plain"
        );
        let (second, lifted_look) =
            look(&dark, light, PrintDue::No, 0, &mut lift, &mut counts, &find);
        assert_eq!(
            (second.unwrap().len(), lifted_look),
            (1, true),
            "the next is lifted, and finds"
        );
        let (third, lifted_look) =
            look(&dark, light, PrintDue::No, 0, &mut lift, &mut counts, &find);
        assert_eq!(
            (third.unwrap().len(), lifted_look),
            (1, true),
            "and stays lifted"
        );
        assert_eq!(given.borrow().len(), 3, "one detector run a look");
        assert!(
            given.borrow()[1] > 90.0,
            "the lifted picture went to the detector"
        );
        // A screen-lit face the lift would burn: found plain, it stays plain.
        let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
        let given = std::cell::RefCell::new(Vec::new());
        let find = sees_from(10.0, &given);
        for _ in 0..3 {
            let (found, lifted_look) =
                look(&dark, light, PrintDue::No, 0, &mut lift, &mut counts, &find);
            assert_eq!((found.unwrap().len(), lifted_look), (1, false));
        }
        // Normal light: plain, whatever the detector finds.
        let bright = grey(120.0);
        let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
        let given = std::cell::RefCell::new(Vec::new());
        let find = sees_from(255.0, &given);
        for _ in 0..3 {
            let (_, lifted_look) = look(
                &bright,
                120.0,
                PrintDue::No,
                0,
                &mut lift,
                &mut counts,
                &find,
            );
            assert!(!lifted_look);
        }
        // A detector error leaves the order where it was.
        let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
        let _ = look(
            &dark,
            light,
            PrintDue::No,
            0,
            &mut lift,
            &mut counts,
            |_| Ok::<_, ()>(Vec::new()),
        );
        let (failed, lifted_look) = look(
            &dark,
            light,
            PrintDue::No,
            0,
            &mut lift,
            &mut counts,
            |_| Err::<Vec<Face>, _>(()),
        );
        assert!(failed.is_err() && lifted_look);
        assert!(
            lift.now(light, PrintDue::No, 0),
            "still asking for the lift"
        );
    }

    /// A print due waits for a plain look, never for long: while one is due
    /// a plain look comes at least each half second, and every look is
    /// plain while someone is being remembered; the lift goes on between.
    #[test]
    fn a_print_due_gets_a_plain_look_and_the_lift_goes_on_between() {
        let mut lift = Lift::default();
        lift.looked(12.0, false, false, 0);
        lift.looked(12.0, true, true, 100_000);
        assert!(lift.now(12.0, PrintDue::No, 200_000), "nothing due: lifted");
        assert!(
            lift.now(12.0, PrintDue::Soon, 400_000),
            "a plain look 0.4 s ago"
        );
        assert!(
            !lift.now(12.0, PrintDue::Soon, 500_000),
            "half a second on: plain"
        );
        assert!(
            !lift.now(12.0, PrintDue::EveryLook, 200_000),
            "remembering: plain"
        );
        // The plain look misses in the dark: the next is lifted again, and
        // the one after that waits half a second for another plain try.
        lift.looked(12.0, false, false, 500_000);
        assert!(lift.now(12.0, PrintDue::Soon, 750_000));
        lift.looked(12.0, true, true, 750_000);
        assert!(lift.now(12.0, PrintDue::Soon, 900_000));
        assert!(!lift.now(12.0, PrintDue::Soon, 1_000_000));
        // A plain face keeps the plain picture, due or not.
        lift.looked(12.0, false, true, 1_000_000);
        assert!(!lift.now(12.0, PrintDue::No, 1_250_000));
        // A fresh order owes a plain look at once.
        let mut fresh = Lift::default();
        fresh.looked(12.0, true, true, 0);
        assert!(
            !fresh.now(12.0, PrintDue::Soon, 100_000),
            "no plain look yet"
        );
        fresh.reset();
        assert_eq!(fresh, Lift::default());
    }

    /// The look loop with a print due: the plain picture goes to the
    /// detector even after a lifted face.
    #[test]
    fn the_look_loop_makes_a_due_look_plain() {
        let start = Instant::now();
        let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
        let dark = grey(12.0);
        let light = luma(&dark);
        let given = std::cell::RefCell::new(Vec::new());
        let find = sees_from(60.0, &given);
        let _ = look(&dark, light, PrintDue::No, 0, &mut lift, &mut counts, &find);
        let (_, lifted_look) = look(
            &dark,
            light,
            PrintDue::No,
            250_000,
            &mut lift,
            &mut counts,
            &find,
        );
        assert!(lifted_look);
        let (found, lifted_look) = look(
            &dark,
            light,
            PrintDue::Soon,
            500_000,
            &mut lift,
            &mut counts,
            &find,
        );
        assert!(
            !lifted_look && found.unwrap().is_empty(),
            "due: plain, and the dark face is missed"
        );
        let (found, lifted_look) = look(
            &dark,
            light,
            PrintDue::Soon,
            750_000,
            &mut lift,
            &mut counts,
            &find,
        );
        assert!(
            lifted_look && found.unwrap().len() == 1,
            "between plain tries: lifted, and found"
        );
    }

    /// A lifted look's speck is no face for the look loop either.
    #[test]
    fn the_look_loop_drops_a_lifted_speck() {
        let start = Instant::now();
        let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
        let dark = grey(12.0);
        let light = luma(&dark);
        let _ = look(
            &dark,
            light,
            PrintDue::No,
            0,
            &mut lift,
            &mut counts,
            |_| Ok::<_, ()>(Vec::new()),
        );
        let mut speck = face();
        speck.height = 10.0;
        let (found, lifted_look) = look(
            &dark,
            light,
            PrintDue::No,
            0,
            &mut lift,
            &mut counts,
            |_| Ok::<_, ()>(vec![speck]),
        );
        assert!(lifted_look && found.unwrap().is_empty());
        assert!(
            !lift.now(light, PrintDue::No, 0),
            "a lifted look that found only a speck hands back"
        );
    }

    #[test]
    fn the_minute_line_counts_dark_looks_plain_and_lifted_and_names_nobody() {
        let start = Instant::now();
        let mut counts = Counts::new(start);
        counts.looked(120.0, false, true);
        counts.looked(12.0, false, false);
        counts.looked(12.0, true, true);
        counts.looked(8.0, true, false);
        assert_eq!(counts.report(start + Duration::from_secs(30)), None);
        let line = counts.report(start + REPORT_EVERY).unwrap();
        assert_eq!(
            line,
            "dark pictures: 3 of 4 looks under 70 (luma median 12.0); 1 plain, 0 found a face; 2 lifted, 1 found a face"
        );
        // A minute with no dark picture says nothing.
        counts.looked(120.0, false, true);
        assert_eq!(counts.report(start + 2 * REPORT_EVERY), None);
    }

    /// The light said on eyes/light, as the eyes say it: at the first look,
    /// rounded to a tenth, then not again within the clock's second unless
    /// it moves much, and nothing when the camera closes (the last runs out).
    #[test]
    fn the_light_is_said_on_the_bus() {
        let directory = std::env::temp_dir().join(format!(
            "lamp-eyes-light-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let bus = pai_bus::Bus::new(directory.join("bus")).unwrap();
        let said = || {
            pai_msgs::EyesLight::luma_in(bus.latest(pai_msgs::EyesLight::TOPIC).unwrap().as_ref())
        };
        let mut out = LightOut::on(&bus).unwrap();
        assert_eq!(said(), None);
        let at = pai_ipc::monotonic_us();
        out.looked(at, 5_000, 23.46).unwrap();
        assert_eq!(said(), Some(23.5));
        out.looked(at + 200_000, 5_000, 24.0).unwrap();
        assert_eq!(
            said(),
            Some(23.5),
            "within the clock's second, a small change waits"
        );
        out.looked(at + 300_000, 5_000, 12.0).unwrap();
        assert_eq!(said(), Some(12.0), "a real change at once");
        out.looked(at + 400_000, 5_001, 12.5).unwrap();
        assert_eq!(said(), Some(12.5), "the next second of the clock");
        out.closed();
        assert_eq!(said(), Some(12.5), "said until it runs out");
        out.looked(at + 500_000, 5_001, 12.4).unwrap();
        assert_eq!(said(), Some(12.4), "the first look after an open, at once");
        drop(out);
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
