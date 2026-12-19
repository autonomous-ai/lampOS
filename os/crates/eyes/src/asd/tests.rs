use super::*;

// A head of 4, its numbers and its scores made by PyTorch (Light-ASD's own
// BGRU and an nn.Linear(4, 2), seeded, rounded to 3 places):
// lamp-vision-evals tools/attention_climb, 8 Dec.
const TINY_WEIGHTS: [f32; 250] = [
    0.041, -0.243, 1.066, 0.199, -0.810, 0.445, -0.266, 0.449, -0.674, 0.679, 0.558, 0.556, -0.504,
    -0.065, -0.047, 0.313, -0.206, -0.752, 0.324, 0.532, 0.517, 0.750, 0.874, -0.945, 0.345,
    -0.368, 0.324, -0.010, 0.872, -0.117, -0.237, -0.770, 0.164, -0.345, -0.322, -0.074, 0.870,
    -0.506, 0.232, -0.154, 0.090, -0.460, 0.265, -0.724, -0.077, -0.705, 0.697, 0.196, -0.829,
    0.614, -0.894, 0.085, -0.535, -0.381, 1.001, 0.632, 0.371, 0.142, 0.347, -0.057, 0.045, 0.050,
    0.241, -0.485, -0.513, -0.072, 0.264, 0.178, 0.341, 0.179, 0.594, 0.428, -0.981, -0.216,
    -0.095, -0.583, 0.065, 0.125, -0.427, 0.219, 0.191, 0.198, -0.771, -0.807, -0.283, -0.055,
    -0.385, -0.368, 0.885, -0.264, -0.750, 0.336, 0.061, -0.205, -0.128, 0.151, -0.384, -0.130,
    0.272, 0.320, -0.621, -0.840, 0.888, -0.702, 0.429, -0.043, 0.828, -0.062, -0.219, 0.391,
    0.119, -0.124, 0.341, 1.116, 0.330, -0.396, -0.595, -0.406, 0.605, -0.193, -0.776, 0.438,
    0.279, -0.573, 0.099, -0.603, -0.271, 0.254, -0.027, 0.638, 0.063, 0.525, -0.321, 0.528, 0.286,
    0.637, 0.142, -0.521, 0.011, 0.312, -1.369, -0.282, 0.135, 0.463, 0.232, 0.189, 0.480, -0.686,
    0.499, -0.074, -0.441, 0.603, -0.075, 0.396, 0.774, 0.008, 1.741, 0.477, -0.286, 0.415, -0.354,
    0.968, 0.015, 0.551, 0.473, -1.080, -0.292, 0.226, -0.526, 0.131, -0.271, 0.313, -0.215, 0.243,
    0.028, -0.393, 0.222, -1.384, 0.207, -0.059, 0.763, -0.143, 0.128, 0.780, 0.768, -0.293, 0.268,
    0.536, -0.888, 0.234, -0.074, 0.258, 0.705, -0.744, 0.028, 0.111, -0.061, 0.073, 0.604, -0.868,
    0.509, -0.202, 1.092, -0.059, -0.214, 0.155, -0.115, -0.202, -0.024, 0.223, 0.023, -0.047,
    0.644, 0.266, -0.335, -0.590, 0.653, 0.085, -0.252, 0.231, 0.086, 0.902, -0.096, 0.061, 0.660,
    0.725, -0.110, -0.409, -0.230, -0.655, 0.597, -0.885, -0.252, -0.717, -0.035, -0.640, 0.146,
    -0.174, -0.147, 0.205, -0.829, -0.482, -0.769, -0.133, 0.488, 0.234, -0.112, -0.374, 0.100,
    -0.200,
];
const TINY_AUDIO: [f32; 12] = [
    -0.087, -0.554, 0.583, 0.042, -0.701, 1.165, -1.549, -0.686, 0.829, 0.515, 0.087, -0.938,
];
const TINY_VISUAL: [f32; 12] = [
    1.269, -1.148, -0.309, -0.865, 0.036, -0.186, 0.059, 0.063, 1.002, -1.472, 2.097, -1.108,
];
const TINY_SCORES: [f32; 3] = [0.170_235_3, 0.123_298_3, 0.013_406_1];

#[test]
fn the_head_scores_as_pytorch_does_to_1e_5() {
    let head = Head::from_numbers(4, &TINY_WEIGHTS).unwrap();
    let scores = head.scores(&TINY_AUDIO, &TINY_VISUAL).unwrap();
    for (got, want) in scores.iter().zip(TINY_SCORES) {
        assert!((got - want).abs() <= 1e-5, "{got} against {want}");
    }
    assert!(head.scores(&TINY_AUDIO[..8], &TINY_VISUAL).is_err());
    assert!(Head::from_numbers(4, &TINY_WEIGHTS[..249]).is_err());
}

/// The head's scores as pai-eyes made them before the batched inputs: a
/// step at a time, each gate's sum a running one (`step`, `run` and
/// `scores` as they were).
fn step_by_step_scores(head: &Head, audio: &[f32], visual: &[f32]) -> Vec<f32> {
    fn running(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).map(|(x, y)| x * y).sum()
    }
    fn step(gru: &Gru, x: &[f32], h: &[f32]) -> Vec<f32> {
        let n = gru.hidden;
        let mut gi = gru.b_ih.clone();
        let mut gh = gru.b_hh.clone();
        for row in 0..3 * n {
            gi[row] += running(&gru.w_ih[row * n..(row + 1) * n], x);
            gh[row] += running(&gru.w_hh[row * n..(row + 1) * n], h);
        }
        (0..n)
            .map(|j| {
                let reset = sigmoid(gi[j] + gh[j]);
                let update = sigmoid(gi[n + j] + gh[n + j]);
                let new = (gi[2 * n + j] + reset * gh[2 * n + j]).tanh();
                (1.0 - update) * new + update * h[j]
            })
            .collect()
    }
    fn run(gru: &Gru, xs: &[Vec<f32>]) -> Vec<Vec<f32>> {
        let mut h = vec![0.0; gru.hidden];
        xs.iter()
            .map(|x| {
                h = step(gru, x, &h);
                h.clone()
            })
            .collect()
    }
    let n = head.hidden;
    let xs: Vec<Vec<f32>> = audio
        .chunks_exact(n)
        .zip(visual.chunks_exact(n))
        .map(|(a, v)| a.iter().zip(v).map(|(a, v)| a + v).collect())
        .collect();
    let mut ys: Vec<Vec<f32>> = run(&head.forward, &xs)
        .into_iter()
        .map(|y| y.into_iter().map(gelu).collect())
        .collect();
    ys.reverse();
    let mut zs = run(&head.backward, &ys);
    zs.reverse();
    zs.iter()
        .map(|z| {
            let z: Vec<f32> = z.iter().copied().map(gelu).collect();
            running(&head.fc_w[n..2 * n], &z) + head.fc_b[1]
        })
        .collect()
}

/// Made-up numbers in [-scale, scale), from a seed.
fn made_up_numbers(seed: u64, count: usize, scale: f32) -> Vec<f32> {
    let mut state = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (0..count)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((state >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 2.0 * scale
        })
        .collect()
}

/// The batched head against the step-by-step one it replaced, on made-up
/// heads of the real size (128, weights about PyTorch's init) and seconds
/// of 25 frames: every score within 1e-6 (3.7e-8 at most measured). An
/// equivalence test: it passes with either code; what it pins is that the
/// lanes and the batched inputs only reorder the sums.
#[test]
fn the_batched_head_matches_the_step_by_step_one() {
    let n = EMBEDDING;
    let count = 2 * (2 * 3 * n * n + 2 * 3 * n) + 2 * n + 2;
    let mut worst = 0f32;
    for seed in 0..12u64 {
        let head = Head::from_numbers(n, &made_up_numbers(seed, count, 0.088)).unwrap();
        let audio = made_up_numbers(1_000 + seed, FRAMES * n, 2.0);
        let visual = made_up_numbers(2_000 + seed, FRAMES * n, 2.0);
        let want = step_by_step_scores(&head, &audio, &visual);
        let got = head.scores(&audio, &visual).unwrap();
        assert_eq!(got.len(), FRAMES);
        for (got, want) in got.iter().zip(&want) {
            worst = worst.max((got - want).abs());
        }
    }
    eprintln!("the batched head: a score at most {worst:e} from the step-by-step one");
    assert!(worst <= 1e-6, "a score {worst:e} away");
    // The tiny PyTorch head too, frame for frame.
    let head = Head::from_numbers(4, &TINY_WEIGHTS).unwrap();
    let want = step_by_step_scores(&head, &TINY_AUDIO, &TINY_VISUAL);
    let got = head.scores(&TINY_AUDIO, &TINY_VISUAL).unwrap();
    for (got, want) in got.iter().zip(&want) {
        assert!((got - want).abs() <= 1e-6, "{got} against {want}");
    }
}

/// With `ASD_HEAD_CHECK` set to a folder holding `asd_head_f32.bin` and
/// `asd_head_check.bin` (`asd_head_export.py`): the real head's 25 scores
/// against PyTorch's. Without it, nothing to check.
#[test]
fn the_real_head_scores_as_pytorch_does_when_its_files_are_given() {
    let Some(folder) = std::env::var_os("ASD_HEAD_CHECK") else {
        return;
    };
    let folder = PathBuf::from(folder);
    let head = Head::load(&folder.join("asd_head_f32.bin")).unwrap();
    let check = std::fs::read(folder.join("asd_head_check.bin")).unwrap();
    let t = u32::from_le_bytes(check[..4].try_into().unwrap()) as usize;
    let numbers: Vec<f32> = check[4..]
        .chunks_exact(4)
        .map(|four| f32::from_le_bytes(four.try_into().unwrap()))
        .collect();
    let (audio, rest) = numbers.split_at(t * EMBEDDING);
    let (visual, want) = rest.split_at(t * EMBEDDING);
    let got = head.scores(audio, visual).unwrap();
    let worst = got
        .iter()
        .zip(want)
        .map(|(g, w)| (g - w).abs())
        .fold(0.0f32, f32::max);
    assert!(worst <= 1e-5, "largest difference {worst}");
}

#[test]
fn a_head_file_needs_its_magic_version_and_size() {
    let mut bytes = HEAD_MAGIC.to_vec();
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&(EMBEDDING as u32).to_le_bytes());
    assert!(Head::from_bytes(&bytes).is_err(), "no numbers");
    let numbers = 2 * (2 * 3 * EMBEDDING * EMBEDDING + 2 * 3 * EMBEDDING) + 2 * EMBEDDING + 2;
    bytes.extend(std::iter::repeat_n(0u8, 4 * numbers));
    assert!(Head::from_bytes(&bytes).is_ok());
    let mut wrong = bytes.clone();
    wrong[8] = 2;
    assert!(Head::from_bytes(&wrong).is_err(), "version 2");
    let mut wrong = bytes.clone();
    wrong[0] = b'X';
    assert!(Head::from_bytes(&wrong).is_err(), "no magic");
    assert!(
        Head::from_bytes(&bytes[..bytes.len() - 4]).is_err(),
        "cut short"
    );
}

/// The synthetic picture the Python reference cut its crops from:
/// `((x * 7 + y * 3) % 256) ^ (((x / 8 + y / 8) % 2) * 60)`, 160 x 120.
fn synthetic() -> (usize, usize, Vec<u8>) {
    let (width, height) = (160usize, 120usize);
    let bytes = (0..height)
        .flat_map(|y| {
            (0..width).map(move |x| (((x * 7 + y * 3) % 256) ^ (((x / 8 + y / 8) % 2) * 60)) as u8)
        })
        .collect();
    (width, height, bytes)
}

#[test]
fn the_crop_is_light_asds_own_to_within_the_resizes_rounding() {
    let (width, height, bytes) = synthetic();
    let grey = Grey {
        width,
        height,
        bytes: &bytes,
    };
    // (s, y, x), the mean of the 112 x 112 crop and samples (row, column,
    // value), by Columbia_test's crop with OpenCV 5.1 (lamp-vision-evals,
    // 8 Dec).
    type Case = ((f64, f64, f64), f64, [(usize, usize, u8); 16]);
    let cases: [Case; 2] = [
        (
            (30.0, 60.0, 80.0),
            127.7951,
            [
                (0, 0, 14),
                (0, 111, 86),
                (111, 0, 176),
                (111, 111, 236),
                (56, 56, 45),
                (10, 90, 20),
                (90, 10, 140),
                (33, 77, 35),
                (77, 33, 225),
                (55, 100, 102),
                (100, 55, 36),
                (5, 5, 122),
                (64, 64, 30),
                (20, 40, 179),
                (40, 20, 148),
                (111, 56, 103),
            ],
        ),
        (
            (45.5, 20.0, 140.0),
            126.5992,
            [
                (0, 0, 122),
                (0, 111, 110),
                (111, 0, 196),
                (111, 111, 110),
                (56, 56, 36),
                (10, 90, 120),
                (90, 10, 209),
                (33, 77, 89),
                (77, 33, 54),
                (55, 100, 110),
                (100, 55, 134),
                (5, 5, 30),
                (64, 64, 87),
                (20, 40, 194),
                (40, 20, 169),
                (111, 56, 161),
            ],
        ),
    ];
    for ((s, y, x), mean, samples) in cases {
        let got = crop(&grey, (0, 0), (width, height), Centre { s, y, x }).unwrap();
        assert_eq!(got.len(), SIDE * SIDE);
        let got_mean = got.iter().map(|&v| f64::from(v)).sum::<f64>() / got.len() as f64;
        assert!(
            (got_mean - mean).abs() <= 0.5,
            "mean {got_mean} against {mean}"
        );
        for (row, column, want) in samples {
            let value = got[row * SIDE + column];
            assert!(
                value.abs_diff(want) <= 3,
                "({row}, {column}): {value} against {want}"
            );
        }
    }
}

#[test]
fn a_crop_from_its_region_alone_is_the_crop_from_the_whole_frame() {
    let (width, height, bytes) = synthetic();
    let whole = Grey {
        width,
        height,
        bytes: &bytes,
    };
    for centre in [
        Centre {
            s: 30.0,
            y: 60.0,
            x: 80.0,
        },
        Centre {
            s: 45.5,
            y: 20.0,
            x: 140.0,
        },
    ] {
        let (x0, y0, x1, y1) = region(width, height, centre).unwrap();
        let part: Vec<u8> = (y0..y1)
            .flat_map(|y| bytes[y * width + x0..y * width + x1].iter().copied())
            .collect();
        let region_grey = Grey {
            width: x1 - x0,
            height: y1 - y0,
            bytes: &part,
        };
        assert_eq!(
            crop(&region_grey, (x0, y0), (width, height), centre),
            crop(&whole, (0, 0), (width, height), centre)
        );
    }
    assert_eq!(
        region(
            width,
            height,
            Centre {
                s: 0.0,
                y: 10.0,
                x: 10.0
            }
        ),
        None
    );
}

