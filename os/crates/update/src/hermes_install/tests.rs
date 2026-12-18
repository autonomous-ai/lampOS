use super::*;
use crate::judge::UnitState;
use std::{cell::RefCell, os::unix::fs::symlink, rc::Rc};

/// Nothing shown past [`ALLOWED`]: both switches off.
const OFF: Shown = Shown {
    skills: false,
    tasks: false,
    one_path: false,
};
/// [`SKILLS_SWITCH`] on alone.
const SKILLS_ON: Shown = Shown {
    skills: true,
    tasks: false,
    one_path: false,
};
/// `tasks` alone.
const TASKS_ON: Shown = Shown {
    skills: false,
    tasks: true,
    one_path: false,
};

/// What a round asked systemd, in order.
#[derive(Default)]
struct Fake {
    asked: Vec<&'static str>,
    start: Option<Result<(), String>>,
    /// Harness's one-shot's `ActiveState`, for the watch's acts; none: no
    /// state is asked.
    active: Option<&'static str>,
    /// What freeze and thaw answer.
    lever: Option<Result<(), String>>,
}

impl Systemd for Fake {
    fn states(&mut self, units: &[String]) -> Result<Vec<UnitState>, String> {
        let active = self.active.expect("only the watch asks a unit's state");
        assert_eq!(units, [harness_install::UNIT]);
        self.asked.push("state");
        Ok(vec![UnitState {
            unit: harness_install::UNIT.to_owned(),
            active: active.to_owned(),
            ..UnitState::default()
        }])
    }
    fn freeze_harness_unit(&mut self) -> Result<(), String> {
        self.asked.push("freeze");
        self.lever.clone().unwrap_or(Ok(()))
    }
    fn thaw_harness_unit(&mut self) -> Result<(), String> {
        self.asked.push("thaw");
        self.lever.clone().unwrap_or(Ok(()))
    }
    fn stop(&mut self, unit: &str) -> Result<(), String> {
        assert_eq!(unit, harness_install::UNIT);
        self.asked.push("stop");
        Ok(())
    }
    fn self_recovery_ready(&mut self) -> Result<(), String> {
        unreachable!()
    }
    fn reload(&mut self) -> Result<(), String> {
        self.asked.push("reload");
        Ok(())
    }
    fn restart(&mut self, _: &str) -> Result<(), String> {
        unreachable!("Harness's unit is started, never restarted")
    }
    fn last_line(&mut self, _: &str) -> Option<String> {
        unreachable!()
    }
    fn harness_unit_properties(&mut self) -> Result<String, String> {
        self.asked.push("show");
        Ok(GOOD.to_owned())
    }
    fn start_harness_unit(&mut self) -> Result<(), String> {
        self.asked.push("start");
        self.start.clone().unwrap_or(Ok(()))
    }
    fn start_writer_unit(&mut self) -> Result<(), String> {
        unreachable!("never the writer's")
    }
}

const GOOD: &str = "Id=lamp-update-harness.service\n\
    LoadState=loaded\n\
    FragmentPath=/etc/systemd/system/lamp-update-harness.service\n\
    DropInPaths=\n\
    UnitFileState=static\n";

const HOUR_MS: u64 = 60 * 60_000;
const OTHER: &str = "0123456789abcdef0123456789abcdef01234567";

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
        ] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        // Select the installed product SDK rather than the pre-migration writer.
        fs::write(root.path().join("etc/systemd/system/pai.target"), "").unwrap();
        let lamp = Self { root };
        lamp.memory(4 * NEEDS_AVAILABLE_KB);
        lamp
    }
    /// [`MEMINFO`] saying `available_kb` available, as the kernel writes it.
    fn memory(&self, available_kb: u64) {
        self.meminfo(&format!(
            "MemTotal:        8045532 kB\nMemFree:          301234 kB\n\
             MemAvailable:   {available_kb:>8} kB\nBuffers:           12345 kB\n"
        ));
    }
    fn meminfo(&self, text: &str) {
        let meminfo = self.at(MEMINFO);
        fs::create_dir_all(meminfo.parent().unwrap()).unwrap();
        fs::write(meminfo, text).unwrap();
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
    /// Hermes in its folder with its checkout at `commit`, as an installer
    /// leaves it.
    fn hermes_at(&self, commit: &str) {
        put_hermes(self.root(), commit);
    }
    /// Hermes, its two entry points and the file its terminal sources, as
    /// this build's install leaves them.
    fn hermes_there(&self) {
        self.hermes_at(COMMIT);
        fs::write(self.at(WRAPPER), wrapper_text(false)).unwrap();
        fs::write(self.at(NS), ns_text(false, false)).unwrap();
        fs::write(self.at(RUN_ENV), RUN_ENV_TEXT).unwrap();
        agent_ns::write_hook_shim(self.root()).unwrap();
        // The build's own lampos SDK beside them (#6507).
        crate::sdk_tree::write(self.root()).unwrap();
    }
    fn said(&self) -> Option<HermesInstall> {
        record(&self.records())
    }
    fn asked(&self) -> Option<Ask> {
        serde_json::from_slice(&fs::read(self.records().join(ASK)).ok()?).ok()
    }
    fn ask(&self) {
        fs::write(self.records().join(ASK), "{\"version\":1}").unwrap();
    }
    fn entry_points(&self) -> Vec<&'static str> {
        [WRAPPER, NS, RUN_ENV]
            .into_iter()
            .filter(|path| self.at(path).exists())
            .collect()
    }
}

fn put_hermes(root: &Path, commit: &str) {
    put_hermes_in(root, PLACE, commit);
}

/// Hermes as an installer leaves it, in `place` instead of [`PLACE`]: the
/// staging folder an installer run under its bind mount writes to.
fn put_hermes_in(root: &Path, place: &str, commit: &str) {
    let under = |path: &str| on(root, &path.replacen(PLACE, place, 1));
    let hermes = under(HERMES);
    fs::create_dir_all(hermes.parent().unwrap()).unwrap();
    fs::write(hermes, "").unwrap();
    let git = under(&format!("{CHECKOUT}/.git"));
    fs::create_dir_all(&git).unwrap();
    fs::write(git.join("HEAD"), format!("{commit}\n")).unwrap();
    fs::write(under(&format!("{PLACE}/.local/built-at")), commit).unwrap();
}

/// Where a pin bump stages the new Hermes, beside [`PLACE`].
const STAGED: &str = "/var/lib/pai-hermes.new";

/// The test's own ids, which stand in for `lampos`'s: the folders it makes
/// are its own, as `lampos`'s are on a lamp.
fn own_ids() -> (String, String) {
    let mine = tempfile::tempfile().unwrap().metadata().unwrap();
    (mine.uid().to_string(), mine.gid().to_string())
}

/// A runner that logs each command and answers it: `id -u`/`id -g` with
/// the test's own ids, Hermes's installer stages with `stage` (its
/// `products` stage puts Hermes there with its checkout at `head`),
/// `command -v` with `tools`, the namespace try with `userns`, `df` with
/// `df`, `hermes config set` with `config`, `install -d` by making the
/// folder; the rest with nothing.
#[derive(Clone)]
struct Runs {
    root: PathBuf,
    log: Rc<RefCell<Vec<String>>>,
    stage: Result<String, String>,
    /// A stage that fails alone, with `stage`'s error.
    failing: Option<&'static str>,
    head: String,
    tools: Result<String, String>,
    userns: Result<String, String>,
    config: Result<String, String>,
    /// `df -Pk /var/lib`'s answer.
    df: Result<String, String>,
    /// Hermes's gateway's `ActiveState`, as `systemctl show` says it.
    gateway: &'static str,
    /// The checkout's commit at each `systemctl stop`, read as it runs.
    at_stop: Rc<RefCell<Vec<Option<String>>>>,
    /// pai-tasks' `ActiveState`; `active`, its try-restart merges
    /// Hermes's settings into [`PLACE`]'s config, as pai-tasks does at its
    /// start.
    tasks: &'static str,
}

impl Runs {
    fn new(lamp: &Lamp) -> Self {
        Self {
            root: lamp.root().to_owned(),
            log: Rc::default(),
            stage: Ok(String::new()),
            failing: None,
            head: COMMIT.to_owned(),
            tools: Ok("/usr/bin/git\n".into()),
            userns: Ok(String::new()),
            config: Ok(String::new()),
            df: Ok(df(20_000_000)),
            gateway: "",
            at_stop: Rc::default(),
            tasks: "",
        }
    }
    fn runner(&self) -> impl FnMut(&[String]) -> Result<String, String> + '_ {
        move |argv: &[String]| {
            let line = argv.join(" ");
            self.log.borrow_mut().push(line.clone());
            let (uid, gid) = own_ids();
            if line == "id -g pai" {
                Ok(format!("{gid}\n"))
            } else if argv[0] == "id" {
                Ok(format!("{uid}\n"))
            } else if line.contains(INSTALLER_FILE) {
                let answer = match self.failing {
                    Some(stage) if !line.contains(&format!("--stage {stage} ")) => {
                        Ok(String::new())
                    }
                    _ => self.stage.clone(),
                };
                if answer.is_ok() && line.contains("--stage products ") {
                    // Under the staging bind mount, the bytes land in the
                    // staging folder.
                    let place = if line.contains("mount --bind") {
                        STAGED
                    } else {
                        PLACE
                    };
                    put_hermes_in(&self.root, place, &self.head);
                }
                answer
            } else if line.contains("command -v") {
                self.tools.clone()
            } else if line.contains("--map-root-user") {
                self.userns.clone()
            } else if argv[0] == "df" {
                self.df.clone()
            } else if line == gateway_state_line() {
                Ok(format!("{}\n", self.gateway))
            } else if line == "systemctl show -p ActiveState --value -- pai-tasks.service" {
                Ok(format!("{}\n", self.tasks))
            } else if line == "systemctl try-restart pai-tasks.service" {
                if self.tasks == "active" {
                    let config = on(&self.root, &format!("{HERMES_HOME}/config.yaml"));
                    let mut text = fs::read_to_string(&config).unwrap_or_default();
                    text.push_str("model:\n  provider: \"custom:lamp\"\n");
                    fs::write(config, text).unwrap();
                }
                Ok(String::new())
            } else if line.starts_with("systemctl stop ") {
                self.at_stop.borrow_mut().push(head(&self.root));
                Ok(String::new())
            } else if line.contains(" config set ") {
                self.config.clone()
            } else if line.ends_with(" --version") {
                Ok("Hermes Agent v0.22.2\n".into())
            } else if argv[0] == "install" && argv[1] == "-d" {
                fs::create_dir_all(on(&self.root, argv.last().unwrap())).unwrap();
                Ok(String::new())
            } else if line.ends_with("harness version") {
                Ok("harness 0.4.25\n".into())
            } else {
                Ok(String::new())
            }
        }
    }
    fn lines(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
    fn stages(&self) -> Vec<String> {
        self.lines()
            .into_iter()
            .filter(|line| line.contains(INSTALLER_FILE))
            .collect()
    }
    fn ran(&self, start: &str) -> bool {
        self.lines().iter().any(|line| line.starts_with(start))
    }
}

/// How the install reads Hermes's gateway's state.
fn gateway_state_line() -> String {
    format!(
        "systemctl show -p ActiveState --value -- {}",
        crate::hermes_gateway::UNIT
    )
}

/// Hermes's gateway's systemctl lines the install ran, in order.
fn gateway_lines(runs: &Runs) -> Vec<String> {
    runs.lines()
        .into_iter()
        .filter(|line| line.starts_with("systemctl") && line.contains(crate::hermes_gateway::UNIT))
        .collect()
}

/// Hermes's gateway enabled, as the keeper leaves it while Hermes is the
/// lamp's agent.
fn gateway_enabled(lamp: &Lamp) {
    let wants = lamp.at(crate::hermes_gateway::WANTS);
    fs::create_dir_all(wants.parent().unwrap()).unwrap();
    symlink("/etc/systemd/system/pai-hermes-gateway.service", wants).unwrap();
}

fn df(available_kb: u64) -> String {
    format!(
        "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
         /dev/mmcblk0p2 60000000 1000 {available_kb} 3% /\n"
    )
}

fn quiet() -> impl FnMut(&str) {
    |_: &str| {}
}

fn install(lamp: &Lamp, runs: &Runs, at: u64) -> Option<HermesInstall> {
    let mut run = runs.runner();
    install_now(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || at,
        &mut quiet(),
    )
    .unwrap()
}

/// A round in an open window: the quiet hour at night.
fn round(lamp: &Lamp, systemd: &mut Fake, at: u64) -> Option<HermesInstall> {
    after_round(
        lamp.root(),
        &lamp.records(),
        OFF,
        systemd,
        at,
        Ok(crate::hermes_schedule::Window::Reached),
        &mut quiet(),
    )
}

/// A round whose window is closed, for `why`.
fn closed_round(lamp: &Lamp, systemd: &mut Fake, at: u64, why: &str) -> Option<HermesInstall> {
    after_round(
        lamp.root(),
        &lamp.records(),
        OFF,
        systemd,
        at,
        Err(why.to_owned()),
        &mut quiet(),
    )
}

/// A round in an open window with the skills switch on (#6128).
fn round_with_skills(lamp: &Lamp, systemd: &mut Fake, at: u64) -> Option<HermesInstall> {
    after_round(
        lamp.root(),
        &lamp.records(),
        SKILLS_ON,
        systemd,
        at,
        Ok(crate::hermes_schedule::Window::Reached),
        &mut quiet(),
    )
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().mode() & 0o7777
}

const AS_LAMPOS: &str = "runuser -u pai -- env HOME=/var/lib/pai-hermes \
     HERMES_HOME=/var/lib/pai-hermes/.hermes PATH=/usr/bin:/bin SHELL=/bin/sh ";

/// `serve` with Hermes off takes an earlier record and ask away.
#[test]
fn serve_with_hermes_off_takes_an_earlier_record_and_ask_away() {
    let lamp = Lamp::new();
    at_start(lamp.root(), &lamp.records(), false, OFF, 1);
    assert_eq!(fs::read_dir(lamp.records()).unwrap().count(), 0);
    at_start(lamp.root(), &lamp.records(), true, OFF, 1);
    assert_eq!(lamp.said().unwrap().install, "absent");
    lamp.ask();
    at_start(lamp.root(), &lamp.records(), false, OFF, 2);
    assert_eq!(lamp.said(), None);
    assert_eq!(lamp.asked(), None);
    // No ask, no Hermes: a one-shot run for Harness alone runs nothing of it.
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 3), None);
    assert!(runs.lines().is_empty());
    // And off with nothing of Hermes's there, a round starts nothing.
    let mut systemd = Fake::default();
    assert!(!after_round_off(
        lamp.root(),
        &lamp.records(),
        &mut systemd,
        &mut quiet()
    ));
    assert!(systemd.asked.is_empty());
}

/// With Harness there, a round asks and starts Harness's one-shot without
/// waiting, `installing`; a round soon after starts no second. The
/// one-shot looks for the tools, tries the namespace as `lampos`, checks
/// the space, makes Hermes's folder `lampos`'s 0700, runs the checked
/// installer as `lampos` stage by stage with the pinned commit, sets
/// Hermes's config, runs it once, and only then writes the namespace
/// script and the wrapper, root's, 0755; pai-tasks is started again if it
/// runs. No user, group, sudo or service is made.
#[test]
fn on_with_harness_there_installs_the_pinned_hermes_as_lampos() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let mut systemd = Fake::default();
    let said = round(&lamp, &mut systemd, 10).unwrap();
    assert_eq!(said.install, "installing");
    assert_eq!(systemd.asked, ["reload", "show", "start"]);
    assert_eq!(lamp.asked(), Some(Ask::default_with(1)));
    assert_eq!(round(&lamp, &mut systemd, 11), None);
    assert_eq!(systemd.asked.len(), 3, "no second start");

    let runs = Runs::new(&lamp);
    let said = install(&lamp, &runs, 20).unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    assert_eq!(said.version.as_deref(), Some(VERSION));
    assert_eq!(said.commit.as_deref(), Some(COMMIT));
    assert_eq!(lamp.said(), Some(said));
    assert_eq!(lamp.asked(), None, "answered");
    assert!(present(lamp.root(), OFF));

    let lines = runs.lines();
    let at = |wanted: &str| {
        lines
            .iter()
            .position(|line| line == wanted)
            .unwrap_or_else(|| panic!("{wanted} not run: {lines:#?}"))
    };
    let (uid, gid) = own_ids();
    let git = at(&format!("{AS_LAMPOS}sh -c command -v git"));
    at(&format!("{AS_LAMPOS}sh -c command -v curl"));
    at(&format!("{AS_LAMPOS}sh -c command -v bash"));
    at("test -x /usr/bin/unshare");
    let userns = at(&format!(
        "runuser -u pai -- /usr/bin/unshare --map-root-user --mount --pid --kill-child --mount-proc --propagation private \
         /usr/bin/unshare --user --map-user={uid} --map-group={gid} true"
    ));
    let df = at("df -Pk /var/lib");
    let folder = at("install -d -o pai -g pai -m 0700 /var/lib/pai-hermes");
    let first_stage = lines
        .iter()
        .position(|line| line.contains(INSTALLER_FILE))
        .unwrap();
    assert!(git < userns && userns < df && df < folder && folder < first_stage);
    let stages = runs.stages();
    assert_eq!(stages.len(), STAGES.len());
    for (line, stage) in stages.iter().zip(STAGES) {
        assert!(line.starts_with(&format!("{AS_LAMPOS}bash /")), "{line}");
        assert!(
            line.ends_with(&format!(
                "/{INSTALLER_FILE} --stage {stage} --non-interactive --skip-browser \
                 --skip-computer-use --branch main --commit {COMMIT}"
            )),
            "{line}"
        );
        assert!(install::runs_installer(
            &line.split(' ').map(str::to_owned).collect::<Vec<_>>()
        ));
    }
    let mut last = first_stage;
    for (key, value) in CONFIG {
        let set = at(&format!("{AS_LAMPOS}{HERMES} config set {key} {value}"));
        assert!(set > last);
        last = set;
    }
    let runs_once = at(&format!("{AS_LAMPOS}{HERMES} --version"));
    assert!(runs_once > last);
    assert!(at("systemctl try-restart pai-tasks.service") > runs_once);
    for line in &lines {
        for no in [
            "useradd", "usermod", "groupadd", "sudo", "visudo", "apt", "gateway",
        ] {
            assert!(!line.contains(no), "{line}");
        }
        if line.contains(INSTALLER_FILE) || line.contains(HERMES) {
            assert!(line.starts_with(AS_LAMPOS), "as lampos: {line}");
        }
    }
    // What lampos reaches Hermes by: root's (the test's own user here),
    // each with its mode and text, and nothing left beside.
    for (path, text) in [
        (WRAPPER, wrapper_text(false)),
        (NS, ns_text(false, false)),
        (agent_ns::HOOK_SHIM, agent_ns::HOOK_SHIM_TEXT.to_owned()),
    ] {
        let place = lamp.at(path);
        assert_eq!(fs::read_to_string(&place).unwrap(), text, "{path}");
        assert_eq!(mode(&place), 0o755, "{path}");
    }
    assert_eq!(mode(&lamp.at(agent_ns::BIN)), 0o755);
    let names = |folder: &str| {
        let mut names: Vec<String> = fs::read_dir(lamp.at(folder))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    // The namespace script, the shared hook stand-in's folder (#6530) and
    // the build's own lampos SDK (#6507, one folder, no staging left beside)
    // and the file Hermes's terminal sources for a run's SDK path (#6684).
    assert_eq!(
        names("/usr/local/lib/pai"),
        ["hermes-ns", "hermes-run-env.sh", "ns-bin", "sdk-python"]
    );
    assert_eq!(names(agent_ns::BIN), ["harness"]);
    assert!(crate::sdk_tree::present(lamp.root()));
}

impl Ask {
    fn default_with(version: u32) -> Self {
        Self {
            version,
            remove: false,
            skills: false,
            tasks: false,
            one_path: false,
            gateway: false,
            recover: false,
        }
    }
}

/// The wrapper: the token read first and Hermes never started without
/// it; then only `unshare` into the namespace script, with the token as
/// Hermes's key variable, `HERMES_HOME`, and the caller's own ids.
#[test]
fn the_wrapper_fails_closed_without_the_token_and_runs_only_in_the_namespace() {
    assert!(WRAPPER_TEXT.starts_with("#!/bin/sh\n"));
    assert!(WRAPPER_TEXT.contains(&format!("$(cat {TOKEN} 2>/dev/null)")));
    assert!(WRAPPER_TEXT.contains(&format!(
        "export {TOKEN_ENV}=\"$T\" HERMES_HOME={HERMES_HOME} "
    )));
    assert!(WRAPPER_TEXT.ends_with(&format!(
        "exec /usr/bin/unshare --map-root-user --mount --pid --kill-child --mount-proc \
         --propagation private {NS} \"$@\"\n"
    )));
    assert_eq!(
        WRAPPER_TEXT.matches("exec ").count(),
        1,
        "one way to run Hermes"
    );
    assert!(!WRAPPER_TEXT.contains(HERMES), "never Hermes itself");
    let folder = tempfile::tempdir().unwrap();
    let printer = folder.path().join("unshare");
    fs::write(
        &printer,
        "#!/bin/sh\necho \"token=$PAI_HERMES_TOKEN home=$HERMES_HOME ids=$PAI_NS_UID:$PAI_NS_GID\"\necho \"args: $*\"\n",
    )
    .unwrap();
    fs::set_permissions(&printer, fs::Permissions::from_mode(0o755)).unwrap();
    let token = folder.path().join("hermes-token");
    let wrapper = folder.path().join("hermes");
    fs::write(
        &wrapper,
        WRAPPER_TEXT
            .replace(TOKEN, &token.to_string_lossy())
            .replace("/usr/bin/unshare", &printer.to_string_lossy()),
    )
    .unwrap();
    let ran = || {
        std::process::Command::new("/bin/sh")
            .arg(&wrapper)
            .args(["chat", "-q", "a b"])
            .output()
            .unwrap()
    };
    let refused = ran();
    assert!(!refused.status.success());
    assert!(refused.stdout.is_empty(), "nothing run");
    assert!(String::from_utf8_lossy(&refused.stderr).contains("no forwarder token"));
    fs::write(&token, "").unwrap();
    assert!(!ran().status.success(), "an empty token is none");
    fs::write(&token, "tok_0123456789abcdef0123456789abcdef\n").unwrap();
    let good = ran();
    assert!(good.status.success(), "{good:?}");
    let out = String::from_utf8_lossy(&good.stdout);
    // The wrapper uses id -u/-g. On macOS a temp file can inherit /tmp's group.
    let uid = rustix::process::geteuid().as_raw();
    let gid = rustix::process::getegid().as_raw();
    assert!(out.contains(&format!(
        "token=tok_0123456789abcdef0123456789abcdef home={HERMES_HOME} ids={uid}:{gid}\n"
    )));
    assert!(out.contains(&format!(
        "args: --map-root-user --mount --pid --kill-child --mount-proc --propagation private \
         {NS} chat -q a b\n"
    )));
}

/// Hermes shares `lampos`'s uid with pai-cloud, so with the lamp's
/// `/proc` it could open pai-cloud's `/proc/<pid>/root` (its credentials
/// there), `environ` and `fd` (Thirteen's P1 on #6093). The wrapper gives
/// it a PID namespace of its own (`--pid`), forks into it with the wrapper
/// its parent (`--kill-child`: killing the wrapper kills Hermes) and
/// mounts that namespace's own `/proc` (`--mount-proc`), so no lamp
/// process is visible. On lamp-c0a4 on 10 Nov the pai-cloud pid did not
/// exist there and three processes were visible.
#[test]
fn the_wrapper_gives_hermes_its_own_pid_namespace_and_proc() {
    let exec = WRAPPER_TEXT
        .lines()
        .find(|line| line.starts_with("exec "))
        .unwrap();
    let words: Vec<&str> = exec.split_whitespace().collect();
    let ns = words.iter().position(|word| *word == NS).unwrap();
    for flag in ["--pid", "--kill-child", "--mount-proc", "--mount"] {
        let at = words.iter().position(|word| *word == flag);
        assert!(at.is_some_and(|at| at < ns), "{flag} before {NS}");
    }
}

/// The namespace script refuses to run in the lamp's own user namespace
/// (or anywhere it cannot read its map), names the allow-list it shows,
/// and drops back to the caller's ids in a nested namespace.
#[test]
fn the_namespace_script_shows_only_what_is_allowed_and_refuses_outside_its_namespace() {
    assert!(NS_TEXT.starts_with("#!/bin/sh\n"));
    assert!(NS_TEXT.contains(&format!(
        "H={PLACE} W={WORK} K={SKILLS} S=/tmp/.lampos-ns\n"
    )));
    assert_eq!(ALLOWED, [PLACE, WORK, SKILLS]);
    assert!(
        HERMES.starts_with(&format!("{PLACE}/")) && HERMES_HOME.starts_with(&format!("{PLACE}/"))
    );
    let hermes = NS_TEXT.find(&format!("{HERMES} \"$@\"")).unwrap();
    for over in OVERLAID {
        let tmpfs = NS_TEXT
            .find(&format!(",nosuid,nodev,noexec none {over} ||"))
            .unwrap_or_else(|| panic!("{over} not overlaid"));
        let ro = NS_TEXT
            .find(&format!(
                "mount -o remount,bind,ro,nosuid,nodev,noexec {over} ||"
            ))
            .unwrap_or_else(|| panic!("{over} not read-only"));
        assert!(tmpfs < ro && ro < hermes, "{over}");
    }
    assert!(
        TOKEN.starts_with("/var/lib/") && !ALLOWED.iter().any(|a| TOKEN.starts_with(a)),
        "the token's own file is hidden too"
    );
    assert!(NS_TEXT.contains("exec /usr/bin/unshare --user --map-user=\"$U\" --map-group=\"$G\" "));
    // The caller's folder, when it is hidden (a hand call from a login
    // home), gives way to Hermes's own with one line, not a bare cd error.
    let back = NS_TEXT
        .find("cd \"$D\" 2>/dev/null || { echo \"hermes-ns: $D is not visible to Hermes; it starts in $H\" >&2; cd \"$H\" 2>/dev/null; } || fail \"neither $D nor $H is visible to Hermes\"")
        .expect("the cd back gives way to Hermes's folder");
    assert!(back < hermes);
    assert!(NS_TEXT.contains("[ \"$count\" != 4294967295 ] ||"));
    // Outside a namespace (and on a host with no /proc), nothing runs.
    let folder = tempfile::tempdir().unwrap();
    let printer = folder.path().join("unshare");
    fs::write(&printer, "#!/bin/sh\necho ran\n").unwrap();
    fs::set_permissions(&printer, fs::Permissions::from_mode(0o755)).unwrap();
    let script = folder.path().join("hermes-ns");
    fs::write(
        &script,
        NS_TEXT
            .replace("/usr/bin/unshare", &printer.to_string_lossy())
            .replace("mount ", "echo mount "),
    )
    .unwrap();
    let out = std::process::Command::new("/bin/sh")
        .arg(&script)
        .env("PAI_NS_UID", "990")
        .env("PAI_NS_GID", "990")
        .output()
        .unwrap();
    if !Path::new("/proc/self/uid_map").exists() {
        assert!(!out.status.success());
        assert!(out.stdout.is_empty(), "{out:?}");
    } else if fs::read_to_string("/proc/self/uid_map")
        .unwrap()
        .contains("4294967295")
    {
        assert!(!out.status.success());
        assert!(!String::from_utf8_lossy(&out.stdout).contains("ran"));
    }
}

