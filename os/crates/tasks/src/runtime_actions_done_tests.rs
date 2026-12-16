use super::*;
use pai_bus::Subscriber;
use pai_msgs::{ActionCaller, ActionDone};
use std::io::{BufRead, BufReader};

struct Socket {
    _dir: tempfile::TempDir,
    events: Subscriber,
    reporter: Reporter,
    listener: UnixListener,
    path: PathBuf,
}

impl Socket {
    fn new() -> Self {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let bus = Bus::new(dir.path().join("bus"))
            .unwrap()
            .boot_id(Some("tasks-test"));
        let events = bus
            .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
            .unwrap();
        let reporter = Reporter::new(&bus, ActionServer::Tasks).unwrap();
        let path = dir.path().join("request.sock");
        let listener = UnixListener::bind(&path).unwrap();
        Self {
            _dir: dir,
            events,
            reporter,
            listener,
            path,
        }
    }

    fn connect(&self) -> (UnixStream, UnixStream) {
        let client = UnixStream::connect(&self.path).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        (client, self.listener.accept().unwrap().0)
    }

    fn event(
        &mut self,
        operation: &str,
        outcome: ActionOutcome,
        reason: Option<ActionReason>,
        id: u64,
    ) {
        let message = self
            .events
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("one completion");
        let value = ActionDone::from_message(&message).unwrap();
        let payload: Value = serde_json::from_slice(&message.payload).unwrap();
        let mut fields: Vec<_> = payload
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        let mut expected = vec![
            "server",
            "caller",
            "operation",
            "outcome",
            "elapsed_us",
            "request_id",
        ];
        if reason.is_some() {
            expected.push("reason");
        }
        expected.sort_unstable();
        assert_eq!(fields, expected, "only receipt metadata is public");
        assert_eq!(value.server, ActionServer::Tasks);
        assert_eq!(value.operation, operation);
        assert_eq!(value.outcome, outcome);
        assert_eq!(value.reason, reason);
        assert_eq!(value.request_id, id);
        assert!(matches!(
            value.caller,
            ActionCaller::Unknown | ActionCaller::RootHelper
        ));
        assert!(
            !String::from_utf8(message.payload)
                .unwrap()
                .contains("private-marker")
        );
        assert!(
            self.events
                .recv(Duration::from_millis(30))
                .unwrap()
                .is_none(),
            "duplicate completion"
        );
    }
}

// Run the actual owner with a private store and no external adapters or jobs.
// The socket tests hold its answer before releasing it to serve_client, so
// ordering and failed final writes are deterministic without faking policy.
struct ReceiptOwner {
    send: SyncSender<Work>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<io::Result<()>>>,
}

impl ReceiptOwner {
    fn new(dir: &Path) -> Self {
        let clock = SystemClock::new(Some("receipt-test")).unwrap();
        let engine = Engine::open(
            Store::open(&dir.join("store")).unwrap(),
            BTreeMap::new(),
            "11111111111111111111111111111111",
            "22222222222222222222222222222222",
            &clock.sample().unwrap(),
        )
        .unwrap();
        let current = Arc::new(Mutex::new(Report {
            actions: BTreeMap::new(),
            updated: Instant::now(),
            summary: engine.summary(),
            requests: 0,
            cli_busy: false,
            status: None,
            reads: None,
            set_up: None,
            watched: Vec::new(),
            prompts: BTreeMap::new(),
            brain: Vec::new(),
        }));
        let (send, incoming) = mpsc::sync_channel(1);
        let (jobs, no_jobs) = mpsc::sync_channel(1);
        let (no_outcomes, outcomes) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let paths = (
            stop.clone(),
            dir.join(SIGN_IN_ID_FILE),
            dir.join(SESSION_INDEX_FILE),
            dir.join(ENGINE_DEFAULT_FILE),
        );
        let worker = thread::spawn(move || {
            let result = owner(
                engine,
                clock,
                incoming,
                (jobs, outcomes),
                current,
                paths,
                (
                    false,
                    false,
                    None,
                    None,
                    false,
                    None,
                    None,
                    Duration::from_secs(1),
                    None,
                    false,
                    None,
                ),
            );
            assert!(
                no_jobs.try_recv().is_err(),
                "these requests need no external work"
            );
            drop(no_outcomes);
            result
        });
        Self {
            send,
            stop,
            worker: Some(worker),
        }
    }

