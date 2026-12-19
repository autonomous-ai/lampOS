use super::*;
use crate::{hermes_install::Carried, judge::UnitState};
use std::{
    cell::{Cell, RefCell},
    os::unix::fs::symlink,
    rc::Rc,
};

/// What the namespace shows with only the skills switch read.
fn sk(skills: bool) -> Shown {
    Shown {
        skills,
        ..Shown::default()
    }
}

/// What a round asked systemd, in order.
#[derive(Default)]
struct Fake {
    asked: Vec<&'static str>,
    /// Harness's one-shot's `ActiveState`, or no answer from systemd.
    active: Option<&'static str>,
    /// What `systemctl show` says of the gateway's loaded unit (#7879):
    /// none, the unit as written, with the gateway stopped.
    loaded: Option<&'static str>,
    /// How many of the next reloads fail.
    reloads_fail: usize,
    /// How many times the gateway's loaded unit was shown.
    shown: usize,
    /// The gateway's own `ActiveState` (#8105); none set: `inactive`, as a
    /// lamp's first round finds it.
    gateway: Option<&'static str>,
}

/// The gateway's unit loaded as written, the gateway stopped.
const LOADED_AS_WRITTEN: &str = "DropInPaths=\n\
    NeedDaemonReload=no\n\
    CPUQuotaPerSecUSec=infinity\n\
    ActiveState=inactive\n";

impl Systemd for Fake {
    fn states(&mut self, units: &[String]) -> Result<Vec<UnitState>, String> {
        if units == [UNIT] {
            let active = self.gateway.unwrap_or("inactive");
            self.asked.push("gateway-state");
            return Ok(vec![UnitState {
                unit: UNIT.to_owned(),
                active: active.to_owned(),
                ..UnitState::default()
            }]);
        }
        assert_eq!(units, [harness_install::UNIT]);
        self.asked.push("state");
        let active = self
            .active
            .ok_or("the one-shot's state could not be read")?;
        Ok(vec![UnitState {
            unit: harness_install::UNIT.to_owned(),
            active: active.to_owned(),
            ..UnitState::default()
        }])
    }
    fn freeze_harness_unit(&mut self) -> Result<(), String> {
        self.asked.push("freeze");
        Ok(())
    }
    fn thaw_harness_unit(&mut self) -> Result<(), String> {
        self.asked.push("thaw");
        Ok(())
    }
    fn stop(&mut self, unit: &str) -> Result<(), String> {
        if unit == UNIT {
            self.asked.push("stop-gateway");
        } else {
            assert_eq!(unit, harness_install::UNIT);
            self.asked.push("stop");
        }
        Ok(())
    }
    fn reset_failed(&mut self, unit: &str) -> Result<(), String> {
        assert_eq!(unit, UNIT, "a round resets only the gateway");
        self.asked.push("reset-failed");
        Ok(())
    }
    fn start_unit(&mut self, unit: &str) -> Result<(), String> {
        assert_eq!(unit, UNIT, "a round starts only the gateway");
        self.asked.push("start-gateway");
        Ok(())
    }
    fn self_recovery_ready(&mut self) -> Result<(), String> {
        unreachable!()
    }
    fn reload(&mut self) -> Result<(), String> {
        self.asked.push("reload");
        if self.reloads_fail > 0 {
            self.reloads_fail -= 1;
            return Err("Failed to reload daemon: Connection timed out".to_owned());
        }
        Ok(())
    }
    fn gateway_unit_properties(&mut self) -> Result<String, String> {
        self.shown += 1;
        Ok(self.loaded.unwrap_or(LOADED_AS_WRITTEN).to_owned())
    }
    fn try_restart_gateway(&mut self) -> Result<(), String> {
        self.asked.push("try-restart");
        Ok(())
    }
    fn restart(&mut self, _: &str) -> Result<(), String> {
        unreachable!("a round restarts nothing of OpenClaw's")
    }
    fn last_line(&mut self, _: &str) -> Option<String> {
        unreachable!()
    }
    fn harness_unit_properties(&mut self) -> Result<String, String> {
        self.asked.push("show");
        Ok("Id=lamp-update-harness.service\n\
            LoadState=loaded\n\
            FragmentPath=/etc/systemd/system/lamp-update-harness.service\n\
            DropInPaths=\n\
            UnitFileState=static\n"
            .to_owned())
    }
    fn start_harness_unit(&mut self) -> Result<(), String> {
        self.asked.push("start");
        Ok(())
    }
    fn start_writer_unit(&mut self) -> Result<(), String> {
        unreachable!("never the writer's")
    }
}

struct Lamp {
    root: tempfile::TempDir,
}

impl Lamp {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for folder in [
            "etc/systemd/system",
            "usr/local/bin",
            "usr/local/lib/pai",
            "var/lib/lampos-update",
            "proc",
        ] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        let lamp = Self { root };
        fs::write(
            lamp.at(hermes_install::MEMINFO),
            format!("MemAvailable:   {} kB\n", 4 * NEEDS_AVAILABLE_KB),
        )
        .unwrap();
        lamp
    }
    fn root(&self) -> &Path {
        self.root.path()
    }
    fn records(&self) -> PathBuf {
        self.root.path().join("var/lib/lampos-update")
    }
    fn at(&self, path: &str) -> PathBuf {
        on(self.root(), path)
    }
    fn harness_there(&self) {
        let bin = self.at("/var/lib/pai-tasks/.local/bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("harness"), "").unwrap();
        symlink(
            "/var/lib/pai-tasks/.local/bin/harness",
            self.at("/usr/local/bin/harness"),
        )
        .unwrap();
    }
    fn said(&self) -> Option<OpenclawInstall> {
        record(&self.records())
    }
    fn asked(&self) -> Option<Ask> {
        serde_json::from_slice(&fs::read(self.records().join(ASK)).ok()?).ok()
    }
    fn ask(&self) {
        fs::write(self.records().join(ASK), "{\"version\":1}").unwrap();
    }
    fn unit(&self) -> PathBuf {
        unit_path(self.root())
    }
}

const NODE_BYTES: &[u8] = b"a stand-in for node-v24.22.2-linux-arm64.tar.gz";

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// This build's pins, over the stand-in bytes the runner fetches.
fn kit() -> Kit {
    Kit {
        node_sha256: leak(crate::manifest::sha256_hex(NODE_BYTES)),
        ..Kit::BUILT
    }
}

fn own_ids() -> (String, String) {
    let mine = tempfile::tempfile().unwrap().metadata().unwrap();
    (mine.uid().to_string(), mine.gid().to_string())
}

/// A runner that logs each command and answers it: `id` with the test's
/// own ids, `curl -o` by writing the stand-in Node bytes, `tar` by putting
/// a Node of `node` there, `npm ci` by putting the package at `package`,
/// `install -d` by making the folder; `fail_on` makes the first command
/// holding it fail; `main_pid`, what `systemctl show -p MainPID` prints of
/// the gateway's unit (`""`, none running, by default); the rest with
/// nothing.
struct Runs {
    root: PathBuf,
    log: Rc<RefCell<Vec<String>>>,
    node: &'static str,
    package: &'static str,
    fail_on: Option<&'static str>,
    /// What the failing command answers.
    error: &'static str,
    /// The gateway's `MainPID`: `""` or `"0"` when none runs.
    main_pid: &'static str,
    /// How many of the next `ss` looks find the gateway not listening.
    not_listening: RefCell<u32>,
    /// The gateway's start as `ExecMainStartTimestampMonotonic` says it at
    /// each read, in order, the last one kept; none: not said.
    began: RefCell<Vec<String>>,
    /// How many of the next allow-list adds fail because the gateway is
    /// restarted under them (#8444): each makes the gateway inactive for 2
    /// looks, not listening for 3 more, its process started at 1000 s.
    restart_at_add: RefCell<u32>,
    /// How many of the next `systemctl is-active` looks find it inactive.
    inactive: RefCell<u32>,
    /// Whether the simulated gateway is running after the last systemd job.
    running: Cell<bool>,
    /// Hermes's gateway's `ActiveState`: `inactive` unless a test says
    /// otherwise.
    hermes: &'static str,
}

impl Runs {
    fn new(lamp: &Lamp) -> Self {
        Self {
            root: lamp.root().to_owned(),
            log: Rc::default(),
            node: NODE_VERSION,
            package: VERSION,
            fail_on: None,
            error: "refused",
            main_pid: "",
            not_listening: RefCell::new(0),
            began: RefCell::default(),
            restart_at_add: RefCell::new(0),
            inactive: RefCell::new(0),
            running: Cell::new(true),
            hermes: "inactive",
        }
    }
    fn runner(&self) -> impl FnMut(&[String]) -> Result<String, String> + '_ {
        move |argv: &[String]| {
            let line = argv.join(" ");
            self.log.borrow_mut().push(line.clone());
            if self.fail_on.is_some_and(|wanted| line.contains(wanted)) {
                return Err(self.error.to_owned());
            }
            if gateway_job(argv, "stop") {
                self.running.set(false);
            } else if gateway_job(argv, "restart") || gateway_job(argv, "start") {
                self.running.set(true);
                self.not_listening.replace(0);
            }
            if line.contains(" approvals allowlist add ") {
                let mut restarts = self.restart_at_add.borrow_mut();
                if *restarts > 0 {
                    *restarts -= 1;
                    *self.inactive.borrow_mut() = 2;
                    *self.not_listening.borrow_mut() = 3;
                    *self.began.borrow_mut() = vec![format!("{}\n", 1000 * 1_000_000)];
                    return Err("gateway closed (1012): service restart".into());
                }
            }
            if line.starts_with("systemctl is-active") {
                if !self.running.get() {
                    return Err("inactive".into());
                }
                let mut inactive = self.inactive.borrow_mut();
                if *inactive > 0 {
                    *inactive -= 1;
                    return Err("inactive".into());
                }
            }
            let (uid, gid) = own_ids();
            if line == format!("systemctl show -p MainPID --value -- {UNIT}") {
                Ok(format!("{}\n", self.main_pid))
            } else if argv == GATEWAY_STATE_QUERY {
                let state = if self.running.get() {
                    "active"
                } else {
                    "inactive"
                };
                Ok(format!("{state}\n"))
            } else if line
                == format!(
                    "systemctl show -p ActiveState --value -- {}",
                    hermes_gateway::UNIT
                )
            {
                Ok(format!("{}\n", self.hermes))
            } else if line == "id -g pai" {
                Ok(format!("{gid}\n"))
            } else if argv[0] == "id" {
                Ok(format!("{uid}\n"))
            } else if argv[0] == "df" {
                Ok(
                    "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                    /dev/mmcblk0p2 60000000 1000 20000000 3% /\n"
                        .to_owned(),
                )
            } else if line.contains("--property=ExecMainStartTimestampMonotonic") {
                let mut began = self.began.borrow_mut();
                let said = began.first().cloned().unwrap_or_default();
                if began.len() > 1 {
                    began.remove(0);
                }
                Ok(said)
            } else if argv[0] == "ss" {
                // The gateway listening, unless a test says otherwise.
                if !self.running.get() {
                    return Ok(String::new());
                }
                let mut quiet = self.not_listening.borrow_mut();
                if *quiet > 0 {
                    *quiet -= 1;
                    return Ok(String::new());
                }
                Ok(format!("LISTEN 0 511 127.0.0.1:{PORT} 0.0.0.0:*\n"))
            } else if argv[0] == "install" && argv[1] == "-d" {
                fs::create_dir_all(on(&self.root, argv.last().unwrap())).unwrap();
                Ok(String::new())
            } else if argv[0] == "curl" {
                let out = argv.iter().position(|arg| arg == "-o").unwrap() + 1;
                fs::write(&argv[out], NODE_BYTES).unwrap();
                Ok(String::new())
            } else if line.contains(" tar -xzf ") {
                let dest = argv.iter().position(|arg| arg == "-C").unwrap() + 1;
                put_node(&on(&self.root, &argv[dest]), self.node);
                Ok(String::new())
            } else if line.contains(&format!("{NPM_CI_ENV}=on")) {
                let home = self.namespace_home(argv)?;
                put_package(&home.join("npm"), self.package);
                Ok(String::new())
            } else if line.ends_with(" --version") {
                let home = self.namespace_home(argv)?;
                if !home.join("npm/node_modules/.bin/openclaw").is_file() {
                    return Err("No openclaw in this namespace".into());
                }
                Ok("OpenClaw 2026.11.2\n".into())
            } else {
                Ok(String::new())
            }
        }
    }
    fn namespace_home(&self, argv: &[String]) -> Result<PathBuf, String> {
        if let Some(script) = argv.iter().find(|arg| arg.ends_with("/staged-openclaw-ns")) {
            let contents = fs::read_to_string(script).map_err(|e| e.to_string())?;
            assert!(contents.contains(&format!("mount --bind {} \"$S/h\"", staged::STAGE)));
            return Ok(on(&self.root, staged::STAGE));
        }
        if !argv.iter().any(|arg| arg == NS) || !on(&self.root, NS).is_file() {
            return Err(format!("{NS}: No such file or directory"));
        }
        Ok(on(&self.root, PLACE))
    }
    fn lines(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
    fn position(&self, wanted: &str) -> usize {
        let lines = self.lines();
        lines
            .iter()
            .position(|line| line.contains(wanted))
            .unwrap_or_else(|| panic!("no `{wanted}` in {lines:#?}"))
    }
}

const GATEWAY_STATE_QUERY: [&str; 7] = [
    "systemctl",
    "show",
    "-p",
    "ActiveState",
    "--value",
    "--",
    UNIT,
];

fn gateway_job(argv: &[String], verb: &str) -> bool {
    argv.first().is_some_and(|program| program == "systemctl")
        && argv.get(1).is_some_and(|arg| arg == verb)
        && argv.last().is_some_and(|unit| unit == UNIT)
}

fn put_node(node: &Path, version: &str) {
    let header = node.join("include/node/node_version.h");
    fs::create_dir_all(header.parent().unwrap()).unwrap();
    let mut parts = version.split('.');
    fs::write(
        header,
        format!(
            "#ifndef SRC_NODE_VERSION_H_\n#define NODE_MAJOR_VERSION {}\n#define NODE_MINOR_VERSION {}\n#define NODE_PATCH_VERSION {}\n",
            parts.next().unwrap(),
            parts.next().unwrap(),
            parts.next().unwrap()
        ),
    )
    .unwrap();
    fs::create_dir_all(node.join("bin")).unwrap();
    fs::write(node.join("bin/node"), "").unwrap();
}

fn put_package(npm: &Path, version: &str) {
    let modules = npm.join("node_modules");
    for (name, version) in [("openclaw", version), (SEARXNG_PACKAGE, VERSION)] {
        let path = modules.join(name);
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join("package.json"),
            serde_json::json!({"name": name, "version": version}).to_string(),
        )
        .unwrap();
    }
    let bin = modules.join(".bin/openclaw");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(bin, "").unwrap();
}

fn quiet() -> impl FnMut(&str) {
    |_: &str| {}
}

fn install(lamp: &Lamp, runs: &Runs, at: u64) -> Option<OpenclawInstall> {
    let mut run = runs.runner();
    install_with(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || at,
        &mut quiet(),
        &kit(),
    )
    .unwrap()
}

fn round(lamp: &Lamp, systemd: &mut Fake, skills: bool, at: u64) -> Option<OpenclawInstall> {
    let runs = Runs::new(lamp);
    after_round(
        lamp.root(),
        &lamp.records(),
        sk(skills),
        systemd,
        &mut runs.runner(),
        at,
        Ok(crate::hermes_schedule::Window::Reached),
        &mut quiet(),
    )
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o7777
}

const AS_LAMPOS: &str = "runuser -u pai -- env HOME=/var/lib/pai-openclaw \
     OPENCLAW_STATE_DIR=/var/lib/pai-openclaw/state \
     PATH=/var/lib/pai-openclaw/node/bin:/usr/bin:/bin SHELL=/bin/sh ";

/// #9210 (Seventh's HOLD on #9578): OpenClaw's command there, an older
/// build's or one an install left part way (not [`present`]), never
/// changes the record: `absent` at start and at a round, one whose window
/// is closed and one that waits for Harness alike, so the app's tap is
/// taken. Whether it runs is told from its gateway (`engines::runs`).
#[test]
fn openclaws_command_alone_never_records_it_installed() {
    let lamp = Lamp::new();
    at_start(lamp.root(), &lamp.records(), true, sk(true), 1);
    assert_eq!(lamp.said().unwrap().install, "absent");
    fs::remove_file(lamp.records().join(RECORD)).unwrap();
    let command = lamp.at(OPENCLAW);
    fs::create_dir_all(command.parent().unwrap()).unwrap();
    fs::write(&command, "").unwrap();
    assert!(!present(lamp.root(), sk(true)));
    at_start(lamp.root(), &lamp.records(), true, sk(true), 2);
    let said = lamp.said().unwrap();
    assert_eq!((said.install.as_str(), said.version), ("absent", None));
    write(&lamp.records(), OpenclawInstall::new("absent", None, 3));
    let runs = Runs::new(&lamp);
    after_round(
        lamp.root(),
        &lamp.records(),
        sk(true),
        &mut Fake::default(),
        &mut runs.runner(),
        4,
        Err("not its window".to_owned()),
        &mut quiet(),
    );
    assert_eq!(lamp.said().unwrap().install, "absent", "window closed");
    write(&lamp.records(), OpenclawInstall::new("absent", None, 5));
    round(&lamp, &mut Fake::default(), true, 6);
    assert_eq!(lamp.said().unwrap().install, "absent", "no Harness");
}

/// The skills switch is on by default on a product lamp, with the name the
/// contract fixes. `serve` with OpenClaw off takes an earlier record and ask
/// away; no ask, nothing runs.
#[test]
fn the_skills_switch_is_on_by_default_on_a_product_lamp_only() {
    const { assert!(SKILLS_PRODUCT_DEFAULT) };
    assert_eq!(SKILLS_SWITCH, "LAMP_OPENCLAW_SKILLS");
    let default = SKILLS_PRODUCT_DEFAULT;
    assert!(wanted(None, true, default));
    assert!(!wanted(None, false, default));
    assert!(!wanted(Some("off"), true, default));
    assert!(wanted(Some("on"), false, default));
    let lamp = Lamp::new();
    at_start(lamp.root(), &lamp.records(), true, sk(true), 1);
    assert_eq!(lamp.said().unwrap().install, "absent");
    lamp.ask();
    at_start(lamp.root(), &lamp.records(), false, sk(true), 2);
    assert_eq!(lamp.said(), None);
    assert_eq!(lamp.asked(), None);
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 3), None);
    assert!(runs.lines().is_empty());
}

/// With Harness there, a round writes the gateway's unit (reloading
/// systemd), asks and starts Harness's one-shot, `installing`. The one-shot
/// fetches the pinned Node and package as root, checks them, unpacks and
/// installs them as `lampos`, makes the gateway's token once and the
/// config's gateway block, writes the namespace script and the wrapper,
/// root's 0755, and restarts the gateway only if it runs (never enables or
/// starts it): `installed`.
#[test]
fn on_with_harness_there_installs_the_pinned_openclaw_as_lampos() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let mut systemd = Fake::default();
    let said = round(&lamp, &mut systemd, true, 10).unwrap();
    assert_eq!(said.install, "installing");
    assert_eq!(systemd.asked, ["reload", "reload", "show", "start"]);
    assert_eq!(fs::read_to_string(lamp.unit()).unwrap(), UNIT_TEXT);
    assert_eq!(
        lamp.asked(),
        Some(Ask {
            version: 1,
            remove: false,
            skills: true,
            tasks: false,
            one_path: false,
            by_default: false,
        })
    );
    assert_eq!(round(&lamp, &mut systemd, true, 11), None, "one at a time");

    let runs = Runs::new(&lamp);
    let said = install(&lamp, &runs, 20).unwrap();
    assert_eq!(said.install, "installed", "{:#?}", runs.lines());
    assert_eq!(said.version.as_deref(), Some(VERSION));
    assert_eq!(said.node.as_deref(), Some(NODE_VERSION));
    assert_eq!(lamp.asked(), None, "answered");
    let lines = runs.lines();
    assert!(
        lines.iter().any(|line| line.starts_with(&format!(
            "curl -fsSL --proto =https --tlsv1.2 --max-filesize {MOST_BYTES} -o /"
        )) && line.contains(&format!("/{DOWNLOADS}"))
            && line.ends_with(&format!(" {NODE_URL}"))),
        "{lines:#?}"
    );
    assert_eq!(
        lines.iter().filter(|line| line.starts_with("curl")).count(),
        1,
        "only Node is fetched by lamp-update: npm fetches the locked tree"
    );
    let (uid, gid) = own_ids();
    let stage_script = lines[runs.position(NPM_CI_ENV)]
        .split_whitespace()
        .last()
        .unwrap();
    assert!(stage_script.ends_with("/staged-openclaw-ns"));
    let ns = format!(
        "PAI_NS_UID={uid} PAI_NS_GID={gid} {{}}/usr/bin/unshare --map-root-user --mount --pid --fork --kill-child --mount-proc --propagation private /bin/sh {stage_script}"
    );
    for wanted in [
        format!("{AS_LAMPOS}tar -xzf "),
        format!(
            "{AS_LAMPOS}{}",
            ns.replace("{}", &format!("{NPM_CI_ENV}=on "))
        ),
        format!("{AS_LAMPOS}{} --version", ns.replace("{}", "")),
        format!("-C {}/node --strip-components=1", staged::STAGE),
        format!("install -d -o pai -g pai -m 0700 {PLACE}"),
        format!("install -d -o pai -g pai -m 0700 {STATE}"),
        format!("systemctl start {UNIT}"),
        "systemctl try-restart pai-tasks.service".to_owned(),
    ] {
        runs.position(&wanted);
    }
    assert!(
        runs.position(NODE_URL) < runs.position(" tar -xzf ")
            && runs.position(" tar -xzf ") < runs.position(NPM_CI_ENV)
            && runs.position(NPM_CI_ENV) < runs.position(" --version")
            && runs.position(" --version") < runs.position(&format!("systemctl start {UNIT}")),
        "{lines:#?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("runuser") && line.contains(NPM)),
        "npm never runs outside the namespace: {lines:#?}"
    );
    for (path, text) in [(MANIFEST_AT, MANIFEST), (LOCKFILE_AT, LOCKFILE)] {
        assert_eq!(fs::read_to_string(lamp.at(path)).unwrap(), text);
        assert_eq!(mode(&lamp.at(path)), 0o644);
    }
    assert!(
        !lines
            .iter()
            .any(|line| line.starts_with("curl") && line.contains("runuser")),
        "fetched as root, into a root's folder"
    );
    for (path, text) in [
        (WRAPPER, wrapper_text()),
        (NS, ns_text(sk(true))),
        (agent_ns::HOOK_SHIM, agent_ns::HOOK_SHIM_TEXT.to_owned()),
    ] {
        assert_eq!(fs::read_to_string(lamp.at(path)).unwrap(), text);
        assert_eq!(mode(&lamp.at(path)), 0o755);
    }
    let token = fs::read_to_string(lamp.at(GATEWAY_TOKEN)).unwrap();
    let token = token.trim();
    assert_eq!(token.len(), 64);
    assert!(token.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(mode(&lamp.at(GATEWAY_TOKEN)), 0o600);
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(lamp.at(CONFIG)).unwrap()).unwrap();
    assert_eq!(
        config,
        serde_json::json!({
            "gateway": {
                "mode": "local",
                "bind": "loopback",
                "port": 18789,
                "auth": {"mode": "token", "token": token},
            },
        }),
        "the gateway block only"
    );
    assert_eq!(mode(&lamp.at(CONFIG)), 0o600);
    assert!(present(lamp.root(), sk(true)));
    assert!(!present(lamp.root(), sk(false)), "the other skills text");

    // Again: the token is made once, the config's other keys kept, nothing
    // fetched.
    fs::write(
        lamp.at(CONFIG),
        serde_json::to_vec(&serde_json::json!({
            "gateway": config["gateway"],
            "models": {"mode": "merge"},
        }))
        .unwrap(),
    )
    .unwrap();
    fs::remove_file(lamp.at(NS)).unwrap();
    lamp.ask();
    let again = Runs::new(&lamp);
    assert_eq!(install(&lamp, &again, 30).unwrap().install, "installed");
    assert!(!again.lines().iter().any(|line| line.starts_with("curl")));
    assert_eq!(
        fs::read_to_string(lamp.at(GATEWAY_TOKEN)).unwrap().trim(),
        token
    );
    let kept: serde_json::Value =
        serde_json::from_slice(&fs::read(lamp.at(CONFIG)).unwrap()).unwrap();
    assert_eq!(kept["models"]["mode"], "merge");
    assert!(
        !again
            .lines()
            .iter()
            .any(|line| line.contains("try-restart pai-tasks")),
        "pai-tasks is started again only after a new install"
    );
}

/// The wrapper is Hermes's: the forwarder token or nothing; OpenClaw's
/// state folder and the pinned Node's `bin` given. (#6226) One PID
/// namespace for the Gateway and its panes: the gateway's unit makes it
/// (`--pid --fork --kill-child --mount-proc`), every other call joins the
/// running gateway's by its unit's `MainPID`, and with none running a call
/// fails closed, never in a namespace of its own nor in the lamp's.
#[test]
fn the_wrapper_fails_closed_without_the_token_and_runs_only_in_the_namespace() {
    assert!(WRAPPER_TEXT.starts_with("#!/bin/sh\n"));
    assert!(WRAPPER_TEXT.contains(&format!("$(cat {TOKEN} 2>/dev/null)")));
    assert!(WRAPPER_TEXT.contains(&format!(
        "\nT=$(cat {}openclaw 2>/dev/null) && [ -n \"$T\" ] || T=$(cat {TOKEN} 2>/dev/null) && [ -n \"$T\" ] || {{\n",
        crate::hermes_install::ENGINE_TOKEN
    )));
    assert!(WRAPPER_TEXT.contains(&format!("S=$(cat {SEARCH_TOKEN} 2>/dev/null) || S=\n")));
    assert!(WRAPPER_TEXT.contains(&format!(
        "export {TOKEN_ENV}=\"$T\" {SEARCH_TOKEN_ENV}=\"$S\" {STATE_ENV}={STATE} OPENCLAW_NO_AUTO_UPDATE=1 PATH=\"{NODE_BIN}:$PATH\" "
    )));
    assert_eq!(
        NS_FLAGS.join(" "),
        "--map-root-user --mount --pid --fork --kill-child --mount-proc --propagation private"
    );
    // The gateway's path: its own namespaces, only with its unit's switch.
    assert!(WRAPPER_TEXT.contains(&format!(
        "if [ \"$A\" = on ]; then\n  exec /usr/bin/unshare {} {NS} \"$@\"\nfi\n",
        NS_FLAGS.join(" ")
    )));
    assert!(WRAPPER_TEXT.contains(&format!(
        "A=${{{GATEWAY_ENV}-${{{OLD_GATEWAY_ENV}-}}}}\nunset {GATEWAY_ENV} {OLD_GATEWAY_ENV}\n"
    )));
    assert!(UNIT_TEXT.contains(&format!(" {GATEWAY_ENV}=on {OLD_GATEWAY_ENV}=on\n")));
    // Every other call: the gateway's namespaces by systemd's MainPID, its
    // PID namespace the one its children are in, then the caller's ids.
    assert!(WRAPPER_TEXT.contains(&format!(
        "P=$(/usr/bin/systemctl show -p MainPID --value {UNIT} 2>/dev/null) || P=\n"
    )));
    // A pid reused after the gateway stopped is not taken: it must still be
    // in the unit's cgroup.
    let unit_pattern = UNIT.replace('.', r"\.");
    assert!(WRAPPER_TEXT.contains(&format!(
        r#"! grep -q '/{unit_pattern}$' "/proc/$P/cgroup""#
    )));
    assert!(WRAPPER_TEXT.ends_with(&format!(
        "exec /usr/bin/nsenter --user=\"/proc/$P/ns/user\" --mount=\"/proc/$P/ns/mnt\" --pid=\"/proc/$P/ns/pid_for_children\" --preserve-credentials --wd=\"$PWD\" -- /usr/bin/unshare --user --map-user=\"$PAI_NS_UID\" --map-group=\"$PAI_NS_GID\" {OPENCLAW} \"$@\"\n"
    )));
    assert_eq!(WRAPPER_TEXT.matches("exec ").count(), 2);
    assert_eq!(
        WRAPPER_TEXT.matches(OPENCLAW).count(),
        1,
        "only in the gateway's namespaces"
    );
    let folder = tempfile::tempdir().unwrap();
    let printer = folder.path().join("unshare");
    fs::write(
        &printer,
        "#!/bin/sh\necho \"token=$PAI_HERMES_TOKEN search=${PAI_SEARCH_TOKEN-unset} state=$OPENCLAW_STATE_DIR path=$PATH gateway=${PAI_OPENCLAW_GATEWAY-unset} old=${LAMP_OPENCLAW_GATEWAY-unset}\"\necho \"args: $*\"\n",
    )
    .unwrap();
    fs::set_permissions(&printer, fs::Permissions::from_mode(0o755)).unwrap();
    // systemd's answer: 0 (no gateway), or this test's own pid (a process
    // in the caller's own user namespace, so never a gateway's).
    let systemctl = folder.path().join("systemctl");
    let main_pid = folder.path().join("main-pid");
    fs::write(
        &systemctl,
        format!("#!/bin/sh\ncat {}\n", main_pid.to_string_lossy()),
    )
    .unwrap();
    fs::set_permissions(&systemctl, fs::Permissions::from_mode(0o755)).unwrap();
    let token = folder.path().join("hermes-token");
    let own = folder.path().join("engine-token-openclaw");
    let search = folder.path().join("search-token");
    let wrapper = folder.path().join("openclaw");
    fs::write(
        &wrapper,
        WRAPPER_TEXT
            .replace(TOKEN, &token.to_string_lossy())
            .replace(
                crate::hermes_install::ENGINE_TOKEN,
                &folder.path().join("engine-token-").to_string_lossy(),
            )
            .replace(SEARCH_TOKEN, &search.to_string_lossy())
            .replace("/usr/bin/unshare", &printer.to_string_lossy())
            .replace("/usr/bin/nsenter", &printer.to_string_lossy())
            .replace("/usr/bin/systemctl", &systemctl.to_string_lossy()),
    )
    .unwrap();
    let ran_with = |names: &[&str]| {
        let mut command = std::process::Command::new("/bin/sh");
        command
            .arg(&wrapper)
            .args(["gateway", "run"])
            .env("PATH", "/usr/bin:/bin")
            .env_remove(GATEWAY_ENV)
            .env_remove(OLD_GATEWAY_ENV);
        for name in names {
            command.env(name, "on");
        }
        command.output().unwrap()
    };
    // As this build's unit sets them for one train: both, both cleared.
    let ran = |gateway: bool| {
        ran_with(if gateway {
            &[GATEWAY_ENV, OLD_GATEWAY_ENV][..]
        } else {
            &[][..]
        })
    };
    fs::write(&main_pid, "0\n").unwrap();
    let refused = ran(true);
    assert!(!refused.status.success());
    assert!(refused.stdout.is_empty(), "nothing run");
    assert!(String::from_utf8_lossy(&refused.stderr).contains("no forwarder token"));
    fs::write(&token, "tok_0123456789abcdef\n").unwrap();
    let good = ran(true);
    assert!(good.status.success(), "{good:?}");
    let out = String::from_utf8_lossy(&good.stdout);
    // No search token: the variable is there but empty, so OpenClaw leaves
    // `web_search` unavailable; with it, the token in `PAI_SEARCH_TOKEN`.
    assert!(out.contains(&format!(
        "token=tok_0123456789abcdef search= state={STATE} path={NODE_BIN}:/usr/bin:/bin gateway=unset old=unset\n"
    )));
    // A unit of the build before sets only the old name: still the gateway,
    // the same run, the name cleared.
    let old_unit = ran_with(&[OLD_GATEWAY_ENV]);
    assert!(old_unit.status.success(), "{old_unit:?}");
    assert_eq!(old_unit.stdout, good.stdout);
    // OpenClaw's own forwarder token (#10758 part 2) when pai-cloud made it,
    // in the same variable; empty (or missing, above), the shared one.
    fs::write(&own, "tok_openclaw\n").unwrap();
    let out = String::from_utf8_lossy(&ran(true).stdout).into_owned();
    assert!(out.contains("token=tok_openclaw search= state="), "{out}");
    fs::write(&own, "").unwrap();
    assert_eq!(ran(true).stdout, good.stdout);
    fs::remove_file(&own).unwrap();
    fs::write(&search, "srch_0123456789\n").unwrap();
    let out = String::from_utf8_lossy(&ran(true).stdout).into_owned();
    assert!(
        out.contains("token=tok_0123456789abcdef search=srch_0123456789 state="),
        "{out}"
    );
    fs::remove_file(&search).unwrap();
    assert!(out.contains(&format!("args: {} {NS} gateway run\n", NS_FLAGS.join(" "))));
    // A pane with no gateway running, or with a "gateway" in its own user
    // namespace: refused, nothing run, never a namespace of its own.
    for pid in [
        "0".to_owned(),
        "".to_owned(),
        "x1".to_owned(),
        std::process::id().to_string(),
    ] {
        fs::write(&main_pid, format!("{pid}\n")).unwrap();
        let pane = ran(false);
        assert!(!pane.status.success(), "{pid}: {pane:?}");
        assert!(pane.stdout.is_empty(), "{pid}: nothing run");
        assert!(
            String::from_utf8_lossy(&pane.stderr)
                .contains("its gateway (pai-openclaw-gateway.service) is not running"),
            "{pid}: {pane:?}"
        );
    }
}

