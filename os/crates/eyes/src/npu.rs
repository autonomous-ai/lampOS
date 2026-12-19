//! YuNet, the face mesh and the face print on the lamp's NPU (#8964),
//! behind `PAI_EYES_NPU`: `off` (unset, the default: nothing here runs and
//! nothing changes), `shadow` or `on`, each with `,mesh`, `,print` (or
//! `,print=shadow`), both, or neither.
//!
//! The eyes' own picture (`picture.rs`: 320x256, planes of blue, green and
//! red, whole numbers 0 to 255) goes as bytes to pai-npu's `faces` socket
//! (`/run/pai-npu/faces.sock`, `pai_npu::faces`), which answers with
//! YuNet's twelve raw output tensors. They are read through their own
//! quantisation, put back in the order the ONNX model gives them (the cut
//! graph keeps each output's channels apart, `[1, C, H, W]`; the ONNX gives
//! each cell's channels together), and decoded by [`faces::decode`], the
//! function the CPU detector's outputs go through: one decode for both.
//!
//! - `shadow`: each look runs the CPU detector (tract) as before, and its
//!   faces are the look's; the NPU is asked too and the two compared. Every
//!   10 s the journal says how they agreed.
//! - `on`: the NPU's faces are the look's. Any failure (no socket, a
//!   refusal such as `private`, `rate` or `busy`, a late or malformed
//!   answer) makes that look the CPU detector's, counted in the journal.
//!
//! With `,mesh` after either (`shadow,mesh`, `on,mesh`), the face mesh
//! (`--mouth-model`, Face Mesh V2) is asked of the same socket's `mesh` op
//! for each face meshed whose eyes are [`MESH_LEAST_EYES_PX`] or more apart
//! in the picture: the crop as `mesh::crop` cuts it, as bytes (each value
//! times 255, rounded), and the landmarks back, read as the CPU's mesh
//! gives them, so `mouth_open` and everything after take them unchanged.
//! A face under that stays on the CPU's mesh, counted: on lamp-6baf's
//! session the NPU's landmarks were within the CPU's to 0.33 px (p95) from
//! 12 px between the eyes, and up to 28 px off under it, where the CPU's
//! own mesh moves as much for a level of camera noise.
//!
//! - `shadow,mesh`: the CPU's landmarks are used; the NPU's are compared
//!   with them, and every minute the journal says the landmark drift, the
//!   `mouth_open` difference, both paths' times and the faces gated off.
//! - `on,mesh`: the NPU's landmarks are used, and the CPU's mesh for a face
//!   on any failure or timeout, counted.
//!
//! With `,print`, SFace (`--recogniser`) on the same socket's `print` op
//! for each recognition check ([`print`]): `,print` follows the first word,
//! and `,print=shadow` keeps the CPU's print deciding while the detector
//! and the mesh are `on`.
//!
//! One ask at a time, on the look's thread, with [`WAIT`] for all of it;
//! nothing is kept between asks but the counts.
use crate::{
    faces::{self, Face, LEAST_SCORE},
    picture::{HEIGHT, Picture, WIDTH},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// The switch.
pub const ENVIRONMENT: &str = "PAI_EYES_NPU";
/// pai-npu's `faces` socket.
pub const SOCKET: &str = "/run/pai-npu/faces.sock";
/// The longest one ask may take, from connecting to the last byte of the
/// answer: an NPU run is about 2 ms on lamp-6baf, the CPU's about 57 ms.
pub const WAIT: Duration = Duration::from_millis(150);
/// The longest a look's `faces` ask waits out pai-npu's pace, with `on`: one
/// refused as `rate` (its heat budget: one look each 250 ms when the board is
/// warm, which a look's jitter meets a few ms early) waits `retry_ms` and
/// [`PACE_MARGIN`] when that is at most this (a `retry_ms` of 39 ms or less),
/// then asks once more, with at least [`PACE_LEAST_ASK`] of [`WAIT`] left for
/// it; else, or refused again, it is made on the CPU, as before. On
/// lamp-6baf, warm, 15 Dec (before #10826's pacing), 222 of 973 looks went to
/// the CPU, 221 of them for `rate`, its YuNet 66.8 to 90.2 ms at p50 in each
/// 10 s line (and 0 to 4 meshes a minute at 112 to 154 ms: the look's mesh is
/// not waited for, see [`look_askers`]). pai-npu paces from when it took the
/// last ask, so a look that waited moves the look grid by the time from its
/// refused ask to its answered one ([`after_look`]): on the old grid the next
/// look would come that much early and wait longer each time.
pub const PACE_WAIT_MOST: Duration = Duration::from_millis(40);
/// pai-npu says `retry_ms` in whole ms, rounded down: the wait is one more.
pub const PACE_MARGIN: Duration = Duration::from_millis(1);
/// The least of [`WAIT`] left for the ask after a wait for the pace: about
/// an NPU run and its socket on the lamp, as the gaze's `LEAST_ASK`; with
/// less, the CPU's at once, never a second ask likely to time out.
pub const PACE_LEAST_ASK: Duration = Duration::from_millis(25);

/// How often one op's asks waited out pai-npu's pace ([`PACE_WAIT_MOST`]),
/// for its journal line: shared by its asker and the look's thread, never
/// a lock. The waits are as slept, measured; an ask counts as answered only
/// once its answer has been read whole and found sane.
#[derive(Debug, Default)]
pub struct Paced {
    answered: AtomicU64,
    to_cpu: AtomicU64,
    waited_us: AtomicU64,
    most_us: AtomicU64,
    /// The time from the refused ask's start to the answered one's, of the
    /// asks answered since the look loop took it last ([`Paced::take_last`]).
    last_us: AtomicU64,
}

/// What a paced ask waited ([`exchange_paced`]): as slept, the journal's,
/// and from the refused ask's start to the answered one's, what pai-npu saw
/// between them and so what the look grid moves by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waited {
    pub slept: Duration,
    pub moved: Duration,
}

fn micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

impl Paced {
    /// One paced ask's end, once its answer is read: the NPU's or not, and
    /// what it waited for the pace, if it did.
    fn ended(&self, answered: bool, waited: Option<Waited>) {
        let Some(waited) = waited else { return };
        let us = micros(waited.slept);
        if answered {
            self.answered.fetch_add(1, Ordering::Relaxed);
            self.last_us
                .fetch_add(micros(waited.moved), Ordering::Relaxed);
        } else {
            self.to_cpu.fetch_add(1, Ordering::Relaxed);
        }
        self.waited_us.fetch_add(us, Ordering::Relaxed);
        self.most_us.fetch_max(us, Ordering::Relaxed);
    }

    /// How far the look grid moves for the asks answered after a wait since
    /// the last take: from each refused ask's start to its answered one's
    /// ([`after_look`], `pace::look_moved`).
    pub fn take_last(&self) -> Duration {
        Duration::from_micros(self.last_us.swap(0, Ordering::Relaxed))
    }

    /// The asks that waited since the last take: answered by the NPU, made
    /// on the CPU after all, their waits as slept in all and the longest;
    /// the counts begin again.
    pub fn take(&self) -> (u64, u64, Duration, Duration) {
        (
            self.answered.swap(0, Ordering::Relaxed),
            self.to_cpu.swap(0, Ordering::Relaxed),
            Duration::from_micros(self.waited_us.swap(0, Ordering::Relaxed)),
            Duration::from_micros(self.most_us.swap(0, Ordering::Relaxed)),
        )
    }

    /// The journal line's part for the counts since the last take, none
    /// when no ask waited (the line as before).
    pub fn said(&self) -> Option<String> {
        let (answered, to_cpu, waited, most) = self.take();
        (answered + to_cpu > 0).then(|| {
            format!(
                "; {} asks waited out pai-npu's pace ({:.1} ms in all, the longest {:.1} ms), {answered} then answered by it, {to_cpu} then on the CPU",
                answered + to_cpu,
                waited.as_secs_f64() * 1e3,
                most.as_secs_f64() * 1e3
            )
        })
    }
}

/// How often the journal says how the two agreed, or how often `on` fell
/// back.
pub const REPORT_EVERY: Duration = Duration::from_secs(10);
/// Times kept for one report, at most (four looks a second for 10 s is 40).
const MOST_TIMES: usize = 400;
/// The longest answer line, and the most answer bytes, read.
const MOST_LINE_BYTES: u64 = 4096;
const MOST_ANSWER_BYTES: u64 = 1 << 20;
/// A face is meshed on the NPU from this many pixels between its eyes in
/// the picture the detector ran on; under it, on the CPU (lamp-6baf, 4 Dec:
/// from 12 px the NPU's landmarks were 0.15 px mean, 0.33 p95 and its
/// `mouth_open` within 0.0036 of the CPU's on 131 faces of a session).
pub const MESH_LEAST_EYES_PX: f32 = 12.0;
/// With `,mesh`: a face under [`MESH_LEAST_EYES_PX`] is not meshed on the
/// look at all, instead of on the CPU (`on` exactly; off unless set). No
/// reader of the look's mesh takes such a face: the speaking read judges
/// meshed faces from `speaking::LEAST_MESHED_EYES_PX` (16 px) in the mesh's
/// pixels (with `PAI_EYES_MOUTH_FULL_LOOK` a face that reaches 16 px there
/// is never skipped, [`Npu::skips_mesh`]), and a
/// Blendshape V2 seems read due on one (from `seems::READ_EYES_PX`, 10 px)
/// meshes its crop on its own thread, as for any face the look did not
/// mesh. On lamp-6baf (soak B, 7 Dec) each such CPU mesh cost about 71 ms
/// of a core, about 170 a minute for a face side-on at the desk.
pub const MESH_SMALL_SKIP_ENVIRONMENT: &str = "PAI_EYES_MESH_SMALL_SKIP";
/// How often the journal says how the two meshes agreed.
pub const MESH_REPORT_EVERY: Duration = Duration::from_secs(60);
/// The mesh's crop and landmarks.
const MESH_SIDE: usize = 256;
const MESH_NUMBERS: usize = 478 * 3;
/// Two faces are the same face at this IoU or more.
pub const SAME_FACE_IOU: f32 = 0.5;
const STRIDES: [usize; 3] = [8, 16, 32];
/// Each output's channels, in YuNet's order: cls, obj, bbox, kps at
/// strides 8, 16 and 32.
const CHANNELS: [usize; 12] = [1, 1, 1, 1, 1, 1, 4, 4, 4, 10, 10, 10];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Shadow,
    On,
}

impl Mode {
    /// The switch's value: `shadow` or `on` exactly; unset, empty or `off`
    /// is off, and anything else is off and said.
    pub fn parse(value: Option<&str>) -> Result<Self, String> {
        match value {
            None | Some("") | Some("off") => Ok(Self::Off),
            Some("shadow") => Ok(Self::Shadow),
            Some("on") => Ok(Self::On),
            Some(other) => Err(format!(
                "{ENVIRONMENT}={other:?} is not off, shadow or on: off"
            )),
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Shadow => "shadow",
            Self::On => "on",
        }
    }
}