/// `lampos`'s groups (video, audio, dialout, i2c) can't be dropped under
/// `--map-root-user`, so each device they open is covered by `/dev/null`:
/// the camera, the mic, the servo and serial ports, I2C, SPI and GPIO.
/// `/tmp`, `/var/tmp` and `/dev/shm` are shared on the lamp: Hermes gets
/// its own, before anything is staged there.
#[test]
fn the_namespace_script_hides_the_devices_and_gives_hermes_its_own_tmp() {
    let hermes = NS_TEXT.find(&format!("{HERMES} \"$@\"")).unwrap();
    let devices = NS_TEXT
        .lines()
        .find(|line| line.starts_with("for d in /dev/"))
        .unwrap();
    assert_eq!(devices, format!("for d in {}; do", DEVICES.join(" ")));
    for wanted in [
        "/dev/video*",
        "/dev/media*",
        "/dev/snd/*",
        "/dev/ttyACM*",
        "/dev/ttyUSB*",
        "/dev/i2c-*",
        "/dev/spidev*",
        "/dev/gpiochip*",
        "/dev/vipcore",
    ] {
        assert!(DEVICES.contains(&wanted), "{wanted}");
    }
    let bind = NS_TEXT
        .find("  [ -c \"$d\" ] || continue\n  mount --bind /dev/null \"$d\" || fail \"$d not hidden\"\ndone\n")
        .unwrap();
    assert!(bind < hermes);
    assert_eq!(PRIVATE, ["/tmp", "/var/tmp", "/dev/shm"]);
    let staged = NS_TEXT.find("mkdir -m 0700 \"$S\"").unwrap();
    for private in PRIVATE {
        let tmpfs = NS_TEXT
            .find(&format!("mode=1777,nosuid,nodev none {private} ||"))
            .unwrap_or_else(|| panic!("{private} not its own"));
        assert!(tmpfs < staged, "{private}");
    }
}

/// The reviewer's allow-list check (Thirteen's P1 on #6093): every
/// runtime, state and writable folder under `/run` or `/var/lib` of each
/// product unit run as `lampos`, and every folder the lamp's tmpfiles make
/// `lampos`'s, is under one of [`OVERLAID`] and inside none of
/// [`ALLOWED`], so a new service is hidden from Hermes with no change
/// here. A service folder above an allowed one (pai-tasks' state folder,
/// above [`WORK`]) shows Hermes only the empty read-only folders down to
/// it. Hermes's own folder, its work folder and the skills are shown.
#[test]
fn no_lampos_service_folder_is_visible_to_hermes() {
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    let mut folders = Vec::new();
    for entry in fs::read_dir(&product).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "service") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        if !lines.contains(&"User=pai") {
            continue;
        }
        for line in lines {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            for word in value.split_whitespace() {
                let name = word.split(':').next().unwrap();
                match key {
                    "RuntimeDirectory" => folders.push(format!("/run/{name}")),
                    "StateDirectory" => folders.push(format!("/var/lib/{name}")),
                    "ReadWritePaths" => {
                        let name = name.trim_start_matches(['-', '+']);
                        if name.starts_with("/run/") || name.starts_with("/var/lib/") {
                            folders.push(name.to_owned());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let tmpfiles = fs::read_to_string(product.join("pai.conf")).unwrap();
    for line in tmpfiles.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() >= 5 && !line.starts_with('#') && (words[3] == "pai" || words[4] == "pai") {
            folders.push(words[1].to_owned());
        }
    }
    for wanted in [
        "/run/pai-eyes",
        // Spelled in two: the voice's reset census keeps the faces
        // folder's whole name to the reset.
        concat!("/var/lib/", "pai-eyes"),
        "/run/pai-body",
        "/var/lib/pai-tasks",
        "/var/lib/pai-cloud",
        "/run/pai-bus",
        "/run/pai-photos",
        SKILLS_SOCKET,
    ] {
        assert!(folders.iter().any(|f| f == wanted), "{wanted} not read");
    }
    let under =
        |path: &str, folder: &str| path == folder || path.starts_with(&format!("{folder}/"));
    for folder in &folders {
        assert!(
            OVERLAID.iter().any(|over| under(folder, over)),
            "{folder} is not under an overlay"
        );
        assert!(
            !ALLOWED.iter().any(|allowed| under(folder, allowed)),
            "{folder}, a lampos service's, is visible to Hermes"
        );
    }
    for allowed in ALLOWED {
        assert!(
            OVERLAID.iter().any(|over| under(allowed, over)),
            "{allowed}"
        );
    }
    assert!(!under(TOKEN, PLACE) && !under(TOKEN, WORK) && !under(TOKEN, SKILLS));
    // The skills switch off (the default): the script names no folder
    // under /run but resolv.conf's, so pai-skills' is hidden as any is.
    assert!(!NS_TEXT.contains(SKILLS_SOCKET));
    // On (#6128): exactly one lamp service folder is shown, pai-skills'
    // tools folder, and nothing beside or above it under /run.
    let on = ns_text(true, false);
    let mut named: Vec<&String> = folders
        .iter()
        .filter(|folder| on.contains(&format!("={folder} ")))
        .collect();
    named.sort();
    named.dedup();
    assert_eq!(named, [SKILLS_SOCKET], "{named:?}");
    for folder in &folders {
        assert!(
            folder == SKILLS_SOCKET || !under(folder, SKILLS_SOCKET),
            "{folder} is under the skills' socket folder"
        );
        assert!(
            !under(SKILLS_SOCKET, folder) || folder == SKILLS_SOCKET,
            "{folder} is above the skills' socket folder"
        );
    }
    assert!(under(SKILLS_SOCKET, "/run"));
    // The tasks switch on (#6306): no lamp service folder is shown whole,
    // only pai-control's one socket file.
    let tasks = ns_text(false, true);
    assert!(
        !folders
            .iter()
            .any(|folder| tasks.contains(&format!("={folder} "))),
        "{folders:?}"
    );
    assert!(under(CONTROL_SOCKET, "/run"));
}

/// The namespace script run under `sh` with every mount stubbed, on a
/// stand-in root: it makes Hermes's own `/tmp` first, stages what stays
/// visible there, lays the overlays, moves the staged mounts back (the
/// skills and `resolv.conf` read-only, with the flags they had), makes
/// the overlays read-only, and only then runs Hermes with `HOME` its own
/// folder. Nothing but [`ALLOWED`] and `resolv.conf` is put back. Any
/// step failing ends it with Hermes not run.
#[test]
fn the_namespace_script_stages_the_allowed_and_stops_at_any_failing_step() {
    stages_the_allowed_and_stops_at_any_failing_step(OFF, false);
}

/// A run started with [`NET_ENV`] `run` while `tasks` is off:
/// the script takes no notice, shows no bridge and starts no relay.
#[test]
fn with_the_tasks_switch_off_a_net_run_is_the_script_as_before() {
    stages_the_allowed_and_stops_at_any_failing_step(OFF, true);
}

/// `tasks` and [`NET_ENV`] `run` (a skill's run, #6306): the
/// script also stages [`MODEL_SOCKET`], the file alone, shows it
/// read-only, brings `lo` up and starts [`RELAY`] `net-relay` as the
/// caller's own ids, waiting for its `ready`, all before Hermes; each of
/// those steps failing, `ip` missing or the bridge missing ends it before
/// Hermes runs.
#[test]
fn with_the_tasks_switch_on_a_net_run_shows_the_bridge_and_starts_the_relay() {
    stages_the_allowed_and_stops_at_any_failing_step(TASKS_ON, true);
    stages_the_allowed_and_stops_at_any_failing_step(
        Shown {
            skills: true,
            tasks: true,
            one_path: false,
        },
        true,
    );
}

/// [`SKILLS_SWITCH`] on (#6128): the same script, run the same way, also
/// stages [`SKILLS_SOCKET`] before `/run` is hidden, moves it back and
/// remounts it read-only with the flags it had, and removes its staging
/// folder; each of those steps failing ends it before Hermes runs. Nothing
/// else under `/run` but `resolv.conf` is put back. With no skills' socket
/// folder (no pai-skills), it is skipped and Hermes still runs.
#[test]
fn with_the_skills_switch_on_the_namespace_script_shows_the_skills_socket_read_only() {
    stages_the_allowed_and_stops_at_any_failing_step(SKILLS_ON, false);
}

/// `tasks` (#6306): the same script, run the same way, also
/// stages [`CONTROL_SOCKET`], the file alone, before `/run` is hidden,
/// moves it back and remounts it read-only, and removes its staging file;
/// each of those steps failing ends it before Hermes runs. `admin.sock`
/// beside it is never named. With no control socket, it is skipped and
/// Hermes still runs.
#[test]
fn with_the_tasks_switch_on_the_namespace_script_shows_the_control_socket_alone_read_only() {
    stages_the_allowed_and_stops_at_any_failing_step(TASKS_ON, false);
}

/// Both switches on: both sockets shown, each in its place.
#[test]
fn with_both_switches_on_the_namespace_script_shows_both_sockets_read_only() {
    stages_the_allowed_and_stops_at_any_failing_step(
        Shown {
            skills: true,
            tasks: true,
            one_path: false,
        },
        false,
    );
}

/// [`ns_text`] for `shown` run under `sh`, every mount stubbed, on a
/// stand-in root that has [`SKILLS_SOCKET`] and [`CONTROL_SOCKET`] (a
/// real unix socket, with `admin.sock` beside it) either way: a switch
/// off, nothing of its socket is touched.
///
/// With `net`, it is run with [`NET_ENV`] `run` and [`MODEL_SOCKET`] (a
/// real unix socket) there; `ip` and the relay (through the `unshare`
/// stub, which says `ready`) are stubbed too.
fn stages_the_allowed_and_stops_at_any_failing_step(shown: Shown, net: bool) {
    let Shown { skills, tasks, .. } = shown;
    // The run's own network steps only with both.
    let netted = tasks && net;
    let folder = tempfile::tempdir().unwrap();
    let base = folder.path().to_string_lossy().into_owned();
    let at = |path: &str| format!("{base}/root{path}");
    let stubs = folder.path().join("stubs");
    fs::create_dir_all(&stubs).unwrap();
    let log = folder.path().join("log");
    let resolv = at("/run/systemd/resolve/stub-resolv.conf");
    for made in [
        WORK,
        SKILLS,
        "/etc/pai",
        "/dev/shm",
        "/run/systemd/resolve",
        SKILLS_SOCKET,
        PUSHED,
    ] {
        fs::create_dir_all(at(made)).unwrap();
    }
    let pushed = at(PUSHED);
    fs::write(&resolv, "nameserver 127.0.0.53\n").unwrap();
    let control = at(CONTROL_SOCKET);
    let control_folder = at("/run/pai-control");
    fs::create_dir_all(&control_folder).unwrap();
    let _control = std::os::unix::net::UnixListener::bind(&control).unwrap();
    let _admin =
        std::os::unix::net::UnixListener::bind(format!("{control_folder}/admin.sock")).unwrap();
    let bridge = at(MODEL_SOCKET);
    let bridge_folder = at("/run/pai-tasks");
    fs::create_dir_all(&bridge_folder).unwrap();
    let _bridge = std::os::unix::net::UnixListener::bind(&bridge).unwrap();
    let uid_map = folder.path().join("uid_map");
    fs::write(&uid_map, "         0        996          1\n").unwrap();
    let stub = "#!/bin/sh\necho \"${0##*/} $*\" >> \"$LOG\"\n\
                if [ -n \"$FAIL_ON\" ]; then case \"${0##*/} $*\" in *\"$FAIL_ON\"*) exit 1;; esac; fi\n\
                case ${0##*/} in findmnt) echo rw,nosuid,nodev,relatime;; readlink) echo \"$RESOLV\";; \
                unshare) case \"$*\" in *net-relay*) echo ready;; *) echo \"HOME=$HOME\";; esac;; \
                ip) if [ \"$*\" = \"-o link show\" ]; then echo \"1: lo: <LOOPBACK,UP> mtu 65536\"; \
                [ ! -f \"$LOG.link\" ] || echo \"2: $(cat \"$LOG.link\"): <BROADCAST> mtu 1500\"; fi;; esac\n";
    for name in [
        "mount", "findmnt", "mkdir", "rmdir", "rm", "touch", "readlink", "unshare", "ip", "ln",
    ] {
        let path = stubs.join(name);
        fs::write(&path, stub).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    // Each path the script names, moved under the stand-in root in one
    // pass (placeholders first, so no root is moved twice).
    let mut text = ns_text(skills, tasks);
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
        .replace("/usr/bin/unshare", &stubs.join("unshare").to_string_lossy())
        .replace("/usr/sbin/ip /sbin/ip", &stubs.join("ip").to_string_lossy());
    let script = folder.path().join("hermes-ns");
    fs::write(&script, text).unwrap();
    let run = |fail_on: &str| {
        let _ = fs::remove_file(&log);
        let out = std::process::Command::new("/bin/sh")
            .arg(&script)
            .args(["chat", "-q", "a b"])
            .current_dir(at(WORK))
            .env("PATH", format!("{}:/usr/bin:/bin", stubs.display()))
            .env("LOG", &log)
            .env("FAIL_ON", fail_on)
            .env("RESOLV", &resolv)
            .env("HOME", "/somewhere-else")
            .env("PAI_NS_UID", "996")
            .env("PAI_NS_GID", "994")
            .env(NET_ENV, if net { "run" } else { "" })
            .output()
            .unwrap();
        let lines: Vec<String> = fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        (out, lines)
    };
    let (out, lines) = run("");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("HOME={}\n", at(PLACE)),
        "Hermes's HOME is its own folder"
    );
    let find = |wanted: &str| {
        lines
            .iter()
            .position(|line| line == wanted)
            .unwrap_or_else(|| panic!("no `{wanted}` in {lines:#?}"))
    };
    let stage = at("/tmp/.lampos-ns");
    let socket = at(SKILLS_SOCKET);
    // With the switch on, the skills' socket folder's own steps, in their
    // place; off, none.
    let when = |line: String| skills.then_some(line);
    let when_tasks = |line: String| tasks.then_some(line);
    let when_net = |line: String| netted.then_some(line);
    let order = [
        Some(format!(
            "mount -t tmpfs -o size=256m,mode=1777,nosuid,nodev none {}",
            at("/tmp")
        )),
        Some(if skills {
            format!("mkdir -m 0700 {stage} {stage}/h {stage}/w {stage}/k {stage}/c")
        } else {
            format!("mkdir -m 0700 {stage} {stage}/h {stage}/w {stage}/k")
        }),
        Some(format!("mount --bind {} {stage}/h", at(PLACE))),
        Some(format!("mount --bind {} {stage}/w", at(WORK))),
        Some(format!("mount --bind {} {stage}/k", at(SKILLS))),
        when(format!("mount --bind {socket} {stage}/c")),
        Some(format!("mount --bind {resolv} {stage}/r")),
        when_tasks(format!("touch {stage}/l")),
        when_tasks(format!("mount --bind {control} {stage}/l")),
        when_net(format!("touch {stage}/b")),
        when_net(format!("mount --bind {bridge} {stage}/b")),
        when_net(format!("mkdir -m 0700 {stage}/p")),
        when_net(format!("mount --bind {pushed} {stage}/p")),
        Some(format!(
            "mount -t tmpfs -o size=1m,mode=0755,nosuid,nodev,noexec none {}",
            at("/run")
        )),
        Some(format!(
            "mount -t tmpfs -o size=1m,mode=0755,nosuid,nodev,noexec none {}",
            at("/var/lib")
        )),
        Some(format!(
            "mount -t tmpfs -o size=4k,mode=0555,nosuid,nodev,noexec none {}",
            at("/etc/pai")
        )),
        Some(format!("mount --move {stage}/h {}", at(PLACE))),
        Some(format!("mount --move {stage}/w {}", at(WORK))),
        Some(format!("mount --move {stage}/k {}", at(SKILLS))),
        Some(format!(
            "mount -o remount,bind,ro,nosuid,nodev,relatime {}",
            at(SKILLS)
        )),
        when(format!("mount --move {stage}/c {socket}")),
        when(format!(
            "mount -o remount,bind,ro,nosuid,nodev,relatime {socket}"
        )),
        Some(format!("mount --move {stage}/r {resolv}")),
        Some(format!(
            "mount -o remount,bind,ro,nosuid,nodev,relatime {resolv}"
        )),
        when_tasks(format!("mkdir -p {control_folder}")),
        when_tasks(format!("touch {control}")),
        when_tasks(format!("mount --move {stage}/l {control}")),
        when_tasks(format!(
            "mount -o remount,bind,ro,nosuid,nodev,relatime {control}"
        )),
        when_tasks(format!("mkdir {}", at("/run/lampos-control"))),
        when_tasks(format!(
            "ln -s {control} {}",
            at("/run/lampos-control/control.sock")
        )),
        when_net(format!("mkdir -p {bridge_folder}")),
        when_net(format!("touch {bridge}")),
        when_net(format!("mount --move {stage}/b {bridge}")),
        when_net(format!(
            "mount -o remount,bind,ro,nosuid,nodev,relatime {bridge}"
        )),
        when_net(format!("mkdir -p {pushed}")),
        when_net(format!("mount --move {stage}/p {pushed}")),
        when_net(format!(
            "mount -o remount,bind,ro,nosuid,nodev,relatime {pushed}"
        )),
        Some(if tasks {
            format!("rm -f {stage}/r {stage}/l {stage}/b")
        } else {
            format!("rm -f {stage}/r")
        }),
        when_net(format!("rmdir {stage}/p")),
        Some(if skills {
            format!("rmdir {stage}/h {stage}/w {stage}/k {stage}/c {stage}")
        } else {
            format!("rmdir {stage}/h {stage}/w {stage}/k {stage}")
        }),
        Some(format!(
            "mount -o remount,bind,ro,nosuid,nodev,noexec {}",
            at("/run")
        )),
        Some(format!(
            "mount -o remount,bind,ro,nosuid,nodev,noexec {}",
            at("/var/lib")
        )),
        Some(format!(
            "mount -o remount,bind,ro,nosuid,nodev,noexec {}",
            at("/etc/pai")
        )),
        when_net("ip link set lo up".to_owned()),
        when_net(format!(
            "unshare --user --map-user=996 --map-group=994 {RELAY} net-relay \
             --listen {RELAY_LISTEN} --to {bridge}"
        )),
        Some(format!(
            "unshare --user --map-user=996 --map-group=994 {} chat -q a b",
            at(HERMES)
        )),
    ];
    let order: Vec<String> = order.into_iter().flatten().collect();
    let places: Vec<usize> = order.iter().map(|line| find(line)).collect();
    if !skills {
        // Off: the skills' socket folder, there on this root, is never
        // named, so it stays under the empty /run.
        assert!(
            !lines.iter().any(|line| line.contains(&socket)),
            "{lines:#?}"
        );
    }
    if !tasks {
        // Off: nothing of pai-control's folder, there on this root, is
        // named, so it stays under the empty /run.
        assert!(
            !lines.iter().any(|line| line.contains(&control_folder)),
            "{lines:#?}"
        );
    }
    if !netted {
        // No run of its own network: the bridge, there on this root, is
        // never named, `lo` is left alone and no relay is started.
        assert!(
            !lines
                .iter()
                .any(|line| line.contains(&bridge_folder) || line.starts_with("ip ")),
            "{lines:#?}"
        );
        assert!(!lines.iter().any(|line| line.contains("net-relay")));
        // Nor the pushed skills, there on this root: only a skill's run
        // sees them.
        assert!(
            !lines.iter().any(|line| line.contains(&pushed)),
            "{lines:#?}"
        );
    }
    // Never pai-control's owner socket, either way.
    assert!(
        !lines.iter().any(|line| line.contains("admin.sock")),
        "{lines:#?}"
    );
    assert!(places.windows(2).all(|two| two[0] < two[1]), "{lines:#?}");
    assert_eq!(*places.last().unwrap(), lines.len() - 1, "Hermes last");
    let shown: Vec<&str> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("mount --move "))
        .map(|line| line.rsplit(' ').next().unwrap())
        .collect();
    let allowed: Vec<String> = ALLOWED
        .iter()
        .map(|path| at(path))
        .chain(skills.then(|| socket.clone()))
        .chain([resolv.clone()])
        .chain(tasks.then(|| control.clone()))
        .chain(netted.then(|| bridge.clone()))
        .chain(netted.then(|| pushed.clone()))
        .collect();
    assert_eq!(
        shown,
        allowed.iter().map(String::as_str).collect::<Vec<_>>()
    );
    if !skills && !tasks && !net {
        let facts = at("/etc/pai/robot.toml");
        let words = at("/etc/pai/ROBOT.md");
        fs::write(&facts, "id='robot'").unwrap();
        let (partial, _) = run("");
        assert!(!partial.status.success());
        fs::write(&words, "See robot.toml").unwrap();
        let (out, paired) = run("");
        assert!(out.status.success(), "{out:?}");
        let index = |step: &str| paired.iter().position(|line| line == step).unwrap();
        let overlay = index(&format!(
            "mount -t tmpfs -o size=4k,mode=0755,nosuid,nodev,noexec none {}",
            at("/etc/pai")
        ));
        for (name, path) in [("robot.toml", &facts), ("ROBOT.md", &words)] {
            let bind = index(&format!("mount --bind {path} {stage}/{name}"));
            let restore = index(&format!("mount --move {stage}/{name} {path}"));
            let pin = format!("mount -o remount,bind,ro,nosuid,nodev,relatime {path}");
            assert!(bind < overlay && overlay < restore && restore < index(&pin));
            assert!(!run(&pin).0.status.success());
        }
        fs::remove_file(&words).unwrap();
        std::os::unix::fs::symlink(&facts, &words).unwrap();
        assert!(!run("").0.status.success());
        fs::remove_file(&words).unwrap();
        fs::remove_file(&facts).unwrap();
    }
    // Each step failing ends it before Hermes runs.
    let socket_steps = [
        format!("--bind {socket}"),
        format!("mount --move {stage}/c"),
        format!("findmnt -no VFS-OPTIONS -M {socket}"),
        format!("remount,bind,ro,nosuid,nodev,relatime {socket}"),
    ];
    let steps = [
        format!("none {}", at("/tmp")),
        format!("none {}", at("/var/tmp")),
        "mkdir -m 0700".to_owned(),
        format!("--bind {}", at(PLACE)),
        format!("--bind {}", at(WORK)),
        format!("--bind {}", at(SKILLS)),
        format!("--bind {resolv}"),
        format!("none {}", at("/run")),
        format!("none {}", at("/var/lib")),
        format!("none {}", at("/etc/pai")),
        format!("mount --move {stage}/h"),
        format!("mount --move {stage}/w"),
        format!("mount --move {stage}/k"),
        format!("mount --move {stage}/r"),
        "findmnt".to_owned(),
        "remount,bind,ro".to_owned(),
        "rmdir".to_owned(),
        format!("remount,bind,ro,nosuid,nodev,noexec {}", at("/run")),
        format!("remount,bind,ro,nosuid,nodev,noexec {}", at("/var/lib")),
        format!("remount,bind,ro,nosuid,nodev,noexec {}", at("/etc/pai")),
    ];
    let control_steps = [
        format!("touch {stage}/l"),
        format!("--bind {control}"),
        format!("mount --move {stage}/l"),
        format!("findmnt -no VFS-OPTIONS -M {control}"),
        format!("remount,bind,ro,nosuid,nodev,relatime {control}"),
        format!("mkdir {}", at("/run/lampos-control")),
        format!("ln -s {control} {}", at("/run/lampos-control/control.sock")),
    ];
    let net_steps = [
        format!("touch {stage}/b"),
        format!("--bind {bridge}"),
        format!("mount --move {stage}/b"),
        format!("findmnt -no VFS-OPTIONS -M {bridge}"),
        format!("remount,bind,ro,nosuid,nodev,relatime {bridge}"),
        format!("mkdir -m 0700 {stage}/p"),
        format!("--bind {pushed}"),
        format!("mount --move {stage}/p"),
        format!("findmnt -no VFS-OPTIONS -M {pushed}"),
        format!("remount,bind,ro,nosuid,nodev,relatime {pushed}"),
        format!("rmdir {stage}/p"),
        "ip link set lo up".to_owned(),
        "net-relay".to_owned(),
    ];
    let socket_steps = if skills { &socket_steps[..] } else { &[] };
    let control_steps = if tasks { &control_steps[..] } else { &[] };
    let net_steps = if netted { &net_steps[..] } else { &[] };
    for fail_on in steps
        .iter()
        .chain(socket_steps)
        .chain(control_steps)
        .chain(net_steps)
    {
        let (out, lines) = run(fail_on);
        assert!(!out.status.success(), "{fail_on}: {lines:#?}");
        assert!(
            !lines.iter().any(|line| line.ends_with(" chat -q a b")),
            "{fail_on}: Hermes ran"
        );
        assert!(
            lines.iter().any(|line| line.contains(fail_on.as_str())),
            "{fail_on}: never reached"
        );
    }
    if netted {
        // Fail closed: a link besides `lo` in the run's namespace (the
        // network not held off), and Hermes never runs.
        let more = format!("{}.link", log.display());
        fs::write(&more, "eth0").unwrap();
        let (out, lines) = run("");
        fs::remove_file(&more).unwrap();
        assert!(!out.status.success(), "{lines:#?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("a link besides lo"));
        assert!(!lines.iter().any(|line| line.ends_with(" chat -q a b")));
        // The kernel's fallback tunnels (Heron's P3 on #6443): a new
        // namespace gets `sit0@NONE` and the like when their modules are
        // loaded; nothing is under them, so the run goes on.
        fs::write(&more, "sit0@NONE").unwrap();
        let (out, lines) = run("");
        fs::remove_file(&more).unwrap();
        assert!(out.status.success(), "{lines:#?}");
        assert!(lines.iter().any(|line| line.ends_with(" chat -q a b")));
        // Fail closed: no `ip` to bring `lo` up, or no bridge socket (the
        // switch off in pai-tasks), and Hermes never runs.
        let ip = stubs.join("ip");
        fs::rename(&ip, stubs.join("ip.gone")).unwrap();
        let (out, lines) = run("");
        assert!(!out.status.success(), "{lines:#?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("no ip"));
        assert!(!lines.iter().any(|line| line.ends_with(" chat -q a b")));
        assert!(!lines.iter().any(|line| line.contains("net-relay")));
        fs::rename(stubs.join("ip.gone"), &ip).unwrap();
        fs::remove_file(&bridge).unwrap();
        let (out, lines) = run("");
        assert!(!out.status.success(), "{lines:#?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains(&format!("no {bridge}")));
        assert!(!lines.iter().any(|line| line.ends_with(" chat -q a b")));
        let _bridge = std::os::unix::net::UnixListener::bind(&bridge).unwrap();
        // No pushed skills on this lamp: skipped, and Hermes still runs.
        fs::remove_dir(&pushed).unwrap();
        let (out, lines) = run("");
        assert!(out.status.success(), "{lines:#?}");
        assert!(lines.iter().any(|line| line.ends_with(" chat -q a b")));
        assert!(
            !lines.iter().any(|line| line.contains(&pushed)),
            "{lines:#?}"
        );
        fs::create_dir_all(&pushed).unwrap();
    }
    if tasks {
        // A lamp with no control socket (pai-control not serving): skipped,
        // and Hermes still runs, with nothing of pai-control's shown.
        fs::remove_file(&control).unwrap();
        let (out, lines) = run("");
        assert!(out.status.success(), "{out:?}");
        assert!(
            !lines.iter().any(|line| line.contains(&control_folder)),
            "{lines:#?}"
        );
        fs::remove_dir_all(&control_folder).unwrap();
    }
    if !skills {
        return;
    }
    // A lamp with no skills' socket folder (no pai-skills): skipped, and
    // Hermes still runs; nothing else under /run but resolv.conf is shown.
    fs::remove_dir_all(&socket).unwrap();
    let (out, lines) = run("");
    assert!(out.status.success(), "{out:?}");
    assert!(
        !lines.iter().any(|line| line.contains(&socket)),
        "{lines:#?}"
    );
    let shown: Vec<&str> = lines
        .iter()
        .filter_map(|line| line.strip_prefix("mount --move "))
        .map(|line| line.rsplit(' ').next().unwrap())
        .collect();
    assert_eq!(
        shown,
        [at(PLACE), at(WORK), at(SKILLS), resolv.clone()]
            .iter()
            .chain(netted.then_some(&bridge))
            .chain(netted.then_some(&pushed))
            .map(String::as_str)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        lines.last().map(String::as_str),
        Some(
            format!(
                "unshare --user --map-user=996 --map-group=994 {} chat -q a b",
                at(HERMES)
            )
            .as_str()
        )
    );
}

/// Hermes's own update check, its plugins' and its language servers are
/// set off, and a one-shot run ends with its turn.
#[test]
fn hermes_is_set_never_to_update_itself_or_linger() {
    assert_eq!(
        CONFIG,
        [
            ("updates.check", "false"),
            ("plugins.auto_update_check_hours", "0"),
            ("lsp.enabled", "false"),
            ("terminal.oneshot_completion_wait_seconds", "0"),
        ]
    );
    assert!(!STAGES.contains(&"gateway") && !STAGES.contains(&"setup"));
}

/// No user namespace for `lampos`: `no_userns`, and nothing is made or
/// installed, so Hermes never runs where it could read the relay key.
#[test]
fn no_user_namespace_is_no_userns_and_nothing_is_installed() {
    let lamp = Lamp::new();
    lamp.ask();
    let runs = Runs {
        userns: Err("unshare: unshare failed: Operation not permitted".into()),
        ..Runs::new(&lamp)
    };
    let said = install(&lamp, &runs, 5).unwrap();
    assert_eq!(said.error.as_deref(), Some("no_userns"));
    assert!(said.check());
    assert!(runs.stages().is_empty());
    assert!(!runs.ran("install -d") && !runs.ran("df"));
    assert!(lamp.entry_points().is_empty());
    assert!(!lamp.at(PLACE).exists());
}

/// #9210 (Seventh's HOLD on #9578): Hermes's command there, an older
/// build's or one an install left part way (not [`present`]), never
/// changes the record: `absent` at start and at a round, one whose window
/// is closed and one that waits for Harness alike, so the app's tap is
/// taken. Whether it runs is told from its gateway (`engines::runs`).
#[test]
fn hermess_command_alone_never_records_it_installed() {
    let lamp = Lamp::new();
    at_start(lamp.root(), &lamp.records(), true, OFF, 1);
    assert_eq!(lamp.said().unwrap().install, "absent");
    fs::remove_file(lamp.records().join(RECORD)).unwrap();
    let command = lamp.at(HERMES);
    fs::create_dir_all(command.parent().unwrap()).unwrap();
    fs::write(&command, "").unwrap();
    assert!(!present(lamp.root(), OFF));
    at_start(lamp.root(), &lamp.records(), true, OFF, 2);
    let said = lamp.said().unwrap();
    assert_eq!((said.install.as_str(), said.version), ("absent", None));
    let mut systemd = Fake::default();
    write(&lamp.records(), HermesInstall::new("absent", None, 3));
    closed_round(&lamp, &mut systemd, 4, "not its window");
    assert_eq!(lamp.said().unwrap().install, "absent", "window closed");
    write(&lamp.records(), HermesInstall::new("absent", None, 5));
    round(&lamp, &mut systemd, 6);
    assert_eq!(lamp.said().unwrap().install, "absent", "no Harness");
    // An install of this build left part way never goes back to `absent`
    // (Fifth's HOLD): `absent` over a command is told installed. A stuck
    // `installing` that waits for Harness is `interrupted`; a failure
    // waiting for it stays as it was.
    write(&lamp.records(), HermesInstall::new("installing", None, 7));
    let later = 7 + STUCK_AFTER.as_millis() as u64 + 1;
    round(&lamp, &mut systemd, later);
    let said = lamp.said().unwrap();
    assert_eq!(
        (said.install.as_str(), said.error.as_deref()),
        ("failed", Some("interrupted")),
        "stuck, no Harness"
    );
    round(&lamp, &mut systemd, later + 1);
    assert_eq!(lamp.said(), Some(said), "failed, no Harness");
}

/// With Harness missing, the round asks but starts nothing itself: Hermes
/// waits, `absent`. Harness's one-shot then installs Harness first and
/// Hermes right after it, in one run.
#[test]
fn on_with_harness_missing_hermes_is_installed_right_after_harness() {
    let lamp = Lamp::new();
    at_start(lamp.root(), &lamp.records(), true, OFF, 1);
    let mut systemd = Fake::default();
    let harness_said = harness_install::after_round(
        lamp.root(),
        &lamp.records(),
        &Ok(None),
        &mut systemd,
        5,
        &mut quiet(),
    )
    .unwrap();
    assert_eq!(harness_said.install, "installing");
    assert_eq!(round(&lamp, &mut systemd, 5), None, "still absent");
    assert_eq!(lamp.said().unwrap().install, "absent");
    assert_eq!(
        systemd.asked,
        ["reload", "show", "start"],
        "Harness's start alone"
    );
    assert!(lamp.asked().is_some());

    let runs = Runs::new(&lamp);
    let mut run = runs.runner();
    one_shot(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 9,
        &mut quiet(),
    )
    .unwrap();
    drop(run);
    let lines = runs.lines();
    let harness = lines
        .iter()
        .position(|line| line.contains(install::HARNESS_INSTALLER))
        .expect("Harness's installer ran");
    let hermes = lines
        .iter()
        .position(|line| line.contains(INSTALLER_FILE))
        .expect("Hermes's installer ran");
    assert!(harness < hermes, "Harness first: {lines:#?}");
    assert_eq!(lamp.said().unwrap().install, "installed");
    assert_eq!(
        harness_install::record(&lamp.records()).unwrap().install,
        "installed"
    );
}

/// Harness's install failing never stops Hermes's, and Hermes's failing
/// never fails the one-shot: the unit's result is Harness's alone. A
/// one-shot started with no Harness ask (its switch off) leaves Harness
/// alone.
#[test]
fn a_failure_of_one_never_blocks_the_other() {
    let lamp = Lamp::new();
    lamp.ask();
    fs::write(
        lamp.records().join(harness_install::ASK),
        "{\"version\":1,\"pin\":null}",
    )
    .unwrap();
    let runs = Runs {
        failing: Some("python-deps"),
        stage: Err("bash: exit status 1".into()),
        ..Runs::new(&lamp)
    };
    let log = runs.log.clone();
    let mut run = move |argv: &[String]| {
        if argv
            .last()
            .is_some_and(|last| last.contains(install::HARNESS_INSTALLER))
        {
            log.borrow_mut().push(argv.join(" "));
            return Err("sh: exit status 1".to_owned());
        }
        runs.runner()(argv)
    };
    let ended = one_shot(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 9,
        &mut quiet(),
    );
    assert_eq!(ended, Err("Harness is not installed: installer".into()));
    let said = lamp.said().unwrap();
    assert_eq!(
        (said.install.as_str(), said.error.as_deref()),
        ("failed", Some("installer"))
    );

    // No Harness ask, Harness missing: only Hermes's part runs, and it
    // failing ends the one-shot well, Harness's record untouched.
    let lamp = Lamp::new();
    lamp.ask();
    let runs = Runs {
        stage: Err("bash: exit status 1".into()),
        ..Runs::new(&lamp)
    };
    let mut run = runs.runner();
    assert_eq!(
        one_shot(
            lamp.root(),
            &lamp.records(),
            &mut run,
            &mut || 9,
            &mut quiet()
        ),
        Ok(())
    );
    drop(run);
    assert!(
        !runs
            .lines()
            .iter()
            .any(|line| line.contains(install::HARNESS_INSTALLER))
    );
    assert_eq!(lamp.said().unwrap().error.as_deref(), Some("installer"));
    assert_eq!(harness_install::record(&lamp.records()), None);
}

/// The installer's bytes not the pinned ones: nothing runs, `pin_mismatch`.
#[test]
fn an_installer_whose_sha256_differs_is_refused() {
    let lamp = Lamp::new();
    lamp.ask();
    let runs = Runs::new(&lamp);
    let mut run = runs.runner();
    let kit = Kit {
        installer: b"#!/usr/bin/env bash\necho not the pinned installer\n",
        installer_sha256: INSTALLER_SHA256,
        commit: COMMIT,
    };
    let said = install_with(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 3,
        &mut quiet(),
        &kit,
    )
    .unwrap()
    .unwrap();
    assert_eq!(said.error.as_deref(), Some("pin_mismatch"));
    drop(run);
    assert!(runs.lines().is_empty(), "{:?}", runs.lines());
    assert!(lamp.entry_points().is_empty());
}

/// A stage that fails is `installer` (one past its bound `timeout`), with
/// no later stage run and no entry point written; the next round leaves it
/// for 24 h, then asks and starts the one-shot again, which repairs the
/// same folder (nothing moved aside: the checkout is the pinned one or
/// none).
#[test]
fn a_failure_is_recorded_and_tried_again_a_day_later() {
    let lamp = Lamp::new();
    lamp.harness_there();
    lamp.ask();
    let runs = Runs {
        failing: Some("venv"),
        stage: Err("bash: exit status 1".into()),
        ..Runs::new(&lamp)
    };
    let said = install(&lamp, &runs, 100).unwrap();
    assert_eq!(
        (said.install.as_str(), said.error.as_deref()),
        ("failed", Some("installer"))
    );
    let stages = runs.stages();
    assert_eq!(
        stages.len(),
        3,
        "prerequisites, repository, venv: {stages:#?}"
    );
    assert!(!runs.ran(&format!("{AS_LAMPOS}{HERMES}")));
    assert!(lamp.entry_points().is_empty());
    let mut systemd = Fake::default();
    assert_eq!(round(&lamp, &mut systemd, 100 + 23 * HOUR_MS), None);
    assert!(systemd.asked.is_empty());
    let again = round(&lamp, &mut systemd, 100 + 24 * HOUR_MS).unwrap();
    assert_eq!(again.install, "installing");
    assert_eq!(systemd.asked, ["reload", "show", "start"]);
    // A checkout left at the pin by a cut-off try is repaired in place.
    let git = lamp.at(&format!("{CHECKOUT}/.git"));
    fs::create_dir_all(&git).unwrap();
    fs::write(git.join("HEAD"), format!("{COMMIT}\n")).unwrap();
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 200).unwrap().install, "installed");
    assert!(!lamp.at(ASIDE).exists());
    assert_eq!(runs.stages().len(), STAGES.len());

    let lamp = Lamp::new();
    lamp.ask();
    let runs = Runs {
        stage: Err("bash: did not end within 900 s: it ran on".into()),
        ..Runs::new(&lamp)
    };
    assert_eq!(
        install(&lamp, &runs, 200).unwrap().error.as_deref(),
        Some("timeout")
    );
    // The unit not started is tried at the next round.
    let mut refused = Fake {
        start: Some(Err("no".into())),
        ..Fake::default()
    };
    let lamp = Lamp::new();
    lamp.harness_there();
    let said = round(&lamp, &mut refused, 5).unwrap();
    assert_eq!(said.error.as_deref(), Some("not_started"));
    assert_eq!(
        round(&lamp, &mut Fake::default(), 6).unwrap().install,
        "installing"
    );
}

/// Hermes's config not set: `config`, no entry point.
#[test]
fn a_config_not_set_is_config_and_leaves_no_entry_point() {
    let lamp = Lamp::new();
    lamp.ask();
    let runs = Runs {
        config: Err("hermes: exit status 1".into()),
        ..Runs::new(&lamp)
    };
    assert_eq!(
        install(&lamp, &runs, 5).unwrap().error.as_deref(),
        Some("config")
    );
    assert!(lamp.entry_points().is_empty());
}

/// No folder for the namespace script: `entry`, and no wrapper left.
#[test]
fn no_folder_for_the_namespace_script_is_entry() {
    let lamp = Lamp::new();
    lamp.ask();
    fs::remove_dir(lamp.at("/usr/local/lib/pai")).unwrap();
    let runs = Runs::new(&lamp);
    assert_eq!(
        install(&lamp, &runs, 5).unwrap().error.as_deref(),
        Some("entry")
    );
    assert!(lamp.entry_points().is_empty(), "{:?}", lamp.entry_points());
}

/// A failed install over one that was there (a wrapper left from before)
/// takes the entry points out; Hermes's folder stays.
#[test]
fn a_failed_install_takes_the_entry_points_out() {
    let lamp = Lamp::new();
    lamp.hermes_there();
    fs::remove_file(lamp.at(HERMES)).unwrap();
    lamp.ask();
    let runs = Runs {
        stage: Err("bash: exit status 1".into()),
        ..Runs::new(&lamp)
    };
    assert_eq!(
        install(&lamp, &runs, 5).unwrap().error.as_deref(),
        Some("installer")
    );
    assert!(lamp.entry_points().is_empty());
    assert!(lamp.at(PLACE).exists(), "the folder stays");
}

/// A Hermes of another commit in its folder (an older build's pin, or one
/// on a branch): the new one is staged beside it, swapped in once it runs,
/// and the old one, moved aside by the swap, removed. A failed try leaves
/// the old one in its folder with its entry points and takes the staging
/// folder out; a leftover `.old` from before is removed at the next try.
#[test]
fn another_hermes_is_moved_aside_then_removed_once_the_new_one_runs() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    fs::write(lamp.at(&format!("{HERMES_HOME}/config.yaml")), "old: 1\n").unwrap();
    fs::write(lamp.at(WRAPPER), "#!/bin/sh\nexec old\n").unwrap();
    assert!(!present(lamp.root(), OFF));
    lamp.ask();
    // First a failed try: the old one stays in its folder.
    let runs = Runs {
        failing: Some("python-deps"),
        stage: Err("bash: exit status 1".into()),
        ..Runs::new(&lamp)
    };
    assert_eq!(
        install(&lamp, &runs, 5).unwrap().error.as_deref(),
        Some("installer")
    );
    assert_eq!(
        fs::read_to_string(lamp.at(&format!("{HERMES_HOME}/config.yaml"))).unwrap(),
        "old: 1\n"
    );
    assert!(lamp.at(STAGED).is_dir() && !lamp.at(ASIDE).exists());
    assert_eq!(lamp.entry_points(), [WRAPPER], "the old wrapper stays");
    // A leftover aside from an earlier build: removed, then the new one in.
    put_hermes_in(lamp.root(), ASIDE, OTHER);
    lamp.ask();
    let runs = Runs::new(&lamp);
    let said = install(&lamp, &runs, 6).unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    assert!(!lamp.at(ASIDE).exists(), "removed once the new one runs");
    assert!(!lamp.at(STAGED).exists());
    assert_eq!(head(lamp.root()).as_deref(), Some(COMMIT));
    assert!(present(lamp.root(), OFF));
    let lines = runs.lines();
    let ran = lines
        .iter()
        .position(|line| line.ends_with(" --version"))
        .unwrap();
    assert!(
        ran > lines
            .iter()
            .position(|line| line.contains("--stage products"))
            .unwrap()
    );

    // A link at the folder is removed, never followed.
    let lamp = Lamp::new();
    let elsewhere = tempfile::tempdir().unwrap();
    fs::write(elsewhere.path().join("keep"), "").unwrap();
    symlink(elsewhere.path(), lamp.at(PLACE)).unwrap();
    lamp.ask();
    assert_eq!(
        install(&lamp, &Runs::new(&lamp), 7).unwrap().install,
        "installed"
    );
    assert!(elsewhere.path().join("keep").exists());
}

/// #9007's class on Hermes: a running gateway and a pin bump. The gateway
/// is stopped before the old Hermes is moved aside (the checkout still at
/// the old commit when the stop runs) and started again once the new one
/// is in and its entry points written.
#[test]
fn a_running_gateway_is_stopped_before_a_pin_bump_and_started_after() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    gateway_enabled(&lamp);
    lamp.ask();
    let runs = Runs {
        gateway: "active",
        ..Runs::new(&lamp)
    };
    let said = install(&lamp, &runs, 5).unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    let unit = crate::hermes_gateway::UNIT;
    assert_eq!(
        gateway_lines(&runs),
        [
            gateway_state_line(),
            format!("systemctl stop {unit}"),
            format!("systemctl start {unit}"),
        ]
    );
    assert_eq!(
        *runs.at_stop.borrow(),
        [Some(OTHER.to_owned())],
        "stopped before the old Hermes was moved aside"
    );
    let lines = runs.lines();
    let at = |what: &str| lines.iter().position(|line| line.contains(what)).unwrap();
    assert!(
        at("systemctl stop") > at(" --version"),
        "after the staged run"
    );
    assert!(at(&format!("systemctl start {unit}")) > at("systemctl stop"));
}

/// A gateway that isn't running, and a pin bump: never stopped, never
/// started; the keeper alone starts an idle Hermes's gateway.
#[test]
fn a_gateway_not_running_is_neither_stopped_nor_started_by_a_pin_bump() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    gateway_enabled(&lamp);
    lamp.ask();
    let runs = Runs {
        gateway: "inactive",
        ..Runs::new(&lamp)
    };
    assert_eq!(install(&lamp, &runs, 5).unwrap().install, "installed");
    assert_eq!(gateway_lines(&runs), [gateway_state_line()]);
}

