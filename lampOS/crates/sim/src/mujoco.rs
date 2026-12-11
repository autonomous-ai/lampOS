//! `lamp-sim run DIR --mujoco SOCKET` (`tools/mujoco/`): the servos'
//! goals go to a MuJoCo world, and where its joints are comes back as the
//! servos' present positions and loads, so the real `lamp-body` reads what
//! the physics did. The world (`tools/mujoco/world/bridge.py`) listens on
//! SOCKET; this side connects, and while it is connected sends one JSON line
//! about 50 times a second:
//!
//! `{"goals": [5 counts], "torque": [5 bools], "camera": bool}`
//!
//! `goals` is each servo's TARGET, not the bare goal in its register: where the servo's own profile (its speed cap,
//! acceleration and stored range) has taken it, running at most 60 counts ahead of the world's joint (`servo.rs`). The
//! world drives toward it each line; so the world honours the profile with no field of its own.
//!
//! and reads one line back:
//!
//! `{"positions": [5 counts], "loads": [5, 0.1% of the drive]}`
//!
//! in servo order (ids 1 to 5: base yaw, shoulder, elbow, head roll, head
//! pitch). `camera` says whether the eyes want the head camera's picture: the
//! world then writes it to `DIR/sight.jpg` in place of the host's camera.
//! With no answer for [`FRESH`], the servos follow lamp-sim's own model again,
//! and it is said once each way.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How old the world's last answer may be and still move the servos. The world answers in a few ms (a p99 of 50 and a worst
/// of 155 measured at a load of 28), so what makes an answer late is lamp-sim's own link thread being starved: 500 ms rides that out, where 200 ms flapped 23 times in one loaded run, each flap swapping where the positions come from.
pub const FRESH: Duration = Duration::from_millis(500);
/// How often a line goes to the world.
const EVERY: Duration = Duration::from_millis(20);
/// A connect's deadline, and how long one read waits before it waits again on the same link (up to [`SILENT`]).
const WAIT: Duration = Duration::from_millis(200);
/// How long after an ask its whole answer may come before the link is dropped: a world slowed by load answers late;
/// one that has not answered whole this long is gone, however many bytes it has sent.
const SILENT: Duration = Duration::from_secs(2);

/// What the servos asked, and what the world answered last.
#[derive(Default)]
struct Shared {
    goals: [u16; 5],
    torque: [bool; 5],
    camera: bool,
    answer: Option<([u16; 5], [u16; 5], Instant)>,
    /// Whether the world's answers were fresh the last time anyone looked, for saying each change once.
    fresh: bool,
    /// Connected at least once.
    linked: bool,
    socket: PathBuf,
}

/// What the link says when the world starts or stops answering in time.
#[derive(Debug, PartialEq)]
enum Change {
    Following,
    Fallback,
}

/// The change between two looks at the world's freshness, if any.
fn change(was: bool, is: bool) -> Option<Change> {
    match (was, is) {
        (false, true) => Some(Change::Following),
        (true, false) => Some(Change::Fallback),
        _ => None,
    }
}

/// The most a line from the world may hold; a longer one is a broken link, not a line to keep reading.
const MOST_LINE: u64 = 4096;

/// One answer line from the world, whole by `by` or not at all (the Reviewer's P2 on #9280): each read waits at most
/// [`WAIT`] and never past `by`, and the time is checked between reads, so a world that trickles bytes cannot keep an
/// old answer coming. 0 at the link's end; an error past `by` or for a line longer than [`MOST_LINE`].
fn read_answer(
    reader: &mut BufReader<UnixStream>,
    into: &mut String,
    by: Instant,
) -> std::io::Result<usize> {
    let mut line = Vec::new();
    loop {
        let left = by.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "no whole answer from the world in time",
            ));
        }
        reader.get_ref().set_read_timeout(Some(left.min(WAIT)))?;
        let available = match reader.fill_buf() {
            Ok(available) => available,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(error) => return Err(error),
        };
        if available.is_empty() {
            return Ok(0);
        }
        let (take, whole) = match available.iter().position(|&byte| byte == b'\n') {
            Some(end) => (end + 1, true),
            None => (available.len(), false),
        };
        line.extend_from_slice(&available[..take]);
        reader.consume(take);
        if !whole && line.len() as u64 >= MOST_LINE {
            return Err(std::io::Error::other(
                "the world sent a line longer than 4096 bytes",
            ));
        }
        if whole {
            into.push_str(&String::from_utf8_lossy(&line));
            return Ok(line.len());
        }
    }
}

