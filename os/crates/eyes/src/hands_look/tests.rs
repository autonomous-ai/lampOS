use super::*;
use serde_json::json;
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixListener,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

fn i16_bytes(values: &[f32], fl: i32) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| ((value * 2f32.powi(fl)).round() as i16).to_le_bytes())
        .collect()
}

/// The palm answer: one upright palm at anchor 300 (its wrist 10 of the
/// detector's pixels below its centre, the middle finger's root 10 above),
/// the rest unsure.
fn palm_answer() -> (Value, Vec<u8>) {
    let mut numbers = vec![0.0f32; hands::ANCHORS * hands::PALM_NUMBERS];
    let mut scores = vec![-10.0f32; hands::ANCHORS];
    let d = &mut numbers[300 * hands::PALM_NUMBERS..301 * hands::PALM_NUMBERS];
    d[2] = 20.0;
    d[3] = 20.0;
    let points = [
        (0.0, 10.0),
        (6.0, 8.0),
        (0.0, -10.0),
        (-6.0, -9.0),
        (7.0, -8.0),
        (-7.0, -6.0),
        (9.0, 4.0),
    ];
    for (k, (x, y)) in points.iter().enumerate() {
        d[4 + 2 * k] = *x;
        d[5 + 2 * k] = *y;
    }
    scores[300] = 3.0;
    let mut bytes = i16_bytes(&numbers, 4);
    bytes.extend(i16_bytes(&scores, 8));
    (
        json!({"ok": true, "op": "palm", "model": "test", "ms": {}, "tensors": [
            {"dims": [1, 2016, 18], "format": "i16", "quant": {"dfp": 4}},
            {"dims": [1, 2016, 1], "format": "i16", "quant": {"dfp": 8}},
        ], "bytes": bytes.len()}),
        bytes,
    )
}

/// The hand answer: an open palm in the crop's own pixels, upright.
fn hand_answer() -> (Value, Vec<u8>) {
    let made = crate::hands::tests::made_hand("out", [true; 4], 0.0);
    let landmarks: Vec<f32> = made
        .points
        .iter()
        .flat_map(|(x, y, z)| [x - 500.0 + 112.0, y - 500.0 + 150.0, *z])
        .collect();
    let mut bytes = i16_bytes(&landmarks, 6);
    bytes.extend(i16_bytes(&[0.95], 14));
    bytes.extend(i16_bytes(&[0.2], 14));
    (
        json!({"ok": true, "op": "hand", "model": "test", "ms": {}, "tensors": [
            {"dims": [1, 63], "format": "i16", "quant": {"dfp": 6}},
            {"dims": [1, 1], "format": "i16", "quant": {"dfp": 14}},
            {"dims": [1, 1], "format": "i16", "quant": {"dfp": 14}},
        ], "bytes": bytes.len()}),
        bytes,
    )
}

/// A stand-in for pai-npu's faces socket that answers `palm` and `hand`
/// as above, counting the asks.
fn stand_in(folder: &Path) -> (PathBuf, Arc<AtomicUsize>) {
    let socket = folder.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let asks = Arc::new(AtomicUsize::new(0));
    let counted = asks.clone();
    let (palm, hand) = (palm_answer(), hand_answer());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let asked: Value = serde_json::from_str(line.trim_end()).unwrap();
            let mut frame = vec![0u8; asked["bytes"].as_u64().unwrap() as usize];
            reader.read_exact(&mut frame).unwrap();
            counted.fetch_add(1, Ordering::SeqCst);
            let (answer, bytes) = match asked["op"].as_str() {
                Some("palm") => {
                    assert_eq!(frame.len(), hands::PALM_BYTES);
                    palm.clone()
                }
                Some("hand") => {
                    assert_eq!(frame.len(), hands::HAND_BYTES);
                    hand.clone()
                }
                other => panic!("asked {other:?}"),
            };
            let mut writer = &stream;
            writeln!(writer, "{answer}").unwrap();
            writer.write_all(&bytes).unwrap();
        }
    });
    (socket, asks)
}

fn grey_frame() -> Frame {
    Frame {
        rgb: vec![90u8; 1280 * 960 * 3],
        width: 1280,
        height: 960,
        scale: 0.25,
    }
}

fn near_face() -> Face {
    Face {
        score: 0.9,
        x: 150.0,
        y: 60.0,
        width: 25.0,
        height: 30.0,
        marks: [(0.0, 0.0); 5],
    }
}