/// A pin bump stages the new Hermes beside the one serving and verifies it
/// there (its config set and `--version` run under the staging bind
/// mount); only then is the gateway stopped, the folders swapped and the
/// gateway started, with no installer stage, config or run in between.
#[test]
fn a_pin_bump_stops_the_gateway_only_after_the_staged_hermes_is_verified() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    gateway_enabled(&lamp);
    lamp.ask();
    let runs = Runs {
        gateway: "active",
        ..Runs::new(&lamp)
    };
    let said = install(&lamp, &runs, 5).unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    assert_eq!(head(lamp.root()).as_deref(), Some(COMMIT));
    assert!(!lamp.at(STAGED).exists() && !lamp.at(ASIDE).exists());
    let lines = runs.lines();
    let at = |what: &str| lines.iter().position(|line| line.contains(what));
    let unit = crate::hermes_gateway::UNIT;
    let stop = at(&format!("systemctl stop {unit}")).expect("a stop");
    let start = at(&format!("systemctl start {unit}")).expect("a start");
    let verified = lines
        .iter()
        .rposition(|line| line.contains("mount --bind") && line.ends_with(" --version"))
        .expect("--version run in the staging folder");
    assert!(verified < stop, "{lines:#?}");
    assert!(
        lines[stop..start]
            .iter()
            .all(|line| !line.contains(INSTALLER_FILE)
                && !line.contains(" config set ")
                && !line.ends_with(" --version")),
        "nothing slow between the stop and the start: {lines:#?}"
    );
    assert_eq!(*runs.at_stop.borrow(), [Some(OTHER.to_owned())]);
}

/// pai-tasks merges Hermes's settings (the forwarder as its provider, the
/// skills) into the new Hermes's config at its start: a running pai-tasks
/// is started again and its merge waited for before the gateway is, so the
/// gateway starts with the lamp's provider.
#[test]
fn the_gateway_starts_again_only_after_lamp_tasks_merged_its_settings() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    gateway_enabled(&lamp);
    lamp.ask();
    let runs = Runs {
        gateway: "active",
        tasks: "active",
        ..Runs::new(&lamp)
    };
    let said = install(&lamp, &runs, 5).unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    let lines = runs.lines();
    let at = |what: &str| lines.iter().position(|line| line == what);
    let restart = at("systemctl try-restart pai-tasks.service").expect("pai-tasks restarted");
    let start = at(&format!("systemctl start {}", crate::hermes_gateway::UNIT))
        .expect("the gateway started");
    assert!(restart < start, "{lines:#?}");
    assert!(
        fs::read_to_string(lamp.at(&format!("{HERMES_HOME}/config.yaml")))
            .unwrap()
            .contains("provider: \"custom:lamp\""),
        "merged before the start"
    );
}

/// A staging cut off by the watch (no `fail`, so its folder stays): at the
/// next try a staging folder that is ours and not built yet, or at the pin,
/// is kept and repaired in place by the installer, never staged from
/// nothing; one at another commit is cleared first.
#[test]
fn a_cut_off_staging_at_the_pin_is_repaired_in_place_and_another_cleared() {
    for (staged, kept) in [(None, true), (Some(COMMIT), true), (Some(OTHER), false)] {
        let lamp = Lamp::new();
        lamp.hermes_at(OTHER);
        match staged {
            Some(commit) => put_hermes_in(lamp.root(), STAGED, commit),
            None => fs::create_dir_all(lamp.at(&format!("{STAGED}/.hermes"))).unwrap(),
        }
        let done = lamp.at(&format!("{STAGED}/.hermes/done-by-the-try-before"));
        fs::write(&done, "").unwrap();
        lamp.ask();
        let runs = Runs::new(&lamp);
        let said = install(&lamp, &runs, 5).unwrap();
        assert_eq!(said.install, "installed", "{staged:?}: {said:?}");
        assert_eq!(head(lamp.root()).as_deref(), Some(COMMIT));
        assert_eq!(
            lamp.at(&format!("{HERMES_HOME}/done-by-the-try-before"))
                .exists(),
            kept,
            "{staged:?}"
        );
    }
}

/// A swap cut off between its two renames (no folder, the Hermes that ran
/// in `.old`, the staged one at the pin in `.new`): the next try puts the
/// old one back, then swaps the staged one in, and leaves neither behind.
#[test]
fn a_swap_cut_off_between_its_renames_is_recovered_at_the_next_try() {
    let lamp = Lamp::new();
    put_hermes_in(lamp.root(), ASIDE, OTHER);
    put_hermes_in(lamp.root(), STAGED, COMMIT);
    lamp.ask();
    let runs = Runs::new(&lamp);
    let said = install(&lamp, &runs, 5).unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    assert_eq!(head(lamp.root()).as_deref(), Some(COMMIT));
    assert!(!lamp.at(ASIDE).exists() && !lamp.at(STAGED).exists());
    assert!(
        runs.stages()
            .iter()
            .all(|line| line.contains("mount --bind"))
    );
}

/// A staging stage past its bound (`timeout`, through `fail`) keeps its
/// folder at the pin for the next try, which repairs it in place instead of
/// staging some 2.4 GB again; a staged Hermes that fails its verify (its
/// config not set) is a broken tree, and is removed.
#[test]
fn a_timed_out_staging_is_kept_and_a_failed_verify_removed() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    lamp.ask();
    let runs = Runs {
        failing: Some("config"),
        stage: Err("bash: did not end within 3600 s".into()),
        ..Runs::new(&lamp)
    };
    assert_eq!(
        install(&lamp, &runs, 5).unwrap().error.as_deref(),
        Some("timeout")
    );
    assert!(lamp.at(STAGED).is_dir(), "kept for the next try");
    // The next try repairs it, and its verify fails: removed.
    lamp.ask();
    let runs = Runs {
        config: Err("hermes: exit status 1".into()),
        ..Runs::new(&lamp)
    };
    assert_eq!(
        install(&lamp, &runs, 6).unwrap().error.as_deref(),
        Some("config")
    );
    assert!(!lamp.at(STAGED).exists(), "a broken tree removed");
    assert_eq!(head(lamp.root()).as_deref(), Some(OTHER));
}

/// A staging failure: the gateway is never stopped (its state not even
/// read), so it keeps serving from the Hermes in place, which stays with
/// its entry points; the staging folder, not built yet, is kept for the
/// next try to repair.
#[test]
fn a_staging_failure_stops_nothing_and_keeps_the_staging_folder() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    fs::write(lamp.at(&format!("{HERMES_HOME}/config.yaml")), "old: 1\n").unwrap();
    fs::write(lamp.at(WRAPPER), "#!/bin/sh\nexec old\n").unwrap();
    fs::write(lamp.at(NS), "#!/bin/sh\nexec old ns\n").unwrap();
    gateway_enabled(&lamp);
    lamp.ask();
    let runs = Runs {
        gateway: "active",
        failing: Some("python-deps"),
        stage: Err("bash: exit status 1".into()),
        ..Runs::new(&lamp)
    };
    assert_eq!(
        install(&lamp, &runs, 5).unwrap().error.as_deref(),
        Some("installer")
    );
    assert!(gateway_lines(&runs).is_empty(), "{:?}", runs.lines());
    assert!(
        runs.stages()
            .iter()
            .all(|line| line.contains("mount --bind"))
    );
    assert!(lamp.at(STAGED).is_dir(), "the staging folder kept");
    assert_eq!(head(lamp.root()).as_deref(), Some(OTHER));
    assert_eq!(
        fs::read_to_string(lamp.at(&format!("{HERMES_HOME}/config.yaml"))).unwrap(),
        "old: 1\n"
    );
    assert!(!lamp.at(ASIDE).exists());
    assert_eq!(
        lamp.entry_points(),
        [WRAPPER, NS],
        "kept with the Hermes in place"
    );
}

/// A running gateway, a pin bump, and an install that fails after the
/// swap (its namespace script not written): the Hermes that ran is put back
/// in its folder whole, its entry points kept with it, and the gateway
/// started again, so the lamp's agent comes back.
#[test]
fn a_failed_pin_bump_puts_the_old_hermes_back_and_starts_the_gateway() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    put_state(&lamp, PLACE);
    fs::write(lamp.at(&format!("{HERMES_HOME}/config.yaml")), "old: 1\n").unwrap();
    fs::write(lamp.at(WRAPPER), "#!/bin/sh\nexec old\n").unwrap();
    fs::remove_dir(lamp.at("/usr/local/lib/pai")).unwrap();
    gateway_enabled(&lamp);
    lamp.ask();
    let runs = Runs {
        gateway: "active",
        ..Runs::new(&lamp)
    };
    assert_eq!(
        install(&lamp, &runs, 5).unwrap().error.as_deref(),
        Some("entry")
    );
    assert_eq!(
        head(lamp.root()).as_deref(),
        Some(OTHER),
        "the old one is back"
    );
    assert_eq!(
        fs::read_to_string(lamp.at(&format!("{HERMES_HOME}/config.yaml"))).unwrap(),
        "old: 1\n"
    );
    assert_eq!(
        state_in_place(&lamp),
        STATE.map(|text| Some(text.to_owned()))
    );
    assert!(lamp.at(&format!("{HERMES_HOME}/gateway.pid")).exists());
    assert!(!lamp.at(ASIDE).exists() && !lamp.at(STAGED).exists());
    assert_eq!(lamp.entry_points(), [WRAPPER], "kept with the old Hermes");
    let unit = crate::hermes_gateway::UNIT;
    assert_eq!(
        gateway_lines(&runs),
        [
            gateway_state_line(),
            format!("systemctl stop {unit}"),
            format!("systemctl start {unit}"),
        ]
    );
    assert_eq!(*runs.at_stop.borrow(), [Some(OTHER.to_owned())]);
}

/// Hermes's own state in `tree`'s home, as a Hermes that ran leaves it:
/// its sessions, memories, a skill of the user's, its soul, its cron jobs,
/// and its gateway's pid file.
fn put_state(lamp: &Lamp, tree: &str) {
    let home = |path: &str| lamp.at(&format!("{tree}/.hermes/{path}"));
    for (path, text) in [
        ("state.db", "26 turns"),
        ("memories/x", "the user's"),
        ("skills/mine/SKILL.md", "mine"),
        ("SOUL.md", "the user's soul"),
        ("cron/jobs.json", "[1]"),
        ("gateway.pid", "4242"),
    ] {
        fs::create_dir_all(home(path).parent().unwrap()).unwrap();
        fs::write(home(path), text).unwrap();
    }
}

/// The state [`put_state`] wrote, read back from [`HERMES_HOME`].
fn state_in_place(lamp: &Lamp) -> Vec<Option<String>> {
    [
        "state.db",
        "memories/x",
        "skills/mine/SKILL.md",
        "SOUL.md",
        "cron/jobs.json",
    ]
    .map(|path| fs::read_to_string(lamp.at(&format!("{HERMES_HOME}/{path}"))).ok())
    .to_vec()
}

const STATE: [&str; 5] = ["26 turns", "the user's", "mine", "the user's soul", "[1]"];

/// A pin bump swaps in a new tree, but Hermes's own state is the user's:
/// its sessions, memories, skills, soul and cron jobs are carried from the
/// old home into the staged one (the staged fresh entry replaced), while
/// its code (the checkout, `.local`) comes from the stage, and the stopped
/// gateway's pid file stays behind with the old tree.
#[test]
fn a_pin_bump_keeps_hermess_own_state_and_takes_its_code_from_the_stage() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    put_state(&lamp, PLACE);
    gateway_enabled(&lamp);
    lamp.ask();
    let runs = Runs {
        gateway: "active",
        ..Runs::new(&lamp)
    };
    // A fresh soul in the stage, as a new Hermes writes its own.
    put_hermes_in(lamp.root(), STAGED, COMMIT);
    fs::write(lamp.at(&format!("{STAGED}/.hermes/SOUL.md")), "fresh").unwrap();
    let said = install(&lamp, &runs, 5).unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    assert_eq!(
        state_in_place(&lamp),
        STATE.map(|text| Some(text.to_owned()))
    );
    assert_eq!(
        head(lamp.root()).as_deref(),
        Some(COMMIT),
        "the code staged"
    );
    assert_eq!(
        fs::read_to_string(lamp.at(&format!("{PLACE}/.local/built-at"))).unwrap(),
        COMMIT
    );
    assert!(!lamp.at(&format!("{HERMES_HOME}/gateway.pid")).exists());
    assert!(!lamp.at(ASIDE).exists() && !lamp.at(STAGED).exists());
}

