//! Programs a developer deploys onto the lamp (the kit's "Deploy", 2 Dec):
//! `apps/deploy`, `apps/start`, `apps/stop`, `apps/remove` and `apps/list`.
//!
//! An app is a folder `<apps>/<name>/` (`/var/lib/pai-bridge/apps` unless
//! `PAI_BRIDGE_APPS` or `--apps` says, made 0700 on first use) of the files
//! it was deployed with, and `.lamp-app.json`, the bridge's note of its entry,
//! whether it was stopped or finished, and when it restarts. It runs as the
//! bridge's own user: `python3 -I -u`, in its folder, with
//! `ROBOT=127.0.0.1:<port>` and `PAI_APP=<name>`, its own
//! folder and then the lamp library first on its path (the library and its
//! `websockets` built into the bridge, unpacked into `<apps>/.python` at
//! start). `-I` leaves out every `PYTHON*` variable, `PYTHONPATH` too, and
//! the app's own folder, so a short bootstrap puts the two folders on
//! `sys.path` and runs the entry as `__main__`.
//!
//! With [`AppsConfig::namespaces`] (the product's unit: `--app-namespaces`)
//! each app runs in a user, mount and PID namespace of its own, with its own
//! `/proc` (util-linux's `unshare`, [`NAMESPACE_FLAGS`], as the lamp's agents
//! are started): its ids mapped to themselves, so it reaches the bridge, the
//! network and its own folder as before, and its `/proc` lists only its own
//! processes. The bootstrap, the namespace's first process there, runs the
//! program as its child, passes each stopping signal on to it, takes back
//! every process left to it, and ends with the program's code, or 128 + N
//! for a program ended by signal N, which the bridge tells as that signal.
//!
//! Each app is supervised: started again after a failure (an exit code other
//! than 0, a signal) after 1 s, doubling to 30 s (back to 1 s after a run of
//! 30 s or more). One that exits 0 has done its work: it is `finished`, not
//! started again until `apps/start` or a redeploy, unless it was deployed
//! with `restart: "always"`, which starts it again after any exit. It runs in a process
//! group of its own, and however it ends, all of the group ends with it: a
//! stop, a removal, a redeploy or its own exit sends the group SIGTERM and,
//! 2 s later, SIGKILL to what is left, and the app counts as stopped only
//! once none of the group is left (a process that leaves the group, by
//! `setsid`, is its own). Each line it writes, and a line as it starts, ends
//! and waits to start again, go out on the bridge-made `event` channel
//! `apps/<name>/log` as `{stream, line, ts}` (`stream` `stdout`, `stderr` or
//! `bridge`, `ts` seconds since 1970); its last 200 are kept for
//! `apps/logs`. When the bridge starts, every deployed app neither stopped by
//! `apps/stop` nor finished starts again.
//!
//! Each running app has a pidfile, `<apps>/.run/<name>.pid`: its pid, its
//! process's start time and the system's boot. A bridge killed outright
//! (SIGKILL) leaves its apps running; the next one ends what is left of each
//! app's group before anything else of the app, whether the app is to run
//! or was stopped: while that pid is still that process, or no process at
//! all (its descendants live on in the group, and no new process is given
//! the id of a group that is left), never a group a later process with the
//! pid leads, and nothing of an earlier boot.
//!
//! A deploy writes the new version beside the app's folder
//! (`.deploying-<name>`, its note last), stops the old version, puts it
//! aside whole (`.replaced-<name>`), moves the new one into its place, and
//! only then deletes the old one. Cut anywhere, the next bridge finds one
//! whole version (`reconcile`): the new one once the old one was aside, else
//! the old. The app's log channel and its kept lines go on across a
//! redeploy, so whoever listens hears the new version.
use crate::{Shared, feeds::Frame};
use base64::Engine as _;
use rustix::process::Pid;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Component, Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt as _, BufReader},
    process::{Child, Command},
    sync::{Semaphore, broadcast, oneshot, watch},
    task::{JoinHandle, JoinSet},
};

/// Where apps live unless `PAI_BRIDGE_APPS` or `--apps` says (the kit's
/// unit gives the bridge `StateDirectory=pai-bridge`, #9438).
pub const DEFAULT_ROOT: &str = "/var/lib/pai-bridge/apps";
/// The environment's say over the folder.
pub const ROOT_ENVIRONMENT: &str = "PAI_BRIDGE_APPS";
/// The most an app's files may be, decoded.
pub const MOST_BYTES: usize = 5 * 1024 * 1024;
/// The bridge's note in an app's folder: never one of the app's own files.
const NOTE: &str = ".lamp-app.json";
/// `restart` in a deploy and the note: started again after any exit.
const ALWAYS: &str = "always";
/// `restart` in a deploy and the note: started again only after a failure,
/// the default.
const ON_FAILURE: &str = "on-failure";
/// Where the lamp library is unpacked, inside the apps' folder.
const LIBRARY: &str = ".python";
/// Where each running app's pidfile is, inside the apps' folder:
/// `<name>.pid`, its process's id, start time and boot.
const PIDS: &str = ".run";
/// A deploy's new version, written beside the app's folder:
/// `.deploying-<name>`, whole once its note, written last, is in it.
const STAGED: &str = ".deploying-";
/// The version a deploy replaces, put aside whole until the new one is in
/// its place: `.replaced-<name>`.
const REPLACED: &str = ".replaced-";
/// A removed app's folder, renamed aside to be deleted: `.removing-<name>`.
const REMOVING: &str = ".removing-";
/// Why a deploy fails without the library built in.
pub const NO_LIBRARY: &str = "the lamp library isn't built into this bridge";
/// Restarts wait this long first, doubling to the most.
const FIRST_WAIT: Duration = Duration::from_secs(1);
const MOST_WAIT: Duration = Duration::from_secs(30);
/// A run this long sets the wait back to the first.
const RAN_WELL: Duration = Duration::from_secs(30);
/// How long an app's process group has to end after SIGTERM before SIGKILL.
const END_WITHIN: Duration = Duration::from_secs(2);
/// How long it has, after SIGKILL, until none of it is left.
const GONE_WITHIN: Duration = Duration::from_secs(1);
/// How often a group that outlived that is tried again.
const RETRY: Duration = Duration::from_secs(2);
/// How long an ended app's lines have to come in before its readers end.
const DRAIN_WITHIN: Duration = Duration::from_millis(500);
/// The longest log line sent whole; a longer one is cut.
const MOST_LINE: usize = 16 * 1024;
/// Log lines held for a client that reads slowly.
const QUEUED: usize = 1024;
/// The last lines each app keeps for `apps/logs`.
const KEPT_LINES: usize = 200;
/// Runs the entry as `__main__` with the app's folder and the library first
/// on the path (`-I` ignores `PYTHONPATH` and leaves the app's folder off):
/// the launch the library's own tests run (first/kit-python's HANDOFF). The
/// folders and the entry come as arguments, never inside the code. As the
/// first process of a PID namespace (pid 1, [`AppsConfig::namespaces`]),
/// which the kernel spares every signal it has no handler for, it runs the
/// program as its child instead: SIGTERM then ends the program as anywhere.
const BOOT: &str = "\
import os, runpy, signal, sys
app, lib, entry = sys.argv[1:4]
if os.getpid() == 1:
    child = os.fork()
    if child:
        def forward(sig, frame):
            try:
                os.kill(child, sig)
            except ProcessLookupError:
                pass
        for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP, signal.SIGQUIT, signal.SIGUSR1, signal.SIGUSR2):
            signal.signal(sig, forward)
        while True:
            pid, status = os.wait()
            if pid == child:
                code = os.waitstatus_to_exitcode(status)
                os._exit(code if code >= 0 else 128 - code)
sys.argv = [entry]
sys.path[:0] = [app, lib]
runpy.run_path(entry, run_name='__main__')
";
/// util-linux's `unshare`, as the lamp's agents are started (lamp-update's
/// `openclaw_install::NS_FLAGS`).
const UNSHARE: &str = "/usr/bin/unshare";
/// An app's own namespaces ([`AppsConfig::namespaces`]): a user namespace
/// with its own ids mapped to themselves (no capability once it runs), a
/// mount namespace with its own `/proc`, and a PID namespace whose first
/// process is the bootstrap; `unshare` stays its parent (`--kill-child`:
/// killing `unshare`, which the bridge's group kill does, ends it all).
pub const NAMESPACE_FLAGS: [&str; 8] = [
    "--map-current-user",
    "--mount",
    "--pid",
    "--fork",
    "--kill-child",
    "--mount-proc",
    "--propagation",
    "private",
];

/// The lamp library's files, built in from `sdk/python` (`build.rs`).
mod built {
    include!(concat!(env!("OUT_DIR"), "/python_files.rs"));
}

/// The lamp library built into this binary: each file's path under the
/// library's folder (`pai/…`, `websockets/…`) and its bytes.
pub fn built_library() -> Vec<(String, Vec<u8>)> {
    built::FILES
        .iter()
        .map(|(name, bytes)| ((*name).to_owned(), bytes.to_vec()))
        .collect()
}

