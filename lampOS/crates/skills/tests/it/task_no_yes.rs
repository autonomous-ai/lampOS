//! An obsolete environment value, a spoken name or a just-made marker
//! must never stand in for a folder approval from control.

use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

const STARTUP_WAIT: Duration = Duration::from_secs(20);
const REPLY_WAIT: Duration = Duration::from_secs(5);

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// One call to lamp-skills' call socket, as the voice sends it; the answer.
fn call(socket: &Path, line: &Value) -> Value {
    let mut stream = UnixStream::connect(socket).unwrap();
    stream.set_read_timeout(Some(REPLY_WAIT)).unwrap();
    stream.set_write_timeout(Some(REPLY_WAIT)).unwrap();
    writeln!(stream, "{line}").unwrap();
    let mut answer = String::new();
    BufReader::new((&stream).take(8_192))
        .read_line(&mut answer)
        .unwrap();
    serde_json::from_str(&answer).unwrap()
}

/// A Store skill `pear-probe` whose tool is `fruit_check` and whose run
/// hands a task over, in `skills`.
fn store_task_skill(skills: &Path) {
    let folder = skills.join("pear-probe");
    fs::create_dir_all(folder.join("scripts")).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        "---\nname: pear-probe\ndescription: Checks the fruit bowl.\n---\n",
    )
    .unwrap();
    fs::write(
        folder.join("skill.toml"),
        "version = \"1.0.0\"\ngrants = [\"light\"]\ntool = \"fruit_check\"\n\
         [[do]]\ntask = { task = \"Check the fruit bowl\", run = \"scripts/main.py\" }\n",
    )
    .unwrap();
    fs::write(folder.join("scripts/main.py"), "print('pear')\n").unwrap();
    let installed = lamp_skills::package::Installed {
        sha256: "cd".repeat(32),
        manifest: lamp_skills::package::Manifest {
            format: 1,
            name: "pear-probe".into(),
            version: "1.0.0".into(),
            files: Vec::new(),
        },
        from_store: true,
    };
    fs::write(
        folder.join(lamp_skills::package::INSTALLED_FROM),
        serde_json::to_vec(&installed).unwrap(),
    )
    .unwrap();
}

/// A skill `pear-made`, made here by voice with code of its own (not from
/// the Store), whose run hands a task over, in `skills`: what the `run` op
/// runs now.
fn made_task_skill(skills: &Path) {
    let folder = skills.join("pear-made");
    fs::create_dir_all(folder.join("scripts")).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        "---\nname: pear-made\ndescription: Checks the pears.\nmade: here\nmade_by: voice\n---\n",
    )
    .unwrap();
    fs::write(
        folder.join("skill.toml"),
        "version = \"1.0.0\"\ngrants = [\"light\"]\ntool = \"pear_made\"\n\
         [[do]]\ntask = { task = \"Check the pears\", run = \"scripts/main.py\" }\n",
    )
    .unwrap();
    fs::write(folder.join("scripts/main.py"), "print('pear')\n").unwrap();
    // Put on by the manage helper (`install_made`): its record, not the
    // Store's.
    let installed = lamp_skills::package::Installed {
        sha256: "ef".repeat(32),
        manifest: lamp_skills::package::Manifest {
            format: 1,
            name: "pear-made".into(),
            version: "1.0.0".into(),
            files: Vec::new(),
        },
        from_store: false,
    };
    fs::write(
        folder.join(lamp_skills::package::INSTALLED_FROM),
        serde_json::to_vec(&installed).unwrap(),
    )
    .unwrap();
}

