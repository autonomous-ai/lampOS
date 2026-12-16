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
//! A lifted look's picture is made from the frame at its own size by area
//! means ([`AreaMeans`]): each of its pixels the mean of the frame's pixels
//! it covers, 16 of a 1280x960 frame, in place of the one the plain picture
//! samples, so the gain multiplies the mean rather than one pixel's noise.
//!
//! The light is also said on `eyes/light` ([`LightOut`],
//! [`pai_msgs::EyesLight`]): once each second of the clock while the eyes
//! look, and at once when it changes much. One number; no picture.
use crate::{
    faces::Face,
    picture::{Frame, HEIGHT, Picture, WIDTH},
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

/// [`lifted`], with the picture made by area means from `frame`, the frame
/// at its own size that `picture` was shrunk from (`Picture::from_jpeg_full`):
/// each pixel the mean of the frame's pixels it covers (4 by 4 of a 1280x960
/// frame), times [`gain`] of the plain picture's `luma`, rounded and held at
/// 255. No frame, or one not larger than the picture (a 320x240 camera): the
/// plain picture lifted. A new picture each call; the look loop reuses
/// [`AreaMeans`]' instead.
pub fn lifted_from(frame: Option<&Frame>, picture: &Picture, luma: f32) -> Option<Picture> {
    AreaMeans::default().lifted(frame, picture, luma).cloned()
}

/// A lifted look's picture made by area means ([`lifted_from`]), into
/// buffers kept from one lifted look to the next: the picture's planes
/// (1 MB), the frame's row sums, and each picture column's span in the
/// frame, worked out again only when the sizes change.
#[derive(Debug, Default)]
pub struct AreaMeans {
    picture: Option<Picture>,
    sums: Vec<u32>,
    /// For the sizes of the last frame and picture: each picture column's
    /// first frame column, its last plus one, and 1 / its width.
    columns: Vec<(usize, usize, f32)>,
    sized: (usize, usize),
}

impl AreaMeans {
    /// The lifted picture, as [`lifted_from`] makes it, or none if `luma`
    /// is not dark.
    pub fn lifted(
        &mut self,
        frame: Option<&Frame>,
        picture: &Picture,
        luma: f32,
    ) -> Option<&Picture> {
        if !is_dark(luma) {
            return None;
        }
        let by = gain(luma);
        let (fw, fh) = picture.filled;
        let plane = WIDTH * HEIGHT;
        let out = self.picture.get_or_insert_with(|| Picture {
            planes: vec![0.0; 3 * plane],
            filled: (0, 0),
        });
        if out.planes.len() != 3 * plane {
            out.planes = vec![0.0; 3 * plane];
        }
        // Only the filled part is written below; the rest stays black.
        if out.filled != picture.filled {
            out.planes.fill(0.0);
            out.filled = picture.filled;
        }
        let usable = frame.filter(|frame| {
            frame.width > fw
                && frame.height > fh
                && fw <= WIDTH
                && fh <= HEIGHT
                && frame.rgb.len() == frame.width * frame.height * 3
        });
        let Some(frame) = usable else {
            // The plain picture lifted, as `lifted` makes it.
            for (to, from) in out.planes.iter_mut().zip(&picture.planes) {
                *to = (from * by).round().min(255.0);
            }
            return self.picture.as_ref();
        };
        if self.sized != (frame.width, fw) {
            self.columns = (0..fw)
                .map(|x| {
                    let x0 = x * frame.width / fw;
                    let x1 = ((x + 1) * frame.width / fw).max(x0 + 1);
                    (x0, x1, 1.0 / (x1 - x0) as f32)
                })
                .collect();
            self.sized = (frame.width, fw);
        }
        let row_bytes = frame.width * 3;
        self.sums.resize(row_bytes, 0);
        for y in 0..fh {
            let y0 = y * frame.height / fh;
            let y1 = ((y + 1) * frame.height / fh).max(y0 + 1);
            // The frame's rows that make this picture row, summed: red,
            // green and blue of each of its columns.
            self.sums.fill(0);
            for row in frame.rgb[y0 * row_bytes..y1 * row_bytes].chunks_exact(row_bytes) {
                for (sum, value) in self.sums.iter_mut().zip(row.iter()) {
                    *sum += u32::from(*value);
                }
            }
            let row_scale = by / (y1 - y0) as f32;
            for (x, &(x0, x1, per_column)) in self.columns.iter().enumerate() {
                let mut rgb = [0u32; 3];
                for column in self.sums[x0 * 3..x1 * 3].chunks_exact(3) {
                    rgb[0] += column[0];
                    rgb[1] += column[1];
                    rgb[2] += column[2];
                }
                let scale = row_scale * per_column;
                let at = y * WIDTH + x;
                out.planes[at] = (rgb[2] as f32 * scale).round().min(255.0);
                out.planes[plane + at] = (rgb[1] as f32 * scale).round().min(255.0);
                out.planes[2 * plane + at] = (rgb[0] as f32 * scale).round().min(255.0);
            }
        }
        self.picture.as_ref()
    }
}

/// While a print is due (a recognition check, the sitter's print) and the
/// lift is on, a plain look is tried this long after the last plain look,
/// so the print can be read: a lifted look gives none. The lift is on only
/// after a plain look missed in the dark, and the look after a plain miss
/// is always lifted. A try that misses while the lift follows a face is
/// passed over ([`Made::PrintTryMissed`]): the body's gaze is never told
/// "no face" for it. After a missed try the wait doubles to
/// [`PLAIN_TRY_MOST_US`], so in a room where only the lift finds the face
/// the gaze gets three sights in four looks; a plain look that finds the
/// face starts again from half a second. Spaced half a second, the name
/// lapses about as on the base; 1 or 2 s apart, longer, with the same
/// seconds seen. A back-off to 2 s lapsed it longer still where the plain
/// picture finds the face now and then, and to 1 s about as the base
/// (lamp-vision-evals `data/dim-light-20261215`).
pub const PLAIN_TRY_EVERY_US: u64 = 500_000;
/// The longest wait between plain tries, after missed ones.
pub const PLAIN_TRY_MOST_US: u64 = 1_000_000;

/// Whether a print is due before a look, for [`Lift::now`] ([`print_due`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintDue {
    /// No print is due: the order alone decides.
    No,
    /// A check or the sitter's print is due: a plain try
    /// [`PLAIN_TRY_EVERY_US`] after the last plain look, longer after
    /// missed tries.
    Soon,
    /// Someone is being remembered: every look plain.
    EveryLook,
}