/// Where apps run, and with what.
#[derive(Clone, Debug)]
pub struct AppsConfig {
    pub root: PathBuf,
    /// The interpreter: `python3` on the path unless said.
    pub python: String,
    /// The lamp library's files, unpacked at start; none, and nothing can be
    /// deployed.
    pub library: Vec<(String, Vec<u8>)>,
    /// The library's `pyproject.toml`, which names its distribution and its
    /// version (`crate::version`).
    pub pyproject: Option<Vec<u8>>,
    /// Each app in a user, mount and PID namespace of its own, with its own
    /// `/proc` ([`NAMESPACE_FLAGS`]): on in the product's unit
    /// (`--app-namespaces`); off, an app runs as the bridge's own child, as
    /// on a desktop. On, an app that can't be put in them doesn't start.
    pub namespaces: bool,
}

impl Default for AppsConfig {
    fn default() -> Self {
        Self {
            root: PathBuf::from(DEFAULT_ROOT),
            python: "python3".into(),
            library: built_library(),
            pyproject: built::PYPROJECT.map(<[u8]>::to_vec),
            namespaces: false,
        }
    }
}

/// One app as `apps/list` tells it.
#[derive(Clone, Debug, Default)]
struct Status {
    state: &'static str,
    pid: Option<u32>,
    /// When the running process started, seconds since 1970.
    started: Option<f64>,
    restarts: u64,
    last_exit: Option<Value>,
    /// Why the app is `stopping` until some of its process group, which
    /// outlived SIGKILL, has ended: until then nothing more of it starts,
    /// and a stop, a start, a redeploy and a removal fail saying so.
    stuck: Option<String>,
}

/// An app's lines: to every client listening now, and its last
/// [`KEPT_LINES`] for `apps/logs`. One for the app's name for as long as it
/// is deployed, a redeploy's new version too.
struct Log {
    sender: broadcast::Sender<Arc<Frame>>,
    kept: Mutex<std::collections::VecDeque<Value>>,
}

impl Log {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            sender: broadcast::channel(QUEUED).0,
            kept: Mutex::new(std::collections::VecDeque::new()),
        })
    }
}

struct App {
    wanted: watch::Sender<bool>,
    status: Arc<Mutex<Status>>,
    log: Arc<Log>,
    supervisor: JoinHandle<()>,
}

pub struct Apps {
    apps: Mutex<BTreeMap<String, App>>,
    /// Deploys and removals one at a time.
    changing: tokio::sync::Mutex<()>,
    /// The apps calls under way (`deploy`, `start`, `stop`, `remove`), the
    /// bridge's own: each runs to its end, its caller there or gone, until
    /// the bridge stops ([`Apps::stop_all`]).
    jobs: Mutex<JoinSet<()>>,
    /// Places for them: [`MOST_JOBS`] at once, the bridge's whole.
    admitted: Arc<Semaphore>,
    /// The bridge is stopping: no apps call is taken, and no app is started.
    closing: AtomicBool,
}

impl Default for Apps {
    fn default() -> Self {
        Self {
            apps: Mutex::default(),
            changing: tokio::sync::Mutex::default(),
            jobs: Mutex::default(),
            admitted: Arc::new(Semaphore::new(MOST_JOBS)),
            closing: AtomicBool::new(false),
        }
    }
}

/// The most apps calls that change something (`deploy`, `start`, `stop`,
/// `remove`) under way at once, the bridge's whole, every client's together:
/// they run one at a time in the order they came; one past these is refused.
pub const MOST_JOBS: usize = 8;
/// How long the bridge's stop waits for the apps calls under way to end
/// before it ends them.
const JOBS_END_WITHIN: Duration = Duration::from_secs(1);
/// Why an apps call is not taken while the bridge stops.
const STOPPING: &str = "the bridge is stopping";

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_s() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64())
}

/// The log channel of the app `name`.
pub fn log_topic(name: &str) -> String {
    format!("apps/{name}/log")
}

/// The app's name from its log channel's topic.
pub fn name_of_log(topic: &str) -> Option<&str> {
    topic.strip_prefix("apps/")?.strip_suffix("/log")
}

fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// A file's path in an app: relative, of plain parts, never `..`.
fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && !path.contains('\0')
        && !path.contains('\\')
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        && path != NOTE
}

fn status_json(name: &str, status: &Status) -> Value {
    json!({
        "name": name,
        "state": status.state,
        "pid": status.pid,
        "started": status.started,
        "restarts": status.restarts,
        "last_exit": status.last_exit,
    })
}

/// What the bridge keeps of a deployed app in its folder ([`NOTE`]).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Note {
    /// The file it runs.
    entry: String,
    /// Stopped by `apps/stop`: not started, at the bridge's start or
    /// otherwise, until `apps/start`.
    stopped: bool,
    /// Ended with exit 0, its work done, not to start again after it
    /// (`restart` not `always`): not started, at the bridge's start or
    /// otherwise, until `apps/start` or a redeploy.
    finished: bool,
    /// Deployed with `restart: "always"`: started again after any exit, as
    /// a program that should keep running is; else only after a failure (a
    /// code other than 0, a signal).
    always: bool,
}

impl Note {
    fn new(entry: &str, always: bool) -> Self {
        Self {
            entry: entry.to_owned(),
            stopped: false,
            finished: false,
            always,
        }
    }
}

/// What a folder of an app's version holds, as far as it can be told.
#[derive(Debug)]
enum Version {
    /// Its note reads, and names its entry: a whole version (the note is
    /// written last, whole or not at all).
    Whole(Note),
    /// No folder, or a folder with no note: a version never finished.
    Unfinished,
    /// What it holds could not be told: reading its note or the folder
    /// failed for another reason than its not being there (unreadable, say),
    /// or the note does not read as one. Never taken for unfinished.
    Unknown(String),
}

