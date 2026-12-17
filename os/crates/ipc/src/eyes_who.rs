//! Asking the eyes' who service on the bus (`eyes/who`, a private service:
//! `pai_msgs::known::WHO_SERVICE`; `docs/eyes.md`, "Who may ask"; #10152),
//! in place of a line on their who socket: the same line, as JSON, is the
//! call's body, and the eyes' answer is the reply's, as the socket's was.
//! The eyes take each ask only from the parts that ask it, by the unit and
//! uid the kernel names for the call, never from anything it says.
//!
//! The bus names a private client's reply socket by its process
//! (`rpc.<pid>.<boot>.sock`), so a process keeps one client for a bus root
//! and a service, made at its first ask and shared by its threads one call
//! at a time: a thread waits its turn within its own bound. An ask costs a
//! datagram each way. Each call has an id of its own, never another's in
//! this process or another: the eyes keep no answer for a retry, so none is
//! ever given back to another call.
use pai_bus::{Bus, service::Client};
use pai_msgs::known::{KNOWN_SERVICE, KNOWN_TYPE, PHOTO_SERVICE, PHOTO_TYPE, WHO_TYPE};
use serde_json::Value;
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// A client, with the source it was made for; none until an ask makes it,
/// and again after a failure that may have taken its reply socket.
type Kept = Option<(String, Client)>;

/// This process's client for a bus root and a service, and whose turn on
/// it is.
#[derive(Default)]
struct Shared {
    turns: Mutex<Turns>,
    changed: Condvar,
    kept: Mutex<Kept>,
}

/// The threads waiting for the client, first come first served, and
/// whether one has it now.
#[derive(Default)]
struct Turns {
    busy: bool,
    waiting: VecDeque<u64>,
    next: u64,
}

/// One thread's turn on the client: the next waiting thread's comes when
/// this is dropped.
struct Turn<'a> {
    shared: &'a Shared,
    kept: MutexGuard<'a, Kept>,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        lock(&self.shared.turns).busy = false;
        self.shared.changed.notify_all();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// This process's clients: one for each bus root and service.
type Clients = Vec<(PathBuf, &'static str, Arc<Shared>)>;
static CLIENTS: Mutex<Clients> = Mutex::new(Vec::new());

/// The client for `root` and `service`, shared by this process's threads.
fn client_for(root: &Path, service: &'static str) -> Arc<Shared> {
    let mut clients = lock(&CLIENTS);
    if let Some((_, _, shared)) = clients
        .iter()
        .find(|(at, serving, _)| at == root && *serving == service)
    {
        return Arc::clone(shared);
    }
    let shared = Arc::new(Shared::default());
    clients.push((root.to_path_buf(), service, Arc::clone(&shared)));
    shared
}

/// The client's turn, after every thread that waited for it before (a
/// thread that keeps a wait on the eyes asks again at once, and must not
/// keep the others out), waited for until `deadline`: none past it, and
/// the thread is out of the line.
fn turn(shared: &Shared, deadline: Instant) -> Option<Turn<'_>> {
    let mut turns = lock(&shared.turns);
    let me = turns.next;
    turns.next += 1;
    turns.waiting.push_back(me);
    loop {
        if !turns.busy && turns.waiting.front() == Some(&me) {
            turns.waiting.pop_front();
            turns.busy = true;
            drop(turns);
            return Some(Turn {
                shared,
                kept: lock(&shared.kept),
            });
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            turns.waiting.retain(|&waiting| waiting != me);
            drop(turns);
            // The one after it may be first now.
            shared.changed.notify_all();
            return None;
        }
        turns = shared
            .changed
            .wait_timeout(turns, left)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

/// The bus's own root on a lamp (`PAI_BUS_ROOT` unset), for a part run by
/// hand that asks the eyes there.
pub use pai_bus::DEFAULT_ROOT;
/// The lamp's who service, and a recording session's in its place.
pub use pai_msgs::known::{EVAL_WHO_SERVICE, WHO_SERVICE};

/// Calls made by this process, for each call's own id.
static CALLS: AtomicU64 = AtomicU64::new(0);

/// A call id no other call has: this process, when it first asked, and its
/// count.
fn call_id() -> String {
    static STARTED: std::sync::OnceLock<u128> = std::sync::OnceLock::new();
    let started = STARTED.get_or_init(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos())
    });
    format!(
        "{}.{started}.{}",
        std::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    )
}

