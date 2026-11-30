//! Replay existing numeric lamp observations. Passing IDs are reconstructed
//! from the saved boxes; the recordings did not retain IDs or head pose.
//! This tests preservation of evidence, not physical classifier accuracy.
use lamp_eyes::{attention::Attention, bus_out::Ids};
use lamp_msgs::{Faces, SpeakingState};
use serde_json::Value;

#[test]
fn recorded_mouth_verdicts_stay_per_face_and_unknown_is_never_silence() {
    let cases = [
        (
            include_str!(
                "../../../docs/verification/mouth-real-lamp-52e6-20261019/near-closed.jsonl"
            ),
            119,
            0,
        ),
        (
            include_str!(
                "../../../docs/verification/mouth-real-lamp-52e6-20261019/close-control-closed.jsonl"
            ),
            39,
            0,
        ),
        (
            include_str!(
                "../../../docs/verification/mouth-real-lamp-52e6-20261019/close-control-reading.jsonl"
            ),
            119,
            34,
        ),
    ];
    let mut total_published = 0;
    for (recorded, expected_looks, expected_yes) in cases {
        let mut judge = Attention::default();
        let mut ids = Ids::default();
        let (mut looks, mut yes) = (0, 0);
        for line in recorded.lines() {
            let mut row: Value = serde_json::from_str(line).unwrap();
            let at = row["at_us"].as_u64().unwrap();
            let raw = row["faces"].as_array_mut().unwrap();
            let boxes: Vec<_> = raw
                .iter()
                .map(|f| ["xmin", "ymin", "xmax", "ymax"].map(|k| f[k].as_f64().unwrap() as f32))
                .collect();
            let passing = ids.of(&boxes, at);
            for (face, id) in raw.iter_mut().zip(passing) {
                assert!(face.get("id").is_none());
                face["id"] = format!("f{id}").into();
            }
            let seen: Faces = serde_json::from_value(serde_json::json!({"faces":raw})).unwrap();
            assert_eq!(seen.faces.len(), 1, "these are single-face recordings");
            let original = seen.faces[0].speaking.unwrap().state;
            looks += 1;
            yes += usize::from(original == SpeakingState::Yes);
            judge.observe(&seen);
            if let Some((captured, value)) = judge.finish(at, at + 20_000, Some(1), Some(1)) {
                total_published += 1;
                assert_eq!(captured, at);
                value.check().unwrap();
                assert!(value.observed);
                assert_eq!(value.faces[0].id, seen.faces[0].id);
                assert_eq!(value.faces[0].facing_lamp, None, "pose was not recorded");
                assert!(!value.faces[0].known, "recognition was not recorded");
                assert_eq!(
                    value.faces[0].mouth_moving,
                    match original {
                        SpeakingState::Yes => Some(true),
                        SpeakingState::No => Some(false),
                        SpeakingState::Unknown => None,
                    }
                );
            }
        }
        assert_eq!((looks, yes), (expected_looks, expected_yes));
    }
    assert!(total_published > 100);
}
