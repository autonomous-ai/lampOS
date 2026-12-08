//! Replace isolated decoder timings with observed two-thread schedule clocks.
use super::*;

#[derive(Deserialize)]
struct Decode {
    text: String,
    ready_ms: f64,
}

#[derive(Deserialize)]
struct PreviewResult {
    attempt: usize,
    #[serde(flatten)]
    decode: Decode,
}

#[derive(Deserialize)]
pub(super) struct Trial {
    play: u64,
    voice: String,
    order: String,
    arm: String,
    end_ms: u64,
    #[serde(rename = "final")]
    result: Decode,
    previews: Vec<PreviewResult>,
    dropped_busy: Vec<usize>,
}

type Rows = BTreeMap<(u64, String, String, String), Trial>;

pub(super) fn observations() -> Option<Rows> {
    let path = std::env::var_os("LAMP_S0_CONCURRENT_STT")?;
    let mut rows = Rows::new();
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let t: Trial = serde_json::from_str(line).unwrap();
        let key = (t.play, t.voice.clone(), t.order.clone(), t.arm.clone());
        assert!(rows.insert(key, t).is_none());
    }
    assert_eq!(rows.len(), 176);
    Some(rows)
}

pub(super) fn apply(rows: &Rows, reading: &mut Reading, order: &str) -> (u64, u64) {
    let get = |arm: &str| {
        let t = &rows[&(
            reading.play,
            reading.voice.clone(),
            order.to_owned(),
            arm.to_owned(),
        )];
        assert_eq!(t.end_ms, reading.end_ms);
        assert_eq!(
            t.result.text, reading.words,
            "a different final needs its own chat stream"
        );
        assert!(t.result.ready_ms >= t.end_ms as f64);
        (t, (t.result.ready_ms - t.end_ms as f64).round() as u64)
    };
    let (ordinary, off) = get("ordinary");
    assert!(ordinary.previews.is_empty() && ordinary.dropped_busy.is_empty());
    let (shared, on) = get("shared");
    let mut seen = BTreeSet::new();
    for preview in &shared.previews {
        assert!(seen.insert(preview.attempt));
        let attempt = &mut reading.attempts[preview.attempt];
        assert_eq!(
            preview.decode.text, attempt.text,
            "a different preview needs its own chat stream"
        );
        attempt.ready_ms = preview.decode.ready_ms;
    }
    for &i in &shared.dropped_busy {
        assert!(seen.insert(i));
        reading.attempts[i].text.clear();
    }
    assert_eq!(seen.len(), reading.attempts.len());
    (off, on)
}