/// The namespace script is Hermes's, line for line, but for OpenClaw's
/// folder, command and names: the same allow-list and the same steps, with
/// the skills' socket only with the switch on. No Hermes is left in it.
#[test]
fn the_namespace_script_is_hermess_for_openclaw() {
    for (from, _) in ENGINE_EDITS {
        assert!(
            hermes_install::ns_text(true, false).contains(from),
            "`{from}` is not in Hermes's script"
        );
    }
    for skills in [false, true] {
        let with_mode = ns_text(sk(skills));
        assert_eq!(with_mode.matches(NPM_CI_MODE).count(), 1);
        assert!(with_mode.ends_with(&format!("{NPM_CI_MODE}{GATEWAY_RUN}{RUN_LINE}")));
        let checked = std::process::Command::new("/bin/sh")
            .args(["-n", "-c", &with_mode])
            .output()
            .unwrap();
        assert!(checked.status.success(), "{checked:?}");
        let ours = with_mode
            .replacen(NPM_CI_MODE, "", 1)
            .replacen(GATEWAY_RUN, "", 1);
        let hermes = hermes_install::ns_text(skills, false);
        assert!(!ours.to_ascii_lowercase().contains("hermes"), "{ours}");
        assert!(!ours.contains("#5978") && !ours.contains("#6128"));
        assert_eq!(ours.lines().count(), hermes.lines().count());
        for (mine, theirs) in ours.lines().zip(hermes.lines()) {
            if !theirs.to_ascii_lowercase().contains("hermes") && !theirs.contains("#5978") {
                assert_eq!(mine, theirs);
            }
        }
        assert!(ours.contains(&format!(
            "H={PLACE} W={WORK} K={SKILLS}{} S=/tmp/.lampos-ns\n",
            if skills {
                format!(" C={SKILLS_SOCKET}")
            } else {
                String::new()
            }
        )));
        assert!(ours.ends_with(&format!(
            "exec /usr/bin/unshare --user --map-user=\"$U\" --map-group=\"$G\" {OPENCLAW} \"$@\"\n"
        )));
        assert!(ours.contains(&format!("only inside the namespace {WRAPPER} makes")));
        assert_eq!(ours.contains(SKILLS_SOCKET), skills);
    }
    assert!(ns_text(sk(true)).contains("# LAMP_OPENCLAW_SKILLS=on (#6226)"));
    assert_eq!(ALLOWED, [PLACE, WORK, SKILLS]);
}

/// (#8289) Every namespace script runs the unit's `gateway run` through
/// [`GATEWAY_RUN`], once, right before [`RUN_LINE`], and starts there the
/// same OpenClaw [`RUN_LINE`] execs; the unit still starts `gateway run`
/// and its `MainPID` is still the `unshare` with [`NS_FLAGS`].
#[test]
fn the_gateway_runs_as_a_child_of_the_namespaces_shell() {
    for skills in [false, true] {
        for tasks in [false, true] {
            for one_path in [false, true] {
                let text = ns_text(Shown {
                    skills,
                    tasks,
                    one_path,
                });
                assert_eq!(text.matches(GATEWAY_RUN).count(), 1);
                assert!(text.ends_with(&format!("{GATEWAY_RUN}{RUN_LINE}")));
            }
        }
    }
    let run = RUN_LINE
        .strip_prefix("exec ")
        .unwrap()
        .trim_end_matches('\n');
    assert!(GATEWAY_RUN.contains(&format!("  {run} &\n")));
    assert!(GATEWAY_RUN.contains("if [ \"${1-}\" = gateway ] && [ \"${2-}\" = run ]; then\n"));
    assert!(UNIT_TEXT.contains("ExecStart=/usr/local/bin/openclaw gateway run\n"));
    assert!(WRAPPER_TEXT.contains(&format!(
        "exec /usr/bin/unshare {} {NS} \"$@\"\n",
        NS_FLAGS.join(" ")
    )));
}

/// (#8289) [`GATEWAY_RUN`] run by `sh` (dash where there is one, as on a
/// lamp) with a stand-in OpenClaw: a SIGTERM to the shell ends a gateway
/// with no handler of its own and one that stops on it, the shell exiting
/// 0 (a clean stop) within a few seconds; a gateway that fails its stop or
/// exits by itself gives its own status; any other call falls through to
/// [`RUN_LINE`]. The kernel's PID 1 rule itself needs a PID namespace (a
/// lamp's row).
#[test]
fn the_gateway_mode_passes_a_stop_on_and_exits_as_the_gateway_does() {
    use std::time::{Duration, Instant};
    let dir = tempfile::tempdir().unwrap();
    let sh = ["/bin/dash", "/bin/sh"]
        .into_iter()
        .find(|sh| Path::new(sh).exists())
        .unwrap();
    let run = RUN_LINE.strip_prefix("exec ").unwrap();
    let run = run.strip_suffix(" \"$@\"\n").unwrap();
    let cases = [
        ("no-handler", "", "exec sleep 30", true, 0),
        (
            "stops",
            "trap 'exit 0' TERM",
            "while :; do sleep 0.1; done",
            true,
            0,
        ),
        (
            "fails-its-stop",
            "trap 'exit 1' TERM",
            "while :; do sleep 0.1; done",
            true,
            1,
        ),
        ("exits-by-itself", "", "sleep 0.3\nexit 3", false, 3),
    ];
    for (name, handler, body, stop, want) in cases {
        let child = dir.path().join(name);
        let ready = child.with_extension("ready");
        std::fs::write(
            &child,
            format!("#!/bin/sh\n{handler}\n: > \"$OPENCLAW_TEST_READY\"\n{body}\n"),
        )
        .unwrap();
        std::fs::set_permissions(&child, std::fs::Permissions::from_mode(0o755)).unwrap();
        let script = GATEWAY_RUN.replacen(run, &child.to_string_lossy(), 1) + "exit 99\n";
        let started = Instant::now();
        let mut shell = std::process::Command::new(sh)
            .args(["-c", &script, "openclaw-ns", "gateway", "run"])
            .env("OPENCLAW_TEST_READY", &ready)
            .spawn()
            .unwrap();
        if stop {
            // A slow test host may need longer to launch the child than
            // the previous fixed delay. Send TERM only after its trap is set.
            while !ready.is_file() && started.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(10));
            }
            let pid = shell.id().to_string();
            let sent = std::process::Command::new("kill")
                .args(["-TERM", &pid])
                .status()
                .unwrap();
            assert!(sent.success());
            assert!(
                ready.is_file(),
                "{name}: child did not finish installing its signal handler"
            );
        }
        let status = shell.wait().unwrap();
        assert_eq!(status.code(), Some(want), "{name}");
        assert!(started.elapsed() < Duration::from_secs(10), "{name}");
    }
    let other = std::process::Command::new(sh)
        .args([
            "-c",
            &format!("{GATEWAY_RUN}exit 99\n"),
            "openclaw-ns",
            "--version",
        ])
        .status()
        .unwrap();
    assert_eq!(other.code(), Some(99));
}

/// The pins: Node 24 at or past 24.16 (OpenClaw's floor), nodejs.org's
/// linux-arm64 tarball by its SHA-256; the package Harness measured, the
/// registry's tarball by its sha512 integrity.
#[test]
fn the_pins_are_node_24_and_the_measured_package() {
    let parts: Vec<u32> = NODE_VERSION
        .split('.')
        .map(|part| part.parse().unwrap())
        .collect();
    assert!(parts[0] == 24 && parts[1] >= 16, "{NODE_VERSION}");
    for url in [NODE_URL, NODE_ORIGIN] {
        assert!(
            url.starts_with("https://")
                && url.ends_with(&format!(
                    "/v{NODE_VERSION}/node-v{NODE_VERSION}-linux-arm64.tar.gz"
                )),
            "{url}"
        );
    }
    assert!(NODE_URL.starts_with("https://cdn.autonomous.ai/harness/runtime/node/"));
    assert!(NODE_SHA256.len() == 64 && NODE_SHA256.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(VERSION, "2026.11.2");
    assert_eq!(
        PACKAGE_URL,
        format!("https://registry.npmjs.org/openclaw/-/openclaw-{VERSION}.tgz")
    );
    assert!(PACKAGE_INTEGRITY.starts_with("sha512-") && PACKAGE_INTEGRITY.len() == 95);
    // The SearXNG plugin: the release built with this OpenClaw.
    assert_eq!(
        SEARXNG_URL,
        format!("https://registry.npmjs.org/{SEARXNG_PACKAGE}/-/searxng-plugin-{VERSION}.tgz")
    );
    assert!(SEARXNG_INTEGRITY.starts_with("sha512-") && SEARXNG_INTEGRITY.len() == 95);
    assert_eq!(
        SEARXNG_DIR,
        format!("{PREFIX}/node_modules/{SEARXNG_PACKAGE}")
    );
    assert_eq!(
        integrity_of(b""),
        "sha512-z4PhNX7vuL3xVChQ1m2AB9Yg5AULVxXcg/SpIdNs6c5H0NE8XYXysP+DGNKHfuwvY7kxvUdBeoGlODJ6+SfaPg=="
    );
}

/// The lockfile shipped is the pinned one: its SHA-256, a project that
/// wants `openclaw` at [`VERSION`] exactly (as [`MANIFEST`] does), and its
/// `openclaw` the registry tarball at [`PACKAGE_URL`] with
/// [`PACKAGE_INTEGRITY`]; every other package fetched from the registry
/// with a sha512 integrity, or bundled in one that is.
#[test]
fn the_lockfile_pins_the_whole_tree_and_the_measured_package() {
    assert_eq!(
        crate::manifest::sha256_hex(LOCKFILE.as_bytes()),
        LOCKFILE_SHA256
    );
    lockfile_pinned(LOCKFILE, LOCKFILE_SHA256, VERSION).unwrap();
    let manifest: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(
        manifest["dependencies"],
        serde_json::json!({"openclaw": VERSION, "@openclaw/searxng-plugin": VERSION})
    );
    assert_eq!(manifest["private"], true);
    let lock: serde_json::Value = serde_json::from_str(LOCKFILE).unwrap();
    assert_eq!(lock["name"], manifest["name"]);
    assert!(lock["packages"].as_object().unwrap().len() > 100);

    let refused = |text: &str, version: &str| {
        let sha = crate::manifest::sha256_hex(text.as_bytes());
        lockfile_pinned(text, &sha, version).unwrap_err()
    };
    assert!(
        lockfile_pinned(LOCKFILE, &"0".repeat(64), VERSION)
            .unwrap_err()
            .contains("sha256")
    );
    assert!(refused(LOCKFILE, "2026.11.1").contains("wants"));
    let other = LOCKFILE.replacen(PACKAGE_INTEGRITY, "sha512-other", 1);
    assert!(refused(&other, VERSION).contains("the lockfile's openclaw"));
    // The SearXNG plugin is pinned as OpenClaw is: wanted by the project at
    // VERSION, from its tarball with its integrity.
    let plugin = LOCKFILE.replacen(SEARXNG_INTEGRITY, "sha512-other", 1);
    assert!(refused(&plugin, VERSION).contains("the lockfile's @openclaw/searxng-plugin"));
    let mut without = lock.clone();
    without["packages"][""]["dependencies"]
        .as_object_mut()
        .unwrap()
        .remove(SEARXNG_PACKAGE);
    assert!(refused(&without.to_string(), VERSION).contains("wants"));
    let mut loose = lock.clone();
    loose["packages"]["node_modules/zod"]
        .as_object_mut()
        .unwrap()
        .remove("integrity");
    assert!(refused(&loose.to_string(), VERSION).contains("node_modules/zod"));
}

/// A lockfile that is not the pinned one is `pin_mismatch` before anything
/// is fetched or written.
#[test]
fn a_lockfile_not_the_pinned_one_is_refused_before_any_fetch() {
    let lamp = Lamp::new();
    lamp.ask();
    let runs = Runs::new(&lamp);
    let other = Kit {
        lockfile: leak(LOCKFILE.replacen(PACKAGE_INTEGRITY, "sha512-other", 1)),
        ..kit()
    };
    let said = install_with(
        lamp.root(),
        &lamp.records(),
        &mut runs.runner(),
        &mut || 6,
        &mut quiet(),
        &other,
    )
    .unwrap()
    .unwrap();
    assert_eq!(said.error.as_deref(), Some("pin_mismatch"));
    assert!(!runs.lines().iter().any(|line| line.starts_with("curl")));
    assert!(!lamp.at(LOCKFILE_AT).exists() && !lamp.at(NS).exists());
}

/// A Node whose bytes are not the pinned ones is `pin_mismatch`: nothing
/// unpacked or installed, no entry point, the gateway disabled.
#[test]
fn bytes_not_the_pinned_ones_are_refused() {
    let lamp = Lamp::new();
    lamp.ask();
    let runs = Runs::new(&lamp);
    let mut run = runs.runner();
    let said = install_now(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 5,
        &mut quiet(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(said.error.as_deref(), Some("pin_mismatch"));
    assert!(!runs.lines().iter().any(|line| line.contains(" tar ")));
    assert!(!lamp.at(WRAPPER).exists() && !lamp.at(NS).exists());
}

/// A failure at any later step takes the entry points out and stops and
/// a running gateway; its state stays.
#[test]
fn a_failed_install_takes_the_entry_points_out_and_stops_the_gateway() {
    for (fail_on, error) in [
        (NODE_URL, "fetch"),
        (" tar -xzf ", "installer"),
        (NPM_CI_ENV, "installer"),
        ("systemctl start pai-openclaw-gateway.service", "gateway"),
        ("--map-root-user", "no_userns"),
        ("command -v tar", "no_tools"),
    ] {
        let lamp = Lamp::new();
        fs::write(lamp.unit(), UNIT_TEXT).unwrap();
        fs::write(lamp.at(WRAPPER), "old").unwrap();
        fs::write(lamp.at(NS), "old").unwrap();
        lamp.ask();
        let runs = Runs {
            fail_on: Some(fail_on),
            ..Runs::new(&lamp)
        };
        let said = install(&lamp, &runs, 7).unwrap();
        assert_eq!(said.error.as_deref(), Some(error), "{fail_on}");
        assert!(
            !lamp.at(WRAPPER).exists() && !lamp.at(NS).exists(),
            "{fail_on}"
        );
        runs.position(&format!("systemctl stop {UNIT}"));
    }
    // A Node or package not at the pin after its step: version.
    for (node, package) in [("24.22.1", VERSION), (NODE_VERSION, "2026.11.1")] {
        let lamp = Lamp::new();
        lamp.ask();
        let runs = Runs {
            node,
            package,
            ..Runs::new(&lamp)
        };
        assert_eq!(
            install(&lamp, &runs, 8).unwrap().error.as_deref(),
            Some("version")
        );
    }
}

/// #8225 (lamp-52e6, 21 Nov 15:39): the install's `gateway` block check
/// joined the running gateway, which restarted under it, and the check was
/// killed ("...: Killed" from `runuser`). A check ended by a signal or past
/// its bound gave no verdict: the live config stays as it was, nothing is
/// taken out, the record is not `failed`/`config`, and the line says the
/// next round tries again. A check that ran and exited non-zero is still a
/// refusal: `failed`/`config`, the entry points taken out.
#[test]
fn an_install_check_killed_or_timed_out_takes_nothing_out_and_a_refusal_still_fails() {
    let theirs = r#"{"models": {"mode": "merge"}}"#;
    let set_up = || {
        let lamp = Lamp::new();
        fs::write(lamp.unit(), UNIT_TEXT).unwrap();
        fs::create_dir_all(lamp.at(STATE)).unwrap();
        put_node(&lamp.at(NODE_DIR), NODE_VERSION);
        put_package(&lamp.at(PREFIX), VERSION);
        fs::write(lamp.at(LOCKFILE_AT), LOCKFILE).unwrap();
        fs::write(lamp.at(CONFIG), theirs).unwrap();
        fs::write(lamp.at(WRAPPER), "old").unwrap();
        fs::write(lamp.at(NS), "old").unwrap();
        fs::write(lamp.at(SKILL_START), "old").unwrap();
        write(&lamp.records(), OpenclawInstall::installed(1));
        lamp.ask();
        lamp
    };
    let check = "runuser -u pai -- env OPENCLAW_CONFIG_PATH=/x /usr/local/bin/openclaw config validate --json";
    for error in [
        leak(format!("{check}: Killed")),
        leak(format!("{check}: some output\nTerminated")),
        leak(format!(
            "{check}: update query ended with signal: 9 (SIGKILL)"
        )),
        leak(format!(
            "{check}: did not end within 90 s: it ran on, or a child it left held its output"
        )),
        "OpenClaw's own config check refused it (status killed): ",
        "OpenClaw's own config check ran past 60 s",
    ] {
        let lamp = set_up();
        let runs = Runs {
            fail_on: Some("config validate --json"),
            error,
            ..Runs::new(&lamp)
        };
        let mut lines = Vec::new();
        let said = install_with(
            lamp.root(),
            &lamp.records(),
            &mut runs.runner(),
            &mut || 7,
            &mut |line: &str| lines.push(line.to_owned()),
            &kit(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(said.install, "installed", "{error}: {said:?}");
        assert_eq!(lamp.said(), Some(said), "{error}");
        assert_eq!(
            fs::read_to_string(lamp.at(CONFIG)).unwrap(),
            theirs,
            "{error}"
        );
        for path in [WRAPPER, NS] {
            assert!(lamp.at(path).exists(), "{path} taken out on {error}");
        }
        // The ask has the one run path off, so skill-start goes by the
        // launcher's own rule, now first in every one-shot (#9041), never
        // by the check.
        assert!(
            lines.contains(&format!("{SKILL_START} taken out: the one run path is off")),
            "{error}: {lines:#?}"
        );
        assert!(
            !runs
                .lines()
                .iter()
                .any(|line| line == &format!("systemctl stop {UNIT}")),
            "{error}"
        );
        assert!(
            lines.iter().any(
                |line| line.contains("OpenClaw's config check did not finish (")
                    && line
                        .contains("): not checked now, kept as it was; the next round tries again")
            ),
            "{error}: {lines:#?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("refused it:")),
            "{error}: {lines:#?}"
        );
    }

    // #9210 (Seventh's P2, Fifth's): under the round's own `installing`,
    // with the command placed already, the record goes to `failed`
    // (`interrupted`, retried in the next window), never `absent` or an
    // `installed` with no version, either of which the app is told as
    // installed and would refuse its tap.
    let lamp = set_up();
    write(&lamp.records(), OpenclawInstall::new("installing", None, 1));
    let runs = Runs {
        fail_on: Some("config validate --json"),
        error: leak(format!("{check}: Killed")),
        ..Runs::new(&lamp)
    };
    let said = install(&lamp, &runs, 7).unwrap();
    assert!(lamp.at(OPENCLAW).is_file());
    assert_eq!(
        (said.install.as_str(), said.error.as_deref(), said.version),
        ("failed", Some("interrupted"), None)
    );

    // With no usable previous command, OpenClaw's own refusal still
    // fails the install and takes its entry points out.
    let lamp = set_up();
    fs::remove_file(lamp.at(OPENCLAW)).unwrap();
    let runs = Runs {
        fail_on: Some("config validate --json"),
        error: "models.mode: Unrecognized key",
        ..Runs::new(&lamp)
    };
    let said = install(&lamp, &runs, 8).unwrap();
    assert_eq!(
        (said.install.as_str(), said.error.as_deref()),
        ("failed", Some("config"))
    );
    assert_eq!(fs::read_to_string(lamp.at(CONFIG)).unwrap(), theirs);
    assert!(!lamp.at(WRAPPER).exists() && !lamp.at(NS).exists());
}

/// Off: a round asks the one-shot to stop the gateway and take the entry
/// points out; once they are gone, the round takes the unit out itself.
#[test]
fn the_switch_off_stops_the_gateway_and_takes_everything_out() {
    let lamp = Lamp::new();
    lamp.harness_there();
    fs::write(lamp.unit(), UNIT_TEXT).unwrap();
    fs::write(lamp.at(WRAPPER), wrapper_text()).unwrap();
    fs::write(lamp.at(NS), ns_text(sk(true))).unwrap();
    let mut systemd = Fake::default();
    assert!(after_round_off(
        lamp.root(),
        &lamp.records(),
        &mut systemd,
        &mut quiet()
    ));
    assert!(lamp.asked().unwrap().remove);
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 9), None);
    assert_eq!(
        runs.lines()[0],
        format!("systemctl stop {UNIT}"),
        "the gateway stopped first"
    );
    assert!(!lamp.at(WRAPPER).exists() && !lamp.at(NS).exists());
    assert!(lamp.unit().exists(), "the round's to take out");
    let mut systemd = Fake::default();
    assert!(!after_round_off(
        lamp.root(),
        &lamp.records(),
        &mut systemd,
        &mut quiet()
    ));
    assert!(!lamp.unit().exists());
    assert_eq!(systemd.asked, ["stop-gateway", "reload"]);
}

/// The gateway's unit: through the wrapper as `lampos`, from OpenClaw's
/// state, started again whenever it exits, below the lamp's services
/// (`Nice`, `CPUWeight`) with no CPU cap (lamp-ee17, 30 Nov: capped at one
/// core its boot to ready took about twice as long).
#[test]
fn the_gateway_unit_runs_through_the_wrapper_as_lampos_with_caps() {
    let lines: Vec<&str> = UNIT_TEXT.lines().collect();
    for wanted in [
        "User=pai",
        "Group=pai",
        "ExecStart=/usr/local/bin/openclaw gateway run",
        "WorkingDirectory=/var/lib/pai-openclaw/state",
        "Restart=always",
        "RestartSec=10",
        // (#8320) room for a first-start drain (~80 s) before a SIGKILL
        "TimeoutStopSec=150",
        "Nice=10",
        "CPUWeight=20",
        "Environment=HOME=/var/lib/pai-openclaw OPENCLAW_STATE_DIR=/var/lib/pai-openclaw/state PAI_OPENCLAW_GATEWAY=on LAMP_OPENCLAW_GATEWAY=on",
        "MemoryMax=2500M",
        "[Install]",
        "WantedBy=multi-user.target",
        "NoNewPrivileges=yes",
    ] {
        assert!(lines.contains(&wanted), "{wanted} missing");
    }
    // (#6226: RAM floor) Node's heap limit left as it is.
    assert!(!UNIT_TEXT.contains("NODE_OPTIONS") && UNIT_TEXT.contains("(#6226: RAM floor)"));
    // (the owner on #6226) always on: no memory throttle, only the guard.
    assert!(!UNIT_TEXT.contains("MemoryHigh"));
    // (lamp-ee17, 30 Nov) low priority, but no CPU cap: idle cores are its.
    assert!(!lines.iter().any(|line| line.starts_with("CPUQuota")));
    assert_eq!(
        WANTS,
        format!("/etc/systemd/system/multi-user.target.wants/{UNIT}")
    );
    assert_eq!(UNIT, "pai-openclaw-gateway.service");
    assert!(UNIT_TEXT.contains(&format!("port {PORT}")));
}

/// #8238: OpenClaw 2026.11.2 answers a change of its `gateway` keys with a
/// "full process restart (supervisor restart)" that exits 0, which
/// `Restart=on-failure` took as done and left the gateway down (lamp-52e6,
/// 21 Nov 21:18). The unit starts it again on any exit; a crash loop still
/// stops at the start limit (in `[Unit]`, where systemd reads it), and a
/// `systemctl stop` (every stop lamp-update and pai-setup make) still
/// stops it, as systemd never restarts a unit stopped by a job.
#[test]
fn the_gateway_starts_again_after_its_own_supervisor_restart() {
    for text in [UNIT_TEXT.to_owned(), unit_text_for(one_path())] {
        let restart: Vec<&str> = text
            .lines()
            .filter(|line| line.starts_with("Restart="))
            .collect();
        assert_eq!(restart, ["Restart=always"], "{text}");
        let unit = &text[..text.find("[Service]").unwrap()];
        assert!(unit.contains("\nStartLimitIntervalSec=600\n"), "{text}");
        assert!(unit.contains("\nStartLimitBurst=5\n"), "{text}");
    }
}

/// #8238: a lamp running the earlier unit (`Restart=on-failure`, on
/// stable since 11 Nov) gets the new text from its next round: the bytes
/// differ, so the round writes it whole and reloads systemd, which a
/// running gateway's restart policy follows with no restart of its own.
/// OpenClaw isn't installed here, so nothing is started; a gateway left
/// down on a lamp with it: `a_round_starts_a_gateway_left_down_only_while_it_is_wanted`.
#[test]
fn an_earlier_on_failure_unit_is_written_again_by_the_next_round() {
    let lamp = Lamp::new();
    let earlier = UNIT_TEXT.replace("Restart=always\n", "Restart=on-failure\n");
    assert_ne!(earlier, UNIT_TEXT);
    fs::write(lamp.unit(), &earlier).unwrap();
    let mut systemd = Fake::default();
    round_said(&lamp, &mut systemd);
    assert_eq!(fs::read_to_string(lamp.unit()).unwrap(), UNIT_TEXT);
    assert_eq!(systemd.asked, ["reload"], "reloaded, nothing restarted");
}

/// #8238 (the first builder's 21:56, Migrate's and Twelve's HOLDs): a
/// gateway the bug already left down is started by the next round while
/// [`gateway_wanted`] says wanted (always with the switch off), one past its
/// start limit after its `reset-failed`, said once; never while not wanted
/// (#8105's stop), and a running one gets nothing.
#[test]
fn a_round_starts_a_gateway_left_down_only_while_it_is_wanted() {
    let lamp = Lamp::new();
    lamp.harness_there();
    round(&lamp, &mut Fake::default(), true, 1);
    assert_eq!(
        install(&lamp, &Runs::new(&lamp), 2).unwrap().install,
        "installed"
    );
    let hermes = Said {
        default: Some("hermes".to_owned()),
    };
    let at = |gateway: Gateway, state: &'static str, at: u64| {
        let mut systemd = Fake {
            gateway: Some(state),
            ..Fake::default()
        };
        let mut said = Vec::new();
        after_round_with(
            lamp.root(),
            &lamp.records(),
            sk(true),
            gateway,
            true,
            &mut systemd,
            &mut Runs::new(&lamp).runner(),
            at,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut |line: &str| said.push(line.to_owned()),
        );
        (systemd.asked, said)
    };
    let off = gateway_wanted(false, None);
    let (asked, _) = at(off, "inactive", 3);
    assert!(
        asked.ends_with(&["gateway-state", "start-gateway"]),
        "{asked:?}"
    );
    let (asked, said) = at(off, "failed", 4);
    assert!(
        asked.ends_with(&["gateway-state", "reset-failed", "start-gateway"]),
        "{asked:?}"
    );
    assert_eq!(
        said.iter()
            .filter(|line| line.contains("reset-failed"))
            .count(),
        1,
        "{said:?}"
    );
    let (asked, _) = at(off, "active", 5);
    assert!(!asked.contains(&"start-gateway"), "{asked:?}");
    // The switch on, OpenClaw not the default: left down.
    let (asked, _) = at(gateway_wanted(true, Some(hermes)), "inactive", 6);
    assert!(!asked.contains(&"start-gateway"), "{asked:?}");
    let (asked, _) = at(gateway_wanted(true, None), "failed", 7);
    assert!(!asked.contains(&"start-gateway"), "{asked:?}");
    assert!(!asked.contains(&"reset-failed"), "{asked:?}");
}

/// #8238 (Thirteen's HOLD, the first builder's 05:02): with the switch on,
/// the 10 s look between rounds leaves a `failed` gateway to the next
/// round, which is the only one to reset it, so `StartLimitBurst` still
/// ends a crash loop between rounds.
#[test]
fn only_a_round_resets_a_failed_gateway() {
    let lamp = Lamp::new();
    lamp.harness_there();
    round(&lamp, &mut Fake::default(), true, 1);
    assert_eq!(
        install(&lamp, &Runs::new(&lamp), 2).unwrap().install,
        "installed"
    );
    round(&lamp, &mut Fake::default(), true, 3);
    let wanted = gateway_wanted(
        true,
        Some(Said {
            default: Some("openclaw".to_owned()),
        }),
    );
    assert_eq!(wanted, Gateway::Wanted);
    for _ in 0..2 {
        let mut systemd = Fake {
            gateway: Some("failed"),
            active: Some("inactive"),
            ..Fake::default()
        };
        let mut said = Vec::new();
        keep_between_rounds(
            lamp.root(),
            &mut systemd,
            wanted,
            false,
            &mut |line: &str| said.push(line.to_owned()),
        );
        assert_eq!(systemd.asked, ["state", "gateway-state"]);
        assert!(said.is_empty(), "{said:?}");
    }
    let mut systemd = Fake {
        gateway: Some("failed"),
        ..Fake::default()
    };
    after_round_with(
        lamp.root(),
        &lamp.records(),
        sk(true),
        wanted,
        true,
        &mut systemd,
        &mut Runs::new(&lamp).runner(),
        4,
        Ok(crate::hermes_schedule::Window::Reached),
        &mut quiet(),
    );
    assert!(
        systemd
            .asked
            .ends_with(&["gateway-state", "reset-failed", "start-gateway"]),
        "{:?}",
        systemd.asked
    );
}

/// #8238 (the first builder's 04:59): a first install whose gateway hit
/// its start limit (`failed`, which refuses a restart until reset) resets
/// it before its restart, and is installed, not failed at "gateway".
#[test]
fn a_first_install_resets_a_gateway_past_its_start_limit_before_its_restart() {
    let lamp = Lamp::new();
    fs::write(lamp.unit(), UNIT_TEXT).unwrap();
    lamp.ask();
    let runs = Runs::new(&lamp);
    runs.running.set(false);
    let mut inner = runs.runner();
    let mut reset = false;
    let mut run = |argv: &[String]| {
        let line = argv.join(" ");
        reset |= line == format!("systemctl reset-failed {UNIT}");
        if line == format!("systemctl start {UNIT}") && !reset {
            return Err(format!(
                "Job for {UNIT} failed. See \"systemctl status\": start request repeated too quickly"
            ));
        }
        inner(argv)
    };
    let said = install_with(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 1,
        &mut quiet(),
        &kit(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        (said.install.as_str(), said.error.as_deref()),
        ("installed", None)
    );
    drop(inner);
    assert!(runs.running.get());
    assert!(
        runs.position(&format!("systemctl reset-failed {UNIT}"))
            < runs.position(&format!("systemctl start {UNIT}"))
    );
}

/// (#6226) npm hung 38 min at its extract on lamp-c0a4 with no output
/// flags: `npm ci` runs with `--loglevel=http` (and no install scripts),
/// and each long step under a hard 20 min bound. One that runs past it
/// ends `failed` with `timeout`, never `installing` for good.
#[test]
fn npm_ci_runs_with_output_and_a_long_step_past_its_bound_is_timeout() {
    assert!(NPM_CI_MODE.contains(&format!(
        "{NODE} {NPM} ci --omit=dev --ignore-scripts --no-audit --no-fund --no-update-notifier --loglevel=http\n"
    )));
    assert!(NPM_CI_MODE.contains(&format!("cd {PREFIX} ")));
    let lamp = Lamp::new();
    fs::write(lamp.unit(), UNIT_TEXT).unwrap();
    lamp.ask();
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 1).unwrap().install, "installed");
    for step in [NODE_URL, " tar -xzf ", NPM_CI_ENV] {
        let lamp = Lamp::new();
        lamp.ask();
        let runs = Runs {
            fail_on: Some(step),
            error: "runuser ... did not end within 1200 s: stopped",
            ..Runs::new(&lamp)
        };
        let said = install(&lamp, &runs, 2).unwrap();
        assert_eq!(
            (said.install.as_str(), said.error.as_deref()),
            ("failed", Some("timeout")),
            "{step}"
        );
        assert_eq!(lamp.said(), Some(said));
    }
    assert_eq!(STEP_WITHIN, Duration::from_secs(20 * 60));
}

/// (#6226) OpenClaw needs Node >=24.16 (<25) or >=26.1: the lamp's own
/// pinned Node is one, and a Node below it found after the unpacking is
/// refused as `old_node`, named, with nothing put in reach of `lampos`.
#[test]
fn a_node_below_what_openclaw_runs_on_is_old_node() {
    assert!(node_supported(NODE_VERSION));
    for good in ["24.16.0", "24.22.2", "26.1.0", "27.0.0"] {
        assert!(node_supported(good), "{good}");
    }
    for bad in ["24.15.9", "22.12.0", "25.0.0", "26.0.0", "24", "x.y.z"] {
        assert!(!node_supported(bad), "{bad}");
    }
    let lamp = Lamp::new();
    lamp.ask();
    let runs = Runs {
        node: "24.15.0",
        ..Runs::new(&lamp)
    };
    let mut lines = Vec::new();
    let said = install_with(
        lamp.root(),
        &lamp.records(),
        &mut runs.runner(),
        &mut || 3,
        &mut |line: &str| lines.push(line.to_owned()),
        &kit(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(said.error.as_deref(), Some("old_node"));
    assert!(
        lines
            .iter()
            .any(|line| line.contains("24.15.0, below what OpenClaw runs on")),
        "{lines:?}"
    );
    assert!(!runs.lines().iter().any(|line| line.contains(NPM_CI_ENV)));
    assert!(!lamp.at(WRAPPER).exists());
}

/// (#6226) The wrapper the lamp runs, as tried by hand on lamp-c0a4:
/// the pinned Node first on `PATH`, OpenClaw's state folder, the forwarder
/// token from its file, root's 0755, and each path ending in `exec`, so no
/// shell of the wrapper stays above OpenClaw.
#[test]
fn the_wrapper_puts_the_lamps_node_first_and_ends_in_exec() {
    assert!(WRAPPER_TEXT.contains(&format!("PATH=\"{NODE_BIN}:$PATH\"")));
    assert_eq!(NODE_BIN, "/var/lib/pai-openclaw/node/bin");
    assert!(WRAPPER_TEXT.contains(&format!("{STATE_ENV}={STATE}")));
    assert!(WRAPPER_TEXT.contains(&format!("{TOKEN_ENV}=\"$T\"")));
    let last = WRAPPER_TEXT.lines().last().unwrap();
    assert!(last.starts_with("exec "), "{last}");
    let lamp = Lamp::new();
    fs::write(lamp.unit(), UNIT_TEXT).unwrap();
    lamp.ask();
    let runs = Runs::new(&lamp);
    install(&lamp, &runs, 4).unwrap();
    assert_eq!(
        fs::read_to_string(lamp.at(WRAPPER)).unwrap(),
        wrapper_text()
    );
    assert_eq!(mode(&lamp.at(WRAPPER)), 0o755);
}

/// Each fetch, the unpacking and `npm ci` get [`LONG_STEP_WITHIN`]
/// ([`STEP_WITHIN`] and the most it may be frozen, as Hermes's stage);
/// OpenClaw's other steps the plain bound.
#[test]
fn openclaw_s_long_steps_get_the_long_bound() {
    let downloads = Downloads::make().unwrap();
    let file = downloads.file("node.tar.gz").to_string_lossy().into_owned();
    let unpack = as_lampos(&["tar", "-xzf", file.as_str()]);
    assert!(runs_long_step(&unpack));
    assert_eq!(install::bound_of(&unpack), LONG_STEP_WITHIN);
    let npm = in_namespace("1000", "1000", true, &[]);
    assert!(runs_long_step(&npm));
    assert_eq!(install::bound_of(&npm), LONG_STEP_WITHIN);
    assert_eq!(
        LONG_STEP_WITHIN,
        STEP_WITHIN + crate::hermes_schedule::MOST_FROZEN
    );
    assert!(
        LONG_STEP_WITHIN <= Duration::from_secs(3600),
        "the one-shot's hour"
    );
    let version = in_namespace("1000", "1000", false, &["--version"]);
    assert!(!runs_long_step(&version));
    assert_eq!(install::bound_of(&version), crate::world::RESTART_WITHIN);
}

/// The one-shot installs OpenClaw after Hermes, whatever Hermes's did.
#[test]
fn the_one_shot_installs_openclaw_after_hermes() {
    let lamp = Lamp::new();
    lamp.harness_there();
    fs::write(lamp.records().join(hermes_install::ASK), "{\"version\":1}").unwrap();
    lamp.ask();
    let runs = Runs::new(&lamp);
    let mut run = runs.runner();
    hermes_install::one_shot(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 3,
        &mut quiet(),
    )
    .unwrap();
    let hermes = runs.position(hermes_install::INSTALLER_FILE);
    let openclaw = runs.position(NODE_URL);
    assert!(hermes < openclaw, "{:#?}", runs.lines());
    assert!(hermes_install::record(&lamp.records()).is_some());
    assert!(lamp.said().is_some());
}

/// Turns: Hermes's install under way leaves OpenClaw's ask for the same
/// one-shot (#7019), and OpenClaw's holds Hermes's; one stuck past its
/// bound holds nothing.
#[test]
fn the_two_installs_take_turns_in_the_one_shot() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let hermes = serde_json::json!({"install": "installing", "revision": 1, "at_unix_ms": 100});
    fs::write(
        lamp.records().join(hermes_install::RECORD),
        hermes.to_string(),
    )
    .unwrap();
    let mut systemd = Fake::default();
    assert_eq!(round(&lamp, &mut systemd, false, 200), None);
    assert!(lamp.asked().is_some(), "asked, for after Hermes's");
    assert!(!systemd.asked.contains(&"start"));
    let stuck = 100 + hermes_install::STUCK_AFTER.as_millis() as u64;
    assert_eq!(
        round(&lamp, &mut systemd, false, stuck).unwrap().install,
        "installing"
    );
    assert!(lamp.asked().is_some());

    // And the other way: OpenClaw's under way holds Hermes's.
    fs::remove_file(lamp.records().join(hermes_install::RECORD)).unwrap();
    let held = hermes_install::after_round(
        lamp.root(),
        &lamp.records(),
        hermes_install::Shown::default(),
        &mut systemd,
        stuck + 1,
        Ok(crate::hermes_schedule::Window::Reached),
        &mut quiet(),
    );
    assert_eq!(held, None);
    assert!(!lamp.records().join(hermes_install::ASK).exists());
}

/// #7019: with Hermes's install under way, OpenClaw's ask is still written,
/// so the one-shot running Hermes's reads it after Hermes and lays out
/// OpenClaw's wrapper; no second one-shot is started.
#[test]
fn openclaw_asks_while_hermes_s_install_is_under_way() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let hermes = serde_json::json!({"install": "installing", "revision": 1, "at_unix_ms": 100});
    fs::write(
        lamp.records().join(hermes_install::RECORD),
        hermes.to_string(),
    )
    .unwrap();
    let mut systemd = Fake::default();
    assert_eq!(round(&lamp, &mut systemd, false, 200), None);
    assert!(lamp.asked().is_some(), "OpenClaw's ask is written");
    assert!(!systemd.asked.contains(&"start"), "no second one-shot");
}

/// Heron's HOLD on #7942: `npm ci` paused for a hot board 2 min in, kept
/// frozen 38 min (past [`STEP_WITHIN`], under `MOST_FROZEN`), then 3 min
/// more to finish: the watch never stops it, and the step's 43 min are
/// inside its bound, so it is not recorded `timeout` on the thaw.
#[test]
fn a_long_step_frozen_past_20_min_for_heat_is_not_timed_out() {
    use crate::hermes_schedule::{Act, Lease, Watch};
    const MIN: u64 = 60_000;
    let lease = Lease::Fresh {
        boot: "a".into(),
        physical: Some(false),
        no_slide: false,
    };
    let npm = in_namespace("1000", "1000", true, &[]);
    let mut watch = Watch::default();
    assert_eq!(watch.look_with_heat(0, Ok(()), false, &lease), Act::Nothing);
    assert_eq!(
        watch.look_with_heat(2 * MIN, Ok(()), true, &lease),
        Act::Pause
    );
    for at in (3..40).map(|minute| minute * MIN) {
        assert_eq!(watch.look_with_heat(at, Ok(()), true, &lease), Act::Nothing);
    }
    assert_eq!(
        watch.look_with_heat(40 * MIN, Ok(()), false, &lease),
        Act::Resume
    );
    assert_eq!(
        watch.look_with_heat(43 * MIN, Ok(()), false, &lease),
        Act::Nothing
    );
    let step = Duration::from_millis(43 * MIN);
    assert!(step > STEP_WITHIN, "the old bound killed it as timeout");
    assert!(step < install::bound_of(&npm), "not timed out");
}

/// #7879: a pause for heat freezes the one-shot and says so in one line,
/// and the resume thaws it with one line.
#[test]
fn the_watch_pauses_openclaws_install_for_heat_with_a_line_each_way() {
    use crate::hermes_schedule::{Act, carry_out_turns};
    let lamp = Lamp::new();
    let records = lamp.records();
    fs::write(
        records.join(RECORD),
        serde_json::json!({"install": "installing", "revision": 1, "at_unix_ms": 1}).to_string(),
    )
    .unwrap();
    let mut systemd = Fake {
        active: Some("activating"),
        ..Fake::default()
    };
    let mut lines = Vec::new();
    let mut say = |line: &str| lines.push(line.to_owned());
    for act in [Act::Pause, Act::Resume] {
        assert_eq!(
            carry_out_turns(&act, &records, &mut systemd, 2, &mut say),
            Carried::Done
        );
    }
    assert_eq!(systemd.asked, ["state", "freeze", "state", "thaw"]);
    assert_eq!(
        lines,
        [
            "OpenClaw's install pauses while the board is hot (board/heat)",
            "OpenClaw's install goes on: the board is no longer hot and the voice is quiet",
        ]
    );
    // The turn passed to Hermes during the pause: the resume says so, not
    // that the board cooled (Heron's P3 on #7942).
    fs::write(
        records.join(hermes_install::RECORD),
        serde_json::json!({"install": "installing", "revision": 1, "at_unix_ms": 1}).to_string(),
    )
    .unwrap();
    lines.clear();
    let mut say = |line: &str| lines.push(line.to_owned());
    assert_eq!(
        carry_out_turns(&Act::Resume, &records, &mut systemd, 3, &mut say),
        Carried::Done
    );
    assert_eq!(
        lines,
        [
            "the pause for a hot board ends: the turn passed to Hermes's install, which heat does not pause"
        ]
    );
}

/// One watch for both: a freeze with OpenClaw's install alone under way is
/// said as OpenClaw's; a stop with both under way records both stopped.
#[test]
fn the_watch_freezes_and_stops_either_install() {
    use crate::hermes_schedule::{Act, carry_out_turns};
    let lamp = Lamp::new();
    let records = lamp.records();
    let installing = |at: u64| {
        serde_json::json!({"install": "installing", "revision": 1, "at_unix_ms": at}).to_string()
    };
    fs::write(records.join(RECORD), installing(1)).unwrap();
    let mut systemd = Fake {
        active: Some("activating"),
        ..Fake::default()
    };
    let mut lines = Vec::new();
    let mut say = |line: &str| lines.push(line.to_owned());
    let freeze = Act::Freeze("someone speaks".into());
    assert_eq!(
        carry_out_turns(&freeze, &records, &mut systemd, 2, &mut say),
        Carried::Done
    );
    fs::write(records.join(hermes_install::RECORD), installing(1)).unwrap();
    let stop = Act::Stop {
        error: "privacy_lost",
        why: "the lease is gone".into(),
    };
    assert_eq!(
        carry_out_turns(&stop, &records, &mut systemd, 3, &mut say),
        Carried::Stopped
    );
    assert_eq!(systemd.asked, ["state", "freeze", "state", "thaw", "stop"]);
    assert_eq!(lamp.said().unwrap().error.as_deref(), Some("privacy_lost"));
    assert_eq!(
        hermes_install::record(&records).unwrap().error.as_deref(),
        Some("privacy_lost")
    );
    assert!(
        lines[0].starts_with("OpenClaw's install is frozen"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("Hermes's install is stopped"))
    );
    assert!(
        lines.iter().any(
            |line| line.starts_with("OpenClaw's install, in the same one-shot, is stopped too")
        )
    );
}

/// (#6226) OpenClaw's config, written by hand on lamp-c0a4: the install
/// sets only its `gateway` block (local, loopback, 18789, the token made
/// once) and keeps every key pai-tasks merged in; a token already there
/// is kept; a config not read as a JSON object is left as it is.
#[test]
fn the_gateway_block_is_set_in_a_config_that_lacks_it_and_other_keys_are_kept() {
    let lamp = Lamp::new();
    fs::create_dir_all(lamp.at(STATE)).unwrap();
    let theirs = serde_json::json!({
        "models": {"mode": "merge", "providers": {"lampos": {
            "baseUrl": "http://127.0.0.1:7741/v1/deepseek",
            "apiKey": "${PAI_HERMES_TOKEN}",
            "api": "openai-completions",
        }}},
        "agents": {"defaults": {"model": {"primary": "lampos/deepseek-flash"}}},
        "plugins": {"allow": ["openai", "memory-core"]},
        "unknown": [1, 2],
    });
    fs::write(lamp.at(CONFIG), theirs.to_string()).unwrap();
    fs::write(lamp.at(GATEWAY_TOKEN), "kept0123\n").unwrap();
    let runs = Runs::new(&lamp);
    gateway_config(lamp.root(), &mut runs.runner(), &mut quiet()).unwrap();
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(lamp.at(CONFIG)).unwrap()).unwrap();
    for key in ["models", "agents", "plugins", "unknown"] {
        assert_eq!(config[key], theirs[key], "{key} kept");
    }
    assert_eq!(
        config["gateway"],
        serde_json::json!({
            "mode": "local",
            "bind": "loopback",
            "port": 18789,
            "auth": {"mode": "token", "token": "kept0123"},
        })
    );
    assert_eq!(
        fs::read_to_string(lamp.at(GATEWAY_TOKEN)).unwrap(),
        "kept0123\n",
        "the token is made once"
    );
    assert!(
        !runs.lines().iter().any(|line| line.contains(GATEWAY_TOKEN)),
        "a kept token is not given again"
    );
    // `lampos`'s, set on its own handle: no chown by path in OpenClaw's folders.
    assert!(
        !runs.lines().iter().any(|line| line.starts_with("chown")),
        "{:#?}",
        runs.lines()
    );
    assert_eq!(
        std::os::unix::fs::MetadataExt::uid(&fs::metadata(lamp.at(CONFIG)).unwrap()),
        own_ids().0.parse::<u32>().unwrap()
    );

    // A config lamp-update cannot read as an object: left as it is.
    fs::write(lamp.at(CONFIG), "{ json5: 'not json', }").unwrap();
    gateway_config(lamp.root(), &mut runs.runner(), &mut quiet()).unwrap();
    assert_eq!(
        fs::read_to_string(lamp.at(CONFIG)).unwrap(),
        "{ json5: 'not json', }"
    );
}

