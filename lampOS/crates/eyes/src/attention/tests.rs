use super::*;
use lamp_msgs::{Face, Speaking};

fn face(id: &str, facing: Option<bool>, mouth: Option<SpeakingState>) -> Face {
    Face {
        id: id.into(),
        xmin: 0.2,
        ymin: 0.2,
        xmax: 0.4,
        ymax: 0.5,
        confidence: 0.9,
        yaw: None,
        facing,
        pitch: None,
        looking: None,
        speaking: mouth.map(|state| Speaking {
            state,
            score: 0.0,
            from: None,
        }),
        follows: None,
    }
}

fn looking() -> Faces {
    Faces {
        faces: vec![face("f1", Some(true), Some(SpeakingState::Yes))],
    }
}

fn look(judge: &mut Attention, seen: &Faces, at: u64) -> Option<HumanAttention> {
    judge.observe(seen);
    judge
        .finish(at, at + 10, Some(1), Some(1))
        .map(|(_, value)| value)
}

#[test]
fn single_face_facing_turned_speaking_and_silent_scenes_keep_their_verdicts() {
    let mut judge = Attention::default();
    for (index, (facing, mouth)) in [
        (true, SpeakingState::Yes),
        (false, SpeakingState::No),
        (true, SpeakingState::No),
        (false, SpeakingState::Yes),
    ]
    .into_iter()
    .enumerate()
    {
        let seen = Faces {
            faces: vec![face("f1", Some(facing), Some(mouth))],
        };
        let value = look(&mut judge, &seen, 1_000_000 + index as u64 * 600_000).unwrap();
        assert!(value.observed);
        assert_eq!(value.faces.len(), 1);
        assert_eq!(value.faces[0].facing_lamp, Some(facing));
        assert_eq!(
            value.faces[0].mouth_moving,
            Some(mouth == SpeakingState::Yes)
        );
        assert!(!value.faces[0].known);
    }
}

#[test]
fn a_two_face_conversation_preserves_individual_facing_and_mouth_verdicts() {
    let mut judge = Attention::default();
    let seen = Faces {
        faces: vec![
            face("f1", Some(false), Some(SpeakingState::Yes)),
            face("f2", Some(false), Some(SpeakingState::No)),
        ],
    };
    judge.observe(&seen);
    judge.matched("f1", true, 1_000_000, Some(1));
    let (_, value) = judge
        .finish(1_000_000, 1_100_000, Some(1), Some(1))
        .unwrap();
    assert_eq!(
        value
            .faces
            .iter()
            .map(|f| f.facing_lamp)
            .collect::<Vec<_>>(),
        [Some(false), Some(false)]
    );
    assert_eq!(
        value
            .faces
            .iter()
            .map(|f| f.mouth_moving)
            .collect::<Vec<_>>(),
        [Some(true), Some(false)]
    );
    assert_eq!(
        value.faces.iter().map(|f| f.known).collect::<Vec<_>>(),
        [true, false]
    );
    let next = Faces {
        faces: vec![
            face("f2", Some(true), Some(SpeakingState::Yes)),
            face("f1", Some(false), Some(SpeakingState::No)),
        ],
    };
    let value = look(&mut judge, &next, 1_250_000).unwrap();
    assert_eq!(
        (value.faces[0].id.as_str(), value.faces[0].known),
        ("f2", false)
    );
    assert_eq!(
        (value.faces[1].id.as_str(), value.faces[1].known),
        ("f1", true)
    );
}

#[test]
fn an_unread_mouth_and_pose_remain_unknown_not_silent_or_turned() {
    let mut judge = Attention::default();
    for (i, mouth) in [None, Some(SpeakingState::Unknown), Some(SpeakingState::No)]
        .into_iter()
        .enumerate()
    {
        let seen = Faces {
            faces: vec![face("f1", None, mouth)],
        };
        let value = look(&mut judge, &seen, 1_000_000 + i as u64 * 500_000).unwrap();
        assert_eq!(value.faces[0].facing_lamp, None);
        assert_eq!(value.faces[0].mouth_moving, (i == 2).then_some(false));
    }
}

#[test]
fn two_hz_publication_never_throttles_looks_or_renews_a_cached_frame() {
    let mut judge = Attention::default();
    let mut published = vec![];
    for i in 0..9 {
        let at = 1_000_000 + i * 250_000;
        if look(&mut judge, &looking(), at).is_some() {
            published.push(at);
        }
    }
    assert_eq!(
        published,
        [1_000_000, 1_500_000, 2_000_000, 2_500_000, 3_000_000]
    );
    assert!(
        judge
            .finish(3_000_000, 3_900_000, Some(1), Some(1))
            .is_none()
    );
    assert!(
        look(&mut judge, &Faces { faces: vec![] }, 3_100_000)
            .unwrap()
            .faces
            .is_empty()
    );
    assert!(look(&mut judge, &Faces { faces: vec![] }, 4_000_000).is_none());
}

