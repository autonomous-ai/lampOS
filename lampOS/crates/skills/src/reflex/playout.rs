include!(concat!(env!("OUT_DIR"), "/playout.rs"));
/// 0 at both ends and 1 in the middle, smoothly: one nod.
fn bump(share: f64) -> f64 {
    0.5 - 0.5 * (std::f64::consts::TAU * share.clamp(0.0, 1.0)).cos()
}

/// A share in 0..1 from a count: splitmix64, fixed, so a replay is the same.
fn fraction(count: u64, salt: u64) -> f64 {
    let mut z = count
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(salt.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1_u64 << 53) as f64
}

pub(crate) fn yield_share(elapsed: u64, duration: u64) -> f64 {
    crate::catalogue::ease(elapsed as f64 / duration as f64)
}
