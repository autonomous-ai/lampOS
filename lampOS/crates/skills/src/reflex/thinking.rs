include!(concat!(env!("OUT_DIR"), "/thinking.rs"));
use super::TAU;
pub(super) fn open(since: u64) -> f32 {
    // Closed by a fifth of the way through, open again by the end.
    let through = since as f32 / LET_GO_US as f32;
    if through < CLOSE_SHARE {
        1.0 - through / CLOSE_SHARE
    } else {
        (through - CLOSE_SHARE) / REOPEN_SHARE
    }
}
pub(super) fn pixel(seconds: f32, angle: f32) -> ([f32; 3], f32) {
    // An amber point circling the ring with a fading tail behind it.
    let head = TAU * (seconds / PERIOD_S).fract();
    let behind = (head - angle).rem_euclid(TAU);
    ([1.0, 0.52, 0.04], 0.14 + 0.80 * (-behind / TAIL).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_and_decline_match_the_product_trace() {
        for tick in 0..=92 {
            let seconds = (tick * 25_000) as f32 / 1e6;
            for index in 0..lamp_ring::PIXEL_COUNT {
                let angle = index as f32 * TAU / lamp_ring::PIXEL_COUNT as f32;
                let behind = (TAU * (seconds / 1.15).fract() - angle).rem_euclid(TAU);
                assert_eq!(
                    pixel(seconds, angle),
                    ([1.0, 0.52, 0.04], 0.14 + 0.80 * (-behind / 0.75).exp())
                );
            }
        }
        for since in (0..=900_000).step_by(2_000) {
            let at = since as f32 / 900_000.0;
            assert_eq!(
                open(since),
                if at < 0.2 {
                    1.0 - at / 0.2
                } else {
                    (at - 0.2) / 0.8
                }
            );
        }
    }
}
