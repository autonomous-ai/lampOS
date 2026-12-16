use super::*;
use crate::say::{AS_WRITTEN, Says, Ticket};
use pai_bus::{action::Client, service::Caller as Peer};
use std::{fs, path::PathBuf, time::Instant};

const WAIT: Duration = Duration::from_secs(4);
const UNIT: &str = "pai-voice.service";

struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Fixture {
    _server: Endpoint,
    client: Client,
    says: Says,
    _root: Root,
}

fn goal() -> Value {
    json!({"skill":"test","text":"Synthetic line.","priority":6,"expires_in_ms":30000})
}

fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !ready() {
        assert!(Instant::now() < deadline, "voice/say timed out");
        thread::sleep(Duration::from_millis(5));
    }
}

impl Fixture {
    fn new() -> Self {
        // Keep the bus subscriber socket paths below the Unix path bound.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = PathBuf::from(format!(
            "/tmp/vsay{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let root = Root(path.clone());
        let bus = Bus::new(&path).unwrap();
        let server = Server::bind_private_for_test(
            &bus,
            NAME,
            TYPE,
            crate::bus_out::SOURCE,
            &[Writer::new(UNIT, "root")],
            Peer {
                pid: std::process::id(),
                uid: 0,
                unit: Some(UNIT.into()),
            },
        )
        .unwrap();
        let (says, ask) = Says::by_hand();
        let lines = Lines {
            ask,
            open: Arc::default(),
            recordings: Arc::new(Recordings::none()),
            folders: Arc::new(Folders {
                sounds: path.clone(),
                clips: path,
            }),
        };
        let endpoint = Endpoint::serve(server, lines).unwrap();
        let client = Client::new_private(&bus, NAME, TYPE, "test").unwrap();
        Self {
            _server: endpoint,
            client,
            says,
            _root: root,
        }
    }

    fn start(&mut self) -> String {
        let id = self.client.goal("one", &goal(), WAIT).unwrap().unwrap();
        until(|| {
            self.says.poll(pai_ipc::monotonic_us());
            self.says.waiting() == 1
        });
        id
    }

    fn take(&mut self) -> Ticket {
        let (turn, priority, ticket, quoted) = self.says.take(pai_ipc::monotonic_us()).unwrap();
        assert_eq!(turn, format!("{AS_WRITTEN} Synthetic line."));
        assert_eq!(priority, 6);
        assert!(!quoted);
        ticket
    }
}

#[test]
fn private_goal_uses_one_ticket_and_only_timing_and_outcome_are_public() {
    let mut f = Fixture::new();
    let id = f.start();
    assert_eq!(f.client.goal("one", &goal(), WAIT).unwrap().unwrap(), id);
    assert_eq!(f.client.status().unwrap(), vec![id.clone()]);
    let ticket = f.take();
    ticket.begun(45);
    let feedback = f.client.feedback(WAIT).unwrap().unwrap();
    assert_eq!(feedback.goal_id, id);
    assert_eq!(feedback.body, json!({"event":"begun","at_us":45}));
    ticket.answer(Outcome::Spoken);
    let result = f.client.result(WAIT).unwrap().unwrap();
    assert_eq!(result.goal_id, id);
    assert_eq!(result.outcome, ResultKind::Succeeded);
    assert_eq!(result.body, json!({"outcome":"spoken"}));
    until(|| f.client.status().unwrap().is_empty());
    f.says.poll(pai_ipc::monotonic_us());
    assert_eq!(f.says.waiting(), 0);
    assert!(
        f.client
            .result(Duration::from_millis(60))
            .unwrap()
            .is_none()
    );
}

#[test]
fn cancel_only_returns_when_the_speaker_ticket_is_retired() {
    let mut f = Fixture::new();
    let id = f.start();
    let ticket = f.take();
    ticket.begun(48);
    thread::scope(|scope| {
        let cancel = scope.spawn(|| f.client.cancel("stop", &id, WAIT));
        until(|| ticket.stopped_by_asker());
        assert!(!cancel.is_finished());
        ticket.answer(Outcome::Dropped(STOPPED_BY_ASKER.into()));
        cancel.join().unwrap().unwrap();
    });
    let result = f.client.result(WAIT).unwrap().unwrap();
    assert_eq!(result.goal_id, id);
    assert_eq!(result.outcome, ResultKind::Cancelled);
    assert_eq!(result.body, json!({"outcome":"cancelled"}));
}