/// #7868: the install's `gateway` block is checked by OpenClaw's own
/// `config validate --json` before it lands, as `lampos` in OpenClaw's
/// namespace, on a file beside the config, never the live one. Refused,
/// the install fails with OpenClaw's words, the config stays byte for
/// byte and nothing is left beside it; taken, the block is in place.
#[test]
fn a_gateway_block_openclaws_own_check_refuses_never_lands() {
    let lamp = Lamp::new();
    fs::create_dir_all(lamp.at(STATE)).unwrap();
    fs::write(lamp.at(NS), "").unwrap();
    let theirs = r#"{"models": {"mode": "merge"}}"#;
    fs::write(lamp.at(CONFIG), theirs).unwrap();
    let refusing = Runs {
        fail_on: Some("config validate --json"),
        error: "models.mode: Unrecognized key",
        ..Runs::new(&lamp)
    };
    let error = gateway_config(lamp.root(), &mut refusing.runner(), &mut quiet()).unwrap_err();
    assert!(error.contains("Unrecognized key"), "{error}");
    assert_eq!(fs::read_to_string(lamp.at(CONFIG)).unwrap(), theirs);
    assert_eq!(fs::read_dir(lamp.at(STATE)).unwrap().count(), 1);
    let check = refusing
        .lines()
        .into_iter()
        .find(|line| line.contains("config validate --json"))
        .unwrap();
    let (uid, gid) = own_ids();
    assert!(
        check.starts_with(&format!(
            "{AS_LAMPOS}PAI_NS_UID={uid} PAI_NS_GID={gid} OPENCLAW_CONFIG_PATH={STATE}/.openclaw.json."
        )) && check.ends_with(&format!(
            ".new PAI_HERMES_TOKEN=lamp-config-check /usr/bin/unshare --map-root-user --mount --pid --fork --kill-child --mount-proc --propagation private {NS} config validate --json"
        )),
        "{check}"
    );

    let taking = Runs::new(&lamp);
    gateway_config(lamp.root(), &mut taking.runner(), &mut quiet()).unwrap();
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(lamp.at(CONFIG)).unwrap()).unwrap();
    assert_eq!(config["models"], serde_json::json!({"mode": "merge"}));
    assert_eq!(config["gateway"]["port"], 18789);
    assert_eq!(fs::read_dir(lamp.at(STATE)).unwrap().count(), 1);
    taking.position("config validate --json");
    assert!(!taking.lines().iter().any(|line| line.starts_with("chown")));
}

/// OpenClaw's folders are `lampos`'s and the install runs as root (#10152's follow-up): the config and the
/// token are reached by their folder's handle from `/var/lib`, read only as regular files of the folder's
/// owner, and written new with their owner set on the new file. A link where the token or the config is, or
/// a `state` folder put in another's place, is refused, and nothing it points to is read or changed.
#[test]
fn links_in_openclaws_folders_are_never_followed() {
    use std::os::unix::fs::symlink;
    let lamp = Lamp::new();
    fs::create_dir_all(lamp.at(STATE)).unwrap();
    let outside = lamp.at("/etc/kept");
    fs::create_dir_all(outside.parent().unwrap()).unwrap();
    fs::write(&outside, "{\"kept\": true}\n").unwrap();
    // A link at the token: no token read through it; a new one is made in its place, and the file is kept.
    symlink(&outside, lamp.at(GATEWAY_TOKEN)).unwrap();
    assert_eq!(kept_token(lamp.root()), None);
    let runs = Runs::new(&lamp);
    gateway_config(lamp.root(), &mut runs.runner(), &mut quiet()).unwrap();
    assert!(
        fs::symlink_metadata(lamp.at(GATEWAY_TOKEN))
            .unwrap()
            .file_type()
            .is_file()
    );
    assert_eq!(fs::read_to_string(&outside).unwrap(), "{\"kept\": true}\n");
    // A link at the config: not read, left as it is, and what it points to unchanged.
    fs::remove_file(lamp.at(CONFIG)).unwrap();
    symlink(&outside, lamp.at(CONFIG)).unwrap();
    assert!(!gateway_config(lamp.root(), &mut Runs::new(&lamp).runner(), &mut quiet()).unwrap());
    assert!(
        fs::symlink_metadata(lamp.at(CONFIG))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&outside).unwrap(), "{\"kept\": true}\n");
    // `state` put in another folder's place: refused, nothing written there.
    let away = lamp.at("/etc/away");
    fs::create_dir_all(&away).unwrap();
    fs::remove_dir_all(lamp.at(STATE)).unwrap();
    symlink(&away, lamp.at(STATE)).unwrap();
    assert!(gateway_config(lamp.root(), &mut Runs::new(&lamp).runner(), &mut quiet()).is_err());
    assert_eq!(fs::read_dir(&away).unwrap().count(), 0);
}

/// Whether `folder`'s lock (an exclusive `flock` on the folder) is held
/// by another writer just now.
fn folder_lock_held(folder: &Path) -> bool {
    use rustix::fs::{FlockOperation, Mode, OFlags};
    let dir = rustix::fs::open(
        folder,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .unwrap();
    match rustix::fs::flock(&dir, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => false,
        Err(rustix::io::Errno::WOULDBLOCK) => true,
        Err(error) => panic!("flock: {error}"),
    }
}

/// Seventh's P2 on #7872: `openclaw.json` has two read-merge-check-rename
/// writers (this one and pai-tasks' provider merge), and a rename landing
/// inside the other's check drops the other's block. So the `gateway`
/// block's write holds the state folder's lock from before its read
/// through OpenClaw's own check to the rename, and lets it go after.
#[test]
fn a_gateway_block_write_holds_the_state_folders_lock_through_its_check() {
    let lamp = Lamp::new();
    fs::create_dir_all(lamp.at(STATE)).unwrap();
    fs::write(lamp.at(NS), "").unwrap();
    let runs = Runs::new(&lamp);
    let mut inner = runs.runner();
    let mut held = None;
    let mut runner = |argv: &[String]| {
        if argv.join(" ").contains("config validate --json") {
            held = Some(folder_lock_held(&lamp.at(STATE)));
        }
        inner(argv)
    };
    assert!(gateway_config(lamp.root(), &mut runner, &mut quiet()).unwrap());
    assert_eq!(
        held,
        Some(true),
        "the state folder was not locked through the check"
    );
    assert!(
        !folder_lock_held(&lamp.at(STATE)),
        "the lock outlived the write"
    );
}

/// #8060: pai-tasks, already `lampos`, runs the same own-namespace check
/// as the `gateway` block with no gateway, only without `runuser`; and a
/// `MainPID` of 0, or none printed, is no gateway running.
#[test]
fn lamp_tasks_own_namespace_check_is_the_installs_without_runuser() {
    let all = validate_argv("1001", "1002", "/x/.openclaw.json.new", false);
    let own = own_namespace_validate_argv("1001", "1002", "/x/.openclaw.json.new");
    assert_eq!(all[..4], ["runuser", "-u", USER, "--"]);
    assert_eq!(own, all[4..]);
    assert_eq!(own[0], "env");
    assert!(own.contains(&CHECK_TOKEN.to_owned()), "{own:?}");
    assert!(own.contains(&NS.to_owned()), "{own:?}");
    assert_eq!(main_pid_argv()[0], "/usr/bin/systemctl");
    assert_eq!(main_pid_argv()[1..], MAIN_PID[1..]);
    let says = |pid: &str| gateway_is_running(&["echo".to_owned(), pid.to_owned()]);
    assert!(says("4242") && !says("0") && !says(""));
    assert!(!gateway_is_running(&["false".to_owned()]) && !gateway_is_running(&[]));
}

/// #7868 (the first builder, 02:02): OpenClaw 2026.11.2 refuses a `config
/// validate` run in namespaces other than its running gateway's
/// (`GatewayLockNamespaceError`, #7268). With the gateway's unit holding a
/// `MainPID`, the check runs as `lampos` through [`WRAPPER`], which joins
/// that gateway (never `PAI_OPENCLAW_GATEWAY`, no stand-in token: the
/// wrapper passes the forwarder's own); with none running (`0`, as at a
/// first install), in namespaces of its own as before, since there is no
/// lock to clash with.
#[test]
fn a_gateway_block_check_joins_the_running_gateway_and_runs_alone_with_none() {
    let lamp = Lamp::new();
    fs::create_dir_all(lamp.at(STATE)).unwrap();
    fs::write(lamp.at(NS), "").unwrap();
    let check_of = |main_pid: &'static str| {
        let _ = fs::remove_file(lamp.at(CONFIG));
        let runs = Runs {
            main_pid,
            ..Runs::new(&lamp)
        };
        gateway_config(lamp.root(), &mut runs.runner(), &mut quiet()).unwrap();
        let lines = runs.lines();
        let check = lines
            .iter()
            .position(|line| line.contains("config validate --json"))
            .unwrap();
        assert_eq!(
            lines[..check]
                .iter()
                .filter(|line| line.contains("MainPID"))
                .count(),
            1,
            "{lines:#?}"
        );
        lines[check].clone()
    };
    let joined = check_of("4242");
    let (prefix, suffix) = joined
        .split_once(".new ")
        .unwrap_or_else(|| panic!("{joined}"));
    assert!(
        prefix.starts_with(&format!(
            "{AS_LAMPOS}OPENCLAW_CONFIG_PATH={STATE}/.openclaw.json."
        )),
        "{joined}"
    );
    assert_eq!(suffix, format!("{WRAPPER} config validate --json"));
    assert!(!joined.contains("LAMP_OPENCLAW_GATEWAY"), "{joined}");
    assert!(!joined.contains("PAI_HERMES_TOKEN"), "{joined}");

    let alone = check_of("0");
    assert!(
        alone.ends_with(&format!(
            ".new PAI_HERMES_TOKEN=lamp-config-check /usr/bin/unshare --map-root-user --mount --pid --fork --kill-child --mount-proc --propagation private {NS} config validate --json"
        )),
        "{alone}"
    );
}

/// (the owner on #6226: every lamp has 6 GB) The gateway is always on with
/// the switch on: once OpenClaw is there the round enables it (the
/// `multi-user.target.wants` link `systemctl enable` makes) and starts it,
/// each round after only starts it when it is down; the switch off
/// disables and stops it.
#[test]
fn the_switch_on_enables_and_starts_the_gateway_and_off_disables_and_stops_it() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let mut systemd = Fake::default();
    round(&lamp, &mut systemd, true, 1);
    assert!(
        fs::symlink_metadata(lamp.at(WANTS)).is_err(),
        "not enabled before OpenClaw is there"
    );
    assert!(!systemd.asked.contains(&"start-gateway"));
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 2).unwrap().install, "installed");
    runs.position(&format!("systemctl start {UNIT}"));

    let mut systemd = Fake::default();
    round(&lamp, &mut systemd, true, 3);
    assert_eq!(
        fs::read_link(lamp.at(WANTS)).unwrap(),
        Path::new("/etc/systemd/system/pai-openclaw-gateway.service")
    );
    assert_eq!(systemd.asked, ["reload", "gateway-state", "start-gateway"]);
    let mut systemd = Fake::default();
    round(&lamp, &mut systemd, true, 4);
    assert_eq!(
        systemd.asked,
        ["gateway-state", "start-gateway"],
        "enabled once"
    );

    let mut systemd = Fake::default();
    after_round_off(lamp.root(), &lamp.records(), &mut systemd, &mut quiet());
    assert!(fs::symlink_metadata(lamp.at(WANTS)).is_err(), "disabled");
    assert_eq!(systemd.asked[..2], ["reload", "stop-gateway"]);
}

/// OpenClaw installed (the one-shot run, recorded), then the round after it.
fn installed_openclaw() -> Lamp {
    let lamp = Lamp::new();
    lamp.harness_there();
    round(&lamp, &mut Fake::default(), true, 1);
    assert_eq!(
        install(&lamp, &Runs::new(&lamp), 2).unwrap().install,
        "installed"
    );
    round(&lamp, &mut Fake::default(), true, 3);
    lamp
}

/// Model 16605/16714's installed package set: the same Node and OpenClaw
/// versions, before the SearXNG dependency was added to the npm project.
fn earlier_openclaw() -> Lamp {
    earlier(installed_openclaw())
}

/// `lamp`'s installed OpenClaw made [`earlier_openclaw`]'s package set.
fn earlier(lamp: Lamp) -> Lamp {
    let mut lock: serde_json::Value = serde_json::from_str(LOCKFILE).unwrap();
    let packages = lock["packages"].as_object_mut().unwrap();
    packages
        .remove(&format!("node_modules/{SEARXNG_PACKAGE}"))
        .unwrap();
    packages.get_mut("").unwrap()["dependencies"]
        .as_object_mut()
        .unwrap()
        .remove(SEARXNG_PACKAGE)
        .unwrap();
    fs::write(lamp.at(LOCKFILE_AT), lock.to_string()).unwrap();
    let mut manifest: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    manifest["dependencies"]
        .as_object_mut()
        .unwrap()
        .remove(SEARXNG_PACKAGE)
        .unwrap();
    fs::write(lamp.at(MANIFEST_AT), manifest.to_string()).unwrap();
    fs::remove_dir_all(lamp.at(SEARXNG_DIR)).unwrap();
    fs::write(lamp.at(NODE), b"previous node").unwrap();
    fs::write(lamp.at(OPENCLAW), b"previous command").unwrap();
    fs::write(
        lamp.at(PACKAGE_JSON).with_file_name("old-module.js"),
        b"previous module",
    )
    .unwrap();
    for path in [NS, WRAPPER] {
        let script = fs::read_to_string(lamp.at(path)).unwrap() + "# earlier build\n";
        fs::write(lamp.at(path), script).unwrap();
    }
    lamp
}

fn check_earlier_tree(lamp: &Lamp) {
    assert_eq!(fs::read(lamp.at(NODE)).unwrap(), b"previous node");
    assert_eq!(fs::read(lamp.at(OPENCLAW)).unwrap(), b"previous command");
    assert_eq!(
        fs::read(lamp.at(PACKAGE_JSON).with_file_name("old-module.js")).unwrap(),
        b"previous module"
    );
    assert!(!lamp.at(SEARXNG_DIR).exists());
    assert!(!holds(lamp.root(), LOCKFILE_AT, LOCKFILE));
}

