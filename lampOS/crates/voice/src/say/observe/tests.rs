use super::*;
use crate::say::{self, Answer, Asked, Folders, Recordings};
use lamp_bus::{Bus, Subscriber};
use lamp_msgs::{ActionCaller, ActionDone, ActionServer};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::net::UnixListener,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

struct Socket {
    root: PathBuf,
    bus: Bus,
    events: Subscriber,
    reporter: Reporter,
    listener: UnixListener,
    path: PathBuf,
}

impl Socket {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = PathBuf::from(format!(
            "/tmp/say-done-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let bus = Bus::new(root.join("bus"))
            .unwrap()
            .boot_id(Some("say-test"));
        let events = bus
            .subscribe_typed(ActionDone::TOPIC, "test", ActionDone::TYPE)
            .unwrap();
        let reporter = Reporter::new(&bus, ActionServer::Say).unwrap();
        let path = root.join("say.sock");
        let listener = UnixListener::bind(&path).unwrap();
        Self {
            root,
            bus,
            events,
            reporter,
            listener,
            path,
        }
    }

    fn connect(&self) -> (BufReader<UnixStream>, UnixStream) {
        let client = UnixStream::connect(&self.path).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        (BufReader::new(client), self.listener.accept().unwrap().0)
    }

    fn serve(
        &self,
        mutes: crate::control_mute::ControlMutes,
    ) -> (
        BufReader<UnixStream>,
        mpsc::Receiver<Asked>,
        thread::JoinHandle<()>,
    ) {
        let (client, server) = self.connect();
        let observed = Client::new(&self.reporter, &server);
        let (ask, incoming) = mpsc::channel();
        let folders = Folders {
            sounds: self.root.clone(),
            clips: self.root.clone(),
        };
        let worker = thread::spawn(move || {
            say::serve_client(
                server,
                &ask,
                &folders,
                &Recordings::none(),
                &mutes,
                observed,
            )
        });
        (client, incoming, worker)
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
        assert_eq!(value.server, ActionServer::Say);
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

impl Drop for Socket {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn send(client: &mut BufReader<UnixStream>, value: Value) {
    writeln!(client.get_mut(), "{value}").unwrap();
}

fn reply(client: &mut BufReader<UnixStream>) -> Value {
    let mut line = String::new();
    client.read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

#[test]
fn real_say_socket_reports_the_final_reply_once_and_never_begun_or_content() {
    let mut socket = Socket::new();
    let (mut client, incoming, worker) = socket.serve(Default::default());
    send(
        &mut client,
        json!({"skill":"private-marker-skill","note":"private-marker-words","expires_in_ms":60000}),
    );
    let asked = incoming.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(asked.request.skill, "private-marker-skill");
    asked.answer.send(Answer::Begun(123)).unwrap();
    assert_eq!(reply(&mut client), json!({"event":"begun","at_us":123}));
    assert!(
        socket
            .events
            .recv(Duration::from_millis(30))
            .unwrap()
            .is_none()
    );
    asked.answer.send(Answer::Done(Outcome::Spoken)).unwrap();
    assert_eq!(reply(&mut client), json!({"outcome":"spoken"}));
    worker.join().unwrap();
    socket.event("note", ActionOutcome::Done, None, 1);
}

#[test]
fn lost_owner_channel_keeps_its_refusal_without_claiming_permission_denial() {
    let mut socket = Socket::new();
    let (mut client, incoming, worker) = socket.serve(Default::default());
    drop(incoming);
    send(
        &mut client,
        json!({"skill":"private-marker-skill","note":"private-marker-words","expires_in_ms":60000}),
    );
    assert_eq!(
        reply(&mut client),
        json!({"outcome":"refused","why":"the voice has gone"})
    );
    worker.join().unwrap();
    socket.event(
        "note",
        ActionOutcome::Refused,
        Some(ActionReason::Uncertain),
        1,
    );
}

#[test]
fn private_refusal_words_never_choose_the_receipt_reason() {
    let mut socket = Socket::new();
    for (index, why) in [
        "private-marker: permission denied",
        "private-marker: I/O failure",
    ]
    .into_iter()
    .enumerate()
    {
        let (mut client, incoming, worker) = socket.serve(Default::default());
        send(
            &mut client,
            json!({"skill":"private-marker-skill","note":"private-marker-words","expires_in_ms":60000}),
        );
        let asked = incoming.recv_timeout(Duration::from_secs(1)).unwrap();
        asked
            .answer
            .send(Answer::Done(Outcome::Refused(why.into())))
            .unwrap();
        assert_eq!(reply(&mut client), json!({"outcome":"refused","why":why}));
        worker.join().unwrap();
        socket.event(
            "note",
            ActionOutcome::Refused,
            Some(ActionReason::Uncertain),
            index as u64 + 1,
        );
    }
}

#[test]
fn socket_parse_and_file_refusals_publish_static_codes_without_private_values() {
    let mut socket = Socket::new();
    for (id, command, operation) in [
        (
            1,
            json!({"skill":"private-marker-skill","note":"private-marker-text","expires_in_ms":10,
            "id":"private-marker-id", "by":"private-marker-caller"}),
            "unknown",
        ),
        (
            2,
            json!({"skill":"private-marker-skill","sound":"/private-marker/secret.wav","expires_in_ms":1000}),
            "sound",
        ),
    ] {
        let (mut client, incoming, worker) = socket.serve(Default::default());
        send(&mut client, command);
        assert_eq!(reply(&mut client)["outcome"], "refused");
        worker.join().unwrap();
        assert!(incoming.try_recv().is_err());
        socket.event(
            operation,
            ActionOutcome::Refused,
            Some(ActionReason::Uncertain),
            id,
        );
    }
}

#[test]
fn closed_socket_still_reports_once_after_its_final_reply_attempt() {
    let mut socket = Socket::new();
    for (index, outcome) in [
        Outcome::Spoken,
        Outcome::Refused("private-marker-reason".into()),
    ]
    .into_iter()
    .enumerate()
    {
        let (mut client, incoming, worker) = socket.serve(Default::default());
        send(
            &mut client,
            json!({"skill":"private-marker-skill","note":"private-marker-words","expires_in_ms":60000}),
        );
        let asked = incoming.recv_timeout(Duration::from_secs(1)).unwrap();
        client.get_ref().shutdown(std::net::Shutdown::Both).unwrap();
        drop(client);
        asked.answer.send(Answer::Done(outcome)).unwrap();
        worker.join().unwrap();
        socket.event(
            "note",
            ActionOutcome::Failed,
            Some(ActionReason::Io),
            index as u64 + 1,
        );
    }
}

#[test]
fn listen_connection_reports_each_command_and_not_its_passive_lift() {
    let mut socket = Socket::new();
    let mutes = crate::control_mute::ControlMutes::default();
    mutes.serve(true);
    let (mut client, _incoming, worker) = socket.serve(mutes.clone());
    send(&mut client, json!({"skill":"control","listen":false}));
    let until = Instant::now() + Duration::from_secs(1);
    while mutes.count() == 0 && Instant::now() < until {
        thread::sleep(Duration::from_millis(1));
    }
    assert!(mutes.take());
    assert_eq!(reply(&mut client)["outcome"], "muted");
    socket.event("listen_off", ActionOutcome::Done, None, 1);
    send(
        &mut client,
        json!({"skill":"private-marker-skill","note":"private-marker-text","expires_in_ms":1000}),
    );
    assert_eq!(reply(&mut client)["outcome"], "refused");
    socket.event(
        "note",
        ActionOutcome::Refused,
        Some(ActionReason::Uncertain),
        2,
    );
    send(&mut client, json!({"skill":"control","listen":false}));
    assert_eq!(reply(&mut client)["outcome"], "muted");
    socket.event("listen_off", ActionOutcome::Done, None, 3);
    assert_eq!(mutes.lift_by_hand(), 1);
    assert_eq!(reply(&mut client)["outcome"], "lifted");
    worker.join().unwrap();
    assert!(
        socket
            .events
            .recv(Duration::from_millis(30))
            .unwrap()
            .is_none()
    );
}

#[test]
fn listen_true_early_exit_is_observed_once() {
    let mut socket = Socket::new();
    let (mut client, _incoming, worker) = socket.serve(Default::default());
    send(&mut client, json!({"skill":"control","listen":true}));
    assert_eq!(reply(&mut client)["outcome"], "nothing_held");
    worker.join().unwrap();
    socket.event("listen_on", ActionOutcome::Done, None, 1);
}

#[test]
fn delegated_stream_reports_its_final_typed_outcome_once_without_the_computer_name() {
    let mut socket = Socket::new();
    for (id, outcome, expected) in [
        (1, Outcome::Spoken, (ActionOutcome::Done, None)),
        (
            2,
            Outcome::Refused("private-marker-reason".into()),
            (ActionOutcome::Refused, Some(ActionReason::Uncertain)),
        ),
    ] {
        let (mut client, server) = socket.connect();
        let mut observed = Client::new(&socket.reporter, &server);
        observed.operation(&say::parse(r#"{"skill":"control","stream":{"by":"private-marker-computer"},"expires_in_ms":1000}"#).unwrap());
        let (answer, answered) = mpsc::channel();
        let bus = socket.bus.clone();
        let worker = thread::spawn(move || {
            observed.stream(|| {
                crate::speaker_stream::hold_with(
                    server,
                    answered,
                    Arc::default(),
                    "private-marker-computer".into(),
                    Vec::new(),
                    || Ok(bus),
                    Duration::from_secs(60),
                )
            })
        });
        answer.send(Answer::Begun(123)).unwrap();
        assert_eq!(reply(&mut client)["event"], "stream");
        assert!(
            socket
                .events
                .recv(Duration::from_millis(30))
                .unwrap()
                .is_none()
        );
        let expected_reply: Value = serde_json::from_str(&outcome.line()).unwrap();
        answer.send(Answer::Done(outcome)).unwrap();
        assert_eq!(reply(&mut client), expected_reply);
        worker.join().unwrap();
        socket.event("stream", expected.0, expected.1, id);
    }
}

#[test]
fn final_stream_outcome_is_not_published_before_the_write_attempt() {
    let mut socket = Socket::new();
    let (mut client, mut server) = socket.connect();
    let observed = Client::new(&socket.reporter, &server);
    let (ready, prepared) = mpsc::channel();
    let (go, allowed) = mpsc::channel();
    let worker = thread::spawn(move || {
        observed.stream(|| {
            let outcome = Outcome::Refused("private-marker-reason".into());
            let line = outcome.line();
            ready.send(()).unwrap();
            allowed.recv_timeout(Duration::from_secs(1)).unwrap();
            let written = writeln!(server, "{line}");
            crate::speaker_stream::Reply { outcome, written }
        })
    });
    prepared.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(
        socket
            .events
            .recv(Duration::from_millis(30))
            .unwrap()
            .is_none()
    );
    go.send(()).unwrap();
    assert_eq!(reply(&mut client)["outcome"], "refused");
    worker.join().unwrap();
    socket.event(
        "unknown",
        ActionOutcome::Refused,
        Some(ActionReason::Uncertain),
        1,
    );
}

#[test]
fn delegated_stream_reports_a_closed_client_as_io_even_after_spoken() {
    let mut socket = Socket::new();
    let (client, server) = socket.connect();
    let mut observed = Client::new(&socket.reporter, &server);
    observed.operation(
        &say::parse(
            r#"{"skill":"control","stream":{"by":"private-marker-computer"},"expires_in_ms":1000}"#,
        )
        .unwrap(),
    );
    client.get_ref().shutdown(std::net::Shutdown::Both).unwrap();
    drop(client);
    let (answer, answered) = mpsc::channel();
    answer.send(Answer::Done(Outcome::Spoken)).unwrap();
    let worker = thread::spawn(move || {
        observed.stream(|| {
            crate::speaker_stream::hold_with(
                server,
                answered,
                Arc::default(),
                "private-marker-computer".into(),
                Vec::new(),
                || panic!("no sound bus before begun"),
                Duration::from_secs(60),
            )
        })
    });
    worker.join().unwrap();
    socket.event("stream", ActionOutcome::Failed, Some(ActionReason::Io), 1);
}