    fn answer(&self, work: &Work) -> Result<Value, EngineError> {
        let (response, answer) = mpsc::sync_channel(1);
        self.send
            .send(Work {
                request: work.request.clone(),
                route: work.route,
                deadline: work.deadline,
                response,
            })
            .unwrap();
        answer.recv_timeout(Duration::from_secs(1)).unwrap()
    }
}

impl Drop for ReceiptOwner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.take().unwrap().join().unwrap().unwrap();
    }
}

fn remote_default_requests() -> [Value; 2] {
    [
        json!({"op":"remote_default", "computer":"private-marker-computer", "agent":"private-marker-agent"}),
        json!({"op":"remote_default_clear"}),
    ]
}

#[test]
fn remote_default_public_refusal_is_observed_once_after_reply_with_write_failure_precedence() {
    remote_default_public_refusal(remote_default_requests()[0].clone());
}

#[test]
fn remote_default_clear_public_refusal_is_observed_once_after_reply_with_write_failure_precedence()
{
    remote_default_public_refusal(remote_default_requests()[1].clone());
}

fn remote_default_public_refusal(request: Value) {
    let mut socket = Socket::new();
    let owner = ReceiptOwner::new(socket._dir.path());
    for (index, close_client) in [false, false, false, true].into_iter().enumerate() {
        let id = index as u64 + 1;
        let (mut client, server) = socket.connect();
        let call = request_call(&socket.reporter, Route::Public, &server);
        let (send, work) = mpsc::sync_channel(1);
        let accepted = Instant::now();
        let worker =
            thread::spawn(move || serve_client(server, accepted, Route::Public, &send, call));
        writeln!(client, "{request}").unwrap();
        let work = work.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(serde_json::to_value(&work.request).unwrap(), request);
        assert_eq!(work.route, Route::Public);
        let error = owner.answer(&work).unwrap_err();
        let expected = json!({"ok":false, "error":"untrusted", "message":"This operation requires the trusted Voice route."});
        assert_eq!(refusal(error.code, error.message), expected);
        assert!(
            socket
                .events
                .recv(Duration::from_millis(20))
                .unwrap()
                .is_none(),
            "no event while the private answer is held"
        );
        assert_eq!(socket.reporter.totals().submitted, id - 1);
        let client = if close_client {
            client.shutdown(std::net::Shutdown::Both).unwrap();
            drop(client);
            None
        } else {
            Some(client)
        };
        let released = Instant::now();
        work.response.send(Err(error)).unwrap();
        if let Some(client) = client {
            assert_eq!(reply(client), expected);
            eprintln!(
                "receipt-host operation={} attempt={id} answer_release_to_reply_read_us={} admission_to_reply_read_us={}",
                request["op"].as_str().unwrap(),
                released.elapsed().as_micros(),
                accepted.elapsed().as_micros()
            );
        }
        worker.join().unwrap();
        assert_eq!(socket.reporter.totals().submitted, id);
        assert_eq!(
            socket.reporter.totals().dropped,
            0,
            "recognized requests must pass the receipt schema"
        );
        socket.event(
            request["op"].as_str().unwrap(),
            if close_client {
                ActionOutcome::Failed
            } else {
                ActionOutcome::Refused
            },
            Some(if close_client {
                ActionReason::Io
            } else {
                ActionReason::NotAllowed
            }),
            id,
        );
    }
    assert!(!socket._dir.path().join(REMOTE_DEFAULT_FILE).exists());
    assert_eq!(socket.reporter.totals().failed, 0);
}

