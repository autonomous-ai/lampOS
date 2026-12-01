//! Synthetic attention through the real bus and the actual lamp-world entry
//! point. These are input-arrival tests, not camera, acoustic or device tests.
use lamp_bus::{
    Bus, Declaration, Kind, Message, Publisher, Subscriber, kernel_boot_id, monotonic_us,
};
use lamp_msgs::{
    AttentionState, Face, FaceAttention, Faces, FamiliarLevel, HumanAttention, HumanFamiliar,
    Speech, TalkingTo, TurnVerdict, VoiceTurn, WorldState,
};
use lamp_world::read::{Counts, Input, MOST_AT_ONCE, look, unix_ms};
use lamp_world::{HEARTBEAT_US, PUBLISHER, SUBSCRIBER, World};
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(5);
const CAPTURE_US: u64 = 2_000_000;

fn root() -> tempfile::TempDir {
    // Keep the subscriber's Unix socket path below macOS's 104-byte limit.
    tempfile::Builder::new()
        .prefix("wat")
        .tempdir_in("/tmp")
        .unwrap()
}

fn fixture() -> (tempfile::TempDir, Bus) {
    let root = root();
    let bus = Bus::new(root.path())
        .unwrap()
        .lease(Duration::from_millis(300))
        .rescan_every(Duration::ZERO);
    (root, bus)
}

fn eyes(bus: &Bus) -> Publisher {
    let mut publisher = bus
        .publisher_declared(
            HumanAttention::TOPIC,
            &HumanAttention::declaration(),
            HumanAttention::SOURCE,
        )
        .unwrap();
    assert!(
        publisher.stamp_monotonic_clock(),
        "attention requires this host's kernel boot id"
    );
    publisher
}

fn voice(bus: &Bus) -> Publisher {
    // The existing voice publisher does not stamp a kernel clock. Its
    // fresh wall and monotonic timestamps are both required by attention.
    bus.publisher_declared(Speech::TOPICS[0], &Speech::declaration(), "voice")
        .unwrap()
}

fn speech(text: &str) -> Speech {
    Speech {
        text: text.into(),
        finished: false,
        locale: None,
        request: None,
    }
}

fn face(id: &str, facing: Option<bool>, mouth: Option<bool>, known: bool) -> FaceAttention {
    FaceAttention {
        id: id.into(),
        facing_lamp: facing,
        mouth_moving: mouth,
        known,
    }
}

fn observed(faces: Vec<FaceAttention>) -> HumanAttention {
    let value = HumanAttention {
        observed: true,
        faces,
    };
    value.check().unwrap();
    value
}

fn positive() -> HumanAttention {
    observed(vec![face("f1", Some(true), Some(true), true)])
}

fn legacy_faces() -> Faces {
    Faces {
        faces: vec![Face {
            id: "f99".into(),
            xmin: 0.2,
            ymin: 0.2,
            xmax: 0.4,
            ymax: 0.5,
            confidence: 0.9,
            yaw: None,
            facing: Some(true),
            pitch: None,
            looking: None,
            speaking: None,
            follows: None,
        }],
    }
}

struct Reader {
    world: World,
    ears: Vec<(Input, Subscriber)>,
    counts: Counts,
}

impl Reader {
    fn new(bus: &Bus, inputs: &[Input]) -> Self {
        assert!(kernel_boot_id().is_some(), "no current kernel boot id");
        Self {
            world: World::with_attention(true),
            ears: inputs
                .iter()
                .map(|&input| {
                    let (topic, type_name) = input.topic_and_type();
                    (
                        input,
                        bus.subscribe_typed(topic, SUBSCRIBER, type_name).unwrap(),
                    )
                })
                .collect(),
            counts: Counts::default(),
        }
    }

    fn poll(&mut self) -> WorldState {
        look(
            &mut self.world,
            &mut self.ears,
            kernel_boot_id(),
            &mut self.counts,
        );
        let state = self.world.snapshot(monotonic_us(), false);
        state.check().unwrap();
        state
    }

    fn until(
        &mut self,
        mut meanwhile: impl FnMut(),
        done: impl Fn(&WorldState) -> bool,
    ) -> WorldState {
        let deadline = Instant::now() + DEADLINE;
        loop {
            meanwhile();
            let state = self.poll();
            if done(&state) {
                return state;
            }
            assert!(
                Instant::now() < deadline,
                "world did not reach the expected state: {state:?}; {:?}",
                self.counts
            );
            thread::sleep(POLL);
        }
    }
}

fn unknown(state: &WorldState) {
    assert_eq!(state.attention, Some(AttentionState::Unknown), "{state:?}");
    assert_eq!(
        (state.people_in_view, state.known_in_view, state.facing_lamp),
        (0, 0, 0),
        "{state:?}"
    );
    assert_eq!(state.talking_to, TalkingTo::Unknown, "{state:?}");
}

