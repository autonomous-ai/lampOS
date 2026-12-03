//! control.sock receipts use a real isolated bus and the real WebSocket door.
use super::*;
use crate::protocol::{Error, ErrorCode, StateKind};
use crate::session::{Pending, Reply};
use lamp_bus::{Bus, Subscriber};
use lamp_msgs::{ActionDone, ActionOutcome, ActionReason};
use std::collections::VecDeque;
use std::os::unix::fs::MetadataExt as _;

const PRIVATE: &str = "private-person-and-skill-input";
type Socket = tokio_tungstenite::WebSocketStream<tokio::net::UnixStream>;

struct Allowed;
impl crate::runs::SkillYes for Allowed {
    fn grants(&self, _: &str) -> Result<BTreeSet<Grant>, String> {
        Ok([Grant::Speak, Grant::Skills].into())
    }
}

#[derive(Default)]
struct FakeParts(VecDeque<Pending>);
impl Parts for FakeParts {
    fn act(&mut self, _: &str, _: u64, op: &Op, _: u64) -> Result<Value, Error> {
        if matches!(op, Op::Say { text, .. } if text == PRIVATE) {
            Err(Error::new(ErrorCode::Refused, PRIVATE))
        } else {
            Ok(json!({"private_result": PRIVATE}))
        }
    }

    fn state(&self, _: StateKind) -> Value {
        json!({"private_state": PRIVATE})
    }

    fn stop(&mut self, _: &str, _: u64) {}

    fn reply(&mut self, client: &str, re: u64, op: &Op, now: u64) -> Result<Reply, Error> {
        match self.0.pop_front() {
            Some(later) => Ok(Reply::Later(later)),
            None => self.act(client, re, op, now).map(Reply::Now),
        }
    }
}

struct Fixture {
    root: PathBuf,
    shared: Arc<Shared>,
    subscriber: Subscriber,
    serving: tokio::task::JoinHandle<()>,
}