/// The recognition state that asks for prints (`main.rs`'s `Who`), as
/// [`print_due`] reads it before a look.
#[derive(Debug)]
pub struct Asking<'a> {
    /// Someone is being remembered.
    pub taking: bool,
    /// When the last check was made.
    pub looked_for: Option<Instant>,
    /// Newly seen faces, with the last look's near face.
    pub new_face: &'a crate::who::NewFace,
    /// The hold is unsure (`who::Held::unsure`).
    pub unsure: bool,
    /// `LAMP_FACE_REFOUND` is on.
    pub refound: bool,
    /// The passing ids a print was read for.
    pub printed: &'a std::collections::VecDeque<String>,
}

/// Whether the next look owes a print, from what was known after the last
/// look: the same asks the look loop makes after a look
/// (`who::recognise_due_near`, `who::NewFace::due`,
/// `who::recognise_due_unsure`, and someone being remembered), with the last
/// look's near face for this one's, and the sitter's print
/// (`activity::Judge::print_wanted`).
pub fn print_due(asking: Option<&Asking<'_>>, sitter_print: bool, now: Instant) -> PrintDue {
    if let Some(asking) = asking {
        if asking.taking {
            return PrintDue::EveryLook;
        }
        let near = asking.new_face.last_near();
        if crate::who::recognise_due_near(
            asking.looked_for,
            false,
            now,
            asking.refound,
            near.flatten(),
            asking.printed,
        ) || asking.new_face.due(asking.looked_for, now)
            || crate::who::recognise_due_unsure(
                asking.looked_for,
                asking.unsure,
                near.is_some(),
                now,
            )
        {
            return PrintDue::Soon;
        }
    }
    if sitter_print {
        PrintDue::Soon
    } else {
        PrintDue::No
    }
}

/// What a look was made from, and whether what it found is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// The plain picture.
    Plain,
    /// The picture lifted: its faces give no print.
    Lifted,
    /// The plain picture, for a print, while the lift was following a face,
    /// and it found none in the dark. The plain picture was too dark to
    /// tell, which is no sign that the face has gone. The look is passed
    /// over, as a frame not read: no "no face" to the body's gaze, no miss
    /// for the hold, no sitter lost. The next look is lifted, however long
    /// it is in coming.
    PrintTryMissed,
}

/// What a look found, as the look loop takes it ([`Dark::look`]).
#[derive(Debug, PartialEq)]
pub enum Looked {
    /// The plain picture's faces, perhaps none: told as any look's.
    Plain(Vec<Face>),
    /// The lifted picture's faces, perhaps none: told, but no print from
    /// them.
    Lifted(Vec<Face>),
    /// A plain try that missed while the lift followed a face
    /// ([`Made::PrintTryMissed`]): nothing to tell, so it carries no faces.
    PassedOver,
}

/// The look loop's dark pictures: the order of plain and lifted looks, and
/// the minute's counts.
#[derive(Debug)]
pub struct Dark {
    pub lift: Lift,
    pub counts: Counts,
    /// The lifted picture's buffers, kept from one lifted look to the next.
    pub area: AreaMeans,
}

impl Dark {
    pub fn new(now: Instant) -> Self {
        Self {
            lift: Lift::default(),
            counts: Counts::new(now),
            area: AreaMeans::default(),
        }
    }

