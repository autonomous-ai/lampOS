//! The body in view (`humans/bodies/tracked`, `pai_msgs::Bodies`): MoveNet
//! on the NPU (pai-npu's `pose` op on the eyes' faces socket) on the
//! camera's own frames, for the eyes' presence (a person whose face is out
//! of view: standing at the desk, a back turned) and the gestures (a wave, a
//! raised hand). `docs/eyes.md`, "The body in view".
//!
//! - **Only while someone may be at the lamp**: the eyes' own `room/presence`
//!   says `someone` (a face or a voice within 20 s), the camera open; or a
//!   sure body ([`sure`]: both shoulders) was said within [`HOLD`] and a face
//!   or voice within [`MOST_HELD`], so a person who turned their back and is
//!   silent is still followed ([`open`]). With nobody there nothing is
//!   fitted, asked or said.
//! - **On each look's own picture** (320 by 240 of the detector's planes,
//!   [`from_picture`]), at most one each period ([`Bodies::EVERY`], 100 ms),
//!   so at the look's own rate (2 to 4 a second): no frame is decoded for it.
//!   Fitted into MoveNet's 192 by 192 on a thread of its own with room for
//!   one picture (the look copies it, about a megabyte of floats, only when
//!   that room is free): one the thread has no room for is dropped before
//!   it is copied, never waited for. After a refusal nothing is offered for
//!   as long as pai-npu asks (`retry_ms`); after a failure with no wait
//!   said, 1 s doubled with each such failure in a row ([`back_off`]): with
//!   no model source, no NPU or no pai-npu, about one ask each 512 s. A
//!   picture already waiting when a run fails is let go unrun until that
//!   wait ends ([`waits`]). A frame decoded for it alone would cost its whole
//!   entropy decode ([`input`], `examples/body_cost.rs`): about 1.6 ms of the
//!   Mac's CPU at 74 KB, more for larger frames, so ten a second would be
//!   over the eyes' 3% budget on the lamp.
//! - **What is said**: per run, the frame's capture stamp, the person's 17
//!   points as shares of the whole frame ([`Input::back`]) with their
//!   scores, or no body, and the model's id. Never the picture.
use crate::picture::{HEIGHT as PICTURE_HEIGHT, Picture, WIDTH as PICTURE_WIDTH};
use pai_msgs::{Bodies, Body, Keypoint};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
    },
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

/// How long a run's ask may take on pai-npu's socket: a run is about 6 ms
/// on the NPU; past this it is dropped, never waited for.
pub const WAIT: Duration = Duration::from_millis(300);
/// A journal line at most this often, with the counts since the last.
const REPORT_EVERY: Duration = Duration::from_secs(60);

/// How long a sure body keeps the body's runs going with no face or voice,
/// as long as `room/presence`'s someone lasts after a face.
pub const HOLD: Duration = Duration::from_secs(20);
/// A sure body keeps them going at most this long after the last face or
/// voice: a coat on a chair is not run on all night.
pub const MOST_HELD: Duration = Duration::from_secs(600);
/// The longest wait pai-npu's `retry_ms` is taken for; failures with no
/// wait said double only to 512 s ([`back_off`]).
pub const MOST_BACK_OFF: Duration = Duration::from_secs(600);

/// A body sure enough to keep the runs going with no face or voice ([`open`]):
/// both shoulders at least 0.3 sure and 0.15 of the frame apart. On recorded
/// looks with no face (the presence kit's `offline/body-rules.txt`), none of
/// 2,022 with nobody there was (lamp-6baf's desk 832, AMI's seats 1,190); 36
/// of 64 with someone at lamp-6baf were.
pub fn sure(body: &Body) -> bool {
    let (left, right) = match body.keypoints.as_slice() {
        [_, _, _, _, _, left, right, ..] => (left, right),
        _ => return false,
    };
    left.score >= 0.3 && right.score >= 0.3 && (left.x - right.x).abs() >= 0.15
}

