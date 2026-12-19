use super::*;

fn frame_of(width: usize, height: usize, fill: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            rgb.extend(fill(x, y));
        }
    }
    rgb
}

#[test]
fn the_anchors_are_mediapipes_table() {
    let anchors = anchors();
    assert_eq!(anchors.len(), ANCHORS);
    // mp_palmdet.py's first, its 1152nd (the first at stride 16) and its last.
    assert!((anchors[0].0 - 0.020_833_33).abs() < 1e-6);
    assert!((anchors[0].1 - 0.020_833_33).abs() < 1e-6);
    assert_eq!(anchors[0], anchors[1]);
    assert!((anchors[1152].0 - 0.041_666_67).abs() < 1e-6);
    assert!((anchors[2015].0 - 0.958_333_3).abs() < 1e-6);
    assert!((anchors[2015].1 - 0.958_333_3).abs() < 1e-6);
}

#[test]
fn the_whole_frame_is_letterboxed_and_the_face_square_sits_round_the_face() {
    let whole = Square::whole(1280, 960);
    assert_eq!(
        whole,
        Square {
            x: 0.0,
            y: -160.0,
            side: 1280.0
        }
    );
    let square = Square::around_face((600.0, 300.0, 100.0, 120.0), 1280, 960).unwrap();
    assert_eq!(square.side, 550.0);
    // Centred half a face width below the face's centre.
    assert!((square.x + 275.0 - 650.0).abs() < 1e-3);
    assert!((square.y + 275.0 - 410.0).abs() < 1e-3);
    assert!(square.holds(650.0, 140.0), "a hand above the head is in it");
    assert!(!square.holds(100.0, 410.0));
    // A face so near the square would be the frame: the whole frame instead.
    assert_eq!(
        Square::around_face((400.0, 100.0, 220.0, 300.0), 1280, 960),
        None
    );
    assert_eq!(Square::around_face((0.0, 0.0, 0.0, 10.0), 1280, 960), None);
}

#[test]
fn the_palm_input_averages_the_frame_under_each_pixel_and_is_black_past_it() {
    // A 1280 by 960 frame: red on the left half, blue on the right.
    let rgb = frame_of(
        1280,
        960,
        |x, _| if x < 640 { [200, 0, 0] } else { [0, 0, 100] },
    );
    let frame = Rgb {
        rgb: &rgb,
        width: 1280,
        height: 960,
    };
    let input = palm_input(&frame, Square::whole(1280, 960)).unwrap();
    assert_eq!(input.len(), PALM_BYTES);
    let at = |row: usize, column: usize| {
        let i = (row * PALM_SIDE + column) * 3;
        [input[i], input[i + 1], input[i + 2]]
    };
    // The letterbox: 24 rows of black above and below (160 of 1280's 6.67).
    assert_eq!(at(5, 50), [0, 0, 0]);
    assert_eq!(at(186, 50), [0, 0, 0]);
    assert_eq!(at(96, 40), [200, 0, 0]);
    assert_eq!(at(96, 150), [0, 0, 100]);
    // Not a frame.
    let short = Rgb {
        rgb: &rgb[..10],
        width: 1280,
        height: 960,
    };
    assert_eq!(palm_input(&short, Square::whole(1280, 960)), None);
}

/// Outputs with one palm at anchor `index`: its centre `(dx, dy)` and size
/// `(w, h)` in the detector's pixels from the anchor, its points around it.
fn one_palm(numbers: &mut [f32], scores: &mut [f32], index: usize, score: f32, w: f32) {
    let d = &mut numbers[index * PALM_NUMBERS..(index + 1) * PALM_NUMBERS];
    d[0] = 2.0;
    d[1] = -3.0;
    d[2] = w;
    d[3] = w;
    for k in 0..7 {
        d[4 + 2 * k] = k as f32;
        d[5 + 2 * k] = -(k as f32);
    }
    scores[index] = score;
}