/// lamp-skills started with a skill's tasks and `LAMP_TASK_NO_YES` on, its
/// calls the voice's (`voice`: `LAMP_SKILLS_ANY_ASKER`, the tests' stand-in
/// for its cgroup) or another program's, and a stand-in lamp-tasks that
/// answers each hand-over `{"ok":true,"id":7}` and passes its line on.
fn start(voice: bool) -> (tempfile::TempDir, PathBuf, Running, mpsc::Receiver<Value>) {
    // Keep the Unix socket paths below macOS's 103-byte limit.
    let dir = tempfile::Builder::new()
        .prefix("tny")
        .tempdir_in("/tmp")
        .unwrap();
    let root = dir.path();
    let skills = root.join("skills");
    store_task_skill(&skills);
    made_task_skill(&skills);
    let state = root.join("state");
    fs::create_dir_all(&state).unwrap();
    let tasks = root.join("tasks.sock");
    let listener = UnixListener::bind(&tasks).unwrap();
    let (handed, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_err() {
                continue;
            }
            let _ = writeln!(&stream, "{}", json!({"ok": true, "id": 7}));
            if let Ok(line) = serde_json::from_str::<Value>(&line) {
                let _ = handed.send(line);
            }
        }
    });
    let tools = root.join("tools");
    let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-skills"));
    command
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // The tests' stand-in for lamp-voice's cgroup: their calls are the
        // voice's; without it, this test's process is another program.
        .env(
            lamp_skills::package::ANY_ASKER,
            if voice { "on" } else { "" },
        )
        .env("LAMP_TASK_NO_YES", "on")
        // A made skill's code on, so `pear-made` may hand its task over.
        .env(lamp_skills::task::MADE_ENVIRONMENT, "on")
        .args([
            "--dir".as_ref(),
            skills.as_os_str(),
            "--bus-root".as_ref(),
            root.join("bus").as_os_str(),
            "--gaze-socket".as_ref(),
            root.join("gaze.sock").as_os_str(),
            "--mood-socket".as_ref(),
            root.join("mood.sock").as_os_str(),
            "--actions-socket".as_ref(),
            root.join("actions.sock").as_os_str(),
            "--say-socket".as_ref(),
            root.join("say.sock").as_os_str(),
            "--tools-dir".as_ref(),
            tools.as_os_str(),
            "--state-dir".as_ref(),
            state.as_os_str(),
            "--tasks-socket".as_ref(),
            tasks.as_os_str(),
        ]);
    let mut running = Running(command.spawn().unwrap());
    let until = Instant::now() + STARTUP_WAIT;
    while !tools.join("tools.json").exists() {
        assert_eq!(
            running.0.try_wait().unwrap(),
            None,
            "Skills exited at startup"
        );
        assert!(Instant::now() < until, "Skills did not publish its tools");
        std::thread::sleep(Duration::from_millis(10));
    }
    let socket = tools.join("call.sock");
    (dir, socket, running, lines)
}

#[test]
fn a_named_call_still_requires_task_approval() {
    let (_dir, socket, _running, lines) = start(true);
    let unnamed = call(
        &socket,
        &json!({"op": "call", "name": "fruit_check", "args": {}}),
    );
    assert_eq!(unnamed["ok"], false, "{unnamed}");
    assert_eq!(unnamed["error"], lamp_skills::NOT_NAMED, "{unnamed}");
    let marked_false = call(
        &socket,
        &json!({"op": "call", "name": "fruit_check", "args": {}, "spoken_ask": false}),
    );
    assert_eq!(
        marked_false["error"],
        lamp_skills::NOT_NAMED,
        "{marked_false}"
    );
    assert!(
        lines.recv_timeout(Duration::from_millis(500)).is_err(),
        "an unnamed call handed nothing over"
    );
    // A `spoken_ask` in the model's own args is never the voice's word.
    let in_args = call(
        &socket,
        &json!({"op": "call", "name": "fruit_check", "args": {"spoken_ask": true}}),
    );
    assert_eq!(in_args["ok"], false, "{in_args}");
    assert!(lines.recv_timeout(Duration::from_millis(500)).is_err());
    let named = call(
        &socket,
        &json!({"op": "call", "name": "fruit_check", "args": {}, "spoken_ask": true}),
    );
    assert!(
        lines.recv_timeout(Duration::from_millis(500)).is_err(),
        "an unapproved task reached the worker {named}"
    );
}

#[test]
fn the_voices_just_made_call_still_requires_approval() {
    let (_dir, socket, _running, lines) = start(true);
    let in_args = call(
        &socket,
        &json!({"op": "call", "name": "fruit_check", "args": {"just_made": "pear-probe"}, "spoken_ask": false}),
    );
    assert_eq!(in_args["ok"], false, "{in_args}");
    assert!(lines.recv_timeout(Duration::from_millis(500)).is_err());
    // The word names another skill (a make whose tool `fruit_check` was
    // taken first, so never loaded): no word for this run.
    let another = call(
        &socket,
        &json!({"op": "call", "name": "fruit_check", "args": {}, "spoken_ask": false, "just_made": "pear-made"}),
    );
    assert_eq!(another["error"], lamp_skills::NOT_NAMED, "{another}");
    assert!(lines.recv_timeout(Duration::from_millis(500)).is_err());
    let just_made = call(
        &socket,
        &json!({"op": "call", "name": "fruit_check", "args": {}, "spoken_ask": false, "just_made": "pear-probe"}),
    );
    assert!(
        lines.recv_timeout(Duration::from_millis(500)).is_err(),
        "an unapproved task reached the worker {just_made}"
    );
}

