//! The camera through the door: `camera.snapshot` and `camera.stream`
//! (the `camera` grant, docs/control.md, "The camera").
//!
//! The door never opens the camera. The eyes own it, and say each frame the
//! camera makes on `camera/image`, the eyes' topic for any program on the
//! lamp, while it is open (`lamp-eyes`, #10152). The door takes its pictures
//! from that topic and no other way ([`crate::camera_topic`]), each frame as
//! the camera made it (1280 by 960 on the product; nothing here decodes or
//! encodes a picture): a snapshot is the newest frame the bus keeps, if it
//! is fresh; a stream subscribes only while it runs and sends each new
//! frame as a binary frame (the fast stream), or, with no binary sink, as a
//! `camera.frame` event, [`FPS_MOST`] a second at most. So nothing here
//! holds the device. The eyes' sight file it read before (`lamp-eyes
//! --sight-file`, 320 across) is gone.
//!
//! Never while the lamp is private: the privacy switch ends every stream at
//! once with a `camera.ended` event and refuses a snapshot, whatever the
//! topic holds. The voice stops the eyes' camera then too, so the frames
//! stop, but the door doesn't wait on that.
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use base64::Engine as _;
use serde_json::{Value, json};

use crate::parts::Events;
use crate::protocol::{Error, ErrorCode};

/// A stream's most frames a second, and its default. The eyes say every
/// frame the camera makes on `camera/image` (25 a second on the product), so
/// a stream sends each new one as it comes, never one twice, up to the rate
/// asked.
pub const FPS_MOST: u8 = 30;
pub const FPS_DEFAULT: u8 = 2;
/// A stream with no fresh frame this long ends, saying so.
pub const GONE_AFTER: Duration = Duration::from_secs(10);
/// `fps_now` is the rate new frames came at over this long.
pub const RATE_OVER: Duration = Duration::from_secs(2);
/// How often a stream looks for a new frame, whatever its rate: new frames
/// go as they come, not on a clock of their own.
const LOOK_EVERY: Duration = Duration::from_millis(20);

const CAMERA_CLOSED: &str = "the camera is closed";

/// How long after the ask a camera that opens on demand (the ring has 1 s of
/// that to draw the mark, [`MARK_SHOWN_WITHIN`]) has to give its first
/// frame to a snapshot.
pub const OPENS_WITHIN: Duration = Duration::from_millis(3_000);

/// A stream's `fps`: the frames it may send, on a schedule a gap apart
/// rather than a gap after the last one sent. A camera at the rate asked
/// sends its frames about a gap apart, some a hair early: a gap after the
/// last one sent dropped each of those and sent the next, a third of the
/// camera's frames lost (16 a second of a 25 fps camera at `fps: 25`,
/// lamp-75c9 9 Nov). So a frame may go up to half a gap before it is due,
/// never within half a gap of the last one sent, and each one sent puts the
/// next due a gap on, from no earlier than half a gap before it went: a
/// stream that sent nothing for a while is owed no burst. In any one
/// second a stream sends `fps` frames, and one more at most.
struct Pace {
    gap: Duration,
    due: Option<std::time::Instant>,
    last: Option<std::time::Instant>,
}

impl Pace {
    fn new(fps: u8) -> Self {
        Self {
            gap: Duration::from_secs(1) / u32::from(fps.max(1)),
            due: None,
            last: None,
        }
    }

    /// Whether a frame at `now` may go.
    fn ready(&self, now: std::time::Instant) -> bool {
        let half = self.gap / 2;
        self.due.is_none_or(|due| now + half >= due)
            && self
                .last
                .is_none_or(|last| now.saturating_duration_since(last) >= half)
    }

    /// A frame went at `now`.
    fn sent(&mut self, now: std::time::Instant) {
        let floor = now.checked_sub(self.gap / 2).unwrap_or(now);
        self.due = Some(self.due.map_or(now, |due| due.max(floor)) + self.gap);
        self.last = Some(now);
    }
}

/// The source's rate, for `fps_now`: when each new frame of the eyes was
/// first seen, whichever stream saw it, with the frame's time on the file,
/// so a frame two streams see counts once, however late one of them notes
/// it, and a slow stream's skipped frames still count.
#[derive(Default)]
pub struct Rate(std::sync::Mutex<std::collections::VecDeque<(std::time::Instant, SystemTime)>>);

impl Rate {
    /// A frame written at `modified` seen at `at`: counted once. A stream
    /// that read the frame's time and was descheduled before it got here
    /// notes it after the other has noted the next frame; the frames of the
    /// last [`RATE_OVER`] are all remembered, so that is not a second count.
    fn saw(&self, modified: SystemTime, at: std::time::Instant) {
        if let Ok(mut held) = self.0.lock() {
            if held.iter().any(|(_, seen)| *seen == modified) {
                return;
            }
            held.push_back((at, modified));
            while held
                .front()
                .is_some_and(|(first, _)| at.duration_since(*first) > RATE_OVER)
            {
                held.pop_front();
            }
        }
    }

    /// New frames a second over the last [`RATE_OVER`], to a tenth; none
    /// before two were seen in it.
    pub fn now(&self) -> Option<f64> {
        let held = self.0.lock().ok()?;
        let fresh: Vec<_> = held
            .iter()
            .map(|(at, _)| at)
            .filter(|at| at.elapsed() <= RATE_OVER)
            .collect();
        let (first, last) = (fresh.first()?, fresh.last()?);
        let span = last.duration_since(**first).as_secs_f64();
        (fresh.len() >= 2 && span > 0.0)
            .then(|| (((fresh.len() - 1) as f64 / span) * 10.0).round() / 10.0)
    }
}

/// Whether the lamp is private now.
pub type Private = Arc<dyn Fn() -> bool + Send + Sync>;

/// Where the fast stream's binary frames go, once the server has given it.
pub type Sink = Arc<std::sync::OnceLock<crate::parts::Binary>>;
/// The fast stream's sizes a computer may ask for. The camera runs at one
/// size whoever reads it (1280 by 960 on the product, #10152), and either
/// size gets each frame as the camera made it: halving to 640x480 in
/// lamp-control cost 41.5% of a core on the lamp (#10547). Each frame's
/// header says its own size.
pub const SIZES: [&str; 2] = ["640x480", "1280x720"];
/// A camera frame larger than this is not read or sent.
pub const CAMERA_FRAME_MAX: usize = 512 * 1024;
/// How long the fast stream waits for a frame before it looks at the rest
/// again: the lamp turning private ends a stream within it, as the slow
/// path's look ([`LOOK_EVERY`]) does, though the camera stops saying frames
/// then.
const FAST_WAIT: Duration = LOOK_EVERY;

/// A size asked for, if it's one of [`SIZES`], as width and height.
pub fn size_of(size: &str) -> Option<(u32, u32)> {
    if !SIZES.contains(&size) {
        return None;
    }
    let (width, height) = size.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

/// One fast frame as it goes on the WebSocket, binary: the header's length
/// (4 bytes, big-endian), the header (JSON: `ev` `camera.frame`, `bytes`,
/// `width`, `height`, `fps_now`, `age_ms`), then the JPEG.
pub fn binary_frame(header: &Value, jpeg: &[u8]) -> Vec<u8> {
    let header = header.to_string().into_bytes();
    let length = u32::try_from(header.len())
        .unwrap_or(u32::MAX)
        .to_be_bytes();
    [&length[..], &header, jpeg].concat()
}

/// Asks the ring for its mark (`light/mark`, `lamp_msgs::RingMark`) for a
/// client: `blink` once for a snapshot, else held [`MARK_HOLDS`] ahead.
pub type Mark = Arc<dyn Fn(&str, bool) + Send + Sync>;
/// When the ring last drew a client's mark, as it said (`light/mark_drawn`,
/// `lamp_msgs::RingMarkDrawn`): none, never or not lately.
pub type Drawn = Arc<dyn Fn(&str) -> Option<std::time::Instant> + Send + Sync>;
/// A picture goes only while the ring said it drew its client's mark this
/// recently: a mark asked but not drawn stops the pictures (Thirteen's P2
/// on #4521). Also how long a stream's first frames and a snapshot wait
/// for the ring to say so.
pub const MARK_SHOWN_WITHIN: Duration = Duration::from_secs(1);
/// Why a stream ends, or a snapshot is refused, with no mark drawn.
pub const MARK_NOT_SHOWN: &str = "the ring is not showing the camera's mark";

/// Whether a stream may send a picture now, by its client's mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Drawn within [`MARK_SHOWN_WITHIN`]: the picture goes.
    Yes,
    /// Not drawn yet, inside the first [`MARK_SHOWN_WITHIN`]: held back.
    NotYet,
    /// Not drawn for [`MARK_SHOWN_WITHIN`]: the stream ends.
    Never,
}

