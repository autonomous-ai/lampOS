//! Posture against a local stand-in of the pose socket ([`super::mock`]),
//! speaking V1's key exchange: the time passed in is the test's, the
//! sockets are real.
use super::client::{Address, Client, Failure};
use super::mock::{Mock, Reply, Seen, public};
use super::*;
use lamp_msgs::PostureRegion;
use serde_json::{Value, json};
use std::time::Instant;

const S: u64 = 1_000_000;
const KEY: &str = "test-account-key";

fn pose_for(base: &str) -> Pose {
    let client = Client::new(
        Address::parse(base).unwrap(),
        Zeroizing::new(KEY.to_owned()),
        None,
    )
    .with_public_key(public());
    Pose::with_jitter(client, Box::new(|| 0.5))
}

fn pose(mock: &Mock) -> Pose {
    pose_for(&mock.base())
}

/// A frame's meta at 320×240, the size sent as it came, so [`jpeg`]'s
/// bytes need not decode.
fn meta() -> FrameMeta {
    let mut meta = crate::frames::tests::meta(crate::frames::tests::grant(1));
    (meta.width, meta.height) = crate::scale::SENT;
    meta
}

fn jpeg() -> Vec<u8> {
    vec![0xff, 0xd8, 1, 2, 3, 4, 0xff, 0xd9]
}

fn good() -> Value {
    json!({"score": 2, "risk_level": 1, "left": {"score": 2, "body_scores": {"neck": 1, "trunk": 1}}, "right": {"score": 2}})
}

fn slumped() -> Value {
    json!({"score": 5, "risk_level": 3, "left": {"score": 5, "body_scores": {"neck": 4, "trunk": 2}}, "right": {"score": 4, "body_scores": {"neck": 3}}})
}

/// Hand a frame at `now_us`, as the frames do once the mark is drawn.
fn send(pose: &mut Pose, now_us: u64) {
    assert!(pose.ready(now_us), "ready at {now_us}");
    pose.frame(now_us, &meta(), &jpeg());
    assert!(pose.in_flight());
}

