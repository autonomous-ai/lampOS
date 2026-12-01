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
use std::io::{BufRead, BufReader, Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How old the world's last answer may be and still move the servos. The world answers in a few ms (a p99 of 50 and a worst
/// of 155 measured at a load of 28), so what makes an answer late is lamp-sim's own link thread being starved: 500 ms (the link's
/// own [`WAIT`]) rides that out, where 200 ms flapped 23 times in one loaded run, each flap swapping where the positions come from.
pub const FRESH: Duration = Duration::from_millis(500);
/// How often a line goes to the world.
const EVERY: Duration = Duration::from_millis(20);
/// How long a connect or a line may take before the link is tried again.
const WAIT: Duration = Duration::from_millis(200);

/// What the servos asked, and what the world answered last.
#[derive(Default)]
struct Shared {
    goals: [u16; 5],
    torque: [bool; 5],
    camera: bool,
    answer: Option<([u16; 5], [u16; 5], Instant)>,
    /// Whether the world's answers were fresh the last time anyone looked, for saying each change once.
    fresh: bool,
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

/// A line from `reader` of at most [`MOST_LINE`] bytes.
fn read_line_bounded(reader: &mut impl BufRead, into: &mut String) -> std::io::Result<usize> {
    let read = reader.by_ref().take(MOST_LINE).read_line(into)?;
    if read as u64 == MOST_LINE && !into.ends_with('\n') {
        return Err(std::io::Error::other(
            "the world sent a line longer than 4096 bytes",
        ));
    }
    Ok(read)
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
            match self.serve(socket, &mut said_down) {
                Ok(()) => {}
                Err(error) => {
                    if !said_down {
                        eprintln!(
                            "lamp-sim: --mujoco: no world at {} ({error}): the servos follow lamp-sim's own model until it answers",
                            socket.display()
                        );
                        said_down = true;
                    }
                }
            }
            // Tried again a second later; a connect that works says so (in
            // `serve`), with no connection opened only to look.
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    /// One connection: a line out and one back every [`EVERY`] until it drops.
    fn serve(&self, socket: &std::path::Path, said_down: &mut bool) -> std::io::Result<()> {
        let stream = connect(socket)?;
        *said_down = false;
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
            if read_line_bounded(&mut reader, &mut answer)? == 0 {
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
        let mut short = std::io::Cursor::new(b"{\"a\":1}\n".to_vec());
        let mut line = String::new();
        assert!(read_line_bounded(&mut short, &mut line).is_ok());
        let mut endless = std::io::Cursor::new(vec![b'x'; 100_000]);
        let mut line = String::new();
        assert!(read_line_bounded(&mut endless, &mut line).is_err());
        assert!(
            line.len() <= MOST_LINE as usize,
            "{} bytes held",
            line.len()
        );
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
}