#[test]
fn palms_decode_onto_the_frame_and_one_of_two_overlapping_is_kept() {
    let anchors = anchors();
    let mut numbers = vec![0.0f32; ANCHORS * PALM_NUMBERS];
    let mut scores = vec![-10.0f32; ANCHORS];
    // Anchor 300 (stride 8, cell 6 across, row 6: (6.5/24, 6.5/24)).
    one_palm(&mut numbers, &mut scores, 300, 3.0, 24.0);
    // Its twin, a little less sure, the same place: one of the two.
    one_palm(&mut numbers, &mut scores, 301, 2.0, 24.0);
    // Another, unsure: dropped.
    one_palm(&mut numbers, &mut scores, 1500, -1.0, 20.0);
    let square = Square {
        x: 100.0,
        y: 50.0,
        side: 384.0,
    };
    let palms = decode_palms(&numbers, &scores, true, square, &anchors).unwrap();
    assert_eq!(palms.len(), 1);
    let palm = &palms[0];
    assert!((palm.score - 1.0 / (1.0 + (-3.0f32).exp())).abs() < 1e-6);
    let (ax, ay) = anchors[300];
    let cx = 100.0 + (2.0 / 192.0 + ax) * 384.0;
    let cy = 50.0 + (-3.0 / 192.0 + ay) * 384.0;
    assert!((palm.centre().0 - cx).abs() < 1e-3);
    assert!((palm.centre().1 - cy).abs() < 1e-3);
    // 24 of the detector's pixels are 48 of this square's.
    assert!((palm.edges[2] - palm.edges[0] - 48.0).abs() < 1e-3);
    assert!((palm.points[3].0 - (100.0 + (3.0 / 192.0 + ax) * 384.0)).abs() < 1e-3);
    // Already through the sigmoid: taken as they are.
    let probabilities: Vec<f32> = scores
        .iter()
        .map(|s| if *s > 0.0 { 0.9 } else { 0.1 })
        .collect();
    let palms = decode_palms(&numbers, &probabilities, false, square, &anchors).unwrap();
    assert_eq!(palms.len(), 1);
    assert!((palms[0].score - 0.9).abs() < 1e-6);
    // Wrong sizes and non-numbers are refused, never a palm.
    assert!(decode_palms(&numbers[1..], &scores, true, square, &anchors).is_err());
    scores[7] = f32::NAN;
    assert!(decode_palms(&numbers, &scores, true, square, &anchors).is_err());
}

#[test]
fn the_hand_crop_maps_landmarks_as_mp_handpose_does() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/hands/crop_geometry.json"
    ))
    .unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 6);
    for case in cases {
        let box_ = case["box"].as_array().unwrap();
        let number = |v: &serde_json::Value| v.as_f64().unwrap() as f32;
        let mut points = [(0.0, 0.0); 7];
        for (point, given) in points.iter_mut().zip(case["points"].as_array().unwrap()) {
            *point = (number(&given[0]), number(&given[1]));
        }
        let palm = Palm {
            edges: [
                number(&box_[0]),
                number(&box_[1]),
                number(&box_[2]),
                number(&box_[3]),
            ],
            points,
            score: 0.9,
        };
        let crop = HandCrop::of(&palm).unwrap();
        // mp_handpose.py cuts its boxes at whole pixels; this crop does not.
        assert!(
            (crop.side - number(&case["side"])).abs() < 1.5,
            "side {} against {}",
            crop.side,
            case["side"]
        );
        let landmarks: Vec<f32> = case["landmarks"]
            .as_array()
            .unwrap()
            .iter()
            .map(number)
            .collect();
        let hand = decode_hand(&landmarks, 0.9, crop).unwrap().unwrap();
        for (point, expected) in hand.points.iter().zip(case["expected"].as_array().unwrap()) {
            assert!(
                (point.0 - number(&expected[0])).abs() < 2.5
                    && (point.1 - number(&expected[1])).abs() < 2.5
                    && (point.2 - number(&expected[2])).abs() < 0.5,
                "{point:?} against {expected}"
            );
        }
    }
}