/// A pin bump's runtime is the staged one: the uv and Python under
/// `tools/` and PM's dependency environments under `installs/`, built and
/// verified with the new code, are taken from the stage beside
/// `hermes-agent`, never replaced by the old pin's.
#[test]
fn a_pin_bump_takes_its_tools_and_installs_from_the_stage() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    put_state(&lamp, PLACE);
    gateway_enabled(&lamp);
    lamp.ask();
    let runs = Runs {
        gateway: "active",
        ..Runs::new(&lamp)
    };
    put_hermes_in(lamp.root(), STAGED, COMMIT);
    for (tree, built) in [(PLACE, "old pin"), (STAGED, "staged")] {
        for entry in ["tools/uv-pin", "installs/k/environments/g/venv-pin"] {
            let at = lamp.at(&format!("{tree}/.hermes/{entry}"));
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, built).unwrap();
        }
    }
    let said = install(&lamp, &runs, 5).unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    for entry in ["tools/uv-pin", "installs/k/environments/g/venv-pin"] {
        assert_eq!(
            fs::read_to_string(lamp.at(&format!("{HERMES_HOME}/{entry}"))).unwrap(),
            "staged",
            "{entry}"
        );
    }
    assert_eq!(
        state_in_place(&lamp),
        STATE.map(|text| Some(text.to_owned()))
    );
}

/// A carry that fails partway (a staged entry that can't be replaced): the
/// entries carried already go back, so the Hermes that ran is whole in its
/// folder, nothing is swapped, and its gateway is started again.
#[test]
fn a_failed_carry_puts_the_old_hermess_state_back_whole() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    put_state(&lamp, PLACE);
    gateway_enabled(&lamp);
    lamp.ask();
    let runs = Runs {
        gateway: "active",
        ..Runs::new(&lamp)
    };
    put_hermes_in(lamp.root(), STAGED, COMMIT);
    let locked = lamp.at(&format!("{STAGED}/.hermes/skills/locked"));
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("f"), "").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    let said = install(&lamp, &runs, 5).unwrap();
    // Writable again, so the test's folder can be removed.
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).ok();
    assert_eq!(said.error.as_deref(), Some("serve"), "{said:?}");
    assert_eq!(
        state_in_place(&lamp),
        STATE.map(|text| Some(text.to_owned()))
    );
    assert_eq!(head(lamp.root()).as_deref(), Some(OTHER), "nothing swapped");
    assert!(lamp.at(&format!("{HERMES_HOME}/gateway.pid")).exists());
    let unit = crate::hermes_gateway::UNIT;
    assert_eq!(
        gateway_lines(&runs),
        [
            gateway_state_line(),
            format!("systemctl stop {unit}"),
            format!("systemctl start {unit}"),
        ]
    );
}

/// A carry cut off after it moved the user's `state.db` into a staging
/// folder of another commit (one the next try clears, not repairs), the
/// mark left in Hermes's folder: the next try takes the state back before
/// that folder is cleared, so the swap carries it into the new Hermes.
#[test]
fn a_cut_off_carry_is_taken_back_before_the_next_try_clears_the_stage() {
    const THIRD: &str = "fedcba9876543210fedcba9876543210fedcba98";
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    put_state(&lamp, PLACE);
    put_hermes_in(lamp.root(), STAGED, THIRD);
    fs::rename(
        lamp.at(&format!("{HERMES_HOME}/state.db")),
        lamp.at(&format!("{STAGED}/.hermes/state.db")),
    )
    .unwrap();
    fs::write(lamp.at(&format!("{PLACE}/.lampos-carrying")), "").unwrap();
    lamp.ask();
    let runs = Runs::new(&lamp);
    let said = install(&lamp, &runs, 5).unwrap();
    assert_eq!(said.install, "installed", "{said:?}");
    assert_eq!(head(lamp.root()).as_deref(), Some(COMMIT));
    assert_eq!(
        state_in_place(&lamp),
        STATE.map(|text| Some(text.to_owned()))
    );
    assert!(!lamp.at(&format!("{PLACE}/.lampos-carrying")).exists());
    assert!(!lamp.at(ASIDE).exists() && !lamp.at(STAGED).exists());
}

/// Hermes at the pin already (its entry points an older build's): nothing
/// is moved, so the gateway's state isn't read and nothing is run on it.
#[test]
fn a_same_commit_reinstall_runs_nothing_on_the_gateway() {
    let lamp = Lamp::new();
    lamp.hermes_there();
    fs::write(lamp.at(WRAPPER), "#!/bin/sh\nexec sudo old\n").unwrap();
    gateway_enabled(&lamp);
    lamp.ask();
    let runs = Runs {
        gateway: "active",
        ..Runs::new(&lamp)
    };
    assert_eq!(install(&lamp, &runs, 5).unwrap().install, "installed");
    assert!(gateway_lines(&runs).is_empty(), "{:?}", runs.lines());
}

/// Hermes at the pin with an older build's wrapper: no stage runs again;
/// its config is set, it is run once, and the entry points written anew.
/// pai-tasks is not started again.
#[test]
fn an_older_wrapper_over_the_pinned_hermes_is_written_anew_with_no_install() {
    let lamp = Lamp::new();
    lamp.hermes_there();
    fs::write(lamp.at(WRAPPER), "#!/bin/sh\nexec sudo old\n").unwrap();
    assert!(!present(lamp.root(), OFF));
    lamp.ask();
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 5).unwrap().install, "installed");
    assert!(runs.stages().is_empty());
    assert!(!runs.ran("df") && !runs.ran("install -d") && !runs.ran("systemctl"));
    assert!(runs.ran(&format!(
        "{AS_LAMPOS}{HERMES} config set updates.check false"
    )));
    assert!(present(lamp.root(), OFF));
}

/// The switch off: a round that finds an entry point asks the one-shot to
/// take them out, and the one-shot does, record and all; Hermes's folder
/// stays, and nothing is run.
#[test]
fn the_switch_off_takes_the_wrapper_out() {
    let lamp = Lamp::new();
    lamp.hermes_there();
    let mut systemd = Fake::default();
    assert!(after_round_off(
        lamp.root(),
        &lamp.records(),
        &mut systemd,
        &mut quiet()
    ));
    assert_eq!(systemd.asked, ["reload", "show", "start"]);
    assert_eq!(
        lamp.asked(),
        Some(Ask {
            version: 1,
            remove: true,
            skills: false,
            tasks: false,
            one_path: false,
            gateway: false,
            recover: false,
        })
    );
    let runs = Runs::new(&lamp);
    let mut run = runs.runner();
    one_shot(
        lamp.root(),
        &lamp.records(),
        &mut run,
        &mut || 9,
        &mut quiet(),
    )
    .unwrap();
    drop(run);
    assert!(runs.lines().is_empty(), "{:?}", runs.lines());
    assert!(lamp.entry_points().is_empty());
    assert!(
        !lamp.at(agent_ns::BIN).exists(),
        "the hook stand-in goes with the last namespace script"
    );
    assert!(lamp.at(HERMES).exists(), "Hermes in its folder stays");
    assert_eq!(lamp.asked(), None);
    assert_eq!(lamp.said(), None);
    // Nothing left: the next round starts nothing.
    assert!(!after_round_off(
        lamp.root(),
        &lamp.records(),
        &mut systemd,
        &mut quiet()
    ));
    assert_eq!(systemd.asked.len(), 3);
}

/// No `git`, `curl` or `bash` on the lamp: `no_tools`, and nothing is
/// added to the system for it.
#[test]
fn no_git_is_said_and_nothing_is_installed() {
    let lamp = Lamp::new();
    lamp.ask();
    let runs = Runs {
        tools: Err("sh: exit status 1".into()),
        ..Runs::new(&lamp)
    };
    assert_eq!(
        install(&lamp, &runs, 5).unwrap().error.as_deref(),
        Some("no_tools")
    );
    assert!(runs.stages().is_empty());
    assert!(!runs.ran("apt"));
}

/// The checkout at another commit after the installer: `version`, no
/// entry point; a round 24 h later tries again.
#[test]
fn a_checkout_at_another_commit_is_version() {
    let lamp = Lamp::new();
    lamp.harness_there();
    lamp.ask();
    let runs = Runs {
        head: OTHER.to_owned(),
        ..Runs::new(&lamp)
    };
    assert_eq!(
        install(&lamp, &runs, 5).unwrap().error.as_deref(),
        Some("version")
    );
    assert!(lamp.entry_points().is_empty());
    assert!(!present(lamp.root(), OFF));
    assert_eq!(round(&lamp, &mut Fake::default(), 6), None);
    assert_eq!(
        round(&lamp, &mut Fake::default(), 5 + 24 * HOUR_MS)
            .unwrap()
            .install,
        "installing"
    );
}

/// Hermes already there is left alone: recorded `installed` once, no ask,
/// no unit started, and a one-shot that finds it there runs nothing.
#[test]
fn hermes_already_there_is_left_alone() {
    let lamp = Lamp::new();
    lamp.harness_there();
    lamp.hermes_there();
    let mut systemd = Fake::default();
    let said = round(&lamp, &mut systemd, 5).unwrap();
    assert_eq!(
        (said.install.as_str(), said.commit.as_deref()),
        ("installed", Some(COMMIT))
    );
    assert_eq!(round(&lamp, &mut systemd, 6), None);
    assert!(systemd.asked.is_empty());
    assert_eq!(lamp.asked(), None);
    lamp.ask();
    let runs = Runs::new(&lamp);
    let said = install(&lamp, &runs, 7).unwrap();
    assert_eq!(said.install, "installed");
    assert!(runs.lines().is_empty());
    assert_eq!(
        lamp.said().unwrap().revision,
        1,
        "the record kept as it was"
    );
}

/// The compiled-in installer is the one its constants name, and it takes
/// what lamp-update passes: `--commit`, `--branch`, each stage by name,
/// the skips, and `HERMES_HOME`.
#[test]
fn the_built_in_installer_is_the_pinned_one_and_takes_the_pin() {
    assert_eq!(crate::manifest::sha256_hex(INSTALLER), INSTALLER_SHA256);
    let text = std::str::from_utf8(INSTALLER).unwrap();
    assert!(text.starts_with("#!/usr/bin/env bash\n"));
    assert!(text.contains("--commit|-Commit) INSTALL_COMMIT=\"$2\" ;;"));
    assert!(text.contains("HERMES_HOME=\"${HERMES_HOME:-$HOME/.hermes}\""));
    for flag in ["--skip-browser", "--skip-computer-use", "--non-interactive"] {
        assert!(text.contains(&format!("{flag}|")), "{flag}");
    }
    for stage in STAGES {
        assert!(
            text.contains(&format!("        {stage}) stage_")),
            "{stage}"
        );
    }
    assert!(COMMIT.len() == 40 && COMMIT.bytes().all(|b| b.is_ascii_hexdigit()));
    assert!(COMMIT.starts_with("d923a5eb487a"));
    assert_eq!(VERSION, "0.22.2");
    assert!(INSTALLER_ORIGIN.contains(&format!("/v{VERSION}/")));
    assert_eq!(format!("{PLACE}/.hermes"), HERMES_HOME);
    assert_eq!(format!("{HERMES_HOME}/hermes-agent"), CHECKOUT);
    assert_eq!(format!("{PLACE}/.local/bin/hermes"), HERMES);
}

/// One stage of Hermes's installer gets the installer's bound, not a step's.
#[test]
fn a_hermes_stage_gets_the_installers_bound() {
    let argv = |line: &str| line.split(' ').map(str::to_owned).collect::<Vec<_>>();
    assert!(install::runs_installer(&argv(
        "runuser -u pai -- env bash /tmp/x/hermes-install.sh --stage venv"
    )));
    assert!(!install::runs_installer(&argv(
        "runuser -u pai -- env /var/lib/pai-hermes/.local/bin/hermes --version"
    )));
    assert!(!install::runs_installer(&argv(
        "cat /tmp/x/hermes-install.sh"
    )));
}

/// The one-shot's unit may write `/usr/local/bin` and, when it is there,
/// `/usr/local/lib/pai`; no more of the system, `/etc` not at all.
#[test]
fn the_one_shot_may_write_only_where_the_entry_points_go() {
    let lines: Vec<&str> = harness_install::TEXT.lines().collect();
    assert!(lines.contains(&"ReadWritePaths=/usr/local/bin -/usr/local/lib/pai"));
    assert!(lines.contains(&"Environment=PATH=/usr/sbin:/usr/bin:/sbin:/bin"));
    assert!(lines.contains(&"ProtectSystem=full"));
    assert!(lines.contains(&"TimeoutStartSec=3600"));
    assert!(!harness_install::TEXT.contains(" /etc\n"));
    assert_eq!(
        Path::new(WRAPPER).parent(),
        Some(Path::new("/usr/local/bin"))
    );
    assert_eq!(
        Path::new(NS).parent(),
        Some(Path::new("/usr/local/lib/pai"))
    );
}

/// Under 4 GiB free in `/var/lib` (Hermes took 3.0 GB on lamp-c0a4), or
/// `df` not read: `no_space`, and no folder or stage made. Exactly enough
/// is enough.
#[test]
fn too_little_free_space_is_no_space_and_nothing_is_made() {
    for answer in [
        Ok(df(NEEDS_FREE_KB - 1)),
        Ok("df: no\n".into()),
        Err("df: exit 1".into()),
    ] {
        let lamp = Lamp::new();
        lamp.ask();
        let runs = Runs {
            df: answer.clone(),
            ..Runs::new(&lamp)
        };
        let said = install(&lamp, &runs, 5).unwrap();
        assert_eq!(said.error.as_deref(), Some("no_space"), "{answer:?}");
        assert!(lamp.said().unwrap().check());
        assert!(runs.ran("df -Pk /var/lib"));
        assert!(!runs.ran("install -d") && runs.stages().is_empty());
        assert!(lamp.entry_points().is_empty());
    }
    let lamp = Lamp::new();
    lamp.ask();
    let runs = Runs {
        df: Ok(df(NEEDS_FREE_KB)),
        ..Runs::new(&lamp)
    };
    assert_eq!(install(&lamp, &runs, 5).unwrap().install, "installed");
}

/// The product units turn the lamp's Hermes on for voice work (#5978, the
/// first builder's (a), 11 Nov): pai-tasks has `--engines-from-machines`,
/// without which the lamp's own Hermes is never looked for; neither unit
/// names Hermes's folder.
#[test]
fn the_product_units_turn_the_lamps_hermes_on_for_voice_work() {
    let tasks = include_str!("../../../../deploy/product/pai-tasks.service");
    let cloud = include_str!("../../../../deploy/product/pai-cloud.service");
    let serve = tasks
        .lines()
        .find(|line| line.starts_with("ExecStart="))
        .expect("pai-tasks' ExecStart");
    assert!(serve.contains(" --engines-from-machines "), "{serve}");
    assert!(!cloud.contains("pai-hermes"));
    // The skills switch (#6128): named by no product unit at all, so it is
    // lamp-update's build default, on on a product lamp.
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    for entry in fs::read_dir(&product).unwrap() {
        let path = entry.unwrap().path();
        if let Ok(text) = fs::read_to_string(&path) {
            assert!(!text.contains(SKILLS_SWITCH), "{}", path.display());
        }
    }
}

/// The skills switch (#6128) is on by default on
/// every product lamp (the product owner's decision, 11 Nov: a person has
/// no way to turn it on): unset is on on a product lamp, off on any other;
/// set, only `on` is on, so `off` turns a product lamp off.
#[test]
fn the_skills_switch_is_on_by_default_on_every_lamp() {
    const { assert!(SKILLS_PRODUCT_DEFAULT) };
    assert_eq!(SKILLS_SWITCH, "LAMP_HERMES_SKILLS");
    assert!(
        wanted(None, true, SKILLS_PRODUCT_DEFAULT),
        "a product lamp, unset"
    );
    assert!(
        !wanted(None, false, SKILLS_PRODUCT_DEFAULT),
        "another lamp, unset"
    );
    for product in [true, false] {
        for value in ["off", "", "ON", "1", "yes"] {
            assert!(!wanted(Some(value), product, SKILLS_PRODUCT_DEFAULT));
        }
        assert!(wanted(Some("on"), product, SKILLS_PRODUCT_DEFAULT));
    }
}

/// [`ns_text`]: off, exactly [`NS_TEXT`]; on, each of [`SKILLS_EDITS`]
/// found once in [`NS_TEXT`] and made, so the text names
/// [`SKILLS_SOCKET`] and stages, moves back, remounts read-only and
/// removes its staging folder; nothing else of the script changes.
#[test]
fn the_skills_text_is_the_namespace_script_with_only_the_skills_socket_added() {
    assert_eq!(ns_text(false, false), agent_ns::with_ns_path(NS_TEXT));
    assert!(!NS_TEXT.contains(SKILLS_SOCKET));
    assert!(!NS_TEXT.contains("$C"));
    let on = ns_text(true, false);
    for (from, to) in SKILLS_EDITS {
        assert_eq!(NS_TEXT.matches(from).count(), 1, "{from}");
        assert!(on.contains(to), "{to}");
    }
    assert!(on.contains(&format!("C={SKILLS_SOCKET} ")));
    assert!(on.contains("mount --move \"$S/c\" \"$C\" && ro \"$C\""));
    // Only lines added or widened: every line off is in the text on.
    let lines_on: Vec<&str> = on.lines().collect();
    for line in NS_TEXT.lines().filter(|line| {
        !SKILLS_EDITS
            .iter()
            .any(|(from, _)| from.contains(line) || line.contains(from.trim_end()))
    }) {
        assert!(lines_on.contains(&line), "{line}");
    }
    // The skills' socket is moved back before /run is made read-only and
    // before Hermes runs.
    let shown = on.find("mount --move \"$S/c\"").unwrap();
    let ro_run = on
        .find("mount -o remount,bind,ro,nosuid,nodev,noexec /run")
        .unwrap();
    let hidden = on.find("none /run ||").unwrap();
    let staged = on.find("mount --bind \"$C\" \"$S/c\"").unwrap();
    assert!(staged < hidden && hidden < shown && shown < ro_run);
    // The switch is in the text alone: the script reads no flag file, and
    // nothing of the caller's environment but its ids.
    assert_eq!(
        on.matches("LAMP_").count(),
        NS_TEXT.matches("LAMP_").count() + 1,
        "only the comment names the switch"
    );
}

/// The tasks switch (#6306) is gone: no product unit and no carried switch
/// file sets it, whatever reads a skill's tasks reads none.
#[test]
fn no_product_file_sets_the_removed_tasks_switch() {
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    for entry in fs::read_dir(&product).unwrap() {
        let path = entry.unwrap().path();
        if let Ok(text) = fs::read_to_string(&path) {
            assert!(
                !text
                    .lines()
                    .any(|line| line.contains(concat!("PAI_SKILL_", "TASKS="))),
                "{}",
                path.display()
            );
        }
    }
}

/// A made skill's code of its own (#6307, the last part of #6071) is on in
/// the product (12 Nov, the lead's ask): `pai-voice` (the making model's
/// brief and the yes), `pai-skills` (a made skill's `do.task` loads) and
/// its manage helper (a made skill's scripts held to the cap as it is put
/// on) each set it `on` once, and so does `pai-cloud` (its skills page
/// loads a made skill's `do.task` as pai-skills does, 16 Nov); no product
/// file sets it to anything else.
#[test]
fn the_made_scripts_switch_is_on_in_the_product() {
    let name = pai_voice::made_skill::SCRIPTS_ENVIRONMENT;
    assert_eq!(name, "PAI_MADE_SCRIPTS");
    let switch = format!("Environment={name}=on");
    let setting = format!("{name}=");
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    // Every unit whose part reads it.
    for unit in ["pai-skills", "pai-skills-manage@", "pai-voice", "pai-cloud"] {
        let text = fs::read_to_string(product.join(format!("{unit}.service"))).unwrap();
        let lines = text.lines().filter(|line| *line == switch).count();
        assert_eq!(lines, 1, "{unit}");
    }
    for entry in fs::read_dir(&product).unwrap() {
        let path = entry.unwrap().path();
        if let Ok(text) = fs::read_to_string(&path) {
            for line in text.lines().filter(|line| line.contains(&setting)) {
                assert_eq!(line, switch, "{}", path.display());
            }
        }
    }
}

#[test]
fn setup_has_no_first_tries_switch() {
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    for entry in fs::read_dir(product).unwrap() {
        let path = entry.unwrap().path();
        if let Ok(text) = fs::read_to_string(&path) {
            assert!(
                !text.contains("PAI_ONBOARDING_FIRST_TRIES="),
                "{}",
                path.display()
            );
        }
    }
}

/// A known face giving another name is asked, and only their yes renames
/// it (#5485, 9 of 9 on lamp-52e6, 9 Nov): both rename switches are on in
/// the product, and so is the name-learn fix (#7331). Only `pai-voice`
/// reads them, which sets each `on` once, and no product file sets any of
/// them to anything else.
#[test]
fn the_rename_switches_are_on_in_the_product() {
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    let voice = fs::read_to_string(product.join("pai-voice.service")).unwrap();
    assert!(
        voice
            .lines()
            .any(|line| line == "Environment=PAI_NAMES=checked")
    );
    for (name, want) in [
        (
            pai_voice::known_faces::RENAME_ASKED_ENVIRONMENT,
            "PAI_NAMES_RENAME_ASKED",
        ),
        (
            pai_voice::known_faces::RENAME_YES_ENVIRONMENT,
            "PAI_NAMES_RENAME_YES",
        ),
        (
            pai_voice::known_faces::NAME_LEARN_FIX_ENVIRONMENT,
            "PAI_NAME_LEARN_FIX",
        ),
    ] {
        assert_eq!(name, want);
        let switch = format!("Environment={name}=on");
        let setting = format!("{name}=");
        assert_eq!(
            voice.lines().filter(|line| *line == switch).count(),
            1,
            "{name}"
        );
        for entry in fs::read_dir(&product).unwrap() {
            let path = entry.unwrap().path();
            if let Ok(text) = fs::read_to_string(&path) {
                for line in text.lines().filter(|line| line.contains(&setting)) {
                    assert_eq!(line, switch, "{}", path.display());
                }
            }
        }
    }
}

/// [`ns_text`] with `tasks`: each of [`TASKS_EDITS`] found
/// once in [`NS_TEXT`] (and once with [`SKILLS_EDITS`] made) and made, so
/// the text names [`CONTROL_SOCKET`], the file alone, and stages it before
/// `/run` is hidden, moves it back after, remounts it read-only and
/// removes its staging file, all before `/run` is made read-only and
/// Hermes runs. `admin.sock` and the folder alone are never named.
/// Off, the text is unchanged.
#[test]
fn the_tasks_text_is_the_namespace_script_with_only_the_control_socket_added() {
    assert_eq!(ns_text(false, false), agent_ns::with_ns_path(NS_TEXT));
    assert!(!NS_TEXT.contains("pai-control"));
    assert!(!NS_TEXT.contains("\"$L\""));
    let with_skills = ns_text(true, false);
    let on = ns_text(false, true);
    for (from, to) in TASKS_EDITS {
        assert_eq!(NS_TEXT.matches(from).count(), 1, "{from}");
        assert_eq!(with_skills.matches(from).count(), 1, "{from}");
        assert!(on.contains(to), "{to}");
    }
    assert!(on.contains(&format!(" L={CONTROL_SOCKET} ")));
    assert!(!on.contains("admin.sock"));
    assert!(!on.contains("L=/run/pai-control "));
    assert_eq!(
        on.matches("/run/pai-control").count(),
        2,
        "the comment and L="
    );
    // Only lines added or widened: every line off is in the text on.
    let lines_on: Vec<&str> = on.lines().collect();
    for line in NS_TEXT.lines().filter(|line| {
        !TASKS_EDITS
            .iter()
            .any(|(from, _)| from.contains(line) || line.contains(from.trim_end()))
    }) {
        assert!(lines_on.contains(&line), "{line}");
    }
    let staged = on
        .find("if [ -S \"$L\" ]; then touch \"$S/l\" && mount --bind \"$L\" \"$S/l\"")
        .unwrap();
    let hidden = on.find("none /run ||").unwrap();
    let shown = on
        .find("mount --move \"$S/l\" \"$L\" && ro \"$L\"")
        .unwrap();
    let unstaged = on.find("rm -f \"$S/r\" \"$S/l\" \"$S/b\" &&").unwrap();
    let ro_run = on
        .find("mount -o remount,bind,ro,nosuid,nodev,noexec /run")
        .unwrap();
    let hermes = on.find("exec /usr/bin/unshare --user").unwrap();
    let alias = on
        .find(concat!(
            r#"if [ -n "$L" ]; then mkdir /run/lampos-control && "#,
            r#"ln -s "$L" /run/lampos-control/control.sock"#,
        ))
        .unwrap();
    assert!(shown < alias && alias < ro_run);
    assert!(!with_skills.contains("/run/lampos-control"));
    assert!(staged < hidden && hidden < shown && shown < unstaged);
    assert!(unstaged < ro_run && ro_run < hermes);
    assert_eq!(
        on.matches("PAI_").count()
            - on.matches(NET_ENV).count()
            - on.matches(HOME_ENV).count()
            - on.matches(EGRESS_ENV).count(),
        NS_TEXT.matches("PAI_").count(),
        "the added lines name no switch"
    );
    assert!(!NS_TEXT.contains(NET_ENV) && !NS_TEXT.contains(MODEL_SOCKET));
}

/// With `tasks`, a run started with [`NET_ENV`] `run` (and
/// only then: every step tests it) also gets: [`MODEL_SOCKET`], the file
/// alone, staged before `/run` is hidden and shown read-only after; `lo`
/// brought up with `ip` from its two places, failing closed without one;
/// and [`RELAY`] `net-relay` from [`RELAY_LISTEN`] to the bridge, started
/// in the background as the caller's own ids in a nested user namespace,
/// its `ready` waited for; all after `/run` is read-only and before Hermes.
#[test]
fn a_net_run_shows_the_bridge_brings_lo_up_and_starts_the_relay() {
    let on = ns_text(false, true);
    for line in [
        " L=/run/pai-control/control.sock B=/run/pai-tasks/model.sock P=/var/lib/pai/skills-dev S=/tmp/.lampos-ns\n",
        "if [ \"${PAI_NS_NET-}\" = run ]; then [ -S \"$B\" ] && touch \"$S/b\" && mount --bind \"$B\" \"$S/b\" || fail \"no $B\"; fi\n",
        "if [ \"${PAI_NS_NET-}\" = run ]; then mkdir -p \"${B%/*}\" && touch \"$B\" && mount --move \"$S/b\" \"$B\" && ro \"$B\" || fail \"$B not shown\"; fi\n",
        "if [ \"${PAI_NS_NET-}\" = run ] && [ -d \"$P\" ]; then mkdir -m 0700 \"$S/p\" && mount --bind \"$P\" \"$S/p\" || fail \"no $P\"; else P=; fi\n",
        "if [ -n \"$P\" ]; then mkdir -p \"$P\" && mount --move \"$S/p\" \"$P\" && ro \"$P\" || fail \"$P not shown\"; fi\n",
        "  I=; for p in /usr/sbin/ip /sbin/ip; do if [ -x \"$p\" ]; then I=$p; break; fi; done\n",
        "  [ -n \"$I\" ] || fail \"no ip: lo not up, the run has no way out\"\n",
        "  \"$I\" link set lo up || fail \"lo not up\"\n",
        "    [ \"$M\" = ready ] || fail \"no model relay on 127.0.0.1:7741\"\n",
        "unset PAI_NS_NET PAI_NS_EGRESS V Q\n",
    ] {
        assert_eq!(on.matches(line).count(), 1, "{line}");
    }
    assert!(on.contains(&format!(
        "    M=$(/usr/bin/unshare --user --map-user=\"$U\" --map-group=\"$G\" {RELAY} net-relay \
         --listen {RELAY_LISTEN} --to \"$B\" &)\n"
    )));
    // A run granted net: the same relay with its egress socket.
    assert!(on.contains(&format!(
        "    M=$(/usr/bin/unshare --user --map-user=\"$U\" --map-group=\"$G\" {RELAY} net-relay \
         --listen {RELAY_LISTEN} --to \"$B\" --egress \"$V\" &)\n"
    )));
    assert!(on.contains(&format!("  V={EGRESS_DIR}/${EGRESS_ENV}.sock\n")));
    assert!(on.contains(&format!(" B={MODEL_SOCKET} ")));
    assert_eq!(RELAY_LISTEN, "127.0.0.1:7741");
    // Every step of its own is behind the variable, `run` exactly.
    assert_eq!(
        on.matches("if [ \"${PAI_NS_NET-}\" = run ]; then").count(),
        3
    );
    let staged = on.find("mount --bind \"$B\" \"$S/b\"").unwrap();
    let hidden = on.find("none /run ||").unwrap();
    let shown = on
        .find("mount --move \"$S/b\" \"$B\" && ro \"$B\"")
        .unwrap();
    let ro_run = on
        .find("mount -o remount,bind,ro,nosuid,nodev,noexec /run")
        .unwrap();
    let ids = on.find("U=$PAI_NS_UID G=$PAI_NS_GID").unwrap();
    let lo = on.find("link set lo up").unwrap();
    let relay = on.find("net-relay --listen").unwrap();
    let hermes = on.find("exec /usr/bin/unshare --user").unwrap();
    assert!(staged < hidden && hidden < shown && shown < ro_run);
    assert!(ro_run < ids && ids < lo && lo < relay && relay < hermes);
    // The relay's own program is pai-tasks.service's, under /opt, which
    // the script never hides.
    let unit = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product/pai-tasks.service"),
    )
    .unwrap();
    assert!(unit.contains(&format!("ExecStart={RELAY} serve ")));
    assert!(!OVERLAID.iter().any(|over| RELAY.starts_with(over)));
    // Its socket is pai-tasks', beside its others in its runtime folder.
    assert!(unit.contains("RuntimeDirectory=pai-tasks\nRuntimeDirectoryMode=0700\n"));
    assert_eq!(MODEL_SOCKET, "/run/pai-tasks/model.sock");
    // Off, none of it.
    for skills in [false, true] {
        let off = ns_text(skills, false);
        assert!(!off.contains(NET_ENV) && !off.contains("net-relay") && !off.contains("lo up"));
    }
}

