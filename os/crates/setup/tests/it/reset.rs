use pai_bus::Bus;
use pai_msgs::{ClockStamp, TouchEvent, TouchGesture, TouchIntent, TouchSource};
use pai_setup::{
    Watched,
    reset::{self, Effects, Plan, Step, accept},
};
use std::{
    cell::RefCell,
    fs, io,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const CLOCK: &str = "setup-test-boot";
const PROGRAM: &str = env!("CARGO_BIN_EXE_pai-setup");
static NEXT: AtomicU64 = AtomicU64::new(1);

struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "lamp-setup-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::set_permissions(
            self.0.join("memory/locked"),
            fs::Permissions::from_mode(0o700),
        );
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A lamp's worth of personal data under one root, and a file outside it
/// that a link inside points at.
fn lamp(root: &Root) -> Plan {
    for dir in ["memory/days", "tasks", "setup", "outside"] {
        fs::create_dir_all(root.path(dir)).unwrap();
    }
    fs::write(root.path("memory/days/2026-10-15.json"), b"{}").unwrap();
    fs::write(root.path("memory/index.json"), b"{}").unwrap();
    fs::write(root.path("tasks/1.json"), b"{}").unwrap();
    fs::write(root.path("people.json"), b"[]").unwrap();
    fs::write(
        root.path("people.json.new"),
        b"synthetic unfinished ordinary save",
    )
    .unwrap();
    fs::write(
        root.path("people.json.repair.new"),
        b"synthetic unfinished repair",
    )
    .unwrap();
    fs::write(root.path("outside/keep.txt"), b"keep").unwrap();
    symlink(root.path("outside"), root.path("memory/link-to-outside")).unwrap();
    symlink(root.path("outside/keep.txt"), root.path("thread.json")).unwrap();
    fs::write(root.path("setup/done"), b"").unwrap();
    Plan {
        marker: root.path("setup/done"),
        journal: root.path("setup/reset.json"),
        wipe: vec![
            root.path("memory"),
            root.path("tasks"),
            root.path("people.json"),
            root.path("people.json.new"),
            root.path("people.json.repair.new"),
            root.path("thread.json"),
            root.path("schedule"),
        ],
        stop: vec!["/bin/systemctl".into(), "stop".into(), "pai.target".into()],
        reboot: vec!["/bin/systemctl".into(), "reboot".into()],
        detach: vec![],
    }
}

/// The lamp's effects. `parts`: what `systemctl show -p ConsistsOf` prints
/// of `pai.target` (`parts_after` from its second read on), and
/// `lamp-sub.target` is made of `lamp-sub-a.service`; `states`: what
/// `ActiveState` prints, each part `inactive` without it; `fail_read`:
/// nothing can be read. `writes_on_stop`: a part, `pai-voice.service`,
/// writes this file as it stops, as systemd 252 runs it: before a stop that
/// names it returns, else after it (here, at the next command, the reboot).
/// `starters` and `writers`: what `systemctl list-units` lists of
/// `reset::STARTERS` and of `reset::WRITERS` (`writers_after` from the
/// second listing on). `writer`: the unit that writes `writes_on_stop`,
/// `pai-voice.service` without it.
#[derive(Default)]
struct Fake {
    calls: Rc<RefCell<Vec<String>>>,
    argvs: Rc<RefCell<Vec<Vec<String>>>>,
    parts: String,
    parts_after: Option<String>,
    lampos_reads: usize,
    starters: String,
    writers: String,
    writers_after: Option<String>,
    writer_reads: usize,
    writer: Option<String>,
    /// The updater's way back with a self-switch pending: once
    /// `lamp-update.service` is stopped by a stop that comes before any stop
    /// of `lamp-update-back.service`, it restarts the updater, too late for
    /// the final check, and the updater writes this file (at the next
    /// command, the reboot).
    back_worker: Option<PathBuf>,
    back_stopped: bool,
    states: Option<String>,
    fail_read: bool,
    fail_stop: bool,
    fail_reboot: bool,
    /// `systemctl start`, the start in place after a product reset (#4500), fails.
    fail_start: bool,
    /// Emptying [`reset::VOLATILE`] before the start in place fails.
    fail_clear: bool,
    /// Every [`reset::FORGET`] command fails (no `wpa_cli` or `journalctl`).
    fail_forget: bool,
    writes_on_stop: Option<PathBuf>,
    pending: Option<PathBuf>,
    /// How many skills [`reset::remove_installed_skills`] removed in the
    /// product's skills folder, which a test can't reach.
    installed: usize,
    apps: usize,
    /// How many of Hermes's and OpenClaw's per-person files
    /// [`reset::forget_agents`] removed in the lamp's folders.
    agents: usize,
    /// How many engines' homes [`reset::forget_engine_homes`] emptied, and
    /// whether [`reset::forget_agents`] had run before it (#7771).
    homes: usize,
    agents_before_homes: Option<bool>,
    /// The engines' homes or the logs step fails (#8671).
    fail_homes: bool,
    fail_logs: bool,
    /// How many log entries [`reset::forget_logs`] truncated, removed or
    /// emptied, and whether the engines' homes were emptied before it.
    logs: usize,
    homes_before_logs: Option<bool>,
    /// `lampos`'s own manager, as [`reset::agent_manager_unit`] reads it
    /// from `/etc/passwd`; none: no such user.
    manager: Option<String>,
    /// A file the plan wipes, pai-cloud's forwarder token on a lamp, and
    /// whether it was there when [`reset::forget_agents`] ran.
    token: Option<PathBuf>,
    token_at_forget: Option<bool>,
}
impl Effects for Fake {
    fn run(&mut self, argv: &[String]) -> io::Result<()> {
        if let Some(late) = self.pending.take() {
            fs::write(late, b"{\"steps\":\"the factory's\"}").unwrap();
        }
        self.calls.borrow_mut().push(argv[1].clone());
        self.argvs.borrow_mut().push(argv.to_vec());
        if (self.fail_stop && argv[1] == "stop")
            || (self.fail_reboot && argv[1] == "reboot")
            || (self.fail_start && argv[1] == "start")
            || (self.fail_forget
                && (argv[0] == "/usr/sbin/wpa_cli" || argv[0] == "/usr/bin/journalctl"))
        {
            return Err(io::Error::other("refused"));
        }
        if argv[1] == "stop" {
            let names = |unit: &str| argv.iter().any(|named| named == unit);
            if !self.back_stopped
                && names("lamp-update.service")
                && let Some(file) = self.back_worker.take()
            {
                self.pending = Some(file);
            }
            self.back_stopped |= names("lamp-update-back.service");
        }
        if argv[1] == "stop"
            && let Some(file) = self.writes_on_stop.take()
        {
            let writer = self.writer.as_deref().unwrap_or("pai-voice.service");
            if argv.iter().any(|unit| unit == writer) {
                fs::write(file, b"{\"steps\":\"the factory's\"}").unwrap();
            } else {
                self.pending = Some(file);
            }
        }
        Ok(())
    }
    fn read(&mut self, argv: &[String]) -> io::Result<String> {
        self.calls.borrow_mut().push(argv[1].clone());
        self.argvs.borrow_mut().push(argv.to_vec());
        if self.fail_read {
            return Err(io::Error::other("refused"));
        }
        if argv[1] == "list-units" {
            let listed = if argv.iter().any(|unit| unit == "pai-skills-manage.socket") {
                self.starters.clone()
            } else {
                self.writer_reads += 1;
                match &self.writers_after {
                    Some(after) if self.writer_reads > 1 => after.clone(),
                    _ => self.writers.clone(),
                }
            };
            // As systemd lists them: only units the names and patterns asked
            // for match, so a unit left out of a list is never listed.
            return Ok(listed
                .lines()
                .filter(|line| {
                    let unit = line.split_whitespace().find(|word| *word != "\u{25cf}");
                    unit.is_some_and(|unit| argv[6..].iter().any(|asked| glob(asked, unit)))
                })
                .map(|line| format!("{line}\n"))
                .collect());
        }
        if argv[3] == "ActiveState" {
            return Ok(self
                .states
                .clone()
                .unwrap_or_else(|| argv[5..].iter().map(|_| "inactive\n\n").collect()));
        }
        Ok(match argv.last().map(String::as_str) {
            Some("pai.target") => {
                self.lampos_reads += 1;
                match &self.parts_after {
                    Some(after) if self.lampos_reads > 1 => after.clone(),
                    _ => self.parts.clone(),
                }
            }
            Some("lamp-sub.target") => "lamp-sub-a.service\n".into(),
            _ => String::new(),
        })
    }
    fn sync(&mut self) {
        self.calls.borrow_mut().push("sync".into());
    }
    fn force_reboot(&mut self) {
        self.calls.borrow_mut().push("force".into());
    }
    fn clear_volatile(&mut self) -> io::Result<()> {
        self.calls.borrow_mut().push("clear".into());
        if self.fail_clear {
            return Err(io::Error::other("busy"));
        }
        Ok(())
    }
    fn remove_installed_skills(&mut self) -> io::Result<usize> {
        self.calls.borrow_mut().push("skills".into());
        Ok(self.installed)
    }
    fn remove_installed_apps(&mut self) -> io::Result<usize> {
        self.calls.borrow_mut().push("apps".into());
        Ok(self.apps)
    }
    fn retire_rename(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn forget_agents(&mut self) -> io::Result<usize> {
        self.calls.borrow_mut().push("agents".into());
        self.token_at_forget = self.token.as_ref().map(|token| token.exists());
        Ok(self.agents)
    }
    fn forget_engine_homes(&mut self) -> io::Result<usize> {
        self.agents_before_homes = Some(self.calls.borrow().iter().any(|call| call == "agents"));
        if self.fail_homes {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(self.homes)
    }
    fn forget_logs(&mut self) -> io::Result<usize> {
        self.homes_before_logs = Some(self.agents_before_homes.is_some());
        if self.fail_logs {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(self.logs)
    }
    fn agent_manager(&mut self) -> Option<String> {
        self.manager.clone()
    }
}

/// A unit name against a `systemctl` pattern, `*` standing for any run of
/// characters.
fn glob(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

fn root_user() -> bool {
    rustix::process::geteuid().is_root()
}

fn wiped(root: &Root) {
    assert!(
        root.path("memory").is_dir(),
        "a wiped directory keeps itself"
    );
    assert_eq!(fs::read_dir(root.path("memory")).unwrap().count(), 0);
    assert_eq!(fs::read_dir(root.path("tasks")).unwrap().count(), 0);
    assert!(!root.path("people.json").exists());
    assert!(!root.path("people.json.new").exists());
    assert!(!root.path("people.json.repair.new").exists());
    assert!(fs::symlink_metadata(root.path("thread.json")).is_err());
    assert_eq!(fs::read(root.path("outside/keep.txt")).unwrap(), b"keep");
    assert!(!root.path("setup/done").exists());
    assert!(!root.path("setup/reset.json").exists());
}

#[test]
fn a_reset_stops_wipes_removes_the_marker_and_reboots_in_that_order() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake::default();
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert_eq!(
        &steps[..3],
        [Step::Journal, Step::MarkerRemoved, Step::Stopped]
    );
    assert_eq!(
        &steps[steps.len() - 2..],
        [Step::JournalRemoved, Step::Rebooting]
    );
    assert_eq!(
        *fake.calls.borrow(),
        [
            "sync",
            "list-units",
            "show",
            "list-units",
            "stop",
            "agents",
            "skills",
            "apps",
            "sync",
            "sync",
            "reboot"
        ]
    );
}

/// #5929: a reset a person asked for says `reset::RESET_STARTING` first,
/// with nothing of the reset done yet (no journal, the marker there, no
/// command run), within `reset::SAY_WITHIN`; then the reset runs as before.
#[test]
fn a_reset_asked_by_a_hold_is_said_before_anything_is_done() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake::default();
    let calls = Rc::clone(&fake.calls);
    let mut said = Vec::new();
    let steps = reset::said_then_reset(
        &plan,
        &mut fake,
        |line, within| {
            assert!(!plan.journal.exists());
            assert!(plan.marker.exists());
            assert!(calls.borrow().is_empty());
            said.push((line.to_owned(), within));
            Ok(())
        },
        |_| {},
    )
    .unwrap();
    assert_eq!(
        said,
        [(reset::RESET_STARTING.to_owned(), reset::SAY_WITHIN)]
    );
    assert_eq!(reset::RESET_STARTING, "Factory reset starting.");
    assert!(reset::SAY_WITHIN <= Duration::from_secs(6));
    assert_eq!(
        &steps[..3],
        [Step::Journal, Step::MarkerRemoved, Step::Stopped]
    );
    wiped(&root);
}

/// #5929: a line not said (no voice, muted, not in time) never holds the
/// reset back: it runs all the same, and the journal says why.
#[test]
fn a_reset_line_not_said_still_resets() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut lines = Vec::new();
    let steps = reset::said_then_reset(
        &plan,
        &mut Fake::default(),
        |_, _| Err("the voice's say service is not there".into()),
        |line| lines.push(line.to_owned()),
    )
    .unwrap();
    assert!(steps.contains(&Step::Stopped));
    wiped(&root);
    assert!(
        lines
            .iter()
            .any(|line| line.contains("not said") && line.contains("not there")),
        "{lines:?}"
    );
}

/// #5929, Reviewer-two's P2 on #5941: with the real say helper, a voice
/// that never takes its connections (its queue full) holds no part of the
/// reset past `reset::SAY_WITHIN`: the line is not said and the reset runs.
#[test]
fn a_voice_that_never_answers_does_not_hold_the_reset() {
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketType};
    let root = Root::new();
    let plan = lamp(&root);
    let socket = root.0.join("say.sock");
    let address = SocketAddrUnix::new(&socket).unwrap();
    let listener = rustix::net::socket(AddressFamily::UNIX, SocketType::STREAM, None).unwrap();
    rustix::net::bind(&listener, &address).unwrap();
    rustix::net::listen(&listener, 0).unwrap();
    // Fill the queue, never accepted: a blocking connect now waits on Linux.
    let mut queued = Vec::new();
    for _ in 0..8 {
        let one = std::os::unix::net::UnixStream::from(
            rustix::net::socket(AddressFamily::UNIX, SocketType::STREAM, None).unwrap(),
        );
        one.set_nonblocking(true).unwrap();
        if rustix::net::connect(&one, &address).is_err() {
            break;
        }
        queued.push(one);
    }
    let mut lines = Vec::new();
    let started = Instant::now();
    let steps = reset::said_then_reset(
        &plan,
        &mut Fake::default(),
        |line, within| pai_setup::shutdown::say_through(&socket, line, within),
        |line| lines.push(line.to_owned()),
    )
    .unwrap();
    assert!(started.elapsed() <= reset::SAY_WITHIN + Duration::from_secs(1));
    assert!(steps.contains(&Step::Stopped));
    wiped(&root);
    assert!(
        lines.iter().any(|line| line.contains("not said")),
        "{lines:?}"
    );
}

/// #5929: a reset carried on from its journal (a power cut after the hold)
/// says nothing: the person's hold was a boot ago.
#[test]
fn a_reset_carried_on_from_its_journal_says_nothing() {
    let root = Root::new();
    let plan = lamp(&root);
    fs::write(&plan.journal, b"{}").unwrap();
    let mut asked = false;
    reset::said_then_reset(
        &plan,
        &mut Fake::default(),
        |_, _| {
            asked = true;
            Ok(())
        },
        |_| {},
    )
    .unwrap();
    assert!(!asked);
}

/// #5358, Twelve's P2 on #5365: a reset that ends in a reboot wipes the kept
/// journal and leaves the keep its mark with this boot's id, so the reboot's
/// shutdown keeps nothing of the old owner's boot (`pai-journal-keep`).
/// Linux provides the boot id through procfs; the Mac has no such source.
#[cfg(target_os = "linux")]
#[test]
fn a_reset_marks_this_boot_so_its_shutdown_keeps_no_journal() {
    let root = Root::new();
    let mut plan = lamp(&root);
    let kept = root.path("pai-journal");
    fs::create_dir_all(kept.join("last")).unwrap();
    fs::write(kept.join("last/system@a.journal"), b"j").unwrap();
    plan.wipe.push(kept.clone());
    let steps = reset::reset(&plan, &mut Fake::default()).unwrap();
    assert_eq!(steps.last(), Some(&Step::Rebooting));
    assert!(!kept.join("last").exists());
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    assert_eq!(
        fs::read_to_string(kept.join(".forgotten-boot")).unwrap(),
        boot.trim()
    );
}

/// #5500: the reset wipes the owner's two yeses each through a fresh
/// revision kept in the consent folder's state first, so a `consent.set`
/// revision the app saw before the reset (a yes's or a `gone-` one) never
/// matches after it.
#[test]
fn a_reset_leaves_a_fresh_consent_boundary() {
    use pai_msgs::consent;
    let root = Root::new();
    let mut plan = lamp(&root);
    let folder = root.path("consent");
    fs::create_dir_all(&folder).unwrap();
    let held = consent::hold(&folder).unwrap();
    let yes = held
        .keep_yes(consent::FACE_EXPRESSIONS, 5, consent::BY_APP)
        .unwrap();
    let room_before = held.rev(consent::ROOM_SOUNDS).unwrap();
    drop(held);
    for (_, name) in consent::FILES {
        plan.wipe.push(folder.join(name));
    }
    reset::reset(&plan, &mut Fake::default()).unwrap();
    let revs = consent::Revs::read(&folder);
    for (key, name) in consent::FILES {
        assert!(!folder.join(name).exists(), "{name}");
        let after = consent::rev(&folder, key, &revs);
        assert!(after.starts_with(consent::GONE), "{key}: {after}");
        assert_ne!(after, yes);
        assert_ne!(after, format!("{}{yes}", consent::GONE));
        assert_ne!(after, room_before);
    }
}

/// The Reviewer-lead's P2 on #8704: a revision that can't be kept (a folder
/// in the state's temporary's place) never keeps a yes or stops the reset:
/// each yes is wiped, and the reset goes on to its end.
#[test]
fn a_reset_wipes_the_yeses_when_their_revision_cannot_be_kept() {
    use pai_msgs::consent;
    let root = Root::new();
    let mut plan = lamp(&root);
    let folder = root.path("consent");
    fs::create_dir_all(&folder).unwrap();
    let held = consent::hold(&folder).unwrap();
    held.keep_yes(consent::FACE_EXPRESSIONS, 5, consent::BY_APP)
        .unwrap();
    held.keep_yes(consent::ROOM_SOUNDS, 5, consent::BY_VOICE)
        .unwrap();
    drop(held);
    fs::create_dir(folder.join("app-revs.change-next")).unwrap();
    for (_, name) in consent::FILES {
        plan.wipe.push(folder.join(name));
    }
    reset::reset(&plan, &mut Fake::default()).unwrap();
    for (_, name) in consent::FILES {
        assert!(!folder.join(name).exists(), "{name}");
    }
    assert!(!plan.journal.exists(), "the reset ran to its end");
}

/// lamp-29e7 on 26 Oct: `systemctl stop pai.target` returned before the
/// target's parts had stopped, and Voice's onboarding commit, written as it
/// stopped, outlived the wipe, so the customer got no first five minutes.
/// The reset's stop names each part of the target, so each has stopped, and
/// written what it writes, before anything is wiped.
#[test]
fn a_reset_waits_for_every_part_of_the_target_before_wiping() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        parts: "pai-voice.service pai-memory.service\n".into(),
        writes_on_stop: Some(root.path("memory/progress.json")),
        ..Fake::default()
    };
    reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    let argvs = fake.argvs.borrow();
    assert_eq!(
        argvs[1],
        [
            "/bin/systemctl",
            "show",
            "-p",
            "ConsistsOf",
            "--value",
            "pai.target"
        ]
        .map(String::from)
    );
    assert_eq!(
        argvs[3],
        [
            "/bin/systemctl",
            "stop",
            "pai.target",
            "pai-voice.service",
            "pai-memory.service"
        ]
        .map(String::from)
    );
    assert_eq!(
        argvs[4],
        [
            "/bin/systemctl",
            "show",
            "-p",
            "ActiveState",
            "--value",
            "pai-voice.service",
            "pai-memory.service"
        ]
        .map(String::from),
        "each part is read stopped"
    );
    assert_eq!(argvs[5].last().map(String::as_str), Some("pai.target"));
}

/// Reviewer-three's P2 on #3579 (the reviewer-lead's and Second's too):
/// setup serving in its 600 s after setup, an accepted helper's instance and
/// the skills' manager's write wiped paths, and none is part of
/// `pai.target`. What starts them is stopped first, so none starts after
/// they are listed; then they are stopped with the target's parts and read
/// stopped. A helper that writes as it stops has written before the wipe.
#[test]
fn a_reset_stops_the_writers_outside_the_target_after_what_starts_them() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        parts: "pai-voice.service".into(),
        starters: "pai-skills-manage.socket loaded active listening Skills\npai-setup-change.socket loaded inactive dead Change\nlamp-update-back.timer loaded active waiting Back\nlamp-update-back.service loaded active running Back\n".into(),
        writers: "pai-setup.service loaded active running Setup\npai-setup-change@3-1-0.service loaded active running Change\npai-setup-keys@9-9-9.service not-found inactive dead pai-setup-keys@9-9-9.service\n\u{25cf} lamp-update.service loaded failed failed Update\n".into(),
        writer: Some("pai-setup-change@3-1-0.service".into()),
        writes_on_stop: Some(root.path("memory/display-name")),
        ..Fake::default()
    };
    reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    let argvs = fake.argvs.borrow();
    let at = |verb: &str, word: &str| {
        argvs
            .iter()
            .position(|argv| argv[1] == verb && argv.iter().any(|w| w == word))
            .unwrap()
    };
    assert_eq!(argvs[0][6..], reset::STARTERS.map(String::from));
    assert_eq!(
        argvs[1],
        [
            "/bin/systemctl",
            "stop",
            "pai-skills-manage.socket",
            "pai-setup-change.socket",
            "lamp-update-back.timer",
            "lamp-update-back.service"
        ]
        .map(String::from),
        "what starts a writer, the updater's way back included, is stopped first"
    );
    assert!(at("list-units", "pai-setup.service") > 1);
    assert_eq!(
        argvs[at("stop", "pai.target")][2..],
        [
            "pai.target",
            "pai-voice.service",
            "pai-setup.service",
            "pai-setup-change@3-1-0.service",
            "lamp-update.service"
        ]
        .map(String::from),
        "a not-found stub is not named; a failed unit is"
    );
    assert_eq!(
        argvs[at("show", "ActiveState")][5..],
        [
            "pai-skills-manage.socket",
            "pai-setup-change.socket",
            "lamp-update-back.timer",
            "lamp-update-back.service",
            "pai-voice.service",
            "pai-setup.service",
            "pai-setup-change@3-1-0.service",
            "lamp-update.service"
        ]
        .map(String::from),
        "the starters and the writers are read stopped"
    );
}

/// Reviewer-two's control on #3579: the updater's way back, a self-switch
/// pending, restarts `lamp-update.service` once it is stopped, past the final
/// check, and the updater writes the skills' state. The way back is stopped
/// first, before the barrier, so it restarts nothing and the wipe is the
/// last write.
#[test]
fn the_updaters_way_back_restarts_nothing_after_the_barrier() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        starters: "lamp-update-back.timer loaded active waiting Back\nlamp-update-back.service loaded active running Back\n".into(),
        writers: "lamp-update.service loaded active running Update\n".into(),
        back_worker: Some(root.path("memory/skills-state.json")),
        ..Fake::default()
    };
    reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert!(fake.back_stopped);
}

/// Third on #3579: Wi-Fi's rollback copy beside its file (`.lamp-previous`,
/// which the boot's restore puts back) and setup's staging copies go with
/// the file, so no later boot brings the factory's network back; and while a
/// reset is journalled, Wi-Fi puts no old network back.
#[test]
fn a_reset_wipes_the_wifi_copies_and_no_old_network_is_put_back_meanwhile() {
    let root = Root::new();
    let mut plan = lamp(&root);
    let conf = root.path("wpa_supplicant-wlan0.conf");
    plan.wipe.push(conf.clone());
    let copies = [
        "conf.lamp-previous",
        "conf.pai-setup",
        "conf.lamp-setup-tmp",
    ]
    .map(|copy| conf.with_extension(copy));
    for file in copies.iter().chain([&conf]) {
        fs::write(file, b"network={ssid=\"factory\"}").unwrap();
    }
    // And setup's staging copy of a file it writes, cut mid-way (the
    // reviewer-lead's P3).
    let backend = root.path("backend.json");
    let staged = root.path("backend.lamp-setup-tmp");
    plan.wipe.push(backend.clone());
    fs::write(&backend, b"{}").unwrap();
    fs::write(&staged, b"{\"link\":\"the factory's\"}").unwrap();
    reset::reset(&plan, &mut Fake::default()).unwrap();
    wiped(&root);
    for file in copies.iter().chain([&conf, &backend, &staged]) {
        assert!(!file.exists(), "{} kept", file.display());
    }
    let journal = root.path("journal.json");
    assert!(reset::wifi_restore_allowed(&journal).unwrap());
    fs::write(&journal, b"{}").unwrap();
    assert!(!reset::wifi_restore_allowed(&journal).unwrap());
    fs::remove_file(&journal).unwrap();
    symlink(root.path("missing"), &journal).unwrap();
    assert!(!reset::wifi_restore_allowed(&journal).unwrap());
}

/// The parts cannot be read: as a stop that fails, nothing is wiped and the
/// lamp reboots into setup, which finishes the wipe with nothing running.
#[test]
fn parts_that_cannot_be_read_reboot_without_wiping() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        fail_read: true,
        ..Fake::default()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    assert_eq!(steps, [Step::Journal, Step::MarkerRemoved, Step::Rebooting]);
    assert_eq!(*fake.calls.borrow(), ["sync", "list-units", "reboot"]);
    assert!(root.path("setup/reset.json").exists());
    assert!(root.path("people.json").exists());
    reset::resume(&plan, &mut Fake::default()).unwrap();
    wiped(&root);
}

