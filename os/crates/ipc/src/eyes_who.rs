//! Asking the eyes' who service on the bus (`eyes/who`, a private service:
//! `pai_msgs::known::WHO_SERVICE`; `docs/eyes.md`, "Who may ask"; #10152),
//! in place of a line on their who socket: the same line, as JSON, is the
//! call's body, and the eyes' answer is the reply's, as the socket's was.
//! The eyes take each ask only from the parts that ask it, by the unit and
//! uid the kernel names for the call, never from anything it says.
//!
//! Each thread keeps one client for a bus root and a source, made at its
//! first ask (its reply socket on the bus stays until the thread ends), so
//! an ask costs a datagram each way. Each call has an id of its own, never
//! another's in this process or another: the eyes keep no answer for a
//! retry, so none is ever given back to another call.
use pai_bus::{Bus, service::Client};
use pai_msgs::known::{WHO_SERVICE, WHO_TYPE};
use serde_json::Value;
use std::{
    cell::RefCell,
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

thread_local! {
    static CLIENT: RefCell<Option<(PathBuf, String, Client)>> = const { RefCell::new(None) };
}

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
/// the socket.
pub fn ask(root: &Path, source: &str, body: &Value, within: Duration) -> io::Result<Value> {
    CLIENT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if !kept
            .as_ref()
            .is_some_and(|(at, from, _)| at == root && from == source)
        {
            let bus = Bus::new(root)?;
            *kept = Some((
                root.to_path_buf(),
                source.to_owned(),
                Client::new_private(&bus, WHO_SERVICE, WHO_TYPE, source)?,
            ));
        }
        let (_, _, client) = kept.as_mut().expect("made above");
        let answer = client.call(&call_id(), body, within);
        // A client whose reply socket may be gone is made again next time.
        if answer
            .as_ref()
            .is_err_and(|error| error.kind() != io::ErrorKind::TimedOut)
        {
            *kept = None;
        }
        answer
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pai_bus::service::{Caller, Server, Writer};
    use serde_json::json;

    /// The bus in a folder of its own, removed after.
    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("who-{name}-{}", std::process::id()));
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
        let (sent, received) = std::sync::mpsc::channel::<std::time::Instant>();
        let (asked_after, heard_after) = std::thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..ASKS {
                    let call = server.recv(Duration::from_secs(2)).unwrap().unwrap();
                    server.reply(call, Ok(json!({"people":["Ada"]}))).unwrap();
                }
                // A wait held, then answered at a change.
                for _ in 0..ASKS {
                    let call = server.recv(Duration::from_secs(2)).unwrap().unwrap();
                    std::thread::sleep(Duration::from_millis(2));
                    sent.send(std::time::Instant::now()).unwrap();
                    server
                        .reply(call, Ok(json!({"name":"Ada","names_rev":0,"rev":1})))
                        .unwrap();
                    server.forget_kept();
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
                    ask(
                        &at,
                        "voice",
                        &pai_msgs::known::known_wait(Some(1)),
                        Duration::from_secs(3),
                    )
                    .unwrap();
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
            "  a change heard, after (a known_wait answered): {}",
            spread(heard_after)
        );
        drop(server);
        std::fs::remove_dir_all(at).unwrap();
    }
}
