//! The body in view (`humans/bodies/tracked`, `pai_msgs::Bodies`): MoveNet
//! on the NPU (lamp-npu's `pose` op on the eyes' faces socket) on the
//! camera's own frames, for the eyes' presence (a person whose face is out
//! of view: standing at the desk, a back turned) and the gestures (a wave, a
//! raised hand). `docs/eyes.md`, "The body in view".
//!
//! - **Only while someone may be at the lamp**: the eyes' own `room/presence`
//!   says `someone` (a face or a voice within 20 s), the camera open. With
//!   nobody there nothing is decoded, asked or said.
//! - **On each look's own picture** (320 by 240 of the detector's planes,
//!   [`from_picture`]), at most one each period ([`Bodies::EVERY`], 100 ms),
//!   so at the look's own rate (2 to 4 a second): no frame is decoded for it.
//!   Fitted into MoveNet's 192 by 192 on a thread of its own with room for
//!   one picture: one the thread has no room for is dropped, never waited
//!   for. A frame decoded for it alone would cost its whole entropy decode
//!   ([`input`], `examples/body_cost.rs`): about 1.6 ms of the Mac's CPU at
//!   74 KB, more for larger frames, so ten a second would be over the eyes'
//!   3% budget on the lamp.
//! - **What is said**: per run, the frame's capture stamp, the person's 17
//!   points as shares of the whole frame ([`Input::back`]) with their
//!   scores, or no body, and the model's id. Never the picture.
use crate::picture::{HEIGHT as PICTURE_HEIGHT, Picture, WIDTH as PICTURE_WIDTH};
use pai_msgs::{Bodies, Body, Keypoint};
use std::{
    path::PathBuf,
    sync::mpsc::{self, SyncSender, TrySendError},
    time::{Duration, Instant},
};

/// MoveNet Lightning's input side.
pub const SIDE: usize = 192;

/// One frame made MoveNet's input: red, green and blue interleaved, 192 by
/// 192, the frame scaled to fit and centred on black; and how to take a
/// point back to the frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub rgb: Vec<u8>,
    /// The decoded frame's size, before it was fitted.
    pub width: usize,
    pub height: usize,
    /// Input pixels per decoded pixel, and the fitted frame's top left in
    /// the input.
    pub scale: f32,
    pub left: f32,
    pub top: f32,
}

impl Input {
    /// A point in the input's pixels as shares of the whole frame, each
    /// clamped to 0..1.
    pub fn back(&self, x: f32, y: f32) -> (f32, f32) {
        let fx = (x - self.left) / self.scale / self.width as f32;
        let fy = (y - self.top) / self.scale / self.height as f32;
        (fx.clamp(0.0, 1.0), fy.clamp(0.0, 1.0))
    }
}

/// `rgb` (`width` by `height`, interleaved) fitted into the 192 by 192
/// input, bilinear (weights in 256ths, each column's sources found once),
/// centred on black.
pub fn fit(rgb: &[u8], width: usize, height: usize) -> Input {
    let scale = SIDE as f32 / width.max(height) as f32;
    let (fw, fh) = (
        ((width as f32 * scale).round() as usize).clamp(1, SIDE),
        ((height as f32 * scale).round() as usize).clamp(1, SIDE),
    );
    let (left, top) = ((SIDE - fw) / 2, (SIDE - fh) / 2);
    // A source position: the two neighbours and the far one's weight in 256ths.
    let source = |at: usize, of: usize| {
        let s = ((at as f32 + 0.5) / scale - 0.5).clamp(0.0, (of - 1) as f32);
        let near = s.floor() as usize;
        (
            near,
            (near + 1).min(of - 1),
            (s.fract() * 256.0).round() as u32,
        )
    };
    let columns: Vec<(usize, usize, u32)> = (0..fw).map(|x| source(x, width)).collect();
    let mut out = vec![0u8; SIDE * SIDE * 3];
    for y in 0..fh {
        let (y0, y1, wy) = source(y, height);
        let (row0, row1) = (&rgb[y0 * width * 3..], &rgb[y1 * width * 3..]);
        let at = ((top + y) * SIDE + left) * 3;
        for (x, &(x0, x1, wx)) in columns.iter().enumerate() {
            for c in 0..3 {
                let (a, b) = (u32::from(row0[x0 * 3 + c]), u32::from(row0[x1 * 3 + c]));
                let (d, e) = (u32::from(row1[x0 * 3 + c]), u32::from(row1[x1 * 3 + c]));
                let top_row = a * (256 - wx) + b * wx;
                let bottom_row = d * (256 - wx) + e * wx;
                let v = (top_row * (256 - wy) + bottom_row * wy + (1 << 15)) >> 16;
                out[at + x * 3 + c] = v.min(255) as u8;
            }
        }
    }
    Input {
        rgb: out,
        width,
        height,
        scale,
        left: left as f32,
        top: top as f32,
    }
}