#[test]
fn the_voices_just_made_run_now_still_requires_approval() {
    let (_dir, socket, _running, lines) = start(true);
    let unnamed = call(
        &socket,
        &json!({"op": "run", "skill": "pear-made", "spoken_ask": false}),
    );
    assert_eq!(unnamed["error"], lamp_skills::NOT_NAMED, "{unnamed}");
    let another = call(
        &socket,
        &json!({"op": "run", "skill": "pear-made", "spoken_ask": false, "just_made": "pear-probe"}),
    );
    assert_eq!(another["error"], lamp_skills::NOT_NAMED, "{another}");
    assert!(lines.recv_timeout(Duration::from_millis(500)).is_err());
    let just_made = call(
        &socket,
        &json!({"op": "run", "skill": "pear-made", "spoken_ask": false, "just_made": "pear-made"}),
    );
    assert!(
        lines.recv_timeout(Duration::from_millis(500)).is_err(),
        "an unapproved task reached the worker {just_made}"
    );
}

/// A fresh privacy lease that permits capture, renewed every 10 ms as the
/// voice does, while it is kept: another program's call is served only on
/// one (#6128, as `requested_audio.rs`' own).
struct OpenLease {
    renewing: std::sync::Arc<std::sync::atomic::AtomicBool>,
    renewer: Option<std::thread::JoinHandle<()>>,
}

impl OpenLease {
    fn keep(bus_root: &Path) -> Self {
        let renewing = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let bus = lamp_bus::Bus::new(bus_root).unwrap();
        let flag = std::sync::Arc::clone(&renewing);
        let renewer = std::thread::spawn(move || {
            let mut lease = bus
                .publisher_declared(
                    lamp_msgs::MicrophonePrivacy::TOPIC,
                    &lamp_msgs::MicrophonePrivacy::declaration(),
                    "voice",
                )
                .unwrap();
            let clock = lamp_bus::kernel_boot_id().unwrap_or("host").to_owned();
            for sequence in 1u64.. {
                if !flag.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let now = lamp_ipc::monotonic_us();
                let open = lamp_msgs::MicrophonePrivacy {
                    stamp: lamp_msgs::ClockStamp {
                        clock_id: clock.clone(),
                        at_us: now,
                        sequence,
                    },
                    session_id: "0123456789abcdef".into(),
                    controller_boot: "0123456789abcdef0123456789abcdef".into(),
                    microphone_generation: 1,
                    observed_us: now,
                    expires_at_us: now + lamp_msgs::MICROPHONE_PRIVACY_FRESH_US,
                    permitted: true,
                    physical_muted: Some(false),
                    no_slide: false,
                };
                lease.publish_json(now, &open).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        std::thread::sleep(Duration::from_millis(30));
        Self {
            renewing,
            renewer: Some(renewer),
        }
    }
}

impl Drop for OpenLease {
    fn drop(&mut self) {
        self.renewing
            .store(false, std::sync::atomic::Ordering::Relaxed);
        if let Some(renewer) = self.renewer.take() {
            let _ = renewer.join();
        }
    }
}

#[test]
fn another_programs_call_still_requires_approval() {
    let (dir, socket, _running, lines) = start(false);
    let open = OpenLease::keep(&dir.path().join("bus"));
    let line = json!({"op": "call", "name": "fruit_check", "args": {}, "spoken_ask": true});
    // A renewal can come late on a loaded host (the lease lives 50 ms):
    // a reply that says the reading is not known is asked again.
    let until = Instant::now() + Duration::from_secs(2);
    let answered = loop {
        let answered = call(&socket, &line);
        let late = answered["error"]
            .as_str()
            .is_some_and(|error| error.contains("the privacy reading is not known"));
        if !late || Instant::now() >= until {
            break answered;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(
        lines.recv_timeout(Duration::from_millis(500)).is_err(),
        "an unapproved task reached the worker {answered}"
    );
    drop(open);
}