#[test]
fn the_hand_crop_input_is_the_turned_square() {
    // An upright palm: the crop is not turned, and its middle is the
    // palm box's centre moved up.
    let palm = Palm {
        edges: [600.0, 500.0, 700.0, 600.0],
        points: [
            (650.0, 590.0),
            (680.0, 585.0),
            (650.0, 510.0),
            (620.0, 512.0),
            (685.0, 515.0),
            (615.0, 520.0),
            (695.0, 560.0),
        ],
        score: 0.9,
    };
    let crop = HandCrop::of(&palm).unwrap();
    assert!(crop.sin.abs() < 1e-6 && (crop.cos - 1.0).abs() < 1e-6);
    // The seven points span 80 across and 80 down: 240 across, centred
    // 0.4 of 80 above their middle (550).
    assert!((crop.side - 240.0).abs() < 1e-3);
    assert!((crop.centre.0 - 655.0).abs() < 1e-3 && (crop.centre.1 - 518.0).abs() < 1e-3);
    // A white frame with a black left half: the crop's left half black.
    let rgb = frame_of(
        1280,
        960,
        |x, _| if x < 655 { [0, 0, 0] } else { [255, 255, 255] },
    );
    let frame = Rgb {
        rgb: &rgb,
        width: 1280,
        height: 960,
    };
    let input = crop.input(&frame).unwrap();
    assert_eq!(input.len(), HAND_BYTES);
    assert_eq!(input[(112 * HAND_SIDE + 20) * 3], 0);
    assert_eq!(input[(112 * HAND_SIDE + 200) * 3], 255);
}

#[test]
fn an_unsure_hand_or_one_off_its_crop_is_no_hand() {
    let crop = HandCrop {
        centre: (100.0, 100.0),
        side: 224.0,
        cos: 1.0,
        sin: 0.0,
        pivot: (100.0, 100.0),
    };
    let landmarks = vec![100.0f32; 63];
    assert_eq!(decode_hand(&landmarks, 0.3, crop), Ok(None));
    assert!(decode_hand(&landmarks[1..], 0.9, crop).is_err());
    let mut far = landmarks.clone();
    far[0] = 900.0;
    assert!(decode_hand(&far, 0.9, crop).is_err());
    let mut nan = landmarks;
    nan[5] = f32::NAN;
    assert!(decode_hand(&nan, 0.9, crop).is_err());
}

/// A made hand, upright, in the frame's pixels: each finger straight out
/// along its direction or curled back to the palm.
pub(crate) fn made_hand(thumb: &str, fingers_out: [bool; 4], turn_deg: f32) -> Hand {
    let mut points = [(0.0f32, 0.0f32, 0.0f32); 21];
    // The wrist at the origin; the knuckles 80 above it, spread.
    let wrist = (0.0, 0.0);
    let roots = [(-30.0, -80.0), (-10.0, -85.0), (10.0, -82.0), (28.0, -75.0)];
    points[0] = (wrist.0, wrist.1, 0.0);
    for (k, (&(rx, ry), &out)) in roots.iter().zip(fingers_out.iter()).enumerate() {
        let base = 5 + 4 * k;
        points[base] = (rx, ry, 0.0);
        if out {
            for j in 1..4 {
                points[base + j] = (rx, ry - 28.0 * j as f32, 0.0);
            }
        } else {
            // Bent down at the middle joint, the tip back near the palm.
            points[base + 1] = (rx, ry - 25.0, 0.0);
            points[base + 2] = (rx + 3.0, ry - 10.0, 0.0);
            points[base + 3] = (rx + 4.0, ry + 15.0, 0.0);
        }
    }
    // The thumb from the wrist's side.
    points[1] = (-25.0, -20.0, 0.0);
    points[2] = (-45.0, -40.0, 0.0);
    match thumb {
        "up" => {
            points[2] = (-45.0, -70.0, 0.0);
            points[3] = (-45.0, -110.0, 0.0);
            points[4] = (-45.0, -150.0, 0.0);
            points[1] = (-40.0, -30.0, 0.0);
        }
        "out" => {
            points[3] = (-65.0, -60.0, 0.0);
            points[4] = (-85.0, -80.0, 0.0);
        }
        _ => {
            points[3] = (-35.0, -60.0, 0.0);
            points[4] = (-25.0, -75.0, 0.0);
        }
    }
    let (sin, cos) = turn_deg.to_radians().sin_cos();
    for point in &mut points {
        let (x, y) = (point.0, point.1);
        *point = (500.0 + cos * x - sin * y, 500.0 + sin * x + cos * y, 0.0);
    }
    Hand {
        points,
        presence: 0.9,
        crop: HandCrop {
            centre: (500.0, 450.0),
            side: 300.0,
            cos: 1.0,
            sin: 0.0,
            pivot: (500.0, 450.0),
        },
    }
}

