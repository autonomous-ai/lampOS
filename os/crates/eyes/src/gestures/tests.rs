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
        open: pose == Some(Pose::OpenPalm),
        lean: 0.0,
    }
}

/// An open hand at `(x, y)` leaning `lean` degrees (right positive): a
/// wave's look. Not an upright open palm (no pose): a raised hand is not
/// in question.
fn leaning(x: f32, y: f32, lean: f32) -> HandSeen {
    HandSeen {
        open: true,
        lean,
        ..hand(x, y, None)
    }
}

/// A hand at `(x, y)` swinging between `-swing` and `swing` degrees, a
/// turn a look from its second, `looks` looks from `from`: the gestures
/// said.
fn wave(gestures: &mut Gestures, from: u64, looks: u64, x: f32, y: f32, swing: f32) -> Vec<Said> {
    (0..looks)
        .flat_map(|n| {
            let lean = if n % 2 == 0 { -swing } else { swing };
            gestures.look(
                from + n * LOOK,
                &[leaning(x, y, lean)],
                Some(face()),
                ASPECT,
            )
        })
        .collect()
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

#[test]
fn an_open_hand_swinging_by_the_face_is_a_wave_said_once() {
    let mut gestures = Gestures::default();
    // Left, then right (its way), left (a turn) and right (the second
    // turn): said on the fourth look, 0.75 s after the first.
    assert!(wave(&mut gestures, 0, 3, 0.62, 0.35, 15.0).is_empty());
    let said = gestures.look(3 * LOOK, &[leaning(0.62, 0.35, 15.0)], Some(face()), ASPECT);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].kind, Kind::Wave);
    assert_eq!(said[0].kind.word(), "wave");
    assert_eq!((said[0].x, said[0].y, said[0].size), (0.62, 0.35, 0.06));
    assert_eq!(said[0].at_us, 3 * LOOK);
    // Waving on: said once.
    let on = wave(&mut gestures, 4 * LOOK, 12, 0.62, 0.35, 15.0);
    assert!(on.is_empty(), "{on:?}");
    // Held still (no turn) WAVE_REST_US, then waving again: said again.
    let rest = 16 * LOOK;
    let still = (0..(WAVE_REST_US / LOOK) + 1)
        .flat_map(|n| {
            gestures.look(
                rest + n * LOOK,
                &[leaning(0.62, 0.35, 0.0)],
                Some(face()),
                ASPECT,
            )
        })
        .count();
    assert_eq!(still, 0);
    let again = rest + (WAVE_REST_US / LOOK + 1) * LOOK;
    let said = wave(&mut gestures, again, 4, 0.62, 0.35, 15.0);
    assert_eq!(
        said.iter().map(|said| said.kind).collect::<Vec<_>>(),
        [Kind::Wave]
    );
}

#[test]
fn a_wave_is_said_beside_the_head_and_at_the_chin_line_never_over_the_face_or_the_hair() {
    // Beside the head, above it, just under the chin line: waves.
    let chin = 0.385 + (WAVE_DOWN - 0.05) * 0.1 * ASPECT;
    let high = 0.385 - (WAVE_UP - 0.1) * 0.1 * ASPECT;
    for (x, y) in [(0.36, 0.3), (0.6, chin), (0.65, high)] {
        let mut gestures = Gestures::default();
        let said = wave(&mut gestures, 0, 6, x, y, 15.0);
        assert_eq!(said.len(), 1, "at {x}, {y}: {said:?}");
        assert_eq!(said[0].kind, Kind::Wave);
    }
    // Over the face, in the hair (under WAVE_OVER_FACE across from the
    // face's middle), and higher than WAVE_UP above it: none.
    let hair = 0.385 - 1.0 * 0.1 * ASPECT;
    let above = 0.385 - (WAVE_UP + 0.1) * 0.1 * ASPECT;
    for (x, y) in [(0.5, 0.33), (0.52, hair), (0.65, above)] {
        let mut gestures = Gestures::default();
        let said = wave(&mut gestures, 0, 12, x, y, 15.0);
        assert!(said.is_empty(), "at {x}, {y}: {said:?}");
    }
    // A hand that crosses the face on one look in four still waves.
    let mut gestures = Gestures::default();
    let said: Vec<Said> = (0..8u64)
        .flat_map(|n| {
            let x = if n % 4 == 3 { 0.52 } else { 0.62 };
            let lean = if n % 2 == 0 { -15.0 } else { 15.0 };
            gestures.look(n * LOOK, &[leaning(x, 0.35, lean)], Some(face()), ASPECT)
        })
        .collect();
    assert_eq!(
        said.iter().map(|said| said.kind).collect::<Vec<_>>(),
        [Kind::Wave]
    );
}