#[test]
fn missing_empty_unavailable_and_malformed_are_not_the_same_observation() {
    let (_root, bus) = fixture();
    let mut reader = Reader::new(&bus, &[Input::Attention, Input::Heard]);
    unknown(&reader.poll());

    let mut eyes = eyes(&bus);
    let mut voice = voice(&bus);
    eyes.publish_json(monotonic_us(), &observed(vec![]))
        .unwrap();
    let empty = reader.poll();
    assert_eq!(empty.attention, Some(AttentionState::Observed));
    assert_eq!(
        (empty.people_in_view, empty.known_in_view, empty.facing_lamp),
        (0, 0, 0)
    );

    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    voice
        .publish_json(monotonic_us(), &speech("synthetic line"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);

    eyes.publish_json(monotonic_us(), &HumanAttention::default())
        .unwrap();
    unknown(&reader.poll());
    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    assert_eq!(
        reader.poll().talking_to,
        TalkingTo::Unknown,
        "unavailable retires heard evidence"
    );

    voice
        .publish_json(monotonic_us(), &speech("another synthetic line"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);
    eyes.publish_bytes(monotonic_us(), lamp_bus::JSON, b"{not json")
        .unwrap();
    unknown(&reader.poll());
    assert_eq!(reader.counts.unreadable, 1);
    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    assert_eq!(
        reader.poll().talking_to,
        TalkingTo::Unknown,
        "malformed retires heard evidence"
    );

    voice
        .publish_json(monotonic_us(), &speech("one more synthetic line"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);
    eyes.publish_json(monotonic_us(), &observed(vec![]))
        .unwrap();
    assert_eq!(reader.poll().attention, Some(AttentionState::Observed));
    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    assert_eq!(
        reader.poll().talking_to,
        TalkingTo::Unknown,
        "empty retires heard evidence"
    );
}

#[test]
fn full_attention_counts_override_legacy_and_only_one_tracks_conjunction_means_lamp() {
    let (_root, bus) = fixture();
    let mut reader = Reader::new(
        &bus,
        &[
            Input::Attention,
            Input::Faces,
            Input::Familiar,
            Input::Heard,
            Input::Turn,
        ],
    );
    let mut eyes = eyes(&bus);
    let mut voice = voice(&bus);
    let mut faces = bus
        .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
        .unwrap();
    let mut familiar = bus
        .publisher_declared(HumanFamiliar::TOPIC, &HumanFamiliar::declaration(), "eyes")
        .unwrap();
    let mut turns = bus
        .publisher_declared(VoiceTurn::TOPIC, &VoiceTurn::declaration(), "voice")
        .unwrap();
    faces.publish_json(monotonic_us(), &legacy_faces()).unwrap();
    familiar
        .publish_json(
            monotonic_us(),
            &HumanFamiliar {
                level: Some(FamiliarLevel::Close),
            },
        )
        .unwrap();
    unknown(&reader.poll());

    eyes.publish_json(
        monotonic_us(),
        &observed(vec![
            face("f1", Some(true), Some(true), true),
            face("f2", Some(false), None, true),
            face("f3", Some(true), Some(false), false),
        ]),
    )
    .unwrap();
    let visual = reader.poll();
    assert_eq!(
        (
            visual.people_in_view,
            visual.known_in_view,
            visual.facing_lamp
        ),
        (3, 2, 2)
    );
    assert_eq!(
        visual.talking_to,
        TalkingTo::Unknown,
        "mouth motion alone is not speech"
    );
    voice
        .publish_json(monotonic_us(), &speech("synthetic private canary"))
        .unwrap();
    let addressed = reader.poll();
    assert_eq!(addressed.talking_to, TalkingTo::Lamp);
    let json = serde_json::to_value(addressed).unwrap();
    for private in [
        "faces",
        "id",
        "text",
        "request",
        "mouth_moving",
        "facing_mouth",
    ] {
        assert!(json.get(private).is_none(), "{json}");
    }
    assert!(!json.to_string().contains("synthetic private canary"));

    // Facing and mouth movement on different tracks cannot be joined.
    // Neither a held-back nor an answered turn can supply missing evidence.
    for verdict in [TurnVerdict::HeldBack, TurnVerdict::Answered] {
        eyes.publish_json(
            monotonic_us(),
            &observed(vec![
                face("f1", Some(true), Some(false), true),
                face("f2", Some(false), Some(true), true),
            ]),
        )
        .unwrap();
        turns
            .publish_json(
                monotonic_us(),
                &VoiceTurn {
                    request: 1,
                    verdict,
                },
            )
            .unwrap();
        let ambiguous = reader.poll();
        assert_eq!(ambiguous.attention, Some(AttentionState::Observed));
        assert_eq!(
            (
                ambiguous.people_in_view,
                ambiguous.known_in_view,
                ambiguous.facing_lamp
            ),
            (2, 2, 1)
        );
        assert_eq!(ambiguous.talking_to, TalkingTo::Unknown, "{ambiguous:?}");
    }
}

#[test]
fn captures_expire_with_an_alive_source_or_a_foreign_source_keeping_the_topic_alive() {
    for retain_eyes in [true, false] {
        let (_root, bus) = fixture();
        let mut reader = Reader::new(&bus, &[Input::Attention]);
        let mut eyes = Some(eyes(&bus));
        let mut foreign = bus
            .publisher_declared(
                HumanAttention::TOPIC,
                &HumanAttention::declaration(),
                "foreign",
            )
            .unwrap();
        assert!(foreign.stamp_monotonic_clock());
        // A complete capture already 1.2 s old is still admissible. Its
        // publisher's heartbeat, or another publisher, must not renew it.
        let captured = monotonic_us() - 1_200_000;
        eyes.as_mut()
            .unwrap()
            .publish_json(captured, &positive())
            .unwrap();
        assert_eq!(reader.poll().attention, Some(AttentionState::Observed));
        if !retain_eyes {
            drop(eyes.take());
        }
        let expired = reader.until(
            || {
                if let Some(eyes) = &mut eyes {
                    eyes.alive().unwrap();
                }
                foreign.alive().unwrap();
            },
            |state| state.attention == Some(AttentionState::Unknown),
        );
        unknown(&expired);
        assert!(monotonic_us() >= captured + CAPTURE_US);
        assert!(
            !reader.ears[0].1.source_gone(),
            "the topic still has a live publisher"
        );
        assert_eq!(reader.counts.received, 1, "heartbeats are not observations");
    }
}

#[test]
fn a_foreign_observation_retires_evidence_without_poisoning_the_next_eyes_capture() {
    let (_root, bus) = fixture();
    let mut reader = Reader::new(&bus, &[Input::Attention, Input::Heard]);
    let mut eyes = eyes(&bus);
    let mut voice = voice(&bus);
    let mut foreign = bus
        .publisher_declared(
            HumanAttention::TOPIC,
            &HumanAttention::declaration(),
            "foreign",
        )
        .unwrap();
    assert!(foreign.stamp_monotonic_clock());
    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    voice
        .publish_json(monotonic_us(), &speech("synthetic line"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);

    foreign.publish_json(monotonic_us(), &positive()).unwrap();
    unknown(&reader.poll());
    assert_eq!(reader.counts.refused, 1);
    assert_eq!(bus.publishers(HumanAttention::TOPIC).unwrap().len(), 2);
    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    let recovered = reader.poll();
    assert_eq!(recovered.attention, Some(AttentionState::Observed));
    assert_eq!(recovered.talking_to, TalkingTo::Unknown);
    voice
        .publish_json(monotonic_us(), &speech("new synthetic line"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);
}

#[test]
fn source_loss_and_restart_with_reused_f1_cannot_reuse_the_old_heard_line() {
    let (_root, bus) = fixture();
    let mut reader = Reader::new(&bus, &[Input::Attention, Input::Heard]);
    let mut first = eyes(&bus);
    let mut voice = voice(&bus);
    let old_boot = first.boot().to_owned();
    let captured = monotonic_us();
    first.publish_json(captured, &positive()).unwrap();
    voice
        .publish_json(monotonic_us(), &speech("synthetic old sitting"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);
    drop(first);
    let gone = reader.until(
        || voice.alive().unwrap(),
        |state| state.attention == Some(AttentionState::Unknown),
    );
    unknown(&gone);
    assert!(
        monotonic_us() < captured + CAPTURE_US,
        "source loss must clear before capture expiry"
    );

    let mut again = eyes(&bus);
    assert_ne!(again.boot(), old_boot);
    // A retained capture from before SourceGone cannot become current just
    // because a new publisher has a new boot and starts its seq at one.
    again.publish_json(captured, &positive()).unwrap();
    unknown(&reader.poll());
    assert_eq!(reader.counts.late, 1);
    again.publish_json(monotonic_us(), &positive()).unwrap();
    let new_sitting = reader.poll();
    assert_eq!(new_sitting.attention, Some(AttentionState::Observed));
    assert_eq!(new_sitting.talking_to, TalkingTo::Unknown);
    let prior_line = monotonic_us();
    voice
        .publish_json(prior_line, &speech("synthetic new sitting"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);

    // Also restart between two looks: no SourceGone notice is needed to
    // retire the old sitting. The bus's publisher boot supplies the cut.
    let previous_boot = again.boot().to_owned();
    drop(again);
    let mut quick = eyes(&bus);
    assert_ne!(quick.boot(), previous_boot);
    quick.publish_json(monotonic_us(), &positive()).unwrap();
    // Delivery after the restart does not make an older captured line new.
    // Its bus sequence is new, so the world's capture barrier must refuse it.
    voice
        .publish_json(prior_line, &speech("synthetic delayed old line"))
        .unwrap();
    let late_before = reader.counts.late;
    let restarted = reader.poll();
    assert_eq!(restarted.attention, Some(AttentionState::Observed));
    assert_eq!(restarted.talking_to, TalkingTo::Unknown);
    assert_eq!(reader.counts.late, late_before + 1);
}

#[test]
fn loss_of_voice_or_empty_or_unreadable_words_retires_only_the_address_claim() {
    let (_root, bus) = fixture();
    let mut reader = Reader::new(&bus, &[Input::Attention, Input::Heard]);
    let mut eyes = eyes(&bus);
    let mut first = voice(&bus);
    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    first
        .publish_json(monotonic_us(), &speech("synthetic line"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);
    drop(first);
    let gone = reader.until(
        || eyes.alive().unwrap(),
        |state| state.talking_to == TalkingTo::Unknown,
    );
    assert_eq!(gone.attention, Some(AttentionState::Observed));
    assert_eq!((gone.people_in_view, gone.facing_lamp), (1, 1));

    let mut again = voice(&bus);
    for text in ["", "  !?  "] {
        again
            .publish_json(monotonic_us(), &speech("synthetic new line"))
            .unwrap();
        assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);
        again.publish_json(monotonic_us(), &speech(text)).unwrap();
        assert_eq!(reader.poll().talking_to, TalkingTo::Unknown);
    }
    again
        .publish_json(monotonic_us(), &speech("synthetic final line"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);
    again
        .publish_bytes(monotonic_us(), lamp_bus::JSON, b"[]")
        .unwrap();
    let unreadable = reader.poll();
    assert_eq!(unreadable.attention, Some(AttentionState::Observed));
    assert_eq!(unreadable.talking_to, TalkingTo::Unknown);
    assert_eq!(reader.counts.unreadable, 1);
}

#[test]
fn unstamped_legacy_heard_needs_fresh_wall_and_monotonic_ages_and_the_voice_source() {
    for case in [
        "fresh",
        "old_wall",
        "future_wall",
        "old_monotonic",
        "future_monotonic",
        "foreign",
    ] {
        let (_root, bus) = fixture();
        let mut reader = Reader::new(&bus, &[Input::Attention, Input::Heard]);
        let mut eyes = eyes(&bus);
        eyes.publish_json(monotonic_us(), &positive()).unwrap();
        assert_eq!(reader.poll().attention, Some(AttentionState::Observed));
        let wall = match case {
            "old_wall" => unix_ms() - 5_000,
            "future_wall" => unix_ms() + 5_000,
            _ => unix_ms(),
        };
        let voice_bus = bus.clone().clocks(move || wall, monotonic_us);
        let mut voice = voice_bus
            .publisher_declared(
                Speech::TOPICS[0],
                &Speech::declaration(),
                if case == "foreign" {
                    "foreign"
                } else {
                    "voice"
                },
            )
            .unwrap();
        let at = match case {
            "old_monotonic" => monotonic_us() - CAPTURE_US,
            "future_monotonic" => monotonic_us() + CAPTURE_US,
            _ => monotonic_us(),
        };
        voice.publish_json(at, &speech("synthetic words")).unwrap();
        let state = reader.poll();
        assert_eq!(state.attention, Some(AttentionState::Observed), "{case}");
        assert_eq!(
            state.talking_to,
            if case == "fresh" {
                TalkingTo::Lamp
            } else {
                TalkingTo::Unknown
            },
            "{case}: {state:?}"
        );
        if case != "fresh" {
            assert_eq!(
                reader.counts.refused + reader.counts.late,
                1,
                "{case}: {:?}",
                reader.counts
            );
        }
    }
}

#[test]
fn the_complete_attention_declaration_is_required_even_with_a_good_payload() {
    let correct = HumanAttention::declaration();
    let wrong = [
        Declaration {
            version: correct.version + 1,
            ..correct.clone()
        },
        Declaration {
            kind: Kind::Event,
            ..correct.clone()
        },
        Declaration {
            period_ms: None,
            ..correct.clone()
        },
        Declaration {
            period_ms: Some(1_000),
            ..correct.clone()
        },
        Declaration {
            lifespan_ms: None,
            ..correct.clone()
        },
        Declaration {
            lifespan_ms: Some(2_001),
            ..correct.clone()
        },
    ];
    for declaration in wrong {
        let (_root, bus) = fixture();
        let mut eyes = bus
            .publisher_declared(HumanAttention::TOPIC, &declaration, HumanAttention::SOURCE)
            .unwrap();
        assert!(eyes.stamp_monotonic_clock());
        // Make the expiry in the envelope correct: the reader must still
        // refuse a topic whose full declaration is not the contract.
        eyes.expires_after(Some(HumanAttention::LASTS));
        let mut reader = Reader::new(&bus, &[Input::Attention]);
        eyes.publish_json(monotonic_us(), &positive()).unwrap();
        unknown(&reader.poll());
        assert_eq!(reader.counts.refused, 1, "{declaration:?}");
        assert_eq!(reader.counts.received, 0, "{declaration:?}");
    }
}

#[test]
fn a_missing_clock_wrong_expiry_or_non_json_envelope_clears_a_positive_observation() {
    for case in ["unstamped", "no_expiry", "long_expiry", "encoding"] {
        let (_root, bus) = fixture();
        let mut reader = Reader::new(&bus, &[Input::Attention]);
        let mut good = eyes(&bus);
        good.publish_json(monotonic_us(), &positive()).unwrap();
        assert_eq!(reader.poll().attention, Some(AttentionState::Observed));
        let mut bad = bus
            .publisher_declared(
                HumanAttention::TOPIC,
                &HumanAttention::declaration(),
                HumanAttention::SOURCE,
            )
            .unwrap();
        if case != "unstamped" {
            assert!(bad.stamp_monotonic_clock());
        }
        match case {
            "no_expiry" => bad.expires_after(None),
            "long_expiry" => bad.expires_after(Some(Duration::from_millis(2_001))),
            _ => {}
        }
        let payload = serde_json::to_vec(&positive()).unwrap();
        bad.publish_bytes(
            monotonic_us(),
            if case == "encoding" {
                "bytes"
            } else {
                lamp_bus::JSON
            },
            &payload,
        )
        .unwrap();
        unknown(&reader.poll());
        assert_eq!(reader.counts.refused, 1, "{case}");
    }
}

#[test]
fn a_burst_never_exposes_an_intermediate_positive_and_each_look_is_bounded() {
    let (_root, bus) = fixture();
    let mut eyes = eyes(&bus);
    let mut reader = Reader::new(&bus, &[Input::Attention]);
    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    assert_eq!(reader.poll().attention, Some(AttentionState::Observed));
    // Linux may drop queued datagrams before the reader's 64-message cap;
    // macOS can hold this entire burst. In either case the retained tail
    // is unavailable, and a partial drain cannot assert an earlier face.
    for _ in 0..MOST_AT_ONCE * 4 {
        eyes.publish_json(monotonic_us(), &positive()).unwrap();
    }
    eyes.publish_json(monotonic_us(), &HumanAttention::default())
        .unwrap();
    let received_before = reader.ears[0].1.statistics().received;
    let mut drained = false;
    for _ in 0..6 {
        let before = reader.ears[0].1.statistics().received;
        unknown(&reader.poll());
        let taken = reader.ears[0].1.statistics().received - before;
        assert!(
            taken <= MOST_AT_ONCE as u64,
            "one look took {taken} messages"
        );
        if taken == 0 {
            drained = true;
            break;
        }
    }
    assert!(
        drained,
        "the finite burst did not finish in six bounded looks"
    );
    assert!(reader.ears[0].1.statistics().received > received_before);
    // Exactly 64 messages in the final drain is also conservatively
    // unknown: the reader need not accept that tail to discard evidence.
    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    assert_eq!(reader.poll().attention, Some(AttentionState::Observed));
}

/// Every child has a cleanup owner before the first assertion can fail.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Running {
    fn start(root: &Path, world: Option<&str>, attention: Option<&str>) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lamp-world"));
        command.env_clear();
        if let Some(value) = world {
            command.env("LAMP_WORLD", value);
        }
        if let Some(value) = attention {
            command.env("LAMP_WORLD_ATTENTION", value);
        }
        Self(
            command
                .args(["--zone", "UTC", "--bus-root"])
                .arg(root)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    }

    fn stderr_after_exit(&mut self) -> String {
        assert!(
            self.0.try_wait().unwrap().is_some(),
            "never block reading a live child's pipe"
        );
        let mut text = String::new();
        if let Some(mut stderr) = self.0.stderr.take() {
            stderr.read_to_string(&mut text).unwrap();
        }
        text
    }

    fn wait(&mut self) -> ExitStatus {
        let deadline = Instant::now() + DEADLINE;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "lamp-world did not exit in 3 s");
            thread::sleep(POLL);
        }
    }

    fn alive(&mut self) {
        if let Some(status) = self.0.try_wait().unwrap() {
            panic!("lamp-world exited: {status}: {}", self.stderr_after_exit());
        }
    }

    fn kill(&mut self) {
        self.0.kill().unwrap();
        self.wait();
    }
}

fn next_world(
    child: &mut Running,
    subscriber: &mut Subscriber,
    done: impl Fn(&WorldState) -> bool,
) -> (Message, WorldState) {
    let deadline = Instant::now() + DEADLINE;
    let mut last = None;
    loop {
        child.alive();
        if let Some(message) = subscriber.recv(Duration::from_millis(25)).unwrap() {
            assert_eq!(message.header.source, PUBLISHER);
            assert!(!message.expired);
            let state: WorldState = message.parse().unwrap();
            state.check().unwrap();
            if done(&state) {
                return (message, state);
            }
            last = Some(state);
        }
        assert!(
            Instant::now() < deadline,
            "no expected world/state in 3 s; last: {last:?}"
        );
    }
}

fn program_bus(root: &tempfile::TempDir) -> Bus {
    // The child uses the default source lease; every process on its root
    // must agree. Only the in-process Reader fixtures shorten that lease.
    Bus::new(root.path()).unwrap().rescan_every(Duration::ZERO)
}

#[test]
fn the_program_preserves_unknown_versus_observed_empty_in_world_state_json() {
    let root = root();
    let bus = program_bus(&root);
    let mut states = bus
        .subscribe_typed(WorldState::TOPIC, "test", WorldState::TYPE)
        .unwrap();
    let mut child = Running::start(root.path(), Some("on"), Some("on"));
    let (missing, state) = next_world(&mut child, &mut states, |_| true);
    unknown(&state);
    assert_eq!(missing.json().unwrap()["attention"], "unknown");

    let mut eyes = eyes(&bus);
    let captured = monotonic_us();
    eyes.publish_json(captured, &observed(vec![])).unwrap();
    let (empty, state) = next_world(&mut child, &mut states, |state| {
        state.attention == Some(AttentionState::Observed) && state.at_ms >= captured / 1_000
    });
    assert_eq!(empty.json().unwrap()["attention"], "observed");
    assert_eq!(
        (state.people_in_view, state.known_in_view, state.facing_lamp),
        (0, 0, 0)
    );

    let captured = monotonic_us();
    eyes.publish_json(captured, &HumanAttention::default())
        .unwrap();
    let (unavailable, state) = next_world(&mut child, &mut states, |state| {
        state.attention == Some(AttentionState::Unknown) && state.at_ms >= captured / 1_000
    });
    unknown(&state);
    let value = unavailable.json().unwrap();
    assert_eq!(value["attention"], "unknown");
    assert_eq!(value["talking_to"], "unknown");
    // Zero counts alone cannot distinguish unavailable vision from an empty room.
    // The explicit closed availability field must survive actual bus publication.
    for key in ["people_in_view", "known_in_view", "facing_lamp"] {
        assert_eq!(value[key], empty.json().unwrap()[key]);
    }
    child.kill();
}

#[test]
fn attention_cannot_start_the_program_when_world_itself_is_off() {
    for setting in [None, Some("off")] {
        let root = root();
        let untouched = root.path().join("bus");
        let mut child = Running::start(&untouched, setting, Some("on"));
        let status = child.wait();
        let stderr = child.stderr_after_exit();
        assert!(status.success(), "{status}: {stderr}");
        assert!(stderr.contains("nothing started"), "{stderr}");
        assert!(
            !untouched.exists(),
            "an off program must not create its bus"
        );
    }
}

#[test]
fn the_program_defaults_attention_off_and_subscribes_only_for_the_exact_on_value() {
    for setting in [None, Some("off"), Some("ON"), Some("1")] {
        let root = root();
        let bus = program_bus(&root);
        let mut states = bus
            .subscribe_typed(WorldState::TOPIC, "test", WorldState::TYPE)
            .unwrap();
        let mut child = Running::start(root.path(), Some("on"), setting);
        let (first, state) = next_world(&mut child, &mut states, |_| true);
        assert_eq!(state.attention, None, "{setting:?}");
        assert!(first.json().unwrap().get("attention").is_none());
        assert_eq!(first.header.expires_ms, Some(3_000));
        assert!(bus.subscribers(HumanAttention::TOPIC).unwrap().is_empty());
        assert!(!root.path().join(HumanAttention::TOPIC).exists());
        for input in Input::ALL
            .into_iter()
            .filter(|input| *input != Input::Attention)
        {
            let subscribers = bus.subscribers(input.topic_and_type().0).unwrap();
            assert_eq!(
                subscribers.len(),
                1,
                "{setting:?}: {input:?}: {subscribers:?}"
            );
        }

        let mut eyes = eyes(&bus);
        eyes.publish_json(monotonic_us(), &positive()).unwrap();
        let mut faces = bus
            .publisher_declared(Faces::TOPIC, &Faces::declaration(), "eyes")
            .unwrap();
        faces.publish_json(monotonic_us(), &legacy_faces()).unwrap();
        let (legacy, state) =
            next_world(&mut child, &mut states, |state| state.people_in_view == 1);
        assert_eq!(state.attention, None);
        assert!(legacy.json().unwrap().get("attention").is_none());
        assert!(bus.subscribers(HumanAttention::TOPIC).unwrap().is_empty());
        child.kill();
    }
}

#[test]
fn the_enabled_program_subscribes_and_reports_first_and_warm_arrival_latency() {
    let root = root();
    let bus = program_bus(&root);
    let mut states = bus
        .subscribe_typed(WorldState::TOPIC, "test", WorldState::TYPE)
        .unwrap();
    let mut child = Running::start(root.path(), Some("on"), Some("on"));
    let (first, state) = next_world(&mut child, &mut states, |_| true);
    unknown(&state);
    assert_eq!(first.header.clock.as_deref(), kernel_boot_id());
    for input in Input::ALL {
        let subscribers = bus.subscribers(input.topic_and_type().0).unwrap();
        assert_eq!(subscribers.len(), 1, "{input:?}: {subscribers:?}");
    }
    let mut eyes = eyes(&bus);
    let mut voice = voice(&bus);
    let mut samples = Vec::new();
    for index in 0..12 {
        let count = if index % 2 == 0 { 1 } else { 2 };
        let value = observed(
            (1..=count)
                .map(|number| face(&format!("f{number}"), Some(true), Some(true), true))
                .collect(),
        );
        let captured = monotonic_us();
        eyes.publish_json(captured, &value).unwrap();
        voice
            .publish_json(monotonic_us(), &speech("synthetic timing input"))
            .unwrap();
        let (message, state) = next_world(&mut child, &mut states, |state| {
            state.attention == Some(AttentionState::Observed)
                && state.people_in_view == count
                && state.talking_to == TalkingTo::Lamp
                && state.at_ms >= captured / 1_000
        });
        assert!(message.header.at_us >= captured);
        assert_eq!((state.known_in_view, state.facing_lamp), (count, count));
        assert!(message.header.expires_ms.is_some_and(|ms| ms <= 2_000));
        assert_eq!(message.header.clock.as_deref(), kernel_boot_id());
        // The synthetic timestamp is taken immediately before bus publish;
        // receipt includes local publishing, the world loop and output IPC.
        samples.push(monotonic_us() - captured);
    }
    eprintln!(
        "synthetic input publish -> world/state receipt (us): first={}, warm={:?}; not acoustic latency",
        samples[0],
        &samples[1..]
    );
    child.kill();
}

#[test]
fn newer_evidence_renews_the_programs_short_lease_without_changing_counts() {
    let root = root();
    let bus = program_bus(&root);
    let mut states = bus
        .subscribe_typed(WorldState::TOPIC, "test", WorldState::TYPE)
        .unwrap();
    let mut child = Running::start(root.path(), Some("on"), Some("on"));
    next_world(&mut child, &mut states, |_| true);
    let mut eyes = eyes(&bus);
    let mut voice = voice(&bus);
    eyes.publish_json(monotonic_us() - 1_300_000, &positive())
        .unwrap();
    voice
        .publish_json(monotonic_us(), &speech("synthetic short lease"))
        .unwrap();
    let (short, before) = next_world(&mut child, &mut states, |state| {
        state.talking_to == TalkingTo::Lamp
    });
    assert!(short.header.expires_ms.unwrap() <= 700, "{short:?}");

    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    let (renewed, after) = next_world(&mut child, &mut states, |state| {
        state.seq > before.seq && state.talking_to == TalkingTo::Lamp
    });
    assert!(
        lamp_world::same(&before, &after),
        "only evidence age changed"
    );
    assert!(
        renewed.header.expires_ms.unwrap() > short.header.expires_ms.unwrap(),
        "new evidence must extend the short lease: {short:?}; {renewed:?}"
    );
    // This tests the functional renewal path before the ordinary one-second
    // heartbeat; it makes no sub-100 ms scheduling or acoustic claim.
    assert!(
        renewed.header.at_us - short.header.at_us < HEARTBEAT_US,
        "unchanged counts waited for the heartbeat instead of renewing: {short:?}; {renewed:?}"
    );
    child.kill();
}

#[test]
fn a_stopped_programs_retained_positive_expires_with_its_capture() {
    let root = root();
    let bus = program_bus(&root);
    let mut states = bus
        .subscribe_typed(WorldState::TOPIC, "test", WorldState::TYPE)
        .unwrap();
    let mut child = Running::start(root.path(), Some("on"), Some("on"));
    next_world(&mut child, &mut states, |_| true);
    let mut eyes = eyes(&bus);
    let mut voice = voice(&bus);
    let captured = monotonic_us() - 1_000_000;
    eyes.publish_json(captured, &positive()).unwrap();
    let heard = monotonic_us();
    voice
        .publish_json(heard, &speech("synthetic retained line"))
        .unwrap();
    let (message, _) = next_world(&mut child, &mut states, |state| {
        state.talking_to == TalkingTo::Lamp
    });
    let expiry_ms = message.header.expires_ms.unwrap();
    assert!(expiry_ms <= 1_000, "{message:?}");
    let deadline_us = message.header.at_us + expiry_ms * 1_000;
    assert!(deadline_us <= captured + CAPTURE_US);
    assert!(deadline_us <= heard + CAPTURE_US);
    assert_eq!(message.header.clock.as_deref(), kernel_boot_id());

    // A publisher sends the datagram before writing its retained latest.
    // Stop only once this exact publication is retained, so killing the
    // process cannot interrupt that write and leave the previous Unknown.
    let retain_deadline = Instant::now() + DEADLINE;
    loop {
        child.alive();
        if let Some(kept) = bus.latest(WorldState::TOPIC).unwrap() {
            assert_eq!(kept.header.boot, message.header.boot);
            if kept.header.seq == message.header.seq {
                break;
            }
        }
        assert!(
            Instant::now() < retain_deadline,
            "received world/state sequence {} was not retained in 3 s",
            message.header.seq
        );
        thread::sleep(POLL);
    }
    child.kill();

    let retained = bus.latest(WorldState::TOPIC).unwrap().unwrap();
    assert_eq!(
        retained.parse::<WorldState>().unwrap().talking_to,
        TalkingTo::Lamp
    );
    let sequence = retained.header.seq;
    let deadline = Instant::now() + DEADLINE;
    loop {
        let kept = bus.latest(WorldState::TOPIC).unwrap().unwrap();
        assert_eq!(kept.header.seq, sequence, "world published after its exit");
        if kept.expired {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "retained address claim outlived its evidence"
        );
        thread::sleep(POLL);
    }
    // The bus allows its documented transport expiry grace. Once it ends,
    // a new reader receives no positive; inspection still labels it old.
    let mut newcomer = bus
        .subscribe_typed(WorldState::TOPIC, "late", WorldState::TYPE)
        .unwrap();
    assert!(newcomer.recv(Duration::ZERO).unwrap().is_none());
    assert!(newcomer.latest().unwrap().unwrap().expired);
}

// The two queued-boundary regressions from Reviewer-three (#9183).
fn queued_boundary(boundary: HumanAttention) {
    let (_root, bus) = fixture();
    let mut reader = Reader::new(&bus, &[Input::Attention, Input::Heard]);
    let mut eyes = eyes(&bus);
    let mut voice = voice(&bus);
    eyes.publish_json(monotonic_us(), &positive()).unwrap();
    voice
        .publish_json(monotonic_us(), &speech("synthetic prior line"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);
    let before = reader.counts.received;

    // Both captures wait in the subscriber before a single production look.
    // The new track has no new heard line following the retirement boundary.
    eyes.publish_json(monotonic_us(), &boundary).unwrap();
    eyes.publish_json(
        monotonic_us(),
        &observed(vec![face("f2", Some(true), Some(true), false)]),
    )
    .unwrap();
    let recovered = reader.poll();
    assert_eq!(recovered.attention, Some(AttentionState::Observed));
    assert_eq!((recovered.people_in_view, recovered.facing_lamp), (1, 1));
    assert_eq!(
        recovered.talking_to,
        TalkingTo::Unknown,
        "queued retirement boundary must clear the prior heard line; boundary={boundary:?}, received_delta={}",
        reader.counts.received - before
    );
}

#[test]
fn queued_unavailable_then_positive_retires_prior_heard() {
    queued_boundary(HumanAttention::default());
}

#[test]
fn queued_empty_then_positive_retires_prior_heard() {
    queued_boundary(observed(vec![]));
}

#[test]
fn a_refused_declaration_retires_words_captured_before_the_read() {
    let (_root, bus) = fixture();
    let mut declaration = HumanAttention::declaration();
    declaration.version += 1;
    let mut bad = bus
        .publisher_declared(HumanAttention::TOPIC, &declaration, "eyes")
        .unwrap();
    assert!(bad.stamp_monotonic_clock());
    let mut reader = Reader::new(&bus, &[Input::Attention, Input::Heard]);
    let queued_heard = monotonic_us();
    bad.publish_json(monotonic_us(), &positive()).unwrap();
    unknown(&reader.poll());
    assert_eq!(reader.counts.refused, 1);
    drop(bad);

    let mut good = eyes(&bus);
    good.publish_json(monotonic_us(), &positive()).unwrap();
    assert_eq!(reader.poll().attention, Some(AttentionState::Observed));
    let mut voice = voice(&bus);
    voice
        .publish_json(queued_heard, &speech("synthetic queued words"))
        .unwrap();
    let state = reader.poll();
    assert_eq!(state.attention, Some(AttentionState::Observed));
    assert_eq!(state.talking_to, TalkingTo::Unknown);
    assert_eq!(reader.counts.late, 1);
    voice
        .publish_json(monotonic_us(), &speech("synthetic new words"))
        .unwrap();
    assert_eq!(reader.poll().talking_to, TalkingTo::Lamp);
}