#[test]
fn a_lock_change_serves_the_previous_tree_through_npm_then_starts_the_new_tree_once() {
    let lamp = earlier_openclaw();
    let config = fs::read(lamp.at(CONFIG)).unwrap();
    let token = fs::read(lamp.at(GATEWAY_TOKEN)).unwrap();
    let mut systemd = Fake {
        gateway: Some("active"),
        ..Fake::default()
    };
    let mut lines = round_saying(&lamp, &mut systemd, &Runs::new(&lamp));
    assert!(
        lines.iter().any(|line| line.contains("lockfile")),
        "{lines:?}"
    );
    assert!(lamp.asked().is_some());

    // A concurrent systemd start runs this condition even on a PartOf job.
    // Probe its named lock with an independent open file description.
    let unit = fs::read_to_string(lamp.unit()).unwrap();
    let lock_path = unit
        .lines()
        .find_map(|line| {
            line.strip_prefix("ExecCondition=+/usr/bin/flock --shared --nonblock ")?
                .strip_suffix(" /usr/bin/true")
        })
        .expect("gateway start condition");
    let start_permitted = || {
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(lamp.at(lock_path))
            .unwrap();
        match rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockShared) {
            Ok(()) => true,
            Err(rustix::io::Errno::WOULDBLOCK) => false,
            Err(error) => panic!("probe gateway start lock: {error}"),
        }
    };
    let runs = Runs::new(&lamp);
    let mut inner = runs.runner();
    let (mut prepared, mut stopped, mut reset, mut starts) = (false, false, false, 0);
    let mut run = |argv: &[String]| {
        if argv.iter().any(|arg| arg == &format!("{NPM_CI_ENV}=on")) {
            assert!(runs.running.get());
            assert!(
                start_permitted(),
                "the old gateway may start during preparation"
            );
            check_earlier_tree(&lamp);
            let result = inner(argv)?;
            // Hold npm at the install boundary as a second reader opens the
            // running gateway's next module. The candidate is already on disk.
            std::thread::scope(|scope| {
                let reader = scope.spawn(|| {
                    std::thread::sleep(Duration::from_millis(25));
                    check_earlier_tree(&lamp);
                    assert!(
                        lamp.at(staged::STAGE)
                            .join("npm/node_modules/.bin/openclaw")
                            .is_file()
                    );
                });
                reader.join().unwrap();
            });
            assert!(runs.running.get());
            return Ok(result);
        }
        if argv.last().is_some_and(|arg| arg == "--version") {
            assert!(argv.iter().any(|arg| arg.ends_with("/staged-openclaw-ns")));
            assert!(runs.running.get());
            check_earlier_tree(&lamp);
            prepared = true;
        }
        if gateway_job(argv, "stop") {
            assert!(prepared && !stopped, "stop after verification, once");
            assert!(
                !start_permitted(),
                "concurrent starts held through the switch"
            );
            check_earlier_tree(&lamp);
            stopped = true;
        }
        if gateway_job(argv, "reset-failed") {
            assert!(stopped, "clear the limit for the published candidate");
            reset = true;
        }
        if gateway_job(argv, "start") || gateway_job(argv, "restart") {
            if !reset {
                return Err("start request repeated too quickly".into());
            }
            assert!(stopped);
            assert!(
                start_permitted(),
                "installation released the unit's start gate"
            );
            assert!(holds(lamp.root(), LOCKFILE_AT, LOCKFILE));
            assert!(lamp.at(SEARXNG_DIR).join("package.json").is_file());
            assert!(
                !lamp
                    .at(PACKAGE_JSON)
                    .with_file_name("old-module.js")
                    .exists()
            );
            starts += 1;
        }
        inner(argv)
    };
    let done = install_with(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 40,
        &mut |line| lines.push(line.to_owned()),
        &kit(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(done.install, "installed", "{lines:?}");
    assert!(prepared && stopped && reset);
    assert_eq!(starts, 1);
    assert!(runs.running.get());
    assert_eq!(fs::read(lamp.at(CONFIG)).unwrap(), config);
    assert_eq!(fs::read(lamp.at(GATEWAY_TOKEN)).unwrap(), token);
    let calls = runs.lines();
    let start = runs.position(&format!("systemctl start {UNIT}"));
    assert!(
        calls[start + 1..]
            .iter()
            .any(|line| line.starts_with("systemctl is-active"))
    );
    assert!(
        calls[start + 1..]
            .iter()
            .any(|line| line.starts_with("ss -Hltn"))
    );
    assert!(!lamp.at(staged::STAGE).exists());

    let repeat = Runs::new(&lamp);
    assert!(round_with(&lamp, &mut systemd, sk(true), &repeat).is_none());
    assert!(lamp.asked().is_none());
    assert!(install_built(&lamp, &repeat, 50).is_none());
    // A separately queued maintenance ask must also skip npm and the stop.
    ask_install(&lamp.records(), sk(true)).unwrap();
    assert_eq!(
        install_built(&lamp, &repeat, 60).unwrap().install,
        "installed"
    );
    assert!(
        !repeat
            .lines()
            .iter()
            .any(|line| line.contains(NPM_CI_ENV) || line.starts_with("systemctl stop"))
    );
    assert!(gateway_starts(&repeat).is_empty());
}

#[test]
fn a_round_during_startup_cannot_accept_the_install_before_the_gateway() {
    let lamp = installed_openclaw();
    let pending = write(&lamp.records(), OpenclawInstall::new("installing", None, 1));
    let mut systemd = Fake {
        active: Some("inactive"),
        ..Fake::default()
    };
    // The round wrote the record before it queued the one-shot, which has
    // not yet taken its exclusive install lock.
    assert!(round(&lamp, &mut systemd, true, 2).is_none());
    assert!(systemd.asked.is_empty());
    assert_eq!(lamp.said().as_ref(), Some(&pending));

    let stale = pending.at_unix_ms + STUCK_AFTER.as_millis() as u64;
    for state in [
        Some("activating"),
        Some("active"),
        Some("deactivating"),
        Some("unknown"),
        None,
    ] {
        systemd.active = state;
        assert!(
            round(&lamp, &mut systemd, true, stale).is_none(),
            "{state:?}"
        );
        assert_eq!(lamp.said().as_ref(), Some(&pending));
        assert_eq!(std::mem::take(&mut systemd.asked), ["state"]);
    }
    // Once the one-shot is confirmed down, the abandoned record can be
    // recovered from the actual pins.
    systemd.active = Some("failed");
    assert_eq!(
        round(&lamp, &mut systemd, true, stale).unwrap().install,
        "installed"
    );
}

#[test]
fn a_round_requeues_a_stale_incomplete_install_after_the_one_shot_exits() {
    let lamp = earlier_openclaw();
    let pending = write(&lamp.records(), OpenclawInstall::new("installing", None, 1));
    let mut systemd = Fake {
        active: Some("inactive"),
        ..Fake::default()
    };
    let stale = pending.at_unix_ms + STUCK_AFTER.as_millis() as u64;
    let retry = round(&lamp, &mut systemd, true, stale).unwrap();
    assert_eq!(retry.install, "installing");
    assert!(retry.revision > pending.revision);
    assert!(lamp.asked().is_some());
    assert!(systemd.asked.contains(&"start"));
}

#[test]
fn a_round_stops_a_deselected_gateway_while_its_install_is_pending() {
    let lamp = installed_openclaw();
    let pending = write(&lamp.records(), OpenclawInstall::new("installing", None, 1));
    let mut systemd = Fake {
        gateway: Some("active"),
        ..Fake::default()
    };
    assert!(
        after_round_with(
            lamp.root(),
            &lamp.records(),
            sk(true),
            Gateway::NotWanted,
            true,
            &mut systemd,
            &mut Runs::new(&lamp).runner(),
            2,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut quiet(),
        )
        .is_none()
    );
    assert_eq!(systemd.asked, ["reload", "gateway-state", "stop-gateway"]);
    assert_eq!(lamp.said(), Some(pending));
}

#[test]
fn failed_staging_keeps_the_previous_gateway_running_and_its_entry_points_intact() {
    for step in [NODE_URL, NPM_CI_ENV, " --version"] {
        let lamp = earlier_openclaw();
        let saved =
            [NS, WRAPPER, CONFIG, GATEWAY_TOKEN].map(|p| (p, fs::read(lamp.at(p)).unwrap()));
        ask_install(&lamp.records(), sk(true)).unwrap();
        let runs = Runs {
            fail_on: Some(step),
            ..Runs::new(&lamp)
        };
        let result = install(&lamp, &runs, 40).unwrap();
        assert_eq!(result.install, "failed", "{step}: {result:?}");
        check_earlier_tree(&lamp);
        for (p, bytes) in saved {
            assert_eq!(fs::read(lamp.at(p)).unwrap(), bytes, "{p} at {step}");
        }
        assert!(runs.running.get());
        assert!(!lamp.at(staged::STAGE).exists());
        assert!(gateway_starts(&runs).is_empty());
        assert!(
            !runs
                .lines()
                .iter()
                .any(|line| line.starts_with("systemctl stop"))
        );
    }
}

#[test]
fn an_interrupted_switch_is_reclaimed_only_after_the_current_gateway_serves() {
    let lamp = installed_openclaw();
    let leftover = lamp.at(staged::STAGE);
    fs::create_dir(&leftover).unwrap();
    fs::write(leftover.join("previous-package"), "old").unwrap();
    let mut systemd = Fake {
        gateway: Some("active"),
        ..Fake::default()
    };
    let runs = Runs::new(&lamp);
    assert!(round_with(&lamp, &mut systemd, sk(true), &runs).is_some());
    runs.running.set(false);
    assert_eq!(
        install_built(&lamp, &runs, 40).unwrap().install,
        "installed"
    );
    assert!(leftover.join("previous-package").is_file());
    runs.running.set(true);
    assert!(round_with(&lamp, &mut systemd, sk(true), &runs).is_some());
    assert_eq!(
        install_built(&lamp, &runs, 50).unwrap().install,
        "installed"
    );
    assert!(!leftover.exists());
    assert!(!runs.lines().iter().any(|line| line.contains(NPM_CI_ENV)));
    assert!(gateway_starts(&runs).is_empty());
    assert!(round_with(&lamp, &mut systemd, sk(true), &runs).is_none());
}

/// What failed or rolled-back tries of an earlier build left (c0a4, #9007):
/// a switched-out tree at the staging name, its marker gone, and an older
/// one kept at the interrupted name; each `node` and `npm` saying which.
fn leftover_trees(lamp: &Lamp) -> [PathBuf; 2] {
    let next = lamp.at(staged::STAGE);
    let interrupted = next.with_extension("interrupted");
    for (dir, which) in [(&next, "newer"), (&interrupted, "older")] {
        for name in ["node", "npm"] {
            fs::create_dir_all(dir.join(name)).unwrap();
            fs::write(dir.join(name).join("left"), which).unwrap();
        }
    }
    [next, interrupted]
}

/// c0a4, #9007: the staging name and the interrupted name both taken by
/// earlier tries no longer fail every later Install as "already
/// occupied": the newer generation supersedes the older, the install goes
/// on, and once its gateway serves both are reclaimed.
#[test]
fn leftover_staging_trees_from_failed_tries_never_block_the_next_install() {
    let lamp = earlier_openclaw();
    let [next, interrupted] = leftover_trees(&lamp);
    ask_install(&lamp.records(), sk(true)).unwrap();
    let runs = Runs::new(&lamp);
    let mut lines = Vec::new();
    let result = install_with(
        lamp.root(),
        &lamp.records(),
        &mut runs.runner(),
        &mut || 40,
        &mut |line| lines.push(line.to_owned()),
        &kit(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(result.install, "installed", "{lines:#?}");
    assert!(holds(lamp.root(), LOCKFILE_AT, LOCKFILE));
    assert!(!next.exists() && !interrupted.exists(), "{lines:#?}");
}

/// A try whose recovery fails only after every directory exchange was
/// reversed (#9007: the old gateway's `reset-failed` refused) keeps no
/// staging tree: it held only the candidate, and kept it filled the
/// interrupted name, then the staging name, for every later try.
#[test]
fn a_rolled_back_try_keeps_no_staging_tree_and_the_next_try_installs() {
    let lamp = earlier_openclaw();
    let next = lamp.at(staged::STAGE);
    let interrupted = next.with_extension("interrupted");
    for _ in 0..2 {
        ask_install(&lamp.records(), sk(true)).unwrap();
        let runs = Runs::new(&lamp);
        let mut inner = runs.runner();
        let mut run = |argv: &[String]| {
            let candidate = holds(lamp.root(), LOCKFILE_AT, LOCKFILE);
            if candidate && gateway_job(argv, "start") {
                return Err("start job failed".into());
            }
            if !candidate && gateway_job(argv, "reset-failed") {
                return Err(format!("systemctl reset-failed {UNIT}: Access denied"));
            }
            inner(argv)
        };
        let mut lines = Vec::new();
        let result = install_with(
            lamp.root(),
            &lamp.records(),
            &mut run,
            &mut || 40,
            &mut |line| lines.push(line.to_owned()),
            &kit(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(result.install, "failed", "{lines:#?}");
        check_earlier_tree(&lamp);
        assert!(!next.exists() && !interrupted.exists(), "{lines:#?}");
    }
    ask_install(&lamp.records(), sk(true)).unwrap();
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 50).unwrap().install, "installed");
    assert!(holds(lamp.root(), LOCKFILE_AT, LOCKFILE));
}

#[test]
fn a_current_lock_with_a_missing_plugin_repairs_once() {
    let lamp = installed_openclaw();
    fs::remove_file(lamp.at(SEARXNG_DIR).join("package.json")).unwrap();
    assert!(holds(lamp.root(), LOCKFILE_AT, LOCKFILE));
    let mut systemd = Fake {
        gateway: Some("active"),
        ..Fake::default()
    };
    let lines = round_saying(&lamp, &mut systemd, &Runs::new(&lamp));
    assert!(
        lines.iter().any(|line| line.contains("SearXNG plugin")),
        "{lines:?}"
    );
    assert!(lamp.asked().is_some());
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 40).unwrap().install, "installed");
    assert_eq!(
        runs.lines()
            .iter()
            .filter(|line| line.contains(NPM_CI_ENV))
            .count(),
        1
    );
    assert!(present(lamp.root(), sk(true)));
    assert!(round(&lamp, &mut systemd, true, 50).is_none());
    assert!(lamp.asked().is_none());
}

fn install_for_selection(
    lamp: &Lamp,
    run: &mut Runner,
    said: &mut dyn FnMut() -> Option<Said>,
) -> OpenclawInstall {
    ask_with(&lamp.records(), false, sk(true), true).unwrap();
    install_said(
        lamp.root(),
        &lamp.records(),
        run,
        &mut || 40,
        &mut quiet(),
        &kit(),
        said,
    )
    .unwrap()
    .unwrap()
}

fn openclaw_before_stop(runs: &Runs) -> Option<Said> {
    if runs.lines().contains(&format!("systemctl stop {UNIT}")) {
        None
    } else {
        said_is("openclaw")
    }
}

#[test]
fn an_unknown_selection_defers_the_running_old_gateway_until_selection_returns() {
    for unknown_during_preparation in [false, true] {
        let lamp = earlier_openclaw();
        let runs = Runs::new(&lamp);
        let mut inner = runs.runner();
        let prepared = Cell::new(false);
        let mut run = |argv: &[String]| {
            let reply = inner(argv)?;
            if argv.last().is_some_and(|arg| arg == "--version") {
                prepared.set(true);
            }
            Ok(reply)
        };
        let npm_count = || {
            runs.lines()
                .iter()
                .filter(|line| line.contains(NPM_CI_ENV))
                .count()
        };
        let mut selection = || {
            if unknown_during_preparation && !prepared.get() {
                said_is("openclaw")
            } else {
                None
            }
        };
        for _ in 0..2 {
            let result = install_for_selection(&lamp, &mut run, &mut selection);
            assert!(result.error.is_none(), "{result:?}");
            assert_eq!(npm_count(), usize::from(unknown_during_preparation));
            check_earlier_tree(&lamp);
            assert!(!runs.lines().contains(&format!("systemctl stop {UNIT}")));
            assert!(gateway_starts(&runs).is_empty());
            assert!(cutover::listening(&mut runs.runner()));
        }
        let result = install_for_selection(&lamp, &mut run, &mut || said_is("openclaw"));
        assert_eq!(result.install, "installed");
        assert!(present(lamp.root(), sk(true)));
        assert_eq!(npm_count(), usize::from(unknown_during_preparation) + 1);
        assert_eq!(gateway_starts(&runs), [format!("systemctl start {UNIT}")]);
        assert!(cutover::listening(&mut runs.runner()));
    }
}

/// #9041: a package prep deferred for an unconfirmed selection still
/// refreshes [`SKILL_START`] to the installed pai-tasks, so the agent's
/// launcher never stays at an earlier build while the prep waits.
#[test]
fn a_deferred_package_prep_still_refreshes_skill_start() {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, b"\x7fELF an earlier pai-tasks");
    round_shown(&lamp, &mut Fake::default(), one_path());
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 2).unwrap().install, "installed");
    round_shown(&lamp, &mut Fake::default(), one_path());
    let lamp = earlier(lamp);
    tasks_there(&lamp, TASKS_BYTES);
    assert_ne!(fs::read(lamp.at(SKILL_START)).unwrap(), TASKS_BYTES);
    assert!(package_due(lamp.root(), &kit()).is_some());
    ask_with(&lamp.records(), false, one_path(), true).unwrap();
    let runs = Runs::new(&lamp);
    assert!(runs.running.get());
    let mut lines = Vec::new();
    let result = install_said(
        lamp.root(),
        &lamp.records(),
        &mut runs.runner(),
        &mut || 40,
        &mut |line: &str| lines.push(line.to_owned()),
        &kit(),
        &mut || None,
    )
    .unwrap()
    .unwrap();
    assert!(result.error.is_none(), "{result:?}");
    assert!(
        lines.iter().any(|line| line
            == "OpenClaw's package preparation deferred: the gateway is running and pai-tasks has not confirmed the selection"),
        "{lines:#?}"
    );
    check_earlier_tree(&lamp);
    assert_eq!(fs::read(lamp.at(SKILL_START)).unwrap(), TASKS_BYTES);
    assert!(
        fs::symlink_metadata(lamp.at(SKILL_START))
            .unwrap()
            .is_file()
    );
    assert_eq!(mode(&lamp.at(SKILL_START)), 0o755);
}

/// c0a4's whole case (#9007, #9041): a Hermes lamp (OpenClaw's gateway
/// down) with an earlier OpenClaw tree, both staging names left by failed
/// tries, systemd answering every `reset-failed` with "Unit … not
/// loaded.", and pai-tasks answering OpenClaw or not answering. The
/// install ends `installed` with the candidate kept (nothing rolled back),
/// no staging tree left, and skill-start the installed pai-tasks.
/// Unanswered, nothing serves, so the one generation kept at the
/// interrupted name waits for a serving gateway before it is reclaimed.
#[test]
fn a_hermes_lamp_with_leftovers_and_an_unloaded_gateway_installs_openclaw() {
    for default in [Some("openclaw"), None] {
        let lamp = Lamp::new();
        lamp.harness_there();
        tasks_there(&lamp, b"\x7fELF an earlier pai-tasks");
        round_shown(&lamp, &mut Fake::default(), one_path());
        assert_eq!(
            install(&lamp, &Runs::new(&lamp), 2).unwrap().install,
            "installed"
        );
        round_shown(&lamp, &mut Fake::default(), one_path());
        let lamp = earlier(lamp);
        tasks_there(&lamp, TASKS_BYTES);
        let [next, interrupted] = leftover_trees(&lamp);
        ask_with(&lamp.records(), false, one_path(), true).unwrap();
        let runs = Runs::new(&lamp);
        runs.running.set(false); // Hermes's lamp: OpenClaw's gateway is down.
        let mut inner = runs.runner();
        let mut run = |argv: &[String]| {
            if gateway_job(argv, "reset-failed") {
                return Err(format!(
                    "systemctl reset-failed {UNIT}: Failed to reset failed state of unit {UNIT}: Unit {UNIT} not loaded."
                ));
            }
            inner(argv)
        };
        let mut lines = Vec::new();
        let said = install_said(
            lamp.root(),
            &lamp.records(),
            &mut run,
            &mut || 40,
            &mut |line: &str| lines.push(line.to_owned()),
            &kit(),
            &mut || default.and_then(said_is),
        )
        .unwrap()
        .unwrap();
        assert_eq!(said.error, None, "{default:?}: {lines:#?}");
        assert_eq!(said.install, "installed", "{default:?}: {lines:#?}");
        assert!(
            holds(lamp.root(), LOCKFILE_AT, LOCKFILE),
            "{default:?}: rolled back"
        );
        assert!(
            !lines.iter().any(|line| line.contains("previous runtime")),
            "{default:?}: {lines:#?}"
        );
        assert!(!next.exists(), "{default:?}: {lines:#?}");
        if default.is_some() {
            assert!(!interrupted.exists(), "{lines:#?}");
            assert_eq!(gateway_starts(&runs), [format!("systemctl start {UNIT}")]);
        } else {
            assert!(gateway_starts(&runs).is_empty(), "{lines:#?}");
        }
        assert_eq!(fs::read(lamp.at(SKILL_START)).unwrap(), TASKS_BYTES);
        assert_eq!(mode(&lamp.at(SKILL_START)), 0o755);
    }
}

/// The first install after a switch from Hermes that fails at the gateway
/// start (#9007, #9077): the cutover rolls back, and the restore's
/// `reset-failed` of the never-loaded gateway gets "Unit … not loaded.",
/// which is nothing to reset. The restore completes: the earlier tree is
/// back, no staging tree is kept, the old gateway starts, and the error
/// is the start failure, not the reset.
#[test]
fn a_rollback_whose_gateway_reset_finds_the_unit_not_loaded_still_restores_the_old_tree() {
    let lamp = earlier_openclaw();
    let next = lamp.at(staged::STAGE);
    let interrupted = next.with_extension("interrupted");
    ask_install(&lamp.records(), sk(true)).unwrap();
    let runs = Runs::new(&lamp);
    runs.running.set(false); // Hermes's lamp: OpenClaw's gateway is down.
    let mut inner = runs.runner();
    let mut restore_resets = 0;
    let mut run = |argv: &[String]| {
        let candidate = holds(lamp.root(), LOCKFILE_AT, LOCKFILE);
        if candidate && gateway_job(argv, "start") {
            return Err("start job failed".into());
        }
        if gateway_job(argv, "reset-failed") {
            restore_resets += usize::from(!candidate);
            return Err(format!(
                "systemctl reset-failed {UNIT}: Failed to reset failed state of unit {UNIT}: Unit {UNIT} not loaded."
            ));
        }
        inner(argv)
    };
    let mut lines = Vec::new();
    let said = install_said(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 40,
        &mut |line: &str| lines.push(line.to_owned()),
        &kit(),
        &mut || said_is("openclaw"),
    )
    .unwrap()
    .unwrap();
    assert!(restore_resets > 0, "{lines:#?}");
    assert_eq!(said.install, "failed", "{lines:#?}");
    assert_eq!(said.error.as_deref(), Some("gateway"), "{lines:#?}");
    let why = lines
        .iter()
        .filter(|line| line.starts_with("OpenClaw is not installed: "))
        .collect::<Vec<_>>();
    assert_eq!(
        why,
        [&format!(
            "OpenClaw is not installed: systemctl start {UNIT}: start job failed"
        )],
        "{lines:#?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("reset-failed") || line.contains("recovery incomplete")),
        "{lines:#?}"
    );
    check_earlier_tree(&lamp);
    assert!(!next.exists() && !interrupted.exists(), "{lines:#?}");
    assert_eq!(
        gateway_starts(&runs),
        [format!("systemctl start {UNIT}")],
        "{lines:#?}"
    );
}

#[test]
fn an_unknown_selection_leaves_an_already_down_previous_gateway_down() {
    for state in ["inactive", "failed"] {
        let lamp = earlier_openclaw();
        let runs = Runs::new(&lamp);
        runs.running.set(false);
        let mut inner = runs.runner();
        let mut run = |argv: &[String]| {
            let reply = inner(argv)?;
            if argv == GATEWAY_STATE_QUERY {
                return Ok(format!("{state}\n"));
            }
            Ok(reply)
        };
        let result = install_for_selection(&lamp, &mut run, &mut || None);
        assert!(result.error.is_none(), "{state}: {result:?}");
        assert!(gateway_starts(&runs).is_empty(), "{state}");
        assert!(!runs.running.get(), "{state}");
    }
}