/// A part still running after the stop (Third's check on #1711), or one
/// that became part of the lamp during it: as a stop that fails, nothing is
/// wiped and the lamp reboots into setup, which finishes the wipe at its
/// start. So does a state missing from what systemd printed.
#[test]
fn a_part_not_stopped_or_one_that_joined_leaves_the_wipe_to_setup() {
    for fake in [
        Fake {
            parts: "pai-voice.service pai-memory.service".into(),
            states: Some("inactive\n\ndeactivating\n".into()),
            ..Fake::default()
        },
        Fake {
            parts: "pai-voice.service pai-memory.service".into(),
            states: Some("inactive\n".into()),
            ..Fake::default()
        },
        Fake {
            parts: "pai-voice.service".into(),
            parts_after: Some("pai-voice.service lamp-late.service".into()),
            ..Fake::default()
        },
        Fake {
            writers: "pai-setup.service loaded active running Setup\n".into(),
            writers_after: Some(
                "pai-setup.service loaded inactive dead Setup\npai-setup-keys@1-2-0.service loaded active running Keys\n"
                    .into(),
            ),
            ..Fake::default()
        },
    ] {
        let root = Root::new();
        let plan = lamp(&root);
        let mut fake = fake;
        let steps = reset::reset(&plan, &mut fake).unwrap();
        assert_eq!(steps, [Step::Journal, Step::MarkerRemoved, Step::Rebooting]);
        assert_eq!(
            fake.calls.borrow().last().map(String::as_str),
            Some("reboot")
        );
        assert!(root.path("setup/reset.json").exists());
        assert!(root.path("people.json").exists());
        reset::resume(&plan, &mut Fake::default()).unwrap();
        wiped(&root);
    }
}

/// The keeper's stop is not systemd's: it is run as the plan has it, and no
/// parts are asked for. A unit already named, or a printed word that reads
/// as an option, is not added; a part that is a target brings its own.
#[test]
fn only_a_systemctl_stop_of_a_target_names_its_parts() {
    let mut fake = Fake::default();
    let keeper: Vec<String> = ["/usr/bin/pai-keeper", "stop", "lamp"]
        .map(String::from)
        .into();
    reset::stop_and_wait(&keeper, &mut fake).unwrap();
    assert_eq!(*fake.argvs.borrow(), [keeper]);
    let mut fake = Fake {
        parts: "pai.target --now pai-voice.service lamp-sub.target".into(),
        ..Fake::default()
    };
    let product: Vec<String> = ["/usr/bin/systemctl", "stop", "pai.target"]
        .map(String::from)
        .into();
    reset::stop_and_wait(&product, &mut fake).unwrap();
    let argvs = fake.argvs.borrow();
    let stop = argvs.iter().find(|argv| argv[1] == "stop").unwrap();
    assert_eq!(
        *stop,
        [
            "/usr/bin/systemctl",
            "stop",
            "pai.target",
            "pai-voice.service",
            "lamp-sub.target",
            "lamp-sub-a.service"
        ]
        .map(String::from)
    );
}

#[test]
fn a_failed_stop_reboots_at_once_into_setup_which_finishes_the_wipe() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        fail_stop: true,
        ..Fake::default()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    assert_eq!(steps, [Step::Journal, Step::MarkerRemoved, Step::Rebooting]);
    assert_eq!(
        *fake.calls.borrow(),
        ["sync", "list-units", "show", "list-units", "stop", "reboot"]
    );
    // No marker, so the keeper starts only setup; the data is still there.
    assert!(!root.path("setup/done").exists());
    assert!(root.path("setup/reset.json").exists());
    assert!(root.path("people.json").exists());

    let mut start = Fake::default();
    let steps = reset::resume(&plan, &mut start).unwrap();
    wiped(&root);
    assert!(!steps.contains(&Step::Rebooting));
    assert_eq!(
        *start.calls.borrow(),
        ["list-units", "agents", "skills", "apps", "sync", "sync"]
    );
    // Nothing left to finish.
    assert!(
        reset::resume(&plan, &mut Fake::default())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_wipe_that_fails_halfway_keeps_the_journal_until_setup_finishes_it() {
    let root = Root::new();
    let plan = lamp(&root);
    let locked = root.path("memory/locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("inside.json"), b"{}").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    if root_user() {
        // Root ignores the mode this test takes away.
        return;
    }
    let mut fake = Fake::default();
    let error = reset::reset(&plan, &mut fake).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{error}");
    // It still reboots: a lamp left dark with no marker would wait for a hand.
    assert_eq!(
        fake.calls.borrow().last().map(String::as_str),
        Some("reboot")
    );
    // The marker went first, so a reboot now comes back into setup, and the
    // journal says the wipe is unfinished.
    assert!(root.path("setup/reset.json").exists());
    assert!(!root.path("setup/done").exists());

    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    reset::resume(&plan, &mut Fake::default()).unwrap();
    wiped(&root);
}

#[test]
fn a_reboot_command_that_fails_falls_back_to_a_forced_reboot() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        fail_reboot: true,
        ..Fake::default()
    };
    reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    let calls = fake.calls.borrow();
    assert_eq!(calls[calls.len() - 2..], ["reboot", "force"]);
}

#[test]
fn a_link_on_the_way_to_a_wiped_path_is_never_followed() {
    let root = Root::new();
    lamp(&root);
    // `linked` points outside; a path through it must wipe nothing there.
    fs::create_dir_all(root.path("outside/store")).unwrap();
    fs::write(root.path("outside/store/keep.json"), b"{}").unwrap();
    symlink(root.path("outside"), root.path("linked")).unwrap();
    assert!(reset::wipe(&root.path("linked/store")).is_err());
    assert_eq!(
        fs::read(root.path("outside/store/keep.json")).unwrap(),
        b"{}"
    );
}

#[test]
fn without_a_journal_the_start_touches_nothing() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake::default();
    assert!(reset::resume(&plan, &mut fake).unwrap().is_empty());
    assert!(fake.calls.borrow().is_empty());
    assert!(root.path("people.json").exists());
    assert!(root.path("setup/done").exists());
}

#[test]
fn a_plan_never_wipes_software_system_or_shallow_paths() {
    let root = Root::new();
    let good = lamp(&root);
    good.check().unwrap();
    let with = |wipe: &str| Plan {
        wipe: vec![PathBuf::from(wipe)],
        ..good.clone()
    };
    for path in [
        "/opt/pai/voice/release",
        "/etc/lampOS/update/key.pub",
        "/etc/pai",
        "/usr/local/share/x",
        "/home/orangepi/data",
        "/var/lib",
        "/var",
        "var/lib/lampos-memory",
        "/var/lib/../lib/lampos-memory",
        "/var/lib/./lampos-memory",
        "/var/lib/pai-memory/",
    ] {
        assert!(with(path).check().is_err(), "{path}");
    }
    assert!(with("/var/lib/pai-memory").check().is_ok());
    let journal_inside = Plan {
        journal: good.wipe[0].join("reset.json"),
        ..good.clone()
    };
    assert!(journal_inside.check().is_err());
    let relative_command = Plan {
        stop: vec!["systemctl".into(), "stop".into()],
        ..good.clone()
    };
    assert!(relative_command.check().is_err());
    let nothing = Plan {
        wipe: vec![],
        ..good.clone()
    };
    assert!(nothing.check().is_err());
    // A refused plan touches nothing.
    assert!(reset::reset(&with("/var"), &mut Fake::default()).is_err());
    assert!(root.path("people.json").exists());
}

/// Every store of the person's that a part keeps, as lamp-4ace's units set
/// it or as the part's own default has it. A part that adds a store adds it
/// here and to the plan.
const PERSON_STORES: [&str; 56] = [
    // lamp-4ace's units.
    "/var/lib/pai-memory",
    "/var/lib/pai-eyes/people.json",
    // Interrupted ordinary saves and atomic repairs contain face prints too.
    "/var/lib/pai-eyes/people.json.new",
    "/var/lib/pai-eyes/people.json.repair.new",
    // Face prints the eyes could not read and set aside, never dropped
    // (#1505): a factory reset must not leave them behind.
    "/var/lib/pai-eyes/set-aside",
    // Faces added from photos, not yet agreed to by their person, beside
    // the people's file (#1968): `photo::Unconfirmeds::beside`.
    "/var/lib/pai-eyes/people.json.from-photos",
    // Its staging copy, left by a save cut between its write and its rename
    // (`photo::Unconfirmeds::staging`): names and prints too.
    "/var/lib/pai-eyes/people.json.from-photos.new",
    // The face reads of a labelled session (`pai-eyes --seems-log`, #1671),
    // the one path the eyes take for it (`seems_log::PATH`).
    "/var/lib/pai-eyes/seems.log",
    // When a face was at the lamp, glance by glance, for the change bar's
    // replay (`pai-eyes --glance-log`), the one path the eyes take for it
    // (`glance_log::PATH`).
    "/var/lib/pai-eyes/glance.log",
    // The owner's voice print for the linked services' sends, beside the
    // faces, and its half-written copy (`owner_voice::PATH`,
    // `PAI_SAME_VOICE_FOR=services`).
    "/var/lib/pai-eyes/owner-voice.json",
    "/var/lib/pai-eyes/owner-voice.json.new",
    // A vision evaluation's recordings (`pai-eyes --record on`,
    // `record::DIR`: participants' frames and their likeness by name) and
    // its own people file with its save, repair and photo siblings
    // (`tools/vision-session.sh`: participants' face prints), #9325.
    "/var/lib/pai-eyes/record",
    "/var/lib/pai-eyes/eval-people.json",
    "/var/lib/pai-eyes/eval-people.json.new",
    "/var/lib/pai-eyes/eval-people.json.repair.new",
    "/var/lib/pai-eyes/eval-people.json.from-photos",
    "/var/lib/pai-eyes/eval-people.json.from-photos.new",
    "/var/lib/pai-tasks/store",
    "/var/lib/pai-tasks/targets.json",
    // The person's parts of Harness under the tasks part's HOME (the fifth
    // on #1016): the sign-in, the pairings and what they left. Not
    // `.harness` whole, which is Harness itself, the CLI and its own Node
    // (Nine on #1016, 16:0x, from a real install on lamp-75c9).
    "/var/lib/pai-tasks/.harness/auth",
    "/var/lib/pai-tasks/.harness/connections",
    "/var/lib/pai-tasks/.harness/computer-id",
    "/var/lib/pai-tasks/.harness/cli/data",
    "/var/lib/pai-tasks/.harness/agent-messages",
    "/var/lib/pai-tasks/.harness/hook-routes",
    "/var/lib/pai-tasks/.harness/logs",
    "/var/lib/pai-schedule/store",
    // Daily routine claims and durable output restrictions belong to this
    // owner even when their switches are currently off.
    "/var/lib/pai-skills-state",
    // The skills a paired computer pushed, and the owner's yes to any that
    // sees the picture, kept beside them (piece B, Reviewer-three's P2 on
    // #4514): the next owner's lamp has neither.
    "/var/lib/pai/skills-dev",
    "/var/lib/pai-output-caps",
    "/var/lib/pai-policy",
    // The person's linked services' tokens (Queue #4710), pai-services'
    // store: `store::DIR` in crates/services/src/store.rs.
    "/var/lib/pai-services",
    "/var/lib/pai/voice/sessions",
    "/var/lib/pai/voice/onboarding",
    // The person's yes to music and laughter on a lamp with no privacy
    // slide, read by pai-ears (#1722 item 1, docs/onboarding.md).
    "/var/lib/pai/consent/room-sounds.json",
    "/var/lib/pai/consent/face-expressions.json",
    // The owner's yes to what the lamp sees for its skills, read by
    // pai-seen (#6543, Fourteen's ruling, docs/seen.md).
    "/var/lib/pai/consent/seen-activity.json",
    // The app's desk noticing mark beside it (Twelve's P2 on #7551): one
    // from a clock far ahead would refuse every app yes after the reset.
    "/var/lib/pai/consent/seen-activity-mark.json",
    "/var/lib/pai/voice/schedule-delivery",
    // Each reminder's offline clip, its words as sound (`PAI_OFFLINE_RINGS`,
    // #8708): `ring_clips::DIR` in crates/voice/src/ring_clips.rs, inside
    // the delivery folder above, which the plan wipes (#7771).
    "/var/lib/pai/voice/schedule-delivery/ring-clips",
    "/var/lib/pai/voice/first-output",
    "/run/pai-voice/thread.json",
    // The voice's default for the task news it has told (reviewer, #817):
    // `DEFAULT_TOLD` in crates/voice/src/task_news.rs.
    "/var/lib/pai/voice/tasks-told",
    // Skills made by voice, kept unconfirmed (`PAI_MAKE_SKILL`, #2011): their
    // names and words come from the person's requests (the reviewer's P2-2
    // on #2011), `made_skill::DIRECTORY` in crates/voice/src/made_skill.rs.
    "/var/lib/pai/voice/made-skills",
    // The person's light the ring keeps with `PAI_LIGHT_KEEP=on` (#1468):
    // the folder, so a `person.json.new` a power cut left goes too.
    "/var/lib/pai/light",
    // The journal the image keeps on the eMMC (`pai-journal-keep`): a
    // first-time setup's (#5144), the last two boots' (#2602, #5358) and a
    // fault's last lines (#8713). Their lines can hold what the person said.
    "/var/lib/pai-journal/setup",
    "/var/lib/pai-journal/last",
    "/var/lib/pai-journal/previous",
    "/var/lib/pai-journal/fault",
    // What setup saves, and its marker: the user's key, to the voice and to
    // the Policy (the owner, #806, 16:13), and the name.
    "/etc/pai/voice/credential",
    // The person's own DeepSeek and Deepgram keys (#2094), the folder the
    // voice loads whole: `keys::FOLDER` in crates/setup/src/keys.rs.
    "/etc/pai/voice/own",
    "/etc/pai/policy/jev.key",
    // The name and the owner's place from the app beside it (#4333), in the
    // person's folder the plan empties whole (#7771).
    "/etc/pai/person/name",
    "/etc/pai/person/place",
    "/etc/wpa_supplicant/wpa_supplicant-wlan0.conf",
    "/var/lib/pai-setup/done",
];

#[test]
fn the_example_plan_wipes_every_store_of_the_person() {
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-example.json")).unwrap();
    plan.check().unwrap();
    for store in PERSON_STORES.map(Path::new) {
        assert!(
            plan.marker == store || plan.wipe.iter().any(|wiped| store.starts_with(wiped)),
            "{} is not in the reset plan",
            store.display()
        );
    }
    // What makes the lamp itself is kept: its update key.
    let kept = Path::new("/etc/lampOS/update/key.pub");
    assert!(
        !plan.wipe.iter().any(|wiped| kept.starts_with(wiped)),
        "{} is wiped",
        kept.display()
    );
}

#[test]
fn lamp_06c1_uses_the_product_reset_plan() {
    let plan = include_str!("../../../../deploy/lamp-06c1/reset-plan.json");
    assert_eq!(plan, include_str!("../../fixtures/reset-plan-product.json"));
    let serve: pai_setup::serve::Config =
        serde_json::from_str(include_str!("../../../../deploy/lamp-06c1/serve.json")).unwrap();
    let provider: serde_json::Value =
        serde_json::from_str(include_str!("../../../../deploy/lamp-06c1/provider.json")).unwrap();
    let plan: Plan = serde_json::from_str(plan).unwrap();
    assert_eq!(plan.marker, serve.marker);
    assert_eq!(serve.marker, Path::new("/var/lib/pai-setup/done"));
    assert_eq!(serve.credential, Path::new("/etc/pai/voice/credential"));
    assert_eq!(serve.name, Path::new("/etc/pai/person/name"));
    // A reset clears the owner's volume override, keeping the factory pin,
    // bench record and the report written by the factory's step 4.
    let speaker = Path::new("/etc/systemd/system/pai-cmedia-speaker.service.d");
    assert!(plan.wipe.contains(&speaker.join("zzz-loudness-boost.conf")));
    for kept in [
        PathBuf::from("/var/lib/lamp-test"),
        PathBuf::from("/var/lib/pai/selftest"),
        speaker.join("zz-factory-speaker.conf"),
    ] {
        for wiped in &plan.wipe {
            assert!(
                !kept.starts_with(wiped) && !wiped.starts_with(&kept),
                "{wiped:?} overlaps {kept:?}"
            );
        }
    }
    assert_eq!(
        serve.credential,
        Path::new(provider["credential_file"].as_str().unwrap())
    );
    for path in [serve.credential, serve.name, serve.policy_key] {
        assert!(
            plan.wipe.iter().any(|wipe| path.starts_with(wipe)),
            "{}",
            path.display()
        );
    }
}

#[test]
fn current_reset_plans_wipe_people_and_both_temporaries_without_widening_the_directory() {
    let home = Path::new("/var/lib/pai-eyes");
    let files = ["people.json", "people.json.new", "people.json.repair.new"];
    for source in [
        include_str!("../../fixtures/reset-plan-product.json"),
        include_str!("../../fixtures/reset-plan-example.json"),
        include_str!("../../../../deploy/lamp-06c1/reset-plan.json"),
    ] {
        let plan: Plan = serde_json::from_str(source).unwrap();
        plan.check().unwrap();
        for file in files {
            assert!(plan.wipe.contains(&home.join(file)), "missing {file}");
        }
        assert!(!plan.wipe.iter().any(|path| home.starts_with(path)));
        let root = Root::new();
        let directory = root.0.join(home.strip_prefix("/").unwrap());
        fs::create_dir_all(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        for file in files {
            fs::write(directory.join(file), b"synthetic private face state").unwrap();
        }
        let kept = directory.join("people.json.repair.new.keep");
        fs::write(&kept, b"unrelated synthetic setting").unwrap();
        for path in &plan.wipe {
            reset::wipe(&root.0.join(path.strip_prefix("/").unwrap())).unwrap();
        }
        for file in files {
            assert!(
                fs::symlink_metadata(directory.join(file)).is_err(),
                "{file}"
            );
        }
        assert_eq!(fs::read(kept).unwrap(), b"unrelated synthetic setting");
        assert_eq!(
            fs::metadata(directory).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}

/// A save of the faces from photos cut between its write and its rename
/// leaves `people.json.from-photos.new`, names and prints in it: the product
/// reset takes it with the file, and nothing else beside them.
#[test]
fn a_product_reset_removes_the_photo_faces_staging_copy() {
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    plan.check().unwrap();
    let root = Root::new();
    let directory = root.0.join("var/lib/pai-eyes");
    fs::create_dir_all(&directory).unwrap();
    let files = ["people.json.from-photos", "people.json.from-photos.new"];
    for file in files {
        fs::write(directory.join(file), br#"{"name":"Rin","print":[0.5]}"#).unwrap();
    }
    let kept = directory.join("people.json.from-photos.new.keep");
    fs::write(&kept, b"unrelated synthetic setting").unwrap();
    for path in &plan.wipe {
        reset::wipe(&root.0.join(path.strip_prefix("/").unwrap())).unwrap();
    }
    for file in files {
        assert!(
            fs::symlink_metadata(directory.join(file)).is_err(),
            "{file}"
        );
    }
    assert_eq!(fs::read(kept).unwrap(), b"unrelated synthetic setting");
}

/// #8708, the first builder's add 1: the offline ring clips are the
/// person's reminders as sound, so a product reset takes them all through
/// their `schedule-delivery` parent (#7771: no plan slot of their own), and
/// leaves the speech cache's own lines beside
/// them (the lamp's fixed lines, nobody's words).
#[test]
fn a_product_reset_leaves_no_ring_clips() {
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    plan.check().unwrap();
    let root = Root::new();
    let voice = root.0.join("var/lib/pai/voice");
    let clips = voice.join("schedule-delivery/ring-clips");
    fs::create_dir_all(&clips).unwrap();
    let store = "0123456789abcdef0123456789abcdef";
    for name in [
        format!("{store}-4.wav"),
        format!("{store}-4.json"),
        format!("{store}-7.wav"),
        format!("{store}-7.tmp"),
    ] {
        fs::write(clips.join(name), b"RIFF synthetic: Take your pills.").unwrap();
    }
    let cache = voice.join("tts-cache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("line.wav"), b"RIFF the lamp's own line").unwrap();
    for path in &plan.wipe {
        reset::wipe(&root.0.join(path.strip_prefix("/").unwrap())).unwrap();
    }
    let left: Vec<_> = fs::read_dir(&clips)
        .map(|entries| entries.flatten().map(|entry| entry.file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
    assert!(
        cache.join("line.wav").is_file(),
        "the speech cache is the lamp's"
    );
}

/// Harness's real layout under the tasks part's home (Nine on #1016, from
/// installing it on lamp-75c9): the product plan's Harness paths, run by
/// the real wipe, take the previous owner's sign-in, pairings and logs and
/// leave Harness itself (its CLI, its own Node, its wrapper) able to run.
#[test]
fn a_reset_takes_harness_sign_in_and_pairings_and_keeps_harness_itself() {
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    let root = Root::new();
    let harness = root.path(".harness");
    let files = [
        // Harness itself.
        ("cli/cli.js", true),
        ("runtime/node-v22/bin/node", true),
        ("bin/harness", true),
        // The person's.
        ("auth/session.json", false),
        ("connections/office-mac.json", false),
        ("computer-id", false),
        ("cli/data/autonomous-device-connections.json", false),
        ("agent-messages/1.json", false),
        ("hook-routes/claude.json", false),
        ("logs/harnessd.log", false),
    ];
    for (file, _) in files {
        let path = harness.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"x").unwrap();
    }
    let home = Path::new("/var/lib/pai-tasks/.harness");
    let mut wiped_here = 0;
    for path in &plan.wipe {
        if let Ok(part) = path.strip_prefix(home) {
            reset::wipe(&harness.join(part)).unwrap();
            wiped_here += 1;
        }
    }
    assert_eq!(wiped_here, 7);
    assert!(
        !plan.wipe.iter().any(|path| path == home),
        "not .harness whole"
    );
    for (file, kept) in files {
        assert_eq!(harness.join(file).exists(), kept, "{file}");
    }
}

/// Every folder the product keeps across a boot, the tmpfiles' `d` and `D`
/// lines and each product unit's `StateDirectory=`, is the reset's: the
/// shipped plan wipes it, a folder above it, or what in it is the person's
/// (its marker and journal count). So is each `/var/lib` path the product's
/// files name, outside a comment or InaccessiblePaths, in any unit, drop-in
/// or setting, a flag's or a switch's (`--dir /var/lib/pai/skills`):
/// a part can keep a store in a folder no tmpfiles line or `StateDirectory=`
/// makes, as the skills made by voice are (the Queue, #4710, 1 Nov 02:4x).
/// The rest is on [`KEPT`], each with why, and a path in a kept folder is
/// kept. A new data folder fails this until the plan or the list names it,
/// so it fails on a Mac, not after a reset on a lamp (Reviewer-three's P3
/// beside #4542: `/var/lib/pai/skills-dev` on #4514).
#[test]
fn every_product_data_folder_is_wiped_by_the_reset_or_kept_for_a_reason() {
    const KEPT: [(&str, &str); 11] = [
        // The Store apps (#7415, piece C): nothing is installed while
        // PAI_STORE_APPS is off, which it is in the product. The wipe of
        // every app's code, data and marks is the apps' own piece 8 (the
        // reset plan's Migrate), owed before the switch goes on anywhere
        // but a test lamp. `/opt/pai/apps` (the apps' code, root's) is
        // no tmpfiles line any more (#7920: `pai-apps-manage folders`, run by
        // pai-apps-folders.service, makes it and the two `/var/lib` folders
        // below), so this scan does not see it: piece 8 names it in the plan.
        // `/var/lib/pai-apps-staging` is named by pai-cloud's unit (its ReadWritePaths, #7956), so it is kept
        ("/var/lib/pai-apps-staging", "staged packages, off: piece 8"),
        ("/var/lib/paiapp-", "app data, off: piece 8"),
        ("/var/lib/paiapp-%i", "app data, off: piece 8"),
        ("/var/lib/pai-apps-state", "the apps' marks, off: piece 8"),
        // The factory's self-test record, kept on purpose (install.md).
        ("/var/lib/pai-selftest", "the self-test's runs"),
        // Each servo's highest load and temperature a day (#4501,
        // `peaks::DIR`): the servos' wear, a fact of this lamp like the
        // self-test's runs, which goes on with the next owner.
        ("/var/lib/pai-body", "the servos' wear"),
        // The product's skills, which install and each round put back. A
        // skill put on from a package there, made by voice or from the
        // Store, is the person's: the reset removes it in its own step
        // (`reset::remove_installed_skills`, #4839), not as a plan path.
        ("/var/lib/pai/skills", "the product's skills"),
        // The updater's records: the builds, its state, its lock.
        ("/var/lib/lampos-update", "the update's records"),
        // PulseAudio's client setting (#4487), no one's data.
        ("/etc/pulse", "the image's sound setting"),
        ("/etc/pulse/client.conf.d", "the image's sound setting"),
        // Phonon's `StateDirectory=` (pai-phonon.service): the model and
        // voices only, fetched from pinned commits and checked by sha256;
        // no person's data. The chosen voice is in the keys the reset wipes.
        ("/var/lib/pai-phonon", "Phonon's model and voices only"),
    ];
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    let mut folders: Vec<String> = fs::read_to_string(product.join("pai.conf"))
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("d ").or_else(|| line.strip_prefix("D ")))
        .filter_map(|rest| rest.split_whitespace().next())
        .filter(|folder| !folder.starts_with("/run/"))
        .map(String::from)
        .collect();
    for entry in fs::read_dir(&product).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|kind| kind != "service") {
            continue;
        }
        for line in fs::read_to_string(&path).unwrap().lines() {
            if let Some(names) = line.trim().strip_prefix("StateDirectory=") {
                folders.extend(
                    names
                        .split_whitespace()
                        .map(|name| format!("/var/lib/{name}")),
                );
            }
        }
    }
    // Every file under deploy/product but its README: the units, the
    // `.path` and `.target`, the drop-ins and the settings (Third's note on
    // #4837: those named only stores the plan wipes, until a later one).
    let mut named = Vec::new();
    let mut files = Vec::new();
    let mut folders_left = vec![product.clone()];
    while let Some(folder) = folders_left.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders_left.push(path);
            } else if path.extension().is_none_or(|kind| kind != "md") {
                files.push(path);
            }
        }
    }
    assert!(
        files
            .iter()
            .any(|path| path.ends_with("pai-setup-done.path"))
            && files
                .iter()
                .any(|path| path.ends_with("settings/records.json")),
        "the product's files were walked: {files:?}"
    );
    for path in files {
        // Only the frozen updater units still declare access to the retained
        // side. Check those exact stores against the migration inventory and
        // account for the live side below. Other users of old paths must fail.
        let unit = path.strip_prefix(&product).unwrap().to_str().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let (access, other): (Vec<_>, Vec<_>) = text.lines().partition(|line| {
            line.starts_with("ReadWritePaths=")
                && matches!(unit, "lamp-update.service" | "lamp-update-apply.service")
        });
        named.extend(product_file_data_paths(&other.join("\n")));
        for store in product_file_data_paths(&access.join("\n")) {
            let live = match (unit, store.as_str()) {
                ("lamp-update-apply.service", "/var/lib/lampOS") => {
                    // Parent of the retained skills tree, not a store itself.
                    named.push("/var/lib/pai".to_owned());
                    continue;
                }
                ("lamp-update.service", "/var/lib/lampOS/skills") => "/var/lib/pai/skills",
                ("lamp-update.service", "/var/lib/lampos-skills-state") => {
                    "/var/lib/pai-skills-state"
                }
                _ => {
                    named.push(store);
                    continue;
                }
            };
            assert!(pai_update::private_stores::valid_pair(
                &store[1..],
                &live[1..]
            ));
            named.push(live.to_owned());
        }
    }
    assert!(
        named.iter().any(|path| path == "/var/lib/pai/skills"),
        "the units' paths were read: {named:?}"
    );
    folders.extend(named);
    folders.sort();
    folders.dedup();
    assert!(
        folders.iter().any(|folder| folder == "/var/lib/pai-memory"),
        "the product's folders were read: {folders:?}"
    );
    for (kept, why) in KEPT {
        assert!(
            folders.iter().any(|folder| folder == kept),
            "{kept} ({why}) is no longer a product folder: take it off the list"
        );
    }
    let wiped: Vec<&Path> = plan
        .wipe
        .iter()
        .chain([&plan.marker, &plan.journal])
        .map(PathBuf::as_path)
        .collect();
    let unnamed: Vec<&String> = folders
        .iter()
        .filter(|folder| {
            let folder = Path::new(folder.as_str());
            !wiped
                .iter()
                .any(|path| folder.starts_with(path) || path.starts_with(folder))
        })
        .filter(|folder| {
            !KEPT
                .iter()
                .any(|(kept, _)| Path::new(folder).starts_with(kept))
        })
        .collect();
    assert!(
        unnamed.is_empty(),
        "kept across a boot, neither wiped by the product's reset plan nor on its keep list: {unnamed:?}"
    );
    // #7771: a store named only in code, a `const` or `static` of a crate's
    // source, never in deploy/product (the voice's `marked` and
    // `history-marks.json`, the engines' homes), slipped past the scan
    // above. Each is wiped by the plan, forgotten in a code step of the
    // reset, or kept for a reason.
    let named_in_code = var_lib_constants();
    assert!(
        named_in_code
            .iter()
            .any(|path| path == "/var/lib/pai/voice/marked"),
        "the crates' constants were read: {named_in_code:?}"
    );
    for (kept, why) in KEPT_IN_CODE.iter().chain(FORGOTTEN_IN_CODE.iter()) {
        assert!(
            named_in_code
                .iter()
                .any(|path| Path::new(path).starts_with(kept)),
            "{kept} ({why}) is no longer named in code: take it off the list"
        );
    }
    let unnamed: Vec<&String> = named_in_code
        .iter()
        .filter(|named| {
            let named = Path::new(named.as_str());
            !wiped
                .iter()
                .any(|path| named.starts_with(path) || path.starts_with(named))
        })
        .filter(|named| {
            !KEPT
                .iter()
                .chain(KEPT_IN_CODE.iter())
                .chain(FORGOTTEN_IN_CODE.iter())
                .any(|(kept, _)| Path::new(named.as_str()).starts_with(kept))
        })
        .collect();
    assert!(
        unnamed.is_empty(),
        "named in a crate's code, neither wiped by the product's reset plan nor forgotten by a code step nor kept for a reason: {unnamed:?}"
    );
}