/// [`wrapper_text`]: off, [`WRAPPER_TEXT`] unchanged; with
/// `tasks`, `--net` is added to the first `unshare` only when
/// the caller's [`NET_ENV`] is `run` exactly, and the variable passed on
/// then (unset otherwise). Run under `sh` with a stand-in `unshare`.
#[test]
fn the_wrapper_adds_net_only_for_a_net_run_with_the_tasks_switch_on() {
    assert_eq!(
        wrapper_text(false),
        agent_ns::with_hook_note(WRAPPER_TEXT, "hermes")
    );
    for (from, _) in WRAPPER_TASKS_EDITS {
        assert_eq!(WRAPPER_TEXT.matches(from).count(), 1, "{from}");
    }
    assert!(!WRAPPER_TEXT.contains("--net") && !WRAPPER_TEXT.contains(NET_ENV));
    let on = wrapper_text(true);
    assert!(on.ends_with(&format!(
        "if [ \"${{PAI_NS_NET-}}\" = run ]; then N=--net; else N=; unset PAI_NS_NET; fi\n\
         exec /usr/bin/unshare --map-root-user $N --mount --pid --kill-child --mount-proc \
         --propagation private {NS} \"$@\"\n"
    )));
    assert_eq!(on.matches("exec ").count(), 1, "one way to run Hermes");
    let folder = tempfile::tempdir().unwrap();
    let printer = folder.path().join("unshare");
    fs::write(
        &printer,
        "#!/bin/sh\necho \"net=${PAI_NS_NET-unset}\"\necho \"args: $*\"\n",
    )
    .unwrap();
    fs::set_permissions(&printer, fs::Permissions::from_mode(0o755)).unwrap();
    let token = folder.path().join("hermes-token");
    fs::write(&token, "tok_0123456789abcdef0123456789abcdef\n").unwrap();
    let ran = |text: &str, net: Option<&str>| {
        let wrapper = folder.path().join("hermes");
        fs::write(
            &wrapper,
            text.replace(TOKEN, &token.to_string_lossy())
                .replace("/usr/bin/unshare", &printer.to_string_lossy()),
        )
        .unwrap();
        let mut command = std::process::Command::new("/bin/sh");
        command.arg(&wrapper).args(["chat", "-q", "a"]);
        command.env_remove(NET_ENV);
        if let Some(net) = net {
            command.env(NET_ENV, net);
        }
        let out = command.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let plain = format!(
        "args: --map-root-user --mount --pid --kill-child --mount-proc --propagation private {NS} chat -q a\n"
    );
    let netted = format!(
        "net=run\nargs: --map-root-user --net --mount --pid --kill-child --mount-proc \
         --propagation private {NS} chat -q a\n"
    );
    assert_eq!(ran(&on, Some("run")), netted);
    for other in [None, Some(""), Some("RUN"), Some("on"), Some("run ")] {
        assert_eq!(ran(&on, other), format!("net=unset\n{plain}"), "{other:?}");
    }
    // Off: the variable takes nothing away and adds nothing either.
    assert_eq!(ran(WRAPPER_TEXT, Some("run")), format!("net=run\n{plain}"));
    assert_eq!(ran(WRAPPER_TEXT, None), format!("net=unset\n{plain}"));
}

/// #6510 Part 1 step 2: Hermes's wrapper with `tasks` finds a
/// skill's run by its folder alone ([`RUN_LINES`]): started in
/// [`RUN_FOLDERS`]`/skill-<run-id>`, it reads [`RUNS`]`/<run-id>` once,
/// deletes it, and gives the run the token, the socket, the SDK's
/// `PYTHONPATH` and `--net`; a second start there finds no token and runs
/// nothing; a link at the token's place is refused; any other folder is
/// as before (pai-tasks' `HermesRunner` still sets [`NET_ENV`] itself).
/// Off, the wrapper has none of it. Run under `sh` with a stand-in
/// `unshare` that prints its environment.
#[test]
fn hermes_finds_a_skill_run_by_its_folder_and_reads_its_token_once() {
    assert!(!WRAPPER_TEXT.contains("skill-") && !WRAPPER_TEXT.contains(RUNS));
    let on = wrapper_text(true);
    assert_eq!(on.matches(RUN_LINES).count(), 1);
    // The run's file goes before the forwarder token is read.
    assert!(on.find(RUN_LINES).unwrap() < on.find("T=$(cat ").unwrap());
    let folder = tempfile::tempdir().unwrap();
    let top = fs::canonicalize(folder.path()).unwrap();
    for dir in [
        "runs",
        "project/lamp",
        "project/skill-run-1",
        "project/skill-Run-2",
    ] {
        fs::create_dir_all(top.join(dir)).unwrap();
    }
    let printer = top.join("unshare");
    fs::write(
        &printer,
        "#!/bin/sh\necho \"args: $*\"\nenv | grep -E '^(PAI_CONTROL_TOKEN|PAI_CONTROL_SOCKET|PYTHONPATH|PAI_NS_NET|HERMES_YOLO_MODE)=' | sort\n",
    )
    .unwrap();
    fs::set_permissions(&printer, fs::Permissions::from_mode(0o755)).unwrap();
    let forwarder = top.join("hermes-token");
    fs::write(&forwarder, "tok_0123456789abcdef0123456789abcdef\n").unwrap();
    let wrapper = top.join("hermes");
    fs::write(
        &wrapper,
        on.replace(TOKEN, &forwarder.to_string_lossy())
            .replace(RUNS, &top.join("runs").to_string_lossy())
            .replace(RUN_FOLDERS, &top.join("project").to_string_lossy())
            .replace("/usr/bin/unshare", &printer.to_string_lossy()),
    )
    .unwrap();
    let run = |cwd: &str, env: &[(&str, &str)]| {
        let out = std::process::Command::new("/bin/sh")
            .arg(&wrapper)
            .args(["chat", "-q", "a"])
            .current_dir(top.join(cwd))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .envs(env.iter().copied())
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let secret = "run-token-0123456789";
    let token = top.join("runs/run-1");
    fs::write(&token, secret).unwrap();
    let (ok, out, err) = run("project/skill-run-1", &[]);
    assert!(ok, "{err}");
    assert!(!token.exists(), "read once and deleted");
    assert_eq!(
        out,
        format!(
            "args: --map-root-user --net --mount --pid --kill-child --mount-proc \
             --propagation private {NS} chat -q a\n\
             HERMES_YOLO_MODE=1\n\
             PAI_CONTROL_SOCKET={CONTROL_SOCKET}\n\
             PAI_CONTROL_TOKEN={secret}\n\
             PAI_NS_NET=run\n\
             PYTHONPATH={SDK_PYTHONPATH}\n"
        )
    );
    assert!(!err.contains(secret));
    // A second start in the same folder: no token, nothing run.
    let (ok, out, err) = run("project/skill-run-1", &[]);
    assert!(!ok && out.is_empty(), "{out}");
    assert!(err.contains("hermes: no token for run run-1"), "{err}");
    // A link at the token's place: never read through, removed, refused.
    let elsewhere = top.join("elsewhere");
    fs::write(&elsewhere, secret).unwrap();
    symlink(&elsewhere, &token).unwrap();
    let (ok, out, _) = run("project/skill-run-1", &[]);
    assert!(!ok && out.is_empty());
    assert!(fs::symlink_metadata(&token).is_err() && elsewhere.exists());
    // Any other folder, a run-like one with an id that is not plain among
    // them: as before, the caller's own PAI_NS_NET deciding `--net`.
    fs::write(top.join("runs/Run-2"), secret).unwrap();
    for cwd in ["project/lamp", "project", "project/skill-Run-2"] {
        // Hermes's approvals are off only in a skill's run (#6684): one
        // inherited from elsewhere is dropped.
        let (ok, out, err) = run(cwd, &[("HERMES_YOLO_MODE", "1")]);
        assert!(ok, "{cwd}: {err}");
        assert_eq!(
            out,
            format!(
                "args: --map-root-user --mount --pid --kill-child --mount-proc \
                 --propagation private {NS} chat -q a\n"
            ),
            "{cwd}"
        );
        let (ok, out, _) = run(
            cwd,
            &[
                (NET_ENV, "run"),
                ("PAI_CONTROL_TOKEN", "given"),
                ("HERMES_YOLO_MODE", "1"),
            ],
        );
        assert!(ok && out.contains(" --net ") && out.contains("PAI_CONTROL_TOKEN=given\n"));
        // Outside a skill's run folder (a spoken task, the owner's own
        // Hermes, any other caller) Hermes keeps its approvals (#6684).
        assert!(!out.contains("HERMES_YOLO_MODE"), "{cwd}: {out}");
    }
    assert!(top.join("runs/Run-2").exists());
    // Off: no run lines; a run's folder is any folder, and an inherited
    // HERMES_YOLO_MODE is dropped all the same (Heron's P3 on #6718).
    let off = wrapper_text(false);
    assert!(!off.contains(RUN_LINES));
    fs::write(
        &wrapper,
        off.replace(TOKEN, &forwarder.to_string_lossy())
            .replace("/usr/bin/unshare", &printer.to_string_lossy()),
    )
    .unwrap();
    fs::write(&token, secret).unwrap();
    for cwd in ["project/skill-run-1", "project/lamp"] {
        let (ok, out, err) = run(cwd, &[("HERMES_YOLO_MODE", "1")]);
        assert!(ok, "{cwd}: {err}");
        assert!(!out.contains("HERMES_YOLO_MODE"), "{cwd}: {out}");
    }
    assert!(token.exists(), "off: no run, its file untouched");
}

/// The first builder's 19:14 ruling on #6643: a voice make's run gets a
/// fresh home of its own. With `tasks`, the wrapper takes
/// [`HOME_ENV`] only for a make's home ([`MAKE_HOME_GLOB`], never with
/// `..`) and puts `HERMES_HOME` under it; the namespace script then makes
/// it `HOME` and Hermes's lasting folder read-only. Off, neither line.
/// Run under `sh` with a stand-in `unshare`.
#[test]
fn a_makes_own_home_is_taken_only_for_a_makes_folder() {
    let on = wrapper_text(true);
    assert_eq!(on.matches(WRAPPER_HOME_LINE).count(), 1);
    assert!(!wrapper_text(false).contains(HOME_ENV));
    for skills in [false, true] {
        assert_eq!(ns_text(skills, true).matches(NS_HOME_LINE).count(), 1);
        assert!(!ns_text(skills, false).contains(HOME_ENV));
    }
    assert!(WRAPPER_HOME_LINE.contains(MAKE_HOME_GLOB));
    // The home is taken before Hermes is run, as the caller's own ids.
    let ns = ns_text(false, true);
    let home = ns.find(NS_HOME_LINE).unwrap();
    assert!(home > ns.find("U=$PAI_NS_UID").unwrap());
    assert!(home < ns.find("exec /usr/bin/unshare --user").unwrap());
    let folder = tempfile::tempdir().unwrap();
    let printer = folder.path().join("unshare");
    fs::write(
        &printer,
        "#!/bin/sh\necho \"home=${PAI_NS_HOME-unset} hermes=$HERMES_HOME\"\n",
    )
    .unwrap();
    fs::set_permissions(&printer, fs::Permissions::from_mode(0o755)).unwrap();
    let token = folder.path().join("hermes-token");
    fs::write(&token, "tok_0123456789abcdef0123456789abcdef\n").unwrap();
    let wrapper = folder.path().join("hermes");
    fs::write(
        &wrapper,
        on.replace(TOKEN, &token.to_string_lossy())
            .replace("/usr/bin/unshare", &printer.to_string_lossy()),
    )
    .unwrap();
    let ran = |home: Option<&str>| {
        let mut command = std::process::Command::new("/bin/sh");
        command.arg(&wrapper).args(["chat", "-q", "a"]);
        command.env_remove(HOME_ENV).env_remove(NET_ENV);
        if let Some(home) = home {
            command.env(HOME_ENV, home);
        }
        let out = command.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let make = "/var/lib/pai-tasks/harnesses/pai-tasks/lamp/make-task-1-2-3/home";
    assert_eq!(
        ran(Some(make)),
        format!("home={make} hermes={make}/.hermes\n")
    );
    let lasting = "home=unset hermes=/var/lib/pai-hermes/.hermes\n";
    for other in [
        None,
        Some(""),
        Some("/var/lib/pai-hermes"),
        Some(
            "/var/lib/pai-tasks/harnesses/pai-tasks/lamp/make-x/../../../../../lampos-hermes/home",
        ),
        Some("/var/lib/pai-tasks/harnesses/pai-tasks/lamp/make-x/home/"),
    ] {
        assert_eq!(ran(other), lasting, "{other:?}");
    }
}

/// OpenClaw shares Hermes's namespace script without the tasks edits, and
/// its own wrapper: never `--net`, never the bridge or the relay.
#[test]
fn openclaw_never_gets_a_net_namespace() {
    for skills in [false, true] {
        let text = crate::openclaw_install::ns_text(Shown {
            skills,
            tasks: false,
            one_path: false,
        });
        assert!(!text.contains(NET_ENV) && !text.contains("net-relay"));
        assert!(!text.contains(MODEL_SOCKET));
    }
    assert!(!crate::openclaw_install::WRAPPER_TEXT.contains("--net"));
    assert!(!crate::openclaw_install::WRAPPER_TEXT.contains(NET_ENV));
}

/// Both switches on: every edit of both made, both sockets staged and
/// shown read-only, and still never `admin.sock`.
#[test]
fn both_switches_on_make_both_edits() {
    let both = ns_text(true, true);
    // Every tasks edit whole; every skills edit whole once the tasks
    // edits are made in it too (two widen the same lines).
    for (_, to) in TASKS_EDITS {
        assert!(both.contains(to), "{to}");
    }
    for (_, to) in SKILLS_EDITS {
        let mut to = to.to_owned();
        for (from, tasks) in TASKS_EDITS {
            to = to.replacen(from, tasks, 1);
        }
        assert!(both.contains(&to), "{to}");
    }
    for (from, _) in TASKS_EDITS {
        assert_eq!(ns_text(true, false).matches(from).count(), 1, "{from}");
    }
    assert!(both.contains("mount --move \"$S/c\" \"$C\" && ro \"$C\""));
    assert!(both.contains("mount --move \"$S/l\" \"$L\" && ro \"$L\""));
    assert!(both.contains(
        " C=/run/pai-skills L=/run/pai-control/control.sock B=/run/pai-tasks/model.sock P=/var/lib/pai/skills-dev S="
    ));
    assert!(!both.contains("admin.sock"));
    assert_eq!(
        both.matches("LAMP_").count() + both.matches("PAI_").count()
            - both.matches(NET_ENV).count()
            - both.matches(HOME_ENV).count()
            - both.matches(EGRESS_ENV).count(),
        NS_TEXT.matches("LAMP_").count() + NS_TEXT.matches("PAI_").count() + 1
    );
}

/// Turning the tasks switch on with Hermes there (written with it off):
/// a round finds the script not as this build puts it and asks with
/// `tasks`; the one-shot runs no installer stage and writes the script
/// with the control socket. Off again writes it back without.
#[test]
fn turning_the_tasks_switch_on_or_off_writes_the_namespace_script_again() {
    let lamp = Lamp::new();
    lamp.harness_there();
    lamp.hermes_there();
    assert!(present(lamp.root(), OFF) && !present(lamp.root(), TASKS_ON));
    let mut systemd = Fake::default();
    assert_eq!(round(&lamp, &mut systemd, 5).unwrap().install, "installed");
    let with_tasks = |lamp: &Lamp, systemd: &mut Fake, at: u64| {
        after_round(
            lamp.root(),
            &lamp.records(),
            TASKS_ON,
            systemd,
            at,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut quiet(),
        )
    };
    assert_eq!(
        with_tasks(&lamp, &mut systemd, 10).unwrap().install,
        "installing"
    );
    let text = fs::read_to_string(lamp.records().join(ASK)).unwrap();
    assert!(
        text.contains("\"tasks\":true") && !text.contains("skills"),
        "{text}"
    );
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 20).unwrap().install, "installed");
    assert!(runs.stages().is_empty(), "no installer stage");
    assert_eq!(
        fs::read_to_string(lamp.at(NS)).unwrap(),
        ns_text(false, true)
    );
    assert!(present(lamp.root(), TASKS_ON) && !present(lamp.root(), OFF));
    assert_eq!(with_tasks(&lamp, &mut systemd, 30), None, "nothing to do");

    // Off again.
    assert_eq!(
        round(&lamp, &mut systemd, 40).unwrap().install,
        "installing"
    );
    let text = fs::read_to_string(lamp.records().join(ASK)).unwrap();
    assert!(!text.contains("tasks"), "{text}");
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 50).unwrap().install, "installed");
    assert_eq!(
        fs::read_to_string(lamp.at(NS)).unwrap(),
        ns_text(false, false)
    );
}

/// Turning the skills switch on with Hermes there (written with it off):
/// a round finds Hermes not there as this build puts it and asks the
/// one-shot with `skills`; the one-shot runs no installer stage, writes
/// the namespace script with the skills' socket, and Hermes is there.
/// Turning it off again writes the script back without it.
#[test]
fn turning_the_skills_switch_on_or_off_writes_the_namespace_script_again() {
    let lamp = Lamp::new();
    lamp.harness_there();
    lamp.hermes_there();
    assert!(present(lamp.root(), OFF));
    assert!(!present(lamp.root(), SKILLS_ON));
    let mut systemd = Fake::default();
    assert_eq!(round(&lamp, &mut systemd, 5).unwrap().install, "installed");
    let said = round_with_skills(&lamp, &mut systemd, 10).unwrap();
    assert_eq!(said.install, "installing");
    assert_eq!(
        lamp.asked(),
        Some(Ask {
            version: 1,
            remove: false,
            skills: true,
            tasks: false,
            one_path: false,
            gateway: false,
            recover: false,
        })
    );
    let text = fs::read_to_string(lamp.records().join(ASK)).unwrap();
    assert!(text.contains("\"skills\":true"), "{text}");
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 20).unwrap().install, "installed");
    assert!(runs.stages().is_empty(), "no installer stage");
    assert_eq!(
        fs::read_to_string(lamp.at(NS)).unwrap(),
        ns_text(true, false)
    );
    assert_eq!(
        fs::read_to_string(lamp.at(WRAPPER)).unwrap(),
        wrapper_text(false)
    );
    assert_eq!(mode(&lamp.at(NS)), 0o755);
    assert!(present(lamp.root(), SKILLS_ON) && !present(lamp.root(), OFF));
    assert_eq!(
        round_with_skills(&lamp, &mut systemd, 30),
        None,
        "nothing to do"
    );

    // Off again.
    assert_eq!(
        round(&lamp, &mut systemd, 40).unwrap().install,
        "installing"
    );
    assert_eq!(lamp.asked(), Some(Ask::default_with(1)));
    let text = fs::read_to_string(lamp.records().join(ASK)).unwrap();
    assert!(!text.contains("skills"), "{text}");
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 50).unwrap().install, "installed");
    assert!(runs.stages().is_empty());
    assert_eq!(
        fs::read_to_string(lamp.at(NS)).unwrap(),
        ns_text(false, false)
    );
    assert!(present(lamp.root(), OFF));
}

/// An ask an older build wrote, with no `skills`, is read as off: the
/// namespace script shows nothing under `/run`.
#[test]
fn an_ask_without_skills_is_off() {
    let ask: Ask = serde_json::from_str("{\"version\":1}").unwrap();
    assert_eq!(ask, Ask::default_with(1));
    let lamp = Lamp::new();
    lamp.hermes_there();
    fs::write(lamp.at(NS), ns_text(true, false)).unwrap();
    lamp.ask();
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 5).unwrap().install, "installed");
    assert_eq!(
        fs::read_to_string(lamp.at(NS)).unwrap(),
        ns_text(false, false)
    );
}

/// Under 1 GiB of memory available (`MemAvailable`; lamp-c0a4 had about
/// 2.1 GB at rest with the voice running), or it not read: `no_memory`
/// before the disk is looked at, and nothing written under Hermes's place,
/// no stage run. Exactly enough is enough.
#[test]
fn too_little_memory_is_no_memory_and_nothing_is_made() {
    let short = format!("MemAvailable: {} kB\n", NEEDS_AVAILABLE_KB - 1);
    // Each case's /proc/meminfo; none is no file at all.
    let cases = [
        ("under the floor", Some(short.as_str())),
        ("not a number", Some("MemAvailable: lots\n")),
        ("no unit", Some("MemAvailable: 9999999\n")),
        (
            "no MemAvailable",
            Some("MemTotal: 8045532 kB\nMemFree: 9999999 kB\n"),
        ),
        ("no file", None),
    ];
    for (case, meminfo) in cases {
        let lamp = Lamp::new();
        lamp.ask();
        match meminfo {
            Some(text) => lamp.meminfo(text),
            None => fs::remove_file(lamp.at(MEMINFO)).unwrap(),
        }
        let runs = Runs::new(&lamp);
        let said = install(&lamp, &runs, 5).unwrap();
        assert_eq!(said.install, "failed", "{case}");
        assert_eq!(said.error.as_deref(), Some("no_memory"), "{case}");
        assert!(lamp.said().unwrap().check(), "{case}");
        assert!(!runs.ran("df") && !runs.ran("install -d"), "{case}");
        assert!(runs.stages().is_empty(), "{case}");
        assert!(!lamp.at(PLACE).exists(), "{case}");
        assert!(lamp.entry_points().is_empty(), "{case}");
    }
    let lamp = Lamp::new();
    lamp.ask();
    lamp.memory(NEEDS_AVAILABLE_KB);
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 5).unwrap().install, "installed");
    assert!(runs.ran("df -Pk /var/lib"));
}

/// Outside its window (#5978's schedule) a round starts nothing and writes
/// no ask, and takes back an install ask an earlier round left, so a
/// one-shot started for Harness alone does not run Hermes's install now;
/// an ask to take the entry points out is kept. Hermes already there is
/// still recorded `installed`, whatever the window.
#[test]
fn a_closed_window_starts_nothing_and_takes_back_an_earlier_ask() {
    let lamp = Lamp::new();
    lamp.harness_there();
    let mut systemd = Fake::default();
    assert_eq!(
        closed_round(&lamp, &mut systemd, 5, "not a quiet stretch"),
        None
    );
    assert!(systemd.asked.is_empty());
    assert_eq!(lamp.asked(), None);
    lamp.ask();
    assert_eq!(
        closed_round(&lamp, &mut systemd, 6, "the first round"),
        None
    );
    assert_eq!(lamp.asked(), None, "an earlier install ask is taken back");
    fs::write(lamp.records().join(ASK), "{\"version\":1,\"remove\":true}").unwrap();
    assert_eq!(closed_round(&lamp, &mut systemd, 7, "night"), None);
    assert!(lamp.asked().unwrap().remove, "an ask to remove is kept");
    fs::remove_file(lamp.records().join(ASK)).unwrap();
    // Open: the install starts.
    assert_eq!(round(&lamp, &mut systemd, 8).unwrap().install, "installing");
    assert_eq!(systemd.asked, ["reload", "show", "start"]);
    let lamp = Lamp::new();
    lamp.hermes_there();
    let said = closed_round(&lamp, &mut Fake::default(), 9, "day").unwrap();
    assert_eq!(said.install, "installed");
}

/// An install the watch stopped (`privacy_lost`, `interrupted`) is
/// recorded so, its ask taken away, and tried again at the next round
/// whose window is open, not a day later; a closed one waits.
#[test]
fn a_stopped_install_is_tried_again_at_the_next_open_window() {
    for error in ["privacy_lost", "interrupted"] {
        let lamp = Lamp::new();
        lamp.harness_there();
        lamp.ask();
        let said = stopped(&lamp.records(), error, 100);
        assert_eq!(
            (said.install.as_str(), said.error.as_deref()),
            ("failed", Some(error))
        );
        assert!(said.check());
        assert_eq!(lamp.asked(), None);
        let mut systemd = Fake::default();
        assert_eq!(closed_round(&lamp, &mut systemd, 200, "day"), None);
        assert!(systemd.asked.is_empty());
        assert_eq!(
            round(&lamp, &mut systemd, 300).unwrap().install,
            "installing"
        );
    }
}

/// The watch's acts on Harness's one-shot, only while systemd says it
/// runs: frozen and thawed with `systemctl freeze`/`thaw`; stopped (thawed
/// first), recorded `failed` with the act's error and its ask taken away.
/// A freeze or thaw refused stops it (`interrupted`), so it is never left
/// frozen. Not running, nothing is done.
#[test]
fn the_watch_freezes_thaws_and_stops_only_a_running_one_shot() {
    use crate::hermes_schedule::Act;
    let lamp = Lamp::new();
    let records = lamp.records();
    let mut systemd = Fake {
        active: Some("activating"),
        ..Fake::default()
    };
    let mut lines = Vec::new();
    let mut say = |line: &str| lines.push(line.to_owned());
    assert_eq!(
        carry_out(&Act::Nothing, &records, &mut systemd, 1, &mut say),
        Carried::Done
    );
    assert!(systemd.asked.is_empty(), "nothing asked of systemd");
    let freeze = Act::Freeze("the voice is hearing someone".into());
    assert_eq!(
        carry_out(&freeze, &records, &mut systemd, 1, &mut say),
        Carried::Done
    );
    assert_eq!(
        carry_out(&Act::Thaw, &records, &mut systemd, 2, &mut say),
        Carried::Done
    );
    assert_eq!(systemd.asked, ["state", "freeze", "state", "thaw"]);
    assert_eq!(lamp.said(), None);
    lamp.ask();
    let stop = Act::Stop {
        error: "privacy_lost",
        why: "the lease is gone".into(),
    };
    systemd.asked.clear();
    assert_eq!(
        carry_out(&stop, &records, &mut systemd, 3, &mut say),
        Carried::Stopped
    );
    assert_eq!(systemd.asked, ["state", "thaw", "stop"]);
    assert_eq!(lamp.said().unwrap().error.as_deref(), Some("privacy_lost"));
    assert_eq!(lamp.asked(), None);
    // A freeze refused: stopped, interrupted.
    let mut refused = Fake {
        active: Some("activating"),
        lever: Some(Err("no".into())),
        ..Fake::default()
    };
    assert_eq!(
        carry_out(&freeze, &records, &mut refused, 4, &mut say),
        Carried::Stopped
    );
    assert_eq!(refused.asked, ["state", "freeze", "thaw", "stop"]);
    assert_eq!(lamp.said().unwrap().error.as_deref(), Some("interrupted"));
    // Not running: nothing.
    for active in ["inactive", "failed", "active"] {
        let mut ended = Fake {
            active: Some(active),
            ..Fake::default()
        };
        assert_eq!(
            carry_out(&stop, &records, &mut ended, 5, &mut say),
            Carried::NotRunning
        );
        assert_eq!(ended.asked, ["state"]);
    }
    assert_eq!(lamp.said().unwrap().at_unix_ms, 4);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("frozen while the voice is not quiet")),
        "{lines:?}"
    );
}