/// A camera frame made MoveNet's input: decoded scaled down by
/// libjpeg-turbo's DCT scaling (a quarter of 1280 by 960) and fitted. Each
/// costs the frame's whole entropy decode; the eyes use [`from_picture`],
/// the look's own picture, and this for measuring (`examples/body_cost.rs`).
pub fn input(jpeg: &[u8]) -> Result<Input, String> {
    let (width, height, rgb) = crate::asd::decode_rgb_scaled(jpeg, SIDE)?;
    Ok(fit(&rgb, width, height))
}

/// A look's own picture made MoveNet's input: its filled part (320 by 240
/// from a 4:3 frame) taken from the detector's blue, green and red planes and
/// fitted. No decode: the look made the picture.
pub fn from_picture(picture: &Picture) -> Result<Input, String> {
    let (width, height) = picture.filled;
    if width == 0 || height == 0 || width > PICTURE_WIDTH || height > PICTURE_HEIGHT {
        return Err(format!("a picture filled {width}x{height}"));
    }
    let plane = PICTURE_WIDTH * PICTURE_HEIGHT;
    let mut rgb = vec![0u8; width * height * 3];
    for y in 0..height {
        for x in 0..width {
            let at = y * PICTURE_WIDTH + x;
            let to = (y * width + x) * 3;
            // Planes of blue, green and red, whole numbers 0 to 255.
            rgb[to] = picture.planes[2 * plane + at] as u8;
            rgb[to + 1] = picture.planes[plane + at] as u8;
            rgb[to + 2] = picture.planes[at] as u8;
        }
    }
    Ok(fit(&rgb, width, height))
}

/// The message for one run on the frame captured at `stamp` (wall-clock
/// seconds): the person's `score` and 17 points in the input's pixels, or
/// none under [`Bodies::LEAST_SCORE`].
pub fn said(
    input: &Input,
    stamp: f64,
    model: &str,
    person: Option<(f32, &[crate::npu::Point])>,
) -> Bodies {
    let bodies = person
        .filter(|(score, points)| {
            *score >= Bodies::LEAST_SCORE && points.len() == Bodies::KEYPOINTS.len()
        })
        .map(|(score, points)| Body {
            score: score.clamp(0.0, 1.0),
            keypoints: points
                .iter()
                .map(|&(x, y, s)| {
                    let (x, y) = input.back(x, y);
                    Keypoint {
                        x,
                        y,
                        score: s.clamp(0.0, 1.0),
                    }
                })
                .collect(),
        })
        .into_iter()
        .collect();
    Bodies {
        stamp,
        bodies,
        model: model.to_owned(),
    }
}

/// How long a run's ask may take on lamp-npu's socket: a run is about 6 ms
/// on the NPU; past this it is dropped, never waited for.
pub const WAIT: Duration = Duration::from_millis(300);
/// A journal line at most this often, with the counts since the last.
const REPORT_EVERY: Duration = Duration::from_secs(60);

/// One look's picture for the body's thread, and its frame's capture time
/// on the wall clock (`camera_image::stamp`).
pub struct Job {
    pub picture: Picture,
    pub stamp: f64,
}

/// The body's thread, and what was last offered to it.
pub struct Worker {
    jobs: SyncSender<Job>,
    offered_us: Option<u64>,
}