/// Whether the body runs on a frame captured at `at_us` (the camera's
/// monotonic µs): someone at the lamp; or a sure body said from a frame within
/// [`HOLD`] before it (`sure_us`), and someone within [`MOST_HELD`]
/// (`someone_us`). A clock gone back (a new camera) holds nothing.
pub fn open(someone: bool, at_us: u64, someone_us: Option<u64>, sure_us: Option<u64>) -> bool {
    let within = |since: Option<u64>, most: Duration| {
        since.is_some_and(|since| at_us >= since && at_us - since < most.as_micros() as u64)
    };
    someone || (within(sure_us, HOLD) && within(someone_us, MOST_HELD))
}

/// How long nothing is offered after a run that failed, `in_a_row` failures
/// with no wait said so far ([`failed_in_a_row`]): what pai-npu asked
/// (`retry_ms`, at most [`MOST_BACK_OFF`]), or with none 1 s, doubled with
/// each such failure in a row up to 512 s.
pub fn back_off(retry: Option<Duration>, in_a_row: u32) -> Duration {
    retry
        .unwrap_or_else(|| Duration::from_secs(1 << in_a_row.clamp(1, 10).saturating_sub(1)))
        .min(MOST_BACK_OFF)
}

/// The count [`back_off`] doubles by, after a failure: one more for one with
/// no wait said (a timeout, a socket gone, an `unavailable` with no retry);
/// none for a refusal that says how long to wait (`preparing`, `rate`,
/// `busy`): pai-npu answered, so the failures after it start again from 1 s.
/// Twelve `preparing` while MoveNet is fetched, then one slow first load,
/// is 1 s, never 512 s.
pub fn failed_in_a_row(in_a_row: u32, retry: Option<Duration>) -> u32 {
    match retry {
        Some(_) => 0,
        None => in_a_row.saturating_add(1),
    }
}

/// One look's picture for the body's thread, its frame's capture time on the
/// wall clock (`camera_image::stamp`) and on the camera's monotonic clock.
pub struct Job {
    pub picture: Picture,
    pub stamp: f64,
    pub at_us: u64,
}

/// What the body's thread tells the looks, in the camera's monotonic µs of
/// the frames it ran on (0 for none).
#[derive(Debug, Default)]
struct Shared {
    /// The last frame whose body was [`sure`].
    sure_us: AtomicU64,
    /// No frame captured before this is offered: a refusal's or a failure's
    /// wait ([`back_off`]).
    not_before_us: AtomicU64,
    /// A job waits for the thread (the channel's one slot is taken): the
    /// next look's picture is not copied, as it would be dropped. Set by the
    /// look (Acquire), cleared by the thread as it takes the job (Release),
    /// so a slot read free is free.
    busy: AtomicBool,
}

/// The body's thread, and what was last offered to it.
pub struct Worker {
    jobs: SyncSender<Job>,
    offered_us: Option<u64>,
    /// The last frame `room/presence` said someone at.
    someone_us: Option<u64>,
    shared: Arc<Shared>,
}

/// Whether a frame captured at `at_us` (the camera's monotonic µs) is
/// offered: the body's runs [`open`], a period since the last frame offered,
/// and no wait after a failure (`not_before_us`, 0 for none) left. A clock
/// gone back (a new camera) ends a wait.
pub fn due(open: bool, at_us: u64, offered_us: Option<u64>, not_before_us: u64) -> bool {
    let every = Bodies::EVERY.as_micros() as u64;
    let gone_back = offered_us.is_some_and(|last| at_us < last);
    open && (gone_back
        || (offered_us.is_none_or(|last| at_us >= last.saturating_add(every))
            && at_us >= not_before_us))
}