/// Whether `drawn` says `client`'s mark was drawn at or after `since` and
/// within [`MARK_SHOWN_WITHIN`] of now.
fn drawn_since(drawn: &Drawn, client: &str, since: std::time::Instant) -> bool {
    drawn(client).is_some_and(|at| at >= since && at.elapsed() <= MARK_SHOWN_WITHIN)
}

/// Whether a stream `client` began at `started` may send now, by its mark
/// as the ring said it drew it: the camera's pictures and the
/// microphone's blocks alike.
pub fn shown(drawn: &Drawn, client: &str, started: std::time::Instant) -> Shown {
    if drawn_since(drawn, client, started) {
        Shown::Yes
    } else if started.elapsed() < MARK_SHOWN_WITHIN {
        Shown::NotYet
    } else {
        Shown::Never
    }
}

/// A stream's mark is asked again this often...
pub const MARK_EVERY: Duration = Duration::from_secs(1);
/// ...to hold this far ahead, so one lost renewal leaves no gap.
pub const MARK_HOLDS: Duration = Duration::from_secs(2);

/// The mark asked for on the bus, `lamp_msgs::RingMark` on `light/mark`, on
/// the boot's monotonic clock `clock_id`, as `kind` (the camera's, or the
/// microphone's), with `publish` sending it.
pub fn mark_on(
    clock_id: String,
    kind: lamp_msgs::MarkKind,
    publish: impl Fn(&lamp_msgs::RingMark) + Send + Sync + 'static,
) -> Mark {
    Arc::new(move |client: &str, blink: bool| {
        let now_us = lamp_ipc::monotonic_us();
        publish(&lamp_msgs::RingMark {
            claim: lamp_msgs::Claim {
                source: format!("control:{client}"),
                priority: lamp_msgs::Priority::Skill,
                clock_id: clock_id.clone(),
                until_us: now_us + u64::try_from(MARK_HOLDS.as_micros()).unwrap_or(u64::MAX),
            },
            kind,
            blink,
        });
    })
}

/// The newest frame: its JPEG, how old it is, and when it was captured.
#[derive(Debug)]
pub struct Frame {
    pub jpeg: Vec<u8>,
    pub age: Duration,
    pub captured: SystemTime,
}

impl Frame {
    /// As a reply or an event carries it.
    pub fn json(&self) -> Value {
        json!({
            "jpeg": base64::engine::general_purpose::STANDARD.encode(&self.jpeg),
            "bytes": self.jpeg.len(),
            "age_ms": u64::try_from(self.age.as_millis()).unwrap_or(u64::MAX),
        })
    }
}

/// Why a frame was not taken, as the door says it: the camera closed (no
/// frame said, or none fresh), or the one said was replaced or not whole
/// as it was read.
const BEING_WRITTEN: &str = "the frame was being written; ask again";

/// The frame `said` names, read now from `topic` ([`crate::camera_topic::read`]'s
/// checks: at most [`CAMERA_FRAME_MAX`]), as the camera made it, or why not,
/// in the door's words.
pub fn frame_of(
    topic: &crate::camera_topic::Topic,
    said: &crate::camera_topic::Said,
) -> Result<Frame, &'static str> {
    let now_us = lamp_ipc::monotonic_us();
    let jpeg = topic.read(said, now_us).map_err(|why| match why {
        "replaced" | "not whole" => BEING_WRITTEN,
        _ => CAMERA_CLOSED,
    })?;
    Ok(Frame {
        jpeg,
        age: Duration::from_micros(now_us.saturating_sub(said.captured_us())),
        captured: said.stamp(),
    })
}

/// The newest frame the bus keeps on `camera/image`, if it is fresh
/// ([`frame_of`]); or why not.
pub fn newest(topic: &crate::camera_topic::Topic) -> Result<Frame, &'static str> {
    match topic.latest() {
        Ok(Some(said)) => frame_of(topic, &said),
        _ => Err(CAMERA_CLOSED),
    }
}

/// Whether the bus keeps a frame of the eyes' now that is still fresh, its
/// file not opened: what a snapshot asks before the ring's blink, so a
/// snapshot whose blink is never drawn reads nothing.
fn open_now(topic: &crate::camera_topic::Topic) -> Result<(), &'static str> {
    let said = topic.latest().ok().flatten().ok_or(CAMERA_CLOSED)?;
    let fresh = lamp_ipc::monotonic_us().saturating_sub(said.captured_us())
        <= crate::camera_topic::FRESH.as_micros() as u64;
    (said.source == crate::camera_topic::EYES_SOURCE && fresh)
        .then_some(())
        .ok_or(CAMERA_CLOSED)
}

/// How long a snapshot tries again for a frame caught as the eyes put the
/// next one in place ([`BEING_WRITTEN`]): at the camera's 25 a second, a
/// read can fall between a rename and its message.
const WRITTEN_AGAIN_WITHIN: Duration = Duration::from_millis(100);

/// The camera as the door reads it: `camera/image`, whether the lamp is
/// private, and each client's stream.
pub struct Camera {
    topic: crate::camera_topic::Topic,
    private: Private,
    /// Each client's stream: its turn, and whether it runs. Each `on` is a
    /// new turn, so a frame made by a stream that ended is never taken for
    /// the one that replaced it.
    streams: HashMap<String, (u64, Arc<AtomicBool>)>,
    turns: u64,
    /// The ring's mark, and its word that it drew it; none, no camera at
    /// all (it is never seen unmarked).
    mark: Option<(Mark, Drawn)>,
    rate: Arc<Rate>,
    /// Where the fast stream's binary frames go.
    fast: Option<Sink>,
    /// A camera that opens when asked (a desktop's, `--camera-opens-on-demand`):
    /// the ring's mark is asked before a frame is looked for, and a closed
    /// camera has [`OPENS_WITHIN`] to give its first frame. Off, as the eyes'
    /// camera is: a closed camera is told at once, with no mark.
    on_demand: bool,
}

impl Camera {
    /// The camera from `camera/image` (`topic`).
    pub fn new(topic: crate::camera_topic::Topic, private: Private) -> Self {
        Self {
            topic,
            private,
            streams: HashMap::new(),
            turns: 0,
            mark: None,
            rate: Arc::default(),
            fast: None,
            on_demand: false,
        }
    }

    /// The camera opens when asked: see the field.
    pub fn on_demand(mut self, yes: bool) -> Self {
        self.on_demand = yes;
        self
    }

    /// The fast stream: every frame the camera makes, from `camera/image`,
    /// as binary frames through `sink`.
    pub fn fast(mut self, sink: Sink) -> Self {
        self.fast = Some(sink);
        self
    }

    /// The frames' files opened so far, for every snapshot and stream
    /// ([`crate::camera_topic::Topic::reads`]).
    pub fn reads(&self) -> u64 {
        self.topic.reads()
    }

    /// The ring's mark while it is seen through, and its word that it drew
    /// it: a picture goes only within [`MARK_SHOWN_WITHIN`] of that word.
    pub fn marking(mut self, mark: Mark, drawn: Drawn) -> Self {
        self.mark = Some((mark, drawn));
        self
    }

    fn mark(&self) -> Result<&(Mark, Drawn), Error> {
        self.mark.as_ref().ok_or_else(|| {
            Error::new(
                ErrorCode::Refused,
                "the camera is not shown on the ring here, so it is not given",
            )
        })
    }