#[test]
fn expiry_is_a_failure_without_a_spoken_line() {
    let mut f = Fixture::new();
    let id = f.start();
    f.says.poll(u64::MAX);
    let result = f.client.result(WAIT).unwrap().unwrap();
    assert_eq!(result.goal_id, id);
    assert_eq!(result.outcome, ResultKind::Failed);
    assert_eq!(result.body, json!({"outcome":"expired"}));
    assert_eq!(f.says.waiting(), 0);
}

#[test]
fn controls_media_and_forged_caller_fields_never_reach_the_queue() {
    let mut f = Fixture::new();
    for (i, body) in [
        json!({"skill":"control","listen":true}),
        json!({"skill":"test","sound":"/invalid","expires_in_ms":1}),
        json!({"skill":"test","text":"a","caller":"cloud","expires_in_ms":1}),
        json!({"skill":"app","text":"a","expires_in_ms":1}),
        json!({"skill":"shutdown","text":"a","expires_in_ms":1}),
        json!({"skill":"test","note":"a","expires_in_ms":0}),
    ]
    .iter()
    .enumerate()
    {
        assert!(
            f.client
                .goal(&format!("bad{i}"), body, WAIT)
                .unwrap()
                .is_err()
        );
    }
    f.says.poll(pai_ipc::monotonic_us());
    assert_eq!(f.says.waiting(), 0);
    assert!(f.client.status().unwrap().is_empty());
}

#[test]
fn shared_capacity_and_outcomes_never_expose_the_words() {
    let open = Arc::new(AtomicUsize::new(MOST_WAITING - 1));
    let slot = Slot::take(&open).unwrap();
    assert!(Slot::take(&open).is_none());
    drop(slot);
    assert_eq!(open.load(Ordering::Acquire), MOST_WAITING - 1);
    for outcome in [
        Outcome::Refused("private".into()),
        Outcome::Dropped("private".into()),
        Outcome::Unsaid("private".into()),
    ] {
        let (kind, code) = terminal(&outcome);
        assert_eq!(kind, ResultKind::Failed);
        assert!(!code.contains("private"));
    }
}

#[test]
fn a_cancelled_waiting_line_never_gets_a_ticket() {
    let mut f = Fixture::new();
    let id = f.start();
    thread::scope(|scope| {
        let cancel = scope.spawn(|| f.client.cancel("stop", &id, WAIT));
        until(|| {
            f.says.poll(pai_ipc::monotonic_us());
            f.says.waiting() == 0
        });
        cancel.join().unwrap().unwrap();
    });
    assert!(f.says.take(pai_ipc::monotonic_us()).is_none());
    assert_eq!(
        f.client.result(WAIT).unwrap().unwrap().outcome,
        ResultKind::Cancelled
    );
}

#[test]
fn installed_say_types_match_the_live_action() {
    use pai_bus::Kind::{Event, Latest};
    let fixture = Fixture::new();
    let bus = Bus::new(&fixture._root.0).unwrap();
    assert_eq!(TYPE, "pai_msgs/Say");
    for (path, expected, kind) in [
        ("goal/request", "pai_msgs/SayGoalRequest", Event),
        ("goal/reply", "pai_msgs/SayGoalReply", Event),
        ("cancel/request", "pai_msgs/SayCancelRequest", Event),
        ("cancel/reply", "pai_msgs/SayCancelReply", Event),
        ("feedback", "pai_msgs/SayFeedback", Event),
        ("result", "pai_msgs/SayResult", Event),
        ("status", "pai_msgs/SayStatus", Latest),
    ] {
        let topic = format!("voice/say/{path}");
        let actual = bus.declaration(&topic).unwrap().unwrap();
        assert_eq!(actual.type_name, expected, "{topic}");
        assert_eq!(actual.version, 1, "{topic}");
        assert_eq!(actual.kind, kind, "{topic}");
    }
}
