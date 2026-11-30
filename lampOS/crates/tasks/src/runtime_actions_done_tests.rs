use super::*;
use lamp_bus::Subscriber;
use lamp_msgs::{ActionCaller, ActionDone};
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