    /// `camera.snapshot`: the ring blinks its mark as it is taken.
    pub fn snapshot(&self, client: &str) -> Result<Value, Error> {
        if (self.private)() {
            return Err(Error::new(ErrorCode::Private, "the lamp is private"));
        }
        let (mark, drawn) = self.mark()?;
        // Off, a closed camera is told at once, before any mark, and no
        // frame's file is opened before the ring draws the blink.
        if !self.on_demand {
            open_now(&self.topic).map_err(|why| Error::new(ErrorCode::Refused, why))?;
        }
        // The blink asked, the picture goes once the ring says it drew it,
        // and not at all if it doesn't within a second. A camera that opens on
        // demand has up to [`OPENS_WITHIN`] after the ask to give its first
        // frame.
        let asked = std::time::Instant::now();
        mark(client, true);
        while !drawn_since(drawn, client, asked) {
            if asked.elapsed() >= MARK_SHOWN_WITHIN {
                return Err(Error::new(ErrorCode::Refused, MARK_NOT_SHOWN));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // The frame read now, the blink drawn. A frame caught as the eyes
        // put the next in place is tried again for a moment; a closed camera
        // is waited for only when it opens on demand.
        let drew = std::time::Instant::now();
        let frame = loop {
            match newest(&self.topic) {
                Ok(frame) => break frame,
                Err(BEING_WRITTEN) if drew.elapsed() < WRITTEN_AGAIN_WITHIN => {}
                Err(CAMERA_CLOSED) if self.on_demand && asked.elapsed() < OPENS_WITHIN => {}
                Err(why) => return Err(Error::new(ErrorCode::Refused, why)),
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        if (self.private)() {
            return Err(Error::new(ErrorCode::Private, "the lamp is private"));
        }
        Ok(frame.json())
    }

    /// `camera.stream`, on or off. On again while one runs takes the new
    /// rate.
    pub fn stream(
        &mut self,
        client: &str,
        on: bool,
        fps: Option<u8>,
        size: Option<&str>,
        events: Events,
    ) -> Result<Value, Error> {
        self.end(client);
        if !on {
            return Ok(json!({"stream": "off"}));
        }
        if (self.private)() {
            return Err(Error::new(ErrorCode::Private, "the lamp is private"));
        }
        let (mark, drawn) = self.mark()?.clone();
        // `camera/image`, subscribed only while this stream runs: the
        // subscription goes with it.
        let reading = self
            .topic
            .subscribe()
            .map_err(|_| Error::new(ErrorCode::Refused, CAMERA_CLOSED))?;
        let fps = fps.unwrap_or(FPS_DEFAULT).clamp(1, FPS_MOST);
        let running = Arc::new(AtomicBool::new(true));
        self.turns += 1;
        let turn = self.turns;
        self.streams
            .insert(client.to_owned(), (turn, running.clone()));
        let (topic, private, client) =
            (self.topic.clone(), self.private.clone(), client.to_owned());
        let rate = self.rate.clone();
        let on_demand = self.on_demand;
        // The fast stream once the server has given its sink: every frame
        // the camera makes, as it made it. Else each new frame as an event.
        let asked = size.unwrap_or(SIZES[0]);
        let fast = self.fast.as_ref().and_then(|sink| {
            size_of(asked)?;
            Some(sink.get()?.clone())
        });
        let fast_size = fast.as_ref().map(|_| asked.to_owned());
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let marked = |at: &mut Option<std::time::Instant>| {
                if at.is_none_or(|at| at.elapsed() >= MARK_EVERY) {
                    mark(&client, false);
                    *at = Some(std::time::Instant::now());
                }
                shown(&drawn, &client, started)
            };
            match fast {
                Some(sink) => {
                    let send = |frame: &[u8]| {
                        sink(&client, crate::parts::Media::Camera, Some(turn), frame);
                    };
                    run_fast(
                        reading,
                        fps,
                        on_demand,
                        &running,
                        &private,
                        &marked,
                        &rate,
                        &send,
                        &|event| events(&client, with_turn(event, turn)),
                    );
                }
                None => run(
                    reading,
                    &topic,
                    fps,
                    on_demand,
                    &running,
                    &private,
                    &marked,
                    &rate,
                    &|event| events(&client, with_turn(event, turn)),
                ),
            }
        });
        Ok(match fast_size {
            Some(size) => json!({
                "stream": "on", "fps": fps, "fps_now": self.rate.now(), "fast": true, "size": size,
            }),
            None => json!({"stream": "on", "fps": fps, "fps_now": self.rate.now()}),
        })
    }

    /// Whether `client`'s stream of `turn` runs now: not after it ended,
    /// and not for a stream started after it.
    pub fn streaming(&self, client: &str, turn: u64) -> bool {
        self.streams
            .get(client)
            .is_some_and(|(now, running)| *now == turn && running.load(Ordering::SeqCst))
    }

    /// The turn of `client`'s newest stream, running or ended by itself
    /// (the lamp private, the camera closed), until its `off`: a
    /// `camera.ended` of an older turn is not this stream's end.
    pub fn turn(&self, client: &str) -> Option<u64> {
        self.streams.get(client).map(|(turn, _)| *turn)
    }

    /// Ends `client`'s stream, if any, without an event: its own `off`,
    /// `stop` or going.
    pub fn end(&mut self, client: &str) {
        if let Some((_, running)) = self.streams.remove(client) {
            running.store(false, Ordering::SeqCst);
        }
    }
}

/// One stream with no binary sink, on its own thread: each new
/// `camera/image` frame as it comes, at most `fps` a second, read as the
/// camera made it ([`frame_of`]) and told as a `camera.frame` event,
/// the mark asked before each. A frame the pace passes over is never read.
/// Ends when `running` is cleared, the lamp turns private, or no frame
/// comes for [`GONE_AFTER`] (the camera closed); the subscription goes with
/// it.
#[allow(clippy::too_many_arguments)]
fn run(
    mut reading: crate::camera_topic::Reading,
    topic: &crate::camera_topic::Topic,
    fps: u8,
    on_demand: bool,
    running: &AtomicBool,
    private: &Private,
    marked: &dyn Fn(&mut Option<std::time::Instant>) -> Shown,
    rate: &Rate,
    tell: &dyn Fn(Value),
) {
    // At most `fps` a second: a new frame before it is due waits for the
    // next one.
    let mut pace = Pace::new(fps);
    let mut last: Option<SystemTime> = None;
    let mut fresh_at = std::time::Instant::now();
    let mut marked_at = None;
    let ended = |why: &str| {
        running.store(false, Ordering::SeqCst);
        tell(json!({"ev": "camera.ended", "why": why}));
    };
    while running.load(Ordering::SeqCst) {
        if private() {
            return ended("the lamp is private");
        }
        // Every frame said counts toward the camera's rate, sent or not.
        let newest = reading.newest(LOOK_EVERY, &mut |said| {
            rate.saw(said.stamp(), std::time::Instant::now());
        });
        let said = match newest {
            Ok(Some(said)) => said,
            Ok(None) => {
                if fresh_at.elapsed() >= GONE_AFTER {
                    return ended(CAMERA_CLOSED);
                }
                // No frame yet: ask the ring for the mark all the same, so
                // that a camera which opens on demand (a desktop's) has been
                // asked to.
                if on_demand {
                    let _ = marked(&mut marked_at);
                }
                continue;
            }
            Err(_) => return ended(CAMERA_CLOSED),
        };
        let now = std::time::Instant::now();
        fresh_at = now;
        // The mark is on the ring before the picture leaves, as the ring
        // says: not drawn, no picture. It is asked with every frame said, so
        // it is renewed whatever the pace (at `fps: 1` too).
        let shown = marked(&mut marked_at);
        if shown == Shown::Never {
            return ended(MARK_NOT_SHOWN);
        }
        if shown == Shown::NotYet || last == Some(said.stamp()) || !pace.ready(now) {
            continue;
        }
        // Private since the wait began: not this frame either (Thirteen's
        // P3 on #4521).
        if private() {
            return ended("the lamp is private");
        }
        if !running.load(Ordering::SeqCst) {
            return;
        }
        let Ok(frame) = frame_of(topic, &said) else {
            continue;
        };
        // Private or ended while it was read.
        if private() {
            return ended("the lamp is private");
        }
        if !running.load(Ordering::SeqCst) {
            return;
        }
        pace.sent(now);
        last = Some(said.stamp());
        let mut event = frame.json();
        event["ev"] = json!("camera.frame");
        event["fps_now"] = json!(rate.now());
        tell(event);
    }
}

/// One fast stream, on its own thread: the newest `camera/image` frame as
/// it comes, at most `fps` a second, read and sent as the camera made it,
/// as a binary frame through `send`, the mark asked before each. A frame the pace passes over is never
/// read. Ends when `running` is cleared, the lamp turns private, or no frame
/// comes for [`GONE_AFTER`] (the camera closed); the subscription goes with
/// it. A camera that opens on demand is asked for, by the mark, while no
/// frame has come.
#[allow(clippy::too_many_arguments)]
fn run_fast(
    mut reading: crate::camera_topic::Reading,
    fps: u8,
    on_demand: bool,
    running: &AtomicBool,
    private: &Private,
    marked: &dyn Fn(&mut Option<std::time::Instant>) -> Shown,
    rate: &Rate,
    send: &dyn Fn(&[u8]),
    tell: &dyn Fn(Value),
) {
    let mut pace = Pace::new(fps);
    let mut marked_at = None;
    let mut fresh_at = std::time::Instant::now();
    let mut last: Option<SystemTime> = None;
    let ended = |why: &str| {
        running.store(false, Ordering::SeqCst);
        tell(json!({"ev": "camera.ended", "why": why}));
    };
    while running.load(Ordering::SeqCst) {
        if private() {
            return ended("the lamp is private");
        }
        // Every frame said counts toward the camera's rate, sent or not.
        let newest = reading.newest(FAST_WAIT, &mut |said| {
            rate.saw(said.stamp(), std::time::Instant::now());
        });
        let said = match newest {
            Ok(Some(said)) => said,
            Ok(None) => {
                if fresh_at.elapsed() >= GONE_AFTER {
                    return ended("the camera is closed");
                }
                // No frame yet: a camera that opens on demand is asked for.
                if on_demand {
                    let _ = marked(&mut marked_at);
                }
                continue;
            }
            Err(_) => return ended("the camera is closed"),
        };
        let now = std::time::Instant::now();
        fresh_at = now;
        // The mark is on the ring before the picture leaves, as the ring
        // says: not drawn, no picture. It is asked with every frame said, so
        // it is renewed whatever the pace (at `fps: 1` too).
        let shown = marked(&mut marked_at);
        if shown == Shown::Never {
            return ended(MARK_NOT_SHOWN);
        }
        if shown == Shown::NotYet || last == Some(said.stamp()) || !pace.ready(now) {
            continue;
        }
        // Private since the wait began (it waits up to `FAST_WAIT`): not
        // this frame either (Thirteen's P3 on #4521).
        if private() {
            return ended("the lamp is private");
        }
        // Ended meanwhile (`off`, `stop`, a re-pairing): not this frame.
        if !running.load(Ordering::SeqCst) {
            return;
        }
        let Ok(jpeg) = reading.read(&said, lamp_ipc::monotonic_us()) else {
            continue;
        };
        let (width, height) = (said.image.width, said.image.height);
        // Private or ended while it was read.
        if private() {
            return ended("the lamp is private");
        }
        if !running.load(Ordering::SeqCst) {
            return;
        }
        pace.sent(now);
        last = Some(said.stamp());
        let age_ms = lamp_ipc::monotonic_us().saturating_sub(said.captured_us()) / 1_000;
        let header = json!({
            "ev": "camera.frame", "bytes": jpeg.len(), "width": width, "height": height,
            "fps_now": rate.now(), "age_ms": age_ms,
        });
        send(&binary_frame(&header, &jpeg));
    }
}

/// The internal field a `camera.frame` or `camera.ended` event carries its
/// stream's turn in, for the writer to hold it to that stream
/// ([`Camera::streaming`], [`Camera::turn`]) and take off before it goes: a
/// computer never sees it.
pub const TURN_FIELD: &str = "_stream_turn";

/// Whether a `camera.ended` of stream `turn` is an older stream's late end,
/// after a newer stream of the same client started (`newest`, its
/// [`Camera::turn`]): then it is not the newer stream's end, and the writer
/// drops it. An end without a turn, or with no stream left, is taken as it is.
pub fn older_end(turn: Option<u64>, newest: Option<u64>) -> bool {
    turn.zip(newest)
        .is_some_and(|(turn, newest)| turn != newest)
}

/// A `camera.frame` or `camera.ended` event with its stream's turn; any
/// other as it is. An older stream's late end then never ends a newer one
/// (banana's P3 on #5881).
fn with_turn(mut event: Value, turn: u64) -> Value {
    if event["ev"] == "camera.frame" || event["ev"] == "camera.ended" {
        event[TURN_FIELD] = json!(turn);
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// A ring that always says it drew the mark, as one that shows it does.
    fn drawn_now() -> Drawn {
        Arc::new(|_| Some(std::time::Instant::now()))
    }

    /// The eyes' side of `camera/image` for a test: a bus and the eyes'
    /// folder of its own, its frames written beside the file and renamed
    /// over it, then said, as `lamp_eyes::camera_image` says them.
    struct Eyes {
        folder: PathBuf,
        bus: lamp_bus::Bus,
        topic: crate::camera_topic::Topic,
        publisher: lamp_bus::Publisher,
    }

    impl Eyes {
        fn new() -> Self {
            // Short: a bus's socket path is at most 103 bytes.
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let folder = std::env::temp_dir().join(format!(
                "lce-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let bus = lamp_bus::Bus::new(folder.join("bus")).unwrap();
            let topic = crate::camera_topic::Topic::at(bus.clone(), &folder).unwrap();
            let mut publisher = bus
                .publisher_declared(
                    lamp_msgs::ImageRef::TOPIC,
                    &lamp_msgs::ImageRef::declaration(),
                    crate::camera_topic::EYES_SOURCE,
                )
                .unwrap();
            publisher.expires_after(Some(Duration::from_secs(2)));
            Self {
                folder,
                bus,
                topic,
                publisher,
            }
        }

        /// A camera reading these eyes, private as `private` says.
        fn camera(&self, private: Private) -> Camera {
            Camera::new(self.topic.clone(), private)
        }

        /// `frame` put in place and said, captured `ago` before now.
        fn say_aged(&mut self, frame: &[u8], ago: Duration) {
            let beside = self.folder.join("camera.jpg.new");
            std::fs::write(&beside, frame).unwrap();
            std::fs::rename(&beside, self.topic.file()).unwrap();
            let size = crate::camera_topic::jpeg_size(frame).unwrap_or((1, 1));
            let stamp = (SystemTime::now() - ago)
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_secs_f64();
            self.publisher
                .publish_json(
                    lamp_ipc::monotonic_us(),
                    &lamp_msgs::ImageRef {
                        path: self.topic.file().to_str().unwrap().to_owned(),
                        width: size.0,
                        height: size.1,
                        encoding: "jpeg".to_owned(),
                        stamp,
                    },
                )
                .unwrap();
        }

        /// `frame` put in place and said now.
        fn say(&mut self, frame: &[u8]) {
            self.say_aged(frame, Duration::ZERO);
        }

        /// `count` frames said, `gap` apart.
        fn say_each(&mut self, frame: &[u8], count: u32, gap: Duration) {
            for _ in 0..count {
                self.say(frame);
                std::thread::sleep(gap);
            }
        }
    }

    /// The product's camera frame, 1280 by 960: made once, since a debug
    /// build takes a while to make one.
    fn frame() -> Vec<u8> {
        static FRAME: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        FRAME
            .get_or_init(|| crate::camera_topic::synthetic(1_280, 960))
            .clone()
    }

    /// A reply's or an event's picture, and its size.
    fn picture(value: &Value) -> (Vec<u8>, Option<(u32, u32)>) {
        let jpeg = base64::engine::general_purpose::STANDARD
            .decode(value["jpeg"].as_str().unwrap())
            .unwrap();
        let size = crate::camera_topic::jpeg_size(&jpeg);
        (jpeg, size)
    }

    /// A snapshot is `camera/image`'s newest frame, fresh and whole, as the
    /// camera made it (1280 by 960): nothing said is the camera closed, a
    /// frame replaced or broken since its message is "ask again", and one
    /// captured over a second ago is the camera closed. A frame of another
    /// size goes as it is too.
    #[test]
    fn a_snapshot_is_the_newest_whole_fresh_frame_as_the_camera_made_it() {
        let mut eyes = Eyes::new();
        let camera = eyes
            .camera(Arc::new(|| false))
            .marking(Arc::new(|_, _| {}), drawn_now());
        assert_eq!(
            camera.snapshot("c_1").unwrap_err().why,
            "the camera is closed"
        );
        let whole = frame();
        eyes.say(&whole);
        let reply = camera.snapshot("c_1").unwrap();
        let (jpeg, size) = picture(&reply);
        assert_eq!(size, Some((1_280, 960)));
        assert_eq!(jpeg, whole);
        assert_eq!(reply["bytes"], jpeg.len());
        assert!(reply["age_ms"].as_u64().is_some_and(|age| age < 1_000));
        // Caught mid-write: the file's frame is not whole.
        eyes.say(&whole);
        std::fs::write(eyes.topic.file(), &whole[..whole.len() / 2]).unwrap();
        let why = camera.snapshot("c_1").unwrap_err().why;
        assert!(why.contains("ask again"), "{why}");
        // Old: the camera has closed.
        eyes.say_aged(&whole, Duration::from_secs(2));
        assert_eq!(
            camera.snapshot("c_1").unwrap_err().why,
            "the camera is closed"
        );
        // The eyes' 320 by 240, after a failed full-size open: as it is too.
        let small = crate::camera_topic::synthetic(320, 240);
        eyes.say(&small);
        assert_eq!(picture(&camera.snapshot("c_1").unwrap()).0, small);
        // Not the eyes' (another publisher): no camera.
        let mut other = eyes
            .bus
            .publisher_declared(
                lamp_msgs::ImageRef::TOPIC,
                &lamp_msgs::ImageRef::declaration(),
                "someone",
            )
            .unwrap();
        other
            .publish_json(
                lamp_ipc::monotonic_us(),
                &lamp_msgs::ImageRef {
                    path: eyes.topic.file().to_str().unwrap().to_owned(),
                    width: 320,
                    height: 240,
                    encoding: "jpeg".to_owned(),
                    stamp: SystemTime::now()
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .unwrap()
                        .as_secs_f64(),
                },
            )
            .unwrap();
        assert_eq!(
            camera.snapshot("c_1").unwrap_err().why,
            "the camera is closed"
        );
    }

    #[test]
    fn a_snapshot_waits_for_a_camera_that_opens_on_demand() {
        let mut eyes = Eyes::new();
        let camera = eyes
            .camera(Arc::new(|| false))
            .marking(Arc::new(|_, _| {}), drawn_now())
            .on_demand(true);
        let opening = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            // Written beside and renamed into place, then said, as the eyes
            // say each frame: a plain write could be read half written,
            // which is told at once as "ask again" (#9674: ARM64 run
            // 48463996028, 10 Dec, on a voice-only change).
            eyes.say(&frame());
            eyes
        });
        let reply = camera.snapshot("c_1").unwrap();
        assert_eq!(picture(&reply).1, Some((1_280, 960)));
        drop(opening.join().unwrap());
    }

    #[test]
    fn by_default_a_closed_camera_is_told_at_once_and_no_mark_is_asked() {
        let eyes = Eyes::new();
        let asked: Arc<Mutex<Vec<(String, bool)>>> = Arc::default();
        let into = asked.clone();
        let camera = eyes.camera(Arc::new(|| false)).marking(
            Arc::new(move |client, blink| into.lock().unwrap().push((client.to_owned(), blink))),
            drawn_now(),
        );
        let started = std::time::Instant::now();
        assert_eq!(
            camera.snapshot("c_1").unwrap_err().why,
            "the camera is closed"
        );
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn the_ring_marks_every_picture_and_with_no_mark_there_is_no_camera() {
        let mut eyes = Eyes::new();
        eyes.say(&frame());
        let asked: Arc<Mutex<Vec<(String, bool)>>> = Arc::default();
        let into = asked.clone();
        let mut camera = eyes.camera(Arc::new(|| false)).marking(
            Arc::new(move |client: &str, blink| {
                into.lock().unwrap().push((client.to_owned(), blink))
            }),
            drawn_now(),
        );
        camera.snapshot("c_1").unwrap();
        assert_eq!(*asked.lock().unwrap(), [("c_1".to_owned(), true)]);
        let events: Events = Arc::new(|_, _| {});
        camera.stream("c_2", true, Some(5), None, events).unwrap();
        eyes.say_each(&frame(), 8, Duration::from_millis(40));
        assert!(
            asked.lock().unwrap().contains(&("c_2".to_owned(), false)),
            "held while it streams"
        );
        camera.end("c_2");
        // A camera nobody can see on the ring is no camera.
        let unmarked = eyes.camera(Arc::new(|| false));
        assert!(
            unmarked
                .snapshot("c_1")
                .unwrap_err()
                .why
                .contains("not shown on the ring")
        );
    }

    /// Arrivals `period` apart, every other one `early` before it is due,
    /// as a camera's frames come: how many of them `fps` sends.
    fn paced(
        fps: u8,
        period: Duration,
        early: Duration,
        count: u32,
    ) -> (u32, Vec<std::time::Instant>) {
        let start = std::time::Instant::now();
        let mut pace = Pace::new(fps);
        let mut sent = Vec::new();
        for at in 0..count {
            let now = start + period * at - if at % 2 == 1 { early } else { Duration::ZERO };
            if pace.ready(now) {
                pace.sent(now);
                sent.push(now);
            }
        }
        (sent.len() as u32, sent)
    }

    #[test]
    fn a_camera_at_the_rate_asked_sends_every_frame_though_some_come_a_hair_early() {
        // 25 fps for 10 s, every other frame 1 ms early: all 250, where a
        // gap after the last sent kept 2 in 3 (16 a second, lamp-75c9).
        let (sent, _) = paced(25, Duration::from_millis(40), Duration::from_millis(1), 250);
        assert_eq!(sent, 250);
    }

    #[test]
    fn a_slower_rate_asked_is_kept_over_time_and_never_bursts() {
        for fps in [2u8, 5, 10, 20] {
            let (sent, times) = paced(
                fps,
                Duration::from_millis(40),
                Duration::from_millis(3),
                250,
            );
            // 10 s of a 25 fps camera: `fps` a second, give or take one.
            let want = u32::from(fps) * 10;
            assert!((want - 1..=want + 1).contains(&sent), "fps {fps}: {sent}");
            // Never two closer than half a gap.
            let half = Duration::from_secs(1) / u32::from(fps) / 2;
            assert!(
                times.windows(2).all(|pair| pair[1] - pair[0] >= half),
                "fps {fps}"
            );
            // In any one second, `fps` and one more at most.
            for (at, first) in times.iter().enumerate() {
                let within = times[at..]
                    .iter()
                    .take_while(|t| **t - *first < Duration::from_secs(1))
                    .count();
                assert!(
                    within <= usize::from(fps) + 1,
                    "fps {fps}: {within} in a second"
                );
            }
        }
    }

    #[test]
    fn a_frame_noted_late_by_a_stalled_stream_still_counts_once() {
        let rate = Rate::default();
        let t0 = std::time::Instant::now() - Duration::from_millis(1500);
        let m = |ms: u64| SystemTime::UNIX_EPOCH + Duration::from_millis(ms);
        // The eyes write a frame every 100 ms: 10 a second. Two streams look.
        // Now and then one of them read a frame's time, stalled, and notes it
        // only after the other has noted the NEXT frame.
        for i in 0..15u64 {
            let at = t0 + Duration::from_millis(100 * i);
            rate.saw(m(1000 + 100 * i), at);
            if i % 3 == 2 {
                // The stalled stream's note of frame i - 1, then the other's of i again.
                rate.saw(m(1000 + 100 * (i - 1)), at + Duration::from_millis(30));
                rate.saw(m(1000 + 100 * i), at + Duration::from_millis(31));
            }
        }
        let fps = rate.now().expect("measured");
        assert!((9.5..=10.5).contains(&fps), "{fps}");
    }

    #[test]
    fn a_stream_that_sent_nothing_for_a_while_is_owed_one_frame_not_many() {
        let start = std::time::Instant::now();
        let mut pace = Pace::new(10);
        pace.sent(start);
        // Nothing for 5 s, then frames 40 ms apart: one goes at once, then
        // about a gap apart, not the 50 a schedule from 0 would owe.
        let back = start + Duration::from_secs(5);
        let mut sent = 0;
        for at in 0..25u32 {
            let now = back + Duration::from_millis(40) * at;
            if pace.ready(now) {
                pace.sent(now);
                sent += 1;
            }
        }
        // 1 s of frames at `fps: 10`: 10, and one more at most.
        assert!((10..=11).contains(&sent), "{sent}");
    }

    #[test]
    fn fps_now_is_the_eyes_rate_whoever_streams_and_however_slowly() {
        let mut eyes = Eyes::new();
        let mut camera = eyes
            .camera(Arc::new(|| false))
            .marking(Arc::new(|_, _| {}), drawn_now());
        let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
        let into = seen.clone();
        let events: Events = Arc::new(move |_, event| into.lock().unwrap().push(event));
        // Before two frames were seen, none.
        assert_eq!(
            camera
                .stream("c_1", true, Some(30), None, events.clone())
                .unwrap()["fps_now"],
            Value::Null
        );
        // A second computer, and a slow one: neither doubles nor halves it.
        camera
            .stream("c_2", true, Some(1), None, events.clone())
            .unwrap();
        // The eyes say a new frame every 100 ms for 1.5 s: 10 a second.
        let small = crate::camera_topic::synthetic(320, 240);
        for _ in 0..15 {
            std::thread::sleep(Duration::from_millis(100));
            eyes.say(&small);
        }
        // 10 a second written. Neither doubled by two streams nor halved by
        // the slow one: under 15 and over 5. Both bounds are wide, since a
        // loaded runner reads 6.3 (the full gate, 3 Nov) as its sleeps
        // stretch, and 12.6 (train 865's ARM64, 13 Nov) as late frames
        // bunch; the bug it guards would read 20 or 1.
        let fps = camera.rate.now().expect("measured");
        assert!((5.0..=15.0).contains(&fps), "{fps}");
        // The first frame each sent said none yet: null, never 0.
        let seen = seen.lock().unwrap();
        assert!(seen.iter().any(|event| event["fps_now"].is_null()));
        assert!(seen.iter().all(|event| event["fps_now"].is_null()
            || event["fps_now"].as_f64().is_some_and(|fps| fps > 0.0)));
        camera.end("c_1");
        camera.end("c_2");
    }

    /// A fast stream of `size` from a `camera/image` of the test's: the
    /// eyes' side writes `frame` beside its file and renames it over it,
    /// then says it, 20 times 40 ms apart. The stream's answer, and what
    /// went through its sink.
    fn fast_stream(size: Option<&str>, frame: &[u8]) -> (Value, Vec<Vec<u8>>) {
        // Short: a bus's socket path is at most 103 bytes.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let folder = std::env::temp_dir().join(format!(
            "lcf-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let bus = lamp_bus::Bus::new(folder.join("bus")).unwrap();
        let topic = crate::camera_topic::Topic::at(bus.clone(), &folder).unwrap();
        let got: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
        let into = got.clone();
        let sink: Sink = Arc::default();
        let _ = sink.set(Arc::new(
            move |client: &str, media, _turn: Option<u64>, frame: &[u8]| {
                assert_eq!(client, "c_1");
                assert_eq!(media, crate::parts::Media::Camera);
                into.lock().unwrap().push(frame.to_vec());
                true
            },
        ));
        let mut camera = Camera::new(topic.clone(), Arc::new(|| false))
            .marking(Arc::new(|_, _| {}), drawn_now())
            .fast(sink);
        let events: Events = Arc::new(|_, _| {});
        let answer = camera.stream("c_1", true, Some(30), size, events).unwrap();
        let mut eyes = bus
            .publisher_declared(
                lamp_msgs::ImageRef::TOPIC,
                &lamp_msgs::ImageRef::declaration(),
                crate::camera_topic::EYES_SOURCE,
            )
            .unwrap();
        eyes.expires_after(Some(Duration::from_secs(2)));
        let size = crate::camera_topic::jpeg_size(frame).unwrap();
        for _ in 0..20 {
            let beside = folder.join("camera.jpg.new");
            std::fs::write(&beside, frame).unwrap();
            std::fs::rename(&beside, topic.file()).unwrap();
            let stamp = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_secs_f64();
            eyes.publish_json(
                lamp_ipc::monotonic_us(),
                &lamp_msgs::ImageRef {
                    path: topic.file().to_str().unwrap().to_owned(),
                    width: size.0,
                    height: size.1,
                    encoding: "jpeg".to_owned(),
                    stamp,
                },
            )
            .unwrap();
            std::thread::sleep(Duration::from_millis(40));
        }
        camera.end("c_1");
        let got = got.lock().unwrap().clone();
        (answer, got)
    }

    /// Each binary frame's header and its JPEG.
    fn parts(frame: &[u8]) -> (Value, &[u8]) {
        let length = u32::from_be_bytes(frame[..4].try_into().unwrap()) as usize;
        (
            serde_json::from_slice(&frame[4..4 + length]).unwrap(),
            &frame[4 + length..],
        )
    }

    #[test]
    fn at_640x480_too_the_fast_stream_sends_the_cameras_own_frame_as_it_is() {
        // Nothing is decoded or encoded here: halving each frame cost 41.5%
        // of a core on the lamp (#10547), so the size asked is the camera's.
        let camera = crate::camera_topic::synthetic(1_280, 960);
        let (answer, got) = fast_stream(None, &camera);
        assert_eq!(
            (answer["fast"].as_bool(), answer["size"].as_str()),
            (Some(true), Some("640x480"))
        );
        assert!(got.len() >= 3, "{}", got.len());
        for frame in &got {
            let (header, jpeg) = parts(frame);
            assert_eq!(
                (
                    header["ev"].as_str(),
                    header["width"].as_u64(),
                    header["height"].as_u64()
                ),
                (Some("camera.frame"), Some(1_280), Some(960))
            );
            assert_eq!(header["bytes"].as_u64(), Some(jpeg.len() as u64));
            assert!(header["age_ms"].as_u64().is_some_and(|age| age < 1_000));
            assert_eq!(jpeg, camera);
        }
    }

    #[test]
    fn at_1280x720_the_fast_stream_sends_the_cameras_own_frame_as_it_is() {
        let camera = crate::camera_topic::synthetic(1_280, 960);
        let (answer, got) = fast_stream(Some("1280x720"), &camera);
        assert_eq!(answer["size"].as_str(), Some("1280x720"));
        assert!(got.len() >= 3, "{}", got.len());
        let (header, jpeg) = parts(&got[0]);
        assert_eq!(
            (header["width"].as_u64(), header["height"].as_u64()),
            (Some(1_280), Some(960))
        );
        assert_eq!(jpeg, camera);
    }

    /// The PM's condition on lifting lamp-control's hide of the eyes'
    /// folder (Queue c7688637392, ruling 1): `camera/image` is subscribed
    /// to only while a stream runs, and a frame's file read only while a
    /// stream runs or for a snapshot, one frame (each the session lets in
    /// only with the `camera` grant,
    /// `session::tests::a_camera_stream_without_the_camera_grant_never_reaches_the_camera`).
    /// With the eyes saying frames all along: nothing before, one read for
    /// a snapshot and no subscription, reads while a stream runs, and none
    /// once it ends.
    #[test]
    fn camera_image_is_read_only_for_a_snapshot_or_while_a_stream_runs() {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let folder = std::env::temp_dir().join(format!(
            "lcr-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let bus = lamp_bus::Bus::new(folder.join("bus")).unwrap();
        let topic = crate::camera_topic::Topic::at(bus.clone(), &folder).unwrap();
        let sink: Sink = Arc::default();
        let _ = sink.set(Arc::new(|_: &str, _, _: Option<u64>, _: &[u8]| true));
        let mut camera = Camera::new(topic.clone(), Arc::new(|| false))
            .marking(Arc::new(|_, _| {}), drawn_now())
            .fast(sink);
        let mut eyes = bus
            .publisher_declared(
                lamp_msgs::ImageRef::TOPIC,
                &lamp_msgs::ImageRef::declaration(),
                crate::camera_topic::EYES_SOURCE,
            )
            .unwrap();
        eyes.expires_after(Some(Duration::from_secs(2)));
        let frame = crate::camera_topic::synthetic(640, 480);
        let say = |eyes: &mut lamp_bus::Publisher, count: u32| {
            for _ in 0..count {
                let beside = folder.join("camera.jpg.new");
                std::fs::write(&beside, &frame).unwrap();
                std::fs::rename(&beside, topic.file()).unwrap();
                let stamp = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap()
                    .as_secs_f64();
                eyes.publish_json(
                    lamp_ipc::monotonic_us(),
                    &lamp_msgs::ImageRef {
                        path: topic.file().to_str().unwrap().to_owned(),
                        width: 640,
                        height: 480,
                        encoding: "jpeg".to_owned(),
                        stamp,
                    },
                )
                .unwrap();
                std::thread::sleep(Duration::from_millis(40));
            }
        };
        let listeners = || bus.subscribers(lamp_msgs::ImageRef::TOPIC).unwrap().len();
        // No stream: no subscriber, no file opened.
        say(&mut eyes, 10);
        assert_eq!((listeners(), topic.reads()), (0, 0));
        // A snapshot reads the one frame it sends, the newest the bus
        // keeps: no subscription.
        say(&mut eyes, 1);
        camera.snapshot("c_1").unwrap();
        assert_eq!((listeners(), topic.reads()), (0, 1));
        assert_eq!(camera.reads(), 1);
        say(&mut eyes, 10);
        assert_eq!((listeners(), topic.reads()), (0, 1));
        // A stream: subscribed, and its frames read.
        let events: Events = Arc::new(|_, _| {});
        let answer = camera.stream("c_1", true, Some(25), None, events).unwrap();
        assert_eq!(answer["fast"], true);
        assert_eq!(listeners(), 1);
        say(&mut eyes, 10);
        assert!(topic.reads() > 0);
        // Ended: the subscription goes with it (within one wait), and no
        // file is opened after.
        camera.end("c_1");
        std::thread::sleep(FAST_WAIT + Duration::from_millis(500));
        assert_eq!(listeners(), 0);
        let read = topic.reads();
        say(&mut eyes, 10);
        assert_eq!(topic.reads(), read);
    }

    /// The fast path's own privacy and mark (the review of this change): a
    /// stream ends at once when the lamp turns private, though the eyes go
    /// on saying frames, and one whose mark the ring never draws sends
    /// nothing, opens no frame's file, and ends.
    #[test]
    fn a_fast_stream_ends_at_once_when_private_and_reads_nothing_unmarked() {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        for unmarked in [false, true] {
            let folder = std::env::temp_dir().join(format!(
                "lcp-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let bus = lamp_bus::Bus::new(folder.join("bus")).unwrap();
            let topic = crate::camera_topic::Topic::at(bus.clone(), &folder).unwrap();
            let sent = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let counted = sent.clone();
            let sink: Sink = Arc::default();
            let _ = sink.set(Arc::new(move |_: &str, _, _: Option<u64>, _: &[u8]| {
                counted.fetch_add(1, Ordering::SeqCst);
                true
            }));
            let private = Arc::new(AtomicBool::new(false));
            let watching = private.clone();
            let drawn: Drawn = if unmarked {
                Arc::new(|_| None)
            } else {
                drawn_now()
            };
            let mut camera = Camera::new(
                topic.clone(),
                Arc::new(move || watching.load(Ordering::SeqCst)),
            )
            .marking(Arc::new(|_, _| {}), drawn)
            .fast(sink);
            let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
            let into = seen.clone();
            let events: Events = Arc::new(move |_, event| into.lock().unwrap().push(event));
            camera.stream("c_1", true, Some(25), None, events).unwrap();
            let mut eyes = bus
                .publisher_declared(
                    lamp_msgs::ImageRef::TOPIC,
                    &lamp_msgs::ImageRef::declaration(),
                    crate::camera_topic::EYES_SOURCE,
                )
                .unwrap();
            eyes.expires_after(Some(Duration::from_secs(2)));
            let frame = crate::camera_topic::synthetic(640, 480);
            let mut say = |count: u32| {
                for _ in 0..count {
                    let beside = folder.join("camera.jpg.new");
                    std::fs::write(&beside, &frame).unwrap();
                    std::fs::rename(&beside, topic.file()).unwrap();
                    let stamp = SystemTime::now()
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .unwrap()
                        .as_secs_f64();
                    eyes.publish_json(
                        lamp_ipc::monotonic_us(),
                        &lamp_msgs::ImageRef {
                            path: topic.file().to_str().unwrap().to_owned(),
                            width: 640,
                            height: 480,
                            encoding: "jpeg".to_owned(),
                            stamp,
                        },
                    )
                    .unwrap();
                    std::thread::sleep(Duration::from_millis(40));
                }
            };
            let ended = |seen: &Mutex<Vec<Value>>| {
                seen.lock()
                    .unwrap()
                    .iter()
                    .find(|event| event["ev"] == "camera.ended")
                    .map(|event| event["why"].as_str().unwrap_or_default().to_owned())
            };
            if unmarked {
                // Frames said for longer than the mark's second: none sent, no
                // file opened, and the stream ends saying why.
                say(40);
                assert_eq!(sent.load(Ordering::SeqCst), 0);
                assert_eq!(topic.reads(), 0);
                assert_eq!(ended(&seen).as_deref(), Some(MARK_NOT_SHOWN));
            } else {
                say(10);
                assert!(topic.reads() > 0);
                // Private, the eyes still saying frames: ended within a few
                // looks, and nothing read or sent after.
                private.store(true, Ordering::SeqCst);
                let turned = std::time::Instant::now();
                while ended(&seen).is_none() && turned.elapsed() < Duration::from_secs(2) {
                    say(1);
                }
                assert_eq!(ended(&seen).as_deref(), Some("the lamp is private"));
                assert!(
                    turned.elapsed() < Duration::from_millis(500),
                    "{:?}",
                    turned.elapsed()
                );
                std::thread::sleep(FAST_WAIT * 5);
                let (read, went) = (topic.reads(), sent.load(Ordering::SeqCst));
                say(10);
                assert_eq!((topic.reads(), sent.load(Ordering::SeqCst)), (read, went));
            }
            camera.end("c_1");
        }
    }

    /// Without the eyes' folder (a unit that hides it) there is no camera
    /// at all: no topic, so nothing to read. With it and no binary sink, a
    /// stream tells each new frame as a `camera.frame` event, as the camera
    /// made it, with its age and the camera's rate.
    #[test]
    fn without_the_eyes_folder_no_camera_and_without_a_sink_events_of_each_frame() {
        let mut eyes = Eyes::new();
        assert!(
            crate::camera_topic::Topic::at(eyes.bus.clone(), &eyes.folder.join("hidden")).is_none()
        );
        let mut camera = eyes
            .camera(Arc::new(|| false))
            .marking(Arc::new(|_, _| {}), drawn_now());
        let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
        let into = seen.clone();
        let events: Events = Arc::new(move |_, event| into.lock().unwrap().push(event));
        let answer = camera.stream("c_1", true, Some(5), None, events).unwrap();
        assert!(answer.get("fast").is_none(), "{answer}");
        eyes.say_each(&frame(), 20, Duration::from_millis(40));
        camera.end("c_1");
        let seen = seen.lock().unwrap();
        let frames: Vec<&Value> = seen
            .iter()
            .filter(|event| event["ev"] == "camera.frame")
            .collect();
        // 0.8 s at `fps: 5`: about 4, and never more than `fps` and one in
        // a second.
        assert!((3..=6).contains(&frames.len()), "{}", frames.len());
        for event in frames {
            let (jpeg, size) = picture(event);
            assert_eq!(size, Some((1_280, 960)));
            assert_eq!(event["bytes"], jpeg.len());
            assert!(event["age_ms"].as_u64().is_some_and(|age| age < 1_000));
        }
    }

    #[test]
    fn a_frame_goes_only_with_the_very_stream_that_made_it() {
        // banana, 9 Nov: a frame the first stream queued must not go through
        // a stream started after it, before that one's mark is drawn. Each
        // `on` is a turn of its own, and the writer asks for that turn.
        let eyes = Eyes::new();
        let mut camera = eyes
            .camera(Arc::new(|| false))
            .marking(Arc::new(|_, _| {}), drawn_now());
        let events: Events = Arc::new(|_, _| {});
        camera
            .stream("c_1", true, None, None, events.clone())
            .unwrap();
        let first = camera.streams["c_1"].0;
        assert!(camera.streaming("c_1", first));
        // Off, then on again, while a frame of the first is still queued.
        camera
            .stream("c_1", false, None, None, events.clone())
            .unwrap();
        assert!(!camera.streaming("c_1", first));
        camera
            .stream("c_1", true, None, None, events.clone())
            .unwrap();
        let second = camera.streams["c_1"].0;
        assert_ne!(first, second);
        assert!(!camera.streaming("c_1", first), "the first stream's frame");
        assert!(camera.streaming("c_1", second));
        // On again while one runs is a new turn too.
        camera
            .stream("c_1", true, None, None, events.clone())
            .unwrap();
        assert!(!camera.streaming("c_1", second));
        let third = camera.streams["c_1"].0;
        // Never another client's, and not once it ends.
        assert!(!camera.streaming("c_2", third));
        camera.end("c_1");
        assert!(!camera.streaming("c_1", third));
    }

    #[test]
    fn a_frame_event_carries_its_streams_turn_for_the_writer_alone() {
        // The writer holds a slow-path picture and a stream's end to the
        // stream that made them and takes the turn off before they go
        // (server.rs); nothing else is marked.
        let frame = with_turn(json!({"ev": "camera.frame", "jpeg": "…"}), 7);
        assert_eq!(frame[TURN_FIELD], 7);
        let ended = with_turn(json!({"ev": "camera.ended", "why": "x"}), 7);
        assert_eq!(ended[TURN_FIELD], 7);
        let other = with_turn(json!({"ev": "camera.snapshot"}), 7);
        assert!(other.get(TURN_FIELD).is_none());
    }

    #[test]
    fn an_older_streams_late_end_never_ends_a_newer_one() {
        // banana's P3 on #5881: the first stream's thread may say its
        // `camera.ended` after the computer started a second stream. The
        // second's turn is the client's newest; the first's end is older and
        // is dropped, while the second's own end, even once it stopped
        // itself, still goes.
        let eyes = Eyes::new();
        let mut camera = eyes
            .camera(Arc::new(|| false))
            .marking(Arc::new(|_, _| {}), drawn_now());
        let events: Events = Arc::new(|_, _| {});
        assert_eq!(camera.turn("c_1"), None);
        camera
            .stream("c_1", true, None, None, events.clone())
            .unwrap();
        let first = camera.turn("c_1").unwrap();
        camera
            .stream("c_1", true, None, None, events.clone())
            .unwrap();
        let second = camera.turn("c_1").unwrap();
        assert_ne!(first, second);
        assert!(
            older_end(Some(first), camera.turn("c_1")),
            "the first's late end"
        );
        assert!(
            !older_end(Some(second), camera.turn("c_1")),
            "the second's own"
        );
        // Ended by itself (private, the camera closed), the turn stays the
        // newest until `off`, so its end still goes.
        camera.streams["c_1"].1.store(false, Ordering::SeqCst);
        assert_eq!(camera.turn("c_1"), Some(second));
        assert!(!older_end(Some(second), camera.turn("c_1")));
        // After `off`, an end with no stream left goes as it is; so does one
        // without a turn.
        camera.end("c_1");
        assert_eq!(camera.turn("c_1"), None);
        assert!(!older_end(Some(first), camera.turn("c_1")));
        assert!(!older_end(None, Some(second)));
        assert_eq!(camera.turn("c_2"), None);
    }

    /// The PM's condition on a snapshot's one read (#10669's c7719145864,
    /// ruling 1): while the lamp is private nothing is seen, and no frame's
    /// file is opened, though the eyes go on saying frames.
    #[test]
    fn nothing_is_seen_while_private() {
        let mut eyes = Eyes::new();
        eyes.say(&frame());
        let mut camera = eyes
            .camera(Arc::new(|| true))
            .marking(Arc::new(|_, _| {}), drawn_now());
        assert_eq!(camera.snapshot("c_1").unwrap_err().code, ErrorCode::Private);
        let events: Events = Arc::new(|_, _| {});
        assert_eq!(
            camera
                .stream("c_1", true, None, None, events)
                .unwrap_err()
                .code,
            ErrorCode::Private
        );
        eyes.say_each(&frame(), 5, Duration::from_millis(40));
        assert_eq!(camera.reads(), 0);
    }

    #[test]
    fn a_stream_sends_each_new_frame_once_and_ends_when_private() {
        let mut eyes = Eyes::new();
        let private = Arc::new(AtomicBool::new(false));
        let watching = private.clone();
        let mut camera = eyes
            .camera(Arc::new(move || watching.load(Ordering::SeqCst)))
            .marking(Arc::new(|_, _| {}), drawn_now());
        let seen: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
        let into = seen.clone();
        let events: Events = Arc::new(move |client, event| {
            into.lock().unwrap().push((client.to_owned(), event));
        });
        assert_eq!(
            camera.stream("c_1", true, Some(5), None, events).unwrap(),
            json!({"stream": "on", "fps": 5, "fps_now": null})
        );
        // One frame said: one frame sent, not five.
        eyes.say(&frame());
        std::thread::sleep(Duration::from_millis(500));
        let frames = |seen: &Mutex<Vec<(String, Value)>>| {
            seen.lock()
                .unwrap()
                .iter()
                .filter(|(_, event)| event["ev"] == "camera.frame")
                .count()
        };
        assert_eq!(frames(&seen), 1);
        private.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(500));
        let seen = seen.lock().unwrap();
        let last = &seen.last().unwrap().1;
        assert_eq!(last["ev"], "camera.ended");
        assert_eq!(last["why"], "the lamp is private");
        assert!(seen.iter().all(|(client, _)| client == "c_1"));
    }

    /// Thirteen's P2 on #4521: a mark asked that the ring never says it
    /// drew (its authority lapsed, its ceiling at 0, the shutdown's warning,
    /// its marks never started) gives no picture. A stream sends nothing in
    /// its first second and then ends; a snapshot is refused. Once the ring
    /// says it drew the mark, pictures go.
    #[test]
    fn a_mark_the_ring_never_draws_gives_no_picture() {
        let mut eyes = Eyes::new();
        eyes.say(&frame());
        let drew: Arc<Mutex<Option<std::time::Instant>>> = Arc::default();
        let told = drew.clone();
        let drawn: Drawn = Arc::new(move |_| *told.lock().unwrap());
        let mut camera = eyes
            .camera(Arc::new(|| false))
            .marking(Arc::new(|_, _| {}), drawn);
        let refused = camera.snapshot("c_1").unwrap_err();
        assert_eq!(refused.why, MARK_NOT_SHOWN);
        // No frame's file was opened for it: the frame is read only once the
        // ring has drawn the blink.
        assert_eq!(camera.reads(), 0);
        let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
        let into = seen.clone();
        let events: Events = Arc::new(move |_, event| into.lock().unwrap().push(event));
        // Frames said all along, as the eyes say them.
        camera.stream("c_1", true, Some(5), None, events).unwrap();
        let keep_fresh = std::thread::spawn(move || {
            eyes.say_each(&frame(), 16, Duration::from_millis(100));
            eyes
        });
        std::thread::sleep(MARK_SHOWN_WITHIN + Duration::from_millis(600));
        let mut eyes = keep_fresh.join().unwrap();
        {
            let seen = seen.lock().unwrap();
            assert!(
                seen.iter().all(|event| event["ev"] != "camera.frame"),
                "{seen:?}"
            );
            let last = seen.last().expect("the stream ended");
            assert_eq!(last["ev"], "camera.ended");
            assert_eq!(last["why"], MARK_NOT_SHOWN);
        }
        // The ring draws it now: a snapshot goes.
        eyes.say(&frame());
        let drawing = drew.clone();
        let ring = std::thread::spawn(move || {
            for _ in 0..40 {
                *drawing.lock().unwrap() = Some(std::time::Instant::now());
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        assert!(camera.snapshot("c_1").is_ok());
        ring.join().unwrap();
    }

    #[test]
    fn off_and_stop_end_a_stream_with_no_more_frames() {
        let mut eyes = Eyes::new();
        let mut camera = eyes
            .camera(Arc::new(|| false))
            .marking(Arc::new(|_, _| {}), drawn_now());
        let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
        let into = seen.clone();
        let events: Events = Arc::new(move |_, event| into.lock().unwrap().push(event));
        camera
            .stream("c_1", true, Some(5), None, events.clone())
            .unwrap();
        eyes.say_each(&frame(), 8, Duration::from_millis(40));
        assert_eq!(
            camera.stream("c_1", false, None, None, events).unwrap(),
            json!({"stream": "off"})
        );
        let before = seen.lock().unwrap().len();
        // A new frame after off is never sent.
        std::thread::sleep(Duration::from_millis(50));
        eyes.say_each(&frame(), 8, Duration::from_millis(40));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(seen.lock().unwrap().len(), before);
    }
}