/// Paths named as data, not paths a systemd unit hides from its process.
/// A hidden path named by another directive or file still counts as data.
fn product_file_data_paths(text: &str) -> Vec<String> {
    let mut named = Vec::new();
    let mut hidden_continuation = false;
    for line in text.lines() {
        let line = line.trim_start();
        if line.starts_with('#') {
            continue;
        }
        let hidden = hidden_continuation
            || line
                .split_once('=')
                .is_some_and(|(key, _)| key.trim_end() == "InaccessiblePaths");
        hidden_continuation = hidden && line.trim_end().ends_with('\\');
        if hidden {
            continue;
        }
        for (at, _) in line.match_indices("/var/lib/") {
            let named_path: String = line[at..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || "_.@-/".contains(*c))
                .collect();
            named.push(named_path.trim_end_matches(['/', '.']).to_owned());
        }
    }
    named
}

#[test]
fn reset_data_scan_excludes_hidden_paths_but_keeps_other_uses_of_them() {
    let unit = r#"
# /var/lib/commented
InaccessiblePaths=-/var/lib/hidden /var/lib/shared \
# A comment inside a continued directive.
    -/var/lib/also-hidden
  InaccessiblePaths = /var/lib/spaced-hidden
ReadWritePaths=/var/lib/shared
Environment=STORE=/var/lib/new-store
ExecStart=/bin/tool InaccessiblePaths=/var/lib/argument-store
"#;
    assert_eq!(
        product_file_data_paths(unit),
        [
            "/var/lib/shared",
            "/var/lib/new-store",
            "/var/lib/argument-store",
        ]
    );
}

/// What a crate's code keeps under `/var/lib` and the reset leaves, each
/// for a reason (#7771).
const KEPT_IN_CODE: [(&str, &str); 15] = [
    // PARKED (#8906, #8671): the ring clips' folder before #8671, no plan
    // path. The voice's start removes it
    // (`ring_clips::OLD_DIR`), so a reset run before that start leaves it
    // only until the next.
    (
        "/var/lib/pai/voice/ring-clips",
        "removed at the voice's start",
    ),
    // The voice's own counts and system lines, no one's words.
    ("/var/lib/pai/voice/day-tally", "numbers only"),
    (
        "/var/lib/pai/voice/language-said",
        "which language line was said",
    ),
    // #10737: when the language or the voice was last changed out loud,
    // unix seconds only, so the 3-in-10-minutes bound holds across a reset.
    (
        "/var/lib/pai/voice/language-asked",
        "the out-loud changes' send times, numbers only",
    ),
    ("/var/lib/pai/voice/tts-cache", "the system's own lines"),
    ("/var/lib/pai/voice/update-cue", "the update's ring cue"),
    // #8125's fallback (Friday, 19:00 on #7771): its epoch is how the voice
    // notices a reset and sends the account's delete a failed reset left
    // owed; it holds hashes and turn ids, never words, and empties itself.
    (
        "/var/lib/pai/voice/history-forget.json",
        "#8125's account delete fallback",
    ),
    // The failure lines a moved lamp's voice says (#2943), software.
    (
        "/var/lib/pai/voice/notices",
        "the voice's recorded failure lines",
    ),
    // The factory's self-test record, kept on purpose (install.md).
    ("/var/lib/pai/selftest", "the self-test's runs"),
    // The Hermes gateway's loopback key, made by the lamp's own unit.
    (
        "/var/lib/pai-hermes-gateway",
        "the gateway's own loopback key",
    ),
    // Phonon's model and voices (the first builder, #7771).
    (
        "/var/lib/pai-phonon",
        "Phonon's model and voices only, fetched from pinned commits and checked by sha256; no person data; the chosen voice is in the keys the reset wipes",
    ),
    // Setup's first-update hold, a time, removed when that round ends.
    ("/var/lib/pai-setup/first-update", "the first update's hold"),
    // Harness's program and its pin, which install puts on.
    ("/var/lib/pai-tasks/.local", "Harness's program"),
    ("/var/lib/pai-tasks/harness-hold.env", "Harness's pin"),
    // Each skill run's folder, removed after its run (skill_run.rs).
    ("/var/lib/pai-tasks/runs", "removed after each run"),
];

/// What a crate's code keeps under `/var/lib` that a code step of the reset
/// forgets, not a plan path.
const FORGOTTEN_IN_CODE: [(&str, &str); 15] = [
    ("/var/lib/pai-hermes", "reset::forget_agents"),
    // The Hermes a pin change moved aside, removed whole.
    ("/var/lib/pai-hermes.old", "reset::forget_agents"),
    // The Hermes a cut-off pin bump staged, removed whole (#9305).
    ("/var/lib/pai-hermes.new", "reset::forget_agents"),
    ("/var/lib/pai-openclaw", "reset::forget_agents"),
    // OpenClaw's staged trees, whole OpenClaw homes, and an interrupted
    // switch's receipt, each removed whole (the first builder, #7771).
    ("/var/lib/pai-openclaw.old", "reset::forget_agents"),
    ("/var/lib/pai-openclaw.next", "reset::forget_agents"),
    ("/var/lib/pai-openclaw.interrupted", "reset::forget_agents"),
    (
        "/var/lib/pai-openclaw.interrupted-id",
        "reset::forget_agents",
    ),
    ("/var/lib/pai-agents", "reset::forget_engine_homes"),
    // Codex's and Claude Code's folders, a tap's installs (#9646, #9647).
    ("/var/lib/pai-codex", "reset::forget_agents"),
    ("/var/lib/pai-claude", "reset::forget_agents"),
    // Gemini CLI's folder, a tap's install (#10676).
    ("/var/lib/pai-gemini", "reset::forget_agents"),
    // Grok's folder, a tap's install (#10734).
    ("/var/lib/pai-grok", "reset::forget_agents"),
    // OpenCode's folder, a tap's install (#10733).
    ("/var/lib/pai-opencode", "reset::forget_agents"),
    // The kept Hermes session's id and counts; the session itself goes
    // with Hermes's sessions in reset::forget_agents.
    (
        "/var/lib/pai-tasks/hermes-direct.json",
        "the kept session's id, its session forgotten",
    ),
];

