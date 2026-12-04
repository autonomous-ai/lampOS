//! `faces`: the eyes' face detector on the NPU (#8964), for lamp-eyes alone.
//!
//! YuNet (2023mar) converted for the A733's NPU at the eyes' fixed input,
//! 320x256, B, G, R in planes, as `lamp_eyes::picture` makes it, int16
//! dynamic fixed point inside, u8 in (`docs/npu.md`, "faces"). It runs on a
//! socket of its own (`--faces-socket`), never the JSON-line one: one frame
//! is 245,760 bytes, past that socket's line in base64. The model is a file
//! given by path (`--faces-model`), pinned here by its SHA-256 and checked
//! at each load; no Store fetch, no crop: the eyes' own planes go in as
//! they are.
//!
//! One ask per connection:
//!
//! - the ask: one JSON line, [`ask_line`], then exactly [`FRAME_BYTES`]
//!   bytes;
//! - the answer: one JSON line, `{"ok":true,"op":"faces","model",
//!   "ms":{"input","npu"},"tensors":[{"dims","format","quant"}…12],
//!   "bytes":N}`, then exactly N bytes, the twelve raw output tensors one
//!   after another in that order (YuNet's own: cls, obj, bbox and kps at
//!   strides 8, 16 and 32), each `[1, C, H, W]` and little-endian; or one
//!   line `{"ok":false,"code","why","retry_ms"?}` and nothing after it,
//!   `code` one of `private`, `rate`, `busy`, `unavailable`, `bad_request`.
//!
//! The raw tensors go back, not faces: the eyes decode them with
//! `lamp_eyes::faces::decode`, the same function their CPU detector's
//! outputs go through, so one decode (prior cells, score 0.6, NMS 0.3, the
//! sanity checks) serves both and can never drift apart; the NPU service
//! stays a runner that knows no YuNet. The cost is 53,760 bytes back
//! instead of a few hundred, well under a millisecond on a local socket.
//!
//! Only `lamp-eyes.service` run as `lampos` may ask, as the kernel names
//! the connector (`SO_PEERCRED` and its cgroup); any other is closed
//! unanswered and counted. Its own heat budget (`Config::each`), apart from
//! apps' `pose`; refused while the lamp is private, read at the ask and
//! again after the run, as `pose` is. Bounded: the socket is served on one
//! thread, one ask at a time, so one frame is in flight at most; an ask has
//! [`WAIT`] for all its bytes; a run past [`RUN_DEADLINE`] has hung and the
//! watchdog ends the process, as for `pose`.
use crate::{
    engine::{Backend, Format, Input, LoadError, Net, Quant, Tensor},
    service::{Conditions, Refused},
};
use lamp_msgs::HeatLevel;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, TryLockError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// The op's name, on the ask and the answer.
pub const OP: &str = "faces";
/// The converted model's file, as `training/npu-yunet/` makes it.
pub const MODEL_FILE: &str = "yunet_2023mar_320x256_int16.nb";
/// Its exact size and SHA-256: any other file is refused at its load.
pub const MODEL_BYTES: u64 = 208_480;
pub const MODEL_SHA256: &str = "b51681db39c65ca83d9ca0539713b66292011e8bac146affe692ed5610cae291";
/// The frame the model takes: the eyes' working picture.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 256;
pub const FRAME_BYTES: usize = 3 * WIDTH * HEIGHT;
/// Its layout: three planes of bytes, blue, green, red (OpenCV's order).
pub const LAYOUT: &str = "bgr_planar";
/// YuNet's twelve outputs.
pub const OUTPUTS: usize = 12;
/// The one unit that may ask, run as `lampos`.
pub const EYES_UNIT: &str = "lamp-eyes.service";
/// The longest ask line read.
pub const MOST_LINE_BYTES: u64 = 1024;
/// How long one asker has for its whole ask, line and frame.
pub const WAIT: Duration = Duration::from_millis(500);
/// A run longer than this has hung (one takes about 2 ms on lamp-6baf):
/// the watchdog ends the process.
pub const RUN_DEADLINE: Duration = Duration::from_secs(2);

/// The ask's line for a frame of [`FRAME_BYTES`].
pub fn ask_line() -> Value {
    json!({"op": OP, "width": WIDTH, "height": HEIGHT, "layout": LAYOUT, "bytes": FRAME_BYTES})
}

