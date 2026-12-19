//! `room/presence` (#1677): someone at the lamp, or nobody for how long.
use pai_bus::Kind;
use pai_msgs::{HeldPresence, RoomPresence, SeenBy, declaration_of, first_topics, presence_topics};
use serde_json::{Value, json};
use std::time::Duration;

#[test]
fn presence_is_two_numbers_and_ignores_fields_added_later() {
    let away = RoomPresence {
        someone: false,
        someone_now: None,
        nobody_s: 312,
        by: None,
    };
    let text = serde_json::to_string(&away).unwrap();
    assert_eq!(text, r#"{"someone":false,"nobody_s":312}"#);
    assert_eq!(serde_json::from_str::<RoomPresence>(&text).unwrap(), away);
    let mut later: Value = serde_json::from_str(&text).unwrap();
    later["added_later"] = json!(1);
    assert_eq!(serde_json::from_value::<RoomPresence>(later).unwrap(), away);
    for field in ["someone", "nobody_s"] {
        let mut without: Value = serde_json::from_str(&text).unwrap();
        without.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<RoomPresence>(without).is_err(),
            "{field}"
        );
    }
    away.check().unwrap();
    // Nobody since the eyes began looking a moment ago.
    RoomPresence {
        someone: false,
        someone_now: None,
        nobody_s: 0,
        by: None,
    }
    .check()
    .unwrap();
    RoomPresence {
        someone: true,
        someone_now: None,
        nobody_s: 0,
        by: None,
    }
    .check()
    .unwrap();
    let both = RoomPresence {
        someone: true,
        someone_now: None,
        nobody_s: 4,
        by: None,
    };
    assert!(both.check().unwrap_err().0.contains("0 while someone is"));
    // What showed someone (#1677's lamp check): written only when known,
    // never while nobody is there.
    let face = RoomPresence {
        someone: true,
        someone_now: None,
        nobody_s: 0,
        by: Some(SeenBy::Face),
    };
    let text = serde_json::to_string(&face).unwrap();
    assert_eq!(text, r#"{"someone":true,"nobody_s":0,"by":"face"}"#);
    assert_eq!(serde_json::from_str::<RoomPresence>(&text).unwrap(), face);
    face.check().unwrap();
    assert_eq!(
        serde_json::to_string(&RoomPresence {
            by: Some(SeenBy::Voice),
            ..face
        })
        .unwrap(),
        r#"{"someone":true,"nobody_s":0,"by":"voice"}"#
    );
    let nobody_by = RoomPresence {
        someone: false,
        someone_now: None,
        nobody_s: 9,
        by: Some(SeenBy::Face),
    };
    assert!(nobody_by.check().is_err());
}

#[test]
fn someone_now_is_said_beside_someone_and_never_without_it() {
    // Seen now: both, the newer field after the older ones.
    let now = RoomPresence {
        someone: true,
        someone_now: Some(true),
        nobody_s: 0,
        by: Some(SeenBy::Face),
    };
    let text = serde_json::to_string(&now).unwrap();
    assert_eq!(
        text,
        r#"{"someone":true,"someone_now":true,"nobody_s":0,"by":"face"}"#
    );
    assert_eq!(serde_json::from_str::<RoomPresence>(&text).unwrap(), now);
    now.check().unwrap();
    // A glance away: someone held, not seen now.
    RoomPresence {
        someone_now: Some(false),
        ..now
    }
    .check()
    .unwrap();
    // An older eyes' message has none, and reads as not said.
    let older: RoomPresence = serde_json::from_str(r#"{"someone":true,"nobody_s":0}"#).unwrap();
    assert_eq!(older.someone_now, None);
    // Seen now but nobody held is no reading the eyes make.
    let wrong = RoomPresence {
        someone: false,
        someone_now: Some(true),
        nobody_s: 3,
        by: None,
    };
    assert!(wrong.check().unwrap_err().0.contains("someone_now"));
    const { assert!(RoomPresence::NOW_WITHIN_S < RoomPresence::SOMEONE_WITHIN_S) };
}

#[test]
fn the_topic_is_kept_said_each_second_and_good_for_three_apart_from_the_first_topics() {
    let declared = RoomPresence::declaration();
    assert_eq!(declared.type_name, "pai_msgs/RoomPresence");
    assert_eq!(
        (declared.kind, declared.period(), declared.lifespan()),
        (
            Kind::Latest,
            Some(Duration::from_secs(1)),
            Some(Duration::from_secs(3))
        )
    );
    assert_eq!(
        presence_topics(),
        vec![(RoomPresence::TOPIC, declared.clone())]
    );
    assert_eq!(declaration_of("room/presence"), Some(declared));
    assert!(
        first_topics()
            .iter()
            .all(|(topic, _)| *topic != RoomPresence::TOPIC)
    );
}

/// A reader that acts on a leaving keeps its 20 s (16 Dec): the eyes end
/// `someone` 3.5 or 5 s after the last evidence once they see the room
/// empty (18 Dec, by what showed someone last), and
/// `HeldPresence` holds it until nobody for `SOMEONE_WITHIN_S`, as before.
#[test]
fn a_reader_that_acts_on_a_leaving_holds_someone_twenty_seconds() {
    let s = 1_000_000u64;
    let said = |someone: bool, nobody_s: u32| RoomPresence {
        someone,
        someone_now: Some(someone),
        nobody_s,
        by: someone.then_some(SeenBy::Face),
    };
    let mut held = HeldPresence::default();
    // Nobody from the start: nobody, at once.
    assert!(!held.read(said(false, 3), s).someone);
    // Someone (said each second), then the room seen empty 3.5 or 5 s after
    // the last evidence (5 s here): still someone, nobody_s 0, `someone_now` as it came.
    for second in 2..=6 {
        assert_eq!(held.read(said(true, 0), second * s), said(true, 0));
    }
    for (second, nobody_s) in [(7, 5), (8, 6)] {
        let turned = held.read(said(false, nobody_s), second * s);
        assert_eq!(
            (
                turned.someone,
                turned.nobody_s,
                turned.someone_now,
                turned.by
            ),
            (true, 0, Some(false), Some(SeenBy::Face))
        );
        turned.check().unwrap();
    }
    // Only heard, then the room seen empty: held, and still only heard, so
    // Who was here says "heard, not seen" (#1771) as before.
    let mut heard = HeldPresence::default();
    let voice = RoomPresence {
        by: Some(SeenBy::Voice),
        ..said(true, 0)
    };
    assert_eq!(heard.read(voice, s), voice);
    assert_eq!(heard.read(said(false, 5), 2 * s).by, Some(SeenBy::Voice));
    assert_eq!(heard.read(said(false, 20), 3 * s), said(false, 20));
    // Back: someone. Then away for good: nobody once nobody_s is 20.
    assert!(held.read(said(true, 0), 9 * s).someone);
    for (second, nobody_s) in (10..=28).zip(1..=19u32) {
        assert!(
            held.read(said(false, nobody_s), second * s).someone,
            "{nobody_s}"
        );
    }
    assert_eq!(held.read(said(false, 20), 29 * s), said(false, 20));
    assert!(!held.read(said(false, 21), 30 * s).someone);
    // A gap past a value's life (the eyes stopped saying): nothing held.
    let mut gap = HeldPresence::default();
    gap.read(said(true, 0), s);
    assert!(!gap.read(said(false, 2), 5 * s).someone);
    // As a payload: room/presence's held, other fields kept; others untouched.
    let mut json = HeldPresence::default();
    let at = |x: u64| x * s;
    assert_eq!(
        json.payload("room/presence", br#"{"someone":true,"nobody_s":0}"#, at(1)),
        None
    );
    let rewritten = json
        .payload(
            "room/presence",
            br#"{"someone":false,"someone_now":false,"nobody_s":6,"added_later":1}"#,
            at(2),
        )
        .unwrap();
    let value: Value = serde_json::from_slice(&rewritten).unwrap();
    assert_eq!(
        value,
        json!({"someone": true, "someone_now": false, "nobody_s": 0, "added_later": 1})
    );
    // `by` kept from the last someone, written into the payload too.
    let mut by = HeldPresence::default();
    by.payload(
        "room/presence",
        br#"{"someone":true,"nobody_s":0,"by":"voice"}"#,
        at(1),
    );
    let held: Value = serde_json::from_slice(
        &by.payload("room/presence", br#"{"someone":false,"nobody_s":5}"#, at(2))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(held, json!({"someone": true, "nobody_s": 0, "by": "voice"}));
    assert_eq!(
        json.payload("room/state", br#"{"someone":false}"#, at(8)),
        None
    );
    assert_eq!(
        json.payload("room/presence", br#"{"present":true}"#, at(8)),
        None
    );
}
