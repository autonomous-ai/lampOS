//! Programs a developer deploys onto the lamp (the kit's "Deploy", 2 Dec):
//! `apps/deploy`, `apps/start`, `apps/stop`, `apps/remove` and `apps/list`.
//!
//! An app is a folder `<apps>/<name>/` (`/var/lib/lampos-bridge/apps` unless
//! `LAMP_BRIDGE_APPS` or `--apps` says, made 0700 on first use) of the files
//! it was deployed with, and `.lamp-app.json`, the bridge's note of its entry
//! and whether it was stopped. It runs as the bridge's own user:
//! `python3 -I -u`, in its folder, with `LAMP=127.0.0.1:<port>`, its own
//! folder and then the lamp library first on its path (the library and its
//! `websockets` built into the bridge, unpacked into `<apps>/.python` at
//! start). `-I` leaves out every `PYTHON*` variable, `PYTHONPATH` too, and
//! the app's own folder, so a short bootstrap puts the two folders on
//! `sys.path` and runs the entry as `__main__`.
//!
//! Each app is supervised: started again on exit after 1 s, doubling to
//! 30 s (back to 1 s after a run of 30 s or more); stopped with SIGTERM to
//! its process group and SIGKILL 2 s later. Each line it writes, and a line
//! as it starts, ends and waits to start again, go out on the bridge-made
//! `event` channel `apps/<name>/log` as `{stream, line, ts}` (`stream`
//! `stdout`, `stderr` or `bridge`, `ts` seconds since 1970); its last 200 are
//! kept for `apps/logs`. When the bridge starts, every deployed app not
//! stopped by `apps/stop` starts again. Each running app has a pidfile,
//! `<apps>/.run/<name>.pid`, its pid and its process's start time: an app a
//! bridge killed outright (SIGKILL) left running is ended, its whole process
//! group, before the app is started again, and never a later process that
//! was given the same pid.
use crate::{Shared, feeds::Frame};
use base64::Engine as _;
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Component, Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt as _, BufReader},
    process::{Child, Command},
    sync::{broadcast, watch},
    task::JoinHandle,
};

/// Where apps live unless `LAMP_BRIDGE_APPS` or `--apps` says (the kit's
/// unit gives the bridge `StateDirectory=lampos-bridge`, #9438).
pub const DEFAULT_ROOT: &str = "/var/lib/lampos-bridge/apps";
/// The environment's say over the folder.
pub const ROOT_ENVIRONMENT: &str = "LAMP_BRIDGE_APPS";
/// The most an app's files may be, decoded.
pub const MOST_BYTES: usize = 5 * 1024 * 1024;
/// The bridge's note in an app's folder: never one of the app's own files.
const NOTE: &str = ".lamp-app.json";
/// Where the lamp library is unpacked, inside the apps' folder.
const LIBRARY: &str = ".python";
/// Where each running app's pidfile is, inside the apps' folder:
/// `<name>.pid`, its process's id and start time.
const PIDS: &str = ".run";
/// Why a deploy fails without the library built in.
pub const NO_LIBRARY: &str = "the lamp library isn't built into this bridge";
/// Restarts wait this long first, doubling to the most.
const FIRST_WAIT: Duration = Duration::from_secs(1);
const MOST_WAIT: Duration = Duration::from_secs(30);
/// A run this long sets the wait back to the first.
const RAN_WELL: Duration = Duration::from_secs(30);
/// How long a stopped app has to end after SIGTERM before SIGKILL.
const END_WITHIN: Duration = Duration::from_secs(2);
/// The longest log line sent whole; a longer one is cut.
const MOST_LINE: usize = 16 * 1024;
/// Log lines held for a client that reads slowly.
const QUEUED: usize = 1024;
/// The last lines each app keeps for `apps/logs`.
const KEPT_LINES: usize = 200;
/// Runs the entry as `__main__` with the app's folder and the library first
/// on the path (`-I` ignores `PYTHONPATH` and leaves the app's folder off):
/// the launch the library's own tests run (first/kit-python's HANDOFF). The
/// folders and the entry come as arguments, never inside the code.
const BOOT: &str = "import runpy, sys\napp, lib, entry = sys.argv[1:4]\nsys.argv = [entry]\nsys.path[:0] = [app, lib]\nrunpy.run_path(entry, run_name='__main__')\n";

