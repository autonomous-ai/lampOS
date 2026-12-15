include!(concat!(env!("OUT_DIR"), "/waking.rs"));
/// The brightest any channel gets: the setup light's, under the product
/// voice's day ring ceiling.
pub const PEAK_CHANNEL: u8 = 24;
/// The face fully open, at the bottom pixel and the top of a breath: the
/// asleep face's warmth, twice as bright.
pub const AWAKE: Rgb = Rgb::new(22, 9, 2);
/// A lamp whose voice never came: pale and grey, over the whole ring.
pub const UNWELL: Rgb = Rgb::new(9, 9, 8);
/// The least of a breath, as a share of its top: never dark, so it reads as on.
pub const BREATH_LOW: f32 = 0.5;
const OPEN_HALF: f32 = PIXEL_COUNT as f32 / 2.0 + 2.0;
fn mix(a: Rgb, b: Rgb, share: f32) -> [f32; 3] {
    let channel = |a: u8, b: u8| f32::from(a) + (f32::from(b) - f32::from(a)) * share;
    [
        channel(a.red, b.red),
        channel(a.green, b.green),
        channel(a.blue, b.blue),
    ]
}

/// The waking face `open` of the way (0 to 1) from the asleep face's glow to
/// the whole ring, `unwell` of the way (0 to 1) to the pale look, `breath`
/// of the way (0 to 1) up a breath, at `level` (0 to 1) of it. It is the
/// same on both sides of [`BOTTOM`], and no channel is above
/// [`PEAK_CHANNEL`].
pub fn waking_pixels(open: f32, unwell: f32, breath: f32, level: f32) -> [Rgb; PIXEL_COUNT] {
    let open = open.clamp(0.0, 1.0);
    let unwell = unwell.clamp(0.0, 1.0);
    let breath = BREATH_LOW + (1.0 - BREATH_LOW) * breath.clamp(0.0, 1.0);
    let level = level.clamp(0.0, 1.0) * breath;
    let warm = mix(ASLEEP, AWAKE, open);
    let half = CLOSED_HALF + (OPEN_HALF - CLOSED_HALF) * open;
    let mut pixels = [Rgb::BLACK; PIXEL_COUNT];
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let away = index.abs_diff(BOTTOM);
        let away = away.min(PIXEL_COUNT - away) as f32;
        let edge = ((half - away) / EDGE).clamp(0.0, 1.0);
        let edge = edge * edge * (3.0 - 2.0 * edge);
        let rise = 1.0 - (1.0 - TOP_SHARE) * away / (PIXEL_COUNT as f32 / 2.0);
        let face = [
            warm[0] * edge * rise,
            warm[1] * edge * rise,
            warm[2] * edge * rise,
        ];
        let pale = [
            f32::from(UNWELL.red),
            f32::from(UNWELL.green),
            f32::from(UNWELL.blue),
        ];
        let channel = |channel: usize| {
            let mixed = face[channel] + (pale[channel] - face[channel]) * unwell;
            (mixed * level).round().min(f32::from(PEAK_CHANNEL)) as u8
        };
        *pixel = Rgb::new(channel(0), channel(1), channel(2));
    }
    pixels
}