#[test]
fn crops_are_normalised_as_light_asds_visual_front_end() {
    let got = normalise(&[0, 255, 106]);
    assert!((got[0] - (-0.4161 / 0.1688)).abs() < 1e-6);
    assert!((got[1] - ((1.0 - 0.4161) / 0.1688)).abs() < 1e-6);
    assert!((got[2] - ((106.0 / 255.0 - 0.4161) / 0.1688)).abs() < 1e-6);
}

#[test]
fn the_smoother_takes_the_median_of_the_last_13_boxes() {
    let mut smoother = Smoother::default();
    let face = |x: f32| FaceBox {
        x1: x,
        y1: 10.0,
        x2: x + 20.0,
        y2: 40.0,
    };
    let first = smoother.push(face(0.0));
    assert_eq!(
        first,
        Centre {
            s: 15.0,
            y: 25.0,
            x: 10.0
        }
    );
    // One box far off among steady ones moves nothing.
    for _ in 0..6 {
        smoother.push(face(100.0));
    }
    let off = smoother.push(face(900.0));
    assert_eq!(off.x, 110.0);
}

fn a_crop(value: u8) -> Vec<u8> {
    vec![value; SIDE * SIDE]
}

#[test]
fn the_ring_keeps_two_seconds_in_memory_and_gives_a_second_of_25() {
    let mut ring = Ring::default();
    assert!(ring.second(1_000_000).is_none());
    for frame in 0..75u64 {
        ring.push(frame * FRAME_US, a_crop(frame as u8));
    }
    // 3 s pushed: only the last 2 s kept.
    assert!(ring.len() <= 51, "{}", ring.len());
    // The second before frame 75's time: frames 50 to 74, slot k the frame
    // captured at its start (Columbia_test's frame at T, sound [T, T + 40)).
    let second = ring.second(75 * FRAME_US).unwrap();
    assert_eq!(second.len(), FRAMES * SIDE * SIDE);
    assert_eq!(second[0], 50, "the second's first slot is its first frame");
    assert_eq!(second[24 * SIDE * SIDE], 74);
    ring.clear();
    assert!(ring.is_empty());
}

#[test]
fn a_second_with_too_many_frames_missing_is_not_read() {
    let mut ring = Ring::default();
    // Every third frame for a second: 16 slots empty, more than allowed.
    for frame in (0..25u64).step_by(3) {
        ring.push(1_000_000 + frame * FRAME_US, a_crop(1));
    }
    assert!(ring.second(1_000_000 + 25 * FRAME_US).is_none());
    // About 21 of 25, as a lamp's camera gives them: read, each empty slot
    // the mean of the crops on either side of it.
    let mut ring = Ring::default();
    for frame in (0..25u64).filter(|f| ![3, 9, 15, 21].contains(f)) {
        ring.push(1_000_000 + frame * FRAME_US, a_crop(frame as u8 * 10));
    }
    let (second, filled) = ring
        .second_filled(1_000_000 + WINDOW_US, MOST_MISSING_FRAMES)
        .expect("read");
    assert_eq!(filled, 4);
    // Slot 3 sits between frames 2 (20) and 4 (40): 30.
    assert_eq!(second[3 * SIDE * SIDE], 30);
    assert_eq!(second[2 * SIDE * SIDE], 20);
}

#[test]
fn a_frames_timestamp_jitter_never_moves_it_to_the_next_slot() {
    // A camera's frames come about 40 ms apart, each stamp off by up to a
    // millisecond either way: every frame stays in its own slot.
    let start = 5_000_000u64;
    for jitter in [200u64, 1_000, 5_000] {
        let mut ring = Ring::default();
        for frame in 0..25u64 {
            let at = super::replay::jittered(start + frame * FRAME_US, frame, jitter);
            ring.push(at, a_crop(frame as u8 * 10));
        }
        let (second, filled) = ring
            .second_filled(start + WINDOW_US, MOST_MISSING_FRAMES)
            .expect("read");
        assert_eq!(filled, 0, "every frame in its own slot at {jitter} us");
        for slot in 0..25usize {
            assert_eq!(second[slot * SIDE * SIDE], slot as u8 * 10, "slot {slot}");
        }
        // 21 of 25 arriving: exactly the 4 missing are filled.
        let mut ring = Ring::default();
        for frame in (0..25u64).filter(|f| ![3, 9, 15, 21].contains(f)) {
            let at = super::replay::jittered(start + frame * FRAME_US, frame, jitter);
            ring.push(at, a_crop(frame as u8 * 10));
        }
        let (_, filled) = ring
            .second_filled(start + WINDOW_US, MOST_MISSING_FRAMES)
            .expect("read");
        assert_eq!(filled, 4, "at {jitter} us");
    }
    // The jitter is fixed by the frame's index and stays within its bound.
    for index in 0..1000u64 {
        let at = super::replay::jittered(1_000_000, index, 1_000);
        assert!((999_000..=1_001_000).contains(&at), "{at}");
        assert_eq!(at, super::replay::jittered(1_000_000, index, 1_000));
    }
    assert_eq!(super::replay::jittered(1_000_000, 7, 0), 1_000_000);
}

#[test]
fn a_read_is_stopped_by_a_clear_or_once_its_oldest_crop_is_past_two_seconds() {
    let ask = Ask {
        id: 1,
        end_us: 10_000_000,
        crops: Vec::new(),
        mfcc: Vec::new(),
        generation: 3,
    };
    assert_eq!(may_ask(&ask, 3, 10_000_000), Ok(()));
    assert_eq!(may_ask(&ask, 4, 10_000_000), Err(Stop::Cleared));
    // Its oldest crop is about 1.02 s before its end: past 2 s about 0.98 s
    // after the end.
    let oldest = 10_000_000 - WINDOW_US - FRAME_US / 2;
    assert_eq!(may_ask(&ask, 3, oldest + RING_US), Ok(()));
    assert_eq!(may_ask(&ask, 3, oldest + RING_US + 1), Err(Stop::Aged));
}

#[test]
fn a_second_of_sound_is_13_by_100_cepstrum_major() {
    let mut sound = Sound::default();
    for block in 0..20u64 {
        let frames: Vec<[f32; MFCC]> = (0..10)
            .map(|i| {
                let index = (block * 10 + i) as f32;
                std::array::from_fn(|cep| index + cep as f32 * 1000.0)
            })
            .collect();
        sound.push(&MfccRecord {
            at_us: 1_000_000 + block * 100_000,
            line: 1,
            frames,
        });
    }
    assert_eq!(sound.len(), 200);
    let second = sound.second(1_500_000).unwrap();
    assert_eq!(second.len(), MFCC * MFCC_FRAMES);
    // Cepstrum 0's 100 frames come first, from frame 50 on.
    assert_eq!(second[0], 50.0);
    assert_eq!(second[99], 149.0);
    assert_eq!(second[MFCC_FRAMES], 1050.0, "cepstrum 1's first");
    assert!(sound.second(10_000_000).is_none(), "no sound then");
    sound.clear();
    assert!(sound.is_empty());
}

#[test]
fn a_second_is_yes_when_half_its_frames_are_over_the_bar() {
    let mut scores = vec![-1.0f32; 25];
    assert!(!verdict(&scores, 0).yes);
    scores[..12].fill(1.0);
    assert!(!verdict(&scores, 0).yes, "12 of 25");
    scores[12] = 0.5;
    let v = verdict(&scores, 0);
    assert!(v.yes, "13 of 25");
    assert!((v.share - 13.0 / 25.0).abs() < 1e-6);
    assert!(!verdict(&[], 0).yes);
}

#[test]
fn a_verdict_stands_for_a_second_and_a_half() {
    let verdicts = Verdicts::default();
    verdicts.set(
        3,
        Verdict {
            yes: true,
            share: 0.8,
            at_us: 10_000_000,
        },
    );
    assert!(verdicts.of(3, 10_000_000).is_some_and(|v| v.yes));
    assert!(verdicts.of(3, 10_000_000 + FRESH_US).is_some());
    assert!(verdicts.of(3, 10_000_000 + FRESH_US + 1).is_none());
    assert!(verdicts.of(4, 10_000_000).is_none());
}

/// Stand-in encoders: the visual embedding's every number is the crops'
/// mean, the audio's is a constant; or a failure.
struct StandIn {
    audio: f32,
    fail: bool,
    asked: usize,
}

impl Encoders for StandIn {
    fn visual(&mut self, crops: &[f32]) -> Result<Vec<f32>, Failure> {
        self.asked += 1;
        if self.fail {
            return Err(Failure::Refused("unavailable".to_owned()));
        }
        let mean = crops.iter().sum::<f32>() / crops.len() as f32;
        Ok(vec![mean; FRAMES * EMBEDDING])
    }

    fn audio(&mut self, _mfcc: &[f32]) -> Result<Vec<f32>, Failure> {
        if self.fail {
            return Err(Failure::Refused("unavailable".to_owned()));
        }
        Ok(vec![self.audio; FRAMES * EMBEDDING])
    }
}

/// A head that scores a frame by its added embedding's first number: the
/// GRUs and GELUs zero, the classifier reading straight through.
/// The read as it was before the lookahead: the past's 13 boxes, a box
/// held between looks, a face read once a second.
fn past_only() -> Smoothing {
    Smoothing {
        lookahead: 0,
        interpolate: false,
        hop_us: WINDOW_US,
        every: 1,
    }
}

fn see_through_head() -> Head {
    let n = EMBEDDING;
    let mut head =
        Head::from_numbers(n, &vec![0.0; 2 * (2 * 3 * n * n + 2 * 3 * n) + 2 * n + 2]).unwrap();
    // A zero GRU gives h = (1 - 0.5) * tanh(0) + 0.5 * h = 0: so the score
    // is the classifier's bias alone. Its bias is the knob the tests turn.
    head.fc_b = [0.0, 0.0];
    head
}

fn sound_for(start_us: u64, seconds: u64) -> Sound {
    let mut sound = Sound::default();
    for block in 0..seconds * 10 {
        sound.push(&MfccRecord {
            at_us: start_us + block * 100_000,
            line: 1,
            frames: vec![[0.0; MFCC]; 10],
        });
    }
    sound
}

#[test]
fn a_face_read_for_a_second_of_a_line_gets_a_verdict_and_without_sound_none() {
    let (width, height, bytes) = synthetic();
    let grey = Grey {
        width,
        height,
        bytes: &bytes,
    };
    let faces = [(
        9u32,
        FaceBox {
            x1: 50.0,
            y1: 30.0,
            x2: 110.0,
            y2: 90.0,
        },
    )];
    let counts = Arc::new(Mutex::new(Counts::default()));
    let verdicts = Arc::new(Verdicts::default());
    let mut head = see_through_head();
    head.fc_b = [0.0, 1.0];
    let mut reader = Reader::new(
        head,
        StandIn {
            audio: 0.0,
            fail: false,
            asked: 0,
        },
        verdicts.clone(),
        counts.clone(),
    )
    .with_smoothing(past_only());
    let start = 50_000_000;
    let sound = sound_for(start - 200_000, 2);
    let mut read = Vec::new();
    for frame in 0..30u64 {
        read.extend(reader.frame(
            start + frame * FRAME_US,
            &grey,
            (0, 0),
            (width, height),
            &faces,
            true,
            &sound,
        ));
    }
    assert_eq!(read.len(), 1, "one second read");
    assert!(read[0].1.yes);
    assert!(verdicts.of(9, start + 29 * FRAME_US).is_some_and(|v| v.yes));
    // A head biased under the bar: `no`.
    let mut head = see_through_head();
    head.fc_b = [0.0, -1.0];
    let mut reader = Reader::new(
        head,
        StandIn {
            audio: 0.0,
            fail: false,
            asked: 0,
        },
        Arc::new(Verdicts::default()),
        counts.clone(),
    )
    .with_smoothing(past_only());
    let read: Vec<_> = (0..30u64)
        .flat_map(|frame| {
            reader.frame(
                start + frame * FRAME_US,
                &grey,
                (0, 0),
                (width, height),
                &faces,
                true,
                &sound,
            )
        })
        .collect();
    assert!(!read[0].1.yes);
    // No sound for the second: no verdict, counted.
    let mut reader = Reader::new(
        see_through_head(),
        StandIn {
            audio: 0.0,
            fail: false,
            asked: 0,
        },
        Arc::new(Verdicts::default()),
        counts.clone(),
    )
    .with_smoothing(past_only());
    let silent = Sound::default();
    let read: Vec<_> = (0..30u64)
        .flat_map(|frame| {
            reader.frame(
                start + frame * FRAME_US,
                &grey,
                (0, 0),
                (width, height),
                &faces,
                true,
                &silent,
            )
        })
        .collect();
    assert!(read.is_empty());
    assert!(counts.lock().unwrap().no_sound >= 1);
}

#[test]
fn when_the_npu_fails_no_verdict_is_given_and_it_is_counted() {
    let (width, height, bytes) = synthetic();
    let grey = Grey {
        width,
        height,
        bytes: &bytes,
    };
    let faces = [(
        1u32,
        FaceBox {
            x1: 50.0,
            y1: 30.0,
            x2: 110.0,
            y2: 90.0,
        },
    )];
    let counts = Arc::new(Mutex::new(Counts::default()));
    let verdicts = Arc::new(Verdicts::default());
    let mut reader = Reader::new(
        see_through_head(),
        StandIn {
            audio: 0.0,
            fail: true,
            asked: 0,
        },
        verdicts.clone(),
        counts.clone(),
    )
    .with_smoothing(past_only());
    let start = 50_000_000;
    let sound = sound_for(start - 200_000, 2);
    for frame in 0..30u64 {
        assert!(
            reader
                .frame(
                    start + frame * FRAME_US,
                    &grey,
                    (0, 0),
                    (width, height),
                    &faces,
                    true,
                    &sound
                )
                .is_empty()
        );
    }
    assert_eq!(counts.lock().unwrap().npu_failed, 1);
    assert!(verdicts.of(1, start + 29 * FRAME_US).is_none());
}

