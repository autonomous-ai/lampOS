use super::*;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};
const NAME: &str = "memory/recall";
const TY: &str = "pai_msgs/Recall";
const UNIT: &str = "pai-voice.service";
const ALLOWED: &[Writer] = &[Writer::new(UNIT, "root")];
const WAIT: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::ZERO;
struct Root(Bus);
impl Root {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        Self(
            Bus::new(format!(
                "/tmp/svc-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ))
            .unwrap(),
        )
    }
    fn server(&self, private: bool) -> Server {
        let bind = if private {
            Server::bind_private_for_test
        } else {
            Server::bind_for_test
        };
        bind(
            &self.0,
            NAME,
            TY,
            "memory",
            ALLOWED,
            Caller {
                uid: 0,
                pid: 1,
                unit: Some(UNIT.into()),
            },
        )
        .unwrap()
    }
    fn client(&self, private: bool) -> Client {
        let open = if private {
            Client::new_private
        } else {
            Client::new
        };
        open(&self.0, NAME, TY, "voice").unwrap()
    }
    fn watch(&self, topic: &str) -> Subscriber {
        self.0
            .subscribe(&format!("{NAME}/{topic}"), "watch")
            .unwrap()
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.root());
    }
}
fn call(mut client: Client, id: &'static str) -> thread::JoinHandle<io::Result<Value>> {
    thread::spawn(move || client.call(id, &json!("secret"), WAIT))
}
#[test]
fn a_recorder_is_not_a_server_and_a_second_server_cannot_replace_the_first() {
    let root = Root::new();
    let mut recorder = root.watch("request");
    let mut client = root.client(false);
    let start = Instant::now();
    assert_eq!(
        client.call("id", &Value::Null, WAIT).unwrap_err().kind(),
        E::NotConnected
    );
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(recorder.recv(POLL).unwrap().is_none());
    let server = root.server(false);
    assert_eq!(
        Server::bind(&root.0, NAME, TY, "second", ALLOWED)
            .err()
            .unwrap()
            .kind(),
        E::AddrInUse
    );
    drop(server);
    let _again = root.server(false);
}

#[test]
fn expired_in_the_queue_even_without_the_topic_grace() {
    let root = Root::new();
    let mut server = root.server(false);
    let mut client = root.client(false);
    let mut recorder = root.watch("request");
    assert_eq!(
        client
            .call("a", &Value::Null, Duration::from_millis(20))
            .unwrap_err()
            .kind(),
        E::TimedOut
    );
    assert!(server.recv(POLL).unwrap().is_none());
    assert_eq!(server.requests.malformed(), 0);
    assert!(recorder.recv(POLL).unwrap().is_some() || recorder.expired() > 0);
}

#[test]
fn queue_full_has_three_retries_and_a_deadline() {
    let mut n = 0;
    let mut attempt = || {
        n += 1;
        Err(io::Error::from(E::WouldBlock))
    };
    assert_eq!(
        retry(Instant::now(), &mut attempt).unwrap_err().kind(),
        E::TimedOut
    );
    assert_eq!(
        retry(Instant::now() + WAIT, &mut attempt)
            .unwrap_err()
            .kind(),
        E::WouldBlock
    );
    assert_eq!(n, 4);
    let mut count = 0;
    retry(Instant::now() + WAIT, || {
        count += 1;
        if count == 1 {
            Err(E::WouldBlock.into())
        } else {
            Ok(1)
        }
    })
    .unwrap();
    assert_eq!(count, 2);
}

#[test]
fn ordinary_calls_are_observable_and_replays_follow_the_new_address() {
    let root = Root::new();
    let mut server = root.server(false);
    let mut requests = root.watch("request");
    let mut replies = root.watch("reply");
    let mut client = root.client(false);
    thread::scope(|s| {
        let task = s.spawn(|| {
            for _ in 0..2 {
                assert_eq!(
                    client.call("id", &json!(123), WAIT).unwrap(),
                    json!("result")
                )
            }
        });
        let req = server.recv(WAIT).unwrap().unwrap();
        assert_eq!(req.caller.unit.as_deref(), Some(UNIT));
        assert_eq!(req.body, json!(123));
        assert_eq!(req.call_id, "id");
        assert_eq!(requests.recv(WAIT).unwrap().unwrap().header, req.header);
        server.reply(req, Ok(json!("result"))).unwrap();
        assert!(server.recv(WAIT).unwrap().is_none());
        task.join().unwrap();
    });
    for seq in [1, 2] {
        let r = replies.recv(WAIT).unwrap().unwrap().json().unwrap();
        assert_eq!(
            r["to"],
            json!({"source":"voice","boot":client.requests.boot(),"seq":seq})
        );
    }
    let retry = call(root.client(false), "id");
    assert!(server.recv(WAIT).unwrap().is_none());
    assert_eq!(retry.join().unwrap().unwrap(), json!("result"));
}