/// One ask of the eyes' who service on the bus at `root`, as `source` (the
/// asking part's publisher name: `voice`, `cloud`, `skills`): `body` (a
/// who socket line as JSON) and the eyes' answer within `within`. No eyes
/// serving it is `NotConnected` at once, a caller the bus refuses
/// `PermissionDenied`, no answer in time `TimedOut`; the eyes' own refusal
/// (`{"error":"authority"}`, and any other error line) is an answer, as on
/// the socket. Another thread's call out on the same client is waited for
/// within `within` too (`TimedOut` past it).
pub fn ask(root: &Path, source: &str, body: &Value, within: Duration) -> io::Result<Value> {
    ask_at(root, (WHO_SERVICE, WHO_TYPE), source, body, within, None)
}

/// [`ask`] given up as soon as `keep` is false (read every
/// [`pai_bus::service::KEEP_EVERY`] while its answer is waited for):
/// `Interrupted`, and this process's client free for its next ask at once,
/// so a long ask let go never keeps a later one out. The eyes are not told;
/// their late answer is passed over.
pub fn ask_while(
    root: &Path,
    source: &str,
    body: &Value,
    within: Duration,
    keep: &dyn Fn() -> bool,
) -> io::Result<Value> {
    ask_at(
        root,
        (WHO_SERVICE, WHO_TYPE),
        source,
        body,
        within,
        Some(keep),
    )
}

/// One wait for who is known (`{"known_wait":REV}`, [`pai_msgs::known::known_wait`])
/// on the eyes' `eyes/known`, apart from [`ask`]'s service, so this
/// process's asks never queue behind its wait: answered at a change or the
/// eyes' heartbeat, within `within`, as [`ask`] is.
pub fn wait(root: &Path, source: &str, rev: Option<u64>, within: Duration) -> io::Result<Value> {
    ask_at(
        root,
        (KNOWN_SERVICE, KNOWN_TYPE),
        source,
        &pai_msgs::known::known_wait(rev),
        within,
        None,
    )
}

/// One call on the eyes' `eyes/photo` (`pai_msgs::known::PHOTO_SERVICE`): a
/// part of the app's photo, its remember or a cancel, pai-cloud's alone; on
/// a client of its own, as [`ask`]'s.
pub fn photo(root: &Path, source: &str, body: &Value, within: Duration) -> io::Result<Value> {
    ask_at(
        root,
        (PHOTO_SERVICE, PHOTO_TYPE),
        source,
        body,
        within,
        None,
    )
}

/// [`ask`] of the eyes serving `service`: `eyes/who`, or a recording
/// session's `eyes/eval_who` (`pai_msgs::known::EVAL_WHO_SERVICE`), which
/// only `pai-vision-eval` asks.
pub fn ask_service(
    root: &Path,
    service: &'static str,
    source: &str,
    body: &Value,
    within: Duration,
) -> io::Result<Value> {
    ask_at(root, (service, WHO_TYPE), source, body, within, None)
}

fn ask_at(
    root: &Path,
    (service, type_name): (&'static str, &'static str),
    source: &str,
    body: &Value,
    within: Duration,
    keep: Option<&dyn Fn() -> bool>,
) -> io::Result<Value> {
    let deadline = Instant::now()
        .checked_add(within)
        .ok_or(io::ErrorKind::InvalidInput)?;
    let shared = client_for(root, service);
    let mut held = turn(&shared, deadline).ok_or(io::ErrorKind::TimedOut)?;
    let kept: &mut Kept = &mut held.kept;
    if kept.as_ref().is_none_or(|(from, _)| from != source) {
        // One reply socket a process: the old client's goes before a new
        // one is made.
        *kept = None;
        let bus = Bus::new(root)?;
        *kept = Some((
            source.to_owned(),
            Client::new_private(&bus, service, type_name, source)?,
        ));
    }
    let (_, client) = kept.as_mut().expect("made above");
    let left = deadline.saturating_duration_since(Instant::now());
    let answer = match keep {
        Some(keep) => client.call_while(&call_id(), body, left, keep),
        None => client.call(&call_id(), body, left),
    };
    // A client whose reply socket may be gone is made again next time.
    if answer.as_ref().is_err_and(|error| {
        !matches!(
            error.kind(),
            io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
        )
    }) {
        *kept = None;
    }
    answer
}