/// What `faces` is set to.
#[derive(Clone, Debug)]
pub struct Config {
    /// The shortest time between two runs, at ok, warm and hot: 10, 4 and
    /// 1 a second. The eyes look at most 4 times a second with a face.
    pub each: [Duration; 3],
    /// After a load that failed, the wait before the next.
    pub retry: Duration,
    /// [`RUN_DEADLINE`].
    pub run_deadline: Duration,
    /// The model's size and SHA-256: [`MODEL_BYTES`] and [`MODEL_SHA256`]
    /// (the tests pin a file of their own).
    pub model_bytes: u64,
    pub model_sha256: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            each: [
                Duration::from_millis(100),
                Duration::from_millis(250),
                Duration::from_secs(1),
            ],
            retry: Duration::from_secs(30),
            run_deadline: RUN_DEADLINE,
            model_bytes: MODEL_BYTES,
            model_sha256: MODEL_SHA256.to_owned(),
        }
    }
}

/// The settings `lamp-npu serve` takes for `faces`: both flags or
/// neither. Neither: no second socket, nothing of this runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub socket: PathBuf,
    pub model: PathBuf,
}

impl Settings {
    pub fn from_flags(socket: Option<&str>, model: Option<&str>) -> Result<Option<Self>, String> {
        match (socket, model) {
            (None, None) => Ok(None),
            (Some(socket), Some(model)) => Ok(Some(Self {
                socket: socket.into(),
                model: model.into(),
            })),
            _ => Err("--faces-socket and --faces-model go together".to_owned()),
        }
    }
}

/// Whether the model at `path` is the pinned one, `size` bytes with this
/// `sha256`: its size, then its SHA-256 over the bytes read.
pub fn check_model(path: &Path, size: u64, sha256: &str) -> Result<(), String> {
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(size + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.len() as u64 != size {
        return Err(format!(
            "{} is {} bytes, not the pinned model's {size}",
            path.display(),
            bytes.len()
        ));
    }
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if digest != sha256 {
        return Err(format!(
            "{} does not match the pinned SHA-256 ({}…)",
            path.display(),
            &sha256[..sha256.len().min(12)]
        ));
    }
    Ok(())
}

/// One answer: its line and the bytes after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub line: Value,
    pub bytes: Vec<u8>,
}

/// How many asks were answered and refused, for the journal.
#[derive(Debug, Default)]
pub struct Counts {
    pub answered: AtomicU64,
    pub refused: AtomicU64,
    pub peers_refused: AtomicU64,
}

pub struct Faces {
    config: Config,
    model: PathBuf,
    backend: Box<dyn Backend>,
    /// The one net: a run holds this lock, and an ask that finds it held
    /// is `busy`, never queued. Kept while the process runs, and let go
    /// only with it, so VIPLite's `vip_init` and `vip_destroy` pair on the
    /// one thread that serves the socket (`vip_lite.h`); the eyes ask at
    /// least twice a second while the camera is open.
    net: Mutex<Option<Box<dyn Net>>>,
    /// When the last run started, for the heat budget.
    last: Mutex<Option<Instant>>,
    /// A load that failed: why, and when one is tried again.
    failed: Mutex<Option<(String, Instant)>>,
    /// The run or load under way, by the real clock, and its deadline.
    running: Mutex<Option<(Instant, Duration)>>,
    pub counts: Counts,
}

impl Faces {
    pub fn new(config: Config, model: PathBuf, backend: Box<dyn Backend>) -> Arc<Self> {
        Arc::new(Self {
            config,
            model,
            backend,
            net: Mutex::new(None),
            last: Mutex::new(None),
            failed: Mutex::new(None),
            running: Mutex::new(None),
            counts: Counts::default(),
        })
    }

    /// Loads the model now, if it is not, so the first look does not wait
    /// for it. What failed, if it did.
    pub fn preload(&self, now: Instant) -> Result<(), Refused> {
        let mut net = self.net.lock().expect("net");
        self.loaded(&mut net, now).map(|_| ())
    }