/// The whole switch: the detector's mode, whether the mesh goes too, the
/// print's mode, if it goes, whether the eyes may ask Light-ASD's two
/// encoders (`,asd`, #9157; the speaking read asks them only with
/// `PAI_EYES_SPEAKING_ASD`, [`crate::asd`]), whether the seems read
/// asks the expression model (`,expression`, #1671), and whether the
/// activity read asks Perception Encoder Core B16 (`,activity`, #10529).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    pub mode: Mode,
    pub mesh: bool,
    pub print: Option<Mode>,
    /// `,asd`: pai-npu serves Light-ASD's two encoders (#9157). Read here
    /// so the same line serves both units; the eyes' read that asks them
    /// is its own switch (`PAI_EYES_SPEAKING_ASD`).
    pub asd: bool,
    /// `,gaze`: pai-npu serves the gaze model and the gaze's mesh, which
    /// the eyes' gaze worker asks for the largest face with `,mesh` `on`
    /// ([`crate::gaze_worker`]).
    pub gaze: bool,
    /// `,expression`: the seems read (`--seems-blendshapes`) asks pai-npu's
    /// `expression` op for the near face's mood ([`crate::expression`]).
    pub expression: bool,
    /// `,activity`: the look's picture goes to pai-npu's `activity` op for
    /// what the person at the desk is doing ([`crate::doing_now`]).
    pub activity: bool,
}

impl Switch {
    pub const OFF: Self = Self {
        mode: Mode::Off,
        mesh: false,
        print: None,
        asd: false,
        gaze: false,
        expression: false,
        activity: false,
    };

    /// `shadow` or `on`, then any of `,mesh`, `,print` or `,print=shadow`,
    /// `,asd`, `,gaze`, `,expression` and `,activity`, each once, in any order:
    /// `shadow,mesh`, `on,mesh,print=shadow`, `on,print`,
    /// `on,mesh,print,asd,gaze,expression,activity`. Unset, empty or `off` is off;
    /// anything else (`mesh` or `print` alone, after `off`, twice, or
    /// another word) is off and said.
    pub fn parse(value: Option<&str>) -> Result<Self, String> {
        let refused = || {
            format!(
                "{ENVIRONMENT}={:?} is not off, or shadow or on with ,mesh, ,print or ,print=shadow, ,asd, ,gaze, ,expression and ,activity: off",
                value.unwrap_or("")
            )
        };
        let mut parts = value.unwrap_or("").split(',');
        let mode = Mode::parse(parts.next()).map_err(|_| refused())?;
        let mut switch = Self {
            mode,
            mesh: false,
            print: None,
            asd: false,
            gaze: false,
            expression: false,
            activity: false,
        };
        for part in parts {
            match part {
                _ if mode == Mode::Off => return Err(refused()),
                "mesh" if !switch.mesh => switch.mesh = true,
                "print" if switch.print.is_none() => switch.print = Some(mode),
                "print=shadow" if switch.print.is_none() => switch.print = Some(Mode::Shadow),
                "asd" if !switch.asd => switch.asd = true,
                "gaze" if !switch.gaze => switch.gaze = true,
                "expression" if !switch.expression => switch.expression = true,
                "activity" if !switch.activity => switch.activity = true,
                _ => return Err(refused()),
            }
        }
        Ok(switch)
    }
}

/// Why the NPU gave no faces for a look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// pai-npu refused, with its code (`private`, `rate`, `busy`,
    /// `unavailable`, `bad_request`).
    Refused(String),
    /// The socket, or a late, cut or malformed answer, or one whose numbers
    /// are not sane (not numbers, a box off the picture, landmarks off the
    /// crop, a print of no length).
    Failed(String),
    /// Not asked: the op's [`Breaker`] is open, the CPU's alone for now.
    Open,
    /// Not sent: its caller withdrew it after the connection was made and
    /// before the first byte was written (a clear, Light-ASD's read). It says
    /// nothing of pai-npu, so it leaves its breaker as it was.
    Withdrawn,
}

impl Failure {
    /// The word the journal counts it under.
    pub fn word(&self) -> &str {
        match self {
            Self::Refused(code) => code,
            Self::Failed(_) => "failed",
            Self::Open => "breaker open",
            Self::Withdrawn => "withdrawn",
        }
    }

    /// Whether it counts toward its op's breaker: everything but pai-npu
    /// answering that it is busy, over its heat budget or private, which
    /// shows it alive.
    fn counts(&self) -> bool {
        match self {
            Self::Refused(code) => !matches!(code.as_str(), "rate" | "busy" | "private"),
            Self::Failed(_) => true,
            Self::Open | Self::Withdrawn => false,
        }
    }
}

/// Failures in a row that open an op's breaker: a hung pai-npu (one that
/// takes the ask and never answers) costs at most this many waits of
/// [`WAIT`] before the op is the CPU's alone.
pub const BREAK_AFTER: u32 = 3;
/// How long an open breaker keeps its op the CPU's alone before one ask
/// tries the NPU again.
pub const COOL_OFF: Duration = Duration::from_secs(30);

/// One op's circuit breaker (#8964): after [`BREAK_AFTER`] failures in a
/// row the op is the CPU's alone for [`COOL_OFF`], with no ask and no wait;
/// then one ask tries the NPU: an answer closes it, a failure opens it for
/// another [`COOL_OFF`]. The journal says when it opens and closes.
#[derive(Clone, Debug)]
pub struct Breaker {
    op: &'static str,
    pub cool_off: Duration,
    in_a_row: u32,
    /// When it opened, and until when the op is the CPU's alone.
    open_since: Option<Instant>,
    open_until: Option<Instant>,
    /// The one ask after a cool-off is under way.
    probing: bool,
    /// What is said of the op while it is open: the CPU's model alone; for
    /// the expression read (no CPU model) Blendshape V2's read alone; for
    /// the activity read (none either) no read at all.
    instead: &'static str,
    /// Whether a failed try after a cool-off is said only when its word
    /// changes (the expression read, which waits for the Store's model).
    quiet: bool,
    /// The word of the last failure said.
    said: Option<String>,
    pub opened: u64,
    pub closed: u64,
}

impl Breaker {
    pub fn new(op: &'static str) -> Self {
        Self {
            op,
            cool_off: COOL_OFF,
            in_a_row: 0,
            open_since: None,
            open_until: None,
            probing: false,
            instead: "the CPU's alone",
            quiet: false,
            said: None,
            opened: 0,
            closed: 0,
        }
    }

    /// For an op with no CPU model (the expression read, #1671, and the
    /// activity read, #10529): `instead` is said of it while it is open
    /// (`Blendshape V2's read alone`, `no activity read`); a model pai-npu
    /// doesn't have
    /// (`unavailable`) keeps it open for `cool_off` each time, any other
    /// failure for [`COOL_OFF`] as the others; and a failed try after it is
    /// said only when its word changes, so a lamp whose Store has no model
    /// yet says so once, not every cool-off.
    pub fn standing_in(mut self, instead: &'static str, cool_off: Duration) -> Self {
        self.instead = instead;
        self.cool_off = cool_off;
        self.quiet = true;
        self
    }

    /// Until when it is open, if it opened: no ask goes before then.
    pub fn open_until(&self) -> Option<Instant> {
        self.open_until
    }

    /// Whether it is open now: the op the CPU's alone.
    pub fn is_open(&self, now: Instant) -> bool {
        self.open_until.is_some_and(|until| now < until)
    }

    /// Whether an ask may go to the NPU now: not while open; after a
    /// cool-off, one.
    pub fn allows(&mut self, now: Instant) -> bool {
        match self.open_until {
            Some(until) if now < until => false,
            Some(_) => {
                self.probing = true;
                true
            }
            None => true,
        }
    }

    /// How an ask that went ended, at `now`; its journal line, if any.
    pub fn answered(&mut self, failure: Option<&Failure>, now: Instant) -> Option<String> {
        match failure {
            // Never sent: nothing learned of pai-npu, the breaker as it was.
            Some(Failure::Withdrawn) => None,
            Some(failure) if failure.counts() => {
                self.in_a_row += 1;
                if self.probing || (self.open_until.is_none() && self.in_a_row >= BREAK_AFTER) {
                    let again = self.probing;
                    self.probing = false;
                    // A standing-in op waits long only for a model pai-npu
                    // doesn't have; a late answer (behind two faces'
                    // Light-ASD runs) costs the usual cool-off.
                    let cool_off = if self.quiet && failure.word() != "unavailable" {
                        COOL_OFF
                    } else {
                        self.cool_off
                    };
                    self.open_until = Some(now + cool_off);
                    if !again {
                        self.open_since = Some(now);
                        self.opened += 1;
                    }
                    let word = failure.word().to_owned();
                    if self.quiet && again && self.said.as_deref() == Some(word.as_str()) {
                        return None;
                    }
                    self.said = Some(word);
                    return Some(format!(
                        "{ENVIRONMENT} {}: {} ({}): {} for {} s (breaker open)",
                        self.op,
                        if again {
                            "the NPU failed again".to_owned()
                        } else {
                            format!("{} failures in a row", self.in_a_row)
                        },
                        failure.word(),
                        self.instead,
                        cool_off.as_secs_f32()
                    ));
                }
                None
            }
            // An answer, or a refusal that shows pai-npu alive.
            _ => {
                self.in_a_row = 0;
                self.probing = false;
                self.open_until = None;
                self.said = None;
                self.open_since.take().map(|since| {
                    self.closed += 1;
                    format!(
                        "{ENVIRONMENT} {}: the NPU answered again after {:.1} s: back on the NPU (breaker closed)",
                        self.op,
                        now.saturating_duration_since(since).as_secs_f32()
                    )
                })
            }
        }
    }
}

/// `ask` through `breaker`: not asked while it is open; its lines to the
/// journal.
pub(crate) fn through<T>(
    breaker: &mut Breaker,
    ask: impl FnOnce() -> Result<T, Failure>,
) -> Result<T, Failure> {
    if !breaker.allows(Instant::now()) {
        return Err(Failure::Open);
    }
    let answer = ask();
    if let Some(said) = breaker.answered(answer.as_ref().err(), Instant::now()) {
        eprintln!("pai-eyes: {said}");
    }
    answer
}

/// The NPU's faces for one look, and how long the ask took.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub faces: Vec<Face>,
    pub took: Duration,
}

/// The picture's planes as the bytes the model takes. Each value is a
/// whole number from 0 to 255 (`Picture::from_rgb`), so the cast is exact.
pub fn frame_bytes(picture: &Picture) -> Vec<u8> {
    picture.planes.iter().map(|&value| value as u8).collect()
}

/// The ask's line for one picture.
pub fn ask_line() -> Value {
    json!({"op": "faces", "width": WIDTH, "height": HEIGHT, "layout": "bgr_planar", "bytes": 3 * WIDTH * HEIGHT})
}

/// The `faces` ask's field saying when the eyes' next look is due, in ms
/// from the ask. Legacy pai-npu versions may honor it.
pub const NEXT_MS: &str = "next_ms";

/// The `faces` ask's field saying the eyes take a share (`true`, with
/// [`NEXT_MS`]): they put their next look where the answer's
/// [`NEXT_AFTER_MS`] says (`pai_npu::faces::SHARES`).
pub const SHARES: &str = "shares";
/// pai-npu's `faces` answer's field giving a share while a line is heard:
/// the next look no sooner than this many ms after the answer, so that
/// Light-ASD's visual run fits before it (`pai_npu::faces::NEXT_AFTER_MS`).
pub const NEXT_AFTER_MS: &str = "next_after_ms";

/// [`ask_line`], saying the next look is due `next_ms` after it, if said,
/// and then that the eyes take a share.
pub fn ask_line_next(next_ms: Option<u64>) -> Value {
    let mut line = ask_line();
    if let Some(next_ms) = next_ms {
        line[NEXT_MS] = json!(next_ms);
        line[SHARES] = json!(true);
    }
    line
}

/// What pai-npu's `faces` answer said of looks first: whether it runs it,
/// and a share's next look, in ms after the answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub looks_first: bool,
    pub next_after_ms: Option<u64>,
}

/// pai-npu's `faces` answer's field saying it runs Light-ASD between the
/// looks on a legacy build. Absent on current builds.
pub const LOOKS_FIRST: &str = "looks_first";

