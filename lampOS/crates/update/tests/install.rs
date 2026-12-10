//! `lamp-update install` onto a blank lamp made of files, with a channel
//! and a machine of the test's own: no network, no systemd, no lamp
//! (docs/install.md, task #811).
#[path = "../../test-support/repo_file.rs"]
mod repo_file;

use lamp_update::{
    fetch::{Channel, Fetch},
    install::{self, Host, Install, PRODUCT, SETTINGS},
    manifest::{self, File, Manifest, sha256_hex},
    records::{Records, State},
};
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const CHANNEL: &str = "https://channel.test/lamp-voice/";

#[derive(Default)]
struct FakeChannel {
    files: HashMap<String, Vec<u8>>,
}

impl Channel for FakeChannel {
    fn fetch(&mut self, url: &str, most: u64, out: &mut dyn Write) -> Result<u64, Fetch> {
        let bytes = self.files.get(url).ok_or(Fetch::Missing)?;
        if bytes.len() as u64 > most {
            return Err(Fetch::Failed("larger than expected".into()));
        }
        out.write_all(bytes).unwrap();
        Ok(bytes.len() as u64)
    }
}

/// The machine: users go into the root's /etc/passwd, and every call is
/// remembered.
struct FakeHost {
    root: PathBuf,
    calls: Vec<String>,
    /// How many of the next `enable`s fail, as a `systemctl` that is not
    /// there yet or refuses.
    failing_enables: u32,
    /// `harness service install` refuses, as for a user it cannot serve.
    harness_refuses: bool,
    /// Each command `harness-off`'s steps ran, as its arguments.
    steps: Vec<String>,
    /// Each command Harness at boot's steps ran, as its arguments.
    boot_steps: Vec<String>,
    /// The step that fails: the first command containing this text.
    failing_step: Option<String>,
    /// What `harness service status --json` prints.
    status_json: String,
    /// What `pgrep` finds; none makes it end with 1, as `pgrep` does.
    pids: String,
    /// What each `harness version` says, in turn; when none is left, the
    /// version `harness-on` needs.
    versions: std::collections::VecDeque<Result<String, String>>,
    /// The sha256 of the lamp-update running install: the build's own
    /// unless a test says otherwise (#3733).
    running: Result<String, String>,
    /// Whether this run was handed over to already (#3733).
    handed_over: bool,
}

/// `harness service status --json` once the service is gone (Harness
/// 0.4.17's fields, `cli/src/lib/serviceCommand.ts`).
const STATUS_GONE: &str = r#"{"supported":true,"platform":"systemd","file":"/x","target":"/y","installed":false,"current":false,"registered":false,"running":false,"pid":null,"state":"inactive","lastExit":null,"failed":false,"linger":true,"unreachable":null}"#;

impl Host for FakeHost {
    fn add_user(&mut self, name: &str, groups: &[String]) -> Result<(), String> {
        let passwd = self.root.join("etc/passwd");
        let mut text = fs::read_to_string(&passwd).unwrap_or_default();
        text.push_str(&format!(
            "{name}:x:999:999::/nonexistent:/usr/sbin/nologin\n"
        ));
        fs::write(passwd, text).unwrap();
        self.calls
            .push(format!("useradd {name} {}", groups.join(",")));
        Ok(())
    }

    fn add_agent_user(&mut self, user: &str, group: &str) -> Result<(), String> {
        let passwd = self.root.join("etc/passwd");
        let mut text = fs::read_to_string(&passwd).unwrap_or_default();
        text.push_str(&format!("{user}:x:998:998::/home/{user}:/bin/bash\n"));
        fs::write(passwd, text).unwrap();
        let groups = self.root.join("etc/group");
        let mut text = fs::read_to_string(&groups).unwrap_or_default();
        if !text
            .lines()
            .any(|line| line.split(':').next() == Some(group))
        {
            text.push_str(&format!("{group}:x:997:{user}\n"));
            fs::write(groups, text).unwrap();
        }
        self.calls.push(format!("agentuser {user} {group}"));
        Ok(())
    }

    fn enable(&mut self, units: &[String]) -> Result<(), String> {
        self.calls.push(format!("enable {}", units.join(" ")));
        if self.failing_enables > 0 {
            self.failing_enables -= 1;
            return Err("systemctl enable: Failed to connect to bus".into());
        }
        Ok(())
    }

    fn tmpfiles(&mut self, path: &str) -> Result<(), String> {
        self.calls.push(format!("tmpfiles {path}"));
        Ok(())
    }

    fn harness_at_boot(&mut self, user: &str, home: &str) -> Result<(), String> {
        self.calls.push(format!("harness {user} {home}"));
        // The real steps, each through stand-ins, the drop-in written under
        // the root; `harness service install` refuses on demand.
        let (steps, refuses) = (&mut self.boot_steps, self.harness_refuses);
        install::harness_at_boot_with(
            &mut |argv: &[String]| {
                let line = argv.join(" ");
                steps.push(line.clone());
                match argv[0].as_str() {
                    "id" => Ok("999\n".into()),
                    _ if refuses && line.ends_with("service install") => {
                        Err("harness service install: no user manager".into())
                    }
                    _ => Ok(String::new()),
                }
            },
            &self.root,
            user,
            home,
        )?;
        // What logind and the Harness CLI leave behind.
        let linger = self.root.join("var/lib/systemd/linger");
        fs::create_dir_all(&linger).unwrap();
        fs::write(linger.join(user), "").unwrap();
        let unit = self
            .root
            .join(home.trim_start_matches('/'))
            .join(".config/systemd/user");
        fs::create_dir_all(&unit).unwrap();
        fs::write(unit.join("harnessd.service"), "[Service]\n").unwrap();
        Ok(())
    }

    fn harness_on(&mut self, user: &str, home: &str) -> Result<(), String> {
        self.calls.push(format!("harness-on {user} {home}"));
        // The real steps, each through stand-ins; the link is what `ln`
        // leaves, a file at HARNESS here.
        let (steps, failing, root) = (
            &mut self.steps,
            self.failing_step.clone(),
            self.root.clone(),
        );
        install::harness_on_with(
            &mut |argv: &[String]| {
                let line = argv.join(" ");
                steps.push(line.clone());
                if failing.as_deref().is_some_and(|step| line.contains(step)) {
                    return Err(format!("{line}: refused"));
                }
                match argv[0].as_str() {
                    "id" => Ok("999\n".into()),
                    "ln" => {
                        let link = root.join(argv[3].trim_start_matches('/'));
                        fs::create_dir_all(link.parent().unwrap()).unwrap();
                        // Never written through a link already there.
                        let _ = fs::remove_file(&link);
                        fs::write(link, "#!/bin/sh\n").unwrap();
                        Ok(String::new())
                    }
                    _ => Ok(String::new()),
                }
            },
            user,
            home,
        )
    }

    fn restart(&mut self, unit: &str) -> Result<(), String> {
        self.calls.push(format!("restart {unit}"));
        Ok(())
    }

    fn refresh(&mut self, argv: &[&str]) -> Result<(), String> {
        self.calls.push(format!("refresh {}", argv.join(" ")));
        // The transient unit's `rm -f --`, done under the root (#7254).
        if argv.first() == Some(&"systemd-run")
            && let Some(at) = argv.iter().position(|word| *word == "--")
        {
            for path in &argv[at + 1..] {
                let _ = fs::remove_file(self.root.join(path.trim_start_matches('/')));
            }
        }
        Ok(())
    }

    fn harness_version(&mut self, user: &str, home: &str) -> Result<String, String> {
        self.calls.push(format!("harness version {user} {home}"));
        self.versions
            .pop_front()
            .unwrap_or_else(|| Ok("0.4.23\n".into()))
    }

    fn harness_off(&mut self, user: &str, home: &str) -> Result<Vec<String>, String> {
        self.calls.push(format!("harness-off {user} {home}"));
        // The real steps, each through stand-ins for `id`, `runuser … harness`,
        // `loginctl` and `pgrep`.
        let (steps, failing) = (&mut self.steps, self.failing_step.clone());
        let (status, pids) = (self.status_json.clone(), self.pids.clone());
        let root = self.root.clone();
        let left = install::harness_off_with(
            &mut |argv: &[String]| {
                let line = argv.join(" ");
                steps.push(line.clone());
                if failing.as_deref().is_some_and(|step| line.contains(step)) {
                    return Err(format!("{line}: refused"));
                }
                match argv[0].as_str() {
                    "id" => Ok("999\n".into()),
                    "rm" => {
                        let _ = fs::remove_file(root.join(argv[2].trim_start_matches('/')));
                        Ok(String::new())
                    }
                    "pgrep" if pids.is_empty() => Err("pgrep: exit 1".into()),
                    "pgrep" => Ok(pids.clone()),
                    _ if line.ends_with("service status --json") => Ok(status.clone()),
                    _ => Ok(String::new()),
                }
            },
            user,
            home,
        )?;
        // What `harness_at_boot` left, gone: the CLI's unit and the linger.
        let _ = fs::remove_file(self.root.join("var/lib/systemd/linger").join(user));
        let _ = fs::remove_file(
            self.root
                .join(home.trim_start_matches('/'))
                .join(".config/systemd/user/harnessd.service"),
        );
        Ok(left)
    }

    fn utc_offset_minutes(&mut self, zone: &str) -> Result<i32, String> {
        self.calls.push(format!("offset {zone}"));
        Ok(if zone == "Asia/Ho_Chi_Minh" { 420 } else { 0 })
    }

    fn running_sha256(&mut self) -> Result<String, String> {
        self.running.clone()
    }

    fn handed_over(&mut self) -> bool {
        self.handed_over
    }

    fn hand_over(&mut self, exe: &std::path::Path) -> String {
        // A real hand-over never comes back; here it is only recorded.
        self.calls.push(format!("hand over {}", exe.display()));
        "faked".into()
    }
}

struct Lamp {
    _dir: tempfile::TempDir,
    root: PathBuf,
    channel: FakeChannel,
    host: FakeHost,
    config: Install,
    said: Vec<String>,
}

/// Every binary the product starts, the voice's worker and same-voice
/// check, and the body's factory tools: a line of text each.
fn binaries() -> Vec<String> {
    let mut names: Vec<String> = install::parts()
        .into_iter()
        .map(|part| part.binary)
        .collect();
    names.push("lamp-turn-end".into());
    names.push("lamp-same-voice".into());
    names.push("lamp-body-measure".into());
    names.push("lamp-body-mood".into());
    names
}

impl Lamp {
    /// A blank lamp: the base image's /etc, its zone and the update key.
    /// The channel carries `build` with every binary but those in `leave_out`.
    fn new(sequence: u64, leave_out: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        fs::create_dir_all(root.join("etc")).unwrap();
        fs::write(root.join("etc/passwd"), "root:x:0:0::/root:/bin/bash\n").unwrap();
        fs::write(
            root.join("etc/group"),
            "root:x:0:\naudio:x:29:\nvideo:x:44:\ndialout:x:20:\n",
        )
        .unwrap();
        fs::write(root.join("etc/timezone"), "Asia/Ho_Chi_Minh\n").unwrap();
        let document = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let key = Ed25519KeyPair::from_pkcs8(document.as_ref()).unwrap();
        let mut channel = FakeChannel::default();
        let mut files = Vec::new();
        let mut running = Err("no lamp-update in the build".to_owned());
        for name in binaries() {
            if leave_out.contains(&name.as_str()) {
                continue;
            }
            let bytes = format!("{name} of build {sequence}\n").into_bytes();
            if name == "lamp-update" {
                running = Ok(sha256_hex(&bytes));
            }
            files.push(File {
                name: name.clone(),
                sha256: sha256_hex(&bytes),
                size: bytes.len() as u64,
            });
            channel.files.insert(format!("{CHANNEL}{name}"), bytes);
        }
        let manifest = Manifest {
            schema: 1,
            channel: "lamp-voice".into(),
            sequence,
            commit: "a".repeat(40),
            files_url: CHANNEL.into(),
            files,
            units: Vec::new(),
            min_updater: None,
            models: Vec::new(),
            settings: Vec::new(),
            image: Vec::new(),
            reset_plan: None,
        };
        let bytes = serde_json::to_vec(&manifest).unwrap();
        channel.files.insert(
            format!("{CHANNEL}{}", manifest::ENVELOPE),
            manifest::seal(&bytes, &key).unwrap(),
        );
        let config = Install {
            root: root.clone(),
            channel: "lamp-voice".into(),
            channel_url: CHANNEL.into(),
            key: key.public_key().as_ref().try_into().unwrap(),
            records: "/var/lib/lampos-update/".into(),
            setup: false,
            models: Vec::new(),
        };
        let host = FakeHost {
            root: root.clone(),
            calls: Vec::new(),
            failing_enables: 0,
            harness_refuses: false,
            steps: Vec::new(),
            boot_steps: Vec::new(),
            failing_step: None,
            status_json: STATUS_GONE.into(),
            pids: String::new(),
            versions: Default::default(),
            running,
            handed_over: false,
        };
        Self {
            _dir: dir,
            root,
            channel,
            host,
            config,
            said: Vec::new(),
        }
    }

    fn install(&mut self) -> Result<install::Installed, String> {
        let said = &mut self.said;
        install::install(
            &self.config,
            &mut self.channel,
            &mut self.host,
            &mut |line: &str| said.push(line.to_owned()),
        )
    }

    fn on(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }
}

/// Every file and link under a folder, with its bytes or its target.
fn tree(root: &Path) -> BTreeMap<PathBuf, String> {
    let mut found = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            let key = path.strip_prefix(root).unwrap().to_path_buf();
            if meta.file_type().is_symlink() {
                found.insert(
                    key,
                    format!("-> {}", fs::read_link(&path).unwrap().display()),
                );
            } else if meta.is_dir() {
                folders.push(path);
            } else {
                found.insert(key, sha256_hex(&fs::read(&path).unwrap()));
            }
        }
    }
    found
}

#[test]
fn a_blank_lamp_gets_every_part_its_units_and_nothing_started() {
    use std::os::unix::fs::PermissionsExt;
    let mut lamp = Lamp::new(188, &[]);
    let done = lamp.install().unwrap();
    assert_eq!(done.sequence, 188);

    for part in install::parts() {
        let current = lamp.on(&format!("{}current", part.folder));
        let target = fs::read_link(&current).unwrap();
        assert_eq!(
            target.to_string_lossy().len(),
            64,
            "{current:?} -> {target:?}"
        );
        let binary = fs::read_to_string(current.join(&part.binary)).unwrap();
        assert_eq!(binary, format!("{} of build 188\n", part.binary));
    }
    // The voice's worker beside the voice, where the voice starts it.
    assert!(lamp.on("/opt/lampOS/voice/current/lamp-turn-end").is_file());
    // The same-voice check beside the voice, where the voice starts it.
    assert!(
        lamp.on("/opt/lampOS/voice/current/lamp-same-voice")
            .is_file()
    );
    // The body's factory tools beside the body, where steps.sh runs them (#2189).
    for tool in ["lamp-body-measure", "lamp-body-mood"] {
        assert!(
            lamp.on(&format!("/opt/lampOS/body/current/{tool}"))
                .is_file(),
            "{tool}"
        );
    }

    for (name, text) in PRODUCT {
        let written = fs::read_to_string(lamp.on(&format!("/etc/systemd/system/{name}"))).unwrap();
        assert_eq!(&written, text, "{name}");
        let mode = fs::metadata(lamp.on(&format!("/etc/systemd/system/{name}")))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o644, "{name}");
    }
    assert!(lamp.on("/etc/tmpfiles.d/lampos.conf").is_file());
    assert!(lamp.on("/etc/lampOS/controls/controls-pins.json").is_file());
    // Records' bound, or its timer runs nothing on a product lamp.
    assert!(lamp.on("/etc/lampOS/records.json").is_file());
    assert!(lamp.on("/etc/lampOS/expression/expression.json").is_file());
    assert_eq!(
        fs::read_to_string(lamp.on("/etc/lampOS/zone.env"))
            .unwrap()
            .lines()
            .filter(|line| !line.starts_with('#'))
            .collect::<Vec<_>>(),
        ["LAMP_ZONE=Asia/Ho_Chi_Minh", "LAMP_UTC_OFFSET_MINUTES=420"]
    );

    // Users, the tmpfiles, enabled; never started, and setup's marker never written.
    let calls = lamp.host.calls.join("\n");
    assert!(
        calls.contains("useradd lampos audio,video,dialout"),
        "{calls}"
    );
    assert!(calls.contains("useradd lampos-memory lampos"), "{calls}");
    // The local agent's user in its group, made once and never `lampos`; its
    // socket's folder is in the tmpfiles the install writes.
    assert!(calls.contains("agentuser lampagent lamp-agents"), "{calls}");
    assert_eq!(calls.matches("agentuser").count(), 1, "{calls}");
    // Said when made, not only listed: a hand-over by `exec` drops the list.
    assert!(
        lamp.said
            .iter()
            .any(|line| line == "made the user lampagent in the group lamp-agents"),
        "{:?}",
        lamp.said
    );
    assert!(
        fs::read_to_string(lamp.on("/etc/tmpfiles.d/lampos.conf"))
            .unwrap()
            .contains("\nd /run/lampos-agent 0755 lampos lampos -\n")
    );
    // The apps' socket folder: made here, and named writable by lamp-control's
    // unit (it never makes the folder itself; Heron's P2 on #7793).
    assert!(
        fs::read_to_string(lamp.on("/etc/tmpfiles.d/lampos.conf"))
            .unwrap()
            .contains("\nd /run/lampos-apps 0755 lampos lampos -\n")
    );
    assert!(
        include_str!("../../../deploy/product/lamp-control.service")
            .contains("\nReadWritePaths=-/run/lampos-apps\n")
    );
    assert!(
        calls.contains("tmpfiles /etc/tmpfiles.d/lampos.conf"),
        "{calls}"
    );
    let enabled = lamp
        .host
        .calls
        .iter()
        .find(|call| call.starts_with("enable "))
        .unwrap();
    for name in [
        "lampos.target",
        "lamp-voice.service",
        "lamp-update.service",
        "lamp-records.timer",
    ] {
        assert!(
            enabled.split(' ').any(|word| word == name),
            "{name} in {enabled}"
        );
    }
    assert!(
        !enabled.contains("lamp-records.service"),
        "the timer starts records"
    );
    assert!(!lamp.on("/var/lib/lampos-setup/done").exists());
    // What is one lamp's own is not written, and the person is told.
    assert!(!lamp.on("/etc/lampOS/body/lamp.env").exists());
    assert!(
        lamp.said.iter().any(|line| line.contains("body/lamp.env")),
        "{:?}",
        lamp.said
    );
    assert!(
        lamp.said.iter().any(|line| line.contains("no group i2c")),
        "{:?}",
        lamp.said
    );

    // lamp-update knows which build the lamp runs.
    let state: serde_json::Value =
        serde_json::from_slice(&fs::read(lamp.on("/var/lib/lampos-update/state.json")).unwrap())
            .unwrap();
    assert_eq!(state["installed"]["sequence"], 188, "{state}");
}

/// The fast camera stream (#5894): the eyes serve their frames to lamp-control
/// only with `LAMP_EYES_FAST_STREAM=on`, so the product sets it in the eyes'
/// unit.
#[test]
fn the_product_serves_the_fast_camera_stream_from_the_eyes() {
    let unit = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-eyes.service")
        .unwrap()
        .1;
    assert!(
        section(unit, "Service").contains(&"Environment=LAMP_EYES_FAST_STREAM=on"),
        "lamp-eyes.service lacks LAMP_EYES_FAST_STREAM=on"
    );
}

/// The voice's memory kept from reclaim (#7383): `MemoryMin` on lamp-voice's
/// unit holds only with the same on every ancestor slice but the root, so
/// its cgroup `/lampos.slice/lampos-voice.slice/lamp-voice.service` has it
/// at each level, and install writes the top slice too.
#[test]
fn the_voice_and_its_slices_keep_its_memory_from_reclaim() {
    for (unit, kind) in [
        ("lamp-voice.service", "Service"),
        ("lampos-voice.slice", "Slice"),
        ("lampos.slice", "Slice"),
    ] {
        let text = install::PRODUCT
            .iter()
            .find(|(name, _)| *name == unit)
            .unwrap_or_else(|| panic!("{unit} is not installed"))
            .1;
        assert!(
            section(text, kind).contains(&"MemoryMin=256M"),
            "{unit} lacks MemoryMin=256M in [{kind}]"
        );
    }
    let voice = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-voice.service")
        .unwrap()
        .1;
    assert!(section(voice, "Service").contains(&"Slice=lampos-voice.slice"));
}

/// The lines install said about the lamp-update running it (#3733).
fn updater_said(lamp: &Lamp) -> Vec<&str> {
    lamp.said
        .iter()
        .map(String::as_str)
        .filter(|line| line.starts_with("this lamp-update"))
        .collect()
}

/// The hand-overs install asked of the host (#3733).
fn handed(lamp: &Lamp) -> Vec<&str> {
    lamp.host
        .calls
        .iter()
        .map(String::as_str)
        .filter(|call| call.starts_with("hand over "))
        .collect()
}

#[test]
fn another_lamp_update_hands_over_to_the_builds_own_before_any_unit() {
    let mut lamp = Lamp::new(188, &[]);
    let builds = lamp.host.running.clone().unwrap();
    lamp.host.running = Ok(sha256_hex(b"lamp-update of build 120\n"));
    lamp.install().unwrap();
    let own = format!("/opt/lampOS/update/{builds}/lamp-update");
    let placed = lamp.on(&own);
    assert_eq!(
        handed(&lamp),
        [format!("hand over {}", placed.display())],
        "{:?}",
        lamp.host.calls
    );
    // The file handed over to is the build's own, placed before the units.
    assert_eq!(sha256_hex(&fs::read(&placed).unwrap()), builds);
    let at = |prefix: &str| {
        lamp.host
            .calls
            .iter()
            .position(|call| call.starts_with(prefix))
    };
    assert!(at("hand over ") < at("enable "), "{:?}", lamp.host.calls);
    assert!(
        lamp.said.iter().any(|line| line
            == &format!("handing over to build 188's own lamp-update, {own}, to write its units")),
        "{:?}",
        lamp.said
    );
    // A hand-over that comes back is said, and install writes its own.
    assert!(
        lamp.said
            .iter()
            .any(|line| line == "could not hand over: faked"),
        "{:?}",
        lamp.said
    );
}

#[test]
fn a_run_handed_over_to_already_hands_over_no_further() {
    // Thirteen's P3 on #4162: the channel moved on between the two runs.
    let mut lamp = Lamp::new(188, &[]);
    lamp.host.running = Ok(sha256_hex(b"lamp-update of build 187\n"));
    lamp.host.handed_over = true;
    lamp.install().unwrap();
    assert_eq!(handed(&lamp), Vec::<&str>::new());
    assert!(
        lamp.said.iter().any(|line| line
            == "this lamp-update was handed this install already, so it writes its own \
                units over build 188's binaries"),
        "{:?}",
        lamp.said
    );
    assert!(
        !lamp.said.iter().any(|line| line.starts_with("handing over")
            || line.starts_with("could not hand over")),
        "{:?}",
        lamp.said
    );
    // Then #4085's warning, once.
    let warned = updater_said(&lamp)
        .into_iter()
        .filter(|line| line.starts_with("this lamp-update (sha256 "))
        .count();
    assert_eq!(warned, 1, "{:?}", lamp.said);
}

#[test]
fn a_lamp_update_not_the_builds_own_is_named_and_install_still_writes_the_units() {
    let mut lamp = Lamp::new(188, &[]);
    let builds = lamp.host.running.clone().unwrap();
    let older = sha256_hex(b"lamp-update of build 120\n");
    lamp.host.running = Ok(older.clone());
    let done = lamp.install().unwrap();
    assert_eq!(done.sequence, 188);
    assert_eq!(
        updater_said(&lamp),
        [format!(
            "this lamp-update (sha256 {}) is not build 188's ({}): the units written are \
                 this lamp-update's own, not build 188's; run build 188's own, \
                 /opt/lampOS/update/{builds}/lamp-update install, to write its units",
            &older[..12],
            &builds[..12]
        )],
        "{:?}",
        lamp.said
    );
    // Said, never refused: the units and the state are written as ever.
    for (name, text) in PRODUCT {
        let written = fs::read_to_string(lamp.on(&format!("/etc/systemd/system/{name}"))).unwrap();
        assert_eq!(&written, text, "{name}");
    }
    assert!(
        lamp.host
            .calls
            .iter()
            .any(|call| call.starts_with("enable "))
    );
}

#[test]
fn the_builds_own_lamp_update_says_nothing_of_itself() {
    let mut lamp = Lamp::new(188, &[]);
    // The same hash in capitals is the same file.
    lamp.host.running = Ok(lamp.host.running.clone().unwrap().to_uppercase());
    lamp.install().unwrap();
    assert_eq!(updater_said(&lamp), Vec::<&str>::new(), "{:?}", lamp.said);
    assert_eq!(handed(&lamp), Vec::<&str>::new());
}

#[test]
fn a_lamp_update_that_cannot_be_read_says_it_could_not_be_checked() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.host.running = Err("/proc/self/exe: Permission denied".into());
    lamp.install().unwrap();
    assert_eq!(
        updater_said(&lamp),
        [
            "this lamp-update could not be checked against build 188's: \
              /proc/self/exe: Permission denied"
        ],
        "{:?}",
        lamp.said
    );
    // Not known to be another: no hand-over.
    assert_eq!(handed(&lamp), Vec::<&str>::new());
}

#[test]
fn an_install_that_ends_before_its_units_says_nothing_of_the_lamp_update() {
    let mut lamp = Lamp::new(188, &["lamp-voice"]);
    lamp.host.running = Ok(sha256_hex(b"lamp-update of build 120\n"));
    let why = lamp.install().unwrap_err();
    assert!(why.starts_with(install::UNITS_NOT_WRITTEN), "{why}");
    assert_eq!(updater_said(&lamp), Vec::<&str>::new(), "{:?}", lamp.said);
    assert_eq!(handed(&lamp), Vec::<&str>::new());
}

#[test]
fn a_build_without_a_lamp_update_has_nothing_to_check_against() {
    // The Reviewer-lead's P3 on #4085: an unreadable running file says
    // nothing when the build carries no lamp-update to check it against.
    let manifest = Manifest {
        schema: 1,
        channel: "lamp-voice".into(),
        sequence: 188,
        commit: "a".repeat(40),
        files_url: CHANNEL.into(),
        files: Vec::new(),
        units: Vec::new(),
        min_updater: None,
        models: Vec::new(),
        settings: Vec::new(),
        image: Vec::new(),
        reset_plan: None,
    };
    let running = Err("/proc/self/exe: Permission denied".to_owned());
    assert_eq!(install::not_the_builds_updater(&manifest, running), None);
    let running = Ok(sha256_hex(b"lamp-update of build 120\n"));
    assert_eq!(install::not_the_builds_updater(&manifest, running), None);
}

#[test]
fn a_closed_etc_lampos_is_said_and_left_as_it_is() {
    use std::os::unix::fs::PermissionsExt;
    let mut lamp = Lamp::new(188, &[]);
    fs::create_dir_all(lamp.on("/etc/lampOS")).unwrap();
    fs::set_permissions(lamp.on("/etc/lampOS"), fs::Permissions::from_mode(0o700)).unwrap();
    lamp.install().unwrap();
    let mode = fs::metadata(lamp.on("/etc/lampOS"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700);
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("/etc/lampOS is closed")),
        "{:?}",
        lamp.said
    );
}

#[test]
fn run_twice_it_changes_nothing() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    let before = tree(&lamp.root);
    let calls = lamp.host.calls.len();
    let again = lamp.install().unwrap();
    assert_eq!(again.changed, Vec::<String>::new());
    assert_eq!(tree(&lamp.root), before);
    assert_eq!(lamp.host.calls.len(), calls, "nothing asked of the machine");
}

#[test]
fn the_exit_note_allowlist_is_exactly_clouds_product_services() {
    // Cloud already uses update in its tests; read its literal allowlist
    // without introducing the reverse crate dependency just for this check.
    let source = include_str!("../../cloud/src/reports.rs");
    let list = source
        .split_once("pub const UNITS: &[&str] = &[")
        .unwrap()
        .1
        .split_once("];")
        .unwrap()
        .0;
    let names: Vec<&str> = list
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| line.strip_prefix('"').unwrap().strip_suffix("\",").unwrap())
        .collect();
    assert_eq!(install::EXIT_NOTE_UNITS, names);
    let product = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/product");
    let mut services: Vec<_> = fs::read_dir(product)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("lamp-") && name.ends_with(".service"))
        // The Store apps' templates are a third party's program, never reported by Cloud (and no app's name is
        // sent): the same two names are left out in lamp-cloud's own check.
        .filter(|name| !["lamp-app@.service", "lamp-app-net@.service"].contains(&name.as_str()))
        .collect();
    services.sort();
    assert_eq!(services, names, "no duplicate, omitted or extra unit");
    assert_eq!(
        section(install::EXIT_NOTE, "Service"),
        ["ExecStopPost=-+/opt/lampOS/cloud/current/lamp-cloud exit-note %n"]
    );
}

#[test]
fn install_prepares_store_off_and_keeps_the_lamps_store_choice() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    let env = "/etc/lampOS/skills/store.env";
    let drop_in = "/etc/systemd/system/lamp-skills-manage@.service.d/store.conf";
    for (path, text) in install::STORE_SETTINGS {
        assert_eq!(fs::read_to_string(lamp.on(path)).unwrap(), *text);
        assert_eq!(mode_of(&lamp.on(path)), 0o644);
        assert_eq!(lamp.state().settings[*path], sha256_hex(text.as_bytes()));
    }
    assert!(
        fs::read_to_string(lamp.on(env))
            .unwrap()
            .lines()
            .any(|l| l == "LAMP_SKILLS_STORE=on")
    );
    assert!(!lamp.on(lamp_skills::package::STORE_KEY).exists());
    for unit in ["lamp-cloud.service", "lamp-skills-manage@.service"] {
        let text = fs::read_to_string(lamp.on(&format!("/etc/systemd/system/{unit}"))).unwrap();
        assert!(section(&text, "Service").contains(&"Environment=LAMP_SKILLS_STORE=on"));
    }
    let helper =
        fs::read_to_string(lamp.on("/etc/systemd/system/lamp-skills-manage@.service")).unwrap();
    assert!(helper.contains(&format!("--key-file {}", lamp_skills::package::STORE_KEY)));
    assert!(!helper.contains("/etc/lampOS/update/key.pub"));
    let cloud = fs::read_to_string(lamp.on("/etc/systemd/system/lamp-cloud.service")).unwrap();
    let helper_drop_in = fs::read_to_string(lamp.on(drop_in)).unwrap();
    for text in [&cloud, &helper_drop_in] {
        assert!(
            section(text, "Service").contains(&"EnvironmentFile=-/etc/lampOS/skills/store.env")
        );
    }
    assert!(section(&helper_drop_in, "Service").contains(&"PrivateNetwork=no"));
    // A round that writes the switch file restarts lamp-cloud, which reads it.
    assert!(lamp_update::models::reads(
        &cloud,
        lamp_update::manifest::STORE_ENV
    ));
    assert!(lamp.install().unwrap().changed.is_empty());
    // A deliberate switch or sandbox edit survives reinstall (a lamp that
    // turned the Store off keeps it off), and no key is ever invented.
    fs::write(lamp.on(env), "LAMP_SKILLS_STORE=off\n").unwrap();
    fs::write(lamp.on(drop_in), "[Service]\nPrivateNetwork=yes\n").unwrap();
    assert!(lamp.install().unwrap().changed.is_empty());
    assert_eq!(
        fs::read_to_string(lamp.on(env)).unwrap(),
        "LAMP_SKILLS_STORE=off\n"
    );
    assert_eq!(
        fs::read_to_string(lamp.on(drop_in)).unwrap(),
        "[Service]\nPrivateNetwork=yes\n"
    );
    assert!(!lamp.on(lamp_skills::package::STORE_KEY).exists());
    // A build carries the switch file (updater 10), never the drop-in, which
    // stays install's. The factory's key never enters a build manifest; a
    // build ships the Store's key only in the skills folder, where
    // lamp-skills reads it (#3692, `install::store_key_setting`).
    let carried = install::product_settings();
    assert!(carried.iter().any(|s| s.path == env));
    assert!(
        carried
            .iter()
            .all(|s| s.path != drop_in && s.path != lamp_skills::package::STORE_KEY)
    );
    assert_eq!(
        install::STORE_KEY_SETTING,
        format!(
            "{}/{}",
            lamp_update::product_skills::FOLDER,
            lamp_skills::package::BUILD_STORE_KEY
        )
    );
}

#[test]
fn a_missing_store_drop_in_is_repaired_and_failed_reload_is_retried() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    let drop_in = "/etc/systemd/system/lamp-skills-manage@.service.d/store.conf";
    fs::remove_file(lamp.on(drop_in)).unwrap();
    lamp.host.failing_enables = 1;
    assert!(lamp.install().is_err());
    assert!(lamp.state().systemd_owed);
    assert!(lamp.on(drop_in).exists());
    lamp.install().unwrap();
    assert!(!lamp.state().systemd_owed);
    assert!(lamp.install().unwrap().changed.is_empty());
}

#[test]
fn install_places_every_exit_note_hook_and_keeps_other_drop_ins() {
    let mut lamp = Lamp::new(188, &[]);
    let other = "/etc/systemd/system/lamp-voice.service.d/30-local.conf";
    let prefix = "/etc/systemd/system/lamp-.service.d/exit-note.conf";
    for path in [other, prefix] {
        fs::create_dir_all(lamp.on(path).parent().unwrap()).unwrap();
        fs::write(lamp.on(path), "# this lamp's existing drop-in\n").unwrap();
    }
    lamp.install().unwrap();
    for name in install::EXIT_NOTE_UNITS {
        let path = format!("/etc/systemd/system/{name}.d/exit-note.conf");
        assert_eq!(
            fs::read_to_string(lamp.on(&path)).unwrap(),
            install::EXIT_NOTE
        );
        assert_eq!(mode_of(&lamp.on(&path)), 0o644, "{name}");
    }
    for path in [other, prefix] {
        assert_eq!(
            fs::read_to_string(lamp.on(path)).unwrap(),
            "# this lamp's existing drop-in\n"
        );
    }
    assert!(
        !lamp
            .on("/etc/systemd/system/ssh.service.d/exit-note.conf")
            .exists()
    );
    assert!(
        !lamp
            .on("/etc/systemd/system/lamp-records.timer.d/exit-note.conf")
            .exists()
    );
    // Installing the hooks neither runs them nor enables reporting consent.
    for path in [
        "/run/lampos-exits",
        "/etc/lampOS/setup/reports.json",
        "/var/lib/lampos-cloud/reports.json",
    ] {
        assert!(!lamp.on(path).exists(), "{path}");
    }
    let before = tree(&lamp.root);
    let calls = lamp.host.calls.len();
    assert!(lamp.install().unwrap().changed.is_empty());
    assert_eq!(tree(&lamp.root), before);
    assert_eq!(lamp.host.calls.len(), calls);

    // A missing reserved hook is repaired and reload debt is paid, with
    // every other drop-in kept. No service is restarted by installation.
    let missing = "/etc/systemd/system/lamp-skills.service.d/exit-note.conf";
    fs::remove_file(lamp.on(missing)).unwrap();
    let done = lamp.install().unwrap();
    assert_eq!(done.changed.len(), 2, "{:?}", done.changed);
    assert_eq!(done.changed[0], format!("wrote {missing}"));
    assert!(done.changed[1].starts_with("enabled "));
    assert_eq!(tree(&lamp.root), before);
    assert_eq!(
        lamp.host.calls[calls..]
            .iter()
            .map(|call| call.split(' ').next().unwrap())
            .collect::<Vec<_>>(),
        ["tmpfiles", "enable"]
    );
}

/// Every line install said that names a file turning a switch off.
fn switches_said(lamp: &Lamp) -> Vec<&str> {
    lamp.said
        .iter()
        .map(String::as_str)
        .filter(|line| line.ends_with("; the product sets it on"))
        .collect()
}

/// A lamp from its builder days with an old `LAMP_CLOUD=off` drop-in: the
/// install to stable keeps it, as it keeps every drop-in but its own, and
/// names it, at every run. A drop-in that sets other variables is not
/// named (one that sets the switch back on: the test after this one).
#[test]
fn a_kept_drop_in_that_turns_lamp_cloud_off_is_named_and_kept() {
    let mut lamp = Lamp::new(188, &[]);
    let old = "/etc/systemd/system/lamp-cloud.service.d/old.conf";
    let kept = [
        (
            old,
            "[Service]\nEnvironment=LAMP_CLOUD_OFFLINE_WILL=on \"LAMP_CLOUD=off\"\n",
        ),
        (
            "/etc/systemd/system/lamp-cloud.service.d/on.conf",
            "[Service]\nEnvironment=LAMP_CLOUD_OFFLINE_WILL=on LAMP_OFFICE=off\n",
        ),
        (
            "/etc/systemd/system/lamp-voice.service.d/30-local.conf",
            "[Service]\nEnvironment=LAMP_OFFICE=on\n",
        ),
    ];
    for (path, text) in kept {
        fs::create_dir_all(lamp.on(path).parent().unwrap()).unwrap();
        fs::write(lamp.on(path), text).unwrap();
    }
    lamp.install().unwrap();
    let line = format!("kept drop-in {old} turns LAMP_CLOUD off (\"off\"); the product sets it on");
    assert_eq!(switches_said(&lamp), [line.as_str()], "{:?}", lamp.said);
    for (path, text) in kept {
        assert_eq!(fs::read_to_string(lamp.on(path)).unwrap(), text, "{path}");
    }
    lamp.said.clear();
    assert!(lamp.install().unwrap().changed.is_empty());
    assert_eq!(switches_said(&lamp), [line.as_str()], "said again");
    // Taken back on, it is said no more.
    fs::write(lamp.on(old), "[Service]\nEnvironment=LAMP_CLOUD=on\n").unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert!(switches_said(&lamp).is_empty(), "{:?}", lamp.said);
}

/// Read as systemd merges them (the Reviewer-lead's P3s on #3728): an old
/// drop-in's `off` that a later drop-in, or an environment file, sets back
/// `on` leaves the switch on, and nothing is said. An environment file named
/// twice, with another between, is said once.
#[test]
fn a_switch_set_back_on_later_is_not_named_and_a_file_named_twice_is_said_once() {
    let mut lamp = Lamp::new(188, &[]);
    let folder = "/etc/systemd/system/lamp-cloud.service.d";
    fs::create_dir_all(lamp.on(folder)).unwrap();
    fs::write(
        lamp.on(&format!("{folder}/10-old.conf")),
        "[Service]\nEnvironment=LAMP_CLOUD=off\n",
    )
    .unwrap();
    fs::write(
        lamp.on(&format!("{folder}/20-fix.conf")),
        "[Service]\nEnvironment=LAMP_CLOUD=on\n",
    )
    .unwrap();
    lamp.install().unwrap();
    assert!(switches_said(&lamp).is_empty(), "{:?}", lamp.said);

    // Off in every drop-in, on in store.env, which wins over Environment=.
    fs::write(
        lamp.on(&format!("{folder}/20-fix.conf")),
        "[Service]\nEnvironment=LAMP_CLOUD=off\n",
    )
    .unwrap();
    let env = "/etc/lampOS/skills/store.env";
    fs::write(lamp.on(env), "LAMP_CLOUD=on\n").unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert!(switches_said(&lamp).is_empty(), "{:?}", lamp.said);

    // store.env named again by a drop-in after another file: read last, said once.
    fs::write(lamp.on(env), "LAMP_CLOUD=off\n").unwrap();
    let other = "/etc/lampOS/cloud/other.env";
    fs::create_dir_all(lamp.on(other).parent().unwrap()).unwrap();
    fs::write(lamp.on(other), "LAMP_OFFICE=on\n").unwrap();
    fs::write(
        lamp.on(&format!("{folder}/30-files.conf")),
        format!("[Service]\nEnvironmentFile=-{other}\nEnvironmentFile=-{env}\n"),
    )
    .unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert_eq!(
        switches_said(&lamp),
        [format!(
            "edited setting {env}, read by lamp-cloud.service, turns LAMP_CLOUD off (\"off\"); the product sets it on"
        )],
        "{:?}",
        lamp.said
    );
}

/// A clean install, and the next, name nothing: no product setting or
/// unit of the product's own turns a switch of it off.
#[test]
fn a_clean_install_names_no_switch_off() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    assert!(switches_said(&lamp).is_empty(), "{:?}", lamp.said);
    lamp.install().unwrap();
    assert!(switches_said(&lamp).is_empty(), "{:?}", lamp.said);
    let mut setup = Lamp::new(188, &[]);
    setup.config.setup = true;
    setup.install().unwrap();
    assert!(switches_said(&setup).is_empty(), "{:?}", setup.said);
}

/// An edited setting that turns a switch off: `store.env`, kept as the
/// lamp's own Store choice, is lamp-cloud's `EnvironmentFile=`, which
/// systemd reads over the unit's `Environment=`. An environment file a kept
/// drop-in names is read too. The Store's own switch is on in the product
/// since 2 Nov, so a lamp's store.env that turns it off is named too.
#[test]
fn an_edited_setting_or_environment_file_that_turns_a_switch_off_is_named() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    let env = "/etc/lampOS/skills/store.env";
    fs::write(lamp.on(env), "LAMP_SKILLS_STORE=on\n").unwrap();
    lamp.install().unwrap();
    assert!(switches_said(&lamp).is_empty(), "{:?}", lamp.said);
    fs::write(lamp.on(env), "LAMP_SKILLS_STORE=off\nLAMP_CLOUD=off\n").unwrap();
    let drop_in = "/etc/systemd/system/lamp-cloud.service.d/old.conf";
    let file = "/etc/lampOS/cloud/old.env";
    fs::create_dir_all(lamp.on(drop_in).parent().unwrap()).unwrap();
    fs::create_dir_all(lamp.on(file).parent().unwrap()).unwrap();
    fs::write(
        lamp.on(drop_in),
        format!(
            "[Service]\nEnvironmentFile=-{file}\nEnvironmentFile=-/etc/lampOS/cloud/none.env\n"
        ),
    )
    .unwrap();
    fs::write(lamp.on(file), "LAMP_SKILLS_PAGE=\"\"\nLAMP_OFFICE=off\n").unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert_eq!(
        switches_said(&lamp),
        [
            format!(
                "edited setting {env}, read by lamp-cloud.service, turns LAMP_CLOUD off (\"off\"); the product sets it on"
            ),
            format!(
                "environment file {file}, read by lamp-cloud.service, turns LAMP_SKILLS_PAGE off (\"\"); the product sets it on"
            ),
            format!(
                "edited setting {env}, read by lamp-cloud.service, turns LAMP_SKILLS_STORE off (\"off\"); the product sets it on"
            ),
            format!(
                "edited setting {env}, read by lamp-skills-manage@.service, turns LAMP_SKILLS_STORE off (\"off\"); the product sets it on"
            ),
        ],
        "{:?}",
        lamp.said
    );
    assert_eq!(
        fs::read_to_string(lamp.on(env)).unwrap(),
        "LAMP_SKILLS_STORE=off\nLAMP_CLOUD=off\n"
    );
}

#[test]
fn a_failed_exit_note_write_keeps_reload_debt_for_the_next_install() {
    let mut lamp = Lamp::new(188, &[]);
    let blocked = "/etc/systemd/system/lamp-addons.service.d/exit-note.conf";
    fs::create_dir_all(lamp.on(blocked)).unwrap();
    let why = lamp.install().unwrap_err();
    assert!(why.contains(blocked), "{why}");
    assert!(why.starts_with("units not all written: "), "{why}");
    assert!(lamp.state().systemd_owed);
    assert!(
        lamp.on("/etc/systemd/system/lamp-actions.service.d/exit-note.conf")
            .is_file()
    );
    assert!(
        !lamp
            .host
            .calls
            .iter()
            .any(|call| call.starts_with("enable "))
    );
    fs::remove_dir(lamp.on(blocked)).unwrap();
    lamp.install().unwrap();
    assert!(!lamp.state().systemd_owed);
    for name in install::EXIT_NOTE_UNITS {
        assert_eq!(
            fs::read_to_string(lamp.on(&format!("/etc/systemd/system/{name}.d/exit-note.conf")))
                .unwrap(),
            install::EXIT_NOTE
        );
    }
    let calls = lamp.host.calls.len();
    assert!(lamp.install().unwrap().changed.is_empty());
    assert_eq!(lamp.host.calls.len(), calls);
}

#[test]
fn a_file_that_does_not_match_installs_nothing_of_it() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.channel.files.insert(
        format!("{CHANNEL}lamp-body"),
        b"not what was signed\n".to_vec(),
    );
    let why = lamp.install().unwrap_err();
    assert!(
        why.contains("lamp-body does not match its SHA-256"),
        "{why}"
    );
    let body = lamp.on("/opt/lampOS/body");
    let left: Vec<_> = fs::read_dir(&body).unwrap().collect();
    assert!(left.is_empty(), "nothing of the body is left: {left:?}");
    assert!(!lamp.on("/etc/systemd/system/lamp-body.service").exists());
    // No part is linked to a build of a run that failed.
    assert!(fs::symlink_metadata(lamp.on("/opt/lampOS/voice/current")).is_err());
}

#[test]
fn a_build_without_a_part_is_refused_before_anything_is_written() {
    let mut lamp = Lamp::new(188, &["lamp-eyes"]);
    let why = lamp.install().unwrap_err();
    assert!(why.contains("build 188 carries no lamp-eyes"), "{why}");
    assert!(!lamp.on("/opt/lampOS").exists());
    assert!(!lamp.on("/etc/systemd").exists());
}

/// #2249 (the reviewer's P2): a build from before the body's factory tools
/// (19 Oct) still installs every part; the tools are said missing, once
/// each, and not put beside the body.
#[test]
fn a_build_without_the_bodys_factory_tools_still_installs() {
    let mut lamp = Lamp::new(188, &["lamp-body-measure", "lamp-body-mood"]);
    lamp.install().unwrap();
    assert!(lamp.on("/opt/lampOS/body/current/lamp-body").is_file());
    assert!(lamp.on("/opt/lampOS/voice/current/lamp-turn-end").is_file());
    for tool in ["lamp-body-measure", "lamp-body-mood"] {
        assert!(
            !lamp
                .on(&format!("/opt/lampOS/body/current/{tool}"))
                .exists()
        );
        let said: Vec<&String> = lamp
            .said
            .iter()
            .filter(|line| line.contains(tool))
            .collect();
        assert_eq!(said.len(), 1, "{tool}: {:?}", lamp.said);
        assert!(said[0].contains("build 188 carries no"), "{said:?}");
    }
}

#[test]
fn a_newer_build_moves_each_link_and_keeps_the_old_folders() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    let old = fs::read_link(lamp.on("/opt/lampOS/voice/current")).unwrap();
    let mut newer = Lamp::new(189, &[]);
    newer.root = lamp.root.clone();
    newer.config.root = lamp.root.clone();
    newer.host.root = lamp.root.clone();
    // The image's key is the newer channel's: the lamp is given it again.
    newer.install().unwrap();
    let new = fs::read_link(newer.on("/opt/lampOS/voice/current")).unwrap();
    assert_ne!(old, new);
    assert!(
        lamp.on("/opt/lampOS/voice").join(&old).is_dir(),
        "the old build stays"
    );
}

/// The same lamp, given build `sequence` of the channel.
fn newer(lamp: &Lamp, sequence: u64) -> Lamp {
    let mut newer = Lamp::new(sequence, &[]);
    newer.root = lamp.root.clone();
    newer.config.root = lamp.root.clone();
    newer.host.root = lamp.root.clone();
    newer
}

/// What build `sequence`'s lamp-update holds (Lamp::new).
fn writer_of(sequence: u64) -> Vec<u8> {
    format!("lamp-update of build {sequence}\n").into_bytes()
}

fn records_of(lamp: &Lamp) -> PathBuf {
    lamp.on("/var/lib/lampos-update")
}

/// A round's refresh of the settings writer to `build`, not proved yet: the
/// copy before kept at PREV, a request still standing, and the record.
fn refreshed(lamp: &Lamp, build: &str) {
    use lamp_update::writer_swap::{DONE, Done, PREV, REQUEST};
    fs::write(lamp.on(PREV), b"the copy before\n").unwrap();
    let records = records_of(lamp);
    fs::write(
        records.join(REQUEST),
        serde_json::json!({"build": build, "at_unix_ms": 1, "op": "proven"}).to_string(),
    )
    .unwrap();
    let done = Done {
        build: build.to_owned(),
        before: Some(sha256_hex(b"the copy before\n")),
        synced: true,
        at_unix_ms: 1,
        proven: false,
        put_back: None,
        for_good: false,
    };
    fs::write(records.join(DONE), serde_json::to_vec(&done).unwrap()).unwrap();
}

/// Whether PREV, the request and the record are there, in that order.
fn writer_records(lamp: &Lamp) -> [bool; 3] {
    use lamp_update::writer_swap::{DONE, PREV, REQUEST};
    let records = records_of(lamp);
    [
        fs::symlink_metadata(lamp.on(PREV)).is_ok(),
        records.join(REQUEST).exists(),
        records.join(DONE).exists(),
    ]
}

#[test]
fn an_install_that_changes_the_writer_clears_its_prev_and_refresh_record() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    refreshed(&lamp, &sha256_hex(&writer_of(188)));
    let mut newer = newer(&lamp, 189);
    newer.install().unwrap();
    assert_eq!(
        fs::read(newer.on(lamp_update::own::BACK)).unwrap(),
        writer_of(189)
    );
    assert_eq!(writer_records(&newer), [false, false, false]);
    assert!(!lamp_update::writer_swap::unproven(
        &newer.root,
        &records_of(&newer)
    ));
}

#[test]
fn an_install_that_leaves_the_writer_as_it_is_keeps_its_prev_and_refresh_record() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    refreshed(&lamp, &sha256_hex(&writer_of(188)));
    lamp.install().unwrap();
    assert_eq!(writer_records(&lamp), [true, true, true]);
    assert!(lamp_update::writer_swap::unproven(
        &lamp.root,
        &records_of(&lamp)
    ));
}

#[test]
fn an_install_cut_before_the_record_went_clears_it_on_the_next_run() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    refreshed(&lamp, &sha256_hex(&writer_of(188)));
    // The run of build 189 that wrote the writer was cut before it cleared.
    fs::write(lamp.on(lamp_update::own::BACK), writer_of(189)).unwrap();
    let mut newer = newer(&lamp, 189);
    newer.install().unwrap();
    assert_eq!(writer_records(&newer), [false, false, false]);
}

#[test]
fn an_install_that_cannot_remove_the_prev_says_so_and_keeps_the_record() {
    use lamp_update::writer_swap::PREV;
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    refreshed(&lamp, &sha256_hex(&writer_of(188)));
    fs::remove_file(lamp.on(PREV)).unwrap();
    fs::create_dir_all(lamp.on(PREV).join("inside")).unwrap();
    let mut newer = newer(&lamp, 189);
    let why = newer.install().unwrap_err();
    assert!(why.contains("lamp-update-back.prev"), "{why}");
    assert_eq!(writer_records(&newer), [true, true, true]);
}

#[test]
fn an_install_over_a_record_with_a_build_put_back_keeps_it_and_that_build_is_still_not_asked() {
    use lamp_update::writer_swap::{self, DONE, Done};
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    let failed = b"a lamp-update whose back failed\n";
    let record = Done {
        build: sha256_hex(&writer_of(188)),
        before: Some(sha256_hex(failed)),
        synced: true,
        at_unix_ms: 1,
        proven: true,
        put_back: Some(sha256_hex(failed)),
        for_good: true,
    };
    let records = records_of(&lamp);
    fs::write(records.join(DONE), serde_json::to_vec(&record).unwrap()).unwrap();
    let mut newer = newer(&lamp, 189);
    newer.install().unwrap();
    let done = writer_swap::done(&records).expect("the record is kept");
    assert_eq!(
        done,
        Done {
            build: sha256_hex(&writer_of(189)),
            before: None,
            synced: true,
            at_unix_ms: done.at_unix_ms,
            proven: true,
            put_back: Some(sha256_hex(failed)),
            for_good: true,
        }
    );
    assert!(!writer_swap::unproven(&newer.root, &records));
    let held = Records::new(records.clone()).lock().unwrap();
    assert!(!writer_swap::ask(&newer.root, &held, failed, 1).unwrap());
    assert!(!records.join(writer_swap::REQUEST).exists());
}

/// Every component of the brain with a process of its own has a product
/// unit (docs/brain-build.md, "Components, processes and owners").
#[test]
fn every_part_of_the_brain_has_a_product_unit() {
    let page = include_str!("../../../docs/brain-build.md");
    let table = page
        .split("## Components, processes and owners")
        .nth(1)
        .unwrap()
        .split("\n\n")
        .find(|block| block.starts_with("| Component"))
        .unwrap();
    let mut named = Vec::new();
    for row in table.lines().skip(2) {
        let process = row.split('|').nth(2).unwrap_or_default();
        // The first `lamp-<name>` in the process column; the bus is a
        // library, not a process.
        let Some(start) = process.find("`lamp-") else {
            continue;
        };
        let name: String = process[start + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        if name != "lamp-bus" {
            named.push(name);
        }
    }
    assert!(named.len() >= 12, "the table names {named:?}");
    let units: Vec<&str> = PRODUCT.iter().map(|(name, _)| *name).collect();
    for name in &named {
        let unit = format!("{name}.service");
        assert!(units.contains(&unit.as_str()), "{name} has no product unit");
    }
}

/// Setup's marker (agreed with the third on #811, 2026-10-15 17:07; the
/// `marker` of setup's plan).
const SETUP_DONE: &str = "/var/lib/lampos-setup/done";

/// The lines of one section of a unit, without comments.
fn section<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("[{name}]");
    let mut inside = false;
    let mut lines = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == header;
        } else if inside && !line.is_empty() && !line.starts_with('#') {
            lines.push(line);
        }
    }
    lines
}

/// Nothing of the lamp starts before setup has finished, on any boot
/// (#806). systemd checks a unit's condition only when its own job runs,
/// after the jobs it pulls in are queued, so the target's condition holds
/// back none of its parts (the reviewer on #815): each part in the target
/// carries the condition itself, in `[Unit]` where systemd reads it. The
/// units outside the target listen to nothing and run before setup, but
/// setup itself, which runs only while the marker is missing, and the path
/// unit that starts the lamp once it is there (#811).
#[test]
fn every_part_of_the_lamp_waits_for_setups_marker_itself() {
    let condition = format!("ConditionPathExists={SETUP_DONE}");
    let mut gated = Vec::new();
    for (name, text) in PRODUCT {
        let unit = section(text, "Unit");
        let part_of = unit.contains(&"PartOf=lampos.target");
        let wanted = section(text, "Install").contains(&"WantedBy=lampos.target");
        assert_eq!(part_of, wanted, "{name}: in the target one way only");
        if part_of || *name == "lampos.target" {
            assert!(
                unit.contains(&condition.as_str()),
                "{name} starts before setup"
            );
            gated.push(*name);
        } else if *name == "lamp-setup.service" {
            // Setup is the one that runs while the marker is missing.
            assert!(unit.contains(&format!("ConditionPathExists=!{SETUP_DONE}").as_str()));
        } else if *name == "lamp-waking.service" {
            // The waking face is before the lamp, on a set-up lamp only:
            // before the marker the ring is the setup light's (#1681).
            assert!(unit.contains(&condition.as_str()), "{name}");
            assert!(section(text, "Install").contains(&"WantedBy=sysinit.target"));
        } else if *name == "lamp-setup-recover.service" {
            // Recovery is for a set-up lamp only (#3020): before the
            // marker, setup itself serves.
            assert!(unit.contains(&condition.as_str()), "{name}");
            assert!(section(text, "Install").contains(&"WantedBy=multi-user.target"));
        } else if *name == "lamp-peek.service" {
            // The owner's dev monitor (#5883): a set-up lamp only, since
            // setup's page has port 80 before the marker; outside the target
            // so a reset in place never starts it again.
            assert!(unit.contains(&condition.as_str()), "{name}");
            assert!(section(text, "Install").contains(&"WantedBy=multi-user.target"));
        } else if *name == "lamp-body-port.service" {
            // The body's port one-shot (#8594): it starts lamp-body again,
            // so a set-up lamp only, as the body itself; outside the target,
            // wanted by the servo port's device.
            assert!(unit.contains(&condition.as_str()), "{name}");
            assert!(section(text, "Install").contains(&"WantedBy=dev-ttyACM0.device"));
        } else if *name == "lampos-setup-done.path" {
            // And this starts the lamp once it is there.
            let path = section(text, "Path");
            assert!(path.contains(&format!("PathExists={SETUP_DONE}").as_str()));
            assert!(path.contains(&"Unit=lampos.target"));
        } else {
            // Neither setup's marker and the folder it is in, nor the path
            // unit that waits for it. A helper's own run folder
            // (`/run/lampos-setup-keys`, where the keys helper keeps the
            // restarts a change still owes) is not setup's state.
            for setups in ["/var/lib/lampos-setup", "lampos-setup-done"] {
                assert!(
                    !text.contains(setups),
                    "{name} is outside the target and names setup ({setups})"
                );
            }
        }
    }
    assert_eq!(gated.len(), 34, "{gated:?}");
    for outside in ["lamp-update.service", "lamp-records.timer"] {
        assert!(!gated.contains(&outside), "{outside}");
    }
    let page = include_str!("../../../docs/install.md");
    assert!(page.contains(&format!("`{condition}`")));
}

/// #5758: recovery is on in the product (the first builder's yes, 11 Nov),
/// so a lamp whose saved network is gone opens setup's hotspot instead of
/// needing a reset.
#[test]
fn the_product_turns_wifi_recovery_on() {
    let (_, unit) = PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-setup-recover.service")
        .unwrap();
    assert!(section(unit, "Service").contains(&"Environment=LAMP_WIFI_RECOVERY=on"));
}

/// #2848: every start of the voice starts the waking face again, so a
/// restart from the app, an update round or a crash opens the ring like an
/// eye before the voice takes it, as power-on does. The face is wanted and
/// ordered before the voice, and stays outside the target and unrestarted,
/// so a stop of the voice or a restart of the target leaves it alone.
#[test]
fn every_start_of_the_voice_starts_the_waking_face() {
    let unit = |wanted: &str| {
        PRODUCT
            .iter()
            .find(|(name, _)| *name == wanted)
            .map(|(_, text)| *text)
            .unwrap()
    };
    let voice = section(unit("lamp-voice.service"), "Unit");
    assert!(voice.contains(&"Wants=lamp-waking.service"), "{voice:?}");
    assert!(voice.contains(&"After=lamp-waking.service"), "{voice:?}");
    let waking = unit("lamp-waking.service");
    assert!(
        !section(waking, "Unit")
            .iter()
            .any(|line| line.starts_with("PartOf="))
    );
    assert!(section(waking, "Service").contains(&"Restart=no"));
    assert!(section(waking, "Service").contains(&"Environment=LAMP_WAKING_FACE=on"));
}

/// #3710: each product unit that runs as root has the sandbox its work
/// needs: a read-only system but for the exact paths it writes, no home,
/// its own /tmp and no privileges gained. One row a unit, each line once.
#[test]
fn root_units_write_only_what_their_work_needs() {
    // (unit, what it writes, its own /tmp)
    let rows: [(&str, &[&str], bool); 2] = [
        // The release socket, in its runtime directory, and the ring's
        // device: nothing else (crates/setup/src/wake.rs). No PrivateTmp:
        // it would order this early unit after the /tmp mounts and
        // systemd-tmpfiles-setup, delaying first light (Reviewer-lead's P3
        // on #4036), and it uses no /tmp.
        ("lamp-waking.service", &[], false),
        // Its subscriber's socket under the bus; the reset is detached
        // (below), so the wipe is not this unit's to write.
        ("lamp-setup-reset.service", &["/run/lampos-bus"], true),
    ];
    // The reset's wipe, stop and reboot run in a unit of their own
    // (`start_reset`), so watch-reset's sandbox never has to hold them.
    let plan: serde_json::Value = serde_json::from_str(install::RESET_PLAN).unwrap();
    assert_eq!(plan["detach"][0], "/usr/bin/systemd-run");
    for (unit, writes, private_tmp) in rows {
        let text = PRODUCT
            .iter()
            .find_map(|(name, text)| (*name == unit).then_some(*text))
            .unwrap();
        let service = section(text, "Service");
        assert!(service.contains(&"User=root"), "{unit}");
        for line in [
            "ProtectSystem=strict",
            "ProtectHome=yes",
            "NoNewPrivileges=yes",
        ] {
            assert_eq!(
                service.iter().filter(|each| **each == line).count(),
                1,
                "{unit}: {line}"
            );
        }
        let tmp: Vec<&&str> = service
            .iter()
            .filter(|line| line.starts_with("PrivateTmp="))
            .collect();
        assert_eq!(
            tmp,
            if private_tmp {
                vec![&"PrivateTmp=yes"]
            } else {
                vec![]
            },
            "{unit}"
        );
        let written: Vec<&str> = service
            .iter()
            .filter_map(|line| line.strip_prefix("ReadWritePaths="))
            .flat_map(str::split_whitespace)
            .collect();
        assert_eq!(written, writes, "{unit}");
    }
}

/// #811: no battery clock. Every product part that acts on the time of day
/// trusts the wall clock only once the kernel says a time client set it:
/// the schedule, Expression's night and the voice's telling of the time.
#[test]
fn time_of_day_parts_wait_for_the_kernel_to_say_the_clock_is_set() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1
    };
    let exec = |name: &str| {
        section(unit(name), "Service")
            .into_iter()
            .find(|line| line.starts_with("ExecStart="))
            .unwrap()
            .to_owned()
    };
    let schedule = exec("lamp-schedule.service");
    assert!(schedule.contains(" --kernel-clock") && !schedule.contains("--trust-clock"));
    assert!(exec("lamp-expression.service").contains(" --kernel-clock"));
    let voice = section(unit("lamp-voice.service"), "Service");
    assert!(voice.contains(&"Environment=LAMP_KERNEL_CLOCK=on"));
}

/// The lead's decision 1 (23 Oct): a product lamp keeps nothing about a
/// person while nobody is known, so an unknown speaker's "my favourite
/// colour is blue" is not kept to the room. The switch acts on the
/// `remember` the memory socket gives the voice. And what the room did keep
/// is never told as the asker's (`LAMP_MEMORY_ROOM_NOT_ASKER`, #3593: on
/// lamp-4ace on 26 Oct, "Black, no sugar, that's how you've had it" from
/// the room's talk, in 3 of 3 rounds without it).
#[test]
fn the_product_keeps_nothing_personal_while_nobody_is_known() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_MEMORY_SOCKET=/run/lampos-memory/memory.sock",
        "Environment=LAMP_MEMORY_PERSONAL_NEEDS_FACE=on",
        "Environment=LAMP_MEMORY_ROOM_NOT_ASKER=on",
        "Environment=LAMP_MEMORY_FORGET_ASKS=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// #7224, fault 4 (the first builder, 23:14): a capture reopen racing the
/// speaker's re-prime mid-run is dropped as a gap, never the voice's exit,
/// in the product from landing.
#[test]
fn the_product_voice_drops_frames_before_a_restarted_clock() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_VOICE_UNSTARTED_FRAME_DROP=on"),
        "the voice lacks LAMP_VOICE_UNSTARTED_FRAME_DROP=on"
    );
}

/// The tiered store beside Days is on in the product as `shadow`
/// (`LAMP_MEMORY_TIERS`, #4746; the owner's call of 27 Nov, C143 and C144):
/// set once in lamp-memory's unit, which mirrors and forgets, and once in
/// lamp-voice's, which asks the night's model, and in no other unit.
/// lamp-memory reads it only with `--memory-days`, and the voice's night needs
/// the memory's socket and the second route's relay. `on` (the tiers' recall
/// waited beside Days') stays unset until its wait is measured on a lamp.
#[test]
fn the_product_mirrors_memory_into_the_tiers_as_shadow() {
    const LINE: &str = "Environment=LAMP_MEMORY_TIERS=shadow";
    let mut seen = Vec::new();
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let named: Vec<&&str> = service
            .iter()
            .filter(|line| line.contains("LAMP_MEMORY_TIERS"))
            .collect();
        if !matches!(*unit, "lamp-memory.service" | "lamp-voice.service") {
            assert!(named.is_empty(), "{unit} sets the tiered memory");
            assert!(
                !text.contains("LAMP_MEMORY_TIERS="),
                "{unit} names a tiered memory value"
            );
            continue;
        }
        assert_eq!(named, [&LINE], "{unit} sets {LINE} once, and only it");
        seen.push(*unit);
    }
    seen.sort();
    assert_eq!(seen, ["lamp-memory.service", "lamp-voice.service"]);
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1
    };
    let memory = section(unit("lamp-memory.service"), "Service");
    assert!(
        memory
            .iter()
            .any(|line| line.starts_with("ExecStart=") && line.contains(" --memory-days")),
        "the memory's tiers need --memory-days"
    );
    let voice = section(unit("lamp-voice.service"), "Service");
    for line in [
        "Environment=LAMP_MEMORY_SOCKET=/run/lampos-memory/memory.sock",
        "Environment=LAMP_VOICE_ROUTE=second",
        "Environment=LAMP_VOICE_SECOND_CONFIG=/etc/lampOS/voice/second.json",
    ] {
        assert!(
            voice.contains(&line),
            "the voice's tiers night lacks {line}"
        );
    }
}

/// Meaning search is on in the product (#9388): `LAMP_MEMORY_SEMANTIC=on` set
/// once in lamp-memory's unit, which embeds and finds, and once in
/// lamp-voice's, whose recall asks it; `LAMP_MEMORY_SEMANTIC_EXCHANGES=on` and
/// `LAMP_MEMORY_FUSED_INTERLEAVE=on` once in lamp-memory's only. No other unit
/// sets any of them, and lamp-memory reads them only with `--memory-days`.
#[test]
fn the_product_finds_memory_by_meaning() {
    let both = ["lamp-memory.service", "lamp-voice.service"];
    for (switch, units) in [
        ("LAMP_MEMORY_SEMANTIC", both.as_slice()),
        ("LAMP_MEMORY_SEMANTIC_EXCHANGES", &both[..1]),
        ("LAMP_MEMORY_FUSED_INTERLEAVE", &both[..1]),
    ] {
        let line = format!("Environment={switch}=on");
        let key = format!("Environment={switch}=");
        for (unit, text) in install::PRODUCT {
            let set: Vec<&str> = section(text, "Service")
                .into_iter()
                .filter(|set| set.starts_with(&key))
                .collect();
            let want = if units.contains(unit) {
                vec![line.as_str()]
            } else {
                vec![]
            };
            assert_eq!(set, want, "{unit}: {switch}");
        }
    }
    let memory = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-memory.service")
        .unwrap()
        .1;
    assert!(
        section(memory, "Service")
            .iter()
            .any(|line| line.starts_with("ExecStart=") && line.contains(" --memory-days")),
        "meaning search needs --memory-days"
    );
}

/// The nightly pass is on in the product, with patterns and feelings (the
/// memory owner's call on 5 Nov): it needs the memory's socket, Days and
/// the second route's relay, which the unit sets too, and lamp-memory's
/// nightly ops, which `--memory-days` brings.
#[test]
fn the_product_sorts_a_day_into_memory_overnight() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1
    };
    let service = section(unit("lamp-voice.service"), "Service");
    for line in [
        "Environment=LAMP_MEMORY_NIGHTLY=on",
        "Environment=LAMP_MEMORY_NIGHTLY_PATTERNS=on",
        "Environment=LAMP_MEMORY_NIGHTLY_FEELINGS=on",
        "Environment=LAMP_MEMORY_DAYS=on",
        "Environment=LAMP_VOICE_ROUTE=second",
        "Environment=LAMP_MEMORY_SOCKET=/run/lampos-memory/memory.sock",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
    let memory = section(unit("lamp-memory.service"), "Service");
    assert!(
        memory
            .iter()
            .any(|line| line.starts_with("ExecStart=") && line.contains(" --memory-days")),
        "the memory runs without --memory-days"
    );
}

/// The told lines' two switches are on in the product: each set `=on`
/// exactly once in the voice's unit and named by no other product unit.
/// Each acts only beside `LAMP_MEMORY_HITS_TOLD`.
#[test]
fn the_product_voice_unit_turns_the_told_switches_on() {
    for switch in ["LAMP_MEMORY_TOLD_RANKED", "LAMP_MEMORY_TOLD_OWN_PRIVATE"] {
        let line = format!("Environment={switch}=on");
        for (unit, text) in install::PRODUCT {
            let on = section(text, "Service")
                .iter()
                .filter(|set| **set == line)
                .count();
            let mentioned = text
                .lines()
                .filter(|set| !set.starts_with('#') && set.contains(switch))
                .count();
            let want = usize::from(*unit == "lamp-voice.service");
            assert_eq!(on, want, "{unit}: {line}");
            assert_eq!(mentioned, want, "{unit}: {switch}");
        }
    }
}

/// Nightly keep details is on in the product (#9814): set `=on` exactly once
/// in the voice's unit, beside the nightly pass, and named by no other
/// product unit.
#[test]
fn the_product_keeps_said_details_overnight() {
    let line = "Environment=LAMP_MEMORY_NIGHTLY_KEEP_DETAILS=on";
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service.iter().filter(|set| *set == &line).count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains("LAMP_MEMORY_NIGHTLY_KEEP_DETAILS"))
            .count();
        let want = usize::from(*unit == "lamp-voice.service");
        assert_eq!(on, want, "{unit}: {line}");
        assert_eq!(mentioned, want, "{unit}");
        if want == 1 {
            assert!(service.contains(&"Environment=LAMP_MEMORY_NIGHTLY=on"));
        }
    }
}

/// Art 1208m: NOTICED_IN_RANK, HITS_PLACES_20 and TOLD_LATER_HOLDS on in
/// the voice's unit, ABOUT_ME_MORE in lamp-memory's: each set `=on` exactly
/// once in its own unit and named by no other product unit.
#[test]
fn the_art_1208m_switches_are_on_in_their_own_units() {
    for (switch, own) in [
        ("LAMP_MEMORY_NOTICED_IN_RANK", "lamp-voice.service"),
        ("LAMP_MEMORY_HITS_PLACES_20", "lamp-voice.service"),
        ("LAMP_MEMORY_TOLD_LATER_HOLDS", "lamp-voice.service"),
        ("LAMP_MEMORY_ABOUT_ME_MORE", "lamp-memory.service"),
    ] {
        let line = format!("Environment={switch}=on");
        for (unit, text) in install::PRODUCT {
            let on = section(text, "Service")
                .iter()
                .filter(|set| **set == line)
                .count();
            let mentioned = text
                .lines()
                .filter(|set| !set.starts_with('#') && set.contains(switch))
                .count();
            let want = usize::from(*unit == own);
            assert_eq!(on, want, "{unit}: {line}");
            assert_eq!(mentioned, want, "{unit}: {switch}");
        }
    }
}

/// Weekly chapters are on in the product (`LAMP_MEMORY_WEEKLY_CHAPTERS`, B2,
/// C109): the owner's yes on 16 Nov. A chapter is written only in the
/// nightly pass's thread, from its kept items, so the unit sets the nightly
/// pass too, and lamp-memory runs Days for the weekly ops.
#[test]
fn the_product_writes_a_weekly_chapter() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1
    };
    let service = section(unit("lamp-voice.service"), "Service");
    for line in [
        "Environment=LAMP_MEMORY_WEEKLY_CHAPTERS=on",
        "Environment=LAMP_MEMORY_NIGHTLY=on",
    ] {
        assert_eq!(
            service.iter().filter(|set| **set == line).count(),
            1,
            "the voice lacks {line}"
        );
    }
    let memory = section(unit("lamp-memory.service"), "Service");
    assert!(
        memory
            .iter()
            .any(|line| line.starts_with("ExecStart=") && line.contains(" --memory-days")),
        "the memory runs without --memory-days"
    );
}

/// #9774's about-me note, narrowed to an ask about the asker as a whole and
/// told beside the search (BOUNDS-AUDIT 8 Dec, item 4), is on in the
/// product: each line set exactly once in the voice's unit, and named by no
/// other product unit.
#[test]
fn the_product_voice_unit_tells_a_whole_about_me_ask() {
    for line in [
        "Environment=LAMP_MEMORY_ABOUT_ME_TOLD=on",
        "Environment=LAMP_MEMORY_ABOUT_ME_NARROW=on",
    ] {
        let switch = line
            .strip_prefix("Environment=")
            .and_then(|set| set.split_once('='))
            .unwrap()
            .0;
        for (unit, text) in install::PRODUCT {
            let on = section(text, "Service")
                .iter()
                .filter(|set| **set == line)
                .count();
            let mentioned = text
                .lines()
                .filter(|set| !set.starts_with('#') && set.contains(switch))
                .count();
            let want = usize::from(*unit == "lamp-voice.service");
            assert_eq!(on, want, "{unit}: {line}");
            assert_eq!(mentioned, want, "{unit}: {switch}");
        }
    }
}

/// What a caller said before their face was known becomes theirs once it is
/// (`LAMP_MEMORY_FOLLOWS_FACE`, #2176): the memory owner's call on 4 Nov. It
/// moves nothing without the Days memory, the second route and the eyes'
/// speaking faces, which the voice reads through `LAMP_SECOND_SPEAKING_FACE`,
/// so the unit sets all four. The product's voice print is for the linked
/// services only (`LAMP_SAME_VOICE_FOR=services`), so no print reaches this
/// rule: only a line seen spoken by the caller's one known face moves.
#[test]
fn the_product_lets_what_a_caller_said_follow_their_face() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_MEMORY_FOLLOWS_FACE=on",
        "Environment=LAMP_MEMORY_DAYS=on",
        "Environment=LAMP_VOICE_ROUTE=second",
        "Environment=LAMP_SECOND_SPEAKING_FACE=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
    let model: Vec<_> = service
        .iter()
        .filter(|line| line.starts_with("Environment=LAMP_SAME_VOICE_MODEL="))
        .collect();
    assert_eq!(model.len(), 1, "the voice sets one LAMP_SAME_VOICE_MODEL");
    let uses: Vec<_> = service
        .iter()
        .filter(|line| line.starts_with("Environment=LAMP_SAME_VOICE_FOR="))
        .collect();
    assert_eq!(
        uses,
        [&"Environment=LAMP_SAME_VOICE_FOR=services"],
        "a print in the product is for the services alone"
    );
}

/// The owner's two yeses from the app (`LAMP_APP_CONSENT`, #5500): on in
/// the product since the first builder's yes on 9 Nov, once each set was a
/// compare-and-set on the key's revision, so a retry of an old yes after a
/// later "no" at the lamp changes nothing. Taken only with `LAMP_CLOUD=on`, which the
/// same unit sets.
#[test]
fn the_product_takes_the_owners_yeses_from_the_app() {
    let cloud = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-cloud.service")
        .unwrap()
        .1;
    let service = section(cloud, "Service");
    for line in [
        "Environment=LAMP_CLOUD=on",
        "Environment=LAMP_APP_CONSENT=on",
        "Environment=LAMP_SETTINGS_CHANGE=on",
    ] {
        assert!(service.contains(&line), "lamp-cloud lacks {line}");
    }
}

/// A kept thing is what the person said (`LAMP_MEMORY_KEEP_HEARD`, #2176):
/// the memory owner's call on 5 Nov, after #5276 (N6) kept a yes from
/// ever being kept as "They said: Yes.".
#[test]
fn the_product_keeps_what_was_heard() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_MEMORY_KEEP_HEARD=on"),
        "the voice lacks LAMP_MEMORY_KEEP_HEARD"
    );
}

/// A split-second lapse of the privacy switch's readings is ridden in the
/// product (#7224 fault 5, the first builder's ruling of 19 Nov 23:59): the
/// gap ride beside the stall ride, both exactly `on`.
#[test]
fn the_product_rides_a_short_privacy_gap() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_PRIVACY_RIDES_STALL=on",
        "Environment=LAMP_PRIVACY_GAP_RIDE=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// The privacy light's look from the app (`LAMP_PRIVACY_LIGHT`, #8696) is
/// on in the product by the lead's call of 27 Nov: the voice's ring worker
/// paints the kept look, and lamp-cloud answers `led.privacy.get`/`set`
/// beside `LAMP_CLOUD` and `LAMP_SETTINGS_CHANGE`, each exactly `on`.
#[test]
fn the_product_lets_the_app_pick_the_privacy_lights_look() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1
    };
    let voice = section(unit("lamp-voice.service"), "Service");
    assert_eq!(
        voice
            .iter()
            .filter(|line| line.starts_with("Environment=LAMP_PRIVACY_LIGHT="))
            .collect::<Vec<_>>(),
        [&"Environment=LAMP_PRIVACY_LIGHT=on"],
        "the voice sets LAMP_PRIVACY_LIGHT=on once"
    );
    let cloud = section(unit("lamp-cloud.service"), "Service");
    for line in [
        "Environment=LAMP_CLOUD=on",
        "Environment=LAMP_SETTINGS_CHANGE=on",
    ] {
        assert!(cloud.contains(&line), "lamp-cloud lacks {line}");
    }
    assert_eq!(
        cloud
            .iter()
            .filter(|line| line.starts_with("Environment=LAMP_PRIVACY_LIGHT="))
            .collect::<Vec<_>>(),
        [&"Environment=LAMP_PRIVACY_LIGHT=on"],
        "lamp-cloud sets LAMP_PRIVACY_LIGHT=on once"
    );
}

/// CAM++ one way only (`LAMP_SAME_VOICE_CONFIRMS`, the memory owner's
/// decision of 4 Nov) stays off in the product: the lead's ruling of 11 Nov
/// (#1711) keeps the lead's 20 Oct ruling, as CAM++'s weights are trained on
/// VoxCeleb, whose training data is not cleared for commercial use. It turns
/// on only with a speaker model whose training data is cleared. No product
/// unit, nor the generic voice, sets it or its bar; the voice keeps the
/// services-only prints.
#[test]
fn the_product_voice_does_not_confirm_the_known_person_by_their_voice() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1
    };
    let voice = section(unit("lamp-voice.service"), "Service");
    for line in [
        "Environment=LAMP_SAME_VOICE_FOR=services",
        "Environment=LAMP_VOICE_ROUTE=second",
    ] {
        assert_eq!(
            voice.iter().filter(|set| **set == line).count(),
            1,
            "the voice lacks {line}"
        );
    }
    assert!(
        !voice
            .iter()
            .any(|set| set.starts_with("Environment=LAMP_SAME_VOICE_CONFIRM")),
        "the lead's 11 Nov ruling (#1711): off until a speaker model whose training data is cleared for commercial use"
    );
    for other in [
        "lamp-voice.service",
        "lamp-cloud.service",
        "lamp-update.service",
        "lamp-services.service",
    ] {
        assert!(!unit(other).contains("LAMP_SAME_VOICE_CONFIRM"), "{other}");
    }
    let generic = include_str!("../../../deploy/units/lamp-voice.service");
    assert!(
        !generic.contains("LAMP_SAME_VOICE_CONFIRMS"),
        "the generic voice"
    );
}

/// A don't-know about the person's own kept thing recalls first
/// (`LAMP_MEMORY_DONT_KNOW_RECALLS`, task C57): the memory owner's call on
/// 5 Nov, after lamp-06c1 said "I don't remember any holiday plans" without
/// calling recall (C56).
#[test]
fn the_product_recalls_before_a_dont_know() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_MEMORY_DONT_KNOW_RECALLS=on"),
        "the voice lacks LAMP_MEMORY_DONT_KNOW_RECALLS"
    );
}

/// Recall's other words (`LAMP_MEMORY_RECALL_ALSO`, #9773) are on in the
/// product: set `=on` exactly once in the voice's unit, and named by no other
/// product unit (lamp-memory needs no switch for `also`).
#[test]
fn the_product_voice_unit_turns_recall_also_on() {
    const SWITCH: &str = "LAMP_MEMORY_RECALL_ALSO";
    let line = format!("Environment={SWITCH}=on");
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|set| **set == line)
            .count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(SWITCH))
            .count();
        let want = usize::from(*unit == "lamp-voice.service");
        assert_eq!(on, want, "{unit}: {line}");
        assert_eq!(mentioned, want, "{unit}: {SWITCH}");
    }
}

/// A found line's later change joins the answer (`LAMP_MEMORY_CORRECTION_PULL`,
/// #9813): set `=on` exactly once in lamp-memory's unit, which reads it from
/// its own environment, and named by no other product unit (the voice passes
/// nothing).
#[test]
fn the_product_memory_unit_turns_the_correction_pull_on() {
    const SWITCH: &str = "LAMP_MEMORY_CORRECTION_PULL";
    let line = format!("Environment={SWITCH}=on");
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|set| **set == line)
            .count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(SWITCH))
            .count();
        let want = usize::from(*unit == "lamp-memory.service");
        assert_eq!(on, want, "{unit}: {line}");
        assert_eq!(mentioned, want, "{unit}: {SWITCH}");
    }
}

/// After ten quiet minutes the next turn asks the memory's note again
/// (`LAMP_MEMORY_REOPEN_QUIET`, #1693 (1), C20): the owner's yes on 16 Nov,
/// so the same person back the next morning can be asked after an open
/// thread. It does anything only with Days, the second route and threads,
/// which the unit sets too.
#[test]
fn the_product_asks_the_note_again_after_a_quiet() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_MEMORY_REOPEN_QUIET=on",
        "Environment=LAMP_MEMORY_DAYS=on",
        "Environment=LAMP_VOICE_ROUTE=second",
        "Environment=LAMP_MEMORY_THREADS=on",
    ] {
        assert_eq!(
            service.iter().filter(|set| **set == line).count(),
            1,
            "the voice lacks {line}"
        );
    }
}

/// A keep the round right after it doubts is taken back in the product
/// and held for the person's yes (`LAMP_MEMORY_DOUBT_UNDOES`, C37): the
/// memory owner's call A on 11 Nov, after lamp-06c1 kept "renunctinus"
/// twice on 10 Nov and then asked "is that ranunculus?". Off on 5 Nov at
/// the PM's call (#5454) until the matcher stopped reading keep closings
/// as doubt.
#[test]
fn the_product_takes_back_a_doubted_keep() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_MEMORY_DOUBT_UNDOES=on"),
        "the voice lacks LAMP_MEMORY_DOUBT_UNDOES"
    );
}

/// An unsure line is simply not kept, and nothing is asked, in the
/// product (`LAMP_MEMORY_UNSURE_NOT_KEPT`, #7739): the product owner's
/// no-asks rule of 18 Nov. The near word's ask stays out of it.
#[test]
fn the_product_keeps_no_unsure_line_and_asks_nothing() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_MEMORY_UNSURE_NOT_KEPT=on"),
        "the voice lacks LAMP_MEMORY_UNSURE_NOT_KEPT"
    );
    assert!(
        !service
            .iter()
            .any(|line| line.starts_with("Environment=LAMP_MEMORY_ASK_NEAR_HEARD")),
        "the voice asks about a near word"
    );
}

/// "Forget that" right after a keep forgets that keep in the product
/// (C88, #5022): the memory owner's call on 5 Nov, after lamp-06c1 answered
/// a bare "forget that" after the umbrella keep in words two days running.
#[test]
fn the_product_forgets_what_was_just_kept() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_MEMORY_FORGET_JUST_KEPT=on"),
        "the voice lacks LAMP_MEMORY_FORGET_JUST_KEPT"
    );
}

/// A recall turn's exchange is kept in the product (#9797): a finished
/// exchange waits briefly for a busy context (`LAMP_MEMORY_EXCHANGE_WAIT`)
/// and the next session opens fresh before the 64-source bound
/// (`LAMP_MEMORY_RENEW_BEFORE_BOUND`, with `LAMP_MEMORY_JOURNAL_RESUMES`).
#[test]
fn the_product_keeps_a_recall_turns_exchange() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_MEMORY_EXCHANGE_WAIT=on",
        "Environment=LAMP_MEMORY_RENEW_BEFORE_BOUND=on",
        "Environment=LAMP_MEMORY_JOURNAL_RESUMES=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// An app's live context line (#8228, beside LAMP_APP_REMEMBER in
/// lamp-control) is off in the product until the merged all-on memory
/// corpus shows a gain with 0 privacy leaks (the lead, 5 Dec): the voice's
/// unit sets no `LAMP_APP_MEMORY`, not even a commented-out line.
#[test]
fn the_product_tells_no_apps_live_line_until_the_memory_corpus_gain() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        !service
            .iter()
            .any(|line| line.starts_with("Environment=LAMP_APP_MEMORY=")),
        "the product sets LAMP_APP_MEMORY (#9307: off until the memory corpus gain)"
    );
    assert!(
        !voice.contains("LAMP_APP_MEMORY"),
        "the voice's unit names LAMP_APP_MEMORY (#9307: in no product unit)"
    );
}

/// A Store app's fact for the person (#7415 C166) is off in the product
/// until the merged all-on memory corpus shows a gain with 0 privacy leaks
/// (the lead, 5 Dec): lamp-control's unit, the one that reads
/// `LAMP_APP_REMEMBER`, sets it nowhere, not even a commented-out line.
#[test]
fn the_product_keeps_no_apps_fact_until_the_memory_corpus_gain() {
    let control = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-control.service")
        .unwrap()
        .1;
    let service = section(control, "Service");
    assert!(
        !service
            .iter()
            .any(|line| line.starts_with("Environment=LAMP_APP_REMEMBER=")),
        "the product sets LAMP_APP_REMEMBER (#9307: off until the memory corpus gain)"
    );
    assert!(
        !control.contains("LAMP_APP_REMEMBER"),
        "lamp-control's unit names LAMP_APP_REMEMBER (#9307: in no product unit)"
    );
}

/// The memory's corrections, forget-about and recall v2 are on in the
/// product (#2510, #2176): each passed its check on lamp-06c1 on 4 Nov
/// (build 10012): "green now, not violet" with `replaces`, both bicycle
/// things forgotten with the coffee kept, and "last week" a span answer.
#[test]
fn the_product_corrects_forgets_about_and_recalls_by_span() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_MEMORY_REPLACES=on",
        "Environment=LAMP_MEMORY_FORGET_ABOUT=on",
        "Environment=LAMP_MEMORY_RECALL_V2=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// The linked services send in the product (Queue #4710), held to the
/// owner's voice: `lamp-services` has `LAMP_SERVICES_WRITE=on`, and the
/// voice makes its prints for the services alone, from the pinned CAM++
/// model, so no conversation rule reads a print.
#[test]
fn the_product_sends_to_the_linked_services_held_to_the_owners_voice() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1
    };
    let services = section(unit("lamp-services.service"), "Service");
    let writes: Vec<_> = services
        .iter()
        .filter(|line| line.starts_with("Environment=LAMP_SERVICES_WRITE="))
        .collect();
    assert_eq!(writes, [&"Environment=LAMP_SERVICES_WRITE=on"]);
    let voice = section(unit("lamp-voice.service"), "Service");
    for line in [
        "Environment=LAMP_SERVICES=on",
        "Environment=LAMP_SAME_VOICE_MODEL=/opt/lampOS/voice/current/3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx",
        "Environment=LAMP_SAME_VOICE_FOR=services",
        "Environment=LAMP_VOICE_ROUTE=second",
    ] {
        assert_eq!(
            voice.iter().filter(|set| **set == line).count(),
            1,
            "the voice lacks {line}"
        );
    }
    for other in ["lamp-cloud.service", "lamp-update.service"] {
        assert!(!unit(other).contains("LAMP_SAME_VOICE_"), "{other}");
        assert!(
            !unit(other).contains("Environment=LAMP_SERVICES_WRITE"),
            "{other}"
        );
    }
}

/// A Google Calendar event is moved or cancelled in the product (#6067; the
/// lamp-3e83 tester's report, 10 Nov): `LAMP_CALENDAR_EDITS=on` once in
/// `lamp-services`, the only unit that reads it, beside its writes, and no
/// other product unit names it.
#[test]
fn the_product_moves_and_cancels_a_calendar_event() {
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service
            .iter()
            .filter(|line| **line == "Environment=LAMP_CALENDAR_EDITS=on")
            .count();
        let mentioned = service
            .iter()
            .filter(|line| line.contains("LAMP_CALENDAR_EDITS"))
            .count();
        assert_eq!(on, usize::from(*unit == "lamp-services.service"), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
        if on == 1 {
            assert!(
                service.contains(&"Environment=LAMP_SERVICES_WRITE=on"),
                "{unit} lacks LAMP_SERVICES_WRITE"
            );
        }
    }
}

/// A made skill reads a linked service to its owner alone (#5288, #5303):
/// `LAMP_SKILL_READS=on` in the four units that read it, `lamp-services`
/// (lets `lamp-skills` onto its tools socket), `lamp-skills` (runs the
/// read behind its gate), its manage helper (holds a made read to its cap
/// as it is put on, `install_made`) and `lamp-voice` (briefs and checks the
/// made skill), each once, and no other product unit names it. Only
/// `lamp-skills` runs a read, so only it has the owner's name.
#[test]
fn the_product_lets_a_made_skill_read_a_linked_service() {
    let owners = [
        "lamp-services.service",
        "lamp-skills.service",
        "lamp-skills-manage@.service",
        "lamp-voice.service",
    ];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service
            .iter()
            .filter(|line| **line == "Environment=LAMP_SKILL_READS=on")
            .count();
        let mentioned = service
            .iter()
            .filter(|line| line.contains("LAMP_SKILL_READS"))
            .count();
        let owner = owners.contains(unit);
        assert_eq!(on, usize::from(owner), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner}"
        );
    }
    // The owner's setup name, for the read's gate, in lamp-skills alone:
    // a blank fallback first, so a lamp whose name setup removed skips the
    // read ("no owner") and still starts the unit. One newline, never empty:
    // systemd 252 fails an empty SetCredential= at CREDENTIALS with the file
    // missing (lamp-75c9, 5 Nov), so no product unit has one.
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let empty = service
            .iter()
            .filter(|line| {
                line.strip_prefix("SetCredential=")
                    .and_then(|set| set.split_once(':'))
                    .is_some_and(|(_, value)| value.trim().is_empty())
            })
            .count();
        assert_eq!(empty, 0, "{unit}");
        let owner = [
            "SetCredential=owner:\\n",
            "LoadCredential=owner:/etc/lampOS/person/name",
            "Environment=LAMP_SKILLS_OWNER_FILE=%d/owner",
        ]
        .map(|line| service.iter().filter(|set| **set == line).count());
        let wanted = usize::from(*unit == "lamp-skills.service");
        assert_eq!(owner, [wanted; 3], "{unit}");
        assert_eq!(
            service
                .iter()
                .filter(|line| line.contains("LAMP_SKILLS_OWNER_FILE"))
                .count(),
            wanted,
            "{unit}"
        );
    }
}

/// A made skill loosened (#6059): `LAMP_MADE_SKILL_LOOSE=on` alike in the
/// three units that read it, `lamp-voice` (makes the skill, both routes),
/// `lamp-skills` and its manage helper (a made say's cooldown at least a
/// minute as it is put on, `made_skill::capped`), each once, and
/// `lamp-cloud`, whose skills page loads skills as lamp-skills does
/// (16 Nov); no other product unit names it: with it on in the voice
/// alone, a made say under an hour apart would be refused at install.
#[test]
fn the_product_loosens_a_made_skill_alike_in_its_three_units() {
    let owners = [
        "lamp-voice.service",
        "lamp-skills.service",
        "lamp-skills-manage@.service",
        "lamp-cloud.service",
    ];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service
            .iter()
            .filter(|line| **line == "Environment=LAMP_MADE_SKILL_LOOSE=on")
            .count();
        let mentioned = text
            .lines()
            .filter(|line| !line.starts_with('#') && line.contains("LAMP_MADE_SKILL_LOOSE"))
            .count();
        let owner = owners.contains(unit);
        assert_eq!(on, usize::from(owner), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner}"
        );
    }
}

/// A holding-only answer is asked once to go on in the product (#7458, the
/// "Let me check." dead-end): `LAMP_HOLDING_ANSWER=on` once in
/// `lamp-voice.service`, the one unit that reads it (`holding_answer::on`,
/// and `--holding-answer` to its provider and second workers), and no other
/// product unit names it.
#[test]
fn the_product_asks_a_holding_answer_to_go_on_in_the_voice_alone() {
    let owner = "lamp-voice.service";
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|line| **line == "Environment=LAMP_HOLDING_ANSWER=on")
            .count();
        let mentioned = text
            .lines()
            .filter(|line| !line.starts_with('#') && line.contains("LAMP_HOLDING_ANSWER"))
            .count();
        assert_eq!(on, usize::from(*unit == owner), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
    }
    assert!(install::PRODUCT.iter().any(|(unit, _)| *unit == owner));
}

/// A voice make is made, on at once and said in one line with its undo,
/// never asked (`LAMP_MAKE_NO_ASKS`, #7783; the first builder's ruling on
/// #7819, under the product owner's 18:41 rule): `on` once in
/// `lamp-voice.service`, the one unit that reads it (`make_no_asks::on`,
/// passed to its provider and second workers), and no other product unit
/// names it.
#[test]
fn the_product_makes_and_removes_with_nothing_asked_in_the_voice_alone() {
    let name = lamp_voice::make_no_asks::ENVIRONMENT;
    assert_eq!(name, "LAMP_MAKE_NO_ASKS");
    let owner = "lamp-voice.service";
    let line = format!("Environment={name}=on");
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|set| **set == line)
            .count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(name))
            .count();
        assert_eq!(on, usize::from(*unit == owner), "{unit}: {line}");
        assert_eq!(mentioned, on, "{unit}: {name}");
    }
    assert!(install::PRODUCT.iter().any(|(unit, _)| *unit == owner));
}

/// A made skill started on a request said to the lamp (#6526,
/// `LAMP_MADE_SKILL_SAID`): `on` once in the two units that read it,
/// `lamp-voice` (makes the skill, both routes) and `lamp-skills`' manage
/// helper (holds its said start as it is put on,
/// `made_skill::written_capped`), and in no other product unit: with it on
/// in the voice alone, such a skill would be refused at install.
#[test]
fn the_product_turns_a_said_start_on_in_its_two_units() {
    let name = lamp_voice::made_skill::SAID_ENVIRONMENT;
    assert_eq!(name, "LAMP_MADE_SKILL_SAID");
    let owners = ["lamp-voice.service", "lamp-skills-manage@.service"];
    let line = format!("Environment={name}=on");
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|set| **set == line)
            .count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(name))
            .count();
        assert_eq!(on, usize::from(owners.contains(unit)), "{unit}: {line}");
        assert_eq!(mentioned, on, "{unit}: {name}");
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner} is not a product unit"
        );
    }
}

/// A made skill's write goes out after its owner's yes in the product
/// (#6066, #6142): the owner's ask on 11 Nov, so the testers can try it.
/// `LAMP_SKILL_WRITES=on` in the four units that read it, `lamp-services`
/// (sends it on the owner's yes to its content, with writes on),
/// `lamp-skills` (loads a write step and runs it), its manage helper (loads
/// a made write as it is put on) and `lamp-voice` (carries a write in a
/// made skill and takes the yes), each once, and `lamp-cloud` (its skills
/// page loads a write step as lamp-skills does, 16 Nov); no other product
/// unit names it.
#[test]
fn the_product_lets_a_made_skill_write_after_its_owners_yes() {
    let owners = [
        "lamp-services.service",
        "lamp-skills.service",
        "lamp-skills-manage@.service",
        "lamp-voice.service",
        "lamp-cloud.service",
        "lamp-control.service",
    ];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service
            .iter()
            .filter(|line| **line == "Environment=LAMP_SKILL_WRITES=on")
            .count();
        let mentioned = service
            .iter()
            .filter(|line| line.contains("LAMP_SKILL_WRITES"))
            .count();
        assert_eq!(on, usize::from(owners.contains(unit)), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner}"
        );
    }
    // A made skill's write is sent only with the services' writes on too.
    let services = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-services.service")
        .unwrap()
        .1;
    assert!(
        section(services, "Service").contains(&"Environment=LAMP_SERVICES_WRITE=on"),
        "lamp-services lacks LAMP_SERVICES_WRITE"
    );
}

/// The lamp's agent gets the owner's linked services in the product
/// (#6648, #6664): the owner's ask on 13 Nov. `LAMP_AGENT_SERVICES=on` in
/// the five units that read it, `lamp-tasks` (Hermes's `lamp-services`
/// MCP server), `lamp-skills` and its manage helper (a `do.task`'s service
/// grants load and are put on), `lamp-voice` (a service skill made as a
/// `do.task`, its grants said back) and `lamp-control` (the grants kept in
/// the yes and the run's token), each once, and `lamp-cloud`, whose skills
/// page only loads a skill's grants as lamp-skills does (16 Nov); no other
/// product unit names it. It does nothing without `LAMP_SKILL_TASKS` on in
/// the parts that run a task (all but `lamp-cloud`).
#[test]
fn the_product_gives_the_lamps_agent_the_linked_services() {
    let name = lamp_skills::task::AGENT_SERVICES_ENVIRONMENT;
    assert_eq!(name, "LAMP_AGENT_SERVICES");
    let switch = format!("Environment={name}=on");
    let owners = [
        "lamp-tasks.service",
        "lamp-skills.service",
        "lamp-skills-manage@.service",
        "lamp-voice.service",
        "lamp-control.service",
        "lamp-cloud.service",
    ];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service.iter().filter(|line| **line == switch).count();
        let mentioned = service.iter().filter(|line| line.contains(name)).count();
        assert_eq!(on, usize::from(owners.contains(unit)), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
        if on == 1 && *unit != "lamp-cloud.service" {
            assert!(
                service.contains(&"Environment=LAMP_SKILL_TASKS=on"),
                "{unit} lacks LAMP_SKILL_TASKS"
            );
        }
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner}"
        );
    }
}

/// The one run path on in the product (#6685, 13 Nov): `LAMP_SKILL_DEFAULT_AGENT=on`
/// in the two units that read it, `lamp-tasks` (a skill's run on the
/// lamp's default agent) and `lamp-update` (every agent's wrapper the one
/// run path's), each once and beside `LAMP_SKILL_TASKS=on`, and no other
/// product unit names it. lamp-update's carried switch file sets it too,
/// since no round rewrites lamp-update's own unit (#6607): a lamp in a
/// home whose lamp-tasks unit a round turns on gets the wrappers it checks.
#[test]
fn the_product_runs_a_skills_task_on_the_lamps_default_agent() {
    let name = lamp_update::agent_ns::DEFAULT_AGENT_SWITCH;
    assert_eq!(name, "LAMP_SKILL_DEFAULT_AGENT");
    let switch = format!("Environment={name}=on");
    let owners = ["lamp-tasks.service", "lamp-update.service"];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service.iter().filter(|line| **line == switch).count();
        let mentioned = service.iter().filter(|line| line.contains(name)).count();
        assert_eq!(on, usize::from(owners.contains(unit)), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
        if on == 1 {
            assert!(
                service.contains(&"Environment=LAMP_SKILL_TASKS=on"),
                "{unit} lacks LAMP_SKILL_TASKS"
            );
        }
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner}"
        );
    }
    let carried = install::UPDATE_SETTING.1;
    assert_eq!(
        carried
            .lines()
            .filter(|line| *line == format!("{name}=on"))
            .count(),
        1
    );
    assert!(carried.lines().any(|line| line == "LAMP_SKILL_TASKS=on"));
}

/// A made skill's fixed write runs through the lamp's agent in the product
/// (#6824): the owner's ruling on 13 Nov. `LAMP_SKILL_WRITE_AGENT=on` in
/// the four units that read it, `lamp-skills` (hands the write to
/// lamp-tasks, the direct send its fallback), `lamp-tasks` (runs it on the
/// lamp's Hermes), `lamp-control` (mints its one write grant's token and
/// gives its call the write by it, never the agent's words) and
/// `lamp-services` (sends it only through `skill_write`, once a run), each
/// once, and no other product unit names it. lamp-skills and lamp-tasks
/// hand it over only with the agent's connectors on too.
#[test]
fn the_product_runs_a_made_skills_fixed_write_through_the_lamps_agent() {
    let name = lamp_skills::service_write::AGENT_ENVIRONMENT;
    assert_eq!(name, "LAMP_SKILL_WRITE_AGENT");
    let switch = format!("Environment={name}=on");
    let owners = [
        "lamp-skills.service",
        "lamp-tasks.service",
        "lamp-control.service",
        "lamp-services.service",
    ];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service.iter().filter(|line| **line == switch).count();
        let mentioned = text
            .lines()
            .filter(|line| !line.starts_with('#') && line.contains(name))
            .count();
        assert_eq!(on, usize::from(owners.contains(unit)), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner}"
        );
    }
    for owner in ["lamp-skills.service", "lamp-tasks.service"] {
        let text = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == owner)
            .unwrap()
            .1;
        assert!(
            section(text, "Service").contains(&"Environment=LAMP_AGENT_SERVICES=on"),
            "{owner} lacks LAMP_AGENT_SERVICES"
        );
    }
}

/// A skill added from a file in the app, on at once (#5080, #5977): the
/// switch is on in both parts that read it, `lamp-cloud` (the kind, with
/// the skills page) and `lamp-voice` (the app-make socket, with the maker
/// and the say service), once each.
#[test]
fn the_product_adds_a_skill_from_a_file_on_a_spoken_yes() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1
    };
    let cloud = section(unit("lamp-cloud.service"), "Service");
    for line in [
        "Environment=LAMP_SKILL_UPLOAD=on",
        "Environment=LAMP_SKILLS_PAGE=on",
        "Environment=LAMP_APP_MAKE_SKILL=on",
    ] {
        assert_eq!(
            cloud.iter().filter(|set| **set == line).count(),
            1,
            "lamp-cloud lacks {line}"
        );
    }
    let voice = section(unit("lamp-voice.service"), "Service");
    for line in [
        "Environment=LAMP_SKILL_UPLOAD=on",
        "Environment=LAMP_MAKE_SKILL=on",
        "Environment=LAMP_APP_MAKE_SKILL=on",
        "Environment=LAMP_SAY=on",
    ] {
        assert_eq!(
            voice.iter().filter(|set| **set == line).count(),
            1,
            "the voice lacks {line}"
        );
    }
}

/// A skill that needs a connector not linked is told to the app (#6059):
/// on in lamp-cloud, once, beside the services' switch it asks.
#[test]
fn the_product_tells_the_app_a_skill_needs_a_connector() {
    let cloud = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-cloud.service")
        .unwrap()
        .1;
    let service = section(cloud, "Service");
    for line in [
        "Environment=LAMP_SKILL_LINK_APP=on",
        "Environment=LAMP_SERVICES=on",
    ] {
        assert_eq!(
            service.iter().filter(|set| **set == line).count(),
            1,
            "lamp-cloud lacks {line}"
        );
    }
}

/// A voice make the lamp's own model can't keep goes to the lamp's own agent
/// (#6059's proposal, `make_skill_agent`): on in lamp-voice alone, once,
/// whose second route's worker reads it, beside the maker and the tasks part
/// it hands the make over; with the one run path on there too (#7245), so
/// an OpenClaw lamp's agent takes it as a Hermes lamp's does.
#[test]
fn the_product_hands_a_make_deepseek_cant_keep_to_the_lamps_agent() {
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let wanted = usize::from(*unit == "lamp-voice.service");
        assert_eq!(
            service
                .iter()
                .filter(|line| line.contains("LAMP_MAKE_SKILL_AGENT"))
                .count(),
            wanted,
            "{unit}"
        );
        if wanted == 0 {
            continue;
        }
        for line in [
            "Environment=LAMP_MAKE_SKILL_AGENT=on",
            "Environment=LAMP_MAKE_AGENT_ONE_PATH=on",
            "Environment=LAMP_MAKE_AGENT_GUIDE=on",
            "Environment=LAMP_MAKE_SKILL=on",
            "Environment=LAMP_TASKS_DIR=/run/lampos-tasks",
        ] {
            assert_eq!(
                service.iter().filter(|set| **set == line).count(),
                1,
                "the voice lacks {line}"
            );
        }
    }
}

/// The skill flow's three switches (the owner, 16 Nov: "Every task must be
/// doable; no 'couldn't' here"), each `on` once in the units whose part
/// reads it and in no other: a made skill started by its own words
/// (`LAMP_MADE_SKILL_ASKS`, #7233) in lamp-voice, which makes it, and the
/// four that load it (lamp-skills, its manage helper, lamp-cloud's skills
/// page and lamp-control's token), and lamp-tasks for an agent make's own
/// `lamp-skills pack` check (#7245), so such a skill is never refused at
/// install, not loaded or listed as not loaded; a made skill not on never
/// said on (`LAMP_MADE_NOT_ON_TOLD`, #7270) in lamp-voice alone; and a
/// skill's task made sure of (`LAMP_SKILL_TASK_SURE`, #7239) in lamp-skills
/// alone. A `cannot:` made a task for the lamp's agent
/// (`LAMP_MAKE_NO_CANNOT`, #7234) is on with the make flow's five below.
#[test]
fn the_product_turns_the_skill_flows_three_switches_on_where_they_are_read() {
    let switches: [(&str, &[&str]); 3] = [
        (
            lamp_voice::made_skill::ASKS_ENVIRONMENT,
            &[
                "lamp-voice.service",
                "lamp-skills.service",
                "lamp-skills-manage@.service",
                "lamp-cloud.service",
                "lamp-control.service",
                // #7245: an agent make's own lamp-skills pack check.
                "lamp-tasks.service",
            ],
        ),
        (
            lamp_voice::made_not_on::ENVIRONMENT,
            &["lamp-voice.service"],
        ),
        (
            lamp_skills::task_sure::ENVIRONMENT,
            &["lamp-skills.service"],
        ),
    ];
    assert_eq!(
        switches.map(|(name, _)| name),
        [
            "LAMP_MADE_SKILL_ASKS",
            "LAMP_MADE_NOT_ON_TOLD",
            "LAMP_SKILL_TASK_SURE",
        ]
    );
    for (name, owners) in switches {
        let line = format!("Environment={name}=on");
        for (unit, text) in install::PRODUCT {
            let on = section(text, "Service")
                .iter()
                .filter(|set| **set == line)
                .count();
            let mentioned = text
                .lines()
                .filter(|set| !set.starts_with('#') && set.contains(name))
                .count();
            assert_eq!(on, usize::from(owners.contains(unit)), "{unit}: {line}");
            assert_eq!(mentioned, on, "{unit}: {name}");
        }
        for owner in owners {
            assert!(
                install::PRODUCT.iter().any(|(unit, _)| unit == owner),
                "{owner} is not a product unit"
            );
        }
    }
}

/// #8475: `LAMP_TASK_NO_YES` (a skill's task with no folder yes, a send
/// asked aloud just now with no per-send yes, a half match running
/// nothing) is `on` once in each of the four units whose part reads it,
/// lamp-control, lamp-skills, lamp-services and lamp-voice, and named in
/// no other unit's settings. Fails before this pull request: no unit set it.
#[test]
fn the_product_turns_task_no_yes_on_in_the_four_units_that_read_it() {
    let name = lamp_skills::TASK_NO_YES_ENVIRONMENT;
    assert_eq!(name, "LAMP_TASK_NO_YES");
    let owners = [
        "lamp-control.service",
        "lamp-skills.service",
        "lamp-services.service",
        "lamp-voice.service",
    ];
    let line = format!("Environment={name}=on");
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|set| **set == line)
            .count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(name))
            .count();
        assert_eq!(on, usize::from(owners.contains(unit)), "{unit}: {line}");
        assert_eq!(mentioned, on, "{unit}: {name}");
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner} is not a product unit"
        );
    }
}

/// #7513's switch-on (the first builder on #7814: the app's reach on by
/// default once one guard has landed): `LAMP_BODY_APP_REACH=on` in the
/// product's lamp-body and lamp-control (the door reads it too) and
/// `LAMP_BODY_REACH_MAP=on` in the same two (the door finds the map as the body does), each named in no other unit.
/// Fails before this pull request: no unit set either.
#[test]
fn the_product_turns_the_app_reach_and_the_reach_map_on() {
    let wanted = [
        // `lamp_body::body::APP_REACH` and `lamp_body::reach_map::REACH_MAP`, spelled out: lamp-update does not depend on the body.
        (
            "LAMP_BODY_APP_REACH",
            &["lamp-body.service", "lamp-control.service"][..],
        ),
        // lamp-control's door reads it too, to keep the body's one gate (Twelve's P1 on #8983).
        (
            "LAMP_BODY_REACH_MAP",
            &["lamp-body.service", "lamp-control.service"][..],
        ),
    ];
    for (name, owners) in wanted {
        let line = format!("Environment={name}=on");
        for (unit, text) in install::PRODUCT {
            let on = section(text, "Service")
                .iter()
                .filter(|set| **set == line)
                .count();
            let mentioned = text
                .lines()
                .filter(|set| !set.starts_with('#') && set.contains(name))
                .count();
            assert_eq!(on, usize::from(owners.contains(unit)), "{unit}: {line}");
            assert_eq!(mentioned, on, "{unit}: {name}");
        }
        for owner in owners {
            assert!(
                install::PRODUCT.iter().any(|(unit, _)| unit == owner),
                "{owner} is not a product unit"
            );
        }
    }
}

/// #8708 with #8632: `LAMP_OFFLINE_RINGS` is on in the product only in
/// lamp-voice, once. Its readers are the voice (`coordinator`, its speech
/// cache) and the voice's Schedule consumer (`reminders::consumer`,
/// `ring_clips`), a child that keeps lamp-voice's environment; the second
/// route's worker reads it in none of its own (it takes `CheckLink` either
/// way). A later edit that drops it, sets it twice, or names it in another
/// unit fails here.
#[test]
fn the_product_turns_offline_rings_on_only_in_lamp_voice() {
    let name = lamp_voice::offline_rings::ENVIRONMENT;
    assert_eq!(name, "LAMP_OFFLINE_RINGS");
    let line = format!("Environment={name}=on");
    let owners = ["lamp-voice.service"];
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|set| **set == line)
            .count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(name))
            .count();
        assert_eq!(on, usize::from(owners.contains(unit)), "{unit}: {line}");
        assert_eq!(mentioned, on, "{unit}: {name}");
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner} is not a product unit"
        );
    }
}

/// #8881: `LAMP_BEAT_ENGINES` is on in the product only in lamp-cloud,
/// once. Its one reader is lamp-cloud's heartbeat (`ping::engines_on`,
/// `ping::ENGINES_ENVIRONMENT`), which says the OpenClaw, Hermes and
/// Harness versions and installed state from lamp-update's kept
/// `update/status`. Named here, not taken from lamp-cloud, which already
/// dev-depends on this crate. A later edit that drops it, sets it twice,
/// or names it in another unit fails here.
#[test]
fn the_product_turns_beat_engines_on_only_in_lamp_cloud() {
    let name = "LAMP_BEAT_ENGINES";
    let line = format!("Environment={name}=on");
    let owners = ["lamp-cloud.service"];
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|set| **set == line)
            .count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(name))
            .count();
        assert_eq!(on, usize::from(owners.contains(unit)), "{unit}: {line}");
        assert_eq!(mentioned, on, "{unit}: {name}");
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner} is not a product unit"
        );
    }
}

/// The product owner, 27 Nov 2026: "we just start with a simple 'hey lamp' +
/// 20s renewing. then we'll slowly add one thing at a time and always make
/// sure the quality is good." The product runs the one rule
/// (`LAMP_SIMPLE_CALL`): a call is "Hey Lamp" in a line's words, and a line
/// within 20 s of the lamp's last words is answered.
#[test]
fn the_product_runs_the_simple_hey_lamp_rule() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    assert!(
        voice
            .lines()
            .any(|line| line == "Environment=LAMP_SIMPLE_CALL=on")
    );
}

/// #8839 (the lead's test on lamp-52e6 at stable 16443, 27 Nov): a line
/// begun over the lamp's own answer is a follow-up like any line in the
/// conversation's 20 s, with no look and no test of its words, by the
/// product owner's rule of 26 Nov ("Hey Lamp" opens 20 s, and no look
/// gates it). `LAMP_FOLLOW_UPS_AFTER_THE_ANSWER` sent such a line to the
/// no-look doors, where five of the lead's follow-ups were held and the
/// window renewed nothing; no product unit sets it now.
#[test]
fn the_product_takes_a_line_over_the_answer_as_a_follow_up() {
    let name = "LAMP_FOLLOW_UPS_AFTER_THE_ANSWER";
    for (unit, text) in install::PRODUCT {
        let set = text
            .lines()
            .filter(|line| !line.starts_with('#') && line.contains(name))
            .count();
        assert_eq!(set, 0, "{unit}: {name}");
    }
    // Its partner stays: in the window no camera sign holds a line.
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    assert!(
        voice
            .lines()
            .any(|line| line == "Environment=LAMP_FOLLOW_UPS=on")
    );
}

/// The make flow's five switches (the first builder's DEFAULT-ON, 19 Nov
/// 21:42, on #7814), each `on` once in lamp-voice, whose part reads it, and
/// in no other unit but lamp-control for made code's (its no-yes mint and
/// check, #8180): a make the lamp can't build itself made a task for its
/// agent (`LAMP_MAKE_NO_CANNOT`, #7234), made code on at once with its
/// declared grants and no yes (`LAMP_MADE_CODE_ON_AT_ONCE`), a skill the lamp has
/// but is off turned on for a make asking for it (`LAMP_MAKE_CORE_OFFER`),
/// "make a skill" listened for (`LAMP_SKILL_KEYTERM`) with a thing to do on
/// a repeat told as a skill, never a reminder
/// (`LAMP_SKILL_RECURRING_TOLD`). Each beside the companions its row
/// names, on in the same unit. A skill written in the app
/// (`LAMP_SKILL_WRITTEN`) follows #7977, the written-note size bound.
#[test]
fn the_product_turns_the_make_flows_five_switches_on_where_they_are_read() {
    let voice: &[&str] = &["lamp-voice.service"];
    let switches: [(&str, &[&str]); 5] = [
        (lamp_voice::make_no_cannot::ENVIRONMENT, voice),
        (
            lamp_voice::made_skill::CODE_AT_ONCE_ENVIRONMENT,
            &["lamp-voice.service", "lamp-control.service"],
        ),
        (lamp_voice::make_core_offer::ENVIRONMENT, voice),
        (
            lamp_voice::second_provider::net::key_terms::SKILL_ENVIRONMENT,
            voice,
        ),
        (lamp_voice::skill_recurring::ENVIRONMENT, voice),
    ];
    assert_eq!(
        switches.map(|(name, _)| name),
        [
            "LAMP_MAKE_NO_CANNOT",
            "LAMP_MADE_CODE_ON_AT_ONCE",
            "LAMP_MAKE_CORE_OFFER",
            "LAMP_SKILL_KEYTERM",
            "LAMP_SKILL_RECURRING_TOLD",
        ]
    );
    for (name, owners) in switches {
        let line = format!("Environment={name}=on");
        for (unit, text) in install::PRODUCT {
            let on = section(text, "Service")
                .iter()
                .filter(|set| **set == line)
                .count();
            let mentioned = text
                .lines()
                .filter(|set| !set.starts_with('#') && set.contains(name))
                .count();
            assert_eq!(on, usize::from(owners.contains(unit)), "{unit}: {line}");
            assert_eq!(mentioned, on, "{unit}: {name}");
        }
        for owner in owners {
            assert!(
                install::PRODUCT.iter().any(|(unit, _)| unit == owner),
                "{owner} is not a product unit"
            );
        }
    }
    // The companions each row names, on in the unit that reads it.
    let companions: [(&str, &[&str]); 1] = [(
        "lamp-voice.service",
        &[
            "Environment=LAMP_MAKE_SKILL=on",
            "Environment=LAMP_MADE_SCRIPTS=on",
            "Environment=LAMP_SKILL_TASKS=on",
        ],
    )];
    for (owner, lines) in companions {
        let text = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == owner)
            .unwrap()
            .1;
        let service = section(text, "Service");
        for line in lines {
            assert_eq!(
                service.iter().filter(|set| *set == line).count(),
                1,
                "{owner} lacks {line}"
            );
        }
    }
}

/// An uploaded `SKILL.md` runs through the lamp's agent (the owner's ruling,
/// 13 Nov: the upload flow goes via the agent): `LAMP_UPLOAD_TO_AGENT` on,
/// once, in the four units whose part reads it (lamp-cloud's upload,
/// lamp-voice's keep, lamp-skills' load and its manage helper's install),
/// each beside what it needs, and in no other.
#[test]
fn the_product_runs_an_uploaded_skill_through_the_lamps_agent() {
    let readers: [(&str, &[&str]); 4] = [
        ("lamp-cloud.service", &["Environment=LAMP_SKILL_UPLOAD=on"]),
        (
            "lamp-voice.service",
            &[
                "Environment=LAMP_SKILL_UPLOAD=on",
                "Environment=LAMP_SKILL_TASKS=on",
                "Environment=LAMP_AGENT_SERVICES=on",
            ],
        ),
        (
            "lamp-skills.service",
            &[
                "Environment=LAMP_SKILL_TASKS=on",
                "Environment=LAMP_AGENT_SERVICES=on",
            ],
        ),
        (
            "lamp-skills-manage@.service",
            &[
                "Environment=LAMP_SKILL_TASKS=on",
                "Environment=LAMP_AGENT_SERVICES=on",
            ],
        ),
    ];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let needs = readers
            .iter()
            .find(|(name, _)| name == unit)
            .map(|(_, needs)| *needs);
        assert_eq!(
            service
                .iter()
                .filter(|line| line.contains("LAMP_UPLOAD_TO_AGENT"))
                .count(),
            usize::from(needs.is_some()),
            "{unit}"
        );
        let Some(needs) = needs else {
            continue;
        };
        for line in ["Environment=LAMP_UPLOAD_TO_AGENT=on"].iter().chain(needs) {
            assert_eq!(
                service.iter().filter(|set| **set == *line).count(),
                1,
                "{unit} lacks {line}"
            );
        }
    }
    for (unit, _) in readers {
        assert!(
            install::PRODUCT.iter().any(|(name, _)| *name == unit),
            "{unit} is not a product unit"
        );
    }
}

/// Handed tasks kept as the owner's linked records (#8135,
/// `LAMP_SERVICE_RECORDS_TASKS`): on in the product only in lamp-voice, the
/// second route's worker its one reader, once, and beside
/// `LAMP_SERVICE_RECORDS`, without which it does nothing (Twelve's P3 on
/// #8135). A later edit that drops the parent, or sets the child in another
/// unit, fails here.
#[test]
fn the_product_keeps_handed_tasks_only_beside_the_service_records() {
    const CHILD: &str = "LAMP_SERVICE_RECORDS_TASKS";
    const PARENT: &str = "Environment=LAMP_SERVICE_RECORDS=on";
    let mut seen = 0;
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let child = service.iter().filter(|line| line.contains(CHILD)).count();
        if *unit != "lamp-voice.service" {
            assert_eq!(child, 0, "{unit} sets {CHILD}");
            continue;
        }
        seen += 1;
        assert_eq!(
            service
                .iter()
                .filter(|line| **line == "Environment=LAMP_SERVICE_RECORDS_TASKS=on")
                .count(),
            1,
            "{unit} sets {CHILD}=on once"
        );
        assert_eq!(child, 1, "{unit} names {CHILD} on one line only");
        // The parent set once, and on: a later `=off` would leave the child
        // doing nothing (Twelve's nit on #8564).
        let parents: Vec<&&str> = service
            .iter()
            .filter(|line| line.starts_with("Environment=LAMP_SERVICE_RECORDS="))
            .collect();
        assert_eq!(
            parents,
            [&PARENT],
            "{unit} sets {CHILD} without {PARENT}, once"
        );
    }
    assert_eq!(seen, 1, "lamp-voice.service is a product unit");
}

/// A paired computer's daily notes count kept as the owner's linked record
/// (`LAMP_SERVICE_RECORDS_SDK`, C157, #7574; the owner's call of 27 Nov): on
/// in the product only in lamp-voice, whose second route's worker is its one
/// reader, set once and exactly `on`, beside `LAMP_SERVICE_RECORDS=on`
/// without which it does nothing, and with the second route the voice's.
#[test]
fn the_product_counts_an_app_paired_computers_notes_beside_the_service_records() {
    const CHILD: &str = "LAMP_SERVICE_RECORDS_SDK";
    const LINE: &str = "Environment=LAMP_SERVICE_RECORDS_SDK=on";
    const PARENT: &str = "Environment=LAMP_SERVICE_RECORDS=on";
    let mut seen = 0;
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let child: Vec<&&str> = service.iter().filter(|line| line.contains(CHILD)).collect();
        if *unit != "lamp-voice.service" {
            assert!(child.is_empty(), "{unit} sets {CHILD}");
            continue;
        }
        seen += 1;
        assert_eq!(child, [&LINE], "{unit} sets {LINE} once, and only it");
        let parents: Vec<&&str> = service
            .iter()
            .filter(|line| line.starts_with("Environment=LAMP_SERVICE_RECORDS="))
            .collect();
        assert_eq!(
            parents,
            [&PARENT],
            "{unit} sets {CHILD} without {PARENT}, once"
        );
        assert!(
            service.contains(&"Environment=LAMP_VOICE_ROUTE=second"),
            "{unit} sets {CHILD} off the second route"
        );
    }
    assert_eq!(seen, 1, "lamp-voice.service is a product unit");
}

/// The skills page loads skills as lamp-skills does (16 Nov, lamp build
/// 13329: a connector skill lamp-skills ran was listed "Doesn't load:
/// grants: \"gmail-read\" is not a grant"). `lamp-cloud` answers
/// `skills.list` with `lamp_skills::load_each` in its own process, and the
/// loader reads these switches from that process: a `do.task`'s connector
/// grants (`task::grants_of`), a made skill's own code and an uploaded
/// agent skill (`task::origin_refuses`), a write step, a made skill's
/// lamp-written limits left out (`shed_made_manners`) and a skill's
/// `[present]` values. Each is set `on` once in both units, and so is the
/// network grant (`LAMP_TASK_NET`, read by `grants_of` too, #7200).
#[test]
fn the_skills_page_loads_skills_with_lamp_skills_own_switches() {
    let loading = [
        lamp_skills::task::AGENT_SERVICES_ENVIRONMENT,
        lamp_skills::task::MADE_ENVIRONMENT,
        lamp_skills::service_write::ENVIRONMENT,
        lamp_voice::made_skill::LOOSE_ENVIRONMENT,
        lamp_voice::upload_agent::ENVIRONMENT,
        lamp_skills::PRESENT_ENVIRONMENT,
        lamp_voice::made_skill::ASKS_ENVIRONMENT,
    ];
    assert_eq!(
        loading,
        [
            "LAMP_AGENT_SERVICES",
            "LAMP_MADE_SCRIPTS",
            "LAMP_SKILL_WRITES",
            "LAMP_MADE_SKILL_LOOSE",
            "LAMP_UPLOAD_TO_AGENT",
            "LAMP_NUDGES_PRESENT",
            "LAMP_MADE_SKILL_ASKS",
        ]
    );
    let service = |name: &str| {
        let (_, text) = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("{name} is not a product unit"));
        section(text, "Service")
    };
    for unit in ["lamp-skills.service", "lamp-cloud.service"] {
        let lines = service(unit);
        for name in loading {
            let switch = format!("Environment={name}=on");
            assert_eq!(
                lines.iter().filter(|line| **line == switch).count(),
                1,
                "{unit} lacks {switch}"
            );
        }
        let net = lamp_voice::skill_task_yes::NET_ENVIRONMENT;
        assert_eq!(
            lines
                .iter()
                .filter(|line| **line == format!("Environment={net}=on"))
                .count(),
            1,
            "{unit} lacks {net}"
        );
    }
}

/// Skills' runs wait late in a busy day so the voice keeps half of it (#7342,
/// the first builder's DEFAULT-ON on #7814): `LAMP_SKILL_RUNS_VOICE_SHARE=on`
/// once in the two units whose part reads it, alike, and named by no other
/// product unit: `lamp-skills` (the bound, `relay_share::share`, where `on`
/// is half the day) and `lamp-cloud` (its model forwarder keeps the reading).
#[test]
fn the_product_keeps_half_the_day_for_the_voice_alike_in_its_two_units() {
    let name = lamp_skills::relay_share::SWITCH;
    assert_eq!(name, "LAMP_SKILL_RUNS_VOICE_SHARE");
    assert_eq!(
        lamp_skills::relay_share::share_from(Some("on")),
        Some(0.5),
        "`on` keeps half the day"
    );
    let switch = format!("Environment={name}=on");
    let readers = ["lamp-skills.service", "lamp-cloud.service"];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service.iter().filter(|line| **line == switch).count();
        let mentioned = service.iter().filter(|line| line.contains(name)).count();
        assert_eq!(on, usize::from(readers.contains(unit)), "{unit}");
        assert_eq!(mentioned, on, "{unit} names {name}");
    }
    for reader in readers {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == reader),
            "{reader} is not a product unit"
        );
    }
}

/// A skill's task reaches the public web on 80 and 443 with its owner's
/// spoken yes (#7200, the first builder's three checks): `LAMP_TASK_NET=on`
/// once in the six units whose part reads it, and no other product unit
/// names it: `lamp-tasks` (the run's egress socket, `skill_task::NET_SWITCH`),
/// `lamp-skills` and its manage helper (`net` loaded as a task grant and
/// said back), `lamp-control` (`net` kept in the owner's yes, never in a
/// token), `lamp-voice` (`skill_task_yes::NET_ENVIRONMENT`, said back and
/// asked) and `lamp-cloud` (the skills page loads with lamp-skills' loader).
#[test]
fn the_product_lets_a_skills_task_reach_the_public_web() {
    let name = lamp_voice::skill_task_yes::NET_ENVIRONMENT;
    assert_eq!(name, "LAMP_TASK_NET");
    let switch = format!("Environment={name}=on");
    let readers = [
        "lamp-tasks.service",
        "lamp-skills.service",
        "lamp-skills-manage@.service",
        "lamp-control.service",
        "lamp-voice.service",
        "lamp-cloud.service",
    ];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service.iter().filter(|line| **line == switch).count();
        let mentioned = text
            .lines()
            .filter(|line| line.contains(&format!("{name}=")))
            .count();
        assert_eq!(on, usize::from(readers.contains(unit)), "{unit}");
        assert_eq!(mentioned, on, "{unit} names {name}");
    }
    for reader in readers {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == reader),
            "{reader} is not a product unit"
        );
    }
}

/// A skill the owner asks for by voice at night is told within its run
/// (#7180; lamp-9adf, 16 Nov 02:28: its answer waited behind quiet hours and
/// was skipped): `LAMP_TOLD_WHEN_ASKED` on, once, in the two units whose part
/// reads it (lamp-skills' told answer, lamp-voice's second route and say
/// service), each beside the skill task switch it rides on, and in no other.
#[test]
fn the_product_tells_a_skill_asked_for_by_voice_in_quiet_hours() {
    let readers = ["lamp-skills.service", "lamp-voice.service"];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let wanted = usize::from(readers.contains(unit));
        assert_eq!(
            service
                .iter()
                .filter(|line| line.contains("LAMP_TOLD_WHEN_ASKED"))
                .count(),
            wanted,
            "{unit}"
        );
        if wanted == 0 {
            continue;
        }
        for line in [
            "Environment=LAMP_TOLD_WHEN_ASKED=on",
            "Environment=LAMP_SKILL_TASKS=on",
        ] {
            assert_eq!(
                service.iter().filter(|set| **set == line).count(),
                1,
                "{unit} lacks {line}"
            );
        }
    }
    for unit in readers {
        assert!(
            install::PRODUCT.iter().any(|(name, _)| *name == unit),
            "{unit} is not a product unit"
        );
    }
}

/// A gateway agent's (OpenClaw's) run granted `net` (#7742): its own
/// egress socket, relayed in its skill-start fence alone, with
/// `LAMP_TASK_NET_GATEWAY=on` once in the three units whose part reads it,
/// beside `LAMP_TASK_NET`, and in no other: `lamp-tasks` (the run's way
/// out, `skill_task::GATEWAY_NET_SWITCH`), `lamp-voice` (a make on
/// OpenClaw may write its own code granted `net`) and
/// `lamp-skills-manage@` (that code put on after the owner's yes).
#[test]
fn the_product_lets_a_gateway_agents_task_reach_the_public_web() {
    let name = lamp_voice::skill_task_yes::GATEWAY_NET_ENVIRONMENT;
    assert_eq!(name, "LAMP_TASK_NET_GATEWAY");
    let switch = format!("Environment={name}=on");
    let net = format!(
        "Environment={}=on",
        lamp_voice::skill_task_yes::NET_ENVIRONMENT
    );
    let readers = [
        "lamp-tasks.service",
        "lamp-voice.service",
        "lamp-skills-manage@.service",
    ];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service.iter().filter(|line| **line == switch).count();
        let mentioned = text.lines().filter(|line| line.contains(name)).count();
        assert_eq!(on, usize::from(readers.contains(unit)), "{unit}");
        assert_eq!(mentioned, on, "{unit} names {name}");
        if on == 1 {
            assert!(service.contains(&net.as_str()), "{unit} lacks {net}");
        }
    }
}

/// A skill's read whose service isn't linked says once where to link it
/// (#5518; the bundled Morning mail, Morning agenda and Tomorrow's plan
/// otherwise say nothing, every day): `LAMP_SKILL_LINK_NOTE` on, once, in
/// lamp-skills alone, the one unit whose part reads it, beside
/// `LAMP_SKILL_READS` and with the `--state-dir` it keeps its note in.
#[test]
fn the_product_tells_once_that_a_skills_read_service_is_not_linked() {
    let reader = "lamp-skills.service";
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let wanted = usize::from(*unit == reader);
        assert_eq!(
            service
                .iter()
                .filter(|line| line.contains("LAMP_SKILL_LINK_NOTE"))
                .count(),
            wanted,
            "{unit}"
        );
        if wanted == 0 {
            continue;
        }
        for line in [
            "Environment=LAMP_SKILL_LINK_NOTE=on",
            "Environment=LAMP_SKILL_READS=on",
        ] {
            assert_eq!(
                service.iter().filter(|set| **set == line).count(),
                1,
                "{unit} lacks {line}"
            );
        }
        assert!(
            service
                .iter()
                .any(|line| line.starts_with("ExecStart=") && line.contains(" --state-dir ")),
            "{unit} runs without --state-dir"
        );
    }
    assert!(
        install::PRODUCT.iter().any(|(name, _)| *name == reader),
        "{reader} is not a product unit"
    );
}

/// An uploaded skill's keys go in through the app and reach only its run
/// (#6686, the first builder's ruling, 12 Nov 19:44 on #6059):
/// `LAMP_SKILL_SECRETS=on` in the four units that read it, each once, and
/// no other product unit names it: `lamp-services` (root's store, its two
/// doors), `lamp-cloud` (the app's three kinds, with `LAMP_CLOUD` and the
/// services' admin socket), `lamp-voice` (an agent skill's tool, never a
/// key by voice) and `lamp-tasks` (a run's keys file, read once), each
/// beside the parts it rides.
#[test]
fn the_product_takes_a_skills_keys_in_the_app() {
    let name = "LAMP_SKILL_SECRETS";
    let switch = format!("Environment={name}=on");
    let owners: [(&str, &[&str]); 4] = [
        (
            "lamp-services.service",
            &[
                "Environment=LAMP_SERVICES=on",
                "Environment=LAMP_SKILL_TASKS=on",
            ],
        ),
        (
            "lamp-cloud.service",
            &[
                "Environment=LAMP_CLOUD=on",
                "Environment=LAMP_SERVICES=on",
                "Environment=LAMP_SKILL_UPLOAD=on",
            ],
        ),
        (
            "lamp-voice.service",
            &[
                "Environment=LAMP_SKILL_UPLOAD=on",
                "Environment=LAMP_SKILL_TASKS=on",
            ],
        ),
        ("lamp-tasks.service", &["Environment=LAMP_SKILL_TASKS=on"]),
    ];
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let beside = owners.iter().find(|(owner, _)| owner == unit);
        let on = service.iter().filter(|line| **line == switch).count();
        let mentioned = service.iter().filter(|line| line.contains(name)).count();
        assert_eq!(on, usize::from(beside.is_some()), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
        for line in beside.map_or(&[][..], |(_, lines)| lines) {
            assert!(service.contains(line), "{unit} lacks {line}");
        }
    }
    for (owner, _) in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner}"
        );
    }
}

/// A stop always gets its one line (#4710: on lamp-06c1 on 30 Oct a stop
/// left the lamp quiet mid-story), and a cut-in with no words gets its
/// question (the memory owner's call, 4 Nov; the lamp's own echo can still
/// be asked, 7 of 15 stories on lamp-06c1, 3 Nov, #4938).
#[test]
fn the_product_answers_a_stop_and_asks_after_a_wordless_cut_in() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_SPOKEN_STOP_ENDS=on"),
        "the voice lacks LAMP_SPOKEN_STOP_ENDS"
    );
    // The stop words asked for as key terms (#5111, the first builder's call
    // on #1711, 8 Nov): on lamp-52e6 the stop line went from 3/8 to 6/8.
    assert!(
        service.contains(&"Environment=LAMP_STOP_WORDS_KEYTERM=on"),
        "the voice lacks LAMP_STOP_WORDS_KEYTERM"
    );
    assert!(
        service.contains(&"Environment=LAMP_CUT_IN_WORDLESS_ASKS=on"),
        "the voice lacks LAMP_CUT_IN_WORDLESS_ASKS"
    );
    // On in the product (#7413): a busy room's wordless cut goes on from the
    // sentence it cut.
    assert!(
        service.contains(&"Environment=LAMP_CUT_IN_WORDLESS_RESUMES=on"),
        "the voice lacks LAMP_CUT_IN_WORDLESS_RESUMES"
    );
}

/// The wellbeing nudges at a present spacing and Comfort break
/// (`LAMP_NUDGES_PRESENT`, #5207): water after 30 minutes and each 30 after,
/// Comfort break on, after 60 (the owner, 27 Nov). Each process that loads the
/// skills folder reads it, so all three units set it together; set only in
/// `lamp-skills`, Comfort break would speak while the app lists it off.
#[test]
fn the_product_loads_the_skills_present_values_in_all_three_units() {
    for name in [
        "lamp-skills.service",
        "lamp-skills-manage@.service",
        "lamp-cloud.service",
    ] {
        let unit = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1;
        assert!(
            section(unit, "Service").contains(&"Environment=LAMP_NUDGES_PRESENT=on"),
            "{name} lacks LAMP_NUDGES_PRESENT"
        );
    }
}

/// A skill asked about by voice is answered from the lamp's own records
/// (`LAMP_SKILL_STATE_TOLD`, #7335), and with it the voice tells a skill on
/// by its `[present]` spacing as lamp-skills runs it (`LAMP_NUDGES_PRESENT`,
/// #5207): both `on`, once each, in lamp-voice, the only part of the voice
/// that reads them (Twelve's P2 on #7364).
#[test]
fn the_voice_tells_a_skills_state_and_its_present_spacing() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for name in [
        lamp_voice::skill_about::ENVIRONMENT,
        lamp_voice::skill_about::PRESENT_ENVIRONMENT,
    ] {
        let line = format!("Environment={name}=on");
        assert_eq!(
            service.iter().filter(|set| **set == line).count(),
            1,
            "the voice sets {line} once"
        );
    }
    assert_eq!(
        [
            lamp_voice::skill_about::ENVIRONMENT,
            lamp_voice::skill_about::PRESENT_ENVIRONMENT,
        ],
        ["LAMP_SKILL_STATE_TOLD", "LAMP_NUDGES_PRESENT"]
    );
}

/// A skill the person made is turned off and back on by voice, never
/// removed for it (`LAMP_MADE_SKILL_OFF_SAID`, #7445): on lamp-9adf, 17 Nov
/// 18:11, with it off in every unit, "turn off the mail count skill" was
/// asked "Remove mail count?". `on`, once, in lamp-voice, the only part
/// that reads it.
#[test]
fn the_voice_turns_a_made_skill_off_never_removing_it() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    let line = format!(
        "Environment={}=on",
        lamp_voice::made_skill::OFF_SAID_ENVIRONMENT
    );
    assert_eq!(
        service.iter().filter(|set| **set == line).count(),
        1,
        "the voice sets {line} once"
    );
    assert_eq!(
        lamp_voice::made_skill::OFF_SAID_ENVIRONMENT,
        "LAMP_MADE_SKILL_OFF_SAID"
    );
}

/// Each second-route turn is told the light as `light/state` says it now
/// (`LAMP_LIGHT_TOLD`): on lamp-52e6 at 9928 (4 Nov), "what colour is the
/// light?" was answered "White" three times while the light was warm at
/// level 1, the voice having no way to read it.
#[test]
fn the_product_tells_each_turn_the_light() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_LIGHT_TOLD=on"),
        "the voice lacks LAMP_LIGHT_TOLD"
    );
}

/// A reply claiming a light, volume or timer action no call made is never
/// said as it is (`LAMP_ACTION_CLAIM_CHECKED`, #5215): on lamp-52e6 at 9928
/// (4 Nov) "Lamp, set a timer to one minute." got "Timer set. It rings at
/// 9:39 am." and no call, and earlier "Louder.", "Brighter." and "Cooler."
/// came with none.
#[test]
fn the_product_never_says_an_action_no_call_made() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_ACTION_CLAIM_CHECKED=on"),
        "the voice lacks LAMP_ACTION_CLAIM_CHECKED"
    );
}

/// A reply saying a made skill was removed, turned off or on, with no call
/// that did it, is asked again, never said (`LAMP_SKILL_CLAIM_CHECKED`,
/// #7730): on lamp-9adf a false "Space facts is off." came with no call.
/// `on` once in `lamp-voice.service`, the one unit that reads it (passed to
/// its second worker alone), and no other product unit names it.
#[test]
fn the_product_never_says_a_made_skill_change_no_call_made() {
    let owner = "lamp-voice.service";
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|line| **line == "Environment=LAMP_SKILL_CLAIM_CHECKED=on")
            .count();
        let mentioned = text
            .lines()
            .filter(|line| !line.starts_with('#') && line.contains("LAMP_SKILL_CLAIM_CHECKED"))
            .count();
        assert_eq!(on, usize::from(*unit == owner), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
    }
    assert!(install::PRODUCT.iter().any(|(unit, _)| *unit == owner));
}

/// A live figure (a price, a rate, a score, the weather) said with no
/// lookup in its turn is asked again with the lookup required, never said
/// as it is (`LAMP_LIVE_FACT_CHECKED`, #7605, #7719): on lamp-9adf "what is
/// the gold price today?" got "around $4,050 an ounce" with no search.
/// `on` once in `lamp-voice.service`, the one unit that reads it (passed to
/// its second worker alone), and no other product unit names it.
#[test]
fn the_product_never_gives_a_live_figure_it_did_not_look_up() {
    let owner = "lamp-voice.service";
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|line| **line == "Environment=LAMP_LIVE_FACT_CHECKED=on")
            .count();
        let mentioned = text
            .lines()
            .filter(|line| !line.starts_with('#') && line.contains("LAMP_LIVE_FACT_CHECKED"))
            .count();
        assert_eq!(on, usize::from(*unit == owner), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
    }
    assert!(install::PRODUCT.iter().any(|(unit, _)| *unit == owner));
}

/// A line that is only an installed skill's name said plainly ("photo
/// booth", "run photo booth") calls that skill in code as round 1
/// (`LAMP_SKILL_NAMED`, #6772, #6782): on lamp-52e6 at 12587 (13 Nov)
/// "photo booth" was answered "I don't have a camera" over the photo-booth
/// skill it was offered, with no call. On in lamp-voice alone, once, whose
/// second route's worker reads it, and named by no other product unit.
#[test]
fn the_product_runs_a_skill_named_plainly() {
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service
            .iter()
            .filter(|line| **line == "Environment=LAMP_SKILL_NAMED=on")
            .count();
        let mentioned = text
            .lines()
            .filter(|line| !line.starts_with('#') && line.contains("LAMP_SKILL_NAMED"))
            .count();
        assert_eq!(on, usize::from(*unit == "lamp-voice.service"), "{unit}");
        assert_eq!(mentioned, on, "{unit}");
    }
}

/// A thing the person already keeps, said again, is that kept thing, not a
/// second one (`LAMP_MEMORY_REMEMBER_ONCE`, #2176): on lamp-06c1 on 28 Oct
/// the product unit, without it, kept "the meeting room is called orange"
/// twice (Friday's run on #3504).
#[test]
fn the_product_keeps_a_repeated_thing_once() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_MEMORY_DAYS=on",
        "Environment=LAMP_MEMORY_REMEMBER_ONCE=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A known person's own turn is told their name on the second route
/// (`LAMP_SECOND_FACE_NAME`, #2539), only beside the switches that bind a
/// turn to the face seen speaking it: without them a silent face in view
/// would name an off-camera caller (reviewer-two on #3371).
#[test]
fn the_product_names_a_known_face_only_on_its_own_seen_line() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_SECOND_FACE_NAME=on",
        "Environment=LAMP_PERSON_SCOPE_SEEN=on",
        "Environment=LAMP_SECOND_SPEAKING_FACE=on",
        "Environment=LAMP_SECOND_SCOPED_CONTEXT=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// Within a conversation going on, a known person's line no face was seen
/// speaking stays theirs to be told from (`LAMP_CONVERSATION_CARRIES`, #4339),
/// beside the scope by sight it acts with: on lamp-3e83 on 29 Oct one such
/// line dropped to the room's and the lamp asked its question again.
#[test]
fn the_product_carries_a_conversation_through_an_unseen_line() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_PERSON_SCOPE_SEEN=on",
        "Environment=LAMP_CONVERSATION_CARRIES=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A carried line's keep waits for that person's seen yes
/// (`LAMP_CONVERSATION_CARRIED_SAVES`, #4339, approved 30 Oct; #4508),
/// beside the carry and the scope by sight it acts with: "we booked the Pine
/// Hill Hotel" said with the face slipped was lost ("I can't save that just
/// now").
#[test]
fn the_product_saves_a_carried_line_into_its_conversation() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_PERSON_SCOPE_SEEN=on",
        "Environment=LAMP_CONVERSATION_CARRIES=on",
        "Environment=LAMP_CONVERSATION_CARRIED_SAVES=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A silent face doesn't count against a carry
/// (`LAMP_CONVERSATION_CARRIES_PAST_SILENT`, #4339): on lamp-3e83 on 30 Oct the
/// known face was in all 30 looks of a line and alone in none, so 4 lines
/// carried while one conversation split in two.
#[test]
fn the_product_carries_a_conversation_past_a_silent_face() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_PERSON_SCOPE_SEEN=on",
        "Environment=LAMP_CONVERSATION_CARRIES=on",
        "Environment=LAMP_JOIN_CUT_WORDS=on",
        "Environment=LAMP_CONVERSATION_CARRIES_PAST_SILENT=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A carried line keeps the person's memory conversation going
/// (`LAMP_CARRIED_LINES_KEEP_TALK`), beside the carry it acts with: on
/// lamp-06c1 on 5 Nov about 97 s of carried lines let the writer's
/// conversation idle out mid-talk and its earlier piece was dropped.
#[test]
fn the_product_keeps_a_talk_going_through_carried_lines() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_CONVERSATION_CARRIES=on",
        "Environment=LAMP_CARRIED_LINES_KEEP_TALK=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// The lamp's name at a line's start is dated from the line's usual start,
/// not the soft start's lead (`LAMP_NAME_START_USUAL`, #4226), which only
/// matters with soft starts on: #5234's 3+3 on lamp-c0a4 (4 Nov) held no
/// "Lamp, …" for a late name in 6 rounds, answered 3/3 on and 2/3 off.
#[test]
fn the_product_dates_the_name_from_a_lines_usual_start() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_NAME_START_USUAL=on",
        "Environment=LAMP_SOFT_START=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// An answer cut by a line or a stop is kept as the words that were played
/// (`LAMP_SAID_AS_HEARD`, #4547), beside the cut-in note that tells a later
/// "go on" where it stopped (`LAMP_CUT_IN_TOLD`): probe-cut-in on lamp-06c1
/// on 30 Oct took resume from 19/20 to 20/20, and two played demos picked up
/// from the cut 2 of 2.
#[test]
fn the_product_keeps_a_cut_answer_as_heard() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_CUT_IN_TOLD=on",
        "Environment=LAMP_SAID_AS_HEARD=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A stop that commits a turn gets the stop line, never the model
/// (`LAMP_SPOKEN_STOP_ENDS`). The stop words heard while the lamp speaks
/// (`LAMP_STOP_WORDS=heard-always`, #5032, #5905) stay off in the product:
/// turning them on waits for the stop keyword spotted by lamp-name's on-mic
/// model (the first builder's ruling on #5905, 15 November). The unit keeps
/// the line parked, commented out.
#[test]
fn the_product_answers_a_stop_and_leaves_its_stop_words_off() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_SPOKEN_STOP_ENDS=on"),
        "the voice lacks LAMP_SPOKEN_STOP_ENDS"
    );
    assert!(
        !service
            .iter()
            .any(|line| line.starts_with("Environment=LAMP_STOP_WORDS=")),
        "the product sets LAMP_STOP_WORDS (#5905: off until the stop keyword)"
    );
    assert!(voice.contains("PARKED (#5905)"), "the parked line is gone");
}

/// A person's turn is also told the room's lines of the same conversation
/// (`LAMP_CONVERSATION_ROOM_LINES_TOLD`, #4339): on lamp-3e83 on 30 Oct a
/// search answered in the room's thread was unknown to the person's next
/// turn.
#[test]
fn the_product_tells_a_person_the_rooms_lines_of_their_conversation() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_PERSON_SCOPE_SEEN=on",
        "Environment=LAMP_CONVERSATION_ROOM_LINES_TOLD=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A known person's turn is also told the lines the lamp began itself, a
/// nudge, a reminder, task news (`LAMP_CONVERSATION_LAMP_LINES_TOLD`, #9364):
/// on 2 Dec a posture nudge, then "what did you just say?" found nothing.
/// On exactly once in the voice's unit.
#[test]
fn the_product_tells_a_person_the_lines_the_lamp_began() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    let lines: Vec<_> = service
        .into_iter()
        .filter(|line| line.starts_with("Environment=LAMP_CONVERSATION_LAMP_LINES_TOLD="))
        .collect();
    assert_eq!(
        lines,
        ["Environment=LAMP_CONVERSATION_LAMP_LINES_TOLD=on"],
        "the voice's unit has LAMP_CONVERSATION_LAMP_LINES_TOLD=on exactly once"
    );
}

/// Each spoken turn is told what memory holds that may fit its words
/// (`LAMP_SECOND_MEMORY_HITS`), on by the memory owner's call of 4 Nov,
/// who accepted reviewer-two's off-camera risk (#3371): scoped first to the
/// face seen speaking the line, the known face in view only with no face
/// seen speaking it. Beside the Days memory and the second route it needs,
/// and the scoped context and sight that order its scope.
#[test]
fn the_product_tells_each_turn_its_memory_hits_scoped_by_the_face_seen_speaking() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_SECOND_MEMORY_HITS=on",
        "Environment=LAMP_MEMORY_DAYS=on",
        "Environment=LAMP_VOICE_ROUTE=second",
        "Environment=LAMP_MEMORY_SOCKET=/run/lampos-memory/memory.sock",
        "Environment=LAMP_SECOND_SCOPED_CONTEXT=on",
        "Environment=LAMP_SECOND_SPEAKING_FACE=on",
        "Environment=LAMP_PERSON_SCOPE_SEEN=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A known person's keep on a line no face was seen speaking is theirs when
/// their own known face was the one face in view and no other voice was
/// heard (`LAMP_PERSON_SCOPE_ONE_FACE`, the launch testers' item 1 on
/// #3997): on lamp-220c on 30 Oct the owner's face was in 17 looks, read
/// speaking in none, and their own memory stayed empty. Its reads stay the
/// room's: a guest off camera reads the same (reviewer-three's P1 on #4584).
/// Beside the scope by sight it acts with, and the line rooms that record
/// another voice.
#[test]
fn the_product_keeps_a_keep_theirs_with_one_known_face_in_view() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_PERSON_SCOPE_SEEN=on",
        "Environment=LAMP_PERSON_SCOPE_ONE_FACE=on",
        "Environment=LAMP_JOIN_CUT_WORDS=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A one-face line's reminder reads are its person's own and the room's
/// (`LAMP_ONE_FACE_REMINDERS`): on lamp-29e7 on 3 Nov the person's face was
/// alone in 17 of 17 looks, read speaking in 0, and "What reminders do I
/// have?" left out their own. The memory owner's call, 4 Nov, risk
/// accepted. Beside the one-face keep it acts with.
#[test]
fn the_product_lets_a_one_face_line_hear_its_persons_reminders() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_ONE_FACE_REMINDERS=on",
        "Environment=LAMP_PERSON_SCOPE_ONE_FACE=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A line narrowed to the room for want of a face seen speaking it is still
/// told the person's name, only that, when their own known face was the one
/// face in view and no other voice was heard (`LAMP_SECOND_NAME_ONE_FACE`):
/// on lamp-06c1 on 5 Nov the test face alone in 11 of 11 looks, read still
/// in 6, had no name. The memory owner's call, 5 Nov ("the 'talking'
/// detection is not trustable"), the risk accepted for the memory hits.
/// Beside the sight scoping and the one-face rule it acts with.
#[test]
fn the_product_names_a_lone_known_face_by_the_one_face_count() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_SECOND_NAME_ONE_FACE=on",
        "Environment=LAMP_PERSON_SCOPE_SEEN=on",
        "Environment=LAMP_PERSON_SCOPE_ONE_FACE=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A quiet keep counts as a known person's own when their face is the only
/// face in view, or the line is carried in their conversation, without the
/// mouth seen (`LAMP_KEEP_QUIETLY_ONE_FACE`): the memory owner's call, 17
/// Nov, "skip the mouth gate for memory". Beside the quiet keep it widens.
#[test]
fn the_product_keeps_quietly_for_a_lone_known_face() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_KEEP_QUIETLY=on",
        "Environment=LAMP_KEEP_QUIETLY_ONE_FACE=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// The lamp is a private room between it and its owner, with no ownership
/// check (`LAMP_PRIVATE_ROOM`, the owner's call on 6 Nov).
#[test]
fn the_product_is_a_private_room_with_its_owner() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    assert!(
        section(voice, "Service").contains(&"Environment=LAMP_PRIVATE_ROOM=on"),
        "the voice lacks LAMP_PRIVATE_ROOM"
    );
}

/// The private room reaches a made skill's read too: `lamp-skills` judges
/// its gate itself, so without the switch there it would still ask for the
/// owner's known face alone.
#[test]
fn a_made_skills_read_is_in_the_private_room_too() {
    let skills = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-skills.service")
        .unwrap()
        .1;
    assert!(
        section(skills, "Service").contains(&"Environment=LAMP_PRIVATE_ROOM=on"),
        "lamp-skills lacks LAMP_PRIVATE_ROOM"
    );
}

/// Only faces of people at the desk count as people at the lamp
/// (`LAMP_FACES_AT_DESK_ONLY`): on lamp-a0ae on 2 Nov tiny, unsure faces
/// beside the owner held their name back on 51 of 79 turns as "more than one
/// face in view". Beside the name by default and the one-face keep it
/// acts on.
#[test]
fn the_product_counts_only_faces_at_the_desk() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_FACES_AT_DESK_ONLY=on",
        "Environment=LAMP_PERSON_NAME_BY_DEFAULT=on",
        "Environment=LAMP_PERSON_SCOPE_ONE_FACE=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A long conversation keeps its rules and score past the thread's view
/// (`LAMP_CONVERSATION_SUMMARY`, #1693's long-conversation plan, step 3): on
/// lamp-06c1 on 29 Oct, 11 exchanges after a quiz's rules the lamp said
/// there was no quiz.
#[test]
fn the_product_summarises_a_long_conversation() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_CONVERSATION_SUMMARY=on"),
        "the voice lacks LAMP_CONVERSATION_SUMMARY=on"
    );
}

/// Each recent exchange is told to the model once (#6218's history side,
/// C131): the owner's yes on 16 Nov. `LAMP_HISTORY_SAID_ONCE` leaves the
/// history's exchanges out of the thread text, and `LAMP_HISTORY_AFTER_NOTE`
/// those a stored running note holds out of both, which needs the summary.
#[test]
fn the_product_tells_each_exchange_once() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_HISTORY_SAID_ONCE=on",
        "Environment=LAMP_HISTORY_AFTER_NOTE=on",
        "Environment=LAMP_CONVERSATION_SUMMARY=on",
        "Environment=LAMP_VOICE_ROUTE=second",
    ] {
        assert_eq!(
            service.iter().filter(|set| **set == line).count(),
            1,
            "the voice lacks {line}"
        );
    }
}

/// The privacy slide is the lamp's sleep and wake in the product (#5182, the
/// lead's yes on 6 Nov): with the restart guard's own switch beside it, so a
/// slide closed after a fault lays the lamp down too.
#[test]
fn the_product_sleeps_and_wakes_with_the_privacy_slide() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_SLIDE_WAKES=on",
        "Environment=LAMP_RESTORED_MUTE=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// Tastes first in the session note (`LAMP_MEMORY_PROFILE`) and a maybe or a
/// plan marked (`LAMP_MEMORY_STRENGTH`), two of Tiers' ideas in Days, are on
/// in the product (the memory owner's call on 5 Nov, off for the candidate on
/// 6 Nov, #5464, and back on after their played checks on lamp-06c1 on 6 Nov,
/// #5331 and #5503). A newer correction first (`LAMP_MEMORY_NEWER_FIRST`)
/// stays off: with REPLACES and KEEP_QUIETLY on, a played correction is
/// replaced or kept alone, so it is not reachable as played. Each sends its
/// field only with Days on.
#[test]
fn the_product_keeps_tastes_first_marks_maybes_and_leaves_newer_first_off() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_MEMORY_STRENGTH=on",
        "Environment=LAMP_MEMORY_PROFILE=on",
        "Environment=LAMP_MEMORY_DAYS=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
    assert!(
        !service
            .iter()
            .any(|line| line.contains("LAMP_MEMORY_NEWER_FIRST")),
        "the voice sets LAMP_MEMORY_NEWER_FIRST"
    );
}

/// A known person's rich session note (`LAMP_MEMORY_NOTE_RICH`, #9389) is on
/// in the product, Leo's call on 3 Dec; it acts only with Days memory on.
/// Its cap (`LAMP_MEMORY_NOTE_BYTES`) is left unset, its default, until a
/// lamp row's numbers pick one.
#[test]
fn the_product_tells_a_known_person_their_rich_note() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_MEMORY_NOTE_RICH=on",
        "Environment=LAMP_MEMORY_DAYS=on",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
    assert!(
        !service
            .iter()
            .any(|line| line.contains("LAMP_MEMORY_NOTE_BYTES")),
        "the voice sets LAMP_MEMORY_NOTE_BYTES"
    );
}

/// A turn's own search is fused (`LAMP_MEMORY_HITS_MEANING`, #9771) and its
/// lines only meaning found are told in free places
/// (`LAMP_MEMORY_TOLD_MEANING`, #9388): each set `=on` exactly once in the
/// voice's unit and named by no other product unit.
#[test]
fn the_product_voice_unit_tells_lines_only_meaning_found() {
    for switch in ["LAMP_MEMORY_HITS_MEANING", "LAMP_MEMORY_TOLD_MEANING"] {
        let line = format!("Environment={switch}=on");
        for (unit, text) in install::PRODUCT {
            let on = section(text, "Service")
                .iter()
                .filter(|set| **set == line)
                .count();
            let mentioned = text
                .lines()
                .filter(|set| !set.starts_with('#') && set.contains(&format!("{switch}=")))
                .count();
            let want = usize::from(*unit == "lamp-voice.service");
            assert_eq!(on, want, "{unit}: {line}");
            assert_eq!(mentioned, want, "{unit}: {switch}");
        }
    }
}

/// A recall ranks keyword, meaning and names together
/// (`LAMP_MEMORY_RECALL_FUSED`, #9681), and word searches by how many of the
/// question's words a line holds (`LAMP_MEMORY_RANK_MATCH_FIRST`, #9762):
/// the Lead's call on 9 Dec. Fusion is set in lamp-memory's unit, which
/// ranks, and lamp-voice's, which asks it on a recall; match count in
/// lamp-memory's alone; both read with `--memory-days`, in no other unit.
#[test]
fn the_product_ranks_a_recall_by_words_meaning_and_names() {
    let mut seen = Vec::new();
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let named = |switch: &str| -> Vec<&str> {
            service
                .iter()
                .copied()
                .filter(|line| line.contains(switch))
                .collect()
        };
        let (fused, by_match) = (
            named("LAMP_MEMORY_RECALL_FUSED"),
            named("LAMP_MEMORY_RANK_MATCH_FIRST"),
        );
        match *unit {
            "lamp-memory.service" => {
                assert_eq!(fused, ["Environment=LAMP_MEMORY_RECALL_FUSED=on"]);
                assert_eq!(by_match, ["Environment=LAMP_MEMORY_RANK_MATCH_FIRST=on"]);
                assert!(
                    service
                        .iter()
                        .any(|line| line.starts_with("ExecStart=")
                            && line.contains(" --memory-days")),
                    "the memory's ranking needs --memory-days"
                );
            }
            "lamp-voice.service" => {
                assert_eq!(fused, ["Environment=LAMP_MEMORY_RECALL_FUSED=on"]);
                assert!(
                    by_match.is_empty(),
                    "the voice sets LAMP_MEMORY_RANK_MATCH_FIRST"
                );
                assert!(service.contains(&"Environment=LAMP_MEMORY_DAYS=on"));
            }
            _ => {
                assert!(fused.is_empty() && by_match.is_empty(), "{unit} sets them");
                continue;
            }
        }
        seen.push(*unit);
    }
    seen.sort();
    assert_eq!(seen, ["lamp-memory.service", "lamp-voice.service"]);
}

/// A role a seen person gives the lamp lasts with them until they end it
/// (`LAMP_MEMORY_ROLE`, #5545): a short name kept per known face, read once
/// with their session's open, and never told as whose on a turn not placed
/// as theirs. The memory owner's call, 9 Nov. It acts only with Days memory
/// on the second route, both set beside it.
#[test]
fn the_product_keeps_a_role_a_seen_person_gives() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for line in [
        "Environment=LAMP_MEMORY_ROLE=on",
        "Environment=LAMP_MEMORY_DAYS=on",
        "Environment=LAMP_VOICE_ROUTE=second",
    ] {
        assert!(service.contains(&line), "the voice lacks {line}");
    }
}

/// A delivery ledger fenced ahead of its store is re-fenced at the voice's
/// start in the product (#5560, its played row on lamp-52e6 on 8 Nov), so a
/// lamp whose store was put back rings its new timers again.
#[test]
fn the_product_refences_a_ledger_ahead_of_its_store() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_LEDGER_REFENCE=on"),
        "the voice lacks LAMP_LEDGER_REFENCE=on"
    );
}

/// "I'm unplugging you" folds the arm first in the product (#5747, #1674):
/// Body, Expression, Skills and Voice each read `LAMP_UNPLUG`, and the fold's
/// readiness needs all four, so every one of their units sets it.
#[test]
fn the_product_folds_for_an_unplug_in_every_part_that_reads_it() {
    // #5777's P3: Skills reads the owner's language as the voice does, so
    // an owner who speaks another language is never asked for an English yes.
    let language = |name: &str| {
        let unit = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1;
        section(unit, "Service")
            .into_iter()
            .find(|line| line.starts_with("Environment=LAMP_LANGUAGE_FILE="))
            .map(str::to_owned)
    };
    assert!(language("lamp-voice.service").is_some());
    assert_eq!(
        language("lamp-skills.service"),
        language("lamp-voice.service"),
        "lamp-skills reads no owner's language"
    );
    for name in [
        "lamp-body.service",
        "lamp-expression.service",
        "lamp-skills.service",
        "lamp-voice.service",
    ] {
        let unit = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1;
        assert!(
            section(unit, "Service").contains(&"Environment=LAMP_UNPLUG=on"),
            "{name} lacks LAMP_UNPLUG=on"
        );
    }
    // #5763's P1: a running product lamp never says it may be unplugged; its
    // skills turn it off at the fold through the socket setup's helper listens on.
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1
    };
    let listens = section(unit("lamp-setup-change.socket"), "Socket")
        .into_iter()
        .find_map(|line| line.strip_prefix("ListenStream="))
        .unwrap();
    assert!(
        section(unit("lamp-skills.service"), "Service")
            .contains(&format!("Environment=LAMP_UNPLUG_OFF_SOCKET={listens}").as_str()),
        "lamp-skills does not turn the lamp off at the fold through {listens}"
    );
}

/// The energy level is on in the product (#6893, row-6893h on lamp-52e6,
/// 15 Nov, level 5 PASS): Body, Expression, Skills and Voice each read
/// `LAMP_BODY_ENERGY` (`lamp_body::energy_in`), so every one of their units
/// sets it, or a level would move the body while its nods and gestures
/// stayed at level 1.
#[test]
fn the_energy_level_is_on_in_every_product_part_that_reads_it() {
    for name in [
        "lamp-body.service",
        "lamp-expression.service",
        "lamp-skills.service",
        "lamp-voice.service",
    ] {
        let unit = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1;
        assert!(
            section(unit, "Service").contains(&"Environment=LAMP_BODY_ENERGY=on"),
            "{name} lacks LAMP_BODY_ENERGY=on"
        );
    }
}

/// A lone known face's line is told and read as theirs, and a carried line
/// recalls and keeps as its person's, never forgets (the memory owner's call,
/// switched on 10 Nov after lamp-3e83 answered its known person from the
/// room's memory).
#[test]
fn the_product_reads_a_lone_known_face_and_a_carried_line_as_theirs() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    for switch in [
        "Environment=LAMP_PERSON_SCOPE_ONE_FACE_READS=on",
        "Environment=LAMP_CONVERSATION_CARRIED_MEMORY=on",
    ] {
        assert!(service.contains(&switch), "the voice lacks {switch}");
    }
}

/// Bedtime and Morning comes on in the product with its night caps (#5753):
/// the skill installed enabled, and the output caps on in each part that
/// keeps them, Actions (the store and the mixer), Skills (its `[limits]`)
/// and the voice (the ring), so the light and volume stay under the night's
/// ceilings from 21:00 to 06:00 (#2804's nights on lamp-06c1, 22-23 Oct).
#[test]
fn the_product_runs_bedtime_and_morning_with_its_night_caps() {
    let mut lamp = Lamp::new(197, &[]);
    lamp.install().unwrap();
    let bedtime = lamp_skills::load(&lamp.on("/var/lib/lampOS/skills/bedtime-morning")).unwrap();
    assert!(bedtime.enabled, "Bedtime and Morning is installed off");
    assert!(bedtime.permissions.output_limits);
    for name in [
        "lamp-actions.service",
        "lamp-skills.service",
        "lamp-voice.service",
    ] {
        let unit = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1;
        assert!(
            section(unit, "Service").contains(&"Environment=LAMP_OUTPUT_CAPS=on"),
            "{name} lacks LAMP_OUTPUT_CAPS=on"
        );
    }
}

/// A face from the app's photo is on in the product (#5750): lamp-cloud
/// writes the app's photo into the folder made at boot, the eyes read it
/// from there, and the voice asks its person once at the lamp. Each needs
/// the others, so all three are pinned together; the eyes' speaker id
/// (`LAMP_PHOTO_SPEAKER`) stays off until the voice's yes carries one.
#[test]
fn the_product_takes_a_face_from_the_apps_photo_in_all_three_parts() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1
    };
    let cloud = section(unit("lamp-cloud.service"), "Service");
    for on in [
        "Environment=LAMP_PHOTO_FACES=on",
        "Environment=LAMP_EYES_PHOTO_DIR=/run/lampos-photos",
        "Environment=LAMP_EYES_WHO_SOCKET=/run/lampos-eyes/who.sock",
    ] {
        assert!(cloud.contains(&on), "lamp-cloud.service lacks {on}");
    }
    let voice = section(unit("lamp-voice.service"), "Service");
    assert!(voice.contains(&"Environment=LAMP_PHOTO_FACES=on"));
    assert!(voice.contains(&"Environment=LAMP_EYES_WHO_SOCKET=/run/lampos-eyes/who.sock"));
    let eyes = section(unit("lamp-eyes.service"), "Service");
    let start: Vec<&str> = eyes
        .iter()
        .filter_map(|line| line.strip_prefix("ExecStart="))
        .collect();
    assert_eq!(start.len(), 1, "{start:?}");
    let words: Vec<&str> = start[0].split_whitespace().collect();
    assert!(
        words
            .windows(2)
            .any(|pair| pair == ["--photo-dir", "/run/lampos-photos"]),
        "lamp-eyes.service lacks --photo-dir /run/lampos-photos"
    );
    assert!(
        words
            .windows(2)
            .any(|pair| pair == ["--who-socket", "/run/lampos-eyes/who.sock"])
    );
    assert!(
        !eyes
            .iter()
            .any(|line| line.starts_with("Environment=LAMP_PHOTO_SPEAKER=")),
        "lamp-eyes.service sets LAMP_PHOTO_SPEAKER"
    );
    let tmpfiles = install::TMPFILES;
    assert!(
        tmpfiles
            .lines()
            .any(|line| line.split_whitespace().collect::<Vec<_>>()
                == ["d", "/run/lampos-photos", "0700", "lampos", "lampos", "-"]),
        "lampos.conf does not make /run/lampos-photos"
    );
}

/// A first word said as a sentence of its own, written as another word, is the
/// name when lamp-name heard it near (#6078, its lamp check on lamp-52e6 on
/// 10 Nov: first "Lamp, ..." lines taken 0/5 off, 3/5 on).
#[test]
fn the_product_takes_a_misheard_name_said_as_a_sentence() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    assert!(
        service.contains(&"Environment=LAMP_NAME_AS_A_SENTENCE=on"),
        "the voice lacks LAMP_NAME_AS_A_SENTENCE=on"
    );
}

/// The eyes keep a sitting across a short restart of lamp-eyes
/// (`lamp_eyes::sitting::PATH`, docs/eyes.md, "A sitting kept across a
/// restart") in a folder the product's tmpfiles make: `lampos`'s, 0700, on
/// tmpfs, and not the eyes' runtime folder, which a restart still empties so
/// no frame outlives it.
#[test]
fn the_product_makes_the_folder_the_eyes_keep_a_sitting_in() {
    assert!(
        install::TMPFILES
            .lines()
            .any(|line| line.split_whitespace().collect::<Vec<_>>()
                == [
                    "d",
                    "/run/lampos-eyes-kept",
                    "0700",
                    "lampos",
                    "lampos",
                    "-"
                ]),
        "lampos.conf does not make /run/lampos-eyes-kept"
    );
    let eyes = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-eyes.service")
        .expect("lamp-eyes.service")
        .1;
    assert!(eyes.contains("\nRuntimeDirectory=lampos-eyes\n"));
    assert!(!eyes.contains("RuntimeDirectoryPreserve="));
}

/// Music to relax (#1685, #5749): a spoken request may play a skill's
/// checked local recording only with `LAMP_REQUESTED_AUDIO=on` in all three
/// parts that read it, so the product sets it in each.
#[test]
fn the_product_plays_requested_audio_in_voice_skills_and_actions() {
    for name in [
        "lamp-voice.service",
        "lamp-skills.service",
        "lamp-actions.service",
    ] {
        let unit = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1;
        assert!(
            section(unit, "Service").contains(&"Environment=LAMP_REQUESTED_AUDIO=on"),
            "{name} lacks LAMP_REQUESTED_AUDIO=on"
        );
    }
}

/// #2860: the product sees who speaks, the eyes reading each face's speaking
/// and the voice reading it, so a full update gives one lamp what the
/// real-face run had.
#[test]
fn the_product_sees_who_speaks() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1
    };
    for (name, line) in [
        ("lamp-eyes.service", "Environment=LAMP_EYES_SPEAKING=on"),
        (
            "lamp-voice.service",
            "Environment=LAMP_SECOND_SPEAKING_FACE=on",
        ),
    ] {
        assert!(
            section(unit(name), "Service").contains(&line),
            "{name} lacks {line}"
        );
    }
}

/// No sensor holds a person's line until it is measured on the body with
/// real people, 95% or more (the product owner, 26 Nov 2026, after
/// lamp-74ff's new body: gaze read looking away on half the lines where the
/// head faced the lamp, the mouth was seen speaking 2 of 88 lines, and the
/// owner's own follow-ups matched their voice at 0.26 and 0.29). So the
/// product sets none of the rules that held a line on gaze, the mouth, a
/// turned face or a voice match, nor the voice's own copy of the eyes'
/// speaking switch (a held forget's yes is a plain yes; every room's
/// "forget my face" is told NOT_THEIRS, #3038), nor the eyes' pitch and
/// gaze. The eyes still read each face's speaking: a line seen spoken is
/// still kept as that person's. `LAMP_NAME_FACE_OR_WORDS` stays on: it holds
/// an unsure hearing on lamp-name's own score, a measured hearing, and a face
/// only helps a line through (the Reviewer-lead's P2 on #8791: off, #8136's
/// 0.921 start hearing in two people's talk is a call again).
#[test]
fn the_product_holds_no_line_on_an_unmeasured_sensor() {
    let set = |name: &str, switch: &str| {
        let unit = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1;
        section(unit, "Service")
            .iter()
            .any(|line| line.starts_with(&format!("Environment={switch}=")))
    };
    for (name, switch) in [
        ("lamp-voice.service", "LAMP_ROOM_HELD_TALK"),
        ("lamp-voice.service", "LAMP_NO_FACE_FOLLOW_UP_BY_VOICE"),
        ("lamp-voice.service", "LAMP_TURNED_FACE_SPEAKS"),
        ("lamp-voice.service", "LAMP_EYES_SPEAKING"),
        ("lamp-eyes.service", "LAMP_EYES_PITCH_GAZE"),
    ] {
        assert!(!set(name, switch), "{name} sets {switch}");
    }
    assert!(set("lamp-eyes.service", "LAMP_EYES_SPEAKING"));
    assert!(set("lamp-voice.service", "LAMP_NAME_FACE_OR_WORDS"));
}

/// #4710: the memory owner's yes (4 Nov), after Sixth's lamp-52e6 check,
/// to leaving the head's own moves out of the speaking read (#4558). The
/// known hold (#4493) is on since #5522: a miss no longer empties the known
/// file with the face still in view. The re-found face (#4486) is on beside
/// it (C65, the memory owner's call): a face back on a new id is recognised
/// at once, and the followed id (#4885) is said for the second voice.
#[test]
fn the_product_reads_speaking_on_steady_looks() {
    let (_, eyes) = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-eyes.service")
        .expect("no lamp-eyes.service");
    let service = section(eyes, "Service");
    for on in [
        "Environment=LAMP_EYES_SPEAKING_STEADY=on",
        "Environment=LAMP_FACE_KNOWN_HOLD=on",
        "Environment=LAMP_FACE_REFOUND=on",
    ] {
        assert!(service.contains(&on), "lamp-eyes.service lacks {on}");
    }
}

/// The sticky identity plan (docs/face-recognition-sticky-identity-plan.md),
/// as its owner set it on #7933 (20 Nov, 01:55): the eyes and the voice both
/// read `LAMP_FACE_STICKY`; the eyes hold a poor print on the held id
/// (`LAMP_FACE_KNOWN_ON_ID`, T5), follow a new id in the held face's place
/// (`LAMP_FACE_FOLLOW_NEAR_NEW_ID`) and count no poorly scored takeover look
/// (`LAMP_FACE_TAKEOVER_SCORE`), the pair on by the owner's call (20 Nov);
/// the voice holds the conversation's person
/// with no face (`LAMP_FACE_NO_FACE_HOLD`, T1) and journals carried lines
/// (`LAMP_CARRIED_JOURNAL`, T9). Each switch is in its own unit only.
#[test]
fn the_product_holds_a_known_name_sticky_with_the_plans_switches_on() {
    for (name, on, off) in [
        (
            "lamp-eyes.service",
            &[
                "Environment=LAMP_FACE_STICKY=on",
                "Environment=LAMP_FACE_KNOWN_ON_ID=on",
                "Environment=LAMP_FACE_FOLLOW_NEAR_NEW_ID=on",
                "Environment=LAMP_FACE_TAKEOVER_SCORE=on",
            ][..],
            &["LAMP_FACE_NO_FACE_HOLD=on", "LAMP_CARRIED_JOURNAL=on"][..],
        ),
        (
            "lamp-voice.service",
            &[
                "Environment=LAMP_FACE_STICKY=on",
                "Environment=LAMP_FACE_NO_FACE_HOLD=on",
                "Environment=LAMP_CARRIED_JOURNAL=on",
            ][..],
            &[
                "LAMP_FACE_KNOWN_ON_ID=on",
                "LAMP_FACE_FOLLOW_NEAR_NEW_ID=on",
                "LAMP_FACE_TAKEOVER_SCORE=on",
            ][..],
        ),
    ] {
        let text = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1;
        let service = section(text, "Service");
        for line in on {
            assert!(service.contains(line), "{name} lacks {line}");
        }
        for line in off {
            assert!(
                !service.iter().any(|kept| kept.contains(line)),
                "{name} has {line}, not its own switch"
            );
        }
    }
}

/// The session person (`LAMP_SESSION_PERSON`, the memory owner's decisions
/// of 23 Nov): on in the voice's unit, which keeps the memory scope, and in
/// the eyes', whose follow of a new id waits at most `FOLLOW_GAP` under it
/// ("B with 5s"); in no other unit.
#[test]
fn the_product_keeps_one_session_person_in_the_voice_and_the_eyes_alone() {
    for (name, text) in install::PRODUCT {
        let has = text.contains("LAMP_SESSION_PERSON");
        if ["lamp-voice.service", "lamp-eyes.service"].contains(name) {
            assert!(
                section(text, "Service").contains(&"Environment=LAMP_SESSION_PERSON=on"),
                "{name} lacks LAMP_SESSION_PERSON=on"
            );
        } else {
            assert!(
                !has,
                "{name} has LAMP_SESSION_PERSON, the voice's and eyes' switch"
            );
        }
    }
}

/// #2176 row 3: a rename keeps the person's memory, so the eyes and the
/// voice both set the stable id. The voice uses an id only when its own
/// switch and the eyes' agree, so one without the other keys nobody on it
/// (lamp-0c4e, a rename to an empty memory with it off; the memory owner's
/// yes, 4 Nov, #4710).
#[test]
fn the_product_keeps_memory_through_a_rename() {
    for name in ["lamp-eyes.service", "lamp-voice.service"] {
        let text = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1;
        assert!(
            section(text, "Service").contains(&"Environment=LAMP_MEMORY_STABLE_ID=on"),
            "{name} lacks LAMP_MEMORY_STABLE_ID=on"
        );
    }
}

/// #1176 (Nine and the reviewer): Expression's `--head-touch` only beside
/// the voice's own head touch and its sleep mute (`LAMP_HEAD_TOUCH=on` and
/// `--controls-mute`). Without the mute a hand held 3 s puts the face to
/// sleep with the microphones open. Pins that give the head pads to the old
/// engine (`legacy_head`) are for a voice and an Expression that read
/// neither.
#[test]
fn head_touch_comes_whole_and_never_beside_the_old_engines_head() {
    let service = |name: &str| {
        let text = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1;
        format!(" {} ", section(text, "Service").join(" "))
    };
    assert!(
        service("lamp-controls.service")
            .contains(" --pins /etc/lampOS/controls/controls-pins.json "),
        "install preflight must check the product Controls reader's active pins"
    );
    let voice = service("lamp-voice.service");
    let voice_head = voice.contains(" Environment=LAMP_HEAD_TOUCH=on ");
    let sleep_mute = voice.contains(" --controls-mute ");
    let face_head = service("lamp-expression.service").contains(" --head-touch ");
    assert!(
        !face_head || (voice_head && sleep_mute),
        "Expression's --head-touch without the voice's head touch and sleep mute"
    );
    let pins = SETTINGS
        .iter()
        .find(|(path, _)| *path == "/etc/lampOS/controls/controls-pins.json")
        .unwrap()
        .1;
    let pins: serde_json::Value = serde_json::from_str(pins).unwrap();
    if pins["legacy_head"] == true {
        assert!(
            !voice_head && !face_head,
            "the old engine's head beside the voice's or Expression's head touch"
        );
    }
}

/// #811 / #806 (the first builder, 12:36): a home lamp's voice uses V1's
/// route with the lamp's own device key, which the customer never types.
/// Install writes the product `provider.json` and takes the key from V1's
/// config, both private as the voice requires; it never says the key, keeps
/// a key already there, and says when there is none.
#[test]
fn the_voice_gets_its_service_and_the_lamps_device_key_from_v1s_config() {
    use std::os::unix::fs::PermissionsExt;
    const KEY: &str = "dev-key-0123456789abcdef";
    let private =
        |lamp: &Lamp, path: &str| fs::metadata(lamp.on(path)).unwrap().permissions().mode() & 0o777;

    let mut lamp = Lamp::new(188, &[]);
    fs::create_dir_all(lamp.on("/root/config")).unwrap();
    fs::write(
        lamp.on(install::V1_CONFIG),
        format!(r#"{{"llm_api_key": "{KEY}", "device_id": "lamp-06c1"}}"#),
    )
    .unwrap();
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(install::CREDENTIAL_PATH)).unwrap(),
        KEY
    );
    assert_eq!(private(&lamp, install::CREDENTIAL_PATH), 0o600);
    assert_eq!(
        fs::read_to_string(lamp.on(install::PROVIDER_PATH)).unwrap(),
        install::PROVIDER
    );
    assert_eq!(private(&lamp, install::PROVIDER_PATH), 0o600);
    let provider: serde_json::Value = serde_json::from_str(install::PROVIDER).unwrap();
    assert_eq!(provider["credential_file"], install::CREDENTIAL_PATH);
    assert_eq!(
        provider["resumption"], "off",
        "the proxy does not forward it"
    );
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("V1's key was taken"))
    );
    // The Policy's judge key is the same device key, as private (#811, 2).
    assert_eq!(
        fs::read_to_string(lamp.on(install::JEV_KEY_PATH)).unwrap(),
        KEY
    );
    assert_eq!(private(&lamp, install::JEV_KEY_PATH), 0o600);
    let policy = section(
        install::PRODUCT
            .iter()
            .find(|(name, _)| *name == "lamp-policy.service")
            .unwrap()
            .1,
        "Service",
    );
    let exec = policy
        .iter()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    assert!(
        exec.contains("--endpoint https://campaign-api.autonomous.ai/api/v1/ai/v1/jev/decisions")
    );
    assert!(policy.contains(&"LoadCredential=jev.key:/etc/lampOS/policy/jev.key"));
    assert!(
        lamp.said.iter().all(|line| !line.contains(KEY)),
        "{:?}",
        lamp.said
    );
    let before = tree(&lamp.root);
    assert_eq!(lamp.install().unwrap().changed, Vec::<String>::new());
    assert_eq!(tree(&lamp.root), before);

    // V1 rotates the key (the reviewer, thirteen): install's own copy
    // follows it, still private.
    fs::write(
        lamp.on(install::V1_CONFIG),
        r#"{"llm_api_key": "rotated-key-42"}"#,
    )
    .unwrap();
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(install::CREDENTIAL_PATH)).unwrap(),
        "rotated-key-42"
    );
    assert_eq!(
        fs::read_to_string(lamp.on(install::JEV_KEY_PATH)).unwrap(),
        "rotated-key-42"
    );
    assert_eq!(private(&lamp, install::CREDENTIAL_PATH), 0o600);

    // A key written on the lamp by someone else (the factory) is the
    // lamp's: kept, even when V1's differs, and never said.
    fs::write(lamp.on(install::CREDENTIAL_PATH), "factory-key").unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(install::CREDENTIAL_PATH)).unwrap(),
        "factory-key"
    );
    assert!(
        lamp.said
            .iter()
            .any(|line| line.starts_with(&format!("kept {}", install::CREDENTIAL_PATH)))
    );
    assert!(lamp.said.iter().all(|line| !line.contains("factory-key")));

    // No V1 config: nothing written, and said.
    let mut bare = Lamp::new(188, &[]);
    bare.install().unwrap();
    assert!(!bare.on(install::CREDENTIAL_PATH).exists());
    assert!(!bare.on(install::JEV_KEY_PATH).exists());
    assert!(bare.on(install::PROVIDER_PATH).exists());
    assert!(bare.said.iter().any(|line| line.starts_with("no key")));
}

/// #1712 (the first builder at 21:08): the second route is the lamps' voice,
/// so a fresh install places its services, private, on the relay with the
/// voice's one key; a lamp's own file (lamp-4ace's) is kept, and said.
#[test]
fn the_second_route_gets_its_services_on_the_voices_key_and_a_lamps_own_is_kept() {
    use std::os::unix::fs::PermissionsExt;
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(install::SECOND_PATH)).unwrap(),
        install::SECOND
    );
    assert_eq!(
        fs::metadata(lamp.on(install::SECOND_PATH))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let second: serde_json::Value = serde_json::from_str(install::SECOND).unwrap();
    assert_eq!(second["llm_credential_file"], install::CREDENTIAL_PATH);
    // A lamp's own is the lamp's: kept on the next install.
    let own = r#"{"llm_base_url":"https://relay.example.invalid/v1","llm_model":"m","llm_credential_file":"/etc/lampOS/voice/second-llm.key"}"#;
    fs::write(lamp.on(install::SECOND_PATH), own).unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(install::SECOND_PATH)).unwrap(),
        own
    );
    assert!(
        lamp.said
            .iter()
            .any(|line| line.starts_with(&format!("kept {}", install::SECOND_PATH)))
    );
}

/// The owner's decision on #806 (16:13): the voice's key is the user's, and
/// a reset wipes it with the person's data. V1's config on a lamp that ran
/// V1 may still hold the previous owner's key, so install, run again after
/// the reset (as every updater upgrade runs it), never puts it back; and a
/// key setup then takes from the new user is theirs, kept.
#[test]
fn a_key_a_reset_removed_is_never_put_back_from_v1s_config() {
    const OLD: &str = "previous-owners-key";
    let mut lamp = Lamp::new(188, &[]);
    fs::create_dir_all(lamp.on("/root/config")).unwrap();
    fs::write(
        lamp.on(install::V1_CONFIG),
        format!(r#"{{"llm_api_key": "{OLD}"}}"#),
    )
    .unwrap();
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(install::CREDENTIAL_PATH)).unwrap(),
        OLD
    );
    // The 5 s reset wipes both keys with the person's data.
    fs::remove_file(lamp.on(install::CREDENTIAL_PATH)).unwrap();
    fs::remove_file(lamp.on(install::JEV_KEY_PATH)).unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert!(!lamp.on(install::CREDENTIAL_PATH).exists());
    assert!(!lamp.on(install::JEV_KEY_PATH).exists());
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("was removed since install wrote it")),
        "{:?}",
        lamp.said
    );
    assert!(lamp.said.iter().all(|line| !line.contains(OLD)));
    // Setup takes the new user's key: it is theirs, kept by every install.
    fs::write(lamp.on(install::CREDENTIAL_PATH), "new-users-key").unwrap();
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(install::CREDENTIAL_PATH)).unwrap(),
        "new-users-key"
    );
}

/// #1094's review: install reads its records with `Records::state`. A
/// corrupt state file is set aside and said, never silently written over;
/// and since what install wrote before is then not known, a key a reset
/// removed is not taken for one never written: V1's is not copied back.
#[test]
fn corrupt_records_are_set_aside_and_never_bring_back_a_key_a_reset_removed() {
    const OLD: &str = "previous-owners-key";
    let mut lamp = Lamp::new(192, &[]);
    fs::create_dir_all(lamp.on("/root/config")).unwrap();
    fs::write(
        lamp.on(install::V1_CONFIG),
        format!(r#"{{"llm_api_key": "{OLD}"}}"#),
    )
    .unwrap();
    lamp.install().unwrap();
    // A reset wipes both keys, and the records are damaged.
    fs::remove_file(lamp.on(install::CREDENTIAL_PATH)).unwrap();
    fs::remove_file(lamp.on(install::JEV_KEY_PATH)).unwrap();
    let state = lamp.on("/var/lib/lampos-update/state.json");
    fs::write(&state, b"{ not json").unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert!(!lamp.on(install::CREDENTIAL_PATH).exists());
    assert!(!lamp.on(install::JEV_KEY_PATH).exists());
    let aside: Vec<_> = fs::read_dir(state.parent().unwrap())
        .unwrap()
        .filter_map(|entry| {
            let name = entry.unwrap().file_name().into_string().unwrap();
            name.starts_with("state.json.corrupt-").then_some(name)
        })
        .collect();
    assert_eq!(aside.len(), 1, "the damaged file is kept beside");
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("could not be read") && line.contains("begun again")),
        "{:?}",
        lamp.said
    );
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("the records were set aside: V1's key is not copied")),
        "{:?}",
        lamp.said
    );
    assert!(lamp.said.iter().all(|line| !line.contains(OLD)));
    // What the set-aside means lasts (Third on #1263): the next install
    // does not take the missing keys for ones never written either.
    lamp.install().unwrap();
    assert!(!lamp.on(install::CREDENTIAL_PATH).exists());
    assert!(!lamp.on(install::JEV_KEY_PATH).exists());
    // The user's key, written by setup, is then kept as the lamp's own.
    fs::write(lamp.on(install::CREDENTIAL_PATH), "new-users-key").unwrap();
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(install::CREDENTIAL_PATH)).unwrap(),
        "new-users-key"
    );
    assert!(!lamp.on(install::JEV_KEY_PATH).exists());
    // A blank lamp with no records at all still gets V1's key, as before.
    let mut blank = Lamp::new(193, &[]);
    fs::create_dir_all(blank.on("/root/config")).unwrap();
    fs::write(
        blank.on(install::V1_CONFIG),
        format!(r#"{{"llm_api_key": "{OLD}"}}"#),
    )
    .unwrap();
    blank.install().unwrap();
    assert_eq!(
        fs::read_to_string(blank.on(install::CREDENTIAL_PATH)).unwrap(),
        OLD
    );
}

/// An unreadable records file stops install: it is never written over.
#[test]
fn unreadable_records_stop_install_rather_than_being_written_over() {
    let mut lamp = Lamp::new(194, &[]);
    lamp.install().unwrap();
    let state = lamp.on("/var/lib/lampos-update/state.json");
    let kept = fs::read(&state).unwrap();
    fs::remove_file(&state).unwrap();
    // A folder where the file was: reading it fails, and not as missing.
    fs::create_dir(&state).unwrap();
    let refused = lamp.install().unwrap_err();
    assert!(refused.contains("the state cannot be read"), "{refused}");
    assert!(state.is_dir());
    fs::remove_dir(&state).unwrap();
    fs::write(&state, kept).unwrap();
    lamp.install().unwrap();
}

/// The repository's skill folders, `lampOS/skills/`.
fn skills_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills")
}

/// Every file of a skill folder but its tests, as paths in it.
fn skill_files(folder: &Path) -> Vec<String> {
    fn walk(folder: &Path, under: &str, files: &mut Vec<String>) {
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{under}{name}");
            if entry.path().is_dir() {
                if path != "tests" {
                    walk(&entry.path(), &format!("{path}/"), files);
                }
            } else {
                files.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(folder, "", &mut files);
    files.sort();
    files
}

/// The owner, 19 Oct: a lamp runs every behaviour that has a skill as the
/// skill. So every folder in `lampOS/skills/` is a product skill or says why
/// it isn't, and a new one is decided, not left out unseen.
#[test]
fn every_skill_folder_is_in_the_product_or_says_why_not() {
    let mut folders: Vec<String> = fs::read_dir(skills_root())
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect();
    folders.sort();
    let mut decided: Vec<String> = install::PRODUCT_SKILLS
        .iter()
        .chain(install::NOT_PRODUCT_SKILLS.iter().map(|(name, _)| name))
        .map(|name| (*name).to_owned())
        .collect();
    decided.sort();
    assert_eq!(folders, decided);
    for (name, why) in install::NOT_PRODUCT_SKILLS {
        assert!(!why.is_empty(), "{name}");
    }
}

/// The owner: core skills are always installed, installable ones as apps.
/// Every folder of `lampOS/skills` whose `kind` is core is a product skill
/// (installed off if it is in `PRODUCT_SKILLS_OFF`), and every product
/// skill is core. Laugh glance is parked (#2524, #1669): out of both.
#[test]
fn the_product_skills_are_exactly_the_core_skills() {
    const PARKED: &[&str] = &["laugh-glance"];
    let mut core: Vec<String> = fs::read_dir(skills_root())
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().join("skill.toml").is_file())
        .map(|entry| lamp_skills::load(&entry.path()).unwrap())
        .filter(|skill| skill.kind == lamp_skills::SkillKind::Core)
        .map(|skill| skill.name)
        .filter(|name| !PARKED.contains(&name.as_str()))
        .collect();
    core.sort();
    let mut product: Vec<String> = install::PRODUCT_SKILLS
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    product.sort();
    assert_eq!(core, product);
    for (name, why) in install::PRODUCT_SKILLS_OFF {
        assert!(install::PRODUCT_SKILLS.contains(name), "{name}");
        assert!(!why.is_empty(), "{name}");
    }
}

/// #811, from lamp-06c1, and every skill since (the owner, 19 Oct): a home
/// lamp gets `lamp-skills` and every product skill whole but its tests,
/// byte for byte, and no other skill. The voice speaks them through its say
/// service; its own hello is off, so the lamp greets once, and its reminders
/// and task news wait for their skills' asks, so each is told once. Installed
/// skills still keep their own enabled default; installation does not run one.
#[test]
fn a_blank_lamp_runs_every_product_skill_as_the_skill() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    assert!(lamp.on("/opt/lampOS/skills/current/lamp-skills").exists());
    let mut installed = Vec::new();
    for skill in install::PRODUCT_SKILLS {
        let folder = skills_root().join(skill);
        let files = skill_files(&folder);
        assert!(files.contains(&"skill.toml".to_owned()), "{skill}");
        assert!(files.contains(&"SKILL.md".to_owned()), "{skill}");
        for file in files {
            let path = format!("/var/lib/lampOS/skills/{skill}/{file}");
            let mut ours = fs::read(folder.join(&file)).unwrap();
            // Installed disabled: the off line above its own file.
            if file == "skill.toml"
                && install::PRODUCT_SKILLS_OFF
                    .iter()
                    .any(|(off, _)| off == skill)
            {
                ours.splice(0..0, install::OFF_LINE.bytes());
            }
            assert_eq!(fs::read(lamp.on(&path)).unwrap(), ours, "{path}");
            installed.push(path);
        }
        // A core pilot's brief beside its variant, lamp-skills' own words,
        // which no folder of the repository carries (#7862).
        if folder.join(lamp_skills::core_agent::OVERLAY).is_file() {
            let path = format!(
                "/var/lib/lampOS/skills/{skill}/{}",
                lamp_skills::core_agent::RUN
            );
            assert!(
                !folder.join(lamp_skills::core_agent::RUN).exists(),
                "{skill}"
            );
            assert_eq!(
                fs::read_to_string(lamp.on(&path)).unwrap(),
                lamp_skills::core_agent::script(lamp_skills::core_agent::pilot(skill).unwrap()),
                "{path}"
            );
            installed.push(path);
        }
    }
    // Nothing else in the skills folder: no tests, no skill left out.
    let mut placed: Vec<String> = SETTINGS
        .iter()
        .map(|(path, _)| (*path).to_owned())
        .filter(|path| path.starts_with("/var/lib/lampOS/skills/"))
        .collect();
    placed.sort();
    installed.sort();
    assert_eq!(placed, installed);
    for (skill, _) in install::NOT_PRODUCT_SKILLS {
        assert!(
            !lamp.on(&format!("/var/lib/lampOS/skills/{skill}")).exists(),
            "{skill}"
        );
    }
    assert!(
        lamp.host
            .calls
            .iter()
            .any(|call| call.contains("lamp-skills.service"))
    );
    // A pet on the head is said in the product, and Head pat and its wiggle
    // answer it (#4133's design owner's yes, 29 Oct).
    let controls =
        fs::read_to_string(lamp.on("/etc/systemd/system/lamp-controls.service")).unwrap();
    assert!(section(&controls, "Service").contains(&"Environment=LAMP_HEAD_PET=on"));
    for skill in ["head-pat", "head-pat-wiggle"] {
        assert!(install::PRODUCT_SKILLS.contains(&skill), "{skill}");
        assert!(
            lamp.on(&format!("/var/lib/lampOS/skills/{skill}/skill.toml"))
                .is_file(),
            "{skill}"
        );
    }
    let voice = fs::read_to_string(lamp.on("/etc/systemd/system/lamp-voice.service")).unwrap();
    let service = section(&voice, "Service");
    assert!(service.contains(&"Environment=LAMP_SAY=on"));
    assert!(service.contains(&format!("Environment=LAMP_SAY_GROUP={}", install::USER).as_str()));
    assert!(
        !service
            .iter()
            .any(|line| line.starts_with("Environment=LAMP_SPEAK_FIRST="))
    );
    // A due reminder and the news of a task waits up to 10 s for its skill's
    // ask, then the voice says it itself: never both, never neither. Each
    // set once, so no later line puts the voice's own timing back.
    for switch in ["LAMP_SCHEDULE_SPEAK", "LAMP_TASK_NEWS"] {
        let set: Vec<&str> = service
            .iter()
            .filter_map(|line| line.strip_prefix(&format!("Environment={switch}=")))
            .collect();
        assert_eq!(set, ["skill"], "{switch}");
    }
    let skills = fs::read_to_string(lamp.on("/etc/systemd/system/lamp-skills.service")).unwrap();
    assert!(skills.contains("--say-socket /run/lampos-say/say.sock"));
    assert!(skills.contains("--dir /var/lib/lampOS/skills"));
    // Dance's tool reaches the model from lamp-skills' own folder, which the
    // voice reads at each session (#1656), not the actions part's.
    assert!(skills.contains("--tools-dir /run/lampos-skills"));
    // The eyes' known file for a watch (#1685), as an `Environment=` line:
    // an older lamp-skills would end at its start on `--known-file` (#2157).
    assert!(skills.contains("\nEnvironment=LAMP_SKILLS_KNOWN_FILE=/run/lampos-eyes/known\n"));
    let start = skills
        .lines()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    assert!(!start.contains("--known-file"), "{start}");
    assert!(service.contains(&"Environment=LAMP_ACTIONS_DIR=/run/lampos-actions"));
}

/// The reviewer on #2585: a core skill's file changed by hand is written
/// back by the next install, as a round puts it back, and said so.
#[test]
fn an_install_puts_a_core_skills_changed_file_back_and_says_so() {
    let mut lamp = Lamp::new(189, &[]);
    lamp.install().unwrap();
    let path = "/var/lib/lampOS/skills/dance/skill.toml";
    let ours = fs::read(skills_root().join("dance/skill.toml")).unwrap();
    fs::write(lamp.on(path), "enabled = false\n").unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert_eq!(fs::read(lamp.on(path)).unwrap(), ours);
    assert!(
        lamp.said
            .iter()
            .any(|line| line.starts_with(&format!("put back {path}: changed on this lamp"))),
        "{:?}",
        lamp.said
    );
}

/// The first builder on #2585 (22:24): a disabled core skill turned on
/// stays on through an install. Comfort break ships off by its own file
/// (Bedtime and Morning did before #5753); turned on by hand, the next install keeps it on and records it in lamp-skills' state
/// folder, so an install with its file gone writes it turned on again.
#[test]
fn a_disabled_core_skill_turned_on_stays_on_through_an_install() {
    let mut lamp = Lamp::new(196, &[]);
    lamp.install().unwrap();
    let state_dir = lamp.on("/var/lib/lampos-skills-state");
    fs::create_dir_all(&state_dir).unwrap();
    let folder = lamp.on("/var/lib/lampOS/skills/comfort-break");
    let toml = folder.join("skill.toml");
    let shipped = fs::read_to_string(&toml).unwrap();
    assert!(!lamp_skills::load(&folder).unwrap().enabled);
    fs::write(&toml, shipped.replace("enabled = false", "enabled = true")).unwrap();

    lamp.install().unwrap();
    assert!(lamp_skills::load(&folder).unwrap().enabled);
    assert_eq!(
        fs::read_to_string(state_dir.join("on")).unwrap(),
        "comfort-break\n"
    );
    // The choice is the record's, not only the file's.
    fs::remove_file(&toml).unwrap();
    lamp.install().unwrap();
    assert!(lamp_skills::load(&folder).unwrap().enabled);
}

#[test]
fn the_installed_bedtime_skill_is_live_and_adds_no_function() {
    let mut lamp = Lamp::new(195, &[]);
    lamp.install().unwrap();
    let root = lamp.on("/var/lib/lampOS/skills");
    let installed: Vec<_> = install::PRODUCT_SKILLS
        .iter()
        .map(|name| lamp_skills::load(&root.join(name)).unwrap())
        .collect();
    // Not feeling well came with the product after its lamp check (#1681);
    // the five of PRODUCT_SKILLS_OFF come installed disabled; the startle
    // came with its move (#2822); the four wellbeing nudges since 25 Oct;
    // Head pat and its wiggle since #4133's design owner's yes (29 Oct);
    // Comfort break, off by its own file and on by its [present] with the
    // product units' LAMP_NUDGES_PRESENT=on (#5207).
    // Sit back since its played check with a person (#5208, 4 Nov).
    // The FAQ, How to use the lamp, since #5790.
    // Bedtime and Morning since its nights on lamp-06c1 (#5753).
    // Light show since #5745; Light scenes and Point the light since #5744.
    // The four seen reactions since the owner's call (#6543), and Posture
    // since the owner's call of 23 Nov split it from Sit back. Dusty air
    // on, and Room temperature and Room humidity off, since #9608.
    assert_eq!(installed.len(), 38);
    // The four the desk-noticing yes covers (the owner's call, 23 Nov on
    // #7668) are installed, each core and on.
    for name in lamp_skills::SEEN_PRODUCT {
        let skill = installed
            .iter()
            .find(|skill| skill.name == name)
            .unwrap_or_else(|| panic!("{name} installed"));
        assert!(
            skill.enabled && skill.kind == lamp_skills::SkillKind::Core,
            "{name}"
        );
        assert!(install::PRODUCT_SKILLS.contains(&name), "{name}");
    }
    let bedtime = installed
        .iter()
        .find(|skill| skill.name == "bedtime-morning")
        .unwrap();
    assert!(bedtime.enabled);
    assert!(bedtime.tool.is_none());
    assert_eq!(bedtime.kind, lamp_skills::SkillKind::Core);
    assert_eq!(bedtime.version.as_deref(), Some("1.0.0"));
    assert_eq!(
        bedtime.permissions,
        lamp_skills::Permissions {
            topics: vec![
                "humans/faces/tracked".into(),
                "voice/state".into(),
                "voice/heard".into()
            ],
            speak: true,
            light: true,
            output_limits: true,
            ..Default::default()
        }
    );
    assert!(root.join("bedtime-morning/SKILL.md").is_file());
    // Inventory includes the disabled core and its grants; only live skills
    // contribute functions. The thirty-two live skills (with Bedtime and
    // Morning, which declares none, since #5753) (with music sway since
    // #5770 and watch you leave since #2834, Head pat and its wiggle, which declare
    // none, and Sit back and Posture, which share wellbeing_nudges) offer Dance,
    // prepare_to_unplug, hidden at run time unless LAMP_UNPLUG=on, the
    // wellbeing nudges' one wellbeing_nudges (since 25 Oct), Pose's set_pose (#4135),
    // the FAQ's lamp_help (#5790), Light show's light_show (#5745), and
    // Light scenes' light_scene and Point the light's point_light (#5744),
    // and the four seen reactions' one seen_remarks (#6543). Dusty air,
    // live since #9608, declares none.
    let inventory = lamp_skills::load_each(&root);
    assert_eq!(inventory.len(), 38);
    assert!(inventory.iter().all(|(_, skill)| skill.is_ok()));
    let listed = lamp_skills::package::list(&root).unwrap();
    let row = listed
        .lines()
        .find(|line| line.split_whitespace().next() == Some("bedtime-morning"))
        .unwrap();
    assert_eq!(
        row.split_whitespace().take(3).collect::<Vec<_>>(),
        ["bedtime-morning", "core", "1.0.0"]
    );
    assert!(!row.contains("disabled;"), "{row}");
    assert!(
        listed
            .lines()
            .last()
            .unwrap()
            .starts_with(
                "The skills here give the model 9 functions (dance, lamp_help, light_scene, light_show, point_light, prepare_to_unplug, seen_remarks, set_pose, wellbeing_nudges)."
            ),
        "{listed}"
    );
    let (live, errors) = lamp_skills::load_all(&root);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(live.len(), 32);
    assert!(live.iter().any(|skill| skill.name == bedtime.name));
    // Each core skill installed off is disabled on the lamp and adds no
    // function, its tool or not: the 9 above are all a session is told.
    for (name, _) in install::PRODUCT_SKILLS_OFF {
        let skill = installed.iter().find(|skill| skill.name == *name).unwrap();
        assert!(!skill.enabled, "{name}");
        assert_eq!(skill.kind, lamp_skills::SkillKind::Core, "{name}");
        assert!(live.iter().all(|live| live.name != *name), "{name}");
        assert_eq!(
            lamp_skills::tools_file(std::slice::from_ref(skill)),
            serde_json::json!({"tools":[]}),
            "{name}"
        );
    }
    assert_eq!(
        lamp_skills::tools_file(&installed),
        lamp_skills::tools_file(&live)
    );
    // Live, it adds no function of its own.
    assert_eq!(
        lamp_skills::tools_file(std::slice::from_ref(bedtime)),
        serde_json::json!({"tools":[]})
    );
}

#[test]
fn product_routine_state_is_private_persistent_and_its_switches_owned() {
    let mut lamp = Lamp::new(196, &[]);
    lamp.install().unwrap();
    for (unit, directory, variable, flag, path) in [
        (
            "lamp-skills.service",
            "lampos-skills-state",
            "LAMP_SKILLS_DAILY_FILE",
            "--daily-state",
            "/var/lib/lampos-skills-state/daily.json",
        ),
        (
            "lamp-actions.service",
            "lampos-output-caps",
            "LAMP_OUTPUT_CAPS_DIR",
            "--caps-dir",
            "/var/lib/lampos-output-caps",
        ),
    ] {
        let installed =
            fs::read_to_string(lamp.on(&format!("/etc/systemd/system/{unit}"))).unwrap();
        let service = section(&installed, "Service");
        for required in [
            format!("User={}", install::USER),
            format!("Group={}", install::USER),
            format!("StateDirectory={directory}"),
            "StateDirectoryMode=0700".into(),
            "ProtectSystem=strict".into(),
            format!("Environment={variable}={path}"),
        ] {
            assert_eq!(
                service.iter().filter(|line| **line == required).count(),
                1,
                "{unit}: {required}"
            );
        }
        // The path comes by environment, never the new flag (#2157).
        let command = service
            .iter()
            .find_map(|line| line.strip_prefix("ExecStart="))
            .unwrap();
        assert!(
            !command.split_whitespace().any(|word| word == flag),
            "{unit}"
        );
        assert!(Path::new(path).starts_with(format!("/var/lib/{directory}")));
    }
    // Night sleep is a skill (#940): Skills' routines and Expression's rest
    // requests are on, each in its own unit only; Bedtime and Morning's
    // night caps are on in Actions, Skills and the voice (#5753).
    for (unit, text) in install::PRODUCT {
        for line in section(text, "Service") {
            for (switch, owner) in [
                ("LAMP_SKILL_ROUTINES", "lamp-skills.service"),
                ("LAMP_REST_REQUESTS", "lamp-expression.service"),
                ("LAMP_OUTPUT_CAPS", "lamp-actions.service"),
            ] {
                assert_eq!(
                    line == format!("Environment={switch}=on"),
                    line.contains(&format!("{switch}=on")),
                    "{unit}: {line}"
                );
                if line.contains(&format!("{switch}=on")) {
                    let caps = switch == "LAMP_OUTPUT_CAPS"
                        && ["lamp-skills.service", "lamp-voice.service"].contains(unit);
                    assert!(*unit == owner || caps, "{line}");
                }
            }
        }
    }
    for (owner, switch) in [
        ("lamp-skills.service", "LAMP_SKILL_ROUTINES"),
        ("lamp-expression.service", "LAMP_REST_REQUESTS"),
    ] {
        let (_, text) = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == owner)
            .unwrap();
        assert!(
            section(text, "Service").contains(&format!("Environment={switch}=on").as_str()),
            "{owner}"
        );
    }
    // Health and crash reports are on in Cloud, which sends them only after
    // the person's yes, and in the voice, which can only stop them (#2862).
    // No other product unit sets the switch.
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service").contains(&"Environment=LAMP_REPORTS=on");
        let mentioned = section(text, "Service")
            .iter()
            .any(|line| line.contains("LAMP_REPORTS"));
        let owner = ["lamp-cloud.service", "lamp-voice.service"].contains(unit);
        assert_eq!(on, owner, "{unit}");
        assert_eq!(mentioned, owner, "{unit}");
    }
    // Actions needs no caps path while off, and the product's new argument
    // alone must not open persistent storage or opt into the cap service.
    let caps = Path::new("/var/lib/lampos-output-caps");
    let bus = Path::new("/run/lampos-bus");
    assert!(
        lamp_actions::caps_service::Config::configured(None, None, None)
            .unwrap()
            .is_none()
    );
    assert!(
        lamp_actions::caps_service::Config::configured(None, Some(caps), Some(bus))
            .unwrap()
            .is_none()
    );
    assert!(
        lamp_actions::caps_service::Config::configured(
            Some(std::ffi::OsStr::new("on")),
            None,
            Some(bus)
        )
        .is_err()
    );
}

/// An install takes the units from the updater's own build and the binaries
/// from the channel's newest, so a unit may meet an older binary. Today's
/// `lamp-actions` and `lamp-skills` exit 2 on an option they don't know, and
/// with `Restart=on-failure` both would loop (#2157). The product units pass
/// only the options both took before Bedtime and Morning (lamp-voice
/// `ff4a26099`); a newer setting comes as an `Environment=` line, which an
/// older binary ignores. A new option belongs here only once every channel
/// carries a binary that takes it.
#[test]
fn product_units_pass_only_options_an_older_binary_takes() {
    for (unit, known) in [
        (
            "lamp-actions.service",
            &[
                "--dir",
                "--mixer-card",
                "--mixer-control",
                "--volume-ceiling",
                "--bus-root",
            ][..],
        ),
        (
            "lamp-skills.service",
            &[
                "--dir",
                "--bus-root",
                "--gaze-socket",
                "--mood-socket",
                "--actions-socket",
                "--say-socket",
                "--tools-dir",
                "--state-dir",
                "--boot-id",
                "--clock-control",
                "--known-file",
                "--zone",
                "--utc-offset-minutes",
            ][..],
        ),
    ] {
        let text = install::PRODUCT
            .iter()
            .find(|(name, _)| *name == unit)
            .unwrap()
            .1;
        let command = section(text, "Service")
            .into_iter()
            .find_map(|line| line.strip_prefix("ExecStart="))
            .unwrap();
        let options: Vec<_> = command
            .split_whitespace()
            .filter(|word| word.starts_with("--"))
            .collect();
        assert!(!options.is_empty(), "{unit}");
        for option in options {
            assert!(known.contains(&option), "{unit}: {option}");
        }
    }
}

/// The skills' tools were in the actions part's folder, which systemd
/// removes at each restart of actions, and the voice had no skill functions
/// until lamp-skills restarted (lamp-4ace, 19 Oct 04:33). The product's
/// skills keep them in a folder of their own, and its voice reads that one.
#[test]
fn the_skills_tools_are_in_their_own_folder_which_the_voice_reads() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1
    };
    let skills = unit("lamp-skills.service");
    assert!(skills.contains("\nRuntimeDirectory=lampos-skills\n"));
    // Kept through a restart (an update's), never a stop: its holds.json
    // keeps a long held trigger's start (`docs/skills.md`, "A hold kept
    // across a restart"); tmpfs, so never across a reboot.
    assert!(skills.contains("\nRuntimeDirectoryPreserve=restart\n"));
    // The skills a person turned off are kept across a restart in its own
    // state folder (#1685), the one #1732's daily journal shares.
    assert!(skills.contains(" --state-dir /var/lib/lampos-skills-state "));
    assert!(skills.contains("\nStateDirectory=lampos-skills-state\nStateDirectoryMode=0700\n"));
    assert!(skills.contains(" --tools-dir /run/lampos-skills "));
    assert!(!skills.contains("/run/lampos-actions/skills"));
    assert!(
        unit("lamp-voice.service").contains("\nEnvironment=LAMP_SKILLS_DIR=/run/lampos-skills\n")
    );
}

/// #1390: the product's tasks part closes the harness each task started once
/// its answer is told (`--close-told`), so a person's computer doesn't keep
/// an idle Claude Code session for every job the lamp ever handed over.
#[test]
fn the_tasks_part_closes_the_harness_a_told_task_started() {
    let tasks = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-tasks.service")
        .unwrap()
        .1;
    let exec = section(tasks, "Service")
        .into_iter()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    assert!(exec.contains(" --close-told "), "{exec}");
    // As the person, as the product calls Harness: the agent id the lamp
    // kept is the only guard on what it closes (docs/tasks.md).
    assert!(exec.contains(" --harness-as-person "), "{exec}");
}

/// #1676, from lamp-c0a4 on 3 Nov: after `harness-on`, with no targets file
/// written yet, the product's tasks part failed at every start (`No such file
/// or directory`) until systemd gave up. It starts with no targets
/// (`--set-up-later`) and writes them from the person's machines with Claude
/// Code once signed in (`--targets-from-machines claude`).
#[test]
fn the_tasks_part_starts_with_no_targets_and_learns_them_from_the_machines() {
    let tasks = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-tasks.service")
        .unwrap()
        .1;
    let exec = section(tasks, "Service")
        .into_iter()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    assert!(exec.contains(" --set-up-later "), "{exec}");
    assert!(exec.contains(" --targets-from-machines claude "), "{exec}");
    assert!(
        exec.contains(" --targets /var/lib/lampos-tasks/targets.json "),
        "{exec}"
    );
}

/// #5198: the owner's app signs the lamp's Harness in by its code
/// (`LAMP_TASKS_SIGN_IN_APP`), which needs the voice's own sign-in
/// (`LAMP_TASKS_SIGN_IN`) and lamp-tasks' code sign-in with the app's route
/// (`--sign-in-by-code --app-socket`); lamp-cloud, the only one that reaches
/// that route, has the same switch and the socket's folder in its sandbox.
#[test]
fn the_product_signs_harness_in_from_the_app() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1
    };
    let voice = section(unit("lamp-voice.service"), "Service");
    for line in [
        "Environment=LAMP_TASKS_SIGN_IN=on",
        "Environment=LAMP_TASKS_SIGN_IN_APP=on",
    ] {
        assert!(voice.contains(&line), "the voice lacks {line}");
    }
    let cloud = section(unit("lamp-cloud.service"), "Service");
    assert!(cloud.contains(&"Environment=LAMP_TASKS_SIGN_IN_APP=on"));
    let written: Vec<&str> = cloud
        .iter()
        .filter_map(|line| line.strip_prefix("ReadWritePaths="))
        .flat_map(str::split_whitespace)
        .collect();
    assert!(written.contains(&"-/run/lampos-tasks"), "{written:?}");
    let exec = section(unit("lamp-tasks.service"), "Service")
        .into_iter()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    assert!(
        exec.contains(" --sign-in-by-code --app-socket /run/lampos-tasks/app.sock "),
        "{exec}"
    );
}

/// #5379: a home lamp keeps the Harness its build pinned. The product's
/// lamp-tasks holds Harness's own self-update (`LAMP_HARNESS_HOLD_UPDATES`,
/// #5229), so a newer Harness comes only through a new pin in a build.
#[test]
fn the_product_holds_harness_at_its_pinned_version() {
    let tasks = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-tasks.service")
        .unwrap()
        .1;
    assert!(
        section(tasks, "Service").contains(&"Environment=LAMP_HARNESS_HOLD_UPDATES=on"),
        "the product's lamp-tasks does not hold Harness's updates"
    );
}

/// #7246: the product's lamp-tasks keeps one session for the lamp's default
/// agent (`LAMP_TASKS_ONE_SESSION`), once, beside the switches it needs.
#[test]
fn the_product_keeps_one_session_for_the_lamps_agent() {
    let tasks = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-tasks.service")
        .unwrap()
        .1;
    let service = section(tasks, "Service");
    let on = service
        .iter()
        .filter(|line| **line == "Environment=LAMP_TASKS_ONE_SESSION=on")
        .count();
    assert_eq!(on, 1, "the product's lamp-tasks keeps no one session");
    for line in [
        "Environment=LAMP_SKILL_TASKS=on",
        "Environment=LAMP_SKILL_DEFAULT_AGENT=on",
    ] {
        assert!(service.contains(&line), "lamp-tasks lacks {line}");
    }
}

/// openharness#4393: the product's lamp-tasks keeps the one session as
/// the lamp's kept session (`LAMP_TASKS_KEPT_SESSION`), once, beside the
/// one session it needs; on an older Harness it is the one session as
/// before.
#[test]
fn the_product_keeps_the_one_session_as_the_kept_session() {
    let tasks = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-tasks.service")
        .unwrap()
        .1;
    let service = section(tasks, "Service");
    let on = |line: &str| service.iter().filter(|said| **said == line).count();
    assert_eq!(on("Environment=LAMP_TASKS_KEPT_SESSION=on"), 1);
    assert_eq!(on("Environment=LAMP_TASKS_ONE_SESSION=on"), 1);
    // #7245: the agent make's own pack check takes a skill its words start.
    assert_eq!(on("Environment=LAMP_MADE_SKILL_ASKS=on"), 1);
    // #7245: V1's tool grants for the lamp's OpenClaw, live in the product
    // (the owner's call: the lamp is one user's, OpenClaw unrestricted).
    assert_eq!(on("Environment=LAMP_OPENCLAW_V1_TOOLS=on"), 1);
}

/// M8: the product's lamp-tasks speaks to OpenClaw's gateway directly
/// (`LAMP_TASKS_OPENCLAW_DIRECT`, `on` exactly), once, in lamp-tasks alone:
/// no other product unit names it. Its way to the gateway stays open: no
/// network sandbox (the gateway's loopback port is the lamp's own, its
/// namespaces never a network one) and OpenClaw's folder, with the token,
/// not hidden from it.
#[test]
fn the_product_speaks_to_openclaws_gateway_directly() {
    // lamp_tasks::direct::SWITCH (lamp-update does not depend on lamp-tasks).
    let name = "LAMP_TASKS_OPENCLAW_DIRECT";
    let line = format!("Environment={name}=on");
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|set| **set == line)
            .count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(name))
            .count();
        let owner = *unit == "lamp-tasks.service";
        assert_eq!(on, usize::from(owner), "{unit}: {line}");
        assert_eq!(mentioned, on, "{unit}: {name}");
    }
    let tasks = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-tasks.service")
        .unwrap()
        .1;
    for set in section(tasks, "Service") {
        for closed in [
            "PrivateNetwork=",
            "IPAddressDeny=",
            "IPAddressAllow=",
            "RestrictAddressFamilies=",
            "NetworkNamespacePath=",
            "ProtectHome=",
            "ProtectSystem=",
            "TemporaryFileSystem=",
        ] {
            assert!(!set.starts_with(closed), "lamp-tasks: {set}");
        }
        if set.starts_with("InaccessiblePaths=") || set.starts_with("ReadOnlyPaths=") {
            assert!(
                !set.contains("/var/lib/lampos-openclaw"),
                "lamp-tasks: {set}"
            );
        }
    }
    use lamp_update::openclaw_install::{NS_FLAGS, shown, wrapper_text_for};
    assert!(
        !NS_FLAGS.contains(&"--net"),
        "the gateway's namespaces must leave it on the lamp's loopback"
    );
    for (skills, one_path) in [(false, false), (true, false), (true, true)] {
        let wrapper = wrapper_text_for(shown(skills, one_path));
        assert!(!wrapper.contains("--net"), "{wrapper}");
    }
}

/// Hermes direct: the product's lamp-tasks speaks to Hermes's API gateway
/// directly (`LAMP_TASKS_HERMES_DIRECT`, `on` exactly), once, in lamp-tasks
/// alone, and the gateway it needs is on in the product by lamp-update's
/// carried switch file (`LAMP_HERMES_GATEWAY=on`, once), never by a unit, so a
/// lamp already in a home takes it. lamp-tasks' way to the gateway stays
/// open: no network sandbox and the gateway's key folder not hidden from it.
#[test]
fn the_product_speaks_to_hermess_gateway_directly() {
    // lamp_tasks::direct::HERMES_SWITCH (lamp-update does not depend on lamp-tasks).
    let name = "LAMP_TASKS_HERMES_DIRECT";
    let line = format!("Environment={name}=on");
    let gateway = lamp_update::hermes_gateway::SWITCH;
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|set| **set == line)
            .count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(name))
            .count();
        let owner = *unit == "lamp-tasks.service";
        assert_eq!(on, usize::from(owner), "{unit}: {line}");
        assert_eq!(mentioned, on, "{unit}: {name}");
        let gateway_set = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(gateway))
            .count();
        assert_eq!(gateway_set, 0, "{unit}: {gateway} is the carried file's");
    }
    let carried = install::UPDATE_SETTING.1;
    assert_eq!(
        carried
            .lines()
            .filter(|set| *set == format!("{gateway}=on"))
            .count(),
        1
    );
    assert!(lamp_update::models::file_says_on(
        carried.as_bytes(),
        gateway
    ));
    let tasks = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-tasks.service")
        .unwrap()
        .1;
    for set in section(tasks, "Service") {
        for closed in [
            "PrivateNetwork=",
            "IPAddressDeny=",
            "IPAddressAllow=",
            "RestrictAddressFamilies=",
            "NetworkNamespacePath=",
            "ProtectHome=",
            "ProtectSystem=",
            "TemporaryFileSystem=",
        ] {
            assert!(!set.starts_with(closed), "lamp-tasks: {set}");
        }
        if set.starts_with("InaccessiblePaths=") || set.starts_with("ReadOnlyPaths=") {
            assert!(
                !set.contains(lamp_update::hermes_gateway::KEY_DIR),
                "lamp-tasks: {set}"
            );
        }
    }
}

/// #7245: the product's lamp-voice makes a skill on the lamp's agent with
/// the guide, on the one run path (named on #7737, El's P2).
#[test]
fn the_product_makes_with_the_agents_guide_on_the_one_path() {
    let voice = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-voice.service")
        .unwrap()
        .1;
    let service = section(voice, "Service");
    let on = |line: &str| service.iter().filter(|said| **said == line).count();
    assert_eq!(on("Environment=LAMP_MAKE_SKILL_AGENT=on"), 1);
    assert_eq!(on("Environment=LAMP_MAKE_AGENT_ONE_PATH=on"), 1);
    assert_eq!(on("Environment=LAMP_MAKE_AGENT_GUIDE=on"), 1);
}

/// #811, from lamp-06c1: without Harness (its own installer's to put on the
/// lamp), the tasks part is skipped by its unit's condition rather than
/// failing ten times; the install says Harness is missing.
#[test]
fn the_tasks_part_waits_for_harness_rather_than_failing() {
    let tasks = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-tasks.service")
        .unwrap()
        .1;
    let unit = section(tasks, "Unit");
    // Started without Harness too (#6685 PR 3): `--set-up-later` runs it with
    // hand-overs off, so its unit no longer waits for the file.
    assert!(!unit.contains(&format!("ConditionPathExists={}", install::HARNESS).as_str()));
    let exec = section(tasks, "Service")
        .into_iter()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    assert!(exec.contains(&format!("--harness {}", install::HARNESS)));
    // Health lists it as off, not missing, while Harness is not there.
    let health = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-health.service")
        .unwrap()
        .1;
    assert!(health.contains(&format!(
        "--expect tasks --needs tasks={}",
        install::HARNESS
    )));
    // The voice says it isn't set up, not that a part failed, by the same file.
    let voice = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-voice.service")
        .unwrap()
        .1;
    assert!(voice.contains(&format!(
        "Environment=LAMP_TASKS_NEEDS={}",
        install::HARNESS
    )));
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    assert!(
        lamp.said.iter().any(|line| line.contains("harness")),
        "{:?}",
        lamp.said
    );
}

fn sha(bytes: &[u8]) -> String {
    lamp_update::manifest::sha256_hex(bytes)
}

/// #811, from lamp-06c1: no build carries a model, so install fetches each
/// missing one and checks it by size and SHA-256 before it is placed, one
/// out of a pinned archive too. One that cannot be had, or does not match, is said
/// and leaves nothing; one already there and not the pinned one is kept.
#[test]
fn missing_models_are_fetched_checked_and_placed_and_a_lamps_own_is_kept() {
    let mut lamp = Lamp::new(188, &[]);
    let eyes = b"a face model".to_vec();
    let lib = b"a runtime library".to_vec();
    // A real gzipped tar holding the library, as the runtime's release is.
    let work = tempfile::tempdir().unwrap();
    fs::create_dir_all(work.path().join("rt/lib")).unwrap();
    fs::write(work.path().join("rt/lib/lib.so"), &lib).unwrap();
    let made = std::process::Command::new("tar")
        .arg("-czf")
        .arg(work.path().join("rt.tgz"))
        .arg("-C")
        .arg(work.path())
        .arg("rt/lib/lib.so")
        .status()
        .unwrap();
    assert!(made.success());
    let tgz = fs::read(work.path().join("rt.tgz")).unwrap();
    lamp.channel
        .files
        .insert("https://models.test/eyes.onnx".into(), eyes.clone());
    lamp.channel
        .files
        .insert("https://models.test/rt.tgz".into(), tgz.clone());
    lamp.channel
        .files
        .insert("https://models.test/bad.onnx".into(), b"tampered".to_vec());
    let model = |path: &str, url: &str, bytes: &[u8]| install::Model {
        path: path.into(),
        url: url.into(),
        bytes: bytes.len() as u64,
        sha256: sha(bytes),
        archive: None,
    };
    let mut runtime = model(
        "/opt/lampOS/voice/current/lib.so",
        "https://models.test/rt.tgz",
        &lib,
    );
    runtime.archive = Some(install::Archive {
        bytes: tgz.len() as u64,
        sha256: sha(&tgz),
        member: "rt/lib/lib.so".into(),
    });
    lamp.config.models = vec![
        model(
            "/opt/lampOS/eyes/models/eyes.onnx",
            "https://models.test/eyes.onnx",
            &eyes,
        ),
        runtime,
        model(
            "/opt/lampOS/eyes/models/bad.onnx",
            "https://models.test/bad.onnx",
            b"genuine",
        ),
        model(
            "/opt/lampOS/eyes/models/gone.onnx",
            "https://models.test/gone.onnx",
            b"x",
        ),
    ];
    lamp.install().unwrap();
    assert_eq!(
        fs::read(lamp.on("/opt/lampOS/eyes/models/eyes.onnx")).unwrap(),
        eyes
    );
    assert_eq!(
        fs::read(lamp.on("/opt/lampOS/voice/current/lib.so")).unwrap(),
        lib
    );
    assert!(
        fs::read_link(lamp.on("/opt/lampOS/voice/current")).is_ok(),
        "beside the binary"
    );
    for missing in [
        "bad.onnx",
        "gone.onnx",
        ".bad.onnx.fetching",
        ".gone.onnx.fetching",
    ] {
        assert!(
            !lamp
                .on(&format!("/opt/lampOS/eyes/models/{missing}"))
                .exists(),
            "{missing}"
        );
    }
    assert!(
        !lamp
            .on("/opt/lampOS/voice/current/.lib.so.archive")
            .exists()
    );
    for said in ["bad.onnx could not be had", "gone.onnx could not be had"] {
        assert!(
            lamp.said.iter().any(|line| line.contains(said)),
            "{said}: {:?}",
            lamp.said
        );
    }

    // Again: nothing new is fetched, and a model of the lamp's own is kept.
    fs::write(
        lamp.on("/opt/lampOS/eyes/models/eyes.onnx"),
        b"the lamp's own",
    )
    .unwrap();
    lamp.said.clear();
    let again = lamp.install().unwrap();
    assert!(
        again
            .changed
            .iter()
            .all(|line| !line.starts_with("fetched")),
        "{:?}",
        again.changed
    );
    assert!(
        lamp.said
            .iter()
            .any(|line| line.starts_with("kept /opt/lampOS/eyes/models/eyes.onnx"))
    );

    // A new pin (the reviewer, thirteen): the earlier one this program
    // placed is replaced, since its part checks the new pin; the lamp's own
    // file is still kept.
    let newer = b"a runtime library, newer".to_vec();
    lamp.channel
        .files
        .insert("https://models.test/lib-2.so".into(), newer.clone());
    lamp.config.models[1] = model(
        "/opt/lampOS/voice/current/lib.so",
        "https://models.test/lib-2.so",
        &newer,
    );
    let bumped = lamp.install().unwrap();
    assert_eq!(
        fs::read(lamp.on("/opt/lampOS/voice/current/lib.so")).unwrap(),
        newer
    );
    assert!(
        bumped
            .changed
            .contains(&"fetched /opt/lampOS/voice/current/lib.so".to_owned())
    );
    assert_eq!(
        fs::read(lamp.on("/opt/lampOS/eyes/models/eyes.onnx")).unwrap(),
        b"the lamp's own"
    );
}

/// The pinned list itself: every model under `/opt/lampOS`, from our models
/// releases, pinned by a whole SHA-256; the voice's two the ones the turn-end
/// worker checks, and `name.onnx` the one the lamps run (the first builder
/// on #811, 13:58): since 1 Dec heylamp-7, from its own release
/// `models-2026-12-01` (#8907), pinned here by its whole SHA-256 and size.
/// The same-voice check's CAM++ (#829) is the one
/// docs/same-voice.md pins, placed beside the voice, and no product unit names
/// it; the product's updater turns on models in a round (same-voice step 2).
/// The ears' YAMNet pair (#6232) is the one `classes.rs` pins, from its own
/// release, at the path the product's ears name.
#[test]
fn the_pinned_models_are_the_ones_their_parts_check() {
    let all = install::models().unwrap();
    let (notices, models): (Vec<_>, Vec<_>) = all
        .iter()
        .partition(|model| model.path.starts_with(NOTICES));
    assert_eq!((models.len(), notices.len()), (14, 6));
    let release = "https://github.com/autonomous-ai/lampOS/releases/download/models-2026-10-16/";
    let same_voice_release =
        "https://github.com/autonomous-ai/lampOS/releases/download/models-2026-11-04/";
    for model in &all {
        assert!(model.path.starts_with("/opt/lampOS/"), "{}", model.path);
        assert_eq!(model.sha256.len(), 64);
        assert!(model.bytes > 0);
    }
    let yamnet_release =
        "https://github.com/autonomous-ai/lampOS/releases/download/models-2026-11-11/";
    let campplus = "3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx";
    let name_release =
        "https://github.com/autonomous-ai/lampOS/releases/download/models-2026-12-01/";
    let name_path = "/opt/lampOS/name/models/name.onnx";
    let semantic_release =
        "https://github.com/autonomous-ai/lampOS/releases/download/models-2026-12-08/";
    for model in &models {
        let from = if model.path.ends_with(campplus) {
            same_voice_release
        } else if model.path == name_path {
            name_release
        } else if model.path.starts_with("/opt/lampOS/ears/") {
            yamnet_release
        } else if model.path.starts_with("/opt/lampOS/memory/") {
            semantic_release
        } else {
            release
        };
        assert!(model.url.starts_with(from), "{}", model.url);
    }
    let name = models.iter().find(|m| m.path == name_path).unwrap();
    assert_eq!(name.url, format!("{name_release}name.onnx"));
    assert_eq!(name.bytes, 124_135);
    assert_eq!(
        name.sha256,
        "d09ea533d033a688f02ba625dce295bb93c66bf6f1707f77990df3a2697ecc35"
    );
    let same_voice = models.iter().find(|m| m.path.ends_with(campplus)).unwrap();
    assert_eq!(
        same_voice.path,
        format!("/opt/lampOS/voice/current/{campplus}")
    );
    assert_eq!(same_voice.url, format!("{same_voice_release}{campplus}"));
    assert_eq!(same_voice.bytes, 29_596_978);
    assert!(same_voice.archive.is_none());
    assert_eq!(
        same_voice.sha256,
        "357a834f702b80161e5b981182c038e18553c1f2ca752ed6cec2052365d4129b"
    );
    let voice_unit = include_str!("../../../deploy/product/lamp-voice.service");
    let update_unit = include_str!("../../../deploy/product/lamp-update.service");
    // The voice names the pinned model, at the path install and a round
    // place it; the updater's own unit never sets it.
    assert_eq!(
        voice_unit
            .matches(&format!(
                "\nEnvironment=LAMP_SAME_VOICE_MODEL={}\n",
                same_voice.path
            ))
            .count(),
        1
    );
    assert_eq!(
        voice_unit
            .matches("Environment=LAMP_SAME_VOICE_MODEL")
            .count(),
        1
    );
    assert!(!update_unit.contains("Environment=LAMP_SAME_VOICE_MODEL"));
    // Same-voice step 2: the product's updater fetches the pinned models,
    // CAM++ among them, so the switch is on in its own unit, once, and is
    // never carried in the voice's.
    assert!(!voice_unit.contains("LAMP_UPDATE_MODELS"));
    assert_eq!(update_unit.matches("LAMP_UPDATE_MODELS").count(), 1);
    assert_eq!(
        lamp_update::unit::environment(update_unit, lamp_update::models::SWITCH).as_deref(),
        Some("on")
    );
    let wire = include_str!("../../turn-end-wire/src/lib.rs");
    let fast = include_str!("../../turn-end/src/fast.rs");
    let find = |name: &str| models.iter().find(|m| m.path.ends_with(name)).unwrap();
    assert!(wire.contains(&find("smart-turn-v3.2-gpu.onnx").sha256));
    let runtime = find("libonnxruntime.so.1.30.0");
    assert!(fast.contains(&runtime.sha256));
    assert_eq!(runtime.bytes, 25_135_496);
    assert!(fast.contains("bytes: 25_135_496"));
    let classes = include_str!("../../ears/src/classes.rs");
    let ears = include_str!("../../../deploy/product/lamp-ears.service");
    for (name, bytes) in [("yamnet.onnx", "29_489"), ("yamnet.data", "14_917_924")] {
        let model = find(name);
        assert_eq!(model.path, format!("/opt/lampOS/ears/models/{name}"));
        assert_eq!(model.url, format!("{yamnet_release}{name}"));
        assert!(classes.contains(&model.sha256), "{name}");
        assert_eq!(model.bytes.to_string(), bytes.replace('_', ""), "{name}");
        assert!(
            classes.contains(&format!("BYTES: u64 = {bytes};")),
            "{name}"
        );
        assert!(model.archive.is_none());
    }
    assert!(ears.contains(&format!(
        "\nEnvironment=LAMP_EARS_CLASSES_MODEL={}\n",
        find("yamnet.onnx").path
    )));
    let eyes = include_str!("../../../deploy/product/lamp-eyes.service");
    for name in [
        "face_detection_yunet_2023mar.onnx",
        "face_recognition_sface_2021dec.onnx",
    ] {
        assert!(
            eyes.contains(&format!("/opt/lampOS/eyes/models/{name}")),
            "{name}"
        );
        find(name);
    }
    assert!(
        include_str!("../../../deploy/product/lamp-name.service")
            .contains("--models /opt/lampOS/name/models")
    );
    // The mesh and Blendshape V2 (#1671, #2799): placed beside YuNet and
    // SFace at the eyes' own pins, and passed by the product's unit, so how
    // a face seems is read by Blendshape V2 on every lamp.
    for (name, pin) in [
        ("face_mesh_v2.onnx", include_str!("../../eyes/src/mesh.rs")),
        (
            "face_blendshapes.onnx",
            include_str!("../../eyes/src/blendshapes.rs"),
        ),
    ] {
        let model = find(name);
        assert_eq!(model.path, format!("/opt/lampOS/eyes/models/{name}"));
        assert!(pin.contains(&model.sha256), "{name}");
    }
    assert!(eyes.contains(
        "--mouth-model /opt/lampOS/eyes/models/face_mesh_v2.onnx --seems-blendshapes /opt/lampOS/eyes/models/face_blendshapes.onnx"
    ));
    assert_eq!(find("face_mesh_v2.onnx").bytes, 4_915_552);
    assert_eq!(find("face_blendshapes.onnx").bytes, 1_882_583);
    // FER+ stays out of the product (#2799): its training pictures are for
    // research only, so no lamp is given it or runs it, and the measure's
    // log is never on in the product.
    assert!(all.iter().all(|model| !model.path.contains("ferplus")));
    let start = eyes
        .lines()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    for arg in start.split_whitespace() {
        assert!(
            !["--seems", "--seems-log"].contains(&arg) && !arg.contains("ferplus"),
            "{arg}"
        );
    }
    assert!(
        include_str!("../../../deploy/product/lamp-mood.service")
            .lines()
            .any(|line| line == "Environment=LAMP_MOOD_SEEMS=on")
    );
}

/// A light show a person asks for comes with the product (#5745): Light
/// show is out of `PRODUCT_SKILLS_OFF` and installed as its own file, on,
/// with its three shows, so a customer's "do a light show" plays one.
#[test]
fn the_product_plays_a_light_show_when_asked() {
    assert!(install::PRODUCT_SKILLS.contains(&"light-show"));
    assert!(
        !install::PRODUCT_SKILLS_OFF
            .iter()
            .any(|(off, _)| *off == "light-show")
    );
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    for file in [
        "skill.toml",
        "shows/calm.toml",
        "shows/music.toml",
        "shows/party.toml",
    ] {
        assert_eq!(
            fs::read(lamp.on(&format!("/var/lib/lampOS/skills/light-show/{file}"))).unwrap(),
            fs::read(skills_root().join("light-show").join(file)).unwrap(),
            "{file}"
        );
    }
    assert!(
        lamp_skills::load(&lamp.on("/var/lib/lampOS/skills/light-show"))
            .unwrap()
            .enabled
    );
}

/// Music sway and watch you leave are core skills on in the product (#2834):
/// installed on, out of `PRODUCT_SKILLS_OFF`, and the eyes say `room/stood_up`
/// (`LAMP_ACTIVITY=place`, by place only), which watch you leave reads.
/// Music sway reads the ears' sound classes, on in the product since #5748
/// with the pinned YAMNet install places
/// (`the_product_ears_score_room_sounds_for_music_sway`). Both stay quiet at
/// night by their own `[quiet]`.
#[test]
fn music_sway_and_watch_you_leave_are_on_in_the_product() {
    let skills = ["music-sway", "watch-you-leave"];
    for skill in skills {
        assert!(install::PRODUCT_SKILLS.contains(&skill), "{skill}");
        assert!(
            !install::PRODUCT_SKILLS_OFF
                .iter()
                .any(|(off, _)| *off == skill),
            "{skill}"
        );
        let toml = fs::read_to_string(skills_root().join(skill).join("skill.toml")).unwrap();
        assert!(toml.contains("\n[quiet]"), "{skill} is quiet at night");
    }
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    for skill in skills {
        assert_eq!(
            fs::read(lamp.on(&format!("/var/lib/lampOS/skills/{skill}/skill.toml"))).unwrap(),
            fs::read(skills_root().join(skill).join("skill.toml")).unwrap(),
            "{skill} is installed as its own file, turned on"
        );
    }
    let set = |unit: &str, line: &str| unit.lines().any(|each| each.trim() == line);
    let eyes = include_str!("../../../deploy/product/lamp-eyes.service");
    assert!(set(eyes, "Environment=LAMP_BUS=on"));
    // By place only: the unit passes `--recogniser`, and `on` would tell
    // the sitter by face print, which waits for its privacy read (eyes.md).
    assert!(set(eyes, "Environment=LAMP_ACTIVITY=place"));
    assert!(eyes.contains("--recogniser"));
}

/// Meaning search's model (#9388): both files placed in one folder from
/// `models-2026-12-08`, and the folder and both SHA-256s named once by the
/// product's lamp-memory unit, which reads them with the switch on
/// (`the_product_finds_memory_by_meaning`); `LAMP_MEMORY_SEMANTIC_BACKEND` is
/// set in no product unit, so the local backend reads this model.
#[test]
fn memorys_meaning_model_is_pinned_where_its_unit_names_it() {
    let models = install::models().unwrap();
    let find = |path: &str| models.iter().find(|m| m.path == path).unwrap();
    let dir = "/opt/lampOS/memory/models/semantic";
    let model = find(&format!("{dir}/model.onnx"));
    let tokenizer = find(&format!("{dir}/tokenizer.json"));
    assert_eq!(model.bytes, 90_405_214);
    assert_eq!(tokenizer.bytes, 466_247);
    let memory = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-memory.service")
        .unwrap()
        .1;
    let service = section(memory, "Service");
    for line in [
        format!("Environment=LAMP_MEMORY_SEMANTIC_MODEL={dir}"),
        format!(
            "Environment=LAMP_MEMORY_SEMANTIC_MODEL_SHA256={}",
            model.sha256
        ),
        format!(
            "Environment=LAMP_MEMORY_SEMANTIC_TOKENIZER_SHA256={}",
            tokenizer.sha256
        ),
    ] {
        assert_eq!(
            service.iter().filter(|l| ***l == *line).count(),
            1,
            "{line}"
        );
    }
    for (unit, text) in install::PRODUCT {
        assert!(
            !text.contains("Environment=LAMP_MEMORY_SEMANTIC_BACKEND="),
            "{unit} sets meaning search's backend"
        );
    }
}

/// The product's ears score room sounds (#5748, the lead's ask, 9 Nov), on
/// the privacy route and with the model's absolute path, so music sway has
/// `ears/classes` to read.
#[test]
fn the_product_ears_score_room_sounds_for_music_sway() {
    let ears = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-ears.service")
        .unwrap()
        .1;
    let service = section(ears, "Service");
    for line in [
        "Environment=LAMP_EARS_CLASSES=on",
        "Environment=LAMP_PRIVACY_CONTROLS=on",
        "Environment=LAMP_EARS_CLASSES_MODEL=/opt/lampOS/ears/models/yamnet.onnx",
    ] {
        assert!(service.contains(&line), "the ears lack {line}");
    }
}

/// Light scenes and Point the light come with the product (#5744): out of
/// `PRODUCT_SKILLS_OFF`, installed as their own files, turned on, and
/// reached through `use_skill` (`LAMP_USE_SKILL=on`), so their functions
/// take no product session past its 32.
#[test]
fn light_scenes_and_point_light_are_on_in_the_product() {
    let skills = ["light-scenes", "point-light"];
    let off = |skill: &str| {
        install::PRODUCT_SKILLS_OFF
            .iter()
            .any(|(name, _)| *name == skill)
    };
    for skill in skills {
        assert!(install::PRODUCT_SKILLS.contains(&skill), "{skill}");
        assert!(!off(skill), "{skill}");
    }
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    for skill in skills {
        assert_eq!(
            fs::read(lamp.on(&format!("/var/lib/lampOS/skills/{skill}/skill.toml"))).unwrap(),
            fs::read(skills_root().join(skill).join("skill.toml")).unwrap(),
            "{skill} is installed as its own file, turned on"
        );
    }
    let voice = include_str!("../../../deploy/product/lamp-voice.service");
    assert!(
        voice
            .lines()
            .any(|line| line.trim() == "Environment=LAMP_USE_SKILL=on")
    );
}

/// Where the product's voice finds its recorded lines (#1844).
const NOTICES: &str = "/opt/lampOS/voice/notices/";

/// #1844 (lamp-06c1, 20 Oct): the product unit named a notice folder
/// nothing filled, so the offline line and "back online" were silent. Now
/// install places the recordings and their manifest, from their own
/// release, in the folder the product voice reads: since #3743 five, with
/// the Wi-Fi helper's recovery line.
#[test]
fn install_places_the_voices_recorded_lines_where_the_product_voice_reads_them() {
    let all = install::models().unwrap();
    let release = "https://github.com/autonomous-ai/lampOS/releases/download/notices-2026-11-03/";
    let mut placed: Vec<&str> = all
        .iter()
        .filter_map(|model| model.path.strip_prefix(NOTICES))
        .collect();
    placed.sort_unstable();
    assert_eq!(
        placed,
        [
            "back-online.en-US.wav",
            "manifest.json",
            "provider-unavailable.en-US.wav",
            "voice-service-unreachable.en-US.wav",
            "wifi-lost.en-US.wav",
            "wifi-recovering.en-US.wav",
        ]
    );
    for model in all.iter().filter(|model| model.path.starts_with(NOTICES)) {
        let file = model.path.strip_prefix(NOTICES).unwrap();
        assert_eq!(model.url, format!("{release}{file}"));
        assert!(model.archive.is_none(), "{file}");
    }
    let voice = include_str!("../../../deploy/product/lamp-voice.service");
    let start = voice
        .lines()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    assert!(
        start.contains(&format!(
            " --failure-notice-dir {} --failure-notice-language en-US",
            NOTICES.trim_end_matches('/')
        )),
        "{start}"
    );
}

/// #2943: a lamp moved from V1 gets no `lamp-update install` and its
/// package carries no notices, so `lamp-keeper prepare` places the same
/// pinned lines, by install's own fetch and check, in the folder the
/// generic voice unit names. Only a missing line is fetched: one at its pin
/// is left, one that isn't is kept and said, and one that can't be had is
/// said while the rest are still placed. Nothing is refused, and nothing
/// goes under `/opt/lampOS`.
#[test]
fn prepare_places_the_recorded_lines_a_moved_lamps_voice_reads() {
    let root = tempfile::tempdir().unwrap();
    let at = |name: &str| {
        root.path()
            .join(install::NOTICES_MOVED.trim_start_matches('/'))
            .join(name)
    };
    let line = |name: &str, bytes: &[u8]| manifest::Model {
        path: format!("{NOTICES}{name}"),
        url: format!("https://release.test/{name}"),
        bytes: bytes.len() as u64,
        sha256: sha256_hex(bytes),
        archive: None,
    };
    let models = [
        line("manifest.json", b"{\"lines\":1}"),
        line("provider-unavailable.en-US.wav", b"the service's line"),
        line("back-online.en-US.wav", b"back online"),
        line("wifi-lost.en-US.wav", b"no wifi"),
        line("voice-service-unreachable.en-US.wav", b"unreachable"),
        // Not a notice: never placed by prepare.
        manifest::Model {
            path: "/opt/lampOS/eyes/models/eyes.onnx".into(),
            ..line("eyes.onnx", b"eyes")
        },
    ];
    let mut channel = FakeChannel::default();
    for (name, bytes) in [
        ("manifest.json", &b"{\"lines\":1}"[..]),
        ("provider-unavailable.en-US.wav", b"the service's line"),
        ("back-online.en-US.wav", b"back online"),
        ("wifi-lost.en-US.wav", b"no wifi"),
        ("eyes.onnx", b"eyes"),
    ] {
        channel
            .files
            .insert(format!("https://release.test/{name}"), bytes.to_vec());
    }
    // One already at its pin, one the lamp's own.
    fs::create_dir_all(at("")).unwrap();
    fs::write(at("back-online.en-US.wav"), b"back online").unwrap();
    fs::write(at("wifi-lost.en-US.wav"), b"a line of its own").unwrap();
    let mut said = Vec::new();
    let wrote = install::place_moved_notices_of(&models, root.path(), &mut channel, &mut |line| {
        said.push(line.to_owned())
    });
    let moved = |name: &str| format!("{}/{name}", install::NOTICES_MOVED);
    assert_eq!(
        wrote,
        [
            moved("manifest.json"),
            moved("provider-unavailable.en-US.wav")
        ]
    );
    assert_eq!(fs::read(at("manifest.json")).unwrap(), b"{\"lines\":1}");
    assert_eq!(
        fs::read(at("provider-unavailable.en-US.wav")).unwrap(),
        b"the service's line"
    );
    assert_eq!(
        fs::read(at("wifi-lost.en-US.wav")).unwrap(),
        b"a line of its own"
    );
    assert!(!at("voice-service-unreachable.en-US.wav").exists());
    assert!(!root.path().join("opt").exists());
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(at("manifest.json"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o644);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[0].starts_with(&format!("kept {}", moved("wifi-lost.en-US.wav")))
            && said[0].ends_with("remove it and run prepare again to take the pin"),
        "{said:?}"
    );
    assert!(
        said[1].starts_with(&format!(
            "{} could not be had",
            moved("voice-service-unreachable.en-US.wav")
        )) && said[1].contains("sigh"),
        "{said:?}"
    );
    // Again: everything there is left, and only the missing one is tried.
    said.clear();
    let wrote = install::place_moved_notices_of(&models, root.path(), &mut channel, &mut |line| {
        said.push(line.to_owned())
    });
    assert!(wrote.is_empty(), "{wrote:?}");
    assert_eq!(said.len(), 2, "{said:?}");
}

/// The pinned lines `lamp-keeper prepare` places are install's own: the
/// six under the product's folder (five lines and their manifest, #3743),
/// nothing else.
#[test]
fn a_moved_lamp_is_given_the_product_voices_lines() {
    let root = tempfile::tempdir().unwrap();
    let mut channel = FakeChannel::default();
    let mut said = Vec::new();
    let wrote = install::place_moved_notices(root.path(), &mut channel, &mut |line| {
        said.push(line.to_owned())
    });
    assert!(wrote.is_empty());
    assert_eq!(said.len(), 6, "{said:?}");
    for line in &said {
        assert!(line.starts_with(install::NOTICES_MOVED), "{line}");
    }
}

const PINS: &str = "/etc/lampOS/controls/controls-pins.json";

/// The reviewer's P1 on #2143: a lamp whose pins are its own (the
/// factory's head pads, before this build) keeps them, and gains the
/// build's `privacy` section, which the product's units now select; without
/// it Controls has no privacy source and the lamp never hears. Everything
/// else is kept, it is said, and installing again changes nothing. A pins
/// file that isn't a JSON object is left, and said.
#[test]
fn a_lamps_own_pins_gain_the_privacy_section_and_keep_the_rest() {
    let mut lamp = Lamp::new(188, &[]);
    let own = r#"{
  "chip": "/dev/gpiochip0",
  "buttons": [{"name": "primary", "line": 99, "active_low": true, "pull": "up"}],
  "head_pads": [{"name": "head-1", "line": 41, "active_low": true, "pull": "up"}],
  "every_ms": 5,
  "reset": {"name": "reset", "line": 100, "active_low": true, "pull": "up"},
  "legacy_head": true
}
"#;
    fs::create_dir_all(lamp.on(PINS).parent().unwrap()).unwrap();
    fs::write(lamp.on(PINS), own).unwrap();
    let first = lamp.install().unwrap();
    let pins: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(lamp.on(PINS)).unwrap()).unwrap();
    assert_eq!(
        pins["privacy"],
        serde_json::json!({"chip": "/dev/gpiochip1", "line": 9, "active_low": true, "pull": "up"})
    );
    let mut kept = pins.clone();
    kept.as_object_mut().unwrap().remove("privacy");
    // Its `legacy_head` goes too, as the build's pins have none (#711).
    let mut own_now = serde_json::from_str::<serde_json::Value>(own).unwrap();
    own_now.as_object_mut().unwrap().remove("legacy_head");
    assert_eq!(kept, own_now);
    assert!(
        lamp.said.iter().any(|line| line.starts_with(&format!(
            "took the old engine's head (legacy_head) out of {PINS}"
        ))),
        "{:?}",
        lamp.said
    );
    assert!(
        first.changed.contains(&format!("wrote {PINS}")),
        "{:?}",
        first.changed
    );
    assert!(
        lamp.said
            .iter()
            .any(|line| line.starts_with(&format!("added the privacy section to {PINS}"))),
        "{:?}",
        lamp.said
    );
    let added = fs::read_to_string(lamp.on(PINS)).unwrap();
    lamp.said.clear();
    let again = lamp.install().unwrap();
    assert_eq!(fs::read_to_string(lamp.on(PINS)).unwrap(), added);
    assert!(
        !again.changed.contains(&format!("wrote {PINS}")),
        "{:?}",
        again.changed
    );
    // Not a JSON object: left as it is, and said.
    let mut odd = Lamp::new(189, &[]);
    fs::create_dir_all(odd.on(PINS).parent().unwrap()).unwrap();
    fs::write(odd.on(PINS), "[]\n").unwrap();
    odd.install().unwrap();
    assert_eq!(fs::read_to_string(odd.on(PINS)).unwrap(), "[]\n");
    assert!(
        odd.said
            .iter()
            .any(|line| line.starts_with(&format!("{PINS} is not a JSON object"))),
        "{:?}",
        odd.said
    );
}

const CONTROLS: &str = "/etc/lampOS/controls/controls.json";

/// #1798: a lamp's own pins file still naming the old guess, head pads on
/// lines 37 and 96 (lamp-52e6's and lamp-cb94's, which read no touch on
/// them), gets the build's: every line a pad is wired to. Its own Controls
/// settings, naming two pads, name the same four, so a Controls put back
/// from before this, which wants both alike, still starts. Everything else
/// is kept, and installing again changes nothing. Pins the factory step
/// wrote (with each pad's baseline) and a settings file naming other pads
/// are kept.
#[test]
fn a_lamps_own_pins_on_the_old_guess_get_every_head_line() {
    let product: serde_json::Value =
        serde_json::from_str(SETTINGS.iter().find(|(path, _)| *path == PINS).unwrap().1).unwrap();
    let lines: Vec<_> = product["head_pads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pad| pad["line"].as_u64().unwrap())
        .collect();
    assert_eq!(lines, [37, 96, 97, 98]);
    let guessed = r#"{
  "chip": "/dev/gpiochip0",
  "buttons": [{"name": "primary", "line": 99, "active_low": true, "pull": "up"}],
  "head_pads": [
    {"name": "head-1", "line": 37, "active_low": false, "pull": "down"},
    {"name": "head-2", "line": 96, "active_low": false, "pull": "down"}
  ],
  "every_ms": 5,
  "reset": {"name": "reset", "line": 100, "active_low": true, "pull": "up"},
  "legacy_head": true,
  "privacy": {"chip": "/dev/gpiochip1", "line": 9, "active_low": true, "pull": "up"}
}
"#;
    let own_controls = r#"{"enabled": true, "buttons": ["primary"], "head_pads": ["head-1", "head-2"], "base_selected_mask": null}
"#;
    let read = |lamp: &Lamp, path: &str| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(lamp.on(path)).unwrap()).unwrap()
    };
    let mut lamp = Lamp::new(190, &[]);
    fs::create_dir_all(lamp.on(PINS).parent().unwrap()).unwrap();
    fs::write(lamp.on(PINS), guessed).unwrap();
    fs::write(lamp.on(CONTROLS), own_controls).unwrap();
    let first = lamp.install().unwrap();
    let mut pins = read(&lamp, PINS);
    assert_eq!(pins["head_pads"], product["head_pads"]);
    pins["head_pads"] =
        serde_json::from_str::<serde_json::Value>(guessed).unwrap()["head_pads"].clone();
    // And no `legacy_head`, as the build's pins have none (#711).
    let mut guessed_now = serde_json::from_str::<serde_json::Value>(guessed).unwrap();
    guessed_now.as_object_mut().unwrap().remove("legacy_head");
    assert_eq!(pins, guessed_now);
    let mut controls = read(&lamp, CONTROLS);
    assert_eq!(
        controls["head_pads"],
        serde_json::json!(["head-1", "head-2", "head-3", "head-4"])
    );
    controls["head_pads"] = serde_json::json!(["head-1", "head-2"]);
    assert_eq!(
        controls,
        serde_json::from_str::<serde_json::Value>(own_controls).unwrap()
    );
    for path in [PINS, CONTROLS] {
        assert!(
            first.changed.contains(&format!("wrote {path}")),
            "{:?}",
            first.changed
        );
    }
    for said in [
        format!("put the build's head pads, every line a pad is wired to, in {PINS}"),
        format!("named the same head pads in {CONTROLS}"),
    ] {
        assert!(
            lamp.said.iter().any(|line| line.starts_with(&said)),
            "{said}: {:?}",
            lamp.said
        );
    }
    // Controls takes the two files together.
    let wiring: lamp_controls::touch_pins::TouchPinsConfig =
        serde_json::from_value(read(&lamp, PINS)).unwrap();
    let settings: lamp_controls::engine::Config =
        serde_json::from_value(read(&lamp, CONTROLS)).unwrap();
    wiring.check(&settings).unwrap();
    let (pins, controls) = (
        fs::read_to_string(lamp.on(PINS)).unwrap(),
        fs::read_to_string(lamp.on(CONTROLS)).unwrap(),
    );
    let again = lamp.install().unwrap();
    assert_eq!(fs::read_to_string(lamp.on(PINS)).unwrap(), pins);
    assert_eq!(fs::read_to_string(lamp.on(CONTROLS)).unwrap(), controls);
    assert!(
        !again
            .changed
            .iter()
            .any(|line| line.starts_with("wrote /etc/lampOS/controls/")),
        "{:?}",
        again.changed
    );

    // The factory step's pins, the same lines with each pad's baseline, are
    // this unit's own and stay; so do settings naming other pads.
    let factory = guessed.replace(
        "  \"every_ms\": 5,",
        "  \"every_ms\": 5,\n  \"head_rest\": [{\"name\": \"head-1\", \"rest\": \"low\", \"reads\": \"level\"}, {\"name\": \"head-2\", \"rest\": \"low\", \"reads\": \"level\"}],",
    );
    assert_ne!(factory, guessed);
    let other_controls = own_controls.replace("\"head-2\"]", "\"head-9\"]");
    let mut found = Lamp::new(191, &[]);
    fs::create_dir_all(found.on(PINS).parent().unwrap()).unwrap();
    fs::write(found.on(PINS), &factory).unwrap();
    fs::write(found.on(CONTROLS), &other_controls).unwrap();
    found.install().unwrap();
    // Its head pads and baseline stay; only `legacy_head` goes (#711).
    let mut factory_now = serde_json::from_str::<serde_json::Value>(&factory).unwrap();
    factory_now.as_object_mut().unwrap().remove("legacy_head");
    assert_eq!(read(&found, PINS), factory_now);
    assert_eq!(
        fs::read_to_string(found.on(CONTROLS)).unwrap(),
        other_controls
    );
}

/// The reviewer's case on #815: install, move the primary button to
/// another line on this lamp, install the same build again. The lamp's
/// line stays, it is said, and nothing else is written or asked.
#[test]
fn a_setting_changed_on_the_lamp_is_kept_when_install_runs_again() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    let pins = fs::read_to_string(lamp.on(PINS)).unwrap();
    let ours = pins.replace("\"line\": 99", "\"line\": 100");
    assert_ne!(ours, pins);
    let parsed: serde_json::Value = serde_json::from_str(&ours).unwrap();
    assert_eq!(parsed["buttons"][0]["line"], 100);
    fs::write(lamp.on(PINS), &ours).unwrap();
    let before = tree(&lamp.root);
    let calls = lamp.host.calls.len();
    lamp.said.clear();

    let again = lamp.install().unwrap();
    assert_eq!(fs::read_to_string(lamp.on(PINS)).unwrap(), ours);
    assert_eq!(again.changed, Vec::<String>::new());
    assert_eq!(tree(&lamp.root), before);
    assert_eq!(lamp.host.calls.len(), calls, "nothing asked of the machine");
    assert!(
        lamp.said
            .iter()
            .any(|line| line.starts_with(&format!("kept {PINS}"))),
        "{:?}",
        lamp.said
    );
}

/// lamp-cb94 (the first builder on #705, 12:13): its settings were there
/// before any install, install's own bytes but closed (0600), so the parts
/// run as `lampos` never read them and Controls and Expression failed.
/// Install takes such a default for its own and opens it; a lamp's own
/// closed setting is kept as it is, and said.
#[test]
fn a_default_found_closed_is_opened_and_a_lamps_own_found_closed_is_said() {
    use std::os::unix::fs::PermissionsExt;
    const CONTROLS: &str = "/etc/lampOS/controls/controls.json";
    let mut lamp = Lamp::new(188, &[]);
    let default = SETTINGS.iter().find(|(path, _)| *path == PINS).unwrap().1;
    let own = "{\"the lamp's\": \"own\"}\n";
    // A product unit with the build's bytes, closed: `put()`'s equal bytes.
    let (name, text) = PRODUCT[0];
    let unit = format!("{}{name}", install::UNITS);
    // A unit linked to the same bytes elsewhere: the link's target is left.
    let (linked_name, linked_text) = PRODUCT[1];
    let linked = format!("{}{linked_name}", install::UNITS);
    let target = lamp.root.join("elsewhere");
    fs::write(&target, linked_text).unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
    fs::create_dir_all(lamp.on(install::UNITS)).unwrap();
    std::os::unix::fs::symlink(&target, lamp.on(&linked)).unwrap();
    fs::create_dir_all(lamp.on("/etc/lampOS/controls")).unwrap();
    for (path, text) in [(PINS, default), (CONTROLS, own), (unit.as_str(), text)] {
        fs::write(lamp.on(path), text).unwrap();
        fs::set_permissions(lamp.on(path), fs::Permissions::from_mode(0o600)).unwrap();
    }

    let first = lamp.install().unwrap();
    assert_eq!(mode_of(&lamp.on(PINS)), 0o644);
    assert_eq!(fs::read_to_string(lamp.on(PINS)).unwrap(), default);
    assert_eq!(lamp.state().settings[PINS], sha256_hex(default.as_bytes()));
    assert!(
        first.changed.contains(&format!("made {PINS} 644, was 600")),
        "{:?}",
        first.changed
    );
    assert_eq!(mode_of(&lamp.on(&unit)), 0o644);
    assert!(first.changed.contains(&format!("made {unit} 644, was 600")));
    assert!(fs::symlink_metadata(lamp.on(&linked)).unwrap().is_symlink());
    assert_eq!(mode_of(&target), 0o600);
    assert_eq!(mode_of(&lamp.on(CONTROLS)), 0o600);
    assert_eq!(fs::read_to_string(lamp.on(CONTROLS)).unwrap(), own);
    let closed = format!("{CONTROLS} is closed to other users (600)");
    assert!(
        lamp.said.iter().any(|line| line.starts_with(&closed)),
        "{:?}",
        lamp.said
    );
    assert!(
        !lamp
            .said
            .iter()
            .any(|line| line.contains(&format!("{PINS} is closed"))),
        "{:?}",
        lamp.said
    );

    // Once open, nothing more to do; the lamp's own is still said.
    lamp.said.clear();
    let again = lamp.install().unwrap();
    assert_eq!(again.changed, Vec::<String>::new());
    assert!(lamp.said.iter().any(|line| line.starts_with(&closed)));
}

/// The private half (the reviewer on #1293): the device key found with
/// V1's key but open (0644) is narrowed to 0600, and the key is in no line
/// said or changed.
#[test]
fn a_device_key_found_open_is_narrowed_and_never_said() {
    use std::os::unix::fs::PermissionsExt;
    const KEY: &str = "dev-key-0123456789abcdef";
    let mut lamp = Lamp::new(188, &[]);
    fs::create_dir_all(lamp.on("/root/config")).unwrap();
    fs::write(
        lamp.on(install::V1_CONFIG),
        format!(r#"{{"llm_api_key": "{KEY}", "device_id": "lamp-06c1"}}"#),
    )
    .unwrap();
    let credential = install::CREDENTIAL_PATH;
    fs::create_dir_all(lamp.on(credential).parent().unwrap()).unwrap();
    fs::write(lamp.on(credential), KEY).unwrap();
    fs::set_permissions(lamp.on(credential), fs::Permissions::from_mode(0o644)).unwrap();

    let first = lamp.install().unwrap();
    assert_eq!(fs::read_to_string(lamp.on(credential)).unwrap(), KEY);
    assert_eq!(mode_of(&lamp.on(credential)), 0o600);
    assert!(
        first
            .changed
            .contains(&format!("made {credential} 600, was 644")),
        "{:?}",
        first.changed
    );
    for line in first.changed.iter().chain(&lamp.said) {
        assert!(!line.contains(KEY), "{line}");
    }
}

/// #811: `--setup on` writes setup's two settings, exactly the setup crate's
/// own-page and product reset files, so `lamp-setup.service` starts on a
/// blank lamp with no file by hand. Without it, none is written. A serve
/// file changed on the lamp is kept as any setting is.
#[test]
fn setup_settings_are_written_only_with_setup_on_and_kept_once_changed() {
    let serve = "/etc/lampOS/setup/serve.json";
    let reset = "/etc/lampOS/setup/reset-plan.json";
    let mut off = Lamp::new(188, &[]);
    off.install().unwrap();
    assert!(!off.on(serve).exists() && !off.on(reset).exists());

    let mut lamp = Lamp::new(188, &[]);
    lamp.config.setup = true;
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(serve)).unwrap(),
        include_str!("../../setup/fixtures/serve-own-page.json")
    );
    let plan: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(lamp.on(reset)).unwrap()).unwrap();
    assert_eq!(
        plan["stop"],
        serde_json::json!(["/usr/bin/systemctl", "stop", "lampos.target"])
    );
    let before = tree(&lamp.root);
    assert_eq!(lamp.install().unwrap().changed, Vec::<String>::new());
    assert_eq!(tree(&lamp.root), before);

    let ours = fs::read_to_string(lamp.on(serve))
        .unwrap()
        .replace("\"US\"", "\"SG\"");
    fs::write(lamp.on(serve), &ours).unwrap();
    lamp.said.clear();
    assert_eq!(lamp.install().unwrap().changed, Vec::<String>::new());
    assert_eq!(fs::read_to_string(lamp.on(serve)).unwrap(), ours);
    assert!(
        lamp.said
            .iter()
            .any(|line| line.starts_with(&format!("kept {serve}")))
    );
}

/// #811, found on lamp-06c1: the lock folders are what the body and the eyes
/// accept (each 0700 and the parts' own, under a parent nobody else may
/// write), and the voice's sessions folder, which its unit names and nothing
/// else makes, is there.
#[test]
fn tmpfiles_make_lock_folders_the_parts_accept_and_the_voices_sessions_folder() {
    let lines: Vec<Vec<&str>> = install::TMPFILES
        .lines()
        .filter(|line| line.starts_with("d "))
        .map(|line| line.split_whitespace().collect())
        .collect();
    let line = |path: &str| {
        lines
            .iter()
            .find(|fields| fields[1] == path)
            .unwrap_or_else(|| panic!("no tmpfiles line for {path}"))
            .clone()
    };
    let parent = line("/run/lampos-locks");
    assert_eq!(u32::from_str_radix(parent[2], 8).unwrap() & 0o022, 0);
    assert_eq!(parent[3], "root");
    for lock in ["/run/lampos-locks/motor", "/run/lampos-locks/camera"] {
        assert_eq!(line(lock)[2..4], ["0700", install::USER]);
    }
    assert_eq!(
        line("/var/lib/lampOS/voice/sessions")[2..4],
        ["0700", "root"]
    );
    let voice = install::PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-voice.service")
        .unwrap()
        .1;
    assert!(voice.contains("/var/lib/lampOS/voice/sessions/${INVOCATION_ID}"));
}

/// The reviewer on #1913, 19:50: the tmpfiles install writes are recorded,
/// so a build's newer tmpfiles reach the lamp.
#[test]
fn install_records_the_tmpfiles_it_writes() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    assert_eq!(
        lamp.state().settings[install::TMPFILES_PATH],
        sha256_hex(install::TMPFILES.as_bytes())
    );
}

/// A newer build's default reaches a setting nobody changed; a setting
/// changed on the lamp, or there before any install, keeps the lamp's
/// bytes; a setting that is missing is written.
#[test]
fn a_newer_default_replaces_only_a_setting_nobody_changed() {
    let lamp = Lamp::new(188, &[]);
    let (untouched, changed_here, there_before, missing) = (
        "/etc/lampOS/a/untouched.json",
        "/etc/lampOS/a/changed.json",
        "/etc/lampOS/a/before.json",
        "/etc/lampOS/a/missing.json",
    );
    fs::create_dir_all(lamp.on("/etc/lampOS/a")).unwrap();
    fs::write(lamp.on(there_before), "the lamp's own\n").unwrap();
    let mut written = State::default();
    let mut said = Vec::new();
    let mut run = |defaults: &[(&str, &str)], written: &mut State| {
        let mut changed = Vec::new();
        install::settings(
            &lamp.config,
            defaults,
            written,
            &mut changed,
            &mut |line| said.push(line.to_owned()),
            &mut |_| Ok(()),
        )
        .unwrap();
        changed
    };

    let first = run(
        &[
            (untouched, "one\n"),
            (changed_here, "one\n"),
            (there_before, "one\n"),
        ],
        &mut written,
    );
    assert_eq!(
        first,
        [
            format!("wrote {untouched}"),
            format!("wrote {changed_here}")
        ]
    );
    assert!(!written.settings.contains_key(there_before));
    fs::write(lamp.on(changed_here), "mine\n").unwrap();

    let second = run(
        &[
            (untouched, "two\n"),
            (changed_here, "two\n"),
            (there_before, "two\n"),
            (missing, "two\n"),
        ],
        &mut written,
    );
    assert_eq!(
        second,
        [format!("wrote {untouched}"), format!("wrote {missing}")]
    );
    let read = |path: &str| fs::read_to_string(lamp.on(path)).unwrap();
    assert_eq!(read(untouched), "two\n");
    assert_eq!(read(changed_here), "mine\n");
    assert_eq!(read(there_before), "the lamp's own\n");
    assert_eq!(read(missing), "two\n");
    assert_eq!(written.settings[untouched], sha256_hex(b"two\n"));
    assert_eq!(
        written.settings[changed_here],
        sha256_hex(b"one\n"),
        "left as it was"
    );

    // Set back to the default by hand, it is the default's again, and the
    // next build's default replaces it.
    fs::write(lamp.on(changed_here), "two\n").unwrap();
    assert!(run(&[(changed_here, "two\n")], &mut written).is_empty());
    assert_eq!(written.settings[changed_here], sha256_hex(b"two\n"));
    assert_eq!(
        run(&[(changed_here, "three\n")], &mut written),
        [format!("wrote {changed_here}")]
    );
    assert_eq!(read(changed_here), "three\n");

    // Said each time one was kept: the one there before, twice, and the
    // changed one once; never the others.
    let kept: Vec<&String> = said
        .iter()
        .filter(|line| line.starts_with("kept "))
        .collect();
    assert_eq!(kept.len(), 3, "{said:?}");
    assert_eq!(
        kept.iter()
            .filter(|line| line.contains(there_before))
            .count(),
        2
    );
    assert_eq!(
        kept.iter()
            .filter(|line| line.contains(changed_here))
            .count(),
        1
    );
}

impl Lamp {
    fn state(&self) -> State {
        Records::new(self.on("/var/lib/lampos-update")).peek_state()
    }
}

/// The reviewer on #815 (19:17): an install whose `systemctl enable` failed
/// left every file as it should be, so the next run changed nothing and
/// never enabled the lamp; and the settings it wrote were not recorded, so a
/// later build's default took them for the lamp's own. Now what it wrote is
/// recorded before systemd is asked, the debt with it, and the next run pays
/// it once.
#[test]
fn an_install_whose_enable_failed_enables_at_the_next_run_and_keeps_its_settings_record() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.host.failing_enables = 1;
    let why = lamp.install().unwrap_err();
    assert!(why.contains("Failed to connect to bus"), "{why}");
    let state = lamp.state();
    assert!(state.systemd_owed);
    assert_eq!(state.installed.as_ref().map(|b| b.sequence), Some(188));
    for (path, text) in SETTINGS {
        assert_eq!(state.settings[*path], sha256_hex(text.as_bytes()), "{path}");
    }

    let calls = lamp.host.calls.len();
    let again = lamp.install().unwrap();
    assert_eq!(again.changed.len(), 1, "{:?}", again.changed);
    assert!(
        again.changed[0].starts_with("enabled "),
        "{:?}",
        again.changed
    );
    let asked: Vec<&str> = lamp.host.calls[calls..]
        .iter()
        .map(|call| call.split(' ').next().unwrap())
        .collect();
    assert_eq!(asked, ["tmpfiles", "enable"]);
    assert!(!lamp.state().systemd_owed);

    // Paid once: a third run asks nothing.
    let calls = lamp.host.calls.len();
    assert!(lamp.install().unwrap().changed.is_empty());
    assert_eq!(lamp.host.calls.len(), calls);

    // The default the failed run wrote is still known as install's: a later
    // build's default replaces it.
    let (path, _) = SETTINGS[2];
    let mut written = lamp.state();
    let mut changed = Vec::new();
    install::settings(
        &lamp.config,
        &[(path, "{}\n")],
        &mut written,
        &mut changed,
        &mut |_| {},
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(changed, [format!("wrote {path}")]);
}

/// A setting that cannot be read stops the install before any setting is
/// written; out of the way, the next run writes and records them all.
#[test]
fn a_setting_in_the_way_stops_the_install_before_any_is_written() {
    let mut lamp = Lamp::new(188, &[]);
    let (last, _) = SETTINGS[SETTINGS.len() - 1];
    // A folder where the file goes: it cannot be read or written over.
    fs::create_dir_all(lamp.on(last).join("in-the-way")).unwrap();
    let why = lamp.install().unwrap_err();
    assert!(why.starts_with(last), "{why}");
    for (path, _) in &SETTINGS[..SETTINGS.len() - 1] {
        assert!(!lamp.on(path).exists(), "{path}");
    }

    fs::remove_dir_all(lamp.on(last)).unwrap();
    lamp.install().unwrap();
    let state = lamp.state();
    assert!(state.settings_writing.is_empty(), "{state:?}");
    for (path, text) in SETTINGS {
        assert_eq!(state.settings[*path], sha256_hex(text.as_bytes()), "{path}");
    }
}

/// A later setting's write that fails leaves the earlier ones written and
/// still known as install's, from what was recorded before the first write:
/// a newer default replaces them.
#[test]
fn settings_written_before_one_that_fails_are_still_installs() {
    let lamp = Lamp::new(188, &[]);
    let (first, second) = ("/etc/lampOS/a/first.json", "/etc/lampOS/a/second.json");
    let mut state = State::default();
    let mut saved: Vec<State> = Vec::new();
    let failed = install::settings(
        &lamp.config,
        &[(first, "one\n"), (second, "one\n")],
        &mut state,
        &mut Vec::new(),
        &mut |_| {},
        &mut |state| {
            saved.push(state.clone());
            // Once the intent is saved, something takes the second's place.
            fs::create_dir_all(lamp.on(second).join("in-the-way")).unwrap();
            Ok(())
        },
    );
    assert!(failed.unwrap_err().starts_with(second));
    assert_eq!(fs::read_to_string(lamp.on(first)).unwrap(), "one\n");
    // What is on disk is the intent: the final record was never made.
    assert_eq!(saved.len(), 1);
    let mut on_disk = saved.remove(0);
    assert!(!on_disk.settings.contains_key(first));

    fs::remove_dir_all(lamp.on(second)).unwrap();
    let mut changed = Vec::new();
    install::settings(
        &lamp.config,
        &[(first, "two\n"), (second, "two\n")],
        &mut on_disk,
        &mut changed,
        &mut |line| panic!("{line}"),
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(
        changed,
        [format!("wrote {first}"), format!("wrote {second}")]
    );
    assert!(on_disk.settings_writing.is_empty());
}

/// The reviewer on #815 (19:32): an install stopped after its units,
/// settings and zone were written but before it saved anything else (there,
/// at its "the body waits" line) left no debt, and the next run asked
/// systemd nothing. The debt is now saved before the first unit is written.
#[test]
fn an_install_stopped_after_writing_its_units_enables_at_the_next_run() {
    let mut lamp = Lamp::new(188, &[]);
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        install::install(
            &lamp.config,
            &mut lamp.channel,
            &mut lamp.host,
            &mut |line: &str| {
                if line.starts_with("the body waits") {
                    panic!("stopped here");
                }
            },
        )
    }));
    assert!(stopped.is_err());
    assert!(lamp.on("/etc/systemd/system/lamp-ears.service").exists());
    assert!(lamp.state().systemd_owed);
    assert!(
        lamp.host
            .calls
            .iter()
            .all(|call| !call.starts_with("enable"))
    );

    let again = lamp.install().unwrap();
    assert!(
        again
            .changed
            .iter()
            .any(|line| line.starts_with("enabled ")),
        "{:?}",
        again.changed
    );
    assert!(!lamp.state().systemd_owed);
}

/// A run stopped between writing a setting and recording it: the next
/// run, with a newer default, still knows the file as install's and
/// replaces it, from what was recorded before the write.
#[test]
fn a_setting_written_but_not_yet_recorded_is_still_installs() {
    let lamp = Lamp::new(188, &[]);
    let path = "/etc/lampOS/a/setting.json";
    let mut state = State::default();
    let mut saved: Vec<State> = Vec::new();
    // The first save is the intent; the run is stopped at the second, after
    // the write: what is on disk is the first.
    let stopped = install::settings(
        &lamp.config,
        &[(path, "ninety-nine\n")],
        &mut state,
        &mut Vec::new(),
        &mut |_| {},
        &mut |state| {
            saved.push(state.clone());
            if saved.len() == 2 {
                Err("stopped".into())
            } else {
                Ok(())
            }
        },
    );
    assert!(stopped.is_err());
    assert_eq!(fs::read_to_string(lamp.on(path)).unwrap(), "ninety-nine\n");
    let mut on_disk = saved[0].clone();
    assert!(!on_disk.settings.contains_key(path));

    let mut changed = Vec::new();
    install::settings(
        &lamp.config,
        &[(path, "one hundred\n")],
        &mut on_disk,
        &mut changed,
        &mut |line| panic!("{line}"),
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(changed, [format!("wrote {path}")]);
    assert_eq!(on_disk.settings[path], sha256_hex(b"one hundred\n"));
    assert!(on_disk.settings_writing.is_empty());
}

/// The reviewer on #815 (21:42): the first run writes one setting and fails
/// on the next; the second, with newer defaults, fails on its first write;
/// the third must still know the first file as install's. Each run's own
/// record is what it saved before it failed.
#[test]
fn two_failed_runs_in_a_row_keep_a_written_setting_as_installs() {
    let lamp = Lamp::new(188, &[]);
    let (first, second) = ("/etc/lampOS/a/first.json", "/etc/lampOS/a/second.json");
    // A folder where a file's write goes beside it: that write fails, and
    // the file itself is still there to read.
    let block = |path: &str| {
        let name = Path::new(path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let beside = lamp.on(path).with_file_name(format!(".{name}.lamp-update"));
        fs::create_dir_all(beside.join("in-the-way")).unwrap();
        beside
    };
    let run = |defaults: &[(&str, &str)], on_disk: &State, blocked: &str| {
        let mut state = on_disk.clone();
        let mut saved: Vec<State> = Vec::new();
        let result = install::settings(
            &lamp.config,
            defaults,
            &mut state,
            &mut Vec::new(),
            &mut |_| {},
            &mut |state| {
                saved.push(state.clone());
                if saved.len() == 1 && !blocked.is_empty() {
                    block(blocked);
                }
                Ok(())
            },
        );
        (
            result,
            saved.last().cloned().unwrap_or_else(|| on_disk.clone()),
        )
    };

    let (result, on_disk) = run(
        &[(first, "99\n"), (second, "99\n")],
        &State::default(),
        second,
    );
    assert!(result.unwrap_err().starts_with(second));
    assert_eq!(fs::read_to_string(lamp.on(first)).unwrap(), "99\n");
    fs::remove_dir_all(lamp.on("/etc/lampOS/a/.second.json.lamp-update")).unwrap();

    let (result, on_disk) = run(&[(first, "100\n"), (second, "100\n")], &on_disk, first);
    assert!(result.unwrap_err().starts_with(first));
    assert_eq!(fs::read_to_string(lamp.on(first)).unwrap(), "99\n");
    fs::remove_dir_all(lamp.on("/etc/lampOS/a/.first.json.lamp-update")).unwrap();

    let mut said = Vec::new();
    let mut state = on_disk;
    let mut changed = Vec::new();
    install::settings(
        &lamp.config,
        &[(first, "100\n"), (second, "100\n")],
        &mut state,
        &mut changed,
        &mut |line| said.push(line.to_owned()),
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(said, Vec::<String>::new(), "nothing kept as the lamp's own");
    assert_eq!(
        changed,
        [format!("wrote {first}"), format!("wrote {second}")]
    );
    assert_eq!(fs::read_to_string(lamp.on(first)).unwrap(), "100\n");
    assert!(state.settings_writing.is_empty());
}

/// #811, the first builder's 01:56 recipe: with Harness on the lamp, install
/// sets it to start at boot as `lampos` once; without it, it says so and
/// goes on; a refusal stops the install and is said.
#[test]
fn harness_is_set_to_start_at_boot_once_when_it_is_there() {
    // Not there: said, nothing asked, the install still done.
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    assert!(
        !lamp
            .host
            .calls
            .iter()
            .any(|call| call.starts_with("harness"))
    );
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("Harness is not at"))
    );

    // There: asked once, as lampos in the tasks part's home.
    let mut lamp = Lamp::new(188, &[]);
    let harness = lamp.on(install::HARNESS);
    fs::create_dir_all(harness.parent().unwrap()).unwrap();
    fs::write(&harness, "#!/bin/sh\n").unwrap();
    let done = lamp.install().unwrap();
    assert!(
        done.changed
            .iter()
            .any(|line| line == "Harness starts at boot as lampos")
    );
    let asked = |lamp: &Lamp| {
        lamp.host
            .calls
            .iter()
            .filter(|call| *call == "harness lampos /var/lib/lampos-tasks")
            .count()
    };
    assert_eq!(asked(&lamp), 1);
    // Run again: nothing to do.
    let again = lamp.install().unwrap();
    assert!(!again.changed.iter().any(|line| line.contains("Harness")));
    assert_eq!(asked(&lamp), 1);

    // The reviewer's case on #934: the CLI wrote its unit (and linger was
    // set) and then failed. The next install asks again, and only a success
    // is recorded.
    let mut lamp = Lamp::new(188, &[]);
    let harness = lamp.on(install::HARNESS);
    fs::create_dir_all(harness.parent().unwrap()).unwrap();
    fs::write(&harness, "#!/bin/sh\n").unwrap();
    for (dir, file) in [
        ("var/lib/systemd/linger", "lampos"),
        (
            "var/lib/lampos-tasks/.config/systemd/user",
            "harnessd.service",
        ),
    ] {
        fs::create_dir_all(lamp.root.join(dir)).unwrap();
        fs::write(lamp.root.join(dir).join(file), "").unwrap();
    }
    lamp.host.harness_refuses = true;
    assert!(lamp.install().is_err());
    lamp.host.harness_refuses = false;
    let retried = lamp.install().unwrap();
    assert!(
        retried
            .changed
            .iter()
            .any(|line| line == "Harness starts at boot as lampos")
    );
    assert_eq!(asked(&lamp), 2, "asked again after the failure");
    lamp.install().unwrap();
    assert_eq!(asked(&lamp), 2, "and not after the success");

    // Refused: the install says why and stops there.
    let mut lamp = Lamp::new(188, &[]);
    let harness = lamp.on(install::HARNESS);
    fs::create_dir_all(harness.parent().unwrap()).unwrap();
    fs::write(&harness, "#!/bin/sh\n").unwrap();
    lamp.host.harness_refuses = true;
    let refused = lamp.install().unwrap_err();
    assert!(refused.contains("no user manager"), "{refused}");
}

impl Lamp {
    /// A lamp with Harness at [`install::HARNESS`].
    fn with_harness() -> Self {
        let lamp = Lamp::new(188, &[]);
        let harness = lamp.on(install::HARNESS);
        fs::create_dir_all(harness.parent().unwrap()).unwrap();
        fs::write(&harness, "#!/bin/sh\n").unwrap();
        lamp
    }

    fn harness_off(&mut self) -> Result<Vec<String>, String> {
        let said = &mut self.said;
        install::harness_off(
            &self.root,
            &self.config.records,
            &mut self.host,
            &mut |line: &str| said.push(line.to_owned()),
        )
    }

    /// What install's Harness at boot leaves: the linger, the CLI's unit
    /// and install's record.
    fn harness_left_on(&self) -> [bool; 3] {
        [
            self.on("var/lib/systemd/linger/lampos").exists(),
            self.on("var/lib/lampos-tasks/.config/systemd/user/harnessd.service")
                .exists(),
            self.on("var/lib/lampos-update/harness-at-boot").exists(),
        ]
    }

    fn harness_on(&mut self) -> Result<Vec<String>, String> {
        let said = &mut self.said;
        install::harness_on(
            &self.root,
            &self.config.records,
            &mut self.host,
            &mut |line: &str| said.push(line.to_owned()),
        )
    }

    fn called(&self, call: &str) -> usize {
        self.host.calls.iter().filter(|c| *c == call).count()
    }

    fn harness_offs(&self) -> usize {
        self.host
            .calls
            .iter()
            .filter(|call| *call == "harness-off lampos /var/lib/lampos-tasks")
            .count()
    }
}

/// #811, the first builder's yes on #705 (18 Oct 11:1x): `harness-off`
/// after a first install leaves no `lampos` linger, no Harness unit and no
/// record, and Harness itself in place; run again it does nothing; an
/// install afterwards sets Harness up again.
#[test]
fn harness_off_after_a_first_install_leaves_no_linger() {
    let mut lamp = Lamp::with_harness();
    lamp.install().unwrap();
    assert_eq!(lamp.harness_left_on(), [true, true, true]);
    assert_eq!(lamp.harness_off().unwrap(), Vec::<String>::new());
    assert_eq!(lamp.harness_left_on(), [false, false, false]);
    assert_eq!(lamp.harness_offs(), 1);
    assert!(lamp.on(install::HARNESS).exists(), "Harness itself stays");

    // Again: no record, so nothing is asked and nothing changes.
    let before = tree(&lamp.root);
    assert_eq!(lamp.harness_off().unwrap(), Vec::<String>::new());
    assert_eq!(lamp.harness_offs(), 1);
    assert_eq!(tree(&lamp.root), before);
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("nothing to undo"))
    );

    // An install afterwards sets it up again, once.
    let done = lamp.install().unwrap();
    assert!(
        done.changed
            .iter()
            .any(|line| line == "Harness starts at boot as lampos")
    );
    assert_eq!(lamp.harness_left_on(), [true, true, true]);
}

/// The steps, as the real host runs them: `id -u`, then as `lampos` with
/// its `HOME` and runtime folder `harness service uninstall`, `harness
/// stop`, `harness service status --json`, then `loginctl disable-linger`
/// (after the status, which needs the user's manager), then `pgrep`.
#[test]
fn harness_off_runs_uninstall_stop_status_then_the_linger_then_pgrep() {
    let mut lamp = Lamp::with_harness();
    lamp.install().unwrap();
    lamp.harness_off().unwrap();
    let harness = "runuser -u lampos -- env HOME=/var/lib/lampos-tasks XDG_RUNTIME_DIR=/run/user/999 ADAPTER_DATA_DIR=/var/lib/lampos-tasks/.harness/cli/data /usr/local/bin/harness";
    assert_eq!(
        lamp.host.steps,
        [
            "id -u lampos".to_owned(),
            format!("{harness} service uninstall"),
            format!("{harness} stop"),
            format!("{harness} service status --json"),
            "loginctl disable-linger lampos".to_owned(),
            "rm -f /etc/systemd/system/user@999.service.d/lamp-home.conf".to_owned(),
            "systemctl daemon-reload".to_owned(),
            "pgrep -u lampos -f harnessd".to_owned(),
        ]
    );
}

/// Each step that fails stops there and keeps the record (and the linger
/// with it, install's to undo first), so a later run tries again and
/// finishes. A status that does not answer is said, not a failure.
#[test]
fn a_failing_step_keeps_the_record_and_a_later_run_finishes() {
    for step in [
        "id -u",
        "service uninstall",
        "stop",
        "disable-linger",
        "lamp-home.conf",
    ] {
        let mut lamp = Lamp::with_harness();
        lamp.install().unwrap();
        lamp.host.failing_step = Some(step.into());
        let refused = lamp.harness_off().unwrap_err();
        assert!(refused.contains("refused"), "{step}: {refused}");
        assert_eq!(lamp.harness_left_on(), [true, true, true], "{step}");
        let ran = lamp.host.steps.len();
        assert!(
            lamp.host.steps.last().unwrap().contains(step),
            "{step}: stopped at it, not after: {:?}",
            lamp.host.steps
        );
        lamp.host.failing_step = None;
        assert_eq!(lamp.harness_off().unwrap(), Vec::<String>::new(), "{step}");
        assert_eq!(lamp.harness_left_on(), [false, false, false], "{step}");
        assert_eq!(lamp.host.steps.len(), ran + 8, "{step}: all eight again");
    }
    let mut lamp = Lamp::with_harness();
    lamp.install().unwrap();
    lamp.host.failing_step = Some("status --json".into());
    assert_eq!(
        lamp.harness_off().unwrap(),
        ["`harness service status --json` did not answer"]
    );
    assert_eq!(lamp.harness_left_on(), [false, false, false]);
}

/// What Harness still has afterwards, its service in the status or a
/// `harnessd` `pgrep` finds, is said and returned, never stopped, and the
/// record goes all the same: install's part is undone. Without Harness on
/// the lamp nothing can be undone, and the record is kept.
#[test]
fn what_harness_still_has_is_said_and_without_harness_the_record_is_kept() {
    let mut lamp = Lamp::with_harness();
    lamp.install().unwrap();
    lamp.host.status_json = STATUS_GONE
        .replace(r#""registered":false"#, r#""registered":true"#)
        .replace(r#""running":false"#, r#""running":true"#)
        .replace(r#""pid":null"#, r#""pid":4242"#);
    lamp.host.pids = "4242\n4243\n".into();
    let left = vec![
        "Harness still has its service: installed false, registered true, running true, pid 4242"
            .to_owned(),
        "harnessd still runs as lampos: pid 4242, 4243".to_owned(),
    ];
    assert_eq!(lamp.harness_off().unwrap(), left);
    assert!(left.iter().all(|line| lamp.said.contains(line)));
    assert!(!lamp.on("var/lib/lampos-update/harness-at-boot").exists());
    assert!(
        !lamp.host.steps.iter().any(|step| step.contains("kill")),
        "never stopped here"
    );

    let mut lamp = Lamp::with_harness();
    lamp.install().unwrap();
    fs::remove_file(lamp.on(install::HARNESS)).unwrap();
    let missing = lamp.harness_off().unwrap_err();
    assert!(missing.contains("Harness is not at"), "{missing}");
    assert_eq!(lamp.harness_offs(), 0);
    assert!(lamp.on("var/lib/lampos-update/harness-at-boot").exists());
}

/// `harness service status --json` as Harness 0.4.17 writes it
/// (`cli/src/lib/serviceCommand.ts`): nothing left once it is neither
/// installed, registered nor running.
#[test]
fn what_harness_service_status_still_has_is_read_from_its_json() {
    assert!(install::service_left(STATUS_GONE).is_empty());
    let running = STATUS_GONE
        .replace(r#""registered":false"#, r#""registered":true"#)
        .replace(r#""running":false"#, r#""running":true"#)
        .replace(r#""pid":null"#, r#""pid":4242"#);
    assert_eq!(
        install::service_left(&running),
        ["Harness still has its service: installed false, registered true, running true, pid 4242"]
    );
    assert_eq!(install::service_left("nonsense").len(), 1);
}

/// A lamp root holding V1's config with this text, if any.
fn v1_lamp(config: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("root/config")).unwrap();
    if let Some(text) = config {
        fs::write(dir.path().join("root/config/config.json"), text).unwrap();
    }
    dir
}

const DEVICE_KEY: &str = "lamp_SECRET-device-key-0123456789";

fn v1_config() -> String {
    format!(r#"{{"llm_api_key":"{DEVICE_KEY}"}}"#)
}

fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

/// `lamp-keeper prepare`'s call, with what it says.
fn prepare(root: &Path) -> (Result<Vec<&'static str>, String>, Vec<String>) {
    let mut said = Vec::new();
    let result = install::provision_device_key(root, install::RECORDS, &mut |line: &str| {
        said.push(line.to_owned())
    });
    (result, said)
}

#[test]
fn the_device_key_is_provisioned_private_and_only_where_missing() {
    let lamp = v1_lamp(Some(&v1_config()));
    let root = lamp.path();
    let credential = root.join("etc/lampOS/voice/credential");
    fs::create_dir_all(credential.parent().unwrap()).unwrap();
    fs::write(&credential, "the lamp's own").unwrap();
    let (wrote, said) = prepare(root);
    assert_eq!(wrote.unwrap(), [install::JEV_KEY_PATH]);
    assert_eq!(fs::read_to_string(&credential).unwrap(), "the lamp's own");
    let jev = root.join("etc/lampOS/policy/jev.key");
    assert_eq!(fs::read_to_string(&jev).unwrap(), DEVICE_KEY);
    assert_eq!(mode_of(&jev), 0o600);
    // Recorded as install records what it wrote.
    let state = Records::new(root.join("var/lib/lampos-update")).peek_state();
    assert_eq!(
        state.settings.get(install::JEV_KEY_PATH),
        Some(&sha256_hex(DEVICE_KEY.as_bytes()))
    );
    assert!(!state.settings.contains_key(install::CREDENTIAL_PATH));
    // Nothing left beside; run again, nothing written.
    assert_eq!(fs::read_dir(jev.parent().unwrap()).unwrap().count(), 1);
    assert!(prepare(root).0.unwrap().is_empty());
    assert!(said.iter().all(|line| !line.contains(&DEVICE_KEY[..6])));
}

#[test]
fn a_file_left_beside_by_a_run_cut_off_does_not_lend_its_mode_to_the_key() {
    let lamp = v1_lamp(Some(&v1_config()));
    let voice = lamp.path().join("etc/lampOS/voice");
    fs::create_dir_all(&voice).unwrap();
    let beside = voice.join(".credential.lamp-update");
    fs::write(&beside, "half").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&beside, fs::Permissions::from_mode(0o644)).unwrap();
    }
    prepare(lamp.path()).0.unwrap();
    assert_eq!(mode_of(&voice.join("credential")), 0o600);
    assert!(!beside.exists());
}

#[test]
fn without_a_usable_key_nothing_is_written_and_the_key_is_never_said() {
    for config in [
        None,
        Some("not json"),
        Some("{}"),
        Some(r#"{"llm_api_key":""}"#),
        Some("{\"llm_api_key\":\"two\\nlines\"}"),
    ] {
        let lamp = v1_lamp(config);
        // Said and gone on, as install does: setup takes the user's key.
        let (wrote, said) = prepare(lamp.path());
        assert!(wrote.unwrap().is_empty(), "{config:?}");
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said.iter().all(|line| line.starts_with("no key")),
            "{said:?}"
        );
        assert!(!lamp.path().join("etc").exists(), "{config:?}");
    }
    // With both in place no config is needed, and none is read.
    let lamp = v1_lamp(None);
    for path in [install::CREDENTIAL_PATH, install::JEV_KEY_PATH] {
        let at = lamp.path().join(path.trim_start_matches('/'));
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, "kept").unwrap();
    }
    assert!(prepare(lamp.path()).0.unwrap().is_empty());
    // What is returned and said names paths only.
    let lamp = v1_lamp(Some(&v1_config()));
    let (wrote, said) = prepare(lamp.path());
    let text = format!("{:?} {said:?}", wrote.unwrap());
    assert!(
        !text.contains(&DEVICE_KEY[..6]) && !text.contains(&DEVICE_KEY.len().to_string()),
        "{text}"
    );
}

/// The owner's decision on #806: the key is the user's and a reset wipes it.
/// Prepare follows install's rule (#1102): a key written once, by install or
/// by prepare, and now gone is never put back from V1's config, which may
/// still hold the previous owner's.
#[test]
fn a_reset_then_prepare_does_not_restore_the_old_key() {
    let cleared = |root: &Path| {
        for path in [install::CREDENTIAL_PATH, install::JEV_KEY_PATH] {
            fs::remove_file(root.join(path.trim_start_matches('/'))).unwrap();
        }
    };
    let gone = |root: &Path| {
        [install::CREDENTIAL_PATH, install::JEV_KEY_PATH]
            .iter()
            .all(|path| !root.join(path.trim_start_matches('/')).exists())
    };
    // Written by prepare, then reset: prepare again writes nothing.
    let lamp = v1_lamp(Some(&v1_config()));
    assert_eq!(prepare(lamp.path()).0.unwrap().len(), 2);
    cleared(lamp.path());
    let (wrote, said) = prepare(lamp.path());
    assert!(wrote.unwrap().is_empty());
    assert!(gone(lamp.path()));
    assert!(
        said.iter()
            .any(|line| line.contains("V1's key is not put back")),
        "{said:?}"
    );

    // Written by install, then reset: prepare writes nothing either.
    let mut lamp = Lamp::new(190, &[]);
    fs::create_dir_all(lamp.on("/root/config")).unwrap();
    fs::write(lamp.on(install::V1_CONFIG), v1_config()).unwrap();
    lamp.install().unwrap();
    cleared(&lamp.root);
    assert!(prepare(&lamp.root).0.unwrap().is_empty());
    assert!(gone(&lamp.root));
}

/// The follow-up to #1184: prepare reads the records as install does. A
/// corrupt file is set aside and said, and a key a reset removed is then not
/// taken for one never written; one that cannot be read is said and left
/// alone, with nothing written and no refusal (prepare runs before every
/// update).
#[test]
fn prepare_sets_corrupt_records_aside_and_leaves_unreadable_ones_alone() {
    let key_of = |root: &Path, path: &str| root.join(path.trim_start_matches('/'));
    let cleared = |root: &Path| {
        for path in [install::CREDENTIAL_PATH, install::JEV_KEY_PATH] {
            fs::remove_file(key_of(root, path)).unwrap();
        }
    };
    // Written by prepare, then a reset, and the records damaged.
    let lamp = v1_lamp(Some(&v1_config()));
    assert_eq!(prepare(lamp.path()).0.unwrap().len(), 2);
    cleared(lamp.path());
    let state = lamp.path().join("var/lib/lampos-update/state.json");
    fs::write(&state, b"{ not json").unwrap();
    let (wrote, said) = prepare(lamp.path());
    assert!(wrote.unwrap().is_empty());
    for path in [install::CREDENTIAL_PATH, install::JEV_KEY_PATH] {
        assert!(!key_of(lamp.path(), path).exists(), "{path}");
    }
    let aside = fs::read_dir(state.parent().unwrap())
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().starts_with("state.json.corrupt-")
        })
        .count();
    assert_eq!(aside, 1, "the damaged file is kept beside");
    assert!(
        said.iter()
            .any(|line| line.contains("could not be read") && line.contains("begun again")),
        "{said:?}"
    );
    assert_eq!(
        said.iter()
            .filter(|line| line.contains("the records were set aside: V1's key is not copied"))
            .count(),
        2,
        "{said:?}"
    );
    assert!(said.iter().all(|line| !line.contains(&DEVICE_KEY[..6])));
    // What the set-aside means lasts (Third on #1263): the next prepare
    // finds the keys recorded as once written and still puts nothing back.
    for run in 0..2 {
        let (wrote, said) = prepare(lamp.path());
        assert!(wrote.unwrap().is_empty(), "run {run} wrote V1's key back");
        for path in [install::CREDENTIAL_PATH, install::JEV_KEY_PATH] {
            assert!(!key_of(lamp.path(), path).exists(), "{path}");
        }
        assert!(
            said.iter()
                .any(|line| line.contains("V1's key is not put back")),
            "{said:?}"
        );
    }

    // Records that cannot be read: said, nothing written, nothing refused.
    let lamp = v1_lamp(Some(&v1_config()));
    let state = lamp.path().join("var/lib/lampos-update/state.json");
    fs::create_dir_all(&state).unwrap();
    let (wrote, said) = prepare(lamp.path());
    assert!(wrote.unwrap().is_empty());
    assert!(state.is_dir(), "never written over");
    assert!(!lamp.path().join("etc").exists());
    assert!(
        said.iter()
            .any(|line| line.starts_with("the records cannot be read")),
        "{said:?}"
    );
    // Readable again: the key is provisioned as before.
    fs::remove_dir(&state).unwrap();
    assert_eq!(prepare(lamp.path()).0.unwrap().len(), 2);
}

/// The reviewer on #1263: the set-aside must hold for keys that are there
/// when the records are lost (a later reset removes them), and on the run
/// after one that could not save its mark (no `state.json`, a
/// `state.json.corrupt-*` beside it).
#[test]
fn a_set_aside_holds_for_keys_there_and_after_a_mark_that_was_not_saved() {
    let keys = [install::CREDENTIAL_PATH, install::JEV_KEY_PATH];
    let at = |root: &Path, path: &str| root.join(path.trim_start_matches('/'));
    let damage = |root: &Path| {
        fs::write(root.join("var/lib/lampos-update/state.json"), b"{ not json").unwrap();
    };
    let reset = |root: &Path| {
        for path in keys {
            fs::remove_file(at(root, path)).unwrap();
        }
    };
    let none = |root: &Path| keys.iter().all(|path| !at(root, path).exists());

    // (a) prepare writes both, the records are damaged with the keys there,
    // prepare, a reset: neither prepare nor install puts V1's key back.
    let lamp = v1_lamp(Some(&v1_config()));
    assert_eq!(prepare(lamp.path()).0.unwrap().len(), 2);
    damage(lamp.path());
    assert!(prepare(lamp.path()).0.unwrap().is_empty());
    reset(lamp.path());
    assert!(prepare(lamp.path()).0.unwrap().is_empty());
    assert!(none(lamp.path()), "prepare after a reset wrote V1's key");

    // (b) install, setup writes the user's key, damage, install, a reset,
    // install: nothing written; then prepare writes nothing either.
    let mut lamp = Lamp::new(195, &[]);
    fs::create_dir_all(lamp.on("/root/config")).unwrap();
    fs::write(lamp.on(install::V1_CONFIG), v1_config()).unwrap();
    lamp.install().unwrap();
    fs::write(lamp.on(install::CREDENTIAL_PATH), "new-users-key").unwrap();
    damage(&lamp.root);
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(install::CREDENTIAL_PATH)).unwrap(),
        "new-users-key"
    );
    reset(&lamp.root);
    lamp.install().unwrap();
    assert!(none(&lamp.root), "install after a reset wrote V1's key");
    assert!(prepare(&lamp.root).0.unwrap().is_empty());
    assert!(none(&lamp.root));

    // A run that set the records aside and could not save its mark leaves
    // no `state.json` and the damaged file beside: taken as set aside.
    let lamp = v1_lamp(Some(&v1_config()));
    let folder = lamp.path().join("var/lib/lampos-update");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("state.json.corrupt-1"), b"{ not json").unwrap();
    let (wrote, said) = prepare(lamp.path());
    assert!(wrote.unwrap().is_empty());
    assert!(none(lamp.path()));
    assert!(
        said.iter()
            .any(|line| line.contains("the records were set aside")),
        "{said:?}"
    );
    // That run saves the mark, and the next one keeps to it.
    assert!(folder.join("state.json").exists());
    assert!(prepare(lamp.path()).0.unwrap().is_empty());
    assert!(none(lamp.path()));
    // A blank lamp, no records and nothing beside: V1's key, as before.
    let blank = v1_lamp(Some(&v1_config()));
    assert_eq!(prepare(blank.path()).0.unwrap().len(), 2);
}

/// Where prepare's record and install's rule meet: a key prepare wrote and a
/// reset removed is not put back by the install that follows the migration.
#[test]
fn prepare_then_reset_then_install_does_not_restore_the_old_key() {
    let mut lamp = Lamp::new(191, &[]);
    fs::create_dir_all(lamp.on("/root/config")).unwrap();
    fs::write(lamp.on(install::V1_CONFIG), v1_config()).unwrap();
    assert_eq!(prepare(&lamp.root).0.unwrap().len(), 2);
    for path in [install::CREDENTIAL_PATH, install::JEV_KEY_PATH] {
        fs::remove_file(lamp.on(path)).unwrap();
    }
    lamp.install().unwrap();
    for path in [install::CREDENTIAL_PATH, install::JEV_KEY_PATH] {
        assert!(!lamp.on(path).exists(), "{path}");
        assert!(
            lamp.said
                .iter()
                .any(|line| line.contains(path) && line.contains("V1's key is not put back")),
            "{:?}",
            lamp.said
        );
    }
}

/// #820: a home lamp outside +07 keeps its own clock. Expression, memory and
/// skills follow the system's zone (`--zone system`: `/etc/localtime`, which
/// setup points at the person's zone, across summer time, #1384), and
/// schedule takes `zone.env`, which setup writes again with that zone. None
/// keeps the offset install found in the image.
#[test]
fn the_parts_that_keep_local_time_read_the_zone_setup_saves() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1
    };
    for name in [
        "lamp-expression.service",
        "lamp-memory.service",
        "lamp-skills.service",
    ] {
        let text = unit(name);
        let start = text
            .lines()
            .find(|line| line.starts_with("ExecStart="))
            .unwrap();
        let words: Vec<&str> = start.split_whitespace().collect();
        assert!(
            words.windows(2).any(|pair| pair == ["--zone", "system"]),
            "{name}: {start}"
        );
        assert!(!text.contains("--utc-offset-minutes"), "{name}");
        assert!(
            !text.contains("EnvironmentFile=/etc/lampOS/zone.env"),
            "{name}"
        );
    }
    let schedule = unit("lamp-schedule.service");
    assert!(schedule.contains("EnvironmentFile=/etc/lampOS/zone.env"));
    assert!(schedule.contains(" --zone ${LAMP_ZONE} "));
}

/// #820 (the first builder, 20:46): a lamp set up before setup wrote
/// `zone.env` keeps the image's zone there, which schedule reads, while its
/// `/etc/timezone` names the person's. The next install writes it again from
/// the saved zone; a file that already names that zone is left as it is.
#[test]
fn a_lamp_set_up_before_setup_wrote_zone_env_gets_its_saved_zone_at_the_next_install() {
    let zone_lines = |lamp: &Lamp| -> Vec<String> {
        fs::read_to_string(lamp.on("/etc/lampOS/zone.env"))
            .unwrap()
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(str::to_owned)
            .collect()
    };
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    assert_eq!(
        zone_lines(&lamp),
        ["LAMP_ZONE=Asia/Ho_Chi_Minh", "LAMP_UTC_OFFSET_MINUTES=420"]
    );
    // A wrong /etc/timezone, a zone the lamp's zone data lacks, never
    // replaces a good file: schedule would not start on it (the reviewer).
    fs::create_dir_all(lamp.on("/usr/share/zoneinfo/America")).unwrap();
    fs::write(lamp.on("/usr/share/zoneinfo/America/New_York"), b"TZif2").unwrap();
    fs::write(lamp.on("/etc/timezone"), "Mars/Olympus_Mons\n").unwrap();
    lamp.install().unwrap();
    assert_eq!(
        zone_lines(&lamp),
        ["LAMP_ZONE=Asia/Ho_Chi_Minh", "LAMP_UTC_OFFSET_MINUTES=420"]
    );
    assert!(
        lamp.said.iter().any(|line| line.contains(
            "the lamp names Mars/Olympus_Mons as its zone, which is not a zone in /usr/share/zoneinfo"
        )),
        "{:?}",
        lamp.said
    );
    // Set up in New York by the setup of before: /etc/timezone only.
    fs::write(lamp.on("/etc/timezone"), "America/New_York\n").unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert_eq!(
        zone_lines(&lamp),
        ["LAMP_ZONE=America/New_York", "LAMP_UTC_OFFSET_MINUTES=0"]
    );
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("follows the zone this lamp was set up in, America/New_York")),
        "{:?}",
        lamp.said
    );
    // Once it names the saved zone, the file is the lamp's: kept as it is.
    let kept = "# by hand\nLAMP_ZONE=America/New_York\nLAMP_UTC_OFFSET_MINUTES=-240\n";
    fs::write(lamp.on("/etc/lampOS/zone.env"), kept).unwrap();
    lamp.said.clear();
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on("/etc/lampOS/zone.env")).unwrap(),
        kept
    );
    assert!(
        !lamp
            .said
            .iter()
            .any(|line| line.contains("follows the zone"))
    );
}

/// #830: a product lamp with no link says so once and keeps going. The voice
/// starts without one and has the offline line (`LAMP_START_OFFLINE`,
/// `LAMP_OFFLINE_VOICE`), and health publishes `lamp/online` from its link
/// (`--online on`). The internet probe (`--reach-probe`, `LAMP_REACH_PROBE`)
/// is only for a lamp with the voice's second route: without it, a relay
/// outage would read as online and a person's speech be dropped without a
/// word (docs/offline.md, "The relay is not the internet").
#[test]
fn a_product_lamp_without_a_link_says_so_once_and_never_drops_speech_in_silence() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .1
    };
    let settings = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .map(str::to_owned)
            .collect()
    };
    let voice = settings(unit("lamp-voice.service"));
    for line in [
        "Environment=LAMP_START_OFFLINE=on",
        "Environment=LAMP_OFFLINE_VOICE=on",
    ] {
        assert!(
            voice.iter().any(|set| set == line),
            "the voice lacks {line}"
        );
    }
    let health = settings(unit("lamp-health.service"));
    let start = health
        .iter()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    let words: Vec<&str> = start.split_whitespace().collect();
    assert!(
        words.windows(2).any(|pair| pair == ["--online", "on"]),
        "{start}"
    );
    let second_route = voice
        .iter()
        .any(|line| line.contains("LAMP_VOICE_SECOND_CONFIG="));
    for (name, text) in install::PRODUCT {
        let probes = settings(text)
            .iter()
            .any(|line| line.contains("LAMP_REACH_PROBE=") || line.contains("--reach-probe"));
        assert!(
            !probes || second_route,
            "{name} asks the internet with no second route for the voice"
        );
    }
}

/// #1676 B5: `harness-on` on an installed lamp with no Harness runs Harness's
/// own installer as `lampos`, with its `HOME`, its runtime folder, a plain
/// `PATH` and `SHELL=/bin/sh`, checks the launcher, links it at HARNESS, sets
/// Harness at boot with install's record, and starts the tasks part again.
/// Run again, it changes nothing and starts nothing.
#[test]
fn harness_on_installs_with_harnesss_own_installer_then_sets_it_at_boot() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    assert!(!lamp.on(install::HARNESS).exists());
    assert_eq!(lamp.harness_left_on(), [false, false, false]);
    let changed = lamp.harness_on().unwrap();
    assert_eq!(
        changed,
        [
            "Harness installed for lampos by its own installer, at /usr/local/bin/harness",
            "Harness starts at boot as lampos",
            "lamp-tasks.service started again",
        ]
    );
    assert_eq!(
        lamp.host.steps,
        [
            "id -u lampos".to_owned(),
            "install -d -o lampos -g lampos -m 0700 /var/lib/lampos-tasks".to_owned(),
            "runuser -u lampos -- mkdir -p -m 0700 /var/lib/lampos-tasks/.harness".to_owned(),
            format!(
                "runuser -u lampos -- env HOME=/var/lib/lampos-tasks XDG_RUNTIME_DIR=/run/user/999 ADAPTER_DATA_DIR=/var/lib/lampos-tasks/.harness/cli/data PATH=/usr/local/bin:/usr/bin:/bin SHELL=/bin/sh sh -c curl -fsSL --proto =https --tlsv1.2 {} | sh",
                install::HARNESS_INSTALLER
            ),
            "test -x /var/lib/lampos-tasks/.local/bin/harness".to_owned(),
            "ln -sfn /var/lib/lampos-tasks/.local/bin/harness /usr/local/bin/harness".to_owned(),
        ]
    );
    assert!(lamp.on(install::HARNESS).exists());
    assert_eq!(lamp.harness_left_on(), [true, true, true]);
    assert_eq!(lamp.called("restart lamp-tasks.service"), 1);

    let before = tree(&lamp.root);
    assert_eq!(lamp.harness_on().unwrap(), Vec::<String>::new());
    assert_eq!(tree(&lamp.root), before);
    assert_eq!(lamp.called("harness-on lampos /var/lib/lampos-tasks"), 1);
    assert_eq!(lamp.called("restart lamp-tasks.service"), 1);
    assert!(
        lamp.said
            .iter()
            .any(|line| line.contains("already at /usr/local/bin/harness"))
    );
}

/// A Harness already at HARNESS (put there by hand, or by an older run) is
/// kept as it is: nothing is installed over it, and only what is missing,
/// Harness at boot, is set.
#[test]
fn harness_on_keeps_a_harness_already_there() {
    let mut lamp = Lamp::with_harness();
    lamp.install().unwrap();
    fs::remove_file(lamp.on("var/lib/lampos-update/harness-at-boot")).unwrap();
    let changed = lamp.harness_on().unwrap();
    assert_eq!(
        changed,
        [
            "Harness starts at boot as lampos",
            "lamp-tasks.service started again"
        ]
    );
    assert_eq!(lamp.called("harness-on lampos /var/lib/lampos-tasks"), 0);
    assert!(lamp.host.steps.is_empty());
}

/// A `harness version` that runs past its bound is not known, not missing:
/// the Harness there, ours or not, is kept and never installed over, and
/// one read in time after its installer ran is not said too old.
#[test]
fn harness_on_keeps_a_harness_whose_version_cannot_be_read_in_time() {
    let late = || {
        Err("runuser … harness version: did not end within 30 s: it ran on, or a child it left held its output".to_owned())
    };
    let ours = |lamp: &Lamp| {
        let link = lamp.on(install::HARNESS);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(
            format!("{}/.local/bin/harness", install::HARNESS_HOME),
            &link,
        )
        .unwrap();
    };
    let installs = |lamp: &Lamp| lamp.called("harness-on lampos /var/lib/lampos-tasks");
    // Ours, too slow to say: kept, nothing installed, nothing too old.
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    ours(&lamp);
    lamp.host.versions = [late()].into();
    lamp.harness_on().unwrap();
    assert_eq!(installs(&lamp), 0);
    assert!(
        lamp.said.iter().any(|line| line.starts_with(
            "Harness at /usr/local/bin/harness is kept as it is: its version could not be read in time"
        )),
        "{:?}",
        lamp.said
    );
    assert!(
        !lamp
            .said
            .iter()
            .any(|line| line.starts_with("harness_too_old:"))
    );
    // Not ours, too slow to say: kept, and not said too old.
    let mut lamp = Lamp::with_harness();
    lamp.install().unwrap();
    lamp.host.versions = [late()].into();
    lamp.harness_on().unwrap();
    assert_eq!(installs(&lamp), 0);
    assert!(
        !lamp
            .said
            .iter()
            .any(|line| line.starts_with("harness_too_old:"))
    );
    // Ours and old, its installer ran, then too slow to say: not too old.
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    ours(&lamp);
    lamp.host.versions = [Ok("0.4.19\n".into()), late()].into();
    lamp.harness_on().unwrap();
    assert_eq!(installs(&lamp), 1);
    assert!(
        lamp.said.iter().any(|line| line.starts_with(
            "Harness's own installer ran, from 0.4.19; its version could not be read in time"
        )),
        "{:?}",
        lamp.said
    );
    assert!(
        !lamp
            .said
            .iter()
            .any(|line| line.starts_with("harness_too_old:"))
    );
}

/// #1676, the first builder at 09:46: a Harness `harness-on` put there (the
/// link to the launcher in its HOME) older than 0.4.23 is brought up to the
/// version Harness's own installer ships, with `harness version` read before
/// and after; one new enough is kept; a failed or still too old install
/// keeps it and says `harness_too_old`, and so does an older Harness put
/// there otherwise, which is never installed over.
#[test]
fn harness_on_updates_its_own_older_harness_and_says_one_too_old() {
    let ours = |lamp: &Lamp| {
        let link = lamp.on(install::HARNESS);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(
            format!("{}/.local/bin/harness", install::HARNESS_HOME),
            &link,
        )
        .unwrap();
    };
    let installs = |lamp: &Lamp| lamp.called("harness-on lampos /var/lib/lampos-tasks");
    let too_old = |lamp: &Lamp| {
        lamp.said
            .iter()
            .filter(|line| line.starts_with("harness_too_old:"))
            .cloned()
            .collect::<Vec<_>>()
    };
    // Updated: 0.4.19 before, 0.4.24 after.
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    ours(&lamp);
    lamp.host.versions = [Ok("0.4.19\n".into()), Ok("v0.4.24\n".into())].into();
    let changed = lamp.harness_on().unwrap();
    assert_eq!(
        changed,
        [
            "Harness updated from 0.4.19 to 0.4.24 by its own installer, for signing in by a spoken code",
            "Harness starts at boot as lampos",
            "lamp-tasks.service started again",
        ]
    );
    assert_eq!(installs(&lamp), 1);
    assert!(
        lamp.host
            .steps
            .iter()
            .any(|step| step.contains("install.sh | sh"))
    );
    // New enough: kept, nothing installed.
    lamp.host.versions = [Ok("0.4.24\n".into())].into();
    assert_eq!(lamp.harness_on().unwrap(), Vec::<String>::new());
    assert_eq!(installs(&lamp), 1);
    assert!(
        lamp.said.iter().any(
            |line| line == "Harness 0.4.24 is already at /usr/local/bin/harness: kept as it is"
        )
    );
    // Its installer failed: kept, said, and the rest goes on.
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    ours(&lamp);
    lamp.host.failing_step = Some("curl".into());
    lamp.host.versions = [Ok("0.4.19\n".into()), Ok("0.4.19\n".into())].into();
    let changed = lamp.harness_on().unwrap();
    assert!(
        !changed.iter().any(|line| line.contains("updated")),
        "{changed:?}"
    );
    let said = too_old(&lamp);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("installer failed") && said[0].contains("Harness 0.4.19 is kept"));
    assert!(
        fs::symlink_metadata(lamp.on(install::HARNESS))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    // Installed, and still too old.
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    ours(&lamp);
    lamp.host.versions = [Ok("0.4.19\n".into()), Ok("0.4.20\n".into())].into();
    let changed = lamp.harness_on().unwrap();
    assert!(
        !changed.iter().any(|line| line.contains("updated")),
        "{changed:?}"
    );
    assert!(too_old(&lamp)[0].contains("Harness is 0.4.20 after its own installer"));
    // Put there otherwise, older: never installed over.
    let mut lamp = Lamp::with_harness();
    lamp.install().unwrap();
    lamp.host.versions = [Err("harness version: not found".into())].into();
    let changed = lamp.harness_on().unwrap();
    assert!(
        !changed.iter().any(|line| line.contains("updated")),
        "{changed:?}"
    );
    assert_eq!(installs(&lamp), 0);
    assert!(too_old(&lamp)[0].contains("wasn't put there by harness-on"));
    assert!(lamp.host.steps.is_empty());
}

#[test]
fn harness_versions_are_read_as_harness_prints_them() {
    for (text, version) in [
        ("0.4.23\n", Some((0, 4, 23))),
        ("v0.4.24", Some((0, 4, 24))),
        ("harness 0.5.0-beta.1", Some((0, 5, 0))),
        ("0.4", None),
        ("", None),
    ] {
        assert_eq!(install::harness_version_of(text), version, "{text}");
    }
    assert!(install::harness_version_of("0.4.19").unwrap() < install::HARNESS_LEAST);
    assert!(install::harness_version_of("0.10.0").unwrap() > install::HARNESS_LEAST);
}

/// A step that fails stops there: no link to nothing, nothing recorded, the
/// tasks part not started again, and a later run tries again from the start.
/// Without lampOS installed, it refuses before asking anything.
#[test]
fn harness_on_stops_at_a_failing_step_and_leaves_no_link() {
    let mut lamp = Lamp::new(188, &[]);
    assert!(
        lamp.harness_on()
            .unwrap_err()
            .contains("lampOS is not installed")
    );
    assert!(lamp.host.calls.is_empty());
    lamp.install().unwrap();
    for step in ["curl", "test -x"] {
        lamp.host.steps.clear();
        lamp.host.failing_step = Some(step.into());
        let error = lamp.harness_on().unwrap_err();
        assert!(error.contains("refused"), "{error}");
        assert!(!lamp.on(install::HARNESS).exists(), "{step}");
        assert_eq!(lamp.harness_left_on(), [false, false, false], "{step}");
        assert_eq!(lamp.called("restart lamp-tasks.service"), 0);
        assert!(
            !lamp.host.steps.iter().any(|s| s.starts_with("ln ")),
            "{step}"
        );
    }
    lamp.host.failing_step = None;
    lamp.harness_on().unwrap();
    assert!(lamp.on(install::HARNESS).exists());
}

/// #1676, shown on lamp-75c9 on 19 Oct: Harness at boot gives `lampos`'s own
/// user manager, and no part, the `HOME` Harness writes its unit under, so
/// `harness service install` finds it. The steps in order: the drop-in,
/// `daemon-reload` and `try-restart` of that manager before the linger
/// starts it, then the service install. `harness-off` takes the drop-in
/// away after the linger.
#[test]
fn harness_at_boot_gives_lamposs_manager_its_home_first() {
    let mut lamp = Lamp::with_harness();
    lamp.install().unwrap();
    let harness = "runuser -u lampos -- env HOME=/var/lib/lampos-tasks XDG_RUNTIME_DIR=/run/user/999 ADAPTER_DATA_DIR=/var/lib/lampos-tasks/.harness/cli/data /usr/local/bin/harness";
    assert_eq!(
        lamp.host.boot_steps,
        [
            "id -u lampos".to_owned(),
            "install -d -o lampos -g lampos -m 0700 /var/lib/lampos-tasks".to_owned(),
            "systemctl daemon-reload".to_owned(),
            "systemctl try-restart user@999.service".to_owned(),
            "loginctl enable-linger lampos".to_owned(),
            format!("{harness} service install"),
        ]
    );
    let drop_in = lamp.on("etc/systemd/system/user@999.service.d/lamp-home.conf");
    assert_eq!(
        fs::read_to_string(&drop_in).unwrap(),
        "[Service]\nEnvironment=HOME=/var/lib/lampos-tasks\n"
    );
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&drop_in).unwrap().permissions().mode() & 0o7777,
        0o644
    );
    lamp.harness_off().unwrap();
    assert!(!drop_in.exists(), "harness-off takes it away");
}

/// A refused service install stops there: the drop-in is written (the next
/// run writes it again, the same), nothing is recorded, and a later install
/// asks again.
#[test]
fn a_refused_service_install_records_nothing_and_keeps_the_drop_in() {
    let mut lamp = Lamp::with_harness();
    lamp.host.harness_refuses = true;
    assert!(lamp.install().is_err());
    assert!(!lamp.on("var/lib/lampos-update/harness-at-boot").exists());
    assert!(
        lamp.on("etc/systemd/system/user@999.service.d/lamp-home.conf")
            .exists()
    );
    assert!(
        lamp.host
            .boot_steps
            .last()
            .unwrap()
            .ends_with("service install")
    );
    lamp.host.harness_refuses = false;
    lamp.install().unwrap();
    assert!(lamp.on("var/lib/lampos-update/harness-at-boot").exists());
}

/// The reviewer on #1788: a lamp that has not run `install` since #1680 has
/// no lamp-update-back at its fixed path. Its unit's condition then skips
/// it, from the timer or from lamp-update's `OnFailure=`, rather than
/// failing every 2 min with a missing `ExecStart`.
#[test]
fn lamp_update_back_waits_for_its_binary_rather_than_failing() {
    let back = PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-update-back.service")
        .unwrap()
        .1;
    let unit = section(back, "Unit");
    assert!(
        unit.contains(&format!("ConditionPathExists={}", lamp_update::own::BACK).as_str()),
        "{unit:?}"
    );
    let exec = section(back, "Service")
        .into_iter()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    assert!(exec.starts_with(&format!("ExecStart={} ", lamp_update::own::BACK)));
}

const RESET_PLAN: &str = "/etc/lampOS/setup/reset-plan.json";
const PLAN_KEPT: &str = "/var/lib/lampos-update/reset-plan.json.before-188";

fn put_plan(lamp: &Lamp, text: &str) {
    let at = lamp.on(RESET_PLAN);
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(at, text).unwrap();
}

/// #806, found on lamp-06c1 on 21 Oct: `install --setup on` kept a plan it
/// had no record of as "this lamp's own". The plan is the product's and
/// never the person's: install places the build's, the old one kept in the
/// records first, and records it.
#[test]
fn install_setup_on_replaces_a_hand_placed_plan_and_keeps_the_old_in_the_records() {
    for old in [
        "{\"placed\": \"by hand\"}\n",
        include_str!("fixtures/reset-plan-4de8ebe1c.json"),
    ] {
        let mut lamp = Lamp::new(188, &[]);
        lamp.config.setup = true;
        put_plan(&lamp, old);
        lamp.install().unwrap();
        assert_eq!(
            fs::read_to_string(lamp.on(RESET_PLAN)).unwrap(),
            install::RESET_PLAN
        );
        assert_eq!(fs::read_to_string(lamp.on(PLAN_KEPT)).unwrap(), old);
        assert_eq!(
            lamp.state().settings[RESET_PLAN],
            sha256_hex(install::RESET_PLAN.as_bytes())
        );
        assert!(
            !lamp
                .said
                .iter()
                .any(|line| line.starts_with(&format!("kept {RESET_PLAN}"))),
            "{:?}",
            lamp.said
        );
    }
}

/// The build's plan already there, recorded or not: no change, no backup.
#[test]
fn the_builds_plan_already_there_is_no_change_and_no_backup() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.config.setup = true;
    put_plan(&lamp, install::RESET_PLAN);
    lamp.install().unwrap();
    assert!(!lamp.on(PLAN_KEPT).exists());
    assert_eq!(
        lamp.state().settings[RESET_PLAN],
        sha256_hex(install::RESET_PLAN.as_bytes())
    );
    let before = tree(&lamp.root);
    assert_eq!(lamp.install().unwrap().changed, Vec::<String>::new());
    assert_eq!(tree(&lamp.root), before);
}

/// Without `--setup on`, a lamp with a plan (set up from the app) gets the
/// build's, and a lamp with none (set up by hand, as lamp-4ace) gets none:
/// with setup's marker a plan would arm the 5 s reset.
#[test]
fn without_setup_on_a_plan_there_follows_the_build_and_none_is_never_added() {
    let mut none = Lamp::new(188, &[]);
    none.install().unwrap();
    assert!(!none.on(RESET_PLAN).exists());
    assert!(!none.state().settings.contains_key(RESET_PLAN));

    let mut lamp = Lamp::new(188, &[]);
    put_plan(&lamp, include_str!("fixtures/reset-plan-ef6a2b9a7.json"));
    lamp.install().unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(RESET_PLAN)).unwrap(),
        install::RESET_PLAN
    );
    assert_eq!(
        fs::read_to_string(lamp.on(PLAN_KEPT)).unwrap(),
        include_str!("fixtures/reset-plan-ef6a2b9a7.json")
    );
}

/// (c) on #1722, 08:24: every plan install has shipped, from git, the two
/// read on lamps among them; the one it ships now first.
#[test]
fn the_plans_install_shipped_are_listed() {
    let now = sha256_hex(install::RESET_PLAN.as_bytes());
    assert_eq!(install::RESET_PLAN_SHIPPED[0], now, "put {now} first");
    for (text, start) in [
        (
            include_str!("fixtures/reset-plan-4de8ebe1c.json"),
            "5dff6f81",
        ),
        (
            include_str!("fixtures/reset-plan-ef6a2b9a7.json"),
            "de872e78cb60",
        ),
    ] {
        let sha = sha256_hex(text.as_bytes());
        assert!(sha.starts_with(start));
        assert!(install::RESET_PLAN_SHIPPED.contains(&sha.as_str()), "{sha}");
    }
    let mut unique = install::RESET_PLAN_SHIPPED.to_vec();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), install::RESET_PLAN_SHIPPED.len());
}

/// #2791's product half: a product lamp's look is the eyes' full look, so
/// the voice's full look and the eyes' `--full-look` go on together, with
/// the same file, and the sight file is encoded from the look's picture.
#[test]
fn the_product_full_look_is_on_in_both_units_with_one_file() {
    let eyes = include_str!("../../../deploy/product/lamp-eyes.service");
    let voice = include_str!("../../../deploy/product/lamp-voice.service");
    let exec = eyes
        .lines()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    assert!(
        exec.contains(
            " --full-look 1280x960 --full-look-file /run/lampos-eyes/look.jpg --sight-from-look on"
        ),
        "{exec}"
    );
    assert!(
        exec.contains(" --sight-file /run/lampos-eyes/sight.jpg "),
        "{exec}"
    );
    assert!(
        voice
            .lines()
            .any(|line| line == "Environment=LAMP_LOOK_FULL=on")
    );
    assert!(
        voice
            .lines()
            .any(|line| line == "Environment=LAMP_EYES_FULL_LOOK_FILE=/run/lampos-eyes/look.jpg")
    );
}

// Independent #2948 install admission controls, appended without changing
// existing test bodies. These inspect installed files, not runtime privacy.
fn install_review_head_drop_in(disables_head: bool) {
    const PINS: &str = "/etc/lampOS/controls/controls-pins.json";
    const DROP_IN: &str = "/etc/systemd/system/lamp-voice.service.d/30-local.conf";
    const VOICE: &str = "/etc/systemd/system/lamp-voice.service";
    const EXPRESSION: &str = "/etc/systemd/system/lamp-expression.service";
    let mut lamp = Lamp::new(188, &[]);
    let mut pins: serde_json::Value =
        serde_json::from_str(SETTINGS.iter().find(|(path, _)| *path == PINS).unwrap().1).unwrap();
    pins["legacy_head"] = true.into();
    pins["review_owned_marker"] = "keep this local value".into();
    let before_pins = serde_json::to_string_pretty(&pins).unwrap();
    let drop_in = if disables_head {
        "[Service]\nEnvironment=LAMP_HEAD_TOUCH=off\n"
    } else {
        "[Service]\nEnvironment=LOCAL_REVIEW_MARKER=kept\n"
    };
    for path in [PINS, DROP_IN] {
        fs::create_dir_all(lamp.on(path).parent().unwrap()).unwrap();
    }
    fs::write(lamp.on(PINS), &before_pins).unwrap();
    fs::write(lamp.on(DROP_IN), drop_in).unwrap();
    let before_voice = fs::read(lamp.on(VOICE)).ok();
    let before_expression = fs::read(lamp.on(EXPRESSION)).ok();
    let result = lamp.install();
    let after_pins: serde_json::Value =
        serde_json::from_slice(&fs::read(lamp.on(PINS)).unwrap()).unwrap();
    let voice = fs::read_to_string(lamp.on(VOICE)).unwrap_or_default();
    let expression = fs::read_to_string(lamp.on(EXPRESSION)).unwrap_or_default();
    eprintln!(
        "disabling_override={disables_head}, install_ok={}, legacy_head={:?}, base_voice_head={}, base_expression_head={}, drop_in_kept={}",
        result.is_ok(),
        after_pins.get("legacy_head"),
        voice.contains("Environment=LAMP_HEAD_TOUCH=on"),
        expression.contains(" --head-touch"),
        fs::read_to_string(lamp.on(DROP_IN)).unwrap() == drop_in,
    );
    assert_eq!(fs::read_to_string(lamp.on(DROP_IN)).unwrap(), drop_in);
    if disables_head {
        assert!(
            result.is_err(),
            "install admitted head-enabled Expression beside a preserved Voice head-off override"
        );
        assert_eq!(fs::read_to_string(lamp.on(PINS)).unwrap(), before_pins);
        assert_eq!(fs::read(lamp.on(VOICE)).ok(), before_voice);
        assert_eq!(fs::read(lamp.on(EXPRESSION)).ok(), before_expression);
    } else {
        result.unwrap();
        assert_eq!(after_pins.get("legacy_head"), None);
        assert_eq!(after_pins["review_owned_marker"], "keep this local value");
        for (name, installed) in [
            ("lamp-voice.service", voice),
            ("lamp-expression.service", expression),
        ] {
            assert_eq!(
                installed,
                PRODUCT.iter().find(|(unit, _)| *unit == name).unwrap().1
            );
        }
    }
}

#[test]
fn install_review_head_pair_keeps_a_benign_drop_in() {
    install_review_head_drop_in(false);
}

#[test]
fn install_review_head_pair_refuses_a_disabling_drop_in_before_mutation() {
    install_review_head_drop_in(true);
}

#[test]
fn install_review_head_pair_refuses_a_removed_mute_before_mutation() {
    const PINS: &str = "/etc/lampOS/controls/controls-pins.json";
    const DROP_IN: &str = "/etc/systemd/system/lamp-voice.service.d/40-local-command.conf";
    const VOICE: &str = "/etc/systemd/system/lamp-voice.service";
    const EXPRESSION: &str = "/etc/systemd/system/lamp-expression.service";
    let mut lamp = Lamp::new(188, &[]);
    let product_voice = PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-voice.service")
        .unwrap()
        .1;
    let exec = product_voice
        .lines()
        .find(|line| line.starts_with("ExecStart="))
        .unwrap();
    let mute = " --controls-mute /var/lib/lampOS/voice/mute/record.json";
    assert!(exec.contains(mute));
    let command = exec.replace(mute, "");
    assert!(!command.contains("--controls-mute"));
    let drop_in = format!("[Service]\nExecStart=\n{command}\n");
    let mut pins: serde_json::Value =
        serde_json::from_str(SETTINGS.iter().find(|(path, _)| *path == PINS).unwrap().1).unwrap();
    pins["legacy_head"] = true.into();
    pins["review_owned_marker"] = "keep this local value".into();
    let before_pins = serde_json::to_string_pretty(&pins).unwrap();
    for path in [PINS, DROP_IN] {
        fs::create_dir_all(lamp.on(path).parent().unwrap()).unwrap();
    }
    fs::write(lamp.on(PINS), &before_pins).unwrap();
    fs::write(lamp.on(DROP_IN), &drop_in).unwrap();
    let before_voice = fs::read(lamp.on(VOICE)).ok();
    let before_expression = fs::read(lamp.on(EXPRESSION)).ok();
    let result = lamp.install();
    let after_pins: serde_json::Value =
        serde_json::from_slice(&fs::read(lamp.on(PINS)).unwrap()).unwrap();
    let voice = fs::read_to_string(lamp.on(VOICE)).unwrap_or_default();
    let expression = fs::read_to_string(lamp.on(EXPRESSION)).unwrap_or_default();
    eprintln!(
        "removed_mute_override=true, install_ok={}, legacy_head={:?}, base_voice_head={}, base_expression_head={}, drop_in_kept={}, override_has_mute={}",
        result.is_ok(),
        after_pins.get("legacy_head"),
        voice.contains("Environment=LAMP_HEAD_TOUCH=on"),
        expression.contains(" --head-touch"),
        fs::read_to_string(lamp.on(DROP_IN)).unwrap() == drop_in,
        command.contains("--controls-mute"),
    );
    assert_eq!(fs::read_to_string(lamp.on(DROP_IN)).unwrap(), drop_in);
    assert!(
        result.is_err(),
        "install admitted head-enabled Expression beside a preserved Voice command without --controls-mute"
    );
    assert_eq!(fs::read_to_string(lamp.on(PINS)).unwrap(), before_pins);
    assert_eq!(fs::read(lamp.on(VOICE)).ok(), before_voice);
    assert_eq!(fs::read(lamp.on(EXPRESSION)).ok(), before_expression);
}

#[test]
fn install_review_head_pair_refusal_precedes_state_and_host_mutation() {
    use std::os::unix::fs::symlink;
    for (path, drop_in) in [
        (
            "/etc/systemd/system/lamp-voice.service.d/30-local.conf",
            "[Service]\nEnvironmentFile=/etc/lampOS/voice/local.env\n",
        ),
        (
            "/etc/systemd/system/lamp-.service.d/30-local.conf",
            "[Service]\nEnvironment=LAMP_HEAD_TOUCH=off\n",
        ),
        (
            "/run/systemd/system/lamp-expression.service.d/30-local.conf",
            "[Service]\nEnvironment=LAMP_BUS_ROOT=/run/isolated\n",
        ),
        (
            "/usr/local/lib/systemd/system/lamp-voice.service.d/30-local.conf",
            "[Service]\nEnvironment=LAMP_HEAD_TOUCH=off\n",
        ),
        (
            "/etc/systemd/system/lamp-body.service.d/30-local.conf",
            "[Service]\nEnvironment=LAMP_HEAD_TOUCH=off\n",
        ),
        (
            "/usr/local/lib/systemd/system/lamp-body.service.d/30-local.conf",
            "[Service]\nEnvironment=LAMP_BUS_ROOT=/run/isolated\n",
        ),
    ] {
        let mut lamp = Lamp::new(188, &[]);
        fs::create_dir_all(lamp.on(path).parent().unwrap()).unwrap();
        fs::write(lamp.on(path), drop_in).unwrap();
        let records = Records::new(lamp.on(&lamp.config.records));
        drop(records.lock().unwrap());
        fs::write(lamp.on("/var/lib/lampos-update/state.json"), "{not json").unwrap();
        let current = lamp.on("/opt/lampOS/body/current");
        fs::create_dir_all(current.parent().unwrap()).unwrap();
        symlink("b".repeat(64), &current).unwrap();
        let before = tree(&lamp.root);
        let error = lamp.install().unwrap_err();
        assert!(error.contains("local override"), "{error}");
        assert_eq!(tree(&lamp.root), before, "{path}");
        assert!(lamp.host.calls.is_empty(), "{:?}", lamp.host.calls);
    }
}

#[test]
fn install_review_head_pair_retry_keeps_calibration_and_is_idempotent() {
    const PINS: &str = "/etc/lampOS/controls/controls-pins.json";
    const DROP_IN: &str = "/etc/systemd/system/lamp-voice.service.d/30-local.conf";
    let mut lamp = Lamp::new(188, &[]);
    let mut pins: serde_json::Value =
        serde_json::from_str(SETTINGS.iter().find(|(path, _)| *path == PINS).unwrap().1).unwrap();
    pins["legacy_head"] = true.into();
    pins["every_ms"] = 7.into();
    pins["head_rest"] = serde_json::Value::Array(
        pins["head_pads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|pad| serde_json::json!({"name": pad["name"], "rest": "low", "reads": "level"}))
            .collect(),
    );
    let before = serde_json::to_string_pretty(&pins).unwrap();
    for path in [PINS, DROP_IN] {
        fs::create_dir_all(lamp.on(path).parent().unwrap()).unwrap();
    }
    fs::write(lamp.on(PINS), &before).unwrap();
    fs::write(
        lamp.on(DROP_IN),
        "[Service]\nEnvironment=LAMP_HEAD_TOUCH=off\n",
    )
    .unwrap();
    assert!(lamp.install().is_err());
    assert_eq!(fs::read_to_string(lamp.on(PINS)).unwrap(), before);
    fs::remove_file(lamp.on(DROP_IN)).unwrap();
    lamp.install().unwrap();
    pins.as_object_mut().unwrap().remove("legacy_head");
    let installed_pins: serde_json::Value =
        serde_json::from_slice(&fs::read(lamp.on(PINS)).unwrap()).unwrap();
    assert_eq!(installed_pins, pins);
    let installed = tree(&lamp.root);
    let calls = lamp.host.calls.len();
    let again = lamp.install().unwrap();
    assert!(again.changed.is_empty(), "{:?}", again.changed);
    assert_eq!(tree(&lamp.root), installed);
    assert_eq!(lamp.host.calls.len(), calls);
}

#[test]
fn second_review_body_head_off_refuses_before_bundle_mutation() {
    const DROP_IN: &str = "/etc/systemd/system/lamp-body.service.d/30-local.conf";
    const PINS: &str = "/etc/lampOS/controls/controls-pins.json";
    let mut lamp = Lamp::new(188, &[]);
    fs::create_dir_all(lamp.on(DROP_IN).parent().unwrap()).unwrap();
    let drop_in = "[Service]\nEnvironment=LAMP_HEAD_TOUCH=off\n";
    fs::write(lamp.on(DROP_IN), drop_in).unwrap();
    let result = lamp.install();
    let pins = fs::read_to_string(lamp.on(PINS)).ok();
    let voice =
        fs::read_to_string(lamp.on("/etc/systemd/system/lamp-voice.service")).unwrap_or_default();
    let expression = fs::read_to_string(lamp.on("/etc/systemd/system/lamp-expression.service"))
        .unwrap_or_default();
    eprintln!(
        "install_ok={}, kept_body_off={}, voice_head_on={}, expression_head_on={}, pins_written={}",
        result.is_ok(),
        fs::read_to_string(lamp.on(DROP_IN)).unwrap() == drop_in,
        voice
            .lines()
            .any(|line| line == "Environment=LAMP_HEAD_TOUCH=on"),
        expression.lines().any(|line| line.starts_with("ExecStart=")
            && line.split_whitespace().any(|word| word == "--head-touch")),
        pins.is_some()
    );
    assert!(
        result.is_err(),
        "install admitted the new head bundle beside a preserved Body head-off override"
    );
    assert!(pins.is_none(), "refusal must precede product pins creation");
}

#[test]
fn install_head_body_keeps_factory_calibration() {
    let mut lamp = Lamp::new(188, &[]);
    let path = lamp.on("/etc/lampOS/body/lamp.env");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let calibration = "# Measured on this lamp.\nBODY_POSES=\"--home 1772,2057,2034 --folded-arm 2050,2059 --stand 1772,2057,2034,2657,2602 --gaze 782,557 --pitch-window 1670,1995 --torque on\"\n";
    fs::write(&path, calibration).unwrap();
    lamp.install().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), calibration);
    let body = fs::read_to_string(lamp.on("/etc/systemd/system/lamp-body.service")).unwrap();
    assert_eq!(
        body,
        PRODUCT
            .iter()
            .find(|(name, _)| *name == "lamp-body.service")
            .unwrap()
            .1
    );
    assert!(body.contains("Environment=LAMP_HEAD_TOUCH=on"));
    assert!(body.contains("EnvironmentFile=/etc/lampOS/body/lamp.env"));
}

#[test]
fn install_head_body_refuses_calibration_environment_overrides_before_mutation() {
    for calibration in [
        "BODY_POSES=\"--home 1772,2057,2034\"\nLAMP_HEAD_TOUCH=off\n",
        "BODY_POSES=\"--home 1772,2057,2034\"\nLAMP_BUS_ROOT=/run/isolated\n",
        "BODY_POSES=\"--home 1772,2057,2034\\\n\"\n",
        "BODY_POSES=\"--home 1772,2057,2034\nLAMP_HEAD_TOUCH=off\"\n",
    ] {
        let mut lamp = Lamp::new(188, &[]);
        let path = lamp.on("/etc/lampOS/body/lamp.env");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, calibration).unwrap();
        let records = Records::new(lamp.on(&lamp.config.records));
        drop(records.lock().unwrap());
        let before = tree(&lamp.root);
        let error = lamp.install().unwrap_err();
        assert!(error.contains("Body calibration"), "{error}");
        assert_eq!(tree(&lamp.root), before);
        assert!(lamp.host.calls.is_empty(), "{:?}", lamp.host.calls);
    }
}

/// lamp-c0a4's base units after an install to stable (#3733): its
/// `lamp-*.service` units as `deploy/product/` was on 19 Oct
/// (4de8ebe1c), from before lamp-cloud was on in the product.
fn units_of_19_oct() -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/units-19-oct");
    let mut units: Vec<(String, String)> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read_to_string(&path).unwrap())
        })
        .collect();
    units.sort();
    assert!(
        units.iter().any(|(name, text)| name == "lamp-cloud.service"
            && text.contains("Off unless set: a drop-in turns it on")),
        "the fixture is 19 Oct's"
    );
    units
}

/// A lamp whose `/etc/systemd/system/` holds 19 Oct's units, and no drop-in.
fn a_lamp_of_19_oct(leave_out: &[&str]) -> Lamp {
    let lamp = Lamp::new(188, leave_out);
    let units = lamp.on(install::UNITS);
    fs::create_dir_all(&units).unwrap();
    for (name, text) in units_of_19_oct() {
        fs::write(units.join(name), text).unwrap();
    }
    lamp
}

/// What `systemctl cat` would print for every product unit on the lamp.
fn printed(lamp: &Lamp) -> String {
    PRODUCT
        .iter()
        .filter(|(name, _)| !name.starts_with('/'))
        .filter_map(|(name, _)| {
            let path = format!("{}{name}", install::UNITS);
            let text = fs::read_to_string(lamp.on(&path)).ok()?;
            Some(format!("# {path}\n{text}\n"))
        })
        .collect()
}

/// #3733: today's install over 19 Oct's units writes every product unit as
/// the build has it, lamp-cloud's with `LAMP_CLOUD=on`; check-units names
/// the old lamp-cloud before, and passes the units after.
#[test]
fn an_install_over_19_octs_units_writes_each_as_the_build_has_it() {
    use lamp_update::check_units;
    let mut lamp = a_lamp_of_19_oct(&[]);
    let before = check_units::check(
        &check_units::embedded(),
        &check_units::parse(&printed(&lamp)),
    );
    assert!(!before.passes());
    assert!(matches!(
        before.units["lamp-cloud.service"],
        check_units::Verdict::Differs(_)
    ));
    let said = before.said();
    assert!(
        said.contains("unit /etc/systemd/system/lamp-cloud.service leaves LAMP_CLOUD off; the product sets it on\n"),
        "{said}"
    );

    lamp.install().unwrap();
    let mut services = 0;
    for (name, text) in PRODUCT {
        if !(name.starts_with("lamp-") && name.ends_with(".service")) {
            continue;
        }
        services += 1;
        let path = format!("{}{name}", install::UNITS);
        assert_eq!(fs::read_to_string(lamp.on(&path)).unwrap(), *text, "{name}");
    }
    assert!(services >= units_of_19_oct().len());
    let cloud = fs::read_to_string(lamp.on("/etc/systemd/system/lamp-cloud.service")).unwrap();
    assert!(
        cloud
            .lines()
            .any(|line| line == "Environment=LAMP_CLOUD=on")
    );
    let after = check_units::check(
        &check_units::embedded(),
        &check_units::parse(&printed(&lamp)),
    );
    assert!(
        after
            .units
            .values()
            .all(|verdict| *verdict == check_units::Verdict::Same),
        "{}",
        after.said()
    );
    assert!(after.switches_off.is_empty(), "{:?}", after.switches_off);
}

/// #3733: an install that ends before its units, for each way it can,
/// ends with an error that begins `units not written: ` and the reason,
/// and leaves 19 Oct's units as they were, not one of them half-written.
/// Once the cause is gone, the next install writes them all.
#[test]
fn an_install_that_ends_before_its_units_says_so_and_keeps_the_old_ones() {
    let units = install::UNITS;
    let old_cloud = units_of_19_oct()
        .into_iter()
        .find(|(name, _)| name == "lamp-cloud.service")
        .unwrap()
        .1;
    let check = |lamp: &mut Lamp, before: &BTreeMap<PathBuf, String>, why: &str| {
        let error = lamp.install().unwrap_err();
        let prefix = format!("{}: ", install::UNITS_NOT_WRITTEN);
        assert!(error.starts_with(&prefix) && error.contains(why), "{error}");
        assert_eq!(&tree(&lamp.on(units)), before, "{why}");
        assert_eq!(
            fs::read_to_string(lamp.on("/etc/systemd/system/lamp-cloud.service")).unwrap(),
            old_cloud
        );
    };

    // The records locked by another lamp-update.
    let mut lamp = a_lamp_of_19_oct(&[]);
    let before = tree(&lamp.on(units));
    let held = Records::new(lamp.on(&lamp.config.records)).lock().unwrap();
    check(
        &mut lamp,
        &before,
        "units not written: another lamp-update is running",
    );
    drop(held);
    lamp.install().unwrap();
    assert_ne!(tree(&lamp.on(units)), before);

    // The head reader's preflight refuses a drop-in that turns it off.
    let mut lamp = a_lamp_of_19_oct(&[]);
    let drop_in = "/etc/systemd/system/lamp-body.service.d/30-local.conf";
    fs::create_dir_all(lamp.on(drop_in).parent().unwrap()).unwrap();
    fs::write(
        lamp.on(drop_in),
        "[Service]\nEnvironment=LAMP_HEAD_TOUCH=off\n",
    )
    .unwrap();
    let before = tree(&lamp.on(units));
    let error = lamp.install().unwrap_err();
    assert!(
        error.starts_with("units not written: ") && error.contains("local override"),
        "{error}"
    );
    assert_eq!(tree(&lamp.on(units)), before);

    // A build without one of the parts.
    let mut lamp = a_lamp_of_19_oct(&["lamp-eyes"]);
    let before = tree(&lamp.on(units));
    check(&mut lamp, &before, "build 188 carries no lamp-eyes");

    // A channel with no build.
    let mut lamp = a_lamp_of_19_oct(&[]);
    lamp.channel
        .files
        .remove(&format!("{CHANNEL}{}", manifest::ENVELOPE));
    let before = tree(&lamp.on(units));
    check(&mut lamp, &before, "the channel has published no build");

    // A part's file that is not what was signed.
    let mut lamp = a_lamp_of_19_oct(&[]);
    lamp.channel.files.insert(
        format!("{CHANNEL}lamp-body"),
        b"not what was signed\n".to_vec(),
    );
    let before = tree(&lamp.on(units));
    check(&mut lamp, &before, "lamp-body does not match its SHA-256");
}

#[cfg(unix)]
mod head_touch_preflight_files {
    use super::*;
    use std::{
        io::{self, Read},
        os::unix::fs::{FileTypeExt, MetadataExt, symlink},
        process::{Child, Command, ExitStatus, Stdio},
        time::{Duration, Instant},
    };

    const CHILD_ROOT: &str = "LAMP_UPDATE_HEAD_PREFLIGHT_TEST_ROOT";
    const DROP_IN: &str = "/etc/systemd/system/lamp-voice.service.d/30-local.conf";
    const TARGET: &str = "/etc/lampOS/head-preflight-local.conf";
    const BENIGN: &str = "[Service]\nEnvironment=LOCAL_PREFLIGHT_MARKER=kept\n";

    #[derive(Clone, Copy, Debug)]
    enum Case {
        Fifo,
        FifoNoWriter,
        BodyFifo,
        Directory,
        Regular,
        RegularSymlink,
        Missing,
        DanglingSymlink,
        NullMask,
    }

    impl Case {
        fn refuses(self) -> bool {
            matches!(
                self,
                Self::Fifo | Self::FifoNoWriter | Self::BodyFifo | Self::Directory
            )
        }

        fn local_path(self) -> &'static str {
            match self {
                Self::BodyFifo => "/etc/lampOS/body/lamp.env",
                _ => DROP_IN,
            }
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    struct Kept {
        device: u64,
        inode: u64,
        mode: u32,
        bytes: Option<String>,
        target: Option<PathBuf>,
    }

    // Never open a special node while taking the fixture's before/after image.
    fn kept(path: &Path) -> io::Result<Option<Kept>> {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        Ok(Some(Kept {
            device: meta.dev(),
            inode: meta.ino(),
            mode: meta.mode(),
            bytes: if meta.is_file() {
                Some(sha256_hex(&fs::read(path)?))
            } else {
                None
            },
            target: if meta.file_type().is_symlink() {
                Some(fs::read_link(path)?)
            } else {
                None
            },
        }))
    }

    fn image(root: &Path) -> BTreeMap<PathBuf, Kept> {
        let mut result = BTreeMap::new();
        let mut folders = vec![root.to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if fs::symlink_metadata(&path).unwrap().is_dir() {
                    folders.push(path.clone());
                }
                result.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    kept(&path).unwrap().unwrap(),
                );
            }
        }
        result
    }

    struct Running(Child);

    impl Running {
        fn reap(&mut self) -> io::Result<ExitStatus> {
            if let Ok(Some(status)) = self.0.try_wait() {
                return Ok(status);
            }
            // Even if the status probe or kill reports an error, attempt wait;
            // the child may have exited between the probe and the signal.
            let _ = self.0.kill();
            self.0.wait()
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            // These direct children create no processes or threads of their
            // own beyond the test harness. Reap even on an unexpected error.
            let _ = self.reap();
        }
    }

    fn make_fifo(path: &Path) -> io::Result<()> {
        // rustix does not expose mkfifoat on Apple. Finish and reap this
        // portable fixture utility before starting the install process.
        let mut child = Running(
            Command::new("mkfifo")
                .args(["-m", "600"])
                .arg(path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = child.0.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(io::Error::other(format!("mkfifo fixture exited {status}")))
                };
            }
            if Instant::now() >= deadline {
                child.reap()?;
                return Err(io::Error::other("mkfifo fixture setup deadline"));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn exercise(case: Case, work: Option<&Path>) {
        let mut lamp = Lamp::new(188, &[]);
        if let Some(work) = work {
            assert!(case.refuses(), "only refusal cases need a child watchdog");
            assert!(lamp.root.starts_with(work), "parent owns all child scratch");
        }
        let path = lamp.on(case.local_path());
        let target = lamp.on(TARGET);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        match case {
            Case::Fifo | Case::FifoNoWriter | Case::BodyFifo => {
                fs::rename(
                    work.expect("FIFO has an owned child").join("prepared-fifo"),
                    &path,
                )
                .unwrap();
                assert!(fs::symlink_metadata(&path).unwrap().file_type().is_fifo());
            }
            Case::Directory => fs::create_dir(&path).unwrap(),
            Case::Regular => fs::write(&path, BENIGN).unwrap(),
            Case::RegularSymlink => {
                fs::write(&target, BENIGN).unwrap();
                symlink(&target, &path).unwrap();
            }
            Case::Missing => {}
            Case::DanglingSymlink => symlink(&target, &path).unwrap(),
            Case::NullMask => {
                assert!(
                    fs::metadata("/dev/null")
                        .unwrap()
                        .file_type()
                        .is_char_device()
                );
                symlink("/dev/null", &path).unwrap();
            }
        }
        let mut pins: serde_json::Value =
            serde_json::from_str(SETTINGS.iter().find(|(p, _)| *p == PINS).unwrap().1).unwrap();
        pins["legacy_head"] = true.into();
        pins["preflight_owned_marker"] = "keep".into();
        fs::create_dir_all(lamp.on(PINS).parent().unwrap()).unwrap();
        fs::write(lamp.on(PINS), serde_json::to_vec(&pins).unwrap()).unwrap();
        // The updater may create its lock before preflight. Precreate it so
        // the refusal image tests all subsequent mutation, including records.
        drop(Records::new(lamp.on(&lamp.config.records)).lock().unwrap());
        if case.refuses() {
            fs::create_dir_all(lamp.on("/etc/systemd/system")).unwrap();
            fs::write(lamp.on("/var/lib/lampos-update/state.json"), "{not json").unwrap();
            let current = lamp.on("/opt/lampOS/body/current");
            fs::create_dir_all(current.parent().unwrap()).unwrap();
            symlink("b".repeat(64), &current).unwrap();
            for name in [
                "lamp-voice.service",
                "lamp-expression.service",
                "lamp-controls.service",
                "lamp-body.service",
            ] {
                fs::write(
                    lamp.on(&format!("/etc/systemd/system/{name}")),
                    format!("old local {name}\n"),
                )
                .unwrap();
            }
        }
        let before = image(&lamp.root);
        let drop_in = kept(&path).unwrap();
        let target_file = kept(&target).unwrap();
        assert!(lamp.host.calls.is_empty());
        // Publish atomically, after all setup and the snapshot, immediately
        // before the real install call. No FIFO has been opened yet.
        if let Some(work) = work {
            fs::write(work.join("ready.tmp"), lamp.root.to_str().unwrap()).unwrap();
            fs::rename(work.join("ready.tmp"), work.join("ready")).unwrap();
        }
        let result = lamp.install();
        if case.refuses() {
            let error = result.unwrap_err();
            assert!(error.contains(case.local_path()), "{error}");
            assert_eq!(image(&lamp.root), before, "{case:?}: refusal mutated files");
            assert!(lamp.host.calls.is_empty(), "{:?}", lamp.host.calls);
            assert!(lamp.host.steps.is_empty() && lamp.host.boot_steps.is_empty());
        } else {
            assert_eq!(result.unwrap().sequence, 188);
            assert_eq!(kept(&path).unwrap(), drop_in, "{case:?}: kept override");
            assert_eq!(kept(&target).unwrap(), target_file, "{case:?}: kept target");
            let after: serde_json::Value =
                serde_json::from_slice(&fs::read(lamp.on(PINS)).unwrap()).unwrap();
            pins.as_object_mut().unwrap().remove("legacy_head");
            assert_eq!(after, pins, "normal head-pins migration still happens");
            assert!(!lamp.on("/etc/lampOS/body/lamp.env").exists());
            assert!(
                lamp.host
                    .calls
                    .iter()
                    .any(|call| call.starts_with("enable "))
            );
        }
        if let Some(work) = work {
            fs::write(work.join("finished"), format!("{case:?}")).unwrap();
        }
    }

    fn ready_root(work: &Path) -> io::Result<Option<PathBuf>> {
        let root = match fs::read_to_string(work.join("ready")) {
            Ok(root) => PathBuf::from(root),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if !root.starts_with(work) {
            return Err(io::Error::other("ready witness is outside parent scratch"));
        }
        Ok(Some(root))
    }

    fn parent(case: Case, name: &str, work: &Path) -> io::Result<()> {
        if matches!(case, Case::Fifo | Case::FifoNoWriter | Case::BodyFifo) {
            make_fifo(&work.join("prepared-fifo"))?;
        }
        let log = work.join("child.log");
        let output = fs::File::create(&log)?;
        let mut child = Running(
            Command::new(std::env::current_exe()?)
                .args(["--exact", name, "--nocapture", "--test-threads=1"])
                .env(CHILD_ROOT, work)
                .env("TMPDIR", work)
                .stdin(Stdio::null())
                .stdout(Stdio::from(output.try_clone()?))
                .stderr(Stdio::from(output))
                .spawn()?,
        );
        let setup_deadline = Instant::now() + Duration::from_secs(15);
        let mut install_deadline = None;
        let mut fifo = None;
        let mut writer: Option<fs::File> = None;
        let status = loop {
            if install_deadline.is_none()
                && let Some(root) = ready_root(work)?
            {
                fifo = Some(root.join(case.local_path().trim_start_matches('/')));
                install_deadline = Some(Instant::now() + Duration::from_secs(5));
            }
            if let Some(status) = child.0.try_wait()? {
                break Some(status);
            }
            if matches!(case, Case::Fifo | Case::BodyFifo)
                && writer.is_none()
                && let Some(path) = &fifo
            {
                match rustix::fs::open(
                    path,
                    rustix::fs::OFlags::WRONLY
                        | rustix::fs::OFlags::NONBLOCK
                        | rustix::fs::OFlags::CLOEXEC,
                    rustix::fs::Mode::empty(),
                ) {
                    Ok(fd) => {
                        let file: fs::File = fd.into();
                        if !file.metadata()?.file_type().is_fifo() {
                            return Err(io::Error::other("FIFO witness changed file type"));
                        }
                        // A nonblocking FIFO writer opens only once a reader
                        // has arrived. Hold it without data: old read_to_string
                        // is now blocked in its read, not fixture preparation.
                        writer = Some(file);
                    }
                    Err(rustix::io::Errno::NXIO | rustix::io::Errno::NOENT) => {}
                    Err(error) => return Err(error.into()),
                }
            }
            if Instant::now() >= install_deadline.unwrap_or(setup_deadline) {
                break None;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let fifo_reader_reached = writer.is_some();
        let reaped = child.reap()?;
        drop(writer);
        // A fast child can publish ready and exit between the witness read
        // and try_wait. Consume its final witness after a witnessed exit.
        // A setup timeout still cannot be relabelled as a post-ready timeout.
        let ready = install_deadline.is_some() || (status.is_some() && ready_root(work)?.is_some());
        let mut journal = String::new();
        fs::File::open(&log)?
            .take(4096)
            .read_to_string(&mut journal)?;
        if !ready {
            return Err(io::Error::other(format!(
                "{case:?}: fixture never reached its ready witness; reaped={reaped}; {journal}"
            )));
        }
        if status.is_none() {
            return Err(io::Error::other(format!(
                "{case:?}: install exceeded its post-ready deadline; FIFO-reader-reached={fifo_reader_reached}; reaped={reaped}; {journal}"
            )));
        }
        if !reaped.success() || !work.join("finished").is_file() {
            return Err(io::Error::other(format!(
                "{case:?}: install child failed after ready; FIFO-reader-reached={fifo_reader_reached}; reaped={reaped}; {journal}"
            )));
        }
        Ok(())
    }

    fn run(case: Case, name: &str) {
        if !case.refuses() {
            // These regular/missing paths cannot block on special-file I/O.
            // Keep the full fresh install and its durability under the suite
            // bound, like the other install tests, rather than a liveness timer.
            exercise(case, None);
            return;
        }
        if let Some(work) = std::env::var_os(CHILD_ROOT) {
            exercise(case, Some(Path::new(&work)));
            return;
        }
        let work = tempfile::tempdir().unwrap();
        let result = parent(case, name, work.path());
        // parent has killed/reaped its child before scratch removal or an
        // assertion panic; no blocked thread or orphaned fixture is left.
        work.close().unwrap();
        result.unwrap();
    }

    #[test]
    fn fifo_drop_in_is_refused_before_mutation() {
        run(
            Case::Fifo,
            "head_touch_preflight_files::fifo_drop_in_is_refused_before_mutation",
        );
    }

    #[test]
    fn fifo_without_a_writer_is_refused_before_mutation() {
        // The separate original-code witness supplies a writer. This case
        // must refuse with no writer at all, including during open itself.
        run(
            Case::FifoNoWriter,
            "head_touch_preflight_files::fifo_without_a_writer_is_refused_before_mutation",
        );
    }

    #[test]
    fn fifo_body_calibration_is_refused_before_mutation() {
        run(
            Case::BodyFifo,
            "head_touch_preflight_files::fifo_body_calibration_is_refused_before_mutation",
        );
    }

    #[test]
    fn directory_drop_in_is_refused_before_mutation() {
        run(
            Case::Directory,
            "head_touch_preflight_files::directory_drop_in_is_refused_before_mutation",
        );
    }

    #[test]
    fn regular_benign_drop_in_is_preserved() {
        run(
            Case::Regular,
            "head_touch_preflight_files::regular_benign_drop_in_is_preserved",
        );
    }

    #[test]
    fn symlink_to_regular_drop_in_is_preserved() {
        run(
            Case::RegularSymlink,
            "head_touch_preflight_files::symlink_to_regular_drop_in_is_preserved",
        );
    }

    #[test]
    fn missing_local_files_keep_install_compatibility() {
        run(
            Case::Missing,
            "head_touch_preflight_files::missing_local_files_keep_install_compatibility",
        );
    }

    #[test]
    fn dangling_drop_in_keeps_missing_file_compatibility() {
        run(
            Case::DanglingSymlink,
            "head_touch_preflight_files::dangling_drop_in_keeps_missing_file_compatibility",
        );
    }

    #[test]
    fn dev_null_drop_in_mask_is_preserved() {
        run(
            Case::NullMask,
            "head_touch_preflight_files::dev_null_drop_in_mask_is_preserved",
        );
    }
}

/// Every shipped unit that hides the body's servo port from itself says it
/// with `-`, so a port not there when the unit starts (a boot race, the body
/// unplugged, a lamp without one) is passed over, and then not hidden for
/// that run: systemd sets up the namespace once, at start, and the next start
/// hides it. Without it systemd fails
/// the unit at start (226/NAMESPACE), and the voice's restart guard left
/// lamp-a0ae mute on 28 Oct. Read from every unit under deploy/, so a new
/// per-lamp copy is held to it too.
#[test]
fn a_servo_port_not_there_never_fails_a_unit_that_hides_it() {
    fn units(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                units(&path, found);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "service")
            {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    units(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy"),
        &mut found,
    );
    let mut hiding = Vec::new();
    for unit in &found {
        for line in fs::read_to_string(unit).unwrap().lines() {
            let Some(paths) = line.strip_prefix("InaccessiblePaths=") else {
                continue;
            };
            for path in paths.split_whitespace() {
                if path.contains("ttyACM") || path.contains("@SERVO_DEVICE@") {
                    assert!(
                        path.starts_with('-'),
                        "{}: InaccessiblePaths={path} fails the unit when the port isn't there; write -{path}",
                        unit.display()
                    );
                    hiding.push(unit.file_name().unwrap().to_owned());
                }
            }
        }
    }
    // The product's, the generic package's, the two per-lamp copies and the
    // attended pilot's: a check that found none would pass on nothing.
    assert!(hiding.len() >= 5, "only {hiding:?} hide the servo port");
}

#[test]
fn developer_kit_install_stays_off_and_reinstall_removes_old_shared_links() {
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    let paths = lamp_update::developer::Paths::under(&lamp.root);
    assert!(!paths.flag.exists());
    for unit in lamp_update::developer::READERS {
        let path = paths.units.join(format!("{unit}.d/developer-kit.conf"));
        assert!(fs::symlink_metadata(&path).is_err());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("../lamp-control.service.d/developer.conf", path).unwrap();
    }
    lamp.install().unwrap();
    for unit in lamp_update::developer::READERS {
        assert!(
            fs::symlink_metadata(paths.units.join(format!("{unit}.d/developer-kit.conf"))).is_err()
        );
    }
    assert!(!paths.flag.exists());
}

/// lamp-control's state folder keeps the owner's yes to a skill's task
/// (#6305, `lamp_control::task_yes`), from which #6304's one-run token is
/// minted. Every other product unit that runs as `lampos`, as lamp-control
/// does, can't write it: `ProtectSystem=strict` with no write path over it,
/// or the folder hidden (`InaccessiblePaths=-/var/lib/lampos-control`, the
/// Reviewer-lead's P2 on #6346). A new `lampos` unit is held to it too.
#[test]
fn no_other_lampos_unit_can_write_lamp_controls_yes() {
    no_other_lampos_unit_can_write("/var/lib/lampos-control", Some("lampos-control"));
}

/// The apps' socket folder (`/run/lampos-apps`) is lamp-control's to bind in:
/// a unit that runs as `lampos` and could write it (no `ProtectSystem=strict`)
/// could remove `apps.sock` and bind its own, and every app would talk to it
/// (SubDarren's P2 on #7793). It is hidden from them as the state folder is.
#[test]
fn no_other_lampos_unit_can_write_the_apps_socket_folder() {
    no_other_lampos_unit_can_write("/run/lampos-apps", None);
}

fn no_other_lampos_unit_can_write(folder: &str, state_directory: Option<&str>) {
    let covers = |path: &str| {
        let path = path.trim_start_matches(['-', '+']).trim_end_matches('/');
        path.is_empty() || folder == path || folder.starts_with(&format!("{path}/"))
    };
    let mut held = Vec::new();
    for (name, text) in PRODUCT.iter() {
        let service = section(text, "Service");
        if !service.contains(&"User=lampos") || *name == "lamp-control.service" {
            continue;
        }
        let values = |key: &str| -> Vec<String> {
            service
                .iter()
                .filter_map(|line| line.strip_prefix(key))
                .flat_map(|paths| {
                    paths
                        .split_whitespace()
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                })
                .collect()
        };
        let hidden = values("InaccessiblePaths=")
            .iter()
            .any(|path| path.trim_start_matches('-') == folder);
        let strict = service.contains(&"ProtectSystem=strict")
            && !values("ReadWritePaths=").iter().any(|path| covers(path))
            && !values("StateDirectory=")
                .iter()
                .any(|dir| Some(dir.as_str()) == state_directory);
        assert!(
            hidden || strict,
            "{name} runs as lampos and could write {folder}: add InaccessiblePaths=-{folder}"
        );
        held.push(*name);
    }
    for name in [
        "lamp-tasks.service",
        "lamp-body.service",
        "lamp-eyes.service",
        "lamp-skills.service",
    ] {
        assert!(held.contains(&name), "{name} was not checked: {held:?}");
    }
}

/// A build from before the voice carried its same-voice check still
/// installs every part; the check is said missing, once, and not put beside
/// the voice, while the turn-end worker still is.
#[test]
fn a_build_without_the_same_voice_check_still_installs() {
    let mut lamp = Lamp::new(188, &["lamp-same-voice"]);
    lamp.install().unwrap();
    assert!(lamp.on("/opt/lampOS/voice/current/lamp-voice").is_file());
    assert!(lamp.on("/opt/lampOS/voice/current/lamp-turn-end").is_file());
    assert!(
        !lamp
            .on("/opt/lampOS/voice/current/lamp-same-voice")
            .exists()
    );
    let said: Vec<&String> = lamp
        .said
        .iter()
        .filter(|line| line.contains("lamp-same-voice"))
        .collect();
    assert_eq!(said.len(), 1, "{:?}", lamp.said);
    assert!(
        said[0].contains("build 188 carries no lamp-same-voice"),
        "{said:?}"
    );
}

/// Who was here reaches a lamp by the Store, not the product's install
/// (#5751, the first builder's ruling of 9 Nov): the product already runs
/// what it reads, the room's presence and one function for every skill, and
/// keeps it to times only, with no "someone the lamp knows" and no names.
#[test]
fn the_product_runs_who_was_heres_reads_with_times_only() {
    let unit = |name: &str| {
        let text = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1;
        section(text, "Service")
    };
    assert!(
        unit("lamp-eyes.service").contains(&"Environment=LAMP_PRESENCE=on"),
        "the eyes lack LAMP_PRESENCE=on"
    );
    assert!(
        unit("lamp-voice.service").contains(&"Environment=LAMP_USE_SKILL=on"),
        "the voice lacks LAMP_USE_SKILL=on"
    );
    for line in unit("lamp-skills.service") {
        for closed in ["LAMP_WHO_WAS_HERE_KNOWN=", "LAMP_WHO_WAS_HERE_NAMES="] {
            assert!(!line.contains(&format!("Environment={closed}")), "{line}");
        }
    }
    let why = install::NOT_PRODUCT_SKILLS
        .iter()
        .find(|(name, _)| *name == "who-was-here")
        .unwrap()
        .1;
    assert!(why.contains("the Store"), "who-was-here's reason: {why}");
}

/// Guard mode, an installable skill from the Store (#5752, #1685): the
/// product carries its texts with skills' lines alone and describes its
/// tool off first, and opens nothing more of it. Texts from the app, names,
/// arrivals by sound and turning it on from the app stay off.
#[test]
fn the_product_carries_guard_modes_texts_alone_and_its_off_first_words() {
    let unit = |name: &str| {
        let text = install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1;
        section(text, "Service")
    };
    let cloud = unit("lamp-cloud.service");
    let skills = unit("lamp-skills.service");
    assert!(
        cloud.contains(&"Environment=LAMP_SKILL_MESSAGES=on"),
        "the cloud lacks LAMP_SKILL_MESSAGES=on"
    );
    assert!(
        skills.contains(&"Environment=LAMP_GUARD_WORDS_V2=on"),
        "the skills lack LAMP_GUARD_WORDS_V2=on"
    );
    for line in cloud.iter().chain(&skills) {
        for closed in [
            "LAMP_MESSAGES=",
            "LAMP_GUARD_NAMES=",
            "LAMP_GUARD_SOUNDS=",
            "LAMP_GUARD_FROM_APP=",
        ] {
            assert!(!line.contains(&format!("Environment={closed}")), "{line}");
        }
    }
}

/// Debian's openresolv file as the V2 image leaves it
/// (`scripts/imager/build-orangepi-v2.sh`): `name_servers=`, which
/// openresolv puts before the router's.
const RESOLVCONF_V2_IMAGE: &str = include_str!("fixtures/resolvconf-v2-image.conf");

/// The region file lamp-cloud keeps, which `lamp-update region` reads.
const REGION: &str = install::REGION_FILE;

#[test]
fn the_region_file_is_the_one_the_voice_reads() {
    assert_eq!(REGION, lamp_voice::second_provider::REGION_FILE);
}

fn asked(lamp: &Lamp, argv: &str) -> usize {
    let call = format!("refresh {argv}");
    lamp.host.calls.iter().filter(|done| **done == call).count()
}

#[test]
fn the_name_servers_line_is_replaced_in_place_and_every_other_line_kept() {
    // #6256: absent, the V2 image's, already fixed, and back again.
    let absent = install::resolvconf_fixed(None, install::NAME_SERVERS);
    assert_eq!(absent, format!("{}\n", install::NAME_SERVERS));
    let china = install::resolvconf_fixed(Some(RESOLVCONF_V2_IMAGE), install::NAME_SERVERS);
    assert_eq!(
        china,
        RESOLVCONF_V2_IMAGE.replace(install::NAME_SERVERS_IMAGE, install::NAME_SERVERS)
    );
    assert!(
        china.contains("#name_servers=127.0.0.1\n"),
        "a comment is kept"
    );
    for fixed in [&absent, &china] {
        assert_eq!(
            &install::resolvconf_fixed(Some(fixed), install::NAME_SERVERS),
            fixed
        );
    }
    assert_eq!(
        install::resolvconf_fixed(Some(&china), install::NAME_SERVERS_IMAGE),
        RESOLVCONF_V2_IMAGE,
        "back to the image's file byte for byte"
    );
    // A second `name_servers*` line goes; the first one's place is kept.
    assert_eq!(
        install::resolvconf_fixed(
            Some("a=1\nname_servers=x\nb=2\n  name_servers_append=y\n"),
            install::NAME_SERVERS
        ),
        format!("a=1\n{}\nb=2\n", install::NAME_SERVERS)
    );
}

#[test]
fn the_resolver_options_line_is_kept_once_and_names_no_server() {
    // lamp-7271, 3 Dec: a dead first name server cost every lookup 5 s.
    let added = install::resolvconf_options(Some(RESOLVCONF_V2_IMAGE));
    assert_eq!(
        added,
        format!("{RESOLVCONF_V2_IMAGE}{}\n", install::RESOLV_OPTIONS)
    );
    assert_eq!(
        install::resolvconf_options(Some(&added)),
        added,
        "already so"
    );
    assert_eq!(
        install::resolvconf_options(Some(
            "a=1\nresolv_conf_options=\"timeout:5\"\nb=2\nresolv_conf_options=x\n"
        )),
        format!("a=1\n{}\nb=2\n", install::RESOLV_OPTIONS),
        "another options line is replaced in its place, a second one goes"
    );
    assert_eq!(
        install::resolvconf_options(None),
        format!("{}\n", install::RESOLV_OPTIONS)
    );
    // The servers' line is left as it is.
    let china = install::resolvconf_fixed(Some(&added), install::NAME_SERVERS);
    assert_eq!(install::resolvconf_options(Some(&china)), china);
    // At most a second a server, and no address of any server in it.
    assert!(install::RESOLV_OPTIONS.contains("timeout:1"));
    assert!(!install::RESOLV_OPTIONS.chars().any(|c| c == '.'));
}

#[test]
fn the_v2_image_keeps_cloudflare_and_google_and_never_names_chinas_servers() {
    // The Reviewer-lead's HOLD on #6386: China's resolvers only on a lamp
    // placed in China, never from the image.
    // Read at run time, not `include_str!`: the script is outside lampOS/,
    // so a lampOS-only copy must still build and run this crate's tests
    // (`repo_file`, #9220): skipped there, failing in CI.
    let Some(script) = repo_file::path("scripts/imager/build-orangepi-v2.sh") else {
        return;
    };
    let imager = fs::read_to_string(&script).unwrap();
    assert!(
        imager.contains(install::NAME_SERVERS_IMAGE),
        "the image's line"
    );
    assert!(RESOLVCONF_V2_IMAGE.contains(install::NAME_SERVERS_IMAGE));
    assert!(
        imager.contains(install::RESOLV_OPTIONS),
        "a new image has the 1 s options from the start"
    );
    for chinese in ["223.5.5.5", "119.29.29.29", "aliyun", "tencent"] {
        assert!(!imager.contains(chinese), "{chinese}");
    }
}

#[test]
fn a_lamp_placed_in_china_lists_chinas_name_and_time_servers_after_the_routers() {
    let mut lamp = Lamp::new(188, &[]);
    fs::create_dir_all(lamp.on("/etc")).unwrap();
    fs::write(lamp.on(install::RESOLVCONF_PATH), RESOLVCONF_V2_IMAGE).unwrap();
    fs::create_dir_all(lamp.on(REGION).parent().unwrap()).unwrap();
    fs::write(lamp.on(REGION), "CN\n").unwrap();
    let done = lamp.install().unwrap();
    for path in [install::RESOLVCONF_PATH, install::TIMESYNCD_PATH] {
        assert!(done.changed.contains(&format!("wrote {path}")), "{path}");
    }
    let text = fs::read_to_string(lamp.on(install::RESOLVCONF_PATH)).unwrap();
    let servers: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("name_servers"))
        .collect();
    assert_eq!(servers, [install::NAME_SERVERS]);
    assert!(text.ends_with(&format!("{}\n", install::RESOLV_OPTIONS)));
    let (ali, cloudflare) = (
        text.find("223.5.5.5").unwrap(),
        text.find("1.1.1.1").unwrap(),
    );
    assert!(text.find("119.29.29.29").unwrap() < cloudflare && ali < cloudflare);
    let time = fs::read_to_string(lamp.on(install::TIMESYNCD_PATH)).unwrap();
    let lines: Vec<&str> = time.lines().filter(|line| !line.starts_with('#')).collect();
    assert_eq!(
        lines,
        [
            "[Time]",
            "FallbackNTP=",
            "FallbackNTP=0.debian.pool.ntp.org 1.debian.pool.ntp.org ntp.aliyun.com ntp.tencent.com cn.pool.ntp.org",
        ]
    );
    assert_eq!(asked(&lamp, "resolvconf -u"), 1, "{:?}", lamp.host.calls);
    // The region's restart and the first time sync's (#8874).
    let restart = "systemctl try-restart systemd-timesyncd";
    assert_eq!(asked(&lamp, restart), 2);
    let again = lamp.install().unwrap();
    assert_eq!(again.changed, Vec::<String>::new());
    assert_eq!(
        asked(&lamp, "resolvconf -u"),
        1,
        "already so: nothing asked"
    );
    assert_eq!(asked(&lamp, restart), 2);
}

#[test]
fn any_other_lamp_keeps_its_fallback_and_gets_no_time_drop_in() {
    // "" from the backend, no region file, and one that cannot be read.
    for region in [Some(""), None, Some("unreadable")] {
        let mut lamp = Lamp::new(188, &[]);
        fs::create_dir_all(lamp.on("/etc")).unwrap();
        fs::write(lamp.on(install::RESOLVCONF_PATH), RESOLVCONF_V2_IMAGE).unwrap();
        match region {
            Some("unreadable") => fs::create_dir_all(lamp.on(REGION)).unwrap(),
            Some(text) => {
                fs::create_dir_all(lamp.on(REGION).parent().unwrap()).unwrap();
                fs::write(lamp.on(REGION), text).unwrap();
            }
            None => {}
        }
        lamp.install().unwrap();
        // The image's servers kept; only the 1 s options added.
        assert_eq!(
            fs::read_to_string(lamp.on(install::RESOLVCONF_PATH)).unwrap(),
            format!("{RESOLVCONF_V2_IMAGE}{}\n", install::RESOLV_OPTIONS),
            "{region:?}"
        );
        assert_eq!(asked(&lamp, "resolvconf -u"), 1, "{region:?}");
        assert!(!lamp.on(install::TIMESYNCD_PATH).exists(), "{region:?}");
        // Only sysstat's reload (#7254), the options' resolvconf -u and the
        // first time sync's one restart (#8874), never the region's own.
        let first_sync = "refresh systemctl try-restart systemd-timesyncd";
        assert!(
            !lamp.host.calls.iter().any(|call| {
                call.starts_with("refresh")
                    && call != "refresh systemctl daemon-reload"
                    && call != "refresh resolvconf -u"
                    && call != first_sync
            }),
            "{region:?}: {:?}",
            lamp.host.calls
        );
        assert_eq!(
            lamp.host
                .calls
                .iter()
                .filter(|call| *call == first_sync)
                .count(),
            1,
            "{region:?}"
        );
    }
}

#[test]
fn a_lamp_no_longer_placed_in_china_gets_the_images_fallback_back() {
    let mut lamp = Lamp::new(188, &[]);
    fs::create_dir_all(lamp.on("/etc")).unwrap();
    fs::write(lamp.on(install::RESOLVCONF_PATH), RESOLVCONF_V2_IMAGE).unwrap();
    fs::create_dir_all(lamp.on(REGION).parent().unwrap()).unwrap();
    fs::write(lamp.on(REGION), "CN\n").unwrap();
    lamp.install().unwrap();
    // lamp-cloud writes "" and lamp-region.path runs `lamp-update region`.
    fs::write(lamp.on(REGION), "\n").unwrap();
    let mut changed = Vec::new();
    let mut said = Vec::new();
    install::region_servers(
        &lamp.root,
        &mut lamp.host,
        &mut changed,
        &mut |line: &str| said.push(line.to_owned()),
    )
    .unwrap();
    assert_eq!(
        changed,
        [
            format!("wrote {}", install::RESOLVCONF_PATH),
            format!("removed {}", install::TIMESYNCD_PATH),
        ]
    );
    assert_eq!(
        fs::read_to_string(lamp.on(install::RESOLVCONF_PATH)).unwrap(),
        format!("{RESOLVCONF_V2_IMAGE}{}\n", install::RESOLV_OPTIONS),
        "the image's servers back, the options kept"
    );
    assert!(!lamp.on(install::TIMESYNCD_PATH).exists());
    assert_eq!(asked(&lamp, "resolvconf -u"), 2);
    // Install's two (the region's and the first time sync's, #8874), then
    // the region's removal.
    assert_eq!(asked(&lamp, "systemctl try-restart systemd-timesyncd"), 3);
    assert_eq!(said, Vec::<String>::new());
}

#[test]
fn the_region_units_run_lamp_update_region_as_root_at_boot_and_on_a_change() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap_or_else(|| panic!("{name} not in the product"))
            .1
    };
    let path = unit("lamp-region.path");
    assert!(path.contains(&format!("PathChanged={REGION}\n")));
    assert!(path.contains("Unit=lamp-region.service\n"));
    let service = unit("lamp-region.service");
    for line in [
        "User=root",
        "Type=oneshot",
        "ExecStart=/opt/lampOS/update/current/lamp-update region",
        "ReadWritePaths=/etc -/run/resolvconf",
        "WantedBy=multi-user.target",
    ] {
        assert!(service.lines().any(|kept| kept == line), "{line}");
    }
}

/// #7254: install writes sysstat's two drop-ins, each running its unit only
/// while `/etc/lampOS/sysstat-on` is there, and reloads systemd once; a run
/// with them unchanged writes and reloads nothing.
#[test]
fn sysstats_collection_is_off_until_its_file_and_written_once() {
    use std::os::unix::fs::PermissionsExt;
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    for path in install::SYSSTAT_DROPINS {
        assert_eq!(
            fs::read_to_string(lamp.on(path)).unwrap(),
            install::SYSSTAT_DROPIN,
            "{path}"
        );
        let mode = fs::metadata(lamp.on(path)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644, "{path}");
    }
    assert_eq!(asked(&lamp, "systemctl daemon-reload"), 1);
    // Again: nothing written, no reload.
    let mut changed = Vec::new();
    let mut said = Vec::new();
    install::sysstat_quiet(
        &lamp.root,
        &mut lamp.host,
        &mut changed,
        &mut |line: &str| said.push(line.to_owned()),
    )
    .unwrap();
    assert!(changed.is_empty(), "{changed:?}");
    assert_eq!(asked(&lamp, "systemctl daemon-reload"), 1);
    assert!(said.is_empty(), "{said:?}");
}

/// #7254: the drop-ins' bytes, pinned: the condition is the only setting,
/// and the line says why and how to turn it back on.
#[test]
fn sysstats_drop_in_bytes_are_pinned() {
    assert_eq!(
        install::SYSSTAT_DROPIN,
        "# lamp-update (#7254): sysstat's collection fills /var/log, the lamp's 47 MB RAM log disk, every 10 minutes for nothing the lamp reads; touch /etc/lampOS/sysstat-on to collect again.\n[Unit]\nConditionPathExists=/etc/lampOS/sysstat-on\n"
    );
    assert_eq!(
        install::SYSSTAT_DROPINS,
        [
            "/etc/systemd/system/sysstat-collect.service.d/lampos.conf",
            "/etc/systemd/system/sysstat-summary.service.d/lampos.conf",
        ]
    );
    assert!(install::SYSSTAT_DROPIN.contains(install::SYSSTAT_ON_PATH));
}

/// #7254: a lamp without sysstat gets the same files, harmless with no unit
/// to drop into, and a drop-in changed on the lamp is put back.
#[test]
fn a_lamp_without_sysstat_gets_the_same_harmless_drop_ins() {
    let mut lamp = Lamp::new(188, &[]);
    assert!(
        !lamp
            .on("/lib/systemd/system/sysstat-collect.service")
            .exists()
    );
    let mut changed = Vec::new();
    install::sysstat_quiet(&lamp.root, &mut lamp.host, &mut changed, &mut |_| {}).unwrap();
    assert_eq!(
        changed,
        install::SYSSTAT_DROPINS.map(|path| format!("wrote {path}"))
    );
    fs::write(lamp.on(install::SYSSTAT_DROPINS[0]), "[Unit]\n").unwrap();
    let mut changed = Vec::new();
    install::sysstat_quiet(&lamp.root, &mut lamp.host, &mut changed, &mut |_| {}).unwrap();
    assert_eq!(changed, [format!("wrote {}", install::SYSSTAT_DROPINS[0])]);
    assert_eq!(asked(&lamp, "systemctl daemon-reload"), 2);
}

/// #8874: install writes the first time sync's drop-in and the lease hook,
/// 0644, and asks timesyncd to restart once; a run with both unchanged
/// writes and asks nothing.
#[test]
fn the_first_time_syncs_files_are_written_once() {
    use std::os::unix::fs::PermissionsExt;
    let mut lamp = Lamp::new(188, &[]);
    lamp.install().unwrap();
    for (path, text) in [
        (install::FAST_TIME_PATH, install::FAST_TIME),
        (install::LEASE_HOOK_PATH, install::LEASE_HOOK),
    ] {
        assert_eq!(fs::read_to_string(lamp.on(path)).unwrap(), text, "{path}");
        let mode = fs::metadata(lamp.on(path)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644, "{path}");
    }
    let restarts = asked(&lamp, "systemctl try-restart systemd-timesyncd");
    assert!(restarts >= 1);
    let mut changed = Vec::new();
    let mut said = Vec::new();
    install::fast_time_sync(
        &lamp.root,
        &mut lamp.host,
        &mut changed,
        &mut |line: &str| said.push(line.to_owned()),
    )
    .unwrap();
    assert!(changed.is_empty(), "{changed:?}");
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(
        asked(&lamp, "systemctl try-restart systemd-timesyncd"),
        restarts
    );
}

/// #8874: the files' bytes, pinned: anycast servers first, Debian's pool
/// after them, as fallbacks only; a 5 s retry; the hook restarts timesyncd
/// only on a lease and only while the clock is not synchronized.
#[test]
fn the_first_time_syncs_bytes_are_pinned() {
    assert_eq!(
        install::FAST_TIME,
        "# lamp-update (#8874): a fast first time sync: anycast servers first, Debian's pool after, and a short retry.\n[Time]\nFallbackNTP=time.cloudflare.com time.windows.com time.google.com 0.debian.pool.ntp.org 1.debian.pool.ntp.org\nConnectionRetrySec=5\n"
    );
    assert!(!install::FAST_TIME.contains("\nNTP="));
    assert_eq!(
        install::LEASE_HOOK,
        "# lamp-update (#8874): a lease before the first time sync asks for the time at once.\ncase \"$reason\" in\nBOUND|REBOOT|RENEW|REBIND|BOUND6|REBOOT6)\n\t[ -e /run/systemd/timesync/synchronized ] || systemctl try-restart --no-block systemd-timesyncd.service || :\n\t;;\nesac\n"
    );
    assert_eq!(install::LEASE_HOOK_PATH, "/etc/dhcpcd.exit-hook");
}

/// #8874: a lamp placed in China keeps the region's servers: the first
/// sync's drop-in sorts before the region's in the same folder, timesyncd
/// adds each non-empty `FallbackNTP=` to the list before it, and the
/// region's `[Time]` starts with an empty one, a reset.
#[test]
fn the_regions_time_servers_win_over_the_first_syncs() {
    let first = Path::new(install::FAST_TIME_PATH);
    let region = Path::new(install::TIMESYNCD_PATH);
    assert_eq!(first.parent(), region.parent());
    assert!(first.file_name() < region.file_name());
    let time = install::TIMESYNCD.split_once("[Time]\n").unwrap().1;
    assert!(time.starts_with("FallbackNTP=\n"), "{time:?}");
    assert!(!install::FAST_TIME.contains("FallbackNTP=\n"));
}

/// #8874: an exit hook that is not lamp-update's is never replaced, and it
/// is said; the drop-in is written all the same.
#[test]
fn an_exit_hook_of_someone_elses_is_left() {
    let mut lamp = Lamp::new(188, &[]);
    fs::create_dir_all(lamp.on("/etc")).unwrap();
    fs::write(lamp.on(install::LEASE_HOOK_PATH), "# the owner's own\n").unwrap();
    let mut changed = Vec::new();
    let mut said = Vec::new();
    install::fast_time_sync(
        &lamp.root,
        &mut lamp.host,
        &mut changed,
        &mut |line: &str| said.push(line.to_owned()),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(lamp.on(install::LEASE_HOOK_PATH)).unwrap(),
        "# the owner's own\n"
    );
    assert_eq!(changed, [format!("wrote {}", install::FAST_TIME_PATH)]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("not lamp-update's"), "{said:?}");
}

/// #7254: `lamp-region.service`, the boot one-shot a lamp in a home runs
/// from `update/current`, may write both drop-ins (its `ReadWritePaths`
/// holds `/etc`).
#[test]
fn the_region_unit_may_write_sysstats_drop_ins() {
    let service = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-region.service")
        .unwrap()
        .1;
    let writes: Vec<&str> = service
        .lines()
        .filter_map(|line| line.strip_prefix("ReadWritePaths="))
        .flat_map(str::split_whitespace)
        .map(|at| at.trim_start_matches('-'))
        .collect();
    for path in install::SYSSTAT_DROPINS {
        assert!(
            writes.iter().any(|at| path.starts_with(&format!("{at}/"))),
            "{path} not in {writes:?}"
        );
    }
}

/// The `systemd-run` asked for #7254 part 2's removal, as the host records it.
fn sysstat_removal(lamp: &Lamp) -> Vec<String> {
    lamp.host
        .calls
        .iter()
        .filter(|call| call.starts_with("refresh systemd-run"))
        .cloned()
        .collect()
}

/// #7254 part 2: only sysstat's own daily files (`sa` or `sar` and digits)
/// directly in /var/log/sysstat are removed, each said by name and size,
/// through one transient unit that may write that folder only.
#[test]
fn only_sysstats_own_kept_files_are_removed() {
    let mut lamp = Lamp::new(188, &[]);
    let folder = lamp.on(install::SYSSTAT_KEPT);
    fs::create_dir_all(&folder).unwrap();
    for (name, bytes) in [
        ("sa18", 146_028),
        ("sar17", 672_320),
        ("sa1", 3),
        ("sa", 1),
        ("saXY", 1),
        ("sadc", 1),
        ("sa18.bak", 1),
        ("notes", 1),
    ] {
        fs::write(folder.join(name), vec![0u8; bytes]).unwrap();
    }
    let mut said = Vec::new();
    let removed = install::sysstat_kept_removed(
        &lamp.root,
        &mut |argv: &[&str]| lamp.host.refresh(argv),
        &mut |line: &str| said.push(line.to_owned()),
    )
    .unwrap();
    assert_eq!(
        removed,
        [
            "/var/log/sysstat/sa1",
            "/var/log/sysstat/sa18",
            "/var/log/sysstat/sar17",
        ]
    );
    assert_eq!(
        sysstat_removal(&lamp),
        [
            "refresh systemd-run --wait --collect --quiet --property=ProtectSystem=strict \
          --property=ReadWritePaths=/var/log/sysstat --property=NoNewPrivileges=yes \
          /bin/rm -f -- /var/log/sysstat/sa1 /var/log/sysstat/sa18 /var/log/sysstat/sar17"
        ]
    );
    assert_eq!(
        said,
        [
            "sysstat's kept file removed: /var/log/sysstat/sa1 (3 bytes)",
            "sysstat's kept file removed: /var/log/sysstat/sa18 (146028 bytes)",
            "sysstat's kept file removed: /var/log/sysstat/sar17 (672320 bytes)",
        ]
    );
    for name in ["sa", "saXY", "sadc", "sa18.bak", "notes"] {
        assert!(!install::sysstat_kept_name(name), "{name}");
    }
}

/// #7254 part 2: a link, a folder, or a file of that name anywhere else is
/// never followed or touched; with nothing of sysstat's kept, nothing runs.
#[test]
fn a_link_a_folder_or_a_file_elsewhere_is_never_removed() {
    let mut lamp = Lamp::new(188, &[]);
    let folder = lamp.on(install::SYSSTAT_KEPT);
    fs::create_dir_all(folder.join("sa02")).unwrap();
    fs::write(folder.join("sa02").join("sa03"), "inside a folder").unwrap();
    let elsewhere = lamp.on("/etc/lampOS/sa04");
    fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
    fs::write(&elsewhere, "elsewhere").unwrap();
    std::os::unix::fs::symlink(&elsewhere, folder.join("sa01")).unwrap();
    fs::write(lamp.on("/var/log/sa05"), "beside the folder").unwrap();
    let removed = install::sysstat_kept_removed(
        &lamp.root,
        &mut |argv: &[&str]| lamp.host.refresh(argv),
        &mut |_| {},
    )
    .unwrap();
    assert!(removed.is_empty(), "{removed:?}");
    assert!(sysstat_removal(&lamp).is_empty());
    // No folder at all: nothing either.
    let mut bare = Lamp::new(188, &[]);
    assert!(
        install::sysstat_kept_removed(
            &bare.root,
            &mut |argv: &[&str]| bare.host.refresh(argv),
            &mut |_| {}
        )
        .unwrap()
        .is_empty()
    );
    assert!(sysstat_removal(&bare).is_empty());
}

/// #7254 part 2, the first builder's P3: a sysstat folder it can't list is
/// said and left, and never fails the region's boot run.
#[test]
fn a_kept_folder_it_cant_list_is_said_and_never_fails_the_boot_run() {
    let mut lamp = Lamp::new(188, &[]);
    let folder = lamp.on(install::SYSSTAT_KEPT);
    fs::create_dir_all(folder.parent().unwrap()).unwrap();
    // A plain file where the folder should be: listing it fails.
    fs::write(&folder, "not a folder").unwrap();
    let mut said = Vec::new();
    let removed = install::sysstat_kept_removed(
        &lamp.root,
        &mut |argv: &[&str]| lamp.host.refresh(argv),
        &mut |line: &str| said.push(line.to_owned()),
    )
    .unwrap();
    assert!(removed.is_empty());
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("sysstat's kept files are left: /var/log/sysstat: "),
        "{said:?}"
    );
    assert!(sysstat_removal(&lamp).is_empty());
}

/// #7254 part 2: with /etc/lampOS/sysstat-on (the owner wants sysstat),
/// nothing is removed, and nothing is said.
#[test]
fn with_sysstat_on_nothing_kept_is_removed() {
    let mut lamp = Lamp::new(188, &[]);
    let folder = lamp.on(install::SYSSTAT_KEPT);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("sa18"), "kept").unwrap();
    let on = lamp.on(install::SYSSTAT_ON_PATH);
    fs::create_dir_all(on.parent().unwrap()).unwrap();
    fs::write(&on, "").unwrap();
    let mut said = Vec::new();
    let removed = install::sysstat_kept_removed(
        &lamp.root,
        &mut |argv: &[&str]| lamp.host.refresh(argv),
        &mut |line: &str| said.push(line.to_owned()),
    )
    .unwrap();
    assert!(removed.is_empty());
    assert!(said.is_empty(), "{said:?}");
    assert!(sysstat_removal(&lamp).is_empty());
    assert!(folder.join("sa18").exists());
}

/// The reviewer-lead's P3 on #8314: a `systemd-run` that keeps failing is
/// said once for each distinct error, never again each round, and no file
/// is said removed; a removal that works is said, and the next failure is
/// said again.
#[test]
fn a_removal_that_keeps_failing_is_said_once_for_each_error() {
    let lamp = Lamp::new(188, &[]);
    let folder = lamp.on(install::SYSSTAT_KEPT);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("sa18"), "kept").unwrap();
    let mut said = Vec::new();
    let remove = |error: Option<&str>, said: &mut Vec<String>| {
        install::sysstat_kept_removed(
            &lamp.root,
            &mut |_: &[&str]| error.map_or(Ok(()), |why| Err(why.to_owned())),
            &mut |line: &str| said.push(line.to_owned()),
        )
        .unwrap()
    };
    // The memory is the process's, kept with this lamp's root, so another
    // test's removal never clears it.
    let refused = "P3 test: Failed to start transient service unit: Access denied";
    for _ in 0..3 {
        assert_eq!(remove(Some(refused), &mut said), ["/var/log/sysstat/sa18"]);
    }
    let other = "P3 test: Connection timed out";
    remove(Some(other), &mut said);
    remove(Some(other), &mut said);
    assert_eq!(
        said,
        [
            format!("sysstat's kept files were not removed: {refused}"),
            format!("sysstat's kept files were not removed: {other}"),
        ]
    );
    said.clear();
    remove(None, &mut said);
    remove(Some(other), &mut said);
    assert_eq!(
        said,
        [
            "sysstat's kept file removed: /var/log/sysstat/sa18 (4 bytes)".to_owned(),
            format!("sysstat's kept files were not removed: {other}"),
        ]
    );
}

/// #7254: install removes sysstat's kept files as the boot run does, so a
/// lamp gets the journal's room at the update itself; a second install
/// finds none, runs nothing and changes nothing.
#[test]
fn an_install_removes_sysstats_kept_files_and_a_second_changes_nothing() {
    let mut lamp = Lamp::new(188, &[]);
    let folder = lamp.on(install::SYSSTAT_KEPT);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("sa18"), vec![0u8; 146_028]).unwrap();
    fs::write(folder.join("sar17"), "kept").unwrap();
    fs::write(folder.join("notes"), "not sysstat's").unwrap();
    lamp.install().unwrap();
    assert!(!folder.join("sa18").exists(), "{:?}", lamp.said);
    assert!(!folder.join("sar17").exists());
    assert!(folder.join("notes").exists());
    assert_eq!(sysstat_removal(&lamp).len(), 1, "{:?}", lamp.host.calls);
    let said = "sysstat's kept file removed: /var/log/sysstat/sa18 (146028 bytes)";
    assert!(lamp.said.iter().any(|line| line == said), "{:?}", lamp.said);
    lamp.said.clear();
    assert!(lamp.install().unwrap().changed.is_empty());
    assert_eq!(sysstat_removal(&lamp).len(), 1);
    assert!(
        !lamp.said.iter().any(|line| line.contains("sysstat")),
        "{:?}",
        lamp.said
    );
    assert!(folder.join("notes").exists());
}

/// Cloud perception is on in the product (#6543's switch-on): lamp-seen
/// with activity and the stand-up break, and the held sitting's switch
/// (inert while posture is off: no pose answer shows a close person, so
/// a sitting ends when the face is lost past the 120 s keep); the voice's yes
/// and offer, and the app's consent key, read the same
/// `LAMP_SEEN_ACTIVITY`; lamp-skills' `sooner`. Posture
/// (`LAMP_SEEN_POSTURE`) and the more doings (`LAMP_SEEN_MORE_DOINGS`,
/// #7529) are off in every unit (the owner, 30 Nov: the posture readings
/// were not correct, and the four seen reactions made the lamp chatty).
/// The journal's labels stay a diagnostics switch, in no unit, and the
/// voice's own offer (`LAMP_SEEN_VOICE_OFFER`) is in none either.
#[test]
fn the_product_sees_with_cloud_perception() {
    let unit = |name: &str| {
        install::PRODUCT
            .iter()
            .find(|(unit, _)| *unit == name)
            .unwrap()
            .1
    };
    for (name, lines) in [
        (
            "lamp-seen.service",
            &[
                "Environment=LAMP_SEEN_ACTIVITY=on",
                "Environment=LAMP_SEEN_HOLDS_SITTING=on",
                "Environment=LAMP_SEEN_BREAK_IS_STANDING=on",
            ][..],
        ),
        (
            "lamp-voice.service",
            &["Environment=LAMP_SEEN_ACTIVITY=on"][..],
        ),
        (
            "lamp-cloud.service",
            &["Environment=LAMP_SEEN_ACTIVITY=on"][..],
        ),
        (
            "lamp-skills.service",
            &["Environment=LAMP_YAWN_SOONER=on"][..],
        ),
    ] {
        let service = section(unit(name), "Service");
        for line in lines {
            assert_eq!(
                service.iter().filter(|set| *set == line).count(),
                1,
                "{name} lacks {line}"
            );
        }
    }
    for (name, _) in install::PRODUCT {
        assert!(
            !unit(name).contains("LAMP_SEEN_JOURNAL_LABELS=on"),
            "{name} sets the journal's labels"
        );
        // Posture and the more doings stay off: the posture readings were
        // not correct, and the four seen reactions made the lamp chatty
        // (the owner, 30 Nov).
        assert!(
            !unit(name).contains("LAMP_SEEN_POSTURE"),
            "{name} sets posture"
        );
        assert!(
            !unit(name).contains("LAMP_SEEN_MORE_DOINGS"),
            "{name} sets the more doings"
        );
        // The voice's own offer stays off: the yes comes from the app
        // (the first builder on #7506).
        assert!(
            !unit(name).contains("LAMP_SEEN_VOICE_OFFER"),
            "{name} sets the voice's offer"
        );
    }
}

/// A round carries a product unit only if its first `ExecStart=` is a lamp program (#7956's row on lamp-75c9: the
/// folders unit that ran `/usr/bin/install` was never in the manifest, so no round could add it).
#[test]
fn the_apps_folders_unit_is_binary_backed_so_a_round_can_carry_and_add_it() {
    let (_, text) = PRODUCT
        .iter()
        .find(|(name, _)| *name == "lamp-apps-folders.service")
        .expect("in the product's list");
    assert!(
        lamp_update::unit::linked(text)
            .is_some_and(|(folder, binary)| folder == "/opt/lampOS/apps-manage/"
                && binary == "lamp-apps-manage"),
        "{text}"
    );
}

/// An installed app's tools are on in the product (#8386's switch-on,
/// #8406): `LAMP_APP_TOOLS=on` once in each of the three units that read
/// it, `lamp-voice` (offers the tools to the model and sends its calls),
/// `lamp-control` (says each running app's tools on `apps/tools` and sends
/// `app.call` to its socket) and the apps helper's `lamp-apps-manage@`
/// (its package reader takes a manifest's `tools`), and in no other product
/// unit. With it on in the voice alone, no app would have a tool to offer;
/// in lamp-control alone, an app naming `tools` would be refused at install.
/// lamp-control and the helper read it only beside `LAMP_STORE_APPS`.
#[test]
fn the_product_offers_an_apps_tools_in_its_three_units() {
    let name = lamp_voice::app_tools::ENVIRONMENT;
    assert_eq!(name, "LAMP_APP_TOOLS");
    let owners = [
        "lamp-voice.service",
        "lamp-control.service",
        "lamp-apps-manage@.service",
    ];
    let line = format!("Environment={name}=on");
    for (unit, text) in install::PRODUCT {
        let service = section(text, "Service");
        let on = service.iter().filter(|set| **set == line).count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(name))
            .count();
        assert_eq!(on, usize::from(owners.contains(unit)), "{unit}: {line}");
        assert_eq!(mentioned, on, "{unit}: {name}");
        if on == 1 && *unit != "lamp-voice.service" {
            assert!(
                service.contains(&"Environment=LAMP_STORE_APPS=on"),
                "{unit} lacks LAMP_STORE_APPS"
            );
        }
    }
    for owner in owners {
        assert!(
            install::PRODUCT.iter().any(|(unit, _)| *unit == owner),
            "{owner} is not a product unit"
        );
    }
}

/// The new memory stack is on in the product (#9390's switch-on, after
/// ROW #9675 c7543396374: cor16h/1208g + cor17/1208h stack): each switch set `=on` exactly once in the
/// voice's unit, and named by no other product unit. Among them #9304's
/// three (`LAMP_SECOND_OWN_ECHO_CUT_END`, `LAMP_MEMORY_HITS_ROOM_NOT_ASKER`,
/// `LAMP_MEMORY_DONE_YES_AGAIN`), parked off until that corpus (the lead,
/// 5 Dec).
#[test]
fn the_product_voice_unit_turns_the_memory_stack_on() {
    for switch in [
        "LAMP_DESK_OWNER_HOLD",
        "LAMP_LAMP_LINES_OWNER",
        "LAMP_KEEP_DATES",
        "LAMP_NIGHTLY_RETRY_ONCE",
        "LAMP_REFUSED_KEEP_KEEPS_EXCHANGE",
        "LAMP_MEMORY_OBSERVE_FOLDS",
        "LAMP_SECOND_OWN_ECHO_CUT_END",
        "LAMP_MEMORY_HITS_ROOM_NOT_ASKER",
        "LAMP_MEMORY_DONE_YES_AGAIN",
    ] {
        let line = format!("Environment={switch}=on");
        for (unit, text) in install::PRODUCT {
            let on = section(text, "Service")
                .iter()
                .filter(|set| **set == line)
                .count();
            let mentioned = text
                .lines()
                .filter(|set| !set.starts_with('#') && set.contains(switch))
                .count();
            let want = usize::from(*unit == "lamp-voice.service");
            assert_eq!(on, want, "{unit}: {line}");
            assert_eq!(mentioned, want, "{unit}: {switch}");
        }
    }
}

/// `LAMP_TOLD_DATES` is on in the product (#9390): set `=on` exactly once in
/// the voice's unit, and named by no other product unit.
#[test]
fn the_product_voice_unit_turns_told_dates_on() {
    let switch = "LAMP_TOLD_DATES";
    let line = format!("Environment={switch}=on");
    for (unit, text) in install::PRODUCT {
        let on = section(text, "Service")
            .iter()
            .filter(|set| **set == line)
            .count();
        let mentioned = text
            .lines()
            .filter(|set| !set.starts_with('#') && set.contains(switch))
            .count();
        let want = usize::from(*unit == "lamp-voice.service");
        assert_eq!(on, want, "{unit}: {line}");
        assert_eq!(mentioned, want, "{unit}: {switch}");
    }
}

#[test]
fn developer_think_is_not_a_product_unit_default() {
    for (unit, text) in install::PRODUCT {
        for line in section(text, "Service") {
            assert!(
                !(line.starts_with("Environment=") && line.contains("LAMP_TASKS_THINK=")),
                "{unit}: the obsolete environment opt-in must not replace the root kit flag"
            );
        }
    }
    let docs = include_str!("../../../docs/switches.md");
    assert!(docs.contains("| Connect SDK (Tasks fast) |"));
}

/// `LAMP_ONE_FACE_FORGETS_ON_YES` is off in the product until the merged all-on memory
/// corpus shows a gain with 0 privacy leaks (the lead, 5 Dec; #9303): the
/// voice's unit never names it, not even in a commented-out line.
#[test]
fn the_product_voice_unit_names_no_9303_switch() {
    let voice = install::PRODUCT
        .iter()
        .find(|(unit, _)| *unit == "lamp-voice.service")
        .unwrap()
        .1;
    assert!(
        !voice.contains("LAMP_ONE_FACE_FORGETS_ON_YES"),
        "the voice's unit names LAMP_ONE_FACE_FORGETS_ON_YES (#9303: in no product unit)"
    );
}
