//! `humans/bodies/tracked`: one person's 17 body points from the NPU's
//! MoveNet, as shares of the whole frame, with the frame's capture stamp.
use pai_bus::Kind;
use pai_msgs::{Bodies, Body, Keypoint, bodies_topics, declaration_of};

fn person() -> Body {
    Body {
        score: 0.62,
        keypoints: (0..17)
            .map(|i| Keypoint {
                x: 0.3 + i as f32 * 0.02,
                y: 0.2 + i as f32 * 0.04,
                score: 0.5,
            })
            .collect(),
    }
}

#[test]
fn a_run_says_its_frame_its_bodies_and_its_model() {
    let run = Bodies {
        stamp: 1_796_700_000.25,
        bodies: vec![person()],
        model: "movenet-lightning-i16-1".into(),
    };
    run.check().unwrap();
    let text = serde_json::to_string(&run).unwrap();
    assert!(text.starts_with(r#"{"stamp":1796700000.25,"bodies":[{"score":0.62,"keypoints":[{"x":0.3,"y":0.2,"score":0.5}"#), "{text}");
    assert!(
        text.ends_with(r#"],"model":"movenet-lightning-i16-1"}"#),
        "{text}"
    );
    assert_eq!(serde_json::from_str::<Bodies>(&text).unwrap(), run);
    // Nobody found: an empty list, still the frame's stamp.
    Bodies {
        bodies: vec![],
        ..run.clone()
    }
    .check()
    .unwrap();
    // The names readers use: wrists 9 and 10, elbows 7 and 8, shoulders 5 and 6.
    assert_eq!(Bodies::KEYPOINTS[9], "left_wrist");
    assert_eq!(Bodies::KEYPOINTS[6], "right_shoulder");
}

#[test]
fn a_run_with_no_stamp_too_few_points_or_points_off_the_frame_is_refused() {
    let run = Bodies {
        stamp: 1_796_700_000.25,
        bodies: vec![person()],
        model: "movenet-lightning-i16-1".into(),
    };
    assert!(
        Bodies {
            stamp: 0.0,
            ..run.clone()
        }
        .check()
        .is_err()
    );
    assert!(
        Bodies {
            model: String::new(),
            ..run.clone()
        }
        .check()
        .is_err()
    );
    let mut few = person();
    few.keypoints.pop();
    assert!(
        Bodies {
            bodies: vec![few],
            ..run.clone()
        }
        .check()
        .unwrap_err()
        .0
        .contains("17")
    );
    let mut off = person();
    off.keypoints[3].x = 1.2;
    assert!(
        Bodies {
            bodies: vec![off],
            ..run.clone()
        }
        .check()
        .is_err()
    );
    let mut unsure = person();
    unsure.score = 0.1;
    assert!(
        Bodies {
            bodies: vec![unsure],
            ..run
        }
        .check()
        .is_err()
    );
}

#[test]
fn the_topic_is_kept_with_no_period_and_good_for_one_second() {
    let declared = Bodies::declaration();
    assert_eq!(declared.type_name, "lamp_msgs/Bodies");
    assert_eq!(declared.kind, Kind::Latest);
    // With the looks, none while nobody is there: no period promised.
    assert_eq!(declared.period_ms, None);
    assert_eq!(declared.lifespan_ms, Some(1_000));
    assert_eq!(bodies_topics(), vec![(Bodies::TOPIC, declared.clone())]);
    assert_eq!(declaration_of(Bodies::TOPIC), Some(declared));
}