/// With `,asd` in the switch (#9157): when the eyes' next look is due,
/// said to older pai-npu versions with each `faces` ask ([`NEXT_MS`])
/// so they can run Light-ASD encoders between the looks,
/// never across one; and kept while pai-npu's last `faces` answer says it
/// does ([`LOOKS_FIRST`]): the look loop then never looks before it
/// ([`may_look`]), so a quicker cadence decided after a look (a face that
/// moved, a second face, a full look or remember asked) begins from the look
/// after. With pai-npu's looks first off, the loop is as without `,asd`.
/// Shared by the look loop and the `faces` asker ([`faces_asker`]).
#[derive(Clone, Debug, Default)]
pub struct NextLook(Arc<Mutex<NextDue>>);

#[derive(Debug, Default)]
struct NextDue {
    /// The next look's due, from the last look.
    due: Option<Instant>,
    /// Whether pai-npu's last `faces` answer said looks first.
    kept: bool,
}

impl NextLook {
    /// A look begins at `looked_at`, the next due `every` on.
    pub fn looking(&self, looked_at: Instant, every: Duration) {
        self.0.lock().expect("next look").due = Some(looked_at + every);
    }

    /// pai-npu's `faces` answer said looks first, or did not.
    pub fn answered(&self, looks_first: bool) {
        self.0.lock().expect("next look").kept = looks_first;
    }

    /// A share: the next look no sooner than `at`.
    pub fn put_off(&self, at: Instant) {
        let mut next = self.0.lock().expect("next look");
        next.due = Some(next.due.map_or(at, |due| due.max(at)));
    }

    /// Whether a look may begin at `now`: pai-npu runs no looks first, or
    /// the due said is reached, or none was said.
    pub fn reached(&self, now: Instant) -> bool {
        let next = self.0.lock().expect("next look");
        !next.kept || next.due.is_none_or(|due| now >= due)
    }

    /// Whether pai-npu's last `faces` answer said looks first: the due is
    /// then kept ([`NextLook::reached`]).
    pub fn kept(&self) -> bool {
        self.0.lock().expect("next look").kept
    }

    /// The due in ms from `now`, for the ask's line; none before the first
    /// look.
    pub fn next_ms(&self, now: Instant) -> Option<u64> {
        self.0.lock().expect("next look").due.map(|due| {
            u64::try_from(due.saturating_duration_since(now).as_millis()).unwrap_or(u64::MAX)
        })
    }
}

/// Whether the look loop may begin a look at `now`: always without `,asd`,
/// and with it once [`NextLook::reached`].
pub fn may_look(next_look: Option<&NextLook>, now: Instant) -> bool {
    next_look.is_none_or(|next| next.reached(now))
}

/// How long past its due a look waits for Light-ASD's read at most
/// (`PAI_EYES_ASD_LOOK_WAITS`, development, #9157; [`look_hold`]).
pub const ASD_LOOK_WAIT: Duration = Duration::from_millis(400);

/// How long past its due a look waits for the activity read's run at most
/// (#10529; [`look_hold`]), as long as for Light-ASD's.
pub const ACTIVITY_LOOK_WAIT: Duration = Duration::from_millis(400);

/// How long the activity read's ask is expected to hold the NPU from its
/// start: B16's run at p95 on lamp-9e5f (447 ms, 16 Dec, `vpm_run`) and the
/// ask's own transfer. A due look is held for it only until then
/// ([`look_hold`]): an ask still in flight after it is waiting behind other
/// work on the NPU, and a look held longer would fall to the CPU all the
/// same.
pub const ACTIVITY_RUN_EXPECTED: Duration = Duration::from_millis(470);

/// When the activity read's ask began, while it is in flight: set by its
/// thread around each ask ([`ask_activity_marked`]), read by the look loop
/// ([`look_hold`]). Never set without the read.
#[derive(Clone, Debug, Default)]
pub struct ActivityRun(Arc<Mutex<Option<Instant>>>);

/// An ask in flight; dropped when its answer (or its failure) is in.
#[derive(Debug)]
pub struct ActivityRunning(Arc<Mutex<Option<Instant>>>);

impl ActivityRun {
    /// An ask begins now: in flight until the returned guard is dropped.
    pub fn begin(&self) -> ActivityRunning {
        *self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Instant::now());
        ActivityRunning(self.0.clone())
    }

    /// How long the ask in flight has been, at `now`; none when none is.
    pub fn in_flight_for(&self, now: Instant) -> Option<Duration> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .map(|began| now.saturating_duration_since(began))
    }
}

impl Drop for ActivityRunning {
    fn drop(&mut self) {
        *self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

/// [`ask_activity`], `run` saying the ask is in flight from just before it
/// connects until it ends, however it ends (the activity read's thread).
pub fn ask_activity_marked(
    run: &ActivityRun,
    socket: &Path,
    picture: &[u8],
    wait: Duration,
) -> Result<Vec<f32>, Failure> {
    let _in_flight = run.begin();
    ask_activity(socket, picture, wait)
}

/// What holds a due look, if anything ([`look_hold`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The look begins now.
    None,
    /// Light-ASD's read is asking pai-npu (`PAI_EYES_ASD_LOOK_WAITS`).
    Asd,
    /// The activity read's run holds the NPU (#10529).
    Activity,
}

/// What the look loop knows of the NPU when a look is due.
#[derive(Clone, Copy, Debug, Default)]
pub struct LookGate {
    /// How long past its due the look is.
    pub past_due: Duration,
    /// Whether `PAI_EYES_ASD_LOOK_WAITS` holds a look now
    /// ([`asd_look_waits`]).
    pub asd_waits: bool,
    /// Whether Light-ASD's read is asking pai-npu now.
    pub asd_asking: bool,
    /// How long the activity read's ask has been in flight, if it is
    /// ([`ActivityRun::in_flight_for`]).
    pub activity_for: Option<Duration>,
    /// Whether the looks go to the NPU now: `on`, not `shadow` (whose looks
    /// are the CPU's), and the faces breaker closed.
    pub looks_on_npu: bool,
}

/// Whether a due look waits, and for what (frames keep being read):
/// - for Light-ASD's read while it asks, up to [`ASD_LOOK_WAIT`] past due,
///   with `PAI_EYES_ASD_LOOK_WAITS` (as before);
/// - for the activity read's run (#10529): only while the looks go to the
///   NPU, Light-ASD is not asking (the activity run would then be queued
///   behind its read or ahead of it, and the NPU busy past the hold), and
///   the run is expected to end within the wait left: the ask in flight
///   under [`ACTIVITY_RUN_EXPECTED`], and what is left of that no more than
///   what is left of [`ACTIVITY_LOOK_WAIT`] past due. An ask begun too
///   close to the look's due (under about 70 ms before it) is not waited
///   for, as the look would wait the whole 400 ms and still find the run
///   going. So a look waits about 230 ms once a read (B16's run begun just
///   after the look before) instead of being answered `busy` and made on
///   the CPU, and is held only for a run expected to end within the wait.
pub fn look_hold(gate: LookGate) -> Hold {
    if gate.asd_waits && gate.asd_asking && gate.past_due < ASD_LOOK_WAIT {
        Hold::Asd
    } else if gate.looks_on_npu
        && !gate.asd_asking
        && gate.past_due < ACTIVITY_LOOK_WAIT
        && gate.activity_for.is_some_and(|in_flight| {
            in_flight < ACTIVITY_RUN_EXPECTED
                && ACTIVITY_RUN_EXPECTED - in_flight <= ACTIVITY_LOOK_WAIT - gate.past_due
        })
    {
        Hold::Activity
    } else {
        Hold::None
    }
}

/// The looks held for the activity read's run, for the minute line: how
/// many, and the longest the hold kept one past due.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldLooks {
    pub looks: u32,
    pub longest: Duration,
    /// The look now due was held: how far past due at its last held turn
    /// (counted once, when it begins).
    holding: Option<Duration>,
}

impl HeldLooks {
    /// A turn of the look loop held the due look, `past_due` past due, for
    /// the activity run.
    pub fn held(&mut self, past_due: Duration) {
        self.holding = Some(self.holding.map_or(past_due, |was| was.max(past_due)));
    }

    /// The due look begins: counted if it was held, with how long the hold
    /// itself kept it (to the loop's turn), not any wait after it (pai-npu's
    /// legacy `may_look`).
    pub fn began(&mut self) {
        if let Some(past_due) = self.holding.take() {
            self.looks += 1;
            self.longest = self.longest.max(past_due);
        }
    }

    /// The camera closed: a look held before it is not the next open's
    /// first look, and is not counted.
    pub fn forget(&mut self) {
        self.holding = None;
    }

    /// The minute's counts, and a new minute (a look held now stays held).
    pub fn take(&mut self) -> (u32, Duration) {
        let said = (self.looks, self.longest);
        (self.looks, self.longest) = (0, Duration::ZERO);
        said
    }
}

/// Whether `PAI_EYES_ASD_LOOK_WAITS` (`asked`) holds a due look for
/// Light-ASD's read now: never while pai-npu runs looks first
/// ([`NextLook::kept`]), which holds Light-ASD for the look, so the two would
/// wait on each other; as asked otherwise, so with pai-npu's looks first
/// off it is exactly as before.
pub fn asd_look_waits(asked: bool, next_look: Option<&NextLook>) -> bool {
    asked && !next_look.is_some_and(NextLook::kept)
}

/// Bound the advertised interval by the tracking cadence so a person
/// arriving during a slower look is followed promptly.
pub fn next_due_in(every: Duration, look_every: Duration) -> Duration {
    every.min(look_every)
}

/// The `faces` asker on `socket`: with `next_look`, each ask says the next
/// look's due and each answer whether pai-npu keeps it.
pub fn faces_asker(
    socket: PathBuf,
    next_look: Option<NextLook>,
    paced: Option<Arc<Paced>>,
    wait: Duration,
) -> Asker {
    Box::new(move |picture| {
        // Taken at each ask, a second one after a wait included.
        let next_ms = || {
            next_look
                .as_ref()
                .and_then(|next| next.next_ms(Instant::now()))
        };
        let (answer, said) = ask_said_paced(&socket, picture, wait, &next_ms, paced.as_deref())?;
        if let Some(next) = next_look.as_ref() {
            next.answered(said.looks_first);
            if let Some(after) = said.next_after_ms.filter(|_| said.looks_first) {
                next.put_off(Instant::now() + Duration::from_millis(after.min(MOST_PUT_OFF_MS)));
            }
        }
        Ok(answer)
    })
}

/// A look's `faces` and `mesh` askers on `socket` in `mode`, each ask's wait
/// `wait`, and the counts of the `faces` asks' waits for pai-npu's pace, for
/// the [`Npu`]: only `on` waits the pace out ([`PACE_WAIT_MOST`]); `shadow`
/// asks once, the CPU's kept, as before. The mesh is never waited for: the
/// look is pai-npu's only `mesh` asker (the Blendshape V2 read meshes its
/// crops on the CPU), and its own pace (one each 50 ms at ok, 125 warm)
/// never meets the looks' 250 ms; hot (500 ms), a mesh waited for would move
/// no grid and come later each time. A mesh `rate` is the CPU's, as before.
pub fn look_askers(
    mode: Mode,
    socket: &Path,
    next_look: Option<NextLook>,
    wait: Duration,
) -> (Asker, MeshAsker, Arc<Paced>) {
    let paced = Arc::<Paced>::default();
    let faces = faces_asker(
        socket.to_path_buf(),
        next_look,
        (mode == Mode::On).then(|| paced.clone()),
        wait,
    );
    let mesh: MeshAsker = Box::new({
        let socket = socket.to_path_buf();
        move |crop| ask_mesh(&socket, crop, wait)
    });
    (faces, mesh, paced)
}

