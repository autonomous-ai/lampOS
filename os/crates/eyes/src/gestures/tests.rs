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

/// A hand with `pose`, the pose net sure of a thumbs-up or an index up.
fn hand(x: f32, y: f32, pose: Option<Pose>) -> HandSeen {
    let signs = match pose {
        Some(Pose::ThumbsUp) => [0.99, 0.0],
        Some(Pose::IndexUp) => [0.0, 0.99],
        _ => [0.0; 2],
    };
    HandSeen {
        x,
        y,
        palm: 0.06,
        pose,
        signs,
        presence: 0.9,
    }
}

/// A hand the pose net gives an index up `chance` of, under its bar: no
/// pose.
fn index_at(x: f32, y: f32, chance: f32) -> HandSeen {
    HandSeen {
        signs: [0.0, chance],
        ..hand(x, y, None)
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
fn a_raised_hand_held_five_looks_is_said_once_and_again_after_it_is_let_go() {
    let mut gestures = Gestures::default();
    assert!(looks(&mut gestures, 0, 4, &[raised()]).is_empty());
    let said = gestures.look(4 * LOOK, &[raised()], Some(face()), ASPECT);
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].kind, Kind::RaisedHand);
    assert_eq!(said[0].at_us, 4 * LOOK);
    assert_eq!((said[0].x, said[0].y, said[0].size), (0.62, 0.35, 0.06));
    // Held on: not said again, nor after one look that missed the hand.
    assert!(looks(&mut gestures, 5 * LOOK, 2, &[raised()]).is_empty());
    assert!(
        gestures
            .look(7 * LOOK, &[], Some(face()), ASPECT)
            .is_empty()
    );
    assert!(looks(&mut gestures, 8 * LOOK, 6, &[raised()]).is_empty());
    // Seen closed for two looks (a finger misread), then up again: not
    // said twice.
    let closed = [hand(0.62, 0.35, None)];
    assert!(looks(&mut gestures, 14 * LOOK, 2, &closed).is_empty());
    assert!(looks(&mut gestures, 16 * LOOK, 6, &[raised()]).is_empty());
    // Let go three looks, then up again: said again.
    assert!(looks(&mut gestures, 22 * LOOK, 3, &closed).is_empty());
    assert_eq!(looks(&mut gestures, 25 * LOOK, 5, &[raised()]).len(), 1);
}

#[test]
fn a_look_that_misses_the_hand_between_looks_without_it_does_not_re_arm_it() {
    // Reviewer 4's sequence on #10791: raised x5, closed x2, missed x1,
    // closed x1, raised x5. The closed looks are not three in a row, so
    // the hand that stayed up is said once in all.
    let mut gestures = Gestures::default();
    let closed = [hand(0.62, 0.35, None)];
    let mut said = looks(&mut gestures, 0, 5, &[raised()]);
    said.extend(looks(&mut gestures, 5 * LOOK, 2, &closed));
    said.extend(gestures.look(7 * LOOK, &[], Some(face()), ASPECT));
    said.extend(looks(&mut gestures, 8 * LOOK, 1, &closed));
    said.extend(looks(&mut gestures, 9 * LOOK, 5, &[raised()]));
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].at_us, 4 * LOOK);
    // Three closed looks in a row after it do re-arm it.
    assert!(looks(&mut gestures, 14 * LOOK, 3, &closed).is_empty());
    assert_eq!(looks(&mut gestures, 17 * LOOK, 5, &[raised()]).len(), 1);
}

