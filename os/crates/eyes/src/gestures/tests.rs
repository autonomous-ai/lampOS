use super::*;

const ASPECT: f32 = 4.0 / 3.0;
const LOOK: u64 = 250_000;

/// A face whose middle is at (0.5, 0.385), a tenth of the frame wide; its
/// neck at 0.5125.
fn face() -> Face {
    Face {
        x: 0.45,
        y: 0.3,
        width: 0.1,
        height: 0.17,
    }
}

fn hand(x: f32, y: f32, pose: Option<Pose>) -> HandSeen {
    HandSeen {
        x,
        y,
        palm: 0.06,
        pose,
        presence: 0.9,
    }
}

/// An open palm beside the head.
fn raised() -> HandSeen {
    hand(0.62, 0.35, Some(Pose::OpenPalm))
}

/// `looks` looks of the same hands, from `from`: what they said.
fn looks(gestures: &mut Gestures, from: u64, looks: u64, hands: &[HandSeen]) -> Vec<Said> {
    (0..looks)
        .flat_map(|n| gestures.look(from + n * LOOK, hands, Some(face()), ASPECT))
        .collect()
}

#[test]
fn a_raised_hand_held_six_looks_is_said_once_and_again_after_it_is_let_go() {
    // Six looks, the number itself (#10791's raised hand after 19 Dec):
    // five say nothing, the sixth says it.
    assert_eq!(HOLD_LOOKS, 6);
    let mut gestures = Gestures::default();
    assert!(looks(&mut gestures, 0, 5, &[raised()]).is_empty());
    let said = gestures.look(5 * LOOK, &[raised()], Some(face()), ASPECT);
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].kind, Kind::RaisedHand);
    assert_eq!(said[0].at_us, 5 * LOOK);
    assert_eq!((said[0].x, said[0].y, said[0].size), (0.62, 0.35, 0.06));
    // Held on: not said again, nor after one look that missed the hand.
    assert!(looks(&mut gestures, 6 * LOOK, 2, &[raised()]).is_empty());
    assert!(
        gestures
            .look(8 * LOOK, &[], Some(face()), ASPECT)
            .is_empty()
    );
    assert!(looks(&mut gestures, 9 * LOOK, 7, &[raised()]).is_empty());
    // Seen closed for two looks (a finger misread), then up again: not
    // said twice.
    let closed = [hand(0.62, 0.35, None)];
    assert!(looks(&mut gestures, 16 * LOOK, 2, &closed).is_empty());
    assert!(looks(&mut gestures, 18 * LOOK, 7, &[raised()]).is_empty());
    // Let go three looks, then up again: said again, on the sixth look.
    assert!(looks(&mut gestures, 25 * LOOK, 3, &closed).is_empty());
    assert!(looks(&mut gestures, 28 * LOOK, 5, &[raised()]).is_empty());
    assert_eq!(looks(&mut gestures, 33 * LOOK, 1, &[raised()]).len(), 1);
}

#[test]
fn a_look_that_misses_the_hand_between_looks_without_it_does_not_re_arm_it() {
    // Reviewer 4's sequence on #10791: raised x6, closed x2, missed x1,
    // closed x1, raised x6. The closed looks are not three in a row, so
    // the hand that stayed up is said once in all.
    let mut gestures = Gestures::default();
    let closed = [hand(0.62, 0.35, None)];
    let mut said = looks(&mut gestures, 0, 6, &[raised()]);
    said.extend(looks(&mut gestures, 6 * LOOK, 2, &closed));
    said.extend(gestures.look(8 * LOOK, &[], Some(face()), ASPECT));
    said.extend(looks(&mut gestures, 9 * LOOK, 1, &closed));
    said.extend(looks(&mut gestures, 10 * LOOK, 6, &[raised()]));
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].at_us, 5 * LOOK);
    // Three closed looks in a row after it do re-arm it.
    assert!(looks(&mut gestures, 16 * LOOK, 3, &closed).is_empty());
    assert_eq!(looks(&mut gestures, 19 * LOOK, 6, &[raised()]).len(), 1);
}

