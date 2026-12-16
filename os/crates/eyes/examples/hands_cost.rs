//! What the hands add to a look on the CPU (the gestures goal): everything
//! `hands_look` does around its two NPU asks, on one thread, for a look
//! that finds a near face and two hands: the palm detector's 192 square cut
//! from a 1280 by 960 frame, its outputs decoded, two hands' 224 crops cut
//! and their points mapped back, the fingers' rules and the judging. Not
//! the asks themselves (pai-npu's time, and the socket's), nor the frame's
//! decode, which the look makes anyway. Synthetic numbers only: no picture,
//! no model, nothing written.
//!
//! `cargo run --release -p pai-eyes --example hands_cost [-- LOOKS]`
//!
//! Prints the median, 90th and 99th percentile of a look's time, and the
//! share of one core that is at four looks a second.
use pai_eyes::{
    gestures::{Face, Gestures, HandSeen},
    hands::{self, HandCrop, Rgb, Square},
};
use std::time::Instant;

fn main() {
    let looks: usize = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(400);
    let (width, height) = (1280usize, 960usize);
    // A frame of made-up numbers, as a decode leaves it.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let rgb: Vec<u8> = (0..width * height * 3)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 24) as u8
        })
        .collect();
    let frame = Rgb {
        rgb: &rgb,
        width,
        height,
    };
    let anchors = hands::anchors();
    // The palm detector's outputs: two palms, the rest unsure.
    let mut numbers = vec![0.0f32; hands::ANCHORS * hands::PALM_NUMBERS];
    let mut scores = vec![-8.0f32; hands::ANCHORS];
    for (index, dx) in [(300usize, 0.0f32), (340, 4.0)] {
        let d = &mut numbers[index * hands::PALM_NUMBERS..(index + 1) * hands::PALM_NUMBERS];
        d[0] = dx;
        d[2] = 22.0;
        d[3] = 22.0;
        let points = [
            (0.0, 10.0),
            (6.0, 8.0),
            (0.0, -10.0),
            (-6.0, -9.0),
            (7.0, -8.0),
            (-7.0, -6.0),
            (9.0, 4.0),
        ];
        for (k, (x, y)) in points.iter().enumerate() {
            d[4 + 2 * k] = *x;
            d[5 + 2 * k] = *y;
        }
        scores[index] = 3.0;
    }
    // The landmarks' outputs: a hand's 63 numbers in its crop.
    let landmarks: Vec<f32> = (0..63).map(|i| 40.0 + (i * 7 % 150) as f32).collect();
    let face_px = (600.0, 240.0, 100.0, 120.0);
    let face = Face {
        x: 600.0 / 1280.0,
        y: 240.0 / 960.0,
        width: 100.0 / 1280.0,
        height: 120.0 / 960.0,
    };
    let mut gestures = Gestures::default();
    let mut times = Vec::with_capacity(looks);
    let mut kept = 0usize;
    for look in 0..looks {
        let began = Instant::now();
        let square = Square::around_face(face_px, width, height).expect("a square");
        let input = hands::palm_input(&frame, square).expect("an input");
        kept += input[look % input.len()] as usize;
        let palms = hands::decode_palms(&numbers, &scores, true, square, &anchors).expect("palms");
        let mut seen = Vec::new();
        for palm in palms.iter().take(hands::MOST_HANDS) {
            let crop = HandCrop::of(palm).expect("a crop");
            let input = crop.input(&frame).expect("an input");
            kept += input[look % input.len()] as usize;
            if let Ok(Some(hand)) = hands::decode_hand(&landmarks, 0.9, crop) {
                let (x, y) = hand.centre();
                let (pose, signs) = hands::read(&hand);
                seen.push(HandSeen {
                    x: x / width as f32,
                    y: y / height as f32,
                    palm: hand.palm() / width as f32,
                    pose,
                    signs,
                    presence: hand.presence,
                    open: hands::open(&hand),
                    lean: hands::lean(&hand),
                });
            }
        }
        let said = gestures.look(look as u64 * 250_000, &seen, Some(face), 4.0 / 3.0);
        kept += said.len();
        times.push(began.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(f64::total_cmp);
    let at = |share: f64| times[((times.len() - 1) as f64 * share).round() as usize];
    println!(
        "hands_cost: {looks} looks, two hands each: {:.2} ms p50, {:.2} ms p90, {:.2} ms p99 a look; at 4 looks a second {:.2}% of a core (p50) ({kept})",
        at(0.5),
        at(0.9),
        at(0.99),
        at(0.5) * 4.0 / 10.0
    );
}
