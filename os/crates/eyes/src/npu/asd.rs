//! Light-ASD's two encoders on pai-npu's `npu/asd` call (#9157; the contract,
//! lamp-vision-evals `data/attention-climb-20261208/ASD-CONTRACT.md` §1):
//! `asd_visual` takes one second of a face's crops, 25 frames of 112 x 112
//! grey, already normalised as Light-ASD's visual front end does
//! ([`crate::asd::normalise`]); `asd_audio` takes the same second's 100
//! MFCC frames, cepstrum-major (13 x 100). Each answers 25 x 128 little-endian
//! f32: one embedding a video frame. The ask and its framing are `print`'s
//! (one JSON line and the raw bytes attached each way, [`super::exchange`],
//! on a call of their own, `npu/asd`, so a look never waits behind them); the
//! answer is `{"ok":true,"shape":[25,128],"bytes":12800}` and the numbers.
//! Errors are `print`'s too, and count toward their own breaker in
//! [`crate::asd`].

use super::{Failure, Link, exchange_gated};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Video frames a second: one ask carries one second.
pub const FRAMES: usize = 25;
/// A crop's side.
pub const SIDE: usize = 112;
/// MFCCs a frame of sound.
pub const MFCC: usize = 13;
/// Sound frames a second (10 ms each).
pub const MFCC_FRAMES: usize = 100;
/// An embedding's width.
pub const EMBEDDING: usize = 128;
/// How long an ask may take: the visual encoder takes about 300 ms on
/// lamp-6baf's NPU (ASD-NPU.md §2), so a second's ask may wait a little over
/// a second before it is late; the speaking read falls back meanwhile.
pub const WAIT: Duration = Duration::from_millis(1200);

/// The visual ask's line.
pub fn visual_ask_line() -> Value {
    json!({"op": "asd_visual", "frames": FRAMES, "width": SIDE, "height": SIDE, "layout": "gray_f32", "bytes": 4 * FRAMES * SIDE * SIDE})
}

/// The audio ask's line.
pub fn audio_ask_line() -> Value {
    json!({"op": "asd_audio", "mfcc": MFCC, "frames": MFCC_FRAMES, "layout": "f32", "bytes": 4 * MFCC * MFCC_FRAMES})
}