/// The look grid after a look (`main.rs`, at the end of each): moved by the
/// time its `faces` ask waited for pai-npu's pace, from the refused ask's
/// start to the answered one's ([`Paced::take_last`], `pace::look_moved`);
/// as it was without the NPU or a wait.
pub fn after_look(npu: Option<&Npu>, looked_at: Instant) -> Instant {
    npu.map_or(looked_at, |npu| {
        crate::pace::look_moved(looked_at, npu.paced.take_last())
    })
}

/// One tensor's numbers from its raw little-endian bytes, through its
/// quantisation (`q / 2^dfp`, `(q - zero) * scale`, or as they are).
pub(crate) fn dequantise(described: &Value, raw: &[u8]) -> Result<Vec<f32>, String> {
    let (size, read): (usize, fn(&[u8]) -> f32) = match described["format"].as_str() {
        Some("i16") => (2, |b| f32::from(i16::from_le_bytes([b[0], b[1]]))),
        Some("u8") => (1, |b| f32::from(b[0])),
        Some("i8") => (1, |b| f32::from(b[0] as i8)),
        Some("f32") => (4, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        other => return Err(format!("a tensor of format {other:?}")),
    };
    let quant = &described["quant"];
    let (scale, zero) = if quant.is_null() {
        (1.0, 0.0)
    } else if let Some(pos) = quant["dfp"].as_i64() {
        (2f32.powi(-(pos as i32)), 0.0)
    } else if let (Some(scale), Some(zero)) = (
        quant["affine"]["scale"].as_f64(),
        quant["affine"]["zero"].as_i64(),
    ) {
        (scale as f32, zero as f32)
    } else {
        return Err(format!("a quantisation of {quant}"));
    };
    let values: Vec<f32> = raw
        .chunks_exact(size)
        .map(|bytes| (read(bytes) - zero) * scale)
        .collect();
    if values.iter().any(|value| !value.is_finite()) {
        return Err("a tensor value that is not a number".to_owned());
    }
    Ok(values)
}

/// Whether a face the NPU found is one a picture can hold: numbers
/// throughout, a score from 0 to 1, a box of some size that overlaps the
/// picture and is no larger than twice it, its marks near it.
pub fn sane_face(face: &Face) -> Result<(), String> {
    let (width, height) = (WIDTH as f32, HEIGHT as f32);
    let numbers = [face.score, face.x, face.y, face.width, face.height]
        .into_iter()
        .chain(face.marks.iter().flat_map(|(x, y)| [*x, *y]));
    if numbers.clone().any(|value| !value.is_finite()) {
        return Err("a face with a value that is not a number".to_owned());
    }
    if !(0.0..=1.0).contains(&face.score) {
        return Err(format!("a face scored {}", face.score));
    }
    if face.width <= 0.0
        || face.height <= 0.0
        || face.width > 2.0 * width
        || face.height > 2.0 * height
        || face.x >= width
        || face.y >= height
        || face.x + face.width <= 0.0
        || face.y + face.height <= 0.0
    {
        return Err(format!(
            "a box off the picture ({}, {}, {} by {})",
            face.x, face.y, face.width, face.height
        ));
    }
    if face
        .marks
        .iter()
        .any(|(x, y)| *x < -width || *x > 2.0 * width || *y < -height || *y > 2.0 * height)
    {
        return Err("a face's marks off the picture".to_owned());
    }
    Ok(())
}

/// The twelve tensors the answer describes, read from `bytes` and put in
/// the ONNX model's order of numbers: each cell's channels together
/// (`(cell, c)`), as [`faces::decode`] takes them.
pub fn outputs_of(tensors: &[Value], bytes: &[u8]) -> Result<Vec<Vec<f32>>, String> {
    if tensors.len() != CHANNELS.len() {
        return Err(format!("{} tensors, not 12", tensors.len()));
    }
    let mut outputs = Vec::with_capacity(CHANNELS.len());
    let mut at = 0usize;
    for (index, described) in tensors.iter().enumerate() {
        let stride = STRIDES[index % 3];
        let (channels, rows, columns) = (CHANNELS[index], HEIGHT / stride, WIDTH / stride);
        let want = json!([1, channels, rows, columns]);
        if described["dims"] != want {
            return Err(format!(
                "output {index} is {}, not {want}",
                described["dims"]
            ));
        }
        let cells = rows * columns;
        let size = match described["format"].as_str() {
            Some("i16") => 2,
            Some("u8" | "i8") => 1,
            Some("f32") => 4,
            other => return Err(format!("output {index} of format {other:?}")),
        };
        let length = channels * cells * size;
        let raw = bytes
            .get(at..at + length)
            .ok_or("the answer's bytes are short")?;
        at += length;
        let planes = dequantise(described, raw)?;
        let mut cell_major = vec![0.0f32; planes.len()];
        for channel in 0..channels {
            for cell in 0..cells {
                cell_major[cell * channels + channel] = planes[channel * cells + cell];
            }
        }
        outputs.push(cell_major);
    }
    if at != bytes.len() {
        return Err("the answer has bytes past its tensors".to_owned());
    }
    Ok(outputs)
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
        // macOS refuses the timeout (EINVAL) once the other end has sent its
        // last byte and closed; what it sent is still there to read, and a
        // closed socket never blocks, so read it anyway.
        let _ = self.stream.set_read_timeout(Some(left));
        let mut stream = self.stream;
        stream.read(buf)
    }
}

/// Connects to `socket` without waiting: a listener whose queue is full (a
/// pai-npu stopped mid-run, the asks it never took waiting in its queue)
/// is a failure at once, never a look blocked in `connect`; no socket, or
/// nobody at it, is one at once too.
pub fn connect_now(socket: &Path) -> std::io::Result<UnixStream> {
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketType};
    let address = SocketAddrUnix::new(socket)?;
    let fd = rustix::net::socket(AddressFamily::UNIX, SocketType::STREAM, None)?;
    rustix::io::fcntl_setfd(&fd, rustix::io::FdFlags::CLOEXEC)?;
    rustix::io::ioctl_fionbio(&fd, true)?;
    rustix::net::connect(&fd, &address)?;
    rustix::io::ioctl_fionbio(&fd, false)?;
    Ok(UnixStream::from(fd))
}

/// One ask on the socket at `socket`: `line`, then `bytes`; the answer's
/// line and the bytes after it, all within `wait`.
pub(crate) fn exchange(
    socket: &Path,
    line: &Value,
    bytes: &[u8],
    wait: Duration,
) -> Result<(Value, Vec<u8>), Failure> {
    exchange_gated(socket, line, bytes, wait, &|| true)
}

/// [`exchange`], `go_on` asked last, after the connection is made and the
/// ask's bytes are built, just before the first byte is written: `false`
/// sends nothing ([`Failure::Withdrawn`]).
fn exchange_gated(
    socket: &Path,
    line: &Value,
    bytes: &[u8],
    wait: Duration,
    go_on: &dyn Fn() -> bool,
) -> Result<(Value, Vec<u8>), Failure> {
    exchange_retry(socket, line, bytes, wait, go_on).map_err(|(failure, _)| failure)
}

/// A paced exchange's end ([`exchange_paced`]): the answer, its bytes, when
/// the answered ask began and what it waited; or the failure and what it
/// waited.
type PacedExchange = Result<(Value, Vec<u8>, Instant, Option<Waited>), (Failure, Option<Waited>)>;

/// [`exchange`] for a look's `faces` ([`PACE_WAIT_MOST`]): a refusal as
/// `rate` whose `retry_ms` and [`PACE_MARGIN`] come to at most
/// [`PACE_WAIT_MOST`], with [`PACE_LEAST_ASK`] of `wait` left after it, is
/// waited out and asked once more, its line made again by `line`; if the
/// sleep itself ran so long that less than [`PACE_LEAST_ASK`] is left, the
/// refusal stands (the CPU's), never an ask likely to time out and count
/// toward the breaker. Anything else is the failure, the CPU's as before.
/// The answer, its bytes, when the ask that was answered began, and what it
/// waited; a failure with what it waited. The caller counts it
/// ([`Paced::ended`]) once the answer is read.
fn exchange_paced(
    socket: &Path,
    line: &dyn Fn() -> Value,
    bytes: &[u8],
    wait: Duration,
) -> PacedExchange {
    let began = Instant::now();
    match exchange_retry(socket, &line(), bytes, wait, &|| true) {
        Err((Failure::Refused(code), Some(retry))) if code == "rate" => {
            let Some(pause) = pace_wait(retry, began.elapsed(), wait) else {
                return Err((Failure::Refused(code), None));
            };
            let slept = Instant::now();
            std::thread::sleep(pause);
            let slept = slept.elapsed();
            let asked = Instant::now();
            let waited = Waited {
                slept,
                moved: asked.duration_since(began),
            };
            let Some(left) = pace_left(began.elapsed(), wait) else {
                return Err((Failure::Refused(code), Some(waited)));
            };
            exchange_retry(socket, &line(), bytes, left, &|| true)
                .map(|(answer, bytes)| (answer, bytes, asked, Some(waited)))
                .map_err(|(failure, _)| (failure, Some(waited)))
        }
        other => other
            .map(|(answer, bytes)| (answer, bytes, began, None))
            .map_err(|(failure, _)| (failure, None)),
    }
}

/// The wait before a look's ask refused as `rate` with `retry` is made
/// again ([`exchange_paced`]): `retry` and [`PACE_MARGIN`], when that is at
/// most [`PACE_WAIT_MOST`] and leaves [`PACE_LEAST_ASK`] of the ask's `wait`
/// after the `spent` part; else none, the CPU's.
pub fn pace_wait(retry: Duration, spent: Duration, wait: Duration) -> Option<Duration> {
    let pause = retry + PACE_MARGIN;
    (pause <= PACE_WAIT_MOST && spent + pause + PACE_LEAST_ASK <= wait).then_some(pause)
}

/// What is left of the ask's `wait` for the ask after a wait for the pace,
/// `spent` of it gone ([`exchange_paced`]): none when under
/// [`PACE_LEAST_ASK`], a sleep that ran long, so the refusal stands (the
/// CPU's) instead of an ask likely to time out and count toward the
/// breaker.
pub fn pace_left(spent: Duration, wait: Duration) -> Option<Duration> {
    Some(wait.saturating_sub(spent)).filter(|left| *left >= PACE_LEAST_ASK)
}

/// A paced ask's whole end: `read` turns its answer into the op's, and
/// `paced` counts it once that is done ([`Paced::ended`]).
fn paced_ask<T>(
    paced: &Paced,
    asked: PacedExchange,
    read: impl FnOnce(&Value, &[u8], Instant) -> Result<T, Failure>,
) -> Result<T, Failure> {
    match asked {
        Ok((answer, bytes, began, waited)) => {
            let read = read(&answer, &bytes, began);
            paced.ended(read.is_ok(), waited);
            read
        }
        Err((failure, waited)) => {
            paced.ended(false, waited);
            Err(failure)
        }
    }
}

/// How long pai-npu asked its asker to wait before the next, on a refusal
/// (`retry_ms`), when it said.
fn retry_of(answer: &Value) -> Option<Duration> {
    answer["retry_ms"].as_u64().map(Duration::from_millis)
}