/// The lamp library's files, built in from `dev/python` (`build.rs`).
mod built {
    include!(concat!(env!("OUT_DIR"), "/python_files.rs"));
}

/// The lamp library built into this binary: each file's path under the
/// library's folder (`lamp/…`, `websockets/…`) and its bytes.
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
}

impl Default for AppsConfig {
    fn default() -> Self {
        Self {
            root: PathBuf::from(DEFAULT_ROOT),
            python: "python3".into(),
            library: built_library(),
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
}

/// An app's lines: to every client listening now, and its last
/// [`KEPT_LINES`] for `apps/logs`.
struct Log {
    sender: broadcast::Sender<Arc<Frame>>,
    kept: Mutex<std::collections::VecDeque<Value>>,
}

struct App {
    wanted: watch::Sender<bool>,
    status: Arc<Mutex<Status>>,
    log: Arc<Log>,
    supervisor: JoinHandle<()>,
}

#[derive(Default)]
pub struct Apps {
    apps: Mutex<BTreeMap<String, App>>,
    /// Deploys and removals one at a time.
    changing: tokio::sync::Mutex<()>,
}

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

/// The bridge's note in an app's folder.
fn read_note(folder: &Path) -> Option<(String, bool)> {
    let note: Value = serde_json::from_slice(&fs::read(folder.join(NOTE)).ok()?).ok()?;
    Some((
        note.get("entry")?.as_str()?.to_owned(),
        note.get("stopped")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    ))
}

fn write_note(folder: &Path, entry: &str, stopped: bool) -> io::Result<()> {
    let writing = folder.join(format!("{NOTE}.new"));
    fs::write(
        &writing,
        json!({"entry": entry, "stopped": stopped}).to_string(),
    )?;
    fs::rename(writing, folder.join(NOTE))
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
    /// At the bridge's start: the library unpacked, and every deployed app
    /// that was not stopped started again.
    pub fn start_all(shared: &Arc<Shared>) {
        let config = &shared.config.apps;
        if !config.root.is_dir() {
            return;
        }
        if let Err(error) = unpack(config) {
            eprintln!("lamp-bridge: the lamp library could not be unpacked: {error}");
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
            let folder = config.root.join(&name);
            if let Some((entry, stopped)) = read_note(&folder) {
                shared.apps.register(shared, &name, &entry, !stopped);
            }
        }
    }

    /// Stop every app, at the bridge's end.
    pub async fn stop_all(&self) {
        let apps: Vec<(watch::Sender<bool>, Arc<Mutex<Status>>)> = lock(&self.apps)
            .values()
            .map(|app| (app.wanted.clone(), app.status.clone()))
            .collect();
        for (wanted, _) in &apps {
            wanted.send_replace(false);
        }
        let until = Instant::now() + END_WITHIN + Duration::from_secs(1);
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

    /// The app's supervisor, made if it is not there, running if `run`.
    fn register(&self, shared: &Arc<Shared>, name: &str, entry: &str, run: bool) {
        let mut apps = lock(&self.apps);
        if let Some(app) = apps.get(name) {
            if run && !*app.wanted.borrow() {
                lock(&app.status).state = "starting";
            }
            app.wanted.send_replace(run);
            return;
        }
        let (wanted, watching) = watch::channel(run);
        let status = Arc::new(Mutex::new(Status {
            state: if run { "starting" } else { "stopped" },
            ..Status::default()
        }));
        let log = Arc::new(Log {
            sender: broadcast::channel(QUEUED).0,
            kept: Mutex::new(std::collections::VecDeque::new()),
        });
        let supervisor = tokio::spawn(supervise(
            shared.clone(),
            name.to_owned(),
            entry.to_owned(),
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

    /// Wait, at most 5 s, until the app `name` has a process, or has ended
    /// or failed to start: what deploy and start answer then is so.
    async fn settled(&self, name: &str) {
        let status = lock(&self.apps).get(name).map(|app| app.status.clone());
        let Some(status) = status else {
            return;
        };
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            {
                let status = lock(&status);
                if status.pid.is_some() || status.state != "starting" {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    fn status(&self, name: &str) -> Option<Value> {
        lock(&self.apps)
            .get(name)
            .map(|app| status_json(name, &lock(&app.status)))
    }

    /// Wait until the app's process has ended.
    async fn ended(&self, name: &str) {
        let status = lock(&self.apps).get(name).map(|app| app.status.clone());
        let Some(status) = status else {
            return;
        };
        let until = Instant::now() + END_WITHIN + Duration::from_secs(2);
        while lock(&status).pid.is_some() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// `apps/deploy`, `apps/start`, `apps/stop`, `apps/remove`, `apps/list`.
    pub async fn call(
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
                let folder = shared.config.apps.root.join(&name);
                let (entry, _) =
                    read_note(&folder).ok_or_else(|| format!("no app {name} is deployed"))?;
                write_note(&folder, &entry, false)
                    .map_err(|error| format!("{}: {error}", folder.display()))?;
                apps.register(shared, &name, &entry, true);
                apps.settled(&name).await;
                Ok(apps.status(&name).unwrap_or(Value::Null))
            }
            "apps/stop" => {
                let folder = shared.config.apps.root.join(&name);
                let (entry, _) =
                    read_note(&folder).ok_or_else(|| format!("no app {name} is deployed"))?;
                write_note(&folder, &entry, true)
                    .map_err(|error| format!("{}: {error}", folder.display()))?;
                if let Some(app) = lock(&apps.apps).get(&name) {
                    app.wanted.send_replace(false);
                }
                apps.ended(&name).await;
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
                let folder = shared.config.apps.root.join(&name);
                let known = lock(&apps.apps).contains_key(&name);
                if !known && !folder.is_dir() {
                    return Err(format!("no app {name} is deployed"));
                }
                if let Some(app) = lock(&apps.apps).get(&name) {
                    app.wanted.send_replace(false);
                }
                apps.ended(&name).await;
                if let Some(app) = lock(&apps.apps).remove(&name) {
                    app.supervisor.abort();
                }
                shared.remove_log_channel(&log_topic(&name));
                remove_folder(&shared.config.apps.root, &folder)
                    .map_err(|error| format!("{}: {error}", folder.display()))?;
                Ok(json!({"name": name, "removed": true}))
            }
            other => Err(format!("{other} is not an apps service")),
        }
    }
}

/// Remove an app's folder: renamed aside first, so a half-removed folder is
/// never taken for the app.
fn remove_folder(root: &Path, folder: &Path) -> io::Result<()> {
    if !folder.exists() {
        return Ok(());
    }
    let aside = root.join(format!(".removing-{}", std::process::id()));
    let _ = fs::remove_dir_all(&aside);
    fs::rename(folder, &aside)?;
    fs::remove_dir_all(&aside)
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

/// `apps/deploy`: the files written into a new folder beside the app's,
/// which then takes the app's place whole; the app started (again).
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
    let writing = root.join(format!(".deploy-{name}-{}", std::process::id()));
    let made = {
        let (config, writing, entry) = (config.clone(), writing.clone(), entry.clone());
        tokio::task::spawn_blocking(move || -> io::Result<()> {
            make_root(&config.root)?;
            // A folder made after the bridge started has no library yet.
            if !config.root.join(LIBRARY).is_dir() {
                unpack(&config)?;
            }
            let _ = fs::remove_dir_all(&writing);
            fs::DirBuilder::new().mode(0o700).create(&writing)?;
            for (path, bytes) in &files {
                let file = writing.join(path);
                if let Some(parent) = file.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(file, bytes)?;
            }
            write_note(&writing, &entry, false)
        })
        .await
    };
    match made {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            let _ = fs::remove_dir_all(&writing);
            return Err(format!("{}: {error}", root.display()));
        }
        Err(_) => return Err("the files could not be written".into()),
    }
    // The old one stopped and put aside, the new one in its place.
    if let Some(app) = lock(&apps.apps).get(name) {
        app.wanted.send_replace(false);
    }
    apps.ended(name).await;
    if let Some(app) = lock(&apps.apps).remove(name) {
        app.supervisor.abort();
    }
    let folder = root.join(name);
    let placed = remove_folder(&root, &folder).and_then(|()| fs::rename(&writing, &folder));
    if let Err(error) = placed {
        let _ = fs::remove_dir_all(&writing);
        return Err(format!("{}: {error}", folder.display()));
    }
    apps.register(shared, name, &entry, true);
    apps.settled(name).await;
    Ok(apps.status(name).unwrap_or(Value::Null))
}

/// One app's life: started while wanted, started again after each exit.
async fn supervise(
    shared: Arc<Shared>,
    name: String,
    entry: String,
    mut wanted: watch::Receiver<bool>,
    status: Arc<Mutex<Status>>,
    log: Arc<Log>,
) {
    let mut wait = FIRST_WAIT;
    loop {
        if !*wanted.borrow_and_update() {
            lock(&status).state = "stopped";
            if wanted.changed().await.is_err() {
                return;
            }
            wait = FIRST_WAIT;
            continue;
        }
        let root = shared.config.apps.root.clone();
        if let Some(pid) = end_leftover(&root, &name).await {
            say(
                &log,
                "bridge",
                &format!("ended pid {pid}, left running by an earlier bridge"),
            );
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
                exited(&log, &status, exit.ok());
                false
            }
            () = until_unwanted(&mut wanted) => {
                end(&mut child, pid).await;
                let exit = child.wait().await.ok();
                exited(&log, &status, exit);
                true
            }
        };
        // The last lines come before the next start.
        for reader in readers.into_iter().flatten() {
            let _ = tokio::time::timeout(Duration::from_millis(500), reader).await;
        }
        lock(&status).pid = None;
        let _ = fs::remove_file(pidfile(&root, &name));
        if stopped {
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
/// same pid.
fn start_time(pid: u32) -> Option<String> {
    if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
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

fn pidfile(root: &Path, name: &str) -> PathBuf {
    root.join(PIDS).join(format!("{name}.pid"))
}

/// The running app's pid and start time, for a bridge started again after
/// this one was killed outright (SIGKILL) to find and end it.
fn write_pidfile(root: &Path, name: &str, pid: u32) -> io::Result<()> {
    let start = start_time(pid).ok_or_else(|| io::Error::other("no start time"))?;
    let folder = root.join(PIDS);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    let writing = folder.join(format!("{name}.pid.new"));
    fs::write(&writing, json!({"pid": pid, "start": start}).to_string())?;
    fs::rename(writing, pidfile(root, name))
}

/// End what a bridge killed outright left of the app `name`: the process
/// its pidfile names, if that pid still is that process (its start time the
/// same), and its process group, SIGTERM and SIGKILL 2 s later. Whether one
/// was ended.
async fn end_leftover(root: &Path, name: &str) -> Option<u32> {
    let path = pidfile(root, name);
    let note: Value = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
    let _ = fs::remove_file(&path);
    let pid = u32::try_from(note.get("pid")?.as_u64()?).ok()?;
    let recorded = note.get("start")?.as_str()?;
    if start_time(pid).as_deref() != Some(recorded) {
        // Gone, or the pid is another process's now.
        return None;
    }
    let group = rustix::process::Pid::from_raw(i32::try_from(pid).ok()?)?;
    let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
    let until = Instant::now() + END_WITHIN;
    while rustix::process::test_kill_process(group).is_ok() && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    if rustix::process::test_kill_process(group).is_ok() {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        let until = Instant::now() + Duration::from_secs(1);
        while rustix::process::test_kill_process(group).is_ok() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    Some(pid)
}

fn spawn(shared: &Shared, name: &str, entry: &str) -> io::Result<Child> {
    let config = &shared.config.apps;
    Command::new(&config.python)
        .arg("-I")
        .arg("-u")
        .arg("-c")
        .arg(BOOT)
        .arg(config.root.join(name))
        .arg(config.root.join(LIBRARY))
        .arg(entry)
        .current_dir(config.root.join(name))
        .env("LAMP", shared.lamp_address())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
}

/// SIGTERM to the app's process group, SIGKILL after [`END_WITHIN`].
async fn end(child: &mut Child, pid: Option<u32>) {
    let group = pid
        .and_then(|pid| i32::try_from(pid).ok())
        .and_then(rustix::process::Pid::from_raw);
    if let Some(group) = group {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
    }
    if tokio::time::timeout(END_WITHIN, child.wait())
        .await
        .is_err()
    {
        if let Some(group) = group {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
        let _ = child.start_kill();
    }
}

fn exited(log: &Log, status: &Mutex<Status>, exit: Option<std::process::ExitStatus>) {
    use std::os::unix::process::ExitStatusExt;
    let code = exit.and_then(|exit| exit.code());
    let signal = exit.and_then(|exit| exit.signal());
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
    fn a_log_channel_names_its_app() {
        assert_eq!(log_topic("hello"), "apps/hello/log");
        assert_eq!(name_of_log("apps/hello/log"), Some("hello"));
        assert_eq!(name_of_log("apps/call"), None);
    }
}