#[test]
fn remote_defaults_on_trusted_routes_or_with_reporting_off_emit_no_receipts() {
    let mut socket = Socket::new();
    let owner = ReceiptOwner::new(socket._dir.path());
    for route in [Route::Voice, Route::App, Route::UpdateRead, Route::Public] {
        for request in remote_default_requests() {
            let (mut client, server) = socket.connect();
            let disabled = Reporter::default();
            let reporter = if route == Route::Public {
                &disabled
            } else {
                &socket.reporter
            };
            let call = request_call(reporter, route, &server);
            let (send, work) = mpsc::sync_channel(1);
            let worker =
                thread::spawn(move || serve_client(server, Instant::now(), route, &send, call));
            writeln!(client, "{request}").unwrap();
            let work = work.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(serde_json::to_value(&work.request).unwrap(), request);
            assert_eq!(work.route, route);
            let answer = owner.answer(&work);
            let expected = match &answer {
                Ok(value) => value.clone(),
                Err(error) => refusal(error.code, error.message),
            };
            if route == Route::Voice && request["op"] == "remote_default_clear" {
                assert_eq!(expected["ok"], true);
            }
            work.response.send(answer).unwrap();
            assert_eq!(reply(client), expected);
            worker.join().unwrap();
        }
    }
    assert_eq!(socket.reporter.totals(), Default::default());
    assert!(
        socket
            .events
            .recv(Duration::from_millis(30))
            .unwrap()
            .is_none()
    );
}

#[test]
fn every_protocol_operation_has_a_fixed_receipt_code() {
    // Ask Serde for the enum's recognized tags through its structured error
    // hook. This covers newly added variants without parsing source or error
    // text, adding a runtime registry, or duplicating a list in the test.
    #[derive(Debug)]
    struct Tags(&'static [&'static str]);
    impl std::fmt::Display for Tags {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("request tags")
        }
    }
    impl std::error::Error for Tags {}
    impl serde::de::Error for Tags {
        fn custom<T: std::fmt::Display>(message: T) -> Self {
            panic!("expected an unknown-variant error, got {message}")
        }
        fn unknown_variant(_: &str, expected: &'static [&'static str]) -> Self {
            Self(expected)
        }
    }
    let input = serde::de::value::MapDeserializer::<_, Tags>::new(
        [("op", "private-marker-unknown-operation")].into_iter(),
    );
    let tags = <Request as serde::Deserialize>::deserialize(input)
        .unwrap_err()
        .0;
    assert!(!tags.is_empty());
    let missing: Vec<_> = tags
        .iter()
        .copied()
        .filter(|tag| ActionServer::Tasks.operation(tag) != Some(*tag))
        .collect();
    assert!(missing.is_empty(), "missing receipt codes: {missing:?}");
}

