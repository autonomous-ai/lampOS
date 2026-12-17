//! Light-ASD's two encoders on pai-npu's faces socket (#9157; the contract,
//! lamp-vision-evals `data/attention-climb-20261208/ASD-CONTRACT.md` §1):
//! `asd_visual` takes one second of a face's crops, 25 frames of 112 x 112
//! grey, already normalised as Light-ASD's visual front end does
//! ([`crate::asd::normalise`]); `asd_audio` takes the same second's 100
//! MFCC frames, cepstrum-major (13 x 100). Each answers 25 x 128 little-endian
//! f32: one embedding a video frame. The ask and its framing are `print`'s
//! (one JSON line and the raw bytes each way, [`super::exchange`]); the
//! answer is `{"ok":true,"shape":[25,128],"bytes":12800}` and the numbers.
//! Errors are `print`'s too, and count toward their own breaker in
//! [`crate::asd`].

use super::{Failure, exchange_gated};
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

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
    socket: &Path,
    line: &Value,
    input: &[f32],
    wait: Duration,
    go_on: &dyn Fn() -> bool,
) -> Result<Embeddings, Failure> {
    let began = Instant::now();
    // The ask's bytes are built first, so `go_on` is the last thing asked
    // before the first byte is written.
    let bytes = f32_bytes(input);
    let (answer, bytes) = exchange_gated(socket, line, &bytes, wait, go_on)?;
    let numbers = embeddings_of(&answer, &bytes).map_err(Failure::Failed)?;
    Ok(Embeddings {
        numbers,
        took: began.elapsed(),
    })
}

/// Asks the socket for one second of one face's crops' embeddings:
/// `crops`, 25 x 112 x 112 normalised values.
pub fn ask_visual(socket: &Path, crops: &[f32], wait: Duration) -> Result<Embeddings, Failure> {
    ask_visual_gated(socket, crops, wait, &|| true)
}

/// [`ask_visual`], `go_on` asked just before the first byte is written:
/// `false` sends nothing ([`Failure::Withdrawn`]).
pub fn ask_visual_gated(
    socket: &Path,
    crops: &[f32],
    wait: Duration,
    go_on: &dyn Fn() -> bool,
) -> Result<Embeddings, Failure> {
    if crops.len() != FRAMES * SIDE * SIDE {
        return Err(Failure::Failed(format!("{} crop values", crops.len())));
    }
    ask(socket, &visual_ask_line(), crops, wait, go_on)
}

/// Asks the socket for one second of sound's embeddings: `mfcc`, 13 x 100,
/// cepstrum-major.
pub fn ask_audio(socket: &Path, mfcc: &[f32], wait: Duration) -> Result<Embeddings, Failure> {
    ask_audio_gated(socket, mfcc, wait, &|| true)
}