#[test]
fn a_match_expires_and_a_miss_or_disappearing_track_revokes_it_at_once() {
    let mut judge = Attention::default();
    judge.observe(&looking());
    judge.matched("f1", true, 1_000_000, Some(1));
    assert!(
        judge
            .finish(1_000_000, 1_000_010, Some(1), Some(1))
            .unwrap()
            .1
            .faces[0]
            .known
    );
    assert!(look(&mut judge, &looking(), 3_000_000).unwrap().faces[0].known);
    assert!(!look(&mut judge, &looking(), 3_500_000).unwrap().faces[0].known);
    judge.observe(&looking());
    judge.matched("f1", true, 4_000_000, Some(1));
    assert!(
        judge
            .finish(4_000_000, 4_000_010, Some(1), Some(1))
            .unwrap()
            .1
            .faces[0]
            .known
    );
    judge.observe(&looking());
    judge.matched("f1", false, 4_100_000, Some(1));
    assert!(
        !judge
            .finish(4_100_000, 4_100_010, Some(1), Some(1))
            .unwrap()
            .1
            .faces[0]
            .known
    );
    judge.observe(&looking());
    judge.matched("f1", true, 5_000_000, Some(1));
    judge
        .finish(5_000_000, 5_000_010, Some(1), Some(1))
        .unwrap();
    look(&mut judge, &Faces { faces: vec![] }, 5_100_000).unwrap();
    assert!(!look(&mut judge, &looking(), 6_000_000).unwrap().faces[0].known);
}

#[test]
fn follow_links_never_inherit_known_and_a_new_camera_grant_never_inherits_a_match() {
    let mut judge = Attention::default();
    judge.observe(&looking());
    judge.matched("f1", true, 1_000_000, Some(1));
    judge
        .finish(1_000_000, 1_000_010, Some(1), Some(1))
        .unwrap();
    let mut next = looking();
    next.faces[0].id = "f2".into();
    next.faces[0].follows = Some("f1".into());
    assert!(!look(&mut judge, &next, 1_100_000).unwrap().faces[0].known);
    judge.observe(&next);
    judge.matched("f2", true, 1_600_000, Some(1));
    assert!(
        judge
            .finish(1_600_000, 1_600_010, Some(1), Some(1))
            .unwrap()
            .1
            .faces[0]
            .known
    );
    judge.observe(&next);
    assert!(
        !judge
            .finish(2_100_000, 2_100_010, Some(2), Some(2))
            .unwrap()
            .1
            .faces[0]
            .known
    );
}

#[test]
fn privacy_slow_work_replayed_time_and_future_frames_produce_unavailable() {
    for (frame, now, held) in [
        (1_500_000, 1_600_000, None),
        (1_500_000, 1_600_000, Some(2)),
        (1_500_000, 3_500_000, Some(1)),
        (1_000_000, 1_600_000, Some(1)),
        (999_999, 1_600_000, Some(1)),
        (9_000_000, 1_600_000, Some(1)),
        (0, 1_600_000, Some(1)),
    ] {
        let mut judge = Attention::default();
        look(&mut judge, &looking(), 1_000_000).unwrap();
        judge.observe(&looking());
        judge.matched("f1", true, frame, Some(1));
        assert_eq!(
            judge.finish(frame, now, Some(1), held).unwrap().1,
            HumanAttention::default()
        );
        assert!(judge.unavailable(now + 1).is_none());
        assert!(!look(&mut judge, &looking(), 4_000_000).unwrap().faces[0].known);
    }
}

#[test]
fn capture_time_is_preserved_and_the_disabled_switch_is_exact() {
    let mut judge = Attention::default();
    judge.observe(&looking());
    assert_eq!(
        judge
            .finish(1_000_000, 1_800_000, Some(1), Some(1))
            .unwrap()
            .0,
        1_000_000
    );
    assert!(enabled(Some("on")));
    for off in [
        None,
        Some("off"),
        Some("ON"),
        Some("true"),
        Some("1"),
        Some(""),
    ] {
        assert!(!enabled(off));
    }
}

#[test]
fn a_room_over_the_bound_or_duplicate_ids_is_unknown_without_partial_counts() {
    for seen in [
        Faces {
            faces: (1..=17)
                .map(|i| face(&format!("f{i}"), Some(true), None))
                .collect(),
        },
        Faces {
            faces: vec![face("f1", Some(true), None); 2],
        },
        Faces {
            faces: vec![face("private-name", Some(true), None)],
        },
    ] {
        let mut judge = Attention::default();
        assert_eq!(
            look(&mut judge, &seen, 1_000_000),
            Some(HumanAttention::default())
        );
    }
}