#[test]
fn a_swing_too_small_too_slow_too_low_or_of_a_closed_hand_is_no_wave() {
    // Under WAVE_SWING_DEGREES: a hand's jitter.
    let mut gestures = Gestures::default();
    let small = WAVE_SWING_DEGREES / 2.0 - 0.2;
    assert!(wave(&mut gestures, 0, 12, 0.62, 0.35, small).is_empty());
    // At the chest, under WAVE_DOWN face widths below the face's middle:
    // hands talking.
    let mut gestures = Gestures::default();
    let low = 0.385 + (WAVE_DOWN + 0.1) * 0.1 * ASPECT;
    assert!(wave(&mut gestures, 0, 12, 0.62, low, 15.0).is_empty());
    // A closed hand (a fist or a cup turned): never open.
    let mut gestures = Gestures::default();
    let said: Vec<Said> = (0..12u64)
        .flat_map(|n| {
            let seen = HandSeen {
                open: false,
                lean: if n % 2 == 0 { -15.0 } else { 15.0 },
                ..hand(0.62, 0.35, None)
            };
            gestures.look(n * LOOK, &[seen], Some(face()), ASPECT)
        })
        .collect();
    assert!(said.is_empty(), "{said:?}");
    // Turns more than WAVE_HALF_US apart (a slow sway, a turn every five
    // looks): each starts the count again.
    let mut gestures = Gestures::default();
    let said: Vec<Said> = (0..30u64)
        .flat_map(|n| {
            let lean = if (n / 5) % 2 == 0 { -15.0 } else { 15.0 };
            gestures.look(n * LOOK, &[leaning(0.62, 0.35, lean)], Some(face()), ASPECT)
        })
        .collect();
    assert!(said.is_empty(), "{said:?}");
}

#[test]
fn a_hand_leaning_one_way_and_back_once_is_no_wave() {
    // One turn (a swipe, or a hand put down and lifted): not two.
    let mut gestures = Gestures::default();
    let said: Vec<Said> = [0.0, -20.0, -30.0, -10.0, 10.0, 15.0, 15.0, 15.0]
        .iter()
        .enumerate()
        .flat_map(|(n, &lean)| {
            gestures.look(
                n as u64 * LOOK,
                &[leaning(0.62, 0.35, lean)],
                Some(face()),
                ASPECT,
            )
        })
        .collect();
    assert!(said.is_empty(), "{said:?}");
}

#[test]
fn a_wave_with_a_missed_look_is_still_a_wave_and_a_lean_not_a_number_turns_nothing() {
    let mut gestures = Gestures::default();
    let mut said = Vec::new();
    // A look without the hand between two turns.
    for (n, lean) in [(0u64, -15.0), (1, 15.0), (3, -15.0), (4, 15.0)] {
        said.extend(gestures.look(n * LOOK, &[leaning(0.62, 0.35, lean)], Some(face()), ASPECT));
    }
    assert_eq!(
        said.iter().map(|said| said.kind).collect::<Vec<_>>(),
        [Kind::Wave]
    );
    let mut gestures = Gestures::default();
    let said: Vec<Said> = (0..8u64)
        .flat_map(|n| {
            let lean = if n % 2 == 0 { f32::NAN } else { 15.0 };
            gestures.look(n * LOOK, &[leaning(0.62, 0.35, lean)], Some(face()), ASPECT)
        })
        .collect();
    assert!(said.is_empty(), "{said:?}");
}