/// Step at `now_us` under `gate` until the request ends (real time, 5 s at
/// most); what was said meanwhile.
fn settle(pose: &mut Pose, now_us: u64, gate: Result<(), Closed>) -> Vec<HumanPosture> {
    let until = Instant::now() + Duration::from_secs(5);
    let mut said = Vec::new();
    loop {
        said.extend(pose.step(now_us, gate, false));
        if !pose.in_flight() || Instant::now() > until {
            return said;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn closed_count(seen: &[Seen]) -> usize {
    seen.iter().filter(|seen| **seen == Seen::Closed).count()
}

#[test]
fn one_frame_every_30_s_each_on_its_own_socket_closed_after() {
    let mock = Mock::start(vec![Reply::Ergo(Some(good()))]);
    let mut pose = pose(&mock);
    assert!(
        pose.step(0, Ok(()), false).is_none(),
        "nothing said before a sample"
    );
    send(&mut pose, 0);
    let said = settle(&mut pose, S, Ok(()));
    assert!(said.is_empty(), "one sample is not yet said: {said:?}");
    assert_eq!(pose.counts().answered, 1);
    assert_eq!(pose.samples(), 1);
    for at in [S, 10 * S, 30 * S - 1] {
        assert!(!pose.ready(at), "not before 30 s: {at}");
    }
    // A frame that comes before its time is dropped, never sent.
    pose.frame(15 * S, &meta(), &jpeg());
    assert!(!pose.in_flight());
    assert_eq!(pose.counts().dropped, 1);
    send(&mut pose, 30 * S);
    settle(&mut pose, 31 * S, Ok(()));
    assert_eq!(pose.counts().sent, 2);
    assert_eq!(pose.counts().answered, 2);

    let seen = mock.wait_for(|seen| closed_count(seen) == 2);
    let path = "/api/v1/ai/v1/ws/hal/api/dl/pose-estimation/ws".to_owned();
    let one = vec![
        Seen::Connected {
            api_key: Some(KEY.to_owned()),
            path: path.clone(),
        },
        Seen::KeyExchange,
        Seen::Config(
            json!({"type": "config", "task": "pose", "frame_interval": 1.0, "confidence_threshold_2d": 0.3, "min_valid_keypoints": 5, "ergo_mode": "desk"}),
        ),
        Seen::Frame(jpeg()),
        Seen::Closed,
    ];
    let mut both = one.clone();
    both.extend(one);
    assert_eq!(seen, both, "two sockets, each closed after its one frame");
}

#[test]
fn the_window_reaches_the_topic_every_30_s() {
    let mock = Mock::start(vec![Reply::Ergo(Some(slumped()))]);
    let mut pose = pose(&mock);
    let mut said = Vec::new();
    for at in [0, 30] {
        said.extend(pose.step(at * S, Ok(()), false));
        send(&mut pose, at * S);
        said.extend(settle(&mut pose, at * S, Ok(())));
    }
    // Nothing said under two samples; the second, at 30 s, said at once:
    // two checks, a minute, the window not yet full (five minutes, the
    // owner, 30 Nov).
    assert_eq!(
        said.iter()
            .map(|p| (p.window_s, p.bad_share, p.region))
            .collect::<Vec<_>>(),
        [(60, 1.0, PostureRegion::Neck)]
    );
    assert!(
        pose.step(59 * S, Ok(()), false).is_none(),
        "not before 30 s"
    );
    let at_60 = pose.step(60 * S, Ok(()), false).unwrap();
    assert_eq!(at_60.window_s, 90, "the oldest's age and its 30 s");
    assert_eq!(at_60.bad_share, 1.0);
    assert_eq!(at_60.region, PostureRegion::Neck);
    // A body not found is answered, but no sample.
    mock.then(Reply::Ergo(None));
    send(&mut pose, 60 * S);
    settle(&mut pose, 61 * S, Ok(()));
    assert_eq!(pose.counts().no_body, 1);
    assert_eq!(pose.samples(), 2);
}

#[test]
fn a_gate_closed_before_the_frame_goes_sends_none() {
    let mock = Mock::start(vec![Reply::SlowKeyExchange(Duration::from_millis(400))]);
    let mut pose = pose(&mock);
    pose.step(0, Ok(()), false);
    send(&mut pose, 0);
    mock.wait_for(|seen| seen.contains(&Seen::KeyExchange));
    // The frames tell the sink the gate closed (privacy, here).
    pose.stopped();
    settle(&mut pose, S, Err(Closed::PrivacyClosed));
    assert_eq!(pose.counts().cancelled, 1);
    let seen = mock.wait_for(|seen| closed_count(seen) == 1);
    assert!(seen.contains(&Seen::Closed), "{seen:?}");
    assert!(
        !seen
            .iter()
            .any(|seen| matches!(seen, Seen::Frame(_) | Seen::Config(_))),
        "no frame after the gate closed: {seen:?}"
    );
    assert!(!pose.warn(), "a cancel is no failure");
}

#[test]
fn a_gate_closed_while_waiting_closes_the_socket_and_drops_the_answer() {
    let mock = Mock::start(vec![Reply::Silent]);
    let mut pose = pose(&mock);
    pose.step(0, Ok(()), false);
    send(&mut pose, 0);
    mock.wait_for(|seen| seen.iter().any(|seen| matches!(seen, Seen::Frame(_))));
    let started = Instant::now();
    // Nobody at the desk: the request stops and the window is forgotten.
    let said = settle(&mut pose, 2 * S, Err(Closed::Nobody));
    assert!(said.is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "stopped at once"
    );
    assert_eq!(pose.counts().cancelled, 1);
    assert_eq!(pose.samples(), 0);
    let seen = mock.wait_for(|seen| closed_count(seen) == 1);
    assert_eq!(closed_count(&seen), 1, "{seen:?}");
    assert!(!pose.warn());
}

#[test]
fn busy_drops_and_three_in_a_row_back_off_with_warn() {
    let mock = Mock::start(vec![Reply::Busy]);
    let mut pose = pose(&mock);
    pose.step(0, Ok(()), false);
    for at in [0, 30] {
        send(&mut pose, at * S);
        settle(&mut pose, at * S, Ok(()));
        assert_eq!(pose.state(at * S + 1), "idle", "a busy frame is dropped");
    }
    send(&mut pose, 60 * S);
    settle(&mut pose, 60 * S, Ok(()));
    assert_eq!(pose.counts().busy, 3);
    assert_eq!(pose.samples(), 0);
    // 60 s with no jitter (the draw is 0.5).
    assert_eq!(pose.paused_until(60 * S), Some(120 * S));
    assert!(!pose.ready(90 * S));
    assert_eq!(pose.state(90 * S), "backing_off");
    assert!(pose.warn());

    // A refused handshake (503) pauses at once, twice as long.
    mock.then(Reply::Http(503));
    send(&mut pose, 120 * S);
    settle(&mut pose, 120 * S, Ok(()));
    assert_eq!(pose.last_failure(), Some(Failure::Handshake(Some(503))));
    assert_eq!(pose.paused_until(120 * S), Some(240 * S));

    // The server's own error pauses too.
    mock.then(Reply::Failed);
    send(&mut pose, 240 * S);
    settle(&mut pose, 240 * S, Ok(()));
    assert_eq!(pose.last_failure(), Some(Failure::Server));
    assert_eq!(pose.paused_until(240 * S), Some(480 * S));

    // An answer clears it.
    mock.then(Reply::Ergo(Some(good())));
    send(&mut pose, 480 * S);
    settle(&mut pose, 480 * S, Ok(()));
    assert!(!pose.warn());
    assert_eq!(pose.state(481 * S), "idle");
    assert!(pose.ready(510 * S));
}

#[test]
fn no_server_or_a_refused_key_exchange_backs_off() {
    // A port nobody listens on.
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let mut offline = pose_for(&format!("http://127.0.0.1:{port}"));
    offline.step(0, Ok(()), false);
    send(&mut offline, 0);
    settle(&mut offline, 0, Ok(()));
    assert_eq!(offline.last_failure(), Some(Failure::Connect));
    assert_eq!(offline.paused_until(0), Some(60 * S));

    let mock = Mock::start(vec![Reply::RefuseKeyExchange]);
    let mut pose = pose(&mock);
    pose.step(0, Ok(()), false);
    send(&mut pose, 0);
    settle(&mut pose, 0, Ok(()));
    assert_eq!(pose.last_failure(), Some(Failure::KeyExchange));
    let seen = mock.wait_for(|seen| closed_count(seen) == 1);
    assert!(
        !seen.iter().any(|seen| matches!(seen, Seen::Frame(_))),
        "{seen:?}"
    );
}

#[test]
fn the_window_resets_whenever_the_gate_closes_or_on_standing_up() {
    let mock = Mock::start(vec![Reply::Ergo(Some(slumped()))]);
    let mut pose = pose(&mock);
    let fill = |pose: &mut Pose, from: u64| {
        for index in 0..2 {
            let at = from + index * 30 * S;
            pose.step(at, Ok(()), false);
            send(pose, at);
            settle(pose, at, Ok(()));
        }
        assert_eq!(pose.samples(), 2);
    };
    let mut at = 0;
    // The privacy and sleep included: no old sample is said under them.
    for closed in [
        Closed::PrivacyClosed,
        Closed::PrivacyUnknown,
        Closed::PresenceUnknown,
        Closed::Asleep,
        Closed::SleepUnknown,
        Closed::Nobody,
        Closed::NoOptIn,
        Closed::NotSaidYet,
    ] {
        fill(&mut pose, at);
        let resets = pose.counts().resets;
        assert!(pose.step(at + 70 * S, Err(closed), false).is_none());
        assert_eq!(pose.samples(), 0, "{closed:?}");
        assert_eq!(pose.counts().resets, resets + 1);
        assert!(!pose.ready(at + 200 * S), "no frame taken: {closed:?}");
        // Nothing said while it stays closed, though the 30 s came, nor
        // once open again while the new window holds under two samples.
        assert!(pose.step(at + 100 * S, Err(closed), false).is_none());
        assert!(pose.step(at + 201 * S, Ok(()), false).is_none());
        send(&mut pose, at + 201 * S);
        let again = settle(&mut pose, at + 201 * S, Ok(()));
        assert!(again.is_empty(), "{closed:?}: {again:?}");
        at += 1_000 * S;
    }
    fill(&mut pose, at);
    assert!(pose.step(at + 50 * S, Ok(()), true).is_none());
    assert_eq!(pose.samples(), 0, "stood up");
    assert!(
        !pose.ready(at + 50 * S),
        "the last frame went at {at} + 30 s"
    );
    let mut fresh = Vec::new();
    for later in [90, 120] {
        send(&mut pose, at + later * S);
        fresh.extend(settle(&mut pose, at + later * S, Ok(())));
    }
    assert_eq!(
        fresh.iter().map(|p| p.window_s).collect::<Vec<_>>(),
        [60],
        "a new sitting from 50 s, said with its second sample"
    );
}

#[test]
fn nothing_is_said_while_the_window_holds_no_sample() {
    // The server busy, a failure, or no body found: the topic runs out.
    for reply in [Reply::Busy, Reply::Ergo(None)] {
        let mock = Mock::start(vec![reply]);
        let mut pose = pose(&mock);
        let mut said = Vec::new();
        for at in [0, 30, 60, 90] {
            said.extend(pose.step(at * S, Ok(()), false));
            if pose.ready(at * S) {
                send(&mut pose, at * S);
                said.extend(settle(&mut pose, at * S, Ok(())));
            }
        }
        assert_eq!(pose.samples(), 0);
        assert!(said.is_empty(), "{said:?}");
    }
    // Frames not going out at all (the opt-in off, the slide shut): the
    // gate open and due, but no sample, so nothing said.
    let mock = Mock::start(vec![Reply::Ergo(Some(slumped()))]);
    let mut pose = pose(&mock);
    for at in [0, 30, 60, 90, 120] {
        assert!(pose.step(at * S, Ok(()), false).is_none(), "{at}");
    }
    // Samples: nothing said under two (doing.rs's "a `bad_share` of 0
    // is said only over samples"), the second said at once, then every 30 s.
    let mut said = Vec::new();
    send(&mut pose, 121 * S);
    said.extend(settle(&mut pose, 121 * S, Ok(())));
    assert!(said.is_empty(), "{} samples: {said:?}", pose.samples());
    send(&mut pose, 151 * S);
    said.extend(settle(&mut pose, 151 * S, Ok(())));
    assert_eq!(said.len(), 1);
    assert!(pose.step(180 * S, Ok(()), false).is_none());
    assert!(pose.step(181 * S, Ok(()), false).is_some());
    // Wiped (a stood-up, or any closing): no longer said.
    assert!(pose.step(182 * S, Ok(()), true).is_none());
    for at in [241, 271, 301] {
        assert!(pose.step(at * S, Ok(()), false).is_none(), "{at}");
    }
}

#[test]
fn nothing_is_said_while_the_privacy_is_on() {
    let mock = Mock::start(vec![Reply::Ergo(Some(slumped()))]);
    let mut pose = pose(&mock);
    for at in [0, 30, 60] {
        pose.step(at * S, Ok(()), false);
        send(&mut pose, at * S);
        settle(&mut pose, at * S, Ok(()));
    }
    assert_eq!(pose.samples(), 3, "all three kept");
    // The slide closed at 61 s: the window, slumped, is forgotten, and
    // nothing is said at 90 s or after while it stays closed.
    for at in [61, 90, 120, 150] {
        assert!(
            pose.step(at * S, Err(Closed::PrivacyClosed), false)
                .is_none(),
            "{at}"
        );
    }
    assert_eq!(pose.samples(), 0);
    // Open again: nothing said until two new samples, then a new window
    // of its own (from 151 s), nothing carried.
    assert!(pose.step(151 * S, Ok(()), false).is_none());
    let mut back = Vec::new();
    for at in [151, 181] {
        send(&mut pose, at * S);
        back.extend(settle(&mut pose, at * S, Ok(())));
    }
    assert_eq!(
        back.iter()
            .map(|p| (p.window_s, p.bad_share))
            .collect::<Vec<_>>(),
        [(60, 1.0)]
    );
}

#[test]
fn posture_takes_no_frame_until_its_line_was_said() {
    let mock = Mock::start(vec![Reply::Ergo(Some(good()))]);
    let mut pose = pose(&mock);
    // Activity's gate open, but only the plain on line said.
    let plain = gate(Ok(()), false);
    assert_eq!(plain, Err(Closed::NotSaidYet));
    assert!(pose.step(0, plain, false).is_none());
    assert!(!pose.ready(0), "no mark asked for posture");
    pose.frame(0, &meta(), &jpeg());
    assert!(!pose.in_flight());
    assert_eq!(pose.counts().sent, 0);
    assert_eq!(pose.counts().dropped, 1);
    // A closed frames' gate stays its own reason.
    assert_eq!(
        gate(Err(Closed::PrivacyClosed), true),
        Err(Closed::PrivacyClosed)
    );
    // The posture line said: frames flow.
    let said = gate(Ok(()), true);
    assert_eq!(said, Ok(()));
    assert!(pose.step(S, said, false).is_none(), "no sample yet");
    send(&mut pose, S);
    assert!(
        settle(&mut pose, S, said).is_empty(),
        "one sample: not said"
    );
    assert_eq!(pose.counts().answered, 1);
    let seen = mock.wait_for(|seen| closed_count(seen) == 1);
    assert_eq!(
        seen.iter()
            .filter(|seen| matches!(seen, Seen::Frame(_)))
            .count(),
        1
    );
}

#[test]
fn a_frame_not_the_cameras_own_jpeg_is_skipped_without_backing_off() {
    let mock = Mock::start(vec![Reply::Ergo(Some(good()))]);
    let mut pose = pose(&mock);
    pose.step(0, Ok(()), false);
    let odd = |change: fn(&mut FrameMeta)| {
        let mut frame = meta();
        change(&mut frame);
        frame
    };
    for frame in [
        odd(|m| m.width = 160),
        odd(|m| m.height = 120),
        odd(|m| m.format = *b"YUYV"),
        odd(|m| {
            m.derived = Some(lamp_camera::frames::DerivedImage {
                source_width: 640,
                source_height: 480,
                quality: 80,
            })
        }),
    ] {
        pose.frame(0, &frame, &jpeg());
        assert!(!pose.in_flight(), "never sent");
    }
    assert_eq!(pose.counts().wrong_frame, 4);
    assert_eq!(pose.counts().sent, 0);
    assert!(!pose.warn(), "no backoff");
    assert_eq!(pose.paused_until(0), None);
    // The next frame, the camera's own, goes at once.
    send(&mut pose, 0);
    settle(&mut pose, 0, Ok(()));
    assert_eq!(pose.counts().answered, 1);
    assert!(mock.seen().iter().all(|seen| match seen {
        Seen::Frame(bytes) => *bytes == jpeg(),
        _ => true,
    }));
}

#[test]
fn the_cameras_1280_by_960_goes_at_320_by_240_and_a_bad_one_is_skipped() {
    use crate::scale::tests::{camera_jpeg, decoded};
    let mock = Mock::start(vec![Reply::Ergo(Some(good()))]);
    let mut pose = pose(&mock);
    pose.step(0, Ok(()), false);
    let sized = |width: u32, height: u32| {
        let mut frame = meta();
        (frame.width, frame.height) = (width, height);
        frame
    };
    // Said 1280×960, but not a JPEG that decodes: skipped, no backoff.
    pose.frame(0, &sized(1280, 960), &jpeg());
    assert!(!pose.in_flight());
    assert_eq!(pose.counts().wrong_frame, 1);
    assert!(!pose.warn());
    // The lamp's camera at 1280×960: sent, scaled to 320×240.
    assert!(pose.ready(0));
    pose.frame(0, &sized(1280, 960), &camera_jpeg(1280, 960));
    assert!(pose.in_flight());
    settle(&mut pose, 0, Ok(()));
    assert_eq!(pose.counts().answered, 1);
    let frames: Vec<Vec<u8>> = mock
        .seen()
        .into_iter()
        .filter_map(|seen| match seen {
            Seen::Frame(bytes) => Some(bytes),
            _ => None,
        })
        .collect();
    assert_eq!(frames.len(), 1);
    assert_eq!(decoded(&frames[0]).0, (320, 240));
}

#[test]
fn said_while_the_gate_is_open_and_not_after() {
    let mock = Mock::start(vec![Reply::Ergo(Some(good()))]);
    let mut pose = pose(&mock);
    assert!(pose.step(0, Err(Closed::PrivacyClosed), false).is_none());
    assert!(pose.step(S, Ok(()), false).is_none(), "no sample yet");
    let mut said = Vec::new();
    for at in [1, 31] {
        send(&mut pose, at * S);
        said.extend(settle(&mut pose, at * S, Ok(())));
    }
    assert_eq!(said.len(), 1, "said with the second sample");
    assert!(pose.step(32 * S, Ok(()), false).is_none());
    assert!(pose.step(61 * S, Ok(()), false).is_some());
    // Asleep: forgotten, and nothing said while it lasts.
    assert!(pose.step(62 * S, Err(Closed::Asleep), false).is_none());
    assert!(pose.step(92 * S, Err(Closed::Asleep), false).is_none());
    // Awake: nothing said until two new samples, in a new window.
    assert!(pose.step(122 * S, Ok(()), false).is_none());
    let mut back = Vec::new();
    for at in [122, 152] {
        send(&mut pose, at * S);
        back.extend(settle(&mut pose, at * S, Ok(())));
    }
    assert_eq!(
        back.iter().map(|p| p.window_s).collect::<Vec<_>>(),
        [60],
        "a new window"
    );
}

/// What one step of `serve` came to.
struct Served {
    plan: crate::keep::Plan,
    posture: Option<HumanPosture>,
    doing: Option<lamp_msgs::HumanDoing>,
}

/// One step of `serve` at `now` (`main.rs`): the keep, posture
/// and the sitting's timers together, and what is said this step.
fn as_serve(
    pose: &mut Pose,
    sitting: &mut Option<crate::sitting::Sitting>,
    keep: &mut crate::keep::Keep,
    scene: &mut crate::scene::Scene,
    now: u64,
    stood_up: bool,
) -> Served {
    scene.renew(now);
    let inputs = scene.readings.inputs(scene.opted_in, true, now);
    let on_track = scene.readings.on_track(now);
    let gate = crate::gate::may_request(&inputs);
    let desk = crate::gate::may_request(&crate::gate::Inputs {
        opted_in: true,
        said_on: true,
        privacy_open: Some(true),
        asleep: Some(false),
        ..inputs
    });
    let plan = keep.step(
        &crate::keep::Now {
            now_us: now,
            inputs: &inputs,
            seen: &on_track,
            stood_up,
            forgot: false,
            posture_gate: gate,
            desk,
            watching: pose.watching(),
        },
        sitting.is_some(),
        false,
    );
    if plan.sitting.wipes() {
        *sitting = None;
    }
    if plan.posture.wipes() {
        pose.forget();
    }
    if desk.is_ok() && sitting.is_none() {
        *sitting = Some(crate::sitting::Sitting::new(now));
    }
    let held = plan.sitting.holds();
    let posture = if plan.posture.holds() {
        pose.hold(now);
        None
    } else {
        pose.step(now, gate, stood_up)
    };
    let doing = sitting
        .as_ref()
        .filter(|_| !held)
        .map(|sitting| sitting.doing(now));
    Served {
        plan,
        posture,
        doing,
    }
}

/// The owner at the desk from 0 s, three slumped samples at 0, 30 and 60 s
/// (all kept) and a drink seen at 60 s; the posture said at 60 s
/// last.
fn sat_and_drank(
    mock: &Mock,
) -> (
    Pose,
    Option<crate::sitting::Sitting>,
    crate::keep::Keep,
    crate::scene::Scene,
) {
    use crate::scene::Scene;
    let mut pose = pose(mock);
    let mut sitting = None;
    let mut keep = crate::keep::Keep::default();
    let mut scene = Scene::owner_at(0);
    for at in [0, 30 * S, 60 * S] {
        scene.faces(&[("f1", 0.4)], at);
        as_serve(&mut pose, &mut sitting, &mut keep, &mut scene, at, false);
        send(&mut pose, at);
        settle(&mut pose, at, Ok(()));
    }
    assert_eq!(pose.samples(), 3);
    let drink = lamp_msgs::DoingSeen {
        what: lamp_msgs::Doing::Drinking,
        confidence: 0.9,
    };
    sitting.as_mut().unwrap().saw(&[drink], 60 * S);
    (pose, sitting, keep, scene)
}

#[test]
fn the_owner_read_as_another_face_keeps_the_window_and_the_drink() {
    // lamp-06c1, run 6: the owner, the lamp angled to the side, read as a
    // stranger three times, and each wiped the window and lost a drink.
    // No stranger check: a second face, or the owner under a new id, goes
    // on as before.
    let mock = Mock::start(vec![Reply::Ergo(Some(slumped()))]);
    let (mut pose, mut sitting, mut keep, mut scene) = sat_and_drank(&mock);
    scene.faces(&[("f1", 0.4), ("f2", 0.1)], 89 * S);
    let two = as_serve(
        &mut pose,
        &mut sitting,
        &mut keep,
        &mut scene,
        89 * S,
        false,
    );
    assert_eq!(two.plan.hard, None);
    assert_eq!(pose.samples(), 3, "the window kept");
    scene.faces(&[("f6", 0.4)], 90 * S);
    let served = as_serve(
        &mut pose,
        &mut sitting,
        &mut keep,
        &mut scene,
        90 * S,
        false,
    );
    assert_eq!(served.plan.hard, None);
    let posture = served.posture.expect("the 90 s posture said");
    assert_eq!(posture.window_s, 120, "the window kept, not reset");
    assert!(posture.bad_share > 0.0, "the slumped samples kept");
    assert_eq!(
        served.doing.unwrap().drank_s_ago,
        30,
        "the drink at 60 s kept"
    );
}

#[test]
fn the_privacy_wipes_and_says_nothing() {
    let mock = Mock::start(vec![Reply::Ergo(Some(slumped()))]);
    let (mut pose, mut sitting, mut keep, mut scene) = sat_and_drank(&mock);
    let resets = pose.counts().resets;
    scene.privacy = false;
    for at in [90 * S, 95 * S, 120 * S] {
        scene.faces(&[("f1", 0.4)], at);
        let served = as_serve(&mut pose, &mut sitting, &mut keep, &mut scene, at, false);
        assert_eq!(served.posture, None, "no posture under the privacy: {at}");
        assert_eq!(pose.samples(), 0, "wiped: {at}");
    }
    assert_eq!(pose.counts().resets, resets + 1);
    // Open again: a fresh posture window, nothing slumped carried; the
    // doing timers never ended on the privacy alone (`keep.rs`).
    scene.privacy = true;
    scene.faces(&[("f1", 0.4)], 121 * S);
    let served = as_serve(
        &mut pose,
        &mut sitting,
        &mut keep,
        &mut scene,
        121 * S,
        false,
    );
    assert_eq!(served.posture, None, "no sample in the fresh window yet");
    assert_eq!(served.doing.unwrap().drank_s_ago, 61, "the sitting goes on");
    send(&mut pose, 121 * S);
    let said = settle(&mut pose, 121 * S, Ok(()));
    assert_eq!(
        pose.samples(),
        1,
        "the fresh window holds only the new sample"
    );
    assert!(
        said.iter().all(|p| p.window_s == 0 && p.bad_share == 0.0),
        "nothing slumped carried: {said:?}"
    );
}

/// The face lost from 61 s for `away` seconds, then back under the passing
/// id `id`: what is said when the gate opens again.
fn lost_for(away: u64, id: &str) -> (Pose, Served) {
    let mock = Mock::start(vec![Reply::Ergo(Some(slumped()))]);
    let (mut pose, mut sitting, mut keep, mut scene) = sat_and_drank(&mock);
    let mut at = 61 * S;
    while at < (61 + away) * S {
        scene.faces(&[], at);
        let served = as_serve(&mut pose, &mut sitting, &mut keep, &mut scene, at, false);
        assert_eq!(
            (served.posture, served.doing),
            (None, None),
            "nothing said while away: {at}"
        );
        assert!(!pose.ready(at), "no frame taken while away: {at}");
        at += 5 * S;
    }
    let back = (61 + away) * S;
    scene.faces(&[(id, 0.4)], back);
    let served = as_serve(&mut pose, &mut sitting, &mut keep, &mut scene, back, false);
    (pose, served)
}

#[test]
fn the_face_lost_30_s_keeps_the_window_and_the_drink_and_samples_go_on() {
    let (mut pose, served) = lost_for(30, "f1");
    assert_eq!(served.plan.posture, crate::keep::Step::Resumed);
    assert_eq!(served.plan.sitting, crate::keep::Step::Resumed);
    let posture = served.posture.expect("said at once on the reopen");
    assert_eq!(posture.window_s, 121, "the window kept, not reset");
    assert_eq!(posture.bad_share, 1.0, "the slumped samples kept");
    assert_eq!(pose.samples(), 3);
    assert_eq!(
        served.doing.unwrap().drank_s_ago,
        31,
        "the drink at 60 s kept"
    );
    // Samples go on into the same window.
    send(&mut pose, 91 * S);
    settle(&mut pose, 91 * S, Ok(()));
    assert_eq!(pose.samples(), 4, "one more in the same window");
    let notes = pose.notes();
    assert!(
        notes.iter().any(|note| matches!(
            note,
            Note::Answered {
                bad: true,
                high: 0b0001,
                kept: true,
                ..
            }
        )),
        "{notes:?}"
    );
}

#[test]
fn the_face_lost_130_s_wipes() {
    let (pose, served) = lost_for(130, "f1");
    assert_eq!(served.posture, None, "a fresh window holds no sample");
    assert_eq!(pose.samples(), 0);
    assert_eq!(
        served.doing.unwrap().drank_s_ago,
        0,
        "a new sitting from the return"
    );
}

#[test]
fn another_face_back_within_120_s_takes_nothing_on() {
    // Back 30 s later under another passing id: whose face it is is not
    // known, so nothing slumped and no drink carries over.
    let (pose, served) = lost_for(30, "f4");
    assert_eq!(
        served.plan.posture,
        crate::keep::Step::Wiped(crate::keep::Why::OtherFace)
    );
    assert_eq!(
        served.plan.sitting,
        crate::keep::Step::Wiped(crate::keep::Why::OtherFace)
    );
    assert_eq!(served.posture, None, "a fresh window holds no sample");
    assert_eq!(pose.samples(), 0);
    assert_eq!(
        served.doing.unwrap().drank_s_ago,
        0,
        "a new sitting from the return"
    );
}

#[test]
fn standing_up_while_away_wipes_at_once() {
    let mock = Mock::start(vec![Reply::Ergo(Some(slumped()))]);
    let (mut pose, mut sitting, mut keep, mut scene) = sat_and_drank(&mock);
    scene.faces(&[], 61 * S);
    as_serve(
        &mut pose,
        &mut sitting,
        &mut keep,
        &mut scene,
        61 * S,
        false,
    );
    assert_eq!(pose.samples(), 3, "kept");
    scene.faces(&[], 62 * S);
    let up = as_serve(&mut pose, &mut sitting, &mut keep, &mut scene, 62 * S, true);
    assert!(up.plan.posture.wipes() && up.plan.sitting.wipes());
    assert_eq!(pose.samples(), 0);
    assert!(sitting.is_none());
}

#[test]
fn the_journal_says_each_sample_sent_and_its_answer() {
    let mock = Mock::start(vec![Reply::Ergo(Some(slumped()))]);
    let mut pose = pose(&mock);
    pose.step(0, Ok(()), false);
    send(&mut pose, 0);
    settle(&mut pose, 0, Ok(()));
    let notes = pose.notes();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert_eq!(
        notes[0],
        Note::Sent {
            bytes: jpeg().len()
        }
    );
    assert_eq!(notes[0].line(false), "posture sample sent: 8 bytes");
    let Note::Answered { took, .. } = notes[1] else {
        panic!("{notes:?}")
    };
    assert_eq!(
        notes[1].line(true),
        format!(
            "posture sample answered: scored, bad, high neck, risk 3, score 5, {} ms",
            took.as_millis()
        )
    );
    // The switch off (the default): scored, with no verdict, region, risk
    // or score (the owner, 27 Nov on #8377: "Behind the debug switch").
    assert_eq!(
        notes[1].line(false),
        format!("posture sample answered: scored, {} ms", took.as_millis())
    );
    // Bad by its risk alone: `general`; two regions high, both; good, none.
    let answered = |risk_level, bad, high| Note::Answered {
        score: 4,
        risk_level,
        partial: false,
        bad,
        high,
        took: Duration::from_millis(1770),
        kept: true,
    };
    assert_eq!(
        answered(2, true, 0).line(true),
        "posture sample answered: scored, bad, high general, risk 2, score 4, 1770 ms"
    );
    assert_eq!(
        answered(2, true, 0b0011).line(true),
        "posture sample answered: scored, bad, high neck,trunk, risk 2, score 4, 1770 ms"
    );
    assert_eq!(
        answered(1, false, 0).line(true),
        "posture sample answered: scored, good, risk 1, score 4, 1770 ms"
    );
    assert_eq!(
        answered(2, true, 0b0011).line(false),
        "posture sample answered: scored, 1770 ms"
    );
    assert!(pose.notes().is_empty(), "drained");
    // Busy, a failure, no body and a cancel each say one line.
    assert_eq!(
        Note::Busy {
            took: Duration::from_millis(40),
            held_back_s: None
        }
        .line(false),
        "posture sample busy: the server is busy, the frame dropped, 40 ms"
    );
    assert_eq!(
        Note::Failed {
            failure: Failure::Handshake(Some(503)),
            took: Duration::from_millis(12),
            held_back_s: Some(60)
        }
        .line(false),
        "posture sample failed (handshake_5xx), 12 ms; posture held back 60 s"
    );
    assert_eq!(
        Note::NoBody {
            took: Duration::from_millis(300)
        }
        .line(false),
        "posture sample answered: no body found, 300 ms"
    );
}

#[test]
fn a_partial_answer_is_judged_by_the_neck_and_says_so() {
    let hunched = json!({"score": 3, "risk_level": 2, "partial": true, "left": {"score": 3, "body_scores": {"neck": 4, "trunk": 1, "upper_arm": 2}}, "right": {"score": 2, "body_scores": {"neck": 2, "trunk": 4}}});
    let mock = Mock::start(vec![Reply::Ergo(Some(hunched))]);
    let mut pose = pose(&mock);
    pose.step(0, Ok(()), false);
    send(&mut pose, 0);
    settle(&mut pose, 0, Ok(()));
    let notes = pose.notes();
    let Note::Answered { took, .. } = notes[1] else {
        panic!("{notes:?}")
    };
    assert_eq!(
        notes[1].line(true),
        format!(
            "posture sample answered: scored, partial, bad, high neck, risk 2, score 3, {} ms",
            took.as_millis()
        )
    );
    assert_eq!(
        notes[1].line(false),
        format!("posture sample answered: scored, {} ms", took.as_millis())
    );
}

#[test]
fn the_said_line_names_the_share_and_region_only_with_the_switch() {
    let posture = HumanPosture {
        window_s: 60,
        bad_share: 0.5,
        region: PostureRegion::Neck,
    };
    assert_eq!(
        said_line(&posture, 2, false),
        "posture said: window 60 s, 2 samples"
    );
    assert_eq!(
        said_line(&posture, 2, true),
        "posture said: window 60 s, 2 samples, 50% bad, region neck"
    );
    let general = HumanPosture {
        window_s: 60,
        bad_share: 1.0,
        region: PostureRegion::General,
    };
    assert_eq!(
        said_line(&general, 2, true),
        "posture said: window 60 s, 2 samples, 100% bad, region general"
    );
    let good = HumanPosture {
        window_s: 60,
        bad_share: 0.0,
        region: PostureRegion::General,
    };
    assert_eq!(
        said_line(&good, 2, true),
        "posture said: window 60 s, 2 samples, 0% bad, no region"
    );
}

/// A COCO-17 `pose_2d` with the shoulders at these x (pixels, y 100) and
/// confidences, every other joint at 0 and confident.
fn with_shoulders(left: (f64, f64), right: (f64, f64)) -> Value {
    let mut joints = vec![json!([0.0, 0.0]); 17];
    let mut confs = vec![json!(0.9); 17];
    joints[5] = json!([left.0, 100.0]);
    confs[5] = json!(left.1);
    joints[6] = json!([right.0, 100.0]);
    confs[6] = json!(right.1);
    json!({"pose_2d": {"graph_type": "coco", "joints": joints, "confs": confs}, "ergo": good()})
}

#[test]
fn each_answer_gives_its_shoulders_share_of_the_width() {
    let mock = Mock::start(vec![
        Reply::Answer(with_shoulders((100.0, 0.9), (180.0, 0.8))),
        Reply::Answer(with_shoulders((100.0, 0.9), (180.0, 0.1))),
        Reply::Ergo(None),
    ]);
    let mut pose = pose(&mock);
    assert!(pose.answers().is_empty());
    for at in [0, 30, 60] {
        pose.step(at * S, Ok(()), false);
        send(&mut pose, at * S);
        settle(&mut pose, at * S, Ok(()));
    }
    let answers = pose.answers();
    assert_eq!(answers.len(), 3);
    // 80 px apart in a 320 px frame; then a shoulder under the threshold,
    // then no body: none.
    assert!((answers[0].unwrap() - 0.25).abs() < 1e-6, "{answers:?}");
    assert_eq!(&answers[1..], &[None, None]);
    assert!(pose.answers().is_empty(), "taken once");
}

#[test]
fn the_newest_answer_is_recent_for_30_s_from_its_frame() {
    let mock = Mock::start(vec![Reply::Answer(with_shoulders(
        (100.0, 0.9),
        (180.0, 0.8),
    ))]);
    let mut pose = pose(&mock);
    assert_eq!(pose.recent_answer(0), None);
    pose.step(0, Ok(()), false);
    send(&mut pose, 0);
    settle(&mut pose, 0, Ok(()));
    let recent = pose.recent_answer(29 * S).expect("under 30 s");
    assert!((recent.unwrap() - 0.25).abs() < 1e-6, "{recent:?}");
    assert_eq!(pose.recent_answer(30 * S), None, "the next frame is due");
    // Read again, not taken; forgotten with the window.
    assert!(pose.recent_answer(S).is_some());
    pose.forget();
    assert_eq!(pose.recent_answer(S), None);
}

/// On a hot board (#7879) posture's frame goes once a minute, not paused;
/// back to ok, every 30 s again from the last one sent.
#[test]
fn a_hot_board_sends_posture_one_frame_a_minute() {
    use crate::heat::Pace;
    use lamp_msgs::HeatLevel;
    let mock = Mock::start(vec![Reply::Ergo(Some(good()))]);
    let mut pose = pose(&mock);
    pose.set_every_us(Pace::at(HeatLevel::Hot, true).posture_every_us);
    assert!(pose.step(0, Ok(()), false).is_none());
    send(&mut pose, 0);
    settle(&mut pose, S, Ok(()));
    assert!(!pose.ready(EVERY_US), "not at 30 s on a hot board");
    assert!(!pose.ready(60 * S - 1));
    assert!(pose.ready(60 * S), "one a minute, not paused");
    pose.set_every_us(Pace::at(HeatLevel::Ok, true).posture_every_us);
    assert!(pose.ready(EVERY_US), "30 s again at ok");
}

/// A stop (a forget, the opt-in off) stops posture's request on a hot
/// board as at ok: its socket closed, its answer dropped.
#[test]
fn a_gate_closed_on_a_hot_board_still_stops_the_request() {
    use crate::heat::Pace;
    use lamp_msgs::HeatLevel;
    let mock = Mock::start(vec![Reply::Silent]);
    let mut pose = pose(&mock);
    pose.set_every_us(Pace::at(HeatLevel::Hot, true).posture_every_us);
    pose.step(0, Ok(()), false);
    send(&mut pose, 0);
    mock.wait_for(|seen| seen.iter().any(|seen| matches!(seen, Seen::Frame(_))));
    let started = Instant::now();
    assert!(settle(&mut pose, 2 * S, Err(Closed::NoOptIn)).is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "stopped at once"
    );
    assert_eq!(pose.counts().cancelled, 1);
    let seen = mock.wait_for(|seen| closed_count(seen) == 1);
    assert_eq!(closed_count(&seen), 1, "{seen:?}");
    assert!(!pose.ready(60 * S), "the gate closed: no frame");
}