impl Fixture {
    fn new(parts: FakeParts, enabled: bool) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = PathBuf::from("/tmp").join(format!(
            "c9145-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir_all(&root).unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let subscriber = bus
            .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
            .unwrap();
        let door = Door::new(
            "test",
            "Lamp",
            [0; 32],
            crate::pairing::Clients::default(),
            None,
        )
        .with_rates_off()
        .with_push_folder(root.join("skills"))
        .with_app_push(root.join("apps"), true);
        let shared = Shared::new(door, Box::new(parts), String::new());
        let reporter = if enabled {
            Reporter::new(&bus, ActionServer::Control).unwrap()
        } else {
            Reporter::default()
        };
        assert!(shared.set_action_reporter(reporter));
        assert!(
            !shared.set_action_reporter(Reporter::default()),
            "chosen only once"
        );
        shared.set_skill_yes(Arc::new(Allowed));
        let listener = UnixListener::bind(root.join("control.sock")).unwrap();
        let uid = std::fs::metadata(&root).unwrap().uid();
        let serving = tokio::spawn(serve_run(listener, uid, "test".into(), shared.clone()));
        Self {
            root,
            shared,
            subscriber,
            serving,
        }
    }

    async fn connect(&self) -> Socket {
        let stream = tokio::net::UnixStream::connect(self.root.join("control.sock"))
            .await
            .unwrap();
        let (mut socket, _) = tokio_tungstenite::client_async("ws://localhost/v1", stream)
            .await
            .unwrap();
        assert_eq!(next(&mut socket).await["ev"], "welcome");
        socket
    }

    async fn hello(&self, socket: &mut Socket) {
        let minted = self.shared.mint(
            &json!({"skill": PRIVATE, "run": "private-run"}),
            self.shared.now_us(),
        );
        assert!(minted["token"].is_string(), "{minted}");
        let reply = ask(
            socket,
            json!({"id": 99, "op": "hello", "client": crate::runs::HELLO_CLIENT,
            "sig": crate::runs::hello_sig(), "token": minted["token"]}),
        )
        .await;
        assert_eq!(reply["ok"], true, "{reply}");
    }

    fn quiet(&mut self) {
        assert!(
            self.subscriber
                .recv(Duration::from_millis(30))
                .unwrap()
                .is_none(),
            "no extra receipt"
        );
    }

    fn one(
        &mut self,
        operation: &str,
        caller: ActionCaller,
        outcome: ActionOutcome,
        reason: Option<ActionReason>,
    ) -> ActionDone {
        let message = self
            .subscriber
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("one receipt");
        let raw = std::str::from_utf8(&message.payload).unwrap();
        assert!(!raw.contains("private"), "{raw}");
        let receipt = ActionDone::from_message(&message).unwrap();
        assert_eq!(receipt.server, ActionServer::Control);
        assert_eq!(receipt.operation, operation);
        assert_eq!(receipt.caller, caller);
        assert_eq!(receipt.outcome, outcome);
        assert_eq!(receipt.reason, reason);
        self.quiet();
        receipt
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.serving.abort();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

async fn next(socket: &mut Socket) -> Value {
    let message = tokio::time::timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    match message {
        Message::Text(text) => serde_json::from_str(&text).unwrap(),
        other => panic!("expected a reply, got {other:?}"),
    }
}

async fn ask(socket: &mut Socket, request: Value) -> Value {
    socket
        .send(Message::text(request.to_string()))
        .await
        .unwrap();
    next(socket).await
}

#[tokio::test]
async fn control_socket_reports_success_refusal_and_auth_without_private_fields() {
    let mut fixture = Fixture::new(FakeParts::default(), true);
    let mut socket = fixture.connect().await;
    fixture.quiet(); // Welcome is an event, never an action receipt.
    let before = ask(
        &mut socket,
        json!({"id": 99, "op": "get", "state": ["light"]}),
    )
    .await;
    assert_eq!(before["error"]["code"], "no_hello");
    assert_eq!(
        fixture
            .one(
                "get",
                ActionCaller::Unknown,
                ActionOutcome::Refused,
                Some(ActionReason::NotAllowed)
            )
            .request_id,
        1
    );
    let unknown = ask(
        &mut socket,
        json!({"id": 99, "op": PRIVATE, "words": PRIVATE}),
    )
    .await;
    assert_eq!(unknown["ok"], false);
    assert_eq!(
        fixture
            .one(
                "unknown",
                ActionCaller::Unknown,
                ActionOutcome::Refused,
                Some(ActionReason::BadRequest)
            )
            .request_id,
        2
    );
    socket
        .send(Message::text("private invalid JSON"))
        .await
        .unwrap();
    assert_eq!(next(&mut socket).await["ok"], false);
    assert_eq!(
        fixture
            .one(
                "unknown",
                ActionCaller::Unknown,
                ActionOutcome::Refused,
                Some(ActionReason::BadRequest)
            )
            .request_id,
        3
    );
    fixture.hello(&mut socket).await;
    assert_eq!(
        fixture
            .one("hello", ActionCaller::Skill, ActionOutcome::Done, None)
            .request_id,
        4
    );
    let success = ask(
        &mut socket,
        json!({"id": 99, "op": "say", "text": "private-success"}),
    )
    .await;
    assert_eq!(success["ok"], true);
    assert_eq!(success["private_result"], PRIVATE);
    assert_eq!(
        fixture
            .one("say", ActionCaller::Skill, ActionOutcome::Done, None)
            .request_id,
        5
    );
    let refused = ask(&mut socket, json!({"id": 99, "op": "say", "text": PRIVATE})).await;
    assert_eq!(refused["error"]["code"], "refused");
    assert_eq!(refused["error"]["why"], PRIVATE);
    assert_eq!(
        fixture
            .one(
                "say",
                ActionCaller::Skill,
                ActionOutcome::Refused,
                Some(ActionReason::Uncertain)
            )
            .request_id,
        6
    );
}

#[tokio::test]
async fn invalid_token_stays_unknown_and_disabled_reporter_changes_no_reply() {
    let mut fixture = Fixture::new(FakeParts::default(), true);
    let mut socket = fixture.connect().await;
    let refused = ask(
        &mut socket,
        json!({"id": 99, "op": "hello", "client": crate::runs::HELLO_CLIENT,
        "sig": crate::runs::hello_sig(), "token": "a".repeat(43)}),
    )
    .await;
    assert_eq!(refused["ok"], false);
    fixture.one(
        "hello",
        ActionCaller::Unknown,
        ActionOutcome::Refused,
        Some(ActionReason::NotAllowed),
    );

    let mut off = Fixture::new(FakeParts::default(), false);
    let mut socket = off.connect().await;
    off.hello(&mut socket).await;
    assert_eq!(
        ask(
            &mut socket,
            json!({"id": 99, "op": "say", "text": "private-success"})
        )
        .await["ok"],
        true
    );
    assert_eq!(
        ask(&mut socket, json!({"id": 99, "op": "say", "text": PRIVATE})).await["ok"],
        false
    );
    off.quiet();
    assert_eq!(off.shared.action_reporter().totals().submitted, 0);
}

#[tokio::test]
async fn non_run_connections_emit_no_receipts_even_with_a_shared_reporter() {
    let mut fixture = Fixture::new(FakeParts::default(), true);
    let (client, server) = tokio::net::UnixStream::pair().unwrap();
    let server = tokio_tungstenite::WebSocketStream::from_raw_socket(
        server,
        tokio_tungstenite::tungstenite::protocol::Role::Server,
        None,
    )
    .await;
    let serving = tokio::spawn(connection(
        server,
        fixture.shared.clone(),
        false,
        None,
        false,
        None,
        None,
    ));
    let mut socket = tokio_tungstenite::WebSocketStream::from_raw_socket(
        client,
        tokio_tungstenite::tungstenite::protocol::Role::Client,
        None,
    )
    .await;
    assert_eq!(next(&mut socket).await["ev"], "welcome");
    let reply = ask(
        &mut socket,
        json!({"id": 99, "op": "get", "state": ["light"]}),
    )
    .await;
    assert_eq!(reply["error"]["code"], "no_hello");
    fixture.quiet();
    assert_eq!(fixture.shared.action_reporter().totals().submitted, 0);
    serving.abort();
}

fn pending() -> (
    Pending,
    tokio::sync::oneshot::Receiver<()>,
    std::sync::mpsc::SyncSender<Result<Value, Error>>,
) {
    let (started, waiting) = tokio::sync::oneshot::channel();
    let (release, released) = std::sync::mpsc::sync_channel(1);
    let run: Pending = Box::new(move || {
        let _ = started.send(());
        released.recv_timeout(Duration::from_secs(5)).unwrap()
    });
    (run, waiting, release)
}

#[tokio::test]
async fn deferred_duplicate_ids_follow_final_replies_in_completion_order() {
    let (first, first_started, release_first) = pending();
    let (second, second_started, release_second) = pending();
    let mut fixture = Fixture::new(FakeParts([first, second].into()), true);
    let mut socket = fixture.connect().await;
    fixture.hello(&mut socket).await;
    fixture.one("hello", ActionCaller::Skill, ActionOutcome::Done, None);
    let request = Message::text(json!({"id": 99, "op": "say", "text": PRIVATE}).to_string());
    socket.send(request.clone()).await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), first_started)
        .await
        .unwrap()
        .unwrap();
    fixture.quiet();
    socket.send(request).await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), second_started)
        .await
        .unwrap()
        .unwrap();
    fixture.quiet();
    release_second
        .send(Err(Error::new(ErrorCode::Unavailable, PRIVATE)))
        .unwrap();
    let refused = next(&mut socket).await;
    assert_eq!(refused["re"], 99);
    assert_eq!(refused["error"]["why"], PRIVATE);
    assert_eq!(
        fixture
            .one(
                "say",
                ActionCaller::Skill,
                ActionOutcome::Refused,
                Some(ActionReason::Unavailable)
            )
            .request_id,
        3
    );
    release_first
        .send(Ok(json!({"private_result": PRIVATE})))
        .unwrap();
    let success = next(&mut socket).await;
    assert_eq!(success["re"], 99);
    assert_eq!(success["ok"], true);
    let receipt = fixture.one("say", ActionCaller::Skill, ActionOutcome::Done, None);
    assert_eq!(receipt.request_id, 2);
    assert!(receipt.elapsed_us >= 60_000, "includes the deferred wait");
}