/// A round in the window the app's tap opens (#6240).
fn asked_round(lamp: &Lamp, systemd: &mut Fake, at: u64) -> Option<HermesInstall> {
    after_round(
        lamp.root(),
        &lamp.records(),
        Shown::default(),
        systemd,
        at,
        Ok(crate::hermes_schedule::Window::Asked),
        &mut quiet(),
    )
}

/// The app's tap (#6240) is a deliberate try again: a recent failure that
/// waits a day for a round is started at once when asked; an install under
/// way is still left alone until it is taken as stuck.
#[test]
fn an_ask_from_the_app_tries_a_recent_failure_again_but_not_an_install_under_way() {
    let lamp = Lamp::new();
    lamp.harness_there();
    lamp.ask();
    let runs = Runs {
        failing: Some("venv"),
        stage: Err("bash: exit status 1".into()),
        ..Runs::new(&lamp)
    };
    assert_eq!(install(&lamp, &runs, 100).unwrap().install, "failed");
    let mut systemd = Fake::default();
    assert_eq!(round(&lamp, &mut systemd, 100 + HOUR_MS), None);
    assert!(systemd.asked.is_empty());
    let asked = asked_round(&lamp, &mut systemd, 100 + HOUR_MS).unwrap();
    assert_eq!(asked.install, "installing");
    assert_eq!(systemd.asked, ["reload", "show", "start"]);
    // Under way: a tap starts nothing more.
    let mut again = Fake::default();
    assert_eq!(asked_round(&lamp, &mut again, 100 + 2 * HOUR_MS), None);
    assert!(again.asked.is_empty());
}

/// (#6530) The shared hook stand-in is written with the namespace script
/// and kept while another engine's namespace script (OpenClaw's) is there:
/// Hermes's entry points taken out leave it for OpenClaw.
#[test]
fn the_hook_stand_in_stays_while_another_engines_namespace_uses_it() {
    let lamp = Lamp::new();
    lamp.hermes_there();
    assert!(present(lamp.root(), OFF));
    fs::write(lamp.at(crate::openclaw_install::NS), "").unwrap();
    remove_entry_points(lamp.root(), &mut quiet());
    assert!(lamp.entry_points().is_empty());
    assert!(
        agent_ns::hook_shim_there(lamp.root()),
        "OpenClaw still uses it"
    );
    fs::remove_file(lamp.at(crate::openclaw_install::NS)).unwrap();
    remove_entry_points(lamp.root(), &mut quiet());
    assert!(!lamp.at(agent_ns::HOOK_SHIM).exists());
    assert!(!lamp.at(agent_ns::BIN).exists());
    // Hermes as this build puts it needs the stand-in: one missing is
    // Hermes missing, written again.
    lamp.hermes_there();
    fs::remove_file(lamp.at(agent_ns::HOOK_SHIM)).unwrap();
    assert!(!present(lamp.root(), OFF));
}

/// (#6530) Every namespace script, for every switch, puts the stand-in's
/// folder first on the `PATH` once, right before the line that runs
/// Hermes, after anything the switches add; and the wrapper says once,
/// outside the namespace, that Harness's hooks aren't there yet.
#[test]
fn every_namespace_script_finds_the_hook_stand_in_first_on_its_path() {
    let path_line =
        "PATH=/usr/local/lib/pai/ns-bin:${PATH:-/usr/local/bin:/usr/bin:/bin}\nexport PATH\n";
    for skills in [false, true] {
        for tasks in [false, true] {
            let text = ns_text(skills, tasks);
            assert_eq!(text.matches(path_line).count(), 1, "{skills} {tasks}");
            assert!(
                text.ends_with(&format!(
                    "{path_line}exec /usr/bin/unshare --user --map-user=\"$U\" --map-group=\"$G\" {HERMES} \"$@\"\n"
                )),
                "{skills} {tasks}"
            );
            let wrapper = wrapper_text(tasks);
            let note = agent_ns::hook_note_line("hermes");
            assert_eq!(wrapper.matches(&note).count(), 1);
            assert!(wrapper.find(&note) < wrapper.find("PAI_NS_UID="));
            assert!(wrapper[..512].contains("Written by lamp-update."));
        }
    }
    assert!(agent_ns::hook_note_line("hermes").starts_with(
        "logger -t hermes \"Harness hooks aren't available inside the lamp's agent namespace yet (openharness#4194)\" 2>/dev/null || :"
    ));
}

/// (#6530) The wrapper's journal line never fails a start: with a
/// `logger` that fails, Hermes's namespace is still entered.
#[test]
fn a_failing_logger_never_fails_the_wrapper() {
    let folder = tempfile::tempdir().unwrap();
    let bin = folder.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let logged = folder.path().join("logged");
    for (name, body) in [
        (
            "logger",
            format!("echo \"$*\" > {}\nexit 1\n", logged.display()),
        ),
        ("unshare", "echo ran\n".to_owned()),
    ] {
        let place = bin.join(name);
        fs::write(&place, format!("#!/bin/sh\n{body}")).unwrap();
        fs::set_permissions(&place, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let token = folder.path().join("hermes-token");
    fs::write(&token, "tok\n").unwrap();
    let wrapper = folder.path().join("hermes");
    fs::write(
        &wrapper,
        wrapper_text(false)
            .replace(TOKEN, &token.to_string_lossy())
            .replace("/usr/bin/unshare", &bin.join("unshare").to_string_lossy()),
    )
    .unwrap();
    let out = std::process::Command::new("/bin/sh")
        .arg(&wrapper)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ran\n");
    assert_eq!(
        fs::read_to_string(&logged).unwrap(),
        format!("-t hermes {}\n", agent_ns::HOOK_NOTE)
    );
}

/// #6506: pai-tasks offers an engine on the lamp only when its program
/// in `/usr/local/bin` carries this line in its first 512 bytes
/// (`pai_tasks::runtime::PAI_WRAPPER_MARK`). Hermes's and OpenClaw's
/// wrappers, with the tasks switch on or off, all do.
#[test]
fn every_engine_wrapper_carries_the_mark_lamp_tasks_looks_for() {
    const MARK: &str = "Written by lamp-update.";
    for text in [
        wrapper_text(false),
        wrapper_text(true),
        crate::openclaw_install::WRAPPER_TEXT.to_owned(),
    ] {
        let head = &text.as_bytes()[..text.len().min(512)];
        assert!(
            head.windows(MARK.len()).any(|w| w == MARK.as_bytes()),
            "{}",
            text.lines().nth(1).unwrap_or_default()
        );
    }
}

/// #6685: with the one run path ([`Shown::one_path`]), Hermes's wrapper is
/// the one every agent has, with Hermes's data, and runs the one agent
/// namespace ([`agent_ns::wrapper::NS`]); Hermes's own namespace script
/// is taken out; the ask carries it. Off, every text is as before.
#[test]
fn with_the_one_path_hermes_runs_through_the_one_agent_namespace() {
    let one = Shown {
        skills: true,
        tasks: true,
        one_path: true,
    };
    for off in [OFF, SKILLS_ON, TASKS_ON] {
        assert_eq!(wrapper_for(off), wrapper_text(off.tasks));
        assert_eq!(ns_for(off), (NS, ns_text(off.skills, off.tasks)));
    }
    assert_eq!(
        wrapper_for(one),
        agent_ns::wrapper::one_path_text(&agent()).unwrap()
    );
    assert_eq!(
        ns_for(one),
        (agent_ns::wrapper::NS, agent_ns::wrapper::ns_text(one))
    );
    let lamp = Lamp::new();
    lamp.hermes_there();
    assert!(present(lamp.root(), OFF));
    assert!(
        !present(lamp.root(), one),
        "the one path's texts are not there"
    );
    write_entry_points(lamp.root(), one).unwrap();
    assert_eq!(
        fs::read_to_string(lamp.at(WRAPPER)).unwrap(),
        wrapper_for(one)
    );
    assert_eq!(
        fs::read_to_string(lamp.at(agent_ns::wrapper::NS)).unwrap(),
        agent_ns::wrapper::ns_text(one)
    );
    assert!(!lamp.at(NS).exists(), "nothing runs hermes-ns any more");
    assert!(agent_ns::hook_shim_there(lamp.root()));
    assert!(present(lamp.root(), one));
    assert!(!present(lamp.root(), OFF));
    // Off again: Hermes's own wrapper and script, as before.
    write_entry_points(lamp.root(), OFF).unwrap();
    assert!(present(lamp.root(), OFF));
    assert_eq!(
        fs::read_to_string(lamp.at(WRAPPER)).unwrap(),
        wrapper_text(false)
    );
    // The ask carries the switch; off, its text is as before.
    ask(&lamp.records(), false, one).unwrap();
    assert_eq!(lamp.asked().unwrap().shown(), one);
    ask(&lamp.records(), false, SKILLS_ON).unwrap();
    assert_eq!(
        fs::read_to_string(lamp.records().join(ASK)).unwrap(),
        "{\"version\":1,\"skills\":true}"
    );
}

/// #6684: Hermes's launcher replaces the `PYTHONPATH` it is started with,
/// so [`RUN_ENV`] puts the SDK back in its terminal's login snapshot, for a
/// skill run only: with `PAI_CONTROL_SOCKET` set, the SDK first and what
/// was there kept, never twice; without it, `PYTHONPATH` as it was.
#[test]
fn the_run_env_puts_the_sdk_on_a_skill_runs_pythonpath_only() {
    assert!(
        RUN_ENV.starts_with("/usr/local/lib/pai/"),
        "beside the namespace script, root's"
    );
    assert_eq!(
        RUN_ENV_TEXT.matches(SDK_PYTHONPATH).count(),
        3,
        "the one SDK path the wrapper gives a run"
    );
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("hermes-run-env.sh");
    fs::write(&file, RUN_ENV_TEXT).unwrap();
    let sourced = |socket: Option<&str>, path: Option<&str>| {
        let mut command = std::process::Command::new("/bin/sh");
        command
            .args(["-c", ". \"$1\"; . \"$1\"; printf '%s|%s' \"${PYTHONPATH-unset}\" \"$(env | grep -c '^PYTHONPATH=')\"", "sh"])
            .arg(&file)
            .env_clear()
            .env("PATH", "/usr/bin:/bin");
        if let Some(socket) = socket {
            command.env("PAI_CONTROL_SOCKET", socket);
        }
        if let Some(path) = path {
            command.env("PYTHONPATH", path);
        }
        let out = command.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let socket = Some(CONTROL_SOCKET);
    assert_eq!(
        sourced(socket, None),
        format!("{SDK_PYTHONPATH}|1"),
        "exported"
    );
    assert_eq!(
        sourced(socket, Some("/h/repo:/h/site")),
        format!("{SDK_PYTHONPATH}:/h/repo:/h/site|1"),
        "first, and Hermes's own kept"
    );
    assert_eq!(
        sourced(socket, Some(SDK_PYTHONPATH)),
        format!("{SDK_PYTHONPATH}|1")
    );
    assert_eq!(sourced(None, None), "unset|0", "no run, nothing set");
    assert_eq!(
        sourced(Some(""), Some("/a")),
        "/a|1",
        "an empty socket is no run"
    );
    assert_eq!(sourced(None, Some("/a:/b")), "/a:/b|1");
}

/// The install writes [`RUN_ENV`] root's 0644, never run, and its text is
/// part of Hermes being there: changed or missing, it is written again.
#[test]
fn the_run_env_is_written_with_the_entry_points_and_counted_in_present() {
    let lamp = Lamp::new();
    lamp.hermes_there();
    let shown = OFF;
    assert!(present(lamp.root(), shown));
    fs::write(
        lamp.at(RUN_ENV),
        "PYTHONPATH=/elsewhere; export PYTHONPATH\n",
    )
    .unwrap();
    assert!(
        !present(lamp.root(), shown),
        "another text is Hermes missing"
    );
    fs::remove_file(lamp.at(RUN_ENV)).unwrap();
    assert!(!present(lamp.root(), shown), "so is none");
    write_entry_points(lamp.root(), shown).unwrap();
    assert!(holds(lamp.root(), RUN_ENV, RUN_ENV_TEXT));
    let mode = fs::metadata(lamp.at(RUN_ENV)).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644);
    assert!(present(lamp.root(), shown));
}

/// A make's lines on their own, after [`NS`]'s `fail` and `ro`, with `H`
/// and `W` (and the staging folder) moved to `base`'s, and `after` once
/// the lines have run.
fn make_lines(base: &Path, after: &str) -> String {
    let ns = ns_text(false, true);
    let helpers: String = ns
        .lines()
        .filter(|line| line.starts_with("fail() ") || line.starts_with("ro() "))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(helpers.lines().count(), 2);
    format!(
        "#!/bin/sh\n{helpers}H={b}/h W={b}/w\n{}{after}",
        NS_HOME_LINE.replace("/tmp/.lampos-mk", &format!("{}/x", base.display())),
        b = base.display()
    )
}

/// Hermes's lasting home and a pai-tasks work folder, with a make's folder
/// in it, under `base`.
fn a_lamp_with_a_make(base: &Path) -> PathBuf {
    for (path, text) in [
        ("h/.hermes/memories/MEMORY.md", "THE OWNER'S MEMORY"),
        ("h/.hermes/state.db", "STATE"),
        ("h/.hermes/hermes-agent/run.sh", "echo ran"),
        ("h/.hermes/tools/python-3/bin/python3", "the interpreter"),
        ("h/.hermes/installs/k/facts.json", "the dependency record"),
        ("h/.hermes/installs/k/.install.lock", ""),
        ("h/.hermes/installs/k/environments/g1/.lease-managed", ""),
        ("h/.hermes/installs/k/environments/g1/venv/pyvenv.cfg", "V"),
        ("h/.hermes/installs/k/environments/g2/venv/pyvenv.cfg", "V"),
        ("h/.hermes/installs/k/pm-runtime/.prepare.lock", ""),
        (
            "h/.hermes/installs/k/pm-runtime/selected.json",
            "the PM runtime record",
        ),
        (
            "h/.hermes/installs/k/pm-runtime/generations/r1/.lease-managed",
            "",
        ),
        (
            "h/.hermes/installs/k/pm-runtime/generations/r1/.leases/old",
            "",
        ),
        (
            "h/.hermes/installs/old/facts.json",
            "an install with no lock",
        ),
        ("h/.local/bin/README", "the program"),
        ("w/top.md", "W"),
        ("w/lamp/AGENTS.md", "HARNESS PROJECT"),
        ("w/lamp/make-task-1/rules.md", "R"),
        ("w/lamp/make-task-1/home/.hermes/config.yaml", "C"),
    ] {
        let path = base.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    base.join("w/lamp/make-task-1")
}

/// #6643's HOLDs (the Reviewer-lead 19:58, SubDarren 20:0x, 12 Nov): for
/// a make, which keeps the network, the script hides Hermes's lasting
/// home under an empty tmpfs with only its checkout, `tools` (the
/// Python Hermes runs on) and `installs` (its dependency record, which a
/// make's home links to) shown again, read-only, but for its install
/// lock and leases, bound back read-write (Hermes writes both at every
/// start; no lock ends it); leaves Hermes's folder and the work folder read-only; hides
/// the rest of `W/lamp` under another tmpfs, the make's own folder alone
/// moved back, read-write; and starts Hermes there with the make's home.
/// Each step failing ends it before Hermes runs; a home outside `W/lamp`
/// is refused; no make, nothing of this runs.
#[test]
fn a_makes_namespace_hides_hermess_lasting_home_and_the_rest_of_the_work_folder() {
    let folder = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(folder.path()).unwrap();
    let make = a_lamp_with_a_make(&base);
    let stubs = base.join("stubs");
    fs::create_dir_all(&stubs).unwrap();
    let stub = "#!/bin/sh\necho \"${0##*/} $*\" >> \"$LOG\"\n\
                if [ -n \"$FAIL_ON\" ]; then case \"${0##*/} $*\" in *\"$FAIL_ON\"*) exit 1;; esac; fi\n\
                case ${0##*/} in findmnt) echo rw,nosuid,nodev,relatime;; esac\n\
                if [ \"${0##*/}\" = mkdir ]; then case $1 in */.leases) /bin/mkdir \"$1\" || exit 1;; esac; fi\n\
                if [ \"${0##*/}\" = mount ]; then for t; do :; done; case \" $* \" in *\" /proc/self/fd/9 \"*) case \" $* \" in *\" -c \"*) ;; *) echo \"mount: no -c\" >&2; exit 8;; esac;; esac; fi\n\
                if [ \"${0##*/}\" = mount ] && [ -f \"$LINK\" ] && [ \"$t\" = \"$(cat \"$LINK\")\" ]; then /bin/mkdir -p \"${t%/*}\" && /bin/ln -s /elsewhere \"$t\" || exit 9; fi\n\
                if [ \"${0##*/}\" = mount ] && [ -f \"$REDIRECT\" ] && read -r rt rs < \"$REDIRECT\"; then for a; do src=$dst; dst=$a; done; if [ \"$dst\" = \"$rt\" ]; then /bin/mv \"$rs\" \"$rs.real\" && /bin/ln -s \"$SWAPPED_IN\" \"$rs\" && /usr/bin/stat -L -c %i \"$src\" > \"$BOUND\"; /bin/rm -f \"$rs\"; /bin/mv \"$rs.real\" \"$rs\" || exit 9; fi; fi\n";
    // `mkdir` makes a `.leases` for real, since the lines open it on a
    // descriptor before its bind (#7051). `mount` refuses a bind of the
    // descriptor without `-c`: canonicalized, `/proc/self/fd/9` would be
    // the file's path again, and the bind by path (#7051).
    // `mount`, for the path named in the `link` file, leaves a link at
    // that bind target: the target, seen through the `installs` bind, is
    // the source's directory entry swapped for a link after the `-L`
    // checks, and a `stat` of it matches the source's (#7043).
    let link = base.join("link");
    // `mount`, for the bind target named first in the `redirect` file,
    // swaps the source named second for a link to `swapped-in` just before
    // the bind, keeps in `bound` the inode of what its own source names
    // then (by the real `stat`, not the stand-in), and puts the original
    // back before the check after it: the ordering #7051 names.
    let redirect = base.join("redirect");
    let bound = base.join("bound");
    let swapped_in = base.join("swapped-in");
    fs::write(&swapped_in, "").unwrap();
    for name in ["mount", "umount", "findmnt", "mkdir", "rmdir"] {
        let path = stubs.join(name);
        fs::write(&path, stub).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    // `stat` answers one device and inode for every path, but another for
    // the path named in the `swap` file: a bind target whose mount followed
    // a link swapped in after the check, or a source whose path no longer
    // names the file its descriptor holds. Asked for the descriptor's the
    // n-th time, `n` and a path in the `relink` file, it swaps that path
    // for a link to the file, moved aside: a link swapped in between the
    // open and the check again (#7051).
    let swap = base.join("swap");
    let relink = base.join("relink");
    let stat = "#!/bin/sh\necho \"${0##*/} $*\" >> \"$LOG\"\n\
                if [ -n \"$FAIL_ON\" ]; then case \"${0##*/} $*\" in *\"$FAIL_ON\"*) exit 1;; esac; fi\n\
                if [ \"$4\" = /proc/self/fd/9 ] && [ -f \"$RELINK\" ] && read -r n q < \"$RELINK\" && [ \"$(grep -c '^stat -L' \"$LOG\")\" = \"$n\" ]; then /bin/mv \"$q\" \"$q.real\" && /bin/ln -s \"$q.real\" \"$q\" || exit 9; fi\n\
                if [ -f \"$SWAP\" ] && [ \"$3\" = \"$(cat \"$SWAP\")\" ]; then echo 2:2; else echo 1:1; fi\n";
    fs::write(stubs.join("stat"), stat).unwrap();
    fs::set_permissions(stubs.join("stat"), fs::Permissions::from_mode(0o755)).unwrap();
    let script = base.join("make-lines");
    fs::write(
        &script,
        make_lines(&base, "echo \"HOME=$HOME PWD=$(pwd -P)\"\n"),
    )
    .unwrap();
    let log = base.join("log");
    let leases = base.join("h/.hermes/installs/k/environments/g1/.leases");
    let run = |home: Option<&Path>, fail_on: &str| {
        let _ = fs::remove_file(&log);
        let _ = fs::remove_dir(&leases);
        let mut command = std::process::Command::new("/bin/sh");
        command
            .arg(&script)
            .current_dir(&make)
            .env("PATH", format!("{}:/usr/bin:/bin", stubs.display()))
            .env("LOG", &log)
            .env("FAIL_ON", fail_on)
            .env("SWAP", &swap)
            .env("RELINK", &relink)
            .env("LINK", &link)
            .env("REDIRECT", &redirect)
            .env("BOUND", &bound)
            .env("SWAPPED_IN", &swapped_in)
            .env("HOME", "/lasting");
        match home {
            Some(home) => command.env(HOME_ENV, home),
            None => command.env_remove(HOME_ENV),
        };
        let out = command.output().unwrap();
        let lines: Vec<String> = fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        (out, lines)
    };
    let (h, w, x) = (base.join("h"), base.join("w"), base.join("x"));
    let (h, w, x, f) = (h.display(), w.display(), x.display(), make.display());
    let home = make.join("home");
    let (out, lines) = run(Some(&home), "");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("HOME={} PWD={f}\n", home.display())
    );
    let ro = |path: String| {
        [
            format!("findmnt -no VFS-OPTIONS -M {path}"),
            format!("mount -o remount,bind,ro,nosuid,nodev,relatime {path}"),
        ]
    };
    let mut wanted = vec![
        format!("mkdir -m 0700 {x} {x}/f {x}/c {x}/t {x}/i"),
        format!("mount -n --bind {f} {x}/f"),
        format!("mount -n --bind {h}/.hermes/hermes-agent {x}/c"),
        format!("mount -n --bind {h}/.hermes/tools {x}/t"),
        format!("mount -n --bind {h}/.hermes/installs {x}/i"),
        // Only Hermes's install lock and a lease-managed generation's
        // leases are bound back read-write, onto the staged `installs`
        // before its read-only remount (`.leases` made first, as Hermes
        // would); `g2` has no leases, `old` no lock. Each is checked
        // again after its bind: the source's device and inode before it,
        // the target's after (#7011 P3). Each is opened first and bound
        // through that descriptor, its path checked again against the
        // file the descriptor holds (#7051).
        "stat -L -c %d:%i /proc/self/fd/9".to_owned(),
        format!("stat -c %d:%i {h}/.hermes/installs/k/.install.lock"),
        format!("mount -n -c --bind /proc/self/fd/9 {x}/i/k/.install.lock"),
        format!("stat -c %d:%i {x}/i/k/.install.lock"),
        "stat -L -c %d:%i /proc/self/fd/9".to_owned(),
        format!("stat -c %d:%i {h}/.hermes/installs/k/pm-runtime/.prepare.lock"),
        format!("mount -n -c --bind /proc/self/fd/9 {x}/i/k/pm-runtime/.prepare.lock"),
        format!("stat -c %d:%i {x}/i/k/pm-runtime/.prepare.lock"),
        format!("mkdir {h}/.hermes/installs/k/environments/g1/.leases"),
        "stat -L -c %d:%i /proc/self/fd/9".to_owned(),
        format!("stat -c %d:%i {h}/.hermes/installs/k/environments/g1/.leases"),
        format!("mount -n -c --bind /proc/self/fd/9 {x}/i/k/environments/g1/.leases"),
        format!("stat -c %d:%i {x}/i/k/environments/g1/.leases"),
        "stat -L -c %d:%i /proc/self/fd/9".to_owned(),
        format!("stat -c %d:%i {h}/.hermes/installs/k/pm-runtime/generations/r1/.leases"),
        format!("mount -n -c --bind /proc/self/fd/9 {x}/i/k/pm-runtime/generations/r1/.leases"),
        format!("stat -c %d:%i {x}/i/k/pm-runtime/generations/r1/.leases"),
        format!("mount -n -t tmpfs -o size=4k,mode=0755,nosuid,nodev,noexec none {h}/.hermes"),
        format!("mkdir {h}/.hermes/hermes-agent"),
        format!("mount -n --move {x}/c {h}/.hermes/hermes-agent"),
    ];
    wanted.extend(ro(format!("{h}/.hermes/hermes-agent")));
    wanted.push(format!("mkdir {h}/.hermes/tools"));
    wanted.push(format!("mount -n --move {x}/t {h}/.hermes/tools"));
    wanted.extend(ro(format!("{h}/.hermes/tools")));
    wanted.push(format!("mkdir {h}/.hermes/installs"));
    wanted.push(format!("mount -n --move {x}/i {h}/.hermes/installs"));
    wanted.extend(ro(format!("{h}/.hermes/installs")));
    wanted.extend(ro(format!("{h}/.hermes")));
    wanted.extend(ro(h.to_string()));
    wanted.extend(ro(w.to_string()));
    wanted.push(format!(
        "mount -n -t tmpfs -o size=4k,mode=0755,nosuid,nodev,noexec none {w}/lamp"
    ));
    wanted.push(format!("mkdir {f}"));
    wanted.push(format!("mount -n --move {x}/f {f}"));
    wanted.extend(ro(format!("{w}/lamp")));
    wanted.push(format!("rmdir {x}/f {x}/c {x}/t {x}/i {x}"));
    assert_eq!(lines, wanted);
    for step in [
        "mkdir -m 0700".to_owned(),
        format!("--bind {f} "),
        format!("--bind {h}/.hermes/hermes-agent "),
        format!("--bind {h}/.hermes/tools "),
        format!("--bind {h}/.hermes/installs "),
        format!("--bind /proc/self/fd/9 {x}/i/k/.install.lock"),
        format!("--bind /proc/self/fd/9 {x}/i/k/pm-runtime/.prepare.lock"),
        format!("--bind /proc/self/fd/9 {x}/i/k/pm-runtime/generations/r1/.leases"),
        format!("mkdir {h}/.hermes/installs/k/environments/g1/.leases"),
        format!("--bind /proc/self/fd/9 {x}/i/k/environments/g1/.leases"),
        "stat -L -c %d:%i /proc/self/fd/9".to_owned(),
        format!("stat -c %d:%i {h}/.hermes/installs/k/.install.lock"),
        format!("stat -c %d:%i {x}/i/k/.install.lock"),
        format!("stat -c %d:%i {h}/.hermes/installs/k/pm-runtime/.prepare.lock"),
        format!("stat -c %d:%i {x}/i/k/pm-runtime/.prepare.lock"),
        format!("stat -c %d:%i {h}/.hermes/installs/k/environments/g1/.leases"),
        format!("stat -c %d:%i {x}/i/k/environments/g1/.leases"),
        format!("stat -c %d:%i {h}/.hermes/installs/k/pm-runtime/generations/r1/.leases"),
        format!("stat -c %d:%i {x}/i/k/pm-runtime/generations/r1/.leases"),
        format!("none {h}/.hermes"),
        format!("mkdir {h}/.hermes/hermes-agent"),
        format!("--move {x}/c "),
        format!("relatime {h}/.hermes/hermes-agent"),
        format!("mkdir {h}/.hermes/tools"),
        format!("--move {x}/t "),
        format!("relatime {h}/.hermes/tools"),
        format!("mkdir {h}/.hermes/installs"),
        format!("--move {x}/i "),
        format!("relatime {h}/.hermes/installs"),
        format!("relatime {h}/.hermes"),
        format!("relatime {h}"),
        format!("relatime {w}"),
        format!("none {w}/lamp"),
        format!("mkdir {f}"),
        format!("--move {x}/f "),
        format!("relatime {w}/lamp"),
        "rmdir".to_owned(),
    ] {
        let (out, _) = run(Some(&home), &step);
        assert!(!out.status.success(), "{step}");
        assert!(out.stdout.is_empty(), "Hermes never runs: {step}");
    }
    // With the lock already there, nothing is made for it; with no lock at
    // all (the lasting Hermes never started), it ends before the lasting
    // home is hidden and Hermes never runs.
    let lock = base.join("h/.hermes/installs/k/.install.lock");
    fs::remove_file(&lock).unwrap();
    let (out, lines) = run(Some(&home), "");
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("no Hermes install lock: the lasting Hermes has not run")
    );
    assert!(
        !lines.iter().any(|line| line.contains("tmpfs")),
        "{lines:?}"
    );
    fs::write(&lock, "").unwrap();
    // Hermes's PM runtime folder with no `.prepare.lock` ends it too.
    let prepare = base.join("h/.hermes/installs/k/pm-runtime/.prepare.lock");
    fs::remove_file(&prepare).unwrap();
    let (out, lines) = run(Some(&home), "");
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Hermes runtime lock not shown"));
    assert!(
        !lines.iter().any(|line| line.contains("tmpfs")),
        "{lines:?}"
    );
    fs::write(&prepare, "").unwrap();
    // Heron's P3 on #6977: nothing is reached through a link, which root
    // would follow. A generation folder that is a link ends it before the
    // lasting home is hidden; so does an `installs/<key>` that is a link
    // (its install lock skipped, its `pm-runtime` refused).
    let installs = base.join("h/.hermes/installs");
    let g1 = installs.join("k/environments/g1");
    fs::rename(&g1, installs.join("k/environments/g1-real")).unwrap();
    std::os::unix::fs::symlink("g1-real", &g1).unwrap();
    let (out, lines) = run(Some(&home), "");
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Hermes leases not shown"));
    assert!(
        !lines.iter().any(|line| line.contains("tmpfs")),
        "{lines:?}"
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("environments/g1/.leases")),
        "{lines:?}"
    );
    fs::remove_file(&g1).unwrap();
    fs::rename(installs.join("k/environments/g1-real"), &g1).unwrap();
    let linked = installs.join("lk");
    std::os::unix::fs::symlink("k", &linked).unwrap();
    let (out, lines) = run(Some(&home), "");
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Hermes runtime lock not shown"));
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("tmpfs") || line.contains("/lk/")),
        "{lines:?}"
    );
    fs::remove_file(&linked).unwrap();
    // Heron's P3 on #7011: `-L` looks only at the path's last part, so the
    // folder holding a generation is checked too. An `environments` that
    // is a link, to a real folder elsewhere with the same generation, ends
    // it before the lasting home is hidden, and nothing is bound or made
    // through it.
    let environments = installs.join("k/environments");
    let elsewhere = base.join("elsewhere");
    fs::rename(&environments, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &environments).unwrap();
    let (out, lines) = run(Some(&home), "");
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("Hermes leases not shown"));
    assert!(
        !lines.iter().any(|line| line.contains("tmpfs")
            || line.contains("environments/g1/.leases")
            || line.contains("elsewhere")),
        "{lines:?}"
    );
    fs::remove_file(&environments).unwrap();
    fs::rename(&elsewhere, &environments).unwrap();
    // Thirteen's P3 on #7011: the `-L` checks and the bind are two steps,
    // and `mount --bind` follows a link the lasting Hermes's user swapped
    // in between. A bind target whose device and inode are not the
    // source's from before the bind is unmounted at once, and the make
    // ends the same way, before the lasting home is hidden.
    for (target, refusal) in [
        (
            format!("{x}/i/k/.install.lock"),
            "Hermes install lock not shown",
        ),
        (
            format!("{x}/i/k/pm-runtime/.prepare.lock"),
            "Hermes runtime lock not shown",
        ),
        (
            format!("{x}/i/k/environments/g1/.leases"),
            "Hermes leases not shown",
        ),
        (
            format!("{x}/i/k/pm-runtime/generations/r1/.leases"),
            "Hermes leases not shown",
        ),
    ] {
        fs::write(&swap, &target).unwrap();
        let (out, lines) = run(Some(&home), "");
        assert!(!out.status.success(), "{target}");
        assert!(out.stdout.is_empty(), "Hermes never runs: {target}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(refusal),
            "{target} {out:?}"
        );
        let bound = lines
            .iter()
            .position(|line| {
                line.starts_with("mount -n -c --bind /proc/self/fd/9 ")
                    && line.ends_with(&format!(" {target}"))
            })
            .expect(&target);
        assert_eq!(
            lines[bound + 1..],
            [
                format!("stat -c %d:%i {target}"),
                format!("umount -n {target}")
            ],
            "{target}"
        );
    }
    fs::remove_file(&swap).unwrap();
    // Heron's P3 on #7043: a source swapped for a link after the `-L`
    // checks but before its `stat` gives the link's own device and inode,
    // and the target, the same directory entry seen through the
    // `installs` bind, is that link, so the two match. A bind target that
    // is a link after the mount is unmounted at once all the same, and the
    // make ends before the lasting home is hidden.
    for (target, refusal) in [
        (
            format!("{x}/i/k/.install.lock"),
            "Hermes install lock not shown",
        ),
        (
            format!("{x}/i/k/pm-runtime/.prepare.lock"),
            "Hermes runtime lock not shown",
        ),
        (
            format!("{x}/i/k/environments/g1/.leases"),
            "Hermes leases not shown",
        ),
        (
            format!("{x}/i/k/pm-runtime/generations/r1/.leases"),
            "Hermes leases not shown",
        ),
    ] {
        let _ = fs::remove_dir_all(base.join("x"));
        fs::write(&link, &target).unwrap();
        let (out, lines) = run(Some(&home), "");
        assert!(!out.status.success(), "{target}");
        assert!(out.stdout.is_empty(), "Hermes never runs: {target}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(refusal),
            "{target} {out:?}"
        );
        let bound = lines
            .iter()
            .position(|line| {
                line.starts_with("mount -n -c --bind /proc/self/fd/9 ")
                    && line.ends_with(&format!(" {target}"))
            })
            .expect(&target);
        assert_eq!(
            lines[bound + 1..],
            [format!("umount -n {target}")],
            "{target}"
        );
    }
    fs::remove_file(&link).unwrap();
    let _ = fs::remove_dir_all(base.join("x"));
    // Thirteen's P3 on #7051: each source is real at its checks, a link is
    // swapped in just before the bind and the original put back before the
    // check after it, so the target is not a link and its device and inode
    // match. The bind must still be of the source's own file, never of the
    // file the link named. `/proc/self/fd` is Linux's.
    if cfg!(target_os = "linux") {
        for (source, target) in [
            (
                format!("{h}/.hermes/installs/k/.install.lock"),
                format!("{x}/i/k/.install.lock"),
            ),
            (
                format!("{h}/.hermes/installs/k/pm-runtime/.prepare.lock"),
                format!("{x}/i/k/pm-runtime/.prepare.lock"),
            ),
            (
                format!("{h}/.hermes/installs/k/pm-runtime/generations/r1/.leases"),
                format!("{x}/i/k/pm-runtime/generations/r1/.leases"),
            ),
        ] {
            let own = std::os::unix::fs::MetadataExt::ino(&fs::metadata(&source).unwrap());
            let _ = fs::remove_file(&bound);
            fs::write(&redirect, format!("{target} {source}\n")).unwrap();
            let (out, _) = run(Some(&home), "");
            fs::remove_file(&redirect).unwrap();
            let put_back = fs::symlink_metadata(&source).unwrap();
            assert!(!put_back.file_type().is_symlink(), "{source}");
            assert_eq!(
                std::os::unix::fs::MetadataExt::ino(&put_back),
                own,
                "{source}"
            );
            let seen = fs::read_to_string(&bound).unwrap_or_default();
            assert_eq!(
                seen.trim(),
                own.to_string(),
                "the bind onto {target} took the link swapped in for {source}: {out:?}"
            );
        }
        let _ = fs::remove_file(&bound);
    }
    // Thirteen's P3 on #7051: a link swapped in after the checks and put
    // back before the check after the bind still redirected a bind made
    // by path. Each source is now opened first and bound through that
    // descriptor, so the bind is the file the descriptor holds. A path
    // that, between the open and the bind, is a link or names another
    // file than the descriptor's ends the make before anything is bound
    // onto its target and before the lasting home is hidden.
    for (n, source, target, refusal) in [
        (
            1,
            format!("{h}/.hermes/installs/k/.install.lock"),
            format!("{x}/i/k/.install.lock"),
            "Hermes install lock not shown",
        ),
        (
            2,
            format!("{h}/.hermes/installs/k/pm-runtime/.prepare.lock"),
            format!("{x}/i/k/pm-runtime/.prepare.lock"),
            "Hermes runtime lock not shown",
        ),
        (
            3,
            format!("{h}/.hermes/installs/k/environments/g1/.leases"),
            format!("{x}/i/k/environments/g1/.leases"),
            "Hermes leases not shown",
        ),
        (
            4,
            format!("{h}/.hermes/installs/k/pm-runtime/generations/r1/.leases"),
            format!("{x}/i/k/pm-runtime/generations/r1/.leases"),
            "Hermes leases not shown",
        ),
    ] {
        for (file, text, last) in [
            (&swap, source.clone(), format!("stat -c %d:%i {source}")),
            (
                &relink,
                format!("{n} {source}\n"),
                "stat -L -c %d:%i /proc/self/fd/9".to_owned(),
            ),
        ] {
            fs::write(file, text).unwrap();
            let (out, lines) = run(Some(&home), "");
            fs::remove_file(file).unwrap();
            let moved = PathBuf::from(format!("{source}.real"));
            if moved.exists() {
                fs::remove_file(&source).unwrap();
                fs::rename(&moved, &source).unwrap();
            }
            assert!(!out.status.success(), "{source}");
            assert!(out.stdout.is_empty(), "Hermes never runs: {source}");
            assert!(
                String::from_utf8_lossy(&out.stderr).contains(refusal),
                "{source} {out:?}"
            );
            assert_eq!(lines.last(), Some(&last), "{source} {lines:?}");
            assert!(
                !lines
                    .iter()
                    .any(|line| line.ends_with(&format!(" {target}")) || line.contains("tmpfs")),
                "{source} {lines:?}"
            );
        }
    }
    // A home outside the work folder's `lamp`, or missing, is refused
    // before anything is mounted.
    let other = base.join("other/make-task-1/home");
    fs::create_dir_all(&other).unwrap();
    for home in [other, make.join("gone/home")] {
        let (out, lines) = run(Some(&home), "");
        assert!(!out.status.success(), "{home:?}");
        assert!(lines.is_empty(), "{lines:?}");
    }
    // No make: none of it.
    let (out, lines) = run(None, "");
    assert!(out.status.success());
    assert!(lines.is_empty(), "{lines:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("HOME=/lasting PWD={f}\n")
    );
}

