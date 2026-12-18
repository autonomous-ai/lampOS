//! Recorded sequences of the inputs, replayed into [`World`], each with the
//! snapshot the moment should give; and the bus's own messages and notices,
//! taken as pai-world takes them ([`read::feed`], [`read::look`]).
use super::*;
use crate::read::{Clock, Counts, Input, feed, look};
use pai_bus::{Bus, Header, Kind, Message, Subscriber, monotonic_us};
use pai_msgs::{ClockStamp, Face, FamiliarLevel};
use std::thread;
use std::time::{Duration, Instant};

const S: u64 = 1_000_000;
/// The lamp's monotonic clock at the start of every sequence.
const T0: u64 = 1_000 * S;
/// The wall clock then, in ms.
const UNIX: u64 = 1_900_000_000_000;
/// This boot's id, as the replayed slide readings are stamped.
const BOOT: &str = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";

fn face(id: &str, facing: bool) -> Face {
    Face {
        id: id.into(),
        xmin: 0.2,
        ymin: 0.2,
        xmax: 0.4,
        ymax: 0.5,
        confidence: 0.9,
        yaw: None,
        facing: Some(facing),
        pitch: None,
        looking: None,
        speaking: None,
        follows: None,
    }
}

fn faces(list: Vec<Face>) -> Faces {
    Faces { faces: list }
}

fn speech(text: &str, finished: bool, request: u64) -> Speech {
    Speech {
        text: text.into(),
        finished,
        locale: None,
        request: Some(request),
    }
}

fn state(voice: Voice) -> VoiceState {
    VoiceState { state: voice }
}

fn reply(text: &str, request: u64) -> SaidLine {
    SaidLine {
        text: text.into(),
        by: LineBy::Lamp,
        source: LineSource::Reply,
        app: None,
        request: Some(request),
        cut: false,
        scope: None,
    }
}

fn fixed(text: &str) -> SaidLine {
    SaidLine {
        text: text.into(),
        by: LineBy::Lamp,
        source: LineSource::Exact,
        app: None,
        request: None,
        cut: false,
        scope: None,
    }
}

/// A sound reading of the slide as the voice sends it, stamped `at` on
/// [`BOOT`]: read 1 ms before, good for 40 ms. Not known: no switch read.
fn reading(at: u64, physical_muted: Option<bool>) -> MicrophonePrivacy {
    MicrophonePrivacy {
        stamp: ClockStamp {
            clock_id: BOOT.into(),
            at_us: at,
            sequence: 7,
        },
        session_id: "0123456789abcdef".into(),
        controller_boot: "0123456789abcdef0123456789abcdef".into(),
        microphone_generation: 1,
        observed_us: if physical_muted.is_some() {
            at - 1_000
        } else {
            0
        },
        expires_at_us: at + 40_000,
        permitted: physical_muted == Some(false),
        physical_muted,
        no_slide: false,
    }
}

/// A message on `topic` as the bus gives it, stamped `at`.
fn message(topic: &str, type_name: &str, at: u64, value: serde_json::Value) -> Message {
    Message {
        header: Header {
            topic: topic.into(),
            kind: Kind::Latest,
            enc: pai_bus::JSON.into(),
            type_name: Some(type_name.into()),
            source: "voice".into(),
            boot: "0123456789abcdef".into(),
            seq: 1,
            at_us: at,
            at_unix_ms: UNIX,
            expires_ms: None,
            clock: None,
        },
        payload: serde_json::to_vec(&value).unwrap(),
        gap: 0,
        publisher_restarted: false,
        expired: false,
    }
}

/// `privacy` as the voice publishes it on `voice/privacy`, sent at
/// `unix_ms`: its header agrees with the lease.
fn sent(privacy: &MicrophonePrivacy, unix_ms: u64) -> Message {
    let mut sent = message(
        MicrophonePrivacy::TOPIC,
        MicrophonePrivacy::TYPE,
        privacy.stamp.at_us,
        serde_json::to_value(privacy).unwrap(),
    );
    sent.header.boot = privacy.session_id.clone();
    sent.header.seq = privacy.stamp.sequence;
    sent.header.at_unix_ms = unix_ms;
    sent.header.expires_ms = Some(50);
    sent
}