/// A connection to `socket`, given up after [`WAIT`] (a full backlog would block a connect for ever).
fn connect(socket: &std::path::Path) -> std::io::Result<UnixStream> {
    let (tx, rx) = std::sync::mpsc::channel();
    let path = socket.to_path_buf();
    std::thread::spawn(move || {
        let _ = tx.send(UnixStream::connect(path));
    });
    rx.recv_timeout(WAIT).map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::TimedOut, "connecting took too long")
    })?
}

/// The link to the MuJoCo world, shared by the servo bus and its own thread.
#[derive(Clone)]
pub struct Link {
    shared: Arc<Mutex<Shared>>,
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("mujoco::Link")
    }
}

impl Link {
    /// Starts the link's thread, connecting to `socket` and again whenever
    /// it drops.
    pub fn start(socket: PathBuf) -> Link {
        let link = Link {
            shared: Arc::default(),
        };
        link.shared.lock().expect("mujoco").socket = socket.clone();
        let kept = link.clone();
        std::thread::Builder::new()
            .name("mujoco link".into())
            .spawn(move || kept.run(&socket))
            .expect("mujoco link thread");
        link
    }

    /// The servos' goals and torque now.
    pub fn asked(&self, goals: [u16; 5], torque: [bool; 5]) {
        let mut shared = self.shared.lock().expect("mujoco");
        shared.goals = goals;
        shared.torque = torque;
    }

    /// An answer from the world at `at`, for a test.
    #[cfg(test)]
    pub fn answered(&self, positions: [u16; 5], loads: [u16; 5], at: Instant) {
        self.shared.lock().expect("mujoco").answer = Some((positions, loads, at));
    }

    /// What the servos last asked, for a test.
    #[cfg(test)]
    pub fn last_asked(&self) -> ([u16; 5], [bool; 5]) {
        let shared = self.shared.lock().expect("mujoco");
        (shared.goals, shared.torque)
    }

    /// Whether the eyes want the head camera's picture now.
    pub fn camera(&self, wanted: bool) {
        self.shared.lock().expect("mujoco").camera = wanted;
    }

    /// The world's positions and loads, when its last answer is fresh.
    pub fn answer(&self) -> Option<([u16; 5], [u16; 5])> {
        self.answer_at()
            .map(|(positions, loads, _)| (positions, loads))
    }

    /// The same with the time the answer was taken, which a speed is read from.
    pub fn answer_at(&self) -> Option<([u16; 5], [u16; 5], Instant)> {
        let mut shared = self.shared.lock().expect("mujoco");
        let fresh = shared.answer.filter(|(_, _, at)| at.elapsed() < FRESH);
        match change(shared.fresh, fresh.is_some()) {
            Some(Change::Following) => eprintln!(
                "lamp-sim: --mujoco: the servos follow the MuJoCo world at {}",
                shared.socket.display()
            ),
            Some(Change::Fallback) => eprintln!(
                "lamp-sim: --mujoco: the world has not answered for {} ms: the servos follow lamp-sim's own model until it does",
                FRESH.as_millis()
            ),
            None => {}
        }
        shared.fresh = fresh.is_some();
        fresh
    }

    fn run(&self, socket: &std::path::Path) {
        let mut said_down = false;
        loop {
            let error = match self.serve(socket, &mut said_down) {
                Ok(()) => continue,
                Err(error) => error,
            };
            // `serve` clears `said_down` once connected: still clear here, and
            // this link has connected before, then it was up and just dropped.
            let dropped = !said_down && self.linked();
            if !said_down {
                if dropped {
                    eprintln!(
                        "lamp-sim: --mujoco: the link to the world at {} dropped ({error}): connecting again; the servos follow lamp-sim's own model until it answers",
                        socket.display()
                    );
                } else {
                    eprintln!(
                        "lamp-sim: --mujoco: no world at {} ({error}): the servos follow lamp-sim's own model until it answers",
                        socket.display()
                    );
                }
                said_down = true;
            }
            // A link that just dropped is tried again at once (a world that
            // restarted is taken back without a second's gap); with no world
            // there, a second later. A connect that works says so (in `serve`),
            // with no connection opened only to look.
            std::thread::sleep(if dropped {
                Duration::from_millis(20)
            } else {
                Duration::from_secs(1)
            });
        }
    }

    /// Whether this link has connected since it started (a drop, not a world never there).
    fn linked(&self) -> bool {
        self.shared.lock().expect("mujoco").linked
    }