fn reply(client: UnixStream) -> Value {
    let mut line = String::new();
    BufReader::new(client).read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

#[derive(Default)]
struct CommitState {
    bytes: Option<Vec<u8>>,
    // None succeeds; false fails before the write; true fails after it.
    fail_after_write: Option<bool>,
}

#[derive(Clone, Default)]
struct FaultStore(Arc<Mutex<CommitState>>);

impl crate::engine::Persistence for FaultStore {
    fn load(&self) -> io::Result<Option<Vec<u8>>> {
        Ok(self.0.lock().unwrap().bytes.clone())
    }

    fn commit(&mut self, bytes: &[u8]) -> io::Result<()> {
        let mut state = self.0.lock().unwrap();
        if state.fail_after_write != Some(false) {
            state.bytes = Some(bytes.to_vec());
        }
        if state.fail_after_write.is_some() {
            Err(io::Error::other("private-marker-storage-error"))
        } else {
            Ok(())
        }
    }

    fn set_aside(&mut self, _: &str) -> io::Result<String> {
        panic!("a fresh test store is never set aside")
    }

    fn kept_aside(&self) -> io::Result<Option<String>> {
        Ok(None)
    }
}

#[test]
fn storage_failure_before_or_after_commit_is_failed_uncertain_unless_reply_write_fails() {
    let mut socket = Socket::new();
    let mut id = 0;
    for commit_first in [false, true] {
        for close_client in [false, true] {
            id += 1;
            let store = FaultStore::default();
            let clock = ClockSample {
                boot_id: "test-boot".into(),
                monotonic_ms: 0,
            };
            let targets = BTreeMap::from([(
                "private-marker-target".into(),
                Target {
                    machine_id: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                    project: "private-marker-project".into(),
                    engine: EngineKind::Codex,
                },
            )]);
            let mut engine = Engine::open(
                store.clone(),
                targets,
                "11111111111111111111111111111111",
                "22222222222222222222222222222222",
                &clock,
            )
            .unwrap();
            let before = store.0.lock().unwrap().bytes.clone();
            store.0.lock().unwrap().fail_after_write = Some(commit_first);
            let request = json!({"op":"prepare", "guard":{"store_id":engine.store_id(),
                "revision":engine.revision(), "request_id":"private-marker-id"},
                "text":"private-marker-text", "target":"private-marker-target"});
            let (mut client, server) = socket.connect();
            let call = request_call(&socket.reporter, Route::Public, &server);
            let (owner, work) = mpsc::sync_channel(1);
            let worker = thread::spawn(move || {
                serve_client(server, Instant::now(), Route::Public, &owner, call)
            });
            writeln!(client, "{request}").unwrap();
            let work = work.recv_timeout(Duration::from_secs(1)).unwrap();
            let error = engine.handle(&work.request, &clock, false).unwrap_err();
            assert_eq!(error.code, "storage");
            assert_eq!(
                error.message,
                "Tasks storage is unavailable; restart and inspect before retrying."
            );
            assert!(engine.failed());
            assert_eq!(store.0.lock().unwrap().bytes != before, commit_first);
            assert!(
                socket
                    .events
                    .recv(Duration::from_millis(20))
                    .unwrap()
                    .is_none()
            );
            let client = if close_client {
                client.shutdown(std::net::Shutdown::Both).unwrap();
                drop(client);
                None
            } else {
                Some(client)
            };
            let expected_reply = refusal(error.code, error.message);
            work.response.send(Err(error)).unwrap();
            if let Some(client) = client {
                assert_eq!(reply(client), expected_reply);
            }
            worker.join().unwrap();
            socket.event(
                "prepare",
                ActionOutcome::Failed,
                Some(if close_client {
                    ActionReason::Io
                } else {
                    ActionReason::Uncertain
                }),
                id,
            );
        }
    }
}

#[test]
fn socket_reports_once_after_reply_without_request_ids_content_or_errors() {
    let mut socket = Socket::new();
    for (id, result, reason) in [
        (
            1,
            Ok(json!({"ok":true,"body":"private-marker-reply"})),
            None,
        ),
        (
            2,
            Err(EngineError {
                code: "not_allowed",
                message: "private-marker-error",
            }),
            Some(ActionReason::NotAllowed),
        ),
        (
            3,
            Err(EngineError {
                code: "untrusted",
                message: "private-marker-error",
            }),
            Some(ActionReason::NotAllowed),
        ),
        (
            4,
            Err(EngineError {
                code: "private-marker-unknown-code",
                message: "private-marker-error: permission denied",
            }),
            Some(ActionReason::Uncertain),
        ),
    ] {
        let (mut client, server) = socket.connect();
        let call = request_call(&socket.reporter, Route::Public, &server);
        let (owner, work) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            serve_client(server, Instant::now(), Route::Public, &owner, call)
        });
        let request = json!({"op":"prepare", "guard":{"store_id":"private-marker-store", "revision":1,
            "request_id":"private-marker-id"}, "text":"private-marker-text", "target":"private-marker-target"});
        writeln!(client, "{request}").unwrap();
        let work = work.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(serde_json::to_value(&work.request).unwrap(), request);
        assert_eq!(work.route, Route::Public);
        assert!(
            socket
                .events
                .recv(Duration::from_millis(20))
                .unwrap()
                .is_none(),
            "no event before an answer"
        );
        let success = result.is_ok();
        let expected_reply = match &result {
            Ok(value) => value.clone(),
            Err(error) => refusal(error.code, error.message),
        };
        work.response.send(result).unwrap();
        assert_eq!(reply(client), expected_reply);
        worker.join().unwrap();
        socket.event(
            "prepare",
            if success {
                ActionOutcome::Done
            } else {
                ActionOutcome::Refused
            },
            reason,
            id,
        );
    }
}