#[test]
fn private_traffic_only_leaves_a_content_free_receipt() {
    let root = Root::new();
    let mut early = root.watch("request");
    let mut server = root.server(true);
    let mode = fs::metadata(root.0.root().join(NAME).join("request/subs"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o750);
    assert!(root.0.subscribe("memory/recall/request", "late").is_err());
    let mut replies = root.watch("reply");
    let mut receipts = root.watch("done");
    let mut other = root.client(true);
    assert_eq!(
        root.client(false)
            .call("wrong", &Value::Null, WAIT)
            .unwrap_err()
            .kind(),
        E::PermissionDenied
    );
    for ok in [true, false] {
        let task = call(root.client(true), if ok { "id1" } else { "id2" });
        let req = server.recv(WAIT).unwrap().unwrap();
        assert_eq!(req.body, json!("secret"));
        server
            .reply(
                req,
                if ok {
                    Ok(json!("secret answer"))
                } else {
                    Err("secret error".into())
                },
            )
            .unwrap();
        let answer = task.join().unwrap();
        if ok {
            assert_eq!(answer.unwrap(), json!("secret answer"))
        } else {
            assert_eq!(answer.unwrap_err().to_string(), "secret error")
        }
        let receipt = receipts.recv(WAIT).unwrap().unwrap().json().unwrap();
        assert_eq!(receipt["unit"], UNIT);
        assert_eq!(receipt["service"], NAME);
        assert_eq!(receipt["status"], if ok { "ok" } else { "error" });
        assert!(!receipt.to_string().contains("secret"));
        assert!(receipt["request_bytes"].as_u64().unwrap() > 0);
        assert!(receipt["reply_bytes"].as_u64().unwrap() > 0);
        assert!(receipt["elapsed_us"].is_number());
    }
    for watch in [&mut early, &mut replies, &mut other.replies] {
        assert!(watch.recv(POLL).unwrap().is_none())
    }
}

#[test]
fn forget_invalidates_completed_and_in_flight_recall() {
    let root = Root::new();
    let mut server = root.server(true);
    let first = call(root.client(true), "old");
    let req = server.recv(WAIT).unwrap().unwrap();
    server.reply(req, Ok(json!(1))).unwrap();
    assert_eq!(first.join().unwrap().unwrap(), json!(1));
    let mut client = root.client(true);
    let pending =
        thread::spawn(move || client.call("held", &Value::Null, Duration::from_millis(300)));
    let req = server.recv(WAIT).unwrap().unwrap();
    server.clear_replies();
    assert!(server.reply(req, Ok(json!(1))).is_err());
    let retry = call(root.client(true), "old");
    let req = server.recv(WAIT).unwrap().unwrap();
    server.reply(req, Ok(Value::Null)).unwrap();
    assert_eq!(retry.join().unwrap().unwrap(), Value::Null);
    assert_eq!(pending.join().unwrap().unwrap_err().kind(), E::TimedOut);
}

#[test]
fn only_the_allowed_unit_as_its_user_can_take_a_kept_answer() {
    let root = Root::new();
    let mut server = root.server(true);
    let first = call(root.client(true), "id");
    let req = server.recv(WAIT).unwrap().unwrap();
    let duplicate = call(root.client(true), "id");
    assert!(server.recv(WAIT).unwrap().is_none());
    server.reply(req, Ok(json!(42))).unwrap();
    for task in [first, duplicate] {
        assert_eq!(task.join().unwrap().unwrap(), json!(42))
    }
    for (uid, unit) in [(1, Some(UNIT)), (0, Some("other.service")), (0, None)] {
        server.fixture = Some(Caller {
            uid,
            pid: 1,
            unit: unit.map(String::from),
        });
        let denied = call(root.client(true), "id");
        assert!(server.recv(WAIT).unwrap().is_none());
        assert_eq!(
            denied.join().unwrap().unwrap_err().kind(),
            E::PermissionDenied
        );
    }
}

/// A wait answered later stays valid while the saved answers go: no retry
/// is answered from them (`forget_kept`), unlike `clear_replies`.
#[test]
fn forgetting_kept_answers_keeps_a_waiting_call() {
    let root = Root::new();
    let mut server = root.server(true);
    let first = call(root.client(true), "old");
    let req = server.recv(WAIT).unwrap().unwrap();
    server.reply(req, Ok(json!(1))).unwrap();
    assert_eq!(first.join().unwrap().unwrap(), json!(1));
    let waiting = call(root.client(true), "wait");
    let held = server.recv(WAIT).unwrap().unwrap();
    server.forget_kept();
    // The same id again is a new call, not the kept answer.
    let retry = call(root.client(true), "old");
    let again = server.recv(WAIT).unwrap().unwrap();
    server.reply(again, Ok(json!(2))).unwrap();
    assert_eq!(retry.join().unwrap().unwrap(), json!(2));
    // The held call is still answered.
    server.reply(held, Ok(json!(3))).unwrap();
    assert_eq!(waiting.join().unwrap().unwrap(), json!(3));
}

/// Root by hand (`Writer::by_hand`) is an asker only where the list names
/// it, and only as root; a unit's caller is never taken for it.
#[test]
fn root_by_hand_asks_only_where_listed() {
    let root = Root::new();
    let by_hand = |uid| Caller {
        uid,
        pid: 1,
        unit: Some(TEST_BY_HAND.into()),
    };
    let listed = [Writer::new(UNIT, "root"), Writer::by_hand()];
    let mut server =
        Server::bind_private_for_test(&root.0, NAME, TY, "memory", &listed, by_hand(0)).unwrap();
    let asked = call(root.client(true), "hand");
    let req = server.recv(WAIT).unwrap().unwrap();
    assert_eq!(req.caller.unit.as_deref(), Some(TEST_BY_HAND));
    server.reply(req, Ok(json!("taken"))).unwrap();
    assert_eq!(asked.join().unwrap().unwrap(), json!("taken"));
    // Not root: refused.
    server.fixture = Some(by_hand(1000));
    let denied = call(root.client(true), "hand2");
    assert!(server.recv(WAIT).unwrap().is_none());
    assert_eq!(
        denied.join().unwrap().unwrap_err().kind(),
        E::PermissionDenied
    );
    drop(server);
    // Not listed: refused.
    let mut server = root.server(true);
    server.fixture = Some(by_hand(0));
    let denied = call(root.client(true), "hand3");
    assert!(server.recv(WAIT).unwrap().is_none());
    assert_eq!(
        denied.join().unwrap().unwrap_err().kind(),
        E::PermissionDenied
    );
    // A unit's caller by the sentinel's own name is no unit's.
    assert!(!crate::caller::is_unit_as(
        Some(&Caller {
            uid: 0,
            pid: 1,
            unit: Some(crate::writers::BY_HAND.into()),
        }),
        Some(0),
        UNIT
    ));
}

#[test]
fn a_lost_reply_is_replayed_without_a_second_write() {
    let root = Root::new();
    let mut server = root.server(true);
    let mut client = root.client(true);
    let task = thread::spawn(move || client.call("lost", &Value::Null, Duration::from_millis(250)));
    let req = server.recv(WAIT).unwrap().unwrap();
    assert_eq!(task.join().unwrap().unwrap_err().kind(), E::TimedOut);
    // The first client has closed its socket before the work finishes.
    let _ = server.reply(req, Ok(json!(42)));
    let retry = call(root.client(true), "lost");
    assert!(server.recv(WAIT).unwrap().is_none());
    assert_eq!(retry.join().unwrap().unwrap(), json!(42));
}

#[test]
fn oversized_request_never_reaches_the_server_and_production_fails_closed() {
    let root = Root::new();
    let mut server = Server::bind(&root.0, NAME, TY, "memory", ALLOWED).unwrap();
    let mut client = root.client(false);
    assert_eq!(
        client
            .call("large", &json!("x".repeat(crate::MOST_BYTES)), WAIT)
            .unwrap_err()
            .kind(),
        E::InvalidInput
    );
    assert!(server.recv(POLL).unwrap().is_none());
    let task = call(client, "no-unit");
    assert!(server.recv(WAIT).unwrap().is_none());
    assert_eq!(
        task.join().unwrap().unwrap_err().kind(),
        E::PermissionDenied
    );
}

#[test]
fn only_discoverable_service_pairs_are_declared() {
    let root = Root::new();
    for (name, ty) in [
        ("ping", "pai_msgs/Ping"),
        ("demo/ping", "other/Ping"),
        ("demo/ping", "pai_msgs/other/Ping"),
    ] {
        assert_eq!(
            Server::bind(&root.0, name, ty, "server", ALLOWED)
                .err()
                .unwrap()
                .kind(),
            E::InvalidInput
        );
        assert_eq!(
            Client::new(&root.0, name, ty, "client")
                .err()
                .unwrap()
                .kind(),
            E::InvalidInput
        );
        assert!(!root.0.root().join(name).exists());
    }
    let name = "voice/say/goal";
    let ty = "pai_msgs/SayGoal";
    let _server = Server::bind_private(&root.0, name, ty, "server", ALLOWED).unwrap();
    let _client = Client::new_private(&root.0, name, ty, "client").unwrap();
    for (topic, suffix) in [("request", "Request"), ("reply", "Reply")] {
        assert_eq!(
            root.0.declaration(&format!("{name}/{topic}")).unwrap(),
            Some(Declaration::new(&format!("{ty}{suffix}"), 1, Kind::Event))
        );
    }
}

#[test]
fn legacy_private_service_stems_share_the_native_declarations() {
    let legacy = "lamp_msgs/Recall";
    for (server, client) in [(legacy, TY), (TY, legacy)] {
        let root = Root::new();
        let client = Client::new_private(&root.0, NAME, client, "voice").unwrap();
        let mut server = Server::bind_private_for_test(
            &root.0,
            NAME,
            server,
            "memory",
            ALLOWED,
            Caller {
                uid: 0,
                pid: 1,
                unit: Some(UNIT.into()),
            },
        )
        .unwrap();
        let task = call(client, "mixed");
        let req = server.recv(WAIT).unwrap().unwrap();
        server.reply(req, Ok(json!("answer"))).unwrap();
        assert_eq!(task.join().unwrap().unwrap(), json!("answer"));
        for (topic, ty) in [
            ("request", "pai_msgs/RecallRequest"),
            ("reply", "pai_msgs/RecallReply"),
            ("done", "pai_msgs/ServiceDone"),
        ] {
            assert_eq!(
                root.0.declaration(&format!("{NAME}/{topic}")).unwrap(),
                Some(Declaration::new(ty, 1, Kind::Event))
            );
        }
    }
}

fn frame(bytes: usize) -> Vec<u8> {
    (0..bytes).map(|i| (i % 251) as u8).collect()
}

#[test]
fn a_private_call_carries_attachments_both_ways_and_the_receipt_none_of_them() {
    let root = Root::new();
    let mut server = root.server(true);
    let mut receipts = root.watch("done");
    let mut client = root.client(true);
    let (ask, answer) = (frame(245_760), frame(53_760));
    thread::scope(|s| {
        let task = s.spawn(|| {
            client
                .call_attached("look", &json!({"op":"faces"}), Some(&ask), 60_000, WAIT)
                .unwrap()
        });
        let mut req = server.recv(WAIT).unwrap().unwrap();
        assert_eq!(req.body, json!({"op":"faces"}));
        // Over what the handler takes: refused, and taken only once.
        assert_eq!(req.attachment(1000).unwrap_err().kind(), E::InvalidData);
        assert_eq!(req.attachment(1 << 20).unwrap(), None);
        server
            .reply_attached(req, Ok(json!({"ok":true})), Some(&answer))
            .unwrap();
        let (body, bytes) = task.join().unwrap();
        assert_eq!((body, bytes.unwrap()), (json!({"ok":true}), answer.clone()));
    });
    let receipt = receipts.recv(WAIT).unwrap().unwrap().json().unwrap();
    assert_eq!(receipt["status"], "ok");
    assert!(receipt["reply_bytes"].as_u64().unwrap() < 1000);
    // A request with no attachment has none, and a refusal carries none.
    let task =
        thread::spawn(move || client.call_attached("plain", &Value::Null, None, 60_000, WAIT));
    let mut req = server.recv(WAIT).unwrap().unwrap();
    assert_eq!(req.attachment(1 << 20).unwrap(), None);
    server
        .reply_attached(req, Err("busy".into()), Some(&[1, 2, 3]))
        .unwrap();
    assert_eq!(task.join().unwrap().unwrap_err().to_string(), "busy");
}

#[test]
fn an_attachment_is_never_kept_for_a_retry_and_never_goes_public() {
    let root = Root::new();
    let mut server = root.server(true);
    let first = thread::spawn({
        let mut client = root.client(true);
        move || client.call_attached("id", &Value::Null, Some(b"in"), 100, WAIT)
    });
    let req = server.recv(WAIT).unwrap().unwrap();
    server
        .reply_attached(req, Ok(json!(1)), Some(b"out"))
        .unwrap();
    assert_eq!(
        first.join().unwrap().unwrap(),
        (json!(1), Some(b"out".to_vec()))
    );
    let retry = call(root.client(true), "id");
    assert!(server.recv(WAIT).unwrap().is_none());
    assert_eq!(
        retry.join().unwrap().unwrap_err().to_string(),
        "attachment not kept"
    );
    // A public call can't carry one either way.
    let public = Root::new();
    let mut server = public.server(false);
    let mut client = public.client(false);
    assert_eq!(
        client
            .call_attached("x", &Value::Null, Some(b"in"), 100, WAIT)
            .unwrap_err()
            .kind(),
        E::InvalidInput
    );
    let task = call(client, "y");
    let req = server.recv(WAIT).unwrap().unwrap();
    assert_eq!(
        server
            .reply_attached(req, Ok(Value::Null), Some(b"out"))
            .unwrap_err()
            .kind(),
        E::InvalidInput
    );
    drop(task);
}

#[test]
fn a_late_reply_is_passed_over_and_its_file_closed_never_waited_for() {
    let root = Root::new();
    let mut server = root.server(true);
    let mut client = root.client(true);
    let (client, late) = thread::scope(|s| {
        let task = s.spawn(move || {
            let late = client.call_attached(
                "slow",
                &Value::Null,
                Some(b"a"),
                100,
                Duration::from_millis(50),
            );
            (client, late)
        });
        let req = server.recv(WAIT).unwrap().unwrap();
        let (client, late) = task.join().unwrap();
        // Answered after the caller stopped waiting: it is in the caller's
        // queue, never taken for the next call's answer.
        server
            .reply_attached(req, Ok(json!("old")), Some(b"old"))
            .unwrap();
        (client, late)
    });
    assert_eq!(late.unwrap_err().kind(), E::TimedOut);
    let mut client = client;
    let task =
        thread::spawn(move || client.call_attached("next", &Value::Null, Some(b"b"), 100, WAIT));
    let req = server.recv(WAIT).unwrap().unwrap();
    server
        .reply_attached(req, Ok(json!("new")), Some(b"new"))
        .unwrap();
    assert_eq!(
        task.join().unwrap().unwrap(),
        (json!("new"), Some(b"new".to_vec()))
    );
}

#[test]
fn a_caller_takes_replies_only_from_the_server_it_names() {
    use std::sync::{Arc, atomic::AtomicBool};
    const SERVER: &[Writer] = &[Writer::new("pai-npu.service", "root")];
    let root = Root::new();
    let mut server = root.server(true);
    let named_right = Arc::new(AtomicBool::new(false));
    let right = named_right.clone();
    let namer: crate::Namer = Box::new(move |_| {
        Some(Caller {
            uid: 0,
            pid: 1,
            unit: Some(if right.load(Ordering::Relaxed) {
                "pai-npu.service".into()
            } else {
                "pai-skills.service".into()
            }),
        })
    });
    let mut client =
        Client::new_private_from_naming(&root.0, NAME, TY, "voice", SERVER, namer).unwrap();
    let (client, refused) = thread::scope(|s| {
        let task = s.spawn(move || {
            let refused = client.call("a", &Value::Null, Duration::from_millis(300));
            (client, refused)
        });
        let req = server.recv(WAIT).unwrap().unwrap();
        server.reply(req, Ok(json!("forged"))).unwrap();
        task.join().unwrap()
    });
    assert_eq!(refused.unwrap_err().kind(), E::TimedOut);
    assert_eq!(client.refused(), 1);
    named_right.store(true, Ordering::Relaxed);
    let mut client = client;
    let task = thread::spawn(move || client.call("b", &Value::Null, WAIT));
    let req = server.recv(WAIT).unwrap().unwrap();
    server.reply(req, Ok(json!("real"))).unwrap();
    assert_eq!(task.join().unwrap().unwrap(), json!("real"));
}

/// A caller that names its servers sends only to a service socket one of
/// their users owns. The bus root is the bus group's to write, so another
/// program of the group could make the request folder on a fresh bus and
/// bind first: that squatter (here this test's uid, the server named being
/// root's) is sent nothing, its attachment least of all, and the call is
/// `PermissionDenied`. A caller whose server owns the socket (a test names
/// its own) is sent to as before.
#[test]
fn a_caller_naming_its_server_never_sends_to_a_squatters_socket() {
    if rustix::process::geteuid().as_raw() == 0 {
        // The squatter must be another uid than the server named.
        return;
    }
    const SERVER: &[Writer] = &[Writer::new("pai-npu.service", "root")];
    let root = Root::new();
    let mut squatter = root.server(true);
    let mut client = Client::new_private_from(&root.0, NAME, TY, "eyes", SERVER).unwrap();
    let error = client
        .call_attached(
            "a",
            &json!({"op":"faces"}),
            Some(&frame(4096)),
            1 << 20,
            WAIT,
        )
        .unwrap_err();
    assert_eq!(error.kind(), E::PermissionDenied, "{error}");
    assert!(error.to_string().contains("not its server's"), "{error}");
    assert!(squatter.recv(Duration::from_millis(100)).unwrap().is_none());
    let namer: crate::Namer = Box::new(|_| {
        Some(Caller {
            uid: 0,
            pid: 1,
            unit: Some("pai-npu.service".into()),
        })
    });
    let mut client =
        Client::new_private_from_naming(&root.0, NAME, TY, "eyes", SERVER, namer).unwrap();
    let task = thread::spawn(move || client.call("b", &Value::Null, WAIT));
    let req = squatter.recv(WAIT).unwrap().unwrap();
    squatter.reply(req, Ok(json!("sent"))).unwrap();
    assert_eq!(task.join().unwrap().unwrap(), json!("sent"));
}

/// p50, p95 and the most of `times`, in ms.
fn spread(times: &mut [Duration]) -> (f64, f64, f64) {
    times.sort();
    let at = |share: f64| {
        let rank = ((share * times.len() as f64).ceil() as usize).clamp(1, times.len());
        times[rank - 1].as_secs_f64() * 1000.0
    };
    (at(0.50), at(0.95), at(1.0))
}

/// The bus's bench for a look's NPU ask (#10152): the round trip of a
/// 245,760-byte ask answered with 53,760 bytes, as faces.sock carried it
/// (a stream connection per ask: a line, then the bytes, each way) and as a
/// private call with attachments carries it, the server answering at once.
/// `cargo test -p pai-bus --release -- --ignored a_looks_round_trip --nocapture`
#[test]
#[ignore = "a bench: run by hand, in release"]
fn a_looks_round_trip_on_a_stream_and_on_a_private_call() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    const ROUNDS: usize = 2_000;
    let (ask, answer) = (frame(245_760), frame(53_760));
    let root = Root::new();
    fs::create_dir_all(root.0.root()).unwrap();
    // The stream, as faces.sock: one connection per ask.
    let path = root.0.root().join("faces.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let served = answer.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut bytes = vec![0u8; 245_760];
            reader.read_exact(&mut bytes).unwrap();
            let mut writer = &stream;
            writeln!(writer, "{{\"ok\":true,\"bytes\":{}}}", served.len()).unwrap();
            writer.write_all(&served).unwrap();
        }
    });
    let mut stream_times = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let began = Instant::now();
        let stream = UnixStream::connect(&path).unwrap();
        let mut writer = &stream;
        writeln!(writer, "{{\"op\":\"faces\",\"bytes\":245760}}").unwrap();
        writer.write_all(&ask).unwrap();
        let mut reader = BufReader::new(&stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let mut bytes = vec![0u8; 53_760];
        reader.read_exact(&mut bytes).unwrap();
        stream_times.push(began.elapsed());
        assert_eq!(bytes, answer);
    }
    // The bus: a private call, its ask and answer as attachments.
    let mut server = root.server(true);
    let served = answer.clone();
    thread::spawn(move || {
        while let Ok(request) = server.recv(Duration::from_secs(5)) {
            let Some(mut request) = request else { break };
            // An ask with its picture is answered with bytes; one without,
            // with none: the call alone.
            let attached = request.attachment(1 << 20).unwrap();
            if let Some(bytes) = &attached {
                assert_eq!(bytes.len(), 245_760);
            }
            let reply = attached.as_ref().map(|_| served.as_slice());
            server
                .reply_attached(request, Ok(json!({"ok":true})), reply)
                .unwrap();
            server.clear_replies();
        }
    });
    let mut client = root.client(true);
    let mut bus_times = Vec::with_capacity(ROUNDS);
    for round in 0..ROUNDS {
        let began = Instant::now();
        let (_, bytes) = client
            .call_attached(
                &round.to_string(),
                &json!({"op":"faces"}),
                Some(&ask),
                1 << 20,
                WAIT,
            )
            .unwrap();
        bus_times.push(began.elapsed());
        assert_eq!(bytes.unwrap(), answer);
    }
    // The same call with nothing attached: what the call costs alone.
    let mut call_times = Vec::with_capacity(ROUNDS);
    for round in 0..ROUNDS {
        let began = Instant::now();
        let (_, bytes) = client
            .call_attached(
                &format!("plain-{round}"),
                &json!({"op":"faces"}),
                None,
                1 << 20,
                WAIT,
            )
            .unwrap();
        call_times.push(began.elapsed());
        assert!(bytes.is_none());
    }
    // The two memory files alone, made, sealed and read: what attaching
    // costs apart from the call.
    let mut file_times = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let began = Instant::now();
        for bytes in [&ask, &answer] {
            let file = crate::attach::sealed(bytes).unwrap();
            let read = crate::attach::read(&file, bytes.len(), 1 << 20).unwrap();
            assert_eq!(read.len(), bytes.len());
        }
        file_times.push(began.elapsed());
    }
    let (s50, s95, smax) = spread(&mut stream_times);
    let (b50, b95, bmax) = spread(&mut bus_times);
    let (c50, c95, cmax) = spread(&mut call_times);
    let (f50, f95, fmax) = spread(&mut file_times);
    println!(
        "look round trip, {ROUNDS} asks of 245760 bytes, answers of 53760: stream (faces.sock) p50 {s50:.3} ms p95 {s95:.3} ms max {smax:.3} ms; bus call with attachments p50 {b50:.3} ms p95 {b95:.3} ms max {bmax:.3} ms"
    );
    println!(
        "  of which: the call with nothing attached p50 {c50:.3} ms p95 {c95:.3} ms max {cmax:.3} ms; the two files alone, made, sealed and read, p50 {f50:.3} ms p95 {f95:.3} ms max {fmax:.3} ms"
    );
}