#[tokio::test]
async fn helpers_hold_the_receipt_until_the_terminal_answer() {
    for apps in [false, true] {
        for refused in [false, true] {
            let mut fixture = Fixture::new(FakeParts::default(), true);
            let path = fixture.root.join("helper.sock");
            let listener = UnixListener::bind(&path).unwrap();
            if apps {
                fixture.shared.set_apps_manage_socket(path);
            } else {
                fixture.shared.set_manage_socket(path);
            }
            let (started, waiting) = tokio::sync::oneshot::channel();
            let (release, released) = tokio::sync::oneshot::channel::<()>();
            let helper = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let mut stream = BufReader::new(stream);
                let mut line = String::new();
                stream.read_line(&mut line).await.unwrap();
                started.send(()).unwrap();
                released.await.unwrap();
                let reply = if refused {
                    json!({"refused": PRIVATE})
                } else if apps {
                    json!({"ok": {"apps": []}})
                } else {
                    json!({"done": [{"private": PRIVATE}]})
                };
                stream
                    .get_mut()
                    .write_all(format!("{reply}\n").as_bytes())
                    .await
                    .unwrap();
            });
            let mut socket = fixture.connect().await;
            fixture.hello(&mut socket).await;
            fixture.one("hello", ActionCaller::Skill, ActionOutcome::Done, None);
            let op = if apps { "app.list" } else { "skill.list" };
            socket
                .send(Message::text(json!({"id": 99, "op": op}).to_string()))
                .await
                .unwrap();
            tokio::time::timeout(Duration::from_secs(3), waiting)
                .await
                .unwrap()
                .unwrap();
            fixture.quiet();
            release.send(()).unwrap();
            let reply = next(&mut socket).await;
            assert_eq!(reply["ok"], !refused, "{reply}");
            let outcome = if refused {
                ActionOutcome::Refused
            } else {
                ActionOutcome::Done
            };
            if refused {
                assert_eq!(reply["error"]["code"], "refused");
                assert_eq!(reply["error"]["why"], PRIVATE);
            }
            let reason = refused.then_some(ActionReason::Uncertain);
            assert_eq!(
                fixture
                    .one(op, ActionCaller::Skill, outcome, reason)
                    .request_id,
                2
            );
            helper.await.unwrap();
        }
    }
}