#[test]
fn fewer_looks_or_looks_with_a_gap_say_nothing() {
    let mut gestures = Gestures::default();
    assert!(looks(&mut gestures, 0, 5, &[raised()]).is_empty());
    assert!(
        gestures
            .look(5 * LOOK, &[], Some(face()), ASPECT)
            .is_empty()
    );
    assert!(looks(&mut gestures, 6 * LOOK, 5, &[raised()]).is_empty());
    assert_eq!(
        gestures.look(11 * LOOK, &[raised()], Some(face()), ASPECT)[0].kind,
        Kind::RaisedHand
    );
}

#[test]
fn a_hand_that_moves_is_not_holding_a_gesture() {
    let mut gestures = Gestures::default();
    // An open palm swept across a palm a look (a hand on its way, or a
    // wave): never said as raised.
    let said: Vec<Said> = (0..10u64)
        .flat_map(|n| {
            let x = if n % 2 == 0 { 0.62 } else { 0.68 };
            gestures.look(
                n * LOOK,
                &[hand(x, 0.35, Some(Pose::OpenPalm))],
                Some(face()),
                ASPECT,
            )
        })
        .collect();
    assert!(said.is_empty(), "{said:?}");
}

/// The quarter palm itself (19 Dec): a raised hand drifting a third of its
/// palm each look (0.02 of the frame, the palm 0.06) is a hand resting
/// beside the face, never said; one drifting a fifth of it (0.012) is held.
#[test]
fn a_raised_hand_is_held_within_a_quarter_of_its_palm_look_to_look() {
    assert_eq!(RAISED_STILL_PALMS, 0.25);
    for (step, said_once) in [(0.02, false), (0.012, true)] {
        let mut gestures = Gestures::default();
        let said: Vec<Said> = (0..12u64)
            .flat_map(|n| {
                let x = 0.62 + step * (n % 2) as f32;
                gestures.look(
                    n * LOOK,
                    &[hand(x, 0.35, Some(Pose::OpenPalm))],
                    Some(face()),
                    ASPECT,
                )
            })
            .collect();
        assert_eq!(
            said.len(),
            usize::from(said_once),
            "{step} a look: {said:?}"
        );
    }
}

#[test]
fn an_open_palm_below_the_neck_over_the_face_or_at_the_mouth_is_not_raised() {
    // At the chest; over the face; at the mouth; another pose beside the head.
    for seen in [
        hand(0.62, 0.62, Some(Pose::OpenPalm)),
        hand(0.5, 0.4, Some(Pose::OpenPalm)),
        hand(0.52, 0.47, Some(Pose::OpenPalm)),
        hand(0.62, 0.35, Some(Pose::ThumbsUp)),
        hand(0.62, 0.35, Some(Pose::Point)),
    ] {
        let mut gestures = Gestures::default();
        assert!(looks(&mut gestures, 0, 10, &[seen]).is_empty(), "{seen:?}");
    }
}

#[test]
fn a_hand_outside_the_near_persons_square_or_with_no_near_face_is_not_judged() {
    let mut gestures = Gestures::default();
    let far = [hand(0.95, 0.3, Some(Pose::OpenPalm))];
    assert!(looks(&mut gestures, 0, 10, &far).is_empty());
    let mut gestures = Gestures::default();
    for n in 0..10 {
        assert!(
            gestures
                .look(n * LOOK, &[raised()], None, ASPECT)
                .is_empty()
        );
    }
}

#[test]
fn two_hands_are_followed_apart() {
    let mut gestures = Gestures::default();
    let left = hand(0.36, 0.33, Some(Pose::OpenPalm));
    let mut said: Vec<f32> = (0..6u64)
        .flat_map(|n| {
            // Given in either order.
            let hands = if n % 2 == 0 {
                [left, raised()]
            } else {
                [raised(), left]
            };
            gestures.look(n * LOOK, &hands, Some(face()), ASPECT)
        })
        .map(|said| said.x)
        .collect();
    said.sort_by(f32::total_cmp);
    assert_eq!(said, vec![0.36, 0.62]);
}

#[test]
fn a_hand_gone_long_enough_is_a_new_hand() {
    let mut gestures = Gestures::default();
    assert_eq!(looks(&mut gestures, 0, 6, &[raised()]).len(), 1);
    // Gone for a second, then back raised: said again.
    let back = 6 * LOOK + HAND_GONE_US + 300_000;
    assert_eq!(looks(&mut gestures, back, 6, &[raised()]).len(), 1);
}