/// [`exchange_gated`], a refusal with pai-npu's `retry_ms` beside it.
fn exchange_retry(
    socket: &Path,
    line: &Value,
    bytes: &[u8],
    wait: Duration,
    go_on: &dyn Fn() -> bool,
) -> Result<(Value, Vec<u8>), (Failure, Option<Duration>)> {
    let began = Instant::now();
    let failed = |why: String| (Failure::Failed(why), None);
    let stream =
        connect_now(socket).map_err(|error| failed(format!("{}: {error}", socket.display())))?;
    let until = began + wait;
    stream
        .set_write_timeout(Some(wait))
        .map_err(|error| failed(error.to_string()))?;
    if !go_on() {
        return Err((Failure::Withdrawn, None));
    }
    let mut writer = &stream;
    let wrote = writeln!(writer, "{line}").and_then(|()| writer.write_all(bytes));
    let mut reader = BufReader::new(Within {
        stream: &stream,
        until,
    });
    let mut answer = String::new();
    if let Err(error) = wrote {
        // pai-npu answers a refusal it can give from the line alone (three
        // of Light-ASD's asks already waiting, `busy`; an op not served)
        // before it reads the bytes, then closes: the rest of the write
        // fails (EPIPE), and its answer waits to be read. A refusal read
        // within the wait is that answer, counted as its code; anything else
        // is the write's failure.
        let refused = (&mut reader)
            .take(MOST_LINE_BYTES)
            .read_line(&mut answer)
            .ok()
            .filter(|_| answer.ends_with('\n'))
            .and_then(|_| serde_json::from_str::<Value>(answer.trim_end()).ok())
            .filter(|answer| answer["ok"] != true);
        return Err(match refused {
            Some(answer) => (
                Failure::Refused(answer["code"].as_str().unwrap_or("refused").to_owned()),
                retry_of(&answer),
            ),
            None => failed(format!("ask: {error}")),
        });
    }
    (&mut reader)
        .take(MOST_LINE_BYTES)
        .read_line(&mut answer)
        .map_err(|error| failed(format!("answer: {error}")))?;
    if !answer.ends_with('\n') {
        return Err(failed("no whole answer line".to_owned()));
    }
    let answer: Value = serde_json::from_str(answer.trim_end())
        .map_err(|_| failed("an answer not JSON".to_owned()))?;
    if answer["ok"] != true {
        return Err((
            Failure::Refused(answer["code"].as_str().unwrap_or("refused").to_owned()),
            retry_of(&answer),
        ));
    }
    let length = answer["bytes"]
        .as_u64()
        .filter(|length| *length <= MOST_ANSWER_BYTES)
        .ok_or_else(|| failed("an answer of no size, or too large".to_owned()))?;
    let mut tensors = vec![0u8; length as usize];
    reader
        .read_exact(&mut tensors)
        .map_err(|error| failed(format!("tensors: {error}")))?;
    Ok((answer, tensors))
}

/// One body point in the input's pixels: x, y and its score.
pub type Point = (f32, f32, f32);

/// One body run's answer: the person's score and 17 points, none when the
/// model found no person, and the model's id.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub person: Option<(f32, Vec<Point>)>,
    pub model: String,
}

/// The body's input side (pai-npu's `faces::POSE_SIDE`): MoveNet's 192.
pub const POSE_SIDE: usize = 192;

/// Asks the socket at `socket` for the body in one input (192 by 192, red,
/// green and blue interleaved: `crate::bodies::input`), within `wait`:
/// pai-npu's `pose` op, its service's MoveNet. A failure carries how long
/// pai-npu asked to wait before the next (`retry_ms`), when it said.
pub fn ask_pose(
    socket: &Path,
    rgb: &[u8],
    wait: Duration,
) -> Result<Pose, (Failure, Option<Duration>)> {
    let failed = |why: &str| (Failure::Failed(why.to_owned()), None);
    if rgb.len() != 3 * POSE_SIDE * POSE_SIDE {
        return Err(failed("an input of the wrong size"));
    }
    let line = serde_json::json!({"op": "pose", "width": POSE_SIDE, "height": POSE_SIDE,
        "layout": "rgb_interleaved", "bytes": rgb.len()});
    let (answer, _) = exchange_retry(socket, &line, rgb, wait, &|| true)?;
    let model = answer["model"]
        .as_str()
        .ok_or_else(|| failed("no model named"))?
        .to_owned();
    let person = match &answer["pose"] {
        Value::Null => None,
        pose => {
            let side = POSE_SIDE as f64;
            let points = pose["keypoints"]
                .as_array()
                .ok_or_else(|| failed("no keypoints"))?
                .iter()
                .map(|k| {
                    let (x, y, score) = (k["x"].as_f64()?, k["y"].as_f64()?, k["score"].as_f64()?);
                    ((0.0..=side).contains(&x) && (0.0..=side).contains(&y) && score.is_finite())
                        .then_some((x as f32, y as f32, score as f32))
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| failed("a keypoint off the input"))?;
            let score = pose["score"].as_f64().ok_or_else(|| failed("no score"))? as f32;
            Some((score, points))
        }
    };
    Ok(Pose { person, model })
}

/// Asks the socket at `socket` for one picture's faces, within `wait`.
pub fn ask(socket: &Path, picture: &Picture, wait: Duration) -> Result<Answer, Failure> {
    ask_next(socket, picture, wait, None)
}

/// [`ask`], saying the next look is due `next_ms` after it, if said
/// ([`NextLook`]).
pub fn ask_next(
    socket: &Path,
    picture: &Picture,
    wait: Duration,
    next_ms: Option<u64>,
) -> Result<Answer, Failure> {
    ask_said(socket, picture, wait, next_ms).map(|(answer, _)| answer)
}

/// The longest a share puts the next look off: pai-npu's own most
/// (`LooksFirst::longest_share`: its tail of 150 ms, a run of at most 450 ms
/// and its margin of 40 ms, 640 ms) and a little more; a test in pai-npu
/// fails if the two drift apart.
pub const MOST_PUT_OFF_MS: u64 = 650;

/// [`ask_next`], and what the answer said of looks first ([`Said`]).
pub fn ask_said(
    socket: &Path,
    picture: &Picture,
    wait: Duration,
    next_ms: Option<u64>,
) -> Result<(Answer, Said), Failure> {
    ask_said_paced(socket, picture, wait, &|| next_ms, None)
}

/// [`ask_said`], `next_ms` taken at each ask; with `paced`, a `rate`
/// refusal waited out within `wait` ([`PACE_WAIT_MOST`]). The answer's
/// `took` holds the frame's making, as it always has, and the answered
/// ask's own time, not the wait or the refused ask before it.
pub fn ask_said_paced(
    socket: &Path,
    picture: &Picture,
    wait: Duration,
    next_ms: &dyn Fn() -> Option<u64>,
    paced: Option<&Paced>,
) -> Result<(Answer, Said), Failure> {
    let line = || ask_line_next(next_ms());
    let framing = Instant::now();
    let frame = frame_bytes(picture);
    let framed = framing.elapsed();
    match paced {
        Some(paced) => paced_ask(
            paced,
            exchange_paced(socket, &line, &frame, wait),
            |answer, bytes, asked| {
                faces_answer(answer, bytes, asked.checked_sub(framed).unwrap_or(asked))
            },
        ),
        None => {
            let (answer, bytes) = exchange(socket, &line(), &frame, wait)?;
            faces_answer(&answer, &bytes, framing)
        }
    }
}

/// A `faces` answer's faces, each sane, and what it said of looks first;
/// its `took` counts from `began`.
fn faces_answer(answer: &Value, bytes: &[u8], began: Instant) -> Result<(Answer, Said), Failure> {
    let failed = |why: String| Failure::Failed(why);
    let tensors = answer["tensors"]
        .as_array()
        .ok_or_else(|| failed("an answer without tensors".to_owned()))?;
    let outputs = outputs_of(tensors, bytes).map_err(failed)?;
    let faces = faces::decode(&outputs, LEAST_SCORE).map_err(|why| failed(why.to_owned()))?;
    for face in &faces {
        sane_face(face).map_err(failed)?;
    }
    Ok((
        Answer {
            faces,
            took: began.elapsed(),
        },
        Said {
            looks_first: answer[LOOKS_FIRST] == true,
            next_after_ms: answer[NEXT_AFTER_MS].as_u64(),
        },
    ))
}

/// The ask's line for one mesh crop.
pub fn mesh_ask_line() -> Value {
    json!({"op": "mesh", "width": MESH_SIDE, "height": MESH_SIDE, "layout": "rgb_interleaved", "bytes": 3 * MESH_SIDE * MESH_SIDE})
}

/// A mesh crop (`mesh::crop`: 256 square, red, green, blue interleaved,
/// each value 0 to 1) as the bytes the NPU's mesh takes: each value times
/// 255, rounded.
pub fn crop_bytes(crop: &[f32]) -> Vec<u8> {
    crop.iter()
        .map(|&value| (value * 255.0).round().clamp(0.0, 255.0) as u8)
        .collect()
}

/// The NPU's landmarks for one crop, and how long the ask took.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshAnswer {
    pub landmarks: Vec<f32>,
    pub took: Duration,
}

/// The landmarks tensor an answer describes: `[1, 1434, 1, 1]`, the same
/// 1434 numbers in the same order as the CPU's mesh gives them.
pub fn landmarks_of(tensors: &[Value], bytes: &[u8]) -> Result<Vec<f32>, String> {
    let [described] = tensors else {
        return Err(format!("{} tensors, not 1", tensors.len()));
    };
    if described["dims"] != json!([1, MESH_NUMBERS, 1, 1]) {
        return Err(format!(
            "landmarks of {}, not [1, 1434, 1, 1]",
            described["dims"]
        ));
    }
    let numbers = dequantise(described, bytes)?;
    if numbers.len() != MESH_NUMBERS {
        return Err(format!(
            "{} landmark numbers, not {MESH_NUMBERS}",
            numbers.len()
        ));
    }
    // Each point's x and y on or near the 256 crop (a face turned or at its
    // edge reaches past it a little, never a crop away).
    let side = MESH_SIDE as f32;
    if numbers
        .chunks_exact(3)
        .any(|point| point[..2].iter().any(|v| *v < -side || *v > 2.0 * side))
    {
        return Err("landmarks off the crop".to_owned());
    }
    Ok(numbers)
}

/// Asks the socket at `socket` for one crop's landmarks, within `wait`.
pub fn ask_mesh(socket: &Path, crop: &[f32], wait: Duration) -> Result<MeshAnswer, Failure> {
    ask_mesh_as(socket, &mesh_ask_line(), crop, wait)
}

/// The ask's line for the gaze's mesh crop (`gaze_mesh`, pai-npu's
/// `faces::gaze_mesh_ask_line`): the mouth's line under the gaze's own op.
pub fn gaze_mesh_ask_line() -> Value {
    let mut line = mesh_ask_line();
    line["op"] = json!("gaze_mesh");
    line
}

/// [`ask_mesh`] for the gaze's crop, on pai-npu's `gaze_mesh`: the same
/// model with its own budget, so the gaze never spends the mouth's.
pub fn ask_gaze_mesh(socket: &Path, crop: &[f32], wait: Duration) -> Result<MeshAnswer, Failure> {
    ask_mesh_as(socket, &gaze_mesh_ask_line(), crop, wait)
}

/// [`ask_gaze_mesh`] for a crop already its bytes (`npu::crop_bytes` of
/// `mesh::crop_full`, made on the gaze's thread).
pub fn ask_gaze_mesh_bytes(
    socket: &Path,
    crop: &[u8],
    wait: Duration,
) -> Result<MeshAnswer, Failure> {
    ask_mesh_bytes_as(socket, &gaze_mesh_ask_line(), crop, wait, Instant::now())
}

fn ask_mesh_as(
    socket: &Path,
    line: &Value,
    crop: &[f32],
    wait: Duration,
) -> Result<MeshAnswer, Failure> {
    let began = Instant::now();
    if crop.len() != 3 * MESH_SIDE * MESH_SIDE {
        return Err(Failure::Failed(format!("a crop of {} numbers", crop.len())));
    }
    ask_mesh_bytes_as(socket, line, &crop_bytes(crop), wait, began)
}