/// Whether a frame captured at `at_us` (the camera's monotonic µs) is
/// offered: someone at the lamp, and a period since the last frame offered.
pub fn due(someone: bool, at_us: u64, offered_us: Option<u64>) -> bool {
    let every = Bodies::EVERY.as_micros() as u64;
    someone && offered_us.is_none_or(|last| at_us >= last.saturating_add(every) || at_us < last)
}

impl Worker {
    /// The thread, asking lamp-npu at `socket` and saying each run on the
    /// bus the environment names; none when the bus is off or can't be used
    /// (said once).
    pub fn start(socket: PathBuf) -> Option<Self> {
        if std::env::var(crate::bus_out::ENVIRONMENT).ok().as_deref() != Some("on") {
            return None;
        }
        let out = pai_bus::Bus::from_environment()
            .and_then(|bus| {
                let mut out = bus.publisher_declared(
                    Bodies::TOPIC,
                    &Bodies::declaration(),
                    crate::bus_out::SOURCE,
                )?;
                out.expires_after(Some(Bodies::LASTS));
                Ok(out)
            })
            .map_err(|error| eprintln!("lamp-eyes: {} is not said: {error}", Bodies::TOPIC))
            .ok()?;
        let (jobs, taken) = mpsc::sync_channel::<Job>(1);
        std::thread::Builder::new()
            .name("bodies".to_owned())
            .spawn(move || run(&socket, out, taken))
            .map_err(|error| eprintln!("lamp-eyes: the body's thread: {error}"))
            .ok()?;
        eprintln!(
            "lamp-eyes: {}: MoveNet (lamp-npu's pose) on each look's own picture, at most one each {} ms, while room/presence says someone",
            Bodies::TOPIC,
            Bodies::EVERY.as_millis()
        );
        Some(Self {
            jobs,
            offered_us: None,
        })
    }

    /// The look's picture of the frame captured at `at_us`, if a run is
    /// [`due`]: copied and handed to the thread, or dropped if it is still
    /// on the last (never a wait).
    pub fn offer(&mut self, someone: bool, at_us: u64, stamp: f64, picture: &Picture) -> bool {
        if !due(someone, at_us, self.offered_us) {
            return false;
        }
        self.offered_us = Some(at_us);
        match self.jobs.try_send(Job {
            picture: picture.clone(),
            stamp,
        }) {
            Ok(()) => true,
            Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
        }
    }
}