#[test]
fn the_fingers_say_an_open_palm_upright_and_the_net_the_rest() {
    assert_eq!(
        pose(&made_hand("out", [true; 4], 0.0)),
        Some(Pose::OpenPalm)
    );
    assert!(open(&made_hand("out", [true; 4], 30.0)));
    // An open palm lying flat is not raised.
    assert_ne!(
        pose(&made_hand("out", [true; 4], 90.0)),
        Some(Pose::OpenPalm)
    );
    assert!(!open(&made_hand("out", [true; 4], 90.0)));
    // A fist and a peace sign are no open palm; whether they are a
    // thumbs-up or an index up is the net's to say, on real hands
    // (the test below), not on these made ones.
    for made in [
        made_hand("in", [false; 4], 0.0),
        made_hand("in", [true, true, false, false], 0.0),
    ] {
        assert_ne!(pose(&made), Some(Pose::OpenPalm));
        assert!(!open(&made));
    }
}

/// The wave's lean (`lean`): the wrist to the middle finger's root against
/// up, in degrees, positive to the picture's right; not a number for a hand
/// with no palm.
#[test]
fn a_hands_lean_is_its_palm_against_up_positive_to_the_right() {
    let mut upright = made_hand("in", [true; 4], 0.0);
    upright.points[9] = (upright.points[0].0, upright.points[0].1 - 80.0, 0.0);
    assert!(lean(&upright).abs() < 1e-4, "{}", lean(&upright));
    let straight = lean(&made_hand("in", [true; 4], 0.0));
    for turn in [-30.0f32, 15.0, 45.0] {
        let turned = lean(&made_hand("in", [true; 4], turn));
        assert!(
            (turned - straight - turn).abs() < 1e-3,
            "{turn}: {turned} against {straight}"
        );
    }
    let mut flat = made_hand("in", [true; 4], 0.0);
    flat.points[9] = flat.points[0];
    assert!(lean(&flat).is_nan());
}

/// A hand the net cannot read is no thumbs-up and no index up: one with no
/// palm length (the wrist on the middle finger's root, or either not a
/// number), or with any point not a number, has no features, so no
/// chances (0 to `gestures`) and no sign; and chances that are not numbers
/// are no sign either.
#[test]
fn a_hand_with_no_palm_length_or_a_point_not_a_number_is_no_sign() {
    let mut flat = made_hand("in", [true; 4], 0.0);
    flat.points[9] = flat.points[0];
    assert!(pose_net::features(&flat.points).is_none());
    assert_eq!(pose_net::pose(&flat), None);
    let mut lost = made_hand("in", [true; 4], 0.0);
    lost.points[9].0 = f32::NAN;
    assert!(pose_net::features(&lost.points).is_none());
    for k in [4, 8, 20] {
        let mut odd = made_hand("up", [false; 4], 0.0);
        odd.points[k].1 = f32::NAN;
        assert!(pose_net::features(&odd.points).is_none(), "point {k}");
        assert_eq!(pose_net::read(&odd), None, "point {k}");
        let (pose, signs) = read(&odd);
        assert!(
            !matches!(pose, Some(Pose::ThumbsUp | Pose::IndexUp)),
            "{pose:?}"
        );
        assert_eq!(signs, [0.0; 2]);
    }
    assert_eq!(pose_net::sign(&[f32::NAN; 4]), None);
    assert_eq!(pose_net::sign(&[0.0, f32::NAN, 0.0, 0.0]), None);
}