#[tokio::test]
async fn coarse_and_unknown_refusals_preserve_private_replies_over_the_socket() {
    let mut fixture = Fixture::new(FakeParts::default(), true);
    for (index, code) in ["refused", "private-unknown-code"].into_iter().enumerate() {
        let (client, server) = tokio::net::UnixStream::pair().unwrap();
        let mut writer = Socket::from_raw_socket(
            server,
            tokio_tungstenite::tungstenite::protocol::Role::Server,
            None,
        )
        .await;
        let mut reader = Socket::from_raw_socket(
            client,
            tokio_tungstenite::tungstenite::protocol::Role::Client,
            None,
        )
        .await;
        let reply = json!({"re":99,"ok":false,"error":{"code":code,"why":PRIVATE}});
        let outgoing = Outgoing {
            value: reply.clone(),
            receipt: Some(
                fixture
                    .shared
                    .action_reporter()
                    .begin(ActionCaller::Skill, "say"),
            ),
        };
        fixture.quiet();
        outgoing.send(&mut writer).await.unwrap();
        assert_eq!(next(&mut reader).await, reply);
        assert_eq!(
            fixture
                .one(
                    "say",
                    ActionCaller::Skill,
                    ActionOutcome::Refused,
                    Some(ActionReason::Uncertain)
                )
                .request_id,
            index as u64 + 1,
        );
    }
}

#[tokio::test]
async fn disconnected_deferred_call_is_interrupted_once() {
    let (later, started, release) = pending();
    let mut fixture = Fixture::new(FakeParts([later].into()), true);
    let mut socket = fixture.connect().await;
    fixture.hello(&mut socket).await;
    fixture.one("hello", ActionCaller::Skill, ActionOutcome::Done, None);
    socket
        .send(Message::text(
            json!({"id": 99, "op": "say", "text": PRIVATE}).to_string(),
        ))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), started)
        .await
        .unwrap()
        .unwrap();
    fixture.quiet();
    socket.close(None).await.unwrap();
    // The server's close acknowledges that it has left the request loop.
    let _ = tokio::time::timeout(Duration::from_secs(3), socket.next())
        .await
        .unwrap();
    release.send(Ok(json!({}))).unwrap();
    fixture.one(
        "say",
        ActionCaller::Skill,
        ActionOutcome::Failed,
        Some(ActionReason::Interrupted),
    );
}

/// A writer that has accepted a frame but has not flushed it yet.
struct HeldWriter {
    flush: Arc<std::sync::atomic::AtomicBool>,
    fail: bool,
}

impl futures_util::Sink<Message> for HeldWriter {
    type Error = std::io::Error;

    fn poll_ready(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn start_send(self: std::pin::Pin<&mut Self>, _: Message) -> Result<(), Self::Error> {
        Ok(())
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        if !self.flush.load(Ordering::Acquire) {
            std::task::Poll::Pending
        } else if self.fail {
            std::task::Poll::Ready(Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe)))
        } else {
            std::task::Poll::Ready(Ok(()))
        }
    }

    fn poll_close(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.poll_flush(cx)
    }
}