    /// One look, as the look loop makes it, at `at` (the same moment on
    /// both clocks): what asks for a print ([`print_due`] from `asking` and
    /// `sitter_print`), then [`look`] through `find`, and what it found as
    /// the loop takes it ([`Looked`]).
    pub fn look<E>(
        &mut self,
        picture: &Picture,
        luma: f32,
        asking: Option<&Asking<'_>>,
        sitter_print: bool,
        at: (Instant, u64),
        find: impl FnOnce(&Picture) -> Result<Vec<Face>, E>,
    ) -> Result<Looked, E> {
        self.look_with(picture, None, luma, asking, sitter_print, at, find)
    }

    /// [`Dark::look`], a lifted look's picture made from `frame`
    /// ([`lifted_from`]).
    #[allow(clippy::too_many_arguments)]
    pub fn look_with<E>(
        &mut self,
        picture: &Picture,
        frame: Option<&Frame>,
        luma: f32,
        asking: Option<&Asking<'_>>,
        sitter_print: bool,
        at: (Instant, u64),
        find: impl FnOnce(&Picture) -> Result<Vec<Face>, E>,
    ) -> Result<Looked, E> {
        let due = print_due(asking, sitter_print, at.0);
        let (found, made) = look_with(
            picture,
            frame.map(|frame| (frame, &mut self.area)),
            luma,
            due,
            at.1,
            &mut self.lift,
            &mut self.counts,
            find,
        );
        found.map(|faces| match made {
            Made::Plain => Looked::Plain(faces),
            Made::Lifted => Looked::Lifted(faces),
            Made::PrintTryMissed => Looked::PassedOver,
        })
    }
}

/// Which picture the next look is made from: the plain one, or, after a
/// look that found no face in a dark picture, the same lifted, kept while it
/// finds a face, unless a print is due. One picture a look, one detector
/// run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lift {
    next: bool,
    /// The last look was lifted and found a face.
    following: bool,
    /// When the last plain look was made, on the monotonic clock.
    plain_at_us: Option<u64>,
    /// The last look was plain and missed in the dark: the next is lifted,
    /// whatever print is due and however late it comes.
    plain_missed: bool,
    /// Plain tries in a row that missed while the lift followed a face.
    missed_tries: u32,
}

impl Lift {
    /// Whether this look, at a picture of this luma, at `now_us`, is made
    /// from the picture lifted: only in the dark, only when the last look
    /// asked, and not when a print is due and a plain look is owed
    /// ([`PrintDue`]): recognition, remembering and the sitter's print wait
    /// for a plain look, never for long.
    pub fn now(&self, luma: f32, due: PrintDue, now_us: u64) -> bool {
        self.next && is_dark(luma) && !self.plain_owed(due, now_us)
    }

    fn plain_owed(&self, due: PrintDue, now_us: u64) -> bool {
        match due {
            PrintDue::No => false,
            PrintDue::EveryLook => true,
            PrintDue::Soon => {
                !self.plain_missed
                    && self
                        .plain_at_us
                        .is_none_or(|at| now_us.saturating_sub(at) >= self.plain_try_wait_us())
            }
        }
    }

    /// How long after the last plain look the next plain try comes: half a
    /// second, doubled for each missed try in a row, up to
    /// [`PLAIN_TRY_MOST_US`] (1 s, so one doubling).
    fn plain_try_wait_us(&self) -> u64 {
        (PLAIN_TRY_EVERY_US << self.missed_tries.min(8)).min(PLAIN_TRY_MOST_US)
    }