#[test]
fn tensors_are_read_through_their_own_quantisation() {
    let bytes = [i16_bytes(&[1.5, -2.0], 8), vec![7u8]].concat();
    let tensors = [
        json!({"dims": [1, 2], "format": "i16", "quant": {"dfp": 8}}),
        json!({"dims": [1, 1], "format": "u8", "quant": {"affine": {"scale": 0.5, "zero": 1}}}),
    ];
    let read = tensors_of(&tensors, &bytes).unwrap();
    assert_eq!(read, vec![vec![1.5, -2.0], vec![3.0]]);
    assert!(tensors_of(&tensors, &bytes[1..]).is_err());
    assert!(
        tensors_of(&tensors[..1], &bytes).is_err(),
        "bytes past the tensors"
    );
    assert!(palm_outputs(vec![vec![0.0; 3]]).is_err());
    let (numbers, scores) = palm_outputs(vec![
        vec![0.0; hands::ANCHORS],
        vec![1.0; hands::ANCHORS * 18],
    ])
    .unwrap();
    assert_eq!(
        (numbers.len(), scores.len()),
        (hands::ANCHORS * 18, hands::ANCHORS)
    );
    let outputs = vec![vec![0.0; 63], vec![0.7], vec![0.1]];
    assert_eq!(hand_outputs(&outputs).unwrap().1, 0.7);
    assert!(hand_outputs(&[vec![0.7]]).is_err());
}

#[test]
fn a_gesture_is_said_in_shares() {
    let said = Said {
        kind: Kind::RaisedHand,
        x: 1.2,
        y: 0.5,
        size: f32::NAN,
        confidence: 0.9,
        at_us: 0,
    };
    let message = message(&said);
    assert_eq!(message.kind, HumanGestureKind::RaisedHand);
    assert_eq!((message.x, message.size), (1.0, 0.0));
    assert!(message.check().is_ok());
}

