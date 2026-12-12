//! The page on a real bus, in a directory of the test's own, asked over
//! HTTP as a browser asks it: the test plays the eyes and the voice.
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{
    BodyOffsets, Diagnostic, ExpressionBody, ExpressionGaze, ExpressionLease, Face, Faces, Health,
    HealthItem, JointState, Level, Light, RoomPresence, SkillEvent, SkillStage, Speech, TaskStatus,
    TurnVerdict, VoiceState, VoiceTurn,
};
use lamp_peek::{
    history::{self, History},
    monitor::{Conn, Monitor, Redeemed, SESSION_LASTS},
    page,
    serve::{self, Peek},
    timeline::{self, Timeline},
    turns::{ReadStatus, Snapshot, Turn},
    units::UnitRow,
    watch::{self, Seen},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// How long a test waits for something that is to happen: it comes in
/// milliseconds, and the limit is for when it does not come at all.
const WAIT: Duration = Duration::from_secs(20);
const TOKEN: &str = "office-token-0123456789";
/// Every view, as a browser asks for it.
const VIEWS: [&str; 6] = [
    "/",
    "/cam",
    "/cam.svg",
    "/bus",
    "/bus?topic=voice",
    "/status",
];

struct Rig {
    root: PathBuf,
    bus: Bus,
    port: u16,
    stop: Arc<AtomicBool>,
    watching: Option<thread::JoinHandle<std::io::Result<()>>>,
}

impl Rig {
    fn new(name: &str, token: Option<&str>) -> Self {
        Self::with_units(
            name,
            token,
            Arc::new(|| {
                vec![UnitRow {
                    id: "lamp-voice.service".into(),
                    active: "active".into(),
                    sub: "running".into(),
                    ..UnitRow::default()
                }]
            }),
        )
    }

    /// The same, with `units` as `/status` reads them.
    fn with_units(
        name: &str,
        token: Option<&str>,
        units: Arc<dyn Fn() -> Vec<UnitRow> + Send + Sync>,
    ) -> Self {
        Self::built(name, token, units, None)
    }

    /// In monitor mode, as if every request came from `peer` to `local`.
    fn monitor(name: &str, monitor: Arc<Monitor>, conn: Conn) -> Self {
        Self::built(name, None, Arc::new(Vec::new), Some((monitor, conn)))
    }

    fn built(
        name: &str,
        token: Option<&str>,
        units: Arc<dyn Fn() -> Vec<UnitRow> + Send + Sync>,
        monitor: Option<(Arc<Monitor>, Conn)>,
    ) -> Self {
        // A root short enough for a socket's path, which the system's own
        // temporary directory on a Mac is not.
        let root = PathBuf::from(format!("/tmp/lpk-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let bus = Bus::new(&root)
            .unwrap()
            .rescan_every(Duration::from_millis(20));
        // As the binary: words kept in monitor mode only.
        let seen = Arc::new(Mutex::new(Seen {
            timeline: Timeline::new(monitor.is_some()),
            ..Seen::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let watching = thread::spawn({
            let (bus, seen, stop) = (bus.clone(), Arc::clone(&seen), Arc::clone(&stop));
            move || watch::watch(&bus, &seen, &stop)
        });
        // Listening once all its subscribers are there.
        let started = Instant::now();
        while !watch::LISTENED.iter().all(|topic| {
            bus.subscribers(topic)
                .unwrap()
                .iter()
                .any(|listener| listener.socket.starts_with("peek.") && listener.listening)
        }) {
            assert!(started.elapsed() < WAIT, "the watcher did not subscribe");
            thread::sleep(Duration::from_millis(5));
        }
        let peek = Arc::new(Peek {
            bus: bus.clone(),
            seen,
            token: token.map(str::to_owned),
            sessions: root.join("sessions"),
            units,
            monitor: monitor.as_ref().map(|(monitor, _)| Arc::clone(monitor)),
            // As the binary: turns kept in monitor mode only (#9211).
            history: monitor.as_ref().map(|_| root.join(history::FILE)),
        });
        let mut router = serve::router(peek);
        if let Some((_, conn)) = monitor {
            router = router.layer(axum::extract::connect_info::MockConnectInfo(conn));
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                axum::serve(listener, router).await.unwrap();
            });
        });
        Self {
            root,
            bus,
            port,
            stop,
            watching: Some(watching),
        }
    }

    /// `method path` with `headers` and `body`: the status, the head and
    /// the body.
    fn ask(&self, method: &str, path: &str, headers: &str, body: &str) -> (u16, String, String) {
        self.ask_as("localhost", method, path, headers, body)
    }

    /// The same, with `host` in `Host`.
    fn ask_as(
        &self,
        host: &str,
        method: &str,
        path: &str,
        headers: &str,
        body: &str,
    ) -> (u16, String, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\
             Content-Length: {}\r\n{headers}\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, head.to_owned(), body.to_owned())
    }

    fn get(&self, path: &str) -> (u16, String) {
        let (status, _, body) = self.ask("GET", path, "", "");
        (status, body)
    }

    /// Ask for `path` until its body holds `wanted`.
    fn until(&self, path: &str, wanted: &str) -> String {
        let started = Instant::now();
        loop {
            let (status, body) = self.get(path);
            if status == 200 && body.contains(wanted) {
                return body;
            }
            assert!(
                started.elapsed() < WAIT,
                "{path} never held {wanted:?}: {body}"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn publisher(
        &self,
        topic: &str,
        declaration: &lamp_bus::Declaration,
        source: &str,
    ) -> Publisher {
        self.bus
            .publisher_declared(topic, declaration, source)
            .unwrap()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(watching) = self.watching.take() {
            let _ = watching.join();
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn face(id: &str, xmin: f32, facing: bool) -> Face {
    Face {
        pitch: None,
        looking: None,
        id: id.into(),
        xmin,
        ymin: 0.2,
        xmax: xmin + 0.2,
        ymax: 0.5,
        confidence: 0.9,
        yaw: None,
        facing: Some(facing),
        speaking: None,
        follows: None,
    }
}

fn eyes_say(diagnostics: &mut Publisher, camera: &str) {
    diagnostics
        .publish_json(
            1,
            &Diagnostic::ok("eyes")
                .with("camera", camera)
                .with("set_aside", 0),
        )
        .unwrap();
}

/// Every path under `root`, and what each topic keeps.
fn tree(root: &Path) -> BTreeSet<(PathBuf, Vec<u8>)> {
    let mut found = BTreeSet::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                folders.push(path.clone());
            }
            let kept = if entry.file_name() == "latest" {
                fs::read(&path).unwrap()
            } else {
                Vec::new()
            };
            found.insert((path.strip_prefix(root).unwrap().to_path_buf(), kept));
        }
    }
    found
}

#[test]
fn every_view_reads_only_and_answers_only_get() {
    let rig = Rig::new("reads", None);
    let mut faces = rig.publisher(Faces::TOPIC, &Faces::declaration(), "eyes");
    faces
        .publish_json(
            1,
            &Faces {
                faces: vec![face("f1", 0.1, true)],
            },
        )
        .unwrap();
    let mut diagnostics = rig.publisher(Diagnostic::TOPIC, &Diagnostic::declaration(), "eyes");
    eyes_say(&mut diagnostics, "open");
    let mut state = rig.publisher(VoiceState::TOPIC, &VoiceState::declaration(), "voice");
    state
        .publish_json(
            1,
            &VoiceState {
                state: lamp_msgs::Voice::Listening,
            },
        )
        .unwrap();
    rig.until("/bus", "eyes ok, camera open");
    rig.until("/cam.svg", "class=\"face\"");
    let before = tree(&rig.root);
    for _ in 0..2 {
        for view in VIEWS {
            let (status, body) = rig.get(view);
            assert_eq!(status, 200, "{view}: {body}");
        }
    }
    assert_eq!(
        tree(&rig.root),
        before,
        "a view changed the bus's directory"
    );
    for view in VIEWS {
        for method in ["POST", "PUT", "DELETE", "PATCH"] {
            let (status, _, _) = rig.ask(method, view, "", "");
            assert_eq!(status, 405, "{method} {view}");
        }
    }
    for topic in rig.bus.topics().unwrap() {
        let publishers = rig.bus.publishers(&topic.name).unwrap();
        assert!(
            publishers
                .iter()
                .all(|source| source.name != watch::SUBSCRIBER),
            "{}: {publishers:?}",
            topic.name
        );
    }
}

#[test]
fn with_the_camera_closed_no_box_is_drawn() {
    let rig = Rig::new("closed", None);
    let mut faces = rig.publisher(Faces::TOPIC, &Faces::declaration(), "eyes");
    let mut diagnostics = rig.publisher(Diagnostic::TOPIC, &Diagnostic::declaration(), "eyes");
    let mut presence = rig.publisher(RoomPresence::TOPIC, &RoomPresence::declaration(), "eyes");
    // A part that is not the eyes saying the eyes' camera is open is not
    // taken (the reviewer on #2150, P3 5).
    let mut other = rig.publisher(Diagnostic::TOPIC, &Diagnostic::declaration(), "voice");
    eyes_say(&mut other, "open");
    rig.until("/bus", "<td>voice</td><td>eyes ok</td>");
    // Faces kept, but no word from the eyes on the camera: nothing drawn.
    faces
        .publish_json(
            1,
            &Faces {
                faces: vec![face("f1", 0.1, true), face("f2", 0.6, false)],
            },
        )
        .unwrap();
    presence
        .publish_json(
            1,
            &RoomPresence {
                someone: true,
                nobody_s: 0,
                by: None,
            },
        )
        .unwrap();
    let svg = rig.until("/cam.svg", "no word from the eyes");
    assert!(!svg.contains("class=\"face\""), "{svg}");
    // Open: both faces as boxes, with who is there.
    eyes_say(&mut diagnostics, "open");
    let svg = rig.until("/cam.svg", "class=\"face\"");
    assert_eq!(svg.matches("class=\"face\"").count(), 2, "{svg}");
    assert!(
        svg.contains("f1 facing") && svg.contains("f2 turned away"),
        "{svg}"
    );
    assert!(svg.contains("someone here"), "{svg}");
    assert!(!svg.contains("<image"), "never a picture: {svg}");
    // The privacy switch closes the camera: the faces are still kept on
    // the bus, but the page draws none of them, nor who is there.
    eyes_say(&mut diagnostics, "closed");
    let svg = rig.until("/cam.svg", "camera closed");
    for drawn in ["class=\"face\"", "class=\"gaze\"", "f1", "f2", "someone"] {
        assert!(
            !svg.contains(drawn),
            "{drawn} with the camera closed: {svg}"
        );
    }
    assert!(rig.bus.latest(Faces::TOPIC).unwrap().is_some());
}

#[test]
fn the_face_the_lamp_follows_is_marked_with_its_point() {
    let rig = Rig::new("gaze", None);
    let mut faces = rig.publisher(Faces::TOPIC, &Faces::declaration(), "eyes");
    let mut diagnostics = rig.publisher(Diagnostic::TOPIC, &Diagnostic::declaration(), "eyes");
    let mut body = rig.publisher(
        ExpressionBody::TOPIC,
        &ExpressionBody::declaration(),
        "expression",
    );
    faces
        .publish_json(
            1,
            &Faces {
                faces: vec![face("f1", 0.1, true), face("f2", 0.6, true)],
            },
        )
        .unwrap();
    eyes_say(&mut diagnostics, "open");
    let following = ExpressionBody {
        lease: ExpressionLease {
            clock_id: "c1".into(),
            session_id: "s1".into(),
            voice_session_id: "v1".into(),
            sequence: 1,
            turn: 1,
            request: 1,
            issued_us: 1,
            apply_us: 1,
            valid_until_us: 100_000,
        },
        offsets: BodyOffsets::ZERO,
        hold: false,
        gaze: Some(ExpressionGaze {
            face_id: "f2".into(),
            x: 0.4,
            y: -0.3,
            observed_us: 1,
            valid_until_us: 100_000,
        }),
    };
    // It lasts 200 ms on the bus and the expression sends it every 20 ms:
    // sent again before each look.
    let started = Instant::now();
    let svg = loop {
        body.publish_json(1, &following).unwrap();
        let (_, svg) = rig.get("/cam.svg");
        if svg.contains("(followed)") {
            break svg;
        }
        assert!(started.elapsed() < WAIT, "never followed: {svg}");
        thread::sleep(Duration::from_millis(20));
    };
    assert!(svg.contains("f2 facing (followed)"), "{svg}");
    assert!(!svg.contains("f1 facing (followed)"), "{svg}");
    // The point: x 0.4 is 70% across 320, y -0.3 is 35% down 256.
    assert!(svg.contains("cx=\"224.0\" cy=\"89.6\""), "{svg}");
}

#[test]
fn a_word_heard_never_reaches_any_view() {
    let rig = Rig::new("words", None);
    let mut heard = rig.publisher("voice/heard", &Speech::declaration(), "voice");
    let mut said = rig.publisher("voice/said", &Speech::declaration(), "voice");
    let mut diagnostics = rig.publisher(Diagnostic::TOPIC, &Diagnostic::declaration(), "voice");
    for finished in [false, true] {
        heard
            .publish_json(
                1,
                &Speech {
                    text: "PLANTED zebrafish words".into(),
                    finished,
                    locale: Some("en_GB".into()),
                    request: Some(7),
                },
            )
            .unwrap();
    }
    said.publish_json(
        2,
        &Speech {
            text: "PLANTED zebrafish answer".into(),
            finished: true,
            locale: None,
            request: Some(7),
        },
    )
    .unwrap();
    diagnostics
        .publish_json(
            3,
            &Diagnostic::new(Level::Warn, "voice", "heard PLANTED zebrafish"),
        )
        .unwrap();
    let page = rig.until("/bus", "voice warn");
    assert!(page.contains("a piece, request 7, en_GB"), "{page}");
    assert!(page.contains("finished, request 7"), "{page}");
    for view in VIEWS {
        let (status, body) = rig.get(view);
        assert_eq!(status, 200, "{view}");
        for planted in ["PLANTED", "zebrafish"] {
            assert!(!body.contains(planted), "{view} shows {planted}: {body}");
        }
    }
}

/// Without a token, it answers only to this machine's own names, so no
/// other page in the browser reaches it under a name of its own (DNS
/// rebinding; the reviewer on #2150, P3 6). With one, the token is the
/// gate wherever it is reached.
#[test]
fn without_a_token_it_answers_only_as_this_machine() {
    let rig = Rig::new("host", None);
    for host in ["localhost", "127.0.0.1", "LOCALHOST", "[::1]"] {
        for host in [host.to_owned(), format!("{host}:{}", rig.port)] {
            let (status, _, body) = rig.ask_as(&host, "GET", "/bus", "", "");
            assert_eq!(status, 200, "{host}: {body}");
        }
    }
    for host in [
        "rebound.example",
        "rebound.example:8077",
        "127.0.0.1.example",
        "[::2]:8077",
    ] {
        let (status, _, body) = rig.ask_as(host, "GET", "/bus", "", "");
        assert_eq!(status, 403, "{host}: {body}");
        assert!(!body.contains("voice/heard"), "{host}: {body}");
    }
    drop(rig);
    let rig = Rig::new("host-token", Some(TOKEN));
    let (status, _, _) = rig.ask_as(
        "lamp.office.example:8077",
        "GET",
        "/bus",
        &format!("Authorization: Bearer {TOKEN}\r\n"),
        "",
    );
    assert_eq!(status, 200);
}

#[test]
fn with_a_token_only_the_form_or_the_header_opens_it() {
    let rig = Rig::new("token", Some(TOKEN));
    let mut diagnostics = rig.publisher(Diagnostic::TOPIC, &Diagnostic::declaration(), "eyes");
    eyes_say(&mut diagnostics, "open");
    for view in VIEWS {
        let (status, body) = rig.get(view);
        assert_eq!(status, 401, "{view}");
        assert!(
            body.contains("name=\"token\"") && !body.contains("camera"),
            "{view}: {body}"
        );
    }
    // The right token in the address is refused: it would be kept in the
    // browser's history and a proxy's log (the first builder on #2141).
    let (status, body) = rig.get(&format!("/bus?token={TOKEN}"));
    assert_eq!(status, 400, "{body}");
    let (status, body) = rig.get(&format!("/bus?topic=voice&token={TOKEN}"));
    assert_eq!(status, 400, "{body}");
    let form = "Content-Type: application/x-www-form-urlencoded\r\n";
    let (status, head, _) = rig.ask("POST", "/token", form, "token=not-the-token-at-all");
    assert_eq!(status, 401, "{head}");
    assert!(!head.to_lowercase().contains("set-cookie"), "{head}");
    let (status, head, _) = rig.ask("POST", "/token", form, &format!("token={TOKEN}"));
    assert_eq!(status, 303, "{head}");
    let cookie = head
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .unwrap_or_else(|| panic!("no cookie: {head}"));
    assert_eq!(
        cookie,
        format!("peek={TOKEN}; HttpOnly; SameSite=Strict; Path=/")
    );
    let (status, _, body) = rig.ask("GET", "/bus", &format!("Cookie: peek={TOKEN}\r\n"), "");
    assert_eq!(status, 200, "{body}");
    let (status, _, _) = rig.ask(
        "GET",
        "/cam.svg",
        &format!("Authorization: Bearer {TOKEN}\r\n"),
        "",
    );
    assert_eq!(status, 200);
    let (status, _, _) = rig.ask(
        "GET",
        "/bus",
        "Cookie: peek=office-token-0123456780\r\n",
        "",
    );
    assert_eq!(status, 401);
}

#[test]
fn beyond_this_machine_without_a_token_it_does_not_start() {
    let root = PathBuf::from(format!("/tmp/lpk-start-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("credentials")).unwrap();
    let run = |envs: &[(&str, &Path)], listen: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-peek"));
        command
            .env_clear()
            .env("LAMP_BUS_ROOT", &root)
            .env("LAMP_PEEK", "on")
            .env("LAMP_PEEK_LISTEN", listen);
        for (key, value) in envs {
            command.env(key, value);
        }
        ended(command)
    };
    let (code, said) = run(&[], "0.0.0.0:0");
    assert_eq!(code, Some(2), "{said}");
    assert!(
        said.contains("no token was given") && said.contains("refused"),
        "{said}"
    );
    // A token too short to be one is no token.
    fs::write(root.join("credentials/peek-token"), "short\n").unwrap();
    let (code, said) = run(
        &[("CREDENTIALS_DIRECTORY", &root.join("credentials"))],
        "0.0.0.0:0",
    );
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("under 16 characters"), "{said}");
    // Off unless switched on: nothing listens, and it says so.
    let mut off = Command::new(env!("CARGO_BIN_EXE_lamp-peek"));
    off.env_clear().env("LAMP_BUS_ROOT", &root);
    let (code, said) = ended(off);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("off (LAMP_PEEK is not on)"), "{said}");
    fs::remove_dir_all(root).unwrap();
}

/// The program's exit code and what it said, once it ended by itself: one
/// that started serving instead is stopped, and the test fails rather than
/// waiting on it for ever.
fn ended(mut command: Command) -> (Option<i32>, String) {
    let mut child = command
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > WAIT {
            let _ = child.kill();
            let _ = child.wait();
            panic!("lamp-peek started serving instead of ending");
        }
        thread::sleep(Duration::from_millis(10));
    }
    let output = child.wait_with_output().unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The one page's stream, read as a browser's `EventSource` reads it,
/// until every section has come at least once since `wanted` was first in
/// one: each section's newest HTML, by its name.
fn stream_until(rig: &Rig, headers: &str, wanted: &str) -> BTreeMap<String, String> {
    stream_until_as(rig, "localhost", headers, wanted)
}

/// The same, asking as `host`.
fn stream_until_as(rig: &Rig, host: &str, headers: &str, wanted: &str) -> BTreeMap<String, String> {
    let mut stream = TcpStream::connect(("127.0.0.1", rig.port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    write!(
        stream,
        "GET /events HTTP/1.1\r\nHost: {host}\r\n{headers}\r\n"
    )
    .unwrap();
    let started = Instant::now();
    let mut text = String::new();
    let mut buffer = [0; 8192];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => panic!("the stream ended: {text}"),
            Ok(read) => text.push_str(&String::from_utf8_lossy(&buffer[..read])),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(error) => panic!("{error}"),
        }
        let sections = sections_in(&text);
        let done = sections.values().any(|html| html.contains(wanted))
            && page::SECTIONS
                .iter()
                .all(|(id, _)| sections.contains_key(*id));
        if done {
            return sections;
        }
        assert!(
            started.elapsed() < WAIT,
            "the stream never held {wanted:?}: {text}"
        );
    }
}

/// Each event's newest data in a stream's text, by the event's name.
fn sections_in(text: &str) -> BTreeMap<String, String> {
    let mut sections = BTreeMap::new();
    let body = text.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    for event in body.split("\n\n") {
        let mut name = None;
        let mut data = Vec::new();
        for line in event.lines() {
            // A chunk's size line, between the stream's chunks.
            if let Some(value) = line.strip_prefix("event: ") {
                name = Some(value.to_owned());
            } else if let Some(value) = line.strip_prefix("data: ") {
                data.push(value);
            }
        }
        if let Some(name) = name {
            sections.insert(name, data.join("\n"));
        }
    }
    sections
}

fn record(file: &Path, line: &str) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .unwrap();
    writeln!(file, "{line}").unwrap();
}

/// Keep one authenticated connection through refusal and recovery, as
/// the browser does. Chunk-size lines are ignored between SSE events.
/// The page's stream as the page keeps it: each section's newest text,
/// kept across reads, since a section is sent again only when it changed.
struct EventStream(BufReader<TcpStream>, BTreeMap<String, String>);

impl EventStream {
    fn open(rig: &Rig) -> Self {
        let mut stream = TcpStream::connect(("127.0.0.1", rig.port)).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        write!(
            stream,
            "GET /events HTTP/1.1\r\nHost: localhost\r\nCookie: peek={TOKEN}\r\n\r\n"
        )
        .unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(line.starts_with("HTTP/1.1 200"), "{line}");
        loop {
            line.clear();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
        }
        Self(reader, BTreeMap::new())
    }

    fn until(
        &mut self,
        ready: impl Fn(&BTreeMap<String, String>) -> bool,
    ) -> BTreeMap<String, String> {
        let started = Instant::now();
        let mut name = None;
        let mut data = Vec::new();
        let mut line = String::new();
        loop {
            line.clear();
            assert_ne!(self.0.read_line(&mut line).unwrap(), 0, "stream ended");
            let line = line.trim_end_matches(['\r', '\n']);
            if let Some(value) = line.strip_prefix("event: ") {
                name = Some(value.to_owned());
            } else if let Some(value) = line.strip_prefix("data: ") {
                data.push(value.to_owned());
            } else if line.is_empty()
                && let Some(name) = name.take()
            {
                self.1.insert(name, data.join("\n"));
                data.clear();
                if page::SECTIONS
                    .iter()
                    .all(|(id, _)| self.1.contains_key(*id))
                    && ready(&self.1)
                {
                    return self.1.clone();
                }
            }
            assert!(started.elapsed() < WAIT, "stream did not reach its state");
        }
    }
}

impl EventStream {
    /// The names of the events sent within `long`, read as they come.
    fn names_for(&mut self, long: Duration) -> Vec<String> {
        let started = Instant::now();
        self.0
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let mut names = Vec::new();
        let mut line = String::new();
        while started.elapsed() < long {
            line.clear();
            match self.0.read_line(&mut line) {
                Ok(0) => panic!("stream ended"),
                Ok(_) => {
                    if let Some(name) = line.trim_end().strip_prefix("event: ") {
                        names.push(name.to_owned());
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(error) => panic!("{error}"),
            }
        }
        self.0.get_ref().set_read_timeout(Some(WAIT)).unwrap();
        names
    }
}

/// One push serves every viewer, and a section is sent again only when
/// its text changed: a page left open on a quiet lamp gets no Timeline,
/// Turns or Tasks after the first, then the Timeline again when a turn
/// comes.
#[test]
fn a_quiet_section_is_sent_once_and_again_when_it_changes() {
    let rig = Rig::new("sent-once", Some(TOKEN));
    let mut stream = EventStream::open(&rig);
    let sections = stream.until(|sections| sections["timeline"].contains("No turn heard yet."));
    assert_eq!(sections["turns"], page::TURNS_IN_TIMELINE);
    let names = stream.names_for(Duration::from_millis(2_500));
    for quiet in ["timeline", "turns", "tasks"] {
        assert!(
            !names.iter().any(|name| name == quiet),
            "{quiet}: {names:?}"
        );
    }
    let mut heard = rig.publisher(Speech::TOPICS[0], &Speech::declaration(), "voice");
    heard
        .publish_json(
            1,
            &Speech {
                text: "Ossifrage".into(),
                finished: true,
                locale: None,
                request: Some(7),
            },
        )
        .unwrap();
    let sections = stream.until(|sections| sections["timeline"].contains("request 7"));
    assert_eq!(sections["turns"], page::TURNS_IN_TIMELINE);
}

/// A quiet stream still says it is open: with nothing changed it sends
/// the empty `alive` event within 2 s, so the page's dot stays green.
/// A page opened late, beside one already open, gets every section once.
#[test]
fn a_quiet_stream_stays_alive_and_a_late_page_gets_every_section() {
    let rig = Rig::new("alive-late", Some(TOKEN));
    let mut first = EventStream::open(&rig);
    first.until(|sections| sections["timeline"].contains("No turn heard yet."));
    let names = first.names_for(Duration::from_millis(2_500));
    assert!(names.iter().any(|name| name == serve::ALIVE), "{names:?}");
    let mut late = EventStream::open(&rig);
    let sections = late.until(|sections| sections["timeline"].contains("No turn heard yet."));
    for (id, _) in page::SECTIONS {
        assert!(sections.contains_key(id as &str), "{id}");
    }
}

struct Unreadable(PathBuf, fs::Permissions);

impl Unreadable {
    fn new(path: &Path) -> Self {
        let old = fs::metadata(path).unwrap().permissions();
        fs::set_permissions(path, fs::Permissions::from_mode(0o0)).unwrap();
        Self(path.to_owned(), old)
    }
}

impl Drop for Unreadable {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, self.1.clone()).unwrap();
    }
}

/// A real permission refusal reaches the same live stream as the rows.
/// After access returns, the warning clears without a restart or reload.
#[test]
fn the_stream_reports_denied_sessions_and_recovers_without_words_or_paths() {
    const WORD: &str = "Ossifrage";
    const PERMISSION: &str = "Can't read the voice's sessions: permission.";
    const STALE: &str = "Last read is stale.";
    const FIRST_AUDIO_FROM_BUS: &str = "not known from the bus";
    let rig = Rig::new("read-status", Some(TOKEN));
    let metadata = rig.root.join("sessions/private-session-name/metadata");
    fs::create_dir_all(&metadata).unwrap();
    let events = metadata.join("events-0.jsonl");
    record(
        &events,
        r#"{"kind":"transcript","turn":431,"text":"Ossifrage"}"#,
    );
    record(
        &events,
        r#"{"kind":"answer_first_audio","turn":431,"after_decision_ms":117,"note":"Ossifrage"}"#,
    );
    let mut writer = fs::OpenOptions::new().append(true).open(&events).unwrap();
    let hold = Unreadable::new(&events);
    assert_eq!(
        fs::File::open(&events).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied,
        "the permission fixture must run as an ordinary user"
    );
    let (status, _, denied) = rig.ask("GET", "/events", "", "");
    assert_eq!(status, 401);
    assert!(!denied.contains("event:") && !denied.contains(PERMISSION));
    let safe = |sections: &BTreeMap<String, String>| {
        let all = format!("{sections:?}");
        for private in [WORD, "private-session-name", rig.root.to_str().unwrap()] {
            assert!(!all.contains(private), "a private value reached the stream");
        }
    };
    let started = Instant::now();
    let mut stream = EventStream::open(&rig);
    // Both fall back to the bus (#7208): Turns points to Timeline's cards,
    // which have no bus turn yet, an empty state; Overview's first audio,
    // not known. Never the permission error.
    let sections = stream.until(|sections| {
        sections["turns"] == page::TURNS_IN_TIMELINE
            && sections["timeline"].contains("No turn heard yet.")
            && sections["overview"].contains(FIRST_AUDIO_FROM_BUS)
    });
    let first = started.elapsed();
    safe(&sections);
    assert!(!sections["turns"].contains(PERMISSION));
    assert!(!sections["overview"].contains(PERMISSION));
    assert!(!sections["turns"].contains(STALE));
    assert!(!sections["turns"].contains("117 ms"));

    let started = Instant::now();
    drop(hold);
    let sections = stream.until(|sections| {
        sections["turns"].contains("117 ms") && sections["overview"].contains("newest 117 ms")
    });
    let readable = started.elapsed();
    safe(&sections);
    assert!(!sections["turns"].contains(PERMISSION));

    let started = Instant::now();
    let hold = Unreadable::new(&events);
    // The producer's retained descriptor still writes while a new
    // reader is refused; those bytes must be read on recovery.
    writeln!(
        writer,
        "{{\"kind\":\"answer_first_audio\",\"turn\":432,\"after_decision_ms\":197}}"
    )
    .unwrap();
    let sections = stream.until(|sections| {
        sections["turns"].contains(STALE) && sections["overview"].contains(STALE)
    });
    let stale = started.elapsed();
    safe(&sections);
    assert!(sections["turns"].contains("117 ms"));
    assert!(!sections["turns"].contains("197 ms"));
    assert!(!sections["overview"].contains("newest 117 ms"));

    let started = Instant::now();
    drop(hold);
    let sections = stream.until(|sections| {
        sections["turns"].contains("197 ms") && sections["overview"].contains("newest 197 ms")
    });
    let recovered = started.elapsed();
    safe(&sections);
    assert!(!sections["turns"].contains(PERMISSION));
    assert!(!sections["turns"].contains(STALE));
    assert_eq!(sections["turns"].matches(">turn 432<").count(), 1);
    for (boundary, elapsed) in [
        ("first_denied", first),
        ("first_readable", readable),
        ("stale", stale),
        ("recovered", recovered),
    ] {
        eprintln!("peek_read_status {boundary}_us={}", elapsed.as_micros());
        assert!(elapsed < Duration::from_secs(2), "{boundary}: {elapsed:?}");
    }
}

/// #7208: on a product lamp the voice's sessions are `root:root 0700` and
/// peek runs as `lampos`, so the records are never readable. The bus's
/// turns are then Timeline's cards and Turns points there, once, never
/// the permission error and never the same cards again (two cards with one
/// id closed an opened card); with no bus turn either, an empty state. No
/// word shows outside monitor mode.
#[test]
fn with_the_voices_sessions_private_turns_shows_the_bus_turns() {
    const PERMISSION: &str = "Can't read the voice's sessions: permission.";
    let rig = Rig::new("turns-bus", Some(TOKEN));
    let sessions = rig.root.join("sessions");
    fs::create_dir_all(sessions.join("s1/metadata")).unwrap();
    let _hold = Unreadable::new(&sessions);
    assert_eq!(
        fs::read_dir(&sessions).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied,
        "the permission fixture must run as an ordinary user"
    );
    let mut stream = EventStream::open(&rig);
    let sections = stream.until(|sections| {
        sections["turns"] == page::TURNS_IN_TIMELINE
            && sections["timeline"].contains("No turn heard yet.")
    });
    let timeline = &sections["timeline"];
    assert!(!timeline.contains(PERMISSION), "{timeline}");
    assert!(!timeline.contains("turn card"), "{timeline}");

    let mut heard = rig.publisher(Speech::TOPICS[0], &Speech::declaration(), "voice");
    let mut said = rig.publisher(Speech::TOPICS[1], &Speech::declaration(), "voice");
    let speech = |text: &str| Speech {
        text: text.into(),
        finished: true,
        locale: None,
        request: Some(12),
    };
    heard.publish_json(1, &speech("Ossifrage heard")).unwrap();
    thread::sleep(Duration::from_millis(60));
    said.publish_json(2, &speech("Ossifrage said")).unwrap();
    let sections = stream.until(|sections| sections["timeline"].contains("request 12"));
    let timeline = &sections["timeline"];
    assert!(timeline.contains("class=\"turn card\""), "{timeline}");
    assert!(!timeline.contains(PERMISSION), "{timeline}");
    assert!(!timeline.contains("Ossifrage"), "{timeline}");
    // Turns draws none of them again: one card, one id.
    let turns = &sections["turns"];
    assert_eq!(turns, page::TURNS_IN_TIMELINE);
    assert!(!turns.contains("turn card"), "{turns}");
    // Overview's first audio: the bus carries no timing peek joins to a
    // turn, so it says so quietly, never the permission error.
    let overview = &sections["overview"];
    assert!(overview.contains("not known from the bus"), "{overview}");
    assert!(!overview.contains(PERMISSION), "{overview}");
}

/// #2141's second step (the lead on #1711, 20 Oct): the one page's stream
/// carries every section, each turn's steps from the voice's own records
/// with the slowest marked and why a turn held, the joints against where
/// they were asked to be, the body's own word, and each part's health as
/// it says it, escaped. A word heard, said, or in a record never reaches
/// it; another part speaking as the body is not taken.
#[test]
fn the_one_page_streams_each_section_and_never_a_word() {
    const WORD: &str = "Ossifrage";
    let rig = Rig::new("one", None);
    let session = rig.root.join("sessions/s1/metadata");
    fs::create_dir_all(&session).unwrap();
    let events = session.join("events-1.jsonl");
    for line in [
        r#"{"kind":"input_admitted","turn":4,"admission_basis":"local_speech","at_us":1}"#,
        r#"{"kind":"transcript","turn":4,"text":"Ossifrage","at_us":2}"#,
        r#"{"kind":"answer_stages","turn":4,"words_ms":300,"cue_ms":null,"chat_first_ms":900,"first_answer_audio_ms":1400}"#,
        r#"{"kind":"turn_finished","turn":4,"outcome":"audio_written_unscored"}"#,
        r#"{"kind":"input_admitted","turn":5,"admission_basis":"lamp_speaks_first","at_us":1}"#,
        r#"{"kind":"floor_held","turn":5,"at_us":3}"#,
    ] {
        record(&events, line);
    }
    let mut heard = rig.publisher(Speech::TOPICS[0], &Speech::declaration(), "voice");
    heard
        .publish_json(
            1,
            &Speech {
                text: WORD.into(),
                finished: true,
                request: Some(4),
                locale: Some("en-US".into()),
            },
        )
        .unwrap();
    let mut diagnostics = rig.publisher(Diagnostic::TOPIC, &Diagnostic::declaration(), "eyes");
    eyes_say(&mut diagnostics, "open");
    let mut joints = rig.publisher(JointState::TOPIC, &JointState::declaration(), "body");
    joints
        .publish_json(
            1,
            &JointState {
                name: vec!["base_yaw".into(), "elbow".into()],
                position: vec![0.10, 1.00],
                velocity: Vec::new(),
                effort: vec![0.05, 0.40],
                commanded: vec![0.10, 0.80],
            },
        )
        .unwrap();
    let mut body = rig.publisher(Diagnostic::TOPIC, &Diagnostic::declaration(), "body");
    body.publish_json(
        1,
        &Diagnostic::new(
            Level::Warn,
            "body",
            "a joint met resistance and stopped pushing, 1 time in the last minute",
        )
        .with("state", "ready")
        .with("standing", "0.95")
        .with("resisted_last_minute", 1)
        .with("note", WORD),
    )
    .unwrap();
    // Another part saying it is the body is not taken.
    let mut other = rig.publisher(Diagnostic::TOPIC, &Diagnostic::declaration(), "voice");
    other
        .publish_json(1, &Diagnostic::ok("body").with("standing", "0.11"))
        .unwrap();
    let mut health = rig.publisher(Health::TOPIC, &Health::declaration(), "health");
    health
        .publish_json(
            1,
            &Health {
                level: Level::Warn,
                message: "controls: head pads 97 of 98 wired".into(),
                items: vec![
                    HealthItem {
                        name: "controls".into(),
                        level: Level::Warn,
                        message: "head pads 97 of 98 wired <script>alert(1)</script>".into(),
                        age_ms: 1_200,
                    },
                    HealthItem {
                        name: "voice".into(),
                        level: Level::Ok,
                        message: String::new(),
                        age_ms: 300,
                    },
                ],
                missing: vec!["eyes2".into()],
                quiet_ms: 0,
            },
        )
        .unwrap();
    let sections = stream_until(&rig, "", "ready");
    let all = format!("{sections:?}");
    assert!(!all.contains(WORD), "{all}");
    assert!(!all.contains("<script>"), "{all}");
    let turns = &sections["turns"];
    // Turn 4: 300, then 600 to the first token, the slowest, then 500.
    assert!(
        turns.contains("300 ms") && turns.contains("900 ms (600 ms)"),
        "{turns}"
    );
    assert!(
        turns.contains("<span class=\"chip slow\" title=\"first token\">"),
        "{turns}"
    );
    assert!(turns.contains("played"), "{turns}");
    assert!(
        turns.contains("lamp_speaks_first") && turns.contains("the busy room held the floor"),
        "{turns}"
    );
    let body = &sections["body"];
    assert!(body.contains("<td>elbow</td>"), "{body}");
    assert!(body.contains("0.200"), "the elbow is off by 0.2: {body}");
    assert!(body.contains("0.95") && !body.contains("0.11"), "{body}");
    assert!(body.contains("met resistance"), "{body}");
    let health = &sections["health"];
    assert!(
        health.contains("head pads 97 of 98 wired &lt;script&gt;"),
        "{health}"
    );
    assert!(health.contains("Never heard from: eyes2"), "{health}");
    // The timeline has the turn heard, without its words.
    let timeline = &sections["timeline"];
    assert!(
        timeline.contains("request 4") && timeline.contains("heard +0 ms"),
        "{timeline}"
    );
    assert!(!timeline.contains(page::WORDS_SHOWN), "{timeline}");
    let overview = &sections["overview"];
    assert!(overview.contains("camera open"), "{overview}");
    assert!(overview.contains("newest 1.4 s"), "{overview}");
    assert!(
        sections["camera"].contains("<svg"),
        "{:?}",
        sections["camera"]
    );
    // The one page, asked for as a browser does, is only the frame the
    // stream fills.
    let (status, page) = rig.get("/");
    assert_eq!(status, 200);
    assert!(page.contains("new EventSource('/events')"), "{page}");
    assert!(!page.contains(WORD), "{page}");
    assert!(!page.contains(page::WORDS_SHOWN), "{page}");
}

/// The Tasks section (#7208): `tasks/status`, the kept value lamp-tasks
/// publishes, is read and streamed live; a value that does not read as a
/// `TaskStatus` (a hostile state) is said to be unreadable, never shown.
#[test]
fn the_stream_shows_the_lamps_harness_tasks_from_tasks_status() {
    let rig = Rig::new("tasks", None);
    let mut tasks = rig.publisher(TaskStatus::TOPIC, &TaskStatus::declaration(), "tasks");
    let mut working = serde_json::json!({
        "store_id": "0123456789abcdef0123456789abcdef",
        "run": 1,
        "tasks": [{"task": 1, "engine": "openclaw", "state": "working", "working_s": 120,
                   "read_unix_ms": 1, "changes": 0, "changed": false, "new_share": 0.0,
                   "signs": [], "signs_seen": []}],
    });
    tasks.publish_json(1, &working).unwrap();
    let sections = stream_until(&rig, "", "OpenClaw");
    let shown = &sections["tasks"];
    assert!(shown.contains("badge-blue\">working"), "{shown}");
    assert!(
        sections["overview"].contains("1 working (OpenClaw 1)"),
        "{:?}",
        sections["overview"]
    );
    working["tasks"][0]["state"] = "<script>alert(1)</script>".into();
    tasks.publish_json(2, &working).unwrap();
    let sections = stream_until(&rig, "", "can't be read");
    assert!(
        !format!("{sections:?}").contains("<script>"),
        "{sections:?}"
    );
}

/// Monitor mode's timeline (#5883, second piece): a turn planted on a real
/// bus, heard, understood, the light, a skill, said, shows in that order
/// with each step's time from the end of speech, its words escaped, and
/// the line saying anyone's words show. The light asked for again
/// unchanged is not a second thing done.
#[test]
fn monitor_mode_the_timeline_shows_a_turn_in_order_with_its_words_escaped() {
    let monitor = monitor_names();
    let session = {
        let mut gate = monitor.gate();
        let code = gate.issue(Instant::now()).unwrap();
        match gate.redeem(&code, Instant::now()).unwrap() {
            Redeemed::Session(session) => session,
            other => panic!("{other:?}"),
        }
    };
    let rig = Rig::monitor(
        "mon-line",
        monitor,
        conn("192.168.1.20:50000", "192.168.1.5:80"),
    );
    let records = rig.root.join("sessions/s1/metadata");
    fs::create_dir_all(&records).unwrap();
    record(
        &records.join("events-1.jsonl"),
        r#"{"kind":"answer_stages","turn":9,"words_ms":250,"chat_first_ms":700,"first_answer_audio_ms":1100}"#,
    );
    let mut heard = rig.publisher(Speech::TOPICS[0], &Speech::declaration(), "voice");
    let mut said = rig.publisher(Speech::TOPICS[1], &Speech::declaration(), "voice");
    let mut turn = rig.publisher(VoiceTurn::TOPIC, &VoiceTurn::declaration(), "voice");
    let mut light = rig.publisher(Light::TOPICS[0], &Light::declaration(), "voice");
    let mut skills = rig.publisher(SkillEvent::TOPIC, &SkillEvent::declaration(), "skills");
    let speech = |text: &str| Speech {
        text: text.into(),
        finished: true,
        locale: None,
        request: Some(9),
    };
    let pause = || thread::sleep(Duration::from_millis(60));
    heard
        .publish_json(1, &speech("turn the light <script>blue</script>"))
        .unwrap();
    pause();
    turn.publish_json(
        2,
        &VoiceTurn {
            request: 9,
            verdict: TurnVerdict::Answered,
        },
    )
    .unwrap();
    pause();
    let blue = Light::new(true, "blue", 3).unwrap();
    light.publish_json(3, &blue).unwrap();
    pause();
    light.publish_json(4, &blue).unwrap();
    skills
        .publish_json(
            5,
            &SkillEvent {
                skill: "glow".into(),
                stage: SkillStage::Done,
                why: "PRIVATE why".into(),
                allowed: None,
            },
        )
        .unwrap();
    pause();
    said.publish_json(6, &speech("It's blue now.")).unwrap();
    let with = format!("Cookie: peek_session={session}\r\n");
    let sections = stream_until_as(&rig, "lamp-test.local", &with, "It&#39;s blue now.");
    let timeline = &sections["timeline"];
    // The banner is the page's, once, not the section's.
    assert!(!timeline.contains(page::WORDS_SHOWN), "{timeline}");
    let order = [
        "<span class=\"lbl\">IN</span> “turn the light &lt;script&gt;blue&lt;/script&gt;”",
        "<span class=\"lbl\">DID</span>",
        "light blue at 3",
        "skill glow done",
        "<span class=\"lbl\">OUT</span> “It&#39;s blue now.”",
        "first audio 1.1 s",
        "heard +0 ms",
        "understood +",
        "answered, final words 250 ms",
        "did +",
        "said +",
    ];
    let mut from = 0;
    for wanted in order {
        let at = timeline[from..]
            .find(wanted)
            .unwrap_or_else(|| panic!("{wanted} not after {from}: {timeline}"));
        from += at + wanted.len();
    }
    assert!(!timeline.contains("<script>"), "{timeline}");
    assert!(!timeline.contains("PRIVATE"), "{timeline}");
    assert_eq!(timeline.matches("light blue at 3").count(), 1, "{timeline}");
    // Heard is the end of speech; each later step comes after it.
    let times: Vec<u64> = timeline.split(" +").skip(1).map(shown_ms).collect();
    assert_eq!(times.len(), 5, "{timeline}");
    assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "{times:?}");
    assert!(times[4] >= 180, "{times:?}");
    assert_eq!(
        timeline.matches("class=\"chip slow\"").count(),
        1,
        "{timeline}"
    );
    // Never on `/bus`.
    let (status, _, body) = rig.ask_as("lamp-test.local", "GET", "/bus", &with, "");
    assert_eq!(status, 200);
    assert!(!body.contains("blue"), "{body}");
    let (status, _, page) = rig.ask_as("lamp-test.local", "GET", "/", &with, "");
    assert_eq!(status, 200);
    assert_eq!(page.matches(page::WORDS_SHOWN).count(), 1, "{page}");
    assert_eq!(timeline::KEPT, 500);
}

/// The stream answers only GET, and with a token only with it.
#[test]
fn the_stream_reads_only_and_asks_for_the_token() {
    let rig = Rig::new("stream", Some(TOKEN));
    for method in ["POST", "PUT", "DELETE", "PATCH"] {
        let (status, _, _) = rig.ask(method, "/events", &format!("Cookie: peek={TOKEN}\r\n"), "");
        assert_eq!(status, 405, "{method}");
    }
    let (status, _, body) = rig.ask("GET", "/events", "", "");
    assert_eq!(status, 401, "{body}");
    assert!(!body.contains("event:"), "{body}");
    let sections = stream_until(&rig, &format!("Cookie: peek={TOKEN}\r\n"), "<th>voice</th>");
    assert!(sections.contains_key("overview"));
}

/// The units are read once however many ask at once while the kept rows
/// have run out: the others wait for that read (the reviewer on #2259,
/// P3), so an open page and its tabs read systemd twice a minute at most.
#[test]
fn the_units_are_read_once_however_many_ask_at_once() {
    let reads = Arc::new(std::sync::atomic::AtomicU32::new(0));
    let rig = Arc::new(Rig::with_units(
        "units",
        None,
        Arc::new({
            let reads = Arc::clone(&reads);
            move || {
                reads.fetch_add(1, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(300));
                vec![UnitRow {
                    id: "lamp-voice.service".into(),
                    ..UnitRow::default()
                }]
            }
        }),
    ));
    let askers: Vec<_> = (0..4)
        .map(|_| {
            let rig = Arc::clone(&rig);
            thread::spawn(move || rig.get("/status"))
        })
        .collect();
    for asker in askers {
        let (status, body) = asker.join().unwrap();
        assert_eq!(status, 200);
        assert!(body.contains("lamp-voice.service"), "{body}");
    }
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}

/// Monitor mode's lamp names, as a lamp called `lamp-test` has them.
fn monitor_names() -> Arc<Monitor> {
    Arc::new(Monitor::new(vec![
        "lamp-test.local".to_owned(),
        "lamp-test".to_owned(),
    ]))
}

fn conn(peer: &str, local: &str) -> Conn {
    Conn {
        peer: peer.parse().unwrap(),
        local: local.parse().unwrap(),
    }
}

/// Monitor mode (#5883): a peer off the local network, or a `Host` that is
/// not the lamp's own name or address, gets 403 and nothing of the lamp,
/// on every view and on the way in.
#[test]
fn monitor_mode_refuses_an_off_lan_peer_and_a_foreign_host() {
    let far = Rig::monitor(
        "mon-far",
        monitor_names(),
        conn("203.0.113.9:50000", "192.168.1.5:80"),
    );
    for view in VIEWS.iter().chain(&["/in", "/events"]) {
        let (status, _, body) = far.ask_as("lamp-test.local", "GET", view, "", "");
        assert_eq!(status, 403, "{view}: {body}");
        assert!(body.contains("own network"), "{view}: {body}");
    }
    let (status, _, _) = far.ask_as("lamp-test.local", "POST", "/in", "", "code=x");
    assert_eq!(status, 403);
    drop(far);
    let near = Rig::monitor(
        "mon-near",
        monitor_names(),
        conn("192.168.1.20:50000", "192.168.1.5:80"),
    );
    for host in [
        "rebound.example",
        "lamp-test.local.example",
        "localhost",
        "127.0.0.1",
        "192.168.1.6",
    ] {
        let (status, _, body) = near.ask_as(host, "GET", "/in", "", "");
        assert_eq!(status, 403, "{host}: {body}");
        assert!(body.contains("own name or address"), "{host}: {body}");
    }
    for host in ["lamp-test.local", "LAMP-TEST.local:80", "192.168.1.5"] {
        let (status, _, body) = near.ask_as(host, "GET", "/in", "", "");
        assert_eq!(status, 200, "{host}: {body}");
        // Without a session, the page shows nothing of the lamp.
        let (status, _, body) = near.ask_as(host, "GET", "/bus", "", "");
        assert_eq!(status, 401, "{host}: {body}");
        assert!(!body.contains("voice/"), "{host}: {body}");
    }
}

/// A free port on this machine, for the binary to take.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The binary in monitor mode on `port`, once it answers, with its state
/// folder `root/state` as systemd's `StateDirectory=` gives it (#9211).
fn monitor_binary(root: &Path, port: u16) -> std::process::Child {
    fs::create_dir_all(root.join("state")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-peek"));
    command
        .env_clear()
        .env("LAMP_BUS_ROOT", root.join("bus"))
        .env(history::STATE_DIRECTORY, root.join("state"))
        .env("LAMP_PEEK", "monitor")
        .env("LAMP_PEEK_LISTEN", format!("127.0.0.1:{port}"))
        .env("LAMP_PEEK_ADMIN_SOCKET", root.join("admin.sock"))
        .env("LAMP_PEEK_SESSIONS", root.join("sessions"))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command.spawn().unwrap();
    let started = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() || !root.join("admin.sock").exists() {
        assert!(started.elapsed() < WAIT, "lamp-peek did not start");
        thread::sleep(Duration::from_millis(10));
    }
    child
}

/// A session's cookie header from the binary on `port`: a code from the
/// admin socket, posted to `/in`.
fn binary_session(root: &Path, port: u16) -> String {
    let code = admin_code(root);
    let form = "Content-Type: application/x-www-form-urlencoded\r\n";
    let (status, text) = ask_port(port, "POST", "/in", form, &format!("code={code}"));
    assert_eq!(status, 204, "{text}");
    let cookie = text
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .unwrap_or_else(|| panic!("no cookie: {text}"));
    format!("Cookie: {}\r\n", cookie.split(';').next().unwrap())
}

/// Until the binary's watcher listens to `topic` on `bus`.
fn until_listened(bus: &Bus, topic: &str) {
    let started = Instant::now();
    while !bus
        .subscribers(topic)
        .unwrap()
        .iter()
        .any(|listener| listener.socket.starts_with("peek.") && listener.listening)
    {
        assert!(started.elapsed() < WAIT, "the watcher did not subscribe");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A turn heard, answered and said on `bus` as request 7, its words
/// `words` (answered: only the lamp's own turns keep words), again every
/// 100 ms (the bus promises no subscriber every message) until
/// `done` says so or [`WAIT`] runs out.
fn say_a_turn_until(bus: &Bus, words: &str, mut done: impl FnMut() -> bool) {
    let mut heard = bus
        .publisher_declared(Speech::TOPICS[0], &Speech::declaration(), "voice")
        .unwrap();
    let mut said = bus
        .publisher_declared(Speech::TOPICS[1], &Speech::declaration(), "voice")
        .unwrap();
    let mut verdict = bus
        .publisher_declared(VoiceTurn::TOPIC, &VoiceTurn::declaration(), "voice")
        .unwrap();
    let answered = VoiceTurn {
        request: 7,
        verdict: TurnVerdict::Answered,
    };
    let speech = Speech {
        text: words.into(),
        finished: true,
        locale: None,
        request: Some(7),
    };
    let started = Instant::now();
    let mut at = 0;
    while !done() {
        assert!(started.elapsed() < WAIT, "the turn was never kept");
        at += 1;
        heard.publish_json(at, &speech).unwrap();
        thread::sleep(Duration::from_millis(20));
        verdict.publish_json(at, &answered).unwrap();
        thread::sleep(Duration::from_millis(20));
        said.publish_json(at, &speech).unwrap();
        thread::sleep(Duration::from_millis(100));
    }
}

/// #9211: in monitor mode a turn, once said, is written to the state
/// folder's `turns.jsonl` (0600), still there after a restart, and paged
/// by `/history` with its words escaped. With `LAMP_PEEK=on`, and with
/// the switch off, the binary removes it at start, and on writes none.
#[test]
fn monitor_mode_keeps_a_turn_across_a_restart_and_no_other_mode_keeps_any() {
    let root = PathBuf::from(format!("/tmp/lpk-mkept-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("bus")).unwrap();
    let kept = root.join("state").join(history::FILE);
    let port = free_port();
    let bus = Bus::new(root.join("bus"))
        .unwrap()
        .rescan_every(Duration::from_millis(20));
    let mut peek = monitor_binary(&root, port);
    until_listened(&bus, Speech::TOPICS[1]);
    say_a_turn_until(&bus, "<b>kept</b> words", || {
        fs::read_to_string(&kept).is_ok_and(|text| text.contains("kept"))
    });
    let mode = fs::metadata(&kept).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "{mode:o}");
    peek.kill().unwrap();
    peek.wait().unwrap();
    let mut peek = monitor_binary(&root, port);
    let with = binary_session(&root, port);
    let (status, text) = ask_port(port, "GET", "/history", &with, "");
    assert_eq!(status, 200, "{text}");
    assert!(text.contains("&lt;b&gt;kept&lt;/b&gt; words"), "{text}");
    assert!(!text.contains("<b>kept</b>"), "{text}");
    let (status, text) = ask_port(port, "GET", "/", &with, "");
    assert_eq!(status, 200, "{text}");
    assert!(text.contains("href=\"/history\""), "{text}");
    peek.kill().unwrap();
    peek.wait().unwrap();
    // On: removed at start, and a turn said is never written.
    assert!(kept.exists());
    let mut on = Command::new(env!("CARGO_BIN_EXE_lamp-peek"));
    on.env_clear()
        .env("LAMP_BUS_ROOT", root.join("bus"))
        .env(history::STATE_DIRECTORY, root.join("state"))
        .env("LAMP_PEEK", "on")
        .env("LAMP_PEEK_LISTEN", format!("127.0.0.1:{port}"))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut on = on.spawn().unwrap();
    let started = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(started.elapsed() < WAIT, "lamp-peek did not start");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!kept.exists());
    until_listened(&bus, Speech::TOPICS[1]);
    let tried = Instant::now();
    say_a_turn_until(&bus, "never kept", || {
        tried.elapsed() > Duration::from_millis(2_500)
    });
    assert_eq!(fs::read_dir(root.join("state")).unwrap().count(), 0);
    on.kill().unwrap();
    on.wait().unwrap();
    // Off, as after the owner's Off at the lamp's next start: removed.
    fs::write(&kept, "{}\n").unwrap();
    let mut off = Command::new(env!("CARGO_BIN_EXE_lamp-peek"));
    off.env_clear()
        .env("LAMP_BUS_ROOT", root.join("bus"))
        .env(history::STATE_DIRECTORY, root.join("state"));
    let (code, said) = ended(off);
    assert_eq!(code, Some(0), "{said}");
    assert!(!kept.exists());
    fs::remove_dir_all(root).unwrap();
}

/// #9211: `/history` pages the kept turns, newest first, 50 a page, as
/// the Timeline's cards with their words escaped, linking the older and
/// newer pages; outside monitor mode it says none are kept.
#[test]
fn monitor_mode_history_pages_the_kept_turns() {
    let (rig, with) = monitor_rig("history");
    let now = history::now_unix_ms();
    let mut kept = History::new(rig.root.join(history::FILE), history::MOST_BYTES);
    for request in 1..=60 {
        let start = now - 100_000 + request * 1_000;
        let mut turn = card_turn(request, start, 500, true);
        // Answered: only the lamp's own turns keep their words.
        turn.steps.insert(
            1,
            (
                start + 100,
                timeline::Step::Understood(TurnVerdict::Answered),
            ),
        );
        if request == 60 {
            turn.steps[0].1 = timeline::Step::Heard(Some("<script>x</script>".into()));
        }
        kept.append(&turn, now).unwrap();
    }
    let (status, _, first) = rig.ask_as("lamp-test.local", "GET", "/history", &with, "");
    assert_eq!(status, 200, "{first}");
    assert_eq!(first.matches("class=\"turn card\"").count(), 50, "{first}");
    in_order(&first, &["request 60 ·", "request 59 ·", "request 11 ·"]);
    assert!(!first.contains("request 10 ·"), "{first}");
    assert!(first.contains("&lt;script&gt;x&lt;/script&gt;"), "{first}");
    assert!(!first.contains("<script>"), "{first}");
    assert!(first.contains("href=\"/history?page=1\""), "{first}");
    assert!(first.contains(page::WORDS_SHOWN), "{first}");
    let (status, _, older) = rig.ask_as("lamp-test.local", "GET", "/history?page=1", &with, "");
    assert_eq!(status, 200, "{older}");
    assert_eq!(older.matches("class=\"turn card\"").count(), 10, "{older}");
    in_order(&older, &["request 10 ·", "request 1 ·"]);
    assert!(older.contains("href=\"/history?page=0\""), "{older}");
    assert!(!older.contains("page=2"), "{older}");
    // Outside monitor mode there is no file to page.
    let office = Rig::new("history-on", None);
    let (status, text) = office.get("/history");
    assert_eq!(status, 200, "{text}");
    assert!(text.contains(page::HISTORY_NOT_KEPT), "{text}");
    assert!(!text.contains("turn card"), "{text}");
}

/// A code from the admin socket, as lamp-cloud asks for one.
fn admin_code(root: &Path) -> String {
    let mut stream = std::os::unix::net::UnixStream::connect(root.join("admin.sock")).unwrap();
    let mut code = String::new();
    stream.read_to_string(&mut code).unwrap();
    code.trim().to_owned()
}

/// `method path` to the binary on `port`, as `127.0.0.1`.
fn ask_port(port: u16, method: &str, path: &str, headers: &str, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
         Content-Length: {}\r\n{headers}\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    let status = text.split(' ').nth(1).unwrap().parse().unwrap();
    (status, text)
}

/// Off by default: with `LAMP_PEEK` unset or anything but `on`/`monitor`,
/// the binary ends, nothing listens and no admin socket is made.
#[test]
fn monitor_mode_is_off_by_default_and_nothing_listens() {
    let root = PathBuf::from(format!("/tmp/lpk-moff-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("bus")).unwrap();
    let port = free_port();
    for switch in [None, Some("off"), Some("MONITOR"), Some("monitor ")] {
        // Monitor mode said on and left there ends with any other mode
        // (#9211; `peek/monitor` since #10152).
        say_monitor(&root, true);
        assert!(monitor_said(&root), "{switch:?}");
        let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-peek"));
        command
            .env_clear()
            .env("LAMP_BUS_ROOT", root.join("bus"))
            .env("LAMP_PEEK_LISTEN", format!("127.0.0.1:{port}"))
            .env("LAMP_PEEK_ADMIN_SOCKET", root.join("admin.sock"));
        if let Some(switch) = switch {
            command.env("LAMP_PEEK", switch);
        }
        let (code, said) = ended(command);
        assert_eq!(code, Some(0), "{switch:?}: {said}");
        assert!(said.contains("off (LAMP_PEEK is not on)"), "{said}");
        assert!(
            TcpStream::connect(("127.0.0.1", port)).is_err(),
            "{switch:?}"
        );
        assert!(!root.join("admin.sock").exists(), "{switch:?}");
        assert!(!monitor_said(&root), "{switch:?}");
        assert!(!root.join("words.sock").exists(), "{switch:?}");
    }
    fs::remove_dir_all(root).unwrap();
}

/// The bus at `root/bus` says lamp-peek is in monitor mode now.
fn monitor_said(root: &Path) -> bool {
    lamp_ipc::monitor::on_in(&lamp_bus::Bus::new(root.join("bus")).unwrap())
}

/// Says lamp-peek's monitor mode on the bus at `root/bus`, as another would.
fn say_monitor(root: &Path, on: bool) {
    lamp_bus::Bus::new(root.join("bus"))
        .unwrap()
        .publisher_declared(
            lamp_msgs::PeekMonitor::TOPIC,
            &lamp_msgs::PeekMonitor::declaration(),
            "test",
        )
        .unwrap()
        .publish_json(1, &lamp_msgs::PeekMonitor { on })
        .unwrap();
}

/// #9211: monitor mode makes its words socket beside its admin socket and
/// says the mode on `peek/monitor` (#10152) once it listens, and says it off
/// when it is stopped.
#[test]
fn monitor_mode_says_it_and_says_it_off_when_stopped() {
    let root = PathBuf::from(format!("/tmp/lpk-mflag-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("bus")).unwrap();
    let port = free_port();
    let mut peek = monitor_binary(&root, port);
    let started = Instant::now();
    while !monitor_said(&root) {
        assert!(started.elapsed() < WAIT, "monitor mode never said");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(root.join("words.sock").exists());
    assert_eq!(
        fs::metadata(root.join("words.sock"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let stopped = Command::new("kill")
        .arg(peek.id().to_string())
        .status()
        .unwrap();
    assert!(stopped.success());
    peek.wait().unwrap();
    assert!(!monitor_said(&root), "the mode outlived lamp-peek");
    fs::remove_dir_all(root).unwrap();
}

/// The way in: a code from the admin socket opens one browser once, never
/// in the address; its session cookie opens the views; the same code again
/// is refused; and after a restart the cookie opens nothing.
#[test]
fn monitor_mode_a_code_opens_once_and_its_cookie_dies_with_a_restart() {
    let root = PathBuf::from(format!("/tmp/lpk-mcode-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("bus")).unwrap();
    let port = free_port();
    let mut peek = monitor_binary(&root, port);
    let mode = fs::metadata(root.join("admin.sock"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "{mode:o}");
    let (status, text) = ask_port(port, "GET", "/bus", "", "");
    assert_eq!(status, 401, "{text}");
    let (status, text) = ask_port(port, "GET", "/in", "", "");
    assert_eq!(status, 200, "{text}");
    assert!(text.contains("location.hash") && text.contains("replaceState"));
    let code = admin_code(&root);
    assert_eq!(code.len(), 64, "{code}");
    // In the address it is refused, even right, and is not spent.
    let (status, text) = ask_port(port, "GET", &format!("/in?code={code}"), "", "");
    assert_eq!(status, 400, "{text}");
    let form = "Content-Type: application/x-www-form-urlencoded\r\n";
    let (status, text) = ask_port(port, "POST", "/in", form, &format!("code={code}"));
    assert_eq!(status, 204, "{text}");
    let cookie = text
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .unwrap_or_else(|| panic!("no cookie: {text}"));
    assert!(
        cookie.starts_with("peek_session=")
            && cookie.ends_with("; HttpOnly; SameSite=Strict; Path=/"),
        "{cookie}"
    );
    assert!(!cookie.contains(&code), "the session is not the code");
    let session = cookie.split(';').next().unwrap().to_owned();
    let with = format!("Cookie: {session}\r\n");
    for view in VIEWS {
        let (status, text) = ask_port(port, "GET", view, &with, "");
        assert_eq!(status, 200, "{view}: {text}");
    }
    let (status, text) = ask_port(port, "POST", "/in", form, &format!("code={code}"));
    assert_eq!(status, 401, "{text}");
    assert!(text.contains("used or is out of date"), "{text}");
    assert!(!text.to_lowercase().contains("set-cookie"), "{text}");
    // The static token's form does not open it.
    let (status, _) = ask_port(port, "POST", "/token", form, &format!("token={TOKEN}"));
    assert_eq!(status, 401);
    peek.kill().unwrap();
    peek.wait().unwrap();
    let mut peek = monitor_binary(&root, port);
    let (status, text) = ask_port(port, "GET", "/bus", &with, "");
    assert_eq!(status, 401, "a session outlived a restart: {text}");
    peek.kill().unwrap();
    peek.wait().unwrap();
    fs::remove_dir_all(root).unwrap();
}

/// The owner's Off (#6401, P1 privacy): systemd's SIGTERM ends every open
/// `/events` stream and the binary within 2 s. On 0c89 an open stream kept
/// flowing 81 s after "asked to stop", until its client gave up.
#[test]
fn monitor_mode_a_stop_ends_every_open_stream_and_the_binary_within_2_s() {
    let root = PathBuf::from(format!("/tmp/lpk-mstop-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("bus")).unwrap();
    let port = free_port();
    let mut peek = monitor_binary(&root, port);
    let code = admin_code(&root);
    let form = "Content-Type: application/x-www-form-urlencoded\r\n";
    let (status, text) = ask_port(port, "POST", "/in", form, &format!("code={code}"));
    assert_eq!(status, 204, "{text}");
    let session = text
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .and_then(|cookie| cookie.split(';').next())
        .unwrap_or_else(|| panic!("no cookie: {text}"))
        .to_owned();
    // Two streams, kept alive as a browser or curl keeps them.
    let mut streams: Vec<BufReader<TcpStream>> = (0..2)
        .map(|_| {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream.set_read_timeout(Some(WAIT)).unwrap();
            write!(
                stream,
                "GET /events HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: {session}\r\n\r\n"
            )
            .unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            while !line.starts_with("event: ") {
                line.clear();
                assert_ne!(reader.read_line(&mut line).unwrap(), 0, "no event came");
            }
            reader
        })
        .collect();
    let stopped = Instant::now();
    let within = Duration::from_secs(2);
    // As systemd stops the unit.
    let signalled = Command::new("kill")
        .args(["-TERM", &peek.id().to_string()])
        .status()
        .unwrap();
    assert!(signalled.success());
    let mut ended = Vec::new();
    for reader in &mut streams {
        let mut line = String::new();
        let end = loop {
            let left = within.saturating_sub(stopped.elapsed());
            if left.is_zero() {
                break None;
            }
            reader.get_ref().set_read_timeout(Some(left)).unwrap();
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break Some(stopped.elapsed()),
                Ok(_) => {}
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    break None;
                }
                // Reset by a process that ended is ended too.
                Err(_) => break Some(stopped.elapsed()),
            }
        };
        ended.push(end);
    }
    let exited = loop {
        if let Some(status) = peek.try_wait().unwrap() {
            break Some((status, stopped.elapsed()));
        }
        if stopped.elapsed() >= within {
            break None;
        }
        thread::sleep(Duration::from_millis(10));
    };
    if exited.is_none() {
        peek.kill().unwrap();
        peek.wait().unwrap();
    }
    fs::remove_dir_all(&root).unwrap();
    assert!(
        ended.iter().all(Option::is_some),
        "an open stream outlived the stop by 2 s: {ended:?}"
    );
    let (status, _) = exited.expect("lamp-peek did not exit within 2 s of SIGTERM");
    assert!(status.success(), "{status}");
}

/// An open stream ends when its session does (the 12 hours), not only new
/// requests (reviewer-two's HOLD on #5943): the session is opened on a clock
/// set back to just before its end, so the end comes within the test.
#[test]
fn monitor_mode_an_open_stream_ends_with_its_session() {
    let monitor = monitor_names();
    let opened = Instant::now() - SESSION_LASTS + Duration::from_millis(1500);
    let session = {
        let mut gate = monitor.gate();
        let code = gate.issue(opened).unwrap();
        match gate.redeem(&code, opened).unwrap() {
            Redeemed::Session(session) => session,
            other => panic!("{other:?}"),
        }
    };
    let rig = Rig::monitor(
        "mon-end",
        monitor,
        conn("192.168.1.20:50000", "192.168.1.5:80"),
    );
    let with = format!("Cookie: peek_session={session}\r\n");
    let mut stream = TcpStream::connect(("127.0.0.1", rig.port)).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    write!(
        stream,
        "GET /events HTTP/1.1\r\nHost: lamp-test.local\r\nConnection: close\r\n{with}\r\n"
    )
    .unwrap();
    let mut reader = BufReader::new(stream);
    let (mut text, mut line, started) = (String::new(), String::new(), Instant::now());
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => text.push_str(&line),
            Err(error) => panic!("the stream outlived its session: {error}"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the stream outlived its session"
        );
    }
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    assert!(text.contains("event: camera"), "{text}");
    let (status, _, body) = rig.ask_as("lamp-test.local", "GET", "/bus", &with, "");
    assert_eq!(status, 401, "{body}");
}

/// A session that ends while a push is still reading its sections ends the
/// stream at once, and nothing that push read is sent (reviewer-two's HOLD
/// on 8dc2f76e74): the units are read slowly, returning a row of their own
/// one second after the session's end.
#[test]
fn monitor_mode_a_session_ending_during_a_read_sends_nothing_read_after() {
    let monitor = monitor_names();
    let opened = Instant::now() - SESSION_LASTS + Duration::from_secs(2);
    let end = opened + SESSION_LASTS;
    let session = {
        let mut gate = monitor.gate();
        let code = gate.issue(opened).unwrap();
        match gate.redeem(&code, opened).unwrap() {
            Redeemed::Session(session) => session,
            other => panic!("{other:?}"),
        }
    };
    let rig = Rig::built(
        "mon-read",
        None,
        Arc::new(move || {
            thread::sleep((end + Duration::from_secs(1)).saturating_duration_since(Instant::now()));
            vec![UnitRow {
                id: "after-expiry.service".into(),
                active: "active".into(),
                sub: "running".into(),
                ..UnitRow::default()
            }]
        }),
        Some((monitor, conn("192.168.1.20:50000", "192.168.1.5:80"))),
    );
    let with = format!("Cookie: peek_session={session}\r\n");
    let mut stream = TcpStream::connect(("127.0.0.1", rig.port)).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    write!(
        stream,
        "GET /events HTTP/1.1\r\nHost: lamp-test.local\r\nConnection: close\r\n{with}\r\n"
    )
    .unwrap();
    let mut reader = BufReader::new(stream);
    let (mut text, mut line) = (String::new(), String::new());
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => text.push_str(&line),
            Err(error) => panic!("the stream outlived its session: {error}"),
        }
    }
    let ended = Instant::now();
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    assert!(
        !text.contains("after-expiry.service"),
        "a read finished after the session's end was sent: {text}"
    );
    assert!(
        ended < end + Duration::from_millis(500),
        "the stream waited for the read past its session's end by {:?}",
        ended - end
    );
    let (status, _, body) = rig.ask_as("lamp-test.local", "GET", "/bus", &with, "");
    assert_eq!(status, 401, "{body}");
}

/// V1's dark tokens (`system/web/src/index.css`, `.lm-root`), as #7208's
/// first step copies them.
const V1_TOKENS: [&str; 13] = [
    "#0C0B09", "#111009", "#17160F", "#1E1D14", "#2A2820", "#F59E0B", "#2DD4BF", "#34D399",
    "#F87171", "#60A5FA", "#F0EEE8", "#9A9080", "#504A3C",
];
/// Every section the page has had since #5883, by id.
const SECTION_IDS: [&str; 6] = ["overview", "timeline", "turns", "camera", "body", "health"];

#[test]
fn the_page_looks_like_v1_and_loads_nothing_from_outside() {
    let html = page::main_page(false, "lamp-52e6", "0123456789abcdef");
    for token in V1_TOKENS {
        assert!(
            html.contains(&format!(":{token};")),
            "token {token} missing"
        );
    }
    for class in [
        ".card{",
        ".badge{",
        ".badge-amber{",
        ".badge-teal{",
        ".badge-blue{",
        ".badge-green{",
        ".badge-red{",
        ".badge-grey{",
        ".chip{",
        "nav a.on{",
        ".dot{",
        ".dot.live{",
    ] {
        assert!(html.contains(class), "class {class} missing");
    }
    assert!(html.contains("@media(max-width:640px)"), "no phone layout");
    for id in SECTION_IDS {
        assert!(html.contains(&format!("<section id=\"{id}\"")), "{id} gone");
        assert!(html.contains(&format!("id=\"{id}-now\"")), "{id}-now gone");
        assert!(
            html.contains(&format!("href=\"#{id}\"")),
            "{id} not in the nav"
        );
    }
    assert!(html.contains("lamp-52e6") && html.contains("0123456789ab"));
    assert!(html.contains("read only"));
    let lower = html.to_ascii_lowercase();
    for outside in [
        " src=",
        "href=\"http",
        "href='http",
        "@import",
        "url(",
        "//cdn",
        "@font-face",
    ] {
        assert!(!lower.contains(outside), "{outside} on the page");
    }
}

#[test]
fn a_hostile_lamp_name_and_build_stay_escaped() {
    let html = page::main_page(
        true,
        "<script>alert(1)</script>\"'&",
        "\"><img src=x onerror=alert(2)>",
    );
    assert!(!html.contains("<script>alert"), "{html}");
    assert!(!html.contains("<img"), "{html}");
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;&quot;&#39;&amp;"));
    assert!(html.contains(page::WORDS_SHOWN));
}

/// One turn for the cards: heard at `start`, said `total` ms later, with
/// the voice's record giving `ttft` ms to the first token.
fn card_turn(request: u64, start: u64, total: u64, words: bool) -> timeline::Entry {
    let (heard, said) = if words {
        (
            Some("heard words".to_owned()),
            Some("said words".to_owned()),
        )
    } else {
        (None, None)
    };
    timeline::Entry {
        request,
        steps: vec![
            (start, timeline::Step::Heard(heard)),
            (start + total, timeline::Step::Said(said)),
        ],
        ended_at: Some(start + total),
        agent: None,
        skill_run: None,
        own_task: None,
    }
}

fn card_record(request: u64, ttft: u64, outcome: &str) -> Turn {
    Turn {
        turn: request,
        basis: Some("local_speech".into()),
        chat_ms: Some(ttft),
        outcome: Some(outcome.into()),
        ..Turn::default()
    }
}

fn current(turns: Vec<Turn>) -> Snapshot {
    Snapshot {
        turns,
        status: ReadStatus::Current,
        since_unix_ms: None,
    }
}

/// After a voice restart the voice counts its turns from 1 again: the new
/// session's record of turn 3 never lands on an older card of request 3,
/// whose timings, outcome and status stay its own.
#[test]
fn a_record_joins_only_a_card_of_its_own_voice_session() {
    let entries = [card_turn(3, 1_000, 900, false)];
    let mut record = card_record(3, 400, "failed");
    record.audio_ms = Some(1_234);
    let mut records = current(vec![record]);
    let joined = page::timeline(&entries, &records, false);
    assert!(joined.contains("first audio 1.2 s"), "{joined}");
    assert!(joined.contains("ERROR"), "{joined}");
    records.since_unix_ms = Some(5_000);
    let html = page::timeline(&entries, &records, false);
    assert!(!html.contains("first audio 1.2 s"), "{html}");
    assert!(!html.contains("ERROR"), "{html}");
    assert!(!html.contains("⚡"), "{html}");
    assert!(html.contains("DONE"), "{html}");
}

/// V1's thresholds (#7208 step 2, `docs/flow-monitor.md`): ⏱ green to
/// 5 s, amber to 15 s, red past it; ⚡ green to 3 s, amber to 8 s, red
/// past it. At each edge and one millisecond over.
#[test]
fn a_turn_card_carries_its_status_and_latency_classes_at_the_edges() {
    for (total, ttft, total_class, ttft_class) in [
        (5_000, 3_000, "ok", "ok"),
        (5_001, 3_001, "warn", "warn"),
        (15_000, 8_000, "warn", "warn"),
        (15_001, 8_001, "error", "error"),
    ] {
        let entries = [card_turn(4, 1_000_000, total, false)];
        let html = page::timeline(
            &entries,
            &current(vec![card_record(4, ttft, "played")]),
            false,
        );
        assert!(html.contains("class=\"turn card\""), "{html}");
        assert!(
            html.contains(&format!(
                "<span class=\"lat {total_class}\">⏱ {}</span>",
                lamp_peek::view::duration(total)
            )),
            "{total}: {html}"
        );
        assert!(
            html.contains(&format!(
                "<span class=\"lat {ttft_class}\">⚡ {}</span>",
                lamp_peek::view::duration(ttft)
            )),
            "{ttft}: {html}"
        );
        assert!(
            html.contains("<span class=\"badge badge-green\">DONE</span>"),
            "{html}"
        );
        // No decision on the bus: the neutral path, not a guess (#7267).
        assert!(
            html.contains(page::NO_DECISION) && !html.contains("PATH ?"),
            "{html}"
        );
        // The Turns section's cards carry the same ⚡ class.
        let turns = page::turns(&current(vec![card_record(4, ttft, "played")]));
        assert!(turns.contains("class=\"turn card\""), "{turns}");
        assert!(
            turns.contains(&format!(
                "<span class=\"lat {ttft_class}\">⚡ {}</span>",
                lamp_peek::view::duration(ttft)
            )),
            "{ttft}: {turns}"
        );
    }
    // Still going: ACTIVE, pulsing. Failed: ERROR. A skill's, or held back
    // without a word said, with no decision on the bus: the neutral path.
    let going = timeline::Entry {
        request: 7,
        steps: vec![(1_000, timeline::Step::Heard(None))],
        ended_at: None,
        agent: None,
        skill_run: None,
        own_task: None,
    };
    let html = page::timeline(&[going], &current(Vec::new()), false);
    assert!(
        html.contains("<span class=\"badge badge-amber pulse\">ACTIVE</span>"),
        "{html}"
    );
    let entries = [card_turn(5, 1_000, 900, false)];
    let html = page::timeline(
        &entries,
        &current(vec![card_record(5, 400, "failed")]),
        false,
    );
    assert!(
        html.contains("<span class=\"badge badge-red\">ERROR</span>"),
        "{html}"
    );
    let skill = timeline::Entry {
        request: 6,
        steps: vec![
            (1_000, timeline::Step::Heard(None)),
            (1_200, timeline::Step::Did("skill wave done".into())),
            (1_500, timeline::Step::Said(None)),
        ],
        ended_at: Some(1_500),
        agent: None,
        skill_run: None,
        own_task: None,
    };
    let html = page::timeline(&[skill], &current(Vec::new()), false);
    assert!(
        html.contains(page::NO_DECISION) && !html.contains("PATH ?"),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"chip\">skill wave done</span>"),
        "{html}"
    );
    let held = timeline::Entry {
        request: 8,
        steps: vec![
            (1_000, timeline::Step::Heard(None)),
            (1_100, timeline::Step::Understood(TurnVerdict::HeldBack)),
        ],
        ended_at: Some(1_100),
        agent: None,
        skill_run: None,
        own_task: None,
    };
    let html = page::timeline(&[held], &current(Vec::new()), false);
    assert!(
        html.contains(page::NO_DECISION) && !html.contains("PATH ?"),
        "{html}"
    );
}

/// #9211, Leo on 52e6: no card shows `""`, `PATH ?`, `NO END` or "the
/// lamp began it". An empty finished line says it was empty; a turn with no
/// words heard says why that can be; no decision and no end say what did
/// not come, for which request.
#[test]
fn a_card_never_shows_empty_quotes_and_explains_what_it_lacks() {
    let empty = timeline::Entry {
        request: 11,
        steps: vec![
            (1_000, timeline::Step::Heard(Some(String::new()))),
            (1_500, timeline::Step::Said(Some(" ".into()))),
        ],
        ended_at: Some(1_500),
        agent: None,
        skill_run: None,
        own_task: None,
    };
    let begun = timeline::Entry {
        request: 12,
        steps: vec![(500, timeline::Step::Did("light blue at 3".into()))],
        ended_at: None,
        agent: None,
        skill_run: None,
        own_task: None,
    };
    let html = page::timeline(&[empty, begun], &current(Vec::new()), true);
    for wanted in [
        page::NOTHING_HEARD,
        page::NOTHING_SAID,
        page::NONE_HEARD,
        page::NEVER_SAID,
        &format!("{} 11", page::NO_DECISION),
        &format!("{} 12", page::NO_DECISION),
    ] {
        assert!(html.contains(wanted), "{wanted}: {html}");
    }
    for never in ["“”", "“ ”", "PATH ?", "NO END", "the lamp began it", ">?<"] {
        assert!(!html.contains(never), "{never}: {html}");
    }
}

/// #9211: in monitor mode the Turns tab is the kept history, by UTC day,
/// newest first, and by kind, each count opening `/history` on it; with
/// none kept it says so, never a pointer to the Timeline.
#[test]
fn the_turns_tab_lists_the_kept_turns_by_day_and_kind() {
    use history::Kind;
    let mut counts = history::Counts::new();
    counts.insert(("2026-11-30".into(), Kind::Voice), 3);
    counts.insert(("2026-12-01".into(), Kind::Voice), 2);
    counts.insert(("2026-12-01".into(), Kind::Task), 1);
    let html = page::kept_turns(&counts);
    in_order(
        &html,
        &[
            "<th>voice turns</th><th>begun by the lamp</th><th>tasks</th>",
            "<td>2026-12-01</td>",
            "<a href=\"/history?day=2026-12-01&kind=voice\">2</a>",
            "<td>0</td>",
            "<a href=\"/history?day=2026-12-01&kind=task\">1</a>",
            "<a href=\"/history?day=2026-12-01\">3</a>",
            "<td>2026-11-30</td>",
            "<a href=\"/history?day=2026-11-30\">3</a>",
            "<a href=\"/history\">",
        ],
    );
    assert!(!html.contains(page::TURNS_IN_TIMELINE), "{html}");
    let none = page::kept_turns(&history::Counts::new());
    assert!(none.contains("No turn kept yet"), "{none}");
    // A day's page keeps its day and kind in its links.
    let filter = history::Filter {
        day: Some("2026-12-01".into()),
        kind: Some(Kind::Task),
    };
    let none: Vec<timeline::Entry> = Vec::new();
    let paged = page::history_page(Ok((none.as_slice(), true)), false, 1, &filter);
    assert!(
        paged.contains("Kept turns: 2026-12-01, tasks, page 1"),
        "{paged}"
    );
    assert!(
        paged.contains("href=\"/history?day=2026-12-01&kind=task&page=0\"")
            && paged.contains("href=\"/history?day=2026-12-01&kind=task&page=2\""),
        "{paged}"
    );
}

/// Words a turn somehow carries never show outside monitor mode: the card
/// says they are hidden.
#[test]
fn without_monitor_mode_no_words_heard_or_said_show() {
    let entries = [card_turn(4, 1_000, 2_000, true)];
    let records = current(vec![card_record(4, 900, "played")]);
    let html = page::timeline(&entries, &records, false);
    assert!(!html.contains("heard words"), "{html}");
    assert!(!html.contains("said words"), "{html}");
    assert!(!html.contains(page::WORDS_SHOWN), "{html}");
    assert_eq!(html.matches("words hidden").count(), 2, "{html}");
    let shown = page::timeline(&entries, &records, true);
    assert!(
        shown.contains("<span class=\"lbl\">IN</span> “heard words”"),
        "{shown}"
    );
    assert!(
        shown.contains("<span class=\"lbl\">OUT</span> “said words”"),
        "{shown}"
    );
}

/// More than 60 s between one turn's end and the next one's start draws a
/// break, as V1's session grouping does; 60 s exactly does not.
#[test]
fn a_gap_over_a_minute_between_turns_draws_a_break() {
    let records = current(Vec::new());
    // Newest first: the older ends at 11_000.
    let apart = [
        card_turn(2, 71_001, 1_000, false),
        card_turn(1, 10_000, 1_000, false),
    ];
    let html = page::timeline(&apart, &records, false);
    assert_eq!(html.matches("class=\"break\"").count(), 1, "{html}");
    let close = [
        card_turn(2, 71_000, 1_000, false),
        card_turn(1, 10_000, 1_000, false),
    ];
    let html = page::timeline(&close, &records, false);
    assert_eq!(html.matches("class=\"break\"").count(), 0, "{html}");
    assert_eq!(html.matches("class=\"turn card\"").count(), 2, "{html}");
}

/// In monitor mode the words show, escaped, in the card's IN and OUT lines.
#[test]
fn monitor_mode_hostile_words_stay_escaped_in_a_card() {
    let entries = [timeline::Entry {
        request: 3,
        steps: vec![
            (
                1_000,
                timeline::Step::Heard(Some("<script>alert(1)</script>".into())),
            ),
            (1_100, timeline::Step::Did("<b>light</b>".into())),
            (
                1_900,
                timeline::Step::Said(Some("\"><img src=x onerror=alert(2)>".into())),
            ),
        ],
        ended_at: Some(1_900),
        agent: None,
        skill_run: None,
        own_task: None,
    }];
    let mut record = card_record(3, 500, "<i>played</i>");
    record.basis = Some("<u>basis</u>".into());
    let html = page::timeline(&entries, &current(vec![record]), true);
    assert!(!html.contains("<script>"), "{html}");
    assert!(!html.contains("<img"), "{html}");
    assert!(
        !html.contains("<b>light") && !html.contains("<i>") && !html.contains("<u>"),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"lbl\">IN</span> “&lt;script&gt;alert(1)&lt;/script&gt;”"),
        "{html}"
    );
    assert!(
        html.contains(
            "<span class=\"lbl\">OUT</span> “&quot;&gt;&lt;img src=x onerror=alert(2)&gt;”"
        ),
        "{html}"
    );
}

/// The monitor banner shows once, on top of the page, and never outside
/// monitor mode: the Timeline section does not repeat it.
#[test]
fn the_monitor_banner_shows_once_and_only_in_monitor_mode() {
    let entries = [card_turn(4, 1_000, 2_000, true)];
    let records = current(vec![card_record(4, 900, "played")]);
    for words in [true, false] {
        let section = page::timeline(&entries, &records, words);
        let html = page::main_page(words, "lamp-52e6", "0123456789abcdef")
            .replace("waiting for the lamp...", &section);
        assert_eq!(
            html.matches(page::WORDS_SHOWN).count(),
            usize::from(words),
            "{html}"
        );
    }
}

/// A monitor-mode rig and the cookie header its one session opens with.
fn monitor_rig(name: &str) -> (Rig, String) {
    let monitor = monitor_names();
    let session = {
        let mut gate = monitor.gate();
        let code = gate.issue(Instant::now()).unwrap();
        match gate.redeem(&code, Instant::now()).unwrap() {
            Redeemed::Session(session) => session,
            other => panic!("{other:?}"),
        }
    };
    let rig = Rig::monitor(name, monitor, conn("192.168.1.20:50000", "192.168.1.5:80"));
    (rig, format!("Cookie: peek_session={session}\r\n"))
}

/// #7267 PR 3's fixture bus: request 3 a weather turn answered with ⚡;
/// request 5 handed to OpenClaw as task 2, whose steps come out of order
/// (one result hostile) and end in a reply; request 6 with no decision;
/// request 8 a follow-up steered under request 5; request 9 an error with
/// its code; request 7 handed as task 4, which takes 59 calls and ends in
/// an error; requests 10 and 11 handed as tasks 6 and 7, which settle
/// failed and needing input. Then the stream until `wanted` shows (wait on
/// [`LAST`]). The JSON is `lamp_msgs`' (#7267, 647edf7f56).
fn agent_turns(rig: &Rig, headers: &str, host: &str, wanted: &str) -> String {
    let mut heard = rig.publisher(Speech::TOPICS[0], &Speech::declaration(), "voice");
    let mut said = rig.publisher(Speech::TOPICS[1], &Speech::declaration(), "voice");
    let mut decision = rig.publisher(
        lamp_msgs::VoiceDecision::TOPIC,
        &lamp_msgs::VoiceDecision::declaration(),
        "voice",
    );
    let mut steps = rig.publisher(
        lamp_msgs::TaskStep::TOPIC,
        &lamp_msgs::TaskStep::declaration(),
        "tasks",
    );
    let speech = |request: u64, text: &str| Speech {
        text: text.into(),
        finished: true,
        locale: None,
        request: Some(request),
    };
    let step = |task: u64, n: u32, kind: &str, tool: &str, args: &str, result: &str| {
        serde_json::json!({
            "task": task, "engine": "openclaw", "n": n, "at_unix_ms": 1_000 + u64::from(n),
            "kind": kind, "tool": tool, "args": args, "result": result, "ok": kind != "error",
        })
    };
    // Paced: the bus promises no subscriber every message, and a burst can
    // overrun the watcher's socket while other tests run; a new publisher
    // also takes a rescan to find the watcher.
    thread::sleep(Duration::from_millis(100));
    let mut seq = 0;
    let mut next = || {
        thread::sleep(Duration::from_millis(3));
        seq += 1;
        seq
    };
    for (request, choice) in [
        (
            3,
            serde_json::json!({"request": 3, "kind": "answered", "tools": ["weather"], "first_reply_ms": 1800}),
        ),
        (
            5,
            serde_json::json!({"request": 5, "kind": "handed", "task": 2, "engine": "openclaw", "stage": "started"}),
        ),
        (6, serde_json::Value::Null),
        (
            8,
            serde_json::json!({"request": 8, "kind": "answered", "tools": ["timer"], "host_request": 5}),
        ),
        (
            9,
            serde_json::json!({"request": 9, "kind": "error", "error": "tool_timeout"}),
        ),
        (
            7,
            serde_json::json!({"request": 7, "kind": "handed", "task": 4, "engine": "openclaw", "stage": "started"}),
        ),
        (
            10,
            serde_json::json!({"request": 10, "kind": "handed", "task": 6, "engine": "hermes", "stage": "started"}),
        ),
        (
            11,
            serde_json::json!({"request": 11, "kind": "handed", "task": 7, "engine": "hermes", "stage": "started"}),
        ),
    ] {
        heard
            .publish_json(next(), &speech(request, &format!("heard {request}")))
            .unwrap();
        if !choice.is_null() {
            decision.publish_json(next(), &choice).unwrap();
        }
        said.publish_json(next(), &speech(request, &format!("said {request}")))
            .unwrap();
    }
    for (n, tool, result) in [
        (2, "fetch", "<script>alert(1)</script>"),
        (3, "write", "saved the list"),
        (1, "search", "found three flights"),
    ] {
        steps
            .publish_json(next(), &step(2, n, "call", tool, "q=flights", result))
            .unwrap();
    }
    steps
        .publish_json(
            next(),
            &step(2, 4, "reply", "reply", "", "Three flights found."),
        )
        .unwrap();
    // Tasks 6 and 7 settle, failed and waiting for the person, with no step.
    let settled = |task: u64, state: &str| serde_json::json!({"task": task, "engine": "hermes", "state": state, "settled": true, "at_unix_ms": 5_000});
    rig.publisher(
        lamp_msgs::TaskStatus::TOPIC,
        &lamp_msgs::TaskStatus::declaration(),
        "tasks",
    )
    .publish_json(
        next(),
        &serde_json::json!({
            "store_id": "0123456789abcdef0123456789abcdef", "run": 1, "tasks": [],
            "settled": [settled(6, "failed"), settled(7, "needs_input")],
        }),
    )
    .unwrap();
    // Task 4: 59 calls, then an error past the 50 shown.
    for n in 1..=59 {
        steps
            .publish_json(
                next(),
                &step(4, n, "call", "look", "", &format!("seen {n}")),
            )
            .unwrap();
    }
    steps
        .publish_json(next(), &step(4, 60, "error", "", "", "rate limited"))
        .unwrap();
    // The stream is read in pieces, so its newest timeline may be cut
    // mid-event: read again until a whole one holds `wanted`.
    let started = Instant::now();
    loop {
        let timeline = stream_until_as(rig, host, headers, wanted)["timeline"].clone();
        if timeline.contains(wanted) && timeline.ends_with("</div>") {
            return timeline;
        }
        assert!(started.elapsed() < WAIT, "never whole: {timeline}");
    }
}

/// The fixture's last step, shown in every mode.
const LAST: &str = "<span class=\"lbl\">ERROR</span> 60 ·";

/// `text` holds each of `wanted`, in order.
fn in_order(text: &str, wanted: &[&str]) {
    let mut from = 0;
    for wanted in wanted {
        let at = text[from..]
            .find(wanted)
            .unwrap_or_else(|| panic!("{wanted} not after {from}: {text}"));
        from += at + wanted.len();
    }
}

/// The card of `request`, from its start to its header's request number.
fn card_head(timeline: &str, request: u64) -> &str {
    let before = timeline
        .split(&format!("request {request} ·"))
        .next()
        .unwrap();
    &before[before.rfind("class=\"turn card\"").unwrap()..]
}

/// A weather turn on a real bus: its row reads LOCAL with the tool, DONE,
/// and ⚡ from the decision's first reply.
#[test]
fn a_weather_turn_reads_local_weather_with_its_first_reply() {
    let (rig, cookie) = monitor_rig("dec-weather");
    let timeline = agent_turns(&rig, &cookie, "lamp-test.local", LAST);
    in_order(
        card_head(&timeline, 3),
        &[
            "<span class=\"badge badge-green\">LOCAL · weather</span>",
            "<span class=\"badge badge-green\">DONE</span>",
            "<span class=\"lat ok\">⚡ 1.8 s</span>",
        ],
    );
}

/// A handed turn and three steps of its task: AGENT with the engine and
/// the task, then the steps in their numbers' order and the reply, escaped.
#[test]
fn a_handed_turn_shows_its_task_steps_in_order_with_the_reply() {
    let (rig, cookie) = monitor_rig("dec-handed");
    let timeline = agent_turns(&rig, &cookie, "lamp-test.local", LAST);
    in_order(
        &timeline,
        &[
            "<span class=\"badge badge-blue\">AGENT · OpenClaw · task 2 · started</span>",
            "<span class=\"lbl\">IN</span> “heard 5”",
            "<span class=\"lbl\">OUT</span> “said 5”",
            "<span class=\"lbl\">CALL</span> 1 · search · q=flights → found three flights",
            "<span class=\"lbl\">CALL</span> 2 · fetch · q=flights → &lt;script&gt;alert(1)&lt;/script&gt;",
            "<span class=\"lbl\">CALL</span> 3 · write · q=flights → saved the list",
            "<span class=\"lbl\">REPLY</span> Three flights found.",
        ],
    );
    assert!(!timeline.contains("<script>"), "{timeline}");
}

/// Outside monitor mode the tool names and numbers show, but no step's
/// arguments, result or reply.
#[test]
fn without_monitor_mode_step_words_are_absent_and_tool_names_shown() {
    let rig = Rig::new("dec-quiet", None);
    let timeline = agent_turns(&rig, "", "localhost", LAST);
    for name in ["1 · search", "2 · fetch", "3 · write", "AGENT · OpenClaw"] {
        assert!(timeline.contains(name), "{name}: {timeline}");
    }
    for words in [
        "found three flights",
        "saved the list",
        "alert(1)",
        "q=flights",
        "Three flights found.",
        "seen 1",
    ] {
        assert!(!timeline.contains(words), "{words}: {timeline}");
    }
}

/// A task's 60 steps: the first 50 show, the calls past them are counted,
/// and its final error past them still shows and makes the card ERROR.
#[test]
fn a_task_shows_at_most_fifty_steps_and_keeps_its_final_error() {
    let (rig, cookie) = monitor_rig("dec-fifty");
    let timeline = agent_turns(&rig, &cookie, "lamp-test.local", LAST);
    in_order(
        &timeline,
        &[
            "50 · look · – → seen 50",
            "9 more",
            "<span class=\"lbl\">ERROR</span> 60 · – · rate limited",
        ],
    );
    assert!(!timeline.contains("51 · look"), "{timeline}");
    assert!(
        card_head(&timeline, 7).contains("<span class=\"badge badge-red\">ERROR</span>"),
        "{timeline}"
    );
}

/// A task that settled failed reads ERROR, not DONE; one that settled
/// waiting for the person reads NEEDS INPUT in grey.
#[test]
fn a_task_settled_failed_reads_error_and_needing_input_its_own_label() {
    let rig = Rig::new("dec-settled", None);
    let timeline = agent_turns(&rig, "", "localhost", LAST);
    let failed = card_head(&timeline, 10);
    assert!(
        failed.contains("<span class=\"badge badge-red\">ERROR</span>"),
        "{failed}"
    );
    assert!(!failed.contains(">DONE<"), "{failed}");
    let waiting = card_head(&timeline, 11);
    assert!(
        waiting.contains("<span class=\"badge badge-grey\">NEEDS INPUT</span>"),
        "{waiting}"
    );
    assert!(!waiting.contains(">DONE<"), "{waiting}");
}

/// A turn with no decision on the bus (an older lamp) shows a neutral
/// path, never a guessed LOCAL, AGENT or SKILL; an error shows its code
/// and ERROR, outside monitor mode too.
#[test]
fn no_decision_shows_a_neutral_path_and_an_error_its_code() {
    let rig = Rig::new("dec-none", None);
    let timeline = agent_turns(&rig, "", "localhost", LAST);
    assert!(
        card_head(&timeline, 6).contains(&format!("{} 6", page::NO_DECISION))
            && !timeline.contains("PATH ?"),
        "{timeline}"
    );
    for guess in [">LOCAL<", ">AGENT<", ">SKILL<"] {
        assert!(!timeline.contains(guess), "{guess}: {timeline}");
    }
    in_order(
        card_head(&timeline, 9),
        &[
            "<span class=\"badge badge-red\">tool_timeout</span>",
            "<span class=\"badge badge-red\">ERROR</span>",
        ],
    );
}

/// A follow-up steered under its host turn shows inside the host's card,
/// not as a row of its own.
#[test]
fn a_steered_follow_up_nests_under_its_host_turn() {
    let (rig, cookie) = monitor_rig("dec-follow");
    let timeline = agent_turns(&rig, &cookie, "lamp-test.local", LAST);
    in_order(
        &timeline,
        &[
            "AGENT · OpenClaw · task 2",
            "request 5 ·",
            "<div class=\"follow\">",
            "LOCAL · timer",
            "request 8 ·",
        ],
    );
    assert_eq!(timeline.matches("request 8 ·").count(), 1, "{timeline}");
}

/// Request 4 heard at 1 s, handed to OpenClaw as task 9 with ⚡ 700 ms,
/// said at 2 s, with `agent` as its task's agent.
fn handed_card(agent: Option<timeline::Agent>) -> timeline::Entry {
    let mut decision =
        lamp_msgs::VoiceDecision::handed(4, 9, Some("openclaw"), lamp_msgs::HandStage::Started);
    decision.first_reply_ms = Some(700);
    timeline::Entry {
        request: 4,
        steps: vec![
            (1_000, timeline::Step::Heard(None)),
            (1_200, timeline::Step::Decided(decision)),
            (2_000, timeline::Step::Said(None)),
        ],
        ended_at: Some(2_000),
        agent,
        skill_run: None,
        own_task: None,
    }
}

/// Request `request` at `at`, handing task 9 to OpenClaw at `stage`, its
/// agent having replied.
fn staged_card(request: u64, at: u64, stage: lamp_msgs::HandStage) -> timeline::Entry {
    timeline::Entry {
        request,
        steps: vec![
            (at, timeline::Step::Heard(None)),
            (
                at + 100,
                timeline::Step::Decided(lamp_msgs::VoiceDecision::handed(
                    request,
                    9,
                    Some("openclaw"),
                    stage,
                )),
            ),
        ],
        ended_at: Some(at + 500),
        agent: Some(timeline::Agent {
            steps: vec![task_step(1, lamp_msgs::StepKind::Reply, 9_000)],
            ..timeline::Agent::default()
        }),
        skill_run: None,
        own_task: None,
    }
}

/// #9211, lamp-52e6: task 108's reply showed on both its prepared card
/// (request 14) and its started one (request 18). Its steps show on the
/// card that started it only, the prepared one pointing there; with no
/// started card, on the newest naming it.
#[test]
fn a_tasks_steps_show_on_its_started_card_only() {
    use lamp_msgs::HandStage;
    let reply = "<span class=\"lbl\">REPLY</span>";
    let entries = [
        staged_card(18, 5_000, HandStage::Started),
        staged_card(14, 1_000, HandStage::Prepared),
    ];
    let html = page::timeline(&entries, &current(Vec::new()), true);
    assert_eq!(html.matches(reply).count(), 1, "{html}");
    in_order(
        &html,
        &[
            "request 18 ·",
            reply,
            "request 14 ·",
            "<span class=\"lbl\">STEPS</span> on <a href=\"#turn-18-5000\">request 18</a>'s card",
        ],
    );
    // No started card: the newest naming the task has them.
    let entries = [
        staged_card(16, 3_000, HandStage::Prepared),
        staged_card(14, 1_000, HandStage::Prepared),
    ];
    let html = page::timeline(&entries, &current(Vec::new()), true);
    assert_eq!(html.matches(reply).count(), 1, "{html}");
    in_order(&html, &["request 16 ·", reply, "request 14 ·"]);
}

/// One step of task 9 at `at`.
fn task_step(n: u32, kind: lamp_msgs::StepKind, at: u64) -> lamp_msgs::TaskStep {
    lamp_msgs::TaskStep {
        task: 9,
        engine: "openclaw".into(),
        n,
        at_unix_ms: at,
        kind,
        tool: "look".into(),
        args: String::new(),
        result: String::new(),
        ok: None,
        store_id: None,
    }
}

/// V1's ⏱ runs from the words heard to the run's end: for a hand-over, the
/// agent's final reply, not the voice's own line. ⚡ is the decision's
/// first reply (words heard to the answer's first audio), labelled; the
/// voice's record gives only the first token, labelled as that.
#[test]
fn a_handed_turn_times_to_its_agent_reply_and_labels_its_first_reply() {
    let agent = timeline::Agent {
        steps: vec![
            task_step(1, lamp_msgs::StepKind::Call, 3_000),
            task_step(2, lamp_msgs::StepKind::Reply, 9_000),
        ],
        ..timeline::Agent::default()
    };
    let html = page::timeline(&[handed_card(Some(agent))], &current(Vec::new()), false);
    assert!(
        html.contains("<span class=\"lat warn\">⏱ 8.0 s</span>"),
        "{html}"
    );
    assert!(
        html.contains(
            "<span title=\"first reply: words heard to the answer's first audio\">\
             <span class=\"lat ok\">⚡ 700 ms</span></span>"
        ),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"badge badge-green\">DONE</span>"),
        "{html}"
    );
    let entries = [card_turn(5, 1_000, 900, false)];
    let html = page::timeline(
        &entries,
        &current(vec![card_record(5, 400, "played")]),
        false,
    );
    assert!(
        html.contains(
            "<span title=\"first token: words heard to the model's first token\">\
             <span class=\"lat ok\">⚡ 400 ms</span></span>"
        ),
        "{html}"
    );
}

/// An ACTIVE card with no event for 5 min reads STALE: its task was never
/// seen (peek restarted, or prepared and never started). A task the tasks
/// part still lists keeps it ACTIVE.
#[test]
fn an_active_card_with_no_event_for_five_minutes_reads_stale() {
    let going = timeline::Entry {
        request: 7,
        steps: vec![(1_000, timeline::Step::Heard(None))],
        ended_at: None,
        agent: None,
        skill_run: None,
        own_task: None,
    };
    let active = "<span class=\"badge badge-amber pulse\">ACTIVE</span>";
    let stale = "<span class=\"badge badge-grey\">STALE</span>";
    let records = current(Vec::new());
    let at = |now| page::timeline_at(std::slice::from_ref(&going), &records, false, Some(now));
    assert!(at(1_000 + page::STALE_MS).contains(active));
    let html = at(1_000 + page::STALE_MS + 1);
    assert!(html.contains(stale) && !html.contains(active), "{html}");
    // Handed, its agent quiet, but listed by the tasks part a second ago.
    let mut handed = handed_card(Some(timeline::Agent {
        seen_unix_ms: 10 * page::STALE_MS,
        ..timeline::Agent::default()
    }));
    let html = page::timeline_at(
        std::slice::from_ref(&handed),
        &records,
        false,
        Some(10 * page::STALE_MS + 1_000),
    );
    assert!(html.contains(active), "{html}");
    handed.agent = None;
    let html = page::timeline_at(&[handed], &records, false, Some(10 * page::STALE_MS));
    assert!(html.contains(stale), "{html}");
}

/// A step timed earlier that comes late (the words heard after the line
/// said) keeps the card's id, so a card opened on the page stays open.
#[test]
fn a_cards_id_stays_when_an_earlier_step_comes_late() {
    let id = |timeline: &Timeline| {
        let html = page::timeline(&timeline.newest(), &current(Vec::new()), false);
        let at = html.find("<details id=\"").expect("a card") + 13;
        html[at..at + html[at..].find('"').expect("its end")].to_owned()
    };
    let mut timeline = Timeline::new(false);
    timeline.add(4, 2_000, timeline::Step::Said(None));
    let before = id(&timeline);
    timeline.add(4, 1_000, timeline::Step::Heard(None));
    assert_eq!(timeline.newest()[0].start(), 1_000);
    assert_eq!(id(&timeline), before);
}

/// What `skills/tasks` says of mail-check's run (#7873).
fn skill_run_news(stage: lamp_msgs::SkillTaskStage) -> lamp_msgs::SkillTask {
    lamp_msgs::SkillTask {
        skill: "mail-check".into(),
        stage,
        run: Some("task-1795056147468-853891-0".into()),
        engine: (stage == lamp_msgs::SkillTaskStage::Started).then_some("openclaw".into()),
        gate: None,
    }
}

/// #7873 (b), lamp-52e6 on 19 Nov: the turn that ran a made skill now
/// (`make_skill`) showed only `LOCAL · make_skill` while its `do.task` ran
/// on OpenClaw. The run begun within the turn's minute carries the turn's
/// path: AGENT, the engine, the task as lamp-tasks' journal names it, and
/// how it is going. A turn that ran no skill, or a run after its minute,
/// is not joined.
#[test]
fn the_turn_that_ran_a_skill_carries_its_tasks_agent_badge() {
    use lamp_msgs::SkillTaskStage::{Ran, Started};
    let mut timeline = Timeline::new(false);
    timeline.add(6, 1_000, timeline::Step::Heard(None));
    timeline.add(
        6,
        1_400,
        timeline::Step::Decided(lamp_msgs::VoiceDecision::answered(6, ["make_skill"])),
    );
    timeline.add(6, 2_000, timeline::Step::Said(None));
    timeline.skill_task(skill_run_news(Started), 3_000);
    let html = page::timeline(&timeline.newest(), &current(Vec::new()), false);
    let started = "<span class=\"badge badge-blue\">AGENT · OpenClaw · task \
                   1795056147468-853891-0 · started</span>";
    assert!(html.contains(started), "{html}");
    assert!(!html.contains("LOCAL · make_skill"), "{html}");
    timeline.skill_task(skill_run_news(Ran), 40_000);
    let html = page::timeline(&timeline.newest(), &current(Vec::new()), false);
    assert!(
        html.contains("AGENT · OpenClaw · task 1795056147468-853891-0 · ran"),
        "{html}"
    );
    // A turn that called no skill's run keeps its own path.
    let mut other = Timeline::new(false);
    other.add(7, 1_000, timeline::Step::Heard(None));
    other.add(
        7,
        1_400,
        timeline::Step::Decided(lamp_msgs::VoiceDecision::answered(7, ["timer"])),
    );
    other.skill_task(skill_run_news(Started), 3_000);
    let html = page::timeline(&other.newest(), &current(Vec::new()), false);
    assert!(html.contains("LOCAL · timer"), "{html}");
    assert!(!html.contains("AGENT"), "{html}");
    // A run begun after the turn's minute is a trigger's, not the turn's.
    let mut late = Timeline::new(false);
    late.add(8, 1_000, timeline::Step::Heard(None));
    late.add(
        8,
        1_400,
        timeline::Step::Decided(lamp_msgs::VoiceDecision::answered(8, ["make_skill"])),
    );
    late.skill_task(skill_run_news(Started), 1_000 + timeline::TURN_LASTS_MS);
    let html = page::timeline(&late.newest(), &current(Vec::new()), false);
    assert!(html.contains("LOCAL · make_skill"), "{html}");
}

/// Two turns in one minute that each ran a skill (`use_skill`, then
/// `make_skill`) never both take one run: the one run goes to the nearest
/// turn begun before it, and the other turn keeps its own path.
#[test]
fn one_skill_run_is_taken_by_one_turn_only() {
    use lamp_msgs::SkillTaskStage::Started;
    let mut timeline = Timeline::new(false);
    for (request, at, tool) in [(6, 1_000, "use_skill"), (7, 5_000, "make_skill")] {
        timeline.add(request, at, timeline::Step::Heard(None));
        timeline.add(
            request,
            at + 400,
            timeline::Step::Decided(lamp_msgs::VoiceDecision::answered(request, [tool])),
        );
        timeline.add(request, at + 1_000, timeline::Step::Said(None));
    }
    timeline.skill_task(skill_run_news(Started), 7_000);
    let newest = timeline.newest();
    let run_of = |request| {
        newest
            .iter()
            .find(|entry| entry.request == request)
            .and_then(|entry| entry.skill_run.as_ref())
            .is_some()
    };
    assert!(run_of(7) && !run_of(6), "{newest:?}");
    let html = page::timeline(&newest, &current(Vec::new()), false);
    assert_eq!(html.matches("AGENT · OpenClaw").count(), 1, "{html}");
    assert!(html.contains("LOCAL · use_skill"), "{html}");
    // A second run in that minute goes to the turn that has none.
    let mut second = skill_run_news(Started);
    second.run = Some("task-1795056147470-853891-1".into());
    timeline.skill_task(second, 8_000);
    let newest = timeline.newest();
    assert!(
        newest.iter().all(|entry| entry.skill_run.is_some()),
        "{newest:?}"
    );
    let html = page::timeline(&newest, &current(Vec::new()), false);
    assert!(html.contains("task 1795056147470-853891-1"), "{html}");
    assert!(html.contains("task 1795056147468-853891-0"), "{html}");
}

/// #9211: a card shows its turn's exchange with the model: the line sent,
/// each tool with its arguments and result, the reply (escaped, a cut one
/// says so) and the stages' times; without words, the tool's name and the
/// times only.
#[test]
fn a_card_shows_its_exchange_words_only_in_monitor_mode() {
    use lamp_msgs::{ExchangeCall, ExchangeWords, VoiceExchange};
    let exchange = VoiceExchange {
        request: 5,
        calls: vec![ExchangeCall {
            name: "weather".into(),
            args: Some(ExchangeWords::of("{\"city\":\"<Hanoi>\"}")),
            result: Some(ExchangeWords::of("Warm")),
        }],
        words_ms: Some(300),
        cue_ms: None,
        chat_first_ms: Some(900),
        first_answer_audio_ms: Some(1_400),
        sent: Some(ExchangeWords::of("Weather in Hanoi?")),
        reply: Some(ExchangeWords::of(&"a".repeat(3_000))),
    };
    for words in [true, false] {
        let mut entry = card_turn(5, 1_000, 900, words);
        let shown = if words {
            exchange.clone()
        } else {
            exchange.clone().without_words()
        };
        entry.steps.push((1_500, timeline::Step::Exchanged(shown)));
        let html = page::timeline(&[entry], &current(Vec::new()), words);
        assert!(
            html.contains("<span class=\"lbl\">TOOL</span> weather"),
            "{html}"
        );
        assert!(
            html.contains("final words 300 ms · first token 900 ms · first audio 1.4 s"),
            "{html}"
        );
        assert_eq!(html.contains("Weather in Hanoi?"), words, "{html}");
        assert_eq!(html.contains("&lt;Hanoi&gt;"), words, "{html}");
        assert!(!html.contains("<Hanoi>"), "{html}");
        assert_eq!(html.contains("(cut)"), words, "{html}");
    }
}

/// #9211: a line's label never wraps ("PROMPT" once read "PRO / MPT"),
/// and its column fits every label the page draws, the step kinds too:
/// bold capitals at 11 px, .06em apart, under 0.8em each.
#[test]
fn a_lines_label_never_wraps_and_its_column_fits_every_label() {
    let html = page::main_page(false, "lamp-52e6", "0123456789abcdef");
    let lbl = html
        .split(".lbl{")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .unwrap();
    assert!(lbl.contains("white-space:nowrap"), "{lbl}");
    let width: f64 = lbl
        .split("width:")
        .nth(1)
        .and_then(|rest| rest.split("em").next())
        .unwrap()
        .parse()
        .unwrap();
    let source = include_str!("../src/page.rs");
    let mut labels: Vec<&str> = source
        .split("lbl\\\">")
        .skip(1)
        .filter_map(|rest| rest.split('<').next())
        .filter(|label| !label.is_empty() && !label.contains('{'))
        .collect();
    assert!(labels.contains(&"STAGES"), "{labels:?}");
    labels.extend(["CALL", "REPLY", "PROMPT", "ERROR"]);
    for label in labels {
        assert!(label.len() as f64 * 0.8 <= width, "{label} in {width}em");
    }
}

/// A time as the page shows it (`250 ms` or `1.2 s`), back in ms.
fn shown_ms(shown: &str) -> u64 {
    let number: String = shown
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if shown[number.len()..].starts_with(" ms") {
        number.parse().unwrap()
    } else {
        (number.parse::<f64>().unwrap() * 1000.0).round() as u64
    }
}

/// Leo (#9211): a time reads as ms under a second, seconds with a tenth
/// to a minute, minutes and seconds past it; the same at every edge.
#[test]
fn a_time_reads_in_the_unit_a_person_would_say() {
    for (ms, shown) in [
        (0, "0 ms"),
        (840, "840 ms"),
        (999, "999 ms"),
        (1_000, "1.0 s"),
        (2_322, "2.3 s"),
        (59_949, "59.9 s"),
        (59_950, "1 m 0 s"),
        (342_392, "5 m 42 s"),
    ] {
        assert_eq!(lamp_peek::view::duration(ms), shown, "{ms}");
    }
}