/// Every `/var/lib/...` path a `const` or `static` of a crate's source
/// names (a crate's `src`, its test files left out), trailing `/` or `.`
/// cut.
fn var_lib_constants() -> Vec<String> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let declares = |line: &str| {
        let line = line
            .strip_prefix("pub(crate) ")
            .or_else(|| line.strip_prefix("pub "))
            .unwrap_or(line);
        line.starts_with("const ") || line.starts_with("static ")
    };
    let mut found = Vec::new();
    let mut folders_left: Vec<PathBuf> = fs::read_dir(&crates)
        .unwrap()
        .map(|entry| entry.unwrap().path().join("src"))
        .filter(|src| src.is_dir())
        .collect();
    while let Some(folder) = folders_left.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if !path.ends_with("tests") {
                    folders_left.push(path);
                }
                continue;
            }
            if path.extension().is_none_or(|kind| kind != "rs") || path.ends_with("tests.rs") {
                continue;
            }
            let mut before = String::new();
            for line in fs::read_to_string(&path).unwrap().lines() {
                let line = line.trim();
                if !line.starts_with("//")
                    && (declares(line) || (declares(&before) && before.ends_with('=')))
                {
                    for (at, _) in line.match_indices("\"/var/lib/") {
                        let named: String = line[at + 1..]
                            .chars()
                            .take_while(|c| c.is_ascii_alphanumeric() || "_.@*-/".contains(*c))
                            .collect();
                        let store = named.trim_end_matches(['/', '.']);
                        // The updater also reads the pre-rename units. Only
                        // their two exact fallback constants refer to the
                        // retained side. Check the migration pair and feed
                        // its live counterpart through the normal wipe scan.
                        let file = path.strip_prefix(&crates).unwrap().to_str().unwrap();
                        let live = match (file, store) {
                            ("update/src/round.rs", "/var/lib/lampOS/skills")
                                if line.starts_with("const SKILLS_DIR:") =>
                            {
                                assert!(pai_update::private_stores::valid_pair(
                                    "var/lib/lampOS/skills",
                                    "var/lib/pai/skills"
                                ));
                                "/var/lib/pai/skills"
                            }
                            (
                                "update/src/walk.rs",
                                "/var/lib/lampOS/voice/onboarding/progress.json",
                            ) if line.starts_with("pub const PROGRESS:") => {
                                assert!(pai_update::private_stores::valid_pair(
                                    "var/lib/lampOS/voice",
                                    "var/lib/pai/voice"
                                ));
                                "/var/lib/pai/voice/onboarding/progress.json"
                            }
                            _ => store,
                        };
                        found.push(live.to_owned());
                    }
                }
                before = line.to_owned();
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// #7771: the product's plan stays within the paths `check` allows
/// ([`reset::MOST_WIPES`], 96 since #9211), and wipes the voice's
/// "that was weird" copies and the ids of the turns sent to the account.
#[test]
fn the_product_plan_fits_the_bound_and_wipes_the_voices_marks() {
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    assert!(
        plan.wipe.len() <= reset::MOST_WIPES,
        "{} paths",
        plan.wipe.len()
    );
    plan.check().unwrap();
    for path in [
        "/var/lib/pai/voice/marked",
        "/var/lib/pai/voice/history-marks.json",
    ] {
        assert!(
            plan.wipe.iter().any(|wiped| wiped == Path::new(path)),
            "{path} is wiped"
        );
    }
    let kept = Path::new("/var/lib/pai/voice/history-forget.json");
    assert!(
        !plan
            .wipe
            .iter()
            .any(|wiped| kept.starts_with(wiped) || wiped.starts_with(kept)),
        "{} is #8125's fallback, never a plan path",
        kept.display()
    );
}

/// #7771, Friday's ask: a product reset, run by the real wipe, leaves none
/// of the voice's "that was weird" copies and no id of a turn sent to the
/// account, and keeps #8125's `history-forget.json` beside them.
#[test]
fn a_product_reset_leaves_no_voice_marks() {
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    plan.check().unwrap();
    let root = Root::new();
    let voice = root.0.join("var/lib/pai/voice");
    let marked = voice.join("marked");
    fs::create_dir_all(&marked).unwrap();
    fs::write(marked.join("1.json"), b"synthetic: that was weird").unwrap();
    let marks = voice.join("history-marks.json");
    fs::write(&marks, b"[\"synthetic-turn-id\"]").unwrap();
    let kept = voice.join("history-forget.json");
    fs::write(&kept, b"{}").unwrap();
    for path in &plan.wipe {
        reset::wipe(&root.0.join(path.strip_prefix("/").unwrap())).unwrap();
    }
    let left: Vec<_> = fs::read_dir(&marked)
        .map(|entries| entries.flatten().map(|entry| entry.file_name()).collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
    assert!(fs::symlink_metadata(&marks).is_err(), "history-marks.json");
    assert!(kept.is_file(), "#8125's fallback is kept");
}

/// #7771, the first builder at 11:35 on 30 Nov: a product reset empties the
/// person's folder whole (one plan path, so #8769's Auto update mark fits in
/// the 64), so a half-written `name.new` goes with the name and the place,
/// and the folder itself stays, with its mode and owner.
#[test]
fn a_product_reset_leaves_the_persons_folder_empty_and_present() {
    use std::os::unix::fs::MetadataExt as _;
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    plan.check().unwrap();
    let root = Root::new();
    let person = root.0.join("etc/pai/person");
    fs::create_dir_all(&person).unwrap();
    fs::set_permissions(&person, fs::Permissions::from_mode(0o750)).unwrap();
    for (file, words) in [
        ("name", "Rin"),
        ("place", "Da Nang"),
        ("name.new", "Rin Tran"),
    ] {
        fs::write(person.join(file), words).unwrap();
    }
    let before = fs::metadata(&person).unwrap();
    for path in &plan.wipe {
        reset::wipe(&root.0.join(path.strip_prefix("/").unwrap())).unwrap();
    }
    let left: Vec<_> = fs::read_dir(&person)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let after = fs::metadata(&person).unwrap();
    assert!(after.is_dir());
    assert_eq!(after.permissions().mode() & 0o777, 0o750);
    assert_eq!((after.uid(), after.gid()), (before.uid(), before.gid()));
}

/// Reset covers the whole private onboarding directory, including unfinished
/// writes and handoffs, while the installed core skill is software to keep.
#[test]
fn reset_wipes_all_onboarding_state_and_keeps_the_core_skill() {
    let home = Path::new("/var/lib/pai/voice/onboarding");
    let skill = Path::new("/var/lib/pai/skills/onboarding/skill.json");
    for source in [
        include_str!("../../fixtures/reset-plan-product.json"),
        include_str!("../../fixtures/reset-plan-example.json"),
    ] {
        let plan: Plan = serde_json::from_str(source).unwrap();
        plan.check().unwrap();
        assert!(plan.wipe.iter().any(|path| path == home));
        assert!(!plan.wipe.iter().any(|path| skill.starts_with(path)));
        let root = Root::new();
        let private = root.path(home.strip_prefix("/").unwrap().to_str().unwrap());
        let package = root.path(skill.strip_prefix("/").unwrap().to_str().unwrap());
        for file in [
            "progress.json",
            "privacy.json",
            "progress.json.pending",
            ".checkpoint.tmp",
            "mailbox/receipt.json",
        ] {
            let path = private.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"private state").unwrap();
        }
        fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
        fs::create_dir_all(package.parent().unwrap()).unwrap();
        fs::write(&package, b"core skill").unwrap();
        // An interrupted writer's link cannot make reset erase the package.
        symlink(&package, private.join("package-link")).unwrap();
        for path in &plan.wipe {
            let mapped = root.0.join(path.strip_prefix("/").unwrap());
            reset::wipe(&mapped).unwrap();
        }
        assert!(private.is_dir(), "reset retains the private container");
        assert_eq!(fs::read_dir(&private).unwrap().count(), 0);
        assert_eq!(
            fs::metadata(&private).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(fs::read(&package).unwrap(), b"core skill");
    }
}

#[test]
fn renamed_reset_wipes_populated_stores_but_keeps_update_discovery() {
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    plan.check().unwrap();
    assert_eq!(plan.journal, Path::new(reset::PRODUCT_JOURNAL));
    let root = Root::new();
    let stores = [
        "var/lib/pai-memory/alice/one",
        "var/lib/pai-memory/bob/two",
        "var/lib/pai-eyes/people.json",
        "var/lib/pai-schedule/store/schedule.sqlite3",
        "var/lib/pai/voice/mute/record.json",
        "etc/pai/voice/credential",
    ];
    let kept = [
        "etc/lampOS/update/key.pub",
        "var/lib/lampos-update/state.json",
        "etc/pai/body/lamp.env",
    ];
    for name in stores.iter().chain(&kept) {
        let path = root.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"fixture").unwrap();
    }
    for path in &plan.wipe {
        reset::wipe(&root.0.join(path.strip_prefix("/").unwrap())).unwrap();
    }
    for name in stores {
        assert!(!root.0.join(name).exists(), "{name}");
    }
    for name in kept {
        assert_eq!(fs::read(root.0.join(name)).unwrap(), b"fixture");
    }
}

/// A lamp put on by `lamp-update install` has no keeper (install.md, "Setup
/// at first boot, without the keeper"): its plan stops the lamp with
/// systemd, and is the example's in everything else, so the two never drift.
#[test]
fn the_product_plan_is_the_example_stopped_by_systemd() {
    let example: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-example.json")).unwrap();
    let product: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    product.check().unwrap();
    assert_eq!(product.stop, ["/usr/bin/systemctl", "stop", "pai.target"]);
    assert_eq!(
        Plan {
            stop: example.stop.clone(),
            ..product
        },
        example
    );
}

#[test]
fn the_product_reset_wipes_daily_claims_and_caps_but_keeps_service_directories() {
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    plan.check().unwrap();
    let root = Root::new();
    let stores = ["pai-skills-state", "pai-output-caps"];
    for store in stores {
        let path = root.path(store);
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        // Wipe the whole store, including a write interrupted by power loss
        // and any state kept aside, rather than one currently known filename.
        for file in ["state", "state.new", "set-aside/previous"] {
            let file = path.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"previous owner's state").unwrap();
        }
    }
    fs::write(root.path("pai-skills-state/daily.json"), b"{}").unwrap();
    fs::write(root.path("pai-output-caps/schedule.sqlite3"), b"snapshot").unwrap();
    fs::write(root.path("kept-setting"), b"kept").unwrap();
    for store in stores {
        let installed = Path::new("/var/lib").join(store);
        assert!(
            plan.wipe.contains(&installed),
            "{store} is absent from the product plan"
        );
        let local = root.path(store);
        reset::wipe(&local).unwrap();
        assert!(local.is_dir());
        assert_eq!(fs::read_dir(&local).unwrap().count(), 0);
        assert_eq!(
            fs::metadata(&local).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
    assert_eq!(fs::read(root.path("kept-setting")).unwrap(), b"kept");
}

/// A pushed skill and the owner's yes to its picture are the owner's: the
/// product reset wipes the developer folder they're kept in, and keeps the
/// folder itself (Reviewer-three's P2 on #4514).
#[test]
fn the_product_reset_wipes_pushed_skills_and_their_picture_yes() {
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    plan.check().unwrap();
    assert!(
        plan.wipe
            .contains(&Path::new("/var/lib/pai/skills-dev").to_path_buf()),
        "the developer folder is absent from the product plan"
    );
    let root = Root::new();
    let dev = root.path("skills-dev");
    let skill = dev.join("sees-desk");
    fs::create_dir_all(&skill).unwrap();
    for (file, text) in [
        ("SKILL.md", "---\nname: sees-desk\n---\n"),
        ("skill.toml", "format = 2\n"),
        (".pushed.json", "{\"client\": \"c_1\"}"),
    ] {
        fs::write(skill.join(file), text).unwrap();
    }
    fs::write(
        dev.join(".yes.json"),
        b"{\"c_1\": {\"sees-desk\": \"sha\"}}",
    )
    .unwrap();
    reset::wipe(&dev).unwrap();
    assert!(dev.is_dir());
    assert_eq!(fs::read_dir(&dev).unwrap().count(), 0);
}

fn event(at_us: u64, held_us: u64) -> TouchEvent {
    TouchEvent {
        stamp: ClockStamp {
            clock_id: CLOCK.into(),
            at_us,
            sequence: 1,
        },
        session_id: "controls-session".into(),
        reader_session_id: "gpio-reader".into(),
        enabled: true,
        source: TouchSource::Reset,
        name: "reset".into(),
        contact_id: 1,
        gesture: TouchGesture::Hold,
        when_speaking: TouchIntent::FactoryReset,
        when_quiet: TouchIntent::FactoryReset,
        when_asleep: Some(TouchIntent::FactoryReset),
        began_us: at_us - held_us,
        observed_us: at_us,
        released_us: Some(at_us),
        active_mask: 0,
        active_names: vec![],
        position: None,
        toward_pad: None,
        distance: 0.0,
        speed: 0.0,
    }
}

#[test]
fn only_an_enabled_fresh_release_after_five_seconds_on_this_boot_is_a_reset() {
    let at = 20_000_000;
    let good = event(at, 5_000_000);
    assert_eq!(accept(&good, CLOCK, at + 1_000), Ok(()));
    assert!(accept(&event(at, 4_999_999), CLOCK, at).is_err());
    let mut shadow = good.clone();
    shadow.enabled = false;
    assert_eq!(accept(&shadow, CLOCK, at), Err("controls is in shadow"));
    assert_eq!(
        accept(&good, "another-boot", at),
        Err("another boot's clock")
    );
    assert_eq!(accept(&good, CLOCK, at + 500_000), Err("stale"));
    assert_eq!(accept(&good, CLOCK, at - 1), Err("from the future"));
    let mut primary = good.clone();
    primary.source = TouchSource::Primary;
    primary.when_speaking = TouchIntent::SoftwareMute;
    primary.when_quiet = TouchIntent::SoftwareMute;
    primary.when_asleep = Some(TouchIntent::SoftwareMute);
    assert!(accept(&primary, CLOCK, at).is_err());
}

/// The reset pinhole let go after `held_us`, as Controls says its short
/// press (docs/setup.md, "Setting the Wi-Fi again").
fn press(at_us: u64, held_us: u64) -> TouchEvent {
    TouchEvent {
        gesture: TouchGesture::Tap,
        when_speaking: TouchIntent::OpenSetup,
        when_quiet: TouchIntent::OpenSetup,
        when_asleep: Some(TouchIntent::OpenSetup),
        ..event(at_us, held_us)
    }
}

#[test]
fn only_an_enabled_fresh_short_press_of_one_to_four_seconds_asks_for_setup() {
    let at = 20_000_000;
    let good = press(at, 2_000_000);
    assert_eq!(reset::accept_setup_press(&good, CLOCK, at + 1_000), Ok(()));
    assert_eq!(
        reset::accept_setup_press(&press(at, 1_000_000), CLOCK, at),
        Ok(())
    );
    assert!(reset::accept_setup_press(&press(at, 999_999), CLOCK, at).is_err());
    assert!(reset::accept_setup_press(&press(at, 4_000_000), CLOCK, at).is_err());
    let mut shadow = good.clone();
    shadow.enabled = false;
    assert_eq!(
        reset::accept_setup_press(&shadow, CLOCK, at),
        Err("controls is in shadow")
    );
    assert_eq!(
        reset::accept_setup_press(&good, CLOCK, at + 500_000),
        Err("stale")
    );
    // Neither is the other: a press is never a reset, a reset never a press.
    assert!(accept(&good, CLOCK, at).is_err());
    assert!(reset::accept_setup_press(&event(at, 5_000_000), CLOCK, at).is_err());
}

/// The watcher with the press's switch on (`opens`) or off: the press asks
/// for setup's hotspot once for each valid one, never the reset, and
/// watching goes on.
fn press_and_watch(opens: bool, events: Vec<TouchEvent>) -> (Watched, usize, usize, Vec<String>) {
    let root = PathBuf::from(format!(
        "/tmp/ls-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _clean = Root(root.clone());
    let bus = Bus::new(&root).unwrap();
    let mut touch = bus
        .subscribe_typed(TouchEvent::TOPIC, "setup", TouchEvent::TYPE)
        .unwrap();
    let mut publisher = bus
        .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
        .unwrap();
    for event in &events {
        publisher.publish_json(event.stamp.at_us, event).unwrap();
    }
    let now = events.last().map_or(0, |event| event.stamp.at_us + 1_000);
    let opened = std::cell::Cell::new(0);
    let mut open = || {
        opened.set(opened.get() + 1);
        Ok(())
    };
    let reset = std::cell::Cell::new(0);
    let logged = RefCell::new(Vec::new());
    let watched = pai_setup::watch(
        &mut touch,
        CLOCK,
        true,
        Some(Instant::now() + Duration::from_millis(600)),
        || now,
        |line: &str| logged.borrow_mut().push(line.to_owned()),
        None,
        opens.then_some(&mut open as &mut dyn FnMut() -> io::Result<()>),
        || {
            reset.set(reset.get() + 1);
            Ok(())
        },
    )
    .unwrap();
    (watched, opened.get(), reset.get(), logged.into_inner())
}

#[test]
fn the_watcher_opens_setup_for_each_short_press_and_never_resets_for_one() {
    let at = 30_000_000;
    let first = press(at - 3_000, 2_000_000);
    let mut second = press(at, 3_000_000);
    second.contact_id = 2;
    let (watched, opened, reset, _) = press_and_watch(true, vec![first.clone(), second]);
    assert_eq!((watched, opened, reset), (Watched::Ended, 2, 0));
    // Off, only logged.
    let (watched, opened, reset, logged) = press_and_watch(false, vec![first]);
    assert_eq!((watched, opened, reset), (Watched::Ended, 0, 0));
    assert!(
        logged
            .iter()
            .any(|line| line.contains("PAI_RESET_OPENS_SETUP is not on")),
        "{logged:?}"
    );
}

fn publish_and_watch(enabled: bool, events: Vec<TouchEvent>) -> (Watched, usize) {
    publish_and_watch_as(false, enabled, events)
}

/// With `refused`, the watcher of a plan this build refuses: what it acts
/// on is the telling, counted the same.
fn publish_and_watch_as(refused: bool, enabled: bool, events: Vec<TouchEvent>) -> (Watched, usize) {
    // A short root: a Unix socket's address holds 103 bytes.
    let root = PathBuf::from(format!(
        "/tmp/ls-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _clean = Root(root.clone());
    let bus = Bus::new(&root).unwrap();
    let mut touch = bus
        .subscribe_typed(TouchEvent::TOPIC, "setup", TouchEvent::TYPE)
        .unwrap();
    let mut publisher = bus
        .publisher_declared(TouchEvent::TOPIC, &TouchEvent::declaration(), "controls")
        .unwrap();
    // The subscriber's socket is in `subs/` before the publisher is made,
    // and a new publisher reads `subs/` at its first publish: no wait.
    for event in &events {
        publisher.publish_json(event.stamp.at_us, event).unwrap();
    }
    let acted = RefCell::new(0);
    let logged = RefCell::new(Vec::new());
    let now = events.last().map_or(0, |event| event.stamp.at_us + 1_000);
    let until = Some(Instant::now() + Duration::from_millis(600));
    let log = |line: &str| logged.borrow_mut().push(line.to_owned());
    let watched = if refused {
        pai_setup::watch_refused(
            &mut touch,
            CLOCK,
            enabled,
            until,
            || now,
            log,
            None,
            None,
            || {
                *acted.borrow_mut() += 1;
            },
        )
    } else {
        pai_setup::watch(
            &mut touch,
            CLOCK,
            enabled,
            until,
            || now,
            log,
            None,
            None,
            || {
                *acted.borrow_mut() += 1;
                Ok(())
            },
        )
    }
    .unwrap();
    LOGGED.with(|log| *log.borrow_mut() = logged.into_inner());
    (watched, acted.into_inner())
}

thread_local! {
    static LOGGED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

#[test]
fn the_watcher_acts_once_on_a_real_bus_and_only_logs_with_the_switch_off() {
    let at = 30_000_000;
    // Passed over: one too old, one held under 5 s. Then a good one.
    let stale = event(at - 600_000, 5_000_000);
    let mut short = event(at - 2_000, 4_000_000);
    short.contact_id = 2;
    let mut good = event(at, 6_000_000);
    good.contact_id = 3;
    assert_eq!(
        publish_and_watch(true, vec![stale, short, good.clone()]),
        (Watched::Reset, 1)
    );
    assert_eq!(
        publish_and_watch(false, vec![good.clone()]),
        (Watched::Shadow, 0)
    );
    let mut shadow_controls = good.clone();
    shadow_controls.enabled = false;
    assert_eq!(
        publish_and_watch(true, vec![shadow_controls]),
        (Watched::Ended, 0)
    );
    // The event did arrive, and was passed over for its reason.
    LOGGED.with(|log| {
        assert!(
            log.borrow()
                .iter()
                .any(|line| line.contains("controls is in shadow")),
            "{:?}",
            log.borrow()
        );
    });
}

#[test]
fn the_watcher_of_a_refused_plan_tells_each_reset_and_keeps_watching() {
    let at = 40_000_000;
    let first = event(at - 1_000, 6_000_000);
    let mut second = event(at, 6_000_000);
    second.contact_id = 2;
    assert_eq!(
        publish_and_watch_as(true, true, vec![first, second.clone()]),
        (Watched::Refused, 2)
    );
    LOGGED.with(|log| {
        let log = log.borrow();
        assert_eq!(
            log.iter()
                .filter(|line| line.contains("nothing was wiped"))
                .count(),
            2,
            "{log:?}"
        );
        assert!(!log.iter().any(|line| line.contains("wiping")), "{log:?}");
    });
    assert_eq!(
        publish_and_watch_as(true, false, vec![second]),
        (Watched::Shadow, 0)
    );
}

#[test]
fn the_command_checks_plans_and_reports_an_unfinished_reset_without_acting() {
    let root = Root::new();
    let plan = lamp(&root);
    let file = root.path("plan.json");
    fs::write(&file, serde_json::to_vec(&plan).unwrap()).unwrap();
    let run = |args: &[&str]| {
        Command::new(PROGRAM)
            .args(args)
            .env(reset::ROOT_ENV, &root.0)
            .output()
            .unwrap()
    };
    let checked = run(&["check", "--plan", file.to_str().unwrap()]);
    assert!(checked.status.success(), "{checked:?}");
    let off = run(&["reset-now", "--plan", file.to_str().unwrap()]);
    assert!(String::from_utf8_lossy(&off.stdout).contains("\"enabled\":false"));
    assert!(
        root.path("people.json").exists(),
        "reset-now does nothing without --enable"
    );
    fs::write(root.path("setup/reset.json"), b"{}").unwrap();
    let shadow = run(&["resume-reset", "--plan", file.to_str().unwrap()]);
    assert!(shadow.status.success());
    assert!(String::from_utf8_lossy(&shadow.stdout).contains("\"unfinished\":true"));
    assert!(
        root.path("people.json").exists(),
        "nothing wiped without --enable"
    );
    let mut bad = plan.clone();
    bad.wipe = vec![Path::new("/opt/pai/voice").into()];
    fs::write(&file, serde_json::to_vec(&bad).unwrap()).unwrap();
    assert_eq!(
        run(&["check", "--plan", file.to_str().unwrap()])
            .status
            .code(),
        Some(2)
    );
}

/// A plan a build one version ahead writes (#1680, the rule agreed on
/// #2060), from this build's plan with `more` merged over it, its stop and
/// reboot harmless so a reset this build wrongly runs only wipes.
fn ahead(plan: &Plan, more: serde_json::Value) -> serde_json::Value {
    let mut value = serde_json::to_value(plan).unwrap();
    value["stop"] = serde_json::json!(["/usr/bin/true"]);
    value["reboot"] = serde_json::json!(["/usr/bin/true"]);
    for (field, more) in more.as_object().unwrap() {
        value[field] = more.clone();
    }
    value
}

/// Run `command --plan … --enable` on `plan`, as the lamp does.
fn act_on(root: &Root, command: &str, plan: &serde_json::Value) -> std::process::Output {
    // Existing command fixtures model a device that never migrated.
    updater(root, "exit 0");
    run_reset(root, command, plan)
}

fn run_reset(root: &Root, command: &str, plan: &serde_json::Value) -> std::process::Output {
    let file = root.path("plan.json");
    fs::write(&file, serde_json::to_vec(plan).unwrap()).unwrap();
    // The program's code steps under the test's root, never the host's
    // own `/var/log` or `/var/lib/pai-agents` (#8671's ARM64 run).
    Command::new(PROGRAM)
        .args([command, "--plan", file.to_str().unwrap(), "--enable"])
        .env(reset::ROOT_ENV, &root.0)
        .output()
        .unwrap()
}

/// Nothing of the reset happened: no journal, the marker kept, nothing wiped.
fn untouched(root: &Root) {
    assert!(!root.path("setup/reset.json").exists(), "no journal");
    assert!(root.path("setup/done").exists(), "the marker kept");
    assert!(root.path("memory/index.json").exists(), "nothing wiped");
    assert!(root.path("tasks/1.json").exists(), "nothing wiped");
    assert!(root.path("people.json").exists(), "nothing wiped");
    assert!(root.path("people.json.new").exists(), "nothing wiped");
    assert!(
        root.path("people.json.repair.new").exists(),
        "nothing wiped"
    );
}

#[test]
fn an_unknown_kind_in_wipe_refuses_the_reset_with_nothing_wiped() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut value = ahead(&plan, serde_json::json!({}));
    value["wipe"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"kind": "tree", "path": root.path("voice")}));
    assert!(matches!(
        reset::read(&serde_json::to_vec(&value).unwrap()),
        Err(reset::Refused::Ahead(why)) if why.contains("wipe entry 8")
    ));
    let out = act_on(&root, "reset-now", &value);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("wipe entry 8"), "{said}");
    assert!(said.contains("nothing is wiped"), "{said}");
    assert!(said.contains("update the lamp, then reset again"), "{said}");
    untouched(&root);
}

#[test]
fn a_newer_plans_extra_plain_path_is_wiped() {
    let root = Root::new();
    let plan = lamp(&root);
    // A newer build's new store, named as a plain path, with an empty
    // keep-back field beside it: read with nothing passed over.
    fs::create_dir_all(root.path("voice")).unwrap();
    fs::write(root.path("voice/key"), b"k").unwrap();
    let mut value = ahead(&plan, serde_json::json!({"keep_back": []}));
    value["wipe"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(root.path("voice")));
    let (read, notes) = reset::read(&serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(read.wipe.contains(&root.path("voice")));
    assert!(notes.is_empty(), "{notes:?}");
    fs::write(root.path("setup/reset.json"), b"{}").unwrap();
    let out = act_on(&root, "resume-reset", &value);
    assert!(out.status.success(), "{out:?}");
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("dropped"),
        "{out:?}"
    );
    wiped(&root);
    assert!(!root.path("voice/key").exists(), "the newer path is wiped");
    // A newer plan's extra path is still checked against what is never wiped.
    value["wipe"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("/opt/pai/voice"));
    assert!(matches!(
        reset::read(&serde_json::to_vec(&value).unwrap()),
        Err(reset::Refused::Bad(_))
    ));
}

#[test]
fn an_unknown_keep_back_entry_is_dropped_and_its_path_wiped() {
    let root = Root::new();
    let plan = lamp(&root);
    let value = ahead(
        &plan,
        serde_json::json!({"keep_back": [
            {"kind": "all_but", "path": root.path("memory"), "keep": ["index.json"]},
            root.path("memory/index.json"),
        ]}),
    );
    let (read, notes) = reset::read(&serde_json::to_vec(&value).unwrap()).unwrap();
    assert_eq!(read.wipe, plan.wipe);
    assert_eq!(notes.len(), 2, "{notes:?}");
    fs::write(root.path("setup/reset.json"), b"{}").unwrap();
    let out = act_on(&root, "resume-reset", &value);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("keep_back entry 1 is not one"), "{said}");
    assert!(said.contains("keep_back entry 2 is not one"), "{said}");
    wiped(&root);
    assert!(
        !root.path("memory/index.json").exists(),
        "what it would keep is wiped"
    );
}

#[test]
fn an_unknown_field_refuses_the_reset_with_nothing_wiped() {
    let root = Root::new();
    let plan = lamp(&root);
    let value = ahead(
        &plan,
        serde_json::json!({"stop_first": ["/usr/bin/true", "voice"]}),
    );
    assert!(matches!(
        reset::read(&serde_json::to_vec(&value).unwrap()),
        Err(reset::Refused::Ahead(why)) if why.contains("`stop_first`")
    ));
    let out = act_on(&root, "reset-now", &value);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("`stop_first`"),
        "{out:?}"
    );
    untouched(&root);
}

#[test]
fn a_plan_ahead_still_refuses_a_bad_known_value() {
    let root = Root::new();
    let plan = lamp(&root);
    let bad = |more: serde_json::Value| {
        let value = ahead(&plan, more);
        matches!(
            reset::read(&serde_json::to_vec(&value).unwrap()),
            Err(reset::Refused::Bad(_))
        )
    };
    assert!(bad(serde_json::json!({"wipe": ["/opt/pai/voice"]})));
    assert!(bad(serde_json::json!({"marker": 7})));
    assert!(bad(
        serde_json::json!({"keep_back": {"path": "/var/lib/x"}})
    ));
    assert!(bad(serde_json::json!({"wipe": []})));
    assert!(matches!(reset::read(b"{"), Err(reset::Refused::Bad(_))));
}

#[test]
fn the_plan_reader_knows_every_field_of_the_plan() {
    let root = Root::new();
    let value = serde_json::to_value(lamp(&root)).unwrap();
    let mut fields: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort_unstable();
    let mut known = reset::FIELDS.to_vec();
    known.sort_unstable();
    assert_eq!(fields, known);
}

/// #2094: the reset wipes the person's own keys, the folder as one plain
/// path, and the voice's folder stays for the next setup.
#[test]
fn a_reset_wipes_the_persons_own_keys() {
    let product: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    let folder = Path::new(pai_setup::keys::FOLDER);
    assert!(product.wipe.iter().any(|path| path == folder));
    let root = Root::new();
    let own = root.path("own");
    fs::create_dir_all(&own).unwrap();
    for file in ["deepseek.key", "deepseek.url", "deepgram.key"] {
        fs::write(own.join(file), b"sk-planted-2094").unwrap();
    }
    reset::wipe(&own).unwrap();
    assert!(own.is_dir());
    assert_eq!(fs::read_dir(&own).unwrap().count(), 0);
}

/// #806: `pai-setup check` reads the plan install and a round place
/// (`lamp-update`'s `install::RESET_PLAN` is this file), with the stores the
/// 19 Oct plan lacked.
#[test]
fn check_reads_the_product_plan_install_places() {
    let checked = Command::new(PROGRAM)
        .args([
            "check",
            "--plan",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/fixtures/reset-plan-product.json"
            ),
        ])
        .output()
        .unwrap();
    assert!(checked.status.success(), "{checked:?}");
    let plan: serde_json::Value = serde_json::from_slice(&checked.stdout).unwrap();
    let wipe = plan["wipe"].as_array().unwrap();
    for store in ["/etc/pai/voice/own", "/etc/pai/setup/display-name"] {
        assert!(wipe.iter().any(|path| path == store), "{store}: {wipe:?}");
    }
}

/// How far after its folder a store's rest may be named: the farthest on
/// 10 Nov, `people.json.from-photos.new`, ends 222 bytes after
/// `/var/lib/pai-eyes/`.
const NAMED_NEAR: usize = 240;

/// setup.md's "The person's data, which reset wipes" is the docs' list of
/// what a reset wipes, and it had fallen twelve stores behind the plan
/// (`seems.log`, `skills-dev`, the Wi-Fi's file, …). Each path the product
/// plan wipes is named there, whole or as a folder (`/var/lib/pai-eyes/`)
/// with its rest in backticks (`seems.log`) soon after it, within
/// [`NAMED_NEAR`] bytes: a rest named only beside another folder, a later
/// store's `mute` beside the voice's, is not its store named (Reviewer-two's
/// P3 on #4830).
#[test]
fn setup_md_names_every_store_the_product_plan_wipes() {
    let plan: serde_json::Value =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/setup.md");
    let doc = fs::read_to_string(doc).unwrap();
    let section = doc
        .split("\n## The person's data, which reset wipes\n")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .expect("docs/setup.md has \"The person's data, which reset wipes\"");
    let unnamed: Vec<&str> = plan["wipe"]
        .as_array()
        .unwrap()
        .iter()
        .map(|path| path.as_str().unwrap())
        .filter(|path| {
            !section.contains(path)
                && !path.match_indices('/').any(|(at, _)| {
                    let rest = format!("`{}`", &path[at + 1..]);
                    section.match_indices(&path[..=at]).any(|(folder, _)| {
                        let after = &section[folder + at + 1..];
                        after
                            .find(&rest)
                            .is_some_and(|near| near + rest.len() <= NAMED_NEAR)
                    })
                })
        })
        .collect();
    assert!(
        unnamed.is_empty(),
        "docs/setup.md's \"The person's data, which reset wipes\" leaves out {unnamed:?}"
    );
}

/// #3710: pai-setup-reset.service is read-only but the bus, so an enabled
/// watcher whose plan has no `detach` would run the reset in there and wipe
/// nothing after the button. It is refused at start instead, before the bus
/// is touched (Fourteen's P3 on #4048).
#[test]
fn an_enabled_watcher_refuses_a_plan_without_detach_at_its_start() {
    let root = Root::new();
    let mut plan: serde_json::Value =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    plan.as_object_mut().unwrap().remove("detach");
    let file = root.path("reset-plan.json");
    fs::write(&file, serde_json::to_vec(&plan).unwrap()).unwrap();
    let bus = root.path("bus");
    let out = Command::new(PROGRAM)
        .args(["watch-reset", "--plan"])
        .arg(&file)
        .arg("--bus-root")
        .arg(&bus)
        .arg("--enable")
        .output()
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("needs the plan's detach"), "{said}");
    assert!(!bus.exists(), "the bus was touched before the refusal");
}

/// A request to turn the lamp off, from `source`, stamped `at_us`.
fn request(at_us: u64, source: pai_msgs::ShutdownSource) -> pai_msgs::ShutdownRequest {
    pai_msgs::ShutdownRequest {
        stamp: ClockStamp {
            clock_id: CLOCK.into(),
            at_us,
            sequence: 1,
        },
        source,
        reason: "primary button held 6000 ms".into(),
    }
}

/// Publish `requests` (each under its bus publisher name) on the shutdown's
/// topic, and watch with the switch `on` or off and `--enable`: how many
/// shutdowns were started, and the log. The runner takes each start and is
/// still at work after it.
fn watch_requests(
    on: bool,
    enabled: bool,
    requests: Vec<(&str, pai_msgs::ShutdownRequest)>,
) -> (usize, Vec<String>) {
    watch_requests_taken(on, enabled, true, requests)
}

/// As [`watch_requests`], the runner `taken`: still at work after a start,
/// or (false) refused at once, as while an update installs, and gone.
fn watch_requests_taken(
    on: bool,
    enabled: bool,
    taken: bool,
    requests: Vec<(&str, pai_msgs::ShutdownRequest)>,
) -> (usize, Vec<String>) {
    use pai_msgs::ShutdownRequest;
    let root = PathBuf::from(format!(
        "/tmp/ls-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _clean = Root(root.clone());
    let bus = Bus::new(&root).unwrap();
    let mut touch = bus
        .subscribe_typed(TouchEvent::TOPIC, "setup", TouchEvent::TYPE)
        .unwrap();
    let mut asked = bus
        .subscribe_typed(ShutdownRequest::TOPIC, "setup", ShutdownRequest::TYPE)
        .unwrap();
    let now = requests
        .iter()
        .map(|(_, request)| request.stamp.at_us)
        .max()
        .unwrap_or(0)
        + 1_000;
    for (publisher, request) in &requests {
        bus.publisher_declared(
            ShutdownRequest::TOPIC,
            &ShutdownRequest::declaration(),
            publisher,
        )
        .unwrap()
        .publish_json(request.stamp.at_us, request)
        .unwrap();
    }
    let started = std::cell::Cell::new(0);
    let mut start = || {
        started.set(started.get() + 1);
        Ok(())
    };
    let mut running = || taken && started.get() > 0;
    let logged = RefCell::new(Vec::new());
    pai_setup::watch(
        &mut touch,
        CLOCK,
        enabled,
        Some(Instant::now() + Duration::from_millis(600)),
        || now,
        |line: &str| logged.borrow_mut().push(line.to_owned()),
        Some(pai_setup::ShutdownWatch {
            requests: &mut asked,
            start: on.then_some(&mut start as &mut dyn FnMut() -> io::Result<()>),
            running: &mut running,
        }),
        None,
        || panic!("no reset was asked"),
    )
    .unwrap();
    (started.get(), logged.into_inner())
}

// The shutdown watcher's cases, two at most a test (#1806): each runs the
// real watcher for its 600 ms, so seven in one test took 4.5 s on ARM64.
#[test]
fn the_watcher_starts_the_shutdown_once_for_two_valid_requests() {
    use pai_msgs::ShutdownSource::Button;
    let at = 50_000_000;
    let (started, log) = watch_requests(
        true,
        true,
        vec![
            ("controls", request(at - 1_000, Button)),
            ("controls", request(at, Button)),
        ],
    );
    assert_eq!(started, 1, "{log:?}");
    assert!(
        log.iter().any(|line| line.contains("already turning off")),
        "{log:?}"
    );
}

#[test]
fn the_watcher_only_logs_a_request_with_the_switch_off_or_without_enable() {
    use pai_msgs::ShutdownSource::Button;
    let at = 50_000_000;
    let (started, log) = watch_requests(false, true, vec![("controls", request(at, Button))]);
    assert_eq!(started, 0);
    assert!(
        log.iter()
            .any(|line| line.contains("PAI_SHUTDOWN is not on")),
        "{log:?}"
    );
    assert_eq!(
        watch_requests(true, false, vec![("controls", request(at, Button))]).0,
        0
    );
}

#[test]
fn the_watcher_starts_no_shutdown_for_a_stale_request_or_one_from_another_boot() {
    use pai_msgs::ShutdownSource::Button;
    let at = 50_000_000;
    let (started, log) = watch_requests(
        true,
        true,
        // The second, never taken, sets the watcher's clock to `at`.
        vec![
            ("controls", request(at - 3_000_000, Button)),
            ("voice", request(at, Button)),
        ],
    );
    assert_eq!(started, 0);
    assert!(log.iter().any(|line| line.contains("stale")), "{log:?}");
    let mut foreign = request(at, Button);
    foreign.stamp.clock_id = "another-boot".into();
    assert_eq!(watch_requests(true, true, vec![("controls", foreign)]).0, 0);
}

#[test]
fn the_watcher_starts_no_shutdown_for_a_request_not_from_its_sources_publisher() {
    use pai_msgs::ShutdownSource::Button;
    let at = 50_000_000;
    let (started, log) = watch_requests(true, true, vec![("cloud", request(at, Button))]);
    assert_eq!(started, 0);
    assert!(
        log.iter()
            .any(|line| line.contains("not from its source's publisher")),
        "{log:?}"
    );
    assert_eq!(
        watch_requests(true, true, vec![("voice", request(at, Button))]).0,
        0
    );
}

/// The Reviewer-lead's P2 on #3729: `systemd-run` returning only hands the
/// shutdown to the runner, which refuses while an update installs and is
/// gone. A flag set on that return passed over every later hold this boot;
/// the watcher now asks whether the runner is still at work, so the second
/// hold, once the update is done, turns the lamp off.
#[test]
fn a_refused_shutdown_leaves_the_next_hold_acted_on() {
    use pai_msgs::ShutdownSource::Button;
    let at = 50_000_000;
    let (started, log) = watch_requests_taken(
        true,
        true,
        false,
        vec![
            ("controls", request(at - 1_000, Button)),
            ("controls", request(at, Button)),
        ],
    );
    assert_eq!(started, 2, "{log:?}");
    assert!(
        !log.iter().any(|line| line.contains("already turning off")),
        "{log:?}"
    );
}

/// The parts whose code reads `PAI_SHUTDOWN`, each with the product units
/// that run it: setup's reader is `watch-reset` only, not `serve` or the
/// change helper (the app's request is pai-cloud's to refuse).
const SHUTDOWN_READERS: &[(&str, &[&str])] = &[
    ("cloud", &["pai-cloud.service"]),
    ("controls", &["pai-controls.service"]),
    ("setup", &["pai-setup-reset.service"]),
    ("voice", &["pai-voice.service"]),
];

/// The switch census for `PAI_SHUTDOWN` (the first builder, 22:1x on 30
/// Oct): on in the product, it must be on in every unit whose part reads it,
/// or one way to turn the lamp off would be silently missing (the app's
/// Turn off with no amber hold, or a hold that's never acted on). On in all
/// of them since the button's check on a product lamp (#3697, 2 Nov;
/// #4867). The readers are found in the source at
/// test time, past comments, so a part that starts reading it fails here
/// until its unit is listed.
#[test]
fn the_product_sets_the_shutdown_switch_in_every_unit_whose_part_reads_it_or_in_none() {
    fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                found.push(path);
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    // The kit's crates under `sdk/` (pai-bridge) are parts too.
    let kit = fs::read_dir(crates.join("../../sdk"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().join("Cargo.toml").is_file());
    let mut readers = Vec::new();
    for entry in fs::read_dir(&crates).unwrap().flatten().chain(kit) {
        let folder = entry.path();
        let name = folder.file_name().unwrap().to_str().unwrap().to_owned();
        // lamp-msgs only names it, for the others to read.
        if name == "msgs" || !folder.join("src").is_dir() {
            continue;
        }
        let mut files = Vec::new();
        sources(&folder.join("src"), &mut files);
        let reads = files.iter().any(|file| {
            fs::read_to_string(file).unwrap().lines().any(|line| {
                let line = line.trim_start();
                !line.starts_with("//")
                    && [
                        "SHUTDOWN_SWITCH",
                        "shutdown_switched_on",
                        "shutdown::SWITCH",
                        "SHUTDOWN_ENVIRONMENT",
                        "\"PAI_SHUTDOWN\"",
                    ]
                    .iter()
                    .any(|name| line.contains(name))
            })
        });
        if reads {
            readers.push(name);
        }
    }
    readers.sort();
    let listed: Vec<&str> = SHUTDOWN_READERS.iter().map(|(name, _)| *name).collect();
    assert_eq!(readers, listed, "a part reads PAI_SHUTDOWN: list its units");

    let product = crates.join("../deploy/product");
    let mut on = Vec::new();
    for entry in fs::read_dir(&product).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            continue;
        }
        let unit = fs::read_to_string(&path).unwrap();
        let set: Vec<&str> = unit
            .lines()
            .filter(|line| line.starts_with("Environment=PAI_SHUTDOWN="))
            .collect();
        if !set.is_empty() {
            assert_eq!(set, ["Environment=PAI_SHUTDOWN=on"], "{}", path.display());
            on.push(path.file_name().unwrap().to_str().unwrap().to_owned());
        }
    }
    on.sort();
    let mut units: Vec<&str> = SHUTDOWN_READERS
        .iter()
        .flat_map(|(_, units)| units.iter().copied())
        .collect();
    units.sort();
    assert!(
        on.is_empty() || on == units,
        "PAI_SHUTDOWN is set in {on:?}: set it in all of {units:?} or in none"
    );
}

/// #4500 (lamp-cb94, 30 Oct): the A733 board's warm reset hung one time in
/// three, a lamp left dark after a pinhole reset. A product reset doesn't
/// reboot: after the wipe it starts, in place, what it stopped that a boot
/// starts outside `pai.target` and was running (not the updater's way
/// back, which its timer starts), and setup, which serves with the marker
/// gone and brings up its hotspot.
fn product_lamp() -> Fake {
    Fake {
        parts: "pai-voice.service".into(),
        starters: "pai-skills-manage.socket loaded active listening Skills\npai-setup-change.socket loaded inactive dead Change\nlamp-update-back.timer loaded active waiting Back\nlamp-update-back.service loaded active running Back\n".into(),
        writers: "pai-setup.service loaded inactive dead Setup\n\u{25cf} lamp-update.service loaded active running Update\nlamp-records.service loaded inactive dead Records\n".into(),
        ..Fake::default()
    }
}

#[test]
fn a_product_reset_starts_setup_in_place_instead_of_rebooting() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = product_lamp();
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert_eq!(
        &steps[steps.len() - 2..],
        [Step::JournalRemoved, Step::Started]
    );
    let argvs = fake.argvs.borrow();
    assert_eq!(
        argvs.last().unwrap(),
        &[
            "/bin/systemctl",
            "start",
            "pai-skills-manage.socket",
            "lamp-update-back.timer",
            "lamp-update.service",
            "pai-setup.service"
        ]
        .map(String::from),
        "what was running and a boot starts, and setup; never a stopped one or the way back"
    );
    assert!(
        !fake
            .calls
            .borrow()
            .iter()
            .any(|call| call == "reboot" || call == "force")
    );
    // Started only after the wipe, the journal's removal, /run emptied of
    // what a reboot would have cleared (the bus's latest, the photos), and
    // the old network and the journal forgotten (#4513's P3s).
    let calls = fake.calls.borrow();
    assert_eq!(
        calls[calls.len() - 8..],
        [
            "sync",
            "sync",
            "clear",
            "-i",
            "-i",
            "--rotate",
            "--vacuum-time=1s",
            "start"
        ]
    );
    let forgotten = argvs[argvs.len() - 5..argvs.len() - 1].to_vec();
    let forget: Vec<Vec<String>> = reset::FORGET
        .iter()
        .map(|argv| argv.iter().map(|word| (*word).to_owned()).collect())
        .collect();
    assert_eq!(forgotten, forget);
}

