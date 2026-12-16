include!(concat!(env!("OUT_DIR"), "/asleep.rs"));
/// How long a wait lasts before the face shows. The wait at every cycle's
/// start, which only checks the privacy switch on the way to listening, is
/// over long before this, so a lamp that is not muted never shows it.
pub const AFTER: Duration = Duration::from_millis(AFTER_MS);
/// It fades in over this, as eyes close.
pub const FADE_IN: Duration = Duration::from_millis(FADE_MS);
/// One breath, in and out: slower than the resting face's.
pub const BREATH: Duration = Duration::from_millis(BREATH_MS);
/// How far up a breath (0 to 1) the face is `since` it began to show.
pub fn breath_at(since: Duration) -> f32 {
    let phase = since.as_secs_f32() / BREATH.as_secs_f32();
    0.5 - 0.5 * (std::f32::consts::TAU * phase).cos()
}

#[test]
fn muted_breath_matches_two_full_cycles() {
    assert_eq!(AFTER, Duration::from_millis(1500));
    assert_eq!(FADE_IN, AFTER);
    for ms in (0..=12_000).step_by(50) {
        let at = Duration::from_millis(ms);
        let phase = at.as_secs_f32() / 6.0;
        assert_eq!(
            breath_at(at),
            0.5 - 0.5 * (std::f32::consts::TAU * phase).cos()
        );
    }
}