#[test]
fn a_line_over_drops_every_crop_so_the_next_second_starts_afresh() {
    let (width, height, bytes) = synthetic();
    let grey = Grey {
        width,
        height,
        bytes: &bytes,
    };
    let faces = [(
        2u32,
        FaceBox {
            x1: 50.0,
            y1: 30.0,
            x2: 110.0,
            y2: 90.0,
        },
    )];
    let counts = Arc::new(Mutex::new(Counts::default()));
    let mut reader = Reader::new(
        see_through_head(),
        StandIn {
            audio: 0.0,
            fail: false,
            asked: 0,
        },
        Arc::new(Verdicts::default()),
        counts,
    )
    .with_smoothing(past_only());
    let start = 50_000_000;
    let sound = sound_for(start - 500_000, 6);
    for frame in 0..20u64 {
        reader.frame(
            start + frame * FRAME_US,
            &grey,
            (0, 0),
            (width, height),
            &faces,
            true,
            &sound,
        );
    }
    reader.line_over();
    assert_eq!(reader.cropper.held(), 0, "no crop kept past the line");
    // A fresh second needs a fresh second of crops: nothing read for 24.
    let later = start + 2_000_000;
    let read: Vec<_> = (0..24u64)
        .flat_map(|frame| {
            reader.frame(
                later + frame * FRAME_US,
                &grey,
                (0, 0),
                (width, height),
                &faces,
                true,
                &sound,
            )
        })
        .collect();
    assert!(read.is_empty());
}

#[test]
fn with_no_npu_and_no_sound_the_read_never_blocks_the_eyes_and_says_nothing_yes() {
    let folder = std::env::temp_dir().join(format!("lamp-eyes-asd-none-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let asd = Asd::start(see_through_head(), folder.join("faces.sock")).unwrap();
    let began = Instant::now();
    for frame in 0..200u64 {
        asd.offer(Job {
            at_us: 1_000_000 + frame * FRAME_US,
            jpeg: vec![0xff, 0xd8, 0xff, 0xd9],
            faces: vec![(
                1,
                FaceBox {
                    x1: 1.0,
                    y1: 1.0,
                    x2: 50.0,
                    y2: 50.0,
                },
            )],
            look: frame % 6 == 0,
            look_us: 1_000_000 + (frame - frame % 6) * FRAME_US,
            generation: asd.generation(),
            line: Some(0),
        });
    }
    assert!(
        began.elapsed() < Duration::from_millis(200),
        "offers never wait"
    );
    assert!(asd.verdicts.of(1, 1_000_000 + 199 * FRAME_US).is_none());
    assert_eq!(
        std::fs::read_dir(&folder).unwrap().count(),
        0,
        "nothing written beside the socket"
    );
}

#[test]
fn a_box_between_two_looks_moves_on_the_line_from_one_to_the_next() {
    let from = (1_000_000u64, (10.0, 100.0, 200.0));
    let to = (1_240_000u64, (20.0, 160.0, 260.0));
    let half = between(from, to, 1_120_000).expect("inside");
    assert!(
        (half.0 - 15.0).abs() < 1e-9
            && (half.1 - 130.0).abs() < 1e-9
            && (half.2 - 230.0).abs() < 1e-9
    );
    // At either look, or outside the span, the held box stands.
    assert_eq!(between(from, to, 1_000_000), None);
    assert_eq!(between(from, to, 1_240_000), None);
    assert_eq!(between(from, to, 2_000_000), None);
    assert_eq!(between(to, from, 1_120_000), None);
}

/// A reader of a still synthetic face over `frames` frames from `start`,
/// with `smoothing`; the seconds it read.
fn read_frames(smoothing: Smoothing, frames: u64) -> Vec<(u32, Verdict, Vec<f32>)> {
    read_frames_arriving(smoothing, frames, 25, 0)
}

/// [`read_frames`] with only `arrive_fps` of each 25 frames arriving, as the
/// replay drops them, each stamped up to `jitter_us` off its 40 ms grid.
fn read_frames_arriving(
    smoothing: Smoothing,
    frames: u64,
    arrive_fps: u64,
    jitter_us: u64,
) -> Vec<(u32, Verdict, Vec<f32>)> {
    let (width, height, bytes) = synthetic();
    let grey = Grey {
        width,
        height,
        bytes: &bytes,
    };
    let faces = [(
        9u32,
        FaceBox {
            x1: 50.0,
            y1: 30.0,
            x2: 110.0,
            y2: 90.0,
        },
    )];
    let mut head = see_through_head();
    head.fc_b = [0.0, 1.0];
    let mut reader = Reader::new(
        head,
        StandIn {
            audio: 0.0,
            fail: false,
            asked: 0,
        },
        Arc::new(Verdicts::default()),
        Arc::new(Mutex::new(Counts::default())),
    )
    .with_smoothing(smoothing);
    let start = 50_000_000;
    let mut sound = Sound::default();
    let mut fed = start - 200_000;
    let mut read = Vec::new();
    for frame in 0..frames {
        // The MFCCs as they come, a block of 100 ms at a time.
        while fed <= start + frame * FRAME_US + 100_000 {
            sound.push(&MfccRecord {
                at_us: fed,
                line: 1,
                frames: vec![[0.0; MFCC]; 10],
            });
            fed += 100_000;
        }
        if arrive_fps < 25 && (frame * arrive_fps) / 25 == ((frame + 1) * arrive_fps) / 25 {
            continue;
        }
        read.extend(reader.frame(
            super::replay::jittered(start + frame * FRAME_US, frame, jitter_us),
            &grey,
            (0, 0),
            (width, height),
            &faces,
            frame % 6 == 0,
            &sound,
        ));
    }
    read
}

#[test]
fn reads_stay_a_second_apart_when_frames_go_missing_or_come_a_little_late() {
    // 21 of each 25 frames arriving, each a millisecond or so off its grid:
    // a read is never pushed later by the frame that happened to bring it,
    // so 10 s of frames give a read each second, every one within a frame
    // and its jitter of the second grid.
    let read = read_frames_arriving(Smoothing::default(), 260, 21, 1_000);
    assert!(read.len() >= 9, "{} reads", read.len());
    let first = read[0].1.at_us;
    for (k, (_, verdict, _)) in read.iter().enumerate() {
        let on_grid = first + k as u64 * WINDOW_US;
        assert!(
            verdict.at_us >= on_grid.saturating_sub(2 * FRAME_US)
                && verdict.at_us <= on_grid + 2 * FRAME_US,
            "read {k} at {} ms, its grid at {} ms",
            (verdict.at_us - first) / 1000,
            (on_grid - first) / 1000
        );
    }
}

#[test]
fn with_the_lookahead_a_frame_is_cropped_five_frames_later_and_its_second_read_then() {
    // The past only: the first second is read at frame 25 (1 s after frame 0).
    assert_eq!(read_frames(past_only(), 26).len(), 1);
    // The lamp's: frame 25 is cropped once frame 30 arrives.
    assert!(read_frames(Smoothing::default(), 30).is_empty());
    let read = read_frames(Smoothing::default(), 31);
    assert_eq!(read.len(), 1);
    assert_eq!(
        read[0].1.at_us,
        50_000_000 + 25 * FRAME_US,
        "the verdict is the cropped frame's"
    );
}

#[test]
fn a_half_second_hop_reads_a_face_twice_a_second() {
    let hop = Smoothing {
        hop_us: WINDOW_US / 2,
        ..Smoothing::default()
    };
    // Frames 0..80 (3.2 s): seconds read at frames 25, 37.5→38, 50, 63, 75.
    let read = read_frames(hop, 80 + LOOKAHEAD_FRAMES as u64);
    assert_eq!(read.len(), 5);
    let once = Smoothing {
        hop_us: WINDOW_US,
        ..Smoothing::default()
    };
    assert_eq!(read_frames(once, 80 + LOOKAHEAD_FRAMES as u64).len(), 3);
    // The lamp's: a lone face every half second.
    assert_eq!(Smoothing::default().hop_us, HOP_US);
}

#[test]
fn one_frame_in_two_still_reads_a_second_with_each_crop_standing_for_two_slots() {
    let every = Smoothing {
        every: 2,
        ..Smoothing::default()
    };
    let read = read_frames(every, 60);
    assert!(!read.is_empty(), "a second of 13 crops is read");
    // Without the allowance a second of 13 crops would be too few.
    let ring_of_13 = {
        let mut ring = Ring::default();
        for k in 0..13u64 {
            ring.push(1_000_000 + k * 2 * FRAME_US, a_crop(k as u8));
        }
        ring
    };
    let end = 1_000_000 + 24 * FRAME_US;
    assert!(ring_of_13.second(end).is_none());
    assert!(
        ring_of_13
            .second_missing(end, MOST_MISSING_FRAMES + FRAMES - FRAMES.div_ceil(2))
            .is_some()
    );
}

#[test]
fn overlapping_seconds_average_the_frames_they_share() {
    let end = 10_000_000u64;
    let first: Vec<f32> = (0..25).map(|k| k as f32).collect();
    // Alone: as read.
    assert_eq!(merged(None, end, &first), first);
    // 13 frames (520 ms) later, as a half-second hop lands on a frame: its
    // first 12 frames are the first second's last 12.
    let second = vec![100.0f32; 25];
    let later = end + 13 * FRAME_US;
    let both = merged(Some(&(end, first.clone())), later, &second);
    // Frame k of the later second is at later - (24 - k) * 40 ms.
    assert_eq!(both[0], (100.0 + 13.0) / 2.0);
    assert_eq!(both[11], (100.0 + 24.0) / 2.0);
    assert_eq!(both[12], 100.0);
    assert_eq!(both[24], 100.0);
    // A second with no overlap: as read.
    assert_eq!(
        merged(Some(&(end, first)), end + 2_000_000, &second),
        second
    );
}

#[test]
fn the_faces_region_holds_each_faces_crop_region_and_a_margin() {
    let faces = [
        (
            1u32,
            FaceBox {
                x1: 500.0,
                y1: 300.0,
                x2: 700.0,
                y2: 500.0,
            },
        ),
        (
            2u32,
            FaceBox {
                x1: 100.0,
                y1: 200.0,
                x2: 200.0,
                y2: 300.0,
            },
        ),
    ];
    let (x0, y0, x1, y1) = faces_region(1280, 960, &faces).expect("a region");
    for (_, face) in &faces {
        let (s, y, x) = (
            f64::from((face.y2 - face.y1).max(face.x2 - face.x1)) / 2.0,
            f64::from(face.y1 + face.y2) / 2.0,
            f64::from(face.x1 + face.x2) / 2.0,
        );
        let (a0, b0, a1, b1) = region(1280, 960, Centre { s, y, x }).expect("its region");
        assert!(x0 <= a0 && y0 <= b0 && x1 >= a1 && y1 >= b1);
    }
    assert!(x1 <= 1280 && y1 <= 960);
    assert_eq!(faces_region(1280, 960, &[]), None);
}

/// Boxes in a frame's pixels as shares of it, as `Job::faces` carries them.
fn shares_of(faces: &[(u32, FaceBox)], width: f32, height: f32) -> Vec<(u32, FaceBox)> {
    faces
        .iter()
        .map(|(id, b)| {
            (
                *id,
                FaceBox {
                    x1: b.x1 / width,
                    y1: b.y1 / height,
                    x2: b.x2 / width,
                    y2: b.y2 / height,
                },
            )
        })
        .collect()
}

/// A noisy colour frame `k` as the camera makes them: 4:2:2 (Y sampled 2 x
/// 1), a restart marker on every MCU row, a different picture for each `k`.
fn camera_jpeg(width: u16, height: u16, k: u32) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(usize::from(width) * usize::from(height) * 3);
    let mut seed = 12345u32.wrapping_add(k.wrapping_mul(7919));
    for y in 0..usize::from(height) {
        for x in 0..usize::from(width) {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let noise = (seed >> 24) as usize % 40;
            let v = (x / 7 + y / 5 + noise + k as usize * 3) % 256;
            rgb.extend([v as u8, ((v * 3) % 256) as u8, (255 - v) as u8]);
        }
    }
    let mut jpeg = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut jpeg, 85);
    encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_1);
    encoder.set_restart_interval(width.div_ceil(16));
    encoder
        .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
        .expect("encodes");
    jpeg
}

/// A noisy grey test frame as a camera-like JPEG.
fn noisy_jpeg(width: u16, height: u16) -> (Vec<u8>, Vec<u8>) {
    let mut grey = Vec::with_capacity(usize::from(width) * usize::from(height));
    let mut seed = 12345u32;
    for y in 0..usize::from(height) {
        for x in 0..usize::from(width) {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let noise = (seed >> 24) as usize % 40;
            grey.push(((x / 7 + y / 5 + noise) % 256) as u8);
        }
    }
    let mut rgb = Vec::with_capacity(grey.len() * 3);
    for v in &grey {
        rgb.extend([*v, *v, *v]);
    }
    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, 90)
        .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
        .expect("encodes");
    (jpeg, grey)
}

#[test]
fn a_region_decode_gives_the_whole_decodes_pixels_inside_it() {
    let (jpeg, _) = noisy_jpeg(640, 480);
    let whole = decode_region(&jpeg, |_, _| None).expect("whole");
    assert_eq!(
        (whole.width, whole.height, whole.origin, whole.frame),
        (640, 480, (0, 0), (640, 480))
    );
    let part = decode_region(&jpeg, |_, _| Some((203, 101, 411, 333))).expect("part");
    assert_eq!(part.frame, (640, 480));
    // The left edge moves back to a block's boundary; the rows are exact.
    assert!(part.origin.0 <= 203 && part.origin.1 == 101);
    assert!(part.origin.0 + part.width >= 411 && part.height == 333 - 101);
    for y in 0..part.height {
        for x in 0..part.width {
            let (fx, fy) = (part.origin.0 + x, part.origin.1 + y);
            assert_eq!(
                part.bytes[y * part.width + x],
                whole.bytes[fy * whole.width + fx],
                "pixel {fx},{fy}"
            );
        }
    }
    // Against zune-jpeg's whole decode: the same picture, to rounding.
    let (w, h, zune) = decode_grey(&jpeg).expect("zune");
    assert_eq!((w, h), (640, 480));
    let worst = whole
        .bytes
        .iter()
        .zip(&zune)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(worst <= 3, "libjpeg against zune: {worst}");
}

#[test]
fn a_broken_frame_is_an_error_never_an_exit() {
    // Not a JPEG at all: an error from libjpeg, and none from zune either.
    assert!(decode_region(b"not a jpeg", |_, _| None).is_err());
    assert!(decode_for_faces(b"not a jpeg", &[]).is_none());
    // A frame cut short in its header: an error, never an exit.
    let (jpeg, _) = noisy_jpeg(64, 48);
    assert!(decode_region(&jpeg[..20], |_, _| None).is_err());
}