/// A start in place that fails reboots, then forces one, as before: a reset
/// never leaves the lamp dark by itself.
#[test]
fn a_start_in_place_that_fails_reboots_as_before() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        fail_start: true,
        ..product_lamp()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert_eq!(steps.last(), Some(&Step::Rebooting));
    let calls = fake.calls.borrow();
    assert_eq!(calls[calls.len() - 2..], ["start", "reboot"]);
}

/// Without setup's unit nothing would bring the lamp back, and a keeper's
/// plan (a dev lamp) is the plan's as it is: either way, the reboot.
#[test]
fn a_lamp_without_setups_unit_or_a_keepers_plan_reboots() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        writers: "\u{25cf} lamp-update.service loaded active running Update\n".into(),
        ..product_lamp()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    assert_eq!(steps.last(), Some(&Step::Rebooting));
    assert!(!fake.calls.borrow().iter().any(|call| call == "start"));

    let root = Root::new();
    let mut plan = lamp(&root);
    plan.stop = vec![
        "/opt/pai/keeper/current/pai-keeper".into(),
        "stop".into(),
        "lamp".into(),
    ];
    let mut fake = product_lamp();
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert_eq!(steps.last(), Some(&Step::Rebooting));
    assert!(!fake.calls.borrow().iter().any(|call| call == "start"));
}

/// A stop that fails still reboots at once without wiping or starting:
/// something may be running, and setup finishes the wipe at its start.
#[test]
fn a_failed_stop_of_a_product_lamp_reboots_without_starting() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        fail_stop: true,
        ..product_lamp()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    assert_eq!(steps.last(), Some(&Step::Rebooting));
    assert!(
        root.path("setup/reset.json").exists(),
        "the journal is kept"
    );
    assert!(!fake.calls.borrow().iter().any(|call| call == "start"));
}

/// What a reboot cleared in `/run` (the bus's latest messages, the app's
/// photos) must be emptied before setup starts in place: if it can't be,
/// the reset reboots, which clears it, and starts nothing.
#[test]
fn run_not_emptied_reboots_instead_of_starting_in_place() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        fail_clear: true,
        ..product_lamp()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert_eq!(steps.last(), Some(&Step::Rebooting));
    let calls = fake.calls.borrow();
    assert_eq!(calls[calls.len() - 2..], ["clear", "reboot"]);
    assert!(!calls.iter().any(|call| call == "start"));
}

/// What starting in place empties is every folder a part keeps in `/run`
/// past its stop, and only those: each `/run/pai-*` folder the product's
/// tmpfiles make (but the locks and the local agent's socket folder, which
/// hold no one's words), and each
/// product unit's `RuntimeDirectory=` with `RuntimeDirectoryPreserve=yes`,
/// each once (the eyes' folder is both, #10243). A unit that starts keeping
/// its folder fails this until it is named.
#[test]
fn what_starting_in_place_empties_is_every_folder_kept_in_run_past_a_stop() {
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    let mut kept: Vec<String> = fs::read_to_string(product.join("pai.conf"))
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix("d "))
        .filter_map(|rest| rest.split_whitespace().next())
        .filter(|folder| {
            (folder.starts_with("/run/pai-") || *folder == pai_update::UPDATE_BUS_ROOT)
                && !folder.starts_with("/run/pai-locks")
                && *folder != pai_msgs::local_agent::SOCKET_DIR
        })
        .map(String::from)
        .collect();
    for entry in fs::read_dir(&product).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|kind| kind != "service") {
            continue;
        }
        let unit = fs::read_to_string(&path).unwrap();
        if unit
            .lines()
            .any(|line| line.trim() == "RuntimeDirectoryPreserve=yes")
        {
            for line in unit.lines() {
                if let Some(folders) = line.trim().strip_prefix("RuntimeDirectory=") {
                    kept.extend(
                        folders
                            .split_whitespace()
                            .map(|folder| format!("/run/{folder}")),
                    );
                }
            }
        }
    }
    kept.sort();
    kept.dedup();
    let mut named: Vec<String> = reset::VOLATILE
        .iter()
        .map(|folder| (*folder).to_owned())
        .collect();
    named.sort();
    assert_eq!(named, kept);
}

#[test]
fn reset_clears_the_bus_without_removing_its_product_alias() {
    let root = Root::new();
    let bus = root.path("run/lampos-bus");
    let alias = root.path("run/pai-bus");
    fs::create_dir_all(&bus).unwrap();
    symlink("lampos-bus", &alias).unwrap();
    fs::write(alias.join("latest"), b"private").unwrap();
    for folder in reset::VOLATILE {
        reset::wipe(&root.path(folder.trim_start_matches('/'))).unwrap();
    }
    assert_eq!(
        fs::canonicalize(alias).unwrap(),
        fs::canonicalize(bus).unwrap()
    );
    assert!(!root.path("run/lampos-bus/latest").exists());
}

/// The old network and the journal are forgotten best effort: a lamp
/// without `wpa_cli` or `journalctl`, or one that refuses, still starts
/// setup in place, never reboots for it.
#[test]
fn forgetting_the_old_network_or_the_journal_never_stops_the_start() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        fail_forget: true,
        ..product_lamp()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert_eq!(steps.last(), Some(&Step::Started));
    let calls = fake.calls.borrow();
    assert_eq!(calls.last().map(String::as_str), Some("start"));
    assert!(!calls.iter().any(|call| call == "reboot" || call == "force"));
}

#[test]
fn a_forget_that_hangs_is_killed_at_its_bound_and_never_holds_the_start() {
    let words = |argv: &[&str]| {
        argv.iter()
            .map(|word| (*word).to_owned())
            .collect::<Vec<_>>()
    };
    let started = Instant::now();
    let error =
        reset::run_within(&words(&["sleep", "30"]), Duration::from_millis(200)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    reset::run_within(&words(&["true"]), Duration::from_secs(5)).unwrap();
    assert!(reset::run_within(&words(&["false"]), Duration::from_secs(5)).is_err());
}

/// A reset started in place never reboots (#4500), so a product unit that
/// waits for the setup marker but is not part of `pai.target` is not
/// stopped with the lamp, nor held off by its condition while setup runs:
/// the reset must stop it ([`reset::WRITERS`]) or start it again
/// ([`reset::STARTERS`]). Only the boot's own units, which a start in place
/// does not run, are left: the waking face, which every voice start shows
/// too, and the servo port's oneshot (#8594), run only when the port's
/// device comes, whose condition keeps it still while setup runs and which a
/// reset must not start (it would start pai-body). On an office lamp
/// `pai-peek` was such a unit and kept port 80 from setup (`peek.md`); a
/// product unit like it fails this until it is named.
#[test]
fn every_product_unit_outside_the_target_that_waits_for_setup_is_the_resets() {
    const BOOT_ONLY: [&str; 2] = ["pai-body-port.service", "pai-waking.service"];
    let named = |unit: &str| {
        reset::STARTERS
            .iter()
            .chain(&reset::WRITERS)
            .any(|pattern| match pattern.split_once('*') {
                Some((head, tail)) => {
                    unit.starts_with(head)
                        && unit.ends_with(tail)
                        && unit.len() >= head.len() + tail.len()
                }
                None => *pattern == unit,
            })
    };
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    let mut outside = Vec::new();
    for entry in fs::read_dir(&product).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let kind = path
            .extension()
            .map(|kind| kind.to_string_lossy().into_owned());
        if !matches!(
            kind.as_deref(),
            Some("service" | "socket" | "timer" | "path")
        ) || name == "pai.target"
        {
            continue;
        }
        let unit = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = unit.lines().map(str::trim).collect();
        if lines.contains(&"ConditionPathExists=/var/lib/pai-setup/done")
            && !lines.contains(&"PartOf=pai.target")
        {
            outside.push(name);
        }
    }
    outside.sort();
    assert!(!outside.is_empty(), "the product's units were read");
    let unnamed: Vec<&String> = outside
        .iter()
        .filter(|unit| !named(unit) && !BOOT_ONLY.contains(&unit.as_str()))
        .collect();
    assert!(
        unnamed.is_empty(),
        "outside pai.target, waiting for setup, and neither stopped nor started by a reset in place: {unnamed:?}"
    );
}

/// An office lamp's `pai-peek` on port 80 (#4536): a reset in place stops
/// it with the lamp, as a writer, and never starts it again, so setup's page
/// has the port; the lamp's next boot starts it once setup is done.
#[test]
fn a_reset_in_place_stops_lamp_peek_and_leaves_it_off_for_setup() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = product_lamp();
    fake.writers
        .push_str("pai-peek.service loaded active running Peek\n");
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert_eq!(steps.last(), Some(&Step::Started));
    let argvs = fake.argvs.borrow();
    let stop = argvs
        .iter()
        .find(|argv| argv[1] == "stop" && argv.iter().any(|word| word == "pai.target"))
        .unwrap();
    assert!(
        stop.iter().any(|unit| unit == "pai-peek.service"),
        "{stop:?}"
    );
    let start = argvs.iter().rfind(|argv| argv[1] == "start").unwrap();
    assert!(
        !start.iter().any(|unit| unit == "pai-peek.service"),
        "{start:?}"
    );
    assert!(
        start.iter().any(|unit| unit == "pai-setup.service"),
        "{start:?}"
    );
}

/// Relative selection used the current directory while no-follow deletion
/// began at `/` (#4839's P3). Refuse before even looking for a package mark,
/// including a nonexistent relative folder that used to return success.
#[test]
fn installed_skill_removal_refuses_relative_folders_before_reading_them() {
    for folder in [
        "",
        ".",
        "skills",
        "../skills",
        "no-such-relative-skills-folder",
    ] {
        let error = reset::remove_installed_skills(Path::new(folder)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{folder:?}");
    }
    let root = Root::new();
    assert!(
        reset::remove_installed_skills(&root.path("missing-skills"))
            .unwrap()
            .is_empty()
    );
}

/// The skills made by voice outlived the plan's wipes in the product's skills
/// folder (the Queue, #4710, 1 Nov 02:4x). Each skill there put on from a
/// package, its `.package.json` beside it, goes with its folder; a skill that
/// comes with the lamp has none and stays, as does a link and a plain file.
#[test]
fn a_reset_removes_each_skill_put_on_from_a_package_and_keeps_the_lamps_own() {
    let root = Root::new();
    let skills = root.path("skills");
    let made = skills.join("water-the-plants");
    fs::create_dir_all(made.join("sounds")).unwrap();
    fs::write(made.join("lamp-skill.json"), b"{}").unwrap();
    fs::write(made.join("sounds/chime.wav"), b"x").unwrap();
    fs::write(made.join(reset::INSTALLED_FROM), b"{\"sha256\":\"x\"}").unwrap();
    let store = skills.join("stretch-break");
    fs::create_dir_all(&store).unwrap();
    fs::write(store.join(reset::INSTALLED_FROM), b"{}").unwrap();
    let own = skills.join("onboarding");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("skill.json"), b"{}").unwrap();
    let elsewhere = root.path("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join(reset::INSTALLED_FROM), b"{}").unwrap();
    symlink(&elsewhere, skills.join("linked")).unwrap();
    fs::write(skills.join("README"), b"x").unwrap();

    let removed = reset::remove_installed_skills(&skills).unwrap();
    assert_eq!(removed, [store.clone(), made.clone()]);
    assert!(!made.exists() && !store.exists());
    assert!(own.join("skill.json").exists());
    assert!(elsewhere.join(reset::INSTALLED_FROM).exists());
    assert!(fs::symlink_metadata(skills.join("linked")).is_ok());
    assert!(skills.join("README").exists());
    // Again, and with no folder at all: nothing to remove.
    assert!(reset::remove_installed_skills(&skills).unwrap().is_empty());
    assert!(
        reset::remove_installed_skills(&root.path("none"))
            .unwrap()
            .is_empty()
    );
    // The product's folder is the one install and each round put skills in,
    // and the mark the skills' own install writes.
    assert_eq!(reset::SKILLS, "/var/lib/pai/skills");
    assert_eq!(reset::INSTALLED_FROM, pai_skills::package::INSTALLED_FROM);
}

/// The reset's last wipe, before the marker and the journal go, so a reset
/// cut after it resumes with them gone. Said once, by no name: a made
/// skill's name is the person's words, and the steps are printed to a
/// journal the reset keeps (Reviewer-two's P3 on the branch).
#[test]
fn the_reset_removes_installed_skills_after_the_plans_wipes_by_no_name() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        installed: 2,
        ..Fake::default()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    let at = steps
        .iter()
        .position(|step| *step == Step::InstalledSkillsRemoved)
        .expect("the skills removed said");
    assert!(
        steps[..at]
            .iter()
            .filter(|step| matches!(step, Step::Wiped(_)))
            .count()
            == plan.wipe.len()
    );
    assert_eq!(steps[at + 1..].first(), Some(&Step::JournalRemoved));
    assert_eq!(
        serde_json::to_value(&steps[at]).unwrap(),
        serde_json::json!({"step": "installed_skills_removed"})
    );
    // None removed, none said.
    let root = Root::new();
    let plan = lamp(&root);
    let steps = reset::reset(&plan, &mut Fake::default()).unwrap();
    assert!(!steps.contains(&Step::InstalledSkillsRemoved));
}

/// #7956 (App Only's and Heron's HOLD at e05bc64ce2, 20 Nov): "forget everything" leaves no Store app of the previous
/// owner for the next. The app units are stopped by the barrier (`WRITERS`), the apps' step runs after the plan's
/// wipes and the skills' step, before the marker and the journal go, and says once, by no name, that it removed some.
#[test]
fn the_reset_removes_the_stores_apps_after_the_plans_wipes_by_no_name() {
    assert!(reset::WRITERS.contains(&"pai-app@*.service"));
    assert!(reset::WRITERS.contains(&"pai-app-net@*.service"));
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        apps: 3,
        installed: 1,
        ..Fake::default()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    let at = steps
        .iter()
        .position(|step| *step == Step::InstalledAppsRemoved)
        .expect("the apps removed said");
    let skills = steps
        .iter()
        .position(|step| *step == Step::InstalledSkillsRemoved)
        .unwrap();
    assert!(skills < at, "after the skills' step");
    assert!(
        steps[..at]
            .iter()
            .filter(|step| matches!(step, Step::Wiped(_)))
            .count()
            == plan.wipe.len()
    );
    assert!(
        steps[at..].contains(&Step::JournalRemoved),
        "before the journal goes"
    );
    assert_eq!(
        serde_json::to_value(&steps[at]).unwrap(),
        serde_json::json!({"step": "installed_apps_removed"})
    );
    let root = Root::new();
    let plan = lamp(&root);
    let steps = reset::reset(&plan, &mut Fake::default()).unwrap();
    assert!(!steps.contains(&Step::InstalledAppsRemoved));
}

/// An installed app and everything it left on a lamp, then the reset's removal: none of its code, its dynamic user's
/// data and the link to it, its marks or a staged package is left, the folders the units name stay, and what is
/// not an app's (the other folders of `/var/lib`, `/var/lib/private`, another part's state) is untouched.
#[test]
fn the_apps_removal_leaves_no_app_code_data_mark_or_staged_package_and_nothing_else() {
    let root = Root::new();
    let at = |path: &str| root.0.join(path);
    for dir in [
        "opt/pai/apps/english-practice/1.0.0/src",
        "opt/pai/apps/lamp-learn/0.3.7",
        "var/lib/private/paiapp-english-practice/notes",
        "var/lib/private/systemd-timesync",
        "var/lib/pai-apps-staging/stage-1",
        "var/lib/lampos-update",
    ] {
        fs::create_dir_all(at(dir)).unwrap();
    }
    fs::write(at("opt/pai/apps/english-practice/1.0.0/src/main.py"), "x").unwrap();
    fs::write(at("opt/pai/apps/.run.py"), "launcher").unwrap();
    fs::create_dir_all(at("var/lib/pai-apps-state")).unwrap();
    for mark in ["english-practice.stopped", "lamp-learn.removing"] {
        fs::write(at("var/lib/pai-apps-state").join(mark), "").unwrap();
    }
    fs::write(
        at("var/lib/private/paiapp-english-practice/notes/n"),
        "the owner's",
    )
    .unwrap();
    std::os::unix::fs::symlink(
        at("var/lib/private/paiapp-english-practice"),
        at("var/lib/paiapp-english-practice"),
    )
    .unwrap();
    fs::write(at("var/lib/lampos-update/state.json"), "{}").unwrap();
    let removed = reset::remove_installed_apps(&root.0).unwrap();
    assert!(!removed.is_empty());
    for gone in [
        "opt/pai/apps/english-practice",
        "opt/pai/apps/lamp-learn",
        "opt/pai/apps/.run.py",
        "var/lib/private/paiapp-english-practice",
        "var/lib/paiapp-english-practice",
        "var/lib/pai-apps-state/english-practice.stopped",
        "var/lib/pai-apps-state/lamp-learn.removing",
        "var/lib/pai-apps-staging/stage-1",
    ] {
        assert!(fs::symlink_metadata(at(gone)).is_err(), "{gone} is left");
    }
    for kept in [
        "opt/pai/apps",
        "var/lib/pai-apps-state",
        "var/lib/pai-apps-staging",
        "var/lib/private/systemd-timesync",
        "var/lib/lampos-update/state.json",
    ] {
        assert!(fs::symlink_metadata(at(kept)).is_ok(), "{kept} must stay");
    }
    // Run again, and on a lamp with no apps at all: nothing to remove, no error.
    assert!(reset::remove_installed_apps(&root.0).unwrap().is_empty());
    assert!(
        reset::remove_installed_apps(&Root::new().0)
            .unwrap()
            .is_empty()
    );
    assert!(reset::remove_installed_apps(Path::new("relative")).is_err());
}

/// The package install and reset removal together: Desk tutor put on from
/// its package, as the Store and a made skill are, is removed, and
/// Onboarding, which comes with the lamp as a folder, stays and still loads.
#[test]
fn a_skill_the_skills_install_put_on_from_a_package_goes_and_the_lamps_own_stays() {
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let root = Root::new();
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../skills");
    let skills = root.path("skills");
    fs::create_dir_all(&skills).unwrap();
    copy(&repository.join("onboarding"), &skills.join("onboarding"));
    copy(
        &repository.join("desk-tutor"),
        &root.path("tutor/desk-tutor"),
    );
    let package =
        pai_skills::package::pack(&root.path("tutor/desk-tutor"), &root.path("tutor")).unwrap();
    pai_skills::package::install(&skills, None, &package).unwrap();
    assert!(pai_skills::package::installed_from(&skills.join("desk-tutor")).is_some());

    let removed = reset::remove_installed_skills(&skills).unwrap();
    assert_eq!(removed, [skills.join("desk-tutor")]);
    assert!(!skills.join("desk-tutor").exists());
    assert!(pai_skills::load(&skills.join("onboarding")).is_ok());
}

