//! Recorded sequences of the inputs, replayed into [`World`], each with the
//! snapshot the moment should give.
use super::*;
use lamp_msgs::{ClockStamp, Face};

const S: u64 = 1_000_000;
/// The lamp's monotonic clock at the start of every sequence.
const T0: u64 = 1_000 * S;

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

fn slide(physical_muted: Option<bool>) -> MicrophonePrivacy {
    MicrophonePrivacy {
        stamp: ClockStamp {
            clock_id: "boot".into(),
            at_us: 1,
            sequence: 1,
        },
        session_id: "0123456789abcdef".into(),
        controller_boot: "0123456789abcdef0123456789abcdef".into(),
        microphone_generation: 1,
        observed_us: 1,
        expires_at_us: 2,
        permitted: physical_muted == Some(false),
        physical_muted,
        no_slide: false,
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
    world.privacy(&slide(Some(false)), T0);
    assert_eq!(world.snapshot(T0, false).privacy, SlideState::Open);
    world.privacy(&slide(Some(true)), T0 + S);
    assert_eq!(world.snapshot(T0 + S, false).privacy, SlideState::Closed);
    world.privacy(&slide(None), T0 + 2 * S);
    assert_eq!(
        world.snapshot(T0 + 2 * S, false).privacy,
        SlideState::Unknown
    );
    // An open reading that is no longer fresh is unknown, never open.
    world.privacy(&slide(Some(false)), T0 + 3 * S);
    assert_eq!(
        world.snapshot(T0 + 3 * S + SLIDE_US + 1, false).privacy,
        SlideState::Unknown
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
/// carries a canary, and none of it is in what lamp-world would publish.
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