/// For tests of the parts that ask: a bus root of its own under `/tmp`, short
/// enough for a socket's whole path (103 bytes) even on a Mac, whose
/// temporary folder (`$TMPDIR`, under `/var/folders`) is too long for it;
/// removed by the caller.
#[cfg(any(test, feature = "test-seam"))]
pub fn test_root() -> PathBuf {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let root = Path::new("/tmp").join(format!(
        "w{}_{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&root);
    root
}

/// For tests of the parts that ask: eyes on the bus at `root` that take each
/// call as from `unit` run as root (the kernel's naming is a test's here),
/// answer the calls in turn with `answers`, and give back each call's body.
/// Bound before it returns, so an ask made then finds it; a call past the
/// answers, or none within 20 s, ends it.
#[cfg(any(test, feature = "test-seam"))]
pub fn fake_eyes(
    root: &Path,
    unit: &str,
    answers: Vec<Value>,
) -> std::thread::JoinHandle<Vec<Value>> {
    let mut answers = answers.into_iter();
    let calls = answers.len();
    fake_eyes_by(root, unit, calls, move |_| answers.next())
}

/// [`fake_eyes`] answering each of `calls` calls with what `answer` makes of
/// its body, as it comes (a test that looks at what the eyes would find);
/// `None` answers nothing, as eyes that hold a call and never reply.
#[cfg(any(test, feature = "test-seam"))]
pub fn fake_eyes_by(
    root: &Path,
    unit: &str,
    calls: usize,
    answer: impl FnMut(&Value) -> Option<Value> + Send + 'static,
) -> std::thread::JoinHandle<Vec<Value>> {
    fake_service_by(root, (WHO_SERVICE, WHO_TYPE), unit, calls, answer)
}

/// For tests of the parts that wait for who is known: eyes on the bus at
/// `root` serving `eyes/known` for as long as the process runs, each call
/// as from `unit` run as root, answering a first wait (`null`) at once and
/// every other one a heartbeat on (`SUBSCRIBE_HEARTBEAT`), always with
/// `known` and the next count.
#[cfg(any(test, feature = "test-seam"))]
pub fn fake_known_eyes(root: &Path, unit: &str, known: Value) {
    use pai_bus::service::{Caller, Server, Writer};
    let bus = Bus::new(root).expect("a test's bus");
    let listed: &'static str = Box::leak(unit.to_owned().into_boxed_str());
    let mut eyes = Server::bind_private_for_test(
        &bus,
        KNOWN_SERVICE,
        KNOWN_TYPE,
        "eyes",
        &[Writer::new(listed, "root")],
        Caller {
            pid: 1,
            uid: 0,
            unit: Some(unit.to_owned()),
        },
    )
    .expect("a test's eyes");
    std::thread::spawn(move || {
        let mut held: Vec<(pai_bus::service::Request, Instant)> = Vec::new();
        let mut rev = 0u64;
        loop {
            if let Ok(Some(call)) = eyes.recv(Duration::from_millis(20)) {
                let first = call.body[pai_msgs::known::KNOWN_WAIT].is_null();
                held.push((
                    call,
                    if first {
                        Instant::now()
                    } else {
                        Instant::now() + pai_msgs::known::SUBSCRIBE_HEARTBEAT
                    },
                ));
            }
            let now = Instant::now();
            let (due, waiting): (Vec<_>, Vec<_>) = held.drain(..).partition(|(_, at)| *at <= now);
            held = waiting;
            for (call, _) in due {
                rev += 1;
                let mut answer = known.clone();
                answer["rev"] = Value::from(rev);
                let _ = eyes.reply(call, Ok(answer));
            }
            eyes.forget_kept();
        }
    });
}

/// [`fake_eyes_by`] on `eyes/photo`, as the eyes take a photo in parts.
#[cfg(any(test, feature = "test-seam"))]
pub fn fake_photo_eyes_by(
    root: &Path,
    unit: &str,
    calls: usize,
    answer: impl FnMut(&Value) -> Option<Value> + Send + 'static,
) -> std::thread::JoinHandle<Vec<Value>> {
    fake_service_by(root, (PHOTO_SERVICE, PHOTO_TYPE), unit, calls, answer)
}

#[cfg(any(test, feature = "test-seam"))]
fn fake_service_by(
    root: &Path,
    (service, type_name): (&'static str, &'static str),
    unit: &str,
    calls: usize,
    mut answer: impl FnMut(&Value) -> Option<Value> + Send + 'static,
) -> std::thread::JoinHandle<Vec<Value>> {
    use pai_bus::service::{Caller, Server, Writer};
    let bus = Bus::new(root).expect("a test's bus");
    let listed: &'static str = Box::leak(unit.to_owned().into_boxed_str());
    let mut eyes = Server::bind_private_for_test(
        &bus,
        service,
        type_name,
        "eyes",
        &[Writer::new(listed, "root")],
        Caller {
            pid: 1,
            uid: 0,
            unit: Some(unit.to_owned()),
        },
    )
    .expect("a test's eyes");
    std::thread::spawn(move || {
        let (mut asked, mut held) = (Vec::new(), Vec::new());
        for _ in 0..calls {
            let Ok(Some(call)) = eyes.recv(Duration::from_secs(20)) else {
                break;
            };
            asked.push(call.body.clone());
            match answer(&call.body) {
                Some(said) => {
                    let _ = eyes.reply(call, Ok(said));
                }
                None => held.push(call),
            }
            eyes.forget_kept();
        }
        drop(held);
        asked
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_bus::service::{Caller, Server, Writer};
    use serde_json::json;

    /// The bus in a folder of its own, removed after.
    fn root(name: &str) -> PathBuf {
        // Under /tmp: a Mac's temporary folder is too long for a socket's path.
        let root = Path::new("/tmp").join(format!("who-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    /// An ask is the line as a call, answered as the eyes answer it; each
    /// call has its own id; no eyes is said at once.
    #[test]
    fn an_ask_is_the_line_as_a_call_and_each_has_its_own_id() {
        let at = root("ask");
        let bus = Bus::new(&at).unwrap();
        let started = std::time::Instant::now();
        assert_eq!(
            ask(&at, "voice", &json!({"list":true}), Duration::from_secs(1))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotConnected
        );
        assert!(started.elapsed() < Duration::from_millis(500));
        let mut eyes = Server::bind_private_for_test(
            &bus,
            WHO_SERVICE,
            WHO_TYPE,
            "eyes",
            &[Writer::new("pai-voice.service", "root")],
            Caller {
                pid: 1,
                uid: 0,
                unit: Some("pai-voice.service".into()),
            },
        )
        .unwrap();
        let mut ids = Vec::new();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..2 {
                    let call = eyes.recv(Duration::from_secs(2)).unwrap().unwrap();
                    ids.push(call.call_id.clone());
                    assert_eq!(call.body, json!({"list":true}));
                    eyes.reply(call, Ok(json!({"people":["Ada"]}))).unwrap();
                }
            });
            for _ in 0..2 {
                assert_eq!(
                    ask(&at, "voice", &json!({"list":true}), Duration::from_secs(2)).unwrap(),
                    json!({"people":["Ada"]})
                );
            }
        });
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1]);
        assert!(ids[0].starts_with(&format!("{}.", std::process::id())));
        drop(eyes);
        std::fs::remove_dir_all(at).unwrap();
    }

    /// Two threads of one process asking at once: the bus gives a process
    /// one reply socket for the service, so the second waits for the
    /// first's answer, then is answered itself; one past its own bound while
    /// it waits is `TimedOut`.
    #[test]
    fn threads_take_turns_on_the_process_client() {
        let at = root("turns");
        let bus = Bus::new(&at).unwrap();
        let mut eyes = Server::bind_private_for_test(
            &bus,
            WHO_SERVICE,
            WHO_TYPE,
            "eyes",
            &[Writer::new("pai-voice.service", "root")],
            Caller {
                pid: 1,
                uid: 0,
                unit: Some("pai-voice.service".into()),
            },
        )
        .unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                // The first call held 300 ms, then the second answered.
                for held in [300, 0] {
                    let call = eyes.recv(Duration::from_secs(3)).unwrap().unwrap();
                    std::thread::sleep(Duration::from_millis(held));
                    let said = call.body.clone();
                    eyes.reply(call, Ok(json!({ "said": said }))).unwrap();
                    eyes.forget_kept();
                }
            });
            let first = scope
                .spawn(|| ask(&at, "voice", &json!({"who":true}), Duration::from_secs(2)).unwrap());
            std::thread::sleep(Duration::from_millis(50));
            // Past its bound while the first is out.
            let started = std::time::Instant::now();
            assert_eq!(
                ask(
                    &at,
                    "voice",
                    &json!({"list":true}),
                    Duration::from_millis(100)
                )
                .unwrap_err()
                .kind(),
                io::ErrorKind::TimedOut
            );
            assert!(started.elapsed() < Duration::from_millis(250));
            let second = scope.spawn(|| {
                ask(&at, "voice", &json!({"list":true}), Duration::from_secs(2)).unwrap()
            });
            assert_eq!(first.join().unwrap(), json!({"said":{"who":true}}));
            assert_eq!(second.join().unwrap(), json!({"said":{"list":true}}));
        });
        drop(eyes);
        std::fs::remove_dir_all(at).unwrap();
    }

    /// A thread that asks again the moment it is answered (a wait kept on
    /// the eyes) does not keep another thread out: turns go in the order
    /// they were waited for.
    #[test]
    fn a_thread_asking_again_at_once_keeps_no_other_out() {
        let at = root("fair");
        let bus = Bus::new(&at).unwrap();
        let mut eyes = Server::bind_private_for_test(
            &bus,
            WHO_SERVICE,
            WHO_TYPE,
            "eyes",
            &[Writer::new("pai-voice.service", "root")],
            Caller {
                pid: 1,
                uid: 0,
                unit: Some("pai-voice.service".into()),
            },
        )
        .unwrap();
        let stop = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                // Each call answered after 50 ms, as a wait held to a change.
                while !stop.load(Ordering::Relaxed) {
                    let Ok(Some(call)) = eyes.recv(Duration::from_millis(200)) else {
                        continue;
                    };
                    std::thread::sleep(Duration::from_millis(50));
                    let said = call.body.clone();
                    eyes.reply(call, Ok(json!({ "said": said }))).unwrap();
                    eyes.forget_kept();
                }
            });
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    let _ = ask(
                        &at,
                        "voice",
                        &json!({"known_wait":null}),
                        Duration::from_secs(1),
                    );
                }
            });
            std::thread::sleep(Duration::from_millis(120));
            // One wait out and one to come at once: this ask is next.
            let started = std::time::Instant::now();
            assert_eq!(
                ask(
                    &at,
                    "voice",
                    &json!({"known":true}),
                    Duration::from_millis(400)
                )
                .unwrap(),
                json!({"said":{"known":true}})
            );
            assert!(
                started.elapsed() < Duration::from_millis(200),
                "{:?}",
                started.elapsed()
            );
            stop.store(true, Ordering::Relaxed);
        });
        drop(eyes);
        std::fs::remove_dir_all(at).unwrap();
    }

    /// The voice's ask on this machine, before (the who socket: connect, a
    /// line, its answer line, as the voice's `tools::exchange` does) and
    /// after (this module's call on the bus, its client kept); and a change
    /// of who is known heard, before (a line pushed on a kept subscription)
    /// and after (the answer to a waiting `known_wait`). Each against a
    /// server that answers at once, so only the transport is timed.
    /// `cargo test -p pai-ipc --lib eyes_who::tests::round_trip -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measure, not a check"]
    fn round_trip_before_and_after() {
        use std::io::{BufRead, BufReader, Write};
        const ASKS: usize = 300;
        fn spread(mut took: Vec<Duration>) -> String {
            took.sort();
            let at = |share: f64| took[((took.len() as f64 * share) as usize).min(took.len() - 1)];
            format!(
                "p50 {:?}, p95 {:?}, max {:?}",
                at(0.5),
                at(0.95),
                took[took.len() - 1]
            )
        }
        let at = root("measure");
        std::fs::create_dir_all(&at).unwrap();
        // Before, an ask: one connection, a line and its answer.
        let socket = at.join("who.sock");
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let eyes = std::thread::spawn(move || {
            for _ in 0..ASKS {
                let (stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                (&stream).write_all(b"{\"people\":[\"Ada\"]}\n").unwrap();
            }
            listener
        });
        let asked_before: Vec<Duration> = (0..ASKS)
            .map(|_| {
                let started = std::time::Instant::now();
                let mut stream = std::os::unix::net::UnixStream::connect(&socket).unwrap();
                stream.write_all(b"{\"list\":true}\n").unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                assert!(line.contains("Ada"));
                started.elapsed()
            })
            .collect();
        let listener = eyes.join().unwrap();
        // Before, a change heard: a line pushed on the kept subscription.
        let (sent, received) = std::sync::mpsc::channel::<std::time::Instant>();
        let pusher = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            for _ in 0..ASKS {
                std::thread::sleep(Duration::from_millis(2));
                sent.send(std::time::Instant::now()).unwrap();
                stream
                    .write_all(b"{\"name\":\"Ada\",\"names_rev\":0}\n")
                    .unwrap();
            }
        });
        let subscribed = std::os::unix::net::UnixStream::connect(&socket).unwrap();
        let mut reader = BufReader::new(subscribed);
        let heard_before: Vec<Duration> = (0..ASKS)
            .map(|_| {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                received.recv().unwrap().elapsed()
            })
            .collect();
        pusher.join().unwrap();
        // After: the bus's eyes/who, the voice's caller.
        let bus = Bus::new(&at).unwrap();
        let mut server = Server::bind_private_for_test(
            &bus,
            WHO_SERVICE,
            WHO_TYPE,
            "eyes",
            &[Writer::new("pai-voice.service", "root")],
            Caller {
                pid: 1,
                uid: 0,
                unit: Some("pai-voice.service".into()),
            },
        )
        .unwrap();
        // The waits' own service, eyes/known.
        let mut known = Server::bind_private_for_test(
            &bus,
            KNOWN_SERVICE,
            KNOWN_TYPE,
            "eyes",
            &[Writer::new("pai-voice.service", "root")],
            Caller {
                pid: 1,
                uid: 0,
                unit: Some("pai-voice.service".into()),
            },
        )
        .unwrap();
        let (sent, received) = std::sync::mpsc::channel::<std::time::Instant>();
        let (asked_after, heard_after) = std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..ASKS {
                    let call = server.recv(Duration::from_secs(2)).unwrap().unwrap();
                    server.reply(call, Ok(json!({"people":["Ada"]}))).unwrap();
                }
                // A wait held, then answered at a change.
                for _ in 0..ASKS {
                    let call = known.recv(Duration::from_secs(2)).unwrap().unwrap();
                    std::thread::sleep(Duration::from_millis(2));
                    sent.send(std::time::Instant::now()).unwrap();
                    known
                        .reply(call, Ok(json!({"name":"Ada","names_rev":0,"rev":1})))
                        .unwrap();
                    known.forget_kept();
                }
            });
            let asked: Vec<Duration> = (0..ASKS)
                .map(|_| {
                    let started = std::time::Instant::now();
                    let answer =
                        ask(&at, "voice", &json!({"list":true}), Duration::from_secs(2)).unwrap();
                    assert_eq!(answer["people"][0], "Ada");
                    started.elapsed()
                })
                .collect();
            let heard: Vec<Duration> = (0..ASKS)
                .map(|_| {
                    wait(&at, "voice", Some(1), Duration::from_secs(3)).unwrap();
                    received.recv().unwrap().elapsed()
                })
                .collect();
            (asked, heard)
        });
        eprintln!("the eyes' who, {ASKS} each, this machine, a server that answers at once:");
        eprintln!("  an ask, before (who.sock): {}", spread(asked_before));
        eprintln!("  an ask, after (eyes/who):  {}", spread(asked_after));
        eprintln!(
            "  a change heard, before (a subscription's line): {}",
            spread(heard_before)
        );
        eprintln!(
            "  a change heard, after (a known_wait answered on eyes/known): {}",
            spread(heard_after)
        );
        drop(server);
        drop(known);
        std::fs::remove_dir_all(at).unwrap();
    }
}