    /// One connection: a line out and one back every [`EVERY`] until it drops.
    fn serve(&self, socket: &std::path::Path, said_down: &mut bool) -> std::io::Result<()> {
        let stream = connect(socket)?;
        *said_down = false;
        self.shared.lock().expect("mujoco").linked = true;
        stream.set_read_timeout(Some(WAIT))?;
        stream.set_write_timeout(Some(WAIT))?;
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut writer = stream;
        loop {
            let line = {
                let shared = self.shared.lock().expect("mujoco");
                json!({"goals": shared.goals, "torque": shared.torque, "camera": shared.camera})
            };
            writeln!(writer, "{line}")?;
            let mut answer = String::new();
            // A late answer is waited for on the same link (FRESH moves the
            // servos to lamp-sim's own model meanwhile), so a world slowed by
            // load is not dropped and its answer not thrown away (#9253's
            // fault, found after its reads: one answer 200 ms late cost a 1 s
            // gap). But only until [`SILENT`] after this ask was sent, however
            // its bytes come: then the link drops (the Reviewer's P2 on #9280).
            if read_answer(&mut reader, &mut answer, Instant::now() + SILENT)? == 0 {
                return Err(std::io::Error::other("the world closed the link"));
            }
            if let Some((positions, loads)) = parse(&answer) {
                self.shared.lock().expect("mujoco").answer =
                    Some((positions, loads, Instant::now()));
            }
            std::thread::sleep(EVERY);
        }
    }
}

/// The world's answer line: five positions and five loads, each 0..=4095 and
/// 0..=1000.
pub fn parse(line: &str) -> Option<([u16; 5], [u16; 5])> {
    let value: Value = serde_json::from_str(line).ok()?;
    let five = |key: &str, most: u64| -> Option<[u16; 5]> {
        let list = value[key].as_array()?;
        if list.len() != 5 {
            return None;
        }
        let mut out = [0u16; 5];
        for (slot, item) in out.iter_mut().zip(list) {
            *slot = u16::try_from(item.as_u64()?.min(most)).ok()?;
        }
        Some(out)
    };
    Some((five("positions", 4095)?, five("loads", 1000)?))
}

/// `--mujoco-world W --mujoco-python PY` (tools/native-sim.sh): lamp-sim starts the world itself, `PY W/world/mujoco_body.py` on `DIR`, with
/// the model in `W/lamp/build`. The program and its arguments; the servos then follow `DIR/world.sock`, as with `--mujoco`.
pub fn own_world(args: &[String], dir: &Path) -> Result<Option<(PathBuf, Vec<String>)>, String> {
    let after = |flag: &str| {
        let at = args.iter().position(|arg| arg == flag)?;
        args.get(at + 1).map(PathBuf::from)
    };
    let (world, python) = match (after("--mujoco-world"), after("--mujoco-python")) {
        (None, None) => return Ok(None),
        (Some(world), Some(python)) => (world, python),
        _ => return Err("--mujoco-world DIR and --mujoco-python PATH go together".to_owned()),
    };
    let script = world.join("world/mujoco_body.py");
    let model = world.join("lamp/build/lamp.xml");
    for needed in [&script, &model] {
        if !needed.is_file() {
            return Err(format!("--mujoco-world: {} is not there", needed.display()));
        }
    }
    let mut given = vec![
        script.display().to_string(),
        "--dir".to_owned(),
        dir.display().to_string(),
        "--lamp-xml".to_owned(),
        model.display().to_string(),
    ];
    given.extend(args.iter().filter(|a| *a == "--stand-in").cloned());
    // With the browser page, the room's front wall takes its camera (page.rs).
    if args
        .iter()
        .any(|a| a == "--page" || a.starts_with("--page="))
    {
        given.push("--screen-feed".to_owned());
    }
    Ok(Some((python, given)))
}

/// Whether this run's body is a MuJoCo world's: one that is there (`--mujoco SOCKET`) or lamp-sim's own (`--mujoco-world`).
pub fn asked(args: &[String]) -> bool {
    wanted(args).is_some() || args.iter().any(|arg| arg == "--mujoco-world")
}

