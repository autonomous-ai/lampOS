//! `room/presence` (#1677): someone at the lamp, or nobody for how long.
use pai_bus::Kind;
use pai_msgs::{RoomPresence, SeenBy, declaration_of, first_topics, presence_topics};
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
    assert_eq!(declared.type_name, "lamp_msgs/RoomPresence");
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