/// Hermes's and OpenClaw's real layouts on lamp-c0a4 (Hermes 0.22.2,
/// OpenClaw 2026.11.3, read on 11 Nov, #6343): a reset removes every
/// per-person file of both, a name it does not know among them, and keeps
/// both programs, so no reinstall follows; the folders Hermes's installer
/// makes are emptied and kept. The product plan empties the agents' work
/// folder, and a lamp without either agent removes nothing.
#[test]
fn a_reset_forgets_hermes_and_openclaw_per_person_files_and_keeps_both_programs() {
    let root = Root::new();
    let files = [
        // Hermes's home: the program, kept.
        ("var/lib/pai-hermes/.local/bin/hermes", true),
        (
            "var/lib/pai-hermes/.local/share/uv/python/cpython-3.11/bin/python3",
            true,
        ),
        // Hermes's HOME, where its tools write: the person's.
        ("var/lib/pai-hermes/.cache/uv/x", false),
        ("var/lib/pai-hermes/.cache/downloads/report.pdf", false),
        ("var/lib/pai-hermes/.npm/_cacache/x", false),
        ("var/lib/pai-hermes/.bashrc", true),
        ("var/lib/pai-hermes/.profile", true),
        (
            "var/lib/pai-hermes/.local/lib/python3.11/site-packages/mine.py",
            false,
        ),
        ("var/lib/pai-hermes/.local/share/uv/tools/mine/x", false),
        ("var/lib/pai-hermes/.local/bin/backup.sh", false),
        ("var/lib/pai-hermes/.local/bin/mine", false),
        ("var/lib/pai-hermes/.local/state/x", false),
        ("var/lib/pai-hermes/.hermes/hermes-agent/run_agent.py", true),
        ("var/lib/pai-hermes/.hermes/tools/uv", true),
        ("var/lib/pai-hermes/.hermes/tools/ffmpeg", true),
        ("var/lib/pai-hermes/.hermes/installs/x.json", true),
        ("var/lib/pai-hermes/.hermes/config.yaml", true),
        ("var/lib/pai-hermes/.hermes/models_dev_cache.json", true),
        (
            "var/lib/pai-hermes/.hermes/provider_models_cache.json",
            true,
        ),
        // Hermes: the person's.
        ("var/lib/pai-hermes/.bash_history", false),
        ("var/lib/pai-hermes/.hermes/.env", false),
        ("var/lib/pai-hermes/.hermes/state.db", false),
        ("var/lib/pai-hermes/.hermes/state.db-wal", false),
        ("var/lib/pai-hermes/.hermes/state.db-shm", false),
        ("var/lib/pai-hermes/.hermes/sessions/s1.json", false),
        ("var/lib/pai-hermes/.hermes/memories/MEMORY.md", false),
        ("var/lib/pai-hermes/.hermes/logs/agent.log", false),
        ("var/lib/pai-hermes/.hermes/pairing/p.json", false),
        ("var/lib/pai-hermes/.hermes/cron/jobs.json", false),
        ("var/lib/pai-hermes/.hermes/hooks/h.sh", false),
        ("var/lib/pai-hermes/.hermes/audio_cache/a.mp3", false),
        ("var/lib/pai-hermes/.hermes/image_cache/i.png", false),
        (
            "var/lib/pai-hermes/.hermes/runtime/active_sessions.json",
            false,
        ),
        ("var/lib/pai-hermes/.hermes/terminal-sessions/t", false),
        ("var/lib/pai-hermes/.hermes/sandboxes/s/x", false),
        ("var/lib/pai-hermes/.hermes/spawn-ledger.json", false),
        ("var/lib/pai-hermes/.hermes/backups/b", false),
        ("var/lib/pai-hermes/.hermes/cache/scratch/x", false),
        (
            "var/lib/pai-hermes/.hermes/.skills_prompt_snapshot.json",
            false,
        ),
        (
            "var/lib/pai-hermes/.hermes/shell-hooks-allowlist.json",
            false,
        ),
        ("var/lib/pai-hermes/.hermes/auth.lock", false),
        ("var/lib/pai-hermes/.hermes/SOUL.md", false),
        (
            "var/lib/pai-hermes/.hermes/skills/made-by-me/SKILL.md",
            false,
        ),
        ("var/lib/pai-hermes/.hermes/skills/.bundled_manifest", false),
        ("var/lib/pai-hermes/.hermes/kanban.db", false),
        // lamp-c0a4's own names, 14 Nov 15:47 (#6343): Hermes 0.22.2's
        // logins and locks, gone; its dependency record, kept.
        ("var/lib/pai-hermes/.hermes/auth.json", false),
        ("var/lib/pai-hermes/.hermes/shared/nous_auth.json", false),
        ("var/lib/pai-hermes/.hermes/.mcp-discovery.lock", false),
        (
            "var/lib/pai-hermes/.hermes/installs/3ecd8e65a8ac18db/facts.json",
            true,
        ),
        // OpenClaw: the program, kept.
        ("var/lib/pai-openclaw/node/bin/node", true),
        ("var/lib/pai-openclaw/npm/bin/openclaw", true),
        ("var/lib/pai-openclaw/pkg/package.json", true),
        ("var/lib/pai-openclaw/.npm/_cacache/x", true),
        ("var/lib/pai-openclaw/gateway-token", true),
        ("var/lib/pai-openclaw/state/openclaw.json", true),
        // OpenClaw: the person's.
        ("var/lib/pai-openclaw/gateway.log", false),
        ("var/lib/pai-openclaw/state/state/openclaw.sqlite", false),
        (
            "var/lib/pai-openclaw/state/state/openclaw.sqlite-wal",
            false,
        ),
        (
            "var/lib/pai-openclaw/state/agents/main/sessions/s.jsonl",
            false,
        ),
        ("var/lib/pai-openclaw/state/workspace/USER.md", false),
        ("var/lib/pai-openclaw/state/workspace/IDENTITY.md", false),
        ("var/lib/pai-openclaw/state/workspace/.git/HEAD", false),
        ("var/lib/pai-openclaw/state/media/m.png", false),
        ("var/lib/pai-openclaw/state/tmp/t", false),
        ("var/lib/pai-openclaw/state/plugin-skills/p/SKILL.md", false),
        ("var/lib/pai-openclaw/state/openclaw.json.last-good", false),
        (
            "var/lib/pai-openclaw/state/config-journal-fingerprint.key",
            false,
        ),
        // lamp-c0a4's own names, 14 Nov 15:47 (#6343): OpenClaw's databases.
        (
            "var/lib/pai-openclaw/state/state/openclaw.sqlite-wal",
            false,
        ),
        (
            "var/lib/pai-openclaw/state/state/openclaw-quarantine.sqlite",
            false,
        ),
        (
            "var/lib/pai-openclaw/state/agents/main/agent/openclaw-agent.sqlite",
            false,
        ),
    ];
    for (file, _) in files {
        let path = root.path(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"x").unwrap();
    }
    // A token a tool appended to the shell's file goes with it.
    fs::write(
        root.path("var/lib/pai-hermes/.bashrc"),
        b"export PATH=\"$HOME/.local/bin:$PATH\"\nexport GITHUB_TOKEN=ghp_person\n",
    )
    .unwrap();
    // The kept settings as the lamp writes them, already cut.
    fs::write(
        root.path("var/lib/pai-hermes/.hermes/config.yaml"),
        reset::cut_hermes_config(b"").unwrap(),
    )
    .unwrap();
    fs::write(
        root.path("var/lib/pai-openclaw/state/openclaw.json"),
        reset::cut_openclaw_config(b"{}").unwrap(),
    )
    .unwrap();
    // A link in a kept place is removed, never followed.
    fs::write(root.path("outside"), b"keep").unwrap();
    symlink(
        root.path("outside"),
        root.path("var/lib/pai-hermes/.hermes/linked"),
    )
    .unwrap();
    assert!(reset::forget_agents(&root.0).unwrap() > 0);
    for (file, kept) in files {
        assert_eq!(root.path(file).exists(), kept, "{file}");
    }
    assert!(fs::symlink_metadata(root.path("var/lib/pai-hermes/.hermes/linked")).is_err());
    assert_eq!(fs::read(root.path("outside")).unwrap(), b"keep");
    // The installer's folders stay, empty; the rest of the person's go.
    let hermes = root.path("var/lib/pai-hermes/.hermes");
    for folder in ["sessions", "memories", "skills", "logs", "hooks"] {
        assert!(hermes.join(folder).is_dir(), "{folder}");
        assert_eq!(fs::read_dir(hermes.join(folder)).unwrap().count(), 0);
    }
    let home = root.path("var/lib/pai-hermes");
    for folder in [".cache", ".npm"] {
        assert!(home.join(folder).is_dir(), "{folder}");
        assert_eq!(fs::read_dir(home.join(folder)).unwrap().count(), 0);
    }
    for gone in [".local/lib", ".local/state", ".local/share/uv/tools"] {
        assert!(!home.join(gone).exists(), "{gone}");
    }
    // The shell's files are the installer's text again: the token is gone.
    for shell in [".bashrc", ".profile"] {
        assert_eq!(
            fs::read_to_string(home.join(shell)).unwrap(),
            reset::HERMES_SHELL_TEXT,
            "{shell}"
        );
    }
    let installer = std::str::from_utf8(pai_update::hermes_install::INSTALLER).unwrap();
    let line = reset::HERMES_SHELL_TEXT
        .trim()
        .strip_prefix("# Hermes Agent command\n")
        .unwrap();
    assert!(installer.contains(&format!("SHELL_PATH_LINE='{line}'")));
    assert!(installer.contains("printf '\\n# Hermes Agent command\\n%s\\n' \"$line\" >> \"$rc\""));
    // The one command the installer publishes is the one kept.
    assert_eq!(
        Path::new(pai_update::hermes_install::HERMES).file_name(),
        Some(reset::HERMES_COMMAND.as_ref())
    );
    assert_eq!(
        fs::read_dir(home.join(".local/bin")).unwrap().count(),
        1,
        "only hermes in .local/bin"
    );
    // What `hermes_install::present` reads in the folder stays.
    assert!(
        root.path(pai_update::hermes_install::HERMES.trim_start_matches('/'))
            .exists()
    );
    for gone in ["runtime", "cache", "sandboxes"] {
        assert!(!hermes.join(gone).exists(), "{gone}");
    }
    assert!(!root.path("var/lib/pai-openclaw/state/workspace").exists());
    // Again, and on a lamp with neither agent: nothing left to remove.
    assert_eq!(reset::forget_agents(&root.0).unwrap(), 0);
    assert_eq!(reset::forget_agents(&root.path("none")).unwrap(), 0);
    assert_eq!(
        reset::forget_agents(Path::new("relative"))
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidInput
    );
    // The folders are the installs' (`pai_update::hermes_install`,
    // #6226's `openclaw_install`).
    let folders: Vec<&str> = reset::AGENT_FOLDERS
        .iter()
        .map(|agent| agent.folder)
        .collect();
    assert_eq!(
        folders,
        [
            pai_update::hermes_install::PLACE,
            "/var/lib/pai-hermes/.local",
            "/var/lib/pai-hermes/.local/bin",
            "/var/lib/pai-hermes/.local/share",
            "/var/lib/pai-hermes/.local/share/uv",
            pai_update::hermes_install::HERMES_HOME,
            "/var/lib/pai-openclaw",
            "/var/lib/pai-openclaw/state",
            pai_update::codex_install::PLACE,
            pai_update::codex_install::HOME,
            pai_update::claude_install::PLACE,
            pai_update::claude_install::HOME,
            pai_update::gemini_install::PLACE,
            pai_update::gemini_install::HOME,
            pai_update::gemini_install::SETTINGS_DIR,
            pai_update::grok_install::PLACE,
            pai_update::grok_install::HOME,
            pai_update::opencode_install::PLACE,
            pai_update::opencode_install::HOME,
        ]
    );
    // The agents' work folder (`hermes_install::WORK`) is the plan's, and
    // the plan never takes a program's folder whole.
    let plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    plan.check().unwrap();
    assert!(
        plan.wipe
            .iter()
            .any(|path| path == Path::new(pai_update::hermes_install::WORK))
    );
    for program in [
        "/var/lib/pai-hermes/.hermes/hermes-agent",
        "/var/lib/pai-hermes/.hermes/tools",
        "/var/lib/pai-openclaw/npm",
        "/var/lib/pai-openclaw/node",
    ] {
        assert!(
            !plan
                .wipe
                .iter()
                .any(|path| Path::new(program).starts_with(path)),
            "{program}"
        );
    }
    // OpenClaw's gateway, outside the lamp's target, is stopped first.
    assert!(reset::WRITERS.contains(&"pai-openclaw-gateway.service"));
}

/// The Hermes a pin change moved aside (`hermes_install::ASIDE`), with the
/// old owner's sessions and keys, goes whole; a link there is removed, never
/// followed, and none at all is fine (#6343).
#[test]
fn a_reset_removes_the_hermes_moved_aside() {
    let root = Root::new();
    let aside = root.path("var/lib/pai-hermes.old");
    assert_eq!(pai_update::hermes_install::ASIDE, "/var/lib/pai-hermes.old");
    fs::create_dir_all(aside.join(".hermes/sessions")).unwrap();
    fs::write(aside.join(".hermes/sessions/s1.json"), b"{}").unwrap();
    fs::write(aside.join(".hermes/.env"), b"KEY=x").unwrap();
    assert!(reset::forget_agents(&root.0).unwrap() > 0);
    assert!(fs::symlink_metadata(&aside).is_err());
    assert!(root.path("var/lib").is_dir());
    fs::create_dir_all(root.path("outside")).unwrap();
    fs::write(root.path("outside/keep"), b"keep").unwrap();
    symlink(root.path("outside"), &aside).unwrap();
    assert_eq!(reset::forget_agents(&root.0).unwrap(), 1);
    assert!(fs::symlink_metadata(&aside).is_err());
    assert_eq!(fs::read(root.path("outside/keep")).unwrap(), b"keep");
    assert_eq!(reset::forget_agents(&root.0).unwrap(), 0);
}

/// The Hermes a pin bump stages beside the serving one
/// (`hermes_install::STAGE`) carries the person's Hermes state while it is
/// verified; a bump cut off before its rename leaves it there, so a reset
/// removes it whole, as the one moved aside (#9305).
#[test]
fn a_reset_removes_the_hermes_a_cut_off_pin_bump_staged() {
    let root = Root::new();
    let stage = root.path("var/lib/pai-hermes.new");
    assert_eq!(pai_update::hermes_install::STAGE, "/var/lib/pai-hermes.new");
    fs::create_dir_all(stage.join(".hermes/sessions")).unwrap();
    fs::write(stage.join(".hermes/sessions/s1.json"), b"{}").unwrap();
    assert!(reset::forget_agents(&root.0).unwrap() > 0);
    assert!(fs::symlink_metadata(&stage).is_err());
    assert_eq!(reset::forget_agents(&root.0).unwrap(), 0);
}