#[test]
fn a_frame_with_a_corrupt_scan_decodes_whole_with_libjpegs_warning_kept_quiet() {
    // A camera's broken frame: the header whole, the entropy-coded scan
    // overwritten in its middle. libjpeg warns (counted, never printed) and
    // gives a frame of the right size; it never exits the process.
    let (mut jpeg, _) = noisy_jpeg(320, 240);
    let middle = jpeg.len() / 2;
    for byte in &mut jpeg[middle..middle + 400] {
        *byte = 0x55;
    }
    let decoded = decode_region(&jpeg, |_, _| Some((40, 40, 280, 200))).expect("decoded");
    assert_eq!(decoded.frame, (320, 240));
    assert_eq!(decoded.height, 160);
    // Its scan cut off instead: the rows it has, or an error; never a hang.
    let cut = &jpeg[..jpeg.len() / 3];
    match decode_region(cut, |_, _| None) {
        Ok(part) => assert_eq!(part.frame, (320, 240)),
        Err(why) => assert!(why.contains("libjpeg"), "{why}"),
    }
}

#[test]
fn a_crop_from_libjpegs_face_region_is_the_crop_from_the_whole_frame() {
    let (jpeg, _) = noisy_jpeg(640, 480);
    let faces = [(
        1u32,
        FaceBox {
            x1: 250.0,
            y1: 150.0,
            x2: 370.0,
            y2: 270.0,
        },
    )];
    let whole = decode_region(&jpeg, |_, _| None).expect("whole");
    let part = decode_for_faces(&jpeg, &shares_of(&faces, 640.0, 480.0)).expect("part");
    assert!(part.width < 640 || part.height < 480, "only the region");
    let (s, y, x) = (60.0, 210.0, 310.0);
    let c = Centre { s, y, x };
    let from_whole = crop(
        &Grey {
            width: whole.width,
            height: whole.height,
            bytes: &whole.bytes,
        },
        (0, 0),
        (640, 480),
        c,
    )
    .expect("crop");
    let from_part = crop(
        &Grey {
            width: part.width,
            height: part.height,
            bytes: &part.bytes,
        },
        part.origin,
        part.frame,
        c,
    )
    .expect("crop");
    assert_eq!(from_whole, from_part);
}

/// An NPU that takes its time over every visual ask, counting them.
struct Slow {
    sleep: Duration,
    asked: Arc<std::sync::atomic::AtomicUsize>,
}

impl Encoders for Slow {
    fn visual(&mut self, _crops: &[f32]) -> Result<Vec<f32>, Failure> {
        std::thread::sleep(self.sleep);
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(vec![0.0; FRAMES * EMBEDDING])
    }

    fn audio(&mut self, _mfcc: &[f32]) -> Result<Vec<f32>, Failure> {
        Ok(vec![0.0; FRAMES * EMBEDDING])
    }
}

/// `frames` camera frames offered at 25 a second from now, a face in each
/// (as shares), the MFCCs pushed as they come; `generation` the
/// one to offer with (`None`: the read's own at each offer). How many
/// offers were taken.
fn offer_live(asd: &Asd, frames: u64, generation: Option<u64>) -> u64 {
    let face = FaceBox {
        x1: 0.35,
        y1: 0.3,
        x2: 0.6,
        y2: 0.65,
    };
    offer_live_faces(asd, frames, generation, &[(1, face)])
}

/// [`offer_live`] with these faces in every frame.
fn offer_live_faces(
    asd: &Asd,
    frames: u64,
    generation: Option<u64>,
    faces: &[(u32, FaceBox)],
) -> u64 {
    let (jpeg, _) = noisy_jpeg(640, 480);
    let began = Instant::now();
    let start = pai_ipc::monotonic_us();
    let mut fed = start.saturating_sub(200_000);
    let mut taken = 0;
    for frame in 0..frames {
        let at = start + frame * FRAME_US;
        {
            let mut sound = asd.sound.lock().unwrap();
            while fed <= at + 100_000 {
                sound.push(&MfccRecord {
                    at_us: fed,
                    line: 1,
                    frames: vec![[0.0; MFCC]; 10],
                });
                fed += 100_000;
            }
        }
        taken += u64::from(asd.offer(Job {
            at_us: at,
            jpeg: jpeg.clone(),
            faces: faces.to_vec(),
            look: frame % 6 == 0,
            look_us: at - (frame % 6) * FRAME_US,
            generation: generation.unwrap_or_else(|| asd.generation()),
            line: Some(0),
        }));
        let due = Duration::from_micros((frame + 1) * FRAME_US);
        if let Some(wait) = due.checked_sub(began.elapsed()) {
            std::thread::sleep(wait);
        }
    }
    taken
}

#[test]
fn a_slow_npu_never_drops_a_frame_and_its_reads_go_on() {
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut head = see_through_head();
    head.fc_b = [0.0, 1.0];
    let asd = Asd::start_with(
        head,
        Slow {
            sleep: Duration::from_millis(300),
            asked: asked.clone(),
        },
    )
    .unwrap();
    // 3.6 s of frames: the crop thread crops every one, and hands a second
    // to the NPU's thread each second while it sleeps 0.3 s on each.
    let taken = offer_live(&asd, 90, None);
    std::thread::sleep(Duration::from_millis(800));
    let counts = asd.counts.lock().unwrap().clone();
    assert_eq!(taken, 90, "every frame taken");
    assert_eq!(counts.dropped, 0, "{counts:?}");
    assert_eq!(counts.frames, 90, "every frame cropped: {counts:?}");
    assert!(counts.seconds >= 2, "reads went on: {counts:?}");
    assert!(asked.load(std::sync::atomic::Ordering::SeqCst) >= 2);
    assert_eq!(counts.few_frames, 0, "{counts:?}");
}

#[test]
fn a_camera_close_leaves_nothing_and_nothing_from_before_reaches_the_npu() {
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut head = see_through_head();
    head.fc_b = [0.0, 1.0];
    let asd = Asd::start_with(
        head,
        Slow {
            sleep: Duration::from_millis(0),
            asked: asked.clone(),
        },
    )
    .unwrap();
    // 0.8 s of a line: crops held, no second read yet.
    offer_live(&asd, 20, None);
    std::thread::sleep(Duration::from_millis(300));
    assert!(asd.held() > 0, "crops are held while the line goes on");
    let before = asked.load(std::sync::atomic::Ordering::SeqCst);
    let old = asd.generation();
    asd.clear();
    assert!(
        asd.sound.lock().unwrap().is_empty(),
        "the sound goes at once"
    );
    // Frames that were queued before the close carry its generation: none
    // is decoded, cropped or asked of the NPU.
    offer_live(&asd, 40, Some(old));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(asd.held(), 0, "nothing held after the close");
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), before);
    let counts = asd.counts.lock().unwrap().clone();
    assert!(counts.cleared >= 40, "{counts:?}");
    assert!(asd.verdicts.of(1, pai_ipc::monotonic_us()).is_none());
}

#[test]
fn crops_go_two_seconds_after_their_frame_by_the_clock() {
    let asd = Asd::start_with(
        see_through_head(),
        Slow {
            sleep: Duration::from_millis(0),
            asked: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        },
    )
    .unwrap();
    offer_live(&asd, 15, None);
    std::thread::sleep(Duration::from_millis(300));
    assert!(asd.held() > 0);
    assert!(!asd.sound.lock().unwrap().is_empty());
    // No frame and no sound comes: by the clock, nothing older than 2 s
    // stays, crops or MFCCs.
    std::thread::sleep(Duration::from_micros(RING_US + 2 * IDLE_CHECK_US));
    assert_eq!(asd.held(), 0);
    assert!(asd.sound.lock().unwrap().is_empty());
}

#[test]
fn two_near_faces_are_both_read_every_second() {
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut head = see_through_head();
    head.fc_b = [0.0, 1.0];
    let asd = Asd::start_with(
        head,
        Slow {
            sleep: Duration::from_millis(100),
            asked: asked.clone(),
        },
    )
    .unwrap();
    let left = FaceBox {
        x1: 0.1,
        y1: 0.3,
        x2: 0.35,
        y2: 0.65,
    };
    let right = FaceBox {
        x1: 0.6,
        y1: 0.3,
        x2: 0.85,
        y2: 0.65,
    };
    // 4 s of frames with two faces cropped together: their seconds fall due
    // on the same frame, and both go to the NPU every second.
    offer_live_faces(&asd, 100, None, &[(1, left), (2, right)]);
    let frames_ended = pai_ipc::monotonic_us();
    std::thread::sleep(Duration::from_millis(600));
    let counts = asd.counts.lock().unwrap().clone();
    // Every second due is handed to the NPU's thread, none skipped: read,
    // or (on a loaded machine) dropped there as grown past 2 s.
    assert_eq!(counts.asks_skipped, 0, "{counts:?}");
    assert!(
        counts.seconds + counts.aged >= 6,
        "three seconds each: {counts:?}"
    );
    assert!(counts.seconds >= 4, "{counts:?}");
    // Each face has a verdict from the line: its last read, wherever in
    // the line it fell (a loaded machine may drop the last as aged).
    let read = |id: u32| {
        (0..=8u64).any(|k| {
            asd.verdicts
                .of(id, frames_ended.saturating_sub(k * 500_000))
                .is_some()
        })
    };
    assert!(read(1), "the first face read");
    assert!(read(2), "the second face read");
}

#[test]
fn after_more_than_two_seconds_of_frames_each_crop_and_mfcc_goes_by_its_own_age() {
    let asd = Asd::start_with(
        see_through_head(),
        Slow {
            sleep: Duration::from_millis(0),
            asked: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        },
    )
    .unwrap();
    // 3 s of a line, then silence: no frame and no sound comes.
    offer_live(&asd, 75, None);
    // Checked a few times in the silence that follows: nothing held is
    // older than 2 s, give or take the crop thread's step.
    let most = RING_US + IDLE_CHECK_US + 100_000;
    for _ in 0..6 {
        std::thread::sleep(Duration::from_millis(150));
        let now = pai_ipc::monotonic_us();
        if let Some(oldest) = asd.oldest_held_us() {
            assert!(
                now.saturating_sub(oldest) <= most,
                "a crop {} ms old",
                now.saturating_sub(oldest) / 1000
            );
        }
        if let Some(oldest) = asd.sound.lock().unwrap().oldest_us() {
            assert!(
                now.saturating_sub(oldest) <= most,
                "an MFCC {} ms old",
                now.saturating_sub(oldest) / 1000
            );
        }
    }
    std::thread::sleep(Duration::from_micros(RING_US + 2 * IDLE_CHECK_US));
    assert_eq!(asd.held(), 0);
    assert!(asd.sound.lock().unwrap().is_empty());
}

/// A stand-in NPU whose `asd_audio` takes a long time, saying when it
/// began; its `asd_visual` counts its asks.
struct SlowSound {
    sleep: Duration,
    sound_began: Arc<std::sync::atomic::AtomicBool>,
    visual_asked: Arc<std::sync::atomic::AtomicUsize>,
}

impl Encoders for SlowSound {
    fn visual(&mut self, _crops: &[f32]) -> Result<Vec<f32>, Failure> {
        self.visual_asked
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(vec![0.0; FRAMES * EMBEDDING])
    }

