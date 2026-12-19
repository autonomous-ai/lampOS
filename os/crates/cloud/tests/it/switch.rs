//! `pai-cloud` is off unless `PAI_CLOUD=on` (the reviewer on #1418): the
//! binary itself, with a complete account aimed at a local listener, says
//! it is off and connects nowhere without the switch, and connects with it.
//! The product's unit turns it on (#1815), and stops V1's `os-server` only as
//! it really starts, never through `Conflicts=` (#1909).
use std::io::{ErrorKind, Read};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_pai-cloud");
const UNIT: &str = include_str!("../../../../deploy/product/pai-cloud.service");
const TMPFILES: &str = include_str!("../../../../deploy/product/pai.conf");

/// A `CREDENTIALS_DIRECTORY` as the unit's `LoadCredential=` makes it, with
/// the broker at `port` on this host. No backend base, so no ping is made.
fn credentials(name: &str, port: u16) -> PathBuf {
    let dir = PathBuf::from(format!("/tmp/lcw-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let account = serde_json::json!({
        "device_id": "dev-42", "mqtt_endpoint": "127.0.0.1", "mqtt_port": port,
        "mqtt_username": "lamp-dev-42", "mqtt_password": "made-up-pw",
        "fa_channel": "fa/dev-42", "fd_channel": "fd/dev-42", "llm_base_url": ""
    });
    std::fs::write(dir.join("account"), account.to_string()).unwrap();
    std::fs::write(dir.join("key"), "made-up-key\n").unwrap();
    std::fs::write(dir.join("build"), "{}").unwrap();
    dir
}

fn spawn(credentials: &Path, switch: Option<&str>) -> Child {
    let mut command = Command::new(BIN);
    command
        .env("CREDENTIALS_DIRECTORY", credentials)
        .env_remove("STATE_DIRECTORY")
        .env_remove("PAI_CLOUD")
        .env_remove("PAI_BUS_ROOT")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(value) = switch {
        command.env("PAI_CLOUD", value);
    }
    command.spawn().unwrap()
}

/// The child's exit within `wait`, or `None` (it is then killed), and what
/// it said.
fn finish(mut child: Child, wait: Duration) -> (Option<ExitStatus>, String) {
    let until = Instant::now() + wait;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut said = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut said);
    }
    (status, said)
}