/// [`ask_audio`], `go_on` asked just before the first byte is written.
pub fn ask_audio_gated(
    socket: &Path,
    mfcc: &[f32],
    wait: Duration,
    go_on: &dyn Fn() -> bool,
) -> Result<Embeddings, Failure> {
    if mfcc.len() != MFCC * MFCC_FRAMES {
        return Err(Failure::Failed(format!("{} MFCC values", mfcc.len())));
    }
    ask(socket, &audio_ask_line(), mfcc, wait, go_on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        os::unix::net::UnixListener,
        path::PathBuf,
        thread::JoinHandle,
    };

    /// A fresh private folder for one test's socket.
    fn folder() -> PathBuf {
        // A count beside the time: tests in parallel can read the same
        // clock (macOS gives microseconds) and bind one socket.
        static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ea{}-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, std::sync::atomic::Ordering::SeqCst),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_micros()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A stand-in pai-npu: answers one ask with `answer` and `numbers`,
    /// and gives back what it was asked.
    fn stand_in(
        answer: Value,
        numbers: Vec<f32>,
    ) -> (PathBuf, JoinHandle<(Value, usize)>, PathBuf) {
        let folder = folder();
        let socket = folder.join("faces.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let asked: Value = serde_json::from_str(line.trim_end()).unwrap();
            let mut input = vec![0u8; asked["bytes"].as_u64().unwrap() as usize];
            reader.read_exact(&mut input).unwrap();
            let mut writer = &stream;
            writeln!(writer, "{answer}").unwrap();
            writer.write_all(&f32_bytes(&numbers)).unwrap();
            (asked, input.len())
        });
        (socket, handle, folder)
    }

    #[test]
    fn a_visual_ask_sends_its_second_of_crops_and_reads_25_embeddings() {
        let numbers: Vec<f32> = (0..FRAMES * EMBEDDING).map(|i| i as f32 / 100.0).collect();
        let (socket, handle, _folder) = stand_in(
            json!({"ok": true, "shape": [25, 128], "bytes": 12800}),
            numbers.clone(),
        );
        let crops = vec![0.5f32; FRAMES * SIDE * SIDE];
        let got = ask_visual(&socket, &crops, WAIT).unwrap();
        assert_eq!(got.numbers, numbers);
        let (asked, length) = handle.join().unwrap();
        assert_eq!(asked["op"], "asd_visual");
        assert_eq!(asked["layout"], "gray_f32");
        assert_eq!(length, 4 * FRAMES * SIDE * SIDE);
    }

    #[test]
    fn an_audio_ask_sends_13_by_100_and_reads_25_embeddings() {
        let numbers = vec![0.25f32; FRAMES * EMBEDDING];
        let (socket, handle, _folder) = stand_in(
            json!({"ok": true, "shape": [25, 128], "bytes": 12800}),
            numbers.clone(),
        );
        let got = ask_audio(&socket, &vec![1.0; MFCC * MFCC_FRAMES], WAIT).unwrap();
        assert_eq!(got.numbers, numbers);
        let (asked, length) = handle.join().unwrap();
        assert_eq!(asked["op"], "asd_audio");
        assert_eq!(length, 4 * MFCC * MFCC_FRAMES);
    }

    #[test]
    fn a_refusal_a_wrong_shape_or_no_socket_is_a_failure() {
        let (socket, handle, _folder) = stand_in(
            json!({"ok": false, "code": "unavailable", "why": "not loaded", "retry_ms": 30000}),
            vec![],
        );
        assert_eq!(
            ask_audio(&socket, &vec![0.0; MFCC * MFCC_FRAMES], WAIT),
            Err(Failure::Refused("unavailable".to_owned()))
        );
        handle.join().unwrap();
        let (socket, handle, _folder) = stand_in(
            json!({"ok": true, "shape": [24, 128], "bytes": 12288}),
            vec![0.0; 24 * 128],
        );
        assert!(matches!(
            ask_audio(&socket, &vec![0.0; MFCC * MFCC_FRAMES], WAIT),
            Err(Failure::Failed(_))
        ));
        handle.join().unwrap();
        let gone = folder();
        assert!(matches!(
            ask_visual(
                &gone.join("faces.sock"),
                &vec![0.0; FRAMES * SIDE * SIDE],
                WAIT
            ),
            Err(Failure::Failed(_))
        ));
        assert!(matches!(
            ask_visual(&gone.join("faces.sock"), &[0.0; 3], WAIT),
            Err(Failure::Failed(_))
        ));
    }

    #[test]
    fn a_busy_answered_before_the_crops_are_read_is_busy_not_a_failure() {
        // pai-npu with three of Light-ASD's asks already waiting answers
        // `busy` from the line alone and closes, the 1.25 MB of crops unread:
        // the write fails, and the answer is still read, so the ask is `busy`
        // (never against the breaker), not a failure.
        let folder = folder();
        let socket = folder.join("faces.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let mut writer = &stream;
            writeln!(
                writer,
                "{}",
                json!({"ok": false, "code": "busy", "why": "3 of Light-ASD's asks already wait", "retry_ms": 100})
            )
            .unwrap();
        });
        let asked = ask_visual(&socket, &vec![0.5; FRAMES * SIDE * SIDE], WAIT);
        handle.join().unwrap();
        assert_eq!(asked, Err(Failure::Refused("busy".to_owned())));
        assert!(!asked.unwrap_err().counts());
        // A peer that closes with no answer at all is still a failure.
        let mute = folder.join("mute.sock");
        let listener = UnixListener::bind(&mute).unwrap();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
        });
        let asked = ask_visual(&mute, &vec![0.5; FRAMES * SIDE * SIDE], WAIT);
        handle.join().unwrap();
        assert!(matches!(asked, Err(Failure::Failed(_))), "{asked:?}");
    }

    #[test]
    fn an_ask_withdrawn_after_connecting_writes_not_one_byte() {
        let folder = folder();
        let socket = folder.join("faces.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        // The stand-in reads to the end and counts what reached it.
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut got = Vec::new();
            stream.read_to_end(&mut got).unwrap();
            got.len()
        });
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let go_on = || {
            asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            false
        };
        assert_eq!(
            ask_visual_gated(&socket, &vec![0.5; FRAMES * SIDE * SIDE], WAIT, &go_on),
            Err(Failure::Withdrawn)
        );
        assert_eq!(handle.join().unwrap(), 0, "no line and no crops were sent");
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Asked to go on, the same gate lets the whole ask through.
        let numbers = vec![0.25f32; FRAMES * EMBEDDING];
        let (socket, handle, _folder) = stand_in(
            json!({"ok": true, "shape": [25, 128], "bytes": 12800}),
            numbers.clone(),
        );
        let got = ask_audio_gated(&socket, &vec![1.0; MFCC * MFCC_FRAMES], WAIT, &|| true);
        assert_eq!(got.unwrap().numbers, numbers);
        assert_eq!(handle.join().unwrap().1, 4 * MFCC * MFCC_FRAMES);
    }
}
