include!(concat!(env!("OUT_DIR"), "/eye.rs"));
/// The strong eye ([`Face::eye_strong`]): it leans from a person this near
/// the middle, fully at [`GAZE_FULL_STRONG`], and its far side dims by
/// [`LOOK_DIM_STRONG`]. On lamp-4ace on 2026-10-15 the owner found the eye
/// too subtle: the head turns to a face, so the face sits near the middle
/// of the picture, inside [`GAZE_STRAIGHT`], and the eye rarely leant.
const GAZE_STRAIGHT_STRONG: f32 = 0.03;
const GAZE_FULL_STRONG: f32 = 0.14;
const NOTICE_GAIN: f32 = 0.35;
const NOTICE_US: f32 = 300_000.0;
const BLINK_EVERY_US: (u64, u64) = (7_000_000, 9_000_000);
impl Face {
    /// How open the eye is at rest now: 1, or [`BLINK_LOW`] during a blink.
    fn blink(&mut self, mood: Mood, now_us: u64) -> f32 {
        if mood != Mood::Resting {
            self.next_blink_us = None;
            return 1.0;
        }
        let pace = self.breath.map_or(1.0, |(_, pace)| pace);
        let spacing = |count: u64| {
            let spread = (count.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40)
                % BLINK_EVERY_US.1;
            // At a pace, blinks come as much sooner or later.
            ((BLINK_EVERY_US.0 + spread) as f32 / pace) as u64
        };
        let next = *self
            .next_blink_us
            .get_or_insert_with(|| now_us + spacing(self.blinks));
        if now_us < next {
            1.0
        } else if now_us - next < BLINK_US {
            BLINK_LOW
        } else {
            self.blinks += 1;
            self.next_blink_us = Some(now_us + spacing(self.blinks));
            1.0
        }
    }
}