/// The ask of a crop as its bytes; its answer's `took` counts from `began`.
fn ask_mesh_bytes_as(
    socket: &Path,
    line: &Value,
    crop: &[u8],
    wait: Duration,
    began: Instant,
) -> Result<MeshAnswer, Failure> {
    if crop.len() != 3 * MESH_SIDE * MESH_SIDE {
        return Err(Failure::Failed(format!("a crop of {} bytes", crop.len())));
    }
    let (answer, bytes) = exchange(socket, line, crop, wait)?;
    mesh_answer(&answer, &bytes, began)
}

/// A mesh answer's landmarks; its `took` counts from `began`.
fn mesh_answer(answer: &Value, bytes: &[u8], began: Instant) -> Result<MeshAnswer, Failure> {
    let tensors = answer["tensors"]
        .as_array()
        .ok_or_else(|| Failure::Failed("an answer without tensors".to_owned()))?;
    let landmarks = landmarks_of(tensors, bytes).map_err(Failure::Failed)?;
    Ok(MeshAnswer {
        landmarks,
        took: began.elapsed(),
    })
}

/// The ask's line for one gaze patch (`gaze::patch`: 224 square, red,
/// green, blue interleaved bytes).
pub fn gaze_ask_line() -> Value {
    json!({"op": "gaze", "width": crate::gaze::PATCH_SIDE, "height": crate::gaze::PATCH_SIDE, "layout": "rgb_interleaved", "bytes": crate::gaze::PATCH_BYTES})
}

/// The gaze model's answer for one patch: its pitch and yaw in radians in
/// the patch's own camera, and how long the ask took.
#[derive(Clone, Debug, PartialEq)]
pub struct GazeAnswer {
    pub angles: [f32; 2],
    pub took: Duration,
}

/// The two numbers an answer carries: `{"shape":[1,2],"bytes":8}` and two
/// little-endian f32, each a number within a half turn.
pub fn gaze_of(answer: &Value, bytes: &[u8]) -> Result<[f32; 2], String> {
    if answer["shape"] != json!([1, 2]) || bytes.len() != 8 {
        return Err(format!(
            "a gaze of {} in {} bytes, not [1, 2] in 8",
            answer["shape"],
            bytes.len()
        ));
    }
    let number =
        |at: usize| f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let angles = [number(0), number(4)];
    if angles
        .iter()
        .any(|angle| !angle.is_finite() || angle.abs() > std::f32::consts::PI)
    {
        return Err(format!("a gaze of {angles:?} radians"));
    }
    Ok(angles)
}

/// Asks the socket at `socket` for one patch's gaze, within `wait`.
pub fn ask_gaze(socket: &Path, patch: &[u8], wait: Duration) -> Result<GazeAnswer, Failure> {
    let began = Instant::now();
    if patch.len() != crate::gaze::PATCH_BYTES {
        return Err(Failure::Failed(format!("a patch of {} bytes", patch.len())));
    }
    let (answer, bytes) = exchange(socket, &gaze_ask_line(), patch, wait)?;
    let angles = gaze_of(&answer, &bytes).map_err(Failure::Failed)?;
    Ok(GazeAnswer {
        angles,
        took: began.elapsed(),
    })
}

/// The ask's line for one face of the expression read (#1671).
pub fn expression_ask_line() -> Value {
    json!({"op": "expression", "width": crate::expression::SIDE, "height": crate::expression::SIDE, "layout": "rgb_interleaved", "bytes": crate::expression::BYTES})
}

/// The eight scores tensor an answer describes: `[1, 8]`.
pub fn expression_scores_of(tensors: &[Value], bytes: &[u8]) -> Result<Vec<f32>, String> {
    let [described] = tensors else {
        return Err(format!("{} tensors, not 1", tensors.len()));
    };
    if described["dims"] != json!([1, 8]) {
        return Err(format!("scores of {}, not [1, 8]", described["dims"]));
    }
    let scores = dequantise(described, bytes)?;
    if scores.len() != 8 || scores.iter().any(|score| !score.is_finite()) {
        return Err("not eight scores".to_owned());
    }
    Ok(scores)
}

/// How long the seems thread waits for pai-npu's expression answer: off
/// the look, so longer than a look's [`WAIT`], and time to wait behind one
/// Light-ASD encoder run (`asd_visual`: 354 ms at p50 and 397 ms at most,
/// npu.md) and, once the activity read is on (#10814), one of its runs
/// (B16's 435 ms at p50, 447 ms at p95 on lamp-9e5f), before its own run:
/// about 850 ms at the worst.
pub const EXPRESSION_WAIT: Duration = Duration::from_millis(900);
/// How long the expression read's breaker stays open: pai-npu answers
/// `unavailable` until the Store has the model, which comes once, so a
/// try each 5 minutes is enough.
pub const EXPRESSION_COOL_OFF: Duration = Duration::from_secs(300);

/// Asks the socket at `socket` for one face's eight expression scores
/// (`face`: [`crate::expression::Cut::bytes`]), within `wait`.
pub fn ask_expression(socket: &Path, face: &[u8], wait: Duration) -> Result<Vec<f32>, Failure> {
    if face.len() != crate::expression::BYTES {
        return Err(Failure::Failed(format!("a face of {} bytes", face.len())));
    }
    let (answer, bytes) = exchange(socket, &expression_ask_line(), face, wait)?;
    let tensors = answer["tensors"]
        .as_array()
        .ok_or_else(|| Failure::Failed("an answer without tensors".to_owned()))?;
    expression_scores_of(tensors, &bytes).map_err(Failure::Failed)
}

/// The ask's line for one picture of the activity read (#10529).
pub fn activity_ask_line() -> Value {
    json!({"op": "activity", "width": crate::doing_now::SIDE, "height": crate::doing_now::SIDE, "layout": "rgb_interleaved", "bytes": crate::doing_now::BYTES})
}

/// The embedding tensor an answer describes: `[1, 768]`, its numbers read
/// back through its quantisation (Perception Encoder Core B16's int16).
pub fn activity_embedding_of(tensors: &[Value], bytes: &[u8]) -> Result<Vec<f32>, String> {
    let [described] = tensors else {
        return Err(format!("{} tensors, not 1", tensors.len()));
    };
    if described["dims"] != json!([1, crate::doing_now::EMBEDDING]) {
        return Err(format!(
            "an embedding of {}, not [1, {}]",
            described["dims"],
            crate::doing_now::EMBEDDING
        ));
    }
    let embedding = dequantise(described, bytes)?;
    if embedding.len() != crate::doing_now::EMBEDDING
        || embedding.iter().any(|value| !value.is_finite())
    {
        return Err(format!("not {} numbers", crate::doing_now::EMBEDDING));
    }
    Ok(embedding)
}

/// How long the activity thread waits for pai-npu's answer: off the look,
/// so longer than a look's [`WAIT`]. A run takes 435 ms at p50 and 447 ms at
/// p95 on lamp-9e5f (`vpm_run`, 200 runs, 16 Dec), and it may wait on the
/// NPU behind a Light-ASD visual run (354 ms at p50, 397 ms at most on
/// lamp-6baf) and the expression read: 900 ms leaves room for all three,
/// so a run behind speech is not taken for a failure.
pub const ACTIVITY_WAIT: Duration = Duration::from_millis(900);
/// How long the activity read's breaker stays open: pai-npu answers
/// `unavailable` until the Store has the model, which comes once, so a try
/// each 5 minutes is enough, as for the expression read.
pub const ACTIVITY_COOL_OFF: Duration = Duration::from_secs(300);

/// Asks the socket at `socket` for one picture's embedding (`picture`:
/// [`crate::doing_now::picture_bytes`]), within `wait`.
pub fn ask_activity(socket: &Path, picture: &[u8], wait: Duration) -> Result<Vec<f32>, Failure> {
    if picture.len() != crate::doing_now::BYTES {
        return Err(Failure::Failed(format!(
            "a picture of {} bytes",
            picture.len()
        )));
    }
    let (answer, bytes) = exchange(socket, &activity_ask_line(), picture, wait)?;
    let tensors = answer["tensors"]
        .as_array()
        .ok_or_else(|| Failure::Failed("an answer without tensors".to_owned()))?;
    activity_embedding_of(tensors, &bytes).map_err(Failure::Failed)
}

/// A face's eyes apart, in the pixels of the picture the detector ran on.
pub fn eye_distance(face: &Face) -> f32 {
    let (eye, other) = (face.marks[0], face.marks[1]);
    (other.0 - eye.0).hypot(other.1 - eye.1)
}

/// Two boxes' intersection over their union.
pub fn iou(a: &Face, b: &Face) -> f32 {
    let across = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let down = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    let shared = across.max(0.0) * down.max(0.0);
    shared / (a.width * a.height + b.width * b.height - shared).max(1e-6)
}

/// Faces of `one` and `other` paired one to one, best overlap first, at
/// [`SAME_FACE_IOU`] or more: `(index in one, index in other, IoU)`.
pub fn pairs(one: &[Face], other: &[Face]) -> Vec<(usize, usize, f32)> {
    let mut all: Vec<(usize, usize, f32)> = one
        .iter()
        .enumerate()
        .flat_map(|(i, a)| {
            other
                .iter()
                .enumerate()
                .map(move |(j, b)| (i, j, iou(a, b)))
        })
        .filter(|(_, _, overlap)| *overlap >= SAME_FACE_IOU)
        .collect();
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    let (mut used_one, mut used_other) = (vec![false; one.len()], vec![false; other.len()]);
    let mut kept = Vec::new();
    for (i, j, overlap) in all {
        if !used_one[i] && !used_other[j] {
            used_one[i] = true;
            used_other[j] = true;
            kept.push((i, j, overlap));
        }
    }
    kept
}