    fn audio(&mut self, _mfcc: &[f32]) -> Result<Vec<f32>, Failure> {
        self.sound_began
            .store(true, std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(self.sleep);
        Ok(vec![0.0; FRAMES * EMBEDDING])
    }
}

#[test]
fn a_close_while_a_read_is_at_the_npu_sends_none_of_its_crops_after_it() {
    use std::sync::atomic::Ordering;
    let sound_began = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let visual_asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut head = see_through_head();
    head.fc_b = [0.0, 1.0];
    let asd = Asd::start_with(
        head,
        SlowSound {
            sleep: Duration::from_millis(1500),
            sound_began: sound_began.clone(),
            visual_asked: visual_asked.clone(),
        },
    )
    .unwrap();
    // 1.4 s of a line: the first second is read at about 1.2 s, and its
    // `asd_audio` is still being asked when the frames stop.
    offer_live(&asd, 35, None);
    let waited = Instant::now();
    while !sound_began.load(Ordering::SeqCst) {
        assert!(waited.elapsed() < Duration::from_secs(3), "no read began");
        std::thread::sleep(Duration::from_millis(20));
    }
    asd.clear();
    // The sound's ask ends after the close: its crops never go to
    // `asd_visual`, and no verdict is set.
    std::thread::sleep(Duration::from_millis(2000));
    assert_eq!(visual_asked.load(Ordering::SeqCst), 0);
    assert!(asd.verdicts.of(1, pai_ipc::monotonic_us()).is_none());
    let counts = asd.counts.lock().unwrap().clone();
    assert!(counts.cleared >= 1, "{counts:?}");
    assert_eq!(counts.seconds, 0, "{counts:?}");
}

/// Two faces side by side, a crop of each in every frame.
fn two_faces() -> [(u32, FaceBox); 2] {
    [
        (
            1,
            FaceBox {
                x1: 0.1,
                y1: 0.3,
                x2: 0.35,
                y2: 0.65,
            },
        ),
        (
            2,
            FaceBox {
                x1: 0.6,
                y1: 0.3,
                x2: 0.85,
                y2: 0.65,
            },
        ),
    ]
}

#[test]
fn reads_waiting_behind_a_slow_npu_go_once_their_oldest_crop_is_past_two_seconds() {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    // Each read holds the NPU's thread 2 s, as an `asd_audio` and an
    // `asd_visual` each near pai-npu's 1.2 s wait would: two faces' reads
    // come twice a second, so reads wait behind it.
    let asd = Asd::start_with(
        see_through_head(),
        Slow {
            sleep: Duration::from_millis(2000),
            asked: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        },
    )
    .unwrap();
    let done = AtomicBool::new(false);
    let most_seen = AtomicU64::new(0);
    let waited = AtomicBool::new(false);
    std::thread::scope(|scope| {
        // Checked every 100 ms while the line goes on and after: the crop
        // thread's crops and the reads waiting for the NPU's thread.
        scope.spawn(|| {
            while !done.load(Ordering::SeqCst) {
                let now = pai_ipc::monotonic_us();
                if let Some(oldest) = asd.oldest_held_us() {
                    most_seen.fetch_max(now.saturating_sub(oldest), Ordering::SeqCst);
                }
                if asd.waiting() > 0 {
                    waited.store(true, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        // 5 s of a line, then 2.5 s of silence.
        offer_live_faces(&asd, 125, None, &two_faces());
        std::thread::sleep(Duration::from_millis(2500));
        done.store(true, Ordering::SeqCst);
    });
    let counts = asd.counts.lock().unwrap().clone();
    assert!(waited.load(Ordering::SeqCst), "no read waited: {counts:?}");
    let most = RING_US + IDLE_CHECK_US + 100_000;
    let seen = most_seen.load(Ordering::SeqCst);
    assert!(seen <= most, "a crop held {} ms: {counts:?}", seen / 1000);
    assert!(
        counts.aged >= 1,
        "a waiting read went by its age: {counts:?}"
    );
    assert_eq!(asd.waiting(), 0);
}

#[test]
fn a_clear_empties_the_waiting_reads_at_once_while_the_npu_is_busy() {
    use std::sync::atomic::Ordering;
    let sound_began = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let visual_asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let asd = Asd::start_with(
        see_through_head(),
        SlowSound {
            sleep: Duration::from_millis(1500),
            sound_began: sound_began.clone(),
            visual_asked: visual_asked.clone(),
        },
    )
    .unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| offer_live_faces(&asd, 40, None, &two_faces()));
        // One face's second is at the NPU (its `asd_audio`), the other's
        // waits.
        let began = Instant::now();
        while !(sound_began.load(Ordering::SeqCst) && asd.waiting() > 0) {
            assert!(began.elapsed() < Duration::from_secs(3), "no read waited");
            std::thread::sleep(Duration::from_millis(5));
        }
        asd.clear();
        // At once: not after the NPU's ask ends.
        assert_eq!(asd.waiting(), 0);
    });
    // The read at the NPU when the clear came is withdrawn before its
    // `asd_visual`, and the one waiting is never asked.
    std::thread::sleep(Duration::from_millis(1700));
    assert_eq!(visual_asked.load(Ordering::SeqCst), 0);
    let counts = asd.counts.lock().unwrap().clone();
    assert!(counts.cleared >= 2, "{counts:?}");
    assert_eq!(counts.seconds, 0, "{counts:?}");
    assert_eq!(asd.waiting(), 0);
}

#[test]
fn the_bar_is_0_4_and_a_frame_at_it_is_not_over_it() {
    assert!((ASD_BAR - 0.4).abs() < f32::EPSILON);
    assert!(!verdict(&[0.3f32; 25], 0).yes, "over 0, under the bar");
    assert!(verdict(&[0.45f32; 25], 0).yes);
    let mut scores = vec![0.4f32; 25];
    assert!(!verdict(&scores, 0).yes, "at the bar is not over it");
    scores[..13].fill(0.41);
    assert!(verdict(&scores, 0).yes, "13 of 25 over it");
}

#[test]
fn the_service_refuses_a_head_that_is_not_the_pinned_one() {
    // A head of the right form and size, its numbers all zero: it parses, but
    // beside the pinned encoders it would score wrong with no error.
    let numbers = 2 * (2 * 3 * EMBEDDING * EMBEDDING + 2 * 3 * EMBEDDING) + 2 * EMBEDDING + 2;
    let mut bytes = HEAD_MAGIC.to_vec();
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&(EMBEDDING as u32).to_le_bytes());
    bytes.extend(std::iter::repeat_n(0u8, 4 * numbers));
    assert_eq!(bytes.len() as u64, HEAD_BYTES);
    assert!(Head::from_bytes(&bytes).is_ok(), "its form is right");
    let found = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let why = Head::from_pinned_bytes(&bytes).err().unwrap();
    assert!(
        why.contains("SHA-256") && why.contains(&found[..8]) && why.contains(&HEAD_SHA256[..8]),
        "{why}"
    );
    assert!(
        Head::from_pinned_bytes(&bytes[..bytes.len() - 4]).is_err(),
        "its size"
    );
    let folder = std::env::temp_dir().join(format!("lamp-eyes-asd-head-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("asd_head_f32.bin");
    std::fs::write(&path, &bytes).unwrap();
    assert!(Head::load(&path).is_ok(), "the replay takes any head");
    let why = Head::load_pinned(&path).err().unwrap();
    assert!(
        why.contains("asd_head_f32.bin") && why.contains("SHA-256"),
        "{why}"
    );
    // A file of the wrong size is refused by its length on disk, before a
    // byte of it is read (the check after reading words it otherwise).
    let short = folder.join("short.bin");
    std::fs::write(&short, &bytes[..bytes.len() - 4]).unwrap();
    let why = Head::load_pinned(&short).err().unwrap();
    assert!(why.contains("on disk") && why.contains("not read"), "{why}");
    assert!(
        Head::load_pinned(&folder.join("none.bin")).is_err(),
        "no file"
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

/// With `ASD_PINNED_HEAD` set to the pinned fine-tune's `asd_head_f32.bin`
/// (its own variable: `ASD_HEAD_CHECK` takes any head's export): it passes
/// the service's pin. Without it, nothing to check.
#[test]
fn the_pinned_head_passes_the_pin_when_its_file_is_given() {
    let Some(path) = std::env::var_os("ASD_PINNED_HEAD") else {
        return;
    };
    Head::load_pinned(&PathBuf::from(path)).unwrap();
}

#[test]
fn the_switch_is_on_only_for_on_exactly() {
    assert!(on_for(Some("on")));
    for off in [
        None,
        Some(""),
        Some("off"),
        Some("ON"),
        Some("on "),
        Some("1"),
        Some("true"),
    ] {
        assert!(!on_for(off), "{off:?}");
    }
}

/// A camera-like frame: noisy colour, 4:2:2, a restart interval at each
/// MCU row (as the lamp's camera makes them) or `interval` MCUs.
fn camera_like_jpeg(width: u16, height: u16, interval: u16) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(usize::from(width) * usize::from(height) * 3);
    let mut seed = 777u32;
    for y in 0..usize::from(height) {
        for x in 0..usize::from(width) {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let noise = (seed >> 24) as usize % 50;
            rgb.extend([
                ((x / 5 + noise) % 256) as u8,
                ((y / 3 + noise) % 256) as u8,
                ((x / 2 + y + noise) % 256) as u8,
            ]);
        }
    }
    let mut jpeg = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut jpeg, 90);
    encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_1);
    if interval > 0 {
        encoder.set_restart_interval(interval);
    }
    encoder
        .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
        .expect("encodes");
    jpeg
}

/// A frame cut to its faces' rows decodes into the same region, bytes and
/// crops as the frame decoded whole-width.
#[test]
fn a_frame_cut_to_its_faces_rows_gives_the_same_crops() {
    let jpeg = camera_like_jpeg(640, 480, 40);
    let faces = [
        (
            1u32,
            FaceBox {
                x1: 250.0,
                y1: 230.0,
                x2: 330.0,
                y2: 320.0,
            },
        ),
        (
            2u32,
            FaceBox {
                x1: 420.0,
                y1: 260.0,
                x2: 490.0,
                y2: 340.0,
            },
        ),
    ];
    let shares = shares_of(&faces, 640.0, 480.0);
    let before = decode_for_faces(&jpeg, &shares).expect("decoded");
    let mut cut = Vec::new();
    let (after, how) = decode_rows_for_faces(&jpeg, &shares, &mut cut);
    let after = after.expect("decoded");
    assert_eq!(how, ByRows::Cut, "cut to its rows");
    assert!(cut.len() < jpeg.len() / 2, "only the faces' rows were read");
    assert!(before.origin.1 > 0, "rows above the region to leave out");
    assert_eq!(
        (after.origin, after.frame, after.width, after.height),
        (before.origin, before.frame, before.width, before.height)
    );
    assert_eq!(after.bytes, before.bytes);
    for (_, face) in &faces {
        let c = Centre {
            s: f64::from((face.y2 - face.y1).max(face.x2 - face.x1)) / 2.0,
            y: f64::from(face.y1 + face.y2) / 2.0,
            x: f64::from(face.x1 + face.x2) / 2.0,
        };
        let grey = |d: &Decoded| {
            crop(
                &Grey {
                    width: d.width,
                    height: d.height,
                    bytes: &d.bytes,
                },
                d.origin,
                d.frame,
                c,
            )
        };
        assert_eq!(grey(&after).expect("crop"), grey(&before).expect("crop"));
    }
}

/// After its decode a frame's cut is zeroed in place: none of its rows stays
/// in the buffer's room, a cut made, one that failed half-way, or a clear.
#[test]
fn a_frames_cut_is_zeroed_after_its_decode() {
    let jpeg = camera_like_jpeg(640, 480, 40);
    let faces = [(
        1u32,
        FaceBox {
            x1: 250.0,
            y1: 230.0,
            x2: 330.0,
            y2: 320.0,
        },
    )];
    let shares = shares_of(&faces, 640.0, 480.0);
    let mut cut = Vec::new();
    let (decoded, how) = decode_rows_for_faces(&jpeg, &shares, &mut cut);
    assert!(decoded.is_some() && how == ByRows::Cut);
    assert!(cut.iter().any(|&byte| byte != 0), "the cut holds the rows");
    let (length, room) = (cut.len(), cut.capacity());
    forget_cut(&mut cut);
    assert_eq!((cut.len(), cut.capacity()), (length, room));
    assert!(cut.iter().all(|&byte| byte == 0));
    // A scan cut short: the cut fails part-way through the face's rows,
    // after some were written, and they are zeroed the same.
    let short = &jpeg[..jpeg.len() * 9 / 10];
    let low = shares_of(
        &[(
            1u32,
            FaceBox {
                x1: 250.0,
                y1: 300.0,
                x2: 330.0,
                y2: 390.0,
            },
        )],
        640.0,
        480.0,
    );
    let (_, how) = decode_rows_for_faces(short, &low, &mut cut);
    assert_eq!(how, ByRows::Whole("a scan without its end"));
    // More than the header (about 600 bytes): rows were written.
    assert!(cut.len() > 2_000, "{}", cut.len());
    forget_cut(&mut cut);
    assert!(cut.iter().all(|&byte| byte == 0));
}

/// A cut libjpeg refuses (here a Huffman table it can't read, which the cut
/// doesn't check) is decoded whole-width, with why; a frame at the top, not
/// cut, says it was the frame libjpeg refused.
#[test]
fn a_cut_libjpeg_refuses_is_decoded_whole_width() {
    let mut jpeg = camera_like_jpeg(640, 480, 40);
    // The first DHT's first count, past any table's 256 symbols.
    let dht = (2..jpeg.len() - 1)
        .find(|&at| jpeg[at] == 0xFF && jpeg[at + 1] == 0xC4)
        .expect("a DHT");
    jpeg[dht + 5] = 0xFF;
    let faces = [(
        1u32,
        FaceBox {
            x1: 250.0,
            y1: 230.0,
            x2: 330.0,
            y2: 320.0,
        },
    )];
    let shares = shares_of(&faces, 640.0, 480.0);
    let mut cut = Vec::new();
    let (decoded, how) = decode_rows_for_faces(&jpeg, &shares, &mut cut);
    assert_eq!(how, ByRows::Whole("libjpeg did not decode the cut"));
    let before = decode_for_faces(&jpeg, &shares);
    assert_eq!(
        decoded.map(|d| (d.origin, d.bytes)),
        before.map(|d| (d.origin, d.bytes))
    );
    let top = shares_of(
        &[(
            1u32,
            FaceBox {
                x1: 250.0,
                y1: 10.0,
                x2: 330.0,
                y2: 100.0,
            },
        )],
        640.0,
        480.0,
    );
    let (decoded, how) = decode_rows_for_faces(&jpeg, &top, &mut cut);
    assert_eq!(how, ByRows::Whole("libjpeg did not decode the frame"));
    let before = decode_for_faces(&jpeg, &top);
    assert_eq!(
        decoded.map(|d| (d.origin, d.bytes)),
        before.map(|d| (d.origin, d.bytes))
    );
}

/// The journal says each reason a frame was not cut once, apart for a frame
/// decoded whole-width and one not decoded at all: a broken frame first
/// never hides a reason every frame has, nor is said decoded.
#[test]
fn each_reason_a_frame_was_not_cut_is_said_once() {
    let mut not_cut = NotCut::default();
    assert_eq!(not_cut.line(ByRows::Cut, true), None);
    assert_eq!(not_cut.line(ByRows::Top, true), None);
    let broken = not_cut
        .line(ByRows::Whole("not a JPEG"), false)
        .expect("said");
    assert!(
        broken.contains(
            "a frame not cut to its faces' rows (not a JPEG): not decoded whole-width either"
        ),
        "{broken}"
    );
    assert_eq!(not_cut.line(ByRows::Whole("not a JPEG"), false), None);
    let camera = not_cut
        .line(ByRows::Whole("no restart interval"), true)
        .expect("said after the broken frame's");
    assert!(
        camera.contains(
            "a frame not cut to its faces' rows (no restart interval): decoded whole-width, as is"
        ),
        "{camera}"
    );
    assert_eq!(
        not_cut.line(ByRows::Whole("no restart interval"), true),
        None
    );
    // A scan cut short, one frame not decoded and another decoded: each said.
    let short = ByRows::Whole("a scan without its end");
    assert!(not_cut.line(short, false).is_some());
    assert!(not_cut.line(short, true).is_some());
    assert_eq!(not_cut.line(short, true), None);
    assert_eq!(not_cut.said.len(), 4);
}

/// A frame the cut can't be made for is decoded whole-width, with why; a
/// face at the top of the frame has nothing above to leave out.
#[test]
fn a_frame_without_row_markers_is_decoded_whole_width_with_why() {
    let faces = [(
        1u32,
        FaceBox {
            x1: 250.0,
            y1: 200.0,
            x2: 330.0,
            y2: 290.0,
        },
    )];
    let shares = shares_of(&faces, 640.0, 480.0);
    let mut cut = Vec::new();
    for (interval, why) in [
        (0, "no restart interval"),
        (7, "restart intervals that don't begin at a row"),
    ] {
        let jpeg = camera_like_jpeg(640, 480, interval);
        let before = decode_for_faces(&jpeg, &shares).expect("decoded");
        let (after, how) = decode_rows_for_faces(&jpeg, &shares, &mut cut);
        let after = after.expect("decoded");
        assert_eq!(how, ByRows::Whole(why));
        assert_eq!((after.origin, after.bytes), (before.origin, before.bytes));
    }
    let top = [(
        1u32,
        FaceBox {
            x1: 250.0,
            y1: 10.0,
            x2: 330.0,
            y2: 100.0,
        },
    )];
    let jpeg = camera_like_jpeg(640, 480, 40);
    let (decoded, how) = decode_rows_for_faces(&jpeg, &shares_of(&top, 640.0, 480.0), &mut cut);
    assert_eq!(how, ByRows::Top, "nothing above to leave out");
    assert_eq!(decoded.expect("decoded").origin.1, 0);
    // Not a JPEG: neither decodes it.
    let (decoded, how) = decode_rows_for_faces(b"not a jpeg", &shares, &mut cut);
    assert!(decoded.is_none() && how == ByRows::Whole("not a JPEG"));
}

/// A decode's origin, frame, width and bytes, as one comparable value.
type Compared = Option<((usize, usize), (usize, usize), usize, Vec<u8>)>;

/// What a decode gives, as one comparable value.
fn whole_width(decoded: Option<Decoded>) -> Compared {
    decoded.map(|d| (d.origin, d.frame, d.width, d.bytes))
}

/// The cut is the only way the read decodes, so every frame it refuses must
/// come out exactly as the whole-width decode gives it: never a frame lost
/// (or a crop refused) that `decode_for_faces` would have made. Each way the
/// cut can be refused, on frames with a face low enough to cut.
#[test]
fn every_frame_the_cut_refuses_comes_out_as_the_whole_width_decode() {
    let low = [(
        1u32,
        FaceBox {
            x1: 250.0,
            y1: 300.0,
            x2: 330.0,
            y2: 390.0,
        },
    )];
    let shares = shares_of(&low, 640.0, 480.0);
    let good = camera_like_jpeg(640, 480, 40);
    let mut cases: Vec<(&str, Vec<u8>, &str)> = vec![
        (
            "no restart interval",
            camera_like_jpeg(640, 480, 0),
            "no restart interval",
        ),
        (
            "intervals mid-row",
            camera_like_jpeg(640, 480, 7),
            "restart intervals that don't begin at a row",
        ),
        (
            "cut short in the face's rows",
            good[..good.len() * 9 / 10].to_vec(),
            "a scan without its end",
        ),
    ];
    // Progressive, with restart markers: no interval is a row of its own.
    let rgb: Vec<u8> = (0..640 * 480 * 3).map(|i| (i % 251) as u8).collect();
    let mut progressive = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut progressive, 90);
    encoder.set_progressive(true);
    encoder.set_restart_interval(40);
    encoder
        .encode(&rgb, 640, 480, jpeg_encoder::ColorType::Rgb)
        .expect("encodes");
    cases.push(("progressive", progressive, "not a baseline frame"));
    // The first RST0 renumbered: a marker out of order, above the face.
    let mut swapped = good.clone();
    let first = (2..swapped.len() - 1)
        .find(|&at| swapped[at] == 0xFF && swapped[at + 1] == 0xD0)
        .expect("an RST0");
    swapped[first + 1] = 0xD3;
    cases.push((
        "a marker out of order",
        swapped,
        "restart markers out of order",
    ));
    // A Huffman table libjpeg can't read: the cut is made, libjpeg refuses it.
    let mut table = good.clone();
    let dht = (2..table.len() - 1)
        .find(|&at| table[at] == 0xFF && table[at + 1] == 0xC4)
        .expect("a DHT");
    table[dht + 5] = 0xFF;
    cases.push((
        "a table libjpeg refuses",
        table,
        "libjpeg did not decode the cut",
    ));
    let mut cut = Vec::new();
    for (what, jpeg, why) in cases {
        let before = decode_for_faces(&jpeg, &shares);
        let made = before.is_some();
        let (after, how) = decode_rows_for_faces(&jpeg, &shares, &mut cut);
        forget_cut(&mut cut);
        assert_eq!(how, ByRows::Whole(why), "{what}");
        assert_eq!(after.is_some(), made, "{what}");
        assert_eq!(whole_width(after), whole_width(before), "{what}");
    }
    // No face: neither has a region, and both decode the whole frame.
    let (after, how) = decode_rows_for_faces(&good, &[], &mut cut);
    assert_eq!(how, ByRows::Whole("no face's region"));
    assert_eq!(
        whole_width(after),
        whole_width(decode_for_faces(&good, &[]))
    );
}

/// On camera-like frames (one restart interval a row, two a row, a size of
/// partial MCUs), wherever the faces are, the cut decodes the same region
/// and bytes as the whole-width decode, and each face's crop is the same.
#[test]
fn the_cut_is_the_whole_width_decode_wherever_the_faces_are() {
    for (width, height, interval) in [(640u16, 480u16, 40u16), (640, 480, 20), (630, 477, 40)] {
        let jpeg = camera_like_jpeg(width, height, interval);
        let (w, h) = (f32::from(width), f32::from(height));
        let boxes = [
            // Top, middle, low, at the bottom edge, past the right edge,
            // small, and two faces apart.
            vec![(1u32, (250.0, 5.0, 330.0, 95.0))],
            vec![(1u32, (260.0, 180.0, 340.0, 270.0))],
            vec![(1u32, (100.0, 330.0, 190.0, 430.0))],
            vec![(1u32, (300.0, h - 60.0, 360.0, h - 1.0))],
            vec![(1u32, (w - 50.0, 250.0, w + 20.0, 330.0))],
            vec![(1u32, (400.0, 200.0, 430.0, 236.0))],
            vec![
                (1u32, (60.0, 120.0, 140.0, 210.0)),
                (2u32, (450.0, 300.0, 530.0, 400.0)),
            ],
        ];
        let mut cut = Vec::new();
        for faces in boxes {
            let faces: Vec<(u32, FaceBox)> = faces
                .into_iter()
                .map(|(id, (x1, y1, x2, y2))| (id, FaceBox { x1, y1, x2, y2 }))
                .collect();
            let shares = shares_of(&faces, w, h);
            let before = decode_for_faces(&jpeg, &shares).expect("decoded whole-width");
            let (after, how) = decode_rows_for_faces(&jpeg, &shares, &mut cut);
            forget_cut(&mut cut);
            let after = after.expect("decoded by its rows");
            // Cut, or (the face at the top) nothing above it to leave out.
            let want = if after.origin.1 < 8 {
                ByRows::Top
            } else {
                ByRows::Cut
            };
            assert_eq!(how, want, "{width}x{height} {faces:?}");
            assert_eq!(
                (after.origin, after.frame, after.width, after.height),
                (before.origin, before.frame, before.width, before.height),
                "{width}x{height} {faces:?}"
            );
            assert!(after.bytes == before.bytes, "{width}x{height} {faces:?}");
            for (_, face) in &faces {
                let c = Centre {
                    s: f64::from((face.y2 - face.y1).max(face.x2 - face.x1)) / 2.0,
                    y: f64::from(face.y1 + face.y2) / 2.0,
                    x: f64::from(face.x1 + face.x2) / 2.0,
                };
                let grey = |d: &Decoded| {
                    crop(
                        &Grey {
                            width: d.width,
                            height: d.height,
                            bytes: &d.bytes,
                        },
                        d.origin,
                        d.frame,
                        c,
                    )
                };
                assert_eq!(grey(&after), grey(&before), "{width}x{height} {face:?}");
            }
        }
    }
}

/// The review's P2 on the switch-on: reads failing for half a minute with
/// none landing are lost, a clear keeps that, and one landing brings them
/// back; each change is said once.
#[test]
fn reads_failing_for_half_a_minute_with_none_landing_are_lost_until_one_lands() {
    let verdicts = Verdicts::default();
    assert!(!verdicts.reads_lost());
    assert!(!verdicts.read_failed(5_000_000));
    assert!(!verdicts.read_failed(5_000_000 + READS_LOST_AFTER_US - 1));
    assert!(!verdicts.reads_lost());
    // Counted from the first failure to the last, across lines.
    assert!(verdicts.read_failed(5_000_000 + READS_LOST_AFTER_US));
    assert!(verdicts.reads_lost());
    assert!(!verdicts.read_failed(90_000_000), "said once");
    verdicts.clear();
    assert!(
        verdicts.reads_lost(),
        "a clear is the faces', not the reads'"
    );
    assert!(verdicts.read_landed());
    assert!(!verdicts.reads_lost());
    assert!(!verdicts.read_landed(), "back is said once");
    // A read landing between failures starts the count again.
    assert!(!verdicts.read_failed(100_000_000));
    assert!(!verdicts.read_landed());
    assert!(!verdicts.read_failed(100_000_000 + READS_LOST_AFTER_US));
    assert!(!verdicts.reads_lost());
}

/// pai-npu refusing Light-ASD's encoders (not loaded): its reads lost after
/// half a minute of them, back with the first that lands.
#[test]
fn the_npu_refusing_light_asd_for_half_a_minute_loses_the_reads_until_one_lands() {
    let verdicts = Arc::new(Verdicts::default());
    let counts = Arc::new(Mutex::new(Counts::default()));
    let mut asker = Asker::new(
        see_through_head(),
        StandIn {
            audio: 0.0,
            fail: true,
            asked: 0,
        },
        verdicts.clone(),
        counts.clone(),
    );
    let ask = |end_us: u64| Ask {
        id: 1,
        end_us,
        crops: vec![128u8; FRAMES * SIDE * SIDE],
        mfcc: vec![0.0; MFCC_FRAMES * MFCC],
        generation: 0,
    };
    for second in [1u64, 16, 30] {
        assert!(asker.ask(&ask(second * 1_000_000)).is_none());
        assert!(!verdicts.reads_lost());
    }
    assert!(asker.ask(&ask(31_000_000)).is_none());
    assert!(verdicts.reads_lost());
    assert_eq!(counts.lock().unwrap().npu_failed, 4);
    asker.encoders.fail = false;
    assert!(asker.ask(&ask(40_000_000)).is_some());
    assert!(!verdicts.reads_lost());
}

/// No sound for the reads (the MFCCs' source missing): a due second with
/// none is a failed read, so a lamp without them loses its reads too.
#[test]
fn due_seconds_with_no_sound_for_half_a_minute_lose_the_reads() {
    let (width, height, bytes) = synthetic();
    let grey = Grey {
        width,
        height,
        bytes: &bytes,
    };
    let faces = [(
        1u32,
        FaceBox {
            x1: 50.0,
            y1: 30.0,
            x2: 110.0,
            y2: 90.0,
        },
    )];
    let counts = Arc::new(Mutex::new(Counts::default()));
    let verdicts = Arc::new(Verdicts::default());
    let mut reader = Reader::new(
        see_through_head(),
        StandIn {
            audio: 0.0,
            fail: false,
            asked: 0,
        },
        verdicts.clone(),
        counts.clone(),
    )
    .with_smoothing(past_only());
    let silent = Sound::default();
    // Two lines half a minute apart, each a little over a second of frames.
    for start in [50_000_000u64, 50_000_000 + READS_LOST_AFTER_US] {
        for frame in 0..30u64 {
            assert!(
                reader
                    .frame(
                        start + frame * FRAME_US,
                        &grey,
                        (0, 0),
                        (width, height),
                        &faces,
                        true,
                        &silent,
                    )
                    .is_empty()
            );
        }
    }
    assert_eq!(counts.lock().unwrap().no_sound, 2);
    assert!(verdicts.reads_lost());
}

/// The minute line says the frames cut to their faces' rows, the frames
/// decoded whole-width and those decoded in their faces' whole region only
/// when there were some: a minute of frames none needed a cut reads as
/// before. Its ms are a decode's: frames counted that were never decoded
/// (dropped while they waited) take none of it.
#[test]
fn the_minute_line_counts_the_frames_by_their_rows_when_there_are_some() {
    let counts = Counts {
        frames: 25,
        decodes: 20,
        decode_us: 30_000,
        by_rows: 17,
        whole_width: 2,
        ..Counts::default()
    };
    assert!(
        counts.line().contains(
            "(0 dropped, 0 undecoded, 1.5 ms a decode and crop, 17 by their faces' rows, 2 whole-width),"
        ),
        "{}",
        counts.line()
    );
    let cut = Counts {
        whole_width: 0,
        ..counts
    };
    assert!(
        cut.line()
            .contains("1.5 ms a decode and crop, 17 by their faces' rows),"),
        "{}",
        cut.line()
    );
    let before = Counts {
        by_rows: 0,
        whole_width: 0,
        ..counts
    };
    assert!(
        before
            .line()
            .contains("(0 dropped, 0 undecoded, 1.5 ms a decode and crop),"),
        "{}",
        before.line()
    );
    let fell_back = Counts {
        whole_region: 1,
        ..counts
    };
    assert!(
        fell_back.line().contains(
            "1.5 ms a decode and crop, 17 by their faces' rows, 2 whole-width, 1 in their faces' whole region),"
        ),
        "{}",
        fell_back.line()
    );
}

/// The minute line counts the looks SPAN read as without it.
#[test]
fn the_minute_line_counts_the_looks_without_span() {
    let counts = Counts {
        span_fell_back: 3,
        ..Counts::default()
    };
    assert!(
        counts
            .line()
            .contains("; 3 looks without SPAN for no read; 0 frames not decoded"),
        "{}",
        counts.line()
    );
}

/// #9827's HOLD P3: a crop thread that could not start closes the NPU
/// thread's queue, so the NPU thread, already waiting on it, ends.
#[test]
fn a_crop_thread_that_cannot_start_lets_the_npu_thread_end() {
    let asks = Arc::new(AskQueue::default());
    let waiting = asks.clone();
    let (ended, done) = mpsc::channel();
    std::thread::spawn(move || {
        let counts = Mutex::new(Counts::default());
        let _ = ended.send(waiting.take(|| 0, &counts).is_none());
    });
    let started = closed_if_not_started(Err::<(), _>(std::io::Error::other("no thread")), &asks);
    assert!(started.is_err());
    assert_eq!(done.recv_timeout(Duration::from_secs(5)), Ok(true));
    // Started, the queue stays open.
    let open = AskQueue::default();
    assert!(closed_if_not_started(Ok(()), &open).is_ok());
    assert!(!open.closed.load(std::sync::atomic::Ordering::SeqCst));
}

/// A crop cut two ways: on the faces' region, and on the crops' rows.
type TwoCrops = (Option<Vec<u8>>, Option<Vec<u8>>);

/// The crop [`crop`] cuts at `c` on [`decode_for_faces`]'s region for
/// `faces` (in pixels of a 640 x 480 frame), and the one [`crop_rows`] cuts
/// on the frame decoded in the rows its crops read.
fn both_crops(jpeg: &[u8], faces: &[(u32, FaceBox)], centres: &[Centre]) -> Vec<TwoCrops> {
    let region = decode_for_faces(jpeg, &shares_of(faces, 640.0, 480.0)).expect("region");
    let rows = decode_rows_read(jpeg, (640, 480), faces, centres, &mut Vec::new())
        .expect("rows")
        .map(|(rows, _)| rows);
    if let Some(rows) = &rows {
        // Never more rows than the region's.
        assert!(rows.decoded.height <= region.height);
        assert_eq!(
            rows.region_rows,
            (region.origin.1, region.origin.1 + region.height)
        );
        assert_eq!(
            (rows.decoded.origin.0, rows.decoded.width),
            (region.origin.0, region.width)
        );
    }
    centres
        .iter()
        .map(|&c| {
            let grey = Grey {
                width: region.width,
                height: region.height,
                bytes: &region.bytes,
            };
            (
                crop(&grey, region.origin, region.frame, c),
                crop_rows(rows.as_ref(), (640, 480), c),
            )
        })
        .collect()
}

#[test]
fn a_crop_from_its_crops_rows_alone_is_the_crop_from_the_faces_region() {
    let (jpeg, _) = noisy_jpeg(640, 480);
    let faces = [(
        1u32,
        FaceBox {
            x1: 250.0,
            y1: 150.0,
            x2: 370.0,
            y2: 270.0,
        },
    )];
    // The look's own box, the box moved a little, moved past the region's
    // margin (read at the region's edge), and half out of the frame.
    let centres = [
        Centre {
            s: 60.0,
            y: 210.0,
            x: 310.0,
        },
        Centre {
            s: 64.0,
            y: 220.5,
            x: 300.25,
        },
        Centre {
            s: 60.0,
            y: 330.0,
            x: 470.0,
        },
        Centre {
            s: 60.0,
            y: 90.0,
            x: 150.0,
        },
        Centre {
            s: 90.0,
            y: 30.0,
            x: 20.0,
        },
        Centre {
            s: 50.0,
            y: 460.0,
            x: 620.0,
        },
    ];
    for (k, &c) in centres.iter().enumerate() {
        let crops = both_crops(&jpeg, &faces, &[c]);
        assert_eq!(crops[0].0, crops[0].1, "centre {k}");
        assert!(crops[0].0.is_some(), "centre {k}");
    }
    // Two faces' crops from one decode of both their rows.
    let two = [
        faces[0],
        (
            2u32,
            FaceBox {
                x1: 60.0,
                y1: 260.0,
                x2: 150.0,
                y2: 350.0,
            },
        ),
    ];
    let pair = [
        Centre {
            s: 60.0,
            y: 210.0,
            x: 310.0,
        },
        Centre {
            s: 45.0,
            y: 305.0,
            x: 105.0,
        },
    ];
    for (from_region, from_rows) in both_crops(&jpeg, &two, &pair) {
        assert!(from_region.is_some());
        assert_eq!(from_region, from_rows);
    }
    // The camera's own layout: 4:2:2 with a restart marker on every row.
    let camera = camera_jpeg(640, 480, 3);
    for (k, &c) in centres.iter().enumerate() {
        let crops = both_crops(&camera, &faces, &[c]);
        assert_eq!(crops[0].0, crops[0].1, "4:2:2, centre {k}");
    }
    for (from_region, from_rows) in both_crops(&camera, &two, &pair) {
        assert_eq!(from_region, from_rows, "4:2:2, two faces");
    }
}

#[test]
fn the_rows_decoded_are_the_middle_half_of_the_crops_square_not_the_regions() {
    let (jpeg, _) = noisy_jpeg(640, 480);
    let faces = [(
        1u32,
        FaceBox {
            x1: 250.0,
            y1: 150.0,
            x2: 370.0,
            y2: 270.0,
        },
    )];
    let c = Centre {
        s: 60.0,
        y: 210.0,
        x: 310.0,
    };
    let region = decode_for_faces(&jpeg, &shares_of(&faces, 640.0, 480.0)).expect("region");
    let (rows, how) = decode_rows_read(&jpeg, (640, 480), &faces, &[c], &mut Vec::new())
        .expect("rows")
        .expect("read");
    // A test frame without restart markers: decoded whole-width.
    assert!(matches!(how, ByRows::Whole(_)), "{how:?}");
    // The square is 2.8 half sizes (168 rows); the crop reads its middle
    // half and a row; the region is the square with a quarter more on each
    // side, clamped to the frame.
    let (first, last) = rows_read((640, 480), c).expect("rows");
    // The square's rows 168 from 150 (its top, s above the centre).
    assert!(
        first >= 150 + 168 / 4 - 1 && last <= 150 + 3 * 168 / 4 + 1,
        "{first}..={last}"
    );
    assert_eq!(
        (rows.decoded.origin.1, rows.decoded.height),
        (first, last + 1 - first)
    );
    assert!(
        region.height > 2 * rows.decoded.height,
        "{} rows against {}",
        region.height,
        rows.decoded.height
    );
    // No crop reads the frame (all padding): nothing decoded.
    let away = Centre {
        s: 10.0,
        y: -500.0,
        x: -500.0,
    };
    assert_eq!(rows_read((640, 480), away), None);
    assert!(
        decode_rows_read(&jpeg, (640, 480), &faces, &[away], &mut Vec::new())
            .expect("none")
            .is_none()
    );
    // The camera's frame (a restart marker on every MCU row) is cut at the
    // markers to the crops' rows, and gives the whole frame's bytes there.
    let camera = camera_jpeg(640, 480, 1);
    let mut cut = Vec::new();
    let (cut_rows, how) = decode_rows_read(&camera, (640, 480), &faces, &[c], &mut cut)
        .expect("rows")
        .expect("read");
    assert_eq!(how, ByRows::Cut);
    let whole = decode_region(&camera, |_, _| None).expect("whole");
    let d = &cut_rows.decoded;
    assert_eq!((d.origin.1, d.height), (first, last + 1 - first));
    for y in 0..d.height {
        for x in 0..d.width {
            assert_eq!(
                d.bytes[y * d.width + x],
                whole.bytes[(d.origin.1 + y) * whole.width + d.origin.0 + x],
                "pixel {x},{y}"
            );
        }
    }
}

#[test]
fn a_frame_kept_as_it_came_is_cropped_as_one_decoded_as_it_came() {
    // Frames of a face moving across, a look every third frame and its box
    // held between: the two croppers' newest crops agree after every frame.
    let counts = || Arc::new(Mutex::new(Counts::default()));
    let (mut decoded_first, mut kept) = (Cropper::new(counts()), Cropper::new(counts()));
    let kept_counts = counts();
    kept.counts = kept_counts.clone();
    let sound = Sound::default();
    let mut box_held = FaceBox {
        x1: 0.30,
        y1: 0.25,
        x2: 0.50,
        y2: 0.55,
    };
    let mut look_us = 0;
    for k in 0..24u64 {
        // A different picture each frame, as the camera makes them.
        let jpeg = camera_jpeg(640, 480, k as u32);
        let at_us = 1_000_000 + k * FRAME_US;
        let look = k % 3 == 0;
        if look {
            let dx = 0.01 * k as f32;
            box_held = FaceBox {
                x1: 0.30 + dx,
                y1: 0.25 + dx / 2.0,
                x2: 0.50 + dx,
                y2: 0.55 + dx / 2.0,
            };
            look_us = at_us;
        }
        let shares = [(7u32, box_held)];
        let region = decode_for_faces(&jpeg, &shares).expect("region");
        decoded_first.frame(
            at_us,
            &Grey {
                width: region.width,
                height: region.height,
                bytes: &region.bytes,
            },
            region.origin,
            region.frame,
            &to_pixels(&shares, 640, 480),
            look,
            look_us,
            &sound,
        );
        let size = header_size(&jpeg).expect("a header");
        assert_eq!(size, (640, 480));
        kept.frame_jpeg(at_us, jpeg, size, &shares, look, look_us, &sound);
        assert_eq!(
            decoded_first.newest_crops(),
            kept.newest_crops(),
            "frame {k}"
        );
        assert_eq!(decoded_first.held(), kept.held());
    }
    // Cropped five frames after each came, each decoded then.
    assert!(!kept.newest_crops().is_empty());
    let counts = kept_counts.lock().expect("counts");
    assert_eq!((counts.undecoded, counts.whole_region), (0, 0));
    // One decode a frame cropped, each cut at the markers to its rows (or
    // with nothing above them).
    assert_eq!(counts.decodes, 24 - LOOKAHEAD_FRAMES as u64);
    assert!(counts.by_rows > 0 && counts.whole_width == 0 && counts.decode_us > 0);
}

#[test]
fn a_frame_libjpeg_cannot_read_is_never_kept_to_decode_later() {
    assert!(header_size(b"not a jpeg").is_err());
    let (jpeg, _) = noisy_jpeg(64, 48);
    assert!(header_size(&jpeg[..20]).is_err());
    assert_eq!(header_size(&jpeg).expect("a header"), (64, 48));
    // A frame whose rows libjpeg will not give is decoded at its crop as it
    // would have been as it came, never lost for that.
    let mut kept = Cropper::new(Arc::new(Mutex::new(Counts::default())));
    let shares = [(
        1u32,
        FaceBox {
            x1: 0.2,
            y1: 0.2,
            x2: 0.6,
            y2: 0.7,
        },
    )];
    let sound = Sound::default();
    for k in 0..=LOOKAHEAD_FRAMES as u64 {
        let (jpeg, _) = noisy_jpeg(64, 48);
        kept.frame_jpeg(
            1_000_000 + k * FRAME_US,
            jpeg,
            (64, 48),
            &shares,
            true,
            0,
            &sound,
        );
    }
    assert_eq!(kept.newest_crops().len(), 1);
    // One whose rows libjpeg won't give (its size not the one its faces were
    // placed in) goes to the decode as it came, which won't give it either:
    // counted undecoded, not cropped, nothing lost or invented.
    let counts = Arc::new(Mutex::new(Counts::default()));
    let mut odd = Cropper::new(counts.clone());
    for k in 0..=LOOKAHEAD_FRAMES as u64 {
        let (jpeg, _) = noisy_jpeg(64, 48);
        odd.frame_jpeg(
            1_000_000 + k * FRAME_US,
            jpeg,
            (128, 96),
            &shares,
            true,
            0,
            &sound,
        );
    }
    assert!(odd.newest_crops().is_empty());
    let counts = counts.lock().expect("counts");
    // Its rows' decode fell back to the faces' whole region, counted.
    assert_eq!((counts.whole_region, counts.undecoded), (1, 1));
}

/// A lifted look's faces are not given to Light-ASD's read: its crops would
/// be the camera's own frames, near black. A plain look's are, as boxes.
#[test]
fn a_lifted_looks_faces_are_not_cropped_for_light_asd() {
    let near = vec![(7, [0.25, 0.1, 0.55, 0.5]), (9, [0.6, 0.2, 0.8, 0.45])];
    assert!(faces_to_crop(near.clone(), true).is_empty());
    let faces = faces_to_crop(near, false);
    assert_eq!(faces.len(), 2);
    assert_eq!(
        faces[0],
        (
            7,
            FaceBox {
                x1: 0.25,
                y1: 0.1,
                x2: 0.55,
                y2: 0.5
            }
        )
    );
    assert_eq!(faces[1].0, 9);
}

/// A frame as the crop thread takes it: its capture time, JPEG, faces as
/// shares, whether a look's, and that look's time.
type CameraFrame = (u64, Vec<u8>, Vec<(u32, FaceBox)>, bool, u64);

/// Frames of one face moving across, a look every third frame, its box held
/// between, `count` of them from 1 s, 40 ms apart, as the camera makes them.
fn moving_face(count: u64) -> Vec<CameraFrame> {
    let mut frames = Vec::new();
    let mut held = FaceBox {
        x1: 0.30,
        y1: 0.25,
        x2: 0.50,
        y2: 0.55,
    };
    let mut look_us = 0;
    for k in 0..count {
        let at_us = 1_000_000 + k * FRAME_US;
        let look = k % 3 == 0;
        if look {
            let dx = 0.002 * k as f32;
            held = FaceBox {
                x1: 0.30 + dx,
                y1: 0.25 + dx / 2.0,
                x2: 0.50 + dx,
                y2: 0.55 + dx / 2.0,
            };
            look_us = at_us;
        }
        frames.push((
            at_us,
            camera_jpeg(320, 240, k as u32),
            vec![(7u32, held)],
            look,
            look_us,
        ));
    }
    frames
}

type Asked = std::collections::BTreeMap<(u32, u64), (Vec<u8>, Vec<f32>)>;

/// Runs `frames` through `cropper` as the crop thread does: the line known
/// as each frame comes (`line(at_us)`), then the frame; the sound heard up
/// to 100 ms past each frame, its frames numbered so each second's differ.
fn crop_all(
    cropper: &mut Cropper,
    frames: &[CameraFrame],
    line: impl Fn(u64) -> Option<u64>,
) -> Asked {
    let mut sound = Sound::default();
    let mut fed = 0u64;
    let mut asked = Asked::new();
    for (at_us, jpeg, shares, look, look_us) in frames {
        while fed <= at_us + 100_000 {
            sound.push(&MfccRecord {
                at_us: fed,
                line: 1,
                frames: (0..10u64)
                    .map(|k| [((fed / MFCC_FRAME_US + k) % 997) as f32; MFCC])
                    .collect(),
            });
            fed += 100_000;
        }
        let mut asks = cropper.line(line(*at_us), *at_us, &sound);
        asks.extend(cropper.frame_jpeg(
            *at_us,
            jpeg.clone(),
            (320, 240),
            shares,
            *look,
            *look_us,
            &sound,
        ));
        for ask in asks {
            let before = asked.insert((ask.id, ask.end_us), (ask.crops, ask.mfcc));
            assert!(before.is_none(), "a second read twice: {}", ask.end_us);
        }
    }
    asked
}

#[test]
fn with_no_line_the_lazy_read_decodes_no_frame_and_reads_no_second() {
    let counts = Arc::new(Mutex::new(Counts::default()));
    let mut lazy = Cropper::new(counts.clone()).lazy();
    let frames = moving_face(100);
    let asked = crop_all(&mut lazy, &frames, |_| None);
    assert!(asked.is_empty());
    let counts = counts.lock().expect("counts");
    // Not one decode; every frame cropped so far waited, then went.
    assert_eq!((counts.decodes, counts.crops, counts.seconds), (0, 0, 0));
    assert!(counts.not_decoded > 50, "{}", counts.not_decoded);
    // The same frames with every second read: one decode a frame cropped.
    let eager_counts = Arc::new(Mutex::new(Counts::default()));
    let mut eager = Cropper::new(eager_counts.clone());
    let read = crop_all(&mut eager, &frames, |_| None);
    assert!(read.len() >= 2);
    assert_eq!(
        eager_counts.lock().expect("counts").decodes,
        100 - LOOKAHEAD_FRAMES as u64
    );
}

#[test]
fn a_line_reads_the_seconds_it_wants_byte_for_byte_as_if_every_frame_were_decoded() {
    // A line from 2.15 s, found from the frame at 2.35 s (its detector's
    // delay) to the one at 3.3 s; then none; another from 6.6 s, found at
    // once, to the end.
    let line = |at_us: u64| match at_us {
        2_350_000..=3_300_000 => Some(2_150_000),
        6_600_000.. => Some(6_600_000),
        _ => None,
    };
    let frames = moving_face(200);
    let all = crop_all(
        &mut Cropper::new(Arc::new(Mutex::new(Counts::default()))),
        &frames,
        |_| None,
    );
    let counts = Arc::new(Mutex::new(Counts::default()));
    let mut lazy = Cropper::new(counts.clone()).lazy();
    let read = crop_all(&mut lazy, &frames, line);
    // Every second a line wants (ending after it began, by a second past
    // the newest frame heard with it), and only those, the same bytes.
    let wanted: Vec<u64> = all
        .keys()
        .map(|(_, end)| *end)
        .filter(|end| (*end > 2_150_000 && *end <= 3_300_000 + LINE_TAIL_US) || *end > 6_600_000)
        .collect();
    assert!(wanted.len() >= 4, "{wanted:?}");
    assert_eq!(read.keys().map(|(_, end)| *end).collect::<Vec<_>>(), wanted);
    for (key, ask) in &read {
        assert_eq!(Some(ask), all.get(key), "second {key:?}");
    }
    let counts = counts.lock().expect("counts");
    // The first line's first second came due (at 3 s, cropped when the
    // frame at 3.2 s came) after it was found: read as it came; the frames
    // before the lines' seconds, and between them, never decoded.
    assert!(counts.not_decoded > 30, "{}", counts.not_decoded);
    assert_eq!(counts.let_go, 0);
    // The minute line's longest catch-up: the first line's waiting frames,
    // decoded when it was found.
    assert!(counts.catch_up_frames > 0, "{}", counts.catch_up_frames);
    // Every frame cropped decoded once or let go undecoded (the second
    // line runs to the end, so none waits now).
    assert_eq!(
        counts.decodes + counts.not_decoded,
        200 - LOOKAHEAD_FRAMES as u64
    );
}

#[test]
fn a_second_due_before_its_line_was_found_is_read_late_the_same_bytes() {
    // The face's seconds end at 2, 3, 4 s (its first crop at 1 s). A line
    // that began at 1.9 s is found only with the frame at 2.4 s, after the
    // second ending at 2 s was due (cropped when the frame at 2.2 s came).
    let line = |at_us: u64| (at_us >= 2_400_000).then_some(1_900_000);
    let frames = moving_face(90);
    let all = crop_all(
        &mut Cropper::new(Arc::new(Mutex::new(Counts::default()))),
        &frames,
        |_| None,
    );
    let counts = Arc::new(Mutex::new(Counts::default()));
    let mut lazy = Cropper::new(counts.clone()).lazy();
    let read = crop_all(&mut lazy, &frames, line);
    assert!(read.contains_key(&(7, 2_000_000)), "{:?}", read.keys());
    for (key, ask) in &read {
        assert_eq!(Some(ask), all.get(key), "second {key:?}");
    }
    assert_eq!(
        read.len(),
        all.keys().filter(|(_, end)| *end > 1_900_000).count()
    );
    assert_eq!(counts.lock().expect("counts").read_late, 1);
}

#[test]
fn frames_wait_undecoded_no_longer_than_the_hold_and_go_at_a_clear() {
    let mut lazy = Cropper::new(Arc::new(Mutex::new(Counts::default()))).lazy();
    let frames = moving_face(100);
    let sound = Sound::default();
    for (at_us, jpeg, shares, look, look_us) in &frames {
        lazy.line(None, *at_us, &sound);
        lazy.frame_jpeg(
            *at_us,
            jpeg.clone(),
            (320, 240),
            shares,
            *look,
            *look_us,
            &sound,
        );
        // At most the hold's frames and the lookahead's, none older.
        let newest = *at_us;
        assert!(
            lazy.held() as u64 <= LAZY_HOLD_US / FRAME_US + 1 + LOOKAHEAD_FRAMES as u64,
            "{} held at {at_us}",
            lazy.held()
        );
        assert!(
            lazy.oldest_us()
                .is_none_or(|oldest| newest - oldest <= LAZY_HOLD_US + FRAME_US)
        );
    }
    assert!(lazy.held() > LOOKAHEAD_FRAMES);
    lazy.line_over();
    assert_eq!(lazy.held(), 0);
    assert_eq!(lazy.oldest_us(), None);
    // And by age: nothing captured before the cutoff stays.
    let mut aged = Cropper::new(Arc::new(Mutex::new(Counts::default()))).lazy();
    for (at_us, jpeg, shares, look, look_us) in &frames[..40] {
        aged.frame_jpeg(
            *at_us,
            jpeg.clone(),
            (320, 240),
            shares,
            *look,
            *look_us,
            &sound,
        );
    }
    aged.drop_before(frames[39].0 + 1);
    assert_eq!(aged.held(), 0);
}

#[test]
fn the_crop_thread_decodes_nothing_while_no_line_is_heard() {
    let folder = std::env::temp_dir().join(format!("lamp-eyes-asd-lazy-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let asd = Asd::start(see_through_head(), folder.join("faces.sock")).unwrap();
    // Captured from 30 s on, so none is past the rings' span by the clock
    // however slowly a loaded machine offers them.
    let base = pai_ipc::monotonic_us() + 30_000_000;
    let frames = moving_face(40);
    for (at_us, jpeg, shares, look, look_us) in &frames {
        let job = Job {
            at_us: base + at_us,
            jpeg: jpeg.clone(),
            faces: shares.clone(),
            look: *look,
            look_us: base + look_us,
            generation: asd.generation(),
            line: None,
        };
        // Every frame taken, however busy the machine.
        while !asd.offer(job.clone()) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    // Every frame taken by the crop thread (a loaded machine is slow).
    let deadline = Instant::now() + Duration::from_secs(20);
    while (asd.counts.lock().expect("counts").frames < 40 || asd.held() < 30)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    let counts = asd.counts.lock().expect("counts").clone();
    assert_eq!(counts.frames, 40);
    assert_eq!((counts.decodes, counts.crops, counts.seconds), (0, 0, 0));
    assert!(asd.held() >= 30, "{}", asd.held());
    let _ = std::fs::remove_dir_all(&folder);
}

/// The minute line ends with the lazy read's counts.
#[test]
fn the_minute_line_counts_the_frames_and_seconds_no_line_read() {
    let counts = Counts {
        not_decoded: 812,
        read_late: 2,
        let_go: 1,
        catch_up_us: 36_400,
        catch_up_frames: 29,
        ..Counts::default()
    };
    assert!(
        counts.line().ends_with(
            "; 812 frames not decoded for no line, 2 seconds read late as their line began, 1 let go, the longest catch-up 29 frames in 36.4 ms"
        ),
        "{}",
        counts.line()
    );
}

#[test]
fn a_clear_stops_a_lines_catch_up_so_no_frame_from_before_it_is_decoded() {
    let counts = Arc::new(Mutex::new(Counts::default()));
    let generation = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let mut lazy = Cropper::new(counts.clone())
        .lazy()
        .with_generation(generation.clone());
    let frames = moving_face(61);
    let sound = Sound::default();
    // 2.4 s with no line: about 1.5 s of frames wait undecoded, and the
    // face's seconds ending at 2 s and 3 s... come due unread.
    for (at_us, jpeg, shares, look, look_us) in &frames[..60] {
        lazy.line(None, *at_us, &sound);
        lazy.frame_jpeg(
            *at_us,
            jpeg.clone(),
            (320, 240),
            shares,
            *look,
            *look_us,
            &sound,
        );
    }
    assert!(lazy.held() > 30);
    assert_eq!(counts.lock().expect("counts").decodes, 0);
    // A clear returns (`Asd::clear` bumps the generation); then a line that
    // began before the unread second ending at 2 s is found.
    generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let (at_us, jpeg, shares, look, look_us) = &frames[60];
    let mut asks = lazy.line(Some(1_900_000), *at_us, &sound);
    // Then, as the crop thread does, that job's frame: the frame its
    // lookahead lets go is from before the clear, and is not decoded either.
    asks.extend(lazy.frame_jpeg(
        *at_us,
        jpeg.clone(),
        (320, 240),
        shares,
        *look,
        *look_us,
        &sound,
    ));
    assert!(asks.is_empty());
    assert_eq!(
        counts.lock().expect("counts").decodes,
        0,
        "frames from before the clear decoded after it"
    );
    // The frames that waited for a line went with the clear.
    assert!(lazy.held() <= LOOKAHEAD_FRAMES, "{}", lazy.held());
    // The crop thread's next step: its line over, the cropper of the new
    // generation catches up again.
    lazy.line_over();
    lazy.cleared_to(1);
    let fresh = moving_face(70);
    let read = crop_all(&mut lazy, &fresh[..], |at_us| {
        (at_us >= 2_300_000).then_some(1_900_000)
    });
    assert!(read.contains_key(&(7, 2_000_000)), "{:?}", read.keys());
}

#[test]
fn two_faces_one_coming_mid_line_read_the_seconds_a_line_wants_byte_for_byte() {
    // Face 7 all along; face 9, a new track, comes in at 2.6 s, in the
    // first line. Each face's seconds a line wants, and only those, are the
    // same bytes as with every frame decoded.
    let line = |at_us: u64| match at_us {
        2_350_000..=3_300_000 => Some(2_150_000),
        6_600_000.. => Some(6_600_000),
        _ => None,
    };
    let mut frames = moving_face(200);
    for (_, _, shares, _, _) in frames.iter_mut().skip(40) {
        shares.push((
            9,
            FaceBox {
                x1: 0.60,
                y1: 0.30,
                x2: 0.78,
                y2: 0.60,
            },
        ));
    }
    let all = crop_all(
        &mut Cropper::new(Arc::new(Mutex::new(Counts::default()))),
        &frames,
        |_| None,
    );
    let counts = Arc::new(Mutex::new(Counts::default()));
    let mut lazy = Cropper::new(counts.clone()).lazy();
    let read = crop_all(&mut lazy, &frames, line);
    let wanted: Vec<(u32, u64)> = all
        .keys()
        .copied()
        .filter(|(_, end)| {
            (*end > 2_150_000 && *end <= 3_300_000 + LINE_TAIL_US) || *end > 6_600_000
        })
        .collect();
    assert!(wanted.iter().any(|(id, _)| *id == 9), "{wanted:?}");
    assert!(wanted.iter().any(|(id, _)| *id == 7), "{wanted:?}");
    assert_eq!(read.keys().copied().collect::<Vec<_>>(), wanted);
    for (key, ask) in &read {
        assert_eq!(Some(ask), all.get(key), "second {key:?}");
    }
    assert_eq!(counts.lock().expect("counts").let_go, 0);
}

#[test]
fn a_line_found_after_the_hold_counts_every_second_it_wanted_as_let_go() {
    // A line that began at 1.9 s, found only with the frame at 5.6 s: the
    // seconds ending at 2, 3, 4 and 5 s came due unread, and the frames they
    // read waited at most 1.5 s, so all four are let go and counted, even
    // those that came due long before; none is read short of frames. The
    // second ending at 6 s on is read whole.
    let line = |at_us: u64| (at_us >= 5_600_000).then_some(1_900_000);
    let frames = moving_face(180);
    let all = crop_all(
        &mut Cropper::new(Arc::new(Mutex::new(Counts::default()))),
        &frames,
        |_| None,
    );
    let counts = Arc::new(Mutex::new(Counts::default()));
    let mut lazy = Cropper::new(counts.clone()).lazy();
    let read = crop_all(&mut lazy, &frames, line);
    for end in [2_000_000, 3_000_000, 4_000_000, 5_000_000] {
        assert!(!read.contains_key(&(7, end)), "second {end} read");
    }
    assert!(read.contains_key(&(7, 6_000_000)), "{:?}", read.keys());
    for (key, ask) in &read {
        assert_eq!(Some(ask), all.get(key), "second {key:?}");
    }
    assert_eq!(counts.lock().expect("counts").let_go, 4);
}

#[test]
fn short_lines_close_together_read_the_seconds_they_want_byte_for_byte() {
    // Lines of 0.2 to 0.4 s, 0.3 s apart, each found 0.1 s after it began:
    // the read switches from line to line every few frames.
    let lines = [
        (1_500_000u64, 1_900_000u64),
        (2_200_000, 2_400_000),
        (2_700_000, 3_100_000),
        (3_400_000, 3_600_000),
    ];
    let line = |at_us: u64| {
        lines
            .iter()
            .find(|(began, end)| at_us >= began + 100_000 && at_us <= *end)
            .map(|(began, _)| *began)
    };
    let frames = moving_face(130);
    let all = crop_all(
        &mut Cropper::new(Arc::new(Mutex::new(Counts::default()))),
        &frames,
        |_| None,
    );
    let counts = Arc::new(Mutex::new(Counts::default()));
    let mut lazy = Cropper::new(counts.clone()).lazy();
    let read = crop_all(&mut lazy, &frames, line);
    // Every second the looks' spans can use (ending inside a line) is read,
    // the same bytes; so is any the tail keeps; none outside them.
    for (_, end) in all.keys() {
        let used = lines
            .iter()
            .any(|(began, last)| *end > *began && *end <= *last);
        let kept = lines
            .iter()
            .any(|(began, last)| *end > *began && *end <= last - 40_000 + LINE_TAIL_US);
        if used {
            assert!(read.contains_key(&(7, *end)), "second {end} not read");
        }
        if !kept {
            assert!(!read.contains_key(&(7, *end)), "second {end} read");
        }
    }
    assert!(!read.is_empty());
    for (key, ask) in &read {
        assert_eq!(Some(ask), all.get(key), "second {key:?}");
    }
    assert_eq!(counts.lock().expect("counts").let_go, 0);
}
