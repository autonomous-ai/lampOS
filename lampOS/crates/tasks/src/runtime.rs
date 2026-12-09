//! Bounded local sockets, one durable owner and one independent Harness worker.
use crate::{
    engine::{
        CLOSE_TRIES, CheckJob, Clock as ClockSample, CloseJob, Engine, Error as EngineError,
        LaunchJob, ObservationJob, START_LOOK_EVERY_MS, START_WINDOW_MS, StartSettled, Watched,
    },
    follow::{CliWatch, Follows, WatchLane},
    harness::{
        AccountMachine, CLOSE_BUDGET, Cli, CliConfig, Closed, DaemonGate, DaemonOnce, Ended,
        EngineKind, EngineRow, Launch, LaunchOutcome, Listed, MOST_WAITED, Observation,
        OpenclawHarness, SessionMachines, SessionSeen, SignIn, Target, this_computer,
    },
    now::Now as TasksNow,
    progress::{Reads, Tracker},
    protocol::{Answer, MAX_LINE_BYTES, MAX_REPLY_BYTES, Request},
    readiness::{EARLY_REFUSALS, Known, engines_path, probe_line, read_engines, write_engines},
    sign_in::{By as SignInBy, Method as SignInMethod, Session as SignInSession, Starter},
    start_check::{Pick, Started},
    store::Store,
};
use lamp_bus::{Bus, Publisher};
use lamp_ipc::{
    actions_done::{Call, Reporter},
    caller::Caller,
};
use lamp_msgs::{
    ActionOutcome, ActionReason, ActionServer, Diagnostic, Level, TaskStatus, TaskStep,
};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

pub const READ_DEADLINE: Duration = Duration::from_millis(300);
pub const REQUEST_DEADLINE: Duration = Duration::from_millis(1100);
pub const CLIENT_DEADLINE: Duration = Duration::from_millis(1200);
/// A `stop`'s bound on the request socket, in place of [`REQUEST_DEADLINE`]:
/// it waits up to [`crate::direct::STOP_CONFIRM_MOST`] for the engine's
/// confirmation, and a little more for its reply.
pub const STOP_REQUEST_DEADLINE: Duration =
    Duration::from_secs(crate::direct::STOP_CONFIRM_MOST.as_secs() + 2);
/// The most `stop` replies awaited at once, each on a thread of its own
/// ([`serve_client`]): a stop never holds one of the [`WORKERS`] for its
/// wait (the Reviewer-lead's P2 on #8996), and past this a stop is refused
/// `busy` at once, so the threads stay few.
pub const MOST_STOP_REPLIES: usize = 4;
/// The `stop` replies awaited now ([`MOST_STOP_REPLIES`]).
static STOP_REPLIES: AtomicUsize = AtomicUsize::new(0);

/// One of the [`MOST_STOP_REPLIES`], let go when its reply is written (or
/// its thread never started).
struct StopReply;

impl StopReply {
    fn take() -> Option<Self> {
        STOP_REPLIES
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |now| {
                (now < MOST_STOP_REPLIES).then_some(now + 1)
            })
            .ok()
            .map(|_| Self)
    }
}

impl Drop for StopReply {
    fn drop(&mut self) {
        STOP_REPLIES.fetch_sub(1, Ordering::AcqRel);
    }
}
/// How long the request socket waits on the owner for `request`'s answer:
/// a person's stop waits for its engine's confirmation
/// ([`STOP_REQUEST_DEADLINE`]); every other op its usual
/// [`REQUEST_DEADLINE`].
fn request_bound(request: &Request) -> Duration {
    if matches!(request, Request::Stop { .. }) {
        STOP_REQUEST_DEADLINE
    } else {
        REQUEST_DEADLINE
    }
}
pub const STALE_AFTER: Duration = Duration::from_millis(1500);
/// How often the part says how it is on `diagnostics` while nothing changes
/// ([`Config::report_every`] on a lamp).
pub const REPORT_EVERY: Duration = Duration::from_secs(1);
/// A `harness start` after a sign-in that failed is tried again this long
/// after, then twice as long after each next failure, [`DAEMON_START_TRIES`]
/// tries in all ([`Config::daemon_retry_after`] on a lamp): on lamp-75c9
/// (21 October) the start right after a spoken sign-in said `start_failed`,
/// and one by hand about a minute later worked.
pub const DAEMON_RETRY_AFTER: Duration = Duration::from_secs(10);
/// How many times `harness start` is tried after a sign-in: at once, then
/// 10, 20 and 40 s after each failure on a lamp.
pub const DAEMON_START_TRIES: u32 = 4;
pub const WORKERS: usize = 4;
pub const CLIENT_QUEUE: usize = 4;
pub const REQUEST_QUEUE: usize = 16;
const TICK: Duration = Duration::from_millis(10);
/// How long a stop waits for the store's owner and the Harness worker to
/// finish the step each is in (#6717). The owner's step can hold a durable
/// store write (`synchronous=FULL`, `fullfsync`), which takes well over
/// 300 ms on an SD card or a loaded disk; a shorter wait reported a worker
/// that was only finishing its write as one that "did not stop". Each step
/// is bounded, so a stop that waits is short, and this is far inside
/// systemd's stop timeout.
pub const SHUTDOWN_WAIT: Duration = Duration::from_secs(5);
/// After a `wait` came back with an agent's end, the next on that machine
/// starts no sooner than this: an agent Harness calls done while the store
/// still finds it at work is not waited on in a loop.
pub const WAIT_AGAIN: Duration = Duration::from_secs(3);
/// After a `wait` failed, the next on that machine starts no sooner than
/// this; the watch's own looks go on meanwhile.
pub const WAIT_BACKOFF: Duration = Duration::from_secs(30);

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
/// A file error that names its path, `<path>: <error>`, and keeps the kind
/// a caller matches on (a missing targets file is `NotFound`).
pub(crate) fn at(path: &Path) -> impl FnOnce(io::Error) -> io::Error + '_ {
    move |error| io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}
fn refusal(code: &str, message: &str) -> Value {
    json!({"ok":false,"error":code,"message":message})
}

pub trait Clock: Send + 'static {
    fn sample(&self) -> io::Result<ClockSample>;
}
pub struct SystemClock {
    boot_id: String,
}
impl SystemClock {
    pub fn new(boot_id: Option<&str>) -> io::Result<Self> {
        let boot_id = match boot_id {
            Some(value) => value.to_owned(),
            None if cfg!(target_os = "linux") => {
                fs::read_to_string("/proc/sys/kernel/random/boot_id")
                    .map_err(at(Path::new("/proc/sys/kernel/random/boot_id")))?
                    .trim()
                    .into()
            }
            None => return Err(invalid("supply --boot-id on this development host")),
        };
        if boot_id.is_empty()
            || boot_id.len() > 80
            || !boot_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(invalid(
                "boot identity must be 1..80 ASCII letters, digits, dash or underscore",
            ));
        }
        Ok(Self { boot_id })
    }
}
impl Clock for SystemClock {
    fn sample(&self) -> io::Result<ClockSample> {
        #[cfg(target_os = "linux")]
        let id = rustix::time::ClockId::Boottime;
        #[cfg(not(target_os = "linux"))]
        let id = rustix::time::ClockId::Monotonic;
        let now = rustix::time::clock_gettime(id);
        let seconds = u64::try_from(now.tv_sec).map_err(|_| invalid("negative boot clock"))?;
        let nanos = u64::try_from(now.tv_nsec).map_err(|_| invalid("negative boot clock"))?;
        let monotonic_ms = seconds
            .checked_mul(1000)
            .and_then(|s| s.checked_add(nanos / 1_000_000))
            .ok_or_else(|| invalid("boot clock overflow"))?;
        Ok(ClockSample {
            boot_id: self.boot_id.clone(),
            monotonic_ms,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub enabled: bool,
    pub dir: PathBuf,
    pub socket: PathBuf,
    pub voice_socket: PathBuf,
    pub bus_root: PathBuf,
    pub targets: BTreeMap<String, Target>,
    pub run_for: Option<Duration>,
    /// Look at each task handed over on its own until its agent has
    /// finished or asks something (on unless `serve --no-watch`, [`Engine::watch`]).
    pub watch: bool,
    /// Read how each task being watched is going with one `harness ps` a
    /// machine, on the watch's schedule, and say so on `tasks/status`
    /// (`serve --progress`, [`crate::progress`]). Off unless set.
    pub progress: bool,
    /// Hold Harness's own `wait --any` on the agents the watch looks at, one
    /// a machine, and read an agent at once when it ends (`serve
    /// --push-wait`, #560). The watch's looks stay, as the backstop. Off
    /// unless set.
    pub push_wait: bool,
    /// Hold Harness's own `watch` on each task the watch looks at, one a
    /// task and at most `follow::MOST_FOLLOWED`, and read a task at once
    /// when its agent settles (`serve --push-watch`, #5230). The watch's
    /// looks stay, as the backstop, and `--push-wait` keeps the tasks no
    /// watch follows. Off unless set.
    pub push_watch: bool,
    /// Close the harness each task started once its answer is told and a
    /// read just before finds it idle on that turn (`serve --close-told`,
    /// #1390). Off unless set.
    pub close_told: bool,
    /// The task targets were written for a newer build, with this
    /// `version` ([`read_targets_or_newer`]): the part runs with hand-overs
    /// off and says so, rather than stopping and saying nothing (#1505).
    pub targets_newer: Option<u32>,
    /// `serve --set-up-later`: the part runs before the lamp is set up for
    /// hand-overs, and says why they are off (#1676). Off unless set.
    pub set_up_later: Option<SetUpLater>,
    /// Sign Harness in by a spoken code (`serve --sign-in-by-code`, #1676,
    /// [`crate::sign_in`]): the voice starts Harness's own sign-in, says its
    /// code, and passes on the person's answer, all on the trusted route.
    /// Off unless set.
    pub sign_in_by_code: bool,
    /// The owner's app's own route (`serve --app-socket`, #5198): a third
    /// socket that takes only the app's sign-in operations
    /// (`app_sign_in_start`, `app_sign_in_state`, `app_sign_in_answer`),
    /// with `--sign-in-by-code`. lamp-cloud hands the app's
    /// `harness.sign_in.*` here. Off unless set.
    pub app_socket: Option<PathBuf>,
    /// Who may use the app's route, as the kernel names the caller
    /// (#5379): [`app_caller_is_lamp_cloud`] on a lamp. Any other caller is
    /// closed unanswered. Tests that are no lamp-cloud pass their own.
    pub app_caller: fn(Option<&Caller>) -> bool,
    /// How often the part says how it is on `diagnostics` while nothing
    /// changes: [`REPORT_EVERY`] on a lamp. A change in readiness is said
    /// at once, whatever this is. Tests pass less, so a test that reads the
    /// report waits a fraction of a second rather than one (#1128).
    pub report_every: Duration,
    /// The first wait before `harness start` is tried again after a
    /// sign-in ([`DAEMON_RETRY_AFTER`] on a lamp). Tests pass less.
    pub daemon_retry_after: Duration,
}

/// What `serve --set-up-later` looks at again, and how often.
#[derive(Clone, Debug)]
pub struct SetUpLater {
    /// The targets file, read again whenever it changes: a computer added
    /// after sign-in is used without a restart, and a file that is gone
    /// leaves no target.
    pub targets: PathBuf,
    /// How often the file and Harness's sign-in are looked at again.
    pub every: Duration,
    /// `serve --targets-from-machines ENGINE`: while Harness is signed in,
    /// the targets file is written from the person's machines, every
    /// [`MACHINES_EVERY_LOOKS`] looks, with this engine. Never over a file
    /// someone else wrote ([`write_targets_from_machines`]).
    pub from_machines: Option<EngineKind>,
    /// `serve --engines-from-machines` (#5199), only with
    /// `from_machines`: after each look at the machines, each computer a
    /// target names is asked which engines it has (`harness machines
    /// engines`), on a lane of its own; a target written from the machines
    /// gets one it has, and a `prepare` is refused at once when its
    /// computer is known offline, or its engine not found there or known not
    /// signed in ([`crate::readiness`]). Off unless set.
    pub engines: bool,
    /// `LAMP_OPENCLAW_ON_LAMP=on` or `LAMP_HERMES_ON_LAMP=on` (#5978,
    /// #6226), only with `engines`: the lamp's own machine is looked at
    /// too, and kept as the target [`LAMP_TARGET`], with the lamp's engine
    /// ([`LampSide::order`]) its look says is installed. Harness signed out
    /// (#6407), the first of those installed here ([`LampSide::bin`]) is
    /// the target, under this computer's own id. `None`: off, as before.
    pub lamp: Option<LampSide>,
}

/// `LAMP_HERMES_ON_LAMP` (#5978): what lamp-tasks keeps for the lamp's own
/// Hermes. `home` is `lampos`'s (Harness's) home, under which its work
/// folder [`LAMP_PROJECT`] is made; `machines`
/// the machines a named hand-over to the lamp looks among for its session,
/// kept from the targets as they are read and given to Harness's adapter
/// ([`crate::harness::SessionMachines`]).
#[derive(Clone, Debug)]
pub struct LampSide {
    pub home: PathBuf,
    pub machines: Arc<Mutex<SessionMachines>>,
    /// The lamp's engines switched on, the one [`LAMP_ENGINE`] chooses
    /// first (#6226; Hermes unless set, #6498): the lamp's target has the
    /// first its look says is installed ([`lamp_order`]).
    pub order: Vec<EngineKind>,
    /// What the Harness lane tells the targets (#6226): a Harness too old
    /// for OpenClaw.
    pub gateway: Arc<crate::gateway::Shared>,
    /// Where Harness finds the lamp's own engines, each by its name
    /// ([`LAMP_ENGINES_BIN`] on a lamp): signed out, Harness can't say what
    /// is installed here (its `machines engines` needs the sign-in), so an
    /// engine is installed here while its program is there (#6407).
    pub bin: PathBuf,
    /// The owner's choice of the lamp's default engine in the app (#6492,
    /// [`ENGINE_DEFAULT_FILE`]): first in [`lamp_order`] while it is in
    /// [`Self::order`], ahead of [`LAMP_ENGINE`]'s. Changed live, without a
    /// restart (`app_engine_default`).
    pub app: Arc<Mutex<Option<EngineKind>>>,
    /// [`LAMP_ENGINE`]'s engine, any Harness name it takes a task on
    /// (#6492): the default after the app's choice, while Harness reports
    /// it on the lamp. None: unset, or a name no engine has.
    pub chosen: Option<EngineKind>,
    /// The engines Harness's engines look reports installed on the lamp's
    /// own machine (`harness machines engines`, the machine Harness marks
    /// `current`), in Harness's order, of those that take a task here
    /// ([`lamp_engine_offered`], #6492). Refreshed with each look; None
    /// before one (or signed out, #6407): [`Self::order`] alone then.
    pub reported: Arc<Mutex<Option<Vec<EngineKind>>>>,
    /// Whether the lamp offers only an engine lamp-update put in
    /// [`Self::bin`] (#6506): its program there is a wrapper carrying
    /// [`LAMP_WRAPPER_MARK`], which runs it in its own namespace, away
    /// from the person's things on the lamp. Any other program by an
    /// engine's name (a `claude` installed by hand) is not offered, nor
    /// taken as the default, whatever Harness reports. On for a lamp
    /// ([`lamp_side`]); off in tests that place no wrapper.
    pub wrapped: bool,
    /// The engines with no gateway whose direct switch is on (#9646,
    /// #9647: Codex with `LAMP_TASKS_CODEX_DIRECT`, Claude Code with
    /// `LAMP_TASKS_CLAUDE_DIRECT`): each is one of the lamp's engines while
    /// its wrapper is here ([`installed_here`]), whatever Harness's last
    /// look reported, since lamp-tasks runs it itself ([`lamp_order`]).
    /// Empty: none, as before.
    pub direct: Vec<EngineKind>,
}

impl LampSide {
    /// Both engines on, Hermes first ([`LAMP_ENGINE`] unset, #6498).
    pub fn new(home: PathBuf) -> Self {
        Self::with_order(home, vec![EngineKind::Hermes, EngineKind::Openclaw])
    }

    pub fn with_order(home: PathBuf, order: Vec<EngineKind>) -> Self {
        Self {
            home,
            machines: Default::default(),
            order,
            gateway: Default::default(),
            bin: PathBuf::from(LAMP_ENGINES_BIN),
            app: Default::default(),
            chosen: None,
            reported: Default::default(),
            wrapped: false,
            direct: Vec::new(),
        }
    }

    /// What Harness's look last reported for the lamp's own machine
    /// (#6492, [`Self::reported`]).
    pub fn reported(&self) -> Option<Vec<EngineKind>> {
        self.reported.lock().ok().and_then(|r| r.clone())
    }

    /// Whether `engine` is switched on here (#6492): Hermes and OpenClaw
    /// only with their own switch on ([`Self::order`]), OpenClaw not under
    /// a Harness too old for it (#6226). Every other engine has no
    /// switch of the lamp's: the switches are off-switches only, never the
    /// list of the lamp's engines, which is Harness's.
    fn switched_on(&self, engine: EngineKind) -> bool {
        match engine {
            EngineKind::Hermes => self.order.contains(&engine),
            EngineKind::Openclaw => {
                self.order.contains(&engine) && !self.gateway.refused.load(Ordering::Acquire)
            }
            _ => true,
        }
    }

    /// The owner's choice in the app (#6492), whatever the order.
    pub fn app_choice(&self) -> Option<EngineKind> {
        self.app.lock().ok().and_then(|app| *app)
    }
}

/// The waits before Harness's version is read again while it was not read
/// at lamp-tasks' start (#7133: at a boot Harness may not answer yet), about
/// 31 minutes in all; after them OpenClaw stays as chosen.
pub const OPENCLAW_VERSION_AGAIN: [Duration; 9] = [
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(40),
    Duration::from_secs(60),
    Duration::from_secs(120),
    Duration::from_secs(300),
    Duration::from_secs(600),
    Duration::from_secs(720),
];

/// One `harness --version` reading taken (#6226, #7133): a version read
/// and older than 0.6.11 takes OpenClaw out of the lamp's engines
/// (`gateway.refused`); a version read and new enough puts it back; none
/// read changes nothing, so a Harness that does not answer yet at a boot
/// never takes away the owner's OpenClaw. Journaled; the reading back.
pub fn settle_openclaw_harness(
    shared: &crate::gateway::Shared,
    read: OpenclawHarness,
) -> OpenclawHarness {
    match read {
        OpenclawHarness::Runs => {
            if shared.refused.swap(false, Ordering::AcqRel) {
                eprintln!(
                    "tasks: the Harness here now runs OpenClaw: it is the lamp's engine again"
                );
            }
        }
        OpenclawHarness::TooOld((major, minor, patch)) => {
            shared.refused.store(true, Ordering::Release);
            eprintln!(
                "tasks: the Harness here is {major}.{minor}.{patch}, older than 0.6.11; OpenClaw is not the lamp's engine"
            );
        }
        OpenclawHarness::Unread => eprintln!(
            "tasks: Harness's version not read (it may not answer yet); OpenClaw stays the lamp's engine, the version read again later"
        ),
    }
    read
}

/// Harness's version read again after each of `waits` until one is read
/// ([`settle_openclaw_harness`]), quietly: only a version read is
/// journaled, and the end of the waits with none. The last reading back.
pub fn read_openclaw_harness_again(
    shared: &crate::gateway::Shared,
    mut read: impl FnMut() -> OpenclawHarness,
    mut wait: impl FnMut(Duration),
    waits: &[Duration],
) -> OpenclawHarness {
    for pause in waits {
        wait(*pause);
        let now = read();
        if now != OpenclawHarness::Unread {
            return settle_openclaw_harness(shared, now);
        }
    }
    eprintln!(
        "tasks: Harness's version still not read after {} tries; OpenClaw stays the lamp's engine",
        waits.len()
    );
    OpenclawHarness::Unread
}

/// The lamp's engines in the order its target is chosen from now (#6226,
/// #6492): the default first, then every other in Harness's order.
///
/// Which engines: those Harness's engines look reports installed on the
/// lamp's own machine and able to take a task ([`LampSide::reported`]),
/// less any whose switch is off ([`LampSide::switched_on`]). Before a look
/// has reported (signed out, #6407, or not yet looked), the engines
/// switched on ([`LampSide::order`]), as before. With [`LampSide::wrapped`]
/// (a lamp), a reported engine is one only while its program here is a
/// wrapper lamp-update wrote ([`installed_here`], #6506). No engine is the lamp's by
/// name here: Harness has many, and how each starts stays Harness's.
/// After a look has reported, a direct engine with its switch on
/// ([`LampSide::direct`]) whose wrapper is here follows Harness's engines
/// when Harness didn't report it (#9646, #9647): installed a moment ago by
/// the app's tap, it is offered at once, not at Harness's next look
/// (Finn, 7 Dec: `engine_not_installed` 41 s after `installed`).
///
/// The default ([`lamp_default`]): the owner's choice in the app
/// ([`LampSide::app`]), else [`LAMP_ENGINE`]'s, else the build's
/// ([`lamp_engines`]' first), else the first of them.
pub fn lamp_order(side: &LampSide) -> Vec<EngineKind> {
    let mut order: Vec<EngineKind> = match side.reported() {
        // Only an engine lamp-update wrapped runs on the lamp (#6506).
        Some(reported) => reported
            .iter()
            .copied()
            .filter(|engine| side.switched_on(*engine))
            .filter(|engine| !side.wrapped || installed_here(side, *engine))
            .filter(|engine| direct_fenced(side, *engine))
            .chain(side.direct.iter().copied().filter(|engine| {
                !reported.contains(engine)
                    && side.switched_on(*engine)
                    && installed_here(side, *engine)
                    && direct_fenced(side, *engine)
            }))
            .collect(),
        None => side
            .order
            .iter()
            .copied()
            .filter(|engine| side.switched_on(*engine))
            .collect(),
    };
    if let Some(at) = lamp_default_of(side, &order)
        .and_then(|default| order.iter().position(|engine| *engine == default))
    {
        let default = order.remove(at);
        order.insert(0, default);
    }
    order
}

/// The default among `order` (#6492): the app's choice, else
/// [`LAMP_ENGINE`]'s, else the build's first switched on, else the first.
fn lamp_default_of(side: &LampSide, order: &[EngineKind]) -> Option<EngineKind> {
    let here = |engine: &EngineKind| order.contains(engine);
    side.app_choice()
        .filter(here)
        .or(side.chosen.filter(here))
        .or_else(|| side.order.iter().copied().find(here))
        .or_else(|| order.first().copied())
}

/// The lamp's default engine now (#6492): the first of [`lamp_order`].
/// Before Harness has reported the lamp's engines (a start's first look
/// not back yet, or timed out), the same when the owner chose nothing
/// (the build's order, Hermes first): the targets file's engine, possibly
/// left from an app choice since gone, never wins then (#7019). A choice
/// (the app's, else [`LAMP_ENGINE`]'s) of an engine outside the switched-on
/// order, such as a third engine Harness reports on the lamp, can't be
/// checked before a look, so it gives None and the targets file's engine
/// (which the last look wrote from that choice) is kept (the
/// Reviewer-lead's P2 on #7036). None also when the lamp has no engine.
pub fn lamp_default(side: &LampSide) -> Option<EngineKind> {
    let order = lamp_order(side);
    if side.reported().is_none()
        && side
            .app_choice()
            .or(side.chosen)
            .is_some_and(|choice| !order.contains(&choice))
    {
        return None;
    }
    order.first().copied()
}

/// Whether the lamp may offer `engine` as one of its own (#6492): any
/// engine Harness starts with a task, by its name. An engine lamp-tasks
/// has no [`EngineKind`] for is one Harness launches with no first prompt
/// (`FIRST_PROMPT_ARGS` null, `PROMPT_UNSUPPORTED`; see [`EngineKind`]), so
/// no work can be handed to it and it is never offered. Devin Cloud works
/// in Devin's cloud, under a computer holding the person's Devin
/// connection, never on the lamp.
pub fn lamp_engine_offered(name: &str) -> Option<EngineKind> {
    engine_named(name).filter(|engine| !engine.cloud())
}

/// The lamp's engines from Harness's look at its own machine (#6492):
/// each name it reports installed there, in its order, that the lamp may
/// offer ([`lamp_engine_offered`]).
pub fn lamp_reported(installed: &[String]) -> Vec<EngineKind> {
    installed
        .iter()
        .filter_map(|name| lamp_engine_offered(name))
        .collect()
}

/// The lamp's engines as Harness's look at its own machine reports them
/// now (#6492, [`LampSide::reported`]), kept on the side; one journal line
/// when they change.
fn refresh_lamp_reported(side: &LampSide, known: &Known, listed: &[AccountMachine]) {
    let reported = known
        .lamp_installed(listed, unix_ms())
        .map(|names| lamp_reported(&names));
    if let Ok(mut kept) = side.reported.lock()
        && *kept != reported
    {
        if let Some(engines) = &reported {
            let names: Vec<&str> = engines.iter().map(|engine| engine.argument()).collect();
            eprintln!("tasks: the lamp's own engines, as Harness reports them: {names:?}");
        }
        *kept = reported;
    }
}

/// #7019: after a factory reset and the owner's sign-in, the `lamp` target
/// needs Harness's machines to mark one `current` ([`Known::lamp_engine`]).
/// While signed in with the lamp side on, a look that lists none says so
/// in the journal, once a sign-in (`said` kept by the loop, cleared at the
/// next one). Log-only: nothing else changes.
pub fn lamp_not_among_machines(
    lamp_side: bool,
    signed_in: bool,
    listed: &[AccountMachine],
    said: &mut bool,
) -> Option<&'static str> {
    if !lamp_side || !signed_in || *said || listed.iter().any(|machine| machine.current) {
        return None;
    }
    *said = true;
    Some("tasks: Harness is signed in, but this lamp is not among its machines yet")
}

/// Whether the app's choice went while the part runs (#7019): the side
/// holds one, and its file ([`ENGINE_DEFAULT_FILE`]) is no longer there.
/// The choice is then dropped from the side, with one journal line, and
/// the lamp's default is the build's again ([`lamp_default`]). Only a file
/// not found drops it: a file there that can't be read now keeps the
/// choice, so a passing read error never moves the lamp's work.
pub fn app_choice_dropped(side: &LampSide, engine_default: &Path) -> bool {
    if side.app_choice().is_none() {
        return false;
    }
    match fs::metadata(engine_default) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        _ => return false,
    }
    let Ok(mut app) = side.app.lock() else {
        return false;
    };
    *app = None;
    eprintln!("tasks: the app's choice of the lamp's default engine is gone");
    true
}

/// With no app choice (#7019: none kept at start, or one gone,
/// [`app_choice_dropped`]), the lamp target's `engine` in the targets file
/// written as the lamp's default ([`lamp_default`]), so a stale engine left
/// from a choice since gone is not kept until the next machines' look.
/// Only a file this part wrote from the machines
/// ([`write_targets_from_machines`], its mark beside it) is written, the
/// mark first as there; a file written by hand or a pairing is left as it
/// is, as are the other targets and the lamp target's machine. Nothing is
/// written with no targets file, no lamp target, no engine of the lamp's,
/// or the engine already the default. A change writes the lamp's folder
/// guidance for the default too.
pub fn lamp_target_to_default(targets: &Path, side: &LampSide) -> io::Result<Written> {
    let said = |changed: bool, said: &str| {
        Ok(Written {
            changed,
            said: said.into(),
        })
    };
    let Some(default) = lamp_default(side) else {
        return said(false, "the lamp has no engine: its target is left as it is");
    };
    let present = match fs::read(targets) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return said(false, "no task targets: the lamp's target is not written");
        }
        Err(error) => return Err(error),
    };
    let mark = written_mark(targets);
    let marked = match fs::read_to_string(&mark) {
        Ok(text) => text.lines().map(str::to_owned).collect::<Vec<_>>(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    if !marked.contains(&sha256_hex(&present)) {
        return said(
            false,
            "the targets file was not written from the machines; the lamp's target is left as it is",
        );
    }
    let mut current = read_targets(targets)?;
    match current.get_mut(LAMP_TARGET) {
        None => return said(false, "no lamp target: nothing to write"),
        Some(lamp) if lamp.engine == default => {
            return said(false, "the lamp's target is on its default engine already");
        }
        Some(lamp) => lamp.engine = default,
    }
    let mut bytes =
        serde_json::to_vec(&json!({"version":1,"targets":current})).map_err(io::Error::other)?;
    bytes.push(b'\n');
    let new = sha256_hex(&bytes);
    write_atomically(
        &mark,
        format!("{}\n{new}\n", sha256_hex(&present)).as_bytes(),
    )?;
    write_atomically(targets, &bytes)?;
    write_atomically(&mark, format!("{new}\n").as_bytes())?;
    make_lamp_folder(&side.home, default);
    Ok(Written {
        changed: true,
        said: format!(
            "no app choice: the lamp's target written on its default engine, {}",
            default.argument()
        ),
    })
}

/// [`lamp_target_to_default`], with one journal line when it wrote or
/// failed.
fn lamp_target_defaulted(targets: &Path, side: &LampSide) {
    match lamp_target_to_default(targets, side) {
        Ok(written) if written.changed => eprintln!("tasks: {}", written.said),
        Ok(_) => {}
        Err(error) => eprintln!("tasks: the lamp's target not written on its default: {error}"),
    }
}

/// The file in the tasks folder where the owner's choice of the lamp's
/// default engine in the app is kept (#6492): `{"version":1,"engine":
/// "hermes"}`. Read at start; the lamp's reset wipes it with the folder.
pub const ENGINE_DEFAULT_FILE: &str = "engine-default.json";

/// The engine the app chose, from [`ENGINE_DEFAULT_FILE`] (#6492): None
/// when the file is missing, not valid, or names another engine.
pub fn read_engine_default(file: &Path) -> Option<EngineKind> {
    let bytes = fs::read(file).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    if value.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    engine_named(value.get("engine")?.as_str()?)
}

/// The engine Harness names `name` (#6492): any lamp-tasks hands work to
/// (`hermes`, `openclaw`, `claude`, `codex`, …), as Harness spells it. None
/// for a name Harness starts with no task ([`lamp_engine_offered`]).
pub fn engine_named(name: &str) -> Option<EngineKind> {
    serde_json::from_value(Value::String(name.to_owned())).ok()
}

/// An app engine-default refusal (#6492): the engine is not one of the
/// lamp's engines now ([`lamp_order`]): Harness doesn't report it installed
/// here, it takes no task, or its switch is off.
pub const ENGINE_NOT_INSTALLED: &str = "engine_not_installed";

/// The app's engine-default operations (#6492), on the app's route only:
/// `app_engine_default` keeps the choice in `file` and uses it at once;
/// `app_engine_default_state` says the default now. Either answers
/// `{"default":<engine or null>,"chosen_in_app":<bool>,"gateway":
/// "switching"|"ready","gateway_at_unix_ms"?:<ms>}`: `gateway` is the agent
/// switch's state (`direct::gateway_said`), `switching` from the moment the
/// default changed until the new default's gateway answers ready, and
/// while that gateway is down or still starting (#9210);
/// `gateway_at_unix_ms`, with `switching` only, since when. A choice that
/// changes the default runs the switch at once (`direct::switch_check`):
/// the old agent's running tasks end, told as stopped.
pub fn app_engine_default_operation(
    request: &Request,
    side: Option<&LampSide>,
    file: &Path,
) -> Result<Value, EngineError> {
    if let Request::AppEngineDefault { engine } = request {
        if engine.trim().is_empty() {
            return Err(EngineError {
                code: crate::engine::ENGINE_UNKNOWN,
                message: "No engine was named.",
            });
        }
        let (side, engine) = side
            .zip(engine_named(engine))
            .filter(|(side, engine)| lamp_order(side).contains(engine))
            .ok_or(EngineError {
                code: ENGINE_NOT_INSTALLED,
                message: "That engine is not installed on this lamp, or is switched off.",
            })?;
        let body = serde_json::to_vec(&json!({"version":1,"engine":engine.argument()}))
            .map_err(|_| engine_default_unsaved())?;
        write_atomically(file, &body).map_err(|error| {
            eprintln!(
                "tasks: the app's default engine could not be kept: {}",
                error.kind()
            );
            engine_default_unsaved()
        })?;
        if let Ok(mut app) = side.app.lock() {
            *app = Some(engine);
        }
        eprintln!(
            "tasks: the lamp's default engine is {} (chosen in the app)",
            engine.argument()
        );
        // The owner's switch rule, at once rather than at the main loop's
        // next look, so this answer already says `switching`.
        crate::direct::switch_check();
    }
    let default = side.and_then(|side| lamp_order(side).first().copied());
    let chosen_in_app = side
        .and_then(LampSide::app_choice)
        .is_some_and(|app| Some(app) == default);
    let (gateway, since) = crate::direct::gateway_said();
    let mut said = json!({
        "default": default.map(EngineKind::argument),
        "chosen_in_app": chosen_in_app,
        "gateway": gateway,
    });
    if let Some(since) = since {
        said["gateway_at_unix_ms"] = since.into();
    }
    Ok(said)
}

/// The person's default agent on a computer paired through Harness
/// (#8697), kept in the tasks folder beside [`ENGINE_DEFAULT_FILE`] as
/// `{"version":1,"computer":"office","agent":"hermes"}`, apart from the
/// lamp's own default engine, which it never changes.
pub const REMOTE_DEFAULT_FILE: &str = "remote-default.json";

/// Most bytes of a computer's alias kept as a remote default (#8697).
const MOST_REMOTE_ALIAS_BYTES: usize = 64;

/// The remote default kept in `file` (#8697): None when it is missing, not
/// valid, or names an engine Harness doesn't know. The computer is not
/// checked against the targets here (they may not be read yet): one no
/// longer paired is said unreachable by the voice, never moved elsewhere.
pub fn read_remote_default(file: &Path) -> Option<crate::engine::RemoteDefault> {
    let value: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    if value.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let computer = value.get("computer")?.as_str()?.trim();
    if computer.is_empty() || computer.len() > MOST_REMOTE_ALIAS_BYTES || computer == LAMP_TARGET {
        return None;
    }
    Some(crate::engine::RemoteDefault {
        computer: computer.to_owned(),
        agent: engine_named(value.get("agent")?.as_str()?)?,
    })
}

fn remote_default_unsaved() -> EngineError {
    EngineError {
        code: "remote_default_unsaved",
        message: "The default agent on that computer could not be kept.",
    }
}

/// The voice's remote-default operations (#8697), on its route only:
/// `remote_default` keeps an agent on a paired computer as the person's
/// default for work, `remote_default_clear` goes back to the lamp's own
/// agent. Either answers `{"remote_default":{"computer":..,"agent":..}}`,
/// null once cleared. The lamp's own default engine
/// ([`ENGINE_DEFAULT_FILE`]), its gateway and its order are never touched.
pub fn remote_default_operation<P: crate::engine::Persistence>(
    request: &Request,
    engine: &mut Engine<P>,
    file: &Path,
) -> Result<Value, EngineError> {
    match request {
        Request::RemoteDefault { computer, agent } => {
            let remote = engine.remote_default_for(computer, agent)?;
            let body = serde_json::to_vec(&json!({
                "version": 1,
                "computer": remote.computer,
                "agent": remote.agent.argument(),
            }))
            .map_err(|_| remote_default_unsaved())?;
            write_atomically(file, &body).map_err(|error| {
                eprintln!(
                    "tasks: the default agent on a computer could not be kept: {}",
                    error.kind()
                );
                remote_default_unsaved()
            })?;
            eprintln!(
                "tasks: the default agent is {} on a computer paired through Harness (#8697)",
                remote.agent.argument()
            );
            engine.set_remote_default(Some(remote));
        }
        Request::RemoteDefaultClear {} => {
            match fs::remove_file(file) {
                Ok(()) => eprintln!("tasks: the default agent is the lamp's own again (#8697)"),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    eprintln!(
                        "tasks: the default agent on a computer could not be cleared: {}",
                        error.kind()
                    );
                    return Err(remote_default_unsaved());
                }
            }
            engine.set_remote_default(None);
        }
        _ => {}
    }
    Ok(json!({
        "remote_default": engine.remote_default().map(|remote| {
            json!({"computer": remote.computer, "agent": remote.agent.argument()})
        }),
    }))
}

/// The one session's turn for the store (#7246): the spoken task holding
/// the pane released once the store has its answer; then [`pane_turn`].
fn one_session_holds(
    one: &crate::one_session::OneSession,
    engine: &Engine<Store>,
    launching: Option<&str>,
    backing_off: bool,
    now: &ClockSample,
) -> bool {
    // Held until its answer is told, not only read (#7258's P1-a): the
    // next turn joined to the pane takes the store's place of this one.
    if let Some(id) = one.spoken_holder()
        && engine.launch_told(&id, now)
    {
        one.count_answer(engine.launch_answer(&id).unwrap_or_default());
        if engine.launch_answered(&id) {
            one.release(&id);
        } else {
            // Cancelled, or an ask no one answered: the pane closed and
            // its conversation deleted before the next turn.
            one.release_unanswered(&id);
        }
    } else if let Some(id) = one.spoken_holder()
        && engine.launch_asking_past(&id, now)
    {
        // Asking past the bound (Heron's P1 on #7258): closed `--now` and
        // its conversation deleted, as one ended unanswered.
        one.release_unanswered(&id);
    }
    pane_turn(one, &engine.queued_launches(), launching, backing_off)
}

/// How long a spoken task waits for the lamp's pane on the tasks-harness
/// worker, which serves every hand-over and read (#7246, the
/// Reviewer-lead's #5 on #7258); past it, it is put back ([`put_back`]).
const SPOKEN_PANE_WAIT: Duration = Duration::from_secs(5);
/// How long a spoken task put back waits before the pane is tried again.
const PANE_RETRY: Duration = Duration::from_secs(2);

/// Whether a spoken task's launch into the lamp's pane, answered `busy`
/// (the pane not free within [`SPOKEN_PANE_WAIT`], lamp-tasks' stop, or no
/// fresh pane, which the one-session thread opens or rotates), is put back
/// in the queue rather than failed: nothing was typed. A spoken task is
/// never refused for a full queue. One already queued for the pane's whole
/// wait ([`crate::one_session::QUEUE_WAIT`]) fails as before.
fn put_back(result: &LaunchOutcome, queued_for: Duration) -> bool {
    matches!(result, LaunchOutcome::NotSent { code } if code == "busy")
        && queued_for < crate::one_session::QUEUE_WAIT
}

/// The spoken tasks for the pane told to it, in order: `launching`, the one
/// handed to the tasks-harness worker and not answered yet, first, then the
/// store's queued ones. Whether the next launch is one of them and must
/// wait: one is launching, one was put back a moment ago (`backing_off`),
/// the pane is held, or no fresh pane is open (the one-session thread
/// opens or rotates it). A spoken task waits for the pane here, queued in the store and
/// told its place, never on the worker, which serves every hand-over and
/// read (the Reviewer-lead's #5 on #7258): it is handed over only with the
/// pane free, and stays first in the pane's queue until its launch is
/// answered, so no skill run takes the pane before the worker types its
/// words, and the worker's turn is had at once.
fn pane_turn(
    one: &crate::one_session::OneSession,
    queued: &[&Launch],
    launching: Option<&str>,
    backing_off: bool,
) -> bool {
    let next_is_spoken = queued
        .first()
        .is_some_and(|launch| crate::one_session::for_the_pane(one, launch).is_some());
    // One that found the pane not up past its bound (#7895) does not wait
    // for the pane: handed over next, to end `one_session_not_started`.
    let spent = queued
        .first()
        .is_some_and(|launch| one.not_up_spent(&launch.name));
    one.set_spoken_queue(
        launching
            .map(str::to_owned)
            .into_iter()
            .chain(
                queued
                    .iter()
                    .filter(|launch| crate::one_session::for_the_pane(one, launch).is_some())
                    .map(|launch| launch.name.clone()),
            )
            .collect(),
    );
    next_is_spoken
        && (launching.is_some()
            || backing_off
            || (!spent && (!one.free() || !one.has_fresh_pane())))
}

/// [`place_wait`]'s answer for the next launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlaceWait {
    /// Not one for the lamp's pane whose place is unknown: on as usual.
    Go,
    /// Held in the queue until the lamp's place is known.
    Hold,
    /// Held for `cap` already: fails `busy`, with no `harness new`.
    GiveUp,
}

/// Whether the next launch waits for OpenClaw's Gateway (#8105, the first
/// builder's (b)): with `LAMP_OPENCLAW_GATEWAY_BY_DEFAULT` on (lamp-update
/// asking, [`crate::gateway::update_asking`]) a launch on OpenClaw while
/// its Gateway doesn't answer is held in the queue, marking it wanted so
/// lamp-update starts it, at most `cap`, then given up; the store's loop
/// and the Harness thread go on meanwhile. Off, or another engine: on as
/// usual, the launch's own 60 s wait as before. `answers` is the port's
/// last look; `held` the task held and since when. A launch for OpenClaw
/// on the lamp while it is not the lamp's default is never held (nor marked
/// wanted): lamp-update runs only the default's gateway, so it goes on to
/// the worker, which refuses it at once ([`crate::direct::not_default_for`]).
pub(crate) fn gateway_wait(
    next: Option<&Launch>,
    asking: crate::gateway::Asking,
    answers: impl FnOnce() -> bool,
    held: &mut Option<(String, Instant)>,
    now: Instant,
    cap: Duration,
) -> PlaceWait {
    use crate::gateway::Asking;
    let Some(next) = next.filter(|next| {
        asking != Asking::No
            && next.target.engine == EngineKind::Openclaw
            && next.target.project != MACHINES_PROJECT
            && crate::direct::not_default_for(next).is_none()
    }) else {
        if let Some((name, _)) = held.take() {
            eprintln!("tasks: {name}: held for OpenClaw's gateway no longer");
        }
        return PlaceWait::Go;
    };
    crate::gateway::mark_wanted();
    if answers() {
        match held.take() {
            Some((name, since)) if name == next.name => eprintln!(
                "tasks: {name}: OpenClaw's gateway serves after {} s; sent",
                now.saturating_duration_since(since).as_secs()
            ),
            Some((name, _)) => eprintln!("tasks: {name}: held for OpenClaw's gateway no longer"),
            None => {}
        }
        return PlaceWait::Go;
    }
    match held {
        Some((name, since)) if *name == next.name => {
            if now.saturating_duration_since(*since) < cap {
                return PlaceWait::Hold;
            }
            // `held` is cleared by the caller once the give-up is written,
            // so a tick with a launch in flight gives up on the next one.
            PlaceWait::GiveUp
        }
        _ => {
            if let Some((name, _)) = held.take() {
                eprintln!("tasks: {name}: held for OpenClaw's gateway no longer");
            }
            eprintln!(
                "tasks: {}: held until OpenClaw's gateway answers (at most {} s)",
                next.name,
                cap.as_secs()
            );
            *held = Some((next.name.clone(), now));
            PlaceWait::Hold
        }
    }
}

/// Whether the next launch waits for the lamp's place (H5 on #7258):
/// one that may be for the lamp's pane while its place is not known yet
/// (just after start, or Harness's daemon down; signed in or out alike,
/// as Harness gives a signed-out lamp its own machine, #6407) is held in
/// the queue, never sent the per-run way, a second session. Journaled once
/// a task; held for `cap` (the queue's wait), it gives up. `held` is the
/// task held and since when.
fn place_wait(
    one: &crate::one_session::OneSession,
    next: Option<&Launch>,
    held: &mut Option<(String, Instant)>,
    now: Instant,
    cap: Duration,
) -> PlaceWait {
    let Some(next) = next.filter(|next| one.waits_for_place(next)) else {
        if let Some((name, _)) = held.take() {
            eprintln!("tasks: {name}: the lamp's place is known; held no longer");
        }
        return PlaceWait::Go;
    };
    match held {
        Some((name, since)) if *name == next.name => {
            if now.saturating_duration_since(*since) < cap {
                return PlaceWait::Hold;
            }
            eprintln!(
                "tasks: {}: the lamp's place not known in {} min; busy",
                next.name,
                cap.as_secs() / 60
            );
            *held = None;
            PlaceWait::GiveUp
        }
        _ => {
            eprintln!(
                "tasks: {}: held until the lamp's place is known (at most {} min)",
                next.name,
                cap.as_secs() / 60
            );
            *held = Some((next.name.clone(), now));
            PlaceWait::Hold
        }
    }
}

fn engine_default_unsaved() -> EngineError {
    EngineError {
        code: "engine_default_unsaved",
        message: "The lamp's default engine could not be kept.",
    }
}

/// Where lamp-update puts each of the lamp's own engines for Harness, by
/// its name: on `lampos`'s `PATH`, as Harness finds them
/// (`lamp_update::hermes_install::WRAPPER`, `/usr/local/bin/hermes`;
/// `lamp_update::openclaw_install::WRAPPER`, `/usr/local/bin/openclaw`).
pub const LAMP_ENGINES_BIN: &str = "/usr/local/bin";

/// The first of the lamp's engines in [`lamp_order`] (switched on, the one
/// [`LAMP_ENGINE`] chooses first, OpenClaw left out while the Harness here
/// is too old for it) whose program is where Harness finds it
/// ([`LampSide::bin`]): an executable file named as Harness names the
/// engine (#6407). None when none is.
fn lamp_engine_here(side: &LampSide) -> Option<EngineKind> {
    lamp_order(side)
        .into_iter()
        .find(|engine| installed_here(side, *engine))
}

/// Whether `engine`'s program is where Harness finds it on the lamp
/// ([`LampSide::bin`]): an executable file by the engine's name (#6407),
/// and, with [`LampSide::wrapped`], a wrapper lamp-update wrote
/// ([`lamp_update_wrote`], #6506).
/// Whether `engine`, if it is one of the lamp's direct engines (Codex,
/// Claude Code with their direct switch on, [`LampSide::direct`]), has
/// lamp-update's namespaced wrapper (`crate::direct::fenced_here`, #9646,
/// #9647): a plain one is never offered as the lamp's default, since its
/// direct session takes no turn through it. Any other engine: `true`.
fn direct_fenced(side: &LampSide, engine: EngineKind) -> bool {
    !side.direct.contains(&engine) || crate::direct::fenced_here(engine)
}

fn installed_here(side: &LampSide, engine: EngineKind) -> bool {
    let program = side.bin.join(engine.argument());
    fs::metadata(&program)
        .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
        && (!side.wrapped || lamp_update_wrote(&program))
}

/// The line every wrapper lamp-update writes for an engine on the lamp
/// carries (`lamp_update::hermes_install::WRAPPER_TEXT`,
/// `lamp_update::openclaw_install::WRAPPER_TEXT`, #6506), in its first
/// lines.
pub const LAMP_WRAPPER_MARK: &str = "Written by lamp-update.";

/// Whether `program` is a wrapper lamp-update wrote: [`LAMP_WRAPPER_MARK`]
/// in its first 512 bytes (#6506). An engine's own program, or any other
/// file put there by hand, is not.
fn lamp_update_wrote(program: &Path) -> bool {
    let mut head = Vec::with_capacity(512);
    fs::File::open(program)
        .and_then(|file| file.take(512).read_to_end(&mut head))
        .is_ok_and(|_| {
            head.windows(LAMP_WRAPPER_MARK.len())
                .any(|window| window == LAMP_WRAPPER_MARK.as_bytes())
        })
}

/// The switch for the lamp's own Hermes (#5978), in lamp-tasks' unit.
pub const HERMES_ON_LAMP: &str = "LAMP_HERMES_ON_LAMP";

/// Whether [`HERMES_ON_LAMP`] is on: `on` exactly. Unset, `off` or any
/// other value is off, and work naming no machine goes to a computer as
/// before the switch.
pub fn hermes_on_lamp(value: Option<&str>) -> bool {
    value == Some("on")
}

/// The switch for the lamp's own OpenClaw (#6226), in lamp-tasks' unit,
/// read as [`HERMES_ON_LAMP`] is: `on` exactly.
pub const OPENCLAW_ON_LAMP: &str = "LAMP_OPENCLAW_ON_LAMP";

/// Whether [`OPENCLAW_ON_LAMP`] is on: `on` exactly.
pub fn openclaw_on_lamp(value: Option<&str>) -> bool {
    value == Some("on")
}

/// Which engine the lamp's own target runs (#6226): `openclaw` or
/// `hermes`; unset, or any other value, puts `hermes` first. The other is
/// used when the chosen one is switched off or not installed.
///
/// Hermes first by default is the lead's decision (#6498, back from
/// #6226's OpenClaw): Hermes is the lamp's target while it is installed,
/// else OpenClaw, which stays installed beside it ([`lamp_order`]). No
/// memory floor is checked (#6226: every lamp has 6 GB). `openclaw`
/// always puts OpenClaw first.
///
/// Since #6492 it may name any engine Harness reports on the lamp
/// ([`LampSide::chosen`]): that one is the default while it is among the
/// lamp's engines ([`lamp_order`]), after the owner's choice in the app.
pub const LAMP_ENGINE: &str = "LAMP_LAMP_ENGINE";

/// The lamp's engines in the order [`LAMP_ENGINE`]'s `chosen` gives, each
/// only with its switch on (`hermes`, `openclaw`: the switches' values).
pub fn lamp_engines(
    hermes: Option<&str>,
    openclaw: Option<&str>,
    chosen: Option<&str>,
) -> Vec<EngineKind> {
    let order = if chosen == Some("openclaw") {
        [EngineKind::Openclaw, EngineKind::Hermes]
    } else {
        [EngineKind::Hermes, EngineKind::Openclaw]
    };
    order
        .into_iter()
        .filter(|engine| match engine {
            EngineKind::Hermes => hermes_on_lamp(hermes),
            _ => openclaw_on_lamp(openclaw),
        })
        .collect()
}

/// [`SetUpLater::lamp`] from [`HERMES_ON_LAMP`]'s and [`OPENCLAW_ON_LAMP`]'s
/// values, [`LAMP_ENGINE`]'s `chosen`, and `lampos`'s (Harness's) `home`:
/// `None`, the lamp no target, unless a switch is on and there is a home.
pub fn lamp_side(
    hermes: Option<&str>,
    openclaw: Option<&str>,
    chosen: Option<&str>,
    home: Option<PathBuf>,
) -> Option<LampSide> {
    let order = lamp_engines(hermes, openclaw, chosen);
    (!order.is_empty())
        .then_some(home)
        .flatten()
        .map(|home| LampSide {
            chosen: chosen.and_then(lamp_engine_offered),
            wrapped: true,
            ..LampSide::with_order(home, order)
        })
}

/// `serve --targets-from-machines` asks Harness for the machines once in
/// this many looks: every five minutes on a lamp.
pub const MACHINES_EVERY_LOOKS: u32 = 5;
/// The folder each written target names on the person's computer: today's
/// on lamp-4ace (`docs/tasks.md`). Harness makes it on the first hand-over
/// to each computer, asked as `--new lamp-tasks` ([`HarnessSwitches::apply`],
/// #5541); one Harness still refuses for it is said with `serve
/// --folder-missing` (#2840).
pub const MACHINES_PROJECT: &str = "~/harnesses/lamp-tasks";
/// `LAMP_HERMES_ON_LAMP` (#5978): the alias of the lamp's own machine as a
/// target, with Hermes, and the folder it works in there. Never a
/// computer's alias: a computer whose name makes `lamp` is `lamp-2`.
pub const LAMP_TARGET: &str = "lamp";
/// Hermes' own settings, `HERMES_HOME`, as Harness finds its sessions by
/// it too (openharness `config/env.ts`, `engines/hermes/home.ts`): outside
/// `lampos`'s home, apart from Harness's sign-in and lamp-cloud's
/// credentials.
pub const HERMES_HOME: &str = "/var/lib/lampos-hermes/.hermes";
/// The lamp's own work folder, under `lampos`'s (Harness's) home, beside
/// the computers' [`MACHINES_PROJECT`].
pub const LAMP_PROJECT: &str = "~/harnesses/lamp-tasks/lamp";
/// lamp-cloud's loopback forwarder for Hermes' DeepSeek
/// (`lamp_cloud::hermes_llm::PORT`), OpenClaw's too (#6226).
pub const HERMES_FORWARDER_PORT: u16 = 7741;
/// OpenClaw's own state, `OPENCLAW_STATE_DIR` (#6226), as Harness finds its
/// sessions by it too: lamp-update's install, outside `lampos`'s home.
pub const OPENCLAW_STATE_DIR: &str = "/var/lib/lampos-openclaw/state";

/// How often `serve --set-up-later` looks at the targets and the sign-in.
pub const SET_UP_LOOK_EVERY: Duration = Duration::from_secs(60);

/// An operator-owned file selects targets; a model supplies only an alias.
/// Read once as the part starts, and again when it changes with `serve
/// --set-up-later`. Existing tasks retain their original target.
pub fn read_targets(path: &Path) -> io::Result<BTreeMap<String, Target>> {
    read_targets_or_newer(path)?.map_err(|version| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("targets were written for a newer build (version {version})"),
        )
    })
}

/// [`read_targets`], or the `version` of targets written for a newer build:
/// a `version` above 1, or a field this build does not know. They stay
/// strict, since a later field may narrow what a task may do and passing
/// over it would hand work over more widely than the person set; but the
/// part can run with hand-overs off and say why (#1505). A file that is
/// not a targets file at all is refused as before.
pub fn read_targets_or_newer(path: &Path) -> io::Result<Result<BTreeMap<String, Target>, u32>> {
    fn unique_targets<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<String, Target>, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = BTreeMap<String, Target>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("unique target aliases")
            }
            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                mut access: M,
            ) -> Result<Self::Value, M::Error> {
                let mut values = BTreeMap::new();
                while let Some((name, target)) = access.next_entry::<String, Target>()? {
                    if values.insert(name, target).is_some() {
                        return Err(serde::de::Error::custom("duplicate target alias"));
                    }
                    if values.len() > 8 {
                        return Err(serde::de::Error::custom("too many targets"));
                    }
                }
                Ok(values)
            }
        }
        deserializer.deserialize_map(Visitor)
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Document {
        version: u32,
        #[serde(deserialize_with = "unique_targets")]
        targets: BTreeMap<String, Target>,
    }
    if !path.is_absolute() {
        return Err(invalid("targets path must be absolute"));
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(at(path))?;
    let metadata = file.metadata().map_err(at(path))?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.mode() & 0o7777 != 0o600
        || metadata.len() > 16_384
    {
        return Err(invalid(
            "targets must be an owned unlinked 0600 regular file at most 16384 bytes",
        ));
    }
    let mut bytes = Vec::new();
    file.take(16_385).read_to_end(&mut bytes)?;
    if bytes.len() > 16_384 {
        return Err(invalid("targets file grew beyond its bound"));
    }
    let newer = |version: u64| u32::try_from(version).unwrap_or(u32::MAX);
    // Read strictly from the bytes first: a duplicate alias is refused
    // there, which a `Value` would hide by keeping the last.
    let document: Document = match serde_json::from_slice::<Document>(&bytes) {
        Ok(document) if document.version > 1 => return Ok(Err(document.version)),
        Ok(document) => document,
        // Not this build's: a newer `version`, or a field this build does
        // not know in version 1. Anything else is not a targets file.
        Err(error) => {
            let version = serde_json::from_slice::<serde_json::Value>(&bytes)
                .ok()
                .and_then(|value| value.get("version").and_then(serde_json::Value::as_u64));
            return match version {
                Some(version) if version > 1 => Ok(Err(newer(version))),
                // serde's own words for a field or an engine this build
                // does not know; if they change, every such file reads as
                // not a targets file again, as before, and
                // `targets_for_a_newer_build_are_told_apart_and_never_read`
                // fails.
                Some(1)
                    if error.to_string().starts_with("unknown field")
                        || error.to_string().starts_with("unknown variant") =>
                {
                    Ok(Err(1))
                }
                _ => Err(invalid("invalid targets JSON")),
            };
        }
    };
    if document.version != 1 || document.targets.is_empty() || document.targets.len() > 8 {
        return Err(invalid("targets requires version 1 and 1..8 aliases"));
    }
    for (name, target) in &document.targets {
        if name.is_empty()
            || name.len() > 40
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(invalid("invalid target alias"));
        }
        target
            .validate()
            .map_err(|_| invalid("invalid configured target"))?;
    }
    Ok(Ok(document.targets))
}

/// Harness's `machines engines`, asked beside the adapter's one lane
/// (`serve --engines-from-machines`, #5199): one computer at a time, never
/// on a hand-over's way.
pub trait EnginesLane: Send + Sync + 'static {
    /// Every engine `machine_id` says it has, as it says now.
    fn engines(&self, machine_id: &str) -> Result<Vec<EngineRow>, String>;
}
impl EnginesLane for Cli {
    fn engines(&self, machine_id: &str) -> Result<Vec<EngineRow>, String> {
        Cli::engines(self, machine_id)
    }
}

/// Harness's own `wait`, held beside the adapter's one lane (`serve
/// --push-wait`): several may run at once, one a machine.
pub trait WaitLane: Send + Sync + 'static {
    /// Held until one of `agents` on `machine_id` ends, or until its time
    /// passes (none ended), or `cancel` is set (`cancelled`).
    fn wait(
        &self,
        machine_id: &str,
        agents: &[String],
        cancel: &AtomicBool,
    ) -> Result<Vec<Ended>, String>;
}
impl WaitLane for Cli {
    fn wait(
        &self,
        machine_id: &str,
        agents: &[String],
        cancel: &AtomicBool,
    ) -> Result<Vec<Ended>, String> {
        Cli::wait(self, machine_id, agents, cancel)
    }
}

/// Looks at a session the person named (#6274, [`Cli::look_session`]),
/// beside the adapter's one lane: a look lists sessions for seconds, and
/// never waits behind a hand-over or holds one up.
pub trait SessionLane: Send + Sync + 'static {
    /// How the session the person named on `target`'s computer stands;
    /// with `join`, open to them (one stopped reopened under the resume
    /// switch). `Err` with why not, never a guess.
    fn look_session(
        &self,
        target: &Target,
        session: &str,
        join: bool,
    ) -> Result<SessionSeen, String>;
}
impl SessionLane for Cli {
    fn look_session(
        &self,
        target: &Target,
        session: &str,
        join: bool,
    ) -> Result<SessionSeen, String> {
        Cli::look_session(self, target, session, join)
    }
}

/// No Harness behind the part (`serve --set-up-later`): every look is
/// `no_harness`, as every hand-over is.
struct NoSessions;
impl SessionLane for NoSessions {
    fn look_session(&self, _: &Target, _: &str, _: bool) -> Result<SessionSeen, String> {
        Err("no_harness".into())
    }
}

pub trait Adapter: Send + 'static {
    fn launch(&self, launch: &Launch) -> LaunchOutcome;
    /// The lamp's OpenClaw Gateway (#6226), started before an OpenClaw
    /// launch and stopped once idle; none when the adapter has none.
    fn openclaw_gateway(&self) -> Option<crate::gateway::Gateway> {
        None
    }
    fn observe(&self, machine_id: &str, agent_id: &str) -> Result<Observation, String>;
    /// Every harness on one machine (`harness ps`), for progress. Asked only
    /// with `serve --progress`; an adapter without it says so.
    fn status(&self, machine_id: &str) -> Result<Vec<Listed>, String> {
        let _ = machine_id;
        Err("unsupported".into())
    }
    /// Every harness on one machine with its name, folder, state and last
    /// activity (`harness ps`), to settle a start that timed out (#8170).
    /// An adapter without it says so, and such a start stays unsure.
    /// `cancel` ends the read early, as `cancelled`: a launch waits behind
    /// it for no longer than that.
    fn started(&self, machine_id: &str, cancel: &AtomicBool) -> Result<Vec<Started>, String> {
        let _ = (machine_id, cancel);
        Err("unsupported".into())
    }
    /// A lane for `wait`, apart from this adapter's own (`serve
    /// --push-wait`); none when the adapter has no such thing.
    fn wait_lane(&self) -> Option<Arc<dyn WaitLane>> {
        None
    }
    /// A lane for `watch`, apart from this adapter's own (`serve
    /// --push-watch`); none when the adapter has no such thing.
    fn watch_lane(&self) -> Option<Arc<dyn WatchLane>> {
        None
    }
    /// A lane for `machines engines`, apart from this adapter's own
    /// (`serve --engines-from-machines`); none when it has no such thing.
    fn engines_lane(&self) -> Option<Arc<dyn EnginesLane>> {
        None
    }
    /// A lane for looks at a named session (#6274), apart from this
    /// adapter's own; none when the adapter has no such thing, and then a
    /// look is refused `unsupported`.
    fn session_lane(&self) -> Option<Arc<dyn SessionLane>> {
        None
    }
    /// Close a harness this lamp started, its result told (#1390). An
    /// adapter without it says so, and nothing is closed.
    fn close(&self, machine_id: &str, agent_id: &str) -> Result<Closed, String> {
        let _ = (machine_id, agent_id);
        Err("unsupported".into())
    }
    /// The read just before a close ([`close_told`]), which may take longer
    /// than any other read (`harness::CLOSE_READ_TIMEOUT`). An adapter
    /// without a bound of its own reads as [`Adapter::observe`] does.
    fn observe_to_close(&self, machine_id: &str, agent_id: &str) -> Result<Observation, String> {
        self.observe(machine_id, agent_id)
    }
    /// [`Adapter::close`], given only `within`: what is left of the close's
    /// budget (`harness::CLOSE_BUDGET`) after its read. An adapter with no
    /// bounds of its own closes as [`Adapter::close`] does.
    fn close_within(
        &self,
        machine_id: &str,
        agent_id: &str,
        within: Duration,
    ) -> Result<Closed, String> {
        let _ = within;
        self.close(machine_id, agent_id)
    }
    /// Whether Harness is signed in to the person's account (`serve
    /// --set-up-later`). An adapter without it says so.
    fn signed_in(&self) -> Result<SignIn, String> {
        Err("unsupported".into())
    }
    /// [`Adapter::signed_in`], with this computer's own id when Harness
    /// names one (#6407): the id work is started under while signed out.
    /// An adapter without it names none.
    fn signed_in_here(&self) -> Result<(SignIn, Option<String>), String> {
        self.signed_in().map(|sign_in| (sign_in, None))
    }
    /// The machines on the person's account (`serve
    /// --targets-from-machines`). An adapter without it says so.
    fn machines(&self) -> Result<Vec<AccountMachine>, String> {
        Err("unsupported".into())
    }
    /// There is no Harness program behind this adapter (`serve
    /// --set-up-later`): every hand-over is refused, with why.
    fn absent(&self) -> bool {
        false
    }
    /// What starts Harness's sign-in by a spoken code (`serve
    /// --sign-in-by-code`), apart from this adapter's lane: a sign-in waits
    /// minutes on a person. None when the adapter has no such thing.
    fn sign_in_starter(&self) -> Option<Starter> {
        None
    }
    /// Start Harness's daemon (`harness start`), once a sign-in by code has
    /// succeeded: the sign-in stops it, and its user service doesn't start
    /// it again (openharness#1463). An adapter without it says so.
    fn start_daemon(&self) -> Result<(), String> {
        Err("unsupported".into())
    }
    /// Whether Harness's daemon is to be started again once at this start:
    /// its env file got other words while it ran (#5978). None without it.
    fn restart_wanted(&self) -> bool {
        false
    }
    /// Start Harness's daemon again (`harness start --restart`), once, when
    /// [`Self::restart_wanted`] and no task is busy. An adapter without it
    /// says so.
    fn restart_daemon(&self) -> Result<(), String> {
        Err("unsupported".into())
    }
}
impl Adapter for Cli {
    fn wait_lane(&self) -> Option<Arc<dyn WaitLane>> {
        match self.lane() {
            Ok(lane) => Some(Arc::new(lane)),
            Err(error) => {
                eprintln!("tasks: no lane for wait: {error}");
                None
            }
        }
    }
    fn watch_lane(&self) -> Option<Arc<dyn WatchLane>> {
        match self.lane() {
            Ok(lane) => Some(Arc::new(CliWatch(lane))),
            Err(error) => {
                eprintln!("tasks: no lane for watch: {error}");
                None
            }
        }
    }
    fn engines_lane(&self) -> Option<Arc<dyn EnginesLane>> {
        match self.lane() {
            Ok(lane) => Some(Arc::new(lane)),
            Err(error) => {
                eprintln!("tasks: no lane for the computers' engines: {error}");
                None
            }
        }
    }
    fn session_lane(&self) -> Option<Arc<dyn SessionLane>> {
        match Cli::session_lane(self) {
            Ok(lane) => Some(Arc::new(lane)),
            Err(error) => {
                eprintln!("tasks: no lane for looks at a named session: {error}");
                None
            }
        }
    }
    fn launch(&self, launch: &Launch) -> LaunchOutcome {
        Cli::launch(self, launch)
    }
    fn openclaw_gateway(&self) -> Option<crate::gateway::Gateway> {
        Cli::openclaw_gateway(self)
    }
    fn observe(&self, machine_id: &str, agent_id: &str) -> Result<Observation, String> {
        Cli::observe(self, machine_id, agent_id)
    }
    fn status(&self, machine_id: &str) -> Result<Vec<Listed>, String> {
        Cli::status(self, machine_id)
    }
    fn started(&self, machine_id: &str, cancel: &AtomicBool) -> Result<Vec<Started>, String> {
        Cli::started(self, machine_id, cancel)
    }
    fn close(&self, machine_id: &str, agent_id: &str) -> Result<Closed, String> {
        Cli::close(self, machine_id, agent_id)
    }
    fn observe_to_close(&self, machine_id: &str, agent_id: &str) -> Result<Observation, String> {
        Cli::observe_to_close(self, machine_id, agent_id)
    }
    fn close_within(
        &self,
        machine_id: &str,
        agent_id: &str,
        within: Duration,
    ) -> Result<Closed, String> {
        Cli::close_within(self, machine_id, agent_id, within)
    }
    fn signed_in(&self) -> Result<SignIn, String> {
        Cli::signed_in(self)
    }
    fn signed_in_here(&self) -> Result<(SignIn, Option<String>), String> {
        Cli::signed_in_here(self)
    }
    fn machines(&self) -> Result<Vec<AccountMachine>, String> {
        Cli::machines(self)
    }
    fn sign_in_starter(&self) -> Option<Starter> {
        match self.lane() {
            Ok(lane) => Some(Box::new(move |method| lane.sign_in(method))),
            Err(error) => {
                eprintln!("tasks: no lane for the sign-in: {error}");
                None
            }
        }
    }
    fn start_daemon(&self) -> Result<(), String> {
        Cli::start_daemon(self)
    }
    fn restart_wanted(&self) -> bool {
        Cli::restart_wanted(self)
    }
    fn restart_daemon(&self) -> Result<(), String> {
        Cli::restart_daemon(self)
    }
}

/// The production adapter: Harness's CLI, or, with `serve --set-up-later`
/// and no program at `--harness`, nothing to hand over with. Harness put on
/// later is used once the part starts again. With
/// `LAMP_TASKS_OPENCLAW_DIRECT` or `LAMP_TASKS_HERMES_DIRECT` on,
/// [`Production::Direct`] routes the lamp's own turns of that engine to its
/// gateway (`crate::direct`) and every other call to the backend inside
/// (Harness, or the other engine's direct session around Harness), so
/// callers stay engine-neutral.
enum Production {
    Cli(Box<Cli>),
    Absent,
    Direct(Arc<crate::direct::Direct>, Box<Production>),
}
impl Production {
    /// Wrapped in one [`Production::Direct`] per direct session on.
    fn routed(self) -> Self {
        crate::direct::lamps()
            .into_iter()
            .fold(self, |inside, direct| {
                Self::Direct(direct, Box::new(inside))
            })
    }
}
impl Adapter for Production {
    fn wait_lane(&self) -> Option<Arc<dyn WaitLane>> {
        match self {
            Self::Cli(cli) => Adapter::wait_lane(&**cli),
            Self::Absent => None,
            Self::Direct(_, harness) => harness.wait_lane(),
        }
    }
    fn watch_lane(&self) -> Option<Arc<dyn WatchLane>> {
        match self {
            Self::Cli(cli) => Adapter::watch_lane(&**cli),
            Self::Absent => None,
            Self::Direct(_, harness) => harness.watch_lane(),
        }
    }
    fn engines_lane(&self) -> Option<Arc<dyn EnginesLane>> {
        match self {
            Self::Cli(cli) => Adapter::engines_lane(&**cli),
            Self::Absent => None,
            Self::Direct(_, harness) => harness.engines_lane(),
        }
    }
    fn openclaw_gateway(&self) -> Option<crate::gateway::Gateway> {
        match self {
            Self::Cli(cli) => Adapter::openclaw_gateway(&**cli),
            Self::Absent => None,
            // The lamp's OpenClaw is waited for as its kept session finds
            // it, never by a port probe.
            Self::Direct(direct, _) if direct.engine() == EngineKind::Openclaw => {
                Some(direct.gateway(crate::gateway::READY_WITHIN))
            }
            Self::Direct(_, inside) => inside.openclaw_gateway(),
        }
    }
    fn session_lane(&self) -> Option<Arc<dyn SessionLane>> {
        match self {
            Self::Cli(cli) => Adapter::session_lane(&**cli),
            Self::Absent => Some(Arc::new(NoSessions)),
            Self::Direct(_, harness) => harness.session_lane(),
        }
    }
    fn launch(&self, launch: &Launch) -> LaunchOutcome {
        match self {
            // A spoken task for the lamp's one session (#7246) into its
            // pane; else, or when the pane can't take it, its own `new`.
            Self::Cli(cli) => crate::one_session::LAMP
                .get()
                .and_then(|one| crate::one_session::spoken_launch(one, &**cli, launch))
                .unwrap_or_else(|| cli.launch(launch)),
            Self::Absent => LaunchOutcome::NotSent {
                code: "no_harness".into(),
            },
            // A task for the lamp's own engine straight into its gateway's
            // kept session.
            Self::Direct(direct, harness) => direct
                .spoken_launch(launch)
                .unwrap_or_else(|| harness.launch(launch)),
        }
    }
    fn observe(&self, machine_id: &str, agent_id: &str) -> Result<Observation, String> {
        match self {
            Self::Cli(cli) => cli.observe(machine_id, agent_id),
            Self::Absent => Err("no_harness".into()),
            // A direct turn is read from its own run, never from Harness.
            Self::Direct(direct, harness) => direct
                .observe(agent_id)
                .map_or_else(|| harness.observe(machine_id, agent_id), Ok),
        }
    }
    fn status(&self, machine_id: &str) -> Result<Vec<Listed>, String> {
        match self {
            Self::Cli(cli) => cli.status(machine_id),
            Self::Absent => Err("no_harness".into()),
            // The direct turns beside Harness's own rows, each its own agent.
            Self::Direct(direct, harness) => {
                let ours = direct.listed_on(machine_id);
                match harness.status(machine_id) {
                    Ok(mut rows) => {
                        rows.extend(ours);
                        Ok(rows)
                    }
                    // Harness's `ps` failed: the direct turns still read.
                    Err(_) if !ours.is_empty() => Ok(ours),
                    Err(code) => Err(code),
                }
            }
        }
    }
    fn started(&self, machine_id: &str, cancel: &AtomicBool) -> Result<Vec<Started>, String> {
        match self {
            Self::Cli(cli) => cli.started(machine_id, cancel),
            Self::Absent => Err("no_harness".into()),
            // A start is looked for among Harness's own launches; a direct
            // turn is never one of them.
            Self::Direct(_, harness) => harness.started(machine_id, cancel),
        }
    }
    fn close(&self, machine_id: &str, agent_id: &str) -> Result<Closed, String> {
        match self {
            Self::Cli(cli) => cli.close(machine_id, agent_id),
            Self::Absent => Err("no_harness".into()),
            // A direct turn has no harness to close: one still going is
            // cancelled on the gateway, an ended one is gone.
            Self::Direct(direct, _) if direct.owns(agent_id) => {
                direct.cancel(agent_id);
                Ok(Closed::Gone)
            }
            Self::Direct(_, harness) => harness.close(machine_id, agent_id),
        }
    }
    fn observe_to_close(&self, machine_id: &str, agent_id: &str) -> Result<Observation, String> {
        match self {
            Self::Cli(cli) => cli.observe_to_close(machine_id, agent_id),
            Self::Absent => Err("no_harness".into()),
            Self::Direct(direct, harness) => direct
                .observe(agent_id)
                .map_or_else(|| harness.observe_to_close(machine_id, agent_id), Ok),
        }
    }
    fn close_within(
        &self,
        machine_id: &str,
        agent_id: &str,
        within: Duration,
    ) -> Result<Closed, String> {
        match self {
            Self::Cli(cli) => cli.close_within(machine_id, agent_id, within),
            Self::Absent => Err("no_harness".into()),
            Self::Direct(direct, _) if direct.owns(agent_id) => {
                direct.cancel(agent_id);
                Ok(Closed::Gone)
            }
            Self::Direct(_, harness) => harness.close_within(machine_id, agent_id, within),
        }
    }
    fn signed_in(&self) -> Result<SignIn, String> {
        match self {
            Self::Cli(cli) => cli.signed_in(),
            Self::Absent => Err("no_harness".into()),
            Self::Direct(_, harness) => harness.signed_in(),
        }
    }
    fn signed_in_here(&self) -> Result<(SignIn, Option<String>), String> {
        match self {
            Self::Cli(cli) => cli.signed_in_here(),
            Self::Absent => Err("no_harness".into()),
            Self::Direct(_, harness) => harness.signed_in_here(),
        }
    }
    fn machines(&self) -> Result<Vec<AccountMachine>, String> {
        match self {
            Self::Cli(cli) => cli.machines(),
            Self::Absent => Err("no_harness".into()),
            Self::Direct(_, harness) => harness.machines(),
        }
    }
    fn absent(&self) -> bool {
        match self {
            Self::Direct(_, harness) => harness.absent(),
            other => matches!(other, Self::Absent),
        }
    }
    fn sign_in_starter(&self) -> Option<Starter> {
        match self {
            Self::Cli(cli) => Adapter::sign_in_starter(&**cli),
            Self::Absent => Some(Box::new(|_| Err("no_harness".into()))),
            Self::Direct(_, harness) => harness.sign_in_starter(),
        }
    }
    fn start_daemon(&self) -> Result<(), String> {
        match self {
            Self::Cli(cli) => Adapter::start_daemon(&**cli),
            Self::Absent => Err("no_harness".into()),
            Self::Direct(_, harness) => harness.start_daemon(),
        }
    }
    fn restart_wanted(&self) -> bool {
        match self {
            Self::Cli(cli) => Adapter::restart_wanted(&**cli),
            Self::Absent => false,
            Self::Direct(_, harness) => harness.restart_wanted(),
        }
    }
    fn restart_daemon(&self) -> Result<(), String> {
        match self {
            Self::Cli(cli) => Adapter::restart_daemon(&**cli),
            Self::Absent => Err("no_harness".into()),
            Self::Direct(_, harness) => harness.restart_daemon(),
        }
    }
}

/// Read the agent, then close it only if it is still idle on the very turn
/// the lamp told (#1390): the same answer to the same asked text. Anything
/// else is the person going on with it at the computer, and it is left to
/// them; one already stopped or failed has nothing to close.
///
/// The read is its own (`Adapter::observe_to_close`), given longer than any
/// other read: on a lamp on 3 Nov `show` against the person's Mac took 16 to
/// 39 s, every read before a close ran out at the 10 s `read_timeout`, and
/// no harness was closed. It is never skipped for an earlier read (a held
/// `wait` or `ps` saying idle): the person may have typed into the harness
/// since, and only a read just before the close says it is still the turn
/// the lamp told. A read that fails, its time run out among them, is no
/// idle agent: the close fails with `observe_<code>` (`observe_timeout`),
/// and the engine tries it again a minute later, read first again, no more
/// than [`CLOSE_TRIES`] times in all. Read and close share one
/// [`CLOSE_BUDGET`], so the job lane is held no longer than one launch.
/// An agent idle with background commands still running (Harness 0.6.52,
/// #5689), found by the read or by Harness refusing the close, is not done:
/// `observe_background_commands` or `close_background_commands`, tried
/// again the same way without counting as a try.
fn close_told(adapter: &impl Adapter, job: &CloseJob) -> Result<Closed, String> {
    // A direct OpenClaw task whose run is gone here has no harness: never
    // asked of Harness (`show`, `close`). One still here is the adapter's
    // (cancelled on the gateway, no Harness either).
    if crate::direct::lamp_path(&job.engine.bus_name(), &job.machine_id, &job.agent_id)
        && crate::direct::lamp_owns(&job.agent_id).is_none()
    {
        return Ok(Closed::Gone);
    }
    let began = Instant::now();
    let now = adapter
        .observe_to_close(&job.machine_id, &job.agent_id)
        .map_err(|code| format!("observe_{code}"))?;
    if matches!(now.state.as_str(), "stopped" | "failed") {
        return Ok(Closed::Gone);
    }
    if now.state != "idle" || now.answer != job.answer || now.ask != job.asked {
        return Ok(Closed::Left);
    }
    adapter.close_within(
        &job.machine_id,
        &job.agent_id,
        CLOSE_BUDGET.saturating_sub(began.elapsed()),
    )
}

/// How one look settles a start that timed out (#8170,
/// [`crate::start_check`]), or `None` to look again: `listed`, its machine's
/// `ps`; `index`, the sessions the lamp started or typed into
/// ([`crate::session_index`]), known as no part of this start;
/// `looked_for_ms`, how long this boot has looked for it (its age when
/// another boot ended it).
///
/// It is looked for by its own name for [`START_WINDOW_MS`] from its end
/// (the first builder's 04:16 ruling on #8240):
/// - By the lamp's own name for it, at any time: started, and closed once
///   told.
/// - Two of its name: not sure.
/// - Otherwise, a list read or not, it is looked for again until the window
///   has passed. Then, with nothing that could be it, not started; with a
///   row that could be it titled ([`Pick::Maybe`]), or a list not read, or
///   in another boot (its end not dated, Twelve's HOLD item 2), not sure,
///   never "not started".
fn start_settled(
    job: &CheckJob,
    listed: Result<Vec<Started>, String>,
    index: &BTreeMap<String, Vec<crate::session_index::Indexed>>,
    looked_for_ms: u64,
) -> Option<StartSettled> {
    let age = job.ended_ago_ms.unwrap_or(looked_for_ms);
    let over = age >= START_WINDOW_MS;
    let Ok(rows) = listed else {
        return over.then_some(StartSettled::Unsure);
    };
    let mut known: BTreeSet<String> = job.known.iter().cloned().collect();
    known.extend(
        index
            .get(&job.launch.target.machine_id)
            .into_iter()
            .flatten()
            .map(|entry| entry.id.clone()),
    );
    match crate::start_check::pick(&rows, &job.launch, &known) {
        Pick::Named(agent_id) => Some(StartSettled::Started { agent_id }),
        Pick::Two => Some(StartSettled::Unsure),
        _ if !over => None,
        Pick::None if job.ended_ago_ms.is_some() => Some(StartSettled::NotStarted),
        Pick::Maybe | Pick::None => Some(StartSettled::Unsure),
    }
}

/// The journal's line for a start that timed out, settled (#8170): never
/// its words, its folder or a harness's name.
fn check_line(job: &CheckJob, settled: &StartSettled) -> String {
    let how = match settled {
        StartSettled::Started { .. } => {
            "found by the lamp's own name for it: followed, and closed once told"
        }
        StartSettled::NotStarted => {
            "not listed on its computer by the bound: not started, never sent again"
        }
        StartSettled::Unsure => {
            "not sure it started (not by its name, with a harness there that could be it, its end not dated, or its computer's list not read): none taken, never sent again"
        }
    };
    format!(
        "tasks: task {}: the start that timed out is {how}",
        job.task_id
    )
}

/// The journal's line for one close: which task's harness, which try of
/// [`CLOSE_TRIES`], and how it went. The last try failing says so, and that
/// the harness is left open on the computer: it is never asked again. A
/// try the engine doesn't count (`uncounted`, #5689) says background
/// commands still run.
fn close_line(job: &CloseJob, result: &Result<Closed, String>, uncounted: bool) -> String {
    let id = job.task_id;
    let tries = job.tries;
    match result {
        Err(code) if uncounted => format!(
            "tasks: closing task {id}'s harness: try {tries} not done ({code}); \
             background commands still run, tried again in a minute, read first"
        ),
        Err(code) if tries >= CLOSE_TRIES => format!(
            "tasks: closing task {id}'s harness: try {tries} of {CLOSE_TRIES} failed ({code}); \
             giving up, the harness is left open"
        ),
        Err(code) => format!(
            "tasks: closing task {id}'s harness: try {tries} of {CLOSE_TRIES} failed ({code}); \
             tried again in a minute, read first"
        ),
        Ok(closed) => format!("tasks: closing task {id}'s harness: try {tries}: {closed:?}"),
    }
}

/// The one unit that may use the app's route (#5379).
pub const APP_CALLER_UNIT: &str = "lamp-cloud.service";

/// Whether a caller the kernel named may use the app's route (#5379):
/// only [`APP_CALLER_UNIT`] run as `own_uid`, the part's own user. The
/// socket is that user's, so any unit run as it could connect; a caller
/// whose unit can't be read, or none named, is refused.
pub fn app_caller_may(caller: Option<&Caller>, own_uid: u32) -> bool {
    caller.is_some_and(|caller| {
        caller.uid == own_uid && caller.unit.as_deref() == Some(APP_CALLER_UNIT)
    })
}

/// The units that may read the lamp's default engine on the app's socket
/// besides lamp-cloud (#8105): lamp-update, which keeps OpenClaw's gateway
/// to the lamp's agent, and its install one-shot (lamp-update-harness),
/// whose OpenClaw cutover asks the same before it swaps the package tree
/// under a running gateway.
pub const UPDATE_CALLER_UNITS: [&str; 2] = ["lamp-update.service", "lamp-update-harness.service"];

/// The switch that lets a paired computer start a task on the lamp's own
/// agent through lamp-control (`agent.task`, the hackathon's brain op):
/// `on` exactly; anything else, unset too, is off and the route is not
/// there.
pub const COMPUTER_TASKS: &str = "LAMP_TASKS_COMPUTER_TASKS";

/// Whether a value of [`COMPUTER_TASKS`] turns it on.
pub fn computer_tasks_on(value: Option<&str>) -> bool {
    value == Some("on")
}

/// A virtual lamp on a developer's desk (lamp-sim's `--tasks`): lamp-control runs there as the developer, in no
/// systemd unit of its own, so `same-user` takes any caller run as lamp-tasks' own user. The product's unit never sets it.
pub const COMPUTER_CALLER: &str = "LAMP_TASKS_COMPUTER_CALLER";

/// The one unit that may start a computer's task (`agent.task`).
pub const COMPUTER_CALLER_UNIT: &str = "lamp-control.service";

/// Whether a caller the kernel named is lamp-control's door: run as
/// `own_uid` (lamp-tasks' own user, `lampos`) and [`COMPUTER_CALLER_UNIT`].
/// lamp-control checks the computer's `agent` grant before it asks.
pub fn computer_caller_may(caller: Option<&Caller>, own_uid: u32) -> bool {
    caller.is_some_and(|caller| {
        caller.uid == own_uid && caller.unit.as_deref() == Some(COMPUTER_CALLER_UNIT)
    })
}

/// What lamp-control's route may ask: the reads a start needs, `prepare`,
/// and `confirm` of what it prepared (the engine's own checks: the exact
/// digest, this session, not expired). Nothing of the voice's or the app's.
pub fn computer_may(request: &Request) -> bool {
    matches!(
        request,
        Request::Status {}
            | Request::Targets {}
            | Request::GetTask { .. }
            | Request::GetObservation { .. }
            | Request::GetProgress { .. }
            | Request::Prepare { .. }
            | Request::Confirm { .. }
    )
}

/// The most tasks lamp-control's route prepared and may still confirm.
const COMPUTER_PREPARED_MOST: usize = 64;
/// The most tasks it confirmed whose observations it may still read.
const COMPUTER_STARTED_MOST: usize = 256;

/// The tasks lamp-control's route prepared and has not confirmed, the
/// newest [`COMPUTER_PREPARED_MOST`]: its trusted `confirm` is taken only
/// for one of them, never for a spoken task or a skill's awaiting the
/// person's yes (Seventh's P3 on #9130). The tasks it confirmed are kept
/// too, the newest [`COMPUTER_STARTED_MOST`]: it reads an observation (the
/// agent's final reply, for the computer's `task.done`) only of those,
/// never of a spoken task's or a skill's.
#[derive(Default)]
pub struct ComputerPrepared(
    std::collections::VecDeque<u64>,
    std::collections::VecDeque<u64>,
);

impl ComputerPrepared {
    /// Whether lamp-control's route may ask `request`: a `confirm` only of
    /// a task it prepared, an observation only of one it confirmed.
    pub fn may(&self, request: &Request) -> bool {
        match request {
            Request::Confirm { id, .. } => self.0.contains(id),
            Request::GetObservation { id, .. } => self.1.contains(id),
            _ => true,
        }
    }

    /// The engine's answer to lamp-control's `request`: a task it prepared
    /// is kept, a confirmed one let go. A `replayed` request (the last
    /// mutation's exact retry, [`crate::engine::Engine::replays`]) prepared
    /// nothing here: its receipt may be the voice's prepare, which this
    /// route never confirms (the Reviewer's P3 on #9130).
    pub fn answered<E>(&mut self, request: &Request, answer: &Result<Value, E>, replayed: bool) {
        match (request, answer) {
            (Request::Prepare { .. }, Ok(_)) if replayed => {}
            (Request::Prepare { .. }, Ok(with)) => {
                if let Some(id) = with["id"].as_u64() {
                    self.0.push_back(id);
                    while self.0.len() > COMPUTER_PREPARED_MOST {
                        self.0.pop_front();
                    }
                }
            }
            (Request::Confirm { id, .. }, Ok(_)) => {
                self.0.retain(|kept| kept != id);
                if !self.1.contains(id) {
                    self.1.push_back(*id);
                    while self.1.len() > COMPUTER_STARTED_MOST {
                        self.1.pop_front();
                    }
                }
            }
            _ => {}
        }
    }
}

/// Whether a caller the kernel named is lamp-update (#8105): root, and one
/// of [`UPDATE_CALLER_UNITS`]. Such a caller gets only the read of the
/// lamp's default engine (`app_engine_default_state`), never the app's
/// sign-in or its choice; any other caller stays refused.
pub fn update_caller_may(caller: Option<&Caller>) -> bool {
    caller.is_some_and(|caller| {
        caller.uid == 0
            && caller
                .unit
                .as_deref()
                .is_some_and(|unit| UPDATE_CALLER_UNITS.contains(&unit))
    })
}

/// What a request on the read-only route may be (#8105): the lamp's
/// default engine read, nothing else.
pub fn update_read_may(request: &Request) -> bool {
    matches!(request, Request::AppEngineDefaultState {})
}

/// [`app_caller_may`] with this process's own uid: the part's check on a
/// lamp ([`Config::app_caller`]).
pub fn app_caller_is_lamp_cloud(caller: Option<&Caller>) -> bool {
    app_caller_may(caller, rustix::process::geteuid().as_raw())
}

/// The journal's words for a caller the app's route refused: its pid,
/// uid and unit, never anything it sent.
fn refused_caller(caller: Option<&Caller>) -> String {
    match caller {
        Some(caller) => format!(
            "pid {} (uid {}, unit {})",
            caller.pid,
            caller.uid,
            caller.unit.as_deref().unwrap_or("none")
        ),
        None => "a caller the kernel did not name".into(),
    }
}

/// Which socket a request came on: the public one, the voice's trusted
/// one, or the owner's app's (`--app-socket`, #5198). Each route's
/// authority is its socket's, never a field in the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Public,
    Voice,
    App,
    /// lamp-update's read of the lamp's default engine on the app's socket
    /// (#8105, [`update_caller_may`]): `app_engine_default_state` alone.
    UpdateRead,
    /// lamp-control's door on the app's socket, for a paired computer the
    /// owner granted `agent` (`LAMP_TASKS_COMPUTER_TASKS=on`,
    /// [`computer_caller_may`]): a task prepared on it may be confirmed
    /// there, the owner's grant standing for the spoken yes; nothing else
    /// trusted ([`computer_may`]).
    Computer,
}

struct Work {
    request: Request,
    route: Route,
    deadline: Instant,
    response: SyncSender<Result<Value, EngineError>>,
}
#[derive(Clone)]
struct Report {
    updated: Instant,
    summary: Value,
    requests: u64,
    cli_busy: bool,
    /// With `--progress`: the newest status and its number, to publish
    /// once, and how the reads have gone.
    status: Option<(u64, Arc<TaskStatus>)>,
    reads: Option<Reads>,
    /// With `serve --set-up-later`: what was last found.
    set_up: Option<SetUp>,
    /// The tasks watched now, for their steps ([`crate::steps::wanted`]:
    /// lamp-peek's monitor flag there, or `LAMP_TASKS_STEPS=on`).
    watched: Vec<Watched>,
    /// Their prompts as handed over, by task number, for each one's step 0
    /// (#9211); empty while steps are not read.
    prompts: BTreeMap<u64, String>,
}
/// What `serve --set-up-later` last found.
#[derive(Clone, Copy, Default)]
struct SetUp {
    /// The targets file changed and is not valid: the targets before it
    /// are kept.
    targets_invalid: bool,
    /// Harness's sign-in, as last read; let go after
    /// [`SIGN_IN_FAILED_READS`] failed reads in a row.
    sign_in: Option<SignIn>,
    /// A read of the sign-in has answered in this run (whether its daemon
    /// was started at this start, #5379, is decided once).
    sign_in_answered: bool,
    /// Failed reads of the sign-in since the last that answered.
    sign_in_failures: u32,
    /// The lamp's own target names this computer's own id (#6407): work
    /// goes to the lamp's engine signed out, and only the computers need
    /// the sign-in.
    here: bool,
}

/// Failed reads of Harness's sign-in in a row after which what was last read
/// is let go: three looks, about three minutes on a lamp. Before, a sign-out
/// followed by failing reads kept `yes` on `status` until a restart (#5488
/// follow-up); one failed read still says nothing about the account.
const SIGN_IN_FAILED_READS: u32 = 3;

impl SetUp {
    /// A read of Harness's sign-in that answered: kept, and the failures
    /// counted from naught again.
    fn sign_in_read(&mut self, sign_in: SignIn) {
        // What a skill's run reads at its start (#6685 PR 3), never asked there.
        crate::skill_task::harness_sign_in_read(Some(sign_in));
        self.sign_in = Some(sign_in);
        self.sign_in_answered = true;
        self.sign_in_failures = 0;
    }

    /// A read of Harness's sign-in that failed: what was last read is kept
    /// until [`SIGN_IN_FAILED_READS`] fail in a row, then let go, so
    /// `status` says no `signed_in` (not known) until a read answers again.
    /// True when it is let go.
    fn sign_in_not_read(&mut self) -> bool {
        self.sign_in_failures = self.sign_in_failures.saturating_add(1);
        let let_go = self.sign_in_failures >= SIGN_IN_FAILED_READS && self.sign_in.take().is_some();
        if let_go {
            crate::skill_task::harness_sign_in_read(None);
        }
        let_go
    }
}
/// The owner's own daemon start on the process's [`DaemonGate`]: marked
/// while one is due or its job is in flight, and let go when the owner
/// ends, however it ends.
struct OwnerGate {
    gate: &'static DaemonGate,
    marked: bool,
    in_flight: bool,
}
impl OwnerGate {
    fn show(&mut self, due: bool) {
        let now = due || self.in_flight;
        self.gate.starting(&mut self.marked, now);
    }
}
impl Drop for OwnerGate {
    fn drop(&mut self) {
        self.gate.starting(&mut self.marked, false);
    }
}
enum Job {
    Launch(LaunchJob),
    Observe(ObservationJob),
    Status(String),
    Close(CloseJob),
    /// A start that timed out, looked for on its computer (#8170).
    /// With the flag that makes it yield: set once a launch is queued, it
    /// ends the `ps` at once, as `cancelled` (#8170).
    Check(CheckJob, Arc<AtomicBool>),
    SignIn,
    Machines,
    /// `harness start` at a part's start (#5379, #6407), or `harness start
    /// --restart` after a sign-in by code (`true`, #7019).
    StartDaemon(bool),
    /// `harness start --restart` once, its env file changed (#5978).
    RestartDaemon,
}
/// The journal's line for one read of a task's agent (#8240): its task
/// number, the agent's state or the error's kind, and how long `show` took.
/// Only Harness's own words for a state or a code are said; anything else
/// is `other`, so nothing the agent wrote reaches the journal.
fn observe_line(job: &ObservationJob, result: Result<&str, &str>, took_ms: u128) -> String {
    let word = |value: &str| {
        if !value.is_empty()
            && value.len() <= 40
            && value
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        {
            value.to_owned()
        } else {
            "other".to_owned()
        }
    };
    match result {
        Ok(state) => format!(
            "tasks: read of task {} found it {} in {took_ms} ms",
            job.task_id,
            word(state)
        ),
        Err(code) => format!(
            "tasks: read of task {} failed ({}) after {took_ms} ms",
            job.task_id,
            word(code)
        ),
    }
}

enum Outcome {
    /// A launch's task id, its label, and how it went.
    Launch(u64, String, LaunchOutcome),
    /// A read, how it went, and how long `show` took in ms.
    Observe(ObservationJob, Result<Observation, String>, u128),
    Status(String, Result<Vec<Listed>, String>),
    Close(CloseJob, Result<Closed, String>),
    Check(CheckJob, Result<Vec<Started>, String>),
    SignIn(Result<(SignIn, Option<String>), String>),
    Machines(Result<Vec<AccountMachine>, String>),
    StartDaemon(bool, Result<(), String>),
    RestartDaemon(Result<(), String>),
}
pub(crate) struct Binding {
    path: PathBuf,
    dev: u64,
    ino: u64,
    _lock: File,
}

struct StopOnDrop(Arc<AtomicBool>);
impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

impl Drop for Binding {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.file_type().is_socket() && m.dev() == self.dev && m.ino() == self.ino)
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

pub(crate) fn bind(path: &Path) -> io::Result<(UnixListener, Binding)> {
    if !path.is_absolute() || path.as_os_str().len() > lamp_bus::MOST_SOCKET_PATH_BYTES {
        return Err(invalid(
            "socket path must be absolute and at most 103 bytes",
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| invalid("socket needs a parent"))?;
    if !parent.exists() {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(parent)
            .map_err(at(parent))?;
    }
    let parent_meta = fs::symlink_metadata(parent).map_err(at(parent))?;
    if !parent_meta.is_dir()
        || parent_meta.permissions().mode() & 0o077 != 0
        || parent_meta.uid() != rustix::process::geteuid().as_raw()
    {
        return Err(invalid(
            "socket parent must be a private directory owned by this user",
        ));
    }
    let lock_path = path.with_extension("lock");
    if let Ok(m) = fs::symlink_metadata(&lock_path)
        && (!m.is_file()
            || m.nlink() != 1
            || m.uid() != parent_meta.uid()
            || m.permissions().mode() & 0o077 != 0)
    {
        return Err(invalid("unsafe socket lock"));
    }
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(&lock_path)
        .map_err(at(&lock_path))?;
    lock.try_lock().map_err(io::Error::other)?;
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_socket() && m.uid() == parent_meta.uid() => {
            // A lock protects cooperating owners; a live non-cooperating socket
            // is preserved too. Private parents exclude other users' races.
            let descriptor = rustix::net::socket(
                rustix::net::AddressFamily::UNIX,
                rustix::net::SocketType::STREAM,
                None,
            )?;
            rustix::io::fcntl_setfd(&descriptor, rustix::io::FdFlags::CLOEXEC)?;
            let probe = UnixStream::from(descriptor);
            probe.set_nonblocking(true)?;
            let address = rustix::net::SocketAddrUnix::new(path)?;
            match rustix::net::connect(&probe, &address).map_err(io::Error::from) {
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        "socket already answers",
                    ));
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
                    ) =>
                {
                    fs::remove_file(path)?
                }
                Err(e) => return Err(e),
            }
        }
        Ok(_) => return Err(invalid("existing socket path is not an owned socket")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    let metadata = fs::symlink_metadata(path)?;
    Ok((
        listener,
        Binding {
            path: path.into(),
            dev: metadata.dev(),
            ino: metadata.ino(),
            _lock: lock,
        },
    ))
}

/// How often the owner looks again for a store kept aside (#1505).
const LOOK_ASIDE_EVERY: Duration = Duration::from_secs(60);

/// The owner's switches: `serve --watch`, `--progress`, the `wait` lane
/// (`--push-wait`), `--close-told`, `--set-up-later` and what starts a
/// sign-in (`--sign-in-by-code`), and the `watch` lane (`--push-watch`).
type Switches = (
    bool,
    bool,
    Option<Arc<dyn WaitLane>>,
    Option<Arc<dyn WatchLane>>,
    bool,
    Option<SetUpLater>,
    Option<Starter>,
    // [`Config::daemon_retry_after`].
    Duration,
    // The lane for the computers' engines (`--engines-from-machines`).
    Option<Arc<dyn EnginesLane>>,
    // Harness's daemon to be started again once ([`Adapter::restart_wanted`]).
    bool,
    // The lane for looks at a named session (#6274).
    Option<Arc<dyn SessionLane>>,
);

/// The most looks at a named session kept at once (#6274, [`Looks`]): the
/// voice makes one at a time, and polls it.
const MOST_LOOKS: usize = 4;

/// How long a look's answer is kept for the voice to read (#6274): longer
/// than [`crate::harness::LOOK_BOUND`] and the voice's wait after it.
const LOOK_KEPT: Duration = Duration::from_secs(60);

/// A look's answer once its thread has one.
type LookSlot = Arc<Mutex<Option<Result<SessionSeen, String>>>>;

/// Looks at a named session (#6274, `{"op":"session"}` on the voice's
/// route): a request answers at once, as every request must within its
/// 1.1 s, while the look itself lists the person's sessions for seconds on
/// a thread of its own ([`SessionLane`]). The voice asks again with the
/// same `look` until it is `done`. At most [`MOST_LOOKS`], each kept
/// [`LOOK_KEPT`].
struct Looks {
    lane: Option<Arc<dyn SessionLane>>,
    kept: Vec<(String, Instant, LookSlot)>,
}

impl Looks {
    fn new(lane: Option<Arc<dyn SessionLane>>) -> Self {
        Self {
            lane,
            kept: Vec::new(),
        }
    }

    /// The look `look`: begun on its first ask for `target` (`None`: no
    /// such target), and how it stands on each after.
    fn ask(
        &mut self,
        look: &str,
        target: Option<&Target>,
        session: &str,
        join: bool,
    ) -> Result<Value, EngineError> {
        let refused = |code, message| Err(EngineError { code, message });
        if look.is_empty()
            || look.len() > 96
            || !look
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return refused(
                "bad_request",
                "A look needs an id of letters, digits, - and _.",
            );
        }
        self.kept.retain(|(_, at, _)| at.elapsed() < LOOK_KEPT);
        if let Some((_, _, slot)) = self.kept.iter().find(|(id, ..)| id == look) {
            let answer = slot.lock().ok().and_then(|answer| answer.clone());
            return Ok(match answer {
                None => json!({"look":look,"done":false}),
                Some(Ok(found)) => json!({"look":look,"done":true,"found":found}),
                Some(Err(code)) => json!({"look":look,"done":true,"code":code}),
            });
        }
        let Some(lane) = self.lane.clone() else {
            return refused("unsupported", "This part has no looks at a named session.");
        };
        let Some(target) = target.cloned() else {
            return refused("target", "No task target has that alias.");
        };
        if self.kept.len() >= MOST_LOOKS {
            let finished = self
                .kept
                .iter()
                .position(|(_, _, slot)| slot.lock().ok().is_some_and(|answer| answer.is_some()));
            match finished {
                Some(at) => {
                    self.kept.remove(at);
                }
                None => {
                    return refused(
                        "busy",
                        "Too many looks are under way; this one did not start.",
                    );
                }
            }
        }
        let slot: LookSlot = Arc::new(Mutex::new(None));
        let filled = slot.clone();
        let session = session.to_owned();
        let begun = thread::Builder::new()
            .name("tasks-session-look".into())
            .spawn(move || {
                let found = lane.look_session(&target, &session, join);
                if let Ok(mut answer) = filled.lock() {
                    *answer = Some(found);
                }
            });
        if begun.is_err() {
            return refused("busy", "The look could not start.");
        }
        self.kept.push((look.to_owned(), Instant::now(), slot));
        Ok(json!({"look":look,"done":false}))
    }
}

fn owner<C: Clock>(
    mut engine: Engine<Store>,
    clock: C,
    incoming: Receiver<Work>,
    (jobs, outcomes): (SyncSender<Job>, Receiver<Outcome>),
    current: Arc<Mutex<Report>>,
    // When to stop, and the file keeping the newest sign-in id (#5198).
    // And the index of the sessions the lamp started (#6274), and the
    // app's choice of the lamp's default engine (#6492).
    (stop, sign_in_ids, session_index, engine_default): (
        Arc<AtomicBool>,
        PathBuf,
        PathBuf,
        PathBuf,
    ),
    (
        watch,
        progress,
        lane,
        watch_lane,
        close_told,
        set_up_later,
        mut sign_in_starter,
        daemon_retry_after,
        engines_lane,
        mut restart_due,
        session_lane,
    ): Switches,
) -> io::Result<()> {
    let mut looks = Looks::new(session_lane);
    // The direct tasks whose person's stop is under way, by task id: one
    // stop per task in flight (the Reviewer-lead's P2 on #8996).
    let stopping: Arc<Mutex<BTreeSet<u64>>> = Arc::new(Mutex::new(BTreeSet::new()));
    // The owner's last "forget everything" (#7930), kept beside the store:
    // the tasks it held are never on the work records again.
    let forgotten_file = session_index.with_file_name(crate::works::FORGOTTEN_FILE);
    let mut forgotten = crate::works::Forgotten::load(&forgotten_file);
    // The person's default agent on a computer (#8697), as kept beside the
    // app's choice of the lamp's own default engine, which it never changes.
    let remote_default_file = engine_default.with_file_name(REMOTE_DEFAULT_FILE);
    if let Some(remote) = read_remote_default(&remote_default_file) {
        eprintln!(
            "tasks: the default agent is {} on a computer paired through Harness",
            remote.agent.argument()
        );
        engine.set_remote_default(Some(remote));
    }
    // The app's choice of the lamp's default engine (#6492), as kept.
    let lamp = set_up_later.as_ref().and_then(|later| later.lamp.clone());
    // A direct session other than OpenClaw's takes work only while its
    // engine is the lamp's default, read live (#8431).
    if let Some(side) = lamp.clone() {
        crate::direct::set_lamp_default(move || lamp_order(&side).first().copied());
    }
    if let Some(side) = lamp.as_ref()
        && let Some(chosen) = read_engine_default(&engine_default)
        && let Ok(mut app) = side.app.lock()
    {
        eprintln!(
            "tasks: the lamp's default engine chosen in the app: {}",
            chosen.argument()
        );
        *app = Some(chosen);
    }
    // No app choice kept (#7019: none made, or its file removed before
    // this start): the lamp's target is written on the lamp's default now,
    // not left on an engine from a choice since gone until the first
    // machines' look, which may be late or time out.
    if let (Some(later), Some(side)) = (set_up_later.as_ref(), lamp.as_ref())
        && side.app_choice().is_none()
    {
        lamp_target_defaulted(&later.targets, side);
    }
    let mut requests = 0u64;
    let mut computer_prepared = ComputerPrepared::default();
    let mut busy = false;
    // The spoken task for the lamp's pane handed to the worker (#7246):
    // its id and launch name, until its launch is answered.
    let mut pane_launch: Option<(u64, String, Instant)> = None;
    // A spoken task the pane could not take within its short wait on the
    // worker is put back in the queue (#7246): when it was first handed
    // over (its whole wait stays within the queue's), and when the pane is
    // tried again.
    let mut pane_first: Option<(u64, Instant)> = None;
    let mut pane_retry_at: Option<Instant> = None;
    // The hand-over held for the lamp's place (H5 on #7258): its name and
    // since when, bounded by the queue's wait.
    let mut place_held: Option<(String, Instant)> = None;
    let mut gateway_held: Option<(String, Instant)> = None;
    // Each start being checked (#8170) and when it was last looked for, on
    // the boot clock: in memory only, so a start looks at once again.
    let mut checked: BTreeMap<u64, u64> = BTreeMap::new();
    // ...and when this boot first looked for it (its age, when another
    // boot ended it).
    let mut check_first: BTreeMap<u64, u64> = BTreeMap::new();
    // The yield flag of the check on the worker, while one is there.
    let mut check_yield: Option<Arc<AtomicBool>> = None;
    // Declared before `waits`, so dropped after it, but still before the
    // engine: every `watch` child is killed and reaped when the owner ends,
    // however it ends.
    let mut follows = Follows::new(watch_lane);
    let mut waits = Waits::new(lane);
    // The direct tasks already read at their run's end
    // (`Engine::push_direct_ended`).
    let mut direct_pushed = std::collections::BTreeSet::new();
    // Progress lives here, beside the engine, and only in memory: what an
    // agent says while it works is not part of the durable record.
    // Each run counts changes afresh, and says which run it is.
    let mut tracker = progress.then(|| Tracker::started(unix_ms()));
    // "Tasks now" (#4342), beside it and in memory only too: each task's
    // last step outlives the tracker's line, which goes when the watch
    // lets the task go.
    let mut tasks_now = progress.then(TasksNow::new);
    // The work records (#7930, [`crate::works`]): the store's tasks on
    // them brought up to date at most this often, and before each read.
    let mut works_due = Instant::now();
    let mut status: Option<(u64, Arc<TaskStatus>)> = None;
    let mut status_began = Instant::now();
    // A store kept aside is looked for again once a minute (#1505).
    let mut looked_aside = Instant::now();
    // The lamp's default agent as first seen (a start is no switch), then
    // looked at every `direct::SWITCH_LOOK_EVERY` for a change that did not
    // come through the app's `app_engine_default` (the order Harness
    // reports, a switch turned off): the agent switch runs on it too.
    crate::direct::switch_check();
    let mut switch_looked = Instant::now();
    // `serve --set-up-later`: the targets file as last read, and when the
    // file and the sign-in are next looked at. The first look is at once.
    let mut set_up = set_up_later.as_ref().map(|_| SetUp::default());
    let mut targets_seen = None;
    let mut names_said = String::new();
    let mut targets_due = Instant::now();
    let mut sign_in_due = Instant::now();
    let mut machines_due = Instant::now();
    // Just after this start or a sign-in, the targets answer says the lamp
    // is starting until the first look at the targets settled
    // ([`starting_settled`]): since when, and whether the machines answered.
    let mut starting_since = set_up_later.as_ref().map(|_| Instant::now());
    let mut machines_answered = false;
    engine.starting(starting_since.is_some());
    // What the last write from the machines said, so the journal has one
    // line a change, not one a look.
    let mut machines_said = String::new();
    // What the last write of the lamp's own target signed out said (#6407).
    let mut here_said = String::new();
    // `serve --engines-from-machines` (#5199): what is known of each
    // computer, the machines as last listed, the looks at their engines,
    // and when a refusal last made the part look again.
    let engines_on = set_up_later
        .as_ref()
        .is_some_and(|later| later.engines && later.from_machines.is_some());
    let mut known = Known::default();
    let mut probes = Probes::new(engines_lane.filter(|_| engines_on));
    let mut last_listed: Option<Vec<AccountMachine>> = None;
    let mut engines_said = String::new();
    let mut engines_read_said = String::new();
    let mut relooked: Option<Instant> = None;
    // `serve --sign-in-by-code`: the sign-in open, or the last one, done.
    let mut sign_in: Option<SignInSession> = None;
    // A sign-in by code succeeded: Harness's daemon is started, and when a
    // start fails, tried again later, with the tries made so far. A
    // hand-over waits while a try is due.
    let mut start_daemon_due: Option<Instant> = None;
    let mut daemon_tries: u32 = 0;
    // After a sign-in the daemon is started again, not started (#7019): one
    // started signed out at this start keeps running under `harness start`
    // and never connects to Harness's cloud, so the lamp never becomes its
    // own machine. Kept with the due time, through its tries.
    let mut daemon_restart = false;
    // The start due was made due by a hand-over Harness answered not
    // running here: it gets one try, and a failed one is not tried again,
    // so the task waiting on it goes at once to its final `new` and the
    // person is told (the first builder's P2 on #7282).
    let mut daemon_one_try = false;
    // The tasks handed over once more after Harness answered not running
    // here (`harness_not_running`): at most once a task.
    let mut relaunched = DaemonOnce::default();
    // This owner's daemon start due or under way, as the process's gate
    // shows it to every other `harness new` caller ([`DaemonGate`]): they
    // wait for it, and fire no second start. Let go when the owner ends.
    let mut gate = OwnerGate {
        gate: DaemonGate::shared(),
        marked: false,
        in_flight: false,
    };
    // The lamp not among Harness's machines said this sign-in (#7019).
    let mut not_among_said = false;
    // The last sign-in's id. Counted from the clock, so a sign-in after a
    // restart isn't taken for one before it (the reviewer's P3 on #2174).
    // This run's id for the app (#5198): views are ordered by `revision`
    // within one run only.
    let instance_id = random_id()?;
    // Never below the newest one kept (#5198): the backend tells an ended
    // sign-in from one not put yet by its id, which must only grow, across
    // restarts too, and a lamp's clock may start behind before it is set.
    let mut sign_ins: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
        .max(newest_sign_in_id(&sign_in_ids));
    while !stop.load(Ordering::Acquire) {
        if let Some(session) = sign_in.as_mut() {
            let was_open = session.open();
            for said in session.tend(Instant::now()) {
                eprintln!("tasks: sign-in {}: {said}", session.id());
            }
            // Signed in: the sign-in and the machines are looked at at
            // once, not a minute later.
            if was_open
                && matches!(
                    session.state(),
                    crate::sign_in::State::Done(crate::sign_in::Done::Success { .. })
                )
            {
                sign_in_due = Instant::now();
                machines_due = Instant::now();
                // Starting again until the machines are read.
                if set_up_later.is_some() {
                    starting_since = Some(Instant::now());
                    machines_answered = false;
                    engine.starting(true);
                }
                // Harness's own sign-in stops its daemon, and its user
                // service doesn't start it again, so every hand-over after
                // it says "Harness is not running here" (lamp-75c9, 20 Oct;
                // openharness#1463): started here. Started again, not
                // started (#7019): a daemon started signed out at this
                // start still runs, and `harness start` would leave it so.
                start_daemon_due = Some(Instant::now());
                daemon_tries = 0;
                daemon_restart = true;
                daemon_one_try = false;
                not_among_said = false;
            }
        }
        if looked_aside.elapsed() >= LOOK_ASIDE_EVERY {
            engine.look_aside();
            looked_aside = Instant::now();
        }
        if let (Some(later), Some(found)) = (set_up_later.as_ref(), set_up.as_mut())
            && Instant::now() >= targets_due
        {
            targets_due = Instant::now() + later.every;
            // The app's choice gone while running (#7019, its file
            // removed): the lamp's target on the default before it is read.
            if let Some(side) = later.lamp.as_ref()
                && app_choice_dropped(side, &engine_default)
            {
                lamp_target_defaulted(&later.targets, side);
            }
            look_at_targets(&mut engine, &later.targets, &mut targets_seen, found);
            if let Some(since) = starting_since
                && starting_settled(
                    found,
                    later.from_machines.is_some(),
                    machines_answered,
                    engine.summary()["no_harness"] == true,
                    since.elapsed(),
                )
            {
                starting_since = None;
                engine.starting(false);
                eprintln!(
                    "tasks: the first targets look settled after {} s: the lamp is no longer starting",
                    since.elapsed().as_secs()
                );
            }
            found.here = engine
                .targets()
                .get(LAMP_TARGET)
                .is_some_and(|target| this_computer(&target.machine_id));
            // The machines a named hand-over to the lamp looks among (#5978).
            if let Some(side) = later.lamp.as_ref()
                && let Ok(mut machines) = side.machines.lock()
            {
                // What the last machines' look said offline stays.
                let offline = std::mem::take(&mut machines.offline);
                *machines = SessionMachines::from_targets(engine.targets());
                machines.offline = offline;
            }
            look_at_names(&mut engine, &later.targets, &mut names_said);
            if engines_on {
                look_at_engines(&mut engine, &later.targets, &mut engines_read_said);
            }
        }
        // Each computer's engines, as each look comes back: kept, then the
        // targets written from the machines and the engines file again.
        let looked = probes.tend();
        if let (false, Some(later)) = (looked.is_empty(), set_up_later.as_ref()) {
            for (machine, rows, took) in looked {
                eprintln!("tasks: {}", probe_line(&rows, took));
                if let Ok(rows) = rows {
                    known.probed(&machine, &rows, unix_ms());
                }
            }
            if let (Some(side), Some(listed)) = (later.lamp.as_ref(), last_listed.as_ref()) {
                refresh_lamp_reported(side, &known, listed);
            }
            if let (Some(wanted), Some(listed)) = (later.from_machines, last_listed.as_ref()) {
                let mut chosen = known.choices(listed, wanted, unix_ms());
                // The lamp itself, with its engine (#5978, #6226), as at the
                // machines' look: without it, each look that comes back
                // wrote the targets again without the lamp.
                if let Some(side) = later.lamp.as_ref()
                    && let Some((lamp, engine)) =
                        known.lamp_engine(listed, &lamp_order(side), unix_ms())
                {
                    // Its work folder too, as at the machines' look: the
                    // lamp may first be found here (a fresh lamp, #5978).
                    make_lamp_folder(&side.home, engine);
                    chosen.insert(lamp, engine);
                }
                let said =
                    machines_written(&later.targets, listed, wanted, &chosen, &mut targets_due);
                if said != machines_said {
                    eprintln!("tasks: {said}");
                    machines_said = said;
                }
            }
            keep_engines(&later.targets, &known, &mut engines_said, &mut targets_due);
        }
        // Something that may have changed which tasks are watched.
        let mut moved = false;
        if follows.on() {
            let now = clock.sample()?;
            follows.tend(&engine.watched(&now), &engine.pushed(), Instant::now());
        }
        if waits.lane.is_some() {
            let now = clock.sample()?;
            waits.tend(
                &engine.watched(&now),
                &engine.pushed(),
                &follows.followed(),
                Instant::now(),
            );
        }
        if let Ok(outcome) = outcomes.try_recv() {
            moved = true;
            let now = clock.sample()?;
            match outcome {
                // No Harness daemon on this computer (`harness_not_running`):
                // nothing started, so the daemon is started now and the
                // task handed over once more, first in the queue, after it
                // (the pre-launch gate below). The product install starts
                // no daemon at boot, and one that died later is otherwise
                // never started again (build 13373, a lamp signed out).
                // Once a task: a second such answer is final.
                Outcome::Launch(id, label, result) if relaunched.again(id, &result) => {
                    eprintln!("{}", DaemonOnce::line(&label));
                    // Its pane wait (#7246) is over: the task is queued
                    // again and starts a new one when it is next handed on.
                    if pane_launch.as_ref().is_some_and(|(task, ..)| *task == id) {
                        pane_launch = None;
                    }
                    if start_daemon_due.is_none() {
                        start_daemon_due = Some(Instant::now());
                        daemon_tries = 0;
                        daemon_restart = false;
                        daemon_one_try = true;
                    }
                    engine.launch_again(id, &now)
                }
                Outcome::Launch(id, _, result) => match pane_launch.take() {
                    Some((task, name, handed)) if task == id => {
                        let first = match pane_first {
                            Some((first_task, at)) if first_task == id => at,
                            _ => handed,
                        };
                        if put_back(&result, first.elapsed()) {
                            eprintln!(
                                "tasks: {name}: the lamp's pane could not take it within {} s; queued again",
                                SPOKEN_PANE_WAIT.as_secs()
                            );
                            pane_first = Some((id, first));
                            pane_retry_at = Some(Instant::now() + PANE_RETRY);
                            engine.put_back_launch(id, &now)
                        } else {
                            pane_first = None;
                            relaunched.done(id);
                            engine.finish_launch(id, result, &now)
                        }
                    }
                    other => {
                        pane_launch = other;
                        relaunched.done(id);
                        engine.finish_launch(id, result, &now)
                    }
                },
                Outcome::Observe(job, Ok(value), took) => {
                    // One line a read: its task, what it found and how long
                    // it took, never what the agent said (#8240).
                    eprintln!("{}", observe_line(&job, Ok(&value.state), took));
                    engine.finish_observation(&job, value, &now)
                }
                Outcome::Observe(job, Err(code), took) => {
                    eprintln!("{}", observe_line(&job, Err(&code), took));
                    engine.observation_failed(&job, &code, &now)
                }
                Outcome::Close(job, result) => {
                    // One line a close, so the journal says which harness
                    // the lamp closed and how it went ([`close_line`]).
                    let uncounted = engine.close_uncounted(&job, &result, &now);
                    eprintln!("{}", close_line(&job, &result, uncounted));
                    engine.finish_close(&job, result, &now)
                }
                Outcome::Check(job, listed) => {
                    check_yield = None;
                    if listed.as_ref().is_err_and(|code| code == "cancelled") {
                        // It yielded to a launch: no look. Its entry is
                        // kept, so the next look comes at most
                        // [`START_LOOK_EVERY_MS`] later: a launch held in
                        // the queue never sets off a new `ps` each round
                        // (the reviewer-lead's P2 on #8240).
                        Ok(())
                    } else {
                        let first = check_first
                            .get(&job.task_id)
                            .copied()
                            .unwrap_or(now.monotonic_ms);
                        let looked_for = now.monotonic_ms.saturating_sub(first);
                        let index = crate::session_index::read(&session_index);
                        match start_settled(&job, listed, &index, looked_for) {
                            Some(settled) => {
                                eprintln!("{}", check_line(&job, &settled));
                                checked.remove(&job.task_id);
                                check_first.remove(&job.task_id);
                                engine.settle_start(job.task_id, settled, &now)
                            }
                            None => Ok(()),
                        }
                    }
                }
                Outcome::Machines(read) => {
                    if let Some(later) = set_up_later.as_ref()
                        && let Some(wanted) = later.from_machines
                    {
                        machines_answered = true;
                        // Settled by this answer, looked at at once, not at
                        // the next look a minute later (#7988).
                        if starting_since.is_some() {
                            targets_due = Instant::now();
                        }
                        let said = match read {
                            Ok(listed) => {
                                let chosen = if engines_on {
                                    known.listed(&listed, unix_ms());
                                    if let Some(side) = later.lamp.as_ref() {
                                        refresh_lamp_reported(side, &known, &listed);
                                    }
                                    let mut chosen = known.choices(&listed, wanted, unix_ms());
                                    // The lamp itself, with its engine
                                    // (#5978, #6226).
                                    if let Some(side) = later.lamp.as_ref()
                                        && let Some((lamp, engine)) = known.lamp_engine(
                                            &listed,
                                            &lamp_order(side),
                                            unix_ms(),
                                        )
                                    {
                                        make_lamp_folder(&side.home, engine);
                                        chosen.insert(lamp, engine);
                                    }
                                    chosen
                                } else {
                                    BTreeMap::new()
                                };
                                let signed_in = set_up
                                    .as_ref()
                                    .is_some_and(|found| found.sign_in == Some(SignIn::In));
                                if let Some(line) = lamp_not_among_machines(
                                    later.lamp.is_some(),
                                    signed_in,
                                    &listed,
                                    &mut not_among_said,
                                ) {
                                    eprintln!("{line}");
                                }
                                let said = machines_written(
                                    &later.targets,
                                    &listed,
                                    wanted,
                                    &chosen,
                                    &mut targets_due,
                                );
                                if engines_on {
                                    // Each computer listed and each a
                                    // target names, the lamp left out
                                    // unless it may be one (#5978).
                                    let mut looked: BTreeSet<String> = listed
                                        .iter()
                                        .filter(|machine| !machine.current)
                                        .take(8)
                                        .chain(
                                            listed
                                                .iter()
                                                .filter(|machine| later.lamp.is_some() && machine.current),
                                        )
                                        .map(|machine| machine.machine_id.clone())
                                        .collect();
                                    looked.extend(
                                        read_targets(&later.targets)
                                            .unwrap_or_default()
                                            .into_values()
                                            .map(|target| target.machine_id),
                                    );
                                    known.keep_only(&looked);
                                    probes.ask(looked);
                                    keep_engines(
                                        &later.targets,
                                        &known,
                                        &mut engines_said,
                                        &mut targets_due,
                                    );
                                    // The computers said offline, which a
                                    // named hand-over to the lamp does not
                                    // list (#5978).
                                    if let Some(side) = later.lamp.as_ref()
                                        && let Ok(mut machines) = side.machines.lock()
                                    {
                                        machines.offline = offline_machines(&listed);
                                    }
                                    last_listed = Some(listed);
                                }
                                said
                            }
                            Err(code) => format!("Harness's machines not read: {code}"),
                        };
                        if said != machines_said {
                            eprintln!("tasks: {said}");
                            machines_said = said;
                        }
                    }
                    Ok(())
                }
                Outcome::StartDaemon(restart, started) => {
                    gate.in_flight = false;
                    daemon_tries += 1;
                    let one_try = std::mem::take(&mut daemon_one_try);
                    match started {
                        Ok(()) => {
                            if restart {
                                eprintln!(
                                    "tasks: Harness's daemon started again after the sign-in (#7019)"
                                );
                            } else {
                                eprintln!("tasks: Harness's daemon started (openharness#1463)");
                            }
                            // Its panes went with the daemon before it.
                            crate::one_session::forget_lamp("Harness's daemon started");
                        }
                        Err(code) if one_try => eprintln!(
                            "tasks: Harness's daemon not started: {code}; \
                             one try, as a hand-over waits on it"
                        ),
                        Err(code) if daemon_tries < DAEMON_START_TRIES => {
                            let after = daemon_retry_after * (1 << (daemon_tries - 1));
                            eprintln!(
                                "tasks: Harness's daemon not started: {code}; \
                                 tried again in {} s",
                                after.as_secs_f32()
                            );
                            start_daemon_due = Some(Instant::now() + after);
                        }
                        Err(code) => eprintln!(
                            "tasks: Harness's daemon not started: {code}; \
                             {daemon_tries} tries, not tried again until the next sign-in or start"
                        ),
                    }
                    Ok(())
                }
                Outcome::RestartDaemon(restarted) => {
                    match restarted {
                        Ok(()) => {
                            eprintln!(
                                "tasks: Harness's daemon started again: its env file changed while it ran (#5978)"
                            );
                            crate::one_session::forget_lamp("Harness's daemon restarted");
                        }
                        Err(code) => eprintln!(
                            "tasks: Harness's daemon not started again: {code}; its env file changed while it ran (#5978)"
                        ),
                    }
                    Ok(())
                }
                Outcome::SignIn(read) => {
                    // Signed out, the lamp's own target from the lamp
                    // itself (#6407).
                    if let (Some(later), Ok((sign_in, computer))) = (set_up_later.as_ref(), &read) {
                        let said = lamp_here_written(
                            later,
                            *sign_in,
                            computer.as_deref(),
                            engine.targets(),
                            &mut targets_due,
                        );
                        if let Some(said) = said
                            && said != here_said
                        {
                            eprintln!("tasks: {said}");
                            here_said = said;
                        }
                    }
                    let read = read.map(|(sign_in, _)| sign_in);
                    if let Some(found) = set_up.as_mut() {
                        match read {
                            Ok(sign_in) => {
                                if found.sign_in != Some(sign_in) {
                                    eprintln!("tasks: Harness signed in: {}", sign_in.name());
                                }
                                // The first read of this run says signed in:
                                // Harness's daemon is started, as after a
                                // sign-in, with the same tries. The onboarding
                                // install puts Harness on with no daemon at
                                // boot, so a signed-in lamp had none after a
                                // reboot (lamp-c0a4, 5 Nov, #5379).
                                // Signed out too while the lamp may be its
                                // own target (#6407): its work runs on this
                                // computer's daemon.
                                let lamp_side = set_up_later
                                    .as_ref()
                                    .is_some_and(|later| later.lamp.is_some());
                                if !found.sign_in_answered
                                    && sign_in_starter.is_some()
                                    && start_daemon_due.is_none()
                                    && (matches!(sign_in, SignIn::In | SignIn::Offline)
                                        || (sign_in == SignIn::Out && lamp_side))
                                {
                                    eprintln!(
                                        "tasks: Harness read {} at this start: its daemon is started (#5379, #6407)",
                                        sign_in.name()
                                    );
                                    start_daemon_due = Some(Instant::now());
                                    daemon_tries = 0;
                                    daemon_restart = false;
                                }
                                // Signed out in the Harness app: Harness's
                                // sign-out stops its daemon, as its sign-in
                                // does (openharness#1463), and nothing
                                // started it again, so every hand-over to
                                // the lamp's own target said "Harness is
                                // not running here" (#7275, #7273). Started
                                // again now, while the lamp may be its own
                                // target.
                                if found.sign_in == Some(SignIn::In)
                                    && sign_in == SignIn::Out
                                    && lamp_side
                                {
                                    // A plain `harness start`, not
                                    // `--restart`: it starts the stopped
                                    // daemon and leaves a running one
                                    // alone, so it never waits for busy
                                    // tasks (the restart gate below) while
                                    // every hand-over fails.
                                    eprintln!(
                                        "tasks: Harness signed out: its daemon is started again for the lamp's own target (#7275)"
                                    );
                                    start_daemon_due = Some(Instant::now());
                                    daemon_tries = 0;
                                    daemon_restart = false;
                                    daemon_one_try = false;
                                }
                                // Signed in anew: the lamp not among the
                                // machines may be said again (#7019).
                                if sign_in == SignIn::In && found.sign_in != Some(SignIn::In) {
                                    not_among_said = false;
                                }
                                found.sign_in_read(sign_in);
                                // Settled by this answer (signed out, or no
                                // machines to wait for), looked at at once,
                                // not a minute later (#7988).
                                if starting_since.is_some() {
                                    targets_due = Instant::now();
                                }
                            }
                            // Kept as it was: one failed read says nothing
                            // about the account; failing for
                            // `SIGN_IN_FAILED_READS` looks in a row, it is
                            // let go as not known.
                            Err(code) => {
                                eprintln!("tasks: Harness's sign-in not read: {code}");
                                if found.sign_in_not_read() {
                                    eprintln!(
                                        "tasks: Harness's sign-in not read {SIGN_IN_FAILED_READS} times in a row: not known until it is read again"
                                    );
                                }
                            }
                        }
                    }
                    Ok(())
                }
                Outcome::Status(machine, listed) => {
                    if let Some(tracker) = tracker.as_mut() {
                        let took = status_began.elapsed().as_millis();
                        let line = tracker.read(
                            &machine,
                            listed,
                            &engine.watched(&now),
                            unix_ms(),
                            u64::try_from(took).unwrap_or(u64::MAX),
                        );
                        // One line a read, so a minute on the lamp can be
                        // judged from the journal.
                        eprintln!("tasks: {line}");
                    }
                    Ok(())
                }
            }
            .map_err(io::Error::other)?;
            busy = false;
        }
        match incoming.recv_timeout(TICK) {
            Ok(work) => {
                // "How far along is it?": a direct task's progress read from
                // its run at once, before the tracker or the records answer.
                let lamps = crate::direct::lamps();
                if !lamps.is_empty()
                    && matches!(
                        work.request,
                        Request::GetProgress { .. }
                            | Request::TasksNow {}
                            | Request::Work { .. }
                            | Request::WorkList { .. }
                    )
                {
                    let now = clock.sample()?;
                    let watched = engine.watched(&now);
                    for direct in lamps {
                        direct.refresh(tracker.as_mut(), &watched);
                    }
                }
                if Instant::now() >= work.deadline {
                    let _ = work.response.try_send(Err(EngineError {
                        code: "timeout",
                        message: "The queued request expired before it started.",
                    }));
                } else if work.route == Route::UpdateRead && !update_read_may(&work.request) {
                    // lamp-update reads the lamp's default engine alone (#8105).
                    let _ = work.response.try_send(Err(EngineError {
                        code: "not_on_this_route",
                        message: "lamp-update's route reads only the lamp's default engine.",
                    }));
                } else if work.route == Route::Computer && !computer_may(&work.request) {
                    // lamp-control's route starts a computer's task alone.
                    let _ = work.response.try_send(Err(EngineError {
                        code: "not_on_this_route",
                        message: "lamp-control's route only starts a computer's task.",
                    }));
                } else if work.route == Route::Computer && !computer_prepared.may(&work.request) {
                    // Its trusted confirm: only of a task it prepared itself;
                    // an observation: only of a task it confirmed itself.
                    let _ = work.response.try_send(Err(EngineError {
                        code: "not_on_this_route",
                        message: if matches!(work.request, Request::GetObservation { .. }) {
                            "lamp-control's route reads an observation only of a task it confirmed."
                        } else {
                            "lamp-control's route confirms only a task it prepared."
                        },
                    }));
                } else if work.route == Route::App && !work.request.app() {
                    // The app's route takes the app's sign-in alone: never a
                    // hand-over's confirm, nor the voice's sign-in.
                    let _ = work.response.try_send(Err(EngineError {
                        code: "not_on_this_route",
                        message: "The app's route takes only the app's sign-in operations.",
                    }));
                } else if work.request.app()
                    && work.route != Route::App
                    && work.route != Route::UpdateRead
                {
                    let _ = work.response.try_send(Err(EngineError {
                        code: "untrusted",
                        message: "This operation requires the app's route.",
                    }));
                } else if matches!(
                    work.request,
                    Request::AppEngineDefault { .. } | Request::AppEngineDefaultState {}
                ) {
                    // The app's choice of the lamp's default engine (#6492):
                    // used at once, and the lamp's target written again.
                    let update_read = work.route == Route::UpdateRead;
                    let answer =
                        app_engine_default_operation(&work.request, lamp.as_ref(), &engine_default)
                            .map(|mut body| {
                                body["ok"] = true.into();
                                // lamp-update's read also hears whether OpenClaw is in
                                // use whatever the default (#8105, the first builder's
                                // 15:29 on #8116): a launch or run waited for its
                                // Gateway within the hold.
                                if update_read {
                                    body = update_read_body(body);
                                }
                                body
                            });
                    if answer.is_ok() && matches!(work.request, Request::AppEngineDefault { .. }) {
                        targets_due = Instant::now();
                        machines_due = Instant::now();
                        sign_in_due = Instant::now();
                    }
                    requests = requests.saturating_add(1);
                    let _ = work.response.try_send(answer);
                } else if let (Some(starter), true) = (sign_in_starter.as_mut(), work.request.app())
                {
                    // Not `identified`: its store revision is not the
                    // app's, and the app orders views by this run's
                    // `instance_id` and the sign-in's own `revision`.
                    let before = sign_ins;
                    let answer = app_sign_in_operation(
                        &work.request,
                        starter,
                        &mut sign_in,
                        &mut sign_ins,
                        Instant::now(),
                    );
                    if sign_ins != before {
                        keep_sign_in_id(&sign_in_ids, sign_ins);
                    }
                    let answer = answer.map(|mut body| {
                        body["ok"] = true.into();
                        body["instance_id"] = instance_id.as_str().into();
                        body
                    });
                    let answer = with_sign_in(
                        &work.request,
                        answer,
                        set_up.and_then(|found| found.sign_in),
                    );
                    requests = requests.saturating_add(1);
                    let _ = work.response.try_send(answer);
                } else if let (Some(starter), true) = (
                    sign_in_starter.as_mut(),
                    matches!(
                        work.request,
                        Request::SignInStart {}
                            | Request::SignInState {}
                            | Request::SignInTakeCode { .. }
                            | Request::SignInAsked { .. }
                            | Request::SignInAnswer { .. }
                    ),
                ) {
                    let before = sign_ins;
                    let answer = sign_in_operation(
                        &work.request,
                        work.route == Route::Voice,
                        starter,
                        &mut sign_in,
                        &mut sign_ins,
                        Instant::now(),
                    );
                    if sign_ins != before {
                        keep_sign_in_id(&sign_in_ids, sign_ins);
                    }
                    let answer = answer.and_then(|body| engine.identified(body));
                    requests = requests.saturating_add(1);
                    let _ = work.response.try_send(answer);
                } else if let (Request::GetProgress { id }, Some(tracker)) =
                    (&work.request, tracker.as_ref())
                {
                    let answer = match tracker.words(*id) {
                        Some(progress) => engine.identified(json!({"id":id,"progress":progress})),
                        None if tracker.unread(*id) => Err(EngineError {
                            code: "not_read",
                            message: "That task is watched, and its progress has not been read yet.",
                        }),
                        // Let go because its agent settled: what it ended
                        // in, while it is on `tasks/status` as settled,
                        // never `not_found` (Ten and Nine on #705, problem
                        // 3 (b)). Its words are `get_observation`'s.
                        None => match tracker.settled_of(*id) {
                            Some(settled) => engine.identified(json!({"id":id,"settled":settled})),
                            None => Err(EngineError {
                                code: "not_found",
                                message: "No task with that ID is being read for progress.",
                            }),
                        },
                    };
                    requests = requests.saturating_add(1);
                    let _ = work.response.try_send(answer);
                } else if let (Request::TasksNow {}, Some(tracker), Some(record)) =
                    (&work.request, tracker.as_ref(), tasks_now.as_mut())
                {
                    record.refresh(&engine.recent(&clock.sample()?), tracker, unix_ms());
                    let answer = engine.identified(record.body(unix_ms()));
                    requests = requests.saturating_add(1);
                    let _ = work.response.try_send(answer);
                } else if let Request::Work { id } = &work.request {
                    works_refresh(
                        &engine,
                        &clock.sample()?,
                        tracker.as_ref(),
                        forgotten.as_ref(),
                    );
                    let found = crate::works::with(|board| board.get(id, unix_ms()));
                    let answer = match found {
                        Some(record) => engine.identified(json!({"work":record})),
                        None => Err(EngineError {
                            code: "no_such_work",
                            message: "No work with that id is on the lamp's records.",
                        }),
                    };
                    requests = requests.saturating_add(1);
                    let _ = work.response.try_send(answer);
                } else if let Request::WorkList { limit } = &work.request {
                    let answer = if (1..=crate::works::LIST_MOST).contains(limit) {
                        works_refresh(
                            &engine,
                            &clock.sample()?,
                            tracker.as_ref(),
                            forgotten.as_ref(),
                        );
                        let works =
                            crate::works::with(|board| board.list(usize::from(*limit), unix_ms()));
                        engine.identified(json!({"works":works}))
                    } else {
                        Err(EngineError {
                            code: "bad_request",
                            message: "The limit must be between 1 and 10.",
                        })
                    };
                    requests = requests.saturating_add(1);
                    let _ = work.response.try_send(answer);
                } else if matches!(
                    work.request,
                    Request::RemoteDefault { .. } | Request::RemoteDefaultClear {}
                ) {
                    // On the voice's route only (#8697): the person's
                    // default agent on a computer, apart from the lamp's
                    // own default engine.
                    let answer = if work.route == Route::Voice {
                        remote_default_operation(&work.request, &mut engine, &remote_default_file)
                            .and_then(|body| engine.identified(body))
                    } else {
                        Err(EngineError {
                            code: "untrusted",
                            message: "This operation requires the trusted Voice route.",
                        })
                    };
                    requests = requests.saturating_add(1);
                    let _ = work.response.try_send(answer);
                } else if let Request::ForgetSessions {} = &work.request {
                    // On the voice's route only: the owner's "forget
                    // everything" (#6274).
                    let answer = if work.route == Route::Voice {
                        // The kept session too: closed, its conversation
                        // deleted, and a new one opened (openharness#4393).
                        crate::one_session::forgotten();
                        // The work records too, with the person's words
                        // and the agents' answers in them (#7930): every
                        // task the store holds now, on the records yet or
                        // not, kept off them after a restart too.
                        let mark = engine.forget_mark();
                        let kept = mark.save(&forgotten_file);
                        forgotten = Some(mark);
                        crate::works::forget_all();
                        let index = crate::session_index::forget(&session_index);
                        match kept.and(index) {
                            Ok(any) => {
                                if any {
                                    eprintln!(
                                        "tasks: the sessions the lamp started were forgotten"
                                    );
                                }
                                engine.identified(json!({"forgotten":any}))
                            }
                            Err(error) => {
                                eprintln!(
                                    "tasks: the sessions the lamp started could not be forgotten: {}",
                                    error.kind()
                                );
                                Err(EngineError {
                                    code: "forget_failed",
                                    message: "The sessions the lamp started could not be forgotten.",
                                })
                            }
                        }
                    } else {
                        Err(EngineError {
                            code: "untrusted",
                            message: "This operation requires the trusted Voice route.",
                        })
                    };
                    requests = requests.saturating_add(1);
                    let _ = work.response.try_send(answer);
                } else if let Request::Session {
                    look,
                    target,
                    session,
                    join,
                } = &work.request
                {
                    // On the voice's route only: a look may reopen a
                    // session of the person's (#6274).
                    let answer = if work.route == Route::Voice {
                        looks
                            .ask(look, engine.targets().get(target), session, *join)
                            .and_then(|body| engine.identified(body))
                    } else {
                        Err(EngineError {
                            code: "untrusted",
                            message: "This operation requires the trusted Voice route.",
                        })
                    };
                    requests = requests.saturating_add(1);
                    let _ = work.response.try_send(answer);
                } else {
                    moved = true;
                    // The lamp's engines as they are now (#6492).
                    if let Some(side) = lamp.as_ref() {
                        engine.set_lamp_engines(lamp_order(side), lamp_default(side));
                    }
                    // Whether it is the last mutation's retry, read before
                    // the engine answers it from that receipt.
                    let replayed = engine.replays(&work.request);
                    let answer = engine.handle(
                        &work.request,
                        &clock.sample()?,
                        work.route == Route::Voice
                            || (work.route == Route::Computer
                                && matches!(work.request, Request::Confirm { .. })),
                    );
                    if work.route == Route::Computer {
                        computer_prepared.answered(&work.request, &answer, replayed);
                    }
                    if work.route == Route::Computer
                        && let (Request::Confirm { id, .. }, Ok(_)) = (&work.request, &answer)
                    {
                        eprintln!(
                            "tasks: task {id} confirmed by a paired computer through lamp-control (the owner's agent grant, no spoken yes)"
                        );
                    }
                    let answer = with_sign_in(
                        &work.request,
                        answer,
                        set_up.and_then(|found| found.sign_in),
                    );
                    // The voice told this task's news: kept for "tasks now",
                    // also when nothing is written (without `--close-told`).
                    if let (Request::Told { id, .. }, Ok(_), Some(record)) =
                        (&work.request, &answer, tasks_now.as_mut())
                    {
                        record.told(*id, unix_ms());
                    }
                    // Refused early from what is known (#5199): the machines
                    // and their engines are looked at again at once, so a
                    // computer woken or an agent signed in since is known
                    // by the next ask; at most once in [`RELOOK_AFTER`].
                    if engines_on
                        && matches!(work.request, Request::Prepare { .. })
                        && answer
                            .as_ref()
                            .is_err_and(|error| EARLY_REFUSALS.contains(&error.code))
                        && relooked.is_none_or(|at| at.elapsed() >= RELOOK_AFTER)
                    {
                        relooked = Some(Instant::now());
                        machines_due = Instant::now();
                    }
                    requests = requests.saturating_add(1);
                    match answer {
                        // A person's stop of a direct task at work: the
                        // wait for its engine's confirmation (up to
                        // `direct::STOP_CONFIRM_MOST`) runs on a thread of
                        // its own, never on this loop.
                        // One stop per task in flight: another of the same
                        // task meanwhile answers `unconfirmed` at once (its
                        // stop was asked and is not confirmed yet), with no
                        // thread or abort of its own.
                        Ok(body)
                            if body["stop"] == crate::direct::STOPPING
                                && !begin_stop(&stopping, &body) =>
                        {
                            let _ = work.response.try_send(Ok(stop_in_flight(body)));
                        }
                        Ok(body) if body["stop"] == crate::direct::STOPPING => {
                            let response = work.response.clone();
                            let id = body["id"].as_u64();
                            let flying = stopping.clone();
                            let spawned =
                                thread::Builder::new()
                                    .name("tasks-stop".into())
                                    .spawn(move || {
                                        let _ = response.try_send(Ok(crate::direct::stop_finish(
                                            body,
                                            crate::direct::STOP_CONFIRM_MOST,
                                        )));
                                        end_stop(&flying, id);
                                    });
                            if let Err(error) = spawned {
                                end_stop(&stopping, work_stop_id(&work.request));
                                eprintln!("tasks: the person's stop not started: {error}");
                                let _ = work.response.try_send(Err(EngineError {
                                    code: "busy",
                                    message: "The stop could not be started; ask again.",
                                }));
                            }
                        }
                        answer => {
                            let _ = work.response.try_send(answer);
                        }
                    }
                    if engine.failed() {
                        return Err(io::Error::other("Tasks storage failed; restart required"));
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        // "Tasks now" takes each task's line before the watch can let the
        // task go, below.
        if let (Some(record), Some(tracker)) = (tasks_now.as_mut(), tracker.as_ref()) {
            record.refresh(&engine.recent(&clock.sample()?), tracker, unix_ms());
        }
        // The work records too, before the watch lets a task's line go.
        if works_due <= Instant::now() {
            works_due = Instant::now() + WORKS_EVERY;
            works_refresh(
                &engine,
                &clock.sample()?,
                tracker.as_ref(),
                forgotten.as_ref(),
            );
        }
        // A launch queued while a start is being checked goes ahead of the
        // check (#8170, the latency rule): the check's `ps` ends at once and
        // is run again after the launch.
        if busy
            && let Some(flag) = &check_yield
            && engine.launch_queued()
        {
            flag.store(true, Ordering::Release);
        }
        if !busy && !stop.load(Ordering::Acquire) {
            let now = clock.sample()?;
            // Harness's daemon first, once, after a sign-in by code
            // succeeded (openharness#1463): a hand-over already waiting
            // would go to the daemon the sign-in stopped, and fail (the
            // reviewer-lead's P2 on #2309).
            // A start that failed is tried again later, and until then no
            // hand-over goes either: it would fail on the stopped daemon.
            // The restart after a sign-in (#7019) waits, as #5978's does,
            // until no task is busy (watched): a task the lamp's own daemon
            // runs since before the sign-in finishes first. New hand-overs
            // wait for it too, as for any start due.
            let daemon = match start_daemon_due {
                Some(due)
                    if due <= Instant::now()
                        && (!daemon_restart || engine.watched(&now).is_empty()) =>
                {
                    start_daemon_due = None;
                    Some(Job::StartDaemon(daemon_restart))
                }
                _ => None,
            };
            // Harness's env file got other words while its daemon ran
            // (#5978): the daemon is started again once, never while a task
            // is busy (watched), since a task's harness is the daemon's; a
            // start due goes first.
            let daemon = match daemon {
                Some(job) => Some(job),
                None if restart_due
                    && start_daemon_due.is_none()
                    && engine.watched(&now).is_empty() =>
                {
                    restart_due = false;
                    Some(Job::RestartDaemon)
                }
                None => None,
            };
            // `LAMP_TASKS_ONE_SESSION` on (#7246): a hand-over for the
            // lamp's pane whose place is not known yet waits for it, at most
            // the queue's wait, then fails `busy`; never the per-run way.
            let place_wait = crate::one_session::LAMP.get().map_or(PlaceWait::Go, |one| {
                place_wait(
                    one,
                    engine.queued_launches().first().copied(),
                    &mut place_held,
                    Instant::now(),
                    crate::one_session::QUEUE_WAIT,
                )
            });
            // A launch on OpenClaw waits for its Gateway in the queue (#8105).
            let gateway_hold = if place_wait == PlaceWait::Go {
                gateway_wait(
                    engine.queued_launches().first().copied(),
                    crate::gateway::update_asking(),
                    crate::gateway::cold_answers,
                    &mut gateway_held,
                    Instant::now(),
                    crate::gateway::COLD_WITHIN,
                )
            } else {
                PlaceWait::Go
            };
            if daemon.is_none()
                && start_daemon_due.is_none()
                && gateway_hold == PlaceWait::GiveUp
                && let Some(job) = engine.begin_launch(&now).map_err(io::Error::other)?
            {
                if let Some((name, _)) = gateway_held.take() {
                    eprintln!(
                        "tasks: {name}: OpenClaw's gateway didn't serve in {} s; not sent",
                        crate::gateway::COLD_WITHIN.as_secs()
                    );
                }
                engine
                    .finish_launch(
                        job.task_id,
                        LaunchOutcome::NotSent {
                            code: crate::gateway::NOT_READY.into(),
                        },
                        &now,
                    )
                    .map_err(io::Error::other)?;
            }
            if daemon.is_none()
                && start_daemon_due.is_none()
                && place_wait == PlaceWait::GiveUp
                && let Some(job) = engine.begin_launch(&now).map_err(io::Error::other)?
            {
                engine
                    .finish_launch(
                        job.task_id,
                        LaunchOutcome::NotSent {
                            code: "busy".into(),
                        },
                        &now,
                    )
                    .map_err(io::Error::other)?;
            }
            let launch = match daemon {
                Some(job) => Some(job),
                None if start_daemon_due.is_some() => None,
                None if place_wait != PlaceWait::Go || gateway_hold != PlaceWait::Go => None,
                // `LAMP_TASKS_ONE_SESSION` on (#7246): a spoken task for
                // the lamp's pane waits queued while the pane is held, and
                // the spoken task holding it lets go once its answer is read.
                None if crate::one_session::LAMP.get().is_some_and(|one| {
                    one_session_holds(
                        one,
                        &engine,
                        pane_launch.as_ref().map(|(_, name, _)| name.as_str()),
                        pane_retry_at.is_some_and(|at| Instant::now() < at),
                        &now,
                    )
                }) =>
                {
                    None
                }
                None => engine
                    .begin_launch(&now)
                    .map_err(io::Error::other)?
                    .map(Job::Launch),
            };
            let next = match launch {
                Some(job) => Some(job),
                None => {
                    // An agent Harness's `watch` or `wait` says ended is
                    // read first, and its idle answer kept at once.
                    follows.push(&mut engine, &now).map_err(io::Error::other)?;
                    waits.push(&mut engine, &now).map_err(io::Error::other)?;
                    // A direct run that ended is read at once too: it has
                    // no `watch` or `wait` to say so.
                    engine
                        .push_direct_ended(&now, &mut direct_pushed)
                        .map_err(io::Error::other)?;
                    if watch {
                        engine.watch(&now).map_err(io::Error::other)?;
                    }
                    // A start that timed out is looked for first, on the
                    // round after it ended and then every
                    // [`START_LOOK_EVERY_MS`] (#8170), yielding to a launch. The lamp's one pane
                    // (#7246) keeps its own unsure opens: such a start is
                    // not sure at once, never looked for here.
                    let check = engine.check_due(&now, &checked, START_LOOK_EVERY_MS);
                    let check = match check {
                        Some(job)
                            if crate::one_session::LAMP.get().is_some_and(|one| {
                                crate::one_session::for_the_pane(one, &job.launch).is_some()
                            }) =>
                        {
                            engine
                                .settle_start(job.task_id, StartSettled::Unsure, &now)
                                .map_err(io::Error::other)?;
                            None
                        }
                        check => check,
                    };
                    let observe = match check {
                        Some(job) => {
                            // Spaced from when the look began, the time its
                            // `ended_ago_ms` was taken at.
                            checked.insert(job.task_id, now.monotonic_ms);
                            check_first.entry(job.task_id).or_insert(now.monotonic_ms);
                            let flag = Arc::new(AtomicBool::new(false));
                            check_yield = Some(flag.clone());
                            Some(Job::Check(job, flag))
                        }
                        None => engine
                            .begin_observation(&now)
                            .map_err(io::Error::other)?
                            .map(Job::Observe),
                    };
                    // A harness done and told is closed after launches and
                    // reads (#1390).
                    let observe = match observe {
                        Some(job) => Some(job),
                        None if close_told => engine
                            .begin_close(&now)
                            .map_err(io::Error::other)?
                            .map(Job::Close),
                        None => None,
                    };
                    // One `ps` a machine, after launches and reads: it is a
                    // read only and takes nothing from them.
                    observe
                        .or_else(|| {
                            let tracker = tracker.as_mut()?;
                            let watched = engine.watched(&now);
                            let machine = tracker.due(&watched, now.monotonic_ms)?;
                            tracker.asked(&machine, &watched, now.monotonic_ms);
                            status_began = Instant::now();
                            Some(Job::Status(machine))
                        })
                        // The sign-in last of all, once a while, and never
                        // with no Harness to ask (`serve --set-up-later`).
                        .or_else(|| {
                            let later = set_up_later.as_ref()?;
                            if engine.summary()["no_harness"] == true
                                || Instant::now() < sign_in_due
                            {
                                return None;
                            }
                            sign_in_due = Instant::now() + later.every;
                            Some(Job::SignIn)
                        })
                        // The machines, once signed in, less often again.
                        .or_else(|| {
                            let later = set_up_later.as_ref()?;
                            later.from_machines?;
                            let signed_in = set_up
                                .as_ref()
                                .is_some_and(|found| found.sign_in == Some(SignIn::In));
                            if !signed_in || Instant::now() < machines_due {
                                return None;
                            }
                            machines_due = Instant::now() + later.every * MACHINES_EVERY_LOOKS;
                            Some(Job::Machines)
                        })
                }
            };
            if let Some(job) = next {
                // A spoken task for the lamp's pane (#7246) keeps the pane's
                // queue until its launch is answered ([`pane_turn`]).
                if let Job::Launch(job) = &job
                    && crate::one_session::LAMP.get().is_some_and(|one| {
                        crate::one_session::for_the_pane(one, &job.launch).is_some()
                    })
                {
                    pane_launch = Some((job.task_id, job.launch.name.clone(), Instant::now()));
                }
                if matches!(job, Job::StartDaemon(_)) {
                    // Shown before the job is handed on, so no other
                    // `harness new` caller fires its own start meanwhile.
                    gate.in_flight = true;
                    gate.show(true);
                }
                // The durable attempt precedes this handoff. If this queue or
                // worker fails, reopening records uncertainty without a resend.
                jobs.try_send(job).map_err(|_| {
                    io::Error::other("Tasks CLI worker unavailable after durable handoff")
                })?;
                busy = true;
            }
        }
        gate.show(start_daemon_due.is_some());
        // A task that left the watch leaves the bus at once, not at the
        // next read.
        if moved && let Some(tracker) = tracker.as_mut() {
            tracker.watching(&engine.watched(&clock.sample()?));
        }
        // A task let go because its agent settled is said so a while
        // (#1021); looked at each turn, so that it also leaves on time.
        if let Some(tracker) = tracker.as_mut() {
            let found = engine.settled_within(&clock.sample()?, crate::progress::SETTLED_FOR_MS);
            tracker.settled(&found, unix_ms());
        }
        if switch_looked.elapsed() >= crate::direct::SWITCH_LOOK_EVERY {
            switch_looked = Instant::now();
            crate::direct::switch_check();
        }
        // A direct task's row, as it changes, on the bus at once: its run
        // has no `ps` to wait for.
        let lamps = crate::direct::lamps();
        if !lamps.is_empty() {
            let now = clock.sample()?;
            let watched = engine.watched(&now);
            for direct in lamps {
                direct.refresh_if_changed(tracker.as_mut(), &watched);
            }
        }
        if let Some(tracker) = tracker.as_mut()
            && let Some(fresh) = tracker.take(engine.store_id())
        {
            let number = status.as_ref().map_or(1, |(number, _)| number + 1);
            status = Some((number, Arc::new(fresh)));
        }
        // For the steps' reader, while lamp-peek's monitor flag is there
        // (one `lstat` a pass) or with `LAMP_TASKS_STEPS=on` (#9211): else
        // nothing is read. Their prompts too.
        let watched = if crate::steps::wanted() {
            engine.watched(&clock.sample()?)
        } else {
            Vec::new()
        };
        let prompts = engine.prompts(&watched, lamp_msgs::TASK_STEP_MOST_ANSWER_BYTES);
        *current
            .lock()
            .map_err(|_| io::Error::other("Tasks report lock poisoned"))? = Report {
            updated: Instant::now(),
            summary: engine.summary(),
            requests,
            cli_busy: busy,
            status: status.clone(),
            reads: tracker.as_ref().map(Tracker::reads),
            set_up,
            watched,
            prompts,
        };
    }
    Ok(())
}

/// One of the sign-in's operations (`serve --sign-in-by-code`, #1676), on
/// the trusted route only. A start while one is open gives that one back;
/// a start after one is done begins anew. The answer is passed on only
/// while Harness is asking.
fn sign_in_operation(
    request: &Request,
    trusted: bool,
    starter: &mut Starter,
    sign_in: &mut Option<SignInSession>,
    sign_ins: &mut u64,
    now: Instant,
) -> Result<Value, EngineError> {
    if !trusted {
        return Err(EngineError {
            code: "untrusted",
            message: "This operation requires the trusted Voice route.",
        });
    }
    match request {
        Request::SignInStart {} => {
            // An app-started sign-in open is never given to the voice: its
            // code is not to be said in the room (#5198).
            if sign_in
                .as_ref()
                .is_some_and(|session| session.open() && session.by() == SignInBy::App)
            {
                return Err(EngineError {
                    code: "started_in_app",
                    message: "A sign-in started in the app is open; it is answered there.",
                });
            }
            if !sign_in.as_ref().is_some_and(SignInSession::open) {
                *sign_ins += 1;
                let session = match starter(SignInMethod::Code) {
                    Ok(link) => {
                        eprintln!("tasks: sign-in {sign_ins}: started");
                        SignInSession::new(*sign_ins, link, now)
                    }
                    Err(code) => {
                        eprintln!("tasks: sign-in {sign_ins}: not started: {code}");
                        SignInSession::failed(*sign_ins, &code)
                    }
                };
                *sign_in = Some(session);
            }
            let session = sign_in.as_mut().expect("just set");
            for said in session.tend(now) {
                eprintln!("tasks: sign-in {}: {said}", session.id());
            }
            session.code_given();
            let view = session.view(now);
            if let Some(line) = code_handed(&view) {
                eprintln!("tasks: sign-in {}: {line}", session.id());
            }
            Ok(view)
        }
        Request::SignInState {} => {
            let mut view = sign_in
                .as_ref()
                .map_or_else(|| json!({"sign_in": "none"}), |session| session.view(now));
            view["code_claims"] = 1.into();
            Ok(view)
        }
        Request::SignInTakeCode { id } => {
            let Some(session) = sign_in.as_mut().filter(|session| session.id() == *id) else {
                return Ok(json!({"claim": "not_available", "id": id}));
            };
            for said in session.tend(now) {
                eprintln!("tasks: sign-in {}: {said}", session.id());
            }
            let claim = session.take_code(*id, now);
            if let Some(line) = code_handed(&claim) {
                eprintln!("tasks: sign-in {}: {line}", session.id());
            }
            Ok(claim)
        }
        Request::SignInAsked { id, request } => {
            let session = sign_in.as_mut().ok_or(EngineError {
                code: "not_asking",
                message: "No sign-in is asking for an answer.",
            })?;
            for said in session.tend(now) {
                eprintln!("tasks: sign-in {}: {said}", session.id());
            }
            match session.asked(*id, *request, now) {
                Ok(()) => {
                    eprintln!("tasks: sign-in {id}: question told in request {request}");
                    Ok(session.view(now))
                }
                Err("not_this_sign_in") => Err(EngineError {
                    code: "not_this_sign_in",
                    message: "That sign-in is not the one open.",
                }),
                Err("started_in_app") => Err(started_in_app()),
                Err(_) => Err(EngineError {
                    code: "not_asking",
                    message: "The sign-in is not asking for an answer now.",
                }),
            }
        }
        Request::SignInAnswer { answer, request } => {
            let session = sign_in.as_mut().ok_or(EngineError {
                code: "not_asking",
                message: "No sign-in is asking for an answer.",
            })?;
            for said in session.tend(now) {
                eprintln!("tasks: sign-in {}: {said}", session.id());
            }
            let said = if *answer == Answer::Yes { "yes" } else { "no" };
            match session.answer(*answer == Answer::Yes, *request, now) {
                Ok(()) => {
                    eprintln!("tasks: sign-in {}: answered {said}", session.id());
                    Ok(session.view(now))
                }
                Err(code) => {
                    // A refusal leaves the question open: journalled, so a
                    // yes the lamp didn't take can be told from one never
                    // heard.
                    eprintln!("tasks: sign-in {}: {said} not taken: {code}", session.id());
                    Err(match code {
                        "started_in_app" => started_in_app(),
                        "not_asking" => EngineError {
                            code: "not_asking",
                            message: "The sign-in is not asking for an answer now.",
                        },
                        "not_told" => EngineError {
                            code: "not_told",
                            message: "The question was not heard before this request.",
                        },
                        "too_late" => EngineError {
                            code: "too_late",
                            message: "The question was told more than two minutes ago.",
                        },
                        _ => EngineError {
                            code: "ended",
                            message: "Harness's sign-in ended before the answer reached it.",
                        },
                    })
                }
            }
        }
        _ => unreachable!("only the sign-in's operations"),
    }
}

/// The file, in the state folder beside the store's, keeping the newest
/// sign-in id (#5198): each new id is past both the clock and it.
pub const SIGN_IN_ID_FILE: &str = "sign-in-id";

/// The newest sign-in id kept, or 0.
fn newest_sign_in_id(file: &Path) -> u64 {
    fs::read_to_string(file)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

/// Keeps `id` as the newest, whole or not at all; a failure is said and
/// the clock still counts the next one up.
fn keep_sign_in_id(file: &Path, id: u64) {
    let written = file.with_extension("new");
    let kept = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&written)
        .and_then(|mut out| {
            out.write_all(format!("{id}\n").as_bytes())?;
            out.sync_all()
        })
        .and_then(|()| fs::rename(&written, file));
    if let Err(error) = kept {
        eprintln!("tasks: sign-in {id}: its id not kept: {error}");
    }
}

fn started_in_app() -> EngineError {
    EngineError {
        code: "started_in_app",
        message: "That sign-in was started in the app; it is answered there.",
    }
}

/// One of the app's sign-in operations (#5198), on the app's route only
/// (`serve --app-socket`). A start while the app's own is open gives it
/// back; one while the voice's is open is refused, and the app reads the
/// voice's code with `app_sign_in_state`. The app answers only its own,
/// once it was given the question. Journal lines name the id, the method
/// and the state, never the code, the link or the email. A start may ask
/// for Harness's QR (`"method":"qr"`, #5198); the voice's start is always
/// by code. The start, state and answer replies claim the QR link once per
/// telling ([`SignInSession::app_view_claiming`]); the relay word's reply
/// never holds it.
fn app_sign_in_operation(
    request: &Request,
    starter: &mut Starter,
    sign_in: &mut Option<SignInSession>,
    sign_ins: &mut u64,
    now: Instant,
) -> Result<Value, EngineError> {
    if let Some(session) = sign_in.as_mut() {
        for said in session.tend(now) {
            eprintln!("tasks: sign-in {}: {said}", session.id());
        }
    }
    match request {
        Request::AppSignInStart { method } => {
            match sign_in.as_ref() {
                Some(session) if session.open() && session.by() == SignInBy::Voice => {
                    return Err(EngineError {
                        code: "voice_sign_in_open",
                        message: "A sign-in started by voice is open; read its state.",
                    });
                }
                Some(session) if session.open() => {}
                _ => {
                    *sign_ins += 1;
                    let session = match starter(*method) {
                        Ok(link) => {
                            eprintln!(
                                "tasks: sign-in {sign_ins}: started from the app ({})",
                                method.name()
                            );
                            SignInSession::new(*sign_ins, link, now)
                        }
                        Err(code) => {
                            eprintln!(
                                "tasks: sign-in {sign_ins}: not started from the app: {code}"
                            );
                            SignInSession::failed(*sign_ins, &code)
                        }
                    };
                    let mut session = session.started_by(SignInBy::App, *method);
                    for said in session.tend(now) {
                        eprintln!("tasks: sign-in {}: {said}", session.id());
                    }
                    *sign_in = Some(session);
                }
            }
            Ok(sign_in.as_mut().expect("just set").app_view_claiming(now))
        }
        Request::AppSignInState {} => Ok(sign_in.as_mut().map_or_else(
            || json!({"sign_in": "none", "revision": 0}),
            |session| session.app_view_claiming(now),
        )),
        Request::AppSignInAnswer { id, answer } => {
            let session = sign_in.as_mut().ok_or(EngineError {
                code: "not_asking",
                message: "No sign-in is asking for an answer.",
            })?;
            let said = if *answer == Answer::Yes { "yes" } else { "no" };
            match session.answer_from_app(*id, *answer == Answer::Yes, now) {
                Ok(()) => {
                    eprintln!(
                        "tasks: sign-in {}: answered {said} in the app",
                        session.id()
                    );
                    Ok(session.app_view_claiming(now))
                }
                Err(code) => {
                    eprintln!(
                        "tasks: sign-in {}: {said} from the app not taken: {code}",
                        session.id()
                    );
                    Err(match code {
                        "not_this_sign_in" => EngineError {
                            code: "not_this_sign_in",
                            message: "That sign-in is not the one open.",
                        },
                        "started_by_voice" => EngineError {
                            code: "started_by_voice",
                            message: "That sign-in was started by voice; it is answered aloud.",
                        },
                        "not_asking" => EngineError {
                            code: "not_asking",
                            message: "The sign-in is not asking for an answer now.",
                        },
                        "not_read" => EngineError {
                            code: "not_read",
                            message: "The app has not been given the question yet.",
                        },
                        "too_late" => EngineError {
                            code: "too_late",
                            message: "The question was given more than two minutes ago.",
                        },
                        _ => EngineError {
                            code: "ended",
                            message: "Harness's sign-in ended before the answer reached it.",
                        },
                    })
                }
            }
        }
        Request::AppSignInRelay { id, delivered } => {
            let session = sign_in.as_mut().ok_or(EngineError {
                code: "not_this_sign_in",
                message: "No sign-in is open.",
            })?;
            if session.relayed(*id, *delivered).is_err() {
                return Err(EngineError {
                    code: "not_this_sign_in",
                    message: "That sign-in is not the one open.",
                });
            }
            if !*delivered {
                eprintln!(
                    "tasks: sign-in {}: not handed to the app's backend",
                    session.id()
                );
            }
            Ok(session.app_view(now))
        }
        _ => unreachable!("only the app's sign-in operations"),
    }
}

/// The targets the person's machines give (`serve
/// --targets-from-machines`): one for each machine but the lamp itself, at
/// most 8, newest first as Harness lists them (the lamp itself is kept only
/// through [`write_targets_from_machines`]'s `chosen`, #5978). The first is `office`, the
/// alias the voice asks for unless told another (`LAMP_TASKS_TARGET`); each
/// other is its Harness name made into an alias (`MacBook Air` is
/// `macbook-air`), or `computer` with none, and `-2`, `-3` … where two
/// would be the same. Each names [`MACHINES_PROJECT`] and `engine`.
pub fn targets_from_machines(
    machines: &[AccountMachine],
    engine: EngineKind,
) -> BTreeMap<String, Target> {
    from_machines(machines, engine, &BTreeMap::new()).0
}

/// Each computer's own name by its alias, as [`targets_from_machines`]
/// names them: its Harness name, else its hostname, as a label of at most
/// [`MOST_NAME_BYTES`] with no control characters; none where nothing is
/// left (#1676).
pub fn names_from_machines(machines: &[AccountMachine]) -> BTreeMap<String, String> {
    from_machines(machines, EngineKind::Claude, &BTreeMap::new()).1
}

/// A machine's name as said to the person: control characters out, spaces
/// at the ends trimmed, cut to [`MOST_NAME_BYTES`] on a character boundary.
fn label_of(label: &str) -> Option<String> {
    let clean: String = label.chars().filter(|c| !c.is_control()).collect();
    let mut name = String::new();
    for c in clean.trim().chars() {
        if name.len() + c.len_utf8() > MOST_NAME_BYTES {
            break;
        }
        name.push(c);
    }
    let name = name.trim_end().to_owned();
    (!name.is_empty()).then_some(name)
}

/// `chosen` gives a machine, by id, another engine than `engine`: the one
/// that computer is known to have (`serve --engines-from-machines`, #5199,
/// [`crate::readiness::Known::chosen`]). Empty without it. The lamp's own
/// machine (`current`) is a target only where `chosen` gives it an
/// engine, the lamp's default ([`lamp_order`]; `LAMP_HERMES_ON_LAMP`,
/// #5978; `LAMP_OPENCLAW_ON_LAMP`, #6226; any engine Harness reports there,
/// #6492), never a cloud one: [`LAMP_TARGET`] in [`LAMP_PROJECT`],
/// with no name, and then at most 7 computers, so the file keeps its 8.
fn from_machines(
    machines: &[AccountMachine],
    engine: EngineKind,
    chosen: &BTreeMap<String, EngineKind>,
) -> (BTreeMap<String, Target>, BTreeMap<String, String>) {
    let mut targets = BTreeMap::new();
    let mut names = BTreeMap::new();
    let lamp = machines.iter().find(|m| m.current).and_then(|m| {
        chosen
            .get(&m.machine_id)
            // Any engine of the lamp's (#6492), never one in a maker's cloud.
            .filter(|engine| !engine.cloud())
            .map(|engine| (m, *engine))
    });
    let most = if lamp.is_some() { 7 } else { 8 };
    for (index, machine) in machines
        .iter()
        .filter(|m| !m.current)
        .take(most)
        .enumerate()
    {
        let base = if index == 0 {
            "office".to_owned()
        } else {
            alias_of(&machine.label)
        };
        let mut alias = base.clone();
        let mut next = 2;
        while targets.contains_key(&alias) || (lamp.is_some() && alias == LAMP_TARGET) {
            alias = format!("{base}-{next}");
            next += 1;
        }
        if let Some(name) = label_of(&machine.label) {
            names.insert(alias.clone(), name);
        }
        targets.insert(
            alias,
            Target {
                machine_id: machine.machine_id.clone(),
                project: MACHINES_PROJECT.into(),
                engine: chosen.get(&machine.machine_id).copied().unwrap_or(engine),
            },
        );
    }
    if let Some((lamp, engine)) = lamp {
        targets.insert(
            LAMP_TARGET.to_owned(),
            Target {
                machine_id: lamp.machine_id.clone(),
                project: LAMP_PROJECT.into(),
                engine,
            },
        );
    }
    (targets, names)
}

/// The lamp's own work folder, [`LAMP_PROJECT`] under `home`, `lampos`'s
/// (#5978): made here when it is not there, 0700, since Harness makes
/// only a `~/harnesses/<name>` folder. A failure is said; the hand-over
/// then says the folder is missing. The lamp's guidance for its `engine`,
/// Hermes or OpenClaw, its `AGENTS.md`
/// ([`crate::hermes_config::write_guidance`],
/// [`crate::openclaw_config::write_guidance`]), is written in it when what
/// is there differs, with one journal line. OpenClaw's names `web_search`
/// only while its search is on ([`openclaw_search_off`]).
fn make_lamp_folder(home: &Path, engine: EngineKind) {
    make_lamp_folder_with(
        home,
        engine,
        Path::new(crate::hermes_config::SEARCH_TOKEN_PATH),
        Path::new(lamp_update::openclaw_install::SEARXNG_DIR),
    );
}

/// [`make_lamp_folder`] with OpenClaw's search read from `search_token`
/// and `searxng_dir`, as [`set_up_openclaw`] reads them.
fn make_lamp_folder_with(home: &Path, engine: EngineKind, search_token: &Path, searxng_dir: &Path) {
    let folder = lamp_folder(home);
    if !folder.is_dir() {
        let made = fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder);
        if let Err(error) = made {
            eprintln!("tasks: the lamp's own work folder not made: {error}");
            return;
        }
    }
    let (name, written) = match engine {
        EngineKind::Openclaw => (
            "OpenClaw",
            crate::openclaw_config::write_guidance(
                &folder,
                openclaw_search_off(search_token, searxng_dir).is_none(),
            ),
        ),
        EngineKind::Hermes => ("Hermes", crate::hermes_config::write_guidance(&folder)),
        // Another engine Harness runs on the lamp (#6492): the folder only.
        // The guidance files are Hermes's and OpenClaw's own settings
        // lamp-update installs; any other engine reads its own, as Harness
        // starts it.
        _ => return,
    };
    match written {
        Ok(true) => eprintln!("tasks: the lamp's guidance for {name} written"),
        Ok(false) => {}
        Err(error) => eprintln!("tasks: the lamp's guidance for {name} not written: {error}"),
    }
}

/// The lamp's own work folder, [`LAMP_PROJECT`] under `home`.
fn lamp_folder(home: &Path) -> PathBuf {
    home.join(LAMP_PROJECT.trim_start_matches("~/"))
}

/// `LAMP_OPENCLAW_ON_LAMP` (#6226): OpenClaw's settings written at the
/// part's start ([`crate::openclaw_config::write`]) under `state_dir`, for
/// lamp-cloud's forwarder, with the lamp's work folder under `home` its
/// workspace, the lamp's skills when `skills` and V1's tool grants when
/// `v1` (`LAMP_OPENCLAW_V1_TOOLS`, #7245). Run as `lampos`, OpenClaw's own
/// user, at every start (on a thread of its own: it waits for OpenClaw's
/// gateway to check the text, minutes at most, #7268), so an existing
/// lamp's file is brought up to date on its next start or update. One
/// journal line, and one per wait; no token is in the file. `web_search`
/// through lamp-cloud only while its search token (`search_token`) is
/// there and not empty and the SearXNG plugin's folder (`searxng_dir`,
/// `lamp_update::openclaw_install::SEARXNG_DIR`, put in by an install
/// with it) is there; without either the line says which.
pub fn set_up_openclaw(
    state_dir: &Path,
    home: &Path,
    skills: bool,
    v1: bool,
    search_token: &Path,
    searxng_dir: &Path,
) -> String {
    let workspace = lamp_folder(home);
    let search_off = openclaw_search_off(search_token, searxng_dir);
    let search = search_off.is_none();
    match crate::openclaw_config::write(
        state_dir,
        HERMES_FORWARDER_PORT,
        &workspace,
        skills,
        v1,
        search,
    ) {
        Ok(changed) => format!(
            "tasks: OpenClaw's settings for the lamp's DeepSeek: config {}{}{}{}",
            if changed { "written" } else { "unchanged" },
            if skills {
                ""
            } else {
                ", the lamp's skills off"
            },
            if v1 { "" } else { ", V1's tools off" },
            search_off.unwrap_or_default()
        ),
        Err(error) => format!("tasks: OpenClaw's settings not written: {error}"),
    }
}

/// Why OpenClaw's `web_search` through lamp-cloud is off, as the start's
/// line ends, or `None` when it is on: both lamp-cloud's search token and
/// the SearXNG plugin's folder there, so `plugins.load.paths` never names
/// a folder an install left out.
fn openclaw_search_off(search_token: &Path, searxng_dir: &Path) -> Option<&'static str> {
    if !search_token_there(search_token) {
        Some(", web search off: no search token")
    } else if !searxng_dir.is_dir() {
        Some(", web search off: no SearXNG plugin")
    } else {
        None
    }
}

/// How long, after the agents' settings are written at the part's start
/// without lamp-cloud's search token, lamp-tasks looks for it to write them
/// again with web search ([`write_settings`]): lamp-cloud makes it as its
/// forwarder starts, and lamp-tasks may start first (no unit order between
/// them; a round restarts the parts one by one).
pub const SEARCH_TOKEN_WAIT: Duration = Duration::from_secs(120);
/// How often that wait looks.
pub const SEARCH_TOKEN_LOOK: Duration = Duration::from_secs(2);
/// How often, past that wait, lamp-tasks still looks for lamp-cloud's
/// forwarder token while Hermes' settings are unwritten for want of it
/// ([`write_settings`], #9083): after a factory reset lamp-cloud may come up
/// later than the wait, and Hermes has no provider until they are written.
pub const FORWARDER_TOKEN_LOOK: Duration = Duration::from_secs(30);

/// Whether `search_token` is there and not empty.
fn search_token_there(search_token: &Path) -> bool {
    fs::metadata(search_token).is_ok_and(|file| file.is_file() && file.len() > 0)
}

/// Whether `search_token` is there and not empty, looked at every `every`
/// for up to `wait`.
pub fn wait_for_search_token(search_token: &Path, wait: Duration, every: Duration) -> bool {
    let until = Instant::now() + wait;
    loop {
        if search_token_there(search_token) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(every);
    }
}

/// The agents' settings written by `write` at once, with or without
/// lamp-cloud's search token, so nothing else in them waits for it; with
/// none there yet, written once more if it comes within `wait` (looked at
/// every `every`), then with web search. With `owed`, lamp-cloud's forwarder
/// token Hermes' settings need, not there at the last write (still missing,
/// or come during the wait with no search token after it: Seventh's P2 on
/// #9089): looked for every `late` for as long as it takes and written once
/// more as it comes, then,
/// its search token not there yet, once more if it comes within `wait`
/// (#9083: after a factory reset,
/// lamp-cloud's forwarder may start past `wait`, and Hermes would have no
/// provider until lamp-tasks restarted). How many writes ran.
pub fn write_settings(
    search_token: &Path,
    owed: Option<&Path>,
    wait: Duration,
    every: Duration,
    late: Duration,
    mut write: impl FnMut(),
) -> usize {
    // Whether the last write had the forwarder token: looked at before it,
    // so one that comes during a write is written again, never missed.
    let mut owed_in = owed.is_none_or(search_token_there);
    let had = search_token_there(search_token);
    write();
    let mut writes = 1;
    if !had && wait_for_search_token(search_token, wait, every) {
        owed_in = owed.is_none_or(search_token_there);
        write();
        writes += 1;
    }
    // ponytail: one file looked at every `late` until it comes, forever on a
    // lamp whose lamp-cloud never makes it; a stat a look.
    if let Some(owed) = owed
        && !owed_in
    {
        while !search_token_there(owed) {
            std::thread::sleep(late);
        }
        write();
        writes += 1;
        // Its search token comes a moment after it, as at the start: the
        // same wait, then once more with web search (the Reviewer-lead's P3
        // on #9089).
        if !search_token_there(search_token) && wait_for_search_token(search_token, wait, every) {
            write();
            writes += 1;
        }
    }
    writes
}

/// `LAMP_HERMES_ON_LAMP` (#5978): Hermes' settings written at the part's
/// start ([`crate::hermes_config::write`]) under `hermes_home`, for
/// lamp-cloud's forwarder, with its local token read from `token_path` and
/// its search-only token from `search_token_path` (web search through the
/// lamp first; none yet, Hermes's keyless pool alone, said in the line).
/// Run as `lampos`, Hermes' own user (`hermes_config`). One journal line, never the token: a missing token skips it.
pub fn set_up_hermes(hermes_home: &Path, token_path: &Path, search_token_path: &Path) -> String {
    let token = match fs::read_to_string(token_path) {
        Ok(token) => token,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return "tasks: Hermes' settings not written: no forwarder token yet".to_owned();
        }
        Err(error) => {
            return format!("tasks: Hermes' settings not written: the token not read ({error})");
        }
    };
    let search = fs::read_to_string(search_token_path)
        .ok()
        .map(|search| search.trim().to_owned())
        .filter(|search| crate::hermes_config::token_is_plain(search));
    match crate::hermes_config::write(
        hermes_home,
        HERMES_FORWARDER_PORT,
        token.trim(),
        search.as_deref(),
    ) {
        Ok(written) => format!(
            "tasks: Hermes' settings for the lamp's DeepSeek: config {}, env {}, web search {}",
            if written.config_changed {
                "written"
            } else {
                "unchanged"
            },
            if written.env_changed {
                "written"
            } else {
                "unchanged"
            },
            if search.is_some() {
                "through the lamp first"
            } else {
                "keyless only (no search token)"
            }
        ),
        Err(error) => format!("tasks: Hermes' settings not written: {error}"),
    }
}

/// The longest name a computer is told by (#1676).
pub const MOST_NAME_BYTES: usize = 64;

/// The computers' names beside a targets file: `targets.names.json` beside
/// `targets.json` (#1676). A file of its own, so an older build, which never
/// reads it, keeps its hand-overs on a rollback.
pub fn names_path(targets: &Path) -> PathBuf {
    targets.with_extension("names.json")
}

/// The computers' names, read as strictly as the targets: `{"version":1,
/// "names":{ALIAS:NAME}}`, an owned 0600 file of at most 16384 bytes, each
/// alias a target alias's shape and once, each name at most
/// [`MOST_NAME_BYTES`], with no control characters and no spaces at the
/// ends. Anything else is an error, and the voice then says what it says
/// today.
pub fn read_target_names(path: &Path) -> io::Result<BTreeMap<String, String>> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Document {
        version: u32,
        names: serde_json::Map<String, Value>,
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(at(path))?;
    let metadata = file.metadata().map_err(at(path))?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.mode() & 0o7777 != 0o600
        || metadata.len() > 16_384
    {
        return Err(invalid(
            "names must be an owned unlinked 0600 regular file at most 16384 bytes",
        ));
    }
    let mut bytes = Vec::new();
    file.take(16_385).read_to_end(&mut bytes)?;
    let document: Document =
        serde_json::from_slice(&bytes).map_err(|_| invalid("invalid names JSON"))?;
    if document.version != 1 || document.names.len() > 32 {
        return Err(invalid("names requires version 1 and at most 32"));
    }
    // A key twice is refused: the map read above keeps only the last.
    if duplicate_key(&bytes) {
        return Err(invalid("a name given twice"));
    }
    let mut names = BTreeMap::new();
    for (alias, name) in document.names {
        let Some(name) = name.as_str() else {
            return Err(invalid("a name that is not text"));
        };
        if alias.is_empty()
            || alias.len() > 40
            || !alias
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            || label_of(name).as_deref() != Some(name)
        {
            return Err(invalid("invalid name"));
        }
        names.insert(alias, name.to_owned());
    }
    Ok(names)
}

/// Whether `names` in a names file has a key twice, read from the bytes.
fn duplicate_key(bytes: &[u8]) -> bool {
    struct Keys;
    impl<'de> serde::de::Visitor<'de> for Keys {
        type Value = bool;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a map")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(self, mut access: M) -> Result<bool, M::Error> {
            let mut seen = BTreeSet::new();
            let mut twice = false;
            while let Some(key) = access.next_key::<String>()? {
                twice |= !seen.insert(key);
                access.next_value::<serde::de::IgnoredAny>()?;
            }
            Ok(twice)
        }
    }
    struct Names(bool);
    impl<'de> Deserialize<'de> for Names {
        fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct Top;
            impl<'de> serde::de::Visitor<'de> for Top {
                type Value = bool;
                fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str("a names file")
                }
                fn visit_map<M: serde::de::MapAccess<'de>>(
                    self,
                    mut access: M,
                ) -> Result<bool, M::Error> {
                    let mut twice = false;
                    while let Some(key) = access.next_key::<String>()? {
                        if key == "names" {
                            twice |= access.next_value_seed(KeysSeed)?;
                        } else {
                            access.next_value::<serde::de::IgnoredAny>()?;
                        }
                    }
                    Ok(twice)
                }
            }
            deserializer.deserialize_map(Top).map(Names)
        }
    }
    struct KeysSeed;
    impl<'de> serde::de::DeserializeSeed<'de> for KeysSeed {
        type Value = bool;
        fn deserialize<D: serde::Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<bool, D::Error> {
            deserializer.deserialize_map(Keys)
        }
    }
    serde_json::from_slice::<Names>(bytes).is_ok_and(|names| names.0)
}

/// A machine's name as a target alias: lower case letters and digits, one
/// `-` between words, at most 32 bytes; `computer` when nothing is left.
fn alias_of(label: &str) -> String {
    let mut alias = String::new();
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            if alias.len() >= 32 {
                break;
            }
            alias.push(c.to_ascii_lowercase());
        } else if !alias.is_empty() && !alias.ends_with('-') {
            alias.push('-');
        }
    }
    let alias = alias.trim_end_matches('-');
    if alias.is_empty() {
        "computer".into()
    } else {
        alias.into()
    }
}

/// What one write from the machines did, for the journal.
#[derive(Debug, PartialEq, Eq)]
pub struct Written {
    /// The targets file changed: written, or removed.
    pub changed: bool,
    pub said: String,
}

/// The file beside the targets that names what this part wrote there: the
/// sha256 of each version it may have left, one a line.
fn written_mark(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".from-machines");
    PathBuf::from(name)
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Written beside and renamed over, 0600, synced: a reader sees the old
/// file or the new one, never half of one.
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".next-{}", std::process::id()));
    let next = PathBuf::from(name);
    let _ = fs::remove_file(&next);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&next)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&next, path)
}

/// Write the targets file from the person's machines (`serve
/// --targets-from-machines`), only where the file is this part's to write:
/// there is none, or it is one this part wrote (its sha256 is in the mark
/// beside it). A file someone wrote by hand, or a pairing, is never
/// touched. With no machine but the lamp, a file this part wrote is
/// removed: there is no computer any more. The mark is written before the
/// file, naming both the file there and the new one, so a stop between
/// the two never leaves a file of its own looking like someone else's.
/// `chosen` gives a machine another engine than `engine` ([`from_machines`]).
pub fn write_targets_from_machines(
    path: &Path,
    machines: &[AccountMachine],
    engine: EngineKind,
    chosen: &BTreeMap<String, EngineKind>,
) -> io::Result<Written> {
    let said = |changed: bool, said: String| Ok(Written { changed, said });
    let mark = written_mark(path);
    let present = match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let marked = match fs::read_to_string(&mark) {
        Ok(text) => text.lines().map(str::to_owned).collect::<Vec<_>>(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    if let Some(bytes) = &present
        && !marked.contains(&sha256_hex(bytes))
    {
        return said(
            false,
            "the targets file was not written from the machines; it is left as it is".into(),
        );
    }
    let (targets, names) = from_machines(machines, engine, chosen);
    let names_file = names_path(path);
    if targets.is_empty() {
        if present.is_some() {
            fs::remove_file(path)?;
            let _ = fs::remove_file(&mark);
            let _ = fs::remove_file(&names_file);
            return said(
                true,
                "no machine but the lamp: the task targets written before are removed".into(),
            );
        }
        return said(false, "no machine but the lamp: no task targets".into());
    }
    let mut bytes =
        serde_json::to_vec(&json!({"version":1,"targets":targets})).map_err(io::Error::other)?;
    bytes.push(b'\n');
    let count = targets.len();
    let targets_changed = present.as_deref() != Some(bytes.as_slice());
    if targets_changed {
        let new = sha256_hex(&bytes);
        let lines = present
            .as_deref()
            .map(sha256_hex)
            .into_iter()
            .chain([new.clone()])
            .collect::<Vec<_>>()
            .join("\n");
        write_atomically(&mark, format!("{lines}\n").as_bytes())?;
        write_atomically(path, &bytes)?;
        write_atomically(&mark, format!("{new}\n").as_bytes())?;
    }
    // The names beside them, only where the targets are this part's own.
    let names_changed = keep_names(&names_file, &names)?;
    let said_now = match (targets_changed, names_changed) {
        (true, _) => format!("{count} task targets written from the machines"),
        (false, true) => format!("{count} task targets from the machines, their names written"),
        (false, false) => format!("{count} task targets from the machines, unchanged"),
    };
    said(targets_changed || names_changed, said_now)
}

/// The names file as `names` says: written whole when it differs, removed
/// when there are none. Whether it changed.
fn keep_names(path: &Path, names: &BTreeMap<String, String>) -> io::Result<bool> {
    let present = match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if names.is_empty() {
        if present.is_some() {
            fs::remove_file(path)?;
            return Ok(true);
        }
        return Ok(false);
    }
    let mut bytes =
        serde_json::to_vec(&json!({"version":1,"names":names})).map_err(io::Error::other)?;
    bytes.push(b'\n');
    if present.as_deref() == Some(bytes.as_slice()) {
        return Ok(false);
    }
    write_atomically(path, &bytes)?;
    Ok(true)
}

/// The targets written from the machines ([`write_targets_from_machines`]),
/// and what the journal says of it: a change reads the file at once.
fn machines_written(
    path: &Path,
    listed: &[AccountMachine],
    wanted: EngineKind,
    chosen: &BTreeMap<String, EngineKind>,
    targets_due: &mut Instant,
) -> String {
    match write_targets_from_machines(path, listed, wanted, chosen) {
        Ok(written) => {
            if written.changed {
                // Read at once, not a minute later.
                *targets_due = Instant::now();
            }
            written.said
        }
        Err(error) => format!("task targets not written from the machines: {error}"),
    }
}

/// Harness signed out (#6407): the lamp's own target, from the lamp
/// itself, not from the machines (which need the sign-in). With the lamp's
/// side on and the targets written by this part
/// ([`write_targets_from_machines`]), the lamp alone, under this computer's
/// own id, with the first of its engines installed here
/// ([`lamp_engine_here`]); none installed, a lamp target written so before
/// is removed. Signed in, or offline, the machines write the targets, as
/// before, and nothing is done here. What it did, for the journal; `None`:
/// nothing to do.
fn lamp_here_written(
    later: &SetUpLater,
    sign_in: SignIn,
    computer: Option<&str>,
    targets: &BTreeMap<String, Target>,
    targets_due: &mut Instant,
) -> Option<String> {
    let (Some(side), Some(wanted), SignIn::Out) =
        (later.lamp.as_ref(), later.from_machines, sign_in)
    else {
        return None;
    };
    let Some(computer) = computer.filter(|id| this_computer(id)) else {
        return Some(
            "Harness signed out and names no id for this computer: the lamp is no target".into(),
        );
    };
    let lamp = AccountMachine {
        machine_id: computer.to_owned(),
        label: String::new(),
        current: true,
        status: None,
    };
    // Signed out, Harness's engines look can't say what is here (#6407):
    // the lamp's engines are the ones switched on whose program is here,
    // until a look signed in reports again (#6492).
    let here: Vec<EngineKind> = side
        .order
        .iter()
        .copied()
        .filter(|engine| installed_here(side, *engine))
        .collect();
    if let Ok(mut reported) = side.reported.lock() {
        *reported = Some(here);
    }
    let chosen = match lamp_engine_here(side) {
        Some(engine) => {
            make_lamp_folder(&side.home, engine);
            BTreeMap::from([(computer.to_owned(), engine)])
        }
        // Not installed here: a target written so before goes; any other is
        // left for the machines to write once signed in.
        None if targets
            .get(LAMP_TARGET)
            .is_some_and(|target| this_computer(&target.machine_id)) =>
        {
            BTreeMap::new()
        }
        None => return Some(
            "Harness signed out, and no engine of the lamp's installed here: the lamp is no target"
                .into(),
        ),
    };
    Some(
        match write_targets_from_machines(&later.targets, &[lamp], wanted, &chosen) {
            Ok(written) => {
                if written.changed {
                    *targets_due = Instant::now();
                }
                match chosen.values().next() {
                    Some(engine) => format!(
                        "Harness signed out: the lamp's own target, {}, under this computer's own id; {}",
                        engine.argument(),
                        written.said
                    ),
                    None => format!(
                        "Harness signed out, and no engine of the lamp's installed here: {}",
                        written.said
                    ),
                }
            }
            Err(error) => format!("the lamp's own target not written signed out: {error}"),
        },
    )
}

/// How soon after one early refusal another may make the part look at the
/// machines again (`serve --engines-from-machines`, #5199).
pub const RELOOK_AFTER: Duration = Duration::from_secs(30);

/// The engines file written again from what is known, for the targets the
/// file names now ([`write_engines`]): a change reads it at once. One
/// journal line a change.
fn keep_engines(targets: &Path, known: &Known, said: &mut String, targets_due: &mut Instant) {
    let now = match read_targets(targets) {
        Ok(current) => match write_engines(targets, &current, known, unix_ms()) {
            Ok(written) => {
                if written.changed {
                    *targets_due = Instant::now();
                }
                written.said
            }
            Err(error) => format!("the engines file not written: {error}"),
        },
        // No targets, or not valid: nothing is said of their computers.
        Err(_) => match write_engines(targets, &BTreeMap::new(), known, unix_ms()) {
            Ok(written) => written.said,
            Err(error) => format!("the engines file not written: {error}"),
        },
    };
    if now != *said {
        eprintln!("tasks: {now}");
        *said = now;
    }
}

/// The engines file read again (`serve --engines-from-machines`, #5199):
/// what is known of each target's computer, fresh now. A missing or bad
/// file is nothing known, and nothing is refused from it.
fn look_at_engines(engine: &mut Engine<Store>, targets: &Path, said: &mut String) {
    let (known, now) = match read_engines(&engines_path(targets)) {
        Ok(read) => {
            let at = unix_ms();
            let count = read.len();
            let fresh = read
                .into_iter()
                .map(|(alias, computer)| (alias, computer.fresh(at)))
                .collect();
            (fresh, format!("engines known for {count} computers read"))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            (BTreeMap::new(), "no engines file".to_owned())
        }
        Err(error) => (
            BTreeMap::new(),
            format!("the engines file is not valid ({error}); nothing is refused from it"),
        ),
    };
    engine.set_readiness(known);
    if now != *said {
        eprintln!("tasks: {now}");
        *said = now;
    }
}

/// The looks at the computers' engines (`serve --engines-from-machines`):
/// one at a time, on a thread of their own over the engines lane, so a
/// computer that takes its 30 s never holds up a hand-over or a read.
struct Probes {
    lane: Option<Arc<dyn EnginesLane>>,
    queue: std::collections::VecDeque<String>,
    busy: bool,
    done: (mpsc::Sender<Probed>, Receiver<Probed>),
}
/// One look: the machine, what it said or why not, and how long it took.
type Probed = (String, Result<Vec<EngineRow>, String>, u128);
/// The most machines waiting for a look: the targets' and the listed ones.
const MOST_PROBES_QUEUED: usize = 16;

impl Probes {
    fn new(lane: Option<Arc<dyn EnginesLane>>) -> Self {
        Self {
            lane,
            queue: Default::default(),
            busy: false,
            done: mpsc::channel(),
        }
    }

    /// Each of `machines` is looked at once more, in turn; one already
    /// waiting isn't added twice.
    fn ask(&mut self, machines: impl IntoIterator<Item = String>) {
        if self.lane.is_none() {
            return;
        }
        for machine in machines {
            if !self.queue.contains(&machine) && self.queue.len() < MOST_PROBES_QUEUED {
                self.queue.push_back(machine);
            }
        }
    }

    /// The looks that came back; and the next one started, if none is out.
    fn tend(&mut self) -> Vec<Probed> {
        let mut back = Vec::new();
        while let Ok(one) = self.done.1.try_recv() {
            self.busy = false;
            back.push(one);
        }
        if self.busy {
            return back;
        }
        let (Some(lane), Some(machine)) = (self.lane.clone(), self.queue.pop_front()) else {
            return back;
        };
        let sender = self.done.0.clone();
        let on = machine.clone();
        let started = thread::Builder::new()
            .name("tasks-engines".into())
            .spawn(move || {
                let began = Instant::now();
                let rows = lane.engines(&on);
                let _ = sender.send((on, rows, began.elapsed().as_millis()));
            });
        match started {
            Ok(_) => self.busy = true,
            Err(_) => back.push((machine, Err("spawn_failed".into()), 0)),
        }
        back
    }
}

/// The computers' names read again (`serve --set-up-later`): a missing
/// names file is none, and one that is not valid is none too, said once,
/// so the voice says what it says today (#1676).
fn look_at_names(engine: &mut Engine<Store>, targets: &Path, said: &mut String) {
    let (names, now) = match read_target_names(&names_path(targets)) {
        Ok(names) => {
            let count = names.len();
            (names, format!("{count} computer names"))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            (BTreeMap::new(), "no computer names".to_owned())
        }
        Err(error) => (
            BTreeMap::new(),
            format!("computer names not valid ({error}); none are told"),
        ),
    };
    engine.set_names(names);
    if now != *said {
        eprintln!("tasks: {now}");
        *said = now;
    }
}

/// What makes a targets file another one: written again in place, or
/// replaced by a rename.
#[derive(Clone, Copy, PartialEq, Eq)]
struct FileIdentity {
    dev: u64,
    ino: u64,
    len: u64,
    modified: i64,
    nanos: i64,
}

/// The longest the lamp is said to be starting ([`starting_settled`]), so
/// a Harness that never answers is told as not set up again, as before.
const STARTING_AT_MOST: Duration = Duration::from_secs(180);

/// Whether the first look at the targets after a start or a sign-in has
/// settled, `since` it began: the targets file was read (this is asked
/// right after a look) and the sign-in answered: signed out, the lamp's
/// own target is written from the lamp itself (offline, as kept); signed
/// in, the machines have answered too (`from_machines`). No Harness at
/// all, failed sign-in reads let go ([`SIGN_IN_FAILED_READS`]), or [`STARTING_AT_MOST`]: settled.
fn starting_settled(
    found: &SetUp,
    from_machines: bool,
    machines_answered: bool,
    no_harness: bool,
    since: Duration,
) -> bool {
    no_harness
        || since >= STARTING_AT_MOST
        || match found.sign_in {
            None => found.sign_in_failures >= SIGN_IN_FAILED_READS,
            // Offline, the machines are not asked: the targets are as kept.
            Some(SignIn::Out | SignIn::Offline) => true,
            Some(SignIn::In) => !from_machines || machines_answered,
        }
}

/// Read the targets again when the file changed (`serve --set-up-later`).
/// The same strictness as at start ([`read_targets_or_newer`]): valid ones
/// are used from now on; ones for a newer build turn hand-overs off; a
/// file that is gone leaves no target; and one that is not valid keeps the
/// targets before it, and says so. `seen` is the file as last read: `None`
/// before the first look, `Some(None)` while there is no file.
fn look_at_targets(
    engine: &mut Engine<Store>,
    path: &Path,
    seen: &mut Option<Option<FileIdentity>>,
    found: &mut SetUp,
) {
    let identity = fs::symlink_metadata(path)
        .ok()
        .map(|metadata| FileIdentity {
            dev: metadata.dev(),
            ino: metadata.ino(),
            len: metadata.len(),
            modified: metadata.mtime(),
            nanos: metadata.mtime_nsec(),
        });
    if *seen == Some(identity) {
        return;
    }
    let first = seen.is_none();
    *seen = Some(identity);
    let read = match read_targets_or_newer(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Ok(BTreeMap::new())),
        read => read,
    };
    // One line a change, with how many and never their names: a target's
    // alias may be a computer's name.
    let said = match read {
        Ok(Ok(targets)) => {
            let count = targets.len();
            match engine.set_targets(targets) {
                Ok(()) => {
                    found.targets_invalid = false;
                    format!("{count} task targets")
                }
                Err(_) => {
                    found.targets_invalid = true;
                    "task targets not valid; the ones before are kept".into()
                }
            }
        }
        Ok(Err(version)) => {
            found.targets_invalid = false;
            engine.targets_newer(version);
            format!("task targets for a newer build (version {version}); hand-overs are off")
        }
        Err(error) => {
            found.targets_invalid = true;
            format!("task targets not valid ({error}); the ones before are kept")
        }
    };
    if !first {
        eprintln!("tasks: the targets file changed: {said}");
    }
}

/// The `wait`s held, one a machine, and the agents' ends they brought that
/// are still to be read.
struct Waits {
    lane: Option<Arc<dyn WaitLane>>,
    held: BTreeMap<String, Held>,
    /// When the next `wait` on a machine may start.
    rest: BTreeMap<String, Instant>,
    /// Tasks whose agent ended, to be read at once.
    pushes: BTreeSet<u64>,
    ended: (mpsc::Sender<WaitEnd>, Receiver<WaitEnd>),
    /// Each `wait` started is numbered, so an answer is matched to the one
    /// that gave it: a cancelled `wait` that answers late, after another on
    /// the same agents replaced it, is dropped (#1157 review).
    next: u64,
}
/// What one `wait` came back with: its machine, its number, and the ends it
/// brought or why it failed.
type WaitEnd = (String, u64, Result<Vec<Ended>, String>);
struct Held {
    number: u64,
    agents: Vec<String>,
    cancel: Arc<AtomicBool>,
    began: Instant,
}

impl Waits {
    fn new(lane: Option<Arc<dyn WaitLane>>) -> Self {
        Self {
            lane,
            held: BTreeMap::new(),
            rest: BTreeMap::new(),
            pushes: BTreeSet::new(),
            ended: mpsc::channel(),
            next: 0,
        }
    }

    /// Takes what came back, and holds one `wait` a machine on exactly the
    /// agents the watch looks at there: one whose set changed is cancelled
    /// and started again with the new set. A task already pushed and not
    /// yet read, or whose latest read was a push (`pushed`), is left out
    /// until the watch's own next read of it: one agent Harness keeps
    /// calling done never holds up the others on its machine (the reviewer
    /// on #1157). A task a held `watch` follows (`followed`, `serve
    /// --push-watch`) is left out too.
    fn tend(
        &mut self,
        watched: &[Watched],
        pushed: &BTreeSet<u64>,
        followed: &BTreeSet<u64>,
        now: Instant,
    ) {
        let Some(lane) = self.lane.clone() else {
            return;
        };
        let watched = &crate::direct::harness_watched(watched);
        while let Ok((machine, number, result)) = self.ended.1.try_recv() {
            let Some(held) = self.held.get(&machine).filter(|held| held.number == number) else {
                continue;
            };
            let took = held.began.elapsed().as_millis();
            self.held.remove(&machine);
            match result {
                Ok(ended) if ended.is_empty() => {}
                Ok(ended) => {
                    let named: Vec<String> = ended
                        .iter()
                        .map(|end| {
                            let task = watched
                                .iter()
                                .find(|w| w.machine_id == machine && w.agent_id == end.agent_id);
                            if let Some(task) = task {
                                self.pushes.insert(task.task_id);
                            }
                            format!(
                                "task {} {}",
                                task.map_or("?".into(), |task| task.task_id.to_string()),
                                end.state
                            )
                        })
                        .collect();
                    eprintln!(
                        "tasks: wait on {machine} came back after {took} ms: {}",
                        named.join(", ")
                    );
                    self.rest.insert(machine, now + WAIT_AGAIN);
                }
                Err(code) if code == "cancelled" => {}
                Err(code) => {
                    eprintln!("tasks: wait on {machine} failed after {took} ms ({code})");
                    self.rest.insert(machine, now + WAIT_BACKOFF);
                }
            }
        }
        let mut wanted: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for task in watched.iter().filter(|task| {
            !pushed.contains(&task.task_id)
                && !self.pushes.contains(&task.task_id)
                && !followed.contains(&task.task_id)
        }) {
            wanted
                .entry(task.machine_id.as_str())
                .or_default()
                .insert(task.agent_id.as_str());
        }
        let wanted: BTreeMap<String, Vec<String>> = wanted
            .into_iter()
            .map(|(machine, agents)| {
                let agents = agents.into_iter().take(MOST_WAITED).map(str::to_owned);
                (machine.to_owned(), agents.collect())
            })
            .collect();
        self.held.retain(|machine, held| {
            let keep = wanted.get(machine) == Some(&held.agents);
            if !keep {
                held.cancel.store(true, Ordering::Release);
            }
            keep
        });
        self.pushes
            .retain(|id| watched.iter().any(|task| task.task_id == *id));
        for (machine, agents) in wanted {
            if self.held.contains_key(&machine)
                || self.rest.get(&machine).is_some_and(|until| now < *until)
            {
                continue;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let number = self.next;
            self.next = self.next.wrapping_add(1);
            let (lane, sender) = (lane.clone(), self.ended.0.clone());
            let (asked, flag, on) = (agents.clone(), cancel.clone(), machine.clone());
            let started = thread::Builder::new()
                .name("tasks-wait".into())
                .spawn(move || {
                    let result = lane.wait(&on, &asked, &flag);
                    let _ = sender.send((on, number, result));
                });
            if started.is_err() {
                eprintln!("tasks: wait on {machine} could not start");
                self.rest.insert(machine, now + WAIT_BACKOFF);
                continue;
            }
            self.held.insert(
                machine,
                Held {
                    number,
                    agents,
                    cancel,
                    began: Instant::now(),
                },
            );
        }
    }

    /// Asks for the read of one task whose agent ended, if the engine can
    /// take it now; the rest wait their turn.
    fn push(&mut self, engine: &mut Engine<Store>, now: &ClockSample) -> Result<(), EngineError> {
        let Some(&id) = self.pushes.iter().next() else {
            return Ok(());
        };
        if engine.push(id, now)? {
            self.pushes.remove(&id);
        }
        Ok(())
    }
}

impl Drop for Waits {
    fn drop(&mut self) {
        for held in self.held.values() {
            held.cancel.store(true, Ordering::Release);
        }
    }
}

/// How often the owner brings the store's tasks on the work records up to
/// date (#7930): well within the watch's half minute, and far less often
/// than the owner's tick.
const WORKS_EVERY: Duration = Duration::from_millis(500);

/// The store's tasks on the work records brought up to date from the store
/// and the watch's read ([`crate::works::Board::tasks`]): in memory only,
/// the records' lock held for that alone.
fn works_refresh(
    engine: &Engine<Store>,
    now: &ClockSample,
    tracker: Option<&Tracker>,
    forgotten: Option<&crate::works::Forgotten>,
) {
    let seen = engine.works(now, forgotten);
    let at = unix_ms();
    crate::works::with(|board| {
        board.tasks(&seen, |task| crate::works::line_of(tracker, task), at);
    });
    // A direct task's step, once its record is open.
    let lamps = crate::direct::lamps();
    if !lamps.is_empty() {
        let watched = engine.watched(now);
        for direct in lamps {
            direct.record_steps(&watched);
        }
    }
}

/// The steps' reader for [`crate::steps::SWITCH`]'s value and
/// [`crate::steps::STATE_SETTING`]'s: forced on with the switch `on`; else
/// it reads only while lamp-peek's monitor flag is there (#9211), and
/// otherwise nothing, for the records neither.
fn steps_reader(switch: Option<&str>, state: Option<&str>) -> crate::steps::Steps {
    crate::steps::switched(switch, crate::steps::roots(state))
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "Tasks client deadline"))
}

fn wait_ready(stream: &UnixStream, events: PollFlags, deadline: Instant) -> io::Result<()> {
    loop {
        let timeout = Timespec::try_from(remaining(deadline)?).map_err(io::Error::other)?;
        let mut descriptors = [PollFd::new(stream, events)];
        match poll(&mut descriptors, Some(&timeout)) {
            Ok(0) => continue,
            Ok(_) => {
                remaining(deadline)?;
                let returned = descriptors[0].revents();
                if returned.contains(PollFlags::NVAL) {
                    return Err(invalid("invalid client descriptor"));
                }
                if returned.intersects(events | PollFlags::HUP | PollFlags::ERR) {
                    return Ok(());
                }
            }
            Err(e) if e == rustix::io::Errno::INTR => {}
            Err(e) => return Err(e.into()),
        }
    }
}

/// The journal's line when an answer hands the voice the code to tell, never
/// its digits, so a lamp's journal counts the tellings (#2839): a start's
/// answer with the code (the first, or one asked for again), or a granted
/// claim. Every other answer hands nothing.
fn code_handed(answer: &Value) -> Option<&'static str> {
    if answer["sign_in"] != "code" || answer["code"].as_str().is_none() {
        return None;
    }
    match answer["claim"].as_str() {
        None => Some("code handed to a start"),
        Some("granted") => Some("code claimed"),
        Some(_) => None,
    }
}

fn read_line(stream: &mut UnixStream, bound: usize, deadline: Instant) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        remaining(deadline)?;
        match stream.read(&mut buffer) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Tasks message needs a newline",
                ));
            }
            Ok(n) => {
                let end = buffer[..n].iter().position(|b| *b == b'\n');
                let part = &buffer[..end.unwrap_or(n)];
                if bytes.len() + part.len() > bound {
                    return Err(invalid("message exceeds its byte bound"));
                }
                bytes.extend_from_slice(part);
                if let Some(end) = end {
                    if end + 1 != n {
                        return Err(invalid("one message per connection"));
                    }
                    return Ok(bytes);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                wait_ready(stream, PollFlags::IN, deadline)?
            }
            Err(e) => return Err(e),
        }
    }
}

fn write_bytes(stream: &mut UnixStream, bytes: &[u8], deadline: Instant) -> io::Result<()> {
    let mut offset = 0;
    while offset < bytes.len() {
        remaining(deadline)?;
        match stream.write(&bytes[offset..]) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "Tasks client closed",
                ));
            }
            Ok(n) => offset += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                wait_ready(stream, PollFlags::OUT, deadline)?
            }
            Err(e) => return Err(e),
        }
    }
    remaining(deadline)?;
    Ok(())
}

/// Classify only fixed protocol codes. Neither the reply body nor an error's
/// text goes onto the observation bus.
fn action_result(reply: &Value) -> (ActionOutcome, Option<ActionReason>) {
    if reply["ok"] == true {
        return (ActionOutcome::Done, None);
    }
    let (outcome, reason) = match reply["error"].as_str() {
        Some("bad_request" | "incomplete") => (ActionOutcome::Refused, ActionReason::BadRequest),
        Some("busy") => (ActionOutcome::Refused, ActionReason::Busy),
        Some("unavailable" | "configuration" | "unsupported") => {
            (ActionOutcome::Refused, ActionReason::Unavailable)
        }
        Some("full" | "too_long" | "reply_bound") => (ActionOutcome::Refused, ActionReason::Limit),
        Some("stale_claim" | "stale_job") => (ActionOutcome::Refused, ActionReason::Expired),
        // A storage error can follow a commit; it cannot prove no change was made.
        Some("uncertain" | "storage") => (ActionOutcome::Failed, ActionReason::Uncertain),
        Some("clock") => (ActionOutcome::Failed, ActionReason::Internal),
        Some(
            "not_allowed" | "untrusted" | "not_on_this_route" | "started_in_app"
            | "started_by_voice",
        ) => (ActionOutcome::Refused, ActionReason::NotAllowed),
        // Unclassified fixed codes and future errors do not establish a denial.
        _ => (ActionOutcome::Refused, ActionReason::Uncertain),
    };
    (outcome, Some(reason))
}

/// #9145 observes request.sock only. Trusted Voice and app routes keep their
/// existing protocol and remain outside this observation boundary.
fn request_call(reporter: &Reporter, route: Route, stream: &UnixStream) -> Call {
    if route == Route::Public {
        reporter.begin_stream(stream, "unknown")
    } else {
        Reporter::default().begin_stream(stream, "unknown")
    }
}

/// Whether the person's stop `body` ([`crate::direct::STOPPING`]) of its
/// task may go: none of that task is under way in `stopping`, which now
/// holds it.
fn begin_stop(stopping: &Mutex<BTreeSet<u64>>, body: &Value) -> bool {
    let Some(id) = body["id"].as_u64() else {
        return true;
    };
    stopping
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(id)
}

/// Task `id`'s stop is no longer under way.
fn end_stop(stopping: &Mutex<BTreeSet<u64>>, id: Option<u64>) {
    if let Some(id) = id {
        stopping
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&id);
    }
}

/// The task id a `stop` request names.
fn work_stop_id(request: &Request) -> Option<u64> {
    match request {
        Request::Stop { id, .. } => Some(*id),
        _ => None,
    }
}

/// The reply to a stop of a task whose stop is already under way: the
/// first's outcome is not known yet, so `unconfirmed`, never `busy` (which
/// the voice says as a task being handed over).
fn stop_in_flight(mut body: Value) -> Value {
    if let Some(object) = body.as_object_mut() {
        object.remove("agent");
    }
    body["stop"] = "unconfirmed".into();
    body["data"]["stop"] = "unconfirmed".into();
    body
}

fn serve_client(
    mut stream: UnixStream,
    accepted: Instant,
    route: Route,
    owner: &SyncSender<Work>,
    mut call: Call,
) {
    if stream.set_nonblocking(true).is_err() {
        drop(stream);
        call.finish(ActionOutcome::Failed, Some(ActionReason::Io));
        return;
    }
    // The reply's write bound: past a `stop`'s longer wait too.
    let mut write_by = accepted + CLIENT_DEADLINE;
    let reply = match read_line(&mut stream, MAX_LINE_BYTES, accepted + READ_DEADLINE) {
        Ok(line) => match Request::parse(&line) {
            Ok(request) => {
                call.operation(request.name());
                // A person's stop may wait 32 s for its engine: its reply
                // is awaited on a thread of its own, so this worker serves
                // the next client at once (the Reviewer-lead's P2 on #8996).
                let stop = matches!(request, Request::Stop { .. });
                let slot = if stop { StopReply::take() } else { None };
                let (tx, rx) = mpsc::sync_channel(1);
                let deadline = accepted + request_bound(&request);
                write_by = deadline + (CLIENT_DEADLINE - REQUEST_DEADLINE);
                if stop && slot.is_none() {
                    refusal(
                        "busy",
                        "Too many stops are awaiting their engines; this one did not start.",
                    )
                } else {
                    match owner.try_send(Work {
                        request,
                        route,
                        deadline,
                        response: tx,
                    }) {
                        Ok(()) => {
                            if let Some(slot) = slot {
                                // A thread that cannot start drops the
                                // stream: the client reads no answer, which
                                // it takes as a stop not confirmed.
                                let _ = thread::Builder::new()
                                    .name("tasks-stop-reply".into())
                                    .spawn(move || {
                                        let reply = awaited(&rx, deadline);
                                        write_reply(&mut stream, &reply, write_by, call);
                                        drop(slot);
                                    });
                                return;
                            }
                            awaited(&rx, deadline)
                        }
                        Err(TrySendError::Full(_)) => refusal(
                            "busy",
                            "Tasks request queue is full; this request did not start.",
                        ),
                        Err(TrySendError::Disconnected(_)) => refusal(
                            "unavailable",
                            "Tasks owner is unavailable; this request did not start.",
                        ),
                    }
                }
            }
            Err(_) => refusal(
                "bad_request",
                "Send one bounded JSON object with recognized fields.",
            ),
        },
        Err(e) if e.kind() == io::ErrorKind::InvalidInput => {
            refusal("bad_request", "Send one JSON line of at most 8192 bytes.")
        }
        Err(_) => refusal(
            "incomplete",
            "A complete request did not arrive within 300 ms.",
        ),
    };
    write_reply(&mut stream, &reply, write_by, call);
}

/// The owner's answer on `rx`, waited for until `deadline`.
fn awaited(rx: &mpsc::Receiver<Result<Value, EngineError>>, deadline: Instant) -> Value {
    match remaining(deadline).and_then(|left| rx.recv_timeout(left).map_err(io::Error::other)) {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => refusal(error.code, error.message),
        Err(_) => refusal(
            "uncertain",
            "No receipt arrived. Read status; retry only the exact guarded request because it may have committed.",
        ),
    }
}

/// Writes `reply` on `stream` as one bounded line, by `write_by`, and
/// finishes `call` with its outcome.
fn write_reply(stream: &mut UnixStream, reply: &Value, write_by: Instant, call: Call) {
    let (mut outcome, mut reason) = action_result(reply);
    if let Ok(mut bytes) = serde_json::to_vec(reply) {
        if bytes.len() > MAX_REPLY_BYTES {
            bytes = b"{\"ok\":false,\"error\":\"reply_bound\"}".to_vec();
            outcome = ActionOutcome::Failed;
            reason = Some(ActionReason::Limit);
        }
        bytes.push(b'\n');
        if write_bytes(stream, &bytes, write_by).is_err() {
            outcome = ActionOutcome::Failed;
            reason = Some(ActionReason::Io);
        }
    } else {
        outcome = ActionOutcome::Failed;
        reason = Some(ActionReason::Internal);
    }
    call.finish(outcome, reason);
}

/// Bounded reference client used by host checks and trusted local consumers.
/// A timeout is not proof that a mutation failed to commit.
pub fn request(path: &Path, value: &Value, limit: Duration) -> io::Result<Value> {
    let deadline = Instant::now()
        .checked_add(limit)
        .ok_or_else(|| invalid("client deadline overflow"))?;
    let mut bytes = serde_json::to_vec(value)?;
    if bytes.len() > MAX_LINE_BYTES {
        return Err(invalid("request exceeds 8192 bytes"));
    }
    bytes.push(b'\n');
    let descriptor = rustix::net::socket(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::STREAM,
        None,
    )?;
    rustix::io::fcntl_setfd(&descriptor, rustix::io::FdFlags::CLOEXEC)?;
    let mut stream = UnixStream::from(descriptor);
    stream.set_nonblocking(true)?;
    let address = rustix::net::SocketAddrUnix::new(path)?;
    // Unix nonblocking connect reports a full accept queue rather than waiting.
    // Retrying connect is left to the caller and never resends a mutation here.
    rustix::net::connect(&stream, &address)?;
    write_bytes(&mut stream, &bytes, deadline)?;
    let line = read_line(&mut stream, MAX_REPLY_BYTES, deadline)?;
    serde_json::from_slice(&line).map_err(io::Error::other)
}

fn random_id() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn publish<T: serde::Serialize>(out: &mut Publisher, value: &T, errors: &mut u64) {
    let now = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    let at_us = (now.tv_sec.max(0) as u64)
        .saturating_mul(1_000_000)
        .saturating_add(now.tv_nsec.max(0) as u64 / 1000);
    if out.publish_json(at_us, value).is_err() {
        *errors = errors.saturating_add(1);
    }
}

/// How the production adapter calls Harness: `serve`'s switches for it
/// (`--harness-as-person`, `--folder-missing`, `--engines-ready`,
/// `--route`, `--reply-named`, `--absolute-folder`), each [`CliConfig`]'s
/// field of that
/// name, and `--new-folder`, which keeps the folders seen in
/// [`NEW_FOLDER_FILE`] of the tasks folder.
#[derive(Clone, Copy, Debug, Default)]
pub struct HarnessSwitches {
    pub as_person: bool,
    pub folder_missing: bool,
    pub engines_ready: bool,
    pub route: bool,
    pub reply_named: bool,
    pub absolute_folder: bool,
    pub new_folder: bool,
}

/// The file in the tasks folder where `serve --new-folder` keeps the
/// `~/harnesses/<name>` folders seen on each computer.
pub const NEW_FOLDER_FILE: &str = "folders-seen.json";

/// The file in the tasks folder where `serve --reply-named` keeps the
/// sessions the lamp itself started or handed work to, by id, name and last
/// use only ([`crate::session_index`], #6274). The lamp's reset wipes it
/// with the folder; the owner's "forget everything" removes it
/// (`forget_sessions`).
pub const SESSION_INDEX_FILE: &str = "sessions-started.json";

impl HarnessSwitches {
    /// Set `cli` as `serve` does: each switch its field, and the folders
    /// seen kept in [`NEW_FOLDER_FILE`] of the tasks folder `dir`.
    /// `from_machines` is whether `serve --targets-from-machines` is on: it
    /// names [`MACHINES_PROJECT`], which nothing else makes, so it always
    /// has that folder made on the first hand-over to each computer, as
    /// `--new-folder` does, and only that one unless `--new-folder` is set
    /// (#5541). The two cannot be split.
    pub fn apply(&self, cli: &mut CliConfig, dir: &Path, from_machines: bool) {
        cli.as_person = self.as_person;
        cli.folder_missing = self.folder_missing;
        cli.engines_ready = self.engines_ready;
        cli.route = self.route;
        cli.reply_named = self.reply_named;
        cli.absolute_folder = self.absolute_folder;
        cli.new_folder = (self.new_folder || from_machines).then(|| dir.join(NEW_FOLDER_FILE));
        cli.new_folder_only = (!self.new_folder && from_machines).then(|| MACHINES_PROJECT.into());
        // Only a lamp that finds sessions by name keeps the ones it started.
        cli.session_index = self.reply_named.then(|| dir.join(SESSION_INDEX_FILE));
    }
}

/// Production adapter. CLI configuration and environment are inspected only
/// after the default-off check. Harness owns account/session provisioning.
/// Where the lamp's own target is read at each run: the targets file
/// `serve --set-up-later` reads, else the targets given.
fn lamp_target_of(config: &Config) -> Box<dyn Fn() -> Option<Target> + Send + Sync> {
    match config.set_up_later.as_ref() {
        Some(later) => {
            let file = later.targets.clone();
            Box::new(move || {
                read_targets(&file)
                    .ok()
                    .and_then(|mut targets| targets.remove(LAMP_TARGET))
            })
        }
        None => {
            let lamp = config.targets.get(LAMP_TARGET).cloned();
            Box::new(move || lamp.clone())
        }
    }
}

/// lamp-update's read of the default (`Route::UpdateRead`, #8105): the
/// answer also says whether OpenClaw is in use, true, false, or null before
/// the lamp's panes were first read; and the ask is noted, so the panes are
/// read while lamp-update asks.
pub(crate) fn update_read_body(mut body: Value) -> Value {
    crate::gateway::update_asked();
    body["openclaw_in_use"] = crate::gateway::in_use_said().map_or(Value::Null, Value::from);
    body
}

/// The lamp's default agent now, read at each call: [`lamp_default`], else
/// the build's first switched on ([`lamp_order`]), else the lamp target's
/// own engine. A skill's run with no Harness and a live ask read the same.
fn default_engine_of(config: &Config, side: Option<LampSide>) -> crate::voice_ask::DefaultEngine {
    let target = lamp_target_of(config);
    Box::new(move || {
        side.as_ref()
            .and_then(|side| lamp_default(side).or_else(|| lamp_order(side).first().copied()))
            .or_else(|| target().map(|lamp| lamp.engine))
    })
}

/// What a skill's run with no Harness account reads at its start (#6685
/// PR 3), put in `slot`: the lamp's default agent ([`lamp_default`], else
/// the build's first switched on, [`lamp_order`], else the lamp target's
/// own engine), lamp-tasks' `home`, and Harness's sign-in as the part's
/// looks last read it. With no Harness program (`absent`), the runs an
/// earlier start left are swept first, on a thread of its own (no Harness
/// to close a session with: folders and token files, each run's token
/// ended), and only then is Harness said absent; until then a run is
/// refused as before ("Harness isn't set up on this lamp yet").
fn set_no_harness(
    slot: &crate::skill_task::NoHarnessSlot,
    config: &Config,
    side: Option<LampSide>,
    absent: bool,
    home: PathBuf,
) {
    let default_engine = default_engine_of(config, side);
    let swept = Arc::new(AtomicBool::new(false));
    let here = {
        let swept = swept.clone();
        Box::new(move || {
            if !absent {
                crate::skill_task::harness_sign_in()
            } else if swept.load(Ordering::Acquire) {
                crate::skill_task::HarnessHere::Absent
            } else {
                crate::skill_task::HarnessHere::Unknown
            }
        })
    };
    let sweep_home = home.clone();
    let _ = slot.set(crate::skill_task::NoHarness {
        here,
        default_engine,
        home,
    });
    if absent
        && let Err(error) = thread::Builder::new()
            .name("skill-sweep".into())
            .spawn(move || {
                crate::skill_task::sweep_without_harness(&sweep_home);
                swept.store(true, Ordering::Release);
            })
    {
        eprintln!(
            "tasks: a skill's run with no Harness stays off: the start's sweep not started: {error}"
        );
    }
}

/// The lamp's direct sessions ([`crate::direct`]): for each engine whose
/// switch is on ([`crate::direct::ENGINES`]), its session built, set in
/// its slot ([`crate::direct::slot`]) and its pump started, connecting at
/// once. Whether OpenClaw's is in use (the one session's pane is then not
/// made).
fn direct_start(config: &Config, stop: Arc<AtomicBool>) -> bool {
    let mut openclaw = false;
    for (engine, switch) in crate::direct::ENGINES {
        if crate::direct::on(std::env::var(switch).ok().as_deref())
            && direct_start_one(config, stop.clone(), engine, switch)
            && engine == EngineKind::Openclaw
        {
            openclaw = true;
        }
    }
    openclaw
}

/// [`direct_start`] for `engine`, its switch `switch` on: whether it is in
/// use.
fn direct_start_one(
    config: &Config,
    stop: Arc<AtomicBool>,
    engine: EngineKind,
    switch: &str,
) -> bool {
    let name = crate::direct::label(engine);
    let (Some(slot), Some(session)) = (
        crate::direct::slot(engine),
        crate::direct::lamp_session(engine),
    ) else {
        eprintln!(
            "tasks: direct: {switch}=on, but no gateway session is built in yet; {name} keeps the Harness path"
        );
        return false;
    };
    let mut direct = crate::direct::Direct::new(session, stop);
    let stuck = std::env::var(crate::direct::STUCK_SWITCH).ok();
    if let Some(after) = crate::direct::stuck_after_of(stuck.as_deref()) {
        eprintln!(
            "tasks: direct: a quiet {name} run is checked for stuck after {} s ({}), a running tool after {} s",
            after.as_secs(),
            crate::direct::STUCK_SWITCH,
            after.as_secs() * u64::from(crate::direct::TOOL_QUIET_TIMES)
        );
        direct = direct.with_stuck_after(after);
    }
    let direct = Arc::new(direct);
    let lamp = lamp_target_of(config);
    direct.set_lamp_machine(Box::new(move || lamp().map(|target| target.machine_id)));
    if slot.set(direct.clone()).is_err() {
        return true;
    }
    match direct.start() {
        Ok(_) => {
            eprintln!("tasks: direct: on ({switch}=on): {name}'s turns go straight to its gateway");
            true
        }
        Err(error) => {
            eprintln!("tasks: direct: {name}'s pump not started: {error}");
            false
        }
    }
}

pub fn serve<C: Clock>(
    config: Config,
    clock: C,
    executable: PathBuf,
    switches: HarnessSwitches,
    stop: Arc<AtomicBool>,
) -> io::Result<()> {
    // A separate bounded lane; its guard joins on every exit, including errors.
    let _think = match crate::think::start_lamp(config.enabled, stop.clone()) {
        Ok(running) => running,
        Err(_) => {
            eprintln!("tasks: think unavailable");
            None
        }
    };
    let cancelled = stop.clone();
    // A skill's `do.task` (#6306), off unless `LAMP_SKILL_TASKS=on`: off,
    // nothing is bound. A socket that can't be bound or no home leaves
    // skill tasks off and the rest of the part as it is.
    let skill_tasks =
        crate::skill_task::on(std::env::var(crate::skill_task::SWITCH).ok().as_deref());
    // The Harness a skill's run is started through (#6510 Part 1 step 2):
    // set below once Harness is, as spoken tasks have it.
    let skill_harness: crate::skill_task::SkillHarnessSlot = Arc::default();
    // A skill's run with no Harness account (#6685 PR 3): set below, once
    // the lamp's default agent can be read.
    let no_harness: crate::skill_task::NoHarnessSlot = Arc::default();
    // The lamp's default agent for a live ask (`crate::voice_ask`): set
    // below with the lamp's engines, whatever LAMP_SKILL_DEFAULT_AGENT says.
    let ask_default: crate::voice_ask::DefaultEngineSlot = Arc::default();
    // Joined at the stop, so a skill's run is ended before the process exits.
    let mut skill_served: Option<thread::JoinHandle<()>> = None;
    let skill_stop = stop.clone();
    // `LAMP_TASKS_OPENCLAW_DIRECT` on: OpenClaw's gateway spoken to
    // directly (`crate::direct`), connected at once on its own thread, in
    // place of the one session's pane for OpenClaw; `LAMP_TASKS_HERMES_DIRECT`
    // on, the same for the lamp's Hermes. Off, or no session built, nothing
    // is made and the Harness path is as before.
    let direct = direct_start(&config, stop.clone());
    // `LAMP_TASKS_ONE_SESSION` on (#7246): the lamp's one standing pane,
    // opened as soon as it can be, on a thread of its own as the start's
    // sweep is (a pane's open waits on Harness, which the owner loop's one
    // worker must not). Off, nothing is made. With the direct session on
    // there is no pane: the one session takes OpenClaw's turns only.
    let one_session = (skill_tasks
        && !direct
        && crate::one_session::on(std::env::var(crate::one_session::SWITCH).ok().as_deref()))
    .then(|| {
        let one = crate::one_session::OneSession::lamp(&config.dir)
            .with_spoken_bound(SPOKEN_PANE_WAIT, stop.clone());
        // `LAMP_TASKS_KEPT_SESSION` on (openharness#4393): the pane is the
        // lamp's kept session once Harness keeps program sessions; an
        // older Harness keeps the pane as before.
        Arc::new(
            if crate::one_session::on(
                std::env::var(crate::one_session::KEPT_SWITCH)
                    .ok()
                    .as_deref(),
            ) {
                eprintln!(
                    "tasks: one session: kept session on ({}=on), once Harness keeps program sessions",
                    crate::one_session::KEPT_SWITCH
                );
                one.with_kept_session(config.dir.join(crate::one_session::TOKEN_FILE))
            } else {
                one
            },
        )
    });
    if one_session.is_some() && std::env::var_os("HOME").is_none() {
        eprintln!("tasks: one session: not opened: lamp-tasks has no HOME for its folder");
    }
    if let (Some(one), Some(home)) = (one_session.as_ref(), std::env::var_os("HOME")) {
        let _ = crate::one_session::LAMP.set(one.clone());
        let project = crate::skill_task::lamp_project(Path::new(&home));
        let slot = skill_harness.clone();
        let (one, stop) = (one.clone(), stop.clone());
        eprintln!("tasks: one session: on ({}=on)", crate::one_session::SWITCH);
        if let Err(error) = thread::Builder::new()
            .name("one-session".into())
            .spawn(move || {
                let key_slot = slot.clone();
                let place_one = one.clone();
                let cli_slot = slot.clone();
                one.keep_open(
                    Box::new(move || {
                        crate::one_session::lamp_place(&slot, &project, Some(&place_one))
                    }),
                    Box::new(move || crate::one_session::lamp_key(&key_slot)),
                    Box::new(move || {
                        let harness = cli_slot.get()?;
                        crate::harness::Cli::new(harness.config.clone(), harness.session.clone())
                            .ok()
                    }),
                    stop,
                )
            })
        {
            eprintln!("tasks: one session: its open not started: {error}");
        }
    }
    match std::env::var_os("HOME").map(PathBuf::from) {
        Some(home) if skill_tasks => {
            // A gateway agent's skill run is claimed by the launcher on
            // its own socket (#7133): served with the same switch. One not
            // bound leaves such a run failing closed, the rest as it is.
            let starts = crate::skill_start::Starts::default();
            // Bound once its folder is there and again when it comes back
            // (the Reviewer-lead's boot-order P2): the serving thread says
            // each change.
            if let Err(error) = crate::skill_start::Server::lamp(starts.clone()).start(stop.clone())
            {
                eprintln!("tasks: the skill-start launcher's socket is not served: {error}")
            }
            match crate::skill_task::HandOvers::lamp(
                &home,
                skill_harness.clone(),
                no_harness.clone(),
                starts,
                one_session.clone(),
            )
            .start(true, stop.clone())
            {
                Ok(served) => {
                    eprintln!(
                        "tasks: a skill's tasks are taken on {}",
                        crate::skill_task::HAND_OVER_SOCKET
                    );
                    skill_served = served;
                }
                Err(error) => eprintln!("tasks: a skill's tasks stay off: {error}"),
            }
            // A voice make handed to the lamp's Hermes runs in the same
            // namespace as a skill's run (#6643, the first
            // builder's guard): with the same switch, or not at all.
            match crate::skill_make::MakeHandOvers::lamp(
                &home,
                skill_harness.clone(),
                ask_default.clone(),
            )
            .start(true, stop.clone())
            {
                Ok(_) => eprintln!(
                    "tasks: a voice make's runs are taken on {}",
                    crate::skill_make::MAKE_SOCKET
                ),
                Err(error) => eprintln!("tasks: a voice make's runs stay off: {error}"),
            }
        }
        None if skill_tasks => eprintln!("tasks: a skill's tasks stay off: no HOME"),
        _ => {}
    }
    // A skill run's one way to the model (#6306): its namespace has only
    // `lo`, and its relay pipes to this socket, piped on to lamp-cloud's
    // forwarder. Served while the switch is on; one not bound leaves a
    // run's namespace script failing closed, the rest as it is.
    match crate::net_bridge::Bridge::lamp().start(skill_tasks, stop.clone()) {
        Ok(Some(_)) => eprintln!(
            "tasks: a skill run's model calls are bridged on {}",
            crate::net_bridge::MODEL_SOCKET
        ),
        Ok(None) => {}
        Err(error) => eprintln!("tasks: a skill run's model bridge is not there: {error}"),
    }
    let dir = config.dir.clone();
    // Where a skill's run finds the lamp's own target at each run: the
    // targets file `serve --set-up-later` reads, else the targets given.
    let lamp_target = lamp_target_of(&config);
    let from_machines = config
        .set_up_later
        .as_ref()
        .is_some_and(|later| later.from_machines.is_some());
    // Only a program that is not there at all: one there and not fit to
    // run is refused as before.
    let absent = config.set_up_later.is_some()
        && fs::symlink_metadata(&executable)
            .is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
    if absent {
        eprintln!(
            "tasks: no Harness program at {}; hand-overs are off",
            executable.display()
        );
    }
    // The lamp's own Hermes and OpenClaw (#5978, #6226), each switched on,
    // only with the machines' engines looked at: their settings written
    // now, and Harness told where their sessions are.
    let lamp_side = config
        .set_up_later
        .as_ref()
        .filter(|later| later.engines && later.from_machines.is_some())
        .and_then(|later| later.lamp.clone());
    let _ = ask_default.set(default_engine_of(&config, lamp_side.clone()));
    let lamp_has = |engine: EngineKind| {
        lamp_side
            .as_ref()
            .is_some_and(|side| side.order.contains(&engine))
    };
    let (hermes_on, openclaw_on) = (lamp_has(EngineKind::Hermes), lamp_has(EngineKind::Openclaw));
    // Only with LAMP_SKILL_DEFAULT_AGENT on (Thirteen's P3 on #6829): off, a
    // lamp with no Harness program (#6849 starts the part there) neither
    // sweeps leftover runs nor reads Harness as absent; nothing changes.
    if skill_tasks
        && crate::skill_task::on(
            std::env::var(crate::skill_task::DEFAULT_AGENT_SWITCH)
                .ok()
                .as_deref(),
        )
        && let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
    {
        set_no_harness(&no_harness, &config, lamp_side.clone(), absent, home);
    }
    // The agents' settings, beside the start, written at once: lamp-cloud
    // makes the search token as its forwarder starts, and the parts start
    // in no set order (a round restarts them one by one), so without it
    // they are written again if it comes within `SEARCH_TOKEN_WAIT`
    // (`write_settings`); OpenClaw's write waits for its gateway to check
    // the text, minutes at most (`openclaw_config::GATEWAY_WAITS`, #7268).
    let openclaw = lamp_side.as_ref().filter(|_| openclaw_on).map(|side| {
        let skills = crate::openclaw_config::skills_on(
            std::env::var(crate::openclaw_config::SKILLS_SWITCH)
                .ok()
                .as_deref(),
        );
        let v1 = crate::openclaw_config::v1_tools_on(
            std::env::var(crate::openclaw_config::V1_TOOLS_SWITCH)
                .ok()
                .as_deref(),
        );
        (side.home.clone(), skills, v1)
    });
    if hermes_on || openclaw.is_some() {
        std::thread::spawn(move || {
            let search = Path::new(crate::hermes_config::SEARCH_TOKEN_PATH);
            let owed = hermes_on.then(|| Path::new(crate::hermes_config::TOKEN_PATH));
            let (wait, every, late) = (SEARCH_TOKEN_WAIT, SEARCH_TOKEN_LOOK, FORWARDER_TOKEN_LOOK);
            write_settings(search, owed, wait, every, late, || {
                if hermes_on {
                    eprintln!(
                        "{}",
                        set_up_hermes(
                            Path::new(HERMES_HOME),
                            Path::new(crate::hermes_config::TOKEN_PATH),
                            search
                        )
                    );
                }
                if let Some((home, skills, v1)) = &openclaw {
                    eprintln!(
                        "{}",
                        set_up_openclaw(
                            Path::new(OPENCLAW_STATE_DIR),
                            home,
                            *skills,
                            *v1,
                            search,
                            Path::new(lamp_update::openclaw_install::SEARXNG_DIR)
                        )
                    );
                }
            });
        });
    }
    let served = serve_with_adapter(config, clock, stop, move |session| {
        // The update hold (#5229), off unless set: held, or lifted on a
        // lamp following the lamp-voice feed, the canary (#6300), decided
        // once for every writer below.
        let hold = lamp_msgs::harness_hold::harness_hold(
            std::env::var(crate::hold::SWITCH).ok().as_deref(),
            crate::hold::lamp_update_exec_start().as_deref(),
        );
        // Harness's launcher in its pinned shape with the update hold
        // (#5493), so a Harness command run by hand holds it too, or with
        // it taken out on the canary; a missing launcher is only said.
        if let Some(line) =
            crate::hold::pin_at_start(hold, std::env::var_os("HOME").as_deref().map(Path::new))
        {
            eprintln!("{line}");
        }
        // Harness's home moved to the XDG folders after all (#7906): said
        // once at the start, in one fixed line; nothing is moved back.
        if let Some(line) = std::env::var_os("HOME")
            .and_then(|home| lamp_msgs::harness_hold::home_moved_line(Path::new(&home)))
        {
            eprintln!("{line}");
        }
        if absent {
            return Ok(Production::Absent.routed());
        }
        let mut cli = CliConfig::new(executable);
        cli.cancel = Some(cancelled);
        switches.apply(&mut cli, &dir, from_machines);
        // A closed named session reopened with `harness resume`, off unless
        // set (`LAMP_TASKS_RESUME_CLOSED=on` in lamp-tasks' own unit).
        cli.resume_closed = crate::harness::resume_closed_on(
            std::env::var(crate::harness::RESUME_CLOSED_SWITCH)
                .ok()
                .as_deref(),
        );
        // Harness held at the version installed (#5229), off unless set;
        // and where the lamp's own Hermes and OpenClaw keep their sessions
        // (#5978, #6226).
        let held = hold == lamp_msgs::harness_hold::HarnessHold::Held;
        let hermes = hermes_on.then(|| Path::new(HERMES_HOME));
        let openclaw = openclaw_on.then(|| Path::new(OPENCLAW_STATE_DIR));
        if let Some(written) =
            crate::hold::env_file_for(hold, &mut cli.environment, hermes, openclaw)
        {
            match written {
                Ok((path, changed)) => {
                    // Read by the daemon only at its start: one already
                    // running is started again once (#5978). Nothing
                    // listening on its port: the next start reads it.
                    cli.restart_daemon =
                        changed && crate::hold::ask(crate::hold::port(&cli.environment)).is_ok();
                    if cli.restart_daemon {
                        eprintln!(
                            "tasks: Harness's env file changed while its daemon runs: it is started again once no task is busy"
                        );
                    }
                    if held {
                        eprintln!(
                            "tasks: Harness's own updates held ({}=true, {}={})",
                            crate::hold::DISABLE,
                            crate::hold::ENV_FILE,
                            path.display()
                        );
                    }
                    if hold == lamp_msgs::harness_hold::HarnessHold::Lifted {
                        eprintln!(
                            "tasks: Harness's own updates not held: this lamp follows the lamp-voice feed, the canary for Harness's releases (#6300)"
                        );
                    }
                    // The health line after each start, held or lifted.
                    cli.health_after_start = hold != lamp_msgs::harness_hold::HarnessHold::Off;
                    if hermes.is_some() {
                        eprintln!(
                            "tasks: Harness finds the lamp's own Hermes by {}={HERMES_HOME}",
                            crate::hold::HERMES_HOME
                        );
                    }
                    if openclaw.is_some() {
                        eprintln!(
                            "tasks: Harness finds the lamp's own OpenClaw by {}={OPENCLAW_STATE_DIR}",
                            crate::hold::OPENCLAW_STATE_DIR
                        );
                    }
                }
                Err(why) if held => eprintln!("tasks: Harness's own updates not held: {why}"),
                Err(why) if hold == lamp_msgs::harness_hold::HarnessHold::Lifted => eprintln!(
                    "tasks: Harness's hold not taken off on the canary (its env file as it was): {why}"
                ),
                Err(why) => eprintln!("tasks: Harness not told of the lamp's own engines: {why}"),
            }
        }
        cli.session_machines = lamp_side.as_ref().map(|side| side.machines.clone());
        // An OpenClaw launch waits for the Gateway lamp-update keeps
        // running (#6226); lamp-tasks never starts or stops it.
        cli.openclaw_gateway = openclaw_on;
        if skill_tasks {
            // The runs an earlier start left are swept first (#6691), on a
            // thread of its own; the slot is filled once that is done.
            // The lamp's default engine, read at each run (#6685).
            let side = lamp_side.clone();
            let harness =
                crate::skill_task::SkillHarness::new(cli.clone(), session.into(), lamp_target)
                    .with_default_engine(Box::new(move || side.as_ref().and_then(lamp_default)));
            let slot = skill_harness.clone();
            match std::env::var_os("HOME").map(PathBuf::from) {
                Some(home) => {
                    if let Err(error) = thread::Builder::new()
                        .name("skill-sweep".into())
                        .spawn(move || crate::skill_task::sweep_at_start(harness, &home, slot))
                    {
                        eprintln!(
                            "tasks: a skill's tasks stay off: the start's sweep not started: {error}"
                        );
                    }
                }
                None => {
                    let _ = slot.set(harness);
                }
            }
        }
        let probe = openclaw_on.then(|| cli.clone());
        let cli = Cli::new(cli, session.into())?;
        // A Harness before 0.6.11 has no OpenClaw (#6226): the lamp's
        // target is never OpenClaw with it. Only a version READ says so: at
        // a boot Harness may not answer yet, and a version not read is
        // read again later, never taken as old (#7133, lamp-c0a4).
        if let Some(side) = lamp_side.as_ref().filter(|_| openclaw_on) {
            let shared = side.gateway.clone();
            let first = cli.openclaw_harness();
            if let OpenclawHarness::Unread = settle_openclaw_harness(&shared, first) {
                match probe.map(|config| Cli::new(config, session.into())) {
                    Some(Ok(probe)) => {
                        let spawned = thread::Builder::new()
                            .name("openclaw-version".into())
                            .spawn(move || {
                                read_openclaw_harness_again(
                                    &shared,
                                    || probe.openclaw_harness(),
                                    thread::sleep,
                                    &OPENCLAW_VERSION_AGAIN,
                                );
                            });
                        if let Err(error) = spawned {
                            eprintln!(
                                "tasks: Harness's version not read again: {error}; OpenClaw stays the lamp's engine"
                            );
                        }
                    }
                    Some(Err(error)) => eprintln!(
                        "tasks: Harness's version not read again: {error}; OpenClaw stays the lamp's engine"
                    ),
                    None => {}
                }
            }
        }
        Ok(Production::Cli(Box::new(cli)).routed())
    });
    // A skill's run Harness's daemon holds is ended (its token revoked, its
    // session closed) before lamp-tasks exits (Thirteen's P2 on #6684);
    // bounded by `skill_task::STOP_WAIT`.
    if let Some(skill_served) = skill_served {
        // Served may have returned before the stop was set (an error at
        // start-up): set it, or the accept loop would never end.
        skill_stop.store(true, Ordering::Release);
        let _ = skill_served.join();
    }
    served
}

/// The machines a `harness machines` look said are offline (`status:
/// offline`), the lamp itself left out: a named hand-over to the lamp does
/// not list their sessions ([`SessionMachines::offline`]). A machine whose
/// presence is `unknown` or not given is still listed.
pub fn offline_machines(listed: &[AccountMachine]) -> BTreeSet<String> {
    listed
        .iter()
        .filter(|machine| !machine.current && machine.status.as_deref() == Some("offline"))
        .map(|machine| machine.machine_id.clone())
        .collect()
}

/// Injection boundary for scripted host tests. Implementations must bound and
/// cancel their local work; the service cannot forcibly stop a Rust thread.
pub fn serve_with_adapter<C: Clock, A: Adapter>(
    config: Config,
    clock: C,
    stop: Arc<AtomicBool>,
    make_adapter: impl FnOnce(&str) -> io::Result<A>,
) -> io::Result<()> {
    if !config.enabled {
        return Ok(());
    }
    if config.socket == config.voice_socket {
        return Err(invalid("public and trusted sockets must differ"));
    }
    if config
        .app_socket
        .as_ref()
        .is_some_and(|app| *app == config.socket || *app == config.voice_socket)
    {
        return Err(invalid("the app's socket must differ from the others"));
    }
    let began = Instant::now();
    let sample = clock.sample()?;
    // The lamp's own panes, read between jobs (#8105): which run OpenClaw.
    let lamp_panes = lamp_target_of(&config);
    let mut engine = Engine::open(
        Store::open(&config.dir)?,
        config.targets,
        &random_id()?,
        &random_id()?,
        &sample,
    )
    .map_err(io::Error::other)?;
    engine.close_told(config.close_told);
    // `LAMP_TASKS_ONE_SESSION` on (#7600), as `serve` opened it.
    engine.keep_untold(crate::one_session::LAMP.get().is_some());
    engine.hermes_on_lamp(
        config
            .set_up_later
            .as_ref()
            .is_some_and(|later| later.lamp.is_some()),
    );
    if let Some(version) = config.targets_newer {
        engine.targets_newer(version);
    }
    let adapter = make_adapter(engine.store_id())?;
    if adapter.absent() {
        engine.no_harness();
    }
    let restart_wanted = adapter.restart_wanted();
    let sign_in_starter = if config.sign_in_by_code {
        let starter = adapter.sign_in_starter();
        if starter.is_none() {
            eprintln!(
                "tasks: --sign-in-by-code asked, but this adapter has no sign-in; it stays off"
            );
        }
        starter
    } else {
        None
    };
    let lane = if config.push_wait {
        let lane = adapter.wait_lane();
        if lane.is_none() {
            eprintln!(
                "tasks: --push-wait asked, but this adapter has no wait; the watch looks as before"
            );
        }
        lane
    } else {
        None
    };
    let watch_lane = if config.push_watch {
        let lane = adapter.watch_lane();
        if lane.is_none() {
            eprintln!(
                "tasks: --push-watch asked, but this adapter has no watch; the watch looks as before"
            );
        }
        lane
    } else {
        None
    };
    let engines_lane = if config
        .set_up_later
        .as_ref()
        .is_some_and(|later| later.engines && later.from_machines.is_some())
    {
        let lane = adapter.engines_lane();
        if lane.is_none() {
            eprintln!(
                "tasks: --engines-from-machines asked, but this adapter has no engines lane; nothing is refused early"
            );
        }
        lane
    } else {
        None
    };
    let session_lane = adapter.session_lane();
    let current = Arc::new(Mutex::new(Report {
        updated: Instant::now(),
        summary: engine.summary(),
        requests: 0,
        cli_busy: false,
        status: None,
        reads: None,
        set_up: None,
        watched: Vec::new(),
        prompts: BTreeMap::new(),
    }));
    let (public, _public_binding) = bind(&config.socket)?;
    let (trusted, _trusted_binding) = bind(&config.voice_socket)?;
    // The app's route (#5198): with `--sign-in-by-code` only, as the part
    // without it has no sign-in to give.
    let app = match config.app_socket.as_ref() {
        Some(path) if config.sign_in_by_code => Some(bind(path)?),
        Some(_) => {
            eprintln!(
                "tasks: --app-socket asked without --sign-in-by-code; the app's route stays off"
            );
            None
        }
        None => None,
    };
    let bus = Bus::new(&config.bus_root)?;
    let mut diagnostic =
        bus.publisher_declared(Diagnostic::TOPIC, &Diagnostic::declaration(), "tasks")?;
    // Without `--progress` the topic is not touched at all.
    let mut status_out = if config.progress {
        // A skill's runs beside it (#7873): `tasks/status` lists only the
        // tasks in the store, which a skill's run never enters.
        crate::skill_task::tell_runs_on(bus.publisher_declared(
            lamp_msgs::SkillTask::TOPIC,
            &lamp_msgs::SkillTask::declaration(),
            "tasks",
        )?);
        Some(bus.publisher_declared(TaskStatus::TOPIC, &TaskStatus::declaration(), "tasks")?)
    } else {
        None
    };
    let mut status_published = 0u64;
    // An OpenClaw task's own steps (#7267), on a thread of their own, never
    // on this accept loop: read while lamp-peek's monitor flag is there or
    // with `LAMP_TASKS_STEPS=on` (#9211); else nothing is read and a work
    // record's step stays empty, its tools from `harness show` alone. While
    // read, each tool call's number and name also go to its task's work
    // record (#7930).
    let reader = steps_reader(
        std::env::var(crate::steps::SWITCH).ok().as_deref(),
        std::env::var(crate::steps::STATE_SETTING).ok().as_deref(),
    );
    // `tasks/step` is declared at its first step, so a lamp whose steps are
    // never read (no peek flag, no switch) never makes the topic.
    let step_bus = bus.clone();
    let mut out: Option<Publisher> = None;
    let report = current.clone();
    let prompted = current.clone();
    let mut errors = 0u64;
    let _steps = crate::steps::spawn(
        reader,
        move || {
            report
                .lock()
                .map(|report| report.watched.clone())
                .unwrap_or_default()
        },
        move |task| {
            prompted
                .lock()
                .ok()
                .and_then(|report| report.prompts.get(&task).cloned())
        },
        move |step| {
            let mut record = |task: u64, n: u64, tool: &str| {
                let at = unix_ms();
                crate::works::with(|board| board.step(task, n, tool, at));
            };
            // The bus gets the step with no words; its words go
            // only to lamp-peek's words socket, while its monitor
            // flag is there (#9211).
            crate::steps::deliver(
                step,
                &mut record,
                &mut |step: &TaskStep| {
                    if out.is_none() {
                        out = step_bus
                            .publisher_declared(TaskStep::TOPIC, &TaskStep::declaration(), "tasks")
                            .ok();
                    }
                    match out.as_mut() {
                        Some(out) => publish(out, step, &mut errors),
                        None => errors = errors.saturating_add(1),
                    }
                },
                &mut |step: &TaskStep| {
                    lamp_ipc::monitor::send_words(TaskStep::TOPIC, || {
                        serde_json::to_value(step).ok()
                    });
                },
            );
        },
        stop.clone(),
    )?;
    let _stopping = StopOnDrop(stop.clone());
    let (jobs_tx, jobs_rx) = mpsc::sync_channel(1);
    let (outcomes_tx, outcomes_rx) = mpsc::sync_channel(1);
    let cli_stop = stop.clone();
    let cli = thread::Builder::new()
        .name("tasks-harness".into())
        .spawn(move || {
            let mut gateway = adapter.openclaw_gateway();
            // Only while lamp-update asks, that is with its switch on
            // (Twelve's P1 on #8223): with it off, no `ps` is ever run.
            let mut panes_last: Option<Instant> = None;
            while !cli_stop.load(Ordering::Acquire) {
                if crate::gateway::panes_due(panes_last) {
                    panes_last = Some(Instant::now());
                    if let Some(lamp) = lamp_panes() {
                        // lamp-tasks' own kept pane is not a person's: idle,
                        // it keeps no Gateway in use.
                        let own = crate::one_session::LAMP
                            .get()
                            .and_then(|one| one.own_agent());
                        crate::gateway::panes_read(
                            &adapter.status(&lamp.machine_id),
                            own.as_deref(),
                        );
                    }
                }
                match jobs_rx.recv_timeout(TICK) {
                    Ok(job) => {
                        let result = match job {
                            Job::Launch(job) => Outcome::Launch(
                                job.task_id,
                                job.launch.name.clone(),
                                // A direct Hermes task waits on its own
                                // session's readiness; OpenClaw's on the
                                // Gateway wait, as Harness's.
                                // OpenClaw not the lamp's default:
                                // refused at once, never its Gateway's
                                // 60 s wait for a gateway not run.
                                crate::direct::not_default_for(&job.launch)
                                    .or_else(|| {
                                        crate::direct::not_ready_for(
                                            &job.launch,
                                            crate::gateway::READY_WITHIN,
                                        )
                                    })
                                    .unwrap_or_else(|| {
                                        crate::gateway::launch_with(
                                            gateway.as_mut(),
                                            &job.launch,
                                            || adapter.launch(&job.launch),
                                        )
                                    }),
                            ),
                            Job::Observe(job) => {
                                // A direct task: its gateway run's look,
                                // never Harness's `show`.
                                let began = Instant::now();
                                let result = crate::direct::lamp_observe(
                                    &job.engine.bus_name(),
                                    &job.machine_id,
                                    &job.agent_id,
                                )
                                .unwrap_or_else(|| adapter.observe(&job.machine_id, &job.agent_id));
                                Outcome::Observe(job, result, began.elapsed().as_millis())
                            }
                            Job::Status(machine) => {
                                let result = adapter.status(&machine);
                                Outcome::Status(machine, result)
                            }
                            Job::Close(job) => {
                                let result = close_told(&adapter, &job);
                                Outcome::Close(job, result)
                            }
                            Job::Check(job, cancel) => {
                                let result =
                                    adapter.started(&job.launch.target.machine_id, &cancel);
                                Outcome::Check(job, result)
                            }
                            Job::SignIn => Outcome::SignIn(adapter.signed_in_here()),
                            Job::Machines => Outcome::Machines(adapter.machines()),
                            Job::StartDaemon(false) => {
                                Outcome::StartDaemon(false, adapter.start_daemon())
                            }
                            Job::StartDaemon(true) => {
                                Outcome::StartDaemon(true, adapter.restart_daemon())
                            }
                            Job::RestartDaemon => Outcome::RestartDaemon(adapter.restart_daemon()),
                        };
                        if outcomes_tx.try_send(result).is_err() {
                            break;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })?;
    let (owner_tx, owner_rx) = mpsc::sync_channel(REQUEST_QUEUE);
    let owner_stop = stop.clone();
    let switches = (config.watch, config.progress, config.close_told);
    let daemon_retry_after = config.daemon_retry_after;
    let set_up_later = config.set_up_later.clone();
    let report = current.clone();
    // In the state folder beside the store's (`/var/lib/lampos-tasks`).
    let sign_in_ids = config
        .dir
        .parent()
        .unwrap_or(&config.dir)
        .join(SIGN_IN_ID_FILE);
    let session_index = config.dir.join(SESSION_INDEX_FILE);
    let engine_default = config.dir.join(ENGINE_DEFAULT_FILE);
    let owner = thread::Builder::new()
        .name("tasks-store".into())
        .spawn(move || {
            owner(
                engine,
                clock,
                owner_rx,
                (jobs_tx, outcomes_rx),
                report,
                (owner_stop, sign_in_ids, session_index, engine_default),
                (
                    switches.0,
                    switches.1,
                    lane,
                    watch_lane,
                    switches.2,
                    set_up_later,
                    sign_in_starter,
                    daemon_retry_after,
                    engines_lane,
                    restart_wanted,
                    session_lane,
                ),
            )
        })?;
    let actions_done = Reporter::from_environment(ActionServer::Tasks);
    let (clients_tx, clients_rx) =
        mpsc::sync_channel::<(UnixStream, Instant, Route, Call)>(CLIENT_QUEUE);
    let clients_rx = Arc::new(Mutex::new(clients_rx));
    let rejected = Arc::new(AtomicU64::new(0));
    let mut workers = Vec::new();
    for number in 0..WORKERS {
        let incoming = clients_rx.clone();
        let writer = owner_tx.clone();
        let stopped = stop.clone();
        workers.push(
            thread::Builder::new()
                .name(format!("tasks-client-{number}"))
                .spawn(move || {
                    while !stopped.load(Ordering::Acquire) {
                        if let Some((client, accepted, route, call)) =
                            incoming.lock().ok().and_then(|r| r.try_recv().ok())
                        {
                            serve_client(client, accepted, route, &writer, call);
                        } else {
                            thread::sleep(Duration::from_millis(5));
                        }
                    }
                })?,
        );
    }
    let mut last_publish: Option<Instant> = None;
    let mut last_ready = None;
    let mut errors = 0u64;
    let mut failure = None;
    while !stop.load(Ordering::Acquire)
        && config.run_for.is_none_or(|limit| began.elapsed() < limit)
    {
        let computer_tasks = computer_tasks_on(std::env::var(COMPUTER_TASKS).ok().as_deref());
        let desk_caller = std::env::var(COMPUTER_CALLER).as_deref() == Ok("same-user");
        let listeners = [
            Some((&public, Route::Public)),
            Some((&trusted, Route::Voice)),
            app.as_ref().map(|(listener, _)| (listener, Route::App)),
        ];
        for (listener, route) in listeners.into_iter().flatten() {
            for _ in 0..WORKERS + CLIENT_QUEUE {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let call = request_call(&actions_done, route, &stream);
                        // The app's route is lamp-cloud's only (#5379): any
                        // other caller is closed with no answer.
                        // lamp-update may read the lamp's default engine
                        // there, and nothing else (#8105).
                        let mut route = route;
                        if route == Route::App {
                            let caller = lamp_ipc::caller::of_stream(&stream);
                            if update_caller_may(caller.as_ref()) {
                                route = Route::UpdateRead;
                            } else if computer_tasks
                                && (computer_caller_may(
                                    caller.as_ref(),
                                    rustix::process::geteuid().as_raw(),
                                ) || (desk_caller
                                    && caller.as_ref().is_some_and(|caller| {
                                        caller.uid == rustix::process::geteuid().as_raw()
                                    })))
                            {
                                route = Route::Computer;
                            } else if !(config.app_caller)(caller.as_ref()) {
                                eprintln!(
                                    "tasks: the app's route refused {}",
                                    refused_caller(caller.as_ref())
                                );
                                continue;
                            }
                        }
                        if let Err(error) =
                            clients_tx.try_send((stream, Instant::now(), route, call))
                        {
                            rejected.fetch_add(1, Ordering::Relaxed);
                            let (reason, (stream, _, _, call)) = match error {
                                TrySendError::Full(client) => (ActionReason::Busy, client),
                                TrySendError::Disconnected(client) => {
                                    (ActionReason::Unavailable, client)
                                }
                            };
                            // The existing overload protocol closes without a reply.
                            drop(stream);
                            call.finish(ActionOutcome::Refused, Some(reason));
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => {
                        failure = Some(e);
                        break;
                    }
                }
            }
        }
        if let Ok(locked) = current.try_lock() {
            let report = locked.clone();
            drop(locked);
            if let (Some(out), Some((number, status))) = (status_out.as_mut(), &report.status)
                && *number > status_published
            {
                publish(out, status.as_ref(), &mut errors);
                status_published = *number;
            }
            let ready = report.updated.elapsed() <= STALE_AFTER
                && !owner.is_finished()
                && !cli.is_finished();
            if last_publish.is_none_or(|last| last.elapsed() >= config.report_every)
                || last_ready != Some(ready)
            {
                // The newest hand-over did not reach Harness: with no
                // internet, every one fails while the store is well (#830).
                let handover_failed = report.summary["last_handover"] == "failed";
                // Targets for a newer build, and a store kept aside: the
                // part runs, and says so until someone looks (#1505).
                let targets_newer = report.summary["targets_newer"].as_u64();
                let set_aside = report.summary["set_aside"].as_str().map(str::to_owned);
                // Stored tasks a newer build wrote that this one can't read:
                // kept as they are, and not followed (#1680).
                let unread = report.summary["unread"].as_u64().unwrap_or(0);
                // With `--set-up-later`: why hand-overs are off, or will
                // fail, while the lamp is not yet set up for them (#1676).
                // Not set up is not unwell; a targets file that is not
                // valid is.
                let set_up = report.set_up;
                let targets_invalid = set_up.is_some_and(|found| found.targets_invalid);
                let off = set_up.and_then(|found| {
                    if report.summary["no_harness"] == true {
                        Some(("no_harness", "Harness is not installed on this lamp; hand-overs are off until it is"))
                    } else if targets_newer.is_some() {
                        None
                    } else if report.summary["targets"] == 0 {
                        Some(("no_computer", "No computer to hand tasks to yet: the task targets are missing or empty"))
                    } else if found.sign_in == Some(SignIn::Out) && found.here {
                        Some(("computers_need_sign_in", "Harness is not signed in: tasks go to the lamp's own agent; sign in to hand tasks to your computers"))
                    } else if found.sign_in == Some(SignIn::Out) {
                        Some(("not_signed_in", "Harness is not signed in to the person's account; hand-overs fail until it is"))
                    } else {
                        None
                    }
                });
                let level = if !ready {
                    Level::Error
                } else if errors > 0
                    || targets_newer.is_some()
                    || targets_invalid
                    || set_aside.is_some()
                    || unread > 0
                    || handover_failed
                {
                    Level::Warn
                } else {
                    Level::Ok
                };
                let newer_message = targets_newer.map(|version| match version {
                    // Version 1 with a field or an engine this build does
                    // not know: a newer build's, or a hand-made typo.
                    1 => "The task targets have a field or an engine this build doesn't know (from a newer build, or mistyped); hand-overs are off until they match this build".to_owned(),
                    version => format!("The task targets were written for a newer build (version {version}); hand-overs are off until they match this build"),
                });
                let message = if !ready {
                    "Tasks owner or CLI worker is unavailable"
                } else if errors > 0 {
                    "Tasks has bus publication failures"
                } else if let Some(message) = newer_message.as_deref() {
                    message
                } else if let Some((_, message)) = off {
                    message
                } else if targets_invalid {
                    "The task targets file changed and is not valid; the targets before it are kept"
                } else if set_aside.is_some() {
                    "Tasks set aside a store from a newer build; its tasks are not followed"
                } else if unread > 0 {
                    "Tasks kept stored tasks from a newer build that this build can't read; they are not followed"
                } else if handover_failed {
                    "Tasks could not hand the last task over"
                } else {
                    ""
                };
                let mut value = Diagnostic::new(level, "tasks", message)
                    .with("store_ready", ready)
                    .with("cli_busy", report.cli_busy)
                    .with("requests", report.requests)
                    .with("publish_errors", errors)
                    .with("clients_refused", rejected.load(Ordering::Relaxed))
                    .with("completion_supported", false);
                for field in [
                    "retained",
                    "queued",
                    "attempting",
                    "accepted",
                    "pending",
                    "uncertain",
                    "observations",
                    "speech_spoken",
                    "speech_uncertain",
                ] {
                    if let Some(count) = report.summary[field].as_u64() {
                        value = value.with(field, count);
                    }
                }
                if let Some(version) = targets_newer {
                    value = value.with("targets_newer", version);
                }
                if let Some(name) = set_aside.as_deref() {
                    value = value.with("set_aside", name);
                }
                if unread > 0 {
                    value = value.with("unread", unread);
                }
                if let Some(found) = set_up {
                    if let Some((reason, _)) = off {
                        value = value.with("handovers_off", reason);
                    }
                    if let Some(sign_in) = found.sign_in {
                        value = value.with("signed_in", sign_in.name());
                    }
                    if found.targets_invalid {
                        value = value.with("targets_invalid", true);
                    }
                }
                // Only with `--progress`: without it the report is as it was.
                if let Some(reads) = report.reads {
                    value = value
                        .with("status_reads", reads.reads)
                        .with("status_failures", reads.failures)
                        .with("status_last_ms", reads.last_ms)
                        .with("status_most_ms", reads.most_ms)
                        .with("status_published", status_published);
                }
                publish(&mut diagnostic, &value, &mut errors);
                // The status topic promises no period: it says it is alive.
                if let Some(out) = status_out.as_mut()
                    && out.alive().is_err()
                {
                    errors = errors.saturating_add(1);
                }
                last_publish = Some(Instant::now());
                last_ready = Some(ready);
            }
        }
        // A worker that ended because the service was asked to stop has
        // not failed: the stop can come between this loop's check and
        // here. One that failed on its own still says so when joined.
        if !stop.load(Ordering::Acquire) && (owner.is_finished() || cli.is_finished()) {
            failure = Some(io::Error::other("Tasks worker stopped"));
        }
        if failure.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    stop.store(true, Ordering::Release);
    drop(clients_tx);
    drop(owner_tx);
    for worker in workers {
        let _ = worker.join();
    }
    let shutdown = Instant::now();
    while (!owner.is_finished() || !cli.is_finished()) && shutdown.elapsed() < SHUTDOWN_WAIT {
        thread::sleep(Duration::from_millis(5));
    }
    if !owner.is_finished() || !cli.is_finished() {
        return Err(io::Error::other(
            "Tasks worker did not stop; exit this process before restarting",
        ));
    }
    cli.join()
        .map_err(|_| io::Error::other("Tasks CLI worker panicked"))?;
    owner
        .join()
        .map_err(|_| io::Error::other("Tasks store worker panicked"))??;
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// `status` and the app's `app_sign_in_state` answered with Harness's
/// sign-in as `serve --set-up-later` last read it from Harness itself
/// (`signed_in`: `yes`, `offline` or `no`, its journal's "Harness signed in:
/// …"): for the voice's sentence about Harness at the end of onboarding
/// (#5488), and for the app's Harness row (#5524), which is right after a
/// restart too, when no sign-in is open and the view says `none`. Not read
/// yet, or without `--set-up-later`, the answer is as it was; so is every
/// other answer.
fn with_sign_in(
    request: &Request,
    answer: Result<Value, EngineError>,
    sign_in: Option<SignIn>,
) -> Result<Value, EngineError> {
    // `targets` too (the owner, 25 Nov): the voice says why an agent no
    // computer can take isn't available (Harness signed out).
    let (Request::Status {} | Request::AppSignInState {} | Request::Targets {}, Some(sign_in)) =
        (request, sign_in)
    else {
        return answer;
    };
    answer.map(|mut body| {
        if body.is_object() {
            body["signed_in"] = sign_in.name().into();
        }
        body
    })
}

#[cfg(test)]
#[path = "runtime_actions_done_tests.rs"]
mod actions_done_tests;

#[cfg(test)]
mod tests {
    use super::code_handed;

    /// #8170, the first builder's 04:16 ruling on #8240: a start that timed
    /// out is looked for by its own name for 15 minutes from its end, and
    /// is found whenever its name shows (lamp-06c1 landed two at 6 and 9
    /// minutes). Not found by then: not started, but only in this boot and
    /// with nothing that could be it titled; else, and with a list not
    /// read, not sure. In another boot (no end dated, Twelve's HOLD item 2)
    /// it is looked for the window from this boot's first look, then never
    /// said "not started".
    #[test]
    fn a_start_is_looked_for_by_its_name_for_the_window_then_not_started_or_not_sure() {
        use super::{CheckJob, START_WINDOW_MS, StartSettled, start_settled};
        use crate::start_check::Started;
        use std::collections::BTreeMap;
        let job = |ended_ago_ms| CheckJob {
            task_id: 1,
            launch: crate::harness::Launch {
                name: "lamp-0123456789abcdef0123456789abcdef".into(),
                prompt: "Write a short poem".into(),
                target: crate::harness::Target {
                    machine_id: "0123456789abcdef0123456789abcdef".into(),
                    project: "project".into(),
                    engine: crate::harness::EngineKind::Claude,
                },
                session: None,
            },
            ended_ago_ms,
            known: Vec::new(),
        };
        let row = |name: &str, folder: &str| Started {
            id: "11111111-1111-4111-8111-111111111111".into(),
            name: Some(name.into()),
            folder: Some(folder.into()),
        };
        let index = BTreeMap::new();
        let titled = || Ok(vec![row("Short poem", "/Users/me/harnesses/project")]);
        let elsewhere = || Ok(vec![row("my notes", "/Users/me/code/other")]);
        let busy = || Err("busy".to_string());
        let settle = |ago, listed, looked| start_settled(&job(ago), listed, &index, looked);
        let last = START_WINDOW_MS - 1;

        // This boot: within the window, nothing settles but its name; the
        // old 60 s bound says nothing now.
        for ago in [1_000, 61_000, 120_000, 360_000, 540_000, last] {
            assert_eq!(settle(Some(ago), titled(), 0), None, "{ago}");
            assert_eq!(settle(Some(ago), elsewhere(), 0), None, "{ago}");
            assert_eq!(settle(Some(ago), busy(), 0), None, "{ago}");
        }
        assert_eq!(
            settle(Some(START_WINDOW_MS), elsewhere(), 0),
            Some(StartSettled::NotStarted)
        );
        assert_eq!(
            settle(Some(START_WINDOW_MS), titled(), 0),
            Some(StartSettled::Unsure)
        );
        assert_eq!(
            settle(Some(START_WINDOW_MS), busy(), 0),
            Some(StartSettled::Unsure)
        );
        // Another boot: the window from this boot's first look, then never
        // "not started".
        for looked in [0, 60_000, last] {
            assert_eq!(settle(None, elsewhere(), looked), None, "{looked}");
            assert_eq!(settle(None, busy(), looked), None, "{looked}");
        }
        for listed in [elsewhere(), titled(), busy()] {
            assert_eq!(
                settle(None, listed, START_WINDOW_MS),
                Some(StartSettled::Unsure)
            );
        }
        // Its own name: the lamp's, at once, in either boot, at 6 and 9
        // minutes as on lamp-06c1.
        let named = || {
            Ok(vec![row(
                "lamp-0123456789abcdef0123456789abcdef",
                "/x/project",
            )])
        };
        for ago in [None, Some(1_000), Some(360_000), Some(540_000)] {
            assert_eq!(
                settle(ago, named(), 0),
                Some(StartSettled::Started {
                    agent_id: "11111111-1111-4111-8111-111111111111".into()
                })
            );
        }
    }

    /// #7930, #9211: the steps' reader reads with `LAMP_TASKS_STEPS` exactly
    /// `on` whatever lamp-peek's flag; off, unset or anything else, only
    /// while the flag is there (never here), so nothing is read, for the
    /// work records neither.
    #[test]
    fn no_steps_read_with_the_switch_off_and_no_peek_flag() {
        assert!(!lamp_ipc::monitor::on(), "a test machine has no peek flag");
        for off in [None, Some("off"), Some(""), Some("1"), Some("ON")] {
            assert!(!super::steps_reader(off, None).wanted(), "{off:?}");
        }
        assert!(super::steps_reader(Some("on"), None).wanted());
    }

    /// #5488: `status` says Harness's sign-in once it was read, and nothing
    /// else changes; `targets` says it too (rule 2b, 25 Nov).
    #[test]
    fn status_says_harness_signed_in_once_read() {
        use super::{Request, SignIn, with_sign_in};
        let body = || Ok(serde_json::json!({"summary": {}}));
        for (sign_in, said) in [
            (SignIn::In, "yes"),
            (SignIn::Offline, "offline"),
            (SignIn::Out, "no"),
        ] {
            let answer = with_sign_in(&Request::Status {}, body(), Some(sign_in)).unwrap();
            assert_eq!(answer["signed_in"], said);
        }
        let unread = with_sign_in(&Request::Status {}, body(), None).unwrap();
        assert_eq!(unread, serde_json::json!({"summary": {}}));
        let targets = with_sign_in(&Request::Targets {}, body(), Some(SignIn::Out)).unwrap();
        assert_eq!(
            targets,
            serde_json::json!({"summary": {}, "signed_in": "no"})
        );
        let list = with_sign_in(
            &Request::List {
                after_id: 0,
                limit: 1,
            },
            body(),
            Some(SignIn::Out),
        )
        .unwrap();
        assert_eq!(list, serde_json::json!({"summary": {}}));
    }

    /// #5524: the app's state says Harness's sign-in once it was read,
    /// beside the sign-in's own view; the app's other operations, and the
    /// state before the first read, are as they were.
    #[test]
    fn the_apps_state_says_harness_signed_in_once_read() {
        use super::{Request, SignIn, with_sign_in};
        let view = || Ok(serde_json::json!({"sign_in": "none", "revision": 0}));
        for (sign_in, said) in [
            (SignIn::In, "yes"),
            (SignIn::Offline, "offline"),
            (SignIn::Out, "no"),
        ] {
            let answer = with_sign_in(&Request::AppSignInState {}, view(), Some(sign_in)).unwrap();
            assert_eq!(answer["signed_in"], said);
            assert_eq!(answer["sign_in"], "none");
        }
        let unread = with_sign_in(&Request::AppSignInState {}, view(), None).unwrap();
        assert_eq!(unread, view().unwrap());
        let started = with_sign_in(
            &Request::AppSignInStart {
                method: Default::default(),
            },
            view(),
            Some(SignIn::Out),
        )
        .unwrap();
        assert_eq!(started, view().unwrap());
    }

    /// #5488 follow-up: a sign-in read that keeps failing (after a sign-out,
    /// say) does not keep the last answer for good: after
    /// `SIGN_IN_FAILED_READS` failed reads in a row (three looks, about
    /// three minutes on a lamp) it is let go, and `status` says no
    /// `signed_in` until a read answers again. Fewer failures keep it, and
    /// a read that answers starts the count again.
    #[test]
    fn a_sign_in_that_cannot_be_read_for_three_looks_is_let_go() {
        use super::{Request, SetUp, SignIn, with_sign_in};
        let mut found = SetUp::default();
        found.sign_in_read(SignIn::In);
        assert!(!found.sign_in_not_read());
        assert!(!found.sign_in_not_read());
        assert_eq!(found.sign_in, Some(SignIn::In), "two failures keep it");
        found.sign_in_read(SignIn::In);
        assert!(!found.sign_in_not_read());
        assert!(!found.sign_in_not_read());
        assert_eq!(found.sign_in, Some(SignIn::In), "an answer counts again");
        assert!(found.sign_in_not_read(), "the third in a row lets it go");
        assert_eq!(found.sign_in, None);
        let status = with_sign_in(
            &Request::Status {},
            Ok(serde_json::json!({"summary": {}})),
            found.sign_in,
        )
        .unwrap();
        assert_eq!(status, serde_json::json!({"summary": {}}));
        assert!(!found.sign_in_not_read(), "let go once");
        found.sign_in_read(SignIn::Out);
        assert_eq!(found.sign_in, Some(SignIn::Out));
    }

    #[test]
    fn a_code_handed_to_the_voice_is_one_line_without_its_digits() {
        let start = serde_json::json!({"sign_in": "code", "id": 3, "code": "12345678", "expires_in": 119, "code_told": true});
        let granted = serde_json::json!({"claim": "granted", "sign_in": "code", "id": 3, "code": "12345678", "expires_in": 119, "code_told": true});
        assert_eq!(code_handed(&start), Some("code handed to a start"));
        assert_eq!(code_handed(&granted), Some("code claimed"));
        for line in [code_handed(&start), code_handed(&granted)]
            .into_iter()
            .flatten()
        {
            assert!(!line.chars().any(|c| c.is_ascii_digit()), "{line}");
        }
        for nothing in [
            serde_json::json!({"sign_in": "starting", "id": 3}),
            serde_json::json!({"claim": "waiting", "id": 3}),
            serde_json::json!({"claim": "already_given", "id": 3}),
            serde_json::json!({"claim": "not_available", "id": 3}),
            serde_json::json!({"sign_in": "asking", "id": 3}),
        ] {
            assert_eq!(code_handed(&nothing), None, "{nothing}");
        }
    }

    use super::*;

    /// A person's stop waits on the owner up to its own bound; every other
    /// op keeps the usual 1.1 s, so no slow op holds a client 32 s.
    #[test]
    fn only_a_stop_waits_past_the_usual_request_deadline() {
        assert_eq!(REQUEST_DEADLINE, Duration::from_millis(1100));
        assert!(STOP_REQUEST_DEADLINE > crate::direct::STOP_CONFIRM_MOST);
        let guard = crate::protocol::Guard {
            store_id: "s".into(),
            revision: 0,
            request_id: "r".into(),
        };
        let stop = Request::Stop {
            guard: guard.clone(),
            id: 1,
        };
        assert_eq!(request_bound(&stop), STOP_REQUEST_DEADLINE);
        for other in [
            Request::Cancel { guard, id: 1 },
            Request::TasksNow {},
            Request::parse(br#"{"op":"status"}"#).unwrap(),
        ] {
            assert_eq!(request_bound(&other), REQUEST_DEADLINE, "{}", other.name());
        }
    }
    /// The Reviewer-lead's P2 on #8996: a stop awaiting its engine never
    /// holds a worker. One worker serves more stops than may be awaited
    /// at once, none answered by the owner, and then a `status` and a
    /// `tasks_now`: each is served at once. The stop past
    /// [`MOST_STOP_REPLIES`] is refused `busy` at once; the others are
    /// answered on their own threads when the owner answers.
    #[test]
    fn stops_awaiting_their_engines_never_hold_a_worker() {
        use std::io::{BufRead, BufReader};
        let (owner_tx, owner_rx) = mpsc::sync_channel::<Work>(REQUEST_QUEUE);
        let held = Arc::new(Mutex::new(Vec::new()));
        let keep = held.clone();
        let owner = thread::spawn(move || {
            for work in owner_rx {
                if matches!(work.request, Request::Stop { .. }) {
                    keep.lock().unwrap().push(work.response);
                } else {
                    let _ = work
                        .response
                        .try_send(Ok(json!({"ok":true,"op":work.request.name()})));
                }
            }
        });
        let line = |client: &UnixStream| -> Value {
            let mut text = String::new();
            BufReader::new(client).read_line(&mut text).unwrap();
            serde_json::from_str(&text).unwrap()
        };
        let ask = |text: &str| -> UnixStream {
            let (mut client, server) = UnixStream::pair().unwrap();
            // Set before the reply: macOS refuses it once the peer closed.
            client
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            client.write_all(text.as_bytes()).unwrap();
            client.write_all(b"\n").unwrap();
            let served = Instant::now();
            let call = Reporter::default().begin_stream(&server, "unknown");
            serve_client(server, served, Route::Voice, &owner_tx, call);
            // Never held for the owner's answer.
            assert!(
                served.elapsed() < Duration::from_millis(500),
                "{text}: held {:?}",
                served.elapsed()
            );
            client
        };
        let began = Instant::now();
        let mut stops: Vec<UnixStream> = (0..=MOST_STOP_REPLIES)
            .map(|id| {
                ask(&format!(
                    r#"{{"op":"stop","guard":{{"store_id":"s","revision":0,"request_id":"r{id}"}},"id":{id}}}"#
                ))
            })
            .collect();
        for op in ["status", "tasks_now"] {
            let client = ask(&format!(r#"{{"op":"{op}"}}"#));
            assert_eq!(line(&client)["op"], op);
        }
        assert!(
            began.elapsed() < Duration::from_secs(1),
            "{:?}",
            began.elapsed()
        );
        let over = stops.pop().unwrap();
        assert_eq!(line(&over)["error"], "busy");
        let waiting: Vec<_> = held.lock().unwrap().drain(..).collect();
        assert_eq!(waiting.len(), MOST_STOP_REPLIES);
        for response in waiting {
            response
                .try_send(Ok(json!({"ok":true,"stop":"stopped"})))
                .unwrap();
        }
        for client in &stops {
            assert_eq!(line(client)["stop"], "stopped");
        }
        drop(owner_tx);
        owner.join().unwrap();
    }

    /// One person's stop per task under way: another of the same task
    /// meanwhile is `unconfirmed` at once, never `busy` and never a second
    /// abort; another task's goes; once ended, the task's goes again.
    #[test]
    fn one_stop_per_task_is_under_way() {
        let stopping = Mutex::new(BTreeSet::new());
        let body = |id: u64| {
            json!({"ok":true,"id":id,"stop":crate::direct::STOPPING,"agent":"a",
                "data":{"id":id,"stop":crate::direct::STOPPING}})
        };
        assert!(begin_stop(&stopping, &body(7)));
        assert!(!begin_stop(&stopping, &body(7)));
        assert!(begin_stop(&stopping, &body(8)));
        let again = stop_in_flight(body(7));
        assert_eq!(again["stop"], "unconfirmed");
        assert_eq!(again["data"]["stop"], "unconfirmed");
        assert!(again.get("agent").is_none(), "{again}");
        end_stop(&stopping, Some(7));
        assert!(begin_stop(&stopping, &body(7)));
    }

    use std::os::unix::fs::symlink;

    /// #8105: lamp-update, root in its own unit, may read the lamp's
    /// default engine on the app's socket and nothing else; lamp-cloud is
    /// not taken for it, nor root in another unit, nor lamp-update as
    /// another user.
    #[test]
    fn lamp_update_may_read_the_lamps_default_engine_and_nothing_else() {
        let caller = |unit: Option<&str>, uid| Caller {
            pid: 7,
            uid,
            unit: unit.map(str::to_owned),
        };
        assert!(update_caller_may(Some(&caller(
            Some("lamp-update.service"),
            0
        ))));
        assert!(!update_caller_may(Some(&caller(
            Some("lamp-update.service"),
            990
        ))));
        assert!(!update_caller_may(Some(&caller(
            Some("lamp-cloud.service"),
            0
        ))));
        assert!(!update_caller_may(Some(&caller(Some("ssh.service"), 0))));
        assert!(!update_caller_may(Some(&caller(None, 0))), "no unit read");
        assert!(!update_caller_may(None));
        assert!(
            !app_caller_may(Some(&caller(Some("lamp-update.service"), 0)), 990),
            "lamp-update never gets the app's route itself"
        );
        assert!(update_read_may(
            &Request::parse(br#"{"op":"app_engine_default_state"}"#).unwrap()
        ));
        for refused in [
            &br#"{"op":"app_engine_default","engine":"openclaw"}"#[..],
            br#"{"op":"app_sign_in_state"}"#,
        ] {
            assert!(!update_read_may(&Request::parse(refused).unwrap()));
        }
    }

    /// lamp-update's install one-shot (lamp-update-harness.service) runs
    /// OpenClaw's package cutover, which asks the lamp's default engine
    /// before it swaps the tree under a running gateway. Refused here, its
    /// selection stayed unknown and a running OpenClaw lamp never took a new
    /// pinned tree (the searxng plugin, #8976). Root in that unit gets the
    /// same read and nothing more; the unit as another user does not.
    /// `agent.task` (the hackathon's brain op): only lamp-control's door, run as lamp-tasks' own user, may start a computer's
    /// task, only with `LAMP_TASKS_COMPUTER_TASKS=on` exactly, and its route asks only the reads, `prepare` and `confirm`.
    #[test]
    fn only_lamp_controls_door_may_start_a_computers_task_with_the_switch_on() {
        let caller = |unit: Option<&str>, uid| Caller {
            pid: 7,
            uid,
            unit: unit.map(str::to_owned),
        };
        assert!(computer_caller_may(
            Some(&caller(Some("lamp-control.service"), 990)),
            990
        ));
        assert!(!computer_caller_may(
            Some(&caller(Some("lamp-control.service"), 0)),
            990
        ));
        assert!(!computer_caller_may(
            Some(&caller(Some("lamp-cloud.service"), 990)),
            990
        ));
        assert!(!computer_caller_may(Some(&caller(None, 990)), 990));
        assert!(!computer_caller_may(None, 990));
        assert!(computer_tasks_on(Some("on")));
        for off in [None, Some(""), Some("1"), Some("ON"), Some("true")] {
            assert!(!computer_tasks_on(off), "{off:?}");
        }
        let request = |line: &str| serde_json::from_str::<Request>(line).unwrap();
        let guard = r#""guard":{"store_id":"0123456789abcdef0123456789abcdef","revision":1,"request_id":"c-1"}"#;
        for may in [
            r#"{"op":"status"}"#.to_owned(),
            r#"{"op":"targets"}"#.to_owned(),
            format!(r#"{{"op":"prepare",{guard},"text":"tidy my notes","target":"lamp"}}"#),
            format!(r#"{{"op":"confirm",{guard},"id":3,"prepared_digest":"d","session_id":"s"}}"#),
        ] {
            assert!(computer_may(&request(&may)), "{may}");
        }
        for may_not in [
            format!(r#"{{"op":"cancel",{guard},"id":3}}"#),
            format!(
                r#"{{"op":"claim_speech",{guard},"id":3,"observation_id":1,"text":"x","session_id":"s"}}"#
            ),
            r#"{"op":"forget_sessions"}"#.to_owned(),
        ] {
            assert!(!computer_may(&request(&may_not)), "{may_not}");
        }
    }

    /// Seventh's P3 on #9130: lamp-control's trusted confirm is only of a
    /// task its own route prepared, never a spoken task's waiting for the
    /// person's yes, and each prepared task is confirmed once.
    #[test]
    fn lamp_controls_route_confirms_only_a_task_it_prepared() {
        let request = |line: &str| serde_json::from_str::<Request>(line).unwrap();
        let guard = r#""guard":{"store_id":"0123456789abcdef0123456789abcdef","revision":1,"request_id":"c-1"}"#;
        let confirm = |id: u64| {
            request(&format!(
                r#"{{"op":"confirm",{guard},"id":{id},"prepared_digest":"d","session_id":"s"}}"#
            ))
        };
        let prepare = request(&format!(
            r#"{{"op":"prepare",{guard},"text":"tidy my notes","target":"lamp"}}"#
        ));
        let mut prepared = ComputerPrepared::default();
        // A task the voice prepared (3): not this route's to confirm.
        assert!(!prepared.may(&confirm(3)));
        assert!(prepared.may(&prepare));
        assert!(prepared.may(&request(r#"{"op":"status"}"#)));
        prepared.answered(
            &prepare,
            &Ok::<_, ()>(json!({"id": 4, "prepared_digest": "d"})),
            false,
        );
        assert!(prepared.may(&confirm(4)));
        assert!(!prepared.may(&confirm(3)));
        // A refused confirm keeps it; a confirmed one is let go.
        prepared.answered(&confirm(4), &Err::<Value, _>(()), false);
        assert!(prepared.may(&confirm(4)));
        prepared.answered(
            &confirm(4),
            &Ok::<_, ()>(json!({"id": 4, "queued": true})),
            false,
        );
        assert!(!prepared.may(&confirm(4)));
        // Only the newest are kept.
        for id in 10..10 + COMPUTER_PREPARED_MOST as u64 + 1 {
            prepared.answered(&prepare, &Ok::<_, ()>(json!({"id": id})), false);
        }
        assert!(!prepared.may(&confirm(10)));
        assert!(prepared.may(&confirm(11)));
    }

    /// The agent's final reply, for a computer's `task.done`: lamp-control's
    /// route reads an observation only of a task it confirmed itself, never
    /// of a spoken task's or one it only prepared.
    #[test]
    fn lamp_controls_route_reads_an_observation_only_of_a_task_it_confirmed() {
        let request = |line: &str| serde_json::from_str::<Request>(line).unwrap();
        let guard = r#""guard":{"store_id":"0123456789abcdef0123456789abcdef","revision":1,"request_id":"c-1"}"#;
        let confirm = request(&format!(
            r#"{{"op":"confirm",{guard},"id":4,"prepared_digest":"d","session_id":"s"}}"#
        ));
        let prepare = request(&format!(
            r#"{{"op":"prepare",{guard},"text":"tidy my notes","target":"lamp"}}"#
        ));
        let observation = |id: u64| {
            request(&format!(
                r#"{{"op":"get_observation","id":{id},"observation_id":1}}"#
            ))
        };
        assert!(computer_may(&observation(4)), "the route may ask it at all");
        let mut prepared = ComputerPrepared::default();
        assert!(!prepared.may(&observation(4)), "nothing confirmed yet");
        prepared.answered(&prepare, &Ok::<_, ()>(json!({"id": 4})), false);
        assert!(!prepared.may(&observation(4)), "prepared is not confirmed");
        prepared.answered(&confirm, &Err::<Value, _>(()), false);
        assert!(
            !prepared.may(&observation(4)),
            "a refused confirm is not a start"
        );
        prepared.answered(
            &confirm,
            &Ok::<_, ()>(json!({"id": 4, "queued": true})),
            false,
        );
        assert!(prepared.may(&observation(4)));
        assert!(
            !prepared.may(&observation(3)),
            "a spoken task's observation is never read here"
        );
    }

    /// The Reviewer's P3 on #9130: the voice's prepare is the engine's last
    /// receipt; the same request asked again on lamp-control's route gets
    /// that receipt back, the voice's task's id with it, and its route still
    /// may not confirm that task. As the loop does: `replays` read before
    /// `handle`, then `answered`.
    #[test]
    fn a_voice_prepare_replayed_on_lamp_controls_route_is_not_its_to_confirm() {
        use crate::protocol::Guard;
        let root = tempfile::tempdir().unwrap();
        let clock = |monotonic_ms| ClockSample {
            boot_id: "test-boot".into(),
            monotonic_ms,
        };
        let targets = BTreeMap::from([(
            LAMP_TARGET.to_owned(),
            Target {
                machine_id: PANE_MACHINE.into(),
                project: "lamp".into(),
                engine: EngineKind::Openclaw,
            },
        )]);
        let mut engine = Engine::open(
            Store::open(&root.path().join("private")).unwrap(),
            targets,
            &"1".repeat(32),
            &"2".repeat(32),
            &clock(0),
        )
        .unwrap();
        let guard = |engine: &Engine<Store>, what: &str| Guard {
            store_id: engine.store_id().into(),
            revision: engine.revision(),
            request_id: format!("{what}-{}", engine.revision()),
        };
        let spoken = Request::Prepare {
            guard: guard(&engine, "voice-prepare"),
            text: "What's on my calendar?".into(),
            target: LAMP_TARGET.into(),
            session: None,
            no_news: false,
            engine: None,
        };
        let voice = engine.handle(&spoken, &clock(0), true).unwrap();
        let id = voice["id"].as_u64().unwrap();
        // The same request on lamp-control's route.
        let mut prepared = ComputerPrepared::default();
        let replayed = engine.replays(&spoken);
        let answer = engine.handle(&spoken, &clock(1), false);
        assert_eq!(answer.as_ref().ok(), Some(&voice), "the receipt again");
        prepared.answered(&spoken, &answer, replayed);
        let confirm = Request::Confirm {
            guard: guard(&engine, "confirm"),
            id,
            prepared_digest: voice["prepared_digest"].as_str().unwrap().into(),
            session_id: engine.session_id().into(),
        };
        assert!(
            !prepared.may(&confirm),
            "the voice's task became lamp-control's to confirm"
        );
        // Its own fresh prepare is its own.
        let own = Request::Prepare {
            guard: guard(&engine, "control-prepare"),
            text: "Tidy my notes.".into(),
            target: LAMP_TARGET.into(),
            session: None,
            no_news: false,
            engine: None,
        };
        let replayed = engine.replays(&own);
        let answer = engine.handle(&own, &clock(2), false);
        prepared.answered(&own, &answer, replayed);
        let own_id = answer.unwrap()["id"].as_u64().unwrap();
        assert!(prepared.may(&Request::Confirm {
            guard: guard(&engine, "confirm"),
            id: own_id,
            prepared_digest: String::new(),
            session_id: String::new(),
        }));
    }

    #[test]
    fn lamp_update_harness_may_read_the_lamps_default_engine_too() {
        let caller = |unit: Option<&str>, uid| Caller {
            pid: 7,
            uid,
            unit: unit.map(str::to_owned),
        };
        assert!(update_caller_may(Some(&caller(
            Some("lamp-update-harness.service"),
            0
        ))));
        assert!(!update_caller_may(Some(&caller(
            Some("lamp-update-harness.service"),
            990
        ))));
        assert!(!update_caller_may(Some(&caller(
            Some("lamp-update-harness-1.service"),
            0
        ))));
    }

    /// #5379: only lamp-cloud's unit, run as the part's own user, may use
    /// the app's route; another unit, another user, a caller whose unit
    /// can't be read and one the kernel did not name are refused, and the
    /// journal names only the pid, uid and unit.
    #[test]
    fn only_lamp_clouds_unit_may_use_the_apps_route() {
        let own = 990;
        let may = |unit: Option<&str>, uid| {
            app_caller_may(
                Some(&Caller {
                    pid: 7,
                    uid,
                    unit: unit.map(str::to_owned),
                }),
                own,
            )
        };
        assert!(may(Some("lamp-cloud.service"), 990));
        assert!(!may(Some("lamp-skills.service"), 990));
        assert!(!may(Some("lamp-voice.service"), 990));
        assert!(!may(Some("lamp-cloud.service"), 1000), "another user");
        assert!(!may(Some("lamp-cloud.service"), 0), "not even root");
        assert!(!may(None, 990), "a unit that can't be read");
        assert!(!app_caller_may(None, own), "no caller named");
        assert_eq!(
            refused_caller(Some(&Caller {
                pid: 42,
                uid: 990,
                unit: Some("lamp-skills.service".into()),
            })),
            "pid 42 (uid 990, unit lamp-skills.service)"
        );
        assert_eq!(
            refused_caller(Some(&Caller {
                pid: 42,
                uid: 990,
                unit: None,
            })),
            "pid 42 (uid 990, unit none)"
        );
        assert_eq!(refused_caller(None), "a caller the kernel did not name");
    }

    /// An adapter for [`close_told`] alone: its read before a close says
    /// `read`, and each close it is asked for is kept with its budget.
    struct Closing {
        read: Result<Observation, String>,
        closes: Mutex<Vec<Duration>>,
    }
    impl Adapter for Closing {
        fn launch(&self, _: &Launch) -> LaunchOutcome {
            panic!("launch while closing")
        }
        fn observe(&self, _: &str, _: &str) -> Result<Observation, String> {
            panic!("the ordinary read, bounded by read_timeout, used to close")
        }
        fn observe_to_close(&self, _: &str, _: &str) -> Result<Observation, String> {
            self.read.clone()
        }
        fn close_within(&self, _: &str, _: &str, within: Duration) -> Result<Closed, String> {
            self.closes.lock().unwrap().push(within);
            Ok(Closed::Closed)
        }
    }
    fn closing(read: Result<Observation, String>) -> (Result<Closed, String>, Vec<Duration>) {
        let adapter = Closing {
            read,
            closes: Mutex::new(Vec::new()),
        };
        let job = CloseJob {
            task_id: 7,
            machine_id: "0123456789abcdef0123456789abcdef".into(),
            agent_id: "11111111-1111-4111-8111-111111111111".into(),
            engine: EngineKind::Claude,
            answer: "A poem about coffee.".into(),
            asked: Some("Write a poem".into()),
            tries: 1,
        };
        let result = close_told(&adapter, &job);
        (result, adapter.closes.into_inner().unwrap())
    }
    fn seen(state: &str, answer: &str) -> Observation {
        Observation {
            agent_id: "11111111-1111-4111-8111-111111111111".into(),
            state: state.into(),
            ask: Some("Write a poem".into()),
            answer: answer.into(),
            truncated: false,
            tools: 1,
        }
    }

    /// The close reads with its own longer read, never the ordinary one;
    /// idle on the told turn, it closes within what is left of
    /// [`CLOSE_BUDGET`]. A read that fails or runs out is no idle agent:
    /// nothing is closed, and the code says the read failed. Any state but
    /// idle on the told turn is never closed.
    #[test]
    fn a_close_reads_first_and_closes_only_an_idle_agent_on_the_told_turn() {
        let (result, closes) = closing(Ok(seen("idle", "A poem about coffee.")));
        assert_eq!(result, Ok(Closed::Closed));
        assert_eq!(closes.len(), 1);
        assert!(closes[0] <= CLOSE_BUDGET && closes[0] > CLOSE_BUDGET / 2);

        for code in ["timeout", "busy", "observe_failed"] {
            let (result, closes) = closing(Err(code.into()));
            assert_eq!(result, Err(format!("observe_{code}")));
            assert!(closes.is_empty(), "{code}");
        }
        for (state, answer, said) in [
            ("needs-input", "A poem about coffee.", Closed::Left),
            ("working", "A poem about coffee.", Closed::Left),
            ("idle", "Their own next answer.", Closed::Left),
            ("stopped", "A poem about coffee.", Closed::Gone),
            ("failed", "A poem about coffee.", Closed::Gone),
        ] {
            let (result, closes) = closing(Ok(seen(state, answer)));
            assert_eq!(result, Ok(said), "{state}");
            assert!(closes.is_empty(), "{state}");
        }
    }

    /// Each close is one journal line naming its try; the last failed try
    /// says the harness is left open, given up.
    #[test]
    fn a_close_journal_line_names_its_try_and_the_give_up() {
        let mut job = CloseJob {
            task_id: 7,
            machine_id: "0123456789abcdef0123456789abcdef".into(),
            agent_id: "11111111-1111-4111-8111-111111111111".into(),
            engine: EngineKind::Claude,
            answer: String::new(),
            asked: None,
            tries: 1,
        };
        let failed = Err("observe_timeout".to_string());
        let line = close_line(&job, &failed, false);
        assert!(
            line.contains("try 1 of 3 failed (observe_timeout)"),
            "{line}"
        );
        assert!(line.contains("tried again"), "{line}");
        job.tries = CLOSE_TRIES;
        let line = close_line(&job, &failed, false);
        assert!(
            line.contains("giving up, the harness is left open"),
            "{line}"
        );
        assert_eq!(
            close_line(&job, &Ok(Closed::Closed), false),
            "tasks: closing task 7's harness: try 3: Closed"
        );
        // Background commands (#5689): the line follows whether the engine
        // counted the try, so a counted last one still gives up.
        let background = Err("close_background_commands".to_string());
        let line = close_line(&job, &background, true);
        assert!(line.contains("background commands still run"), "{line}");
        let line = close_line(&job, &background, false);
        assert!(
            line.contains("giving up, the harness is left open"),
            "{line}"
        );
    }

    /// A lane whose waits are held until cancelled; the first one called
    /// answers its cancel 300 ms late, as a slow child's reaping can.
    #[derive(Default)]
    struct SlowLane {
        calls: AtomicU64,
        running: AtomicU64,
    }
    impl WaitLane for SlowLane {
        fn wait(&self, _: &str, _: &[String], cancel: &AtomicBool) -> Result<Vec<Ended>, String> {
            let first = self.calls.fetch_add(1, Ordering::SeqCst) == 0;
            self.running.fetch_add(1, Ordering::SeqCst);
            while !cancel.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(2));
            }
            if first {
                thread::sleep(Duration::from_millis(300));
            }
            self.running.fetch_sub(1, Ordering::SeqCst);
            Err("cancelled".into())
        }
    }
    fn watched(agents: &[&str]) -> Vec<Watched> {
        agents
            .iter()
            .enumerate()
            .map(|(at, agent)| Watched {
                task_id: at as u64 + 1,
                machine_id: "m".into(),
                agent_id: (*agent).into(),
                engine: "claude".into(),
                accepted_ago_ms: Some(0),
                store_id: String::new(),
            })
            .collect()
    }
    fn settle(lane: &SlowLane, started: u64) {
        let until = Instant::now() + Duration::from_secs(2);
        while lane.calls.load(Ordering::SeqCst) < started {
            assert!(Instant::now() < until, "wait {started} never started");
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// ee17: a direct OpenClaw task on the lamp's path is never in a
    /// Harness `wait` (`UNKNOWN_HARNESS` every 30 s, ~2 s each); a Hermes
    /// task, or OpenClaw on another machine, still is.
    #[test]
    fn a_direct_task_is_never_in_a_harness_wait() {
        let direct = crate::direct::tests::lamp_owning("a", "done");
        direct.set_lamp_machine(Box::new(|| Some("m".to_owned())));
        crate::direct::set_test_lamp(Some(direct));
        let mut tasks = watched(&["a", "b", "c"]);
        tasks[0].engine = "openclaw".into();
        tasks[1].engine = "hermes".into();
        tasks[2].engine = "openclaw".into();
        tasks[2].machine_id = "elsewhere".into();
        let lane = Arc::new(SlowLane::default());
        let mut waits = Waits::new(Some(lane.clone()));
        waits.tend(&tasks, &BTreeSet::new(), &BTreeSet::new(), Instant::now());
        crate::direct::set_test_lamp(None);
        let held: Vec<(&str, &[String])> = waits
            .held
            .iter()
            .map(|(machine, held)| (machine.as_str(), held.agents.as_slice()))
            .collect();
        assert_eq!(
            held,
            vec![
                ("elsewhere", &["c".to_owned()][..]),
                ("m", &["b".to_owned()][..])
            ]
        );
    }

    /// #1157 review: {A}, then {A, B}, then {A} again. The first wait,
    /// cancelled, answers after the third began on the same agents; that
    /// late answer must not untrack the third and leave two held.
    #[test]
    fn a_cancelled_waits_late_answer_never_untracks_the_wait_that_replaced_it() {
        let lane = Arc::new(SlowLane::default());
        let mut waits = Waits::new(Some(lane.clone()));
        waits.tend(
            &watched(&["a"]),
            &BTreeSet::new(),
            &BTreeSet::new(),
            Instant::now(),
        );
        settle(&lane, 1);
        waits.tend(
            &watched(&["a", "b"]),
            &BTreeSet::new(),
            &BTreeSet::new(),
            Instant::now(),
        );
        settle(&lane, 2);
        waits.tend(
            &watched(&["a"]),
            &BTreeSet::new(),
            &BTreeSet::new(),
            Instant::now(),
        );
        settle(&lane, 3);
        // Long enough for the first to answer, tending all the while.
        let until = Instant::now() + Duration::from_millis(600);
        while Instant::now() < until {
            waits.tend(
                &watched(&["a"]),
                &BTreeSet::new(),
                &BTreeSet::new(),
                Instant::now(),
            );
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            lane.calls.load(Ordering::SeqCst),
            3,
            "a fourth wait started"
        );
        assert_eq!(lane.running.load(Ordering::SeqCst), 1);
        assert_eq!(waits.held.len(), 1);
        // The owner going away ends the one still held.
        drop(waits);
        let until = Instant::now() + Duration::from_secs(2);
        while lane.running.load(Ordering::SeqCst) > 0 {
            assert!(Instant::now() < until, "a wait outlived its owner");
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// A lane that comes back at once naming "a" whenever it is asked about
    /// it (Harness calls it done while `show` finds it at work), and holds a
    /// wait without it until "b" is let go.
    #[derive(Default)]
    struct StuckLane {
        asked: Mutex<Vec<Vec<String>>>,
        b_ends: AtomicBool,
    }
    impl WaitLane for StuckLane {
        fn wait(
            &self,
            _: &str,
            agents: &[String],
            cancel: &AtomicBool,
        ) -> Result<Vec<Ended>, String> {
            self.asked.lock().unwrap().push(agents.to_vec());
            let end = |agent: &str| {
                Ok(vec![Ended {
                    agent_id: agent.into(),
                    state: "idle".into(),
                    failure: None,
                }])
            };
            if agents.iter().any(|agent| agent == "a") {
                return end("a");
            }
            while !cancel.load(Ordering::Acquire) {
                if self.b_ends.load(Ordering::Acquire) {
                    return end("b");
                }
                thread::sleep(Duration::from_millis(2));
            }
            Err("cancelled".into())
        }
    }

    /// The reviewer on #1157: task 1's agent is stuck (Harness calls it done,
    /// `show` finds it unanswered) and task 2 is on the same machine. Once
    /// task 1 is pushed, its agent is left out until the watch's own read of
    /// it, and task 2's end is still pushed within WAIT_AGAIN and a few ticks.
    #[test]
    fn one_stuck_agent_never_holds_up_the_others_on_its_machine() {
        let lane = Arc::new(StuckLane::default());
        let mut waits = Waits::new(Some(lane.clone()));
        let both = watched(&["a", "b"]);
        let start = Instant::now();
        let tend_until = |waits: &mut Waits,
                          pushed: &BTreeSet<u64>,
                          at: Instant,
                          done: &dyn Fn(&Waits) -> bool| {
            let until = Instant::now() + Duration::from_secs(2);
            while !done(waits) {
                assert!(
                    Instant::now() < until,
                    "asked: {:?}",
                    lane.asked.lock().unwrap()
                );
                waits.tend(&both, pushed, &BTreeSet::new(), at);
                thread::sleep(Duration::from_millis(2));
            }
        };
        // The first wait names "a" at once: task 1 is pushed.
        tend_until(&mut waits, &BTreeSet::new(), start, &|w| {
            w.pushes.contains(&1)
        });
        // Its push is taken, and the read leaves it watched: from now on it
        // is a pushed task, left out until the watch reads it again.
        waits.pushes.remove(&1);
        let pushed = BTreeSet::from([1]);
        let after = start + WAIT_AGAIN;
        tend_until(&mut waits, &pushed, after, &|w| !w.held.is_empty());
        assert_eq!(
            *lane.asked.lock().unwrap(),
            vec![vec!["a".to_owned(), "b".to_owned()], vec!["b".to_owned()]]
        );
        // Task 2's agent ends: pushed at once, not 30 s later.
        lane.b_ends.store(true, Ordering::Release);
        tend_until(&mut waits, &pushed, after, &|w| w.pushes.contains(&2));
        // The watch reads task 1 again (no longer a pushed read): it is
        // waited on once more.
        waits.pushes.remove(&2);
        let watch_read = after + WAIT_AGAIN;
        tend_until(&mut waits, &BTreeSet::new(), watch_read, &|w| {
            w.pushes.contains(&1)
        });
        assert_eq!(
            lane.asked.lock().unwrap().last().unwrap(),
            &vec!["a".to_owned(), "b".to_owned()]
        );
    }

    fn root() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("tsk-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in("/private/tmp")
            .or_else(|_| {
                tempfile::Builder::new()
                    .prefix("tsk-")
                    .permissions(fs::Permissions::from_mode(0o700))
                    .tempdir()
            })
            .unwrap()
    }
    fn targets() -> Value {
        json!({"version":1,"targets":{"coding":{"machine_id":"11111111111111111111111111111111","project":"project","engine":"codex"}}})
    }
    fn write_targets(path: &Path, value: &Value) {
        fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    #[test]
    fn configuration_is_private_bounded_strict_and_has_explicit_targets() {
        let dir = root();
        let path = dir.path().join("targets.json");
        write_targets(&path, &targets());
        let value = read_targets(&path).unwrap();
        assert_eq!(value.len(), 1);
        assert_eq!(value["coding"].project, "project");
        for mode in [0o644, 0o660, 0o1600] {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            assert!(read_targets(&path).is_err());
        }
        write_targets(&path, &targets());
        let link = dir.path().join("linked");
        symlink(&path, &link).unwrap();
        assert!(read_targets(&link).is_err());
        let hard = dir.path().join("hard");
        fs::hard_link(&path, &hard).unwrap();
        assert!(read_targets(&path).is_err());
        fs::remove_file(hard).unwrap();
        assert!(read_targets(Path::new("targets.json")).is_err());
        fs::write(&path, vec![b' '; 16_385]).unwrap();
        assert!(read_targets(&path).is_err());
    }

    /// #1505: targets written for a newer build, a `version` above 1 or a
    /// field this build does not know (at the top or in a target), are
    /// told apart from a file that is not a targets file: the part can run
    /// with hand-overs off and say why. They are never read as targets.
    #[test]
    fn targets_for_a_newer_build_are_told_apart_and_never_read() {
        let dir = root();
        let path = dir.path().join("targets.json");
        let target = targets()["targets"]["coding"].clone();
        let mut later = target.clone();
        later["read_only"] = json!(true);
        for (value, newer) in [
            (json!({"version":2,"targets":{"coding":target}}), 2),
            (json!({"version":7,"targets":{}}), 7),
            (
                json!({"version":1,"targets":{"coding":target},"trusted":true}),
                1,
            ),
            (json!({"version":1,"targets":{"coding":later}}), 1),
            // An engine this build does not know (as `opencode` came).
            (
                json!({"version":1,"targets":{"coding":{"machine_id":"11111111111111111111111111111111","project":"project","engine":"a_later_engine"}}}),
                1,
            ),
        ] {
            write_targets(&path, &value);
            assert_eq!(read_targets_or_newer(&path).unwrap(), Err(newer), "{value}");
            assert!(read_targets(&path).is_err(), "{value}");
        }
        for value in [
            json!({"targets":{"coding":target}}),
            json!({"version":"1","targets":{}}),
            json!({"version":1,"targets":{}}),
            json!({"version":1,"targets":{"bad alias":target}}),
        ] {
            write_targets(&path, &value);
            assert!(read_targets_or_newer(&path).is_err(), "{value}");
        }
        write_targets(&path, &targets());
        assert_eq!(read_targets_or_newer(&path).unwrap().unwrap().len(), 1);
        // Devin is this build's (#1854), not a later engine's.
        write_targets(
            &path,
            &json!({"version":1,"targets":{"devin":{"machine_id":"11111111111111111111111111111111","project":"project","engine":"devin"}}}),
        );
        assert_eq!(
            read_targets(&path).unwrap()["devin"].engine,
            EngineKind::Devin
        );
    }

    #[test]
    fn configuration_never_silently_selects_the_last_duplicate_alias() {
        let dir = root();
        let path = dir.path().join("targets.json");
        let target = targets()["targets"]["coding"].clone();
        fs::write(
            &path,
            format!(r#"{{"version":1,"targets":{{"coding":{target},"coding":{target}}}}}"#),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(read_targets(&path).is_err());
        for value in [
            json!({"version":2,"targets":{}}),
            json!({"version":1,"targets":{}}),
            json!({"version":1,"targets":{"bad alias":target}}),
            json!({"version":1,"targets":{"coding":target},"trusted":true}),
        ] {
            write_targets(&path, &value);
            assert!(read_targets(&path).is_err());
        }
    }

    #[test]
    fn binding_preserves_foreign_files_and_live_sockets() {
        let dir = root();
        let path = dir.path().join("socket");
        fs::write(&path, "preserve").unwrap();
        assert!(bind(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "preserve");
        fs::remove_file(&path).unwrap();
        let listener = UnixListener::bind(&path).unwrap();
        assert!(bind(&path).is_err());
        assert!(path.exists());
        drop(listener);
        let (listener, binding) = bind(&path).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert!(bind(&path).is_err());
        drop(listener);
        drop(binding);
        assert!(!path.exists());
    }

    #[test]
    fn binding_cleanup_does_not_delete_a_replacement() {
        let dir = root();
        let path = dir.path().join("socket");
        let (_listener, binding) = bind(&path).unwrap();
        fs::remove_file(&path).unwrap();
        fs::write(&path, "replacement").unwrap();
        drop(binding);
        assert_eq!(fs::read_to_string(path).unwrap(), "replacement");
    }

    #[test]
    fn disabled_service_does_not_read_clock_adapter_or_storage() {
        struct Never;
        impl Clock for Never {
            fn sample(&self) -> io::Result<ClockSample> {
                panic!("clock read while disabled")
            }
        }
        impl Adapter for Never {
            fn launch(&self, _: &Launch) -> LaunchOutcome {
                panic!("launch while disabled")
            }
            fn observe(&self, _: &str, _: &str) -> Result<Observation, String> {
                panic!("observe while disabled")
            }
        }
        let dir = root();
        let config = Config {
            enabled: false,
            dir: dir.path().join("data"),
            socket: dir.path().join("public"),
            voice_socket: dir.path().join("voice"),
            bus_root: dir.path().join("bus"),
            targets: BTreeMap::new(),
            run_for: None,
            watch: false,
            progress: false,
            push_wait: false,
            push_watch: false,
            close_told: false,
            targets_newer: None,
            set_up_later: None,
            sign_in_by_code: false,
            app_socket: None,
            app_caller: app_caller_is_lamp_cloud,
            report_every: REPORT_EVERY,
            daemon_retry_after: DAEMON_RETRY_AFTER,
        };
        serve_with_adapter::<_, Never>(config, Never, Arc::new(AtomicBool::new(false)), |_| {
            panic!("adapter configured while disabled")
        })
        .unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn line_reader_drains_buffered_bytes_after_peer_close() {
        let (mut sender, mut reader) = UnixStream::pair().unwrap();
        reader.set_nonblocking(true).unwrap();
        let payload = vec![b'x'; 4096];
        sender.write_all(&payload).unwrap();
        sender.write_all(b"\n").unwrap();
        drop(sender);
        assert_eq!(
            read_line(&mut reader, 4096, Instant::now() + Duration::from_secs(1)).unwrap(),
            payload
        );
    }

    #[test]
    fn fragmented_line_and_absolute_silent_deadline_are_bounded() {
        let (mut sender, mut reader) = UnixStream::pair().unwrap();
        reader.set_nonblocking(true).unwrap();
        let writer = thread::spawn(move || {
            sender.write_all(b"a").unwrap();
            thread::sleep(Duration::from_millis(10));
            sender.write_all(b"b\n").unwrap();
        });
        assert_eq!(
            read_line(&mut reader, 2, Instant::now() + Duration::from_secs(1)).unwrap(),
            b"ab"
        );
        writer.join().unwrap();
        let (_sender, mut reader) = UnixStream::pair().unwrap();
        reader.set_nonblocking(true).unwrap();
        let start = Instant::now();
        assert_eq!(
            read_line(&mut reader, 2, start + Duration::from_millis(30))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn newline_and_byte_bounds_precede_parsing() {
        for (bytes, bound) in [(b"abc\n".as_slice(), 2), (b"a\nb\n", 20), (b"abc", 2)] {
            let (mut sender, mut reader) = UnixStream::pair().unwrap();
            reader.set_nonblocking(true).unwrap();
            sender.write_all(bytes).unwrap();
            drop(sender);
            assert!(
                read_line(&mut reader, bound, Instant::now() + Duration::from_secs(1)).is_err()
            );
        }
    }

    #[test]
    fn output_to_a_nonreading_client_has_one_deadline() {
        let (mut sender, _reader) = UnixStream::pair().unwrap();
        sender.set_nonblocking(true).unwrap();
        let start = Instant::now();
        assert_eq!(
            write_bytes(
                &mut sender,
                &vec![b'x'; 2 * 1024 * 1024],
                start + Duration::from_millis(30)
            )
            .unwrap_err()
            .kind(),
            io::ErrorKind::TimedOut
        );
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn request_rejects_oversized_input_before_connecting() {
        let value = json!({"text":"x".repeat(MAX_LINE_BYTES)});
        assert_eq!(
            request(
                Path::new("/no-tasks-socket"),
                &value,
                Duration::from_secs(1)
            )
            .unwrap_err()
            .kind(),
            io::ErrorKind::InvalidInput
        );
    }

    fn machine(id: char, label: &str, current: bool) -> AccountMachine {
        AccountMachine {
            machine_id: id.to_string().repeat(32),
            label: label.into(),
            current,
            status: None,
        }
    }

    /// #7019: signed in with the lamp side on, a look marking no machine
    /// `current` is said once a sign-in; not with one `current`, nor
    /// signed out, nor with the lamp side off.
    #[test]
    fn the_lamp_not_among_harnesss_machines_is_said_once_while_signed_in() {
        let none = [machine('b', "office", false)];
        let here = [machine('a', "lamp", true), machine('b', "office", false)];
        let mut said = false;
        assert_eq!(
            lamp_not_among_machines(true, true, &none, &mut said),
            Some("tasks: Harness is signed in, but this lamp is not among its machines yet")
        );
        assert_eq!(lamp_not_among_machines(true, true, &none, &mut said), None);
        let mut said = false;
        assert_eq!(lamp_not_among_machines(true, true, &here, &mut said), None);
        assert_eq!(lamp_not_among_machines(true, false, &none, &mut said), None);
        assert_eq!(lamp_not_among_machines(false, true, &none, &mut said), None);
        assert!(!said);
    }

    /// #1676: the lamp itself is left out; the first is `office`, the
    /// voice's own default; the rest by their names made into aliases,
    /// each once; at most 8.
    #[test]
    fn targets_from_machines_name_the_first_office_and_the_rest_by_name() {
        let listed = [
            machine('a', "lamp", true),
            machine('b', "Office iMac", false),
            machine('c', "MacBook Air", false),
            machine('d', "macbook   air!!", false),
            machine('e', "", false),
            machine('f', "Café PC — 2", false),
        ];
        let targets = targets_from_machines(&listed, EngineKind::Claude);
        let aliases: Vec<_> = targets.keys().cloned().collect();
        assert_eq!(
            aliases,
            [
                "caf-pc-2",
                "computer",
                "macbook-air",
                "macbook-air-2",
                "office"
            ]
        );
        assert_eq!(targets["office"].machine_id, "b".repeat(32));
        assert_eq!(targets["macbook-air-2"].machine_id, "d".repeat(32));
        assert!(
            targets
                .values()
                .all(|target| target.engine == EngineKind::Claude
                    && target.project == MACHINES_PROJECT
                    && target.validate().is_ok())
        );
        let many: Vec<_> = "bcdefghij0"
            .chars()
            .map(|id| machine(id, "pc", false))
            .collect();
        let eight = targets_from_machines(&many, EngineKind::Codex);
        assert_eq!(eight.len(), 8);
        assert!(!eight.values().any(|t| t.machine_id == "0".repeat(32)));
        assert!(
            targets_from_machines(&[machine('a', "lamp", true)], EngineKind::Claude).is_empty()
        );
        let long = alias_of(&"x".repeat(80));
        assert_eq!(long.len(), 32);
    }

    /// #5978: the lamp's own machine is a target only where `chosen` gives
    /// it an engine: `lamp`, in its own folder, with no name; a computer
    /// named so is `lamp-2`, and at most 7 computers keep the file's 8.
    /// Given a cloud engine, or none, it is left out as before. Any engine
    /// Harness runs there may be its engine (#6492).
    #[test]
    fn the_lamp_is_kept_only_with_hermes_chosen_for_it() {
        let listed = [
            machine('a', "lamp", true),
            machine('b', "Office iMac", false),
            machine('c', "Lamp", false),
        ];
        let lamp = "a".repeat(32);
        for chosen in [
            BTreeMap::from([(lamp.clone(), EngineKind::DevinCloud)]),
            BTreeMap::new(),
        ] {
            let (targets, _) = from_machines(&listed, EngineKind::Claude, &chosen);
            assert!(
                !targets.values().any(|t| t.machine_id == lamp),
                "{chosen:?}"
            );
            assert!(
                targets.contains_key("lamp"),
                "a computer named Lamp, as before"
            );
        }
        // #6492: another engine Harness reports on the lamp is its engine.
        let chosen = BTreeMap::from([(lamp.clone(), EngineKind::Claude)]);
        let (targets, _) = from_machines(&listed, EngineKind::Claude, &chosen);
        assert_eq!(targets["lamp"].engine, EngineKind::Claude);
        assert_eq!(targets["lamp"].project, LAMP_PROJECT);
        assert_eq!(targets["lamp"].machine_id, lamp);
        let chosen = BTreeMap::from([(lamp.clone(), EngineKind::Hermes)]);
        let (targets, names) = from_machines(&listed, EngineKind::Claude, &chosen);
        assert_eq!(
            targets.keys().collect::<Vec<_>>(),
            ["lamp", "lamp-2", "office"]
        );
        assert_eq!(
            targets["lamp"],
            Target {
                machine_id: lamp.clone(),
                project: LAMP_PROJECT.into(),
                engine: EngineKind::Hermes,
            }
        );
        assert!(targets["lamp"].validate().is_ok());
        assert_eq!(targets["lamp-2"].machine_id, "c".repeat(32));
        assert_eq!(names.get("lamp"), None);
        let mut many = vec![machine('a', "lamp", true)];
        many.extend("bcdefghij".chars().map(|id| machine(id, "pc", false)));
        let (eight, _) = from_machines(&many, EngineKind::Claude, &chosen);
        assert_eq!(eight.len(), 8);
        assert!(eight.contains_key("lamp"));
        // Only the lamp: its target is written, not removed.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("targets.json");
        let only = [machine('a', "lamp", true)];
        assert!(
            write_targets_from_machines(&path, &only, EngineKind::Claude, &chosen)
                .unwrap()
                .changed
        );
        assert_eq!(
            read_targets(&path).unwrap().keys().collect::<Vec<_>>(),
            ["lamp"]
        );
    }

    /// OpenClaw searches through lamp-cloud only with both the search
    /// token and the SearXNG plugin's folder there.
    #[test]
    fn openclaw_search_needs_the_token_and_the_plugin() {
        let dir = tempfile::tempdir().unwrap();
        let token = dir.path().join("search-token");
        let plugin = dir.path().join("searxng-plugin");
        let no_token = Some(", web search off: no search token");
        assert_eq!(openclaw_search_off(&token, &plugin), no_token);
        fs::create_dir_all(&plugin).unwrap();
        assert_eq!(openclaw_search_off(&token, &plugin), no_token);
        fs::write(&token, "").unwrap();
        assert_eq!(openclaw_search_off(&token, &plugin), no_token);
        fs::write(&token, "srch").unwrap();
        assert_eq!(openclaw_search_off(&token, &plugin), None);
        fs::remove_dir(&plugin).unwrap();
        fs::write(&plugin, "").unwrap();
        assert_eq!(
            openclaw_search_off(&token, &plugin),
            Some(", web search off: no SearXNG plugin")
        );
    }

    /// The settings are written at once without a search token, not after
    /// the wait; a token made a moment after the start (no unit order
    /// between lamp-cloud and lamp-tasks) gets them written once more, so
    /// Hermes searches through the lamp first without lamp-tasks started
    /// again; with one there at the start, one write.
    #[test]
    fn the_settings_are_written_at_once_and_again_when_the_token_comes() {
        let dir = tempfile::tempdir().unwrap();
        let search = dir.path().join("search-token");
        let started = Instant::now();
        let mut first = None;
        let writes = write_settings(
            &search,
            None,
            Duration::from_millis(400),
            Duration::from_millis(20),
            Duration::from_millis(20),
            || {
                first.get_or_insert(started.elapsed());
            },
        );
        assert_eq!(writes, 1);
        assert!(first.unwrap() < Duration::from_millis(100), "{first:?}");
        let later = search.clone();
        let cloud = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            fs::write(later, "fedcba9876543210".repeat(4)).unwrap();
        });
        let mut seen = Vec::new();
        let writes = write_settings(
            &search,
            None,
            Duration::from_secs(10),
            Duration::from_millis(20),
            Duration::from_millis(20),
            || {
                seen.push(search_token_there(&search));
            },
        );
        cloud.join().unwrap();
        assert_eq!((writes, seen), (2, vec![false, true]));
        assert_eq!(
            write_settings(
                &search,
                None,
                Duration::from_secs(10),
                Duration::from_millis(20),
                Duration::from_millis(20),
                || {}
            ),
            1
        );
    }

    /// #9083: a factory reset, then setup: lamp-tasks starts with Hermes'
    /// settings cut to the install's keys and neither of lamp-cloud's tokens,
    /// and lamp-cloud's forwarder comes up past the search token's wait. The
    /// settings are still written as its token comes, provider and web search
    /// in, with no restart; a token there all along writes nothing more.
    #[test]
    fn hermes_gets_its_provider_from_a_forwarder_token_made_after_the_wait() {
        let dir = tempfile::tempdir().unwrap();
        let hermes = dir.path().join(".hermes");
        let token = dir.path().join("hermes-token");
        let search = dir.path().join("search-token");
        fs::create_dir_all(&hermes).unwrap();
        fs::write(
            hermes.join("config.yaml"),
            "hooks:\n  on_session_start: harness\n",
        )
        .unwrap();
        let (home, owed, look) = (hermes.clone(), token.clone(), search.clone());
        let tasks = std::thread::spawn(move || {
            let mut said = Vec::new();
            let writes = write_settings(
                &look,
                Some(&owed),
                Duration::from_millis(300),
                Duration::from_millis(10),
                Duration::from_millis(20),
                || said.push(set_up_hermes(&home, &owed, &look)),
            );
            (writes, said)
        });
        // lamp-cloud past the wait: its forwarder token, then its search
        // token a little later (inside the wait that follows).
        std::thread::sleep(Duration::from_millis(500));
        fs::write(&token, "0123456789abcdef".repeat(4)).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        fs::write(&search, "fedcba9876543210".repeat(4)).unwrap();
        let (writes, said) = tasks.join().unwrap();
        assert_eq!(writes, 3, "{said:?}");
        assert_eq!(
            said[0],
            "tasks: Hermes' settings not written: no forwarder token yet"
        );
        assert!(said[1].contains("config written"), "{said:?}");
        assert!(
            said[2].ends_with("web search through the lamp first"),
            "{said:?}"
        );
        let config = fs::read_to_string(hermes.join("config.yaml")).unwrap();
        assert!(config.contains("provider: \"custom:lamp\""), "{config}");
        assert!(
            config.contains("hooks:\n  on_session_start: harness"),
            "{config}"
        );
        assert!(hermes.join(".env").exists());
        let none = || {};
        assert_eq!(
            write_settings(
                &search,
                Some(&token),
                Duration::from_secs(10),
                Duration::from_millis(10),
                Duration::from_millis(20),
                none
            ),
            1
        );
    }

    /// Seventh's P2 on #9089: the forwarder token comes inside the search
    /// token's wait and the search token never does. The wait ends with no
    /// write, and the late look still writes the provider in, with no restart.
    #[test]
    fn hermes_gets_its_provider_from_a_forwarder_token_made_inside_the_wait() {
        let dir = tempfile::tempdir().unwrap();
        let hermes = dir.path().join(".hermes");
        let token = dir.path().join("hermes-token");
        let search = dir.path().join("search-token");
        fs::create_dir_all(&hermes).unwrap();
        let (home, owed, look) = (hermes.clone(), token.clone(), search.clone());
        let tasks = std::thread::spawn(move || {
            let mut said = Vec::new();
            let writes = write_settings(
                &look,
                Some(&owed),
                Duration::from_millis(300),
                Duration::from_millis(10),
                Duration::from_millis(20),
                || said.push(set_up_hermes(&home, &owed, &look)),
            );
            (writes, said)
        });
        std::thread::sleep(Duration::from_millis(150));
        fs::write(&token, "0123456789abcdef".repeat(4)).unwrap();
        let (writes, said) = tasks.join().unwrap();
        assert_eq!(writes, 2, "{said:?}");
        assert_eq!(
            said[0],
            "tasks: Hermes' settings not written: no forwarder token yet"
        );
        assert!(said[1].contains("config written"), "{said:?}");
        let config = fs::read_to_string(hermes.join("config.yaml")).unwrap();
        assert!(config.contains("provider: \"custom:lamp\""), "{config}");
    }

    /// lamp-cloud's search token made a moment after lamp-tasks' start: the
    /// wait sees it, so Hermes searches through the lamp first; with none,
    /// the wait ends at its bound.
    #[test]
    fn the_settings_wait_for_a_search_token_made_after_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let hermes = dir.path().join(".hermes");
        let token = dir.path().join("hermes-token");
        let search = dir.path().join("search-token");
        fs::write(&token, "0123456789abcdef".repeat(4)).unwrap();
        let later = search.clone();
        let cloud = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            fs::write(later, "fedcba9876543210".repeat(4)).unwrap();
        });
        assert!(wait_for_search_token(
            &search,
            Duration::from_secs(10),
            Duration::from_millis(20)
        ));
        cloud.join().unwrap();
        assert!(
            set_up_hermes(&hermes, &token, &search).ends_with("web search through the lamp first")
        );
        let none = dir.path().join("none");
        let started = Instant::now();
        assert!(!wait_for_search_token(
            &none,
            Duration::from_millis(200),
            Duration::from_millis(20)
        ));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// #5978: Hermes' settings at the part's start: skipped with one line
    /// while lamp-cloud has no token, written for the forwarder once it has,
    /// Harness's hooks kept, and the token never in the line.
    #[test]
    fn hermes_settings_are_written_at_start_only_with_a_token() {
        let dir = tempfile::tempdir().unwrap();
        let hermes = dir.path().join(".hermes");
        let token = dir.path().join("hermes-token");
        let search = dir.path().join("search-token");
        let said = set_up_hermes(&hermes, &token, &search);
        assert_eq!(
            said,
            "tasks: Hermes' settings not written: no forwarder token yet"
        );
        assert!(!hermes.exists());
        let secret = "0123456789abcdef".repeat(4);
        fs::write(&token, format!("{secret}\n")).unwrap();
        fs::create_dir_all(&hermes).unwrap();
        fs::write(
            hermes.join("config.yaml"),
            "hooks:\n  on_session_start: harness\n",
        )
        .unwrap();
        let said = set_up_hermes(&hermes, &token, &search);
        assert_eq!(
            said,
            "tasks: Hermes' settings for the lamp's DeepSeek: config written, env written, web search keyless only (no search token)"
        );
        assert!(!said.contains(&secret));
        let config = fs::read_to_string(hermes.join("config.yaml")).unwrap();
        assert!(
            config.contains("hooks:\n  on_session_start: harness"),
            "{config}"
        );
        assert!(config.contains("127.0.0.1:7741/v1/deepseek"), "{config}");
        assert!(
            config.contains("skills:\n  external_dirs:\n  - \"/var/lib/lampOS/skills\"\n"),
            "{config}"
        );
        assert!(
            fs::read_to_string(hermes.join(".env"))
                .unwrap()
                .contains(&secret)
        );
        assert!(
            set_up_hermes(&hermes, &token, &search).contains("config unchanged, env unchanged")
        );
        // lamp-cloud's search token later: search through the lamp first,
        // on the same start's write, and never the token in the line.
        let found = "fedcba9876543210".repeat(4);
        fs::write(&search, format!("{found}\n")).unwrap();
        let said = set_up_hermes(&hermes, &token, &search);
        assert_eq!(
            said,
            "tasks: Hermes' settings for the lamp's DeepSeek: config written, env written, web search through the lamp first"
        );
        assert!(!said.contains(&found));
        let env = fs::read_to_string(hermes.join(".env")).unwrap();
        assert!(
            env.contains(&format!(
                "SEARXNG_URL=http://127.0.0.1:7741/v1/search/{found}\n"
            )),
            "{env}"
        );
        let config = fs::read_to_string(hermes.join("config.yaml")).unwrap();
        assert!(
            config.contains("  search_backend: \"searxng\"\n"),
            "{config}"
        );
    }

    #[test]
    fn the_lamp_folder_gets_the_guidance_once_and_again_when_changed() {
        let home = tempfile::tempdir().unwrap();
        make_lamp_folder(home.path(), EngineKind::Hermes);
        let folder = home.path().join("harnesses/lamp-tasks/lamp");
        let guidance = folder.join(crate::hermes_config::GUIDANCE_FILE);
        let written = fs::read_to_string(&guidance).unwrap();
        assert_eq!(written, crate::hermes_config::guidance());
        assert_eq!(
            fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
            0o700
        );
        fs::write(&guidance, "changed by hand\n").unwrap();
        make_lamp_folder(home.path(), EngineKind::Hermes);
        assert_eq!(fs::read_to_string(&guidance).unwrap(), written);
        assert!(!crate::hermes_config::write_guidance(&folder).unwrap());
        // #6226: the lamp's engine OpenClaw, its own guidance in its place.
        let none = home.path().join("none");
        make_lamp_folder_with(home.path(), EngineKind::Openclaw, &none, &none);
        assert_eq!(
            fs::read_to_string(&guidance).unwrap(),
            crate::openclaw_config::guidance(false)
        );
    }

    /// OpenClaw's guidance says to search with `web_search` only while its
    /// search is on: lamp-cloud's search token there and not empty, and the
    /// SearXNG plugin's folder there; with either missing, no web tool.
    #[test]
    fn openclaws_guidance_names_web_search_only_with_the_token_and_the_plugin() {
        let home = tempfile::tempdir().unwrap();
        let token = home.path().join("search-token");
        let plugin = home.path().join("searxng-plugin");
        let guidance = home
            .path()
            .join("harnesses/lamp-tasks/lamp")
            .join(crate::hermes_config::GUIDANCE_FILE);
        let written = |token: &Path, plugin: &Path| {
            make_lamp_folder_with(home.path(), EngineKind::Openclaw, token, plugin);
            fs::read_to_string(&guidance).unwrap()
        };
        let off = crate::openclaw_config::guidance(false);
        assert!(!off.contains("web_search"));
        assert_eq!(written(&token, &plugin), off, "neither");
        fs::write(&token, "").unwrap();
        fs::create_dir(&plugin).unwrap();
        assert_eq!(written(&token, &plugin), off, "an empty token");
        fs::write(&token, "abc\n").unwrap();
        assert_eq!(written(&token, &home.path().join("gone")), off, "no plugin");
        let on = written(&token, &plugin);
        assert_eq!(on, crate::openclaw_config::guidance(true));
        assert!(on.contains("For anything current (news, prices, weather, scores"));
        // The token gone again, the guidance goes back without it.
        fs::remove_file(&token).unwrap();
        assert_eq!(written(&token, &plugin), off);
    }

    /// #6498 (#6226's order turned back): the lamp's engines in order:
    /// Hermes first unless `LAMP_LAMP_ENGINE=openclaw`, each only with its
    /// switch on.
    #[test]
    fn the_lamps_engines_are_hermes_first_unless_openclaw_is_chosen() {
        use EngineKind::{Hermes, Openclaw};
        let on = Some("on");
        for (hermes, openclaw, chosen, want) in [
            (on, on, None, vec![Hermes, Openclaw]),
            (on, on, Some("hermes"), vec![Hermes, Openclaw]),
            (on, on, Some("other"), vec![Hermes, Openclaw]),
            (on, on, Some("openclaw"), vec![Openclaw, Hermes]),
            (None, on, None, vec![Openclaw]),
            (on, None, Some("openclaw"), vec![Hermes]),
            (Some("off"), Some("ON"), None, vec![]),
        ] {
            assert_eq!(
                lamp_engines(hermes, openclaw, chosen),
                want,
                "{hermes:?} {openclaw:?} {chosen:?}"
            );
        }
        let home = || Some(PathBuf::from("/var/lib/lampos-tasks"));
        assert!(lamp_side(None, None, None, home()).is_none());
        assert!(lamp_side(None, on, None, None).is_none());
        assert_eq!(lamp_side(None, on, None, home()).unwrap().order, [Openclaw]);
        assert_eq!(LampSide::new(PathBuf::new()).order, [Hermes, Openclaw]);
    }

    /// #6226: a Harness too old for OpenClaw (before 0.6.11) leaves it
    /// out of the lamp's engines; otherwise the order is as chosen.
    #[test]
    fn an_old_harness_leaves_openclaw_out() {
        use EngineKind::{Hermes, Openclaw};
        let side = LampSide::new(PathBuf::new());
        assert_eq!(lamp_order(&side), [Hermes, Openclaw]);
        side.gateway.refused.store(true, Ordering::Release);
        assert_eq!(lamp_order(&side), [Hermes]);
        let only = LampSide::with_order(PathBuf::new(), vec![Openclaw]);
        only.gateway.refused.store(true, Ordering::Release);
        assert!(lamp_order(&only).is_empty());
    }

    /// #7133 (lamp-c0a4, after a reboot): Harness not answering its
    /// version at lamp-tasks' start never takes OpenClaw away; a version
    /// read later that runs it keeps it, read again with the waits given.
    #[test]
    fn a_version_not_read_at_the_start_keeps_openclaw_and_is_read_again() {
        use EngineKind::{Hermes, Openclaw};
        let side = LampSide::new(PathBuf::new());
        let first = settle_openclaw_harness(&side.gateway, OpenclawHarness::Unread);
        assert_eq!(first, OpenclawHarness::Unread);
        assert_eq!(lamp_order(&side), [Hermes, Openclaw], "not latched");
        let mut reads = vec![
            OpenclawHarness::Runs,
            OpenclawHarness::Unread,
            OpenclawHarness::Unread,
        ];
        let mut waited = Vec::new();
        let last = read_openclaw_harness_again(
            &side.gateway,
            || reads.pop().unwrap(),
            |pause| waited.push(pause),
            &OPENCLAW_VERSION_AGAIN,
        );
        assert_eq!(last, OpenclawHarness::Runs);
        assert_eq!(
            waited,
            OPENCLAW_VERSION_AGAIN[..3],
            "read again until read, then no more"
        );
        assert_eq!(lamp_order(&side), [Hermes, Openclaw]);
    }

    /// #6226 kept: a version READ and older than 0.6.11 takes OpenClaw
    /// out, at the start or when read again later.
    #[test]
    fn a_version_read_older_than_0_6_11_leaves_openclaw_out() {
        use EngineKind::Hermes;
        let side = LampSide::new(PathBuf::new());
        settle_openclaw_harness(&side.gateway, OpenclawHarness::TooOld((0, 6, 10)));
        assert_eq!(lamp_order(&side), [Hermes]);
        let later = LampSide::new(PathBuf::new());
        settle_openclaw_harness(&later.gateway, OpenclawHarness::Unread);
        let mut reads = vec![OpenclawHarness::TooOld((0, 6, 2)), OpenclawHarness::Unread];
        read_openclaw_harness_again(
            &later.gateway,
            || reads.pop().unwrap(),
            |_| {},
            &OPENCLAW_VERSION_AGAIN,
        );
        assert_eq!(lamp_order(&later), [Hermes]);
    }

    /// #7133: a read error, every time, is never latched: after all the
    /// waits OpenClaw is still the lamp's, and nothing is read past them.
    #[test]
    fn a_version_never_read_is_never_latched() {
        use EngineKind::{Hermes, Openclaw};
        let side = LampSide::new(PathBuf::new());
        settle_openclaw_harness(&side.gateway, OpenclawHarness::Unread);
        let mut tries = 0;
        let last = read_openclaw_harness_again(
            &side.gateway,
            || {
                tries += 1;
                OpenclawHarness::Unread
            },
            |_| {},
            &OPENCLAW_VERSION_AGAIN,
        );
        assert_eq!(last, OpenclawHarness::Unread);
        assert_eq!(tries, OPENCLAW_VERSION_AGAIN.len());
        assert!(!side.gateway.refused.load(Ordering::Acquire));
        assert_eq!(lamp_order(&side), [Hermes, Openclaw]);
    }

    /// #6492: the app's choice of the lamp's default engine is refused
    /// for an engine unknown or not on here, kept in its file, puts the
    /// engine first in the lamp's order at once, and is read again at
    /// start.
    #[test]
    fn the_apps_engine_default_is_kept_used_at_once_and_read_again() {
        use EngineKind::{Hermes, Openclaw};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(ENGINE_DEFAULT_FILE);
        // The order is given, not the build's default (#6502 makes it Hermes first).
        let side = LampSide::with_order(PathBuf::new(), vec![Openclaw, Hermes]);
        let state = Request::AppEngineDefaultState {};
        assert_eq!(
            app_engine_default_operation(&state, Some(&side), &file).unwrap(),
            serde_json::json!({"default":"openclaw","chosen_in_app":false,"gateway":"ready"})
        );
        let blank = Request::AppEngineDefault { engine: " ".into() };
        assert_eq!(
            app_engine_default_operation(&blank, Some(&side), &file)
                .unwrap_err()
                .code,
            crate::engine::ENGINE_UNKNOWN
        );
        // A name not among the lamp's engines (#6492): one Harness doesn't
        // report here, or one it starts with no task.
        for named in ["codex", "cursor"] {
            let request = Request::AppEngineDefault {
                engine: named.into(),
            };
            assert_eq!(
                app_engine_default_operation(&request, Some(&side), &file)
                    .unwrap_err()
                    .code,
                ENGINE_NOT_INSTALLED,
                "{named}"
            );
        }
        let hermes = Request::AppEngineDefault {
            engine: "hermes".into(),
        };
        let only = LampSide::with_order(PathBuf::new(), vec![Openclaw]);
        assert_eq!(
            app_engine_default_operation(&hermes, Some(&only), &file)
                .unwrap_err()
                .code,
            ENGINE_NOT_INSTALLED
        );
        assert_eq!(
            app_engine_default_operation(&hermes, None, &file)
                .unwrap_err()
                .code,
            ENGINE_NOT_INSTALLED
        );
        assert!(!file.exists(), "a refusal keeps nothing");
        // Chosen: kept, and first at once.
        assert_eq!(
            app_engine_default_operation(&hermes, Some(&side), &file).unwrap(),
            serde_json::json!({"default":"hermes","chosen_in_app":true,"gateway":"ready"})
        );
        assert_eq!(lamp_order(&side), [Hermes, Openclaw]);
        let kept: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(kept, serde_json::json!({"version":1,"engine":"hermes"}));
        assert_eq!(
            app_engine_default_operation(&state, Some(&side), &file).unwrap(),
            serde_json::json!({"default":"hermes","chosen_in_app":true,"gateway":"ready"})
        );
        // Read again, as at start; a file not valid is no choice.
        assert_eq!(read_engine_default(&file), Some(Hermes));
        fs::write(&file, br#"{"version":1,"engine":"codex"}"#).unwrap();
        assert_eq!(read_engine_default(&file), Some(EngineKind::Codex));
        fs::write(&file, br#"{"version":1,"engine":"cursor"}"#).unwrap();
        assert_eq!(read_engine_default(&file), None);
        fs::write(&file, b"not json").unwrap();
        assert_eq!(read_engine_default(&file), None);
        assert_eq!(read_engine_default(&dir.path().join("none.json")), None);
        // The app's choice switched off since: the lamp's own order.
        *only.app.lock().unwrap() = Some(Hermes);
        assert_eq!(lamp_order(&only), [Openclaw]);
        assert_eq!(
            app_engine_default_operation(&state, Some(&only), &file).unwrap(),
            serde_json::json!({"default":"openclaw","chosen_in_app":false,"gateway":"ready"})
        );
        let none = LampSide::with_order(PathBuf::new(), Vec::new());
        assert_eq!(
            app_engine_default_operation(&state, Some(&none), &file).unwrap(),
            serde_json::json!({"default":null,"chosen_in_app":false,"gateway":"ready"})
        );
    }

    /// #6492: the lamp's engines are the ones Harness reports installed on
    /// its own machine that take a task, in Harness's order after the
    /// default; an engine Harness starts with no task, or in a maker's
    /// cloud, is never offered; a switch off takes its engine out.
    #[test]
    fn the_lamps_engines_are_harness_s_the_default_first_then_harness_s_order() {
        use EngineKind::{Claude, Codex, Hermes, Openclaw};
        let names = |list: &[&str]| list.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        // Harness reports, in its order: the ones with no first prompt
        // (cursor, a made-up pi) and Devin Cloud are not offered.
        let reported = lamp_reported(&names(&[
            "codex",
            "cursor",
            "hermes",
            "pi",
            "devin-cloud",
            "claude",
            "openclaw",
        ]));
        assert_eq!(reported, [Codex, Hermes, Claude, Openclaw]);
        // The build's default (the switches' order) first, then Harness's.
        let side = LampSide::with_order(PathBuf::new(), vec![Openclaw, Hermes]);
        assert_eq!(lamp_order(&side), [Openclaw, Hermes], "before a look");
        // #7019: the build's default before a look, never the targets
        // file's.
        assert_eq!(lamp_default(&side), Some(Openclaw), "before a look");
        *side.reported.lock().unwrap() = Some(reported.clone());
        assert_eq!(lamp_order(&side), [Openclaw, Codex, Hermes, Claude]);
        assert_eq!(lamp_default(&side), Some(Openclaw));
        // LAMP_LAMP_ENGINE names any of them.
        let chosen = LampSide {
            chosen: Some(Claude),
            ..side.clone()
        };
        assert_eq!(lamp_order(&chosen), [Claude, Codex, Hermes, Openclaw]);
        // The app's choice wins over it, and may be a third engine.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(ENGINE_DEFAULT_FILE);
        let claude = Request::AppEngineDefault {
            engine: "claude".into(),
        };
        assert_eq!(
            app_engine_default_operation(&claude, Some(&side), &file).unwrap(),
            serde_json::json!({"default":"claude","chosen_in_app":true,"gateway":"ready"})
        );
        assert_eq!(lamp_order(&side), [Claude, Codex, Hermes, Openclaw]);
        assert_eq!(read_engine_default(&file), Some(Claude));
        // Not reported on the lamp: refused, nothing changed.
        let pi = Request::AppEngineDefault {
            engine: "pi".into(),
        };
        assert_eq!(
            app_engine_default_operation(&pi, Some(&side), &file)
                .unwrap_err()
                .code,
            ENGINE_NOT_INSTALLED
        );
        assert_eq!(read_engine_default(&file), Some(Claude));
        // Claude gone from Harness's report: the build's default again.
        *side.reported.lock().unwrap() = Some(vec![Hermes, Openclaw]);
        assert_eq!(lamp_order(&side), [Openclaw, Hermes]);
        // A switch off takes its engine out; the others stay.
        let hermes_only = LampSide::with_order(PathBuf::new(), vec![Hermes]);
        *hermes_only.reported.lock().unwrap() = Some(reported);
        assert_eq!(lamp_order(&hermes_only), [Hermes, Codex, Claude]);
        // Harness reports none of them: no engines.
        *hermes_only.reported.lock().unwrap() = Some(Vec::new());
        assert!(lamp_order(&hermes_only).is_empty());
        assert_eq!(lamp_default(&hermes_only), None);
    }

    /// #6506: on a lamp, an engine Harness reports is offered only while
    /// its program in the bin is a wrapper lamp-update wrote. A `claude`
    /// put there by hand is not in the order, and the app can't make it
    /// the default; marked as lamp-update's, it is offered.
    #[test]
    fn only_an_engine_lamp_update_wrapped_is_offered_on_the_lamp() {
        use EngineKind::{Claude, Hermes};
        use std::os::unix::fs::PermissionsExt;
        let bin = tempfile::tempdir().unwrap();
        let place = |name: &str, text: &str| {
            let path = bin.path().join(name);
            fs::write(&path, text).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        place(
            "hermes",
            "#!/bin/sh\n# lampOS: Hermes on the lamp (#5978). Written by lamp-update.\nexec true\n",
        );
        place("claude", "#!/bin/sh\nexec /opt/claude/bin/claude \"$@\"\n");
        let side = LampSide {
            bin: bin.path().to_path_buf(),
            wrapped: true,
            ..LampSide::with_order(PathBuf::new(), vec![Hermes])
        };
        *side.reported.lock().unwrap() = Some(vec![Claude, Hermes]);
        assert_eq!(lamp_order(&side), [Hermes], "a plain claude: not offered");
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(ENGINE_DEFAULT_FILE);
        let claude = Request::AppEngineDefault {
            engine: "claude".into(),
        };
        assert_eq!(
            app_engine_default_operation(&claude, Some(&side), &file)
                .unwrap_err()
                .code,
            ENGINE_NOT_INSTALLED
        );
        assert_eq!(read_engine_default(&file), None);
        // Signed out, the same check (#6407): not installed here.
        assert!(!installed_here(&side, Claude));
        assert!(installed_here(&side, Hermes));
        // lamp-update's wrapper for it: offered.
        place(
            "claude",
            &format!("#!/bin/sh\n# lampOS: Claude on the lamp. {LAMP_WRAPPER_MARK}\nexec true\n"),
        );
        assert_eq!(lamp_order(&side), [Hermes, Claude]);
        assert!(app_engine_default_operation(&claude, Some(&side), &file).is_ok());
        assert_eq!(lamp_order(&side), [Claude, Hermes]);
        // Replaced by a plain program between looks (Heron): read again at
        // each use, it is dropped at once, the app's choice with it.
        place("claude", "#!/bin/sh\nexec /opt/claude/bin/claude \"$@\"\n");
        assert_eq!(lamp_order(&side), [Hermes]);
        assert_eq!(lamp_default(&side), Some(Hermes));
        // Not executable: not offered either.
        fs::set_permissions(bin.path().join("claude"), fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!installed_here(&side, Claude));
    }

    /// #9646, #9647 (Finn lamp-b028, 7 Dec 20:13): Codex installed by the
    /// app's tap was refused as the default 41 s later, Harness's look not
    /// yet reporting it. A direct engine with its switch on is offered
    /// while lamp-update's namespaced wrapper is here, after Harness's
    /// engines; with no wrapper, a plain one (even #9671's first, plain tap
    /// wrapper, P2-2 on #9947), or its switch off, it is still refused;
    /// before any look, the order is the build's as before.
    #[test]
    fn a_direct_engine_whose_wrapper_is_here_is_offered_before_harness_reports_it() {
        use crate::direct::tests::{FENCED_SCRIPT, PLAIN_TAP_CODEX, fenced_wrapper, put_fenced};
        use EngineKind::{Claude, Codex, Openclaw};
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        crate::direct::set_test_root(Some(root.path().to_path_buf()));
        let bin = root.path().join("usr/local/bin");
        fs::create_dir_all(&bin).unwrap();
        let runs = |name: &str| {
            fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        };
        let place = |name: &str| {
            fs::write(
                bin.join(name),
                format!(
                    "#!/bin/sh\n# lampOS: {name} on the lamp. {LAMP_WRAPPER_MARK}\nexec true\n"
                ),
            )
            .unwrap();
            runs(name);
        };
        let fence = |engine: EngineKind| {
            put_fenced(root.path(), engine, &fenced_wrapper(engine), FENCED_SCRIPT);
            runs(engine.argument());
        };
        place("openclaw");
        let side = LampSide {
            bin: bin.clone(),
            wrapped: true,
            direct: vec![Codex, Claude],
            ..LampSide::with_order(PathBuf::new(), vec![Openclaw])
        };
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(ENGINE_DEFAULT_FILE);
        let ask = |engine: &str| {
            app_engine_default_operation(
                &Request::AppEngineDefault {
                    engine: engine.into(),
                },
                Some(&side),
                &file,
            )
        };
        // (c) Nothing reported yet: the build's order, as before; a direct
        // engine is not offered.
        fence(Codex);
        assert_eq!(lamp_order(&side), [Openclaw], "before a look");
        assert_eq!(ask("codex").unwrap_err().code, ENGINE_NOT_INSTALLED);
        // (b) Harness reports only OpenClaw; no wrapper for Claude Code:
        // refused.
        *side.reported.lock().unwrap() = Some(vec![Openclaw]);
        assert_eq!(ask("claude").unwrap_err().code, ENGINE_NOT_INSTALLED);
        assert_eq!(read_engine_default(&file), None);
        // (a) Codex's namespaced wrapper is here: offered after Harness's
        // engines, and the app's switch to it is taken.
        assert_eq!(lamp_order(&side), [Openclaw, Codex]);
        assert!(ask("codex").is_ok());
        assert_eq!(lamp_order(&side), [Codex, Openclaw]);
        assert_eq!(read_engine_default(&file), Some(Codex));
        // The same for Claude Code once its wrapper is here.
        fence(Claude);
        assert!(ask("claude").is_ok());
        assert_eq!(lamp_order(&side), [Claude, Openclaw, Codex]);
        // Reported by Harness too: once, in Harness's place.
        *side.reported.lock().unwrap() = Some(vec![Codex, Openclaw]);
        assert_eq!(lamp_order(&side), [Claude, Codex, Openclaw]);
        // #9671's first, plain tap wrapper (marked, no namespace): never
        // offered, reported by Harness or not.
        fs::write(bin.join("codex"), PLAIN_TAP_CODEX).unwrap();
        assert_eq!(lamp_order(&side), [Claude, Openclaw]);
        *side.reported.lock().unwrap() = Some(vec![Openclaw]);
        assert_eq!(lamp_order(&side), [Claude, Openclaw]);
        assert_eq!(ask("codex").unwrap_err().code, ENGINE_NOT_INSTALLED);
        // A plain program by its name, not lamp-update's wrapper: refused.
        fs::write(bin.join("codex"), "#!/bin/sh\nexec true\n").unwrap();
        assert_eq!(lamp_order(&side), [Claude, Openclaw]);
        assert_eq!(ask("codex").unwrap_err().code, ENGINE_NOT_INSTALLED);
        // Its direct switch off: Harness's report alone, as before.
        let off = LampSide {
            direct: Vec::new(),
            ..side.clone()
        };
        assert_eq!(lamp_order(&off), [Openclaw]);
        crate::direct::set_test_root(None);
    }

    /// #6226: the lamp's own machine is the target `lamp` with OpenClaw
    /// when `chosen` gives it OpenClaw, as with Hermes.
    #[test]
    fn the_lamp_is_kept_with_openclaw_chosen_for_it() {
        let listed = [
            machine('a', "lamp", true),
            machine('b', "Office iMac", false),
        ];
        let lamp = "a".repeat(32);
        let chosen = BTreeMap::from([(lamp.clone(), EngineKind::Openclaw)]);
        let (targets, _) = from_machines(&listed, EngineKind::Claude, &chosen);
        assert_eq!(
            targets["lamp"],
            Target {
                machine_id: lamp,
                project: LAMP_PROJECT.into(),
                engine: EngineKind::Openclaw,
            }
        );
        assert!(targets["lamp"].validate().is_ok());
        assert_eq!(targets["office"].engine, EngineKind::Claude);
    }

    /// #7019 (lamp-52e6, 10:35): the first look at the machines timed
    /// out, so nothing is known of the lamp's engines and nothing is
    /// reported. The default is still the build's, Hermes, never the
    /// targets file's OpenClaw.
    #[test]
    fn a_first_look_that_times_out_leaves_the_builds_default_hermes() {
        let side = LampSide::new(PathBuf::new());
        assert_eq!(side.app_choice(), None);
        let listed = [
            machine('a', "lamp", true),
            machine('b', "Office iMac", false),
        ];
        // The look timed out: no engines known for any computer.
        refresh_lamp_reported(&side, &Known::default(), &listed);
        assert_eq!(side.reported(), None);
        assert_eq!(lamp_default(&side), Some(EngineKind::Hermes));
        assert_eq!(lamp_order(&side).first(), Some(&EngineKind::Hermes));
    }

    /// #7019 (b): when the app's choice goes (its file removed), the lamp
    /// target's engine in the targets file is written as the lamp's
    /// default, Hermes; the other targets are kept, the file stays this
    /// part's own, and a file someone wrote by hand is left as it is.
    #[test]
    fn when_the_apps_choice_goes_the_lamp_targets_engine_is_rewritten_to_the_default() {
        use EngineKind::{Claude, Hermes, Openclaw};
        let dir = tempfile::tempdir().unwrap();
        let targets = dir.path().join("targets.json");
        let file = dir.path().join(ENGINE_DEFAULT_FILE);
        let listed = [
            machine('a', "lamp", true),
            machine('b', "Office iMac", false),
        ];
        let lamp = "a".repeat(32);
        let on = |engine| BTreeMap::from([(lamp.clone(), engine)]);
        // The app chose OpenClaw, and the machines' look wrote the lamp on it.
        let side = LampSide::new(dir.path().join("home"));
        let openclaw = Request::AppEngineDefault {
            engine: "openclaw".into(),
        };
        app_engine_default_operation(&openclaw, Some(&side), &file).unwrap();
        write_targets_from_machines(&targets, &listed, Claude, &on(Openclaw)).unwrap();
        assert_eq!(read_targets(&targets).unwrap()["lamp"].engine, Openclaw);
        // Kept: nothing goes.
        assert!(!app_choice_dropped(&side, &file));
        assert_eq!(side.app_choice(), Some(Openclaw));
        // The file removed: the choice goes, and the lamp's target is the
        // default's.
        fs::remove_file(&file).unwrap();
        assert!(app_choice_dropped(&side, &file));
        assert_eq!(side.app_choice(), None);
        assert!(!app_choice_dropped(&side, &file), "gone once");
        let written = lamp_target_to_default(&targets, &side).unwrap();
        assert!(written.changed, "{}", written.said);
        let now = read_targets(&targets).unwrap();
        assert_eq!(now["lamp"].engine, Hermes);
        assert_eq!(now["lamp"].machine_id, lamp);
        assert_eq!(now["office"].engine, Claude);
        // Again: unchanged.
        assert!(!lamp_target_to_default(&targets, &side).unwrap().changed);
        // Still this part's own: the machines write it again.
        let again = write_targets_from_machines(&targets, &listed, Claude, &on(Openclaw)).unwrap();
        assert!(again.changed, "{}", again.said);
        // A targets file written by hand is never touched.
        let hand = fs::read(&targets).unwrap();
        let _ = fs::remove_file(written_mark(&targets));
        let left = lamp_target_to_default(&targets, &side).unwrap();
        assert!(!left.changed, "{}", left.said);
        assert_eq!(fs::read(&targets).unwrap(), hand);
    }

    /// #6226: OpenClaw's settings at the part's start: merged into
    /// `openclaw.json` beside lamp-update's Gateway block, its workspace
    /// the lamp's work folder, and a second start idle.
    #[test]
    fn openclaw_settings_are_written_at_start_beside_the_gateway() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        fs::create_dir_all(&state).unwrap();
        fs::write(
            state.join("openclaw.json"),
            "{\"gateway\":{\"auth\":{\"mode\":\"token\",\"token\":\"kept\"}}}\n",
        )
        .unwrap();
        let home = dir.path().join("home");
        let search = dir.path().join("search-token");
        fs::write(&search, "srch-secret-123\n").unwrap();
        let plugin = dir.path().join("searxng-plugin");
        fs::create_dir_all(&plugin).unwrap();
        assert_eq!(
            set_up_openclaw(&state, &home, true, true, &search, &plugin),
            "tasks: OpenClaw's settings for the lamp's DeepSeek: config written"
        );
        let config: Value =
            serde_json::from_str(&fs::read_to_string(state.join("openclaw.json")).unwrap())
                .unwrap();
        assert_eq!(config["gateway"]["auth"]["token"], "kept");
        assert_eq!(
            config["models"]["providers"]["lampos"]["baseUrl"],
            "http://127.0.0.1:7741/v1/deepseek"
        );
        assert_eq!(
            config["agents"]["defaults"]["workspace"],
            home.join("harnesses/lamp-tasks/lamp").to_str().unwrap()
        );
        assert_eq!(
            config["skills"]["load"]["extraDirs"],
            json!(["/var/lib/lampOS/skills"])
        );
        // #7245: V1's tool grants, on by default.
        // V1's `security: full, ask: off` as its exact `mode` (#7737's P1).
        assert_eq!(config["tools"]["exec"]["mode"], "full");
        assert_eq!(config["tools"]["exec"].get("security"), None);
        assert_eq!(config["tools"]["exec"].get("ask"), None);
        // #7906: no tool that waits for a person in the pane; #8108: no
        // skill of the agent's own written or patched.
        assert_eq!(
            config["tools"]["deny"],
            json!(["ask_user", "secrets", "suggest_task", "skill_workshop"])
        );
        // lamp-cloud's search token there: `web_search` through it, the
        // token never in the file, only its variable.
        assert_eq!(config["tools"]["web"]["search"]["provider"], "searxng");
        let text = fs::read_to_string(state.join("openclaw.json")).unwrap();
        assert!(!text.contains("srch-secret-123"), "{text}");
        assert!(text.contains("/v1/search/${LAMP_SEARCH_TOKEN}"), "{text}");
        assert_eq!(
            set_up_openclaw(&state, &home, true, true, &search, &plugin),
            "tasks: OpenClaw's settings for the lamp's DeepSeek: config unchanged"
        );
        // The token there but no SearXNG plugin installed: no search, so
        // no load path to a missing folder, said in the one line.
        let missing = dir.path().join("no-plugin");
        assert_eq!(
            set_up_openclaw(&state, &home, true, true, &search, &missing),
            "tasks: OpenClaw's settings for the lamp's DeepSeek: config written, web search off: no SearXNG plugin"
        );
        let config: Value =
            serde_json::from_str(&fs::read_to_string(state.join("openclaw.json")).unwrap())
                .unwrap();
        assert_eq!(config["tools"].get("web"), None);
        assert_eq!(config["plugins"].get("load"), None);
        assert_eq!(
            config["plugins"]["allow"],
            json!(["openai", "memory-core", "web-readability"])
        );
        assert_eq!(
            set_up_openclaw(&state, &home, true, true, &search, &plugin),
            "tasks: OpenClaw's settings for the lamp's DeepSeek: config written"
        );
        // No token (or an empty one): no search, said in the one line.
        fs::write(&search, "").unwrap();
        assert_eq!(
            set_up_openclaw(&state, &home, true, true, &search, &plugin),
            "tasks: OpenClaw's settings for the lamp's DeepSeek: config written, web search off: no search token"
        );
        let config: Value =
            serde_json::from_str(&fs::read_to_string(state.join("openclaw.json")).unwrap())
                .unwrap();
        assert_eq!(config["tools"].get("web"), None);
        fs::write(state.join("openclaw.json"), "{\"models\": []}").unwrap();
        assert!(
            set_up_openclaw(&state, &home, true, true, &search, &plugin)
                .starts_with("tasks: OpenClaw's settings not written:")
        );
    }

    /// #1676: the part writes the targets file only where it is its own: none
    /// there, or one it wrote. What it writes is read back as strictly as a
    /// file a person wrote. A file someone else wrote is left as it is, and
    /// with no machine but the lamp, its own file is removed.
    /// #5199: a machine's target gets the engine chosen for it, and the
    /// targets file stays what a build one release back reads: version 1,
    /// with nothing of the engines in it (they go in their own file).
    #[test]
    fn targets_from_machines_take_the_engine_each_computer_has() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("targets.json");
        let listed = [
            machine('a', "lamp", true),
            machine('b', "Office iMac", false),
            machine('c', "MacBook Air", false),
        ];
        let chosen = BTreeMap::from([("b".repeat(32), EngineKind::Codex)]);
        assert!(
            write_targets_from_machines(&path, &listed, EngineKind::Claude, &chosen)
                .unwrap()
                .changed
        );
        let read = read_targets(&path).unwrap();
        assert_eq!(read["office"].engine, EngineKind::Codex);
        assert_eq!(read["macbook-air"].engine, EngineKind::Claude);
        let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            written["targets"]["office"],
            json!({"machine_id":"b".repeat(32),"project":MACHINES_PROJECT,"engine":"codex"})
        );
        assert_eq!(written.as_object().unwrap().len(), 2, "{written}");
    }

    #[test]
    fn targets_are_written_from_machines_only_where_the_file_is_the_parts_own() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("targets.json");
        let one = [
            machine('a', "lamp", true),
            machine('b', "Office iMac", false),
        ];
        let two = [
            machine('a', "lamp", true),
            machine('b', "Office iMac", false),
            machine('c', "MacBook Air", false),
        ];
        let write = |listed: &[AccountMachine]| {
            write_targets_from_machines(&path, listed, EngineKind::Claude, &BTreeMap::new())
                .unwrap()
        };
        assert!(write(&one).changed);
        let read = read_targets(&path).unwrap();
        assert_eq!(read.keys().collect::<Vec<_>>(), ["office"]);
        assert!(!write(&one).changed, "the same: not written again");
        assert!(write(&two).changed);
        assert_eq!(read_targets(&path).unwrap().len(), 2);
        // A stop between the mark and the file: the mark names both, so the
        // file there is still the part's own.
        let bytes = fs::read(&path).unwrap();
        fs::write(
            written_mark(&path),
            format!("{}\n{}\n", sha256_hex(&bytes), "0".repeat(64)),
        )
        .unwrap();
        assert!(!write(&two).changed);
        // No machine but the lamp: its own file goes.
        assert!(write(&[machine('a', "lamp", true)]).changed);
        assert!(!path.exists());
        // A file someone wrote is never touched, then or later.
        let theirs = br#"{"version":1,"targets":{"desk":{"machine_id":"cccccccccccccccccccccccccccccccc","project":"mine","engine":"codex"}}}"#;
        fs::write(&path, theirs).unwrap();
        for listed in [&one[..], &two[..], &[machine('a', "lamp", true)][..]] {
            let written = write(listed);
            assert!(!written.changed, "{written:?}");
            assert_eq!(fs::read(&path).unwrap(), theirs);
        }
    }

    /// #1676: each computer's own name, cleaned to a label of at most 64
    /// bytes; none where nothing is left.
    #[test]
    fn names_from_machines_are_clean_labels_by_alias() {
        let long = "Ä".repeat(40);
        let listed = [
            machine('a', "lamp", true),
            machine('b', "  Office iMac\n", false),
            machine('c', "MacBook Air", false),
            machine('d', "", false),
            machine('e', &long, false),
        ];
        let names = names_from_machines(&listed);
        assert_eq!(names["office"], "Office iMac");
        assert_eq!(names["macbook-air"], "MacBook Air");
        assert!(!names.contains_key("computer"));
        let cut = names.values().find(|name| name.starts_with('Ä')).unwrap();
        assert_eq!(cut.len(), 64);
        assert_eq!(cut.chars().count(), 32);
    }

    /// #1676: the names file is read as strictly as the targets; anything
    /// else is an error, so the voice says what it says today.
    #[test]
    fn the_names_file_is_read_strictly() {
        let dir = tempfile::tempdir().unwrap();
        let targets = dir.path().join("targets.json");
        let path = names_path(&targets);
        assert_eq!(path, dir.path().join("targets.names.json"));
        let put = |text: &str, mode: u32| {
            let _ = fs::remove_file(&path);
            fs::write(&path, text).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        };
        put(
            r#"{"version":1,"names":{"office":"Office iMac","macbook-air":"MacBook Air"}}"#,
            0o600,
        );
        let names = read_target_names(&path).unwrap();
        assert_eq!(names.len(), 2);
        assert_eq!(names["office"], "Office iMac");
        let long = "x".repeat(65);
        for bad in [
            r#"{"version":2,"names":{"office":"Office iMac"}}"#.to_owned(),
            r#"{"version":1,"names":{"office":"Office iMac"},"more":1}"#.to_owned(),
            r#"{"version":1,"names":{"office":"A","office":"B"}}"#.to_owned(),
            r#"{"version":1,"names":{"office":7}}"#.to_owned(),
            r#"{"version":1,"names":{"office":" Office"}}"#.to_owned(),
            r#"{"version":1,"names":{"office":"Office\u0007"}}"#.to_owned(),
            r#"{"version":1,"names":{"office":""}}"#.to_owned(),
            r#"{"version":1,"names":{"the office":"Office"}}"#.to_owned(),
            format!(r#"{{"version":1,"names":{{"office":"{long}"}}}}"#),
            "not json".to_owned(),
        ] {
            put(&bad, 0o600);
            assert!(read_target_names(&path).is_err(), "{bad}");
        }
        put(r#"{"version":1,"names":{"office":"Office iMac"}}"#, 0o644);
        assert!(read_target_names(&path).is_err(), "a file others may read");
    }

    /// #1676: the names go beside the targets the part writes, change when a
    /// computer is renamed though its alias stays, and go with them; beside a
    /// file someone else wrote, nothing is written.
    #[test]
    fn names_are_written_beside_the_parts_own_targets() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("targets.json");
        let names = names_path(&path);
        let write = |listed: &[AccountMachine]| {
            write_targets_from_machines(&path, listed, EngineKind::Claude, &BTreeMap::new())
                .unwrap()
        };
        assert!(
            write(&[
                machine('a', "lamp", true),
                machine('b', "Office iMac", false)
            ])
            .changed
        );
        assert_eq!(read_target_names(&names).unwrap()["office"], "Office iMac");
        let renamed = write(&[machine('a', "lamp", true), machine('b', "Studio", false)]);
        assert!(renamed.changed, "{renamed:?}");
        assert!(renamed.said.contains("their names written"), "{renamed:?}");
        assert_eq!(read_target_names(&names).unwrap()["office"], "Studio");
        assert!(!write(&[machine('a', "lamp", true), machine('b', "Studio", false)]).changed);
        assert!(write(&[machine('a', "lamp", true), machine('b', "", false)]).changed);
        assert!(!names.exists(), "no name left: no file");
        assert!(write(&[machine('a', "lamp", true)]).changed);
        assert!(!path.exists() && !names.exists());
        let theirs = br#"{"version":1,"targets":{"desk":{"machine_id":"cccccccccccccccccccccccccccccccc","project":"mine","engine":"codex"}}}"#;
        fs::write(&path, theirs).unwrap();
        assert!(!write(&[machine('b', "Office iMac", false)]).changed);
        assert!(!names.exists());
    }

    /// The lamp's pane for the one-session tests: every open is agent `a`,
    /// idle at once, its last words taken and its ask the last typed.
    #[derive(Default)]
    struct Pane {
        asked: Mutex<String>,
        /// The pane works, with nothing holding it.
        busy: AtomicBool,
        /// Words typed are never seen taken (set at the next words typed
        /// with `loses_typed`).
        untaken: AtomicBool,
        loses_typed: AtomicBool,
        /// How long each `type_into` takes, in ms (a slow send).
        type_ms: AtomicU64,
        /// `harness new` and `close` calls.
        opens: AtomicU64,
        closes: AtomicU64,
    }
    impl crate::one_session::PaneHarness for Pane {
        fn open(&self, launch: &Launch) -> LaunchOutcome {
            self.opens.fetch_add(1, Ordering::AcqRel);
            *self.asked.lock().unwrap() = launch.prompt.clone();
            LaunchOutcome::Created {
                agent_id: "a".into(),
            }
        }
        fn type_into(&self, _: &str, _: &str, words: &str) -> crate::harness::Typed {
            thread::sleep(Duration::from_millis(self.type_ms.load(Ordering::Acquire)));
            self.untaken
                .store(self.loses_typed.load(Ordering::Acquire), Ordering::Release);
            *self.asked.lock().unwrap() = words.to_owned();
            crate::harness::Typed::Typed
        }
        fn wait_end(&self, _: &str, _: &str, _: &AtomicBool) -> Result<Option<String>, String> {
            Ok(Some("idle".into()))
        }
        fn observe(&self, _: &str, agent: &str) -> Result<crate::harness::PaneSeen, String> {
            Ok(crate::harness::PaneSeen {
                seen: Observation {
                    agent_id: agent.into(),
                    state: if self.busy.load(Ordering::Acquire) {
                        "working".into()
                    } else {
                        "idle".into()
                    },
                    ask: Some(self.asked.lock().unwrap().clone()),
                    answer: String::new(),
                    truncated: false,
                    tools: 0,
                },
                taken: !self.untaken.load(Ordering::Acquire),
                shell: false,
            })
        }
        fn close_now(&self, _: &str, _: &str) -> Result<Closed, String> {
            self.closes.fetch_add(1, Ordering::AcqRel);
            Err("unsupported".into())
        }
        fn resume(&self, _: &str, _: &str) -> Result<String, String> {
            Err("unsupported".into())
        }
        fn live_in(&self, _: &str, _: &str) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }
    }

    /// The Reviewer-lead's #5 on #7258 (#7246): a spoken task handed to the
    /// tasks-harness worker (which serves every hand-over and read) has its
    /// pane turn at once, even with a skill run waiting for the pane: the
    /// spoken task stays first in the pane's queue until its launch is
    /// answered, so the skill run can't take the pane between the store's
    /// hand-over and the worker's typing, and the worker is free again
    /// within a second, not after the skill run (up to 15 min).
    #[test]
    fn a_spoken_task_handed_to_the_worker_is_answered_at_once_with_a_skill_run_waiting() {
        use crate::one_session::{Kind, OneSession, Place, spoken_launch};
        let machine = "0123456789abcdef0123456789abcdef";
        let one = Arc::new(OneSession::new(
            Duration::from_secs(60),
            Duration::from_millis(10),
            Duration::from_secs(1),
        ));
        let pane = Arc::new(Pane::default());
        let place = Place {
            machine: machine.into(),
            engine: EngineKind::Openclaw,
            folder: "/nonexistent/one-session".into(),
        };
        one.open_if_due(&*pane, &place);
        assert!(one.agent().is_some(), "the pane is open");
        let spoken = Launch {
            name: "task-1".into(),
            prompt: "What's on my calendar?".into(),
            target: Target {
                machine_id: machine.into(),
                project: "lamp".into(),
                engine: EngineKind::Openclaw,
            },
            session: None,
        };
        // The store's turn with the spoken task queued: the pane is free,
        // so it is handed over, and a skill run arriving now waits behind it.
        assert!(!pane_turn(&one, &[&spoken], None, false));
        let skill = {
            let (one, pane, place) = (one.clone(), pane.clone(), place.clone());
            thread::spawn(move || {
                let until = Instant::now() + Duration::from_secs(10);
                let turn = one
                    .enter("skill-run", Kind::Skill, until, &|| false)
                    .unwrap();
                let _ = turn.send(&*pane, &place, "a skill's words", until, &|| false);
                // The skill run holds the pane a while (in truth up to 15 min).
                thread::sleep(Duration::from_secs(3));
            })
        };
        thread::sleep(Duration::from_millis(100));
        // The store's next turns while the worker has the launch: no longer
        // queued in the store, it is the one launching.
        let next = Launch {
            name: "task-2".into(),
            ..spoken.clone()
        };
        for _ in 0..5 {
            assert!(!pane_turn(&one, &[], Some(&spoken.name), false));
            // Another spoken task queued meanwhile is held, the pane free.
            assert!(
                pane_turn(&one, &[&next], Some(&spoken.name), false),
                "the next spoken task was handed over while one is launching"
            );
            thread::sleep(Duration::from_millis(20));
        }
        let began = Instant::now();
        let outcome = spoken_launch(&one, &*pane, &spoken);
        let took = began.elapsed();
        assert!(
            matches!(outcome, Some(LaunchOutcome::Joined { .. })),
            "{outcome:?}"
        );
        assert!(
            took < Duration::from_secs(1),
            "the worker waited {took:?} for the pane"
        );
        // Its launch answered and then its answer read: the skill run next.
        assert!(!pane_turn(&one, &[], None, false));
        one.release(&spoken.name);
        skill.join().unwrap();
        // Put back a moment ago: held a while, the pane free.
        assert!(
            pane_turn(&one, &[&next], None, true),
            "a put-back task tried again at once"
        );
        assert!(!pane_turn(&one, &[&next], None, false));
    }

    /// The Reviewer-lead's #5 on #7258 (#7246): a spoken task whose pane is
    /// busy with nothing holding it (the person typing into it, its last
    /// words untaken) is answered `busy` within its short wait on the
    /// worker, or at once at lamp-tasks' stop, and the store puts it back
    /// rather than failing it; a full queue, or a task queued for the whole
    /// wait, still fails.
    #[test]
    fn a_spoken_task_the_pane_cant_take_soon_frees_the_worker_and_is_put_back() {
        use crate::one_session::{OneSession, Place, QUEUE_WAIT, spoken_launch};
        let machine = "0123456789abcdef0123456789abcdef";
        let stop = Arc::new(AtomicBool::new(false));
        let one = OneSession::new(
            Duration::from_secs(60),
            Duration::from_millis(10),
            Duration::from_secs(1),
        )
        .with_spoken_bound(Duration::from_millis(300), stop.clone());
        let pane = Pane::default();
        let place = Place {
            machine: machine.into(),
            engine: EngineKind::Openclaw,
            folder: "/nonexistent/one-session".into(),
        };
        one.open_if_due(&pane, &place);
        pane.busy.store(true, Ordering::Release);
        let spoken = Launch {
            name: "task-1".into(),
            prompt: "What's on my calendar?".into(),
            target: Target {
                machine_id: machine.into(),
                project: "lamp".into(),
                engine: EngineKind::Openclaw,
            },
            session: None,
        };
        let began = Instant::now();
        let outcome = spoken_launch(&one, &pane, &spoken).unwrap();
        let took = began.elapsed();
        assert!(
            took < Duration::from_secs(2),
            "the worker waited {took:?} for a busy pane"
        );
        assert_eq!(
            outcome,
            LaunchOutcome::NotSent {
                code: "busy".into()
            }
        );
        assert!(one.free(), "nothing holds the pane after");
        stop.store(true, Ordering::Release);
        let began = Instant::now();
        assert!(spoken_launch(&one, &pane, &spoken).is_some());
        assert!(
            began.elapsed() < Duration::from_millis(200),
            "the stop is honoured"
        );
        let busy = LaunchOutcome::NotSent {
            code: "busy".into(),
        };
        let second = Duration::from_secs(1);
        assert!(put_back(&busy, second));
        assert!(!put_back(&busy, QUEUE_WAIT));
        let not_ready = LaunchOutcome::NotSent {
            code: "not_ready".into(),
        };
        assert!(!put_back(&not_ready, second));
        // Its resumes spent (#7895): finished once, never put back.
        let not_started = LaunchOutcome::NotSent {
            code: crate::one_session::NOT_STARTED.into(),
        };
        assert!(!put_back(&not_started, second));
    }

    const PANE_MACHINE: &str = "0123456789abcdef0123456789abcdef";

    fn pane_place() -> crate::one_session::Place {
        crate::one_session::Place {
            machine: PANE_MACHINE.into(),
            engine: EngineKind::Openclaw,
            folder: "/nonexistent/one-session".into(),
        }
    }

    fn spoken_to_the_lamp(name: &str) -> Launch {
        Launch {
            name: name.into(),
            prompt: "What's on my calendar?".into(),
            target: Target {
                machine_id: PANE_MACHINE.into(),
                project: "lamp".into(),
                engine: EngineKind::Openclaw,
            },
            session: None,
        }
    }

    fn lamp_one() -> crate::one_session::OneSession {
        crate::one_session::OneSession::new(
            Duration::from_secs(60),
            Duration::from_millis(10),
            Duration::from_millis(500),
        )
        .with_session_delete(Box::new(|_| Ok(())))
        .with_spoken_bound(Duration::from_millis(300), Arc::new(AtomicBool::new(false)))
    }

    /// Heron's P1 on #7258 (#7246): a spoken task holding the pane whose
    /// agent asks something (`needs-input`) is never told nor spent; past
    /// [`crate::engine::UNTOLD_CLOSE_MS`] `one_session_holds` lets it go
    /// unanswered, and the pane is closed `--now` and its conversation
    /// deleted. Sooner, it is still held.
    #[test]
    fn a_spoken_holder_asking_past_the_bound_is_let_go_closed_and_deleted() {
        use crate::protocol::Guard;
        let root = tempfile::tempdir().unwrap();
        let clock = |monotonic_ms| ClockSample {
            boot_id: "test-boot".into(),
            monotonic_ms,
        };
        let targets = BTreeMap::from([(
            LAMP_TARGET.to_owned(),
            Target {
                machine_id: PANE_MACHINE.into(),
                project: "lamp".into(),
                engine: EngineKind::Openclaw,
            },
        )]);
        let mut engine = Engine::open(
            Store::open(&root.path().join("private")).unwrap(),
            targets,
            &"1".repeat(32),
            &"2".repeat(32),
            &clock(0),
        )
        .unwrap();
        let guard = |engine: &Engine<Store>, what: &str| Guard {
            store_id: engine.store_id().into(),
            revision: engine.revision(),
            request_id: format!("{what}-{}", engine.revision()),
        };
        let prepared = engine
            .handle(
                &Request::Prepare {
                    guard: guard(&engine, "prepare"),
                    text: "What's on my calendar?".into(),
                    target: LAMP_TARGET.into(),
                    session: None,
                    no_news: false,
                    engine: None,
                },
                &clock(0),
                false,
            )
            .unwrap();
        let id = prepared["id"].as_u64().unwrap();
        let confirm = Request::Confirm {
            guard: guard(&engine, "confirm"),
            id,
            prepared_digest: prepared["prepared_digest"].as_str().unwrap().into(),
            session_id: engine.session_id().into(),
        };
        engine.handle(&confirm, &clock(0), true).unwrap();
        let job = engine.begin_launch(&clock(0)).unwrap().unwrap();
        let deleted = Arc::new(AtomicU64::new(0));
        let seen = deleted.clone();
        let one = lamp_one().with_session_delete(Box::new(move |_| {
            seen.fetch_add(1, Ordering::AcqRel);
            Ok(())
        }));
        let pane = Pane::default();
        one.open_if_due(&pane, &pane_place());
        let mut launch = job.launch.clone();
        launch.target.machine_id = PANE_MACHINE.into();
        let outcome = crate::one_session::spoken_launch(&one, &pane, &launch).unwrap();
        assert!(
            matches!(outcome, LaunchOutcome::Joined { .. }),
            "{outcome:?}"
        );
        // The store's own record of the join, with an id it can observe
        // (the fake pane's is `a`).
        const AGENT: &str = "00000001-1111-4111-8111-111111111111";
        let joined = LaunchOutcome::Joined {
            agent_id: AGENT.into(),
            session: None,
        };
        engine.finish_launch(id, joined, &clock(1)).unwrap();
        assert_eq!(
            one.spoken_holder().as_deref(),
            Some(job.launch.name.as_str())
        );
        let observe = Request::Observe {
            guard: guard(&engine, "observe"),
            id,
        };
        engine.handle(&observe, &clock(10), false).unwrap();
        let read = engine.begin_observation(&clock(10)).unwrap().unwrap();
        let asking = Observation {
            agent_id: AGENT.into(),
            state: "needs-input".into(),
            ask: Some("Allow the command?".into()),
            answer: String::new(),
            truncated: false,
            tools: 1,
        };
        engine
            .finish_observation(&read, asking, &clock(10))
            .unwrap();
        one_session_holds(&one, &engine, None, false, &clock(11));
        assert!(!one.drop_if_due(&pane), "just asked: still held");
        one_session_holds(
            &one,
            &engine,
            None,
            false,
            &clock(10 + crate::engine::UNTOLD_CLOSE_MS),
        );
        assert!(one.drop_if_due(&pane), "asking past the bound: let go");
        assert_eq!(pane.closes.load(Ordering::Acquire), 1);
        assert_eq!(deleted.load(Ordering::Acquire), 1);
        assert_eq!(one.spoken_holder(), None);
    }

    /// #9461's HOLD (P2): a kit program's task (`no_news`) is never told by
    /// the voice, so the pane it holds is let go as soon as its answer is
    /// read, not [`crate::engine::UNTOLD_CLOSE_MS`] after: a person's spoken
    /// task asked right after a kit answer is not held. Once it joins the
    /// pane, the kit answer is still kept for the program to read. An
    /// ordinary spoken task still holds the pane until its answer is told.
    #[test]
    fn a_spoken_task_right_after_a_kit_answer_is_not_held_for_a_telling() {
        use crate::protocol::Guard;
        const AGENT: &str = "00000001-1111-4111-8111-111111111111";
        let clock = |monotonic_ms| ClockSample {
            boot_id: "test-boot".into(),
            monotonic_ms,
        };
        let guard = |engine: &Engine<Store>, what: &str| Guard {
            store_id: engine.store_id().into(),
            revision: engine.revision(),
            request_id: format!("{what}-{}", engine.revision()),
        };
        // A task for the lamp prepared and confirmed at `at`: queued.
        let queue = |engine: &mut Engine<Store>, text: &str, no_news: bool, at: u64| {
            let prepared = engine
                .handle(
                    &Request::Prepare {
                        guard: guard(engine, "prepare"),
                        text: text.into(),
                        target: LAMP_TARGET.into(),
                        session: None,
                        no_news,
                        engine: None,
                    },
                    &clock(at),
                    false,
                )
                .unwrap();
            let id = prepared["id"].as_u64().unwrap();
            let confirm = Request::Confirm {
                guard: guard(engine, "confirm"),
                id,
                prepared_digest: prepared["prepared_digest"].as_str().unwrap().into(),
                session_id: engine.session_id().into(),
            };
            engine.handle(&confirm, &clock(at), true).unwrap();
            id
        };
        let joined = || LaunchOutcome::Joined {
            agent_id: AGENT.into(),
            session: None,
        };
        for no_news in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let targets = BTreeMap::from([(
                LAMP_TARGET.to_owned(),
                Target {
                    machine_id: PANE_MACHINE.into(),
                    project: "lamp".into(),
                    engine: EngineKind::Openclaw,
                },
            )]);
            let mut engine = Engine::open(
                Store::open(&root.path().join("private")).unwrap(),
                targets,
                &"1".repeat(32),
                &"2".repeat(32),
                &clock(0),
            )
            .unwrap();
            // As `serve` runs on the lamp: `--close-told`, one session.
            engine.close_told(true);
            engine.keep_untold(true);
            let first = queue(&mut engine, "Check tomorrow's weather.", no_news, 0);
            let job = engine.begin_launch(&clock(0)).unwrap().unwrap();
            let one = lamp_one();
            let pane = Pane::default();
            one.open_if_due(&pane, &pane_place());
            let outcome = crate::one_session::spoken_launch(&one, &pane, &job.launch).unwrap();
            assert!(
                matches!(outcome, LaunchOutcome::Joined { .. }),
                "{outcome:?}"
            );
            engine.finish_launch(first, joined(), &clock(1)).unwrap();
            assert_eq!(
                one.spoken_holder().as_deref(),
                Some(job.launch.name.as_str())
            );
            // Its answer is read at 10 s, and the person asks next.
            let observe = Request::Observe {
                guard: guard(&engine, "observe"),
                id: first,
            };
            engine.handle(&observe, &clock(10_000), false).unwrap();
            let read = engine.begin_observation(&clock(10_000)).unwrap().unwrap();
            let answer = Observation {
                agent_id: AGENT.into(),
                state: "idle".into(),
                ask: None,
                answer: "Sunny, 24 degrees.".into(),
                truncated: false,
                tools: 1,
            };
            engine
                .finish_observation(&read, answer, &clock(10_000))
                .unwrap();
            let next = queue(&mut engine, "What's on my calendar?", false, 10_001);
            let held = one_session_holds(&one, &engine, None, false, &clock(10_002));
            if !no_news {
                assert!(held, "an ordinary answer still waits for its telling");
                assert!(one.spoken_holder().is_some());
                continue;
            }
            assert!(!held, "the spoken task after a kit answer is not held");
            assert_eq!(one.spoken_holder(), None);
            let job = engine.begin_launch(&clock(10_002)).unwrap().unwrap();
            assert_eq!(job.task_id, next);
            let outcome = crate::one_session::spoken_launch(&one, &pane, &job.launch).unwrap();
            assert!(
                matches!(outcome, LaunchOutcome::Joined { .. }),
                "{outcome:?}"
            );
            engine
                .finish_launch(next, joined(), &clock(10_003))
                .unwrap();
            // The kit answer is kept, still readable as the bridge reads it
            // (an idle observation with its words), after that join.
            let kept = engine
                .handle(&Request::GetTask { id: first }, &clock(10_004), false)
                .unwrap();
            let observation_id = kept["observations"][0]["id"].as_u64().unwrap();
            let read = engine
                .handle(
                    &Request::GetObservation {
                        id: first,
                        observation_id,
                    },
                    &clock(10_004),
                    false,
                )
                .unwrap();
            assert_eq!(read["data"]["state"], "idle");
            assert_eq!(read["data"]["answer"], "Sunny, 24 degrees.");
        }
    }

    /// The Reviewer-lead's #3 on #7258 (#7246): with no pane open, a spoken
    /// task on the tasks-harness worker makes no `harness new`: it is
    /// `busy` at once (put back), the store holds the next one, and the
    /// one-session thread's open makes the pane.
    #[test]
    fn with_no_pane_a_spoken_task_makes_no_new_and_the_thread_opens_it() {
        let one = lamp_one();
        let pane = Pane::default();
        one.knows(&pane_place());
        let spoken = spoken_to_the_lamp("task-1");
        assert!(
            pane_turn(&one, &[&spoken], None, false),
            "held in the store with no pane"
        );
        let began = Instant::now();
        let outcome = crate::one_session::spoken_launch(&one, &pane, &spoken);
        assert_eq!(
            outcome,
            Some(LaunchOutcome::NotSent {
                code: "busy".into()
            })
        );
        assert!(began.elapsed() < Duration::from_millis(200));
        assert_eq!(
            pane.opens.load(Ordering::Acquire),
            0,
            "no new on the worker"
        );
        assert!(put_back(&outcome.unwrap(), Duration::from_secs(1)));
        one.open_if_due(&pane, &pane_place());
        assert_eq!(
            pane.opens.load(Ordering::Acquire),
            1,
            "the thread opened it"
        );
        assert!(!pane_turn(&one, &[&spoken], None, false));
        assert!(matches!(
            crate::one_session::spoken_launch(&one, &pane, &spoken),
            Some(LaunchOutcome::Joined { .. })
        ));
        assert_eq!(pane.opens.load(Ordering::Acquire), 1);
    }

    /// The Reviewer-lead's #3 on #7258 (#7246): a spoken task never closes
    /// or opens a pane on the worker. OpenClaw's one pane is never rotated
    /// by count (openharness#4393: its gateway compacts the session), so
    /// below its context's limit the spoken task is still typed into the
    /// same pane, with no close and no new. Near the limit (#7906,
    /// `near_context_limit`, here by the pane's own count) the spoken task
    /// is put back `busy`, still with no close or new on the worker, and the
    /// one-session thread opens the fresh one.
    #[test]
    fn past_the_token_bound_the_spoken_path_neither_closes_nor_opens() {
        let one = lamp_one();
        let pane = Pane::default();
        one.open_if_due(&pane, &pane_place());
        assert_eq!(pane.opens.load(Ordering::Acquire), 1);
        // Below the context's limit.
        one.count_answer(&"x".repeat(4 * (crate::one_session::TASK_FRESH_TOKENS as usize - 1_000)));
        let spoken = spoken_to_the_lamp("task-1");
        assert!(!pane_turn(&one, &[&spoken], None, false), "not held");
        assert!(matches!(
            crate::one_session::spoken_launch(&one, &pane, &spoken),
            Some(LaunchOutcome::Joined { .. })
        ));
        one.release("task-1");
        one.open_if_due(&pane, &pane_place());
        assert_eq!(pane.opens.load(Ordering::Acquire), 1, "no new");
        assert_eq!(pane.closes.load(Ordering::Acquire), 0, "no close");
        // Near it: put back, nothing closed or opened on the worker.
        one.count_answer(&"x".repeat(4 * 2_000));
        let spoken = spoken_to_the_lamp("task-2");
        let outcome = crate::one_session::spoken_launch(&one, &pane, &spoken);
        assert_eq!(
            outcome,
            Some(LaunchOutcome::NotSent {
                code: "busy".into()
            })
        );
        assert_eq!(
            pane.opens.load(Ordering::Acquire),
            1,
            "no new on the worker"
        );
        assert_eq!(
            pane.closes.load(Ordering::Acquire),
            0,
            "no close on the worker"
        );
    }

    /// Heron's H4 on #7258 (#7246): a spoken task whose words are never
    /// seen taken is `Uncertain`, never `Joined` (the store's next idle
    /// read could be the last turn's answer), and never typed again.
    #[test]
    fn a_spoken_task_whose_words_are_not_seen_taken_is_uncertain() {
        // The open's first-turn bound far past the spoken one (300 ms):
        // the worker's wait ends at the spoken bound (Heron's P2).
        let one = crate::one_session::OneSession::new(
            Duration::from_secs(60),
            Duration::from_millis(10),
            Duration::from_secs(10),
        )
        .with_session_delete(Box::new(|_| Ok(())))
        .with_spoken_bound(Duration::from_millis(300), Arc::new(AtomicBool::new(false)));
        let pane = Pane::default();
        one.open_if_due(&pane, &pane_place());
        pane.loses_typed.store(true, Ordering::Release);
        let began = Instant::now();
        let outcome = crate::one_session::spoken_launch(&one, &pane, &spoken_to_the_lamp("task-1"));
        assert!(
            began.elapsed() < Duration::from_secs(3),
            "{:?}",
            began.elapsed()
        );
        assert_eq!(
            outcome,
            Some(LaunchOutcome::Uncertain {
                code: "one_session_not_taken".into()
            })
        );
    }

    /// c0a4, 16 Nov 16:56 (#7258): a send slower than the spoken bound
    /// (on the lamp a `show` and the `reply` take 5-7 s, the bound is 5 s)
    /// still has its words looked for, and the turn joins; the taken-wait
    /// is bounded from the send, not from the launch's start.
    #[test]
    fn a_spoken_task_whose_send_outlasts_the_spoken_bound_still_joins() {
        let one = crate::one_session::OneSession::new(
            Duration::from_secs(60),
            Duration::from_millis(10),
            Duration::from_secs(10),
        )
        .with_session_delete(Box::new(|_| Ok(())))
        .with_spoken_bound(Duration::from_millis(300), Arc::new(AtomicBool::new(false)));
        let pane = Pane::default();
        one.open_if_due(&pane, &pane_place());
        pane.type_ms.store(400, Ordering::Release);
        let outcome = crate::one_session::spoken_launch(&one, &pane, &spoken_to_the_lamp("task-1"));
        assert!(
            matches!(outcome, Some(LaunchOutcome::Joined { .. })),
            "{outcome:?}"
        );
    }

    /// Heron's H2 on #7258 (#7246): with four skill runs waiting, a spoken
    /// task is not refused busy for them: only skill runs count toward the
    /// queue's cap, and a fifth skill run is still refused.
    #[test]
    fn four_skill_runs_waiting_never_refuse_a_spoken_task() {
        use crate::one_session::{Kind, Refused};
        let one = Arc::new(lamp_one());
        let holder = one
            .enter(
                "skill-0",
                Kind::Skill,
                Instant::now() + Duration::from_secs(5),
                &|| false,
            )
            .unwrap();
        let waiters: Vec<_> = (1..=4)
            .map(|n| {
                let one = one.clone();
                thread::spawn(move || {
                    let until = Instant::now() + Duration::from_secs(5);
                    drop(one.enter(&format!("skill-{n}"), Kind::Skill, until, &|| false));
                })
            })
            .collect();
        let until = Instant::now() + Duration::from_secs(5);
        while one.waiting() < 4 && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(one.waiting(), 4);
        let soon = Instant::now() + Duration::from_millis(100);
        assert_eq!(
            one.enter("skill-5", Kind::Skill, soon, &|| false).err(),
            Some(Refused::Busy)
        );
        assert_eq!(
            one.enter("task-1", Kind::Spoken, soon, &|| false).err(),
            Some(Refused::Ended),
            "the spoken task waited its turn, not refused busy"
        );
        drop(holder);
        for waiter in waiters {
            waiter.join().unwrap();
        }
    }

    /// Heron's H5 on #7258 (#7246), as the coordinator ruled: before the
    /// lamp's place is known, a hand-over that may be for its pane is held
    /// in the queue, never the per-run way. Once the place is known (and
    /// the thread opened the pane) it goes into the pane; held past the
    /// queue's wait it fails `busy`, with no `harness new`. One to another
    /// engine, named for a session, or to another machine once the lamp's
    /// is looked at, goes on.
    #[test]
    fn before_the_lamps_place_is_known_a_hand_over_for_it_waits() {
        let one = lamp_one();
        let pane = Pane::default();
        let spoken = spoken_to_the_lamp("task-1");
        let cap = Duration::from_secs(60);
        let start = Instant::now();
        let mut held = None;
        assert_eq!(
            place_wait(&one, Some(&spoken), &mut held, start, cap),
            PlaceWait::Hold
        );
        assert_eq!(
            place_wait(&one, Some(&spoken), &mut held, start + cap / 2, cap),
            PlaceWait::Hold
        );
        assert_eq!(
            crate::one_session::for_the_pane(&one, &spoken),
            None,
            "the per-run way, were it sent now"
        );
        let hermes = Launch {
            target: Target {
                engine: EngineKind::Hermes,
                ..spoken.target.clone()
            },
            ..spoken.clone()
        };
        assert_eq!(
            place_wait(&one, Some(&hermes), &mut None, start, cap),
            PlaceWait::Go
        );
        let named = Launch {
            session: Some("docs".into()),
            ..spoken.clone()
        };
        assert_eq!(
            place_wait(&one, Some(&named), &mut None, start, cap),
            PlaceWait::Go
        );
        one.look(
            &mut crate::one_session::Looks::default(),
            Instant::now(),
            Some(format!("{PANE_MACHINE} openclaw")),
            &|| Err::<(Pane, crate::one_session::Place), _>("the daemon is down".to_owned()),
        );
        let elsewhere = Launch {
            target: Target {
                machine_id: "fedcba9876543210fedcba9876543210".into(),
                ..spoken.target.clone()
            },
            ..spoken.clone()
        };
        assert_eq!(
            place_wait(&one, Some(&elsewhere), &mut None, start, cap),
            PlaceWait::Go
        );
        // Held past the queue's wait: it gives up, with no `new`.
        let mut late = None;
        assert_eq!(
            place_wait(&one, Some(&spoken), &mut late, start, cap),
            PlaceWait::Hold
        );
        assert_eq!(
            place_wait(&one, Some(&spoken), &mut late, start + cap, cap),
            PlaceWait::GiveUp
        );
        assert_eq!(pane.opens.load(Ordering::Acquire), 0);
        // The place known and the pane opened: the held task goes in.
        one.open_if_due(&pane, &pane_place());
        assert_eq!(
            place_wait(&one, Some(&spoken), &mut held, start + cap / 2, cap),
            PlaceWait::Go
        );
        assert!(!pane_turn(&one, &[&spoken], None, false));
        assert!(matches!(
            crate::one_session::spoken_launch(&one, &pane, &spoken),
            Some(LaunchOutcome::Joined { .. })
        ));
        assert_eq!(pane.opens.load(Ordering::Acquire), 1);
    }

    /// #8105 (the first builder's (b)): with lamp-update asking, a launch
    /// on OpenClaw is held while its Gateway doesn't answer, at most the
    /// cap, then given up; it goes at once when it answers; another engine,
    /// or lamp-update not asking (the switch off), goes as before.
    #[test]
    fn a_launch_on_openclaw_waits_for_a_cold_gateway_in_the_queue() {
        let launch = |engine: EngineKind| Launch {
            name: "lamp-cold".into(),
            prompt: "p".into(),
            target: Target {
                machine_id: "a".repeat(32),
                project: "~/harnesses/lamp-tasks/lamp".into(),
                engine,
            },
            session: None,
        };
        let openclaw = launch(EngineKind::Openclaw);
        let hermes = launch(EngineKind::Hermes);
        let cap = crate::gateway::COLD_WITHIN;
        let start = Instant::now();
        let mut held = None;
        // The switch off, or another engine: on as before, never held.
        assert_eq!(
            gateway_wait(
                Some(&openclaw),
                crate::gateway::Asking::No,
                || false,
                &mut held,
                start,
                cap
            ),
            PlaceWait::Go
        );
        assert_eq!(
            gateway_wait(
                Some(&hermes),
                crate::gateway::Asking::Yes,
                || false,
                &mut held,
                start,
                cap
            ),
            PlaceWait::Go
        );
        assert!(held.is_none());
        // Cold: held, and still held within the cap.
        assert_eq!(
            gateway_wait(
                Some(&openclaw),
                crate::gateway::Asking::Yes,
                || false,
                &mut held,
                start,
                cap
            ),
            PlaceWait::Hold
        );
        assert_eq!(
            gateway_wait(
                Some(&openclaw),
                crate::gateway::Asking::Yes,
                || false,
                &mut held,
                start + cap / 2,
                cap
            ),
            PlaceWait::Hold
        );
        // It answers: sent at once.
        assert_eq!(
            gateway_wait(
                Some(&openclaw),
                crate::gateway::Asking::Yes,
                || true,
                &mut held,
                start + cap / 2,
                cap
            ),
            PlaceWait::Go
        );
        assert!(held.is_none());
        // Past the cap: given up, and given up again on the next tick until
        // the caller clears `held` (a launch in flight that tick).
        let mut late = None;
        gateway_wait(
            Some(&openclaw),
            crate::gateway::Asking::Yes,
            || false,
            &mut late,
            start,
            cap,
        );
        assert_eq!(
            gateway_wait(
                Some(&openclaw),
                crate::gateway::Asking::Yes,
                || false,
                &mut late,
                start + cap,
                cap
            ),
            PlaceWait::GiveUp
        );
        assert_eq!(
            gateway_wait(
                Some(&openclaw),
                crate::gateway::Asking::Yes,
                || false,
                &mut late,
                start + cap,
                cap
            ),
            PlaceWait::GiveUp
        );
        assert_eq!(cap, Duration::from_secs(480));
    }

    /// #7275: the owner's mark on the daemon gate follows its start due or
    /// in flight, and is let go once neither is: after a start that failed
    /// its last try (no start due again), and when the owner ends, so a
    /// `harness new` caller never waits `DAEMON_GATE_WAIT` on a start that
    /// will not come.
    #[test]
    fn the_owners_daemon_gate_mark_is_let_go_after_the_last_failed_try() {
        use super::{DaemonGate, OwnerGate};
        let shared: &'static DaemonGate = Box::leak(Box::default());
        let mut gate = OwnerGate {
            gate: shared,
            marked: false,
            in_flight: false,
        };
        // Due: marked.
        gate.show(true);
        assert!(shared.busy());
        for last in [false, true] {
            // Its job handed on: no start due, the job in flight.
            gate.in_flight = true;
            gate.show(true);
            gate.show(false);
            assert!(shared.busy());
            // It failed: due again later while tries are left, else none.
            gate.in_flight = false;
            gate.show(!last);
            assert_eq!(shared.busy(), !last);
        }
        assert!(shared.wait(std::time::Duration::ZERO));
        // Marked again, and let go when the owner ends.
        gate.show(true);
        assert!(shared.busy());
        drop(gate);
        assert!(!shared.busy());
    }

    /// A store with one spoken OpenClaw task for the lamp, prepared and
    /// confirmed at 0 ms on the boot clock (#8601).
    fn queued_for_the_lamp(root: &Path) -> (Engine<Store>, u64) {
        let (engine, ids) = queued_many_for_the_lamp(root, 1);
        (engine, ids[0])
    }

    /// [`queued_for_the_lamp`] with `count` tasks, each prepared and
    /// confirmed at 0 ms, queued in that order.
    fn queued_many_for_the_lamp(root: &Path, count: usize) -> (Engine<Store>, Vec<u64>) {
        use crate::protocol::Guard;
        let targets = BTreeMap::from([(
            LAMP_TARGET.to_owned(),
            Target {
                machine_id: PANE_MACHINE.into(),
                project: "lamp".into(),
                engine: EngineKind::Openclaw,
            },
        )]);
        let mut engine = Engine::open(
            Store::open(&root.join("private")).unwrap(),
            targets,
            &"1".repeat(32),
            &"2".repeat(32),
            &boot(0),
        )
        .unwrap();
        let guard = |engine: &Engine<Store>, what: &str| Guard {
            store_id: engine.store_id().into(),
            revision: engine.revision(),
            request_id: format!("{what}-{}", engine.revision()),
        };
        let mut ids = Vec::new();
        for at in 0..count {
            let text = if at == 0 {
                "What's on my calendar?".to_owned()
            } else {
                format!("What's on my calendar, part {at}?")
            };
            let prepared = engine
                .handle(
                    &Request::Prepare {
                        guard: guard(&engine, "prepare"),
                        text,
                        target: LAMP_TARGET.into(),
                        session: None,
                        no_news: false,
                        engine: None,
                    },
                    &boot(0),
                    false,
                )
                .unwrap();
            let id = prepared["id"].as_u64().unwrap();
            let confirm = Request::Confirm {
                guard: guard(&engine, "confirm"),
                id,
                prepared_digest: prepared["prepared_digest"].as_str().unwrap().into(),
                session_id: engine.session_id().into(),
            };
            engine.handle(&confirm, &boot(0), true).unwrap();
            ids.push(id);
        }
        (engine, ids)
    }

    fn boot(monotonic_ms: u64) -> ClockSample {
        ClockSample {
            boot_id: "test-boot".into(),
            monotonic_ms,
        }
    }

    /// The task's dispatch state and code, as the voice reads them.
    fn dispatch_of(engine: &mut Engine<Store>, id: u64, at: u64) -> (String, Option<String>) {
        let got = engine
            .handle(&Request::GetTask { id }, &boot(at), true)
            .unwrap();
        let dispatch = &got["task"]["dispatch"];
        (
            dispatch["state"].as_str().unwrap().to_owned(),
            dispatch["code"].as_str().map(str::to_owned),
        )
    }

    /// The owner loop's round for a held launch, once a second from the yes
    /// for `seconds` (`serve_with_adapter`'s order): the store's tick, the
    /// hold's answer for that second, and on a give-up the launch ended
    /// `not_sent` with `code`. The second a launch was begun and the hold's
    /// answer then, and how many launches were ended `not_sent`.
    fn hold_each_second(
        engine: &mut Engine<Store>,
        mut hold: impl FnMut(Option<&Launch>, u64) -> PlaceWait,
        code: &str,
        seconds: u64,
    ) -> (Option<(u64, PlaceWait)>, usize) {
        let mut ended = 0;
        let mut begun = None;
        for second in 0..=seconds {
            let now = boot(second * 1000);
            engine.tick(&now).unwrap();
            let next = engine.queued_launches().first().map(|l| (*l).clone());
            let answer = hold(next.as_ref(), second);
            if answer == PlaceWait::Hold {
                continue;
            }
            if let Some(job) = engine.begin_launch(&now).unwrap() {
                if answer == PlaceWait::GiveUp {
                    let outcome = LaunchOutcome::NotSent { code: code.into() };
                    engine.finish_launch(job.task_id, outcome, &now).unwrap();
                    ended += 1;
                }
                begun.get_or_insert((second, answer));
            }
        }
        (begun, ended)
    }

    /// #8601: a task held for OpenClaw's Gateway cold-starting lives as long
    /// as the hold. One serving after 200 s (220-241 s on lamp-e82d, about
    /// 220 s on lamp-ee17) is handed over then, never `expired` unheard at
    /// [`crate::engine::CONFIRM_MS`] as on 16031. One that never serves is
    /// given up at [`crate::gateway::COLD_WITHIN`]: `not_sent`
    /// `openclaw_gateway_not_ready` once, the not-ready line's code.
    #[test]
    fn a_task_held_for_a_cold_gateway_runs_once_it_serves_or_is_told_not_ready_once() {
        let start = Instant::now();
        let at = |second: u64| start + Duration::from_secs(second);
        for serves_at in [200, 241] {
            let root = tempfile::tempdir().unwrap();
            let (mut engine, id) = queued_for_the_lamp(root.path());
            let mut held = None;
            let (begun, ended) = hold_each_second(
                &mut engine,
                |next, second| {
                    gateway_wait(
                        next,
                        crate::gateway::Asking::Yes,
                        || second >= serves_at,
                        &mut held,
                        at(second),
                        crate::gateway::COLD_WITHIN,
                    )
                },
                crate::gateway::NOT_READY,
                serves_at + 10,
            );
            assert_eq!(begun, Some((serves_at, PlaceWait::Go)), "{serves_at} s");
            assert_eq!(ended, 0);
            assert_eq!(
                dispatch_of(&mut engine, id, serves_at * 1000 + 10_000),
                ("attempting".to_owned(), None),
                "handed over, not expired"
            );
        }
        let root = tempfile::tempdir().unwrap();
        let (mut engine, id) = queued_for_the_lamp(root.path());
        let mut held = None;
        let cold = crate::gateway::COLD_WITHIN.as_secs();
        let (begun, ended) = hold_each_second(
            &mut engine,
            |next, second| {
                gateway_wait(
                    next,
                    crate::gateway::Asking::Yes,
                    || false,
                    &mut held,
                    at(second),
                    crate::gateway::COLD_WITHIN,
                )
            },
            crate::gateway::NOT_READY,
            cold + 120,
        );
        assert_eq!(begun, Some((cold, PlaceWait::GiveUp)));
        assert_eq!(ended, 1, "told once");
        assert_eq!(
            dispatch_of(&mut engine, id, (cold + 120) * 1000),
            (
                "not_sent".to_owned(),
                Some(crate::gateway::NOT_READY.to_owned())
            )
        );
    }

    /// #8601 (El's P2 on #8666): four OpenClaw tasks queued behind a Gateway
    /// that never answers. Only the head is held, each its own
    /// [`crate::gateway::COLD_WITHIN`], so the first three are given up
    /// `not_sent` `openclaw_gateway_not_ready` and the fourth passes its
    /// queued life ([`crate::engine::QUEUED_MS`]) and ends `invalidated`
    /// `expired`, said yes to. Each ends once, none left queued; task news
    /// tells each once (`lamp_voice::task_news`'s
    /// `an_expired_hand_over_said_yes_to_is_told_once`).
    #[test]
    fn four_tasks_behind_a_gateway_that_never_answers_each_end_once() {
        let root = tempfile::tempdir().unwrap();
        let (mut engine, ids) = queued_many_for_the_lamp(root.path(), 4);
        let start = Instant::now();
        let mut held = None;
        let mut ended = std::collections::BTreeMap::new();
        let end = crate::engine::QUEUED_MS / 1000 + 600;
        for second in 0..=end {
            let now = boot(second * 1000);
            engine.tick(&now).unwrap();
            let next = engine.queued_launches().first().map(|l| (*l).clone());
            let answer = gateway_wait(
                next.as_ref(),
                crate::gateway::Asking::Yes,
                || false,
                &mut held,
                start + Duration::from_secs(second),
                crate::gateway::COLD_WITHIN,
            );
            if answer == PlaceWait::GiveUp
                && let Some(job) = engine.begin_launch(&now).unwrap()
            {
                held = None;
                let outcome = LaunchOutcome::NotSent {
                    code: crate::gateway::NOT_READY.into(),
                };
                engine.finish_launch(job.task_id, outcome, &now).unwrap();
            }
            for id in &ids {
                if !ended.contains_key(id) {
                    let (state, code) = dispatch_of(&mut engine, *id, second * 1000);
                    if state != "queued" {
                        ended.insert(*id, (state, code, second));
                    }
                }
            }
        }
        let cold = crate::gateway::COLD_WITHIN.as_secs();
        let not_ready = Some(crate::gateway::NOT_READY.to_owned());
        for (at, id) in ids.iter().take(3).enumerate() {
            let at = at as u64 + 1;
            assert_eq!(
                ended[id],
                // Each next hold starts on the round after a give-up.
                ("not_sent".to_owned(), not_ready.clone(), cold * at + at - 1),
                "task {id}"
            );
        }
        assert_eq!(
            ended[&ids[3]],
            (
                "invalidated".to_owned(),
                Some("expired".to_owned()),
                crate::engine::QUEUED_MS / 1000
            ),
            "the fourth passes its queued life"
        );
        let got = engine
            .handle(&Request::GetTask { id: ids[3] }, &boot(end * 1000), true)
            .unwrap();
        assert!(
            !got["task"]["dispatch"]["confirmed"].is_null(),
            "said yes to"
        );
    }

    /// #8601 (El's second case on #8666, `LAMP_TASKS_ONE_SESSION` on): two
    /// OpenClaw tasks held while the lamp's place is not known, known just
    /// inside [`crate::one_session::QUEUE_WAIT`], then a Gateway that never
    /// answers. The head waits its [`crate::gateway::COLD_WITHIN`] and is
    /// given up `not_sent`; the second then starts its own and passes its
    /// queued life at about 30 min, `invalidated` `expired`, said yes to,
    /// which task news tells once.
    #[test]
    fn two_tasks_held_for_the_place_then_a_cold_gateway_each_end_once() {
        let root = tempfile::tempdir().unwrap();
        let (mut engine, ids) = queued_many_for_the_lamp(root.path(), 2);
        let one = lamp_one();
        let pane = Pane::default();
        let start = Instant::now();
        let at = |second: u64| start + Duration::from_secs(second);
        let known = crate::one_session::QUEUE_WAIT.as_secs() - 1;
        let (mut place_held, mut gateway_held) = (None, None);
        let mut ended = std::collections::BTreeMap::new();
        let end = crate::engine::QUEUED_MS / 1000 + 600;
        for second in 0..=end {
            let now = boot(second * 1000);
            if second == known {
                one.open_if_due(&pane, &pane_place());
            }
            engine.tick(&now).unwrap();
            let next = engine.queued_launches().first().map(|l| (*l).clone());
            let place = place_wait(
                &one,
                next.as_ref(),
                &mut place_held,
                at(second),
                crate::one_session::QUEUE_WAIT,
            );
            let gateway = if place == PlaceWait::Go {
                gateway_wait(
                    next.as_ref(),
                    crate::gateway::Asking::Yes,
                    || false,
                    &mut gateway_held,
                    at(second),
                    crate::gateway::COLD_WITHIN,
                )
            } else {
                PlaceWait::Go
            };
            let code = match (place, gateway) {
                (PlaceWait::GiveUp, _) => Some("busy"),
                (_, PlaceWait::GiveUp) => Some(crate::gateway::NOT_READY),
                _ => None,
            };
            if let Some(code) = code
                && let Some(job) = engine.begin_launch(&now).unwrap()
            {
                gateway_held = None;
                let outcome = LaunchOutcome::NotSent { code: code.into() };
                engine.finish_launch(job.task_id, outcome, &now).unwrap();
            }
            for id in &ids {
                if !ended.contains_key(id) {
                    let (state, code) = dispatch_of(&mut engine, *id, second * 1000);
                    if state != "queued" {
                        ended.insert(*id, (state, code, second));
                    }
                }
            }
        }
        let cold = crate::gateway::COLD_WITHIN.as_secs();
        assert_eq!(
            ended[&ids[0]],
            (
                "not_sent".to_owned(),
                Some(crate::gateway::NOT_READY.to_owned()),
                known + cold
            )
        );
        assert_eq!(
            ended[&ids[1]],
            (
                "invalidated".to_owned(),
                Some("expired".to_owned()),
                crate::engine::QUEUED_MS / 1000
            ),
            "the second passes its queued life"
        );
    }

    /// #8601: the same for a task held until the lamp's place is known
    /// (`place_wait`, [`crate::one_session::QUEUE_WAIT`]): known after 200 s
    /// it goes on; never known, it is given up `busy` once at the wait's
    /// end, never `expired` unheard.
    #[test]
    fn a_task_held_for_the_lamps_place_goes_on_once_known_or_is_told_busy_once() {
        let start = Instant::now();
        let at = |second: u64| start + Duration::from_secs(second);
        let wait = crate::one_session::QUEUE_WAIT;
        let root = tempfile::tempdir().unwrap();
        let (mut engine, id) = queued_for_the_lamp(root.path());
        let one = lamp_one();
        let pane = Pane::default();
        let mut held = None;
        let (begun, ended) = hold_each_second(
            &mut engine,
            |next, second| {
                if second == 200 {
                    one.open_if_due(&pane, &pane_place());
                }
                place_wait(&one, next, &mut held, at(second), wait)
            },
            "busy",
            210,
        );
        assert_eq!(begun, Some((200, PlaceWait::Go)));
        assert_eq!(ended, 0);
        assert_eq!(
            dispatch_of(&mut engine, id, 210_000),
            ("attempting".to_owned(), None)
        );
        let root = tempfile::tempdir().unwrap();
        let (mut engine, id) = queued_for_the_lamp(root.path());
        let one = lamp_one();
        let mut held = None;
        let end = wait.as_secs();
        let (begun, ended) = hold_each_second(
            &mut engine,
            |next, second| place_wait(&one, next, &mut held, at(second), wait),
            "busy",
            end + 60,
        );
        assert_eq!(begun, Some((end, PlaceWait::GiveUp)));
        assert_eq!(ended, 1, "told once");
        assert_eq!(
            dispatch_of(&mut engine, id, (end + 60) * 1000),
            ("not_sent".to_owned(), Some("busy".to_owned()))
        );
    }

    /// #8601: a task's queued life covers the longest the runtime holds a
    /// launch in the queue (the place, then the Gateway, after a yes within
    /// the confirm bound), with a margin, so a hold always ends it in words.
    #[test]
    fn a_queued_tasks_life_covers_the_runtimes_holds() {
        let holds = crate::engine::CONFIRM_MS
            + crate::one_session::QUEUE_WAIT.as_millis() as u64
            + crate::gateway::COLD_WITHIN.as_millis() as u64;
        assert!(crate::engine::QUEUED_MS >= holds + 60_000);
    }
}