/// What `folder` holds ([`Version`]).
fn inspect(folder: &Path) -> Version {
    let path = folder.join(NOTE);
    match fs::read(&path) {
        Ok(bytes) => parse_note(&bytes).map_or_else(
            || Version::Unknown(format!("{} is not a note it can read", path.display())),
            Version::Whole,
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => match presence(folder) {
            Ok(_) => Version::Unfinished,
            Err(error) => Version::Unknown(format!("{}: {error}", folder.display())),
        },
        Err(error) => Version::Unknown(format!("{}: {error}", path.display())),
    }
}

/// Whether `path` is there; an error other than its not being there, as it is.
fn presence(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// A note, as [`write_note`] writes it; one an earlier bridge wrote has no
/// `finished` or `restart`, and restarts only after a failure.
fn parse_note(bytes: &[u8]) -> Option<Note> {
    let note: Value = serde_json::from_slice(bytes).ok()?;
    let flag = |key: &str| note.get(key).and_then(Value::as_bool).unwrap_or(false);
    Some(Note {
        entry: note.get("entry")?.as_str()?.to_owned(),
        stopped: flag("stopped"),
        finished: flag("finished"),
        always: note.get("restart").and_then(Value::as_str) == Some(ALWAYS),
    })
}

/// The bridge's note in an app's folder, when it is a whole version.
fn read_note(folder: &Path) -> Option<Note> {
    match inspect(folder) {
        Version::Whole(note) => Some(note),
        Version::Unfinished | Version::Unknown(_) => None,
    }
}

/// The note of the deployed app `name`, or why there is none to go by.
fn note_of(folder: &Path, name: &str) -> Result<Note, String> {
    match inspect(folder) {
        Version::Whole(note) => Ok(note),
        Version::Unfinished => Err(format!("no app {name} is deployed")),
        Version::Unknown(why) => Err(format!("{name} can't be read: {why}")),
    }
}

fn write_note(folder: &Path, note: &Note) -> io::Result<()> {
    let writing = folder.join(format!("{NOTE}.new"));
    let restart = if note.always { ALWAYS } else { ON_FAILURE };
    let text = json!({
        "entry": note.entry,
        "stopped": note.stopped,
        "finished": note.finished,
        "restart": restart,
    });
    fs::write(&writing, text.to_string())?;
    fs::rename(writing, folder.join(NOTE))
}

/// The app `name`, whose run `status` says began at `began`, finished: so
/// said in its note, so the bridge's next start leaves it finished too. On
/// a task of its own, once no deploy, start, stop or removal is changing the
/// app's folder (one waits for this app's supervisor, which never waits for
/// this), and only while it is still that registration and that run with
/// its note as that run left it: a stop, a start or a redeploy since says
/// what is to be instead.
fn note_finished(
    shared: &Arc<Shared>,
    name: &str,
    note: &Note,
    status: &Arc<Mutex<Status>>,
    began: Option<f64>,
) {
    let (shared, name, status) = (shared.clone(), name.to_owned(), status.clone());
    let ran = Note {
        stopped: false,
        finished: false,
        ..note.clone()
    };
    tokio::spawn(async move {
        let _changing = shared.apps.changing.lock().await;
        let same = lock(&shared.apps.apps)
            .get(&name)
            .is_some_and(|app| Arc::ptr_eq(&app.status, &status));
        if !same || lock(&status).started != began {
            return;
        }
        let folder = shared.config.apps.root.join(&name);
        if read_note(&folder).as_ref() != Some(&ran) {
            return;
        }
        let finished = Note {
            finished: true,
            ..ran
        };
        if let Err(error) = write_note(&folder, &finished) {
            eprintln!("pai-bridge: app {name} not noted as finished: {error}");
        }
    });
}

/// The apps' folder, made 0700 if it is not there.
fn make_root(root: &Path) -> io::Result<()> {
    if root.is_dir() {
        return Ok(());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(root)?;
    fs::set_permissions(root, fs::Permissions::from_mode(0o700))
}

impl Apps {
    /// At the bridge's start: a deploy or removal a killed bridge cut short
    /// finished or undone, the library unpacked, and every deployed app
    /// registered, started again unless it was stopped (what a killed bridge
    /// left of it ended first either way, `supervise`).
    pub fn start_all(shared: &Arc<Shared>) {
        let config = &shared.config.apps;
        if !config.root.is_dir() {
            return;
        }
        reconcile(&config.root);
        if let Err(error) = unpack(config) {
            eprintln!("pai-bridge: the lamp library could not be unpacked: {error}");
        }
        let Ok(entries) = fs::read_dir(&config.root) else {
            return;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| valid_name(name))
            .collect();
        names.sort();
        for name in names {
            match inspect(&config.root.join(&name)) {
                Version::Whole(note) => {
                    shared
                        .apps
                        .register(shared, &name, &note, !note.stopped, None);
                }
                Version::Unfinished => {}
                Version::Unknown(why) => {
                    eprintln!("pai-bridge: app {name} is not started: {why}");
                }
            }
        }
    }

    /// Stop every app, at the bridge's end: no apps call is taken from now
    /// on, those under way end (each at a safe point, or ended after
    /// [`JOBS_END_WITHIN`]), and only then is every app stopped, so none can
    /// start after this returns.
    pub async fn stop_all(&self) {
        self.closing.store(true, Ordering::SeqCst);
        let until = Instant::now() + JOBS_END_WITHIN;
        loop {
            {
                let mut jobs = lock(&self.jobs);
                while jobs.try_join_next().is_some() {}
                if jobs.is_empty() || Instant::now() >= until {
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let mut jobs = std::mem::take(&mut *lock(&self.jobs));
        jobs.shutdown().await;
        let apps: Vec<(watch::Sender<bool>, Arc<Mutex<Status>>)> = lock(&self.apps)
            .values()
            .map(|app| (app.wanted.clone(), app.status.clone()))
            .collect();
        for (wanted, _) in &apps {
            wanted.send_replace(false);
        }
        let until = Instant::now() + END_WITHIN + GONE_WITHIN + Duration::from_secs(1);
        while Instant::now() < until && apps.iter().any(|(_, status)| lock(status).pid.is_some()) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The log sender of the app `name`, for a client that subscribes.
    pub fn log(&self, name: &str) -> Option<broadcast::Receiver<Arc<Frame>>> {
        lock(&self.apps)
            .get(name)
            .map(|app| app.log.sender.subscribe())
    }

    /// The app's supervisor, made if it is not there (with `log`, a version
    /// it replaces's, so its listeners go on hearing it), running if `run`.
    fn register(
        &self,
        shared: &Arc<Shared>,
        name: &str,
        note: &Note,
        run: bool,
        log: Option<Arc<Log>>,
    ) {
        let mut apps = lock(&self.apps);
        // Never once the bridge stops: its last look at the apps (`stop_all`)
        // is under this same lock, after `closing` was set.
        if self.closing.load(Ordering::SeqCst) {
            return;
        }
        if let Some(app) = apps.get(name) {
            let mut status = lock(&app.status);
            if run
                && (!*app.wanted.borrow() || status.state == "finished")
                && status.state != "stopping"
            {
                status.state = "starting";
            }
            drop(status);
            app.wanted.send_replace(run);
            return;
        }
        let (wanted, watching) = watch::channel(run);
        let status = Arc::new(Mutex::new(Status {
            state: match (run, note.finished) {
                (true, true) => "finished",
                (true, false) => "starting",
                (false, _) => "stopped",
            },
            ..Status::default()
        }));
        let log = log.unwrap_or_else(Log::new);
        let supervisor = tokio::spawn(supervise(
            shared.clone(),
            name.to_owned(),
            note.clone(),
            watching,
            status.clone(),
            log.clone(),
        ));
        apps.insert(
            name.to_owned(),
            App {
                wanted,
                status,
                log,
                supervisor,
            },
        );
        drop(apps);
        shared.add_log_channel(&log_topic(name));
    }

    /// Wait, at most 5 s, until the app `name` runs, or has ended or failed
    /// to start: what deploy and start answer then is so.
    async fn settled(&self, name: &str) {
        let status = lock(&self.apps).get(name).map(|app| app.status.clone());
        let Some(status) = status else {
            return;
        };
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            {
                let status = lock(&status);
                if !matches!(status.state, "starting" | "stopping") || status.stuck.is_some() {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Why the app `name` is stuck `stopping`, if it is.
    fn stuck(&self, name: &str) -> Option<String> {
        lock(&self.apps)
            .get(name)
            .and_then(|app| lock(&app.status).stuck.clone())
    }

    fn status(&self, name: &str) -> Option<Value> {
        lock(&self.apps)
            .get(name)
            .map(|app| status_json(name, &lock(&app.status)))
    }

    /// Wait until the app, told to stop, is `stopped`: its process ended, all
    /// of its group, and what a killed bridge left of it. Not stopped (some
    /// of its group outlived SIGKILL, or the time a stop takes went by), why:
    /// the app stays `stopping`, and its supervisor goes on ending it.
    async fn ended(&self, name: &str) -> Result<(), String> {
        let status = lock(&self.apps).get(name).map(|app| app.status.clone());
        let Some(status) = status else {
            return Ok(());
        };
        let until = Instant::now() + END_WITHIN + GONE_WITHIN + Duration::from_secs(2);
        loop {
            {
                let status = lock(&status);
                if status.pid.is_none() && status.state == "stopped" {
                    return Ok(());
                }
                if let Some(why) = &status.stuck {
                    return Err(format!("{name} is not stopped: {why}"));
                }
            }
            if Instant::now() >= until {
                return Err(format!("{name} is not stopped yet"));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Stop the app `name`, all of it, and take it out, its supervisor ended:
    /// its log, and whether it was to run. Not stopped ([`Apps::ended`]), it
    /// stays, to run again as it was once it has ended, and this fails. What a
    /// killed bridge left of it is the caller's to end ([`end_leftover`]).
    async fn take(&self, name: &str) -> Result<Option<(Arc<Log>, bool)>, String> {
        let Some(wanted) = lock(&self.apps)
            .get(name)
            .map(|app| app.wanted.send_replace(false))
        else {
            return Ok(None);
        };
        if let Err(why) = self.ended(name).await {
            if let Some(app) = lock(&self.apps).get(name) {
                app.wanted.send_replace(wanted);
            }
            return Err(why);
        }
        let Some(app) = lock(&self.apps).remove(name) else {
            return Ok(None);
        };
        app.supervisor.abort();
        let _ = app.supervisor.await;
        Ok(Some((app.log, wanted)))
    }

    /// `apps/deploy`, `apps/start`, `apps/stop`, `apps/remove`, `apps/list`,
    /// `apps/logs`. A call that changes something is the bridge's own job, at
    /// most [`MOST_JOBS`] of them at once: it runs to its end though its
    /// caller leaves, and the caller, if still there, gets its answer.
    pub async fn call(
        shared: &Arc<Shared>,
        service: &str,
        request: Map<String, Value>,
    ) -> Result<Value, String> {
        if matches!(service, "apps/list" | "apps/logs") {
            return Self::change(shared, service, request).await;
        }
        let apps = &shared.apps;
        if apps.closing.load(Ordering::SeqCst) {
            return Err(STOPPING.into());
        }
        let Ok(place) = apps.admitted.clone().try_acquire_owned() else {
            return Err(format!(
                "{MOST_JOBS} apps calls are under way already; try again once one has ended"
            ));
        };
        let (answer, answered) = oneshot::channel();
        {
            let (shared, service) = (shared.clone(), service.to_owned());
            let mut jobs = lock(&apps.jobs);
            while jobs.try_join_next().is_some() {}
            jobs.spawn(async move {
                let _place = place;
                let _ = answer.send(Self::change(&shared, &service, request).await);
            });
        }
        answered
            .await
            .unwrap_or_else(|_| Err(format!("{STOPPING}: the call was ended unfinished")))
    }

    /// One apps call, as [`Apps::call`] runs it.
    async fn change(
        shared: &Arc<Shared>,
        service: &str,
        request: Map<String, Value>,
    ) -> Result<Value, String> {
        let apps = &shared.apps;
        if service == "apps/list" {
            let list: Vec<Value> = lock(&apps.apps)
                .iter()
                .map(|(name, app)| status_json(name, &lock(&app.status)))
                .collect();
            return Ok(Value::Array(list));
        }
        let name = request
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| valid_name(name))
            .ok_or("name is 1 to 32 of a-z, 0-9 and -")?
            .to_owned();
        match service {
            "apps/deploy" => deploy(shared, &name, &request).await,
            "apps/start" => {
                // Never while a deploy or removal changes the app's folder.
                let _changing = apps.changing.lock().await;
                let folder = shared.config.apps.root.join(&name);
                let note = Note {
                    stopped: false,
                    finished: false,
                    ..note_of(&folder, &name)?
                };
                write_note(&folder, &note)
                    .map_err(|error| format!("{}: {error}", folder.display()))?;
                apps.register(shared, &name, &note, true, None);
                if apps.closing.load(Ordering::SeqCst) {
                    return Err(STOPPING.into());
                }
                apps.settled(&name).await;
                if let Some(why) = apps.stuck(&name) {
                    return Err(format!(
                        "{name} is not started: {why}; it starts once that has ended"
                    ));
                }
                Ok(apps.status(&name).unwrap_or(Value::Null))
            }
            "apps/stop" => {
                let _changing = apps.changing.lock().await;
                let folder = shared.config.apps.root.join(&name);
                let note = Note {
                    stopped: true,
                    ..note_of(&folder, &name)?
                };
                write_note(&folder, &note)
                    .map_err(|error| format!("{}: {error}", folder.display()))?;
                if let Some(app) = lock(&apps.apps).get(&name) {
                    app.wanted.send_replace(false);
                }
                apps.ended(&name).await?;
                Ok(apps.status(&name).unwrap_or(Value::Null))
            }
            "apps/logs" => {
                let lines = lock(&apps.apps)
                    .get(&name)
                    .map(|app| lock(&app.log.kept).iter().cloned().collect::<Vec<Value>>())
                    .ok_or_else(|| format!("no app {name} is deployed"))?;
                Ok(json!({"lines": lines}))
            }
            "apps/remove" => {
                let _changing = apps.changing.lock().await;
                let root = &shared.config.apps.root;
                let known = lock(&apps.apps).contains_key(&name);
                let found = versions_of(root, &name)?;
                if !known && found.is_empty() {
                    return Err(format!("no app {name} is deployed"));
                }
                apps.take(&name)
                    .await
                    .map_err(|why| format!("nothing was removed: {why}"))?;
                end_leftover(root, &name)
                    .await
                    .map_err(|why| format!("nothing was removed: {why}"))?;
                shared.remove_log_channel(&log_topic(&name));
                remove_versions(root, &name)
                    .map_err(|why| format!("{name} is not all removed: {why}"))?;
                Ok(json!({"name": name, "removed": true}))
            }
            other => Err(format!("{other} is not an apps service")),
        }
    }
}

/// An earlier bridge's new version, `.deploy-<app>-<pid>`: its app and pid.
fn legacy_staged(file: &str) -> Option<(&str, &str)> {
    file.strip_prefix(".deploy-")?
        .rsplit_once('-')
        .filter(|(app, pid)| {
            valid_name(app) && !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())
        })
}

/// Every version a start would find for the app `name` (`reconcile`): its
/// folder, `.deploying-<name>`, `.replaced-<name>` and an earlier bridge's
/// `.deploy-<name>-<pid>`, the folder last. An apps' folder that can't be
/// read fails, so nothing is ever missed unseen.
fn versions_of(root: &Path, name: &str) -> Result<Vec<PathBuf>, String> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("{}: {error}", root.display())),
    };
    let (staged, replaced) = (format!("{STAGED}{name}"), format!("{REPLACED}{name}"));
    let mut found = Vec::new();
    let mut folder = None;
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", root.display()))?;
        // An app's names are ASCII: a name that isn't UTF-8 is none of them.
        let Ok(file) = entry.file_name().into_string() else {
            continue;
        };
        if file == name {
            folder = Some(entry.path());
        } else if file == staged
            || file == replaced
            || legacy_staged(&file).is_some_and(|(app, _)| app == name)
        {
            found.push(entry.path());
        }
    }
    found.sort();
    found.extend(folder);
    Ok(found)
}

/// Remove the app `name`, every version of it a start would find
/// ([`versions_of`]), so none ever comes back: each version beside first,
/// its note before the rest (a removal cut short leaves no whole version);
/// then the folder, renamed aside before it is deleted, so a half-removed
/// folder is never taken for the app. Why not, of the first that can't be.
fn remove_versions(root: &Path, name: &str) -> Result<(), String> {
    for version in versions_of(root, name)? {
        if version == root.join(name) {
            let removing = root.join(format!("{REMOVING}{name}"));
            let _ = fs::remove_dir_all(&removing);
            fs::rename(&version, &removing)
                .map_err(|error| format!("{}: {error}", version.display()))?;
            fs::remove_dir_all(&removing)
                .map_err(|error| format!("{}: {error}", removing.display()))?;
            continue;
        }
        match fs::remove_file(version.join(NOTE)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", version.join(NOTE).display())),
        }
        fs::remove_dir_all(&version).map_err(|error| format!("{}: {error}", version.display()))?;
    }
    Ok(())
}

/// Finish or undo, before any app is read, what a deploy or removal cut
/// short (a bridge killed, the power gone) left in `root`, each app as
/// [`settle`] does; what must be kept is said, and tried again at the next
/// start. An earlier bridge's new version (`.deploy-<name>-<pid>`) is taken
/// for a new version beside the app. A half-removed folder and a
/// half-unpacked library are deleted.
fn reconcile(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with('.'))
        .collect();
    names.sort();
    let mut apps = BTreeSet::new();
    for name in &names {
        if let Some(app) = [STAGED, REPLACED]
            .iter()
            .find_map(|beside| name.strip_prefix(beside))
            .filter(|app| valid_name(app))
        {
            apps.insert(app.to_owned());
        } else if let Some((app, pid)) = legacy_staged(name) {
            // Beside as a new version is, once its place there is free.
            let staged = root.join(format!("{STAGED}{app}"));
            match presence(&staged) {
                Ok(false) => match fs::rename(root.join(name), &staged) {
                    Ok(()) => {
                        apps.insert(app.to_owned());
                    }
                    Err(error) => eprintln!(
                        "pai-bridge: app {app}: {name} is kept, it could not be taken as new: {error}"
                    ),
                },
                _ => {
                    eprintln!("pai-bridge: app {app}: {name} is kept beside {STAGED}{app} ({pid})")
                }
            }
        }
    }
    for app in &apps {
        if let Err(why) = settle(root, app) {
            eprintln!("pai-bridge: app {app}: {why}; tried again at the next start");
        }
    }
    for name in &names {
        if [REMOVING, ".python.new-", ".python.old-"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            let _ = fs::remove_dir_all(root.join(name));
        }
    }
}

/// What a deploy left beside the app `app` settled: a whole new version
/// (`.deploying-<app>`) whose app's folder is gone takes its place, as its
/// deploy was about to; an old version put aside (`.replaced-<app>`) goes
/// back to a folder that is gone. A version beside is deleted only where a
/// whole one is known in place, or when it is known never finished; one
/// that can't take its place (a rename refused), or that can't be told
/// whole or not (its note unreadable, say), or whose app's folder can't be,
/// is kept as it is. Whether all was settled; why not, of each kept.
fn settle(root: &Path, app: &str) -> Result<(), String> {
    let folder = root.join(app);
    let mut kept = Vec::new();
    // The new version first: the old one goes back only where no whole new
    // one took its place.
    for (beside, done) in [(STAGED, "deployed"), (REPLACED, "put back")] {
        let aside = root.join(format!("{beside}{app}"));
        let shown = format!("{beside}{app}");
        match presence(&aside) {
            Ok(false) => continue,
            Ok(true) => {}
            Err(error) => {
                kept.push(format!("{shown} is kept: {error}"));
                continue;
            }
        }
        match (inspect(&folder), inspect(&aside)) {
            (_, Version::Unknown(why)) => kept.push(format!("{shown} is kept: {why}")),
            (Version::Unknown(why), _) => {
                kept.push(format!("{shown} is kept: the app's own folder: {why}"));
            }
            (Version::Whole(..), _) | (Version::Unfinished, Version::Unfinished) => {
                if let Err(error) = fs::remove_dir_all(&aside) {
                    kept.push(format!("{shown} is kept: {error}"));
                }
            }
            (Version::Unfinished, Version::Whole(..)) => match presence(&folder) {
                Ok(false) => match fs::rename(&aside, &folder) {
                    Ok(()) => eprintln!("pai-bridge: app {app} {done}, after a cut"),
                    Err(error) => {
                        kept.push(format!(
                            "{shown} is kept, it could not take its place: {error}"
                        ));
                    }
                },
                Ok(true) => kept.push(format!(
                    "{shown} is kept: the app's folder holds no whole version"
                )),
                Err(error) => kept.push(format!("{shown} is kept: the app's own folder: {error}")),
            },
        }
    }
    if kept.is_empty() {
        Ok(())
    } else {
        Err(kept.join("; "))
    }
}

/// The library unpacked into `<apps>/.python`, whole or not at all.
fn unpack(config: &AppsConfig) -> io::Result<()> {
    if config.library.is_empty() {
        return Ok(());
    }
    let target = config.root.join(LIBRARY);
    let writing = config
        .root
        .join(format!("{LIBRARY}.new-{}", std::process::id()));
    let _ = fs::remove_dir_all(&writing);
    for (name, bytes) in &config.library {
        let path = writing.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, bytes)?;
    }
    let old = config
        .root
        .join(format!("{LIBRARY}.old-{}", std::process::id()));
    if target.exists() {
        fs::rename(&target, &old)?;
    }
    fs::rename(&writing, &target)?;
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// `apps/deploy`: the files written whole beside the app's folder; the old
/// version stopped, all of it, and put aside whole; the new one moved into
/// its place, then started, and only then the old one deleted
/// ([`reconcile`] finishes a deploy cut short). The app's log goes on.
async fn deploy(
    shared: &Arc<Shared>,
    name: &str,
    request: &Map<String, Value>,
) -> Result<Value, String> {
    let config = &shared.config.apps;
    if config.library.is_empty() {
        return Err(NO_LIBRARY.into());
    }
    let entry = request
        .get("entry")
        .map_or(Some("main.py"), Value::as_str)
        .filter(|entry| valid_path(entry))
        .ok_or("entry is a relative path of the app's files")?
        .to_owned();
    let always = match request.get("restart") {
        None => false,
        Some(Value::String(restart)) if restart == ON_FAILURE => false,
        Some(Value::String(restart)) if restart == ALWAYS => true,
        Some(_) => return Err(format!("restart is {ALWAYS:?} or {ON_FAILURE:?}")),
    };
    let note = Note::new(&entry, always);
    let Some(Value::Object(given)) = request.get("files") else {
        return Err("files is an object of relative path to base64".into());
    };
    let mut files = Vec::new();
    let mut total = 0usize;
    for (path, data) in given {
        if !valid_path(path) {
            return Err(format!("{path:?} is not a relative path of plain parts"));
        }
        let data = data
            .as_str()
            .ok_or_else(|| format!("{path}: base64, please"))?;
        // A base64 text is a third longer than its bytes: refused unread.
        if data.len() / 4 * 3 > MOST_BYTES + 3 {
            return Err(format!("the files are over {MOST_BYTES} bytes"));
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| format!("{path}: not base64"))?;
        total += bytes.len();
        if total > MOST_BYTES {
            return Err(format!("the files are over {MOST_BYTES} bytes"));
        }
        files.push((path.clone(), bytes));
    }
    if !files.iter().any(|(path, _)| *path == entry) {
        return Err(format!("the entry {entry} is not among the files"));
    }
    let apps = &shared.apps;
    let _changing = apps.changing.lock().await;
    let root = config.root.clone();
    let staged = root.join(format!("{STAGED}{name}"));
    let made = {
        let (config, staged, note) = (config.clone(), staged.clone(), note.clone());
        let name = name.to_owned();
        tokio::task::spawn_blocking(move || -> io::Result<()> {
            make_root(&config.root)?;
            // A folder made after the bridge started has no library yet.
            if !config.root.join(LIBRARY).is_dir() {
                unpack(&config)?;
            }
            // What an earlier deploy left beside the app, settled first as a
            // start does: one that must be kept stops this deploy, so it is
            // never written over.
            settle(&config.root, &name).map_err(io::Error::other)?;
            fs::DirBuilder::new().mode(0o700).create(&staged)?;
            for (path, bytes) in &files {
                let file = staged.join(path);
                if let Some(parent) = file.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(file, bytes)?;
            }
            // The note last: with it, the new version is whole.
            write_note(&staged, &note)
        })
        .await
    };
    match made {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            // Only what this deploy wrote, never a version kept beside.
            if matches!(inspect(&staged), Version::Unfinished) {
                let _ = fs::remove_dir_all(&staged);
            }
            return Err(format!("{}: {error}", root.display()));
        }
        Err(_) => return Err("the files could not be written".into()),
    }
    // A safe place to stop: nothing of the app has changed yet.
    if apps.closing.load(Ordering::SeqCst) {
        let _ = fs::remove_dir_all(&staged);
        return Err(format!("{STOPPING}: nothing was replaced"));
    }
    // The old version stopped, all of its processes, a killed bridge's too:
    // else nothing is replaced, and the old version is as it was.
    let folder = root.join(name);
    let old = match apps.take(name).await {
        Ok(old) => old,
        Err(why) => {
            let _ = fs::remove_dir_all(&staged);
            return Err(format!("nothing was replaced: {why}"));
        }
    };
    let (log, was_wanted) = match old {
        Some((log, wanted)) => (log, Some(wanted)),
        None => (Log::new(), None),
    };
    let put_back = |log: Arc<Log>| {
        if let Some(wanted) = was_wanted
            && let Some(old) = read_note(&folder)
        {
            apps.register(shared, name, &old, wanted, Some(log));
        }
    };
    if let Err(why) = end_leftover(&root, name).await {
        let _ = fs::remove_dir_all(&staged);
        put_back(log);
        return Err(format!("nothing was replaced: {why}"));
    }
    // Another: the old version is stopped and still in place; it starts with
    // the bridge, as its note says.
    if apps.closing.load(Ordering::SeqCst) {
        let _ = fs::remove_dir_all(&staged);
        return Err(format!("{STOPPING}: nothing was replaced"));
    }
    let replaced = root.join(format!("{REPLACED}{name}"));
    if let Err(error) = swap(&folder, &staged, &replaced) {
        // The new version is let go only once a whole one is known back in
        // place; else both stay, for the next start (`reconcile`).
        if matches!(inspect(&folder), Version::Whole(..)) {
            let _ = fs::remove_dir_all(&staged);
        }
        put_back(log);
        return Err(format!("{}: {error}", folder.display()));
    }
    say(&log, "bridge", "deployed");
    apps.register(shared, name, &note, true, Some(log));
    // Only now is the old version not needed.
    if replaced.exists() {
        let _ = tokio::task::spawn_blocking(move || fs::remove_dir_all(replaced)).await;
    }
    apps.settled(name).await;
    Ok(apps.status(name).unwrap_or(Value::Null))
}

/// The new version `staged` into the app's `folder`, the old one put aside
/// whole as `replaced` first; on a failure, the old one back in its place.
/// A version put aside before is deleted only while a whole one is known in
/// place: with none known there, it is the one kept, and the new one goes in
/// beside it.
fn swap(folder: &Path, staged: &Path, replaced: &Path) -> io::Result<()> {
    let had = presence(folder)?;
    if had {
        if presence(replaced)? {
            match inspect(folder) {
                Version::Whole(..) => fs::remove_dir_all(replaced)?,
                Version::Unfinished => {
                    return Err(io::Error::other(format!(
                        "{} is kept: the app's folder holds no whole version",
                        replaced.display()
                    )));
                }
                Version::Unknown(why) => {
                    return Err(io::Error::other(format!(
                        "{} is kept: {why}",
                        replaced.display()
                    )));
                }
            }
        }
        fs::rename(folder, replaced)?;
    }
    fs::rename(staged, folder).inspect_err(|_| {
        if had {
            let _ = fs::rename(replaced, folder);
        }
    })
}

/// One app's life: what a killed bridge left of it ended, then started while
/// wanted, started again after a failure, or after any exit with
/// `restart: "always"`. One that ends with exit 0 otherwise is `finished`,
/// its work done: it starts again only when asked (`apps/start`).
async fn supervise(
    shared: Arc<Shared>,
    name: String,
    note: Note,
    mut wanted: watch::Receiver<bool>,
    status: Arc<Mutex<Status>>,
    log: Arc<Log>,
) {
    let (entry, always) = (note.entry.clone(), note.always);
    let root = shared.config.apps.root.clone();
    let mut wait = FIRST_WAIT;
    // Finished, by its note or its last run: it waits for a start.
    let mut finished = note.finished;
    loop {
        // Before anything else, whether the app is to run or not: a stop
        // keeps an app from starting again, never from being cleaned up.
        clean_up(&root, &name, &wanted, &status, &log).await;
        if std::mem::take(&mut finished) && *wanted.borrow() {
            // A start runs it again, a stop or a removal stops it; one that
            // came since it ended is taken now.
            lock(&status).state = "finished";
            if wanted.changed().await.is_err() {
                return;
            }
            continue;
        }
        if !*wanted.borrow_and_update() {
            lock(&status).state = "stopped";
            if wanted.changed().await.is_err() {
                return;
            }
            wait = FIRST_WAIT;
            continue;
        }
        let began = Instant::now();
        let mut child = match spawn(&shared, &name, &entry) {
            Ok(child) => child,
            Err(error) => {
                say(&log, "bridge", &format!("could not start: {error}"));
                lock(&status).last_exit = Some(json!({"error": error.to_string(), "at": now_s()}));
                if !pause(&mut wanted, &status, wait, &log).await {
                    continue;
                }
                wait = (wait * 2).min(MOST_WAIT);
                continue;
            }
        };
        let pid = child.id();
        // Its group's id is its pid (`process_group(0)`).
        let group = pid
            .and_then(|pid| i32::try_from(pid).ok())
            .and_then(Pid::from_raw);
        if let Some(pid) = pid
            && let Err(error) = write_pidfile(&root, &name, pid)
        {
            say(&log, "bridge", &format!("no pidfile: {error}"));
        }
        {
            let mut status = lock(&status);
            status.state = "running";
            status.pid = pid;
            status.started = Some(now_s());
        }
        say(
            &log,
            "bridge",
            &format!("started, pid {}", pid.map_or(0, |pid| pid)),
        );
        let readers = [
            child
                .stdout
                .take()
                .map(|out| tokio::spawn(lines(out, "stdout", log.clone()))),
            child
                .stderr
                .take()
                .map(|err| tokio::spawn(lines(err, "stderr", log.clone()))),
        ];
        let stopped = tokio::select! {
            exit = child.wait() => {
                let exit = exit.ok();
                finished = !always && exit.is_some_and(|exit| exit.success());
                exited(&log, &status, exit, shared.config.apps.namespaces);
                false
            }
            () = until_unwanted(&mut wanted) => true,
        };
        if !stopped {
            // A start asked while it ran is not one for after it.
            wanted.borrow_and_update();
        }
        lock(&status).state = "stopping";
        // However it ended, all of its group ends with it, before anything
        // else of the app: a group that outlives SIGKILL keeps it `stopping`.
        match group {
            Some(group) => {
                end_for_sure(
                    group,
                    pid.unwrap_or_default(),
                    Some(&mut child),
                    &status,
                    &log,
                )
                .await;
            }
            None => {
                let _ = child.start_kill();
            }
        }
        if stopped {
            let exit = tokio::time::timeout(GONE_WITHIN, child.wait()).await;
            exited(
                &log,
                &status,
                exit.ok().and_then(Result::ok),
                shared.config.apps.namespaces,
            );
        }
        drain(readers).await;
        let _ = fs::remove_file(pidfile(&root, &name));
        {
            let mut status = lock(&status);
            status.pid = None;
            if stopped {
                status.state = "stopped";
            }
        }
        if stopped {
            continue;
        }
        if finished {
            let began = {
                let mut status = lock(&status);
                status.state = "finished";
                status.started
            };
            note_finished(&shared, &name, &note, &status, began);
            say(
                &log,
                "bridge",
                "finished (exit 0): not started again until apps/start",
            );
            wait = FIRST_WAIT;
            continue;
        }
        if began.elapsed() >= RAN_WELL {
            wait = FIRST_WAIT;
        }
        if pause(&mut wanted, &status, wait, &log).await {
            lock(&status).restarts += 1;
        }
        wait = (wait * 2).min(MOST_WAIT);
    }
}

/// End what a bridge killed outright left of the app ([`leftover`]): the app
/// `stopping` meanwhile, with the leftover's pid, so a stop or removal
/// waits for it too ([`Apps::ended`]).
async fn clean_up(
    root: &Path,
    name: &str,
    wanted: &watch::Receiver<bool>,
    status: &Mutex<Status>,
    log: &Log,
) {
    let Some((pid, group)) = leftover(root, name) else {
        return;
    };
    {
        let mut status = lock(status);
        status.state = "stopping";
        status.pid = Some(pid);
    }
    end_for_sure(group, pid, None, status, log).await;
    let _ = fs::remove_file(pidfile(root, name));
    say(
        log,
        "bridge",
        &format!("ended pid {pid} and its group, left running by an earlier bridge"),
    );
    let mut status = lock(status);
    status.pid = None;
    status.state = if *wanted.borrow() {
        "starting"
    } else {
        "stopped"
    };
}

/// End the process group `group` of the app's process `pid`, all of it
/// ([`end_group`]), however long that takes: when some of it outlives
/// SIGKILL, the app stays `stopping` with that pid, said `stuck`, so nothing
/// more of it starts and a stop, start, redeploy or removal fails
/// ([`Apps::ended`]), and the group is tried again every [`RETRY`] until
/// none of it is left. `child`, its leader when this bridge started it, is
/// reaped meanwhile.
async fn end_for_sure(
    group: Pid,
    pid: u32,
    mut child: Option<&mut Child>,
    status: &Mutex<Status>,
    log: &Log,
) {
    if end_group(group, child.as_deref_mut()).await {
        return;
    }
    let why = format!("pid {pid}'s process group is not all ended after SIGKILL");
    say(
        log,
        "bridge",
        &format!("{why}; trying again every {} s", RETRY.as_secs()),
    );
    {
        let mut status = lock(status);
        status.state = "stopping";
        status.pid = Some(pid);
        status.stuck = Some(why);
    }
    loop {
        tokio::time::sleep(RETRY).await;
        if end_group(group, child.as_deref_mut()).await {
            break;
        }
    }
    lock(status).stuck = None;
    say(
        log,
        "bridge",
        &format!("pid {pid}'s process group has ended"),
    );
}

/// The readers' last lines, for at most [`DRAIN_WITHIN`]; then they are
/// ended, never left reading a pipe that something which left the group
/// still holds.
async fn drain(readers: [Option<JoinHandle<()>>; 2]) {
    let until = tokio::time::Instant::now() + DRAIN_WITHIN;
    for mut reader in readers.into_iter().flatten() {
        if tokio::time::timeout_at(until, &mut reader).await.is_err() {
            reader.abort();
            let _ = reader.await;
        }
    }
}

/// Wait `wait` before a restart, unless the app is stopped meanwhile:
/// whether it is still wanted.
async fn pause(
    wanted: &mut watch::Receiver<bool>,
    status: &Mutex<Status>,
    wait: Duration,
    log: &Log,
) -> bool {
    if !*wanted.borrow() {
        return false;
    }
    lock(status).state = "restarting";
    say(
        log,
        "bridge",
        &format!("restarting in {} s", wait.as_secs()),
    );
    tokio::select! {
        () = tokio::time::sleep(wait) => *wanted.borrow(),
        () = until_unwanted(wanted) => false,
    }
}

async fn until_unwanted(wanted: &mut watch::Receiver<bool>) {
    loop {
        if !*wanted.borrow_and_update() {
            return;
        }
        if wanted.changed().await.is_err() {
            return;
        }
    }
}

/// When the process `pid` started, as the system says it: Linux's
/// `/proc/<pid>/stat` start time (field 22, ticks since boot), elsewhere
/// `ps`'s. With the pid, it tells this process from a later one given the
/// same pid; `None`, no process has the pid.
fn start_time(pid: u32) -> Option<String> {
    if Path::new("/proc/self/stat").exists() {
        let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let after = &stat[stat.rfind(')')? + 1..];
        return after
            .split_whitespace()
            .nth(19)
            .map(|ticks| format!("linux:{ticks}"));
    }
    let out = std::process::Command::new("ps")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !text.is_empty()).then(|| format!("ps:{text}"))
}

/// This boot of the system, as a pidfile names it: Linux's boot id, macOS's
/// boot session. A pidfile of another boot names processes long gone, and
/// pids given again since.
fn boot() -> Option<&'static str> {
    static BOOT: OnceLock<Option<String>> = OnceLock::new();
    BOOT.get_or_init(|| {
        if let Ok(id) = fs::read_to_string("/proc/sys/kernel/random/boot_id") {
            return Some(format!("linux:{}", id.trim()));
        }
        let out = std::process::Command::new("/usr/sbin/sysctl")
            .args(["-n", "kern.bootsessionuuid"])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        (out.status.success() && !text.is_empty()).then(|| format!("macos:{text}"))
    })
    .as_deref()
}

fn pidfile(root: &Path, name: &str) -> PathBuf {
    root.join(PIDS).join(format!("{name}.pid"))
}

/// The running app's pid, start time and boot, for a bridge started again
/// after this one was killed outright (SIGKILL) to find and end what is left
/// of it.
fn write_pidfile(root: &Path, name: &str, pid: u32) -> io::Result<()> {
    let start = start_time(pid).ok_or_else(|| io::Error::other("no start time"))?;
    let boot = boot().ok_or_else(|| io::Error::other("no boot id"))?;
    let folder = root.join(PIDS);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    let writing = folder.join(format!("{name}.pid.new"));
    fs::write(
        &writing,
        json!({"pid": pid, "start": start, "boot": boot}).to_string(),
    )?;
    fs::rename(writing, pidfile(root, name))
}

/// What a bridge killed outright left of the app `name`, as its pidfile
/// names it: the pid its process had, and its process group, while some of
/// the group is left and it is the app's. It is the app's when the pidfile
/// is of this boot and the pid is still that process (its start time the
/// same) or no process at all: its descendants live on in its group, and the
/// system gives no new process the id of a group that is left, so a later
/// process with the pid means the group had ended. A pidfile that names
/// nothing left of the app is removed.
fn leftover(root: &Path, name: &str) -> Option<(u32, Pid)> {
    let path = pidfile(root, name);
    let text = fs::read(&path).ok()?;
    let found = serde_json::from_slice::<Value>(&text)
        .ok()
        .and_then(|note| {
            let pid = u32::try_from(note.get("pid")?.as_u64()?).ok()?;
            let start = note.get("start")?.as_str()?;
            let this_boot = Some(note.get("boot")?.as_str()?) == boot();
            let group = Pid::from_raw(i32::try_from(pid).ok()?)?;
            // Never init's (a group of 1 is every process) nor the bridge's own.
            let other = !group.is_init()
                && pid != std::process::id()
                && group != rustix::process::getpgrp();
            let same = start_time(pid).is_none_or(|now| now == start);
            (this_boot && other && same && group_left(group)).then_some((pid, group))
        });
    if found.is_none() {
        let _ = fs::remove_file(&path);
    }
    found
}

/// End what is left of the app `name` ([`leftover`]), its pidfile removed
/// once none of it is: the pid, when something was left; why not, when some
/// of it outlives SIGKILL (its pidfile kept, for the next try).
async fn end_leftover(root: &Path, name: &str) -> Result<Option<u32>, String> {
    let Some((pid, group)) = leftover(root, name) else {
        return Ok(None);
    };
    if !end_group(group, None).await {
        return Err(format!(
            "pid {pid}'s process group, left by an earlier bridge, is not all ended after SIGKILL"
        ));
    }
    let _ = fs::remove_file(pidfile(root, name));
    Ok(Some(pid))
}

/// Process groups the tests make outlive SIGKILL, as a process stuck in the
/// kernel would ([`test_stick_group`]). The bridge itself never adds one.
static STUCK_GROUPS: Mutex<BTreeSet<i32>> = Mutex::new(BTreeSet::new());

/// For the tests only: make the bridge take the process group `group` for
/// one some of which outlives SIGKILL (`stuck`), or as it is.
#[doc(hidden)]
pub fn test_stick_group(group: i32, stuck: bool) {
    let mut groups = lock(&STUCK_GROUPS);
    if stuck {
        groups.insert(group);
    } else {
        groups.remove(&group);
    }
}

/// Whether some process of the group `group` is left that the bridge may
/// signal (one that has ended but is not yet reaped counts).
fn group_left(group: Pid) -> bool {
    rustix::process::test_kill_process_group(group).is_ok()
        || lock(&STUCK_GROUPS).contains(&group.as_raw_nonzero().get())
}

/// End the process group `group`, all of it: SIGTERM, and SIGKILL to what is
/// left after [`END_WITHIN`]; then wait, at most [`GONE_WITHIN`], until none
/// of it is left. `child`, the group's leader when this bridge started it,
/// is reaped meanwhile, or it would stay the group's last member. Whether
/// none of it is left.
async fn end_group(group: Pid, mut child: Option<&mut Child>) -> bool {
    if gone_within(group, &mut child, Duration::ZERO).await {
        return true;
    }
    let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
    if gone_within(group, &mut child, END_WITHIN).await {
        return true;
    }
    let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    gone_within(group, &mut child, GONE_WITHIN).await
}

/// Whether none of the group `group` is left within `within`.
async fn gone_within(group: Pid, child: &mut Option<&mut Child>, within: Duration) -> bool {
    let until = Instant::now() + within;
    loop {
        if let Some(child) = child.as_deref_mut() {
            let _ = child.try_wait();
        }
        if !group_left(group) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// What runs the app `name` from `entry`: `python3` with the bootstrap, in
/// its folder, in namespaces of its own when `config` says (`unshare` then
/// the parent the bridge sees, the group's leader).
fn command(config: &AppsConfig, name: &str, entry: &str) -> Command {
    let mut command = if config.namespaces {
        let mut command = Command::new(UNSHARE);
        command.args(NAMESPACE_FLAGS).arg("--").arg(&config.python);
        command
    } else {
        Command::new(&config.python)
    };
    command
        .arg("-I")
        .arg("-u")
        .arg("-c")
        .arg(BOOT)
        .arg(config.root.join(name))
        .arg(config.root.join(LIBRARY))
        .arg(entry)
        .current_dir(config.root.join(name));
    command
}

fn spawn(shared: &Shared, name: &str, entry: &str) -> io::Result<Child> {
    command(&shared.config.apps, name, entry)
        .env("ROBOT", shared.lamp_address())
        // Existing deployed programs may still read the previous name.
        .env("PAI_APP", name)
        .env("LAMP_APP", name)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
}

/// How a run ended: its exit code, or the signal that ended it. In its own
/// namespaces the program's ending comes as the bootstrap's code, 128 + N
/// for signal N (a namespace's first process can't end by a signal it
/// passes on), told as that signal, as for an app run as the bridge's child.
fn ending(exit: Option<std::process::ExitStatus>, namespaces: bool) -> (Option<i32>, Option<i32>) {
    use std::os::unix::process::ExitStatusExt;
    let code = exit.and_then(|exit| exit.code());
    match code {
        Some(code) if namespaces && (129..=192).contains(&code) => (None, Some(code - 128)),
        _ => (code, exit.and_then(|exit| exit.signal())),
    }
}

fn exited(
    log: &Log,
    status: &Mutex<Status>,
    exit: Option<std::process::ExitStatus>,
    namespaces: bool,
) {
    let (code, signal) = ending(exit, namespaces);
    let text = match (code, signal) {
        (Some(code), _) => format!("exited with code {code}"),
        (None, Some(signal)) => format!("ended by signal {signal}"),
        _ => "ended".to_owned(),
    };
    say(log, "bridge", &text);
    lock(status).last_exit = Some(json!({"code": code, "signal": signal, "at": now_s()}));
}

/// Each line of `from` on the app's log channel.
async fn lines(from: impl AsyncRead + Unpin, stream: &'static str, log: Arc<Log>) {
    let mut reader = BufReader::new(from);
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader)
            .take(MOST_LINE as u64)
            .read_until(b'\n', &mut line)
            .await
        {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                while line
                    .last()
                    .is_some_and(|byte| matches!(byte, b'\n' | b'\r'))
                {
                    line.pop();
                }
                say(&log, stream, &String::from_utf8_lossy(&line));
            }
        }
    }
}

/// One line on the app's log channel: `{stream, line, ts}`, `ts` in seconds
/// since 1970.
fn say(log: &Log, stream: &str, line: &str) {
    let ts = now_s();
    let said = json!({"stream": stream, "line": line, "ts": ts});
    {
        let mut kept = lock(&log.kept);
        if kept.len() == KEPT_LINES {
            kept.pop_front();
        }
        kept.push_back(said.clone());
    }
    let _ = log.sender.send(Arc::new(Frame {
        at_ns: (ts * 1e9) as u64,
        payload: said.to_string().into_bytes(),
        key: None,
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_paths_are_held_to_their_rules() {
        for good in ["a", "my-app-2", "x".repeat(32).as_str()] {
            assert!(valid_name(good), "{good}");
        }
        for bad in ["", "My", "a_b", "a/b", "..", "x".repeat(33).as_str()] {
            assert!(!valid_name(bad), "{bad}");
        }
        for good in ["main.py", "pkg/mod.py", "a/b/c.txt"] {
            assert!(valid_path(good), "{good}");
        }
        for bad in [
            "",
            "/etc/passwd",
            "../x",
            "a/../b",
            "./a",
            "a\\b",
            ".lamp-app.json",
            "a\0b",
        ] {
            assert!(!valid_path(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_note_says_how_its_app_restarts_and_an_earlier_bridges_restarts_on_failure() {
        let earlier = parse_note(br#"{"entry": "main.py", "stopped": true}"#).unwrap();
        assert_eq!(
            earlier,
            Note {
                entry: "main.py".into(),
                stopped: true,
                finished: false,
                always: false,
            }
        );
        let folder = std::env::temp_dir().join(format!("lbr-note-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for note in [
            Note::new("app.py", true),
            Note {
                finished: true,
                ..Note::new("main.py", false)
            },
        ] {
            write_note(&folder, &note).unwrap();
            assert_eq!(read_note(&folder), Some(note));
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_log_channel_names_its_app() {
        assert_eq!(log_topic("hello"), "apps/hello/log");
        assert_eq!(name_of_log("apps/hello/log"), Some("hello"));
        assert_eq!(name_of_log("apps/call"), None);
    }

    /// A folder of an app's version: its `main.py` and, if whole, its note.
    fn version(folder: &Path, says: &str, whole: bool) {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("main.py"), says).unwrap();
        if whole {
            write_note(folder, &Note::new("main.py", false)).unwrap();
        }
    }

    fn says(folder: &Path) -> Option<String> {
        fs::read_to_string(folder.join("main.py")).ok()
    }

    #[test]
    fn a_cut_deploy_or_removal_leaves_one_whole_version_of_each_app() {
        let root = std::env::temp_dir().join(format!("lbr-reconcile-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        // Cut after the old version was put aside: the new one is in place.
        version(&root.join(".replaced-forward"), "old", true);
        version(&root.join(".deploying-forward"), "new", true);
        // Cut while the new version was written: the old one stays.
        version(&root.join("kept"), "old", true);
        version(&root.join(".deploying-kept"), "half", false);
        // Cut while the new version was whole but not yet in place: the old
        // one stays, as it was never put aside.
        version(&root.join("early"), "old", true);
        version(&root.join(".deploying-early"), "new", true);
        // Cut while the old version was being deleted: the new one stays.
        version(&root.join("late"), "new", true);
        version(&root.join(".replaced-late"), "old", false);
        // An old version aside with nothing in its place goes back.
        version(&root.join(".replaced-back"), "old", true);
        // Halves of a removal, an earlier bridge's deploy and an unpack.
        for junk in [
            ".removing-gone",
            ".deploy-x-123",
            ".python.new-9",
            ".python.old-9",
        ] {
            version(&root.join(junk), "junk", false);
        }
        reconcile(&root);
        assert_eq!(says(&root.join("forward")).as_deref(), Some("new"));
        assert_eq!(says(&root.join("kept")).as_deref(), Some("old"));
        assert_eq!(says(&root.join("early")).as_deref(), Some("old"));
        assert_eq!(says(&root.join("late")).as_deref(), Some("new"));
        assert_eq!(says(&root.join("back")).as_deref(), Some("old"));
        let mut left: Vec<String> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["back", "early", "forward", "kept", "late"]);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_swap_keeps_the_old_version_whole_until_the_new_one_is_in_place() {
        let root = std::env::temp_dir().join(format!("lbr-swap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let (folder, staged, replaced) = (
            root.join("app"),
            root.join(".deploying-app"),
            root.join(".replaced-app"),
        );
        version(&folder, "old", true);
        version(&staged, "new", true);
        swap(&folder, &staged, &replaced).unwrap();
        assert_eq!(says(&folder).as_deref(), Some("new"));
        assert_eq!(
            says(&replaced).as_deref(),
            Some("old"),
            "the old version, whole, until deleted"
        );
        assert!(!staged.exists());
        // A new version that is not there: the old one back in its place.
        swap(&folder, &staged, &replaced).unwrap_err();
        assert_eq!(says(&folder).as_deref(), Some("new"));
        // With no whole version in place, one put aside before is kept: the
        // new one goes in beside it (the deploy deletes it once registered).
        fs::remove_dir_all(&folder).unwrap();
        version(&replaced, "kept", true);
        version(&staged, "newer", true);
        swap(&folder, &staged, &replaced).unwrap();
        assert_eq!(says(&folder).as_deref(), Some("newer"));
        assert_eq!(says(&replaced).as_deref(), Some("kept"));
        fs::remove_dir_all(&root).unwrap();
    }

    /// The tests' folders, owned by whoever runs them: a folder made 0500
    /// refuses a rename for anyone but root, who is never refused.
    fn root_ignores_modes() -> bool {
        rustix::process::geteuid().is_root()
    }

    #[test]
    fn a_whole_version_that_cannot_take_its_place_is_kept_whole() {
        if root_ignores_modes() {
            return;
        }
        let root = std::env::temp_dir().join(format!("lbr-keep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        // A deploy cut after the old version was put aside, its new one whole
        // beside it, nothing in the app's place: and the apps' folder now
        // refuses every rename (0500), as the Reviewer's repro on #9447 did.
        version(&root.join(".deploying-app"), "new", true);
        version(&root.join(".replaced-app"), "old", true);
        fs::set_permissions(&root, fs::Permissions::from_mode(0o500)).unwrap();
        reconcile(&root);
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        for (aside, said) in [(".deploying-app", "new"), (".replaced-app", "old")] {
            assert_eq!(
                says(&root.join(aside)).as_deref(),
                Some(said),
                "{aside} is kept"
            );
            assert!(
                read_note(&root.join(aside)).is_some(),
                "{aside} is kept whole"
            );
        }
        assert!(!root.join("app").exists());
        // Once the rename can be made, the next start puts the new version in
        // place, and only then lets the old one go.
        reconcile(&root);
        assert_eq!(says(&root.join("app")).as_deref(), Some("new"));
        assert!(!root.join(".deploying-app").exists() && !root.join(".replaced-app").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_removal_takes_every_version_a_start_would_find_and_only_those() {
        let root = std::env::temp_dir().join(format!("lbr-remove-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        for folder in [
            "ghost",
            ".deploying-ghost",
            ".replaced-ghost",
            ".deploy-ghost-4242",
        ] {
            version(&root.join(folder), folder, true);
        }
        // Another app's, whose name only begins the same, and not a pid.
        for folder in ["ghost-two", ".deploy-ghost-two-17", ".deploy-ghost-x"] {
            version(&root.join(folder), folder, true);
        }
        assert_eq!(legacy_staged(".deploy-ghost-4242"), Some(("ghost", "4242")));
        assert_eq!(
            legacy_staged(".deploy-ghost-two-17"),
            Some(("ghost-two", "17"))
        );
        assert_eq!(legacy_staged(".deploy-ghost-"), None);
        assert_eq!(
            versions_of(&root, "ghost").unwrap().last(),
            Some(&root.join("ghost"))
        );
        remove_versions(&root, "ghost").unwrap();
        let mut left: Vec<String> = fs::read_dir(&root)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [".deploy-ghost-two-17", ".deploy-ghost-x", "ghost-two"]
        );
        // What can't be removed fails the removal, saying why; a version cut
        // short in it has lost its note first, so a start never takes it
        // for whole.
        if !root_ignores_modes() {
            version(&root.join(".deploy-ghost-7"), "legacy", true);
            fs::set_permissions(&root, fs::Permissions::from_mode(0o500)).unwrap();
            let why = remove_versions(&root, "ghost").unwrap_err();
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
            assert!(why.contains(".deploy-ghost-7"), "{why}");
            assert!(matches!(
                inspect(&root.join(".deploy-ghost-7")),
                Version::Unfinished
            ));
        }
        fs::remove_dir_all(&root).unwrap();
    }

    fn mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn a_version_whose_note_cannot_be_read_is_never_taken_for_unfinished() {
        if root_ignores_modes() {
            return;
        }
        let root = std::env::temp_dir().join(format!("lbr-unread-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        // The Reviewer's repro on #9447 at aafb3b479d: nothing in the app's
        // place, both versions whole beside it, each note mode 000.
        version(&root.join(".deploying-app"), "new", true);
        version(&root.join(".replaced-app"), "old", true);
        for aside in [".deploying-app", ".replaced-app"] {
            mode(&root.join(aside).join(NOTE), 0o000);
        }
        assert!(matches!(
            inspect(&root.join(".deploying-app")),
            Version::Unknown(_)
        ));
        reconcile(&root);
        for aside in [".deploying-app", ".replaced-app"] {
            mode(&root.join(aside).join(NOTE), 0o600);
        }
        for (aside, said) in [(".deploying-app", "new"), (".replaced-app", "old")] {
            assert_eq!(
                says(&root.join(aside)).as_deref(),
                Some(said),
                "{aside} is kept"
            );
            assert!(
                read_note(&root.join(aside)).is_some(),
                "{aside} is kept whole"
            );
        }
        assert!(!root.join("app").exists(), "nothing taken for whole");
        // Readable again, the next start puts the new one in place.
        reconcile(&root);
        assert_eq!(says(&root.join("app")).as_deref(), Some("new"));
        assert!(!root.join(".deploying-app").exists() && !root.join(".replaced-app").exists());
        // A version beside a whole one in place is kept too while unreadable:
        // what can't be read is never deleted.
        version(&root.join(".replaced-app"), "old", true);
        mode(&root.join(".replaced-app").join(NOTE), 0o000);
        let why = settle(&root, "app").unwrap_err();
        mode(&root.join(".replaced-app").join(NOTE), 0o600);
        assert!(why.contains(".replaced-app is kept"), "{why}");
        assert_eq!(says(&root.join(".replaced-app")).as_deref(), Some("old"));
        settle(&root, "app").unwrap();
        assert!(!root.join(".replaced-app").exists());
        // The app's own note unreadable: a swap keeps the version beside it.
        version(&root.join(".replaced-app"), "old", true);
        version(&root.join(".deploying-app"), "newer", true);
        mode(&root.join("app").join(NOTE), 0o000);
        let refused = swap(
            &root.join("app"),
            &root.join(".deploying-app"),
            &root.join(".replaced-app"),
        );
        mode(&root.join("app").join(NOTE), 0o600);
        assert!(refused.is_err());
        assert_eq!(says(&root.join(".replaced-app")).as_deref(), Some("old"));
        assert_eq!(says(&root.join("app")).as_deref(), Some("new"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_app_runs_in_namespaces_of_its_own_only_when_the_config_says() {
        use std::ffi::OsStr;
        let mut config = AppsConfig {
            root: PathBuf::from("/var/lib/pai-bridge/apps"),
            ..AppsConfig::default()
        };
        let plain = command(&config, "hello", "main.py");
        assert_eq!(plain.as_std().get_program(), "python3");
        let plain_args: Vec<&OsStr> = plain.as_std().get_args().collect();
        config.namespaces = true;
        let own = command(&config, "hello", "main.py");
        assert_eq!(own.as_std().get_program(), UNSHARE);
        let args: Vec<&OsStr> = own.as_std().get_args().collect();
        let flags = NAMESPACE_FLAGS.len();
        assert_eq!(args[..flags], NAMESPACE_FLAGS.map(OsStr::new));
        assert_eq!(
            args[flags..flags + 2],
            [OsStr::new("--"), OsStr::new("python3")]
        );
        // Past `unshare`'s own, the same run as a plain one, in the same folder.
        assert_eq!(args[flags + 2..], plain_args[..]);
        assert_eq!(
            own.as_std().get_current_dir(),
            Some(Path::new("/var/lib/pai-bridge/apps/hello"))
        );
    }

    #[test]
    fn in_namespaces_an_ending_past_128_is_the_signal_it_names() {
        use std::os::unix::process::ExitStatusExt;
        // A wait status: an exit code c is c << 8, a signal s is s.
        let exit = |raw| Some(std::process::ExitStatus::from_raw(raw));
        assert_eq!(ending(exit(143 << 8), true), (None, Some(15)));
        assert_eq!(ending(exit(130 << 8), true), (None, Some(2)));
        assert_eq!(ending(exit(143 << 8), false), (Some(143), None));
        assert_eq!(ending(exit(128 << 8), true), (Some(128), None));
        assert_eq!(ending(exit(3 << 8), true), (Some(3), None));
        assert_eq!(ending(exit(0), true), (Some(0), None));
        // `unshare` itself ended by a signal (the group's SIGKILL).
        assert_eq!(ending(exit(9), true), (None, Some(9)));
        assert_eq!(ending(None, true), (None, None));
    }
}