/// The socket asked with `--mujoco SOCKET`, if any.
pub fn wanted(args: &[String]) -> Option<PathBuf> {
    args.iter()
        .position(|arg| arg == "--mujoco")
        .and_then(|at| args.get(at + 1))
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_five_positions_and_five_loads_or_nothing() {
        assert_eq!(
            parse(r#"{"positions":[2028,2048,1946,2085,1817],"loads":[0,120,80,0,5]}"#),
            Some(([2028, 2048, 1946, 2085, 1817], [0, 120, 80, 0, 5]))
        );
        assert_eq!(
            parse(r#"{"positions":[9999,0,0,0,0],"loads":[2000,0,0,0,0]}"#),
            Some(([4095, 0, 0, 0, 0], [1000, 0, 0, 0, 0]))
        );
        assert_eq!(
            parse(r#"{"positions":[1,2,3,4],"loads":[0,0,0,0,0]}"#),
            None
        );
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn a_line_from_the_world_is_bounded_and_a_change_of_freshness_is_said_once() {
        let by = || Instant::now() + Duration::from_secs(2);
        let (mut world, ours) = UnixStream::pair().unwrap();
        let mut reader = BufReader::new(ours);
        world.write_all(b"{\"a\":1}\n").unwrap();
        let mut line = String::new();
        assert!(read_answer(&mut reader, &mut line, by()).is_ok());
        assert_eq!(line, "{\"a\":1}\n");
        // From a thread of its own: a socket pair's buffer (smaller on a Mac) would block a writer that is also the
        // reader. The read stops at the bound, then the reader is closed so the writer's rest fails and it ends.
        let writer = std::thread::spawn(move || {
            let _ = world.write_all(&[b'x'; 100_000]);
        });
        let mut line = String::new();
        assert!(read_answer(&mut reader, &mut line, by()).is_err());
        assert!(line.is_empty(), "{} bytes kept", line.len());
        drop(reader);
        writer.join().unwrap();
        assert_eq!(change(false, true), Some(Change::Following));
        assert_eq!(change(true, false), Some(Change::Fallback));
        assert_eq!(change(true, true), None);
        assert_eq!(change(false, false), None);
    }

    #[test]
    fn an_answer_a_starved_thread_saw_late_still_counts_and_a_silent_world_does_not() {
        let dir = std::env::temp_dir().join(format!("lamp-sim-fresh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let link = Link::start(dir.join("no-world.sock"));
        let answer = ([2028, 2048, 1946, 2085, 1817], [0; 5]);
        // 300 ms old: the world is there, lamp-sim's own thread was late (it flapped at the old 200 ms).
        link.answered(
            answer.0,
            answer.1,
            Instant::now() - Duration::from_millis(300),
        );
        assert!(link.answer().is_some(), "300 ms is not a fallback");
        // Past FRESH it is.
        link.answered(
            answer.0,
            answer.1,
            Instant::now() - FRESH - Duration::from_millis(50),
        );
        assert!(link.answer().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #9253's fault, found after its reads: an answer later than WAIT
    /// dropped the link and the next came a second later. A world that
    /// answers one line 300 ms late keeps its link (one connection), and its
    /// next answers count.
    #[test]
    fn a_world_answering_one_line_late_keeps_its_link_and_its_next_answers_count() {
        let dir = std::env::temp_dir().join(format!("lamp-sim-mujoco-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("world.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let link = Link::start(socket.clone());
        link.asked([2028, 2100, 1946, 2085, 1817], [true; 5]);
        let by = Instant::now() + Duration::from_secs(3);
        let (stream, _) = loop {
            match listener.accept() {
                Ok(accepted) => break accepted,
                Err(_) if Instant::now() < by => std::thread::sleep(Duration::from_millis(5)),
                Err(error) => panic!("never connected: {error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let answer = |position: u16| {
            format!(r#"{{"positions":[2028,{position},1946,2085,1817],"loads":[0,0,0,0,0]}}"#)
        };
        for n in 0..20u16 {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if n == 5 {
                std::thread::sleep(WAIT + Duration::from_millis(100));
            }
            writeln!(&stream, "{}", answer(2000 + n)).unwrap();
        }
        // The answers after the late one came on the same connection, and count.
        let by = Instant::now() + Duration::from_secs(2);
        while link.answer().map(|(positions, _)| positions[1]) != Some(2019) && Instant::now() < by
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(link.answer().map(|(positions, _)| positions[1]), Some(2019));
        // No second connection was made.
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            listener.accept().is_err(),
            "the link was dropped and made again"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The Reviewer's P2 on #9280: a world that trickles an answer, a byte
    /// every 75 ms (under WAIT, so no single read times out), never has that
    /// answer counted: the link drops at SILENT after the ask, and connects
    /// again.
    #[test]
    fn a_world_trickling_its_answer_past_silent_is_dropped_and_its_answer_never_counts() {
        let dir =
            std::env::temp_dir().join(format!("lamp-sim-mujoco-trickle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("world.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let link = Link::start(socket.clone());
        let accept = |within: Duration| {
            let by = Instant::now() + within;
            loop {
                match listener.accept() {
                    Ok((stream, _)) => return Some(stream),
                    Err(_) if Instant::now() < by => std::thread::sleep(Duration::from_millis(5)),
                    Err(_) => return None,
                }
            }
        };
        let stream = accept(Duration::from_secs(3)).expect("never connected");
        stream.set_nonblocking(false).unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let asked = Instant::now();
        let answer =
            r#"{"positions":[2028,2777,1946,2085,1817],"loads":[0,0,0,0,0]}"#.to_owned() + "\n";
        let trickle = std::thread::spawn(move || {
            for byte in answer.bytes() {
                if (&stream).write_all(&[byte]).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(75));
            }
        });
        // The link is made again (the old one dropped) after SILENT, well before the trickle's ~5 s end.
        let again = accept(SILENT + Duration::from_secs(1));
        let took = asked.elapsed();
        assert!(again.is_some(), "the trickling link was never dropped");
        assert!(
            took >= SILENT - Duration::from_millis(50),
            "dropped after {took:?}"
        );
        // And the trickled answer never counted.
        assert_ne!(link.answer().map(|(positions, _)| positions[1]), Some(2777));
        trickle.join().unwrap();
        assert_ne!(link.answer().map(|(positions, _)| positions[1]), Some(2777));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_world_answering_moves_the_servos_and_a_silent_one_does_not() {
        let dir = std::env::temp_dir().join(format!("lamp-sim-mujoco-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("world.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let link = Link::start(socket.clone());
        link.asked([2028, 2100, 1946, 2085, 1817], [true; 5]);
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let asked: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(asked["goals"][1], 2100);
        assert_eq!(asked["torque"][0], true);
        writeln!(
            &stream,
            r#"{{"positions":[2028,2090,1946,2085,1817],"loads":[0,300,0,0,0]}}"#
        )
        .unwrap();
        let by = Instant::now() + Duration::from_secs(2);
        while link.answer().is_none() && Instant::now() < by {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            link.answer(),
            Some(([2028, 2090, 1946, 2085, 1817], [0, 300, 0, 0, 0]))
        );
        // The world goes quiet: past FRESH its answer no longer counts.
        std::thread::sleep(FRESH + Duration::from_millis(50));
        assert_eq!(link.answer(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lamp_sim_starts_its_own_world_only_with_both_flags_and_the_files() {
        let args = |list: &[&str]| list.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        let dir = std::env::temp_dir().join(format!("lamp-sim-mjw-{}", std::process::id()));
        assert_eq!(own_world(&args(&["run"]), &dir), Ok(None));
        assert!(own_world(&args(&["--mujoco-world", "/w"]), &dir).is_err());
        std::fs::create_dir_all(dir.join("world")).unwrap();
        std::fs::create_dir_all(dir.join("lamp/build")).unwrap();
        let both = args(&[
            "--mujoco-world",
            dir.to_str().unwrap(),
            "--mujoco-python",
            "py",
        ]);
        assert!(own_world(&both, &dir).is_err());
        std::fs::write(dir.join("world/mujoco_body.py"), b"").unwrap();
        std::fs::write(dir.join("lamp/build/lamp.xml"), b"").unwrap();
        let (python, given) = own_world(&both, &dir).unwrap().unwrap();
        assert_eq!(python, PathBuf::from("py"));
        assert_eq!(given[1..3], ["--dir".to_owned(), dir.display().to_string()]);
        assert!(!given.contains(&"--screen-feed".to_owned()));
        let mut paged = both.clone();
        paged.push("--page".to_owned());
        let (_, given) = own_world(&paged, &dir).unwrap().unwrap();
        assert!(given.contains(&"--screen-feed".to_owned()), "{given:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// lamp-sim's own world is a MuJoCo run too: the body is lamp-75c9's, which the world is compared with.
    #[test]
    fn its_own_world_gives_the_body_lamp_75c9s_counts_as_a_given_one_does() {
        let args = |list: &[&str]| list.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        for given in [
            args(&["run", "d", "--mujoco-world", "w", "--mujoco-python", "py"]),
            args(&["run", "d", "--mujoco", "s"]),
        ] {
            assert!(asked(&given), "{given:?}");
            assert_eq!(
                crate::servo::counts_for(None, asked(&given)).unwrap(),
                crate::servo::L75C9
            );
        }
        assert!(!asked(&args(&["run", "d"])));
    }
}