fn state_message(voice: Voice, at: u64) -> Message {
    message(
        VoiceState::TOPIC,
        VoiceState::TYPE,
        at,
        serde_json::to_value(state(voice)).unwrap(),
    )
}

/// The clocks at `at`, on [`BOOT`].
fn clock_at(at: u64) -> Clock<'static> {
    Clock {
        boot: Some(BOOT),
        now_us: at,
        now_unix_ms: UNIX + (at - T0) / 1_000,
    }
}

/// A bus of its own, under a short path in `/tmp` (a socket's path is
/// short), with a lease of 300 ms and every publisher finding every
/// subscriber at once. Removed when the test ends.
fn bus() -> (tempfile::TempDir, Bus) {
    let root = tempfile::Builder::new()
        .prefix("wld")
        .tempdir_in("/tmp")
        .unwrap();
    let bus = Bus::new(root.path())
        .unwrap()
        .lease(Duration::from_millis(300))
        .rescan_every(Duration::ZERO);
    (root, bus)
}

/// Looks, with `meanwhile` done before each look, until the moment now is
/// `done`: at most 2 s, less than [`VOICE_STATE_US`], so it is the bus's
/// word that does it and not a state's age.
fn until(
    world: &mut World,
    ears: &mut [(Input, Subscriber)],
    mut meanwhile: impl FnMut(),
    done: impl Fn(&WorldState) -> bool,
) -> WorldState {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut counts = Counts::default();
    loop {
        meanwhile();
        look(world, ears, None, &mut counts);
        let now = world.snapshot(monotonic_us(), false);
        if done(&now) {
            assert_eq!(counts.unreadable + counts.failing, 0, "{counts:?}");
            return now;
        }
        assert!(Instant::now() < deadline, "never came: {now:?}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn due(pending: u32) -> ScheduleDue {
    serde_json::from_value(serde_json::json!({
        "stamp": {"clock_id": "boot", "at_us": 1, "sequence": 1},
        "store_id": "store",
        "revision": 1,
        "enabled": true,
        "ready": true,
        "pending": pending,
        "waiting_for_clock": 0,
    }))
    .expect("a ScheduleDue")
}

#[test]
fn a_call_and_an_answer_then_a_follow_up_in_the_window() {
    let mut world = World::new();
    world.faces(&faces(vec![face("f1", true)]), T0);
    world.name_heard(T0);
    world.voice_state(&state(Voice::Listening), T0);
    world.heard(&speech("what time is it", true, 7), T0 + 2 * S);
    world.voice_state(&state(Voice::Thinking), T0 + 2 * S);
    world.voice_state(&state(Voice::Speaking), T0 + 4 * S);
    let speaking = world.snapshot(T0 + 5 * S, false);
    assert_eq!(speaking.window_left_ms, 20_000, "{speaking:?}");
    assert_eq!(speaking.lamp_last_spoke_ms_ago, Some(0));
    world.said(&speech("It's ten past three.", true, 7), T0 + 5 * S);
    world.line(&reply("It's ten past three.", 7), T0 + 6 * S);
    world.voice_state(&state(Voice::Listening), T0 + 6 * S);
    // The eyes look again and again: the face is still in view.
    world.faces(&faces(vec![face("f1", true)]), T0 + 9 * S);

    let after = world.snapshot(T0 + 10 * S, false);
    assert!(after.check().is_ok(), "{after:?}");
    assert_eq!(after.people_in_view, 1);
    assert_eq!(after.facing_lamp, 1);
    assert_eq!(after.talking_to, TalkingTo::Lamp);
    assert_eq!(after.lamp_last_spoke_kind, Some(SpokeKind::Answer));
    assert_eq!(after.lamp_last_spoke_ms_ago, Some(4_000));
    assert_eq!(after.window_left_ms, 16_000);
    assert!(after.conversation_open);

    // A follow-up 12 s after the answer ended is inside the window.
    world.heard(&speech("and tomorrow", true, 8), T0 + 18 * S);
    let follow = world.snapshot(T0 + 18 * S, false);
    assert!(follow.someone_talking);
    assert_eq!(follow.window_left_ms, 8_000);

    // 20 s after the lamp's words, with nothing since, the window is shut.
    world.voice_state(&state(Voice::Resting), T0 + 19 * S);
    let shut = world.snapshot(T0 + 27 * S, false);
    assert_eq!(shut.window_left_ms, 0);
    assert!(!shut.conversation_open, "{shut:?}");
}

#[test]
fn a_reminder_said_opens_the_window_for_a_reply() {
    let mut world = World::new();
    world.faces(&faces(vec![face("f1", true)]), T0);
    world.due(&due(1), T0);
    world.voice_state(&state(Voice::Speaking), T0 + S);
    world.line(&fixed("Time to drink some water."), T0 + S);
    world.voice_state(&state(Voice::Resting), T0 + 3 * S);

    let after = world.snapshot(T0 + 5 * S, false);
    assert!(after.check().is_ok(), "{after:?}");
    assert_eq!(after.lamp_last_spoke_kind, Some(SpokeKind::Reminder));
    assert_eq!(after.lamp_last_spoke_ms_ago, Some(2_000));
    // The owner's window after the lamp's own reminders (#9133): a reply
    // needs no "Hey Lamp".
    assert_eq!(after.window_left_ms, 18_000);
    assert!(after.conversation_open);
}

#[test]
fn two_people_talking_with_each_other() {
    let mut world = World::new();
    world.faces(&faces(vec![face("f1", false), face("f2", false)]), T0);
    world.room(
        &RoomState {
            state: Room::Busy,
            another_voice: Some(true),
        },
        T0,
    );
    world.heard(&speech("did you eat yet", true, 3), T0 + S);
    // The eyes keep looking: both still in view.
    world.faces(
        &faces(vec![face("f1", false), face("f2", false)]),
        T0 + 11 * S,
    );
    // No answer, and no verdict of the voice's own: held back after 10 s.
    let held = world.snapshot(T0 + 12 * S, false);
    assert!(held.check().is_ok(), "{held:?}");
    assert_eq!(held.people_in_view, 2);
    assert_eq!(held.facing_lamp, 0);
    assert_eq!(held.voices_recent, 2);
    assert_eq!(held.room, Room::Busy);
    assert_eq!(held.talking_to, TalkingTo::EachOther);

    // The voice's own verdict wins when it says one.
    world.turn(
        &VoiceTurn {
            request: 4,
            verdict: TurnVerdict::Answered,
        },
        T0 + 13 * S,
    );
    assert_eq!(
        world.snapshot(T0 + 14 * S, false).talking_to,
        TalkingTo::Lamp
    );
}

#[test]
fn the_slide_closed_and_then_not_read_is_never_open() {
    let mut world = World::new();
    world.privacy(&reading(T0, Some(false)), T0);
    assert_eq!(world.snapshot(T0, false).privacy, SlideState::Open);
    world.privacy(&reading(T0 + S, Some(true)), T0 + S);
    assert_eq!(world.snapshot(T0 + S, false).privacy, SlideState::Closed);
    // An older reading, come late, does not undo a newer one.
    world.privacy(&reading(T0, Some(false)), T0);
    assert_eq!(world.snapshot(T0 + S, false).privacy, SlideState::Closed);
    world.privacy(&reading(T0 + 2 * S, None), T0 + 2 * S);
    assert_eq!(
        world.snapshot(T0 + 2 * S, false).privacy,
        SlideState::Unknown
    );
    // An open reading that is no longer fresh is unknown, never open.
    world.privacy(&reading(T0 + 3 * S, Some(false)), T0 + 3 * S);
    assert_eq!(
        world.snapshot(T0 + 3 * S + SLIDE_US + 1, false).privacy,
        SlideState::Unknown
    );
}

/// The slide is told only from a reading the voice's own reader would take
/// (#9161, Reviewer-three): `MicrophonePrivacy::from_message` on this boot,
/// now. A lease that ends as it begins, one of another boot, or a header
/// that is not the lease's, is refused, not received, and the slide stays
/// unknown. A sound one read after its lease ran out is late, and the same.
#[test]
fn a_slide_reading_the_voice_would_refuse_is_never_open() {
    let at = T0;
    let take = |message: &Message, clock: Clock<'_>| {
        let mut world = World::new();
        let mut counts = Counts::default();
        feed(&mut world, Input::Privacy, message, clock, &mut counts);
        (world.snapshot(clock.now_us, false).privacy, counts)
    };
    let taken = |received, refused, late| Counts {
        received,
        refused,
        late,
        ..Counts::default()
    };
    for physical in [Some(false), Some(true), None] {
        assert!(reading(at, physical).check().is_ok(), "{physical:?}");
    }

    // Sound, of this boot, read 5 ms after it was sent: open.
    let sound = reading(at, Some(false));
    assert_eq!(
        take(&sent(&sound, UNIX), clock_at(at + 5_000)),
        (SlideState::Open, taken(1, 0, 0))
    );

    let ends_as_it_begins = MicrophonePrivacy {
        expires_at_us: at,
        ..reading(at, Some(false))
    };
    let another_boot = MicrophonePrivacy {
        stamp: ClockStamp {
            clock_id: "another-boot".into(),
            ..sound.stamp.clone()
        },
        ..reading(at, Some(false))
    };
    let mut not_the_lease = sent(&sound, UNIX);
    not_the_lease.header.seq += 1;
    for (what, message) in [
        (
            "a lease ending as it begins",
            sent(&ends_as_it_begins, UNIX),
        ),
        ("another boot's", sent(&another_boot, UNIX)),
        ("a header not the lease's", not_the_lease),
    ] {
        assert_eq!(
            take(&message, clock_at(at + 5_000)),
            (SlideState::Unknown, taken(0, 1, 0)),
            "{what}"
        );
    }

    // Sound, and read 45 ms on, after its 40 ms: late, not open.
    assert_eq!(
        take(&sent(&sound, UNIX), clock_at(at + 45_000)),
        (SlideState::Unknown, taken(0, 0, 1))
    );
    // With no boot id to check it by, nothing is taken.
    assert_eq!(
        take(
            &sent(&sound, UNIX),
            Clock {
                boot: None,
                ..clock_at(at + 5_000)
            }
        ),
        (SlideState::Unknown, taken(0, 1, 0))
    );
}

/// A recognition counts only among the faces in view now (#9161,
/// Reviewer-four), whichever of the two topics comes first.
#[test]
fn a_recognition_counts_only_among_the_faces_in_view() {
    let familiar = HumanFamiliar {
        level: Some(FamiliarLevel::Regular),
    };
    let mut world = World::new();
    // Recognised before any face is in view: nobody known yet.
    world.familiar(&familiar, T0);
    let before = world.snapshot(T0, false);
    assert_eq!((before.people_in_view, before.known_in_view), (0, 0));
    world.faces(&faces(vec![face("f1", true)]), T0 + S / 10);
    assert_eq!(world.snapshot(T0 + S / 10, false).known_in_view, 1);
    // A newer face list with nobody in it: nobody known.
    world.faces(&faces(vec![]), T0 + S);
    let empty = world.snapshot(T0 + S, false);
    assert_eq!((empty.people_in_view, empty.known_in_view), (0, 0));
    // Someone comes into view while that recognition is still fresh: not
    // known until the eyes recognise them.
    world.faces(&faces(vec![face("f2", true)]), T0 + 2 * S);
    assert_eq!(world.snapshot(T0 + 2 * S, false).known_in_view, 0);
    world.familiar(&familiar, T0 + 3 * S);
    let again = world.snapshot(T0 + 3 * S, false);
    assert_eq!((again.people_in_view, again.known_in_view), (1, 1));
    for moment in [before, empty, again] {
        assert!(moment.check().is_ok(), "{moment:?}");
    }
}

/// A voice that says Speaking once and then nothing (#9161, Reviewer-four):
/// three seconds on its state is not known, its words ended when it last
/// said it, and a minute on there is no conversation, no window, and the
/// lamp last spoke a minute ago.
#[test]
fn a_voice_that_stops_while_speaking_does_not_keep_the_window() {
    let mut world = World::new();
    world.voice_state(&state(Voice::Speaking), T0);
    let speaking = world.snapshot(T0 + VOICE_STATE_US, false);
    assert_eq!(
        (speaking.window_left_ms, speaking.lamp_last_spoke_ms_ago),
        (20_000, Some(0))
    );
    let not_said = world.snapshot(T0 + VOICE_STATE_US + 1, false);
    assert_eq!(not_said.lamp_last_spoke_ms_ago, Some(3_000));
    assert_eq!(not_said.window_left_ms, 16_999);
    let minute = world.snapshot(T0 + 60 * S, false);
    assert!(minute.check().is_ok(), "{minute:?}");
    assert!(!minute.conversation_open, "{minute:?}");
    assert_eq!(minute.window_left_ms, 0);
    assert_eq!(minute.lamp_last_spoke_ms_ago, Some(60_000));
}

/// The voice gone (the bus's notice) or begun again (a new publisher's
/// first state, through `feed`): the window it kept goes with it, and the
/// voice begun again opens its own.
#[test]
fn a_voice_gone_or_begun_again_takes_its_window_with_it() {
    let mut world = World::new();
    world.voice_state(&state(Voice::Speaking), T0);
    world.voice_state(&state(Voice::Resting), T0 + S);
    assert_eq!(world.snapshot(T0 + 2 * S, false).window_left_ms, 19_000);
    world.voice_gone(T0 + 2 * S);
    let gone = world.snapshot(T0 + 2 * S, false);
    assert!(!gone.conversation_open, "{gone:?}");
    assert_eq!(
        (gone.window_left_ms, gone.lamp_last_spoke_ms_ago),
        (0, Some(1_000))
    );

    // Begun again: speaking, its window full; then its own words' window.
    let mut counts = Counts::default();
    let mut first = state_message(Voice::Speaking, T0 + 10 * S);
    first.publisher_restarted = true;
    feed(
        &mut world,
        Input::VoiceState,
        &first,
        clock_at(T0 + 10 * S),
        &mut counts,
    );
    let again = world.snapshot(T0 + 10 * S, false);
    assert_eq!(
        (again.window_left_ms, again.lamp_last_spoke_ms_ago),
        (20_000, Some(0))
    );
    let resting = state_message(Voice::Resting, T0 + 12 * S);
    feed(
        &mut world,
        Input::VoiceState,
        &resting,
        clock_at(T0 + 12 * S),
        &mut counts,
    );
    assert_eq!(world.snapshot(T0 + 14 * S, false).window_left_ms, 18_000);

    // Begun again with no notice between: its first state ends the window
    // of the voice before it all the same.
    let mut quick = state_message(Voice::Resting, T0 + 15 * S);
    quick.publisher_restarted = true;
    feed(
        &mut world,
        Input::VoiceState,
        &quick,
        clock_at(T0 + 15 * S),
        &mut counts,
    );
    let quick = world.snapshot(T0 + 15 * S, false);
    assert!(!quick.conversation_open, "{quick:?}");
    assert_eq!(counts.received, 3);
}

/// Through a real bus and `look` (#9161): a voice/state publisher says
/// Speaking and stops. The bus's notice ends the speaking and the window,
/// well before the state's own age would; the same voice begun again
/// speaks anew.
#[test]
fn a_voice_publisher_that_stops_and_restarts_on_the_bus() {
    let (_root, bus) = bus();
    let mut ears = vec![(
        Input::VoiceState,
        bus.subscribe_typed(VoiceState::TOPIC, "world", VoiceState::TYPE)
            .unwrap(),
    )];
    let mut world = World::new();
    let declaration = VoiceState::declaration();
    let mut voice = bus
        .publisher_declared(VoiceState::TOPIC, &declaration, "voice")
        .unwrap();
    voice
        .publish_json(monotonic_us(), &state(Voice::Speaking))
        .unwrap();
    until(
        &mut world,
        &mut ears,
        || voice.alive().unwrap(),
        |now| now.window_left_ms == 20_000 && now.lamp_last_spoke_ms_ago == Some(0),
    );

    drop(voice);
    let stopped = until(&mut world, &mut ears, || {}, |now| !now.conversation_open);
    assert_eq!(stopped.window_left_ms, 0);
    assert!(
        stopped
            .lamp_last_spoke_ms_ago
            .is_some_and(|ago| ago > 0 && ago < 3_000),
        "{stopped:?}"
    );

    let mut again = bus
        .publisher_declared(VoiceState::TOPIC, &declaration, "voice")
        .unwrap();
    again
        .publish_json(monotonic_us(), &state(Voice::Speaking))
        .unwrap();
    until(
        &mut world,
        &mut ears,
        || again.alive().unwrap(),
        |now| now.window_left_ms == 20_000 && now.lamp_last_spoke_ms_ago == Some(0),
    );
}

/// Through a real bus and `look` (#9161, Reviewer-three): the room is said
/// only when it changes, so a publisher that stays keeps it however long it
/// is unchanged; once the publisher goes, the room is not known, and a new
/// one says it again.
#[test]
fn a_room_publisher_that_goes_leaves_the_room_unknown() {
    let (_root, bus) = bus();
    let mut ears = vec![(
        Input::Room,
        bus.subscribe_typed(RoomState::TOPIC, "world", RoomState::TYPE)
            .unwrap(),
    )];
    let mut world = World::new();
    let declaration = RoomState::declaration();
    let quiet = RoomState {
        state: Room::Quiet,
        another_voice: None,
    };
    let mut room = bus
        .publisher_declared(RoomState::TOPIC, &declaration, "voice")
        .unwrap();
    room.publish_json(monotonic_us(), &quiet).unwrap();
    until(
        &mut world,
        &mut ears,
        || room.alive().unwrap(),
        |now| now.room == Room::Quiet,
    );
    // Three leases unchanged, the publisher alive: still quiet.
    let mut counts = Counts::default();
    let until_then = Instant::now() + Duration::from_millis(900);
    while Instant::now() < until_then {
        room.alive().unwrap();
        look(&mut world, &mut ears, None, &mut counts);
        assert_eq!(world.snapshot(monotonic_us(), false).room, Room::Quiet);
        thread::sleep(Duration::from_millis(5));
    }

    drop(room);
    until(
        &mut world,
        &mut ears,
        || {},
        |now| now.room == Room::Unknown,
    );
    assert_eq!(
        world.snapshot(monotonic_us() + 60 * S, false).room,
        Room::Unknown
    );

    let mut again = bus
        .publisher_declared(RoomState::TOPIC, &declaration, "voice")
        .unwrap();
    let busy = RoomState {
        state: Room::Busy,
        ..quiet
    };
    again.publish_json(monotonic_us(), &busy).unwrap();
    until(
        &mut world,
        &mut ears,
        || again.alive().unwrap(),
        |now| now.room == Room::Busy,
    );
}

/// The voice's mute and presence run out as their topics say theirs do.
#[test]
fn the_mute_and_presence_run_out_by_their_age() {
    let mut world = World::new();
    world.mute(
        &VoiceMute {
            muted: true,
            reason: None,
            muted_by: None,
            control: false,
            hears_name: false,
        },
        T0,
    );
    assert!(world.snapshot(T0 + MUTE_US, false).muted);
    assert!(!world.snapshot(T0 + MUTE_US + 1, false).muted);
    assert_eq!(Some(MUTE_US / 1_000), VoiceMute::declaration().lifespan_ms);
    assert_eq!(
        Some(PRESENCE_US / 1_000),
        u64::try_from(RoomPresence::LASTS.as_millis()).ok()
    );
    assert_eq!(
        VoiceState::declaration().period_ms.map(|period| 3 * period),
        Some(VOICE_STATE_US / 1_000)
    );
}

#[test]
fn a_snapshot_goes_on_change_and_once_a_second() {
    let mut world = World::new();
    let mut cadence = Cadence::default();
    let first = cadence.take(world.snapshot(T0, false), T0);
    assert_eq!(first.map(|state| state.seq), Some(1));
    // Nothing changed, 0.5 s on: nothing said.
    assert!(
        cadence
            .take(world.snapshot(T0 + S / 2, false), T0 + S / 2)
            .is_none()
    );
    // A face comes into view: said at once.
    world.faces(&faces(vec![face("f1", true)]), T0 + S / 2 + 1);
    let changed = cadence.take(world.snapshot(T0 + S / 2 + 1, false), T0 + S / 2 + 1);
    assert_eq!(
        changed.map(|state| (state.seq, state.people_in_view)),
        Some((2, 1))
    );
    // Nothing changed for a second: the heartbeat.
    let beat = cadence.take(world.snapshot(T0 + 2 * S, false), T0 + 2 * S);
    assert_eq!(beat.map(|state| state.seq), Some(3));
}

/// No input's words reach the snapshot: every heard, said and spoken line
/// carries a canary, and none of it is in what pai-world would publish.
#[test]
fn no_words_of_any_line_reach_the_snapshot() {
    const CANARY: &str = "zebra-canary-words";
    let mut world = World::new();
    world.heard(&speech(CANARY, false, 1), T0);
    world.heard(&speech(CANARY, true, 1), T0 + S);
    world.said(&speech(CANARY, true, 1), T0 + 2 * S);
    world.line(&reply(CANARY, 1), T0 + 3 * S);
    world.line(&fixed(CANARY), T0 + 4 * S);
    world.faces(&faces(vec![face(CANARY, true)]), T0 + 4 * S);
    let snapshot = world.snapshot(T0 + 5 * S, false);
    let json = serde_json::to_string(&snapshot).unwrap();
    assert!(!json.contains(CANARY), "{json}");
    assert!(!json.contains("zebra"), "{json}");
}

/// A person who turns away for a moment has not left: a call they answered
/// stays theirs while `room/presence` is held (`pai_msgs::HeldPresence`),
/// though the eyes now say nobody 3.5 or 5 s after the last evidence once
/// they see the room empty. Only 20 s of nobody is a leaving (#11135's review).
#[test]
fn a_turn_away_is_no_leaving_for_the_call_it_answered() {
    let presence = |someone: bool, nobody_s: u32| RoomPresence {
        someone,
        someone_now: Some(someone),
        nobody_s,
        by: someone.then_some(pai_msgs::SeenBy::Face),
    };
    let mut world = World::new();
    world.turn(
        &VoiceTurn {
            request: 1,
            verdict: TurnVerdict::Answered,
        },
        T0,
    );
    world.presence(&presence(true, 0), T0);
    world.presence(&presence(true, 0), T0 + S);
    // The room seen empty: the eyes say nobody 3.5 or 5 s after the last
    // evidence (5 s here), each second after it.
    for k in 0..=11 {
        world.presence(&presence(false, 5 + k), T0 + (2 + u64::from(k)) * S);
    }
    // Nobody 16 s by the eyes' count, past the call's 15 s carry, but less
    // than 20: held, not a leaving.
    assert_eq!(world.presence, Some((T0 + 13 * S, None)));
    assert_eq!(
        world.snapshot(T0 + 13 * S, false).talking_to,
        TalkingTo::Lamp
    );
    // 20 s of nobody: a leaving, counted from the last evidence.
    for k in 12..=15 {
        world.presence(&presence(false, 5 + k), T0 + (2 + u64::from(k)) * S);
    }
    assert_eq!(world.presence, Some((T0 + 17 * S, Some(T0 - 3 * S))));
    assert_eq!(
        world.snapshot(T0 + 17 * S, false).talking_to,
        TalkingTo::Unknown
    );
}