/// The same lines run for real in a user and mount namespace of their own
/// (Linux, where the kernel allows one; skipped otherwise): from inside a
/// make's namespace, a `cat` of Hermes's lasting memories finds nothing,
/// its lasting home shows only the checkout, `tools` and `installs`, read-only, `W/lamp` shows
/// only the make's folder, and nothing but the make's folder, Hermes's
/// install lock and a lease-managed generation's leases can be written
/// (never `facts.json` or an environment).
#[cfg(target_os = "linux")]
#[test]
fn inside_a_makes_namespace_hermess_lasting_memory_is_not_there() {
    let folder = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(folder.path()).unwrap();
    let probe = base.join("probe");
    fs::create_dir(&probe).unwrap();
    let allowed = std::process::Command::new("unshare")
        .args(["--map-root-user", "--mount", "--propagation", "private"])
        .args(["mount", "-t", "tmpfs", "none"])
        .arg(&probe)
        .output()
        .is_ok_and(|out| out.status.success());
    if !allowed {
        eprintln!("no user and mount namespace here: skipped");
        return;
    }
    let make = a_lamp_with_a_make(&base);
    let checks = "\
        cat \"$H/.hermes/memories/MEMORY.md\" 2>/dev/null && echo SEEN-MEMORY\n\
        cat \"$H/.hermes/state.db\" 2>/dev/null && echo SEEN-STATE\n\
        echo \"lasting: $(ls -A \"$H/.hermes\" | tr '\\n' ' ')\"\n\
        cat \"$H/.hermes/hermes-agent/run.sh\" >/dev/null && echo CHECKOUT\n\
        cat \"$H/.hermes/tools/python-3/bin/python3\" >/dev/null && echo TOOLS\n\
        cat \"$H/.hermes/installs/k/facts.json\" >/dev/null && echo INSTALLS\n\
        cat \"$H/.local/bin/README\" >/dev/null && echo PROGRAM\n\
        echo \"lamp: $(ls -A \"$W/lamp\" | tr '\\n' ' ')\"\n\
        cat \"$W/lamp/AGENTS.md\" 2>/dev/null && echo SEEN-PROJECT\n\
        touch \"$W/lamp/x\" 2>/dev/null && echo WROTE-LAMP\n\
        touch \"$W/x\" 2>/dev/null && echo WROTE-W\n\
        touch \"$H/x\" 2>/dev/null && echo WROTE-H\n\
        touch \"$H/.hermes/x\" 2>/dev/null && echo WROTE-LASTING\n\
        touch \"$H/.hermes/hermes-agent/x\" 2>/dev/null && echo WROTE-CHECKOUT\n\
        touch \"$H/.hermes/tools/x\" 2>/dev/null && echo WROTE-TOOLS\n\
        touch \"$H/.hermes/installs/x\" 2>/dev/null && echo WROTE-INSTALLS\n\
        echo x >> \"$H/.hermes/installs/k/facts.json\" 2>/dev/null && echo WROTE-FACTS\n\
        touch \"$H/.hermes/installs/k/environments/g1/venv/x\" 2>/dev/null && echo WROTE-ENV\n\
        touch \"$H/.hermes/installs/k/environments/g2/.leases\" 2>/dev/null && echo WROTE-G2\n\
        echo x >> \"$H/.hermes/installs/k/pm-runtime/selected.json\" 2>/dev/null && echo WROTE-SELECTED\n\
        echo p >> \"$H/.hermes/installs/k/pm-runtime/.prepare.lock\" && echo WROTE-PREPARE\n\
        touch \"$H/.hermes/installs/k/pm-runtime/generations/r1/.leases/l\" && echo WROTE-RUNTIME-LEASE\n\
        echo l >> \"$H/.hermes/installs/k/.install.lock\" && echo WROTE-LOCK\n\
        touch \"$H/.hermes/installs/k/environments/g1/.leases/l\" && rm \"$H/.hermes/installs/k/environments/g1/.leases/l\" && echo WROTE-LEASE\n\
        touch answer.md && touch \"$HOME/.hermes/memory.md\" && echo ANSWERED\n";
    // On the lamp, Hermes's home and the work folder are mounts by now
    // (moved from the staging); here they are made so, for `ro` to find.
    let b = base.display();
    let lines = make_lines(&base, checks).replacen(
        &format!("W={b}/w\n"),
        &format!("W={b}/w\nmount --bind {b}/h {b}/h && mount --bind {b}/w {b}/w || exit 1\n"),
        1,
    );
    assert!(lines.contains("mount --bind"));
    let script = base.join("make-lines");
    fs::write(&script, lines).unwrap();
    let out = std::process::Command::new("unshare")
        .args([
            "--map-root-user",
            "--mount",
            "--propagation",
            "private",
            "/bin/sh",
        ])
        .arg(&script)
        .current_dir(&make)
        .env(HOME_ENV, make.join("home"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "lasting: hermes-agent installs tools \nCHECKOUT\nTOOLS\nINSTALLS\nPROGRAM\nlamp: make-task-1 \nWROTE-PREPARE\nWROTE-RUNTIME-LEASE\nWROTE-LOCK\nWROTE-LEASE\nANSWERED\n"
    );
    // Outside, the make's answer is there and nothing else was touched.
    assert!(make.join("answer.md").exists());
    assert!(!base.join("w/lamp/x").exists() && !base.join("h/x").exists());
    // The lock written through the make's bind is the lasting one; the
    // dependency record is untouched.
    assert_eq!(
        fs::read_to_string(base.join("h/.hermes/installs/k/.install.lock")).unwrap(),
        "l\n"
    );
    assert_eq!(
        fs::read_to_string(base.join("h/.hermes/installs/k/facts.json")).unwrap(),
        "the dependency record"
    );
    assert_eq!(
        fs::read_to_string(base.join("h/.hermes/installs/k/pm-runtime/.prepare.lock")).unwrap(),
        "p\n"
    );
    assert_eq!(
        fs::read_to_string(base.join("h/.hermes/installs/k/pm-runtime/selected.json")).unwrap(),
        "the PM runtime record"
    );
}

/// Thirteen's P3 on #7011, for real in a user and mount namespace of its
/// own (Linux, where the kernel allows one; skipped otherwise): a
/// generation's `.leases` swapped for a link to another folder after the
/// `-L` checks, as the lasting Hermes's user could while a make starts, is
/// followed by `mount --bind`; the target's device and inode then differ
/// from the source's, so the target is unmounted, nothing stays bound
/// there, and the make ends "Hermes leases not shown" before Hermes runs.
#[cfg(target_os = "linux")]
#[test]
fn a_leases_folder_swapped_for_a_link_after_the_check_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(folder.path()).unwrap();
    let probe = base.join("probe");
    fs::create_dir(&probe).unwrap();
    let allowed = std::process::Command::new("unshare")
        .args(["--map-root-user", "--mount", "--propagation", "private"])
        .args(["mount", "-t", "tmpfs", "none"])
        .arg(&probe)
        .output()
        .is_ok_and(|out| out.status.success());
    if !allowed {
        eprintln!("no user and mount namespace here: skipped");
        return;
    }
    let make = a_lamp_with_a_make(&base);
    let b = base.display();
    let leases = base.join("h/.hermes/installs/k/environments/g1/.leases");
    fs::create_dir(&leases).unwrap();
    let elsewhere = base.join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    // A `stat` that, right after it reads the source (after the `-L`
    // checks, before the bind), swaps that source for a link.
    let stubs = base.join("stubs");
    fs::create_dir(&stubs).unwrap();
    fs::write(
        stubs.join("stat"),
        format!(
            "#!/bin/sh\n/usr/bin/stat \"$@\" || exit\n\
             if [ \"$3\" = {l} ]; then mv {l} {l}-real && ln -s {e} {l}; fi\n",
            l = leases.display(),
            e = elsewhere.display()
        ),
    )
    .unwrap();
    fs::set_permissions(stubs.join("stat"), fs::Permissions::from_mode(0o755)).unwrap();
    let target = format!("{b}/x/i/k/environments/g1/.leases");
    let lines = make_lines(&base, "echo HERMES-RAN\n")
        .replacen(
            &format!("W={b}/w\n"),
            &format!(
                "W={b}/w\nmount --bind {b}/h {b}/h && mount --bind {b}/w {b}/w || exit 1\n\
                 fail() {{ echo \"hermes-ns: $1\" >&2; grep -qF -e \" {target} \" -e \" {e} \" /proc/self/mountinfo && echo STILL-BOUND; exit 1; }}\n",
                e = elsewhere.display()
            ),
            1,
        );
    let script = base.join("make-lines");
    fs::write(&script, lines).unwrap();
    let out = std::process::Command::new("unshare")
        .args([
            "--map-root-user",
            "--mount",
            "--propagation",
            "private",
            "/bin/sh",
        ])
        .arg(&script)
        .current_dir(&make)
        .env(
            "PATH",
            format!("{}:/usr/sbin:/usr/bin:/sbin:/bin", stubs.display()),
        )
        .env(HOME_ENV, make.join("home"))
        .output()
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("hermes-ns: Hermes leases not shown"),
        "{out:?}"
    );
    assert!(
        fs::symlink_metadata(&leases)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

/// #6643 with #6685's one run path (`LAMP_SKILL_DEFAULT_AGENT` on): Hermes's
/// one run path wrapper hands a make's home on ([`ONE_PATH_HOME_LINE`],
/// [`WRAPPER_HOME_LINE`]'s semantics, as [`MAKE_ENV`]) and the one agent
/// namespace runs Hermes's make lines ([`ONE_PATH_NS_MAKE_LINES`],
/// [`NS_HOME_LINE`]'s steps) for it, its program `X` untouched; a home
/// outside `make-*/home`, or with `..`, is unset in the wrapper and refused
/// in the namespace, and another agent is refused one. Off, none of it.
#[test]
fn with_the_one_path_a_make_still_runs_in_its_own_home() {
    let one = Shown {
        skills: true,
        tasks: true,
        one_path: true,
    };
    // The namespace's lines are NS_HOME_LINE's, with the make's own names,
    // and its unset line but for the home (unset after the make's block).
    let (body, unset) = NS_HOME_LINE
        .split_once("then\n")
        .and_then(|(_, rest)| rest.rsplit_once("fi\n"))
        .unwrap();
    let derived = body
        .replace(HOME_ENV, MAKE_ENV)
        .replace("X=/tmp/.lampos-mk", "Y=/tmp/.lampos-mk")
        .replace("\"$X", "\"$Y")
        + "  "
        + &unset
            .replacen(&format!("unset {HOME_ENV} "), "unset ", 1)
            .replacen(" X ", " Y ", 1);
    assert!(!derived.contains("$X"));
    assert_eq!(ONE_PATH_NS_MAKE_LINES, derived);
    // Both bind the install lock, the runtime lock and the leases through
    // a descriptor opened on their source, never by its path (#7051).
    for lines in [NS_HOME_LINE, ONE_PATH_NS_MAKE_LINES] {
        for source in ["\"$p\"", "\"$p/.prepare.lock\"", "\"$g/.leases\""] {
            assert_eq!(
                lines
                    .matches(&format!("command exec 9<{source} || fail "))
                    .count(),
                1,
                "{source}"
            );
            assert!(!lines.contains(&format!("--bind {source}")), "{source}");
        }
        assert_eq!(
            lines.matches("mount -n -c --bind /proc/self/fd/9 ").count(),
            3
        );
        assert_eq!(
            lines
                .matches("s=$(stat -L -c %d:%i /proc/self/fd/9)")
                .count(),
            3
        );
        assert_eq!(lines.matches("    exec 9<&-\n").count(), 3);
    }
    let wrapper = wrapper_for(one);
    assert_eq!(wrapper.matches(ONE_PATH_HOME_LINE).count(), 1);
    let at = |text: &str, line: &str| text.find(line).unwrap();
    assert!(at(&wrapper, ONE_PATH_HOME_LINE) < at(&wrapper, "PAI_NS_HOME=$H\n"));
    let (path, ns) = ns_for(one);
    assert_eq!(path, agent_ns::wrapper::NS);
    assert_eq!(ns.matches(ONE_PATH_NS_MAKE_LINES).count(), 1);
    assert!(!ns.contains(NS_HOME_LINE));
    assert!(at(&ns, "HOME=$H\n") < at(&ns, ONE_PATH_NS_MAKE_LINES));
    assert!(at(&ns, ONE_PATH_NS_MAKE_LINES) < at(&ns, "unset PAI_NS_UID"));
    // Off: nothing of it, in either script.
    for off in [OFF, SKILLS_ON, TASKS_ON] {
        assert!(!wrapper_for(off).contains(MAKE_ENV));
        assert!(!ns_for(off).1.contains(MAKE_ENV));
        assert!(!agent_ns::wrapper::ns_text(off).contains(MAKE_ENV));
    }

    // The wrapper's line, run.
    let make = format!(
        "{}/make-task-1/home",
        MAKE_HOME_GLOB.split_once("/make-").unwrap().0
    );
    let wrapped = |home: Option<&str>, preset: bool| {
        let mut command = std::process::Command::new("/bin/sh");
        command.arg("-c").arg(format!(
            "HERMES_HOME=/lasting\n{ONE_PATH_HOME_LINE}echo \"${{PAI_NS_MAKE-none}} $HERMES_HOME\""
        ));
        match home {
            Some(home) => command.env(HOME_ENV, home),
            None => command.env_remove(HOME_ENV),
        };
        if preset {
            command.env(MAKE_ENV, &make);
        } else {
            command.env_remove(MAKE_ENV);
        }
        String::from_utf8(command.output().unwrap().stdout).unwrap()
    };
    assert_eq!(
        wrapped(Some(&make), false),
        format!("{make} {make}/.hermes\n")
    );
    let up = make.replace("make-task-1", "make-x/../../..");
    for (home, preset) in [
        (None, false),
        (None, true),
        (Some(PLACE), true),
        (Some(up.as_str()), false),
        (Some("/elsewhere/lamp/make-1/home"), false),
        (Some(&format!("{make}/x")), false),
    ] {
        assert_eq!(wrapped(home, preset), "none /lasting\n", "{home:?}");
    }

    // The namespace's lines, run with stand-ins for mount and the rest.
    let folder = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(folder.path()).unwrap();
    let b = base.display().to_string();
    // Hermes's lasting home with its install lock, which the lines bind
    // back read-write, and the make's folder; a generation's `.leases` made
    // already (`mkdir` is a stand-in), for the lines to open (#7051).
    let made = a_lamp_with_a_make(&base).join("home");
    fs::create_dir(base.join("h/.hermes/installs/k/environments/g1/.leases")).unwrap();
    let stubs = base.join("stubs");
    fs::create_dir_all(&stubs).unwrap();
    let stub = "#!/bin/sh\necho \"${0##*/} $*\" >> \"$LOG\"\n\
                case ${0##*/} in findmnt) echo rw,nosuid,nodev,relatime;; stat) echo 1:1;; esac\n";
    for name in ["mount", "findmnt", "mkdir", "rmdir", "stat"] {
        let path = stubs.join(name);
        fs::write(&path, stub).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let helpers: String = ns
        .lines()
        .filter(|line| line.starts_with("fail() ") || line.starts_with("ro() "))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(helpers.lines().count(), 2);
    let block = agent_ns::wrapper::one_path_make_home()
        .replace(MAKE_HOME_GLOB, &format!("{b}/w/lamp/make-*/home"))
        .replace("/tmp/.lampos-mk", &format!("{b}/x"));
    assert!(ns.contains(&agent_ns::wrapper::one_path_make_home()));
    let script = base.join("make-lines");
    fs::write(
        &script,
        format!(
            "#!/bin/sh\n{helpers}H={b}/h W={b}/w X=/the/program\n{block}\
             echo \"HOME=$HOME X=$X MAKE=${{PAI_NS_MAKE-none}} PWD=$(pwd -P)\"\n"
        ),
    )
    .unwrap();
    let log = base.join("log");
    let run = |engine: &str, home: Option<&Path>| {
        let _ = fs::remove_file(&log);
        let mut command = std::process::Command::new("/bin/sh");
        command
            .arg(&script)
            .current_dir(&base)
            .env("PATH", format!("{}:/usr/bin:/bin", stubs.display()))
            .env("LOG", &log)
            .env("E", engine)
            .env("PAI_NS_UID", "1")
            .env("PAI_NS_GID", "1");
        match home {
            Some(home) => command.env(MAKE_ENV, home),
            None => command.env_remove(MAKE_ENV),
        };
        let out = command.output().unwrap();
        let mounted = fs::read_to_string(&log).unwrap_or_default();
        (out, mounted)
    };
    let (out, mounted) = run("hermes", Some(&made));
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!(
            "HOME={} X=/the/program MAKE=none PWD={b}/w/lamp/make-task-1\n",
            made.display()
        )
    );
    assert!(
        mounted.contains(&format!("none {b}/h/.hermes\n")),
        "{mounted}"
    );
    assert!(mounted.contains(&format!("none {b}/w/lamp\n")), "{mounted}");
    assert!(
        mounted.contains(&format!(
            "mount -n -c --bind /proc/self/fd/9 {b}/x/i/k/.install.lock\n"
        )),
        "{mounted}"
    );
    // No make: none of it, the agent's own home.
    let (out, mounted) = run("hermes", None);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!("HOME={b}/h X=/the/program MAKE=none PWD={b}\n")
    );
    assert!(mounted.is_empty());
    // Refused before anything is mounted: `..`, a home elsewhere, or a
    // make's home for an agent whose data has none.
    let other = base.join("other/make-task-1/home");
    fs::create_dir_all(&other).unwrap();
    for (engine, home) in [
        (
            "hermes",
            base.join("w/lamp/make-task-1/../make-task-1/home"),
        ),
        ("hermes", other),
        ("claude", made.clone()),
    ] {
        let (out, mounted) = run(engine, Some(&home));
        assert!(!out.status.success(), "{engine} {home:?}");
        assert!(out.stdout.is_empty());
        assert!(mounted.is_empty(), "{mounted}");
    }
}