    /// The look just made at `now_us`, at this luma, lifted or not, found a
    /// face or none: whether the next is lifted. In normal light, never. A
    /// plain look's face keeps the plain picture; a plain miss in the dark
    /// tries the lift; a lifted face keeps the lift; a lifted miss goes back.
    pub fn looked(&mut self, luma: f32, lifted: bool, found: bool, now_us: u64) {
        if !lifted {
            self.plain_at_us = Some(now_us);
            if found {
                self.missed_tries = 0;
            }
        }
        self.plain_missed = !lifted && !found && is_dark(luma);
        self.following = lifted && found;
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
/// and what it was made from ([`Made`]): a lifted look's faces go to no
/// print, no remembering and no sitter's print (a lifted crop is not the
/// person's face as the prints know it), and a plain look for a print that
/// misses while the lift follows a face is passed over. The order and the
/// counts are kept.
pub fn look<E>(
    picture: &Picture,
    luma: f32,
    due: PrintDue,
    now_us: u64,
    lift: &mut Lift,
    counts: &mut Counts,
    find: impl FnOnce(&Picture) -> Result<Vec<Face>, E>,
) -> (Result<Vec<Face>, E>, Made) {
    look_with(picture, None, luma, due, now_us, lift, counts, find)
}

/// [`look`], a lifted look's picture made from `frame` by area means, into
/// its buffers ([`AreaMeans::lifted`]).
#[allow(clippy::too_many_arguments)]
pub fn look_with<E>(
    picture: &Picture,
    frame: Option<(&Frame, &mut AreaMeans)>,
    luma: f32,
    due: PrintDue,
    now_us: u64,
    lift: &mut Lift,
    counts: &mut Counts,
    find: impl FnOnce(&Picture) -> Result<Vec<Face>, E>,
) -> (Result<Vec<Face>, E>, Made) {
    let print_try = lift.following && lift.next && is_dark(luma) && lift.plain_owed(due, now_us);
    let made_plainly;
    let lifted_picture = if lift.now(luma, due, now_us) {
        match frame {
            Some((frame, area)) => area.lifted(Some(frame), picture, luma),
            None => {
                made_plainly = lifted(picture, luma);
                made_plainly.as_ref()
            }
        }
    } else {
        None
    };
    let was_lifted = lifted_picture.is_some();
    let found = find(lifted_picture.unwrap_or(picture)).map(|found| {
        if was_lifted {
            lifted_faces(found, picture.filled)
        } else {
            found
        }
    });
    let mut made = if was_lifted {
        Made::Lifted
    } else {
        Made::Plain
    };
    if let Ok(faces) = &found {
        if print_try && faces.is_empty() {
            made = Made::PrintTryMissed;
            lift.missed_tries = lift.missed_tries.saturating_add(1);
        }
        lift.looked(luma, was_lifted, !faces.is_empty(), now_us);
        counts.looked(luma, was_lifted, !faces.is_empty());
    }
    (found, made)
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
        let (first, made) = look(&dark, light, PrintDue::No, 0, &mut lift, &mut counts, &find);
        assert_eq!(
            (first.unwrap().len(), made),
            (0, Made::Plain),
            "the first look is plain"
        );
        let (second, made) = look(&dark, light, PrintDue::No, 0, &mut lift, &mut counts, &find);
        assert_eq!(
            (second.unwrap().len(), made),
            (1, Made::Lifted),
            "the next is lifted, and finds"
        );
        let (third, made) = look(&dark, light, PrintDue::No, 0, &mut lift, &mut counts, &find);
        assert_eq!(
            (third.unwrap().len(), made),
            (1, Made::Lifted),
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
            let (found, made) = look(&dark, light, PrintDue::No, 0, &mut lift, &mut counts, &find);
            assert_eq!((found.unwrap().len(), made), (1, Made::Plain));
        }
        // Normal light: plain, whatever the detector finds.
        let bright = grey(120.0);
        let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
        let given = std::cell::RefCell::new(Vec::new());
        let find = sees_from(255.0, &given);
        for _ in 0..3 {
            let (_, made) = look(
                &bright,
                120.0,
                PrintDue::No,
                0,
                &mut lift,
                &mut counts,
                &find,
            );
            assert_eq!(made, Made::Plain);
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
        let (failed, made) = look(
            &dark,
            light,
            PrintDue::No,
            0,
            &mut lift,
            &mut counts,
            |_| Err::<Vec<Face>, _>(()),
        );
        assert!(failed.is_err() && made == Made::Lifted);
        assert!(
            lift.now(light, PrintDue::No, 0),
            "still asking for the lift"
        );
    }

    /// A print due gets a plain look half a second after the last plain
    /// one, and the lift goes on between; while someone is being
    /// remembered, every look is plain.
    #[test]
    fn a_print_due_gets_a_plain_look_each_half_second_and_the_lift_goes_on_between() {
        let mut lift = Lift::default();
        lift.looked(12.0, false, false, 0);
        lift.looked(12.0, true, true, 250_000);
        assert!(lift.now(12.0, PrintDue::No, 500_000), "nothing due: lifted");
        assert!(
            lift.now(12.0, PrintDue::Soon, 400_000),
            "a plain miss 0.4 s ago: lifted"
        );
        assert!(
            !lift.now(12.0, PrintDue::Soon, 500_000),
            "half a second after it: plain"
        );
        assert!(
            !lift.now(12.0, PrintDue::EveryLook, 500_000),
            "remembering: plain"
        );
        // A plain face keeps the plain picture, due or not.
        lift.looked(12.0, false, true, 2_000_000);
        assert!(!lift.now(12.0, PrintDue::No, 2_250_000));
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

    /// In a room where only the lift finds the face, with a print always
    /// due (an unsure hold, the sitter's print wanted), each plain try that
    /// misses is passed over, never a "no face" for the body's gaze, and the
    /// tries back off from half a second to 1 s: the face is found in three
    /// looks of four.
    #[test]
    fn with_a_print_always_due_the_lift_follows_in_runs_and_a_missed_try_is_passed_over() {
        let start = Instant::now();
        let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
        let dark = grey(12.0);
        let light = luma(&dark);
        let given = std::cell::RefCell::new(Vec::new());
        let find = sees_from(60.0, &given);
        let mut made_all = Vec::new();
        for n in 0..60u64 {
            let (found, made) = look(
                &dark,
                light,
                PrintDue::Soon,
                n * 250_000,
                &mut lift,
                &mut counts,
                &find,
            );
            assert_eq!(found.unwrap().is_empty(), made != Made::Lifted, "look {n}");
            made_all.push(made);
        }
        assert_eq!(made_all[0], Made::Plain, "the first look is plain");
        let tries: Vec<usize> = (1..made_all.len())
            .filter(|&n| made_all[n] != Made::Lifted)
            .collect();
        assert!(
            tries.iter().all(|&n| made_all[n] == Made::PrintTryMissed),
            "{made_all:?}"
        );
        assert_eq!(
            tries,
            (2..60).step_by(4).collect::<Vec<_>>(),
            "plain tries 0.5, then 1 s apart"
        );
        // A plain try that finds the face keeps the plain picture.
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
        let _ = look(
            &dark,
            light,
            PrintDue::No,
            250_000,
            &mut lift,
            &mut counts,
            |_| Ok::<_, ()>(vec![face()]),
        );
        let (found, made) = look(
            &dark,
            light,
            PrintDue::Soon,
            2_000_000,
            &mut lift,
            &mut counts,
            |_| Ok::<_, ()>(vec![face()]),
        );
        assert_eq!((found.unwrap().len(), made), (1, Made::Plain));
        assert!(!lift.now(light, PrintDue::No, 2_250_000));
        // A plain miss that follows no lifted face is a plain miss, told.
        let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
        let (_, made) = look(
            &dark,
            light,
            PrintDue::Soon,
            0,
            &mut lift,
            &mut counts,
            |_| Ok::<_, ()>(Vec::new()),
        );
        assert_eq!(made, Made::Plain);
        // While someone is being remembered: every look plain; the first
        // miss after a lifted face is passed over, the next are told.
        let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
        let _ = look(&dark, light, PrintDue::No, 0, &mut lift, &mut counts, &find);
        let _ = look(
            &dark,
            light,
            PrintDue::No,
            250_000,
            &mut lift,
            &mut counts,
            &find,
        );
        let made: Vec<Made> = (2..5u64)
            .map(|n| {
                look(
                    &dark,
                    light,
                    PrintDue::EveryLook,
                    n * 250_000,
                    &mut lift,
                    &mut counts,
                    &find,
                )
                .1
            })
            .collect();
        assert_eq!(made, vec![Made::PrintTryMissed, Made::Plain, Made::Plain]);
    }

    /// What asks for a print before a look: someone being remembered, a
    /// check each 2 s, a newly seen face, an unsure hold with a near face,
    /// a re-found id not printed (with `LAMP_FACE_REFOUND`), the sitter's
    /// print; and nothing else.
    #[test]
    fn a_print_is_due_for_each_ask_the_look_loop_makes() {
        use crate::who::NewFace;
        use std::collections::VecDeque;
        let now = Instant::now() + Duration::from_secs(10);
        let ago = |ms: u64| now.checked_sub(Duration::from_millis(ms));
        fn asking<'a>(
            looked_for: Option<Instant>,
            new_face: &'a NewFace,
            unsure: bool,
            refound: bool,
            printed: &'a VecDeque<String>,
        ) -> Asking<'a> {
            Asking {
                taking: false,
                looked_for,
                new_face,
                unsure,
                refound,
                printed,
            }
        }
        let (none, nothing) = (&NewFace::default(), &VecDeque::new());
        assert_eq!(print_due(None, false, now), PrintDue::No);
        assert_eq!(
            print_due(None, true, now),
            PrintDue::Soon,
            "the sitter's print"
        );
        let quiet = asking(ago(100), none, false, false, nothing);
        assert_eq!(print_due(Some(&quiet), false, now), PrintDue::No);
        assert_eq!(print_due(Some(&quiet), true, now), PrintDue::Soon);
        let taking = Asking {
            taking: true,
            ..asking(ago(100), none, false, false, nothing)
        };
        assert_eq!(print_due(Some(&taking), false, now), PrintDue::EveryLook);
        let cadence = asking(ago(2_000), none, false, false, nothing);
        assert_eq!(
            print_due(Some(&cadence), false, now),
            PrintDue::Soon,
            "2 s on"
        );
        let never = asking(None, none, false, false, nothing);
        assert_eq!(
            print_due(Some(&never), false, now),
            PrintDue::Soon,
            "never checked"
        );
        // A newly seen face while a name is held.
        let mut new = NewFace::default();
        new.looked(Some((Some("f1"), 100.0, 40.0)), true);
        let new = &new;
        assert_eq!(
            print_due(
                Some(&asking(ago(600), new, false, false, nothing)),
                false,
                now
            ),
            PrintDue::Soon
        );
        assert_eq!(
            print_due(
                Some(&asking(ago(100), new, false, false, nothing)),
                false,
                now
            ),
            PrintDue::No
        );
        // An unsure hold, with a near face at the last look only.
        let mut seen = NewFace::default();
        seen.looked(Some((Some("f1"), 100.0, 40.0)), false);
        let seen = &seen;
        assert_eq!(
            print_due(
                Some(&asking(ago(600), seen, true, false, nothing)),
                false,
                now
            ),
            PrintDue::Soon
        );
        assert_eq!(
            print_due(
                Some(&asking(ago(600), none, true, false, nothing)),
                false,
                now
            ),
            PrintDue::No,
            "unsure, nobody near"
        );
        // A re-found id with no print read, with LAMP_FACE_REFOUND on.
        assert_eq!(
            print_due(
                Some(&asking(ago(600), seen, false, true, nothing)),
                false,
                now
            ),
            PrintDue::Soon
        );
        assert_eq!(
            print_due(
                Some(&asking(ago(600), seen, false, false, nothing)),
                false,
                now
            ),
            PrintDue::No,
            "refound off"
        );
        let read = &VecDeque::from(["f1".to_owned()]);
        assert_eq!(
            print_due(Some(&asking(ago(600), seen, false, true, read)), false, now),
            PrintDue::No,
            "its print read"
        );
    }

    /// The look after a plain miss in the dark is lifted however late it
    /// comes: a look that waited (Light-ASD's read, `LAMP_EYES_ASD_LOOK_WAITS`)
    /// never turns a passed-over try into a told "no face".
    #[test]
    fn the_look_after_a_plain_miss_is_lifted_however_late() {
        let start = Instant::now();
        let dark = grey(12.0);
        let light = luma(&dark);
        let given = std::cell::RefCell::new(Vec::new());
        let find = sees_from(60.0, &given);
        let made_at = |times: &[u64]| {
            let (mut lift, mut counts) = (Lift::default(), Counts::new(start));
            times
                .iter()
                .map(|&at| {
                    look(
                        &dark,
                        light,
                        PrintDue::Soon,
                        at,
                        &mut lift,
                        &mut counts,
                        &find,
                    )
                    .1
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            made_at(&[0, 250_000, 500_000, 1_100_000]),
            vec![
                Made::Plain,
                Made::Lifted,
                Made::PrintTryMissed,
                Made::Lifted
            ]
        );
        let slow: Vec<u64> = (0..9).map(|n| n * 600_000).collect();
        assert_eq!(
            made_at(&slow),
            vec![
                Made::Plain,
                Made::Lifted,
                Made::PrintTryMissed,
                Made::Lifted,
                Made::PrintTryMissed,
                Made::Lifted,
                Made::PrintTryMissed,
                Made::Lifted,
                Made::PrintTryMissed,
            ],
            "looks 600 ms apart"
        );
        let mut lift = Lift::default();
        lift.looked(12.0, false, false, 0);
        assert!(
            lift.now(12.0, PrintDue::Soon, 5_000_000),
            "5 s later, still lifted"
        );
        assert!(
            !lift.now(12.0, PrintDue::EveryLook, 5_000_000),
            "remembering: plain"
        );
    }

    /// The back-off starts again once a plain look finds the face.
    #[test]
    fn a_plain_face_starts_the_back_off_again() {
        let mut lift = Lift {
            missed_tries: 1,
            ..Lift::default()
        };
        assert_eq!(lift.plain_try_wait_us(), 1_000_000);
        lift.missed_tries = 3;
        assert_eq!(lift.plain_try_wait_us(), PLAIN_TRY_MOST_US);
        lift.looked(12.0, false, true, 0);
        assert_eq!(lift.plain_try_wait_us(), PLAIN_TRY_EVERY_US);
        lift.missed_tries = 40;
        assert_eq!(lift.plain_try_wait_us(), PLAIN_TRY_MOST_US, "no overflow");
        lift.looked(12.0, false, false, 0);
        assert_eq!(lift.missed_tries, 40, "a plain miss is no plain face");
        lift.reset();
        assert_eq!(lift.plain_try_wait_us(), PLAIN_TRY_EVERY_US);
    }

    /// The look loop's whole step (`Dark::look`): a check due from the
    /// recognition state makes the look a plain try, a missed try is passed
    /// over with no faces to tell, and nothing due leaves the lift alone.
    #[test]
    fn the_look_loops_step_asks_from_the_recognition_state_and_passes_over_a_missed_try() {
        use crate::who::NewFace;
        use std::collections::VecDeque;
        let start = Instant::now() + Duration::from_secs(10);
        let dark = grey(12.0);
        let light = luma(&dark);
        let given = std::cell::RefCell::new(Vec::new());
        let find = sees_from(60.0, &given);
        let (new_face, printed) = (NewFace::default(), VecDeque::new());
        let checked = |ago_ms: u64| Asking {
            taking: false,
            looked_for: start.checked_sub(Duration::from_millis(ago_ms)),
            new_face: &new_face,
            unsure: false,
            refound: false,
            printed: &printed,
        };
        let at = |ms: u64| (start, ms * 1_000);
        let mut looks = Dark::new(start);
        let quiet = checked(100);
        assert_eq!(
            looks.look(&dark, light, Some(&quiet), false, at(0), &find),
            Ok(Looked::Plain(Vec::new()))
        );
        assert!(matches!(
            looks.look(&dark, light, Some(&quiet), false, at(250), &find),
            Ok(Looked::Lifted(faces)) if faces.len() == 1
        ));
        // Nothing due: the lift goes on.
        assert!(matches!(
            looks.look(&dark, light, Some(&quiet), false, at(500), &find),
            Ok(Looked::Lifted(_))
        ));
        // A check due (2 s on): a plain try, passed over.
        let due = checked(2_000);
        assert_eq!(
            looks.look(&dark, light, Some(&due), false, at(750), &find),
            Ok(Looked::PassedOver)
        );
        assert!(matches!(
            looks.look(&dark, light, Some(&due), false, at(1_000), &find),
            Ok(Looked::Lifted(_))
        ));
        // The sitter's print alone asks too, a second after the last try.
        assert_eq!(
            looks.look(&dark, light, None, true, at(1_750), &find),
            Ok(Looked::PassedOver)
        );
        // Someone being remembered: plain, and told once the try is spent.
        let taking = Asking {
            taking: true,
            ..checked(100)
        };
        assert_eq!(
            looks.look(&dark, light, Some(&taking), false, at(2_000), &find),
            Ok(Looked::Plain(Vec::new()))
        );
        assert_eq!(looks.counts.lifted, 3);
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
        let (found, made) = look(
            &dark,
            light,
            PrintDue::No,
            0,
            &mut lift,
            &mut counts,
            |_| Ok::<_, ()>(vec![speck]),
        );
        assert!(made == Made::Lifted && found.unwrap().is_empty());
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

    /// A 1280x960 frame whose pixels are 12, but for the one in each 4 by 4
    /// block the plain picture samples (`Picture::from_rgb`'s nearest, at
    /// 2, 2), which is 8: noise the nearest sample keeps.
    fn speckled_frame() -> (Frame, Picture) {
        let (width, height) = (1_280, 960);
        let mut rgb = vec![12u8; width * height * 3];
        for y in (2..height).step_by(4) {
            for x in (2..width).step_by(4) {
                rgb[(y * width + x) * 3..(y * width + x) * 3 + 3].fill(8);
            }
        }
        let picture = Picture::from_rgb(&rgb, width, height).unwrap();
        (
            Frame {
                rgb,
                width,
                height,
                scale: 0.25,
            },
            picture,
        )
    }

    #[test]
    fn a_lifted_looks_picture_is_made_by_area_means_of_the_frame() {
        let (frame, picture) = speckled_frame();
        assert_eq!(picture.filled, (320, 240));
        let light = luma(&picture);
        assert!(
            (light - 8.0).abs() < 1e-3,
            "the plain picture samples the 8s"
        );
        assert_eq!(gain(light), 8.0);
        // The plain picture lifted: 8 times 8.
        let plain = lifted(&picture, light).unwrap();
        assert_eq!(plain.planes[100 * WIDTH + 100], 64.0);
        // By area means: (15 x 12 + 8) / 16 = 11.75, times 8 = 94, in every
        // plane, the spare rows black.
        let made = lifted_from(Some(&frame), &picture, light).unwrap();
        assert_eq!(made.filled, picture.filled);
        let plane = WIDTH * HEIGHT;
        for index in [0, 100 * WIDTH + 100, 239 * WIDTH + 319] {
            for p in 0..3 {
                assert_eq!(made.planes[p * plane + index], 94.0, "{p} {index}");
            }
        }
        assert!((0..3).all(|p| {
            made.planes[p * plane + 240 * WIDTH..(p + 1) * plane]
                .iter()
                .all(|value| *value == 0.0)
        }));
        // Whole numbers held at 255, as the NPU's bytes need.
        assert!(made.planes.iter().all(|value| value.fract() == 0.0));
        let grey = vec![100u8; 640 * 480 * 3];
        let held = lifted_from(
            Some(&Frame {
                rgb: grey.clone(),
                width: 640,
                height: 480,
                scale: 0.5,
            }),
            &Picture::from_rgb(&grey, 640, 480).unwrap(),
            5.0,
        )
        .unwrap();
        assert_eq!(held.planes[100 * WIDTH + 100], 255.0, "100 x 8, held");
        // Normal light: none. No frame, or one no larger than the picture:
        // the plain picture lifted.
        assert!(lifted_from(Some(&frame), &picture, 80.0).is_none());
        assert_eq!(lifted_from(None, &picture, light), Some(plain.clone()));
        let small = Frame {
            rgb: vec![8u8; 320 * 240 * 3],
            width: 320,
            height: 240,
            scale: 1.0,
        };
        assert_eq!(lifted_from(Some(&small), &picture, light), Some(plain));
        // A frame of another size than the picture's: each picture pixel
        // the mean of the frame's it covers.
        let red: Vec<u8> = (0..640 * 360).flat_map(|_| [30u8, 10, 20]).collect();
        let wide = Picture::from_rgb(&red, 640, 360).unwrap();
        let made = lifted_from(
            Some(&Frame {
                rgb: red,
                width: 640,
                height: 360,
                scale: 0.5,
            }),
            &wide,
            10.0,
        )
        .unwrap();
        assert_eq!(made.filled, (320, 180));
        assert_eq!(made.planes[2 * plane], 240.0, "red, 30 x 8");
        assert_eq!(made.planes[0], 160.0, "blue, 20 x 8");
    }

    /// A lifted look is made from the frame; a plain look is the plain
    /// picture.
    #[test]
    fn the_lifted_look_is_made_from_the_frame() {
        let (frame, picture) = speckled_frame();
        let light = luma(&picture);
        let mut lift = Lift::default();
        let mut counts = Counts::new(Instant::now());
        let mut area = AreaMeans::default();
        let asked = std::cell::RefCell::new(Vec::new());
        let find = |looked: &Picture| -> Result<Vec<Face>, ()> {
            asked.borrow_mut().push(looked.planes[100 * WIDTH + 100]);
            Ok(Vec::new())
        };
        let (found, made) = look_with(
            &picture,
            Some((&frame, &mut area)),
            light,
            PrintDue::No,
            0,
            &mut lift,
            &mut counts,
            find,
        );
        assert_eq!((found, made), (Ok(Vec::new()), Made::Plain));
        let (_, made) = look_with(
            &picture,
            Some((&frame, &mut area)),
            light,
            PrintDue::No,
            300_000,
            &mut lift,
            &mut counts,
            find,
        );
        assert_eq!(made, Made::Lifted);
        assert_eq!(*asked.borrow(), [8.0, 94.0]);
    }

    /// A dark frame whose every pixel differs from its neighbours, `width`
    /// by `height`: red, green and blue from the pixel's place.
    fn gradient_frame(width: usize, height: usize) -> (Frame, Picture) {
        let rgb: Vec<u8> = (0..height)
            .flat_map(|y| {
                (0..width).flat_map(move |x| {
                    [
                        ((x + 2 * y) % 11) as u8,
                        ((3 * x + y) % 7) as u8,
                        ((x * y) % 13) as u8,
                    ]
                })
            })
            .collect();
        let picture = Picture::from_rgb(&rgb, width, height).unwrap();
        let scale = (WIDTH as f32 / width as f32).min(HEIGHT as f32 / height as f32);
        (
            Frame {
                rgb,
                width,
                height,
                scale,
            },
            picture,
        )
    }

    /// Each picture pixel is the mean of the frame's pixels in its own
    /// block, the block that holds the pixel the plain picture samples,
    /// for a frame whose blocks are whole (1280x960) and one whose are not
    /// (1000x750), in every plane; and the buffers kept between lifted looks
    /// give the same picture again, and the right one for another size.
    #[test]
    fn each_lifted_pixel_is_the_mean_of_its_own_block() {
        let mut area = AreaMeans::default();
        for (width, height) in [(1_280, 960), (1_000, 750), (1_280, 960)] {
            let (frame, picture) = gradient_frame(width, height);
            let (fw, fh) = picture.filled;
            assert_eq!((fw, fh), (320, 240), "{width}x{height}");
            let light = luma(&picture);
            assert!(is_dark(light), "{light}");
            let by = gain(light);
            let made = area.lifted(Some(&frame), &picture, light).unwrap().clone();
            assert_eq!(made, lifted_from(Some(&frame), &picture, light).unwrap());
            let plane = WIDTH * HEIGHT;
            for y in 0..fh {
                let (y0, y1) = (
                    y * height / fh,
                    ((y + 1) * height / fh).max(y * height / fh + 1),
                );
                // The plain picture's sample is in this block.
                let sampled_y = (((y as f32 + 0.5) / frame.scale) as usize).min(height - 1);
                assert!(
                    (y0..y1).contains(&sampled_y),
                    "row {y}: {sampled_y} not in {y0}..{y1}"
                );
                for x in 0..fw {
                    let (x0, x1) = (
                        x * width / fw,
                        ((x + 1) * width / fw).max(x * width / fw + 1),
                    );
                    let sampled_x = (((x as f32 + 0.5) / frame.scale) as usize).min(width - 1);
                    assert!((x0..x1).contains(&sampled_x), "column {x}");
                    for channel in 0..3 {
                        let mut sum = 0u32;
                        for yy in y0..y1 {
                            for xx in x0..x1 {
                                sum += u32::from(frame.rgb[(yy * width + xx) * 3 + channel]);
                            }
                        }
                        let n = ((y1 - y0) * (x1 - x0)) as f32;
                        let want = (sum as f32 / n * by).round().min(255.0);
                        // The planes are blue, green, red.
                        let got = made.planes[(2 - channel) * plane + y * WIDTH + x];
                        assert!(
                            (got - want).abs() <= 1.0,
                            "{width}x{height} at {x},{y} channel {channel}: {got} not {want}"
                        );
                    }
                }
            }
            // The spare rows stay black, in every plane.
            assert!((0..3).all(|p| {
                made.planes[p * plane + 240 * WIDTH..(p + 1) * plane]
                    .iter()
                    .all(|value| *value == 0.0)
            }));
        }
        // Back to a frame the picture is not smaller than: the plain lift,
        // from the same buffers.
        let (frame, picture) = speckled_frame();
        let light = luma(&picture);
        let small = Frame {
            rgb: vec![8u8; 320 * 240 * 3],
            width: 320,
            height: 240,
            scale: 1.0,
        };
        assert_eq!(
            area.lifted(Some(&small), &picture, light).cloned(),
            lifted(&picture, light)
        );
        assert_eq!(
            area.lifted(Some(&frame), &picture, light).cloned(),
            lifted_from(Some(&frame), &picture, light)
        );
    }
}