#[test]
fn malformed_socket_command_has_only_a_static_refusal_event() {
    let mut socket = Socket::new();
    let (mut client, server) = socket.connect();
    let call = request_call(&socket.reporter, Route::Public, &server);
    let (owner, work) = mpsc::sync_channel(1);
    let worker =
        thread::spawn(move || serve_client(server, Instant::now(), Route::Public, &owner, call));
    writeln!(client, r#"{{"op":"private-marker-op","caller":"private-marker-caller","request_id":"private-marker-id"}}"#).unwrap();
    assert_eq!(reply(client)["error"], "bad_request");
    worker.join().unwrap();
    assert!(work.try_recv().is_err());
    socket.event(
        "unknown",
        ActionOutcome::Refused,
        Some(ActionReason::BadRequest),
        1,
    );
}

#[test]
fn socket_owner_unavailable_is_observed_after_the_refusal() {
    let mut socket = Socket::new();
    let (mut client, server) = socket.connect();
    let call = request_call(&socket.reporter, Route::Public, &server);
    let (owner, work) = mpsc::sync_channel(1);
    drop(work);
    let worker =
        thread::spawn(move || serve_client(server, Instant::now(), Route::Public, &owner, call));
    writeln!(client, r#"{{"op":"status"}}"#).unwrap();
    assert_eq!(reply(client)["error"], "unavailable");
    worker.join().unwrap();
    socket.event(
        "status",
        ActionOutcome::Refused,
        Some(ActionReason::Unavailable),
        1,
    );
}

#[test]
fn closed_socket_reports_a_failed_reply_even_when_the_owner_succeeded() {
    let mut socket = Socket::new();
    let (mut client, server) = socket.connect();
    let call = request_call(&socket.reporter, Route::Public, &server);
    let (owner, work) = mpsc::sync_channel(1);
    let worker =
        thread::spawn(move || serve_client(server, Instant::now(), Route::Public, &owner, call));
    writeln!(client, r#"{{"op":"status"}}"#).unwrap();
    let work = work.recv_timeout(Duration::from_secs(1)).unwrap();
    client.shutdown(std::net::Shutdown::Both).unwrap();
    drop(client);
    work.response
        .send(Ok(json!({"ok":true,"private":"private-marker-reply"})))
        .unwrap();
    worker.join().unwrap();
    socket.event("status", ActionOutcome::Failed, Some(ActionReason::Io), 1);
}

#[test]
fn trusted_voice_app_and_update_routes_emit_no_event() {
    let mut socket = Socket::new();
    for route in [Route::Voice, Route::App, Route::UpdateRead] {
        let (mut client, server) = socket.connect();
        let call = request_call(&socket.reporter, route, &server);
        let (owner, _work) = mpsc::sync_channel(1);
        let worker =
            thread::spawn(move || serve_client(server, Instant::now(), route, &owner, call));
        writeln!(client, "private-marker-not-json").unwrap();
        assert_eq!(reply(client)["error"], "bad_request");
        worker.join().unwrap();
    }
    assert_eq!(socket.reporter.totals().submitted, 0);
    assert!(
        socket
            .events
            .recv(Duration::from_millis(30))
            .unwrap()
            .is_none()
    );
}

#[test]
fn disabled_reporter_keeps_the_socket_reply_without_an_event() {
    let mut socket = Socket::new();
    let (mut client, server) = socket.connect();
    let call = Reporter::default().begin_stream(&server, "unknown");
    let (owner, _work) = mpsc::sync_channel(1);
    let worker =
        thread::spawn(move || serve_client(server, Instant::now(), Route::Public, &owner, call));
    writeln!(client, "private-marker-not-json").unwrap();
    assert_eq!(reply(client)["error"], "bad_request");
    worker.join().unwrap();
    assert!(
        socket
            .events
            .recv(Duration::from_millis(30))
            .unwrap()
            .is_none()
    );
}