#[tokio::test]
async fn queued_reply_and_pending_flush_cannot_report_success() {
    let mut fixture = Fixture::new(FakeParts::default(), true);
    let cases = [
        (
            crate::protocol::ok(99, json!({"private_result": PRIVATE})),
            ActionOutcome::Done,
            None,
        ),
        (
            json!({"re":99,"ok":false,"error":{"code":"refused","why":PRIVATE}}),
            ActionOutcome::Refused,
            Some(ActionReason::Uncertain),
        ),
        (
            json!({"re":99,"ok":false,"error":{"code":"private-unknown-code","why":PRIVATE}}),
            ActionOutcome::Refused,
            Some(ActionReason::Uncertain),
        ),
    ];
    for (index, (value, outcome, reason, fail)) in cases
        .into_iter()
        .flat_map(|(value, outcome, reason)| {
            [false, true]
                .into_iter()
                .map(move |fail| (value.clone(), outcome, reason, fail))
        })
        .enumerate()
    {
        let receipt = fixture
            .shared
            .action_reporter()
            .begin(ActionCaller::Skill, "say");
        let (outbox, mut inbox) = mpsc::unbounded_channel();
        assert!(
            outbox
                .send(Outgoing {
                    value,
                    receipt: Some(receipt),
                })
                .is_ok()
        );
        fixture.quiet(); // Enqueueing a terminal reply is still not completion.
        let outgoing = inbox.recv().await.unwrap();
        let flush = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut writer = HeldWriter {
            flush: flush.clone(),
            fail,
        };
        let mut sending = Box::pin(outgoing.send(&mut writer));
        assert!(
            std::future::Future::poll(
                sending.as_mut(),
                &mut std::task::Context::from_waker(std::task::Waker::noop()),
            )
            .is_pending()
        );
        fixture.quiet(); // start_send accepted the frame, but flush has not ended.
        flush.store(true, Ordering::Release);
        assert_eq!(sending.await.is_err(), fail);
        let outcome = if fail { ActionOutcome::Failed } else { outcome };
        let receipt = fixture.one(
            "say",
            ActionCaller::Skill,
            outcome,
            if fail { Some(ActionReason::Io) } else { reason },
        );
        assert_eq!(receipt.request_id, index as u64 + 1);
        assert!(receipt.elapsed_us >= 60_000);
    }
}

#[tokio::test]
async fn cancelled_writer_reports_interrupted_once() {
    let mut fixture = Fixture::new(FakeParts::default(), true);
    let outgoing = Outgoing {
        value: crate::protocol::ok(99, json!({})),
        receipt: Some(
            fixture
                .shared
                .action_reporter()
                .begin(ActionCaller::Skill, "say"),
        ),
    };
    let mut writer = HeldWriter {
        flush: Arc::default(),
        fail: false,
    };
    let mut sending = Box::pin(outgoing.send(&mut writer));
    assert!(
        std::future::Future::poll(
            sending.as_mut(),
            &mut std::task::Context::from_waker(std::task::Waker::noop()),
        )
        .is_pending()
    );
    fixture.quiet();
    drop(sending);
    fixture.one(
        "say",
        ActionCaller::Skill,
        ActionOutcome::Failed,
        Some(ActionReason::Interrupted),
    );
}

#[tokio::test]
#[ignore = "host timing evidence; run explicitly after builds finish"]
async fn action_receipt_host_latency() {
    for enabled in [false, true] {
        let fixture = Fixture::new(FakeParts::default(), enabled);
        let reporter = fixture.shared.action_reporter();
        let frame = json!({"id": 99, "op": "say", "text": PRIVATE}).to_string();
        let mut writer = HeldWriter {
            flush: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            fail: false,
        };
        let mut admissions = Vec::with_capacity(10_001);
        let mut completions = Vec::with_capacity(10_001);
        for _ in 0..10_001 {
            let before = Instant::now();
            let receipt = action_reports::begin(Some(reporter), true, &frame);
            admissions.push(before.elapsed().as_nanos());
            let outgoing = Outgoing {
                value: crate::protocol::ok(99, json!({})),
                receipt,
            };
            let before = Instant::now();
            outgoing.send(&mut writer).await.unwrap();
            completions.push(before.elapsed().as_nanos());
        }
        for (stage, mut samples) in [("admission", admissions), ("completion", completions)] {
            let first = samples.remove(0);
            samples.sort_unstable();
            let p99 = samples[samples.len() * 99 / 100];
            eprintln!(
                "control receipt enabled={enabled} {stage}: first_ns={first} p99_ns={p99} max_ns={}",
                samples.last().unwrap()
            );
            if stage == "completion" {
                assert!(p99 < 100_000, "host completion p99 target is 100 us");
            }
        }
    }
}