/// Whether the listener is connected to within `wait`.
fn connected(listener: &TcpListener, wait: Duration) -> bool {
    let until = Instant::now() + wait;
    loop {
        match listener.accept() {
            Ok(_) => return true,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => panic!("{error}"),
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn without_the_switch_it_says_so_and_connects_nowhere() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let dir = credentials("off", listener.local_addr().unwrap().port());
    for switch in [None, Some("1"), Some("off"), Some("")] {
        let (status, said) = finish(spawn(&dir, switch), Duration::from_secs(10));
        let status =
            status.unwrap_or_else(|| panic!("{switch:?}: still running after 10 s: {said}"));
        assert!(status.success(), "{switch:?}: {status:?}");
        assert_eq!(said, "pai-cloud: off: PAI_CLOUD is not on\n", "{switch:?}");
    }
    assert!(!connected(&listener, Duration::from_millis(300)));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn with_the_switch_on_it_connects_to_the_accounts_broker() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let dir = credentials("on", listener.local_addr().unwrap().port());
    let child = spawn(&dir, Some("on"));
    let reached = connected(&listener, Duration::from_secs(10));
    let (status, said) = finish(child, Duration::ZERO);
    assert!(reached, "no connection; it said: {said}");
    assert!(status.is_none(), "it ended ({status:?}); it said: {said}");
    assert!(!said.contains("not on"), "{said}");
    // The broker's password and the key are never said.
    assert!(
        !said.contains("made-up-pw") && !said.contains("made-up-key"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// A robot set up on its own network has no account (#10751): the unit
/// hands in an empty one. pai-cloud stays up as the agents' forwarder alone,
/// with the voice's key, and goes on no broker.
#[test]
fn with_no_account_it_stays_up_as_the_agents_forwarder_only() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let dir = credentials("no-account", listener.local_addr().unwrap().port());
    std::fs::write(dir.join("account"), "\n").unwrap();
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let child = Command::new(BIN)
        .env("CREDENTIALS_DIRECTORY", &dir)
        .env("STATE_DIRECTORY", &state)
        .env("PAI_CLOUD", "on")
        .env_remove("PAI_BUS_ROOT")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Up once its forwarder's token is made: a loaded builder may take
    // seconds to start a new binary at all.
    let until = Instant::now() + Duration::from_secs(10);
    while !state.join("hermes-token").is_file() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let reached = connected(&listener, Duration::from_millis(500));
    let (status, said) = finish(child, Duration::ZERO);
    assert!(status.is_none(), "it ended ({status:?}); it said: {said}");
    assert!(!reached, "no account, yet it went on a broker: {said}");
    assert!(
        said.contains("no setup account: only the agents' forwarder, with the voice's key"),
        "{said}"
    );
    // The forwarder itself: its local token for Hermes and OpenClaw made,
    // and its listener up (or, where another forwarder holds the port, said).
    assert!(state.join("hermes-token").is_file(), "{said}");
    assert!(
        said.contains("the Hermes forwarder listens on 127.0.0.1:7741")
            || said.contains("127.0.0.1:7741 can't be listened on"),
        "{said}"
    );
    assert!(!said.contains("made-up-key"), "{said}");
    // No key either: nothing to forward with, said, and it ends.
    std::fs::remove_file(dir.join("key")).unwrap();
    let (status, said) = finish(spawn(&dir, Some("on")), Duration::from_secs(10));
    assert_eq!(status.and_then(|status| status.code()), Some(2), "{said}");
    assert!(said.contains("no voice key either"), "{said}");
    // An account that is there but doesn't read stays a fault, never the
    // forwarder alone: a lamp's broken backend.json shows failed.
    std::fs::write(dir.join("key"), "made-up-key\n").unwrap();
    std::fs::write(dir.join("account"), "{not an account").unwrap();
    let (status, said) = finish(spawn(&dir, Some("on")), Duration::from_secs(10));
    assert_eq!(status.and_then(|status| status.code()), Some(2), "{said}");
    assert!(said.contains("setup's account cannot be read"), "{said}");
    assert!(!said.contains("forwarder"), "{said}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_product_unit_is_on_and_stops_v1s_os_server_only_as_it_really_starts() {
    // #1815: on in the product, so a Lamp 2 set up from the app shows online
    // at once and after a reboot, starting with the lamp once setup is done.
    let lines: Vec<&str> = UNIT
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .collect();
    for line in [
        "Environment=PAI_CLOUD=on",
        "PartOf=pai.target",
        "WantedBy=pai.target",
        "ConditionPathExists=/var/lib/pai-setup/done",
        // V1's os-server holds the same client id: stopped as root, only
        // once the conditions have held and only with setup's account, the
        // broker's login, and a lamp without it goes on (#10751).
        "ExecStartPre=-+/bin/sh -c 'test -e /etc/pai/setup/backend.json || exit 0; exec /usr/bin/systemctl stop os-server.service'",
        "SetCredential=account:\\n",
    ] {
        assert!(lines.contains(&line), "{line}");
    }
    // Never Conflicts=: its stop is queued before the conditions are
    // checked, so a pai-cloud skipped for want of setup's account would
    // still stop os-server (the reviewer on #1909; the rule of #1418).
    assert!(
        !lines.iter().any(|line| line.starts_with("Conflicts=")),
        "a skipped pai-cloud would stop os-server"
    );
    assert!(UNIT.contains("systemctl mask pai-cloud"));
    // A robot with no account still starts it, for its agents' forwarder.
    assert!(
        !lines.contains(&"ConditionPathExists=/etc/pai/setup/backend.json"),
        "no account would skip the agents' forwarder"
    );
}

#[test]
fn lamp_4aces_cloud_on_writes_the_units_whole_drop_in() {
    // lamp-4ace's own installer (#1420) writes its drop-in whole: the switch
    // and the conflict, as it did before the product's unit was on (#1815).
    const CLOUD_ON: &str = include_str!("../../../../deploy/lamp-4ace/cloud-on.sh");
    let line = CLOUD_ON
        .lines()
        .find(|line| line.contains("> '$DROPIN'"))
        .expect("cloud-on.sh writes the drop-in");
    assert!(
        line.contains(
            r"[Unit]\nConflicts=os-server.service\n[Service]\nEnvironment=PAI_CLOUD=on\n"
        ),
        "{line}"
    );
}

/// Reviewer-lead's P3 on #2273: the photo folder pai-cloud's unit may
/// write is the one the product's tmpfiles makes at boot, `lampos`'s at
/// 0700 as the eyes require, and no unit's own runtime folder.
#[test]
fn the_photo_folder_the_unit_may_write_is_the_one_made_at_boot() {
    let writable: Vec<&str> = UNIT
        .lines()
        .filter_map(|line| line.strip_prefix("ReadWritePaths="))
        .flat_map(str::split_whitespace)
        .collect();
    assert!(writable.contains(&"-/run/pai-photos"), "{writable:?}");
    let made: Vec<Vec<&str>> = TMPFILES
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .filter(|fields| fields.get(1) == Some(&"/run/pai-photos"))
        .collect();
    assert_eq!(made, [["d", "/run/pai-photos", "0700", "pai", "pai", "-"]]);
    assert!(!UNIT.contains("RuntimeDirectory=pai-photos"));
}

/// #7659: the attachments folder pai-cloud's unit may write is the one the
/// product's tmpfiles makes at boot (tmpfs, `lampos`'s at 0700), the one
/// `pai_msgs::AttachRef::DIR` names, and no unit's own runtime folder.
#[test]
fn the_attachments_folder_the_unit_may_write_is_the_one_made_at_boot() {
    let writable: Vec<&str> = UNIT
        .lines()
        .filter_map(|line| line.strip_prefix("ReadWritePaths="))
        .flat_map(str::split_whitespace)
        .collect();
    assert_eq!(pai_msgs::AttachRef::DIR, "/run/pai-attachments");
    assert!(writable.contains(&"-/run/pai-attachments"), "{writable:?}");
    let made: Vec<Vec<&str>> = TMPFILES
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .filter(|fields| fields.get(1) == Some(&"/run/pai-attachments"))
        .collect();
    assert_eq!(
        made,
        [["d", "/run/pai-attachments", "0700", "pai", "pai", "-"]]
    );
    assert!(!UNIT.contains("RuntimeDirectory=pai-attachments"));
    // Off unless set: the product's unit doesn't turn it on.
    assert!(!UNIT.contains("PAI_ATTACHMENTS"));
}

/// The product unit may reach the skills runtime directory.
/// mode from the app, where pai-skills' unit makes it (its runtime folder,
/// given as its `--tools-dir`); a lamp without it still starts (`-`).
#[test]
fn the_unit_may_reach_lamp_skills_call_socket_where_lamp_skills_makes_it() {
    const SKILLS: &str = include_str!("../../../../deploy/product/pai-skills.service");
    let writable: Vec<&str> = UNIT
        .lines()
        .filter_map(|line| line.strip_prefix("ReadWritePaths="))
        .flat_map(str::split_whitespace)
        .collect();
    assert!(writable.contains(&"-/run/pai-skills"), "{writable:?}");
    assert!(SKILLS.contains("RuntimeDirectory=pai-skills\n"));
    assert!(SKILLS.contains("--tools-dir /run/pai-skills "));
}

/// #2813: pai-cloud's unit may reach pai-voice's app-make socket, in the
/// folder pai-voice makes for it; a lamp without it still starts (`-`).
#[test]
fn the_unit_may_reach_lamp_voices_app_make_socket() {
    let writable: Vec<&str> = UNIT
        .lines()
        .filter_map(|line| line.strip_prefix("ReadWritePaths="))
        .flat_map(str::split_whitespace)
        .collect();
    assert!(writable.contains(&"-/run/pai-app-make"), "{writable:?}");
    assert_eq!(
        std::path::Path::new(pai_cloud::make_skill::SOCKET).parent(),
        Some(std::path::Path::new("/run/pai-app-make"))
    );
}

/// Reviewer-lead's P3 on #6132: pai-cloud's unit may reach pai-voice's say
/// socket for the onboarding pages' line; a lamp without it still starts (`-`).
#[test]
fn the_unit_may_reach_lamp_voices_say_socket() {
    let writable: Vec<&str> = UNIT
        .lines()
        .filter_map(|line| line.strip_prefix("ReadWritePaths="))
        .flat_map(str::split_whitespace)
        .collect();
    assert!(writable.contains(&"-/run/pai-say"), "{writable:?}");
}

/// #7956 (the first builder, 17:35): pai-cloud puts an install's package in the apps' staging folder, which
/// `ProtectSystem=strict` made read-only for it (os error 30); the entry is optional (`-`), so a lamp without
/// the folder still starts.
#[test]
fn the_unit_may_write_the_apps_staging_folder_and_starts_without_it() {
    let writable: Vec<&str> = UNIT
        .lines()
        .filter_map(|line| line.strip_prefix("ReadWritePaths="))
        .flat_map(str::split_whitespace)
        .collect();
    assert!(
        writable.contains(&"-/var/lib/pai-apps-staging"),
        "{writable:?}"
    );
    assert!(
        !writable.contains(&"/var/lib/pai-apps-staging"),
        "a plain entry fails the unit's namespace where the folder is missing"
    );
}

/// A8 (#6852): the app's removal reaches memory. pai-cloud's unit names
/// memory's narrow socket where memory's unit opens it, for pai-cloud's own
/// group.
#[test]
fn the_unit_names_memorys_forget_socket_for_its_own_group() {
    const MEMORY: &str = include_str!("../../../../deploy/product/pai-memory.service");
    let flag = |name: &str| {
        let start = MEMORY
            .lines()
            .find_map(|line| line.strip_prefix("ExecStart="))
            .unwrap();
        let mut words = start.split_whitespace();
        words.find(|word| *word == name)?;
        words.next().map(str::to_owned)
    };
    let socket = flag("--forget-socket").expect("memory opens no forget socket");
    let given = format!(
        "Environment={}={socket}",
        pai_cloud::faces::MEMORY_ENVIRONMENT
    );
    assert!(UNIT.lines().any(|line| line == given), "{given}");
    let group = flag("--forget-group").unwrap();
    assert!(UNIT.lines().any(|line| line == format!("Group={group}")));
    let eyes = pai_cloud::faces::Eyes::from(|name| match name {
        "PAI_EYES_WHO_SOCKET" => Some("/run/pai-eyes/who.sock".to_owned()),
        "PAI_MEMORY_FORGET_SOCKET" => Some(socket.clone()),
        _ => None,
    })
    .unwrap();
    assert_eq!(eyes.memory, Some(socket.into()));
}