#[test]
fn the_install_recovers_after_lamp_tasks_can_name_its_agent_again() {
    for (during_npm, before_stop, chosen, should_run) in [
        ("active", "active", None, true),
        ("inactive", "inactive", None, false),
        ("failed", "failed", None, false),
        ("failed", "failed", Some("openclaw"), true),
        ("active", "active", Some("openclaw"), true),
        ("active", "active", Some("hermes"), false),
        ("active", "inactive", None, false),
        ("inactive", "active", None, true),
        ("inactive", "activating", None, true),
        ("active", "reloading", None, true),
        ("active", "deactivating", None, false),
    ] {
        let lamp = earlier_openclaw();
        ask_with(&lamp.records(), false, sk(true), true).unwrap();
        let runs = Runs::new(&lamp);
        runs.running.set(during_npm == "active");
        let mut state = during_npm;
        let looks_after_tasks_restart = Cell::new(0);
        let mut limited = before_stop == "failed";
        let mut inner = runs.runner();
        let mut run = |argv: &[String]| {
            if argv.last().is_some_and(|arg| arg == "--version") {
                // A PartOf job or a stop can change the service while npm
                // runs. Its last state before the updater's stop wins.
                state = before_stop;
                runs.running.set(matches!(state, "active" | "reloading"));
            }
            if argv == GATEWAY_STATE_QUERY {
                inner(argv)?;
                return Ok(format!("{state}\n"));
            }
            if gateway_job(argv, "reset-failed") {
                limited = false;
            }
            if gateway_job(argv, "start") || gateway_job(argv, "restart") {
                assert!(!limited, "the failed unit cannot start until reset");
                assert!(should_run, "{before_stop}/{chosen:?}: unexpected start");
                if matches!(before_stop, "failed" | "inactive" | "deactivating") {
                    assert!(
                        looks_after_tasks_restart.get() > 3,
                        "explicit selection required"
                    );
                }
            }
            inner(argv)
        };
        let result = install_said(
            lamp.root(),
            &lamp.records(),
            &mut run,
            &mut || 40,
            &mut quiet(),
            &kit(),
            &mut || {
                if !runs
                    .lines()
                    .iter()
                    .any(|line| line == "systemctl try-restart pai-tasks.service")
                {
                    return openclaw_before_stop(&runs);
                }
                looks_after_tasks_restart.set(looks_after_tasks_restart.get() + 1);
                if looks_after_tasks_restart.get() <= 3 {
                    return None;
                }
                chosen.and_then(said_is)
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(result.install, "installed", "{before_stop}/{chosen:?}");
        assert!(
            looks_after_tasks_restart.get() > 3,
            "{before_stop}/{chosen:?}"
        );
        assert_eq!(runs.running.get(), should_run, "{before_stop}/{chosen:?}");
        let starts = gateway_starts(&runs);
        if should_run {
            assert_eq!(starts, [format!("systemctl start {UNIT}")]);
            let start = runs.position(&starts[0]);
            assert!(runs.position("systemctl reset-failed") < start);
            assert!(
                runs.lines()[start + 1..]
                    .iter()
                    .any(|line| line.starts_with("ss -Hltn"))
            );
        } else {
            assert!(starts.is_empty(), "{before_stop}/{chosen:?}: {starts:?}");
        }
    }
}

#[test]
fn unreadable_gateway_state_aborts_the_switch_while_the_old_gateway_serves() {
    for reply in [
        Ok(""),
        Ok("unrecognized-state"),
        Err("D-Bus connection lost"),
    ] {
        let lamp = earlier_openclaw();
        ask_with(&lamp.records(), false, sk(true), true).unwrap();
        let saved = [NS, WRAPPER, CONFIG, GATEWAY_TOKEN]
            .map(|path| (path, fs::read(lamp.at(path)).unwrap()));
        let runs = Runs::new(&lamp);
        let mut inner = runs.runner();
        let mut queried = false;
        let mut run = |argv: &[String]| {
            if argv == GATEWAY_STATE_QUERY && lamp.at(staged::STAGE).exists() {
                inner(argv)?;
                queried = true;
                check_earlier_tree(&lamp);
                assert!(lamp.at(staged::STAGE).with_extension("preparing").is_file());
                return reply.map(str::to_owned).map_err(str::to_owned);
            }
            inner(argv)
        };
        let mut journal = Vec::new();
        let result = install_said(
            lamp.root(),
            &lamp.records(),
            &mut run,
            &mut || 40,
            &mut |line| journal.push(line.to_owned()),
            &kit(),
            &mut || said_is("openclaw"),
        )
        .unwrap()
        .unwrap();
        assert!(queried, "{reply:?}");
        assert_eq!(result.error.as_deref(), Some("gateway"), "{reply:?}");
        assert!(
            journal
                .iter()
                .any(|line| line.contains(UNIT) && line.contains("state before")),
            "{reply:?}: {journal:?}"
        );
        assert!(!runs.lines().contains(&format!("systemctl stop {UNIT}")));
        assert!(gateway_starts(&runs).is_empty());
        assert!(cutover::listening(&mut runs.runner()));
        check_earlier_tree(&lamp);
        for (path, bytes) in saved {
            assert_eq!(fs::read(lamp.at(path)).unwrap(), bytes, "{path}");
        }
    }
}

#[test]
fn unknown_selection_checks_the_candidate_listener_and_recovers_the_running_previous_service() {
    let lamp = earlier_openclaw();
    ask_with(&lamp.records(), false, sk(true), true).unwrap();
    let runs = Runs::new(&lamp);
    let mut inner = runs.runner();
    let mut starts = Vec::new();
    let mut candidate_probed = false;
    let mut previous_listening = false;
    let mut run = |argv: &[String]| {
        let candidate = holds(lamp.root(), LOCKFILE_AT, LOCKFILE);
        if gateway_job(argv, "start") {
            starts.push(candidate);
        }
        if argv.first().is_some_and(|program| program == "ss") {
            if candidate && starts.last() == Some(&true) {
                assert!(runs.running.get());
                candidate_probed = true;
                return Ok(String::new());
            }
            if !candidate && starts.last() == Some(&false) {
                check_earlier_tree(&lamp);
                let reply = inner(argv)?;
                previous_listening = !reply.trim().is_empty();
                return Ok(reply);
            }
        }
        inner(argv)
    };
    let result = install_said(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 40,
        &mut quiet(),
        &kit(),
        &mut || openclaw_before_stop(&runs),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        result.error.as_deref(),
        Some("gateway"),
        "a started unit without a listener is not ready"
    );
    assert_eq!(
        starts,
        [true, false],
        "candidate start, then restored service start"
    );
    assert!(candidate_probed && previous_listening && runs.running.get());
    check_earlier_tree(&lamp);
}

#[test]
fn rollback_with_unknown_selection_respects_prior_failure_and_late_hermes_selection() {
    for (before, selection, hermes, should_run) in [
        ("failed", None, "inactive", false),
        ("failed", Some("openclaw"), "inactive", true),
        ("active", Some("hermes"), "inactive", false),
        ("active", None, "activating", false),
        ("active", None, "enabled", false),
    ] {
        let lamp = earlier_openclaw();
        // The new config is validated only after the candidate is published.
        fs::write(lamp.at(CONFIG), r#"{"models":{"mode":"merge"}}"#).unwrap();
        ask_with(&lamp.records(), false, sk(true), true).unwrap();
        let runs = Runs {
            hermes: if hermes == "activating" {
                "activating"
            } else {
                "inactive"
            },
            ..Runs::new(&lamp)
        };
        runs.running.set(before == "active");
        let refused = Cell::new(false);
        let mut inner = runs.runner();
        let mut run = |argv: &[String]| {
            if argv == GATEWAY_STATE_QUERY {
                inner(argv)?;
                return Ok(format!("{before}\n"));
            }
            if argv.ends_with(&["config".into(), "validate".into(), "--json".into()]) {
                assert!(holds(lamp.root(), LOCKFILE_AT, LOCKFILE));
                refused.set(true);
                if hermes == "enabled" {
                    let enabled = lamp.at(hermes_gateway::WANTS);
                    fs::create_dir_all(enabled.parent().unwrap()).unwrap();
                    symlink(hermes_gateway::UNIT, enabled).unwrap();
                }
                return Err("new config refused".into());
            }
            inner(argv)
        };
        let result = install_said(
            lamp.root(),
            &lamp.records(),
            &mut run,
            &mut || 40,
            &mut quiet(),
            &kit(),
            &mut || {
                if refused.get() {
                    selection.and_then(said_is)
                } else {
                    openclaw_before_stop(&runs)
                }
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(result.error.as_deref(), Some("config"));
        assert!(refused.get());
        check_earlier_tree(&lamp);
        let starts = gateway_starts(&runs);
        if should_run {
            assert_eq!(starts, [format!("systemctl start {UNIT}")]);
        } else {
            assert!(
                starts.is_empty(),
                "{before}/{selection:?}/{hermes}: {starts:?}"
            );
        }
        assert_eq!(runs.running.get(), should_run);
    }
}

#[test]
fn an_unknown_selection_never_overrides_a_late_hermes_start_or_selection() {
    for case in [
        "selected before stop",
        "selected after reset",
        "already activating",
        "already enabled",
    ] {
        let lamp = earlier_openclaw();
        ask_with(&lamp.records(), false, sk(true), true).unwrap();
        if case == "already enabled" {
            let enabled = lamp.at(hermes_gateway::WANTS);
            fs::create_dir_all(enabled.parent().unwrap()).unwrap();
            symlink(hermes_gateway::UNIT, enabled).unwrap();
        }
        let runs = Runs {
            hermes: if case == "already activating" {
                "activating"
            } else {
                "inactive"
            },
            ..Runs::new(&lamp)
        };
        let result = install_said(
            lamp.root(),
            &lamp.records(),
            &mut runs.runner(),
            &mut || 40,
            &mut quiet(),
            &kit(),
            &mut || {
                let calls = runs.lines();
                let hermes = match case {
                    "selected before stop" => !calls.contains(&format!("systemctl stop {UNIT}")),
                    "selected after reset" => {
                        calls.contains(&format!("systemctl reset-failed {UNIT}"))
                    }
                    _ => false,
                };
                if hermes {
                    said_is("hermes")
                } else {
                    openclaw_before_stop(&runs)
                }
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(result.install, "installed", "{case}");
        assert!(
            gateway_starts(&runs).is_empty(),
            "{case}: {:?}",
            runs.lines()
        );
        assert!(!runs.running.get(), "{case}");
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterDeselection {
    Unknown,
    RollbackWhileUnknown,
    OpenclawAgain,
}

fn check_post_stop_deselection(case: AfterDeselection) {
    let lamp = earlier_openclaw();
    let runs = Runs::new(&lamp);
    assert!(cutover::listening(&mut runs.runner()));
    let hermes_seen = Cell::new(false);
    let unknown_seen = Cell::new(false);
    let openclaw_chosen_again = Cell::new(false);
    let mut forced_failure = false;
    let mut starts = Vec::new();
    let mut inner = runs.runner();
    let mut run = |argv: &[String]| {
        if gateway_job(argv, "start")
            || gateway_job(argv, "restart")
            || gateway_job(argv, "try-restart")
        {
            starts.push(if holds(lamp.root(), LOCKFILE_AT, LOCKFILE) {
                "candidate"
            } else {
                "previous"
            });
            if case == AfterDeselection::OpenclawAgain {
                assert!(
                    openclaw_chosen_again.get(),
                    "start before OpenClaw was chosen again"
                );
            }
        }
        let reply = inner(argv)?;
        if case == AfterDeselection::RollbackWhileUnknown
            && !forced_failure
            && gateway_job(argv, "reset-failed")
        {
            assert!(hermes_seen.get() && unknown_seen.get());
            assert!(holds(lamp.root(), LOCKFILE_AT, LOCKFILE));
            assert!(starts.is_empty() && !runs.running.get());
            forced_failure = true;
            return Err("candidate reset failed before its first start".into());
        }
        Ok(reply)
    };
    let result = install_for_selection(&lamp, &mut run, &mut || {
        if !runs.lines().contains(&format!("systemctl stop {UNIT}")) {
            return said_is("openclaw");
        }
        if !hermes_seen.replace(true) {
            assert!(
                !runs.running.get(),
                "Hermes is selected after the updater's stop"
            );
            return said_is("hermes");
        }
        if !unknown_seen.replace(true) || case != AfterDeselection::OpenclawAgain {
            return None;
        }
        openclaw_chosen_again.set(true);
        said_is("openclaw")
    });
    assert!(hermes_seen.get() && unknown_seen.get());
    if case == AfterDeselection::RollbackWhileUnknown {
        assert!(forced_failure);
        assert_eq!(result.error.as_deref(), Some("gateway"));
        check_earlier_tree(&lamp);
    } else {
        assert_eq!(result.install, "installed");
        assert!(holds(lamp.root(), LOCKFILE_AT, LOCKFILE));
    }
    let expected: &[&str] = if case == AfterDeselection::OpenclawAgain {
        &["candidate"]
    } else {
        &[]
    };
    assert_eq!(starts, expected, "{case:?}: {:?}", gateway_starts(&runs));
    assert_eq!(runs.running.get(), case == AfterDeselection::OpenclawAgain);
    if case == AfterDeselection::OpenclawAgain {
        assert_eq!(gateway_starts(&runs), [format!("systemctl start {UNIT}")]);
        let start = runs.position(&format!("systemctl start {UNIT}"));
        assert!(
            runs.lines()[start + 1..]
                .iter()
                .any(|line| line.starts_with("ss -Hltn"))
        );
    }
}

#[test]
fn post_stop_deselection_prevents_an_unknown_candidate_start() {
    check_post_stop_deselection(AfterDeselection::Unknown);
}

#[test]
fn post_stop_deselection_prevents_an_unknown_rollback_start() {
    check_post_stop_deselection(AfterDeselection::RollbackWhileUnknown);
}

#[test]
fn post_stop_deselection_allows_one_start_after_a_fresh_openclaw_selection() {
    check_post_stop_deselection(AfterDeselection::OpenclawAgain);
}

#[test]
fn post_stop_deselection_during_first_readiness_check_leaves_the_candidate_with_the_keeper() {
    let lamp = earlier_openclaw();
    let mut previous = lamp.said().unwrap();
    previous.exec_allowlist = true;
    write(&lamp.records(), previous);
    let runs = Runs::new(&lamp);
    assert!(cutover::listening(&mut runs.runner()));
    let start = format!("systemctl start {UNIT}");
    let mut deselected_at = None;
    let result = install_for_selection(&lamp, &mut runs.runner(), &mut || {
        let calls = runs.lines();
        if !calls.contains(&start) {
            return said_is("openclaw");
        }
        if deselected_at.is_none() {
            assert_eq!(calls.last(), Some(&start));
            assert!(runs.running.get() && holds(lamp.root(), LOCKFILE_AT, LOCKFILE));
            // The keeper follows Hermes as soon as verification reads the change.
            runs.running.set(false);
            deselected_at = Some(calls.len());
            return said_is("hermes");
        }
        None
    });
    let calls = runs.lines();
    let after = &calls[deselected_at.expect("verification saw Hermes")..];
    let probes = after
        .iter()
        .filter(|call| call.starts_with("systemctl is-active") || call.starts_with("ss -Hltn"))
        .count();
    let allowlist_calls = after
        .iter()
        .filter(|call| call.contains(" approvals allowlist "))
        .count();
    let starts = gateway_starts(&runs);
    assert_eq!(
        (
            result.install.as_str(),
            holds(lamp.root(), LOCKFILE_AT, LOCKFILE),
            starts.len(),
            probes,
            allowlist_calls
        ),
        ("installed", true, 1, 0, 0),
        "install, candidate live, start jobs, service probes, allow-list commands"
    );
    assert_eq!(starts, [start]);
    assert!(result.exec_allowlist && !runs.running.get());
}

#[test]
fn a_failed_switch_restores_the_previous_tree_before_restarting_the_selected_gateway() {
    for failure in ["stop", "listen", "interrupted config check"] {
        let lamp = earlier_openclaw();
        if failure == "interrupted config check" {
            fs::write(lamp.at(CONFIG), r#"{"models":{"mode":"merge"}}"#).unwrap();
        }
        let saved =
            [NS, WRAPPER, CONFIG, GATEWAY_TOKEN].map(|p| (p, fs::read(lamp.at(p)).unwrap()));
        ask_install(&lamp.records(), sk(true)).unwrap();
        let runs = Runs::new(&lamp);
        let mut inner = runs.runner();
        let mut failed = false;
        let mut restored_start = false;
        let mut run = |argv: &[String]| {
            let candidate = holds(lamp.root(), LOCKFILE_AT, LOCKFILE);
            if failure == "stop" && !failed && gateway_job(argv, "stop") {
                check_earlier_tree(&lamp);
                failed = true;
                return Err("stop job failed".into());
            }
            if candidate
                && failure == "interrupted config check"
                && argv.ends_with(&["config".into(), "validate".into(), "--json".into()])
            {
                failed = true;
                return Err("OpenClaw's own config check ran past 60 s".into());
            }
            if candidate && failure == "listen" && argv.first().is_some_and(|p| p == "ss") {
                failed = true;
                return Ok(String::new());
            }
            if !candidate && (gateway_job(argv, "start") || gateway_job(argv, "restart")) {
                assert!(failed, "unexpected start of old gateway");
                check_earlier_tree(&lamp);
                restored_start = true;
            }
            inner(argv)
        };
        let mut lines = Vec::new();
        let result = install_with(
            lamp.root(),
            &lamp.records(),
            &mut run,
            &mut || 40,
            &mut |line| lines.push(line.to_owned()),
            &kit(),
        )
        .unwrap()
        .unwrap();
        assert!(failed, "{failure}: {lines:?}");
        if failure == "interrupted config check" {
            assert_eq!(result.install, "installed", "old record retained for retry");
        } else {
            assert_eq!(result.install, "failed", "{failure}: {lines:?}");
        }
        assert!(failure == "stop" || restored_start, "{failure}: {lines:?}");
        assert!(runs.running.get());
        check_earlier_tree(&lamp);
        for (p, bytes) in saved {
            assert_eq!(fs::read(lamp.at(p)).unwrap(), bytes, "{p} at {failure}");
        }
    }
}

#[test]
fn rollback_remerges_the_previous_plugins_and_confirms_service_before_reporting_recovery() {
    let lamp = earlier_openclaw();
    ask_install(&lamp.records(), sk(true)).unwrap();
    let runs = Runs::new(&lamp);
    let mut inner = runs.runner();
    let events = RefCell::new(Vec::new());
    let mut old_started = false;
    let mut run = |argv: &[String]| {
        let candidate = holds(lamp.root(), LOCKFILE_AT, LOCKFILE);
        if argv == ["systemctl", "try-restart", "pai-tasks.service"] {
            let mut config = config_of(&lamp);
            if candidate {
                assert!(lamp.at(SEARXNG_DIR).is_dir());
                config["plugins"]["load"]["paths"] = serde_json::json!([SEARXNG_DIR]);
                events.borrow_mut().push("merge candidate");
            } else {
                check_earlier_tree(&lamp);
                assert_eq!(
                    config["models"]["mode"], "merge",
                    "a concurrent config change survives rollback"
                );
                config["plugins"]["load"]["paths"] = serde_json::json!([]);
                events.borrow_mut().push("merge previous");
            }
            fs::write(lamp.at(CONFIG), config.to_string()).unwrap();
        }
        if gateway_job(argv, "start") {
            if candidate {
                let mut config = config_of(&lamp);
                assert!(names_searxng(lamp.root()));
                // Another writer changes an unrelated key after the candidate merge.
                config["models"]["mode"] = "merge".into();
                fs::write(lamp.at(CONFIG), config.to_string()).unwrap();
                events.borrow_mut().push("candidate refused");
                return Err("candidate start failed".into());
            }
            assert!(
                !names_searxng(lamp.root()),
                "old service must not load the absent plugin"
            );
            events.borrow_mut().push("start previous");
            old_started = true;
        }
        let reply = inner(argv)?;
        if old_started && gateway_job(argv, "is-active") {
            events.borrow_mut().push("previous active");
        }
        if old_started && argv.first().is_some_and(|p| p == "ss") && !reply.trim().is_empty() {
            events.borrow_mut().push("previous listening");
        }
        Ok(reply)
    };
    let mut lines = Vec::new();
    let result = install_with(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 40,
        &mut |line| {
            if line.contains("previous runtime") {
                assert!(
                    installing(&lamp.records()),
                    "privacy watch must cover the entire rollback"
                );
                events.borrow_mut().push("recovery journal");
            }
            lines.push(line.to_owned());
        },
        &kit(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(result.error.as_deref(), Some("gateway"), "{lines:?}");
    assert_eq!(
        events.into_inner(),
        [
            "merge candidate",
            "candidate refused",
            "merge previous",
            "start previous",
            "previous active",
            "previous listening",
            "recovery journal",
        ],
        "{lines:?}"
    );
    assert!(runs.running.get());
    assert_eq!(config_of(&lamp)["models"]["mode"], "merge");
}

/// A round whose commands `runs` answers, and the lines it said.
fn round_saying(lamp: &Lamp, systemd: &mut Fake, runs: &Runs) -> Vec<String> {
    let mut said = Vec::new();
    after_round(
        lamp.root(),
        &lamp.records(),
        sk(true),
        systemd,
        &mut runs.runner(),
        30,
        Ok(crate::hermes_schedule::Window::Reached),
        &mut |line: &str| said.push(line.to_owned()),
    );
    said
}

/// Harness's one-shot run with this build's own pins over the OpenClaw
/// there, and the lines it said.
fn one_shot_saying(lamp: &Lamp, runs: &Runs) -> Vec<String> {
    let mut said = Vec::new();
    install_with(
        lamp.root(),
        &lamp.records(),
        &mut runs.runner(),
        &mut || 40,
        &mut |line: &str| said.push(line.to_owned()),
        &Kit::BUILT,
    )
    .unwrap();
    said
}

fn config_of(lamp: &Lamp) -> serde_json::Value {
    serde_json::from_slice(&fs::read(lamp.at(CONFIG)).unwrap()).unwrap()
}

/// The `gateway` block the install writes, with the lamp's token.
fn installs_block(lamp: &Lamp) -> serde_json::Value {
    let token = fs::read_to_string(lamp.at(GATEWAY_TOKEN)).unwrap();
    serde_json::json!({
        "mode": "local",
        "bind": "loopback",
        "port": 18789,
        "auth": {"mode": "token", "token": token.trim()},
    })
}

/// A round over a `gateway` block not as the install writes it: it writes
/// nothing of OpenClaw's itself, as `lamp-update.service`'s sandbox never
/// lets it write OpenClaw's state folder (`ProtectSystem=strict`, and a
/// round never changes its own unit, `the_updaters_own_sandbox_is_still_the_7071_images`
/// in main.rs): `openclaw.json` stays byte for byte, no command runs, and
/// Harness's one-shot is asked and started.
fn a_round_asks_the_one_shot(lamp: &Lamp) {
    let before = fs::read(lamp.at(CONFIG)).ok();
    let runs = Runs::new(lamp);
    let mut systemd = Fake::default();
    round_saying(lamp, &mut systemd, &runs);
    assert_eq!(
        fs::read(lamp.at(CONFIG)).ok(),
        before,
        "the round writes it not"
    );
    assert!(
        !runs
            .lines()
            .iter()
            .any(|line| line.contains("config validate") || line.contains("chown")),
        "{:#?}",
        runs.lines()
    );
    assert!(lamp.asked().is_some(), "the one-shot is asked");
    assert!(systemd.asked.contains(&"start"), "and started");
}

/// #7868 (the first builder, 20:11): a reset whose cut was not taken
/// removes `openclaw.json`, and a lamp with OpenClaw installed runs no
/// install, so each round checks the `gateway` block, as #7879 checks the
/// gateway's unit. Removed, the next round asks Harness's one-shot (the
/// round's own sandbox can't write it), which installs nothing: it writes
/// the block again, checked by OpenClaw's own `config validate --json`
/// before the gateway's `try-restart`, every other key kept. The round
/// after it, finding it as written, asks nothing.
#[test]
fn a_gateway_block_removed_with_openclaw_installed_comes_back_at_the_next_round() {
    let lamp = installed_openclaw();
    let mut config = config_of(&lamp);
    let block = config.as_object_mut().unwrap().remove("gateway").unwrap();
    assert_eq!(block, installs_block(&lamp));
    config["models"] = serde_json::json!({"mode": "merge"});
    fs::write(lamp.at(CONFIG), config.to_string()).unwrap();

    a_round_asks_the_one_shot(&lamp);
    let runs = Runs::new(&lamp);
    let said = one_shot_saying(&lamp, &runs);
    let config = config_of(&lamp);
    assert_eq!(config["gateway"], installs_block(&lamp));
    assert_eq!(config["models"], serde_json::json!({"mode": "merge"}));
    assert!(
        runs.position("config validate --json")
            < runs.position(&format!("systemctl try-restart -- {UNIT}")),
        "{:#?}",
        runs.lines()
    );
    assert!(
        !runs
            .lines()
            .iter()
            .any(|line| line.contains("curl") || line.contains(NPM_CI_ENV)),
        "nothing installed: {:#?}",
        runs.lines()
    );
    assert_eq!(lamp.said().unwrap().install, "installed");
    assert!(
        said.iter()
            .any(|line| line.contains("gateway block") && line.contains("written again")),
        "{said:#?}"
    );

    let again = Runs::new(&lamp);
    let mut systemd = Fake::default();
    round_saying(&lamp, &mut systemd, &again);
    assert_eq!(lamp.asked(), None, "nothing asked");
    assert!(!systemd.asked.contains(&"start"), "no one-shot");
}

/// #7868: a `gateway` block not as the install writes it (another port, a
/// changed token) is written again by the one-shot the next round asks, a
/// key of OpenClaw's own in it kept, and the gateway restarted on it.
#[test]
fn a_gateway_block_not_as_the_install_writes_it_is_written_again() {
    let lamp = installed_openclaw();
    let mut config = config_of(&lamp);
    config["gateway"]["port"] = serde_json::json!(1);
    config["gateway"]["auth"]["token"] = serde_json::json!("changed");
    config["gateway"]["controlUi"] = serde_json::json!({"enabled": false});
    fs::write(lamp.at(CONFIG), config.to_string()).unwrap();

    a_round_asks_the_one_shot(&lamp);
    let runs = Runs::new(&lamp);
    one_shot_saying(&lamp, &runs);
    let mut wanted = installs_block(&lamp);
    wanted["controlUi"] = serde_json::json!({"enabled": false});
    assert_eq!(config_of(&lamp)["gateway"], wanted);
    assert!(
        runs.position("config validate --json")
            < runs.position(&format!("systemctl try-restart -- {UNIT}"))
    );
    // #8324: never in the gateway's first start: `settled` looks first.
    assert!(runs.position("ss -Hltn") < runs.position(&format!("systemctl try-restart -- {UNIT}")));
}

/// #7868: OpenClaw's own check refusing the `gateway` block leaves
/// `openclaw.json` byte for byte with nothing beside it, restarts nothing,
/// and says so in one line with no values: OpenClaw's words naming the
/// gateway's token never reach the journal. The next round asks again.
#[test]
fn a_gateway_block_a_round_finds_refused_by_openclaws_check_restarts_nothing() {
    let lamp = installed_openclaw();
    let mut config = config_of(&lamp);
    config.as_object_mut().unwrap().remove("gateway");
    let before = config.to_string();
    fs::write(lamp.at(CONFIG), &before).unwrap();
    let beside = fs::read_dir(lamp.at(STATE)).unwrap().count();
    let token = installs_block(&lamp)["auth"]["token"]
        .as_str()
        .unwrap()
        .to_owned();

    a_round_asks_the_one_shot(&lamp);
    let refusing = Runs {
        fail_on: Some("config validate --json"),
        error: leak(format!("gateway.auth.token: Invalid input \"{token}\"")),
        main_pid: "4242",
        ..Runs::new(&lamp)
    };
    let said = one_shot_saying(&lamp, &refusing);
    assert_eq!(fs::read_to_string(lamp.at(CONFIG)).unwrap(), before);
    assert_eq!(fs::read_dir(lamp.at(STATE)).unwrap().count(), beside);
    assert_eq!(
        refusing
            .lines()
            .iter()
            .filter(|line| line.contains("config validate --json"))
            .count(),
        1,
        "a refusal of the text is never tried again"
    );
    assert!(
        !refusing
            .lines()
            .iter()
            .any(|line| line.contains(&format!("restart -- {UNIT}"))),
        "{:#?}",
        refusing.lines()
    );
    let line = said
        .iter()
        .find(|line| line.contains("gateway block") && line.contains("not written again"))
        .unwrap_or_else(|| panic!("{said:#?}"));
    assert!(!line.contains(&token), "{line}");
    assert!(line.contains("the gateway not restarted"), "{line}");

    a_round_asks_the_one_shot(&lamp);
}

/// The app's tap (#6240, V2's ask of 12 Nov) is a deliberate try again, as
/// for Hermes: a recent failure that waits a day for a round is started at
/// once in the window the tap opens; an install under way is still left
/// alone until it is taken as stuck.
#[test]
fn an_ask_from_the_app_tries_a_recent_openclaw_failure_again() {
    const HOUR_MS: u64 = 60 * 60 * 1000;
    let lamp = Lamp::new();
    lamp.harness_there();
    write(&lamp.records(), failed(100, "no_memory"));
    let mut systemd = Fake::default();
    assert_eq!(round(&lamp, &mut systemd, false, 100 + HOUR_MS), None);
    let asked = |systemd: &mut Fake, at: u64| {
        after_round(
            lamp.root(),
            &lamp.records(),
            sk(false),
            systemd,
            &mut Runs::new(&lamp).runner(),
            at,
            Ok(crate::hermes_schedule::Window::Asked),
            &mut quiet(),
        )
    };
    let mut tapped = Fake::default();
    assert_eq!(
        asked(&mut tapped, 100 + HOUR_MS).unwrap().install,
        "installing"
    );
    // Under way: a tap starts nothing more.
    let mut again = Fake::default();
    assert_eq!(asked(&mut again, 100 + 2 * HOUR_MS), None);
}

/// (#6530) OpenClaw's namespace script and a pane's way into the running
/// gateway's namespaces both put the shared stand-in's folder first on the
/// `PATH`, once, before what runs OpenClaw; the wrapper says once, outside
/// the namespace, that Harness's hooks aren't there yet.
#[test]
fn openclaw_finds_the_hook_stand_in_first_on_its_path() {
    for skills in [false, true] {
        let text = ns_text(sk(skills));
        assert_eq!(text.matches(agent_ns::PATH_LINES).count(), 1);
        let path = text.find(agent_ns::PATH_LINES).unwrap();
        assert!(path < text.rfind(RUN_LINE).unwrap());
        assert!(path < text.find("if [ \"$M\" = on ]; then").unwrap());
    }
    let wrapper = wrapper_text();
    assert_eq!(wrapper.matches(agent_ns::PATH_LINES).count(), 1);
    assert!(wrapper.contains(&format!("{}exec /usr/bin/nsenter ", agent_ns::PATH_LINES)));
    let note = agent_ns::hook_note_line("openclaw");
    assert_eq!(wrapper.matches(&note).count(), 1);
    assert!(wrapper.find(&note) < wrapper.find("PAI_NS_UID="));
    assert!(wrapper[..512].contains("Written by lamp-update."));
}

/// #6685: OpenClaw takes no skill's run yet (its own fenced path per run is
/// a later step), so its namespace never shows pai-tasks' runs' token
/// folder, whatever it is asked; [`Shown::tasks`] shows pai-control's
/// socket alone, read-only (Hermes's own lines), and no round asks for it.
#[test]
fn openclaws_namespace_never_shows_the_runs_token_folder() {
    for skills in [false, true] {
        for tasks in [false, true] {
            let text = ns_text(Shown {
                skills,
                tasks,
                one_path: false,
            });
            assert!(!text.contains("/run/pai-tasks/runs"), "{text}");
            assert!(!text.to_ascii_lowercase().contains("hermes"), "{text}");
            assert_eq!(text.contains("L=/run/pai-control/control.sock"), tasks);
        }
        assert_eq!(
            ns_text(Shown {
                skills,
                tasks: false,
                one_path: true,
            }),
            ns_text(sk(skills)),
            "OpenClaw is not on the one run path yet"
        );
    }
}

/// #6685 step 4: with the one run path off, OpenClaw's wrapper is
/// byte for byte as before; on, it is a gateway agent's: the mark and the
/// data after `#!/bin/sh`, the rest as before, lamp-update's mark in its
/// first 512 bytes, and its namespace shows pai-control's socket alone.
#[test]
fn the_one_path_makes_openclaw_a_gateway_agent_and_off_changes_nothing() {
    for shown in [sk(false), sk(true)] {
        assert_eq!(wrapper_text_for(shown), wrapper_text());
    }
    let on = Shown {
        skills: true,
        tasks: true,
        one_path: true,
    };
    let text = wrapper_text_for(on);
    let head = format!("#!/bin/sh\n{GATEWAY_MARK}{GATEWAY_DATA}");
    assert!(text.starts_with(&head), "{text}");
    assert_eq!(&text[head.len()..], &wrapper_text()["#!/bin/sh\n".len()..]);
    assert!(text[..512].contains(agent_ns::wrapper::MARK));
    for line in GATEWAY_DATA.lines() {
        assert!(line.starts_with("#@"), "{line}");
    }
    assert!(GATEWAY_DATA.contains(&format!("#@port {PORT}\n")));
    assert!(GATEWAY_DATA.contains(&format!("#@ns {NS}\n")));
    assert!(!GATEWAY_DATA.contains("--local"));
    let ns = ns_text(on);
    assert!(ns.contains(
        " L=/run/pai-control/control.sock B=/run/pai-tasks/model.sock P=/var/lib/pai/skills-dev S=/tmp/.lampos-ns\nQ=/run/pai-skill-start\n"
    ));
    assert!(!ns_text(sk(true)).contains("L=/run/pai-control/control.sock"));
}

/// #6685 (the lead): the one run path alone (`LAMP_SKILL_DEFAULT_AGENT`
/// on, as Hermes's one run path wrapper) shows OpenClaw pai-control's
/// socket, the pushed skills and the gateway mark: no second switch. Its
/// wrapper and namespace are byte for byte what both switches on wrote
/// before (#6882's `one_path && gateway_runs`, built here the old way), so
/// pai-tasks' acceptance of that text holds. Off, as before #6685.
#[test]
fn the_one_path_alone_shows_openclaw_what_both_switches_did() {
    for skills in [false, true] {
        let on = shown(skills, true);
        assert!(on.tasks && on.one_path && on.skills == skills);
        // Today's `one_path && gateway_runs` text, built the old way.
        let old = Shown {
            skills,
            tasks: true,
            one_path: true,
        };
        let old_wrapper = format!(
            "#!/bin/sh\n{GATEWAY_MARK}{GATEWAY_DATA}{}",
            wrapper_text().strip_prefix("#!/bin/sh\n").unwrap()
        );
        assert_eq!(wrapper_text_for(on).as_bytes(), old_wrapper.as_bytes());
        assert_eq!(ns_text(on).as_bytes(), ns_text(old).as_bytes());
        let ns = ns_text(on);
        assert!(ns.contains(
            " L=/run/pai-control/control.sock B=/run/pai-tasks/model.sock P=/var/lib/pai/skills-dev S=/tmp/.lampos-ns\nQ=/run/pai-skill-start\n"
        ), "{ns}");
        assert!(ns.contains("/var/lib/pai/skills-dev, read-only, when there, for the\n"));
        assert!(ns.contains("if [ -d \"$P\" ]; then mkdir -m 0700"));
        assert!(!ns.contains("if [ \"${PAI_NS_NET-}\" = run ] && [ -d \"$P\" ]"));
        // The gateway form, never the per-run one: OpenClaw can't open its
        // state outside its gateway's PID namespace.
        let wrapper = wrapper_text_for(on);
        assert!(wrapper.starts_with(&format!("#!/bin/sh\n{GATEWAY_MARK}")));
        assert!(!wrapper.contains(agent_ns::wrapper::ONE_PATH_MARK));
        assert!(wrapper[..512].contains(agent_ns::wrapper::MARK));

        // Off: byte for byte as before #6685.
        let before = sk(skills);
        let off = shown(skills, false);
        assert_eq!(off, before);
        assert_eq!(ns_text(off), ns_text(before));
        assert_eq!(wrapper_text_for(off), wrapper_text());
        assert!(!ns_text(off).contains("/run/pai-control/control.sock"));
        assert!(!wrapper_text_for(off).contains(GATEWAY_MARK));
    }
}

/// #6685 (the lead): lamp-update reads no gateway runs switch of its own,
/// in any of the files that decide what OpenClaw is shown.
#[test]
fn lamp_update_reads_no_gateway_runs_switch() {
    let switch = concat!("PAI_SKILL_", "GATEWAY_RUNS");
    for (name, source) in [
        (
            "openclaw_install.rs",
            include_str!("../openclaw_install.rs"),
        ),
        ("switches.rs", include_str!("../switches.rs")),
        ("agent_ns.rs", include_str!("../agent_ns.rs")),
        ("main.rs", include_str!("../main.rs")),
        ("hermes_install.rs", include_str!("../hermes_install.rs")),
    ] {
        assert!(!source.contains(switch), "{name} reads {switch}");
        assert!(!source.contains("GATEWAY_RUNS_SWITCH"), "{name}");
        assert!(!source.contains("gateway_runs"), "{name}");
    }
}

/// #6685 (the lead): nothing the one run path changes writes OpenClaw's
/// shared config ([`CONFIG`]). The one write of it in lamp-update is the
/// install's own `gateway` block ([`gateway_config`], the gateway's token,
/// as before #6685), which takes no [`Shown`]: the switches never reach it.
/// The written wrapper and namespace never name it.
#[test]
fn the_one_path_writes_nothing_to_openclaws_shared_config() {
    let source = include_str!("../openclaw_install.rs");
    let code = source.split("\n#[cfg(test)]").next().unwrap();
    // The writer, and (#7868) a round's read-only check of the `gateway`
    // block, and the install's look for pai-tasks' search merge, which
    // write nothing.
    // All by OpenClaw's state folder's handle: the one reader ([`read_config`]) and the writer.
    assert_eq!(code.matches("on(root, CONFIG)").count(), 0);
    assert_eq!(code.matches("read_config(root)").count(), 2);
    let merge_look = code
        .split_once("fn names_searxng(")
        .unwrap()
        .1
        .split_once("\n}\n")
        .unwrap()
        .0;
    assert!(merge_look.contains("read_config(root)"));
    assert!(!merge_look.contains("write") && !merge_look.contains("replace"));
    let reader = code
        .split_once("fn gateway_block_due(")
        .unwrap()
        .1
        .split_once("\n}\n")
        .unwrap()
        .0;
    assert!(reader.contains("read_config(root)"));
    assert!(!reader.contains("write") && !reader.contains("replace"));
    let writer = code
        .split_once("fn gateway_config(")
        .unwrap()
        .1
        .split_once("\n}\n")
        .unwrap()
        .0;
    assert!(writer.contains("named(CONFIG)"));
    assert!(!writer.contains("Shown"));
    assert!(
        !code.contains("CONFIG, "),
        "CONFIG handed to another writer"
    );
    for skills in [false, true] {
        for one_path in [false, true] {
            let shown = shown(skills, one_path);
            assert!(!wrapper_text_for(shown).contains("openclaw.json"));
            assert!(!ns_text(shown).contains("openclaw.json"));
        }
    }
    // And the files `shown` reaches are the wrapper and the namespace
    // script alone, never the config.
    let entry_points = code
        .split_once("fn write_entry_points(root: &Path, shown: Shown)")
        .unwrap()
        .1
        .split_once("\n}\n")
        .unwrap()
        .0;
    assert!(entry_points.contains("write_root_file(root, NS, &ns_text(shown), 0o755)"));
    assert!(
        entry_points.contains("write_root_file(root, WRAPPER, &wrapper_text_for(shown), 0o755)")
    );
    assert!(!entry_points.contains("CONFIG"));
}

/// The one run path is carried through the one-shot's ask, so its
/// install writes the wrapper the round looks for.
#[test]
fn the_ask_carries_the_one_path() {
    let dir = tempfile::tempdir().unwrap();
    let on = Shown {
        skills: true,
        tasks: true,
        one_path: true,
    };
    ask(dir.path(), false, on).unwrap();
    let asked: Ask = serde_json::from_slice(&fs::read(dir.path().join(ASK)).unwrap()).unwrap();
    assert!(asked.one_path && asked.tasks && asked.skills);
    ask(dir.path(), false, sk(true)).unwrap();
    let text = fs::read_to_string(dir.path().join(ASK)).unwrap();
    assert!(
        !text.contains("one_path"),
        "off writes the ask as before: {text}"
    );
}

/// #6882 P1-1: with the one run path on, OpenClaw's namespace shows the
/// pushed skills' folder without `PAI_NS_NET` (the gateway's unit never
/// sets it), each edit found once; off, the text is byte for byte
/// Hermes's with only [`ENGINE_EDITS`], as before.
#[test]
fn the_one_path_shows_the_pushed_skills_without_ns_net_and_off_changes_nothing() {
    for skills in [false, true] {
        for tasks in [false, true] {
            let mut before = hermes_install::ns_text(skills, tasks);
            // A voice make's home lines are Hermes's alone (pai-voice's
            // `ns_text`): taken out with `tasks`, as there.
            if tasks {
                before = before.replacen(hermes_install::NS_HOME_LINE, "", 1);
            }
            for (from, to) in ENGINE_EDITS {
                before = before.replace(from, to);
            }
            let before = before.replacen(
                RUN_LINE,
                &format!("{NPM_CI_MODE}{GATEWAY_RUN}{RUN_LINE}"),
                1,
            );
            let off = Shown {
                skills,
                tasks,
                one_path: false,
            };
            assert_eq!(ns_text(off), before, "off: as before");
            if !tasks {
                assert_eq!(
                    ns_text(Shown {
                        one_path: true,
                        ..off
                    }),
                    before
                );
                continue;
            }
            for (from, _) in RUNS_EDITS {
                assert_eq!(before.matches(from).count(), 1, "`{from}`");
            }
            let on = ns_text(Shown {
                one_path: true,
                ..off
            });
            assert!(
                on.contains("if [ -d \"$P\" ]; then mkdir -m 0700 \"$S/p\""),
                "{on}"
            );
            // PAI_NS_NET's other steps stay behind it.
            assert_eq!(
                on.matches("if [ \"${PAI_NS_NET-}\" = run ]").count(),
                before.matches("if [ \"${PAI_NS_NET-}\" = run ]").count() - 1
            );
            assert!(on.contains("model.sock"));
            let checked = std::process::Command::new("/bin/sh")
                .args(["-n", "-c", &on])
                .output()
                .unwrap();
            assert!(checked.status.success(), "{checked:?}");
        }
    }
}

/// #6882 P1-1, run under `sh` with every mount stubbed on a stand-in
/// root that has the pushed skills' folder, and no `PAI_NS_NET` (as the
/// gateway's unit runs it): with the one run path on, the folder is
/// staged, moved back and remounted read-only; off, never touched.
#[test]
fn the_gateways_namespace_shows_the_pushed_skills_read_only_with_the_one_path() {
    for one_path in [false, true] {
        let folder = tempfile::tempdir().unwrap();
        let base = folder.path().to_string_lossy().into_owned();
        let at = |path: &str| format!("{base}/root{path}");
        let stubs = folder.path().join("stubs");
        fs::create_dir_all(&stubs).unwrap();
        let log = folder.path().join("log");
        let resolv = at("/run/systemd/resolve/stub-resolv.conf");
        for made in [
            PLACE,
            WORK,
            SKILLS,
            "/etc/pai",
            "/dev/shm",
            "/run/systemd/resolve",
            hermes_install::PUSHED,
        ] {
            fs::create_dir_all(at(made)).unwrap();
        }
        fs::write(&resolv, "nameserver 127.0.0.53\n").unwrap();
        let uid_map = folder.path().join("uid_map");
        fs::write(&uid_map, "         0        996          1\n").unwrap();
        let stub = "#!/bin/sh\necho \"${0##*/} $*\" >> \"$LOG\"\n\
                    case ${0##*/} in findmnt) echo rw,nosuid,nodev,relatime;; readlink) echo \"$RESOLV\";; \
                    unshare) echo ran;; esac\n";
        for name in [
            "mount", "findmnt", "mkdir", "rmdir", "rm", "touch", "readlink", "unshare", "ip", "ln",
        ] {
            let path = stubs.join(name);
            fs::write(&path, stub).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut text = ns_text(Shown {
            skills: false,
            tasks: true,
            one_path,
        });
        let moved = [
            "/var/tmp",
            "/var/lib",
            "/etc/pai",
            "/etc/resolv.conf",
            "/dev/shm",
            "/tmp",
            "/run",
        ];
        for (n, path) in moved.iter().enumerate() {
            text = text.replace(path, &format!("\u{1}{n}\u{1}"));
        }
        for (n, path) in moved.iter().enumerate() {
            text = text.replace(&format!("\u{1}{n}\u{1}"), &at(path));
        }
        let text = text
            .replace("/proc/self/uid_map", &uid_map.to_string_lossy())
            .replace("/usr/bin/unshare", &stubs.join("unshare").to_string_lossy());
        let script = folder.path().join("openclaw-ns");
        fs::write(&script, text).unwrap();
        let out = std::process::Command::new("/bin/sh")
            .arg(&script)
            .arg("gateway")
            .current_dir(at(WORK))
            .env("PATH", format!("{}:/usr/bin:/bin", stubs.display()))
            .env("LOG", &log)
            .env("RESOLV", &resolv)
            .env("PAI_NS_UID", "996")
            .env("PAI_NS_GID", "994")
            .env_remove("PAI_NS_NET")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let lines: Vec<String> = fs::read_to_string(&log)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        let stage = at("/tmp/.lampos-ns");
        let pushed = at(hermes_install::PUSHED);
        let wanted = [
            format!("mkdir -m 0700 {stage}/p"),
            format!("mount --bind {pushed} {stage}/p"),
            format!("mount --move {stage}/p {pushed}"),
            format!("mount -o remount,bind,ro,nosuid,nodev,relatime {pushed}"),
            format!("rmdir {stage}/p"),
        ];
        let places: Vec<Option<usize>> = wanted
            .iter()
            .map(|line| lines.iter().position(|l| l == line))
            .collect();
        if one_path {
            let places: Vec<usize> = places
                .iter()
                .zip(&wanted)
                .map(|(at, line)| at.unwrap_or_else(|| panic!("no `{line}` in {lines:#?}")))
                .collect();
            assert!(places.is_sorted(), "{lines:#?}");
        } else {
            assert!(
                !lines.iter().any(|line| line.contains(&pushed)),
                "{lines:#?}"
            );
        }
        // No model socket and no relay without PAI_NS_NET, either way.
        assert!(!lines.iter().any(|line| line.contains("model.sock")));
        assert!(!lines.iter().any(|line| line.contains("net-relay")));
    }
}

/// The one run path's launcher and its socket folder (#6685): fixed
/// root paths, never under Harness's project, which every gateway agent
/// can write.
#[test]
fn the_launcher_is_a_fixed_root_path_outside_the_work_folder() {
    assert_eq!(SKILL_START, "/usr/local/lib/pai/skill-start");
    assert_eq!(START_SOCKET_DIR, "/run/pai-skill-start");
    // Never under pai-tasks' runtime folder, which its restart wipes.
    assert!(!START_SOCKET_DIR.starts_with("/run/pai-tasks"));
    assert_eq!(TASKS_BINARY, "/opt/pai/tasks/current/pai-tasks");
    assert_eq!(Path::new(SKILL_START).parent(), Path::new(NS).parent());
    for path in [SKILL_START, START_SOCKET_DIR] {
        assert!(!ALLOWED.iter().any(|shown| path.starts_with(shown)));
    }
}

fn one_path() -> Shown {
    shown(true, true)
}

const TASKS_BYTES: &[u8] = b"\x7fELF a stand-in for pai-tasks";

/// The installed pai-tasks, with `bytes`.
fn tasks_there(lamp: &Lamp, bytes: &[u8]) {
    let at = lamp.at(TASKS_BINARY);
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(at, bytes).unwrap();
}

/// The approvals lines of `runs`.
fn approvals(runs: &Runs) -> Vec<String> {
    runs.lines()
        .into_iter()
        .filter(|line| line.contains(" approvals "))
        .collect()
}

/// An allow-list edit as lamp-update runs it: as `lampos`, through the
/// wrapper, into the running gateway.
fn approvals_line(edit: &str, agent: &str, path: &str) -> String {
    format!("{AS_LAMPOS}{WRAPPER} approvals allowlist {edit} --gateway --agent {agent} {path}")
}

fn on_lines() -> [String; 3] {
    [
        approvals_line("add", "main", SKILL_START),
        approvals_line("remove", "main", OLD_RUN_START),
        approvals_line("remove", "lamp-skill-run", OLD_RUN_START),
    ]
}

/// An install with this build's own pins, as the one-shot runs it over
/// an OpenClaw already there.
fn install_built(lamp: &Lamp, runs: &Runs, at: u64) -> Option<OpenclawInstall> {
    let mut run = runs.runner();
    install_with(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || at,
        &mut quiet(),
        &Kit::BUILT,
    )
    .unwrap()
}

fn round_shown(lamp: &Lamp, systemd: &mut Fake, shown: Shown) -> Option<OpenclawInstall> {
    round_with(lamp, systemd, shown, &Runs::new(lamp))
}

/// A round whose commands `runs` answers and logs.
fn round_with(
    lamp: &Lamp,
    systemd: &mut Fake,
    shown: Shown,
    runs: &Runs,
) -> Option<OpenclawInstall> {
    after_round(
        lamp.root(),
        &lamp.records(),
        shown,
        systemd,
        &mut runs.runner(),
        10,
        Ok(crate::hermes_schedule::Window::Reached),
        &mut quiet(),
    )
}

/// #6685: with the one run path on, the install writes the launcher (a
/// byte copy of pai-tasks, 0755), restarts the gateway, then gives agent
/// `main` the launcher's exact path through the running gateway as
/// `lampos` and takes the earlier glob out of `main` and the withdrawn
/// fence agent; never through OpenClaw's config.
#[test]
fn the_one_path_lets_agent_main_run_the_launcher_alone() {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    assert!(lamp.asked().unwrap().one_path);
    let runs = Runs::new(&lamp);
    let said = install(&lamp, &runs, 20).unwrap();
    assert_eq!(said.install, "installed", "{:#?}", runs.lines());
    assert!(said.exec_allowlist);
    assert_eq!(fs::read(lamp.at(SKILL_START)).unwrap(), TASKS_BYTES);
    assert!(
        fs::symlink_metadata(lamp.at(SKILL_START))
            .unwrap()
            .is_file()
    );
    assert_eq!(mode(&lamp.at(SKILL_START)), 0o755);
    assert_eq!(approvals(&runs), on_lines());
    assert_eq!(
        fs::read_to_string(lamp.unit()).unwrap(),
        unit_text_for(one_path())
    );
    let made = runs.position(&format!(
        "install -d -o pai -g pai -m 0755 {START_SOCKET_DIR}"
    ));
    let restart = runs.position(&format!("systemctl start {UNIT}"));
    assert!(
        made < restart
            && runs.position("systemctl try-restart pai-tasks.service") < restart
            // The allow-list's look (#8324: `settled` looks before it too).
            && runs.lines()[restart..].contains(&format!("systemctl is-active --quiet {UNIT}"))
            && restart < runs.position(" approvals allowlist add ")
    );
    assert!(
        !approvals(&runs)
            .iter()
            .any(|line| line.contains("openclaw.json")
                || line.contains("approvals set")
                || line.contains(NS)
                || line.contains('*') && line.contains(" add "))
    );
    let config: serde_json::Value =
        serde_json::from_slice(&fs::read(lamp.at(CONFIG)).unwrap()).unwrap();
    assert_eq!(
        config.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["gateway"],
        "the install's own key alone: the one path writes none"
    );

    // Done: a round asks nothing, and an install asked again runs no
    // approvals command and leaves the launcher as it is.
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    assert_eq!(lamp.asked(), None);
    let written = fs::metadata(lamp.at(SKILL_START)).unwrap().ino();
    ask(&lamp.records(), false, one_path()).unwrap();
    let again = Runs::new(&lamp);
    assert!(install_built(&lamp, &again, 30).unwrap().exec_allowlist);
    assert_eq!(approvals(&again), Vec::<String>::new());
    assert_eq!(fs::metadata(lamp.at(SKILL_START)).unwrap().ino(), written);
}

/// A new pai-tasks: the round sees the launcher is not its copy and asks
/// the one-shot, which writes it again without installing anything.
#[test]
fn the_launcher_follows_the_installed_lamp_tasks() {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    install(&lamp, &Runs::new(&lamp), 20).unwrap();
    round_shown(&lamp, &mut systemd, one_path());
    assert_eq!(lamp.asked(), None);

    tasks_there(&lamp, b"\x7fELF the next pai-tasks");
    round_shown(&lamp, &mut systemd, one_path());
    assert!(lamp.asked().unwrap().one_path, "asked again");
    let runs = Runs::new(&lamp);
    let said = install_built(&lamp, &runs, 40).unwrap();
    assert!(said.install == "installed" && said.exec_allowlist);
    assert_eq!(
        fs::read(lamp.at(SKILL_START)).unwrap(),
        b"\x7fELF the next pai-tasks"
    );
    assert_eq!(mode(&lamp.at(SKILL_START)), 0o755);
    assert!(
        !runs
            .lines()
            .iter()
            .any(|line| line.contains(NPM_CI_ENV) || line.contains("systemctl restart"))
    );

    // A mode not 0755 is due too.
    fs::set_permissions(lamp.at(SKILL_START), fs::Permissions::from_mode(0o775)).unwrap();
    assert!(launcher_due(lamp.root(), one_path()));
}

/// An OpenClaw installed by an earlier build (the glob's, or none): the
/// round asks the one-shot, which writes the launcher and edits the
/// allow-list without installing anything again.
#[test]
fn an_openclaw_installed_before_the_launcher_gets_it() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    install(&lamp, &Runs::new(&lamp), 20).unwrap();
    let mut old = lamp.said().unwrap();
    old.exec_allowlist = false;
    write(&lamp.records(), old);
    tasks_there(&lamp, TASKS_BYTES);

    round_shown(&lamp, &mut systemd, one_path());
    assert!(lamp.asked().unwrap().one_path, "asked again");
    let runs = Runs::new(&lamp);
    let said = install_built(&lamp, &runs, 40).unwrap();
    assert!(said.install == "installed" && said.exec_allowlist);
    assert_eq!(fs::read(lamp.at(SKILL_START)).unwrap(), TASKS_BYTES);
    assert_eq!(approvals(&runs), on_lines());
    assert!(!runs.lines().iter().any(|line| line.contains(NPM_CI_ENV)));
}

/// lamp-dbda (#9961 c7846949514): the entry not added yet, no answer on
/// the lamp's agent (Unknown) and the gateway down: nothing will start it,
/// so no one-shot is asked for it, round after round. With the gateway
/// running it still waits for pai-tasks to say the agent (#11316, #11333);
/// OpenClaw wanted asks as before.
#[test]
fn no_one_shot_for_the_entry_while_the_agent_is_unknown_and_the_gateway_down() {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    install(&lamp, &Runs::new(&lamp), 20).unwrap();
    let mut old = lamp.said().unwrap();
    old.exec_allowlist = false;
    write(&lamp.records(), old);
    let at = |systemd: &mut Fake, gateway: Gateway, runs: &Runs| {
        after_round_with(
            lamp.root(),
            &lamp.records(),
            one_path(),
            gateway,
            true,
            systemd,
            &mut runs.runner(),
            30,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut quiet(),
        )
    };
    let down = || Runs {
        fail_on: Some(" is-active "),
        ..Runs::new(&lamp)
    };
    for _ in 0..2 {
        let mut systemd = Fake::default();
        at(&mut systemd, Gateway::Unknown, &down());
        assert_eq!(lamp.asked(), None, "no one-shot");
        assert!(!systemd.asked.contains(&"start"), "{:?}", systemd.asked);
        let said = lamp.said().unwrap();
        assert!(said.install == "installed" && !said.exec_allowlist);
    }
    // Running with no answer: #11316's rule (#11333) holds maintenance too
    // until pai-tasks says the lamp's agent, so nothing is asked either.
    let mut systemd = Fake::default();
    at(&mut systemd, Gateway::Unknown, &Runs::new(&lamp));
    assert_eq!(lamp.asked(), None, "running, agent unknown");
    assert!(!systemd.asked.contains(&"start"), "{:?}", systemd.asked);
    // OpenClaw wanted: asked, as before.
    let mut systemd = Fake::default();
    at(&mut systemd, Gateway::Wanted, &Runs::new(&lamp));
    assert!(lamp.asked().unwrap().one_path);
}

/// An add that fails (the gateway not answering yet) is not done: the
/// install is still `installed`, the entry points stay, the record says
/// no entry, and the next round asks again; the next try adds it.
#[test]
fn a_failed_add_is_retried_and_never_fails_the_install() {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    let runs = Runs {
        fail_on: Some(" approvals allowlist add "),
        ..Runs::new(&lamp)
    };
    let said = install(&lamp, &runs, 20).unwrap();
    assert_eq!(
        (said.install.as_str(), said.error.as_deref()),
        ("installed", None)
    );
    assert!(!said.exec_allowlist);
    assert!(lamp.at(WRAPPER).exists() && lamp.at(NS).exists() && lamp.at(SKILL_START).exists());
    // #8444: the failed add runs once more after the gateway settled.
    let [add, main, fence] = on_lines();
    assert_eq!(
        approvals(&runs),
        [add.clone(), add, main, fence],
        "the removes still run"
    );

    round_shown(&lamp, &mut systemd, one_path());
    assert!(lamp.asked().unwrap().one_path, "asked again");
    let runs = Runs::new(&lamp);
    assert!(install_built(&lamp, &runs, 30).unwrap().exec_allowlist);
    assert_eq!(
        approvals(&runs)[0],
        approvals_line("add", "main", SKILL_START)
    );
}

/// The gateway not running: nothing is run against it, said, and retried.
#[test]
fn no_gateway_running_leaves_the_allow_list_for_the_next_round() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    install(&lamp, &Runs::new(&lamp), 20).unwrap();
    let mut old = lamp.said().unwrap();
    old.exec_allowlist = false;
    write(&lamp.records(), old);
    ask(&lamp.records(), false, one_path()).unwrap();
    let runs = Runs {
        fail_on: Some(" is-active "),
        ..Runs::new(&lamp)
    };
    let said = install_built(&lamp, &runs, 30).unwrap();
    assert!(said.install == "installed" && !said.exec_allowlist);
    assert_eq!(approvals(&runs), Vec::<String>::new());
}

/// A remove that fails is passed over: the add still counts.
#[test]
fn a_failed_remove_is_not_fatal() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    let runs = Runs {
        fail_on: Some(" approvals allowlist remove "),
        ..Runs::new(&lamp)
    };
    let said = install(&lamp, &runs, 20).unwrap();
    assert!(said.install == "installed" && said.exec_allowlist);
    // #8444: main's failed remove runs once more; the old fence agent's,
    // expected to fail, does not.
    let [add, main, fence] = on_lines();
    assert_eq!(approvals(&runs), [add, main.clone(), main, fence]);
}

/// With the one run path off, the install takes the launcher and agent
/// `main`'s entries out (failures passed over), and adds nothing.
#[test]
fn the_one_path_off_takes_the_launcher_and_the_entries_out() {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    install(&lamp, &Runs::new(&lamp), 20).unwrap();
    assert!(lamp.at(SKILL_START).exists());
    fs::write(lamp.at(START_SOCKET_DIR).join("start.sock"), "").unwrap();

    // Off: the round sees the entry recorded and the launcher there.
    round_shown(&lamp, &mut systemd, sk(true));
    assert!(!lamp.asked().unwrap().one_path, "asked with it off");
    let runs = Runs {
        fail_on: Some(" approvals allowlist remove "),
        ..Runs::new(&lamp)
    };
    let said = install(&lamp, &runs, 30).unwrap();
    assert!(said.install == "installed" && !said.exec_allowlist);
    assert!(fs::symlink_metadata(lamp.at(SKILL_START)).is_err());
    assert!(fs::symlink_metadata(lamp.at(START_SOCKET_DIR)).is_err());
    assert_eq!(fs::read_to_string(lamp.unit()).unwrap(), UNIT_TEXT);
    assert!(
        !runs
            .lines()
            .iter()
            .any(|line| line.contains(START_SOCKET_DIR))
    );
    assert_eq!(
        approvals(&runs),
        // #8444: each failed remove runs once more.
        [
            approvals_line("remove", "main", SKILL_START),
            approvals_line("remove", "main", SKILL_START),
            approvals_line("remove", "main", OLD_RUN_START),
            approvals_line("remove", "main", OLD_RUN_START)
        ]
    );
    assert!(!launcher_due(lamp.root(), sk(true)));
    round_shown(&lamp, &mut systemd, sk(true));
    assert_eq!(lamp.asked(), None, "nothing left to do");
}

/// #6685: a factory reset wipes OpenClaw's approvals and keeps the
/// record (`exec_allowlist` true): every round with the gateway up runs
/// agent `main`'s add again (only it: no remove, no install, no one-shot).
/// An add refused marks the record and asks the one-shot; with the
/// gateway down the round runs nothing and keeps the record.
#[test]
fn every_round_adds_agent_mains_entry_again_with_the_gateway_up() {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    install(&lamp, &Runs::new(&lamp), 20).unwrap();
    assert!(lamp.said().unwrap().exec_allowlist);

    for _ in 0..2 {
        let runs = Runs::new(&lamp);
        assert_eq!(round_with(&lamp, &mut systemd, one_path(), &runs), None);
        assert_eq!(
            approvals(&runs),
            [approvals_line("add", "main", SKILL_START)]
        );
        assert!(
            runs.position(&format!("systemctl is-active --quiet {UNIT}"))
                < runs.position(" approvals ")
        );
        assert_eq!(lamp.asked(), None, "no one-shot");
        assert!(lamp.said().unwrap().exec_allowlist);
    }

    let down = Runs {
        fail_on: Some(" is-active "),
        ..Runs::new(&lamp)
    };
    round_with(&lamp, &mut systemd, one_path(), &down);
    assert_eq!(approvals(&down), Vec::<String>::new());
    assert!(lamp.said().unwrap().exec_allowlist && lamp.asked().is_none());

    let refused = Runs {
        fail_on: Some(" approvals allowlist add "),
        ..Runs::new(&lamp)
    };
    round_with(&lamp, &mut systemd, one_path(), &refused);
    assert!(!lamp.said().unwrap().exec_allowlist);
    assert!(lamp.asked().unwrap().one_path, "the one-shot is asked");
    let runs = Runs::new(&lamp);
    assert!(install_built(&lamp, &runs, 40).unwrap().exec_allowlist);
    assert_eq!(approvals(&runs), on_lines());

    // With the one run path off, a round adds nothing.
    let off = Runs::new(&lamp);
    round_with(&lamp, &mut systemd, sk(true), &off);
    assert!(!approvals(&off).iter().any(|line| line.contains(" add ")));
}

/// What `ss -Hltn` says of a gateway listening on [`PORT`]: past its
/// startup ([`past_startup`]) with no start or uptime to read.
const LISTENING: &str = "LISTEN 0 511 127.0.0.1:18789 0.0.0.0:*";

/// #7135 (c0a4's reboot #3, 22:59:00): a round right after a boot found
/// the gateway active but not ready ("Config unavailable"), read it as the
/// entry gone, and asked the one-shot, which reinstalled OpenClaw. Not
/// ready is unknown: the add is asked again until taken; never taken, the
/// record keeps the entry and nothing is asked. Another refusal still
/// marks the record and asks the one-shot, once.
#[test]
fn a_round_reads_a_gateway_not_ready_as_unknown_never_as_the_entry_gone() {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    install(&lamp, &Runs::new(&lamp), 20).unwrap();
    assert!(lamp.said().unwrap().exec_allowlist && lamp.asked().is_none());

    let round = |systemd: &mut Fake, run: &mut Runner| {
        after_round(
            lamp.root(),
            &lamp.records(),
            one_path(),
            systemd,
            run,
            30,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut quiet(),
        )
    };
    let not_ready = [
        format!("{CONFIG_NOT_READY}; cannot validate --agent."),
        format!("/usr/bin/env: {NODE_NOT_READY}"),
    ];
    for why in &not_ready {
        // Not ready twice, then taken: one round, the entry kept.
        let mut adds = 0;
        let mut run = |argv: &[String]| -> Result<String, String> {
            if argv[0] == "ss" {
                return Ok(LISTENING.into());
            }
            if argv.iter().any(|arg| arg == "add") {
                adds += 1;
                if adds < 3 {
                    return Err(why.clone());
                }
            }
            Ok(String::new())
        };
        round(&mut systemd, &mut run);
        assert_eq!(adds, 3, "{why}");
        assert!(lamp.said().unwrap().exec_allowlist, "{why}");
        assert_eq!(lamp.asked(), None, "{why}");

        // Never ready in the round: unknown, nothing marked or asked.
        let mut adds = 0;
        let mut run = |argv: &[String]| -> Result<String, String> {
            if argv[0] == "ss" {
                return Ok(LISTENING.into());
            }
            if argv.iter().any(|arg| arg == "add") {
                adds += 1;
                return Err(why.clone());
            }
            Ok(String::new())
        };
        round(&mut systemd, &mut run);
        assert_eq!(adds, ADD_TRIES, "{why}");
        assert!(lamp.said().unwrap().exec_allowlist, "{why}");
        assert_eq!(lamp.asked(), None, "no reinstall: {why}");
    }

    // Another refusal: marked and asked, not tried again.
    let mut adds = 0;
    let mut run = |argv: &[String]| -> Result<String, String> {
        if argv[0] == "ss" {
            return Ok(LISTENING.into());
        }
        if argv.iter().any(|arg| arg == "add") {
            adds += 1;
            return Err("unknown agent".into());
        }
        Ok(String::new())
    };
    round(&mut systemd, &mut run);
    assert_eq!(adds, 1);
    assert!(!lamp.said().unwrap().exec_allowlist);
    assert!(lamp.asked().unwrap().one_path, "the one-shot is asked");
}

/// The one run path switched off with the gateway down: nothing is run,
/// and the record keeps the entry, so the next round asks again; with
/// the gateway up, the removes run and the record drops it.
#[test]
fn a_switch_off_with_the_gateway_down_is_retried_until_the_removes_run() {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    install(&lamp, &Runs::new(&lamp), 20).unwrap();

    round_shown(&lamp, &mut systemd, sk(true));
    assert!(!lamp.asked().unwrap().one_path);
    let down = Runs {
        fail_on: Some(" is-active "),
        ..Runs::new(&lamp)
    };
    let said = install_built(&lamp, &down, 30).unwrap();
    assert!(said.install == "installed" && said.exec_allowlist);
    assert_eq!(approvals(&down), Vec::<String>::new());

    // Again with the gateway down, OpenClaw now there as off wants it
    // (nothing installed): still kept.
    round_shown(&lamp, &mut systemd, sk(true));
    assert!(present(lamp.root(), sk(true)) && !lamp.asked().unwrap().one_path);
    let down = Runs {
        fail_on: Some(" is-active "),
        ..Runs::new(&lamp)
    };
    let said = install_built(&lamp, &down, 35).unwrap();
    assert!(said.install == "installed" && said.exec_allowlist);
    assert!(!down.lines().iter().any(|line| line.contains(NPM_CI_ENV)));

    round_shown(&lamp, &mut systemd, sk(true));
    assert!(!lamp.asked().unwrap().one_path, "asked again");
    let up = Runs::new(&lamp);
    let said = install_built(&lamp, &up, 40).unwrap();
    assert!(said.install == "installed" && !said.exec_allowlist);
    assert_eq!(
        approvals(&up),
        [
            approvals_line("remove", "main", SKILL_START),
            approvals_line("remove", "main", OLD_RUN_START)
        ]
    );
    round_shown(&lamp, &mut systemd, sk(true));
    assert_eq!(lamp.asked(), None, "nothing left to do");
}

/// OpenClaw off on the lamp: the launcher and the socket folder go with
/// the entry points.
#[test]
fn openclaw_off_takes_the_launcher_out() {
    let lamp = Lamp::new();
    fs::write(lamp.at(SKILL_START), TASKS_BYTES).unwrap();
    fs::write(lamp.at(WRAPPER), "old").unwrap();
    fs::create_dir_all(lamp.at(START_SOCKET_DIR)).unwrap();
    ask(&lamp.records(), true, Shown::default()).unwrap();
    assert_eq!(install(&lamp, &Runs::new(&lamp), 9), None);
    assert!(fs::symlink_metadata(lamp.at(SKILL_START)).is_err());
    assert!(fs::symlink_metadata(lamp.at(START_SOCKET_DIR)).is_err());
}

/// The exact edits, on and off.
#[test]
fn the_allow_list_edits_name_the_launcher_exactly() {
    assert_eq!(
        exec_allowlist_args(one_path())[0],
        [
            "approvals",
            "allowlist",
            "add",
            "--gateway",
            "--agent",
            "main",
            SKILL_START
        ]
    );
    for shown in [one_path(), sk(true)] {
        for args in exec_allowlist_args(shown) {
            assert_eq!(args[3], "--gateway");
            assert!(args[2] == "remove" || args[6] == SKILL_START);
        }
    }
    assert!(
        exec_allowlist_args(sk(true))
            .iter()
            .all(|args| args[2] == "remove")
    );
}

/// #6685: with the one run path on, the gateway's unit makes the start
/// socket folder at each start and keeps it past a stop; off, the unit is
/// as before, byte for byte.
#[test]
fn the_gateway_unit_keeps_the_start_socket_folder_with_the_one_path() {
    assert_eq!(unit_text_for(sk(true)), UNIT_TEXT);
    assert_eq!(unit_text_for(Shown::default()), UNIT_TEXT);
    let on = unit_text_for(one_path());
    assert_eq!(
        on.replacen(START_DIR_LINES, "", 1).replace(
            CONTROL_LINES,
            "After=network-online.target pai-cloud.service\n"
        ),
        UNIT_TEXT
    );
    for line in [
        "RuntimeDirectory=pai-skill-start",
        "RuntimeDirectoryMode=0755",
        "RuntimeDirectoryPreserve=yes",
    ] {
        assert_eq!(on.lines().filter(|l| *l == line).count(), 1, "{line}");
    }
    assert_eq!(format!("/run/{}", "pai-skill-start"), START_SOCKET_DIR);
    let service = on.find("[Service]").unwrap();
    assert!(on.find("RuntimeDirectory=").unwrap() > service);
    assert!(on.find("RuntimeDirectory=").unwrap() < on.find("ExecStart=").unwrap());
}

/// #6685: with the one run path on, the gateway's namespace shows the
/// start socket folder read-only, skipped when it is not there; off,
/// never touched.
#[test]
fn the_gateways_namespace_shows_the_start_socket_folder_read_only() {
    for (one_path, folder_there) in [(false, true), (true, true), (true, false)] {
        let lines = run_ns_stubbed(one_path, |at| {
            if folder_there {
                fs::create_dir_all(at(START_SOCKET_DIR)).unwrap();
            }
        });
        let (stage, start) = lines.1;
        let lines = lines.0;
        let wanted = [
            format!("mkdir -m 0700 {stage}/q"),
            format!("mount --bind {start} {stage}/q"),
            format!("mount --move {stage}/q {start}"),
            format!("mount -o remount,bind,ro,nosuid,nodev,relatime {start}"),
            format!("rmdir {stage}/q"),
        ];
        if one_path && folder_there {
            let places: Vec<usize> = wanted
                .iter()
                .map(|line| {
                    lines
                        .iter()
                        .position(|l| l == line)
                        .unwrap_or_else(|| panic!("no `{line}` in {lines:#?}"))
                })
                .collect();
            assert!(places.is_sorted(), "{lines:#?}");
        } else {
            assert!(
                !lines.iter().any(|line| line.contains("pai-skill-start")),
                "{lines:#?}"
            );
        }
    }
    let on = ns_text(one_path());
    for line in [
        "\nQ=/run/pai-skill-start\n",
        "if [ -d \"$Q\" ]; then mkdir -m 0700 \"$S/q\" && mount --bind \"$Q\" \"$S/q\" || fail \"no $Q\"; else Q=; fi\n",
        "if [ -n \"$Q\" ]; then mkdir -p \"$Q\" && mount --move \"$S/q\" \"$Q\" && ro \"$Q\" || fail \"$Q not shown\"; fi\n",
    ] {
        assert_eq!(on.matches(line).count(), 1, "{line}");
    }
    for shown in [sk(false), sk(true)] {
        assert!(!ns_text(shown).contains("pai-skill-start"));
    }
}

/// [`ns_text`] for `one_path` (tasks on, skills off) run under `sh` with
/// every mount stubbed on a stand-in root `made` fills, no `PAI_NS_NET`
/// (as the gateway's unit runs it): the stubs' log, and the staging folder
/// and [`START_SOCKET_DIR`] as the script names them.
fn run_ns_stubbed(
    one_path: bool,
    made: impl Fn(&dyn Fn(&str) -> String),
) -> (Vec<String>, (String, String)) {
    let folder = tempfile::tempdir().unwrap();
    let base = folder.path().to_string_lossy().into_owned();
    let at = |path: &str| format!("{base}/root{path}");
    let stubs = folder.path().join("stubs");
    fs::create_dir_all(&stubs).unwrap();
    let log = folder.path().join("log");
    let resolv = at("/run/systemd/resolve/stub-resolv.conf");
    for dir in [
        PLACE,
        WORK,
        SKILLS,
        "/etc/pai",
        "/dev/shm",
        "/run/systemd/resolve",
    ] {
        fs::create_dir_all(at(dir)).unwrap();
    }
    made(&at);
    fs::write(&resolv, "nameserver 127.0.0.53\n").unwrap();
    let uid_map = folder.path().join("uid_map");
    fs::write(&uid_map, "         0        996          1\n").unwrap();
    let stub = "#!/bin/sh\necho \"${0##*/} $*\" >> \"$LOG\"\n\
                case ${0##*/} in findmnt) echo rw,nosuid,nodev,relatime;; readlink) echo \"$RESOLV\";; \
                unshare) echo ran;; esac\n";
    for name in [
        "mount", "findmnt", "mkdir", "rmdir", "rm", "touch", "readlink", "unshare", "ip", "ln",
    ] {
        let path = stubs.join(name);
        fs::write(&path, stub).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut text = ns_text(Shown {
        skills: false,
        tasks: true,
        one_path,
    });
    let moved = [
        "/var/tmp",
        "/var/lib",
        "/etc/pai",
        "/etc/resolv.conf",
        "/dev/shm",
        "/tmp",
        "/run",
    ];
    for (n, path) in moved.iter().enumerate() {
        text = text.replace(path, &format!("\u{1}{n}\u{1}"));
    }
    for (n, path) in moved.iter().enumerate() {
        text = text.replace(&format!("\u{1}{n}\u{1}"), &at(path));
    }
    let text = text
        .replace("/proc/self/uid_map", &uid_map.to_string_lossy())
        .replace("/usr/bin/unshare", &stubs.join("unshare").to_string_lossy());
    let script = folder.path().join("openclaw-ns");
    fs::write(&script, text).unwrap();
    let out = std::process::Command::new("/bin/sh")
        .arg(&script)
        .arg("gateway")
        .current_dir(at(WORK))
        .env("PATH", format!("{}:/usr/bin:/bin", stubs.display()))
        .env("LOG", &log)
        .env("RESOLV", &resolv)
        .env("PAI_NS_UID", "996")
        .env("PAI_NS_GID", "994")
        .env_remove("PAI_NS_NET")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let lines = fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    (lines, (at("/tmp/.lampos-ns"), at(START_SOCKET_DIR)))
}

/// The namespace lamp-update writes for OpenClaw with the one run path
/// holds, byte for byte, the line pai-tasks reads as it showing
/// pai-control's socket (`pai_tasks::skill_task::AGENT_NS_TASKS_LINE`,
/// the contract between the two): without it, pai-tasks refuses every
/// skill's run on OpenClaw as "doesn't show pai-control's socket"
/// (c0a4's #7133 dry run, 15 Nov, when `Q=` went inside that line).
#[test]
fn the_openclaw_namespace_keeps_the_line_lamp_tasks_reads() {
    const AGENT_NS_TASKS_LINE: &str = " L=/run/pai-control/control.sock B=/run/pai-tasks/model.sock P=/var/lib/pai/skills-dev S=/tmp/.lampos-ns\n";
    for skills in [false, true] {
        let ns = ns_text(shown(skills, true));
        assert_eq!(ns.matches(AGENT_NS_TASKS_LINE).count(), 1, "{ns}");
        assert!(ns.contains("\nQ=/run/pai-skill-start\n"), "{ns}");
    }
}

/// #7135 (V2's HOLD, walk4 on a lamp): a one-shot whose gateway unit is an
/// earlier build's (a binary ahead of its units) waits for the round that
/// writes it: OpenClaw's wrapper, namespace script and gateway stay as
/// they are, nothing is stopped, and the record is no failure. Once the
/// round has written the unit, the same ask installs as before.
#[test]
fn an_earlier_builds_gateway_unit_waits_and_never_takes_openclaw_out() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let mut systemd = Fake::default();
    round(&lamp, &mut systemd, true, 10).unwrap();
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 20).unwrap().install, "installed");
    // An earlier build's unit and wrapper, as a staged binary finds them.
    fs::write(
        lamp.unit(),
        "[Unit]\nDescription=an earlier build's gateway\n",
    )
    .unwrap();
    fs::write(
        lamp.at(WRAPPER),
        "#!/bin/sh\n# an earlier build's wrapper\n",
    )
    .unwrap();
    let ns_before = fs::read(lamp.at(NS)).unwrap();
    lamp.ask();
    let runs = Runs::new(&lamp);
    let said = install(&lamp, &runs, 30).unwrap();
    assert_ne!(said.install, "failed", "{:#?}", runs.lines());
    assert_eq!(
        fs::read_to_string(lamp.at(WRAPPER)).unwrap(),
        "#!/bin/sh\n# an earlier build's wrapper\n",
        "left as it is"
    );
    assert_eq!(fs::read(lamp.at(NS)).unwrap(), ns_before, "left as it is");
    assert!(
        !runs
            .lines()
            .iter()
            .any(|line| line.contains("systemctl stop")),
        "{:#?}",
        runs.lines()
    );
    // #9210 (Fifth's P3): over an `installing` or no record, the wait is
    // `failed`/`interrupted`, never `absent`, which over a command half
    // placed would be told installed (`engines::runs`).
    let kept = lamp.said().unwrap();
    for before in [Some(OpenclawInstall::new("installing", None, 31)), None] {
        match before {
            Some(before) => {
                write(&lamp.records(), before);
            }
            None => fs::remove_file(lamp.records().join(RECORD)).unwrap(),
        }
        if lamp.asked().is_none() {
            lamp.ask();
        }
        let said = install(&lamp, &Runs::new(&lamp), 32).unwrap();
        assert_eq!(
            (said.install.as_str(), said.error.as_deref()),
            ("failed", Some("interrupted"))
        );
    }
    write(&lamp.records(), kept);
    // The round writes this build's unit and asks again: installed.
    round(&lamp, &mut systemd, true, 40);
    assert_eq!(
        fs::read_to_string(lamp.unit()).unwrap(),
        unit_text_for(sk(true))
    );
    let runs = Runs::new(&lamp);
    if lamp.asked().is_none() {
        lamp.ask();
    }
    assert_eq!(
        install(&lamp, &runs, 50).unwrap().install,
        "installed",
        "{:#?}",
        runs.lines()
    );
    assert_eq!(
        fs::read_to_string(lamp.at(WRAPPER)).unwrap(),
        wrapper_text_for(sk(true))
    );
}

/// #7135 (c0a4's first run denied): a gateway just started answers the
/// allow-list add "Config unavailable" until its config is read. The add
/// is tried again until it is taken, so the install records the entry and
/// a skill's first run is not denied; any other refusal is not retried
/// in that loop, only run once more after the gateway settled (#8444).
#[test]
fn the_allowlist_add_is_tried_again_while_the_gateways_config_is_not_ready() {
    let mut adds = 0;
    let mut run = |argv: &[String]| -> Result<String, String> {
        if argv.iter().any(|arg| arg == "add") {
            adds += 1;
            if adds < 3 {
                return Err(format!("{CONFIG_NOT_READY}: cannot validate --agent."));
            }
        }
        Ok(String::new())
    };
    let shown = Shown {
        one_path: true,
        ..Shown::default()
    };
    assert_eq!(
        exec_allowlist(Path::new("/nonexistent"), &mut run, shown, &mut quiet()),
        Some(true)
    );
    assert_eq!(adds, 3);

    let mut adds = 0;
    let mut run = |argv: &[String]| -> Result<String, String> {
        if argv.iter().any(|arg| arg == "add") {
            adds += 1;
            return Err("unknown agent".into());
        }
        Ok(String::new())
    };
    assert_eq!(
        exec_allowlist(Path::new("/nonexistent"), &mut run, shown, &mut quiet()),
        Some(false)
    );
    assert_eq!(
        adds, 2,
        "another refusal: one retry after the settle, #8444"
    );
}

/// #7135 (c0a4, 21:22:21, an update's one-shot): the add joined a gateway
/// just restarted whose namespace did not show Node yet, then answered
/// "Config unavailable". Both are tried again in the same one-shot, so the
/// entry lands and a skill's first run after an update is not denied.
#[test]
fn the_allowlist_add_is_tried_again_while_the_gateways_node_is_not_there_yet() {
    let mut adds = 0;
    let mut run = |argv: &[String]| -> Result<String, String> {
        if argv.iter().any(|arg| arg == "add") {
            adds += 1;
            match adds {
                1 | 2 => return Err(format!("/usr/bin/env: {NODE_NOT_READY}")),
                3 => return Err(format!("{CONFIG_NOT_READY}: cannot validate --agent.")),
                _ => {}
            }
        }
        Ok(String::new())
    };
    let shown = Shown {
        one_path: true,
        ..Shown::default()
    };
    assert_eq!(
        exec_allowlist(Path::new("/nonexistent"), &mut run, shown, &mut quiet()),
        Some(true)
    );
    assert_eq!(adds, 4);
}

/// The install run with its gateway started long ago (400 s after a boot
/// 1000 s ago) and `restarts` of its allow-list adds failing because the
/// gateway is restarted under them: the record, what the install said,
/// and its commands.
fn install_restarted_at_add(restarts: u32) -> (OpenclawInstall, Vec<String>, Vec<String>) {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    round_shown(&lamp, &mut Fake::default(), one_path());
    fs::write(lamp.at(crate::reset_hold::UPTIME), "1000.00 3000.00\n").unwrap();
    let runs = Runs::new(&lamp);
    *runs.began.borrow_mut() = vec![format!("{}\n", 400 * 1_000_000)];
    *runs.restart_at_add.borrow_mut() = restarts;
    let mut said = Vec::new();
    let mut run = runs.runner();
    let record = install_with(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 20,
        &mut |line: &str| said.push(line.to_owned()),
        &kit(),
    )
    .unwrap()
    .unwrap();
    drop(run);
    (record, said, runs.lines())
}

/// #8444 (kit-8324i on lamp-52e6, 24 Nov 03:49): pai-control restarted
/// while the one-shot ran agent main's allow-list add, `PartOf=` restarted
/// the gateway under it, the add failed and skill-start stayed unlisted
/// until a round. The one-shot waits as `settled` does until the gateway
/// is active, listens and is past its first start (150 s from the start
/// at 1000 s: 76 looks, 74 of them `ss` once it is active), then runs the
/// add once more: the entry is there. A retry that fails too is said in
/// its own line; the add is never run a third time.
#[test]
fn an_allowlist_add_failed_by_a_gateway_restart_is_run_again_once_it_settled() {
    let (record, said, lines) = install_restarted_at_add(1);
    let adds: Vec<usize> = (0..lines.len())
        .filter(|&at| lines[at].contains(" approvals allowlist add "))
        .collect();
    assert_eq!(adds.len(), 2, "{lines:#?}");
    let looks = lines[adds[0]..adds[1]]
        .iter()
        .filter(|line| line.starts_with("ss -Hltn"))
        .count();
    assert_eq!(looks, 74, "{lines:#?}");
    assert_eq!(record.install, "installed");
    assert!(record.exec_allowlist, "{said:#?}");
    assert!(!said.iter().any(|line| line.contains("#8444")), "{said:#?}");

    let (record, said, lines) = install_restarted_at_add(2);
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.contains(" approvals allowlist add "))
            .count(),
        2,
        "{lines:#?}"
    );
    assert!(!record.exec_allowlist);
    assert!(
        said.iter().any(|line| line.starts_with(&format!(
            "OpenClaw's exec allow-list still does not let agent {RUN_AGENT} run {SKILL_START} after the gateway settled and the add ran again: gateway closed (1012)"
        )) && line.ends_with("(#8444)")),
        "{said:#?}"
    );
}

/// #7135 (V2, 52e6 stuck): the package pinned already, the namespace
/// script gone (a failed install took it out), the one-shot writes it
/// again before `--version` runs in it, and installs; never `installer`
/// on every try.
#[test]
fn a_pinned_package_with_its_namespace_script_gone_installs_again() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let mut systemd = Fake::default();
    round(&lamp, &mut systemd, true, 10).unwrap();
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 20).unwrap().install, "installed");
    fs::remove_file(lamp.at(NS)).unwrap();
    fs::remove_file(lamp.at(WRAPPER)).unwrap();
    lamp.ask();
    let runs = Runs::new(&lamp);
    let said = install(&lamp, &runs, 30).unwrap();
    assert_eq!(said.install, "installed", "{:#?}", runs.lines());
    // The ask as written here: every switch off.
    assert_eq!(
        fs::read_to_string(lamp.at(NS)).unwrap(),
        ns_text(Shown::default())
    );
    assert!(
        !runs.lines().iter().any(|line| line.contains(NPM_CI_ENV)),
        "pinned: no npm ci again"
    );
}

/// Run the wait emitted into the real namespace script, with a real Unix
/// socket and a fake clock, without mounts or root. Not there after 60
/// waits (or a wait interrupted), it logs one line and goes on: never fails.
#[test]
fn gateway_control_socket_wait_is_bounded_and_never_fails() {
    use std::os::unix::net::UnixListener;
    use std::process::Command;
    let ns = ns_text(one_path());
    let start = ns.find("# Wait before the gateway captures").unwrap();
    let end = ns[start..]
        .find("# The bind below shows the socket")
        .unwrap()
        + start;
    let wait = &ns[start..end];
    for (mode, expected, waits) in [
        ("ready", None, 0),
        ("late", None, 1),
        (
            "missing",
            Some("not there after 60 s; the gateway starts without it"),
            60,
        ),
        (
            "file",
            Some("not there after 60 s; the gateway starts without it"),
            60,
        ),
        (
            "interrupted",
            Some("wait interrupted; the gateway starts without it"),
            1,
        ),
        ("install", None, 0),
    ] {
        // Short paths also fit macOS's Unix socket path limit.
        let folder = tempfile::tempdir_in("/tmp").unwrap();
        let socket = folder.path().join("control.sock");
        let ready = folder.path().join("ready.sock");
        let _listener = UnixListener::bind(if mode == "ready" { &socket } else { &ready }).unwrap();
        if mode == "file" {
            fs::write(&socket, "not a socket").unwrap();
        }
        let sleep = folder.path().join("sleep");
        fs::write(&sleep, "#!/bin/sh\necho wait >> \"$WAIT_LOG\"\ncase $MODE in late) ln -s \"$READY_SOCKET\" \"$L\";; interrupted) exit 1;; esac\n").unwrap();
        fs::set_permissions(&sleep, fs::Permissions::from_mode(0o755)).unwrap();
        let log = folder.path().join("waits");
        let output = Command::new("/bin/sh")
            .args([
                "-c",
                &format!("fail() {{ echo \"$*\" >&2; exit 1; }}\n{wait}\necho ready"),
            ])
            .env("PATH", format!("{}:/usr/bin:/bin", folder.path().display()))
            .env("L", &socket)
            .env("READY_SOCKET", &ready)
            .env("WAIT_LOG", &log)
            .env("MODE", mode)
            .env_remove("LAMP_OPENCLAW_GATEWAY")
            .arg("namespace-test")
            .args(if mode == "install" {
                vec!["--version"]
            } else {
                vec!["gateway", "run"]
            })
            .output()
            .unwrap();
        assert!(output.status.success(), "{mode}: {output:?}");
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("ready"),
            "{mode}"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        match expected {
            Some(line) => assert_eq!(
                stderr.trim_end(),
                format!("lampos ns: pai-control's socket {line}"),
                "{mode}"
            ),
            None => assert_eq!(stderr, "", "{mode}"),
        }
        assert_eq!(
            fs::read_to_string(log).unwrap_or_default().lines().count(),
            waits,
            "{mode}"
        );
    }
}

#[test]
fn gateway_waits_for_control_only_with_the_one_run_path() {
    for skills in [false, true] {
        for tasks in [false, true] {
            for one_path in [false, true] {
                let shown = Shown {
                    skills,
                    tasks,
                    one_path,
                };
                let ns = ns_text(shown);
                let unit = unit_text_for(shown);
                assert_eq!(ns.contains(WAIT_FOR_CONTROL), tasks && one_path);
                assert_eq!(
                    unit.contains("Wants=pai-control.service\n"),
                    tasks && one_path
                );
                if tasks && one_path {
                    assert!(unit.contains(
                        "After=network-online.target pai-cloud.service pai-control.service\n"
                    ));
                    assert!(
                        ns.find(WAIT_FOR_CONTROL).unwrap()
                            < ns.find("mount --bind \"$L\"").unwrap()
                    );
                    assert!(!ns.contains("disappeared before bind"));
                    assert!(!WAIT_FOR_CONTROL.contains("fail"));
                }
            }
        }
    }
}

/// #8320: the gateway's namespace binds pai-control's socket file once,
/// at its start, and each pai-control start makes a new one, so with that
/// socket shown the gateway is `PartOf=` pai-control (restarted and
/// stopped with it), in its `[Unit]` section; without it, not.
#[test]
fn the_gateway_restarts_with_lamp_control_when_it_shows_its_socket() {
    for skills in [false, true] {
        for tasks in [false, true] {
            for one_path in [false, true] {
                let unit = unit_text_for(Shown {
                    skills,
                    tasks,
                    one_path,
                });
                let part_of = unit
                    .lines()
                    .position(|line| line == "PartOf=pai-control.service");
                assert_eq!(part_of.is_some(), tasks && one_path, "{unit}");
                if let Some(at) = part_of {
                    let unit_section = unit.lines().position(|line| line == "[Unit]").unwrap();
                    let service = unit.lines().position(|line| line == "[Service]").unwrap();
                    assert!(unit_section < at && at < service, "{unit}");
                    assert_eq!(unit.matches("PartOf=").count(), 1, "{unit}");
                }
            }
        }
    }
}

/// #8320 (the Reviewer-lead's P3 2): each pai-control start restarts the
/// gateway (`PartOf=`), so pai-control gives the gateway its start count
/// back first, as root, a missing gateway no error; else a pai-control
/// crash loop leaves the gateway at `start-limit-hit` once it is up again.
#[test]
fn lamp_control_gives_the_gateway_its_start_count_back() {
    let control = include_str!("../../../../deploy/product/pai-control.service");
    let line =
        format!("ExecStartPost=-+/bin/sh -c '/usr/bin/systemctl reset-failed {UNIT} 2>/dev/null'");
    assert_eq!(
        control.lines().filter(|l| *l == line).count(),
        1,
        "{control}"
    );
    let service = control.find("[Service]").unwrap();
    let install = control.find("[Install]").unwrap();
    let at = control.find(&line).unwrap();
    assert!(service < at && at < install);
}

/// A round of [`after_round`] with the switch on and the lines it said.
fn round_said(lamp: &Lamp, systemd: &mut Fake) -> Vec<String> {
    let runs = Runs::new(lamp);
    let mut said = Vec::new();
    after_round(
        lamp.root(),
        &lamp.records(),
        sk(false),
        systemd,
        &mut runs.runner(),
        1,
        Ok(crate::hermes_schedule::Window::Reached),
        &mut |line: &str| said.push(line.to_owned()),
    );
    said
}

/// The lines naming the gateway's unit as not loaded as written.
fn not_loaded(said: &[String]) -> Vec<&String> {
    said.iter()
        .filter(|line| line.contains("not loaded as written") || line.contains("drop-in"))
        .collect()
}

/// #7879: a reload that failed after the unit was written is tried again
/// by the next round, which finds the same bytes but a reload still owed.
#[test]
fn a_failed_reload_after_the_write_is_tried_again_next_round() {
    let lamp = Lamp::new();
    let owed = "DropInPaths=\nNeedDaemonReload=yes\nCPUQuotaPerSecUSec=1s\nActiveState=inactive\n";
    let mut systemd = Fake {
        loaded: Some(owed),
        reloads_fail: 2,
        ..Fake::default()
    };
    let said = round_said(&lamp, &mut systemd);
    assert!(
        said.iter()
            .any(|line| line.contains("systemd not reloaded"))
    );
    assert_eq!(fs::read_to_string(lamp.unit()).unwrap(), UNIT_TEXT);

    let mut systemd = Fake {
        loaded: Some(owed),
        ..Fake::default()
    };
    let said = round_said(&lamp, &mut systemd);
    assert_eq!(
        systemd.asked,
        ["reload"],
        "reloaded again; not running, so not restarted"
    );
    let lines = not_loaded(&said);
    assert_eq!(lines.len(), 1, "{said:?}");
    assert!(lines[0].contains("NeedDaemonReload"), "{}", lines[0]);
}

/// #7879: a drop-in at the gateway's unit is not lamp-update's: said, left
/// as it is, and neither a reload nor a restart, which would not take it out.
#[test]
fn a_drop_in_at_the_gateway_is_said_and_left_as_it_is() {
    let lamp = Lamp::new();
    fs::write(lamp.unit(), UNIT_TEXT).unwrap();
    let folder = lamp.at("/etc/systemd/system/pai-openclaw-gateway.service.d");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("cap.conf"), "[Service]\nCPUQuota=\n").unwrap();
    let mut systemd = Fake {
        loaded: Some(
            "DropInPaths=/etc/systemd/system/pai-openclaw-gateway.service.d/cap.conf\n\
             NeedDaemonReload=no\nCPUQuotaPerSecUSec=1s\nActiveState=active\n",
        ),
        ..Fake::default()
    };
    let said = round_said(&lamp, &mut systemd);
    assert!(systemd.asked.is_empty(), "{:?}", systemd.asked);
    let lines = not_loaded(&said);
    assert_eq!(lines.len(), 1, "{said:?}");
    assert!(
        lines[0].contains("drop-in") && lines[0].contains("cap.conf"),
        "{}",
        lines[0]
    );
    assert!(folder.join("cap.conf").exists(), "never deleted");
}

/// #7879: a CPU cap read back (`1s`, an older unit's `CPUQuota=100%`) with
/// the gateway running: systemd reloaded and the gateway try-restarted, so
/// the cap is gone.
#[test]
fn a_cap_read_back_as_one_second_reloads_and_restarts_a_running_gateway() {
    let lamp = Lamp::new();
    fs::write(lamp.unit(), UNIT_TEXT).unwrap();
    let mut systemd = Fake {
        loaded: Some(
            "DropInPaths=\nNeedDaemonReload=no\nCPUQuotaPerSecUSec=1s\nActiveState=active\n",
        ),
        ..Fake::default()
    };
    let said = round_said(&lamp, &mut systemd);
    assert_eq!(systemd.asked, ["reload", "try-restart"]);
    let lines = not_loaded(&said);
    assert_eq!(lines.len(), 1, "{said:?}");
    assert!(
        lines[0].contains("CPU cap") && lines[0].contains("\"1s\""),
        "{}",
        lines[0]
    );
}

/// #7879: the unit loaded as written: checked, and nothing else done.
#[test]
fn a_gateway_unit_loaded_as_written_is_left_alone() {
    let lamp = Lamp::new();
    fs::write(lamp.unit(), UNIT_TEXT).unwrap();
    let mut systemd = Fake {
        loaded: Some(
            "DropInPaths=\nNeedDaemonReload=no\nCPUQuotaPerSecUSec=infinity\nActiveState=active\n",
        ),
        ..Fake::default()
    };
    let said = round_said(&lamp, &mut systemd);
    assert_eq!(systemd.shown, 1, "checked once");
    assert!(systemd.asked.is_empty(), "{:?}", systemd.asked);
    assert!(not_loaded(&said).is_empty(), "{said:?}");
}

/// The old gateway's startup-drain probes end before its stop. The new
/// instance's separate listening probe follows its single restart.
fn settle_looks(runs: &Runs) -> usize {
    let lines = runs.lines();
    let stop = runs.position(&format!("systemctl stop {UNIT}"));
    let restart = runs.position(&format!("systemctl start {UNIT}"));
    assert_eq!(
        lines
            .iter()
            .filter(|line| **line == format!("systemctl start {UNIT}"))
            .count(),
        1,
        "{lines:#?}"
    );
    assert!(stop < restart);
    assert!(
        lines[restart + 1..]
            .iter()
            .any(|line| line.starts_with("ss -Hltn"))
    );
    lines[..stop]
        .iter()
        .filter(|line| line.starts_with("ss -Hltn"))
        .count()
}

/// The install run on a lamp the round asked it of, 1000 s after the boot,
/// its gateway's process started at `began` (seconds since the boot, one
/// per look, the last kept; none: not said) and not listening for
/// `quiet_looks` looks.
fn install_settling(began: &[u64], quiet_looks: u32) -> usize {
    let lamp = earlier_openclaw();
    round(&lamp, &mut Fake::default(), true, 10);
    fs::write(lamp.at(crate::reset_hold::UPTIME), "1000.00 3000.00\n").unwrap();
    let runs = Runs::new(&lamp);
    *runs.not_listening.borrow_mut() = quiet_looks;
    *runs.began.borrow_mut() = began
        .iter()
        .map(|s| format!("{}\n", s * 1_000_000))
        .collect();
    let mut run = runs.runner();
    let said = install_with(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 20,
        &mut quiet(),
        &kit(),
    )
    .unwrap()
    .unwrap();
    drop(run);
    assert_eq!(said.install, "installed");
    settle_looks(&runs)
}

/// #8324 (the Reviewer-lead's HOLD on 2f22d4200b): a stop at the moment
/// :18789 first listens is the 79.9 s drain (kit-8306b on lamp-52e6), so
/// the install's restart of a gateway started 10 s ago, which listens on
/// the 4th look, waits past the listen until 150 s from its start (and 90 s
/// past that listen): 71 looks 2 s apart, all before its one restart.
#[test]
fn the_install_never_restarts_a_gateway_at_its_first_listen() {
    assert_eq!(install_settling(&[990], 3), 71);
    // Listening already, 10 s into its start (the stop right at first
    // listen): still waited out to 150 s from the start.
    assert_eq!(install_settling(&[990], 0), 71);
}

/// #8324: a gateway started long ago and listening is restarted at once;
/// one whose start systemd can't say, seen to begin listening on the 4th
/// look, is restarted 90 s past that listen; one never listening is
/// restarted anyway after 300 s.
#[test]
fn the_install_restarts_a_settled_gateway_at_once_and_waits_past_a_new_listen() {
    assert_eq!(install_settling(&[400], 0), 1);
    assert_eq!(install_settling(&[], 0), 1);
    assert_eq!(install_settling(&[], 3), 3 + 45 + 1);
    assert_eq!(install_settling(&[], u32::MAX), 151);
}

/// #8324 (the Reviewer-lead's P3 1 on 5ae65157cf): a gateway started again
/// during the wait (`Restart=always` after a crash) is waited for from its
/// new start, read again at each look: started 10 s before, then again
/// 90 s into the wait (at the 51st look), it is restarted 150 s after that
/// second start, never at the first start's 150 s.
#[test]
fn a_gateway_started_again_during_the_wait_is_waited_for_from_its_new_start() {
    let mut began = vec![990; 50];
    began.push(1090);
    assert_eq!(install_settling(&began, 0), 121);
}

/// #8320 (the first builder's and the Reviewer-lead's HOLD): the round
/// that ships `PartOf=` restarts pai-control before it writes the
/// gateway's unit, so a running gateway showing pai-control's socket is
/// try-restarted once when its unit is written anew; the next round, the
/// same bytes, restarts nothing.
#[test]
fn a_gateway_unit_written_anew_with_the_control_socket_restarts_it_once() {
    let lamp = Lamp::new();
    let shown = one_path();
    assert!(shown.tasks && shown.one_path);
    let before = unit_text_for(shown).replacen("PartOf=pai-control.service\n", "", 1);
    fs::write(lamp.unit(), before).unwrap();
    let running =
        "DropInPaths=\nNeedDaemonReload=no\nCPUQuotaPerSecUSec=infinity\nActiveState=active\n";
    let round = |systemd: &mut Fake| {
        let runs = Runs::new(&lamp);
        let mut said = Vec::new();
        after_round(
            lamp.root(),
            &lamp.records(),
            shown,
            systemd,
            &mut runs.runner(),
            1,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut |line: &str| said.push(line.to_owned()),
        );
        said
    };
    let mut systemd = Fake {
        loaded: Some(running),
        ..Fake::default()
    };
    let said = round(&mut systemd);
    assert_eq!(
        fs::read_to_string(lamp.unit()).unwrap(),
        unit_text_for(shown)
    );
    let restarts = |systemd: &Fake| {
        systemd
            .asked
            .iter()
            .filter(|a| **a == "try-restart")
            .count()
    };
    assert_eq!(restarts(&systemd), 1, "{:?}", systemd.asked);
    assert!(said.iter().any(|line| line.contains("#8320")), "{said:?}");

    let mut systemd = Fake {
        loaded: Some(running),
        ..Fake::default()
    };
    round(&mut systemd);
    assert_eq!(restarts(&systemd), 0, "{:?}", systemd.asked);

    // A unit written anew over one that had `PartOf=` already: pai-control's
    // restart in the round's switch restarted the gateway, so no second
    // stop lands in its first start (#8324, gate G).
    fs::write(
        lamp.unit(),
        format!("{}# an earlier text\n", unit_text_for(shown)),
    )
    .unwrap();
    let mut systemd = Fake {
        loaded: Some(running),
        ..Fake::default()
    };
    let said = round(&mut systemd);
    assert_eq!(
        fs::read_to_string(lamp.unit()).unwrap(),
        unit_text_for(shown)
    );
    assert_eq!(restarts(&systemd), 0, "{:?}", systemd.asked);
    assert!(!said.iter().any(|line| line.contains("#8320")), "{said:?}");
}

/// #8105: pai-tasks' answer read, and the rule: the switch off is always
/// wanted; on, OpenClaw the default is wanted, another default is not, and
/// no answer or no default leaves the gateway as it is. An older
/// pai-tasks' `openclaw_in_use` is not read: the default alone decides,
/// so no hold keeps OpenClaw's gateway up beside Hermes's.
#[test]
fn the_gateway_is_wanted_while_openclaw_is_the_lamps_agent() {
    let said = |default: Option<&str>| Said {
        default: default.map(str::to_owned),
    };
    assert_eq!(
        default_of(r#"{"ok":true,"default":"openclaw","chosen_in_app":true}"#),
        Some(said(Some("openclaw")))
    );
    assert_eq!(
        default_of(r#"{"ok":true,"default":"hermes","openclaw_in_use":true}"#),
        Some(said(Some("hermes"))),
        "an older pai-tasks' in-use field is not read"
    );
    assert_eq!(
        default_of(r#"{"ok":true,"default":null,"openclaw_in_use":true}"#),
        Some(said(None))
    );
    assert_eq!(default_of(r#"{"ok":true,"default":" "}"#), Some(said(None)));
    assert_eq!(default_of(r#"{"ok":false,"error":"busy"}"#), None);
    assert_eq!(default_of("not json"), None);

    let rule = |default| gateway_wanted(true, Some(said(default)));
    assert_eq!(
        gateway_wanted(false, Some(said(Some("hermes")))),
        Gateway::Wanted
    );
    assert_eq!(gateway_wanted(false, None), Gateway::Wanted);
    assert_eq!(rule(Some("openclaw")), Gateway::Wanted);
    assert_eq!(rule(Some("hermes")), Gateway::NotWanted);
    assert_eq!(rule(Some("claude")), Gateway::NotWanted);
    assert_eq!(rule(None), Gateway::Unknown);
    assert_eq!(gateway_wanted(true, None), Gateway::Unknown);
}

/// #8105: pai-tasks asked on its app socket as pai-cloud asks it, one
/// line each way; nothing listening is no answer.
#[test]
fn lamp_tasks_is_asked_for_the_default_on_its_app_socket() {
    use std::io::{BufRead, BufReader, Write};
    let folder = tempfile::tempdir().unwrap();
    let socket = folder.path().join("app.sock");
    assert_eq!(said_default(&socket), None, "nobody listening");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let served = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        (&stream)
            .write_all(
                b"{\"ok\":true,\"default\":\"hermes\",\"chosen_in_app\":false,\"openclaw_in_use\":false}\n",
            )
            .unwrap();
        line
    });
    assert_eq!(
        said_default(&socket),
        Some(Said {
            default: Some("hermes".to_owned()),
        })
    );
    assert_eq!(
        served.join().unwrap(),
        "{\"op\":\"app_engine_default_state\"}\n"
    );
}

/// #8105: a round with OpenClaw there that doesn't want the gateway
/// disables and stops it and never starts it; unknown leaves it as it is;
/// wanted again enables and starts it.
#[test]
fn a_round_on_a_lamp_whose_agent_is_not_openclaw_stops_the_gateway() {
    let lamp = Lamp::new();
    lamp.harness_there();
    round(&lamp, &mut Fake::default(), true, 1);
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 2).unwrap().install, "installed");
    let mut systemd = Fake::default();
    round(&lamp, &mut systemd, true, 3);
    assert!(
        fs::symlink_metadata(lamp.at(WANTS)).is_ok(),
        "enabled as before"
    );

    let at = |systemd: &mut Fake, gateway: Gateway, runs: &Runs, at: u64| {
        after_round_with(
            lamp.root(),
            &lamp.records(),
            sk(true),
            gateway,
            true,
            systemd,
            &mut runs.runner(),
            at,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut quiet(),
        )
    };
    let mut systemd = Fake {
        gateway: Some("active"),
        ..Fake::default()
    };
    let runs = Runs::new(&lamp);
    at(&mut systemd, Gateway::NotWanted, &runs, 4);
    assert!(
        fs::symlink_metadata(lamp.at(WANTS)).is_err(),
        "not started at boot"
    );
    assert!(
        systemd.asked.contains(&"stop-gateway"),
        "{:?}",
        systemd.asked
    );
    assert!(
        !systemd.asked.contains(&"start-gateway"),
        "{:?}",
        systemd.asked
    );
    assert!(
        !runs.lines().iter().any(|line| line.contains("approvals")),
        "nothing goes through a gateway that is stopped: {:?}",
        runs.lines()
    );

    // Unknown: left as it is, nothing asked of the gateway.
    let mut systemd = Fake::default();
    at(&mut systemd, Gateway::Unknown, &Runs::new(&lamp), 5);
    assert!(fs::symlink_metadata(lamp.at(WANTS)).is_err());
    assert!(
        !systemd.asked.iter().any(|asked| asked.contains("gateway")),
        "{:?}",
        systemd.asked
    );

    // Wanted again (OpenClaw chosen): enabled and started.
    let mut systemd = Fake::default();
    at(&mut systemd, Gateway::Wanted, &Runs::new(&lamp), 6);
    assert!(fs::symlink_metadata(lamp.at(WANTS)).is_ok());
    assert!(
        systemd.asked.contains(&"start-gateway"),
        "{:?}",
        systemd.asked
    );
}

/// #8105: between rounds, each [`KEEP_EVERY`]: a gateway already as wanted
/// is left with no word and no systemctl but its state; one that isn't is
/// started or stopped, and said once.
#[test]
fn between_rounds_the_gateway_follows_the_lamps_agent_and_is_quiet_when_settled() {
    let lamp = Lamp::new();
    lamp.harness_there();
    round(&lamp, &mut Fake::default(), true, 1);
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 2).unwrap().install, "installed");
    round(&lamp, &mut Fake::default(), true, 3);
    let keep = |gateway: Gateway, state: &'static str| {
        let mut systemd = Fake {
            gateway: Some(state),
            active: Some("inactive"),
            ..Fake::default()
        };
        let mut said = Vec::new();
        keep_between_rounds(
            lamp.root(),
            &mut systemd,
            gateway,
            false,
            &mut |line: &str| said.push(line.to_owned()),
        );
        (systemd.asked, said)
    };
    // OpenClaw the agent, the gateway up and enabled: nothing done.
    let (asked, said) = keep(Gateway::Wanted, "active");
    assert_eq!(asked, ["state", "gateway-state"]);
    assert!(said.is_empty(), "{said:?}");
    // Hermes chosen: disabled and stopped, said.
    let (asked, said) = keep(Gateway::NotWanted, "active");
    assert!(asked.contains(&"stop-gateway"), "{asked:?}");
    assert!(fs::symlink_metadata(lamp.at(WANTS)).is_err());
    assert!(said.iter().any(|line| line.contains("stopped")), "{said:?}");
    // Settled down: nothing more.
    let (asked, said) = keep(Gateway::NotWanted, "inactive");
    assert_eq!(asked, ["state", "gateway-state"]);
    assert!(said.is_empty(), "{said:?}");
    // pai-tasks not reached: left down.
    let (asked, _) = keep(Gateway::Unknown, "inactive");
    assert_eq!(asked, ["state", "gateway-state"]);
    assert!(fs::symlink_metadata(lamp.at(WANTS)).is_err());
    // OpenClaw chosen in the app: enabled and started, said.
    let (asked, said) = keep(Gateway::Wanted, "inactive");
    assert!(asked.contains(&"start-gateway"), "{asked:?}");
    assert!(fs::symlink_metadata(lamp.at(WANTS)).is_ok());
    assert!(said.iter().any(|line| line.contains("started")), "{said:?}");
    // Harness's one-shot at work: a wanted gateway is left to it...
    let mut systemd = Fake {
        gateway: Some("inactive"),
        active: Some("activating"),
        ..Fake::default()
    };
    fs::remove_file(lamp.at(WANTS)).unwrap();
    keep_between_rounds(
        lamp.root(),
        &mut systemd,
        Gateway::Wanted,
        false,
        &mut quiet(),
    );
    assert_eq!(systemd.asked, ["state"]);
    assert!(fs::symlink_metadata(lamp.at(WANTS)).is_err());
    // ...but one not wanted is still stopped and disabled: another engine's
    // gateway waits for it (one agent gateway at a time).
    fs::write(lamp.at(WANTS), "").unwrap();
    let mut systemd = Fake {
        gateway: Some("active"),
        active: Some("activating"),
        ..Fake::default()
    };
    keep_between_rounds(
        lamp.root(),
        &mut systemd,
        Gateway::NotWanted,
        false,
        &mut quiet(),
    );
    assert!(
        systemd.asked.contains(&"stop-gateway"),
        "{:?}",
        systemd.asked
    );
    assert!(fs::symlink_metadata(lamp.at(WANTS)).is_err());
}

/// Twelve's P2 on #8116: a gateway started between rounds because OpenClaw
/// became the lamp's agent owes agent `main`'s entry with the one run path
/// on, but no add runs at its start (lamp-ee17, 27 Nov 22:19: one in its
/// startup met the gateway's state maintenance and the gateway exited):
/// nothing is run here, the keeper adds it once past it. Settled, nothing
/// is owed.
#[test]
fn a_gateway_started_for_openclaw_owes_agent_mains_entry_and_adds_none_at_its_start() {
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    let mut systemd = Fake::default();
    round_shown(&lamp, &mut systemd, one_path());
    install(&lamp, &Runs::new(&lamp), 20).unwrap();
    let mut idle = Fake {
        gateway: Some("active"),
        active: Some("inactive"),
        ..Fake::default()
    };
    keep_between_rounds(
        lamp.root(),
        &mut idle,
        Gateway::NotWanted,
        true,
        &mut quiet(),
    );
    assert!(fs::symlink_metadata(lamp.at(WANTS)).is_err());

    let mut down = Fake {
        gateway: Some("inactive"),
        active: Some("inactive"),
        ..Fake::default()
    };
    let owed = keep_between_rounds(lamp.root(), &mut down, Gateway::Wanted, true, &mut quiet());
    assert!(down.asked.contains(&"start-gateway"), "{:?}", down.asked);
    assert_eq!(owed, Some(true));

    let mut up = Fake {
        gateway: Some("active"),
        active: Some("inactive"),
        ..Fake::default()
    };
    let owed = keep_between_rounds(lamp.root(), &mut up, Gateway::Wanted, true, &mut quiet());
    assert_eq!(owed, None, "settled: nothing owed");
}

/// #7868 (the first builder, 02:02, point 3), as #7268's `write_waiting`:
/// the one-shot's check of the `gateway` block joins the running gateway,
/// and one just (re)started may not be there to join yet (the wrapper's
/// "is not running in its own namespaces", or "'node': No such file or
/// directory"). Only that refusal is tried again, a bounded number of
/// times; then the block lands and the gateway is restarted on it. Past
/// the last try it is not written and the next round asks again.
#[test]
fn a_gateway_block_the_gateway_was_not_there_to_check_is_tried_again() {
    let no_gateway = "openclaw: its gateway (pai-openclaw-gateway.service) is not running in its own namespaces; nothing runs without it";
    for (refusals, lands) in [(2, true), (100, false)] {
        let lamp = installed_openclaw();
        let mut config = config_of(&lamp);
        config.as_object_mut().unwrap().remove("gateway");
        let before = config.to_string();
        fs::write(lamp.at(CONFIG), &before).unwrap();
        a_round_asks_the_one_shot(&lamp);
        let runs = Runs {
            main_pid: "4242",
            ..Runs::new(&lamp)
        };
        let mut inner = runs.runner();
        let mut checks = 0;
        let mut said = Vec::new();
        install_with(
            lamp.root(),
            &lamp.records(),
            &mut |argv: &[String]| {
                let answer = inner(argv);
                if argv.join(" ").contains("config validate --json") {
                    checks += 1;
                    if checks <= refusals {
                        return Err(no_gateway.to_owned());
                    }
                }
                answer
            },
            &mut || 40,
            &mut |line: &str| said.push(line.to_owned()),
            &Kit::BUILT,
        )
        .unwrap();
        drop(inner);
        let restarted = runs
            .lines()
            .iter()
            .any(|line| line.contains(&format!("try-restart -- {UNIT}")));
        if lands {
            assert_eq!(checks, 3, "{said:#?}");
            assert_eq!(config_of(&lamp)["gateway"], installs_block(&lamp));
            assert!(restarted);
        } else {
            assert!((2..=20).contains(&checks), "bounded: {checks}");
            assert_eq!(fs::read_to_string(lamp.at(CONFIG)).unwrap(), before);
            assert!(!restarted);
            assert!(
                said.iter().any(|line| line.contains("not written again")),
                "{said:#?}"
            );
        }
    }
}

/// The words pai-tasks' and the one-shot's retry look for
/// (`pai_checked_replace::NO_GATEWAY`) are the words the installed
/// wrapper says when it finds no gateway to join, so a reworded wrapper
/// can't turn every retry into a final refusal (#7872's P3).
#[test]
fn the_wrappers_no_gateway_words_are_the_ones_the_retry_looks_for() {
    for text in [
        wrapper_text(),
        wrapper_text_for(Shown {
            one_path: true,
            ..Shown::default()
        }),
    ] {
        let line = text
            .lines()
            .find(|line| line.contains("pai-openclaw-gateway.service) is not running"))
            .expect("the wrapper's no-gateway line");
        assert!(line.contains(pai_checked_replace::NO_GATEWAY), "{line}");
    }
}

/// The commands of `runs` that start or restart OpenClaw's gateway.
fn gateway_starts(runs: &Runs) -> Vec<String> {
    runs.lines()
        .into_iter()
        .filter(|line| {
            line.starts_with("systemctl ")
                && line.ends_with(UNIT)
                && [" start ", " restart ", " try-restart "]
                    .iter()
                    .any(|verb| line.contains(verb))
        })
        .collect()
}

fn said_is(default: &str) -> Option<Said> {
    Some(Said {
        default: Some(default.to_owned()),
    })
}

/// One agent gateway at a time: the install a round asks with the gateway
/// following the default (`by_default`, handed in the ask) never starts or
/// restarts OpenClaw's gateway while pai-tasks says another engine is the
/// lamp's agent (Harness's one-shot used to restart it whatever the
/// default); it still does while OpenClaw is, and always with the switch
/// off, as before.
#[test]
fn an_install_starts_the_gateway_only_while_openclaw_is_wanted() {
    for (by_default, default, starts) in [
        (true, Some("hermes"), false),
        (true, Some("openclaw"), true),
        (true, None, false),
        (false, Some("hermes"), true),
    ] {
        let lamp = Lamp::new();
        lamp.harness_there();
        let runs = Runs::new(&lamp);
        runs.running.set(false); // First install: there was no gateway.
        let mut systemd = Fake::default();
        after_round_with(
            lamp.root(),
            &lamp.records(),
            sk(true),
            gateway_wanted(by_default, default.and_then(said_is)),
            by_default,
            &mut systemd,
            &mut runs.runner(),
            1,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut quiet(),
        );
        assert_eq!(lamp.asked().map(|ask| ask.by_default), Some(by_default));
        let said = install_said(
            lamp.root(),
            &lamp.records(),
            &mut runs.runner(),
            &mut || 2,
            &mut quiet(),
            &kit(),
            &mut || default.and_then(said_is),
        )
        .unwrap()
        .unwrap();
        assert_eq!(said.install, "installed", "{by_default}/{default:?}");
        assert!(present(lamp.root(), sk(true)));
        assert!(runs.lines().iter().any(|line| line.contains(NPM_CI_ENV)));
        assert_eq!(
            !gateway_starts(&runs).is_empty(),
            starts,
            "{by_default}/{default:?}: {:#?}",
            runs.lines()
        );
    }
}

/// The first install after a switch from Hermes (c0a4, #9007): OpenClaw's
/// gateway was never loaded, so systemd answers its `reset-failed` with
/// "Unit … not loaded.". That is nothing to reset: the install goes on and
/// starts the gateway, with no rollback. Also with pai-tasks not answering
/// yet (unknown). Any other `reset-failed` refusal still fails it.
#[test]
fn a_not_loaded_gateway_has_nothing_to_reset_on_a_first_install() {
    for default in [Some("openclaw"), None] {
        let lamp = Lamp::new();
        lamp.harness_there();
        let runs = Runs::new(&lamp);
        runs.running.set(false); // First install: there was no gateway.
        let mut systemd = Fake::default();
        after_round_with(
            lamp.root(),
            &lamp.records(),
            sk(true),
            gateway_wanted(true, default.and_then(said_is)),
            true,
            &mut systemd,
            &mut runs.runner(),
            1,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut quiet(),
        );
        let mut inner = runs.runner();
        let mut asked_reset = false;
        let mut run = |argv: &[String]| {
            if gateway_job(argv, "reset-failed") {
                asked_reset = true;
                // What output_of says for systemd's refusal (its stderr).
                return Err(format!(
                    "systemctl reset-failed {UNIT}: Failed to reset failed state of unit {UNIT}: Unit {UNIT} not loaded."
                ));
            }
            inner(argv)
        };
        let said = install_said(
            lamp.root(),
            &lamp.records(),
            &mut run,
            &mut || 2,
            &mut quiet(),
            &kit(),
            &mut || default.and_then(said_is),
        )
        .unwrap()
        .unwrap();
        assert!(asked_reset, "{default:?}");
        assert_eq!(said.error, None, "{default:?}: {:#?}", runs.lines());
        assert_eq!(said.install, "installed", "{default:?}");
        assert!(present(lamp.root(), sk(true)));
        if default.is_some() {
            assert_eq!(gateway_starts(&runs), [format!("systemctl start {UNIT}")]);
        }
    }
}

/// One agent gateway at a time (#8693's P2-1): a one-shot asked while a
/// round held OpenClaw's start behind Hermes's gateway (not down yet: a
/// stop that failed or lags) never restarts OpenClaw's beside it, though
/// pai-tasks says OpenClaw; it says why, once.
#[test]
fn an_install_restarts_no_gateway_while_hermes_runs() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let runs = Runs {
        hermes: "active",
        ..Runs::new(&lamp)
    };
    runs.running.set(false);
    let mut systemd = Fake::default();
    after_round_with(
        lamp.root(),
        &lamp.records(),
        sk(true),
        Gateway::Unknown,
        true,
        &mut systemd,
        &mut runs.runner(),
        1,
        Ok(crate::hermes_schedule::Window::Reached),
        &mut quiet(),
    );
    assert!(lamp.asked().is_some_and(|ask| ask.by_default));
    let mut said = Vec::new();
    let done = install_said(
        lamp.root(),
        &lamp.records(),
        &mut runs.runner(),
        &mut || 2,
        &mut |line: &str| said.push(line.to_owned()),
        &kit(),
        &mut || said_is("openclaw"),
    )
    .unwrap()
    .unwrap();
    assert_eq!(done.install, "installed", "{said:#?}");
    assert_eq!(gateway_starts(&runs), Vec::<String>::new(), "{said:#?}");
    let why: Vec<_> = said
        .iter()
        .filter(|line| line.contains(hermes_gateway::UNIT) && line.contains("not restarted"))
        .collect();
    assert_eq!(why.len(), 1, "{said:#?}");
}

/// One agent gateway at a time (#8693's P2-2): the default read as
/// OpenClaw before `settled`'s wait and switched to Hermes during it, the
/// one-shot reads it again and never restarts OpenClaw's gateway.
#[test]
fn an_install_restarts_no_gateway_switched_away_during_its_wait() {
    let lamp = earlier_openclaw();
    let mut systemd = Fake::default();
    after_round_with(
        lamp.root(),
        &lamp.records(),
        sk(true),
        Gateway::Wanted,
        true,
        &mut systemd,
        &mut Runs::new(&lamp).runner(),
        1,
        Ok(crate::hermes_schedule::Window::Reached),
        &mut quiet(),
    );
    let runs = Runs::new(&lamp);
    // The switch lands once `settled` has looked at the gateway's listen.
    let switched = |runs: &Runs| runs.lines().iter().any(|line| line.starts_with("ss "));
    let mut said = Vec::new();
    let done = install_said(
        lamp.root(),
        &lamp.records(),
        &mut runs.runner(),
        &mut || 2,
        &mut |line: &str| said.push(line.to_owned()),
        &kit(),
        &mut || {
            said_is(if switched(&runs) {
                "hermes"
            } else {
                "openclaw"
            })
        },
    )
    .unwrap()
    .unwrap();
    assert!(switched(&runs), "settled looked: {:#?}", runs.lines());
    assert_eq!(done.install, "installed", "{said:#?}");
    assert_eq!(gateway_starts(&runs), Vec::<String>::new(), "{said:#?}");
    assert!(
        said.iter().any(|line| line.contains("lamp's agent")
            && (line.contains("not started") || line.contains("not restarted"))),
        "{said:#?}"
    );
}

/// One agent gateway at a time (#8693's two-gateway window): the
/// one-shot's last check and its restart are made under
/// `hermes_gateway::START_LOCK`. With lamp-update starting Hermes's
/// gateway this instant (the lock held), or Hermes's start begun but not
/// yet seen by systemd (Hermes enabled, still `inactive`), it never
/// restarts OpenClaw's gateway; with neither, it does.
#[test]
fn an_install_restarts_no_gateway_while_hermes_is_being_started() {
    for case in ["lock held", "hermes enabled", "neither"] {
        let lamp = Lamp::new();
        lamp.harness_there();
        let runs = Runs::new(&lamp);
        runs.running.set(false);
        let mut systemd = Fake::default();
        after_round_with(
            lamp.root(),
            &lamp.records(),
            sk(true),
            Gateway::Wanted,
            true,
            &mut systemd,
            &mut runs.runner(),
            1,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut quiet(),
        );
        let held = (case == "lock held")
            .then(|| hermes_gateway::start_lock(&lamp.records()).expect("the start lock free"));
        if case == "hermes enabled" {
            let wants = lamp.at(hermes_gateway::WANTS);
            fs::create_dir_all(wants.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(
                format!("/etc/systemd/system/{}", hermes_gateway::UNIT),
                wants,
            )
            .unwrap();
        }
        let mut said = Vec::new();
        let done = install_said(
            lamp.root(),
            &lamp.records(),
            &mut runs.runner(),
            &mut || 2,
            &mut |line: &str| said.push(line.to_owned()),
            &kit(),
            &mut || said_is("openclaw"),
        )
        .unwrap()
        .unwrap();
        drop(held);
        assert_eq!(done.install, "installed", "{case}: {said:#?}");
        let restarts = gateway_starts(&runs);
        let why: Vec<_> = said
            .iter()
            .filter(|line| line.contains(hermes_gateway::UNIT) && line.contains("not restarted"))
            .collect();
        if case == "neither" {
            assert!(!restarts.is_empty(), "{case}: {said:#?}");
            assert!(why.is_empty(), "{case}: {said:#?}");
        } else {
            assert_eq!(restarts, Vec::<String>::new(), "{case}: {said:#?}");
            assert_eq!(why.len(), 1, "{case}: {said:#?}");
        }
    }
}

/// One agent gateway at a time, an OpenClaw there: a round that doesn't
/// want the gateway asks no one-shot for the gateway block (written and
/// checked through the running gateway, then restarted on it); one that
/// does, does. And a one-shot asked while OpenClaw was wanted, run after
/// the default moved to another engine, writes the block but never
/// restarts the gateway.
#[test]
fn the_gateway_block_restarts_no_gateway_that_is_not_wanted() {
    let block_gone = |lamp: &Lamp| {
        let mut config = config_of(lamp);
        config.as_object_mut().unwrap().remove("gateway");
        fs::write(lamp.at(CONFIG), config.to_string()).unwrap();
    };
    let lamp = installed_openclaw();
    block_gone(&lamp);
    let round = |gateway: Gateway| {
        let mut systemd = Fake {
            gateway: Some("inactive"),
            ..Fake::default()
        };
        after_round_with(
            lamp.root(),
            &lamp.records(),
            sk(true),
            gateway,
            true,
            &mut systemd,
            &mut Runs::new(&lamp).runner(),
            30,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut quiet(),
        );
        systemd.asked
    };
    let asked = round(Gateway::NotWanted);
    assert!(
        lamp.asked().is_none(),
        "no one-shot for a gateway not wanted"
    );
    assert!(!asked.contains(&"start"), "{asked:?}");
    round(Gateway::Wanted);
    assert!(lamp.asked().is_some_and(|ask| ask.by_default));

    // The default moved to Hermes before the one-shot ran.
    let runs = Runs {
        main_pid: "4242",
        ..Runs::new(&lamp)
    };
    let mut said = Vec::new();
    install_said(
        lamp.root(),
        &lamp.records(),
        &mut runs.runner(),
        &mut || 40,
        &mut |line: &str| said.push(line.to_owned()),
        &Kit::BUILT,
        &mut || said_is("hermes"),
    )
    .unwrap();
    assert!(
        said.iter()
            .any(|line| line.contains("gateway block") && line.contains("not restarted")),
        "{said:#?}"
    );
    assert_eq!(gateway_starts(&runs), Vec::<String>::new());
}

/// lamp-ee17, 28 Nov: the install restarted pai-tasks and then the
/// gateway at once, before pai-tasks' merge put the SearXNG plugin in
/// `plugins.load.paths`; OpenClaw loads plugins only at its start, so it
/// ran with no `web_search`. With the search token and the plugin there,
/// the restart now waits for the merge (bounded), said in a line before
/// it; without the token nothing is waited for.
#[test]
fn the_installs_gateway_restart_waits_for_lamp_tasks_search_merge() {
    let restart_after_wait = |token: &str| {
        let lamp = Lamp::new();
        lamp.harness_there();
        let mut systemd = Fake::default();
        round(&lamp, &mut systemd, true, 10).unwrap();
        fs::create_dir_all(lamp.at(SEARCH_TOKEN).parent().unwrap()).unwrap();
        fs::write(lamp.at(SEARCH_TOKEN), token).unwrap();
        let runs = Runs::new(&lamp);
        let lines = RefCell::new(Vec::<String>::new());
        let said = install_with(
            lamp.root(),
            &lamp.records(),
            &mut runs.runner(),
            &mut || 20,
            &mut |line: &str| lines.borrow_mut().push(line.to_owned()),
            &kit(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(said.install, "installed", "{:#?}", runs.lines());
        runs.position(&format!("systemctl start {UNIT}"));
        lines.into_inner()
    };
    let lines = restart_after_wait("srch");
    let waits = lines
        .iter()
        .position(|line| line.contains("the restart waits for pai-tasks' web search merge"))
        .unwrap_or_else(|| panic!("{lines:#?}"));
    let gave_up = lines
        .iter()
        .position(|line| {
            line.contains(&format!(
                "merge not in after {} s: restarted anyway",
                SEARCH_MERGE_AT_MOST.as_secs()
            ))
        })
        .unwrap_or_else(|| panic!("{lines:#?}"));
    assert!(waits < gave_up, "{lines:#?}");
    let lines = restart_after_wait("");
    assert!(
        !lines.iter().any(|line| line.contains("web search merge")),
        "no token, no wait: {lines:#?}"
    );
}

/// The merge landing during the wait ends it at the next look; one
/// already in place waits for nothing.
#[test]
fn the_search_merge_wait_ends_once_the_load_path_is_in() {
    let lamp = Lamp::new();
    fs::create_dir_all(lamp.at(SEARXNG_DIR)).unwrap();
    fs::create_dir_all(lamp.at(SEARCH_TOKEN).parent().unwrap()).unwrap();
    fs::write(lamp.at(SEARCH_TOKEN), "srch").unwrap();
    fs::create_dir_all(lamp.at(CONFIG).parent().unwrap()).unwrap();
    fs::write(lamp.at(CONFIG), r#"{"plugins": {"allow": ["openai"]}}"#).unwrap();
    let merged = serde_json::json!({"plugins": {"load": {"paths": [SEARXNG_DIR]}}}).to_string();
    let mut pauses = 0;
    let mut lines = Vec::new();
    search_merged(
        lamp.root(),
        &mut |line: &str| lines.push(line.to_owned()),
        &mut || {
            pauses += 1;
            if pauses == 3 {
                fs::write(lamp.at(CONFIG), &merged).unwrap();
            }
        },
    );
    assert_eq!(pauses, 3);
    assert!(
        lines
            .last()
            .unwrap()
            .ends_with("merge in after 6 s: restarted with it"),
        "{lines:#?}"
    );
    let mut lines = Vec::new();
    search_merged(
        lamp.root(),
        &mut |line: &str| lines.push(line.to_owned()),
        &mut || panic!("no wait"),
    );
    assert!(lines.is_empty());
}

/// The installed versions are read through each folder's handle from root's
/// `/var/lib`: a link at the file or at a folder on the way, or a pipe where
/// the file is, gives no version, at once, and nothing it points to is read.
#[test]
fn the_version_files_are_read_only_as_themselves() {
    let lamp = Lamp::new();
    let outside = lamp.at("/etc/kept.json");
    fs::create_dir_all(outside.parent().unwrap()).unwrap();
    fs::write(&outside, "{\"version\": \"9.9.9\"}").unwrap();
    let package = lamp.at(PACKAGE_JSON);
    fs::create_dir_all(package.parent().unwrap()).unwrap();
    // As written: read.
    fs::write(&package, "{\"version\": \"1.2.3\"}").unwrap();
    assert_eq!(package_version(lamp.root()).as_deref(), Some("1.2.3"));
    // A link at the file: not read through.
    fs::remove_file(&package).unwrap();
    symlink(&outside, &package).unwrap();
    assert_eq!(package_version(lamp.root()), None);
    // A pipe at the file: no version, and no wait for a writer.
    fs::remove_file(&package).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&package)
            .status()
            .unwrap()
            .success()
    );
    let began = std::time::Instant::now();
    assert_eq!(package_version(lamp.root()), None);
    assert!(began.elapsed() < Duration::from_secs(1));
    // A folder on the way put in another's place: not gone through.
    let away = lamp.at("/etc/away");
    fs::create_dir_all(away.join("openclaw")).unwrap();
    fs::write(
        away.join("openclaw/package.json"),
        "{\"version\": \"9.9.9\"}",
    )
    .unwrap();
    let modules = package.parent().unwrap().parent().unwrap().to_path_buf();
    fs::remove_dir_all(&modules).unwrap();
    symlink(&away, &modules).unwrap();
    assert_eq!(package_version(lamp.root()), None);
    // Node's header the same way.
    let header = lamp.at(NODE_VERSION_H);
    fs::create_dir_all(header.parent().unwrap()).unwrap();
    fs::write(
        &header,
        "#define NODE_MAJOR_VERSION 24\n#define NODE_MINOR_VERSION 16\n#define NODE_PATCH_VERSION 0\n",
    )
    .unwrap();
    assert_eq!(node_version(lamp.root()).as_deref(), Some("24.16.0"));
    fs::remove_file(&header).unwrap();
    symlink(&outside, &header).unwrap();
    assert_eq!(node_version(lamp.root()), None);
}

/// #11316: lamp-update's round before pai-tasks says the lamp's agent
/// (both restarted together) starts no maintenance one-shot for an
/// OpenClaw already there; the record stays as it is, and a round that
/// knows the agent asks it.
#[test]
fn maintenance_waits_until_pai_tasks_says_the_agent() {
    // Finn's shape: OpenClaw installed with the one run path, its
    // allow-list entry owed again (maintenance, not setup).
    let lamp = Lamp::new();
    lamp.harness_there();
    tasks_there(&lamp, TASKS_BYTES);
    round_shown(&lamp, &mut Fake::default(), one_path());
    assert_eq!(
        install(&lamp, &Runs::new(&lamp), 2).unwrap().install,
        "installed"
    );
    round_shown(&lamp, &mut Fake::default(), one_path());
    let said = record(&lamp.records()).unwrap();
    let before = write(
        &lamp.records(),
        OpenclawInstall {
            exec_allowlist: false,
            ..said
        },
    );
    let runs = Runs::new(&lamp);
    let gateway_round = |gateway: Gateway, said: &mut Vec<String>| {
        let mut systemd = Fake::default();
        let done = after_round_with(
            lamp.root(),
            &lamp.records(),
            one_path(),
            gateway,
            true,
            &mut systemd,
            &mut runs.runner(),
            10,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut |line: &str| said.push(line.to_owned()),
        );
        (done, systemd.asked)
    };
    let mut said = Vec::new();
    let (done, asked) = gateway_round(Gateway::Unknown, &mut said);
    assert_eq!(done, None, "{said:#?}");
    assert!(!asked.contains(&"start"), "{asked:?}");
    assert_eq!(record(&lamp.records()), Some(before));
    assert!(
        said.iter()
            .any(|line| line.contains("waits until pai-tasks")),
        "{said:#?}"
    );
    // A lamp with no app choice (no engine-default.json, Alex's shape):
    // pai-tasks still says its order's first engine, `chosen_in_app`
    // false, so the wait ends once pai-tasks answers.
    let said = |reply: &str| gateway_wanted(true, default_of(reply));
    assert_eq!(
        said(r#"{"ok":true,"default":"openclaw","chosen_in_app":false,"gateway":"ready"}"#),
        Gateway::Wanted
    );
    assert_eq!(
        said(r#"{"ok":true,"default":"hermes","chosen_in_app":false,"gateway":"ready"}"#),
        Gateway::NotWanted
    );
    let (done, asked) = gateway_round(Gateway::Wanted, &mut Vec::new());
    assert!(asked.contains(&"start"), "{asked:?}");
    assert_eq!(done.unwrap().install, "installing");
}

mod case9;