#[test]
fn a_raised_hand_held_still_then_waved_is_each_once() {
    let mut gestures = Gestures::default();
    // Held still five looks, its lean never swinging: a raised hand.
    let mut said = looks(&mut gestures, 0, 5, &[raised()]);
    // Then waved where it is: a wave, once.
    said.extend(wave(&mut gestures, 5 * LOOK, 8, 0.62, 0.35, 15.0));
    assert_eq!(
        said.iter().map(|said| said.kind).collect::<Vec<_>>(),
        [Kind::RaisedHand, Kind::Wave]
    );
}

#[test]
fn a_slow_wave_beside_the_head_is_a_wave_and_no_raised_hand_before_it() {
    // An upright open palm beside the head, its lean swinging a way every
    // three looks: its first turn (look 6) comes after a raised hand's
    // HOLD_LOOKS, its second at look 9 (2.25 s). The raised hand waits
    // while the lean swung within WAVE_HALF_US, and the wave is its raised
    // hand.
    let mut gestures = Gestures::default();
    let said: Vec<Said> = (0..16u64)
        .flat_map(|n| {
            let seen = HandSeen {
                lean: if (n / 3) % 2 == 0 { -15.0 } else { 15.0 },
                ..raised()
            };
            gestures.look(n * LOOK, &[seen], Some(face()), ASPECT)
        })
        .collect();
    assert_eq!(
        said.iter()
            .map(|said| (said.kind, said.at_us))
            .collect::<Vec<_>>(),
        [(Kind::Wave, 9 * LOOK)]
    );
}

#[test]
fn a_wave_whose_hand_is_lost_and_found_again_is_said_once() {
    let mut gestures = Gestures::default();
    // Waved, said on its fourth look; waving on to look 7.
    let said = wave(&mut gestures, 0, 8, 0.62, 0.35, 15.0);
    assert_eq!(said.len(), 1, "{said:?}");
    // The hand unseen past HAND_GONE_US, then found again waving: a new
    // hand, the same waving, within WAVE_COOL_US of the last turn.
    let back = 7 * LOOK + HAND_GONE_US + LOOK;
    assert!(back + 3 * LOOK - 7 * LOOK < WAVE_COOL_US);
    let again = wave(&mut gestures, back, 8, 0.62, 0.35, 15.0);
    assert!(again.is_empty(), "{again:?}");
    // Held still past WAVE_COOL_US (its turns kept the cool-down), then
    // waved again: a new wave.
    let still_from = back + 8 * LOOK;
    let still_looks = WAVE_COOL_US / LOOK + 1;
    let still = looks(
        &mut gestures,
        still_from,
        still_looks,
        &[leaning(0.62, 0.35, 0.0)],
    );
    assert!(still.is_empty(), "{still:?}");
    let later = wave(
        &mut gestures,
        still_from + still_looks * LOOK,
        4,
        0.62,
        0.35,
        15.0,
    );
    assert_eq!(
        later.iter().map(|said| said.kind).collect::<Vec<_>>(),
        [Kind::Wave]
    );
}

#[test]
fn an_upright_open_palm_waving_beside_the_head_is_a_wave_not_also_a_raised_hand() {
    let mut gestures = Gestures::default();
    let said: Vec<Said> = (0..16u64)
        .flat_map(|n| {
            let seen = HandSeen {
                lean: if n % 2 == 0 { -15.0 } else { 15.0 },
                ..raised()
            };
            gestures.look(n * LOOK, &[seen], Some(face()), ASPECT)
        })
        .collect();
    assert_eq!(
        said.iter().map(|said| said.kind).collect::<Vec<_>>(),
        [Kind::Wave]
    );
}
