use super::*;
use pai_body::{gesture::Mood, moves::Priority};
use pai_bus::{Bus, Subscriber};
use pai_msgs::{ActionDone, ActionServer};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

const PRIVATE: &str = "private_intake_marker";
const NO_EVENT: Duration = Duration::from_millis(40);

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct SocketTest {
    door: Door,
    sender: UnixDatagram,
    subscriber: Subscriber,
    server: ActionServer,
    next_id: u64,
    _root: Scratch,
}

impl SocketTest {
    fn new(server: ActionServer, enabled: bool) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        // Short enough for a Unix socket path on macOS as well as Linux.
        let root = Scratch(PathBuf::from(format!(
            "/tmp/body-intake-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        let bus = Bus::new(&root.0).unwrap();
        let reporter = if enabled {
            Reporter::new(&bus, server).unwrap()
        } else {
            Reporter::default()
        };
        let subscriber = bus
            .subscribe_typed(ActionDone::TOPIC, "intake", ActionDone::TYPE)
            .unwrap();
        let (sender, receiver) = UnixDatagram::pair().unwrap();
        sender.set_nonblocking(true).unwrap();
        receiver.set_nonblocking(true).unwrap();
        // Leave credentials absent unless a test explicitly enables them.
        // This also exercises the fail-closed path when no caller is known.
        let door = Door::new(receiver, reporter);
        Self {
            door,
            sender,
            subscriber,
            server,
            next_id: 1,
            _root: root,
        }
    }

    fn send(&self, bytes: &[u8]) {
        assert_eq!(self.sender.send(bytes).unwrap(), bytes.len());
    }

    fn receipt(
        &mut self,
        operation: &str,
        outcome: ActionOutcome,
        reason: Option<ActionReason>,
    ) -> ActionDone {
        let message = self
            .subscriber
            .recv(Duration::from_secs(2))
            .unwrap()
            .expect("one receipt for the consumed command");
        let event = ActionDone::from_message(&message).unwrap();
        assert_eq!(event.server, self.server);
        assert_eq!(message.header.source, self.server.source());
        assert_eq!(event.operation, operation);
        assert_eq!(event.outcome, outcome);
        assert_eq!(event.reason, reason);
        assert_eq!(event.request_id, self.next_id);
        self.next_id += 1;
        let payload = std::str::from_utf8(&message.payload).unwrap();
        assert!(!payload.contains(PRIVATE), "private input reached the bus");
        let object = message.json().unwrap();
        let keys = object.as_object().unwrap();
        assert!(keys.keys().all(|key| matches!(
            key.as_str(),
            "server" | "caller" | "operation" | "outcome" | "reason" | "elapsed_us" | "request_id"
        )));
        // Datagram wire behavior is still fire-and-forget, without an ACK.
        assert_eq!(
            self.sender.recv(&mut [0; 1]).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        event
    }

    fn no_event(&mut self) {
        assert!(self.subscriber.recv(NO_EVENT).unwrap().is_none());
    }
}

fn move_datagram(step_ms: u32) -> Vec<u8> {
    let frames: Vec<_> = (0..=30)
        .map(|at| [15 - (at - 15_i32).abs(), 0, 0, 0, 0])
        .collect();
    serde_json::to_vec(&serde_json::json!({
        "move": {"name": PRIVATE, "step_ms": step_ms, "frames": frames},
        "source": format!("skill:{PRIVATE}"),
        "priority": "skill"
    }))
    .unwrap()
}

#[test]
fn mood_socket_reports_each_accepted_kind_once_without_names_or_content() {
    let mut test = SocketTest::new(ActionServer::BodyMood, true);
    let moves = pai_body::moves::Loaded::default();
    let mut sent = pai_body::moves::Sent::default();
    let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
    for (bytes, operation) in [
        (br#"{"mood":"listening","level":3}"#.to_vec(), "mood"),
        (br#"{"quiet":true}"#.to_vec(), "quiet"),
        (br#"{"quiet":false}"#.to_vec(), "quiet"),
        (
            format!(r#"{{"gesture":"nod","source":"{PRIVATE}","priority":"person"}}"#).into_bytes(),
            "gesture",
        ),
        (move_datagram(50), "move"),
    ] {
        test.send(&bytes);
        let intake = test
            .door
            .mood(&mut buffer, &moves, &mut sent, true, None)
            .unwrap();
        match operation {
            "mood" => assert_eq!(intake.heard, Heard::Mood(Mood::Listening, 3)),
            "quiet" => assert!(matches!(intake.heard, Heard::Quiet(_))),
            _ => assert!(matches!(intake.heard, Heard::Gesture(_))),
        }
        assert_eq!(intake.length, bytes.len());
        assert_eq!(&buffer[..intake.length], bytes);
        assert_eq!(
            test.receipt(operation, ActionOutcome::Done, None).caller,
            ActionCaller::Unknown,
            "a source in JSON is not a credential"
        );
        test.no_event();
    }
}

#[test]
fn mood_socket_refuses_invalid_unknown_and_unplayable_commands_once() {
    let mut test = SocketTest::new(ActionServer::BodyMood, true);
    let moves = pai_body::moves::Loaded::default();
    let mut sent = pai_body::moves::Sent::default();
    let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
    for (bytes, operation) in [
        (PRIVATE.as_bytes().to_vec(), "unknown"),
        (Vec::new(), "unknown"),
        (
            format!(r#"{{"gesture":"{PRIVATE}"}}"#).into_bytes(),
            "unknown",
        ),
        (br#"{"mood":"listening","level":256}"#.to_vec(), "unknown"),
        (
            br#"{"quiet":true,"name":"private_intake_marker"}"#.to_vec(),
            "unknown",
        ),
        (move_datagram(5), "move"),
        (
            br#"{"move":{"name":"private_intake_marker"}}"#.to_vec(),
            "move",
        ),
    ] {
        test.send(&bytes);
        let intake = test
            .door
            .mood(&mut buffer, &moves, &mut sent, true, None)
            .unwrap();
        assert!(matches!(
            intake.heard,
            Heard::Dropped(_) | Heard::Refused(_, _)
        ));
        assert!(intake.selection.is_none());
        test.receipt(
            operation,
            ActionOutcome::Refused,
            Some(ActionReason::BadRequest),
        );
        test.no_event();
    }
    // An empty nonblocking socket is not another consumed command.
    let error = test
        .door
        .mood(&mut buffer, &moves, &mut sent, true, None)
        .err()
        .unwrap();
    assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
    test.no_event();
}

#[test]
fn arbitration_reports_the_actual_intake_choice_and_never_revises_an_earlier_receipt() {
    let mut test = SocketTest::new(ActionServer::BodyMood, true);
    let moves = pai_body::moves::Loaded::default();
    let mut sent = pai_body::moves::Sent::default();
    let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
    let mut held = None;
    for (priority, outcome, reason) in [
        ("conversation", ActionOutcome::Done, None),
        ("skill", ActionOutcome::Refused, Some(ActionReason::Busy)),
        ("person", ActionOutcome::Done, None),
    ] {
        test.send(
            format!(r#"{{"gesture":"nod","source":"{PRIVATE}","priority":"{priority}"}}"#)
                .as_bytes(),
        );
        let intake = test
            .door
            .mood(&mut buffer, &moves, &mut sent, true, held)
            .unwrap();
        let selection = intake.selection.unwrap();
        if outcome == ActionOutcome::Refused {
            assert_eq!(Some(selection.kept), held);
            assert!(selection.dropped.is_some());
        } else {
            assert_eq!(selection.kept.1, intake.asker.priority());
        }
        held = Some(selection.kept);
        test.receipt("gesture", outcome, reason);
        test.no_event();
    }
    assert_eq!(held.unwrap().1, Priority::Person);
}

#[test]
fn gaze_socket_reports_each_sight_and_malformed_datagram_once() {
    let mut test = SocketTest::new(ActionServer::BodyGaze, true);
    let mut buffer = [0; 160];
    for bytes in [
        &br#"{"face":{"x":0.25,"y":-0.5,"size":0.2,"turned":0.0}}"#[..],
        br#"{"face":null}"#,
    ] {
        test.send(bytes);
        let GazeIntake::Seen(seen) = test.door.gaze(&mut buffer).unwrap() else {
            panic!("valid sight was changed by observation");
        };
        assert_eq!(seen, serde_json::from_slice(bytes).unwrap());
        assert_eq!(
            test.receipt("gaze", ActionOutcome::Done, None).caller,
            ActionCaller::Unknown
        );
        test.no_event();
    }
    for bytes in [
        PRIVATE.as_bytes(),
        b"",
        br#"{"face":null,"name":"private_intake_marker"}"#,
    ] {
        test.send(bytes);
        assert!(matches!(
            test.door.gaze(&mut buffer).unwrap(),
            GazeIntake::Invalid
        ));
        test.receipt(
            "gaze",
            ActionOutcome::Refused,
            Some(ActionReason::BadRequest),
        );
        test.no_event();
    }
    assert_eq!(
        test.door.gaze(&mut buffer).err().unwrap().kind(),
        io::ErrorKind::WouldBlock
    );
    test.no_event();
}

#[test]
fn observation_off_preserves_socket_intake_without_receipts() {
    let moves = pai_body::moves::Loaded::default();
    let mut sent = pai_body::moves::Sent::default();
    let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
    let mut moods = SocketTest::new(ActionServer::BodyMood, false);
    for (bytes, expected) in [
        (
            &br#"{"mood":"reading","level":128,"toward":0.5}"#[..],
            Heard::Mood(Mood::Reading, 128),
        ),
        (
            br#"{"gesture":"nod"}"#,
            Heard::Gesture(&pai_body::clips::NOD),
        ),
    ] {
        moods.send(bytes);
        let intake = moods
            .door
            .mood(&mut buffer, &moves, &mut sent, false, None)
            .unwrap();
        assert_eq!(intake.heard, expected);
        moods.no_event();
    }
    let mut gaze = SocketTest::new(ActionServer::BodyGaze, false);
    gaze.send(br#"{"face":null}"#);
    assert!(matches!(
        gaze.door.gaze(&mut [0; 160]).unwrap(),
        GazeIntake::Seen(_)
    ));
    gaze.no_event();
}

#[test]
fn legacy_gaze_truncation_is_not_changed_by_observation() {
    let mut test = SocketTest::new(ActionServer::BodyGaze, true);
    let mut bytes = br#"{"face":null}"#.to_vec();
    bytes.resize(160, b' ');
    bytes.extend_from_slice(PRIVATE.as_bytes());
    test.send(&bytes);
    // Plain recv historically accepts a valid JSON prefix padded to the
    // receive buffer. Adding observation must not change that protocol.
    assert!(matches!(
        test.door.gaze(&mut [0; 160]).unwrap(),
        GazeIntake::Seen(_)
    ));
    test.receipt("gaze", ActionOutcome::Done, None);
    test.no_event();
}

// macOS refuses datagrams over 2 KiB before intake; Linux can send one
// beyond the production mood buffer's 16 KiB bound.
#[cfg(target_os = "linux")]
#[test]
fn an_oversized_mood_is_consumed_and_reported_only_once() {
    let mut test = SocketTest::new(ActionServer::BodyMood, true);
    let moves = pai_body::moves::Loaded::default();
    let mut sent = pai_body::moves::Sent::default();
    let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
    test.send(&vec![b' '; buffer.len() + 1]);
    assert!(matches!(
        test.door
            .mood(&mut buffer, &moves, &mut sent, false, None)
            .unwrap()
            .heard,
        Heard::Dropped(_)
    ));
    test.receipt(
        "unknown",
        ActionOutcome::Refused,
        Some(ActionReason::BadRequest),
    );
    test.no_event();
}

#[test]
fn first_and_repeated_socket_intake_latency() {
    let mut test = SocketTest::new(ActionServer::BodyMood, true);
    let moves = pai_body::moves::Loaded::default();
    let mut sent = pai_body::moves::Sent::default();
    let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
    let mut timings = Vec::new();
    for _ in 0..256 {
        test.send(br#"{"mood":"listening","level":3}"#);
        // Socket data is already waiting: receive through parsing and the
        // receipt's try_send. Bus publication is outside this measurement.
        let start = Instant::now();
        assert!(matches!(
            test.door
                .mood(&mut buffer, &moves, &mut sent, false, None)
                .unwrap()
                .heard,
            Heard::Mood(Mood::Listening, 3)
        ));
        timings.push(start.elapsed());
        test.receipt("mood", ActionOutcome::Done, None);
    }
    test.no_event();
    let first = timings.remove(0);
    timings.sort_unstable();
    eprintln!(
        "body mood socket receive-to-intake (host, 256 calls): first={}us repeat_p99={}us max={}us",
        first.as_micros(),
        timings[(timings.len() * 99 / 100).min(timings.len() - 1)].as_micros(),
        timings.last().unwrap().as_micros()
    );
}

/// A door that judges who sent each request, on a real socket that passes
/// credentials, and a bus beside it, all under a scratch folder.
struct Judged {
    door: Door,
    path: PathBuf,
    bus: Bus,
    _root: Scratch,
}

fn ourselves() -> u32 {
    rustix::process::geteuid().as_raw()
}

impl Judged {
    /// `own`: the user let in as the developer's own; the lamp's user is one
    /// no test process runs as.
    fn new(own: Option<u32>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let root = Scratch(PathBuf::from(format!(
            "/tmp/body-senders-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        std::fs::create_dir_all(&root.0).unwrap();
        let path = root.0.join("mood.sock");
        let socket = pai_ipc::caller::bind_passing_credentials(&path).unwrap();
        socket.set_nonblocking(true).unwrap();
        let door = Door::judging(
            socket,
            Reporter::default(),
            crate::senders::Judge::new(Some(u32::MAX - 1), own),
        );
        let bus = Bus::new(root.0.join("bus")).unwrap();
        Self {
            door,
            path,
            bus,
            _root: root,
        }
    }

    fn send(&self, bytes: &[u8]) {
        let _ = UnixDatagram::unbound().unwrap().send_to(bytes, &self.path);
    }

    fn heard(&self, buffer: &mut [u8]) -> Heard {
        let moves = pai_body::moves::Loaded::default();
        let mut sent = pai_body::moves::Sent::default();
        self.door
            .mood(buffer, &moves, &mut sent, false, None)
            .unwrap()
            .heard
    }
}

const LISTENING: &[u8] = br#"{"mood":"listening","level":3}"#;

#[test]
fn a_user_the_body_does_not_serve_is_dropped_and_counted_never_let_through() {
    let test = Judged::new(None);
    let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
    test.send(LISTENING);
    assert!(
        matches!(test.heard(&mut buffer), Heard::Dropped(why) if why.contains("does not serve"))
    );
    let line = test
        .door
        .said(Instant::now() + Duration::from_secs(61))
        .unwrap();
    assert!(line.contains("1 sender's user not served"), "{line}");
    assert!(!line.contains("listening"), "a count, never the payload");
}

#[test]
fn the_developers_own_user_is_let_in_when_the_body_was_told_to() {
    let test = Judged::new(Some(ourselves()));
    let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
    test.send(LISTENING);
    assert!(matches!(
        test.heard(&mut buffer),
        Heard::Mood(Mood::Listening, 3)
    ));
    assert_eq!(
        test.door.said(Instant::now() + Duration::from_secs(61)),
        None
    );
}

#[test]
fn a_request_on_the_topic_is_judged_by_its_senders_credentials() {
    for (own, served) in [(None, false), (Some(ourselves()), true)] {
        let test = Judged::new(own);
        let mut requests = Requests::on(&test.bus).unwrap();
        let mut publisher = test
            .bus
            .publisher(Requests::TOPIC, pai_bus::Kind::Event, "voice")
            .unwrap();
        publisher
            .publish_bytes(1, pai_bus::JSON, LISTENING)
            .unwrap();
        let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
        let (length, peer) = requests.next(&mut buffer).unwrap().unwrap();
        let named = peer.as_ref().expect("the kernel names who published");
        assert_eq!(
            (named.pid, named.uid),
            (std::process::id(), ourselves()),
            "the kernel's word for who published"
        );
        let moves = pai_body::moves::Loaded::default();
        let mut sent = pai_body::moves::Sent::default();
        let heard = test
            .door
            .mood_from(&buffer[..length], peer, &moves, &mut sent, false, None)
            .unwrap()
            .heard;
        assert_eq!(matches!(heard, Heard::Mood(Mood::Listening, 3)), served);
    }
}

/// A value the topic kept (a file) names no sender: dropped, never let in.
#[test]
fn a_request_that_comes_with_no_sender_named_is_dropped() {
    let test = Judged::new(Some(ourselves()));
    let mut publisher = test
        .bus
        .publisher(Requests::TOPIC, pai_bus::Kind::Latest, "voice")
        .unwrap();
    publisher
        .publish_bytes(1, pai_bus::JSON, LISTENING)
        .unwrap();
    // Subscribing after: the value comes from the kept file.
    let mut requests = Requests::on(&test.bus).unwrap();
    let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
    let (length, peer) = requests.next(&mut buffer).unwrap().unwrap();
    assert_eq!(peer, None);
    let moves = pai_body::moves::Loaded::default();
    let mut sent = pai_body::moves::Sent::default();
    let heard = test
        .door
        .mood_from(&buffer[..length], peer, &moves, &mut sent, false, None)
        .unwrap()
        .heard;
    assert!(matches!(heard, Heard::Dropped(_)));
}

/// A flood on the topic and on the socket: one step's intake reads at most
/// its bound from each, so what else a step does (a stop, a hand on the
/// lamp, a let-go) waits for at most that many judged requests, and the rest
/// of the flood is left for later steps.
#[test]
fn a_flood_on_the_topic_and_the_socket_is_bounded_per_step() {
    let test = Judged::new(Some(ourselves()));
    let mut requests = Requests::on(&test.bus).unwrap();
    let mut publisher = test
        .bus
        .publisher(Requests::TOPIC, pai_bus::Kind::Event, "voice")
        .unwrap();
    for seq in 1..=2_000u64 {
        let _ = publisher.publish_bytes(seq, pai_bus::JSON, LISTENING);
    }
    for _ in 0..500 {
        test.send(LISTENING);
    }
    let moves = pai_body::moves::Loaded::default();
    let mut sent = pai_body::moves::Sent::default();
    let mut buffer = vec![0; pai_body::moves::MOST_DATAGRAM];
    let mut steps = Vec::new();
    for _ in 0..5 {
        let (mut from_socket, mut from_topic) = (0, 0);
        let started = Instant::now();
        let mut socket_done = false;
        for round in 0..(SOCKET_EACH_STEP + TOPIC_EACH_STEP) {
            let socket = round < SOCKET_EACH_STEP && !socket_done;
            if socket {
                match test.door.mood(&mut buffer, &moves, &mut sent, false, None) {
                    Ok(_) => from_socket += 1,
                    Err(_) => socket_done = true,
                }
            } else {
                match requests.next(&mut buffer).unwrap() {
                    Some((length, peer)) => {
                        test.door
                            .mood_from(&buffer[..length], peer, &moves, &mut sent, false, None)
                            .unwrap();
                        from_topic += 1;
                    }
                    None => break,
                }
            }
        }
        steps.push(started.elapsed());
        assert_eq!(
            (from_socket, from_topic),
            (SOCKET_EACH_STEP, TOPIC_EACH_STEP)
        );
    }
    steps.sort_unstable();
    eprintln!(
        "body intake under a flood of 2,000 topic requests and 500 datagrams: one step's intake, judged, 5 steps: median={}us max={}us",
        steps[2].as_micros(),
        steps[4].as_micros()
    );
    // The body's step is 20 ms: a whole flooded step's intake, judged, takes
    // a small part of it.
    assert!(
        steps[4] < Duration::from_millis(10),
        "a flooded step's intake took {:?}",
        steps[4]
    );
}

/// What a sender may claim is its unit's ceiling, not its payload's, all the
/// way through the intake: a hand-made `Caller` for pai-addons that claims
/// the person's priority and `replace` comes back idle, with no `replace`,
/// while pai-skills' own `replace` is kept and its claim of `person` comes
/// back at the conversation's level.
#[test]
fn a_claim_above_the_senders_unit_is_lowered_on_the_way_in() {
    let test = Judged::new(None);
    let moves = pai_body::moves::Loaded::default();
    let asked = br#"{"gesture":"nod","priority":"person","replace":true}"#;
    for (unit, priority, replace) in [
        ("pai-addons.service", Priority::Idle, false),
        ("pai-skills.service", Priority::Conversation, true),
        ("pai-bridge.service", Priority::Conversation, true),
        ("pai-voice.service", Priority::Conversation, false),
    ] {
        let named = Caller {
            pid: 4242,
            uid: u32::MAX - 1,
            unit: Some(unit.to_owned()),
        };
        let mut sent = pai_body::moves::Sent::default();
        let taken = test
            .door
            .mood_from(asked, Some(named), &moves, &mut sent, false, None)
            .unwrap();
        assert!(matches!(taken.heard, Heard::Gesture(_)), "{unit}");
        assert_eq!(taken.asker.priority(), priority, "{unit}");
        assert_eq!(taken.asker.replace, replace, "{unit}");
    }
}

/// The bridge claiming the person's or safety's priority is lowered to the
/// conversation's, not refused (the SDK lead, #10592), and counted: the
/// minute's line says how many claims were lowered, with no payload in it.
#[test]
fn a_bridge_claim_of_safety_or_person_is_lowered_and_counted_not_refused() {
    let test = Judged::new(None);
    let moves = pai_body::moves::Loaded::default();
    for claimed in ["safety", "person"] {
        let asked = format!(r#"{{"gesture":"nod","priority":"{claimed}"}}"#);
        let named = Caller {
            pid: 4242,
            uid: u32::MAX - 1,
            unit: Some("pai-bridge.service".to_owned()),
        };
        let mut sent = pai_body::moves::Sent::default();
        let taken = test
            .door
            .mood_from(
                asked.as_bytes(),
                Some(named),
                &moves,
                &mut sent,
                false,
                None,
            )
            .unwrap();
        assert!(
            matches!(taken.heard, Heard::Gesture(_)),
            "{claimed}: let in"
        );
        assert_eq!(taken.asker.priority(), Priority::Conversation, "{claimed}");
    }
    let line = test
        .door
        .said(std::time::Instant::now() + std::time::Duration::from_secs(61))
        .expect("the lowered claims are said once a minute");
    assert!(
        line.contains("2 claims lowered to the sender's ceiling"),
        "{line}"
    );
    assert!(
        !line.contains("nod") && !line.contains("person"),
        "no payload: {line}"
    );
}
