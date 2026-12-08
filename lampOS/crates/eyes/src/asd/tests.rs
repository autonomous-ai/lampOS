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
    let second = ring.second(74 * FRAME_US).unwrap();
    assert_eq!(second.len(), FRAMES * SIDE * SIDE);
    assert_eq!(second[0], 50, "the second's first slot is its first frame");
    assert_eq!(second[24 * SIDE * SIDE], 74);
    ring.clear();
    assert!(ring.is_empty());
}

#[test]
fn a_second_with_too_many_frames_missing_is_not_read() {
    let mut ring = Ring::default();
    // Every second frame for a second: 12 or 13 slots empty.
    for frame in (0..25u64).step_by(2) {
        ring.push(1_000_000 + frame * FRAME_US, a_crop(1));
    }
    assert!(ring.second(1_000_000 + 25 * FRAME_US).is_none());
    // Three missing of 25: read, the gaps filled from the nearest.
    let mut ring = Ring::default();
    for frame in (0..25u64).filter(|f| ![3, 9, 15].contains(f)) {
        ring.push(1_000_000 + frame * FRAME_US + 20_000, a_crop(2));
    }
    assert!(ring.second(1_000_000 + WINDOW_US).is_some());
}

fn record_bytes(at_us: u64, line: u32, frames: &[[f32; MFCC]]) -> Vec<u8> {
    let mut bytes = at_us.to_le_bytes().to_vec();
    bytes.extend_from_slice(&line.to_le_bytes());
    bytes.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    for frame in frames {
        for value in frame {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

#[test]
fn records_are_taken_whole_and_a_part_waits_for_its_rest() {
    let frames: Vec<[f32; MFCC]> = (0..10).map(|i| [i as f32; MFCC]).collect();
    let one = record_bytes(5_000_000, 7, &frames);
    let two = record_bytes(5_100_000, 7, &frames[..3]);
    let mut buffer = [one.clone(), two.clone()].concat();
    let half = buffer.split_off(one.len() + two.len() / 2);
    let got = take_records(&mut buffer).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[0],
        MfccRecord {
            at_us: 5_000_000,
            line: 7,
            frames: frames.clone()
        }
    );
    buffer.extend_from_slice(&half);
    let got = take_records(&mut buffer).unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].frames.len(), 3);
    assert!(buffer.is_empty());
    let mut bad = record_bytes(1, 1, &[]);
    assert!(take_records(&mut bad).is_err(), "a record of no frames");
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
    );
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
    );
    let read: Vec<_> = (0..30u64)
        .flat_map(|frame| {
            reader.frame(
                start + frame * FRAME_US,
                &grey,
                (0, 0),
                (width, height),
                &faces,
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
    );
    let silent = Sound::default();
    let read: Vec<_> = (0..30u64)
        .flat_map(|frame| {
            reader.frame(
                start + frame * FRAME_US,
                &grey,
                (0, 0),
                (width, height),
                &faces,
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
    );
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
    );
    let start = 50_000_000;
    let sound = sound_for(start - 500_000, 6);
    for frame in 0..20u64 {
        reader.frame(
            start + frame * FRAME_US,
            &grey,
            (0, 0),
            (width, height),
            &faces,
            &sound,
        );
    }
    reader.line_over();
    assert!(reader.faces.is_empty(), "no crop kept past the line");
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
                &sound,
            )
        })
        .collect();
    assert!(read.is_empty());
}

#[test]
fn with_no_npu_and_no_voice_the_read_never_blocks_the_eyes_and_says_nothing_yes() {
    let folder = std::env::temp_dir().join(format!("lamp-eyes-asd-none-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let asd = Asd::start(
        see_through_head(),
        folder.join("faces.sock"),
        folder.join("mfcc.sock"),
    )
    .unwrap();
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
        "nothing written beside the sockets"
    );
}