/// The value at `share` (0.5, 0.95) of `times`, by nearest rank, in ms.
/// The `share` (0.5, 0.95) of `times` by nearest rank, in milliseconds.
pub fn percentile(times: &[Duration], share: f64) -> Option<f64> {
    if times.is_empty() {
        return None;
    }
    let mut sorted: Vec<Duration> = times.to_vec();
    sorted.sort();
    let rank = ((share * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    Some(sorted[rank - 1].as_secs_f64() * 1e3)
}

/// Milliseconds to one place, `-` for none.
pub fn ms(value: Option<f64>) -> String {
    value.map_or("-".to_owned(), |ms| format!("{ms:.1}"))
}

/// How the CPU and the NPU agreed over one report's looks, and what `on`
/// fell back for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agreement {
    /// Looks both answered, compared.
    pub looks: u64,
    pub cpu_faces: u64,
    pub npu_faces: u64,
    /// Faces both found, the CPU's alone (missed by the NPU) and the NPU's
    /// alone (extra).
    pub found: u64,
    pub missed: u64,
    pub extra: u64,
    pub iou_sum: f64,
    pub iou_min: Option<f32>,
    /// Each mark's distance between the two, in the picture's pixels.
    pub drift_sum: f64,
    pub drift_marks: u64,
    pub drift_max: f32,
    pub cpu_times: Vec<Duration>,
    pub npu_times: Vec<Duration>,
    /// Looks the NPU gave nothing for, by why.
    pub failures: BTreeMap<String, u64>,
    /// `on`: looks answered by the NPU, and those the CPU answered instead.
    pub npu_looks: u64,
    pub fallbacks: u64,
    /// `on`: each look's whole detection, the ask and any fallback in it.
    pub look_times: Vec<Duration>,
}

impl Agreement {
    /// One look both answered: the CPU's faces and the NPU's.
    pub fn compare(&mut self, cpu: &[Face], npu: &[Face]) {
        self.looks += 1;
        self.cpu_faces += cpu.len() as u64;
        self.npu_faces += npu.len() as u64;
        let paired = pairs(cpu, npu);
        self.found += paired.len() as u64;
        self.missed += (cpu.len() - paired.len()) as u64;
        self.extra += (npu.len() - paired.len()) as u64;
        for (i, j, overlap) in paired {
            self.iou_sum += f64::from(overlap);
            self.iou_min = Some(self.iou_min.map_or(overlap, |min| min.min(overlap)));
            for (a, b) in cpu[i].marks.iter().zip(&npu[j].marks) {
                let drift = (a.0 - b.0).hypot(a.1 - b.1);
                self.drift_sum += f64::from(drift);
                self.drift_marks += 1;
                self.drift_max = self.drift_max.max(drift);
            }
        }
    }

    fn time(times: &mut Vec<Duration>, took: Duration) {
        if times.len() < MOST_TIMES {
            times.push(took);
        }
    }

    /// The report's journal line.
    pub fn line(&self, mode: Mode) -> String {
        let failures = if self.failures.is_empty() {
            "none".to_owned()
        } else {
            self.failures
                .iter()
                .map(|(why, count)| format!("{why} {count}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let cpu = format!(
            "CPU p50 {} p95 {} ms",
            ms(percentile(&self.cpu_times, 0.5)),
            ms(percentile(&self.cpu_times, 0.95))
        );
        let npu = format!(
            "NPU p50 {} p95 {} ms",
            ms(percentile(&self.npu_times, 0.5)),
            ms(percentile(&self.npu_times, 0.95))
        );
        match mode {
            Mode::On => format!(
                "{ENVIRONMENT}=on, last 10 s: {} looks by the NPU, {} fell back to the CPU (NPU failed: {failures}); a look's detection p50 {} p95 {} ms; {npu}, {cpu}",
                self.npu_looks,
                self.fallbacks,
                ms(percentile(&self.look_times, 0.5)),
                ms(percentile(&self.look_times, 0.95))
            ),
            _ => {
                let iou = if self.found == 0 {
                    "IoU -".to_owned()
                } else {
                    format!(
                        "IoU mean {:.3} min {:.3}",
                        self.iou_sum / self.found as f64,
                        self.iou_min.unwrap_or(0.0)
                    )
                };
                let drift = if self.drift_marks == 0 {
                    "landmark drift -".to_owned()
                } else {
                    format!(
                        "landmark drift mean {:.2} max {:.2} px",
                        self.drift_sum / self.drift_marks as f64,
                        self.drift_max
                    )
                };
                format!(
                    "{ENVIRONMENT}=shadow, last 10 s: {} looks compared, faces CPU {} NPU {}, both {}, missed by the NPU {}, extra {}, {iou}, {drift}; {cpu}, {npu}; NPU failed: {failures}",
                    self.looks, self.cpu_faces, self.npu_faces, self.found, self.missed, self.extra
                )
            }
        }
    }
}

/// How the CPU's and the NPU's meshes agreed over one report's faces, the
/// faces gated off to the CPU, and what `on` fell back for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshAgreement {
    /// Faces both meshed, compared.
    pub compared: u64,
    /// Each landmark's x-y distance between the two, in the crop's pixels.
    pub drift_sum: f64,
    pub drift_points: u64,
    pub drift_max: f32,
    /// `mouth_open`'s difference between the two.
    pub mouth_sum: f64,
    pub mouth_max: f32,
    /// Faces whose `mouth_open` differed by half the speaking bar or more.
    pub mouth_over_half_bar: u64,
    pub cpu_times: Vec<Duration>,
    pub npu_times: Vec<Duration>,
    /// Faces under [`MESH_LEAST_EYES_PX`], meshed on the CPU only.
    pub gated: u64,
    /// With [`MESH_SMALL_SKIP_ENVIRONMENT`]: faces under
    /// [`MESH_LEAST_EYES_PX`] not meshed at all.
    pub skipped: u64,
    /// `on`: faces the NPU meshed, and those the CPU meshed instead.
    pub npu_faces: u64,
    pub fallbacks: u64,
    pub failures: BTreeMap<String, u64>,
}

impl MeshAgreement {
    /// One face both meshed: the CPU's landmarks and the NPU's.
    pub fn compare(&mut self, cpu: &[f32], npu: &[f32]) {
        self.compared += 1;
        for (a, b) in cpu.chunks_exact(3).zip(npu.chunks_exact(3)) {
            let drift = (a[0] - b[0]).hypot(a[1] - b[1]);
            self.drift_sum += f64::from(drift);
            self.drift_points += 1;
            self.drift_max = self.drift_max.max(drift);
        }
        if let (Some(a), Some(b)) = (crate::mesh::mouth_open(cpu), crate::mesh::mouth_open(npu)) {
            let difference = (a - b).abs();
            self.mouth_sum += f64::from(difference);
            self.mouth_max = self.mouth_max.max(difference);
            if difference >= crate::speaking::MESH_SPEAKING_AT / 2.0 {
                self.mouth_over_half_bar += 1;
            }
        }
    }

    /// The report's journal line.
    pub fn line(&self, mode: Mode) -> String {
        let failures = if self.failures.is_empty() {
            "none".to_owned()
        } else {
            self.failures
                .iter()
                .map(|(why, count)| format!("{why} {count}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let times = |label: &str, times: &[Duration]| {
            format!(
                "{label} p50 {} p95 {} ms",
                ms(percentile(times, 0.5)),
                ms(percentile(times, 0.95))
            )
        };
        let (cpu, npu) = (times("CPU", &self.cpu_times), times("NPU", &self.npu_times));
        let gated = format!(
            "{} faces under MESH_LEAST_EYES_PX ({MESH_LEAST_EYES_PX} px between the eyes) on the CPU",
            self.gated
        );
        match mode {
            Mode::On => format!(
                "{ENVIRONMENT}=on,mesh, last minute: {} faces meshed by the NPU, {} fell back to the CPU (NPU failed: {failures}), {gated}; {npu}, {cpu}",
                self.npu_faces, self.fallbacks
            ),
            _ => {
                let (drift, mouth) = if self.compared == 0 {
                    (
                        "landmark drift -".to_owned(),
                        "mouth_open difference -".to_owned(),
                    )
                } else {
                    (
                        format!(
                            "landmark drift mean {:.2} max {:.2} px",
                            self.drift_sum / self.drift_points.max(1) as f64,
                            self.drift_max
                        ),
                        format!(
                            "mouth_open difference mean {:.4} max {:.4} ({} at half the speaking bar or more)",
                            self.mouth_sum / self.compared as f64,
                            self.mouth_max,
                            self.mouth_over_half_bar
                        ),
                    )
                };
                format!(
                    "{ENVIRONMENT}=shadow,mesh, last minute: {} faces compared, {drift}, {mouth}; {cpu}, {npu}; {gated}; NPU failed: {failures}",
                    self.compared
                )
            }
        }
    }
}

/// Asks the NPU for a picture's faces.
pub type Asker = Box<dyn FnMut(&Picture) -> Result<Answer, Failure> + Send>;
/// Asks the NPU for a crop's landmarks.
pub type MeshAsker = Box<dyn FnMut(&[f32]) -> Result<MeshAnswer, Failure> + Send>;
/// Asks the NPU for one gaze patch's pitch and yaw.
pub type GazeAsker = Box<dyn FnMut(&[u8]) -> Result<GazeAnswer, Failure> + Send>;

/// The switch's state on the look's thread.
pub struct Npu {
    pub mode: Mode,
    asker: Asker,
    pub agreement: Agreement,
    said_at: Instant,
    /// Each op's breaker: the detector's and the mesh's here, the print's
    /// in [`print::Prints`].
    pub breaker: Breaker,
    pub mesh_breaker: Breaker,
    /// With `,mesh`: the mesh's asker, its counts and their last report.
    mesh: Option<MeshAsker>,
    pub mesh_agreement: MeshAgreement,
    mesh_said_at: Instant,
    /// With `,print`: the print's asker, mode and counts.
    pub print: Option<print::Prints>,
    /// `,gaze` in the switch: the gaze worker runs beside the look
    /// ([`Npu::reads_gaze`]).
    gaze: bool,
    /// With `,mesh` and [`MESH_SMALL_SKIP_ENVIRONMENT`]: faces under
    /// [`MESH_LEAST_EYES_PX`] are not meshed ([`Npu::skips_mesh`]).
    skips_small: bool,
    /// With `,asd`: the next look's due, said with each `faces` ask and
    /// kept by the look loop ([`NextLook`]).
    pub next_look: Option<NextLook>,
    /// The `faces` asks that waited out pai-npu's pace ([`PACE_WAIT_MOST`]),
    /// shared with its asker, said in its journal line.
    pub paced: Arc<Paced>,
}

/// What the eyes say once at start of [`MESH_SMALL_SKIP_ENVIRONMENT`], if
/// anything: only when the NPU is asked (`shadow` or `on`) without `,mesh`,
/// the one case where the switch is set and does nothing. With the NPU off,
/// as on a lamp that has the skip's line but not the NPU's (#9750 before
/// #9746), nothing of it runs and nothing is said.
pub fn small_skip_note(switch: Switch, skip_small: bool) -> Option<String> {
    (skip_small && switch.mode != Mode::Off && !switch.mesh).then(|| {
        format!(
            "{MESH_SMALL_SKIP_ENVIRONMENT} is on without {ENVIRONMENT}'s ,mesh: every face is meshed as before"
        )
    })
}

impl Npu {
    /// From the switch: `None` when off, so the look is exactly as before.
    pub fn from_environment() -> Option<Self> {
        let switch =
            Switch::parse(pai_env::var(ENVIRONMENT).ok().as_deref()).unwrap_or_else(|why| {
                eprintln!("pai-eyes: {why}");
                Switch::OFF
            });
        let skip_small = pai_env::var(MESH_SMALL_SKIP_ENVIRONMENT).ok().as_deref() == Some("on");
        if let Some(note) = small_skip_note(switch, skip_small) {
            eprintln!("pai-eyes: {note}");
        }
        if switch.mode == Mode::Off {
            return None;
        }
        eprintln!(
            "pai-eyes: {ENVIRONMENT}={}{}: faces{} asked of the NPU at {SOCKET}{}",
            switch.mode.word(),
            if switch.mesh { ",mesh" } else { "" },
            if switch.mesh {
                format!(
                    " and the mesh of faces from MESH_LEAST_EYES_PX ({MESH_LEAST_EYES_PX} px between the eyes)"
                )
            } else {
                String::new()
            },
            if switch.mode == Mode::Shadow {
                ", the CPU's kept"
            } else {
                ", the CPU's when it fails"
            }
        );
        let socket = PathBuf::from(SOCKET);
        // With `,asd`, each `faces` ask says when the next look is due.
        let next_look = switch.asd.then(NextLook::default);
        if next_look.is_some() {
            eprintln!(
                "pai-eyes: {ENVIRONMENT} ,asd: each look says pai-npu when the next is due ({NEXT_MS}), and while pai-npu runs looks first none comes before it"
            );
        }
        // Only `on` waits out pai-npu's pace: `shadow` keeps the CPU's.
        let (faces, mesh, paced) = look_askers(switch.mode, &socket, next_look.clone(), WAIT);
        let mut npu = Self::new(switch.mode, faces, Instant::now());
        npu.next_look = next_look;
        npu.paced = paced;
        if switch.mode == Mode::On {
            eprintln!(
                "pai-eyes: {ENVIRONMENT}: a look's faces pai-npu refuses for its pace (`rate`) with a wait of {} ms or less is asked again after the wait before the CPU's, and the next look comes as much later",
                PACE_WAIT_MOST.as_millis()
            );
        }
        let npu = if switch.mesh {
            if skip_small {
                eprintln!(
                    "pai-eyes: {MESH_SMALL_SKIP_ENVIRONMENT}=on: a face under MESH_LEAST_EYES_PX ({MESH_LEAST_EYES_PX} px between the eyes) is not meshed on the look, instead of on the CPU; a Blendshape V2 seems read due on one meshes its crop on its own thread"
                );
            }
            let npu = npu.with_mesh(mesh).skipping_small(skip_small);
            if switch.gaze && switch.mode == Mode::On {
                eprintln!(
                    "pai-eyes: {ENVIRONMENT} ,gaze: the largest face's gaze read from its mesh and the NPU's gaze model, from the frame at its own size, on a thread of its own after each look; the mesh alone when the model gives none, never the CPU"
                );
            }
            npu.with_gaze(switch.gaze)
        } else {
            npu
        };
        Some(match switch.print {
            Some(mode) => {
                eprintln!(
                    "pai-eyes: {ENVIRONMENT} print={}: each recognition check's face printed by the NPU too{}; a print that may be kept (remembering, a face from a photo waiting for its yes) is the CPU's",
                    mode.word(),
                    if mode == Mode::Shadow {
                        ", the CPU's print deciding"
                    } else {
                        ", the CPU's when it fails or a likeness it decides by is within PRINT_BORDER (0.005) of a bar"
                    }
                );
                npu.with_print(
                    mode,
                    Box::new(move |aligned| print::ask(&socket, aligned, WAIT)),
                )
            }
            None => npu,
        })
    }

    pub fn new(mode: Mode, asker: Asker, now: Instant) -> Self {
        Self {
            mode,
            asker,
            agreement: Agreement::default(),
            said_at: now,
            breaker: Breaker::new("faces"),
            mesh_breaker: Breaker::new("mesh"),
            mesh: None,
            mesh_agreement: MeshAgreement::default(),
            mesh_said_at: now,
            print: None,
            gaze: false,
            skips_small: false,
            next_look: None,
            paced: Arc::default(),
        }
    }

    /// Whether the looks go to the NPU at `now`: `on` (not `shadow`, whose
    /// looks are the CPU's) and the faces breaker closed. A look is held for
    /// the activity run only then ([`LookGate::looks_on_npu`]).
    pub fn looks_on_npu(&self, now: Instant) -> bool {
        self.mode == Mode::On && !self.breaker.is_open(now)
    }

    /// With `,gaze` in the switch ([`Npu::reads_gaze`]).
    pub fn with_gaze(mut self, on: bool) -> Self {
        self.gaze = on;
        self
    }

    /// With [`MESH_SMALL_SKIP_ENVIRONMENT`] on: faces under
    /// [`MESH_LEAST_EYES_PX`] are not meshed while the mesh goes to the NPU.
    pub fn skipping_small(mut self, on: bool) -> Self {
        self.skips_small = on;
        self
    }

    /// Whether the look leaves a face, its eyes `eyes_px` apart in the
    /// picture, unmeshed (counted): only with `,mesh` and
    /// [`MESH_SMALL_SKIP_ENVIRONMENT`], and only under
    /// [`MESH_LEAST_EYES_PX`], the faces that would go to the CPU's mesh.
    /// `mesh_scale` is how many of the mesh's pixels a detector pixel is (1,
    /// or more with `PAI_EYES_MOUTH_FULL_LOOK`'s mouths cut from the full
    /// frame): a face the speaking read could judge from its mesh (its eyes
    /// at [`crate::speaking::LEAST_MESHED_EYES_PX`] or more in those pixels)
    /// is never skipped. A face from the floor up is meshed as before, the
    /// CPU's on any failure of the NPU's.
    pub fn skips_mesh(&mut self, eyes_px: f32, mesh_scale: f32) -> bool {
        // A distance that is not a number is under the floor too.
        let small = eyes_px.is_nan()
            || (eyes_px < MESH_LEAST_EYES_PX
                && eyes_px * mesh_scale < crate::speaking::LEAST_MESHED_EYES_PX);
        let skip = self.skips_small && self.mesh.is_some() && small;
        if skip {
            self.mesh_agreement.skipped += 1;
        }
        skip
    }

    /// With the print asked of the NPU too (`,print`), in its own mode.
    pub fn with_print(mut self, mode: Mode, asker: print::PrintAsker) -> Self {
        self.print = Some(print::Prints::new(mode, asker, self.said_at));
        self
    }

    /// Each op's breaker's cool-off (the tests' short one).
    pub fn cool_off(mut self, cool_off: Duration) -> Self {
        self.breaker.cool_off = cool_off;
        self.mesh_breaker.cool_off = cool_off;
        if let Some(prints) = self.print.as_mut() {
            prints.breaker.cool_off = cool_off;
        }
        self
    }

    /// Every minute with `,print`, the print's journal line.
    pub fn print_report(&mut self, now: Instant) -> Option<String> {
        self.print.as_mut().and_then(|prints| prints.report(now))
    }

    /// With the mesh asked of the NPU too (`,mesh`).
    pub fn with_mesh(mut self, asker: MeshAsker) -> Self {
        self.mesh = Some(asker);
        self
    }

    /// Whether the mesh goes to the NPU (`,mesh`).
    pub fn meshes(&self) -> bool {
        self.mesh.is_some()
    }

    /// One face's landmarks from its crop (`mesh::crop_of`), its eyes
    /// `eyes_px` apart in the picture. Without `,mesh`, or under
    /// [`MESH_LEAST_EYES_PX`] (counted), the CPU's mesh as before. `shadow`:
    /// the CPU's, the NPU's compared with them; `on`: the NPU's, or the
    /// CPU's when the NPU gave none.
    pub fn mesh_landmarks<E>(
        &mut self,
        eyes_px: f32,
        crop: Vec<f32>,
        cpu: impl FnOnce(Vec<f32>) -> Result<Vec<f32>, E>,
    ) -> Result<Vec<f32>, E> {
        let Some(asker) = self.mesh.as_mut() else {
            return cpu(crop);
        };
        // A distance that is not a number is under the floor too.
        if eyes_px.is_nan() || eyes_px < MESH_LEAST_EYES_PX {
            self.mesh_agreement.gated += 1;
            return cpu(crop);
        }
        let agreement = &mut self.mesh_agreement;
        let failed = |agreement: &mut MeshAgreement, failure: &Failure| {
            *agreement
                .failures
                .entry(failure.word().to_owned())
                .or_default() += 1;
        };
        match self.mode {
            Mode::Off => cpu(crop),
            Mode::Shadow => {
                let npu = through(&mut self.mesh_breaker, || asker(&crop));
                let began = Instant::now();
                let found = cpu(crop);
                let took = began.elapsed();
                if let Ok(found) = &found {
                    Agreement::time(&mut agreement.cpu_times, took);
                    match &npu {
                        Ok(answer) => {
                            Agreement::time(&mut agreement.npu_times, answer.took);
                            agreement.compare(found, &answer.landmarks);
                        }
                        Err(failure) => failed(agreement, failure),
                    }
                }
                found
            }
            Mode::On => match through(&mut self.mesh_breaker, || asker(&crop)) {
                Ok(answer) => {
                    Agreement::time(&mut agreement.npu_times, answer.took);
                    agreement.npu_faces += 1;
                    Ok(answer.landmarks)
                }
                Err(failure) => {
                    failed(agreement, &failure);
                    agreement.fallbacks += 1;
                    let began = Instant::now();
                    let found = cpu(crop);
                    Agreement::time(&mut agreement.cpu_times, began.elapsed());
                    found
                }
            },
        }
    }

    /// Whether the gaze is read beside the look ([`crate::gaze_worker`]):
    /// the mesh asked of the NPU, `on`, and `,gaze` in the switch.
    pub fn reads_gaze(&self) -> bool {
        self.gaze && self.mesh.is_some() && self.mode == Mode::On
    }

    /// Every [`MESH_REPORT_EVERY`], the mesh's journal line, and its counts
    /// begin again; nothing without `,mesh` or for a quiet minute.
    pub fn mesh_report(&mut self, now: Instant) -> Option<String> {
        if self.mesh.is_none()
            || now.saturating_duration_since(self.mesh_said_at) < MESH_REPORT_EVERY
        {
            return None;
        }
        self.mesh_said_at = now;
        let agreement = std::mem::take(&mut self.mesh_agreement);
        let quiet = agreement.compared == 0
            && agreement.gated == 0
            && agreement.skipped == 0
            && agreement.npu_faces == 0
            && agreement.fallbacks == 0
            && agreement.failures.is_empty();
        (!quiet).then(|| {
            let line = agreement.line(self.mode);
            if self.skips_small {
                format!(
                    "{line}; {} faces under MESH_LEAST_EYES_PX not meshed ({MESH_SMALL_SKIP_ENVIRONMENT})",
                    agreement.skipped
                )
            } else {
                line
            }
        })
    }

    /// The look's faces. `shadow`: the CPU's, the NPU's compared with
    /// them; `on`: the NPU's, or the CPU's when the NPU gave none.
    pub fn find<E>(
        &mut self,
        picture: &Picture,
        cpu: impl FnOnce(&Picture) -> Result<Vec<Face>, E>,
    ) -> Result<Vec<Face>, E> {
        match self.mode {
            Mode::Off => cpu(picture),
            Mode::Shadow => {
                let npu = through(&mut self.breaker, || (self.asker)(picture));
                let began = Instant::now();
                let found = cpu(picture);
                let took = began.elapsed();
                if let Ok(found) = &found {
                    Agreement::time(&mut self.agreement.cpu_times, took);
                    match &npu {
                        Ok(answer) => {
                            Agreement::time(&mut self.agreement.npu_times, answer.took);
                            self.agreement.compare(found, &answer.faces);
                        }
                        Err(failure) => self.failed(failure),
                    }
                }
                found
            }
            Mode::On => {
                let look_began = Instant::now();
                match through(&mut self.breaker, || (self.asker)(picture)) {
                    Ok(answer) => {
                        Agreement::time(&mut self.agreement.npu_times, answer.took);
                        Agreement::time(&mut self.agreement.look_times, look_began.elapsed());
                        self.agreement.npu_looks += 1;
                        Ok(answer.faces)
                    }
                    Err(failure) => {
                        self.failed(&failure);
                        self.agreement.fallbacks += 1;
                        let began = Instant::now();
                        let found = cpu(picture);
                        Agreement::time(&mut self.agreement.cpu_times, began.elapsed());
                        Agreement::time(&mut self.agreement.look_times, look_began.elapsed());
                        found
                    }
                }
            }
        }
    }

    fn failed(&mut self, failure: &Failure) {
        *self
            .agreement
            .failures
            .entry(failure.word().to_owned())
            .or_default() += 1;
    }

    /// Every [`REPORT_EVERY`], the journal's line, and the counts begin
    /// again; nothing in between, and nothing for a quiet 10 s.
    pub fn report(&mut self, now: Instant) -> Option<String> {
        if now.saturating_duration_since(self.said_at) < REPORT_EVERY {
            return None;
        }
        self.said_at = now;
        let agreement = std::mem::take(&mut self.agreement);
        let quiet = agreement.looks == 0
            && agreement.npu_looks == 0
            && agreement.fallbacks == 0
            && agreement.failures.is_empty();
        let paced = self.paced.said();
        (!quiet).then(|| agreement.line(self.mode) + paced.as_deref().unwrap_or(""))
    }
}

pub mod asd;
pub mod print;

#[cfg(test)]
mod tests;