impl Worker {
    /// The thread, asking pai-npu at `socket` and saying each run on the
    /// bus the environment names; none when the bus is off or can't be used
    /// (said once).
    pub fn start(socket: PathBuf) -> Option<Self> {
        if pai_env::var(crate::bus_out::ENVIRONMENT).ok().as_deref() != Some("on") {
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
            .map_err(|error| eprintln!("pai-eyes: {} is not said: {error}", Bodies::TOPIC))
            .ok()?;
        let (jobs, taken) = mpsc::sync_channel::<Job>(1);
        let shared = Arc::new(Shared::default());
        let told = shared.clone();
        std::thread::Builder::new()
            .name("bodies".to_owned())
            .spawn(move || run(&socket, out, taken, &told))
            .map_err(|error| eprintln!("pai-eyes: the body's thread: {error}"))
            .ok()?;
        eprintln!(
            "pai-eyes: {}: MoveNet (pai-npu's pose) on each look's own picture, at most one each {} ms, while room/presence says someone or a sure body was seen within {} s",
            Bodies::TOPIC,
            Bodies::EVERY.as_millis(),
            HOLD.as_secs()
        );
        Some(Self {
            jobs,
            offered_us: None,
            someone_us: None,
            shared,
        })
    }

    /// The look's picture of the frame captured at `at_us`, `someone` what
    /// `room/presence` says, if a run is [`due`]: copied and handed to the
    /// thread, or dropped if it is still on the last (never a wait).
    pub fn offer(&mut self, someone: bool, at_us: u64, stamp: f64, picture: &Picture) -> bool {
        if someone {
            self.someone_us = Some(at_us);
        }
        let sure_us = Some(self.shared.sure_us.load(Ordering::Relaxed)).filter(|&us| us > 0);
        let open = open(someone, at_us, self.someone_us, sure_us);
        let not_before_us = self.shared.not_before_us.load(Ordering::Relaxed);
        if !due(open, at_us, self.offered_us, not_before_us) {
            return false;
        }
        self.offered_us = Some(at_us);
        // The picture (about 1 MB) is copied only for an empty slot. Set
        // before the send, so the thread's taking it clears it after.
        if self.shared.busy.swap(true, Ordering::Acquire) {
            return false;
        }
        match self.jobs.try_send(Job {
            picture: picture.clone(),
            stamp,
            at_us,
        }) {
            Ok(()) => true,
            // A slot full with the flag read free: cleared again, so the
            // next look is tried rather than none ever copied again.
            Err(TrySendError::Full(_)) => {
                self.shared.busy.store(false, Ordering::Release);
                false
            }
            // The thread is gone: the flag stays set and nothing is copied.
            Err(TrySendError::Disconnected(_)) => false,
        }
    }
}

/// Whether a job that waited in the slot while a run failed is let go unrun:
/// its frame was captured before the wait that failure set (`not_before_us`,
/// 0 for none) ends, and not before the frame of the run before it
/// (`last_us`: a clock gone back, a new camera, ends a wait, as in [`due`]).
pub fn waits(at_us: u64, last_us: Option<u64>, not_before_us: u64) -> bool {
    at_us < not_before_us && last_us.is_some_and(|last| at_us >= last)
}

/// The thread: each frame made MoveNet's input, asked of pai-npu and said;
/// a sure body and any wait after a failure told to the looks (`shared`).
/// Each job taken frees the slot for the next look (`busy`).
fn run(
    socket: &std::path::Path,
    mut out: pai_bus::Publisher,
    jobs: mpsc::Receiver<Job>,
    shared: &Shared,
) {
    let (mut runs, mut said_n, mut bodies_seen, mut sure_n, mut let_go) =
        (0u32, 0u32, 0u32, 0u32, 0u32);
    let mut failed: BTreeMap<String, u32> = BTreeMap::new();
    let mut in_a_row = 0u32;
    let mut worked = Duration::ZERO;
    let mut since = Instant::now();
    let mut last_us = None;
    for job in jobs {
        shared.busy.store(false, Ordering::Release);
        // Offered before a run failed, it waits out that run's back-off too.
        if waits(
            job.at_us,
            last_us,
            shared.not_before_us.load(Ordering::Relaxed),
        ) {
            let_go += 1;
            continue;
        }
        last_us = Some(job.at_us);
        let began = Instant::now();
        runs += 1;
        let made = from_picture(&job.picture);
        // The fit is this process's work; the ask waits on pai-npu.
        worked += began.elapsed();
        match made
            .map_err(|why| (crate::npu::Failure::Failed(why), None))
            .and_then(|input| {
                crate::npu::ask_pose(socket, &input.rgb, WAIT).map(|pose| (input, pose))
            }) {
            Ok((input, pose)) => {
                in_a_row = 0;
                shared.not_before_us.store(0, Ordering::Relaxed);
                let message = said(
                    &input,
                    job.stamp,
                    &pose.model,
                    pose.person
                        .as_ref()
                        .map(|(score, points)| (*score, points.as_slice())),
                );
                bodies_seen += u32::from(!message.bodies.is_empty());
                if message.bodies.iter().any(sure) {
                    sure_n += 1;
                    shared.sure_us.store(job.at_us, Ordering::Relaxed);
                }
                if out.publish_json(pai_ipc::monotonic_us(), &message).is_ok() {
                    said_n += 1;
                }
            }
            Err((failure, retry)) => {
                in_a_row = failed_in_a_row(in_a_row, retry);
                *failed.entry(failure.word().to_owned()).or_default() += 1;
                let wait = back_off(retry, in_a_row);
                shared.not_before_us.store(
                    job.at_us.saturating_add(wait.as_micros() as u64),
                    Ordering::Relaxed,
                );
            }
        }
        if since.elapsed() >= REPORT_EVERY {
            let failures = if failed.is_empty() {
                "none failed".to_owned()
            } else {
                failed
                    .iter()
                    .map(|(word, n)| format!("{n} {word}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            eprintln!(
                "pai-eyes: {}, last minute: {runs} runs, {said_n} said ({bodies_seen} with a body, {sure_n} sure), {failures}, {let_go} let go in a back-off, {:.2} ms fitting a run",
                Bodies::TOPIC,
                worked.as_secs_f64() * 1e3 / f64::from(runs.max(1))
            );
            (runs, said_n, bodies_seen, sure_n, let_go, worked, since) =
                (0, 0, 0, 0, 0, Duration::ZERO, Instant::now());
            failed.clear();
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
    fn a_frame_is_offered_only_while_open_once_a_period_and_past_a_wait() {
        assert!(!due(false, 1_000_000, None, 0), "nobody there");
        assert!(due(true, 1_000_000, None, 0));
        assert!(
            !due(true, 1_040_000, Some(1_000_000), 0),
            "the next frame, 40 ms on"
        );
        assert!(due(true, 1_100_000, Some(1_000_000), 0), "a period on");
        assert!(
            due(true, 500_000, Some(1_000_000), 0),
            "a clock gone back (a new camera)"
        );
        // After a failure: nothing until its wait is over, a new camera aside.
        assert!(!due(true, 1_100_000, Some(1_000_000), 3_000_000));
        assert!(due(true, 3_000_000, Some(1_000_000), 3_000_000));
        assert!(due(true, 500_000, Some(1_000_000), 3_000_000));
        assert!(!due(false, 3_000_000, Some(1_000_000), 0));
    }

    fn body(left: (f32, f32), right: (f32, f32)) -> Body {
        let mut keypoints = vec![
            Keypoint {
                x: 0.5,
                y: 0.5,
                score: 0.1,
            };
            17
        ];
        keypoints[5] = Keypoint {
            x: left.0,
            y: 0.6,
            score: left.1,
        };
        keypoints[6] = Keypoint {
            x: right.0,
            y: 0.6,
            score: right.1,
        };
        Body {
            score: 0.3,
            keypoints,
        }
    }

    #[test]
    fn a_body_is_sure_with_both_shoulders_seen_and_apart() {
        assert!(sure(&body((0.6, 0.5), (0.4, 0.5))));
        assert!(!sure(&body((0.6, 0.5), (0.4, 0.2))), "one shoulder unsure");
        assert!(!sure(&body((0.52, 0.5), (0.45, 0.5))), "side on, or far");
        let mut short = body((0.6, 0.5), (0.4, 0.5));
        short.keypoints.truncate(5);
        assert!(!sure(&short));
    }

    #[test]
    fn a_sure_body_keeps_the_runs_going_for_a_while_and_never_all_night() {
        let s = 1_000_000;
        // Someone: open, whatever the body.
        assert!(open(true, 100 * s, Some(100 * s), None));
        // A face gone 30 s, a sure body 5 s ago: still open (a back turned).
        assert!(open(false, 130 * s, Some(100 * s), Some(125 * s)));
        // No sure body within 20 s: closed.
        assert!(!open(false, 130 * s, Some(100 * s), Some(109 * s)));
        assert!(!open(false, 130 * s, Some(100 * s), None));
        // A sure body, but no face or voice for 10 minutes: closed.
        assert!(!open(false, 701 * s, Some(100 * s), Some(700 * s)));
        assert!(!open(false, 130 * s, None, Some(125 * s)));
        // A clock gone back (a new camera) holds nothing.
        assert!(!open(false, 50 * s, Some(100 * s), Some(125 * s)));
    }

    #[test]
    fn after_a_failure_lamp_npus_wait_or_one_doubled_up_to_ten_minutes() {
        let ms = Duration::from_millis;
        assert_eq!(back_off(Some(ms(36)), 1), ms(36));
        assert_eq!(back_off(Some(ms(2_000)), 7), ms(2_000));
        assert_eq!(back_off(Some(Duration::from_secs(1_800)), 1), MOST_BACK_OFF);
        assert_eq!(back_off(None, 1), Duration::from_secs(1));
        assert_eq!(back_off(None, 2), Duration::from_secs(2));
        assert_eq!(back_off(None, 4), Duration::from_secs(8));
        assert_eq!(back_off(None, 10), Duration::from_secs(512));
        assert_eq!(back_off(None, 40), Duration::from_secs(512));
        assert_eq!(back_off(None, 0), Duration::from_secs(1));
        // Only failures with no wait said double: twelve `preparing` (2 s
        // each) and then a timeout is 1 s, not 512 s.
        let mut in_a_row = 0;
        for _ in 0..12 {
            in_a_row = failed_in_a_row(in_a_row, Some(ms(2_000)));
            assert_eq!(back_off(Some(ms(2_000)), in_a_row), ms(2_000));
        }
        in_a_row = failed_in_a_row(in_a_row, None);
        assert_eq!(back_off(None, in_a_row), Duration::from_secs(1));
        in_a_row = failed_in_a_row(in_a_row, None);
        assert_eq!(back_off(None, in_a_row), Duration::from_secs(2));
    }

    /// The reviewer's probe on #10739, on the thread itself with a stand-in
    /// pai-npu: twelve `preparing` (`retry_ms` 2000) while MoveNet is
    /// fetched, then a first load slower than [`WAIT`] (about 760 ms on
    /// lamp-6baf). The wait after it is 1 s, not 512 s: the body is not
    /// silent for 8.5 minutes with a person there.
    #[test]
    fn twelve_preparing_then_a_slow_first_load_waits_a_second_not_eight_minutes() {
        use std::io::{BufRead, BufReader, Read, Write};
        let root = PathBuf::from(format!("/tmp/lbo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = pai_bus::Bus::new(&root).unwrap();
        let out = bus
            .publisher_declared(
                Bodies::TOPIC,
                &Bodies::declaration(),
                crate::bus_out::SOURCE,
            )
            .unwrap();
        let socket = root.join("faces.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        std::thread::spawn(move || {
            for (n, stream) in listener.incoming().enumerate() {
                let Ok(stream) = stream else { continue };
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                let mut input = vec![0u8; 3 * SIDE * SIDE];
                if reader.read_line(&mut line).is_err() || reader.read_exact(&mut input).is_err() {
                    continue;
                }
                let answer = if n < 12 {
                    r#"{"ok":false,"code":"preparing","why":"the pose model is being fetched","retry_ms":2000}"#
                } else {
                    std::thread::sleep(WAIT + Duration::from_millis(200));
                    r#"{"ok":true,"op":"pose","bytes":0,"model":"m","pose":null}"#
                };
                let _ = writeln!(&stream, "{answer}");
            }
        });
        let shared = Arc::new(Shared::default());
        let (jobs, taken) = mpsc::sync_channel::<Job>(1);
        let (told, asked) = (shared.clone(), socket.clone());
        let thread = std::thread::spawn(move || run(&asked, out, taken, &told));
        let picture = Picture {
            planes: vec![90.0; 3 * PICTURE_WIDTH * PICTURE_HEIGHT],
            filled: (320, 240),
        };
        let s = 1_000_000u64;
        for n in 1..=13u64 {
            jobs.send(Job {
                picture: picture.clone(),
                stamp: 1.0,
                at_us: n * 10 * s,
            })
            .unwrap();
        }
        drop(jobs);
        thread.join().unwrap();
        assert_eq!(
            shared.not_before_us.load(Ordering::Relaxed),
            130 * s + s,
            "a second after the slow first load, never 512 s"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_job_offered_before_a_run_failed_waits_out_its_back_off() {
        let s = 1_000_000u64;
        // The run of the frame at 10 s failed and set a wait to 11 s.
        assert!(
            waits(10 * s + 100_000, Some(10 * s), 11 * s),
            "offered during it"
        );
        assert!(!waits(11 * s, Some(10 * s), 11 * s), "its wait over");
        assert!(!waits(10 * s + 100_000, Some(10 * s), 0), "no wait");
        assert!(!waits(5 * s, Some(10 * s), 11 * s), "a clock gone back");
        assert!(!waits(10 * s, None, 11 * s), "the first run");
    }

    /// The reviewer's case on #10739, through the looks' own
    /// [`Worker::offer`]: two looks offered during a slow first load. The one
    /// that waited in the slot while that run failed (a timeout, 1 s's
    /// back-off) is let go unrun; the next past the wait is asked. While a
    /// job waits, the next look's picture is not copied; and each job the
    /// thread takes frees the slot (`busy`), or no look after the first
    /// would ever run.
    #[test]
    fn a_look_offered_during_a_slow_first_load_is_not_asked_before_its_wait() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::sync::atomic::AtomicUsize;
        let root = PathBuf::from(format!("/tmp/lbw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = pai_bus::Bus::new(&root).unwrap();
        let out = bus
            .publisher_declared(
                Bodies::TOPIC,
                &Bodies::declaration(),
                crate::bus_out::SOURCE,
            )
            .unwrap();
        let socket = root.join("faces.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let asks = Arc::new(AtomicUsize::new(0));
        let counted = asks.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let n = counted.fetch_add(1, Ordering::SeqCst);
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(&stream);
                    let mut line = String::new();
                    let mut input = vec![0u8; 3 * SIDE * SIDE];
                    if reader.read_line(&mut line).is_err()
                        || reader.read_exact(&mut input).is_err()
                    {
                        return;
                    }
                    if n == 0 {
                        // MoveNet's first load, slower than the eyes wait.
                        std::thread::sleep(WAIT + Duration::from_millis(200));
                    }
                    let answer = r#"{"ok":true,"op":"pose","bytes":0,"model":"m","pose":null}"#;
                    let _ = writeln!(&stream, "{answer}");
                });
            }
        });
        let shared = Arc::new(Shared::default());
        let (jobs, taken) = mpsc::sync_channel::<Job>(1);
        let (told, asked) = (shared.clone(), socket.clone());
        let thread = std::thread::spawn(move || run(&asked, out, taken, &told));
        let mut worker = Worker {
            jobs,
            offered_us: None,
            someone_us: None,
            shared: shared.clone(),
        };
        let picture = Picture {
            planes: vec![90.0; 3 * PICTURE_WIDTH * PICTURE_HEIGHT],
            filled: (320, 240),
        };
        // Whether the thread took the job in the slot (the flag cleared)
        // within 5 s.
        let freed = || {
            let began = Instant::now();
            while shared.busy.load(Ordering::Acquire) {
                if began.elapsed() > Duration::from_secs(5) {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            true
        };
        let s = 1_000_000u64;
        // The first load, taken by the thread, which frees the slot.
        assert!(worker.offer(true, 10 * s, 1.0, &picture));
        assert!(freed(), "the thread took the first look");
        // A look 100 ms on, copied into the free slot: it waits there while
        // the first load runs (300 ms). The next, a period on, finds it
        // waiting and is not copied.
        assert!(worker.offer(true, 10 * s + 100_000, 1.0, &picture));
        assert!(!worker.offer(true, 10 * s + 200_000, 1.0, &picture));
        // The load fails (1 s's back-off, to 11 s); the waiting look is
        // taken and let go, and a look past the wait is copied and asked.
        assert!(freed(), "the thread took the waiting look");
        assert!(worker.offer(true, 12 * s, 1.0, &picture));
        drop(worker);
        thread.join().unwrap();
        assert_eq!(asks.load(Ordering::SeqCst), 2, "the first load and 12 s");
        assert_eq!(
            shared.not_before_us.load(Ordering::Relaxed),
            0,
            "12 s answered"
        );
        assert!(!shared.busy.load(Ordering::Relaxed));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_look_is_not_copied_while_a_job_waits_for_the_thread() {
        let (jobs, taken) = mpsc::sync_channel::<Job>(1);
        let behind = jobs.clone();
        let mut worker = Worker {
            jobs,
            offered_us: None,
            someone_us: None,
            shared: Arc::new(Shared::default()),
        };
        let picture = Picture {
            planes: vec![90.0; 3 * PICTURE_WIDTH * PICTURE_HEIGHT],
            filled: (320, 240),
        };
        let s = 1_000_000u64;
        assert!(worker.offer(true, 10 * s, 1.0, &picture));
        assert!(worker.shared.busy.load(Ordering::Relaxed));
        // A period on, the first job still waiting: dropped, not copied.
        assert!(!worker.offer(true, 11 * s, 1.0, &picture));
        assert_eq!(worker.offered_us, Some(11 * s));
        // The thread takes the job and clears the flag, as `run` does (its
        // own clearing proven on the thread itself, above): the next is
        // offered.
        assert_eq!(taken.recv().unwrap().at_us, 10 * s);
        worker.shared.busy.store(false, Ordering::Release);
        assert!(worker.offer(true, 12 * s, 1.0, &picture));
        // A slot found full with the flag free (never so in the eyes): the
        // flag is cleared again, so the look after the slot empties is
        // copied, never none again.
        assert_eq!(taken.recv().unwrap().at_us, 12 * s);
        worker.shared.busy.store(false, Ordering::Release);
        behind
            .try_send(Job {
                picture: picture.clone(),
                stamp: 1.0,
                at_us: 0,
            })
            .unwrap();
        assert!(!worker.offer(true, 13 * s, 1.0, &picture));
        assert!(!worker.shared.busy.load(Ordering::Acquire));
        assert_eq!(taken.recv().unwrap().at_us, 0);
        assert!(worker.offer(true, 14 * s, 1.0, &picture));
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