/// HaGRID test-split hands (the lamp's palm and landmark path, numbers
/// only), each with the chances `classifier.py`'s float64 net gives it
/// (`export_rust.py` wrote both): the net here gives the same, and says a
/// thumbs-up for a thumbs-up, an index up for an index finger held up,
/// and neither for an open palm or another hand.
#[test]
fn the_pose_net_reads_hagrids_hands_as_classifier_py_does() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/hands/pose_net.json")).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    let mut said = std::collections::BTreeMap::new();
    for case in cases {
        let id = case["id"].as_str().unwrap();
        let mut points = [(0.0f32, 0.0f32, 0.0f32); 21];
        for (point, numbers) in points.iter_mut().zip(case["landmarks"].as_array().unwrap()) {
            let n = |k: usize| numbers[k].as_f64().unwrap() as f32;
            *point = (n(0), n(1), n(2));
        }
        let features = pose_net::features(&points).unwrap();
        let chances = pose_net::chances(&features);
        for (got, want) in chances.iter().zip(case["chances"].as_array().unwrap()) {
            let want = want.as_f64().unwrap() as f32;
            assert!((got - want).abs() < 1e-4, "{id}: {chances:?}");
        }
        let hand = Hand {
            points,
            presence: 0.9,
            crop: made_hand("in", [false; 4], 0.0).crop,
        };
        let pose = pose_net::pose(&hand);
        let truth = case["truth"].as_str().unwrap();
        *said.entry(truth).or_insert(0) += 1;
        match truth {
            "thumbs_up" => assert_eq!(pose, Some(Pose::ThumbsUp), "{id}"),
            "point" => assert_eq!(pose, Some(Pose::IndexUp), "{id}"),
            _ => assert_eq!(pose, None, "{id}"),
        }
    }
    // Each of the four kinds of hand is there.
    assert_eq!(
        said.into_iter().collect::<Vec<_>>(),
        [
            ("none", 3),
            ("point", 3),
            ("raised_hand", 3),
            ("thumbs_up", 3)
        ]
    );
}

/// HaGRID's thumbs-ups and index fingers up (the fixture above) held 10 s,
/// four looks a second, each landmark moved by 4% of the palm each look
/// (a normal draw, as a held hand's landmarks jitter): read and judged as
/// the look does (`read`, `gestures::Gestures`), each is said once, as
/// itself.
#[test]
fn a_held_thumbs_up_or_index_up_whose_landmarks_jitter_is_said_once() {
    use crate::gestures::{Face, Gestures, HandSeen, Kind};
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/hands/pose_net.json")).unwrap();
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut uniform = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed >> 40) as f32 + 0.5) / (1u64 << 24) as f32
    };
    let mut normal = move || {
        let (a, b) = (uniform(), uniform());
        (-2.0 * a.ln()).sqrt() * (std::f32::consts::TAU * b).cos()
    };
    // A 1000 by 1000 frame: the fixture's pixels as shares.
    let side = 1000.0;
    let mut held = 0;
    for case in fixture["cases"].as_array().unwrap() {
        let kind = match case["truth"].as_str().unwrap() {
            "thumbs_up" => Kind::ThumbsUp,
            "point" => Kind::IndexUp,
            _ => continue,
        };
        held += 1;
        let mut points = [(0.0f32, 0.0f32, 0.0f32); 21];
        for (point, numbers) in points.iter_mut().zip(case["landmarks"].as_array().unwrap()) {
            let n = |k: usize| numbers[k].as_f64().unwrap() as f32;
            *point = (n(0), n(1), n(2));
        }
        let still = Hand {
            points,
            presence: 0.9,
            crop: made_hand("in", [false; 4], 0.0).crop,
        };
        let (cx, cy) = still.centre();
        let palm = still.palm();
        // A face beside the hand: 1.5 of its widths across, level with it.
        let width = 2.0 * palm / side;
        let face = Face {
            x: cx / side - 1.5 * width - width / 2.0,
            y: cy / side - 0.6 * width,
            width,
            height: 1.2 * width,
        };
        let mut gestures = Gestures::default();
        let mut said = Vec::new();
        for look in 0..40u64 {
            let mut moved = still.clone();
            for point in &mut moved.points {
                point.0 += 0.04 * palm * normal();
                point.1 += 0.04 * palm * normal();
                point.2 += 0.04 * palm * normal();
            }
            let (pose, signs) = read(&moved);
            let (x, y) = moved.centre();
            let seen = HandSeen {
                x: x / side,
                y: y / side,
                palm: moved.palm() / side,
                pose,
                signs,
                presence: 0.9,
                open: open(&moved),
                lean: lean(&moved),
            };
            said.extend(
                gestures
                    .look(look * 250_000, &[seen], Some(face), 1.0)
                    .into_iter()
                    .map(|said| said.kind),
            );
        }
        let id = case["id"].as_str().unwrap();
        assert_eq!(said, [kind], "{id}");
    }
    assert_eq!(held, 6);
}
