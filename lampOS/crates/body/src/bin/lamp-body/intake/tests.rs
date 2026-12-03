use super::*;
use lamp_body::{gesture::Mood, moves::Priority};
use lamp_bus::{Bus, Subscriber};
use lamp_msgs::{ActionDone, ActionServer};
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
    fn new(server: ActionServer, caller_caps: bool, enabled: bool) -> Self {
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
        let door = Door::new(receiver, caller_caps, Some(990), reporter);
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
    let mut test = SocketTest::new(ActionServer::BodyMood, false, true);
    let moves = lamp_body::moves::Loaded::default();
    let mut sent = lamp_body::moves::Sent::default();
    let mut buffer = vec![0; lamp_body::moves::MOST_DATAGRAM];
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
    let mut test = SocketTest::new(ActionServer::BodyMood, false, true);
    let moves = lamp_body::moves::Loaded::default();
    let mut sent = lamp_body::moves::Sent::default();
    let mut buffer = vec![0; lamp_body::moves::MOST_DATAGRAM];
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
        // A well-formed ask of a gesture this body doesn't have is told back
        // on `body/gesture` (#9484); its receipt is the same refusal.
        assert!(matches!(
            intake.heard,
            Heard::Dropped(_) | Heard::Refused(_, _) | Heard::Unknown(_)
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
    let mut test = SocketTest::new(ActionServer::BodyMood, false, true);
    let moves = lamp_body::moves::Loaded::default();
    let mut sent = lamp_body::moves::Sent::default();
    let mut buffer = vec![0; lamp_body::moves::MOST_DATAGRAM];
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
fn caller_caps_still_cap_unknown_callers_without_turning_a_cap_into_a_refusal() {
    let mut test = SocketTest::new(ActionServer::BodyMood, true, true);
    let moves = lamp_body::moves::Loaded::default();
    let mut sent = lamp_body::moves::Sent::default();
    let mut buffer = vec![0; lamp_body::moves::MOST_DATAGRAM];
    let bytes =
        format!(r#"{{"gesture":"nod","source":"lamp-voice/{PRIVATE}","priority":"person"}}"#);
    test.send(bytes.as_bytes());
    let intake = test
        .door
        .mood(&mut buffer, &moves, &mut sent, true, None)
        .unwrap();
    assert_eq!(intake.asker.priority(), Priority::Idle);
    assert_eq!(
        intake.cut,
        Some(("unknown".into(), Priority::Person, Priority::Idle))
    );
    assert_eq!(
        test.receipt("gesture", ActionOutcome::Done, None).caller,
        ActionCaller::Unknown
    );
    test.no_event();
    // The same capped request loses to an earlier conversation request.
    test.send(bytes.as_bytes());
    let held = Some((&lamp_body::clips::NOD, Priority::Conversation));
    let intake = test
        .door
        .mood(&mut buffer, &moves, &mut sent, true, held)
        .unwrap();
    assert_eq!(Some(intake.selection.unwrap().kept), held);
    test.receipt("gesture", ActionOutcome::Refused, Some(ActionReason::Busy));
    test.no_event();
}

#[test]
fn gaze_socket_reports_each_sight_and_malformed_datagram_once() {
    let mut test = SocketTest::new(ActionServer::BodyGaze, false, true);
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
fn gaze_caller_denial_is_observed_before_parsing_without_trusting_json_identity() {
    let mut test = SocketTest::new(ActionServer::BodyGaze, true, true);
    for bytes in [
        &br#"{"face":null}"#[..],
        br#"{"face":null,"source":"lamp-eyes/private_intake_marker"}"#,
    ] {
        test.send(bytes);
        assert!(matches!(
            test.door.gaze(&mut [0; 160]).unwrap(),
            GazeIntake::Denied(None)
        ));
        assert_eq!(
            test.receipt(
                "gaze",
                ActionOutcome::Refused,
                Some(ActionReason::NotAllowed)
            )
            .caller,
            ActionCaller::Unknown
        );
        test.no_event();
    }
}

#[test]
fn observation_off_preserves_socket_intake_without_receipts() {
    let moves = lamp_body::moves::Loaded::default();
    let mut sent = lamp_body::moves::Sent::default();
    let mut buffer = vec![0; lamp_body::moves::MOST_DATAGRAM];
    let mut moods = SocketTest::new(ActionServer::BodyMood, false, false);
    for (bytes, expected) in [
        (
            &br#"{"mood":"reading","level":128,"toward":0.5}"#[..],
            Heard::Mood(Mood::Reading, 128),
        ),
        (
            br#"{"gesture":"nod"}"#,
            Heard::Gesture(&lamp_body::clips::NOD),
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
    let mut gaze = SocketTest::new(ActionServer::BodyGaze, false, false);
    gaze.send(br#"{"face":null}"#);
    assert!(matches!(
        gaze.door.gaze(&mut [0; 160]).unwrap(),
        GazeIntake::Seen(_)
    ));
    gaze.no_event();
}

#[test]
fn legacy_gaze_truncation_without_caller_caps_is_not_changed_by_observation() {
    let mut test = SocketTest::new(ActionServer::BodyGaze, false, true);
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
    let mut test = SocketTest::new(ActionServer::BodyMood, false, true);
    let moves = lamp_body::moves::Loaded::default();
    let mut sent = lamp_body::moves::Sent::default();
    let mut buffer = vec![0; lamp_body::moves::MOST_DATAGRAM];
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

#[cfg(target_os = "linux")]
#[test]
fn truncated_credential_datagrams_are_consumed_refused_and_reported_once() {
    for server in [ActionServer::BodyMood, ActionServer::BodyGaze] {
        let mut test = SocketTest::new(server, true, true);
        caller::pass_credentials(&test.door.socket).unwrap();
        let mut buffer = vec![
            0;
            if server == ActionServer::BodyMood {
                lamp_body::moves::MOST_DATAGRAM
            } else {
                160
            }
        ];
        test.send(&vec![b' '; buffer.len() + 1]);
        let error = match server {
            ActionServer::BodyMood => test
                .door
                .mood(
                    &mut buffer,
                    &lamp_body::moves::Loaded::default(),
                    &mut lamp_body::moves::Sent::default(),
                    false,
                    None,
                )
                .err()
                .unwrap(),
            _ => test.door.gaze(&mut buffer).err().unwrap(),
        };
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        let operation = if server == ActionServer::BodyMood {
            "unknown"
        } else {
            "gaze"
        };
        test.receipt(
            operation,
            ActionOutcome::Refused,
            Some(ActionReason::BadRequest),
        );
        test.no_event();
        assert_eq!(
            test.door.gaze(&mut buffer).err().unwrap().kind(),
            io::ErrorKind::WouldBlock
        );
        test.no_event();
    }
}

#[cfg(target_os = "linux")]
#[test]
fn socket_credentials_keep_the_existing_gaze_permission_decision() {
    let mut test = SocketTest::new(ActionServer::BodyGaze, true, true);
    caller::pass_credentials(&test.door.socket).unwrap();
    test.send(br#"{"face":null}"#);
    let intake = test.door.gaze(&mut [0; 160]).unwrap();
    let me = Caller {
        pid: std::process::id(),
        uid: rustix::process::getuid().as_raw(),
        unit: std::fs::read_to_string("/proc/self/cgroup")
            .ok()
            .and_then(|text| caller::unit_of(&text)),
    };
    let (outcome, reason) = if sight_from(Some(&me), Some(990)) {
        assert!(matches!(intake, GazeIntake::Seen(_)));
        (ActionOutcome::Done, None)
    } else {
        assert!(matches!(intake, GazeIntake::Denied(Some(ref who)) if who == &me));
        (ActionOutcome::Refused, Some(ActionReason::NotAllowed))
    };
    assert_eq!(
        test.receipt("gaze", outcome, reason).caller,
        Reporter::caller(Some(&me))
    );
    test.no_event();
}

#[test]
fn first_and_repeated_socket_intake_latency() {
    let mut test = SocketTest::new(ActionServer::BodyMood, false, true);
    let moves = lamp_body::moves::Loaded::default();
    let mut sent = lamp_body::moves::Sent::default();
    let mut buffer = vec![0; lamp_body::moves::MOST_DATAGRAM];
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