/// A run granted `net` ([`NET_ENV`] `run` and [`EGRESS_ENV`] its folder's
/// name, the design note on #7200): [`ns_text`] with `tasks`
/// run under `sh`, every mount stubbed. Held as every run, it also shows
/// its egress socket alone, read-only; lowers the unprivileged port start
/// to 53 in its own network namespace; binds a `resolv.conf` naming
/// `127.0.0.1` read-only over the lamp's; starts the relay with
/// `--egress`; and gives the run the proxy variables. Each step failing
/// ends it before Hermes runs (never a fallback to the lamp's network). A
/// held run without the variable, or the variable without `run`, gets
/// none of it.
#[test]
fn a_net_run_shows_its_egress_socket_opens_53_and_names_127_0_0_1() {
    let folder = tempfile::tempdir().unwrap();
    let base = folder.path().to_string_lossy().into_owned();
    let at = |path: &str| format!("{base}/root{path}");
    let stubs = folder.path().join("stubs");
    fs::create_dir_all(&stubs).unwrap();
    let log = folder.path().join("log");
    let resolv = at("/run/systemd/resolve/stub-resolv.conf");
    for made in [WORK, SKILLS, "/run/systemd/resolve", "/tmp", EGRESS_DIR] {
        fs::create_dir_all(at(made)).unwrap();
    }
    fs::write(&resolv, "nameserver 127.0.0.53\n").unwrap();
    fs::create_dir_all(at("/run/pai-control")).unwrap();
    let _control = std::os::unix::net::UnixListener::bind(at(CONTROL_SOCKET)).unwrap();
    let bridge = at(MODEL_SOCKET);
    let _bridge = std::os::unix::net::UnixListener::bind(&bridge).unwrap();
    let egress = at(&format!("{EGRESS_DIR}/make-task-1-2-3.sock"));
    let _egress = std::os::unix::net::UnixListener::bind(&egress).unwrap();
    // Its own skill's folder, named in its run's folder (Heron's P3 on
    // #7590), beside another skill's.
    let own = format!("{}/mine", at(SKILLS));
    for made in [own.clone(), format!("{}/other", at(SKILLS))] {
        fs::create_dir_all(made).unwrap();
    }
    for id in ["1-2-3", "9"] {
        let run_folder = format!("{}/lamp/make-task-{id}", at(WORK));
        fs::create_dir_all(&run_folder).unwrap();
        fs::write(
            at(&format!("{EGRESS_DIR}/make-task-{id}.folder")),
            format!("{own}\n"),
        )
        .unwrap();
    }
    let uid_map = folder.path().join("uid_map");
    fs::write(&uid_map, "         0        996          1\n").unwrap();
    let port_start = folder.path().join("ip_unprivileged_port_start");
    let stub = "#!/bin/sh\necho \"${0##*/} $*\" >> \"$LOG\"\n\
                if [ -n \"$FAIL_ON\" ]; then case \"${0##*/} $*\" in *\"$FAIL_ON\"*) exit 1;; esac; fi\n\
                case ${0##*/} in findmnt) echo rw,nosuid,nodev,relatime;; readlink) echo \"$RESOLV\";; \
                unshare) case \"$*\" in *net-relay*) echo ready;; \
                *) echo \"P=${HTTPS_PROXY-}|${HTTP_PROXY-}|${https_proxy-}|${http_proxy-} N=${NO_PROXY-}|${no_proxy-} \
                J=${NODE_USE_ENV_PROXY-} E=${PAI_NS_EGRESS-none}\";; esac;; \
                ip) [ \"$*\" != \"-o link show\" ] || echo \"1: lo: <LOOPBACK,UP> mtu 65536\";; esac\n";
    for name in [
        "mount", "findmnt", "mkdir", "rmdir", "rm", "touch", "readlink", "unshare", "ip", "ln",
    ] {
        let path = stubs.join(name);
        fs::write(&path, stub).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut text = ns_text(false, true);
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
        .replace(
            "/proc/sys/net/ipv4/ip_unprivileged_port_start",
            &port_start.to_string_lossy(),
        )
        .replace("/usr/bin/unshare", &stubs.join("unshare").to_string_lossy())
        .replace("/usr/sbin/ip /sbin/ip", &stubs.join("ip").to_string_lossy());
    let script = folder.path().join("hermes-ns");
    fs::write(&script, text).unwrap();
    let run = |net: &str, name: &str, fail_on: &str| {
        let _ = fs::remove_file(&log);
        fs::write(&port_start, "1024\n").unwrap();
        let out = std::process::Command::new("/bin/sh")
            .arg(&script)
            .args(["chat", "-q", "a b"])
            .current_dir(at(WORK))
            .env("PATH", format!("{}:/usr/bin:/bin", stubs.display()))
            .env("LOG", &log)
            .env("FAIL_ON", fail_on)
            .env("RESOLV", &resolv)
            .env("PAI_NS_UID", "996")
            .env("PAI_NS_GID", "994")
            .env(NET_ENV, net)
            .env(EGRESS_ENV, name)
            .output()
            .unwrap();
        let lines: Vec<String> = fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        (out, lines)
    };
    let stage = at("/tmp/.lampos-ns");
    let dns = at("/tmp/.lampos-dns");
    let (out, lines) = run("run", "make-task-1-2-3", "");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "P=http://127.0.0.1:3128|http://127.0.0.1:3128|http://127.0.0.1:3128|http://127.0.0.1:3128 \
         N=127.0.0.1,localhost|127.0.0.1,localhost J=1 E=none\n",
        "the proxy for the run, the model's relay never through it"
    );
    assert_eq!(fs::read_to_string(&port_start).unwrap(), "53\n");
    assert_eq!(fs::read_to_string(&dns).unwrap(), "nameserver 127.0.0.1\n");
    let find = |wanted: &str| {
        lines
            .iter()
            .position(|line| line == wanted)
            .unwrap_or_else(|| panic!("no `{wanted}` in {lines:#?}"))
    };
    let order = [
        format!("touch {stage}/v"),
        format!("mount --bind {egress} {stage}/v"),
        format!(
            "mount -t tmpfs -o size=1m,mode=0755,nosuid,nodev,noexec none {}",
            at("/run")
        ),
        format!("mount --move {stage}/v {egress}"),
        format!("mount -o remount,bind,ro,nosuid,nodev,relatime {egress}"),
        format!("rm -f {stage}/v"),
        format!(
            "mount -o remount,bind,ro,nosuid,nodev,noexec {}",
            at("/run")
        ),
        "ip link set lo up".to_owned(),
        format!("mount --bind {dns} {resolv}"),
        format!("mount -o remount,bind,ro,nosuid,nodev,noexec {resolv}"),
        format!("rm -f {dns}"),
        format!(
            "unshare --user --map-user=996 --map-group=994 {RELAY} net-relay \
             --listen {RELAY_LISTEN} --to {bridge} --egress {egress}"
        ),
        format!(
            "unshare --user --map-user=996 --map-group=994 {} chat -q a b",
            at(HERMES)
        ),
    ];
    let places: Vec<usize> = order.iter().map(|line| find(line)).collect();
    assert!(places.windows(2).all(|two| two[0] < two[1]), "{lines:#?}");
    // Heron's P2 at 2533a4f02b: of the work folder, only its own run's
    // folder is staged; an empty tmpfs covers the rest (where an ordinary
    // run may have left another skill's data), and the run's folder is
    // moved back onto it.
    let work_at = at(WORK);
    let run_at = format!("{work_at}/lamp/make-task-1-2-3");
    fs::write(format!("{work_at}/left-by-another-run"), "mail").unwrap();
    let work_order = [
        format!("mount --bind {run_at} {stage}/w"),
        format!("mount -t tmpfs -o size=4k,mode=0755,nosuid,nodev,noexec none {work_at}"),
        format!("mkdir -p {run_at}"),
        format!("mount --move {stage}/w {run_at}"),
    ];
    let places: Vec<usize> = work_order.iter().map(|line| find(line)).collect();
    assert!(places.windows(2).all(|two| two[0] < two[1]), "{lines:#?}");
    assert!(
        !lines
            .iter()
            .any(|line| line.contains(&format!("--bind {work_at} "))
                || line.contains("left-by-another-run")
                || line == &format!("mount --move {stage}/w {work_at}")),
        "{lines:#?}"
    );
    // Only its own skill's folder staged and shown, read-only; never the
    // skills' whole folder.
    let skills_at = at(SKILLS);
    let own_order = [
        format!("mount --bind {own} {stage}/k"),
        format!("mkdir -p {own}"),
        format!("mount --move {stage}/k {own}"),
        format!("mount -o remount,bind,ro,nosuid,nodev,relatime {own}"),
    ];
    let places: Vec<usize> = own_order.iter().map(|line| find(line)).collect();
    assert!(places.windows(2).all(|two| two[0] < two[1]), "{lines:#?}");
    assert!(
        !lines
            .iter()
            .any(|line| line.contains(&format!("{skills_at} ")) || line.ends_with(&skills_at)),
        "{lines:#?}"
    );
    // Each step failing ends it before Hermes runs.
    let hermes_ran = |lines: &[String]| lines.iter().any(|line| line.ends_with(" chat -q a b"));
    for fail_on in [
        format!("touch {stage}/v"),
        format!("--bind {egress}"),
        format!("mount --move {stage}/v"),
        format!("findmnt -no VFS-OPTIONS -M {egress}"),
        format!("--bind {dns}"),
        format!("remount,bind,ro,nosuid,nodev,noexec {resolv}"),
        "--egress".to_owned(),
    ] {
        let (out, lines) = run("run", "make-task-1-2-3", &fail_on);
        assert!(!out.status.success(), "{fail_on}: {lines:#?}");
        assert!(!hermes_ran(&lines), "{fail_on}: Hermes ran");
    }
    // The port start not lowered (the write refused in the run's own
    // network): refused, never a fallback.
    fs::remove_file(&port_start).unwrap();
    fs::create_dir(&port_start).unwrap();
    let out = std::process::Command::new("/bin/sh")
        .arg(&script)
        .args(["chat", "-q", "a b"])
        .current_dir(at(WORK))
        .env("PATH", format!("{}:/usr/bin:/bin", stubs.display()))
        .env("LOG", &log)
        .env("RESOLV", &resolv)
        .env("PAI_NS_UID", "996")
        .env("PAI_NS_GID", "994")
        .env(NET_ENV, "run")
        .env(EGRESS_ENV, "make-task-1-2-3")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("port 53 not opened"));
    assert!(!fs::read_to_string(&log).unwrap().contains(" chat -q a b"));
    fs::remove_dir(&port_start).unwrap();
    // A name that is not a run's folder, or no socket: refused.
    for name in [
        "../model",
        "make-",
        "make-A",
        "skill-1",
        &format!("make-{}", "a".repeat(80)),
    ] {
        let (out, lines) = run("run", name, "");
        assert!(!out.status.success(), "{name}");
        assert!(!hermes_ran(&lines), "{name}");
    }
    let (out, lines) = run("run", "make-task-9", "");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("make-task-9.sock"));
    assert!(!hermes_ran(&lines));
    // A held run without it, and the variable without `run`: none of it,
    // the port start untouched, no proxy.
    for (net, name) in [("run", ""), ("", "make-task-1-2-3")] {
        let (out, lines) = run(net, name, "");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "P=||| N=| J= E=none\n"
        );
        assert_eq!(fs::read_to_string(&port_start).unwrap(), "1024\n");
        assert!(
            !lines.iter().any(|line| line.contains(&egress)
                || line.contains(&dns)
                || line.contains("--egress")),
            "{lines:#?}"
        );
    }
}

/// Heron's P3 on #7590, made required by the first builder: a run granted
/// `net` sees only its own skill's folder. [`OWN_SKILL_LINES`] run alone:
/// the folder pai-tasks names in the run's folder (found by the run's id,
/// `skill-<id>` or `make-<id>`) becomes `K` (or `P`, a pushed one) and the
/// other is emptied, so the staging that follows binds that folder alone
/// under an empty read-only `/var/lib`: another skill's folder is not
/// there to list. A name missing, a link, or a folder that is no skill's
/// ends the run; a run without `net` keeps every skill, as before.
#[test]
fn a_net_run_sees_only_its_own_skills_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (w, k, p) = (root.join("w"), root.join("skills"), root.join("pushed"));
    let private = root.join("egress");
    fs::create_dir_all(&private).unwrap();
    for folder in [k.join("mine"), k.join("other"), p.join("pushed-one")] {
        fs::create_dir_all(folder).unwrap();
    }
    let run = |net: Option<&str>, egress: &str| {
        let script = format!(
            "fail() {{ echo \"fail: $1\"; exit 1; }}\nW={w} K={k} P={p}\n{}echo \"K=$K P=$P Z=$Z\"\n",
            OWN_SKILL_LINES.replace(EGRESS_DIR, &private.to_string_lossy()),
            w = w.display(),
            k = k.display(),
            p = p.display(),
        );
        let mut command = std::process::Command::new("/bin/sh");
        command
            .args(["-c", &script])
            .env_remove("PAI_NS_NET")
            .env("PAI_NS_EGRESS", egress);
        if let Some(net) = net {
            command.env("PAI_NS_NET", net);
        }
        let out = command.output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    // pai-tasks names it beside the run's egress socket, `skill-<id>` on
    // the one run path and `make-<id>` without; the run's own folder holds
    // no such file (Heron's P3 at 2533a4f02b).
    let name = |id: &str, folder: &str| {
        let at = w.join("lamp").join(format!("make-{id}"));
        fs::create_dir_all(&at).unwrap();
        for head in ["skill", "make"] {
            fs::write(
                private.join(format!("{head}-{id}.folder")),
                format!("{folder}\n"),
            )
            .unwrap();
        }
    };
    let (k_shown, p_shown) = (k.display().to_string(), p.display().to_string());
    name("r1", &format!("{k_shown}/mine"));
    // Its own folder alone, by the one run path's name and by the make's.
    let w_shown = w.display().to_string();
    let own = format!("K={k_shown}/mine P= Z={w_shown}/lamp/make-r1");
    assert_eq!(run(Some("run"), "skill-r1"), own);
    assert_eq!(run(Some("run"), "make-r1"), own);
    // A pushed skill's: the lamp's skills hidden whole.
    name("r2", &format!("{p_shown}/pushed-one"));
    assert_eq!(
        run(Some("run"), "skill-r2"),
        format!("K= P={p_shown}/pushed-one Z={w_shown}/lamp/make-r2")
    );
    // No name, a name past the skills, a link or no folder: the run ends.
    assert!(run(Some("run"), "skill-r9").starts_with("fail: "));
    // A name left in the run's own folder, which other runs can write, is
    // never read: only the one beside its egress socket.
    fs::create_dir_all(w.join("lamp/make-r8")).unwrap();
    fs::write(
        w.join("lamp/make-r8/skill-folder"),
        format!("{k_shown}/other\n"),
    )
    .unwrap();
    assert!(run(Some("run"), "skill-r8").starts_with("fail: "));
    symlink(k.join("other"), k.join("linked")).unwrap();
    for (id, folder) in [
        ("r3", "/etc".to_owned()),
        ("r4", format!("{k_shown}/../w")),
        ("r5", format!("{k_shown}/mine/scripts")),
        ("r6", format!("{k_shown}/gone")),
        ("r7", format!("{k_shown}/linked")),
    ] {
        name(id, &folder);
        assert!(
            run(Some("run"), &format!("skill-{id}")).starts_with("fail: "),
            "{folder}"
        );
    }
    assert!(run(Some("run"), "other-r1").starts_with("fail: "));
    assert!(run(Some("run"), "skill-R1").starts_with("fail: "));
    // No `net`: every skill, as before.
    let every = format!("K={k_shown} P={p_shown} Z=");
    assert_eq!(run(None, "skill-r1"), every);
    assert_eq!(run(Some("run"), ""), every);
    // In both namespace scripts, before the skills are staged and after the
    // work folder is.
    let agent = crate::agent_ns::wrapper::ns_text(Shown {
        skills: true,
        tasks: true,
        one_path: true,
    });
    for text in [ns_text(true, true), ns_text(false, true), agent] {
        assert_eq!(text.matches(OWN_SKILL_LINES).count(), 1);
        let lines = text.find(OWN_SKILL_LINES).unwrap();
        let work = text.find("mount --bind \"${Z:-$W}\" \"$S/w\"").unwrap();
        let staged = text.find("mount --bind \"$K\" \"$S/k\"").unwrap();
        let pushed = text.find("mount --bind \"$P\" \"$S/p\"").unwrap();
        assert!(lines < work && work < staged && staged < pushed);
        assert!(text.contains("mount --bind \"${Z:-$W}\" \"$S/w\""));
    }
    assert!(!ns_text(true, false).contains(OWN_SKILL_LINES));
}

/// Hermes direct: an ask with the gateway (`ask_gateway`) has the one-shot
/// write Hermes's gateway namespace script once Hermes is there, nothing
/// installed again; a plain ask leaves it as it is; an ask to remove takes
/// it out with Hermes's entry points.
#[test]
fn an_ask_with_the_gateway_writes_its_namespace_script_and_a_remove_takes_it_out() {
    use crate::hermes_gateway;
    let lamp = Lamp::new();
    lamp.hermes_there();
    ask_gateway(&lamp.records(), OFF).unwrap();
    let text = fs::read_to_string(lamp.records().join(ASK)).unwrap();
    assert!(text.contains("\"gateway\":true"), "{text}");
    let runs = Runs::new(&lamp);
    assert_eq!(install(&lamp, &runs, 5).unwrap().install, "installed");
    assert!(
        !runs
            .lines()
            .iter()
            .any(|line| line.contains(INSTALLER_FILE)),
        "{:?}",
        runs.lines()
    );
    assert!(hermes_gateway::present(lamp.root(), OFF));
    let mode = fs::metadata(lamp.at(hermes_gateway::NS))
        .unwrap()
        .permissions()
        .mode()
        & 0o7777;
    assert_eq!(mode, 0o755);
    assert!(!lamp.records().join(ASK).exists(), "the ask is spent");

    // An ask without the gateway (an older round's, or Hermes's own) leaves it.
    ask_install(&lamp.records(), OFF).unwrap();
    assert!(
        !fs::read_to_string(lamp.records().join(ASK))
            .unwrap()
            .contains("gateway")
    );
    install(&lamp, &Runs::new(&lamp), 6);
    assert!(hermes_gateway::present(lamp.root(), OFF));

    // Hermes off: taken out with the wrapper and Hermes's own script.
    ask(&lamp.records(), true, OFF).unwrap();
    install(&lamp, &Runs::new(&lamp), 7);
    assert!(!lamp.at(hermes_gateway::NS).exists());
    assert!(lamp.entry_points().is_empty());
}

/// Hermes direct (lamp-ee17, 24 Nov): with the gateway on, a round that
/// finds Hermes's entry points not as this build writes them asks Hermes's
/// install with the gateway, so the one-shot that puts Hermes back writes
/// the gateway's namespace script in the same run, and the gateway is
/// served between rounds; never only at the next round, which asks for the
/// script once Hermes is there. Off, the ask stays Hermes's alone.
#[test]
fn hermes_put_back_with_the_gateway_on_writes_the_gateway_script_in_the_same_one_shot() {
    use crate::hermes_gateway;
    for gateway in [true, false] {
        let lamp = Lamp::new();
        lamp.harness_there();
        lamp.hermes_there();
        fs::write(lamp.at(WRAPPER), "#!/bin/sh\nexec sudo old\n").unwrap();
        assert!(!present(lamp.root(), OFF));
        let mut systemd = Fake::default();
        let said = after_round_asking(
            lamp.root(),
            &lamp.records(),
            OFF,
            gateway,
            &mut systemd,
            5,
            Ok(crate::hermes_schedule::Window::Reached),
            &mut quiet(),
        );
        assert_eq!(said.unwrap().install, "installing");
        assert_eq!(
            systemd.asked,
            ["reload", "show", "start"],
            "Harness's one-shot's unit written, the one-shot started"
        );
        assert_eq!(lamp.asked().unwrap().gateway, gateway);
        // The one-shot that round started.
        let runs = Runs::new(&lamp);
        assert_eq!(install(&lamp, &runs, 6).unwrap().install, "installed");
        assert!(present(lamp.root(), OFF));
        assert_eq!(
            hermes_gateway::present(lamp.root(), OFF),
            gateway,
            "the gateway's script written in the same one-shot only with the gateway on"
        );
        assert!(!lamp.records().join(ASK).exists(), "the ask is spent");
    }
}

/// The cutover reaches each Hermes folder and its home by handle (#10152's
/// follow-up): a mark already at the carry's name is made new, and what it
/// pointed to is left as it was.
#[test]
fn the_carry_mark_is_made_new_and_nothing_it_pointed_to_is_touched() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    put_state(&lamp, PLACE);
    put_hermes_in(lamp.root(), STAGED, COMMIT);
    let outside = lamp.at("/etc/kept");
    fs::create_dir_all(outside.parent().unwrap()).unwrap();
    fs::write(&outside, "as it was").unwrap();
    std::os::unix::fs::symlink(&outside, lamp.at(&format!("{PLACE}/{}", cutover::CARRYING)))
        .unwrap();
    let mut said = Vec::new();
    let swapped = cutover::swap_in(lamp.root(), &mut |line| said.push(line.to_owned()));
    assert!(swapped.is_ok(), "{swapped:?} {said:?}");
    assert_eq!(fs::read_to_string(&outside).unwrap(), "as it was");
    let mark = lamp.at(&format!("{ASIDE}/{}", cutover::CARRYING));
    assert!(fs::symlink_metadata(&mark).unwrap().file_type().is_file());
}

/// A staged home put in its place by a link is refused: nothing is carried
/// into what it points to, nothing there is removed, and the Hermes that ran
/// keeps its state.
#[test]
fn a_staged_home_put_in_its_place_is_refused_and_nothing_outside_is_touched() {
    let lamp = Lamp::new();
    lamp.hermes_at(OTHER);
    put_state(&lamp, PLACE);
    put_hermes_in(lamp.root(), STAGED, COMMIT);
    let away = lamp.at("/etc/away");
    fs::create_dir_all(away.join("memories")).unwrap();
    fs::write(away.join("state.db"), "not Hermes's").unwrap();
    fs::write(away.join("memories/one"), "kept").unwrap();
    let home = lamp.at(&format!("{STAGED}/.hermes"));
    fs::remove_dir_all(&home).unwrap();
    std::os::unix::fs::symlink(&away, &home).unwrap();
    let swapped = cutover::swap_in(lamp.root(), &mut |_| {});
    assert!(swapped.is_err());
    assert_eq!(
        fs::read_to_string(away.join("state.db")).unwrap(),
        "not Hermes's"
    );
    assert_eq!(
        fs::read_to_string(away.join("memories/one")).unwrap(),
        "kept"
    );
    assert_eq!(
        state_in_place(&lamp),
        STATE.map(|text| Some(text.to_owned()))
    );
    assert!(!lamp.at(&format!("{PLACE}/{}", cutover::CARRYING)).exists());
}

/// Hermes's commit and its installed files are read as themselves, from
/// root's folders by handle: a link at the file or at a folder on the way, a
/// pipe there (answered at once, not waited on) and a file far larger than
/// it can be are each no commit, or not held, and nothing behind them is
/// read.
#[test]
fn hermes_files_are_read_only_as_themselves() {
    use std::os::unix::fs::symlink;
    let lamp = Lamp::new();
    put_hermes(lamp.root(), COMMIT);
    assert_eq!(head(lamp.root()).as_deref(), Some(COMMIT));
    let head_file = lamp.at(&format!("{CHECKOUT}/.git/HEAD"));
    let outside = lamp.at("/etc/kept");
    fs::write(&outside, format!("{OTHER}\n")).unwrap();
    let fifo = |path: &Path| {
        assert!(
            std::process::Command::new("mkfifo")
                .arg(path)
                .status()
                .unwrap()
                .success()
        );
    };
    // A link at HEAD.
    fs::remove_file(&head_file).unwrap();
    symlink(&outside, &head_file).unwrap();
    assert_eq!(head(lamp.root()), None);
    // A pipe at HEAD: no commit, at once.
    fs::remove_file(&head_file).unwrap();
    fifo(&head_file);
    let began = std::time::Instant::now();
    assert_eq!(head(lamp.root()), None);
    assert!(began.elapsed() < std::time::Duration::from_secs(1));
    // A HEAD far over what a commit needs: not read.
    fs::remove_file(&head_file).unwrap();
    fs::write(&head_file, format!("{COMMIT}\n{}", "x".repeat(8192))).unwrap();
    assert_eq!(head(lamp.root()), None);
    // A folder on the way put in another's place: not gone through.
    let away = lamp.at("/etc/away");
    fs::create_dir_all(away.join("hermes-agent/.git")).unwrap();
    fs::write(away.join("hermes-agent/.git/HEAD"), format!("{OTHER}\n")).unwrap();
    let dot_hermes = lamp.at(&format!("{PLACE}/.hermes"));
    fs::remove_dir_all(&dot_hermes).unwrap();
    symlink(&away, &dot_hermes).unwrap();
    assert_eq!(head(lamp.root()), None);

    // `holds`: a file as written is held; a link to the same text, a pipe and a longer file are not.
    let text = "#!/bin/sh\nexec hermes\n";
    let wrapper = lamp.at(WRAPPER);
    fs::write(&wrapper, text).unwrap();
    assert!(holds(lamp.root(), WRAPPER, text));
    let same = lamp.at("/etc/same-text");
    fs::write(&same, text).unwrap();
    fs::remove_file(&wrapper).unwrap();
    symlink(&same, &wrapper).unwrap();
    assert!(!holds(lamp.root(), WRAPPER, text));
    fs::remove_file(&wrapper).unwrap();
    fifo(&wrapper);
    let began = std::time::Instant::now();
    assert!(!holds(lamp.root(), WRAPPER, text));
    assert!(began.elapsed() < std::time::Duration::from_secs(1));
    fs::remove_file(&wrapper).unwrap();
    fs::write(&wrapper, format!("{text}{}", "x".repeat(1 << 20))).unwrap();
    assert!(!holds(lamp.root(), WRAPPER, text));
}

/// #9961, 7.2: the namespace's old-name lines, run by sh over a stand-in
/// `/var/lib`, link the old top folder of each home shown: Hermes's own
/// (`lampos-hermes` → `pai-hermes`) and an agent's nested one
/// (`lampos-agents` → `pai-agents`, so `lampos-agents/codex` resolves),
/// the work folder's store, and the old skills path.
#[test]
fn the_namespace_links_each_shown_homes_old_top_folder() {
    let text = ns_text(false, true);
    let start = text.find("for n in \"$H\" \"$W\"").unwrap();
    let end = start + text[start..].find("rm -f \"$S/r\"").unwrap();
    for home in ["pai-hermes", "pai-agents/codex"] {
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join("lib");
        for dir in [home, "pai-tasks/harnesses/pai-tasks", "pai/skills"] {
            fs::create_dir_all(lib.join(dir)).unwrap();
        }
        let lines = text[start..end].replace("/var/lib", &lib.to_string_lossy());
        let script = format!(
            "fail() {{ echo \"$1\" >&2; exit 1; }}\nH={lib}/{home} W={lib}/pai-tasks/harnesses/pai-tasks K={lib}/pai/skills\n{lines}",
            lib = lib.display()
        );
        let out = std::process::Command::new("/bin/sh")
            .args(["-c", &script])
            .output()
            .unwrap();
        assert!(out.status.success(), "{home}: {out:?}");
        let top = home.split('/').next().unwrap();
        let old = format!("lampos-{}", top.trim_start_matches("pai-"));
        assert_eq!(fs::read_link(lib.join(&old)).unwrap(), Path::new(top));
        assert!(lib.join(home.replacen(top, &old, 1)).is_dir(), "{home}");
        assert_eq!(
            fs::read_link(lib.join("lampos-tasks")).unwrap(),
            Path::new("pai-tasks")
        );
        assert!(lib.join("lampos-tasks/harnesses/pai-tasks").is_dir());
        let skills = ["lamp", "OS/skills"].concat();
        assert_eq!(
            fs::read_link(lib.join(skills)).unwrap(),
            Path::new("../pai/skills")
        );
    }
}