/// The thread: each frame made MoveNet's input, asked of lamp-npu and said.
fn run(socket: &std::path::Path, mut out: pai_bus::Publisher, jobs: mpsc::Receiver<Job>) {
    let (mut runs, mut said_n, mut failed, mut bodies_seen) = (0u32, 0u32, 0u32, 0u32);
    let mut worked = Duration::ZERO;
    let mut since = Instant::now();
    for job in jobs {
        let began = Instant::now();
        runs += 1;
        let made = from_picture(&job.picture);
        // The fit is this process's work; the ask waits on lamp-npu.
        worked += began.elapsed();
        match made.map_err(crate::npu::Failure::Failed).and_then(|input| {
            crate::npu::ask_pose(socket, &input.rgb, WAIT).map(|pose| (input, pose))
        }) {
            Ok((input, pose)) => {
                let message = said(
                    &input,
                    job.stamp,
                    &pose.model,
                    pose.person
                        .as_ref()
                        .map(|(score, points)| (*score, points.as_slice())),
                );
                bodies_seen += u32::from(!message.bodies.is_empty());
                if out.publish_json(pai_ipc::monotonic_us(), &message).is_ok() {
                    said_n += 1;
                }
            }
            Err(_) => failed += 1,
        }
        if since.elapsed() >= REPORT_EVERY {
            eprintln!(
                "lamp-eyes: {}, last minute: {runs} runs, {said_n} said ({bodies_seen} with a body), {failed} failed, {:.2} ms fitting a run",
                Bodies::TOPIC,
                worked.as_secs_f64() * 1e3 / f64::from(runs.max(1))
            );
            (runs, said_n, failed, bodies_seen, worked, since) =
                (0, 0, 0, 0, Duration::ZERO, Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_fitted_centred_and_its_points_go_back_to_shares_of_it() {
        // 320 by 240, as a 1280 by 960 frame decodes at a quarter: 192 by
        // 144 in the middle, 24 rows of black above and below.
        let mut rgb = vec![0u8; 320 * 240 * 3];
        for px in rgb.chunks_mut(3) {
            px.copy_from_slice(&[200, 100, 50]);
        }
        let input = fit(&rgb, 320, 240);
        assert_eq!(input.rgb.len(), SIDE * SIDE * 3);
        assert_eq!((input.left, input.top), (0.0, 24.0));
        assert_eq!(&input.rgb[..3], &[0, 0, 0], "black above");
        let middle = (96 * SIDE + 96) * 3;
        assert_eq!(&input.rgb[middle..middle + 3], &[200, 100, 50]);
        // The input's middle is the frame's; its top-left corner of the
        // picture is the frame's.
        let near = |(x, y): (f32, f32), (ex, ey): (f32, f32)| {
            assert!((x - ex).abs() < 1e-5 && (y - ey).abs() < 1e-5, "{x}, {y}")
        };
        near(input.back(96.0, 96.0), (0.5, 0.5));
        near(input.back(0.0, 24.0), (0.0, 0.0));
        near(input.back(0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn a_looks_picture_is_taken_from_its_planes_in_red_green_and_blue() {
        // A 320 by 240 frame in the 320 by 256 planes: blue 10, green 20, red 30.
        let plane = PICTURE_WIDTH * PICTURE_HEIGHT;
        let mut planes = vec![0.0f32; 3 * plane];
        for y in 0..240 {
            for x in 0..320 {
                planes[y * PICTURE_WIDTH + x] = 10.0;
                planes[plane + y * PICTURE_WIDTH + x] = 20.0;
                planes[2 * plane + y * PICTURE_WIDTH + x] = 30.0;
            }
        }
        let picture = Picture {
            planes,
            filled: (320, 240),
        };
        let input = from_picture(&picture).unwrap();
        let middle = (96 * SIDE + 96) * 3;
        assert_eq!(&input.rgb[middle..middle + 3], &[30, 20, 10]);
        assert_eq!((input.width, input.height, input.top), (320, 240, 24.0));
        let empty = Picture {
            planes: vec![0.0; 3 * plane],
            filled: (0, 0),
        };
        assert!(from_picture(&empty).is_err());
    }

    #[test]
    fn a_frame_is_offered_only_while_someone_is_there_and_once_a_period() {
        assert!(!due(false, 1_000_000, None), "nobody there");
        assert!(due(true, 1_000_000, None));
        assert!(
            !due(true, 1_040_000, Some(1_000_000)),
            "the next frame, 40 ms on"
        );
        assert!(due(true, 1_100_000, Some(1_000_000)), "a period on");
        assert!(
            due(true, 500_000, Some(1_000_000)),
            "a clock gone back (a new camera)"
        );
    }

    #[test]
    fn a_run_says_a_person_or_no_body() {
        let input = fit(&vec![0u8; 320 * 240 * 3], 320, 240);
        let points: Vec<(f32, f32, f32)> = (0..17).map(|_| (96.0, 96.0, 0.7)).collect();
        let said_one = said(
            &input,
            12.5,
            "movenet-lightning-i16-1",
            Some((0.6, &points)),
        );
        said_one.check().unwrap();
        assert_eq!(said_one.bodies.len(), 1);
        let k = said_one.bodies[0].keypoints[0];
        assert!(
            (k.x - 0.5).abs() < 1e-5 && (k.y - 0.5).abs() < 1e-5 && k.score == 0.7,
            "{k:?}"
        );
        let unsure = said(&input, 12.5, "m", Some((0.1, &points)));
        assert!(unsure.bodies.is_empty());
        assert!(said(&input, 12.5, "m", None).bodies.is_empty());
        assert!(
            said(&input, 12.5, "m", Some((0.6, &points[..3])))
                .bodies
                .is_empty()
        );
    }
}