    /// The loaded net, loaded now if none: the file checked against the
    /// pin first, at each load.
    fn loaded<'a>(
        &self,
        net: &'a mut Option<Box<dyn Net>>,
        now: Instant,
    ) -> Result<&'a mut Box<dyn Net>, Refused> {
        if net.is_none() {
            if let Some((why, retry_at)) = self.failed.lock().expect("failed").clone()
                && now < retry_at
            {
                return Err(Refused::new(
                    "unavailable",
                    format!("the faces model is unavailable: {why}"),
                    Some(retry_at - now),
                ));
            }
            let pinned = check_model(
                &self.model,
                self.config.model_bytes,
                &self.config.model_sha256,
            );
            let loaded = pinned.map_err(LoadError::Failed).and_then(|()| {
                *self.running.lock().expect("running") =
                    Some((Instant::now(), crate::service::LOAD_DEADLINE));
                let loaded = self.backend.load(&self.model);
                *self.running.lock().expect("running") = None;
                let loaded = loaded?;
                let input = loaded.input();
                let want = Input {
                    width: WIDTH,
                    height: HEIGHT,
                    planar: true,
                };
                if input != want {
                    return Err(LoadError::Failed(format!(
                        "the model takes {input:?}, not {want:?}"
                    )));
                }
                Ok(loaded)
            });
            match loaded {
                Ok(loaded) => {
                    eprintln!("[lamp-npu] faces model {} loaded", self.model.display());
                    *self.failed.lock().expect("failed") = None;
                    *net = Some(loaded);
                }
                Err(error) => {
                    let why = error.to_string();
                    eprintln!(
                        "[lamp-npu] the faces model did not load, again in {} s: {why}",
                        self.config.retry.as_secs()
                    );
                    *self.failed.lock().expect("failed") =
                        Some((why.clone(), now + self.config.retry));
                    return Err(Refused::new(
                        "unavailable",
                        format!("the faces model is unavailable: {why}"),
                        Some(self.config.retry),
                    ));
                }
            }
        }
        Ok(net.as_mut().expect("loaded above"))
    }

    /// The answer to one ask: its line, already read and parsed, and its
    /// frame. `conditions` is read before the run and again after it.
    pub fn ask(
        &self,
        asked: &Value,
        frame: &[u8],
        now: Instant,
        conditions: &dyn Fn() -> Conditions,
    ) -> Result<Answer, Refused> {
        let first = conditions();
        if first.private {
            return Err(private());
        }
        check_ask(asked)?;
        if frame.len() != FRAME_BYTES {
            return Err(Refused::new(
                "bad_request",
                format!("the frame is {} bytes, not {FRAME_BYTES}", frame.len()),
                None,
            ));
        }
        let each = self.config.each[match first.heat {
            HeatLevel::Ok => 0,
            HeatLevel::Warm => 1,
            HeatLevel::Hot => 2,
        }];
        let mut net = match self.net.try_lock() {
            Ok(net) => net,
            Err(TryLockError::WouldBlock) => {
                return Err(Refused::new(
                    "busy",
                    "a frame is being run",
                    Some(Duration::from_millis(10)),
                ));
            }
            Err(TryLockError::Poisoned(_)) => panic!("net"),
        };
        {
            let mut last = self.last.lock().expect("last");
            if let Some(at) = *last
                && now < at + each
            {
                return Err(Refused::new(
                    "rate",
                    format!("at most one frame each {} ms now", each.as_millis()),
                    Some(at + each - now),
                ));
            }
            *last = Some(now);
        }
        let loaded = self.loaded(&mut net, now)?;
        *self.running.lock().expect("running") = Some((Instant::now(), self.config.run_deadline));
        let run = loaded.run(frame);
        *self.running.lock().expect("running") = None;
        let (outputs, ms) =
            run.map_err(|why| Refused::new("unavailable", why, Some(self.config.retry)))?;
        drop(net);
        if outputs.len() != OUTPUTS {
            return Err(Refused::new(
                "unavailable",
                format!("the model gave {} outputs, not {OUTPUTS}", outputs.len()),
                None,
            ));
        }
        if conditions().private {
            return Err(private());
        }
        let round2 = |value: f64| (value * 100.0).round() / 100.0;
        let (tensors, bytes) = encode(&outputs);
        Ok(Answer {
            line: json!({
                "ok": true,
                "op": OP,
                "model": &self.config.model_sha256[..self.config.model_sha256.len().min(12)],
                "ms": {"input": round2(ms.input), "npu": round2(ms.npu)},
                "tensors": tensors,
                "bytes": bytes.len(),
            }),
            bytes,
        })
    }

    /// How long the run or load under way has taken, once past its
    /// deadline: the watchdog's cue.
    pub fn hung(&self, now: Instant) -> Option<Duration> {
        let (started, deadline) = (*self.running.lock().expect("running"))?;
        let taken = now.saturating_duration_since(started);
        (taken >= deadline).then_some(taken)
    }
}

fn private() -> Refused {
    Refused::new("private", "the lamp is private", None)
}

/// The ask's line must name this op, this frame and this layout.
fn check_ask(asked: &Value) -> Result<(), Refused> {
    let bad = |why: &str| Err(Refused::new("bad_request", why, None));
    if asked["op"] != OP {
        return bad("op: faces");
    }
    if asked["width"] != WIDTH || asked["height"] != HEIGHT {
        return bad("width and height: 320 and 256");
    }
    if asked["layout"] != LAYOUT {
        return bad("layout: bgr_planar");
    }
    if asked["bytes"] != FRAME_BYTES {
        return bad("bytes: 245760");
    }
    Ok(())
}