#[test]
fn nobody_near_asks_nothing_and_a_near_raised_hand_is_said_on_its_fifth_look() {
    let folder = std::env::temp_dir().join(format!("hands-look-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let (socket, asks) = stand_in(&folder);
    let mut look = HandsLook::on_socket(socket, Duration::from_secs(5));
    let frame = grey_frame();
    // No face, no hand wanted: nothing asked.
    for n in 0..3u64 {
        assert!(
            look.look(Some(&frame), &[], None, 0.25, n * 250_000)
                .is_empty()
        );
    }
    assert_eq!(asks.load(Ordering::SeqCst), 0);
    // A near face: one palm and one hand a look; the open palm beside the
    // head, held still, said once, at the fifth look.
    let faces = [near_face()];
    for n in 0..4u64 {
        let at = 1_000_000 + n * 250_000;
        assert!(
            look.look(Some(&frame), &faces, Some(0), 0.25, at)
                .is_empty()
        );
    }
    assert_eq!(asks.load(Ordering::SeqCst), 8);
    let said = look.look(Some(&frame), &faces, Some(0), 0.25, 2_000_000);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].kind, HumanGestureKind::RaisedHand);
    assert_eq!(said[0].from, HumanGestureFrom::Hand);
    assert!(said[0].check().is_ok());
    assert!(
        look.look(Some(&frame), &faces, Some(0), 0.25, 2_250_000)
            .is_empty()
    );
    let line = look.report(Instant::now() + REPORT_EVERY).unwrap();
    assert!(
        line.contains("6 of 9 looks searched, 6 palms, 6 hands"),
        "{line}"
    );
    assert!(line.contains("raised_hand 1"), "{line}");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_lamp_npu_that_is_not_there_is_no_hands_and_its_breaker_opens() {
    let mut look = HandsLook::on_socket(
        PathBuf::from("/nonexistent/faces.sock"),
        Duration::from_secs(5),
    );
    let frame = grey_frame();
    let faces = [near_face()];
    for n in 0..5u64 {
        assert!(
            look.look(Some(&frame), &faces, Some(0), 0.25, n * 250_000)
                .is_empty()
        );
    }
    let line = look.report(Instant::now() + REPORT_EVERY).unwrap();
    assert!(line.contains("palm failed 3"), "{line}");
    assert!(line.contains("palm breaker open 2"), "{line}");
}

#[test]
fn the_hand_is_said_on_hands_tracked_only_while_a_hand_is_wanted() {
    let folder = std::env::temp_dir().join(format!("hands-tracked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let (socket, _) = stand_in(&folder);
    let mut look = HandsLook::on_socket(socket, Duration::from_secs(5));
    let frame = grey_frame();
    let faces = [near_face()];
    // A hand seen, none wanted: nothing said, and the looks keep their pace.
    look.look(Some(&frame), &faces, Some(0), 0.25, 0);
    assert_eq!(look.tracked, None);
    assert!(!look.wants_hand());
    // Wanted: the hand (the widest palm of those found around the face and
    // in the whole frame), its palm's centre in shares of the frame, open.
    look.set_wanted(true);
    assert!(look.wants_hand());
    look.look(Some(&frame), &faces, Some(0), 0.25, 250_000);
    let track = look.tracked.expect("a hand said while wanted");
    assert!(track.check().is_ok(), "{track:?}");
    assert!(track.open);
    // Wanted and no face near: the whole frame is searched, and said.
    look.tracked = None;
    look.look(Some(&frame), &[], None, 0.25, 500_000);
    assert!(look.tracked.is_some());
    let _ = std::fs::remove_dir_all(&folder);
}

/// A sender named in the kernel's place: on Linux only a datagram the kernel
/// named as this very process is renamed (so the kernel did pass its
/// credentials); elsewhere the kernel names nobody and the test stands in.
fn named_as(unit: &'static str, uid: u32) -> pai_bus::Namer {
    Box::new(move |kernel: Option<&pai_bus::caller::Caller>| {
        let this = if cfg!(target_os = "linux") {
            kernel.is_some_and(|kernel| kernel.pid == std::process::id())
        } else {
            kernel.is_none()
        };
        this.then(|| pai_bus::caller::Caller {
            pid: std::process::id(),
            uid,
            unit: Some(unit.to_owned()),
        })
    })
}

/// The eyes on a bus of their own, `humans/hands/wanted` read as if each
/// message came from `unit` as `uid`; and pai-control's publisher.
fn wanted_from(unit: &'static str, uid: u32, folder: &Path) -> (HandsLook, Publisher) {
    let bus = Bus::new(folder.join("bus")).unwrap();
    let out = HandsLook::bus_with(&bus, |bus| {
        bus.subscribe_from_naming(
            HandsWanted::TOPIC,
            WANTED_SUBSCRIBER,
            HandsWanted::TYPE,
            HandsWanted::WRITERS,
            named_as(unit, uid),
        )
    })
    .unwrap();
    let control = bus
        .publisher_declared(HandsWanted::TOPIC, &HandsWanted::declaration(), "control")
        .unwrap();
    let look = HandsLook {
        wait: Duration::from_millis(50),
        ..HandsLook::new(folder.join("none.sock"), Some(out))
    };
    (look, control)
}

#[test]
fn a_hand_is_wanted_only_when_lamp_control_says_so() {
    assert_eq!(
        HandsWanted::WRITERS,
        &[pai_bus::Writer::new("pai-control.service", "pai")]
    );
    // Short names: a subscriber's socket path, under the bus's root, must fit a
    // Unix socket's 103 bytes even under a long TMPDIR with a 7-digit pid.
    let folder = std::env::temp_dir().join(format!("hw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    // Another part in the bus's group, with pai-control's own words: refused,
    // never read, and the eyes look for no hand.
    for (short, unit, uid) in [
        ("s", "pai-skills.service", 990),
        ("r", "pai-control.service", 0),
    ] {
        let (mut look, mut other) = wanted_from(unit, uid, &folder.join(short));
        other
            .publish_json(1, &HandsWanted { wanted: true })
            .unwrap();
        std::thread::sleep(Duration::from_millis(50));
        look.read_bus();
        assert!(!look.wants_hand(), "{unit} as {uid}");
        let refused = look
            .out
            .as_ref()
            .and_then(|out| out.wanted.as_ref())
            .map(|wanted| wanted.refused());
        assert_eq!(refused, Some(1), "{unit} as {uid}");
    }
    // pai-control's service as pai, where that user exists: taken.
    if let Some(uid) = pai_bus::caller::uid_named("pai") {
        let (mut look, mut control) = wanted_from("pai-control.service", uid, &folder.join("c"));
        control
            .publish_json(1, &HandsWanted { wanted: true })
            .unwrap();
        std::thread::sleep(Duration::from_millis(50));
        look.read_bus();
        assert!(look.wants_hand());
    }
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_lamp_npu_that_never_answers_holds_a_look_for_one_wait_in_all() {
    let folder = std::env::temp_dir().join(format!("hands-hung-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    // A socket that takes each connection, reads all of the ask and never
    // answers: a pai-npu hung after it took the ask. One that never read at
    // all would fill macOS's 8 KB socket buffers, and the 110 KB palm write
    // would then wait on its own (a write timeout's partial write, then a
    // second); on the lamp, Linux's 208 KB buffer holds a whole palm or hand
    // ask, so only the answer is waited for.
    let socket = folder.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let asks = Arc::new(AtomicUsize::new(0));
    let counted = asks.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            counted.fetch_add(1, Ordering::SeqCst);
            // Read until the asker gives up and closes; never answer.
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut stream, &mut std::io::sink());
            });
        }
    });
    let wait = Duration::from_millis(200);
    let mut look = HandsLook::on_socket(socket, wait);
    // A hand wanted and a face near: two squares, two palm asks, before this
    // each waited for in full (two waits); now the look's one wait for both.
    look.set_wanted(true);
    let frame = grey_frame();
    let began = Instant::now();
    look.look(Some(&frame), &[near_face()], Some(0), 0.25, 0);
    let took = began.elapsed();
    assert_eq!(
        asks.load(Ordering::SeqCst),
        1,
        "the second ask was out of time"
    );
    let line = look.report(Instant::now() + REPORT_EVERY).unwrap();
    assert!(line.contains("palm out of time 1"), "{line}");
    assert!(took < wait + wait / 2, "{took:?}");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_burst_begins_on_an_open_hand_by_a_near_face_lasts_two_seconds_then_rests() {
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let mut burst = Burst::default();
    // No open hand up by the face: none.
    assert!(!burst.looked(at(0), true, false));
    assert!(!burst.on(at(0)));
    // One: on from that look for BURST_FOR, whatever the next looks see.
    assert!(burst.looked(at(250), true, true));
    assert!(burst.on(at(250)));
    assert!(
        !burst.looked(at(375), true, true),
        "one burst, not a new one"
    );
    assert!(burst.on(at(250 + 1_999)));
    assert!(!burst.on(at(250 + 2_000)));
    // Then a rest of BURST_REST: an open hand starts none.
    assert!(!burst.looked(at(2_300), true, true));
    assert!(!burst.on(at(2_300)));
    assert!(!burst.looked(at(2_250 + 1_999), true, true));
    // After it, the next one.
    assert!(burst.looked(at(2_250 + 2_000), true, true));
    assert!(burst.on(at(2_250 + 2_000)));
}

#[test]
fn a_look_with_nobody_near_ends_a_burst_and_starts_none() {
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let mut burst = Burst::default();
    assert!(!burst.looked(at(0), false, true), "no near face, no burst");
    assert!(burst.looked(at(250), true, true));
    assert!(!burst.looked(at(375), false, false));
    assert!(!burst.on(at(500)), "ended by the look with nobody near");
    // And rested from then.
    assert!(!burst.looked(at(500), true, true));
    assert!(burst.looked(at(375 + BURST_REST.as_millis() as u64), true, true));
}

#[test]
fn a_near_open_hand_up_by_the_face_starts_a_burst_and_the_minute_line_counts_it() {
    let folder = std::env::temp_dir().join(format!("hands-burst-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let (socket, _asks) = stand_in(&folder);
    let mut look = HandsLook::on_socket(socket, Duration::from_secs(5));
    let frame = grey_frame();
    // Nobody near: no burst.
    look.look(Some(&frame), &[], None, 0.25, 0);
    assert!(!look.burst_on());
    // The stand-in's open palm beside a near face: a burst, on at once.
    let faces = [near_face()];
    look.look(Some(&frame), &faces, Some(0), 0.25, 250_000);
    assert!(look.burst_on());
    look.look(Some(&frame), &faces, Some(0), 0.25, 375_000);
    // The face gone: the burst ends.
    look.look(Some(&frame), &[], None, 0.25, 500_000);
    assert!(!look.burst_on());
    let line = look.report(Instant::now() + REPORT_EVERY).unwrap();
    assert!(line.contains("hand bursts 1 (2 looks in them)"), "{line}");
    let _ = std::fs::remove_dir_all(&folder);
}
