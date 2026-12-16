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