/// The guess is never built for Linux, where the kernel names every caller
/// and every product runs: a Linux test build that had it fails to compile.
#[cfg(target_os = "linux")]
const _: () = assert!(!GUESSES_SAME_USER_CALLERS);

/// A private service listing `Writer::same_user` takes a call from a process
/// of its own user, with no unit (on Linux as the kernel names it; off Linux
/// as its reply socket names it, `GUESSES_SAME_USER_CALLERS`). One listing
/// only units refuses the same call, there and here.
#[test]
fn a_same_user_service_takes_its_own_users_call_and_no_other_does() {
    let root = Root::new();
    let mut server =
        Server::bind_private(&root.0, NAME, TY, "memory", &[Writer::same_user()]).unwrap();
    let task = call(root.client(true), "mine");
    let req = server.recv(WAIT).unwrap().unwrap();
    assert_eq!(req.caller.uid, rustix::process::geteuid().as_raw());
    assert_eq!(req.body, json!("secret"));
    server.reply(req, Ok(json!("answered"))).unwrap();
    assert_eq!(task.join().unwrap().unwrap(), json!("answered"));
    drop(server);
    let root = Root::new();
    let mut server = Server::bind_private(&root.0, NAME, TY, "memory", ALLOWED).unwrap();
    let task = call(root.client(true), "theirs");
    assert!(server.recv(WAIT).unwrap().is_none());
    // Refused on Linux (`not allowed`); off Linux, no caller named, never
    // answered.
    assert!(task.join().unwrap().is_err());
}