/// The format's name on the wire.
pub fn format_name(format: Format) -> &'static str {
    match format {
        Format::F32 => "f32",
        Format::F16 => "f16",
        Format::U8 => "u8",
        Format::I8 => "i8",
        Format::U16 => "u16",
        Format::I16 => "i16",
        Format::I32 => "i32",
        Format::U32 => "u32",
    }
}

/// Each tensor's description, and all their bytes one after another.
pub fn encode(tensors: &[Tensor]) -> (Vec<Value>, Vec<u8>) {
    let mut bytes = Vec::with_capacity(tensors.iter().map(|tensor| tensor.data.len()).sum());
    let described = tensors
        .iter()
        .map(|tensor| {
            bytes.extend_from_slice(&tensor.data);
            let quant = match tensor.quant {
                Quant::None => Value::Null,
                Quant::Dfp { pos } => json!({"dfp": pos}),
                Quant::Affine { scale, zero } => json!({"affine": {"scale": scale, "zero": zero}}),
            };
            json!({"dims": tensor.dims, "format": format_name(tensor.format), "quant": quant})
        })
        .collect();
    (described, bytes)
}

/// Whether a connection's peer may ask, from the kernel's naming of it.
pub type May = Arc<dyn Fn(&UnixStream) -> bool + Send + Sync>;

/// Only `lamp-eyes.service` run as `uid`, as the kernel names the
/// connector by `SO_PEERCRED` and its cgroup; none named (off Linux) is
/// never it.
pub fn eyes_only(uid: Option<u32>) -> May {
    Arc::new(move |stream| {
        lamp_ipc::caller::is_unit_as(lamp_ipc::caller::of_stream(stream).as_ref(), uid, EYES_UNIT)
    })
}

/// Serves `listener` on this thread until the process ends, one ask at a
/// time.
pub fn serve(
    listener: UnixListener,
    faces: Arc<Faces>,
    conditions: Arc<dyn Fn() -> Conditions + Send + Sync>,
    may: May,
) {
    serve_within(listener, faces, conditions, may, WAIT);
}

/// [`serve`], with `wait` for [`WAIT`].
pub fn serve_within(
    listener: UnixListener,
    faces: Arc<Faces>,
    conditions: Arc<dyn Fn() -> Conditions + Send + Sync>,
    may: May,
    wait: Duration,
) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if !may(&stream) {
            let refused = faces.counts.peers_refused.fetch_add(1, Ordering::Relaxed) + 1;
            // The first, then each hundredth: a local process can't fill
            // the journal.
            if refused == 1 || refused.is_multiple_of(100) {
                eprintln!(
                    "[lamp-npu] faces: {refused} connection(s) refused: only {EYES_UNIT} may ask"
                );
            }
            let _ = stream.shutdown(std::net::Shutdown::Both);
            continue;
        }
        one(&stream, &faces, conditions.as_ref(), wait);
    }
}

/// A stream read until one deadline, however its bytes come.
struct Within<'a> {
    stream: &'a UnixStream,
    until: Instant,
}

impl Read for Within<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        let mut stream = self.stream;
        stream.read(buf)
    }
}

/// One ask on `stream`: read, answered, written.
fn one(stream: &UnixStream, faces: &Faces, conditions: &dyn Fn() -> Conditions, wait: Duration) {
    let _ = stream.set_write_timeout(Some(wait));
    let mut reader = BufReader::new(Within {
        stream,
        until: Instant::now() + wait,
    });
    let mut line = String::new();
    if (&mut reader)
        .take(MOST_LINE_BYTES)
        .read_line(&mut line)
        .is_err()
        || !line.ends_with('\n')
    {
        return;
    }
    let answer = match serde_json::from_str::<Value>(line.trim_end()) {
        Err(_) => Err(Refused::new("bad_request", "not one JSON object", None)),
        Ok(asked) => match check_ask(&asked) {
            Err(refused) => Err(refused),
            Ok(()) => {
                let mut frame = vec![0u8; FRAME_BYTES];
                if reader.read_exact(&mut frame).is_err() {
                    return;
                }
                faces.ask(&asked, &frame, Instant::now(), conditions)
            }
        },
    };
    let mut writer = stream;
    match answer {
        Ok(answer) => {
            faces.counts.answered.fetch_add(1, Ordering::Relaxed);
            let _ =
                writeln!(writer, "{}", answer.line).and_then(|()| writer.write_all(&answer.bytes));
        }
        Err(refused) => {
            faces.counts.refused.fetch_add(1, Ordering::Relaxed);
            let _ = writeln!(writer, "{}", refused.json());
        }
    }
}