/// Little-endian f32 bytes of `values`.
pub fn f32_bytes(values: &[f32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

/// The 25 x 128 embeddings an answer carries: its line says that shape and
/// its size, and every number is finite.
pub fn embeddings_of(answer: &Value, bytes: &[u8]) -> Result<Vec<f32>, String> {
    if answer["shape"] != json!([FRAMES, EMBEDDING]) {
        return Err(format!("embeddings of {}, not [25, 128]", answer["shape"]));
    }
    if bytes.len() != 4 * FRAMES * EMBEDDING {
        return Err(format!(
            "{} bytes, not {}",
            bytes.len(),
            4 * FRAMES * EMBEDDING
        ));
    }
    let numbers: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|four| f32::from_le_bytes([four[0], four[1], four[2], four[3]]))
        .collect();
    if numbers.iter().any(|number| !number.is_finite()) {
        return Err("an embedding not a number".to_owned());
    }
    Ok(numbers)
}

/// One second's embeddings, and how long the ask took.
#[derive(Clone, Debug, PartialEq)]
pub struct Embeddings {
    pub numbers: Vec<f32>,
    pub took: Duration,
}

fn ask(
    link: &Link,
    line: &Value,
    input: &[f32],
    wait: Duration,
    go_on: &dyn Fn() -> bool,
) -> Result<Embeddings, Failure> {
    let began = Instant::now();
    // The ask's bytes are built first, so `go_on` is the last thing asked
    // before the first byte is written.
    let bytes = f32_bytes(input);
    let (answer, bytes) = exchange_gated(link, line, &bytes, wait, go_on)?;
    let numbers = embeddings_of(&answer, &bytes).map_err(Failure::Failed)?;
    Ok(Embeddings {
        numbers,
        took: began.elapsed(),
    })
}

/// Asks `link` for one second of one face's crops' embeddings:
/// `crops`, 25 x 112 x 112 normalised values.
pub fn ask_visual(link: &Link, crops: &[f32], wait: Duration) -> Result<Embeddings, Failure> {
    ask_visual_gated(link, crops, wait, &|| true)
}

/// [`ask_visual`], `go_on` asked just before the first byte is written:
/// `false` sends nothing ([`Failure::Withdrawn`]).
pub fn ask_visual_gated(
    link: &Link,
    crops: &[f32],
    wait: Duration,
    go_on: &dyn Fn() -> bool,
) -> Result<Embeddings, Failure> {
    if crops.len() != FRAMES * SIDE * SIDE {
        return Err(Failure::Failed(format!("{} crop values", crops.len())));
    }
    ask(link, &visual_ask_line(), crops, wait, go_on)
}

/// Asks `link` for one second of sound's embeddings: `mfcc`, 13 x 100,
/// cepstrum-major.
pub fn ask_audio(link: &Link, mfcc: &[f32], wait: Duration) -> Result<Embeddings, Failure> {
    ask_audio_gated(link, mfcc, wait, &|| true)
}

/// [`ask_audio`], `go_on` asked just before the first byte is written.
pub fn ask_audio_gated(
    link: &Link,
    mfcc: &[f32],
    wait: Duration,
    go_on: &dyn Fn() -> bool,
) -> Result<Embeddings, Failure> {
    if mfcc.len() != MFCC * MFCC_FRAMES {
        return Err(Failure::Failed(format!("{} MFCC values", mfcc.len())));
    }
    ask(link, &audio_ask_line(), mfcc, wait, go_on)
}

#[cfg(test)]
mod tests {
    use super::super::stand_in::{Reply, StandIn};
    use super::*;
    use pai_msgs::NpuAsd;
    use std::sync::{Arc, Mutex};

    /// Each ask's line and its bytes' length, as the stand-in kept them.
    type Asked = Arc<Mutex<Vec<(Value, usize)>>>;

    /// A stand-in pai-npu on `npu/asd`: answers each ask with `answer` and
    /// `numbers` attached (none if empty), and keeps what it was asked.
    fn stand_in(answer: Value, numbers: Vec<f32>) -> (StandIn, Asked) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let kept = asked.clone();
        let stand_in = StandIn::serving(NpuAsd::NAME, move |line, input| {
            kept.lock().unwrap().push((line.clone(), input.len()));
            Reply::Answer(answer.clone(), f32_bytes(&numbers))
        });
        (stand_in, asked)
    }

    #[test]
    fn a_visual_ask_sends_its_second_of_crops_and_reads_25_embeddings() {
        let numbers: Vec<f32> = (0..FRAMES * EMBEDDING).map(|i| i as f32 / 100.0).collect();
        let (stand_in, asked) = stand_in(
            json!({"ok": true, "shape": [25, 128], "bytes": 12800}),
            numbers.clone(),
        );
        let crops = vec![0.5f32; FRAMES * SIDE * SIDE];
        let got = ask_visual(&stand_in.link, &crops, WAIT).unwrap();
        assert_eq!(got.numbers, numbers);
        let (asked, length) = asked.lock().unwrap()[0].clone();
        assert_eq!(asked["op"], "asd_visual");
        assert_eq!(asked["layout"], "gray_f32");
        assert_eq!(length, 4 * FRAMES * SIDE * SIDE);
    }

    #[test]
    fn an_audio_ask_sends_13_by_100_and_reads_25_embeddings() {
        let numbers = vec![0.25f32; FRAMES * EMBEDDING];
        let (stand_in, asked) = stand_in(
            json!({"ok": true, "shape": [25, 128], "bytes": 12800}),
            numbers.clone(),
        );
        let got = ask_audio(&stand_in.link, &vec![1.0; MFCC * MFCC_FRAMES], WAIT).unwrap();
        assert_eq!(got.numbers, numbers);
        let (asked, length) = asked.lock().unwrap()[0].clone();
        assert_eq!(asked["op"], "asd_audio");
        assert_eq!(length, 4 * MFCC * MFCC_FRAMES);
    }

    #[test]
    fn a_refusal_a_wrong_shape_or_no_lamp_npu_is_a_failure() {
        let (refusing, _) = stand_in(
            json!({"ok": false, "code": "unavailable", "why": "not loaded", "retry_ms": 30000}),
            vec![],
        );
        assert_eq!(
            ask_audio(&refusing.link, &vec![0.0; MFCC * MFCC_FRAMES], WAIT),
            Err(Failure::Refused("unavailable".to_owned()))
        );
        let (misshapen, _) = stand_in(
            json!({"ok": true, "shape": [24, 128], "bytes": 12288}),
            vec![0.0; 24 * 128],
        );
        assert!(matches!(
            ask_audio(&misshapen.link, &vec![0.0; MFCC * MFCC_FRAMES], WAIT),
            Err(Failure::Failed(_))
        ));
        let gone = StandIn::nobody(NpuAsd::NAME);
        assert!(matches!(
            ask_visual(&gone.link, &vec![0.0; FRAMES * SIDE * SIDE], WAIT),
            Err(Failure::Failed(_))
        ));
        assert!(matches!(
            ask_visual(&gone.link, &[0.0; 3], WAIT),
            Err(Failure::Failed(_))
        ));
    }

    #[test]
    fn a_busy_answer_is_busy_not_a_failure() {
        // pai-npu's NPU held by a look: `busy`, never against the breaker.
        let (stand_in, _) = stand_in(
            json!({"ok": false, "code": "busy", "why": "a frame is being run", "retry_ms": 10}),
            vec![],
        );
        let asked = ask_visual(&stand_in.link, &vec![0.5; FRAMES * SIDE * SIDE], WAIT);
        assert_eq!(asked, Err(Failure::Refused("busy".to_owned())));
        assert!(!asked.unwrap_err().counts());
        // One that never answers is a failure at the wait.
        let mute = StandIn::serving(NpuAsd::NAME, |_, _| Reply::Silent);
        let asked = ask_visual_gated(
            &mute.link,
            &vec![0.5; FRAMES * SIDE * SIDE],
            Duration::from_millis(100),
            &|| true,
        );
        assert!(matches!(asked, Err(Failure::Failed(_))), "{asked:?}");
    }

    #[test]
    fn an_ask_withdrawn_before_it_is_sent_sends_nothing() {
        let (stand_in, reached) = stand_in(
            json!({"ok": true, "shape": [25, 128], "bytes": 12800}),
            vec![0.25f32; FRAMES * EMBEDDING],
        );
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let go_on = || {
            asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            false
        };
        assert_eq!(
            ask_visual_gated(
                &stand_in.link,
                &vec![0.5; FRAMES * SIDE * SIDE],
                WAIT,
                &go_on
            ),
            Err(Failure::Withdrawn)
        );
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Asked to go on, the same gate lets the whole ask through.
        let got = ask_audio_gated(
            &stand_in.link,
            &vec![1.0; MFCC * MFCC_FRAMES],
            WAIT,
            &|| true,
        );
        assert_eq!(got.unwrap().numbers, vec![0.25f32; FRAMES * EMBEDDING]);
        let reached = reached.lock().unwrap();
        assert_eq!(reached.len(), 1, "the withdrawn ask never reached pai-npu");
        assert_eq!(reached[0].1, 4 * MFCC * MFCC_FRAMES);
    }
}
