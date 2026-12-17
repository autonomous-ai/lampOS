//! `pai-control serve` with the door off (#6059, the first builder's (b)):
//! the owner's side (`--admin-socket`) is served and nothing listens on the
//! network. The listener defaults on until explicitly disabled.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A folder of the test's own, short enough for a socket path on the Mac
/// (103 bytes at most).
fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(format!("/tmp/lc-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A port nothing listens on now.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// `serve` with only the test's own paths, the door as given.
fn serve(dir: &Path, port: u16, door: bool) -> Child {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pai-control"));
    command
        .args([
            "serve",
            "--name",
            "test-lamp",
            "--camera-image-folder",
            "off",
        ])
        .arg("--state-dir")
        .arg(dir.join("state"))
        .arg("--admin-socket")
        .arg(dir.join("admin/admin.sock"))
        // A run user every Mac and Linux names in /etc/passwd: the run
        // socket is bound, and a mint meets the lamp's (missing) yes.
        .args(["--run-socket-user", "root"])
        .arg("--run-socket")
        .arg(dir.join("admin/run.sock"))
        .args(["--listen", &format!("127.0.0.1:{port}")])
        .env_remove("PAI_CONTROL_RUN_SOCKET_USER")
        .env_remove("PAI_CONTROL_LOCAL_AGENT")
        .arg("--app-socket")
        .arg(dir.join("admin/apps.sock"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let folder = dir.join("kit/on");
    std::fs::create_dir_all(&folder).unwrap();
    let flag = folder.join("developer.conf");
    use std::os::unix::fs::PermissionsExt;
    for p in [&folder, folder.parent().unwrap()] {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    if door {
        assert!(!flag.exists(), "untouched setup");
    } else {
        std::fs::write(&flag, pai_msgs::kit::OFF).unwrap();
        std::fs::set_permissions(&flag, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    command.arg("--kit-flag").arg(flag).env("PAI_CONTROL", "on");
    command.spawn().unwrap()
}

/// Waits up to 10 s for `ready`.
fn wait_for(mut ready: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if ready() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// One line asked on the owner's socket, one answered.
fn ask(admin: &Path, line: &str) -> String {
    let mut stream = UnixStream::connect(admin).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    writeln!(stream, "{line}").unwrap();
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).unwrap();
    answer
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn tasks_on_and_the_door_off_serves_the_owners_side_and_nothing_on_the_network() {
    let dir = folder("tasks");
    let port = free_port();
    let child = serve(&dir, port, false);
    let admin = dir.join("admin/admin.sock");
    let up = wait_for(|| UnixStream::connect(&admin).is_ok());
    let listening = TcpStream::connect(("127.0.0.1", port)).is_ok();
    let run_socket = wait_for(|| dir.join("admin/run.sock").exists());
    let mint = if up {
        ask(
            &admin,
            r#"{"mint": {"skill": "photo-booth", "run": "task-1"}}"#,
        )
    } else {
        String::new()
    };
    stop(child);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(up, "the owner's side is served with a skill's tasks on");
    assert!(
        !listening,
        "nothing listens on the network without the door"
    );
    assert!(run_socket, "the run socket is served without the door");
    // No yes is kept for this skill: the mint is refused in words, no token.
    // The words are the yes source's own (`NoYes` today, #6509's `KeptYes`
    // next), so only the refusal's shape is held here.
    assert!(mint.contains("\"error\""), "{mint}");
    assert!(!mint.contains("\"token\""), "{mint}");
}

#[test]
fn restarted_with_developer_access_off_no_computer_reaches_the_lamp_and_the_owners_side_serves() {
    let dir = folder("restart-off");
    let port = free_port();
    let admin = dir.join("admin/admin.sock");
    let on = serve(&dir, port, true);
    assert!(wait_for(|| UnixStream::connect(&admin).is_ok()));
    assert!(wait_for(|| TcpStream::connect(("127.0.0.1", port)).is_ok()));
    let clients = ask(&admin, r#"{"clients": true}"#);
    assert!(clients.contains("\"listening\":true"), "{clients}");
    let made = ask(&admin, r#"{"code": {"grants": ["light"]}}"#);
    assert!(made.contains("\"code\""), "{made}");
    let mut held = TcpStream::connect(("127.0.0.1", port)).unwrap();
    held.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    // The helper's restart with explicit Off: the old process ends, the
    // new one starts with the door off.
    stop(on);
    let mut byte = [0u8; 1];
    let gone = std::io::Read::read(&mut held, &mut byte);
    assert!(
        matches!(gone, Ok(0) | Err(_)),
        "a connection held to the old door is dropped: {gone:?}"
    );
    let _ = std::fs::remove_file(&admin);
    let off = serve(&dir, port, false);
    let up = wait_for(|| UnixStream::connect(&admin).is_ok());
    let refused = TcpStream::connect(("127.0.0.1", port)).is_err();
    let clients = if up {
        ask(&admin, r#"{"clients": true}"#)
    } else {
        String::new()
    };
    let code = if up {
        ask(&admin, r#"{"code": {"grants": ["light"]}}"#)
    } else {
        String::new()
    };
    let mint = if up {
        ask(
            &admin,
            r#"{"mint": {"skill": "photo-booth", "run": "task-1"}}"#,
        )
    } else {
        String::new()
    };
    let run_socket = wait_for(|| dir.join("admin/run.sock").exists());
    let apps_socket = wait_for(|| dir.join("admin/apps.sock").exists());
    stop(off);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(up, "the owner's side is served after the restart");
    assert!(refused, "nothing listens on the network after Off");
    assert!(clients.contains("\"listening\":false"), "{clients}");
    assert!(
        code.contains("developer access is off on this lamp") && !code.contains("\"code\":"),
        "no pairing code is made with the door off: {code}"
    );
    // The owner's side still answers (no yes is kept for this skill: refused in words).
    assert!(mint.contains("\"error\""), "{mint}");
    assert!(run_socket, "the run socket is served");
    assert!(apps_socket, "the apps' socket is served");
}