#[test]
fn fewer_looks_or_looks_with_a_gap_say_nothing() {
    let mut gestures = Gestures::default();
    assert!(looks(&mut gestures, 0, 4, &[raised()]).is_empty());
    assert!(
        gestures
            .look(4 * LOOK, &[], Some(face()), ASPECT)
            .is_empty()
    );
    assert!(looks(&mut gestures, 5 * LOOK, 4, &[raised()]).is_empty());
    assert_eq!(
        gestures.look(9 * LOOK, &[raised()], Some(face()), ASPECT)[0].kind,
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
    // A little drift (a third of a palm a look) is still held.
    let mut gestures = Gestures::default();
    let said: Vec<Said> = (0..5u64)
        .flat_map(|n| {
            let x = 0.62 + 0.02 * (n % 2) as f32;
            gestures.look(
                n * LOOK,
                &[hand(x, 0.35, Some(Pose::OpenPalm))],
                Some(face()),
                ASPECT,
            )
        })
        .collect();
    assert_eq!(said.len(), 1);
}

#[test]
fn an_open_palm_below_the_neck_over_the_face_or_at_the_mouth_is_not_raised() {
    // At the chest; over the face; at the mouth.
    for seen in [
        hand(0.62, 0.62, Some(Pose::OpenPalm)),
        hand(0.5, 0.4, Some(Pose::OpenPalm)),
        hand(0.52, 0.47, Some(Pose::OpenPalm)),
    ] {
        let mut gestures = Gestures::default();
        assert!(looks(&mut gestures, 0, 10, &[seen]).is_empty(), "{seen:?}");
    }
}

#[test]
fn a_thumbs_up_or_an_index_up_held_four_looks_is_said_once_as_itself() {
    for (pose, kind, word) in [
        (Pose::ThumbsUp, Kind::ThumbsUp, "thumbs_up"),
        (Pose::IndexUp, Kind::IndexUp, "index_up"),
    ] {
        // Beside the head, and at the chest: anywhere in reach.
        for (x, y) in [(0.62, 0.35), (0.55, 0.62)] {
            let mut gestures = Gestures::default();
            let seen = [hand(x, y, Some(pose))];
            assert!(looks(&mut gestures, 0, 3, &seen).is_empty());
            let said = gestures.look(3 * LOOK, &seen, Some(face()), ASPECT);
            assert_eq!(said.len(), 1, "{pose:?} at {x}, {y}");
            assert_eq!(said[0].kind, kind);
            assert_eq!(said[0].kind.word(), word);
            assert_eq!((said[0].x, said[0].y), (x, y));
            // Held on: said once.
            assert!(looks(&mut gestures, 4 * LOOK, 6, &seen).is_empty());
        }
    }
    // A thumbs-up turned into an index up is each, once.
    let mut gestures = Gestures::default();
    let mut said = looks(
        &mut gestures,
        0,
        4,
        &[hand(0.62, 0.35, Some(Pose::ThumbsUp))],
    );
    said.extend(looks(
        &mut gestures,
        4 * LOOK,
        4,
        &[hand(0.62, 0.35, Some(Pose::IndexUp))],
    ));
    assert_eq!(
        said.iter().map(|said| said.kind).collect::<Vec<_>>(),
        [Kind::ThumbsUp, Kind::IndexUp]
    );
}

#[test]
fn a_held_index_up_whose_chance_dips_is_said_once_and_again_only_once_let_go() {
    let mut gestures = Gestures::default();
    let up = [hand(0.62, 0.35, Some(Pose::IndexUp))];
    let dip = [index_at(0.62, 0.35, 0.7)];
    let gone = [index_at(0.62, 0.35, 0.2)];
    assert_eq!(looks(&mut gestures, 0, 4, &up).len(), 1);
    // Held on, its chance dipping under the net's bar but not under
    // LET_GO_CHANCE, many looks: still held, never said again.
    let mut at = 4 * LOOK;
    for (hands, n) in [(&dip, 3), (&up, 1), (&dip, 5), (&up, 6), (&dip, 2)] {
        assert!(looks(&mut gestures, at, n, hands).is_empty());
        at += n * LOOK;
    }
    // Let go three looks, then up again: not yet said again (a thumbs-up
    // or an index up wants four).
    assert!(looks(&mut gestures, at, 3, &gone).is_empty());
    assert!(looks(&mut gestures, at + 3 * LOOK, 6, &up).is_empty());
    at += 9 * LOOK;
    // Let go four looks (one in between, under the bar but over
    // LET_GO_CHANCE, neither holds nor lets go), then up again: said again.
    assert!(looks(&mut gestures, at, 2, &gone).is_empty());
    assert!(looks(&mut gestures, at + 2 * LOOK, 1, &dip).is_empty());
    assert!(looks(&mut gestures, at + 3 * LOOK, 2, &gone).is_empty());
    assert_eq!(
        looks(&mut gestures, at + 5 * LOOK, 4, &up)
            .iter()
            .map(|said| said.kind)
            .collect::<Vec<_>>(),
        [Kind::IndexUp]
    );
}

#[test]
fn the_chin_zone_ends_where_chin_across_chin_up_and_chin_down_say() {
    // The face's middle is at (0.5, 0.385), a face width 0.1 across and
    // 0.1 * 4 / 3 down.
    let place = |across: f32, down: f32| (0.5 + across * 0.1, 0.385 + down * 0.1 * ASPECT);
    for (across, down, said) in [
        (CHIN_ACROSS - 0.02, 0.0, false),
        (CHIN_ACROSS + 0.02, 0.0, true),
        (-(CHIN_ACROSS - 0.02), 0.0, false),
        (-(CHIN_ACROSS + 0.02), 0.0, true),
        (0.0, CHIN_DOWN - 0.02, false),
        (0.0, CHIN_DOWN + 0.02, true),
        // Above the face's middle, over the face: in the zone.
        (0.3, -0.5, false),
        // Above the head: out of it.
        (0.0, -(CHIN_UP - 0.02), false),
        (0.0, -(CHIN_UP + 0.02), true),
    ] {
        let (x, y) = place(across, down);
        for pose in [Pose::ThumbsUp, Pose::IndexUp] {
            let mut gestures = Gestures::default();
            let seen = looks(&mut gestures, 0, 4, &[hand(x, y, Some(pose))]);
            assert_eq!(
                seen.len(),
                usize::from(said),
                "{pose:?} {across} across, {down} down"
            );
        }
    }
}

#[test]
fn a_thumbs_up_or_an_index_up_at_the_chin_or_the_mouth_is_not_one() {
    // At the mouth, at the chin, over the face: a hand resting there, thinking.
    for (x, y) in [(0.52, 0.47), (0.5, 0.5), (0.48, 0.38)] {
        for pose in [Pose::ThumbsUp, Pose::IndexUp] {
            let mut gestures = Gestures::default();
            let seen = [hand(x, y, Some(pose))];
            assert!(
                looks(&mut gestures, 0, 10, &seen).is_empty(),
                "{pose:?} at {x}, {y}"
            );
        }
    }
    // A raised hand's open palm is no thumbs-up or index up, nor are they
    // a raised hand: each is said as itself only.
    let mut gestures = Gestures::default();
    let said = looks(&mut gestures, 0, 10, &[raised()]);
    assert_eq!(
        said.iter().map(|said| said.kind).collect::<Vec<_>>(),
        [Kind::RaisedHand]
    );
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
    let mut said: Vec<f32> = (0..5u64)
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
    assert_eq!(looks(&mut gestures, 0, 5, &[raised()]).len(), 1);
    // Gone for a second, then back raised: said again.
    let back = 5 * LOOK + HAND_GONE_US + 300_000;
    assert_eq!(looks(&mut gestures, back, 5, &[raised()]).len(), 1);
}