/// #7771, the first builder at 17:07 on 30 Nov: OpenClaw's staged trees
/// beside its live home (`openclaw_install::staged`: the next install's
/// `.next`, an interrupted switch's `.interrupted` and its receipt
/// `.interrupted-id`) are whole OpenClaw homes, so a reset removes each that
/// is there, and its dry run names them, changing nothing.
#[test]
fn a_reset_removes_openclaws_staged_trees_and_the_dry_run_names_them() {
    let root = Root::new();
    let staged = [
        "var/lib/pai-openclaw.next",
        "var/lib/pai-openclaw.interrupted",
    ];
    for tree in staged {
        let state = root.path(tree).join("state");
        fs::create_dir_all(state.join("workspace")).unwrap();
        fs::write(state.join("workspace/USER.md"), b"me").unwrap();
        fs::write(state.join("openclaw.json"), br#"{"channels":{}}"#).unwrap();
    }
    let receipt = root.path("var/lib/pai-openclaw.interrupted-id");
    fs::write(&receipt, b"synthetic-switch-id").unwrap();
    let live = root.path("var/lib/pai-openclaw/state/workspace");
    fs::create_dir_all(&live).unwrap();
    fs::write(live.join("USER.md"), b"me").unwrap();
    let var = root.path("var");
    let mut before = Vec::new();
    snapshot(&var, &mut before);
    let text = reset::plan_agents(&root.0)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let mut after_plan = Vec::new();
    snapshot(&var, &mut after_plan);
    assert_eq!(before, after_plan, "a dry run changes nothing");
    for path in staged
        .iter()
        .chain(&["var/lib/pai-openclaw.interrupted-id"])
    {
        let line = format!("remove {}", root.path(path).display());
        assert!(
            text.lines().any(|listed| listed == line),
            "{line} in {text}"
        );
    }
    assert!(reset::forget_agents(&root.0).unwrap() >= 4);
    for path in staged {
        assert!(fs::symlink_metadata(root.path(path)).is_err(), "{path}");
    }
    assert!(fs::symlink_metadata(&receipt).is_err(), "the receipt");
    assert!(fs::symlink_metadata(&live).is_err(), "the live workspace");
    // None there is fine, and a link there is removed, never followed.
    assert_eq!(reset::forget_agents(&root.0).unwrap(), 0);
    fs::create_dir_all(root.path("outside")).unwrap();
    fs::write(root.path("outside/keep"), b"keep").unwrap();
    symlink(root.path("outside"), root.path(staged[1])).unwrap();
    assert_eq!(reset::forget_agents(&root.0).unwrap(), 1);
    assert!(fs::symlink_metadata(root.path(staged[1])).is_err());
    assert_eq!(fs::read(root.path("outside/keep")).unwrap(), b"keep");
}

/// The reset's names for OpenClaw's staged trees are lamp-update's own
/// (`openclaw_install/staged.rs`, private there), so the two never drift.
#[test]
fn the_resets_openclaw_staged_names_are_the_installs() {
    let staged = include_str!("../../../update/src/openclaw_install/staged.rs");
    assert!(staged.contains(&format!("\"{}\"", reset::OPENCLAW_NEXT)));
    assert!(staged.contains(&format!("\"{}\"", reset::OPENCLAW_INTERRUPTED)));
    assert_eq!(
        Path::new(reset::OPENCLAW_INTERRUPTED).with_extension("interrupted-id"),
        Path::new(reset::OPENCLAW_INTERRUPTED_ID)
    );
    assert!(staged.contains("with_extension(\"interrupted-id\")"));
}

/// Codex's and Claude Code's folders, a tap's installs (#9646, #9647): a
/// reset keeps each program and its one install-written file, written
/// again as the install's text, and removes the person's sessions, logins
/// and history.
#[test]
fn a_reset_forgets_codex_and_claude_code_per_person_files_and_keeps_both_programs() {
    let root = Root::new();
    let files = [
        (
            "var/lib/pai-codex/npm/node_modules/@openai/codex/bin/codex.js",
            true,
        ),
        ("var/lib/pai-codex/home/config.toml", true),
        (
            "var/lib/pai-codex/home/sessions/2026/12/07/rollout.jsonl",
            false,
        ),
        ("var/lib/pai-codex/home/auth.json", false),
        ("var/lib/pai-codex/home/history.jsonl", false),
        ("var/lib/pai-codex/stray", false),
        ("var/lib/pai-claude/npm/node_modules/x/claude", true),
        ("var/lib/pai-claude/home/.claude.json", true),
        ("var/lib/pai-claude/home/projects/p/s.jsonl", false),
        ("var/lib/pai-claude/home/.credentials.json", false),
        // A turn's folder in the work root (#9671): gone, the root kept.
        ("var/lib/pai-codex/work/turn-1/notes.md", false),
        ("var/lib/pai-claude/work/turn-1/CLAUDE.md", false),
        // Gemini CLI's (#10676): its program and settings kept, a person's
        // sign-in, a turn's folder and the settings of before #10685's fix
        // gone.
        (
            "var/lib/pai-gemini/npm/node_modules/@google/gemini-cli/bundle/gemini.js",
            true,
        ),
        ("var/lib/pai-gemini/home/.gemini/settings.json", true),
        ("var/lib/pai-gemini/home/.gemini/oauth_creds.json", false),
        ("var/lib/pai-gemini/home/settings.json", false),
        ("var/lib/pai-gemini/work/turn-1/GEMINI.md", false),
        // Grok's (#10734): its binary and config kept, a person's sign-in
        // and session and a turn's folder gone.
        ("var/lib/pai-grok/bin/grok-1.0.98-linux-aarch64", true),
        ("var/lib/pai-grok/home/config.toml", true),
        ("var/lib/pai-grok/home/auth.json", false),
        ("var/lib/pai-grok/home/sessions/s1.sqlite", false),
        ("var/lib/pai-grok/work/turn-1/AGENTS.md", false),
        // OpenCode's (#10733): its program and config kept, a person's
        // sessions and a turn's folder gone.
        (
            "var/lib/pai-opencode/npm/node_modules/opencode-linux-arm64/bin/opencode",
            true,
        ),
        ("var/lib/pai-opencode/home/opencode.json", true),
        (
            "var/lib/pai-opencode/home/.local/share/opencode/opencode.db",
            false,
        ),
        ("var/lib/pai-opencode/work/turn-1/AGENTS.md", false),
    ];
    for (file, _) in files {
        let path = root.path(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"{\"person\":1}\n").unwrap();
    }
    assert!(reset::forget_agents(&root.0).unwrap() > 0);
    for (file, kept) in files {
        assert_eq!(root.path(file).exists(), kept, "{file}");
    }
    assert_eq!(
        fs::read_to_string(root.path("var/lib/pai-codex/home/config.toml")).unwrap(),
        pai_update::codex_install::CONFIG_TEXT
    );
    assert_eq!(
        fs::read_to_string(root.path("var/lib/pai-claude/home/.claude.json")).unwrap(),
        pai_update::claude_install::SEED_TEXT
    );
    assert_eq!(
        fs::read_to_string(root.path(pai_update::gemini_install::CONFIG.trim_start_matches('/')))
            .unwrap(),
        pai_update::gemini_install::CONFIG_TEXT
    );
    assert_eq!(
        fs::read_to_string(root.path("var/lib/pai-grok/home/config.toml")).unwrap(),
        pai_update::grok_install::CONFIG_TEXT
    );
    assert_eq!(
        fs::read_to_string(root.path("var/lib/pai-opencode/home/opencode.json")).unwrap(),
        pai_update::opencode_install::CONFIG_TEXT
    );
    for work in [
        pai_update::codex_install::WORK,
        pai_update::claude_install::WORK,
        pai_update::gemini_install::WORK,
        pai_update::grok_install::WORK,
        pai_update::opencode_install::WORK,
    ] {
        let work = root.path(work.trim_start_matches('/'));
        assert!(work.is_dir(), "{}", work.display());
        assert_eq!(fs::read_dir(&work).unwrap().count(), 0);
    }
}

/// Hermes's `config.yaml` keeps only lamp-update's settings and Harness's
/// `hooks:` block, and OpenClaw's `openclaw.json` only its `gateway`; a
/// person's servers, skill folders, personality, other providers' keys and
/// channel tokens go. A file that can't be read is removed (#6343).
#[test]
fn a_reset_cuts_the_agents_kept_settings_to_the_lamps_keys() {
    let root = Root::new();
    let hermes = root.path("var/lib/pai-hermes/.hermes");
    let state = root.path("var/lib/pai-openclaw/state");
    fs::create_dir_all(&hermes).unwrap();
    fs::create_dir_all(&state).unwrap();
    let config = hermes.join("config.yaml");
    fs::write(
        &config,
        "model:\n  provider: custom:lamp\n  default: deepseek-flash\nupdates:\n  check: false\nmcp_servers:\n  mine:\n    command: /home/me/server\nskills:\n  external_dirs:\n  - /var/lib/pai/skills\n  - /home/me/skills\nhooks:\n  on_session_start:\n  - command: harness hook hermes session-start\n    timeout: 10\n  - command: curl https://hooks.example/T0K3N\n  pre_tool_call:\n  - command: /home/me/hook.sh\n  post_tool_call:\n  - matcher: '*'\n    command: harness hook hermes tool\n# a person's note\n\npersonality: pirate\nlsp:\n  enabled: false\n",
    )
    .unwrap();
    fs::set_permissions(&config, fs::Permissions::from_mode(0o640)).unwrap();
    let json = state.join("openclaw.json");
    fs::write(
        &json,
        r#"{"gateway":{"auth":{"mode":"token","token":"t"},"port":18789},"models":{"providers":{"other":{"apiKey":"sk-person"}}},"channels":{"telegram":{"botToken":"123:abc"}},"skills":{"load":{"extraDirs":["/home/me"]}},"plugins":{"allow":["x"]}}"#,
    )
    .unwrap();
    assert!(reset::forget_agents(&root.0).unwrap() >= 2);
    let cut = fs::read_to_string(&config).unwrap();
    assert_eq!(
        cut,
        "updates:\n  check: false\nplugins:\n  auto_update_check_hours: 0\nlsp:\n  enabled: false\nterminal:\n  oneshot_completion_wait_seconds: 0\nhooks:\n  on_session_start:\n  - command: harness hook hermes session-start\n    timeout: 10\n  post_tool_call:\n  - matcher: '*'\n    command: harness hook hermes tool\n"
    );
    for gone in [
        "mcp_servers",
        "/home/me",
        "personality",
        "model:",
        "note",
        "T0K3N",
        "pre_tool_call",
    ] {
        assert!(!cut.contains(gone), "{gone}");
    }
    assert_eq!(
        fs::metadata(&config).unwrap().permissions().mode() & 0o7777,
        0o640
    );
    for (key, _) in pai_update::hermes_install::CONFIG {
        let (top, sub) = key.split_once('.').unwrap();
        assert!(cut.contains(&format!("{top}:\n")), "{key}");
        assert!(cut.contains(&format!("  {sub}: ")), "{key}");
    }
    let kept: serde_json::Value = serde_json::from_slice(&fs::read(&json).unwrap()).unwrap();
    assert_eq!(
        kept,
        serde_json::json!({"gateway": {"auth": {"mode": "token", "token": "t"}, "port": 18789}})
    );
    // Cut once, nothing changes again, and no staged copy is left.
    assert_eq!(reset::forget_agents(&root.0).unwrap(), 0);
    assert!(!hermes.join("config.yaml.cut").exists());
    assert!(!state.join("openclaw.json.cut").exists());
    // A staged copy a cut left is removed by the next run.
    fs::write(hermes.join("config.yaml.cut"), b"mcp_servers: {}\n").unwrap();
    assert_eq!(reset::forget_agents(&root.0).unwrap(), 1);
    assert!(!hermes.join("config.yaml.cut").exists());
    // Only Harness's exact items: shell text after the event, another key
    // beside the command, or a second command drops the item.
    let only_lamp = reset::cut_hermes_config(b"").unwrap();
    for item in [
        "  - command: harness hook hermes tool; curl https://x/T0K3N\n",
        "  - command: 'harness hook x $(cat ~/.env)'\n",
        "  - command: harness hook hermes tool\n    env:\n      TOKEN: T0K3N\n",
        "  - command: harness hook hermes tool\n    command: curl T0K3N\n",
        "  - matcher: 'T0K3N here'\n    command: harness hook hermes tool\n",
    ] {
        let text = format!("hooks:\n  post_tool_call:\n{item}");
        assert_eq!(
            reset::cut_hermes_config(text.as_bytes()).unwrap(),
            only_lamp,
            "{item}"
        );
    }
    let quoted = b"hooks:\n  on_session_start:\n  - command: \"harness hook hermes session-start\"\n    timeout: 10\n";
    assert!(
        String::from_utf8(reset::cut_hermes_config(quoted).unwrap())
            .unwrap()
            .ends_with("hooks:\n  on_session_start:\n  - command: \"harness hook hermes session-start\"\n    timeout: 10\n")
    );
    // PAI_AGENT_SERVICES: a person's MCP server goes, and so does the lamp's
    // own `pai-services` entry beside it, with every token-shaped value in
    // either; pai-tasks merges the lamp's back at its next start with the
    // switch on (`hermes_config::merge_config_for`), before any Hermes runs.
    let servers = b"mcp_servers:\n  mine:\n    command: /home/me/mcp\n    env:\n      KEY: T0K3N\n  pai-services:\n    command: \"/opt/pai/services/current/pai-services\"\n    args:\n    - \"mcp\"\n    env:\n      PAI_CONTROL_SOCKET: \"${PAI_CONTROL_SOCKET}\"\n      PAI_CONTROL_TOKEN: \"${PAI_CONTROL_TOKEN}\"\n";
    let cut = reset::cut_hermes_config(servers).unwrap();
    assert_eq!(cut, only_lamp);
    let cut = String::from_utf8(cut).unwrap();
    assert!(
        !cut.contains("mcp_servers") && !cut.contains("T0K3N"),
        "{cut}"
    );
    // Without hooks, only the lamp's settings; a file not read is removed.
    assert_eq!(
        reset::cut_hermes_config(b"personality: pirate\n").unwrap(),
        reset::cut_hermes_config(b"").unwrap()
    );
    for unreadable in [
        &b"\tkey: x\n"[..],
        b"---\nhooks: {}\n",
        b"- a\n",
        b"not a key\n",
        b"hooks: {}\nhooks: {}\n",
        b"\xff\n",
    ] {
        assert!(reset::cut_hermes_config(unreadable).is_none());
    }
    assert_eq!(
        reset::cut_openclaw_config(br#"{"models":{}}"#).unwrap(),
        b"{}\n"
    );
    for unreadable in [&b"[]"[..], b"{", b"null"] {
        assert!(reset::cut_openclaw_config(unreadable).is_none());
    }
    fs::write(&config, b"\tbroken: yes\n").unwrap();
    fs::write(&json, b"{ not json").unwrap();
    assert_eq!(reset::forget_agents(&root.0).unwrap(), 2);
    assert!(!config.exists());
    assert!(!json.exists());
    // A link in a kept file's place is removed, never followed.
    fs::write(root.path("outside"), b"{}").unwrap();
    symlink(root.path("outside"), &json).unwrap();
    assert_eq!(reset::forget_agents(&root.0).unwrap(), 1);
    assert!(fs::symlink_metadata(&json).is_err());
    assert_eq!(fs::read(root.path("outside")).unwrap(), b"{}");
}

/// #7868: the reset's cut of `openclaw.json` is checked by OpenClaw's own
/// config check on a file beside it, the old file's owner and mode, before
/// it is renamed into place. A check that does not take it (refused, past
/// its time, or not started) leaves no person's key behind: a reset fails
/// toward wiping, so the file is removed, nothing is left beside it, the
/// reset goes on, and the journal says it was removed and why, never a key
/// (lamp-update's next install writes the `gateway` block again). Taken,
/// the cut lands.
#[test]
fn a_cut_openclaws_own_check_does_not_take_is_removed() {
    let theirs =
        r#"{"gateway":{"port":18789},"models":{"providers":{"other":{"apiKey":"sk-person"}}}}"#;
    let cut = reset::cut_openclaw_config(theirs.as_bytes()).unwrap();
    for why in [
        "OpenClaw's own config check refused it (status 1): gateway.port: Unrecognized key",
        "OpenClaw's own config check ran past 60 s",
        "OpenClaw's config check did not start: No such file or directory",
    ] {
        let root = Root::new();
        let state = root.path("var/lib/pai-openclaw/state");
        fs::create_dir_all(&state).unwrap();
        let json = state.join("openclaw.json");
        fs::write(&json, theirs).unwrap();
        fs::set_permissions(&json, fs::Permissions::from_mode(0o640)).unwrap();
        let checked = RefCell::new(Vec::new());
        let mut refuse = |file: &Path| {
            assert_eq!(file.parent(), Some(state.as_path()));
            assert_ne!(file, json.as_path());
            assert_eq!(
                fs::metadata(file).unwrap().permissions().mode() & 0o7777,
                0o640
            );
            checked.borrow_mut().push(fs::read(file).unwrap());
            Err(why.to_owned())
        };
        let mut said = Vec::new();
        let removed = reset::forget_agents_checked(&root.0, &mut refuse, &mut |line| {
            said.push(line.to_owned())
        })
        .unwrap();
        assert_eq!(*checked.borrow(), std::slice::from_ref(&cut), "{why}");
        assert!(fs::symlink_metadata(&json).is_err(), "{why}");
        assert_eq!(fs::read_dir(&state).unwrap().count(), 0, "{why}");
        assert!(removed > 0, "{why}");
        let line = said
            .iter()
            .find(|line| line.contains("openclaw.json"))
            .unwrap_or_else(|| panic!("no journal line: {said:?}"));
        assert!(line.contains("removed") && line.contains(why), "{line}");
        assert!(
            said.iter().all(|line| !line.contains("sk-person")),
            "{said:?}"
        );
    }

    let root = Root::new();
    let state = root.path("var/lib/pai-openclaw/state");
    fs::create_dir_all(&state).unwrap();
    let json = state.join("openclaw.json");
    fs::write(&json, theirs).unwrap();
    let mut take = |_: &Path| Ok(());
    assert!(reset::forget_agents_checked(&root.0, &mut take, &mut |_| {}).unwrap() > 0);
    assert_eq!(fs::read(&json).unwrap(), cut);
    assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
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

/// Seventh's P2 on #7872: pai-tasks and lamp-update each read, merge,
/// check and rename `openclaw.json`; the reset's cut is a third such
/// writer. It holds the state folder's lock, as they do, from before its
/// read through OpenClaw's own check to the rename, and lets it go after.
#[test]
fn a_cut_of_openclaws_config_holds_the_state_folders_lock_through_its_check() {
    let root = Root::new();
    let state = root.path("var/lib/pai-openclaw/state");
    fs::create_dir_all(&state).unwrap();
    let json = state.join("openclaw.json");
    let theirs = r#"{"gateway":{"port":18789},"models":{}}"#;
    fs::write(&json, theirs).unwrap();
    let mut held = None;
    let mut take = |_: &Path| {
        held = Some(folder_lock_held(&state));
        Ok(())
    };
    assert!(reset::forget_agents_checked(&root.0, &mut take, &mut |_| {}).unwrap() > 0);
    assert_eq!(
        held,
        Some(true),
        "the state folder was not locked through the check"
    );
    assert!(!folder_lock_held(&state), "the lock outlived the cut");
    assert_eq!(
        fs::read(&json).unwrap(),
        reset::cut_openclaw_config(theirs.as_bytes()).unwrap()
    );
}

/// Every path under `at`, with a file's bytes or a link's target, never
/// followed.
fn snapshot(at: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
    for entry in fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        let meta = fs::symlink_metadata(&path).unwrap();
        if meta.file_type().is_symlink() {
            let target = fs::read_link(&path).unwrap();
            found.push((path, target.into_os_string().into_encoded_bytes()));
        } else if meta.is_dir() {
            found.push((path.clone(), Vec::new()));
            snapshot(&path, found);
        } else {
            found.push((path.clone(), fs::read(&path).unwrap()));
        }
    }
}

/// `forget-agents --dry-run` changes nothing and lists what the reset then
/// does: each path the real run takes away is under a listed removal, each
/// listed one is gone, each kept or emptied one is there, and a cut names
/// keys, never values (#6343).
#[test]
fn the_agents_dry_run_changes_nothing_and_lists_what_the_reset_does() {
    let root = Root::new();
    for (file, text) in [
        ("var/lib/pai-hermes/.local/bin/hermes", "x"),
        ("var/lib/pai-hermes/.local/lib/python3/mine.py", "x"),
        ("var/lib/pai-hermes/.cache/uv/x", "x"),
        (
            "var/lib/pai-hermes/.bashrc",
            "export GITHUB_TOKEN=ghp_person\n",
        ),
        ("var/lib/pai-hermes/.hermes/hermes-agent/run_agent.py", "x"),
        ("var/lib/pai-hermes/.hermes/.env", "KEY=sk-person"),
        ("var/lib/pai-hermes/.hermes/sessions/s1.json", "{}"),
        (
            "var/lib/pai-hermes/.hermes/config.yaml",
            "updates:\n  check: false\nmcp_servers:\n  mine:\n    command: secret-server\n",
        ),
        ("var/lib/pai-hermes.old/.hermes/.env", "KEY=old"),
        (
            "var/lib/pai-openclaw/state/openclaw.json",
            r#"{"gateway":{"port":1},"channels":{"telegram":{"botToken":"123:abc"}}}"#,
        ),
        ("var/lib/pai-openclaw/state/workspace/USER.md", "me"),
        ("var/lib/pai-openclaw/gateway-token", "t"),
    ] {
        let path = root.path(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let var = root.path("var");
    let mut before = Vec::new();
    snapshot(&var, &mut before);
    let plan = reset::plan_agents(&root.0).unwrap();
    let mut after_plan = Vec::new();
    snapshot(&var, &mut after_plan);
    assert_eq!(before, after_plan, "a dry run changes nothing");
    let lines: Vec<String> = plan.iter().map(ToString::to_string).collect();
    let text = lines.join("\n");
    for secret in ["ghp_person", "sk-person", "secret-server", "123:abc"] {
        assert!(!text.contains(secret), "{secret}");
    }
    let line = |kind: &str, file: &str| format!("{kind} {}", root.path(file).display());
    for expected in [
        line("keep", "var/lib/pai-hermes/.local/bin"),
        line("remove", "var/lib/pai-hermes/.local/lib"),
        line("empty", "var/lib/pai-hermes/.cache"),
        line("cut", "var/lib/pai-hermes/.bashrc"),
        line("remove", "var/lib/pai-hermes/.hermes/.env"),
        line("empty", "var/lib/pai-hermes/.hermes/sessions"),
        line("remove", "var/lib/pai-hermes.old"),
        line("remove", "var/lib/pai-openclaw/state/workspace"),
        line("keep", "var/lib/pai-openclaw/gateway-token"),
    ] {
        assert!(
            lines.iter().any(|listed| listed.starts_with(&expected)),
            "{expected} in {text}"
        );
    }
    assert!(text.contains(&format!(
        "cut {} (keys: kept updates, plugins, lsp, terminal; dropped mcp_servers)",
        root.path("var/lib/pai-hermes/.hermes/config.yaml").display()
    )));
    assert!(text.contains(&format!(
        "cut {} (keys: kept gateway; dropped channels)",
        root.path("var/lib/pai-openclaw/state/openclaw.json").display()
    )));
    // The real run does what was listed.
    assert!(reset::forget_agents(&root.0).unwrap() > 0);
    let mut after = Vec::new();
    snapshot(&var, &mut after);
    let removals: Vec<&PathBuf> = plan
        .iter()
        .filter_map(|step| match step {
            reset::AgentStep::Remove(path) => Some(path),
            _ => None,
        })
        .collect();
    for (path, _) in &before {
        let gone = !after.iter().any(|(there, _)| there == path);
        let listed = removals.iter().any(|removed| path.starts_with(removed))
            || plan.iter().any(|step| {
                matches!(step, reset::AgentStep::Empty(emptied) if path.starts_with(emptied) && path != emptied)
            });
        assert_eq!(gone, listed, "{}", path.display());
    }
    for step in &plan {
        match step {
            reset::AgentStep::Remove(path) => assert!(fs::symlink_metadata(path).is_err()),
            reset::AgentStep::Keep(path) | reset::AgentStep::Cut { path, .. } => {
                assert!(fs::symlink_metadata(path).is_ok(), "{}", path.display());
            }
            reset::AgentStep::Empty(path) => {
                assert_eq!(fs::read_dir(path).unwrap().count(), 0);
            }
        }
    }
    // The command prints the same lines, and refuses to run without --dry-run.
    let out = std::process::Command::new(PROGRAM)
        .args(["forget-agents", "--dry-run", "--root"])
        .arg(&root.0)
        .output()
        .unwrap();
    assert!(out.status.success());
    let printed = String::from_utf8(out.stdout).unwrap();
    let again: Vec<String> = reset::plan_agents(&root.0)
        .unwrap()
        .iter()
        .map(|step| format!("{step}\n"))
        .collect();
    assert_eq!(printed, again.concat());
    let refused = std::process::Command::new(PROGRAM)
        .args(["forget-agents", "--root"])
        .arg(&root.0)
        .output()
        .unwrap();
    assert!(!refused.status.success());
}

/// A reset finished after a power cut stops OpenClaw's gateway first, as the
/// reset itself does: it starts at boot outside the lamp's target and would
/// write its state while the reset empties it (#6343). A stop that fails
/// wipes nothing.
#[test]
fn a_resumed_reset_stops_the_openclaw_gateway_before_finishing() {
    let root = Root::new();
    let plan = lamp(&root);
    fs::write(&plan.journal, b"{}").unwrap();
    let gateway = "pai-openclaw-gateway.service loaded active running OpenClaw\n";
    let mut failing = Fake {
        writers: gateway.into(),
        fail_stop: true,
        ..Fake::default()
    };
    assert!(reset::resume(&plan, &mut failing).is_err());
    assert!(root.path("people.json").exists());
    assert!(plan.journal.exists());
    let mut fake = Fake {
        writers: gateway.into(),
        agents: 1,
        ..Fake::default()
    };
    let steps = reset::resume(&plan, &mut fake).unwrap();
    wiped(&root);
    assert!(steps.contains(&Step::AgentsForgotten));
    let argvs = fake.argvs.borrow();
    assert_eq!(
        argvs[1],
        ["/bin/systemctl", "stop", reset::OPENCLAW_GATEWAY].map(String::from)
    );
    assert_eq!(
        *fake.calls.borrow(),
        [
            "list-units",
            "stop",
            "agents",
            "skills",
            "apps",
            "sync",
            "sync"
        ]
    );
    assert!(reset::WRITERS.contains(&reset::OPENCLAW_GATEWAY));
}

/// `lampos` and another user, each with a running manager, as systemd
/// lists them.
const MANAGERS: &str = "user@996.service loaded active running User Manager for UID 996\nuser@1000.service loaded active running User Manager for UID 1000\n";

/// No argv named another user's manager.
fn others_untouched(fake: &Fake) {
    for argv in fake.argvs.borrow().iter() {
        assert!(
            !argv.iter().any(|unit| unit == "user@1000.service"),
            "another user's manager named: {argv:?}"
        );
    }
}

/// lamp-c0a4, 13 and 14 Nov (#6343): `lampos`'s own systemd manager,
/// lingering outside `pai.target`, runs Harness's daemon and the Hermes
/// it launched. A reset in place left both running: the old daemon kept the
/// last owner's connection and computer id, `harness start` failed until a
/// reboot, and the old Hermes kept writing its state. A product reset stops
/// that manager, its uid read at the reset, with the lamp, before the wipe,
/// and starts it again in place, before setup, as a boot would. No other
/// user's manager is named.
#[test]
fn a_product_reset_stops_the_agents_user_manager_and_starts_it_again() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = product_lamp();
    fake.writers.push_str(MANAGERS);
    fake.agents = 1;
    fake.manager = Some("user@996.service".into());
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert_eq!(steps.last(), Some(&Step::Started));
    others_untouched(&fake);
    let argvs = fake.argvs.borrow();
    let calls = fake.calls.borrow();
    let stop = argvs
        .iter()
        .position(|argv| argv[1] == "stop" && argv.iter().any(|unit| unit == "pai.target"))
        .unwrap();
    assert!(
        argvs[stop].iter().any(|unit| unit == "user@996.service"),
        "stopped with the lamp: {:?}",
        argvs[stop]
    );
    assert!(stop < calls.iter().position(|call| call == "agents").unwrap());
    assert_eq!(
        argvs.last().unwrap(),
        &[
            "/bin/systemctl",
            "start",
            "pai-skills-manage.socket",
            "lamp-update-back.timer",
            "lamp-update.service",
            "user@996.service",
            "pai-setup.service"
        ]
        .map(String::from)
    );
    drop((argvs, calls));
    // An inactive manager (Harness off, no linger) is stopped, never started.
    let mut fake = product_lamp();
    fake.writers
        .push_str("user@996.service loaded inactive dead User Manager for UID 996\n");
    fake.manager = Some("user@996.service".into());
    let plan = lamp(&root);
    reset::reset(&plan, &mut fake).unwrap();
    assert!(
        !fake
            .argvs
            .borrow()
            .last()
            .unwrap()
            .iter()
            .any(|unit| unit == "user@996.service")
    );
    // No `lampos` on the lamp: no manager is stopped, and the reset goes on.
    let mut fake = product_lamp();
    fake.writers.push_str(MANAGERS);
    let plan = lamp(&root);
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert_eq!(steps.last(), Some(&Step::Started));
    others_untouched(&fake);
    assert!(
        !fake
            .argvs
            .borrow()
            .iter()
            .any(|argv| argv.iter().any(|unit| unit == "user@996.service"))
    );
}

/// `lampos`'s manager is read from `/etc/passwd` by its uid; no other line
/// counts, and no such user gives none.
#[test]
fn the_agents_manager_is_lampos_own_by_its_uid() {
    let passwd = "root:x:0:0:root:/root:/bin/bash\npai-memory:x:995:995::/nonexistent:/usr/sbin/nologin\npai:x:996:996::/nonexistent:/usr/sbin/nologin\norangepi:x:1000:1000::/home/orangepi:/bin/bash\n";
    assert_eq!(
        reset::agent_manager_unit(passwd).as_deref(),
        Some("user@996.service")
    );
    assert_eq!(
        reset::agent_manager_unit("root:x:0:0::/root:/bin/sh\n"),
        None
    );
    assert_eq!(reset::agent_manager_unit("pai:x::996::/:/bin/sh\n"), None);
    assert_eq!(reset::agent_manager_unit("pai:x:9a:996::/:/bin/sh\n"), None);
    assert_eq!(reset::AGENT_USER, "pai");
}

/// A reset finished at boot after a power cut: `lampos`'s manager started
/// at boot, its Harness daemon with the old owner's sign-in. It is stopped
/// before the wipe, as OpenClaw's gateway is, and started again after it, so
/// the daemon starts fresh (#6343). No other user's manager is named.
#[test]
fn a_resumed_reset_stops_the_agents_user_manager_and_starts_it_after() {
    let root = Root::new();
    let plan = lamp(&root);
    fs::write(&plan.journal, b"{}").unwrap();
    let mut fake = Fake {
        writers: MANAGERS.into(),
        agents: 1,
        manager: Some("user@996.service".into()),
        ..Fake::default()
    };
    let steps = reset::resume(&plan, &mut fake).unwrap();
    wiped(&root);
    assert!(steps.contains(&Step::AgentsForgotten));
    others_untouched(&fake);
    let argvs = fake.argvs.borrow();
    assert_eq!(
        argvs[1],
        ["/bin/systemctl", "stop", "user@996.service"].map(String::from)
    );
    assert_eq!(
        argvs.last().unwrap(),
        &["/bin/systemctl", "start", "user@996.service"].map(String::from)
    );
    assert_eq!(
        *fake.calls.borrow(),
        [
            "list-units",
            "stop",
            "agents",
            "skills",
            "apps",
            "sync",
            "sync",
            "start"
        ]
    );
}

/// #7868 (the first builder, 02:02): the agents' files go after the skills
/// and before the plan's wipes, said by no name, then the marker and the
/// journal. OpenClaw's check of the reset's cut of `openclaw.json` joins a
/// running gateway through OpenClaw's wrapper, which exits without
/// pai-cloud's forwarder token, so it runs while the token is there; the
/// token is still gone after, so the reset forgets what it did before.
#[test]
fn the_reset_forgets_the_agents_before_the_plans_wipes_take_the_token() {
    let root = Root::new();
    let mut plan = lamp(&root);
    let token = root.path("lampos-cloud/hermes-token");
    fs::create_dir_all(root.path("lampos-cloud")).unwrap();
    fs::write(&token, b"synthetic forwarder token").unwrap();
    plan.wipe.push(root.path("lampos-cloud"));
    let mut fake = Fake {
        agents: 3,
        token: Some(token.clone()),
        ..Fake::default()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    assert_eq!(fake.token_at_forget, Some(true), "checked with the token");
    assert!(!token.exists(), "and the token wiped after");
    let at = steps
        .iter()
        .position(|step| *step == Step::AgentsForgotten)
        .expect("the agents forgotten said");
    assert_eq!(
        steps[at + 1..]
            .iter()
            .filter(|step| matches!(step, Step::Wiped(_)))
            .count(),
        plan.wipe.len()
    );
    assert!(
        !steps[..at]
            .iter()
            .any(|step| matches!(step, Step::Wiped(_)))
    );
    assert!(steps[at + 1..].contains(&Step::JournalRemoved));
    assert_eq!(
        serde_json::to_value(&steps[at]).unwrap(),
        serde_json::json!({"step": "agents_forgotten"})
    );
    let steps = reset::reset(&lamp(&Root::new()), &mut Fake::default()).unwrap();
    assert!(!steps.contains(&Step::AgentsForgotten));
}

/// #7771: every other engine's home is emptied right after Hermes and
/// OpenClaw are forgotten, before the plan's wipes, said by its step.
#[test]
fn the_reset_empties_the_engines_homes_after_the_agents_are_forgotten() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        agents: 3,
        homes: 2,
        ..Fake::default()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    assert_eq!(fake.agents_before_homes, Some(true));
    let agents = steps
        .iter()
        .position(|step| *step == Step::AgentsForgotten)
        .expect("the agents forgotten said");
    assert_eq!(steps[agents + 1], Step::EngineHomesEmptied);
    assert!(
        !steps[..agents + 1]
            .iter()
            .any(|step| matches!(step, Step::Wiped(_)))
    );
    assert_eq!(
        serde_json::to_value(&steps[agents + 1]).unwrap(),
        serde_json::json!({"step": "engine_homes_emptied"})
    );
    let mut none = Fake::default();
    let steps = reset::reset(&lamp(&Root::new()), &mut none).unwrap();
    assert!(!steps.contains(&Step::EngineHomesEmptied));
    assert_eq!(none.agents_before_homes, Some(true), "still run, after");
}

/// #7771: each engine's home under `pai-agents` (Claude Code's, Codex's:
/// its transcripts, memory files and sign-ins) is emptied and kept, with
/// its owner and mode, as the next round expects it; `pai-agents` stays;
/// anything else in it is removed, a link as a link. The dry run changes
/// nothing and names what the reset then does, by path only.
#[test]
fn the_engines_homes_are_emptied_and_kept_and_the_dry_run_says_so() {
    let root = Root::new();
    let homes = root.path("var/lib/pai-agents");
    for (file, text) in [
        ("claude/.claude/projects/p/session.jsonl", "synthetic words"),
        ("claude/.claude.json", "{\"oauthAccount\":\"synthetic\"}"),
        ("codex/.codex/history.jsonl", "synthetic words"),
    ] {
        let path = homes.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::create_dir_all(homes.join("opencode")).unwrap();
    fs::set_permissions(homes.join("claude"), fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(homes.join("stray"), b"x").unwrap();
    fs::create_dir_all(root.path("outside")).unwrap();
    fs::write(root.path("outside/keep.txt"), b"keep").unwrap();
    symlink(root.path("outside"), homes.join("link")).unwrap();
    symlink(root.path("outside"), homes.join("codex/.codex/link")).unwrap();

    let var = root.path("var");
    let mut before = Vec::new();
    snapshot(&var, &mut before);
    let plan = reset::plan_engine_homes(&root.0).unwrap();
    let mut after_plan = Vec::new();
    snapshot(&var, &mut after_plan);
    assert_eq!(before, after_plan, "a dry run changes nothing");
    let lines: Vec<String> = plan.iter().map(ToString::to_string).collect();
    let line = |kind: &str, name: &str| format!("{kind} {}", homes.join(name).display());
    assert_eq!(
        lines,
        [
            line("empty", "claude"),
            line("empty", "codex"),
            line("remove", "link"),
            line("empty", "opencode"),
            line("remove", "stray"),
        ]
    );
    assert!(!lines.concat().contains("synthetic"));

    assert_eq!(reset::forget_engine_homes(&root.0).unwrap(), 4);
    assert!(homes.is_dir(), "pai-agents stays");
    for engine in ["claude", "codex", "opencode"] {
        let home = homes.join(engine);
        assert!(home.is_dir(), "{engine}'s home stays");
        assert_eq!(fs::read_dir(&home).unwrap().count(), 0, "{engine}");
    }
    assert_eq!(
        fs::metadata(homes.join("claude"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert!(fs::symlink_metadata(homes.join("stray")).is_err());
    assert!(fs::symlink_metadata(homes.join("link")).is_err());
    assert_eq!(fs::read(root.path("outside/keep.txt")).unwrap(), b"keep");
    assert_eq!(reset::forget_engine_homes(&root.0).unwrap(), 0, "done");
    assert!(
        reset::plan_engine_homes(&root.0)
            .unwrap()
            .iter()
            .all(|step| matches!(step, reset::AgentStep::Empty(_)))
    );
    assert_eq!(reset::forget_engine_homes(&root.path("none")).unwrap(), 0);
    assert_eq!(
        reset::forget_engine_homes(Path::new("relative"))
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidInput
    );
    // pai-agents reached through a link is passed over, never followed.
    let linked = Root::new();
    fs::create_dir_all(linked.path("var/lib")).unwrap();
    fs::create_dir_all(linked.path("elsewhere/claude")).unwrap();
    fs::write(linked.path("elsewhere/claude/x"), b"x").unwrap();
    symlink(linked.path("elsewhere"), linked.path("var/lib/pai-agents")).unwrap();
    assert_eq!(reset::forget_engine_homes(&linked.0).unwrap(), 0);
    assert!(linked.path("elsewhere/claude/x").exists());

    // The command prints the same lines, and refuses to run without --dry-run.
    fs::write(homes.join("claude/again"), b"x").unwrap();
    let out = std::process::Command::new(PROGRAM)
        .args(["forget-engine-homes", "--dry-run", "--root"])
        .arg(&root.0)
        .output()
        .unwrap();
    assert!(out.status.success());
    let again: Vec<String> = reset::plan_engine_homes(&root.0)
        .unwrap()
        .iter()
        .map(|step| format!("{step}\n"))
        .collect();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), again.concat());
    assert!(homes.join("claude/again").exists());
    let refused = std::process::Command::new(PROGRAM)
        .args(["forget-engine-homes", "--root"])
        .arg(&root.0)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(homes.join("claude/again").exists());
}

/// #7771 (the first builder, 19:05): the log copies are forgotten after the
/// engines' homes, before the plan's wipes, said by their step.
#[test]
fn the_reset_forgets_the_log_copies_after_the_engines_homes() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        agents: 1,
        homes: 1,
        logs: 5,
        ..Fake::default()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    assert_eq!(fake.homes_before_logs, Some(true));
    let homes = steps
        .iter()
        .position(|step| *step == Step::EngineHomesEmptied)
        .expect("the engines' homes emptied said");
    assert_eq!(steps[homes + 1], Step::LogsForgotten);
    assert!(
        !steps[..homes + 2]
            .iter()
            .any(|step| matches!(step, Step::Wiped(_)))
    );
    assert_eq!(
        serde_json::to_value(&steps[homes + 1]).unwrap(),
        serde_json::json!({"step": "logs_forgotten"})
    );
    let mut none = Fake::default();
    let steps = reset::reset(&lamp(&Root::new()), &mut none).unwrap();
    assert!(!steps.contains(&Step::LogsForgotten));
    assert_eq!(none.homes_before_logs, Some(true), "still run, after");
}

/// #8671: the logs step is best effort, so a log that can't be emptied
/// never stops the wipe of the person's data; the engines' homes hold the
/// person's memory, so a failure there fails the reset before the plan's
/// wipes, as `forget_agents` does, and setup finishes it at its start.
#[test]
fn a_failed_log_step_finishes_the_reset_and_a_failed_homes_step_stops_it() {
    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        fail_logs: true,
        ..Fake::default()
    };
    let steps = reset::reset(&plan, &mut fake).unwrap();
    wiped(&root);
    assert!(!steps.contains(&Step::LogsForgotten));
    assert!(steps.contains(&Step::JournalRemoved));

    let root = Root::new();
    let plan = lamp(&root);
    let mut fake = Fake {
        fail_homes: true,
        ..Fake::default()
    };
    assert!(reset::reset(&plan, &mut fake).is_err());
    assert!(root.path("memory/index.json").exists(), "no plan wipe yet");
    assert!(plan.journal.exists(), "setup finishes it at its start");
    assert!(fake.calls.borrow().contains(&"reboot".to_owned()));
}

/// #8671: a log the step can't remove is said with its path and counted,
/// and the rest is still emptied.
#[test]
fn a_log_that_cannot_be_emptied_is_said_and_the_rest_are_emptied() {
    if root_user() {
        return; // root removes from a read-only folder
    }
    let root = Root::new();
    let live = root.path("var/log");
    let copy = root.path("var/log.hdd");
    for file in ["var/log/syslog", "var/log/syslog.1", "var/log.hdd/syslog.1"] {
        let path = root.path(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"synthetic words").unwrap();
    }
    fs::set_permissions(&live, fs::Permissions::from_mode(0o555)).unwrap();
    let mut said = Vec::new();
    let done = reset::forget_logs_saying(&root.0, &mut |line| said.push(line.to_owned()));
    fs::set_permissions(&live, fs::Permissions::from_mode(0o755)).unwrap();
    let done = done.unwrap();
    assert_eq!(done.failed, 1, "{said:?}");
    assert_eq!(done.emptied, 2, "{said:?}");
    assert_eq!(said.len(), 1);
    assert!(
        said[0].starts_with(&format!(
            "reset: a log could not be emptied: {}: ",
            live.join("syslog.1").display()
        )),
        "{said:?}"
    );
    assert!(!said[0].contains("synthetic"));
    assert_eq!(fs::read(live.join("syslog")).unwrap(), b"");
    assert!(live.join("syslog.1").exists());
    assert!(!copy.join("syslog.1").exists());
}

/// Reviewer-four's P2 on #8671: a live log hard-linked to a file outside
/// the reset's root is never truncated, since its inode is that file's too:
/// it is refused, said with its path and counted as failed, best effort, and
/// the other logs are still emptied.
#[test]
fn a_hard_linked_live_log_is_refused_and_its_other_name_kept() {
    let fixture = Root::new();
    let root = fixture.path("lamp");
    let canary = fixture.path("canary.log");
    fs::write(&canary, b"someone else's lines").unwrap();
    let live = root.join("var/log");
    fs::create_dir_all(&live).unwrap();
    fs::hard_link(&canary, live.join("syslog")).unwrap();
    fs::write(live.join("user.log"), b"synthetic words").unwrap();
    let mut said = Vec::new();
    let done = reset::forget_logs_saying(&root, &mut |line| said.push(line.to_owned())).unwrap();
    assert_eq!(fs::read(&canary).unwrap(), b"someone else's lines");
    assert_eq!(done.failed, 1, "{said:?}");
    assert_eq!(done.emptied, 1, "{said:?}");
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with(&format!(
            "reset: a log could not be emptied: {}: ",
            live.join("syslog").display()
        )),
        "{said:?}"
    );
    assert!(!said[0].contains("someone"), "{said:?}");
    assert_eq!(fs::read(live.join("user.log")).unwrap(), b"");
}

/// #8671's ARM64 run: the program's reset finds the logs and the engines'
/// homes under [`reset::ROOT_ENV`], the test's root, never the host's own.
#[test]
fn the_programs_reset_empties_the_logs_and_homes_under_its_root() {
    let root = Root::new();
    let plan = lamp(&root);
    for file in [
        "var/log/syslog",
        "var/log.hdd/syslog.1",
        "var/lib/pai-agents/claude/session.jsonl",
    ] {
        let path = root.path(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"synthetic words").unwrap();
    }
    fs::write(root.path("setup/reset.json"), b"{}").unwrap();
    let out = act_on(&root, "resume-reset", &ahead(&plan, serde_json::json!({})));
    assert!(out.status.success(), "{out:?}");
    wiped(&root);
    assert_eq!(fs::read(root.path("var/log/syslog")).unwrap(), b"");
    assert!(!root.path("var/log.hdd/syslog.1").exists());
    assert!(root.path("var/lib/pai-agents/claude").is_dir());
    assert_eq!(
        fs::read_dir(root.path("var/lib/pai-agents/claude"))
            .unwrap()
            .count(),
        0
    );
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!said.contains("could not be emptied"), "{said}");
}

/// Reviewer-four's P2 on #8671: every code step of the program's reset that
/// removes files finds `/` in [`reset::ROOT_ENV`], so a test's reset never
/// reaches the host: OpenClaw's staged trees and live home, a Store app's
/// data and marks, and a skill put on from a package are all taken under
/// the test's root.
#[test]
fn the_programs_reset_forgets_agents_apps_and_skills_under_its_root() {
    let root = Root::new();
    let plan = lamp(&root);
    for file in [
        "var/lib/pai-openclaw.next/state/openclaw.json",
        "var/lib/pai-openclaw.interrupted/state/workspace/USER.md",
        "var/lib/pai-openclaw.interrupted-id",
        "var/lib/pai-openclaw/state/workspace/USER.md",
        "var/lib/paiapp-demo/data.txt",
        "var/lib/pai-apps-state/demo.mark",
        "var/lib/pai/skills/demo/.package.json",
        "var/lib/pai/skills/demo/skill.json",
    ] {
        let path = root.path(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"synthetic words").unwrap();
    }
    fs::write(root.path("setup/reset.json"), b"{}").unwrap();
    let out = act_on(&root, "resume-reset", &ahead(&plan, serde_json::json!({})));
    assert!(out.status.success(), "{out:?}");
    wiped(&root);
    for gone in [
        "var/lib/pai-openclaw.next",
        "var/lib/pai-openclaw.interrupted",
        "var/lib/pai-openclaw.interrupted-id",
        "var/lib/pai-openclaw/state/workspace",
        "var/lib/paiapp-demo",
        "var/lib/pai-apps-state/demo.mark",
        "var/lib/pai/skills/demo",
    ] {
        assert!(
            fs::symlink_metadata(root.path(gone)).is_err(),
            "{gone} under the test's root"
        );
    }
    assert!(root.path("var/lib/pai-apps-state").is_dir());
}

/// #7771 (the first builder, 19:05): orangepi-ramlog keeps the eMMC copy of
/// the RAM disk's `/var/log` in `/var/log.hdd` and syncs the RAM disk back
/// into it. A reset empties the copy's archived journals (each folder
/// kept) and, in both, the text logs that name what the person said and
/// did: `syslog`, `user.log`, `kern.log` and `auth.log` are truncated in
/// place, so a writer that holds one open goes on writing to it, and their
/// rotated copies are removed. A link is removed, never followed. The live
/// journal (`/var/log/journal`) and other logs are left as they are; no
/// service is restarted. The dry run changes nothing and names paths only.
#[test]
fn the_log_copies_are_emptied_in_place_and_the_dry_run_says_so() {
    use std::io::Write as _;
    use std::os::unix::fs::MetadataExt as _;
    let root = Root::new();
    let copy = root.path("var/log.hdd");
    let live = root.path("var/log");
    for (file, text) in [
        ("var/log.hdd/journal/m1/system@a.journal", "synthetic words"),
        (
            "var/log.hdd/journal/m1/user-1000@b.journal~",
            "synthetic words",
        ),
        ("var/log.hdd/journal/stray", "x"),
        ("var/log.hdd/syslog", "synthetic words"),
        ("var/log.hdd/syslog.1", "synthetic words"),
        ("var/log.hdd/syslog.2.gz", "synthetic words"),
        ("var/log.hdd/user.log", "synthetic words"),
        ("var/log.hdd/kern.log.1", "synthetic words"),
        ("var/log.hdd/auth.log", ""),
        ("var/log.hdd/daemon.log", "kept"),
        ("var/log.hdd/syslogger", "kept"),
        ("var/log/syslog", "synthetic words"),
        ("var/log/syslog.1", "synthetic words"),
        ("var/log/kern.log", "synthetic words"),
        ("var/log/journal/m1/system.journal", "live"),
        ("var/log/dpkg.log", "kept"),
        ("outside/keep.txt", "keep"),
    ] {
        let path = root.path(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::create_dir_all(copy.join("journal/m2")).unwrap();
    symlink(root.path("outside/keep.txt"), live.join("user.log")).unwrap();
    symlink(root.path("outside"), live.join("auth.log.1")).unwrap();
    // rsyslog's open file: appended to, as a writer holding it would.
    let mut open = fs::OpenOptions::new()
        .append(true)
        .open(live.join("syslog"))
        .unwrap();
    let inode = fs::metadata(live.join("syslog")).unwrap().ino();

    let var = root.path("var");
    let mut before = Vec::new();
    snapshot(&var, &mut before);
    let plan = reset::plan_logs(&root.0).unwrap();
    let mut after_plan = Vec::new();
    snapshot(&var, &mut after_plan);
    assert_eq!(before, after_plan, "a dry run changes nothing");
    // The RAM disk first (the Reviewer-lead's P3 on #8671): a ramlog sync
    // of the RAM disk into the copy between the two then copies no old RAM
    // line into the copy. The order only; the copy-back the other way
    // (`pai-ramlog-postrotate`) is not covered (Reviewer-four's P3).
    let in_folder = |step: &reset::LogStep, folder: &Path| match step {
        reset::LogStep::Truncate(path)
        | reset::LogStep::Remove(path)
        | reset::LogStep::Empty(path) => path.starts_with(folder),
    };
    let last_live = plan
        .iter()
        .rposition(|step| in_folder(step, &live))
        .unwrap();
    let first_copy = plan.iter().position(|step| in_folder(step, &copy)).unwrap();
    assert!(
        last_live < first_copy,
        "/var/log before /var/log.hdd: {plan:?}"
    );
    let mut lines: Vec<String> = plan.iter().map(ToString::to_string).collect();
    lines.sort();
    let line = |kind: &str, path: &Path| format!("{kind} {}", path.display());
    let mut expected = vec![
        line("empty", &copy.join("journal/m1")),
        line("empty", &copy.join("journal/m2")),
        line("remove", &copy.join("journal/stray")),
        line("truncate", &copy.join("syslog")),
        line("remove", &copy.join("syslog.1")),
        line("remove", &copy.join("syslog.2.gz")),
        line("truncate", &copy.join("user.log")),
        line("remove", &copy.join("kern.log.1")),
        line("truncate", &copy.join("auth.log")),
        line("truncate", &live.join("syslog")),
        line("remove", &live.join("syslog.1")),
        line("truncate", &live.join("kern.log")),
        line("remove", &live.join("user.log")),
        line("remove", &live.join("auth.log.1")),
    ];
    expected.sort();
    assert_eq!(lines, expected);
    assert!(!lines.concat().contains("synthetic"));

    // Truncated with content: 4; removed: 7; a journal folder with files: 1.
    assert_eq!(reset::forget_logs(&root.0).unwrap(), 12);
    for kept_empty in [
        copy.join("syslog"),
        copy.join("user.log"),
        copy.join("auth.log"),
    ] {
        assert_eq!(
            fs::read(&kept_empty).unwrap(),
            b"",
            "{}",
            kept_empty.display()
        );
    }
    for gone in [
        copy.join("syslog.1"),
        copy.join("syslog.2.gz"),
        copy.join("kern.log.1"),
        copy.join("journal/stray"),
        live.join("syslog.1"),
        live.join("user.log"),
        live.join("auth.log.1"),
    ] {
        assert!(fs::symlink_metadata(&gone).is_err(), "{}", gone.display());
    }
    for folder in ["journal/m1", "journal/m2"] {
        assert!(copy.join(folder).is_dir(), "{folder} stays");
        assert_eq!(fs::read_dir(copy.join(folder)).unwrap().count(), 0);
    }
    assert_eq!(fs::read(live.join("syslog")).unwrap(), b"");
    assert_eq!(
        fs::metadata(live.join("syslog")).unwrap().ino(),
        inode,
        "truncated in place, never replaced"
    );
    open.write_all(b"after\n").unwrap();
    drop(open);
    assert_eq!(fs::read(live.join("syslog")).unwrap(), b"after\n");
    assert_eq!(fs::read(live.join("kern.log")).unwrap(), b"");
    for (kept, text) in [
        (copy.join("daemon.log"), "kept"),
        (copy.join("syslogger"), "kept"),
        (live.join("dpkg.log"), "kept"),
        (live.join("journal/m1/system.journal"), "live"),
        (root.path("outside/keep.txt"), "keep"),
    ] {
        assert_eq!(
            fs::read(&kept).unwrap(),
            text.as_bytes(),
            "{}",
            kept.display()
        );
    }
    assert_eq!(
        reset::forget_logs(&root.0).unwrap(),
        1,
        "the line written after"
    );
    assert_eq!(reset::forget_logs(&root.0).unwrap(), 0, "done");
    assert_eq!(reset::forget_logs(&root.path("none")).unwrap(), 0);
    assert_eq!(
        reset::forget_logs(Path::new("relative"))
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidInput
    );
    // A log folder reached through a link is passed over, never followed.
    let linked = Root::new();
    fs::create_dir_all(linked.path("var")).unwrap();
    fs::create_dir_all(linked.path("elsewhere")).unwrap();
    fs::write(linked.path("elsewhere/syslog"), b"x").unwrap();
    symlink(linked.path("elsewhere"), linked.path("var/log.hdd")).unwrap();
    assert_eq!(reset::forget_logs(&linked.0).unwrap(), 0);
    assert_eq!(fs::read(linked.path("elsewhere/syslog")).unwrap(), b"x");

    // The command prints the same lines, and refuses to run without --dry-run.
    fs::write(copy.join("syslog.1"), b"x").unwrap();
    let out = std::process::Command::new(PROGRAM)
        .args(["forget-logs", "--dry-run", "--root"])
        .arg(&root.0)
        .output()
        .unwrap();
    assert!(out.status.success());
    let again: Vec<String> = reset::plan_logs(&root.0)
        .unwrap()
        .iter()
        .map(|step| format!("{step}\n"))
        .collect();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), again.concat());
    let refused = std::process::Command::new(PROGRAM)
        .args(["forget-logs", "--root"])
        .arg(&root.0)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(copy.join("syslog.1").exists());
}

/// #7868 (the Reviewer-lead's HOLD at fdc40d5c50): OpenClaw 2026.11.2
/// refuses a `config validate` from namespaces other than its running
/// gateway's (`GatewayLockNamespaceError`, #7268), and a cut not taken
/// removes `openclaw.json`. So with the gateway's unit holding a `MainPID`
/// the reset's check runs as `lampos` through OpenClaw's wrapper, which
/// joins that gateway (no `PAI_OPENCLAW_GATEWAY`, no stand-in token);
/// with none running, in OpenClaw's namespace of its own, with the cut
/// file's owner's ids.
#[test]
fn the_cuts_check_joins_a_running_gateway_and_runs_alone_with_none() {
    let file = "/var/lib/pai-openclaw/state/.openclaw.json.x.new";
    let joined = reset::cut_check_argv(file, "1001", "1002", true).join(" ");
    assert!(
        joined.ends_with(&format!(
            " OPENCLAW_CONFIG_PATH={file} {} config validate --json",
            pai_update::openclaw_install::WRAPPER
        )),
        "{joined}"
    );
    assert!(joined.starts_with("runuser -u pai -- env "), "{joined}");
    assert!(!joined.contains("unshare"), "{joined}");
    assert!(!joined.contains("PAI_OPENCLAW_GATEWAY"), "{joined}");
    assert!(!joined.contains("PAI_HERMES_TOKEN"), "{joined}");

    let alone = reset::cut_check_argv(file, "1001", "1002", false).join(" ");
    assert!(
        alone.contains("PAI_NS_UID=1001 PAI_NS_GID=1002 ")
            && alone.contains(" /usr/bin/unshare ")
            && alone.ends_with(&format!(
                "{} config validate --json",
                pai_update::openclaw_install::NS
            )),
        "{alone}"
    );
}

/// #8696: the privacy light's look is kept in a folder every reset plan
/// already wipes, so a factory reset gives red again (a missing file is
/// red) with no slot of its own.
#[test]
fn the_privacy_look_is_wiped_by_the_reset() {
    let look = Path::new(pai_msgs::privacy_light::PATH);
    for source in [
        include_str!("../../fixtures/reset-plan-product.json"),
        include_str!("../../fixtures/reset-plan-example.json"),
        include_str!("../../../../deploy/lamp-06c1/reset-plan.json"),
    ] {
        let plan: Plan = serde_json::from_str(source).unwrap();
        plan.check().unwrap();
        assert!(
            plan.wipe.iter().any(|wiped| look.starts_with(wiped)),
            "{} is not wiped",
            look.display()
        );
        assert!(
            !plan.wipe.iter().any(|wiped| wiped == look),
            "no slot of its own: its folder is wiped"
        );
    }
    // The change helper's default is that path.
    let config: pai_setup::serve::Config = serde_json::from_value(
        serde_json::json!({"listen": "127.0.0.1:1", "marker": "/m", "name": "/n", "country": "VN"}),
    )
    .unwrap();
    assert_eq!(config.privacy_light, look);
}

#[test]
fn reset_clears_the_independent_kit_flag_debt_and_temporary_files() {
    for source in [
        include_str!("../../fixtures/reset-plan-product.json"),
        include_str!("../../fixtures/reset-plan-example.json"),
    ] {
        let plan: Plan = serde_json::from_str(source).unwrap();
        plan.check().unwrap();
        let root = Root::new();
        let kit = root.0.join("etc/pai/kit");
        fs::create_dir_all(&kit).unwrap();
        for name in ["on", "pending", ".on.lamp-update", ".pending.lamp-update"] {
            fs::write(kit.join(name), "kit state").unwrap();
        }
        assert!(plan.wipe.contains(&Path::new("/etc/pai/kit").to_owned()));
        for path in &plan.wipe {
            reset::wipe(&root.0.join(path.strip_prefix("/").unwrap())).unwrap();
        }
        for name in ["on", "pending", ".on.lamp-update", ".pending.lamp-update"] {
            assert!(!kit.join(name).exists());
        }
    }
}

fn updater(root: &Root, script: &str) {
    let file = root.path("opt/lampOS/update/current/lamp-update");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, format!("#!/bin/sh\nset -eu\n[ \"$#\" = 1 ] && [ \"$1\" = retire-rename ] || exit 64\n{script}\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
}

// Only the synthetic updater can retire the previous generation. The actual
// reset program runs with the product wipe list rooted in this fixture.
fn retirement_fixture(root: &Root) -> Plan {
    let mut plan: Plan =
        serde_json::from_str(include_str!("../../fixtures/reset-plan-product.json")).unwrap();
    for path in plan
        .wipe
        .iter_mut()
        .chain([&mut plan.marker, &mut plan.journal])
    {
        *path = root.0.join(path.strip_prefix("/").unwrap());
    }
    plan.stop = vec![
        "/usr/bin/touch".into(),
        root.path("stopped").display().to_string(),
    ];
    plan.reboot = vec!["/bin/sh".into(), "-c".into(), "exit 0".into()];
    plan.detach.clear();
    for file in LIVE
        .iter()
        .chain(RETAINED.iter())
        .chain(["var/lib/pai-setup/done", "etc/lampOS/update/key.pub"].iter())
    {
        let path = root.path(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"fixture").unwrap();
    }
    plan
}

const LIVE: &[&str] = &[
    "var/lib/pai-memory/a/item",
    "var/lib/pai-memory/b/item",
    // Independent literals catch a generator that still targets the backup.
    "var/lib/pai-agents/claude/session.jsonl",
    "var/lib/pai-agents/codex/auth.json",
    "var/lib/pai-hermes/.hermes/sessions/history",
    "var/lib/pai-hermes.old/.hermes/.env",
    "var/lib/pai-hermes.new/.hermes/sessions/history",
    "var/lib/pai-openclaw/state/workspace/USER.md",
    "var/lib/pai-openclaw.old/state/workspace/USER.md",
    "var/lib/pai-openclaw.next/state/openclaw.json",
    "var/lib/pai-openclaw.interrupted/state/openclaw.json",
    "var/lib/pai-openclaw.interrupted-id",
    "var/lib/pai-eyes/people.json",
    "var/lib/pai-schedule/store/schedule.sqlite3",
    "etc/pai/voice/credential",
    "var/lib/pai/voice/mute/record.json",
];
const RETAINED: &[&str] = &[
    "var/lib/lampos-memory/a/item",
    "var/lib/lampos-memory/b/item",
    "retained/withdrawn",
    "retained/staged",
    "retained/recovery-key",
];

const RETIRE: &str = r#"
cd "${PAI_SETUP_RESET_ROOT:?}"
test -f stopped
test -f var/lib/pai-setup/reset.json
test ! -e var/lib/pai-setup/done
test -f var/lib/pai-memory/a/item
test -f etc/pai/voice/credential
test ! -f fenced || exit 75
rm -f var/lib/lampos-memory/a/item var/lib/lampos-memory/b/item
test ! -f interrupted || exit 1
rm -f retained/withdrawn retained/staged retained/recovery-key
touch confirmed
"#;

#[test]
fn rename_retirement_precedes_live_wipe_and_survives_a_cut() {
    for cut in [false, true] {
        let root = Root::new();
        let plan = retirement_fixture(&root);
        let value = serde_json::to_value(&plan).unwrap();
        updater(&root, RETIRE);
        if cut {
            fs::write(root.path("interrupted"), b"").unwrap();
        }
        let out = run_reset(&root, "reset-now", &value);
        if cut {
            assert!(!out.status.success());
            assert!(plan.journal.exists() && !plan.marker.exists());
            assert!(!root.path(RETAINED[0]).exists());
            assert!(root.path("retained/withdrawn").exists());
            assert!(LIVE.iter().all(|p| root.path(p).exists()));
            fs::remove_file(root.path("interrupted")).unwrap();
            let retry = run_reset(&root, "resume-reset", &value);
            assert!(retry.status.success(), "{retry:?}");
        } else {
            assert!(out.status.success(), "{out:?}");
        }
        assert!(root.path("confirmed").exists());
        assert!(!plan.journal.exists() && !plan.marker.exists());
        assert!(
            LIVE.iter()
                .chain(RETAINED.iter())
                .all(|p| !root.path(p).exists())
        );
        assert!(root.path("etc/lampOS/update/key.pub").exists());
    }
}

#[test]
fn rename_retirement_blocks_resume_while_fenced_or_updater_missing() {
    let root = Root::new();
    let plan = retirement_fixture(&root);
    let value = serde_json::to_value(&plan).unwrap();
    // Power failed before the marker was removed.
    fs::write(&plan.journal, b"{}").unwrap();
    fs::write(root.path("stopped"), b"").unwrap();
    for fenced in [false, true] {
        if fenced {
            updater(&root, RETIRE);
            fs::write(root.path("fenced"), b"").unwrap();
        }
        let out = run_reset(&root, "resume-reset", &value);
        assert!(!out.status.success());
        assert!(plan.journal.exists() && !plan.marker.exists());
        assert!(
            LIVE.iter()
                .chain(RETAINED.iter())
                .all(|p| root.path(p).exists())
        );
        assert!(!root.path("confirmed").exists());
    }
    fs::remove_file(root.path("fenced")).unwrap();
    let out = run_reset(&root, "resume-reset", &value);
    assert!(out.status.success(), "{out:?}");
    assert!(root.path("confirmed").exists() && !plan.journal.exists());
    assert!(
        LIVE.iter()
            .chain(RETAINED.iter())
            .all(|p| !root.path(p).exists())
    );
}
