//! Offline pinned-model read. Input: one {"path":"local.jpg"} per line.
//! Output is private numeric evidence; no camera, image output or live gate.
use lamp_eyes::blink_trace::{MOST_FRAME_BYTES, Models, Reader};
use serde::Deserialize;
use std::{
    fs::OpenOptions,
    io::{self, BufRead, Read},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    time::Instant,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    path: PathBuf,
}
fn run() -> Result<(), &'static str> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(3..=4).contains(&args.len()) {
        return Err("usage: blink_features DETECTOR MESH BLENDSHAPES [RUNTIME]; JSONL on stdin");
    }
    let models = Models {
        detector: args[0].clone().into(),
        mesh: args[1].clone().into(),
        blendshapes: args[2].clone().into(),
        runtime: args.get(3).cloned().map(Into::into),
    };
    let mut reader = Reader::load(&models).map_err(|_| "pinned model load failed")?;
    let input = io::stdin();
    let mut input = input.lock();
    let mut ordinal = 0;
    loop {
        let mut line = Vec::new();
        let read = (&mut input)
            .take(8193)
            .read_until(b'\n', &mut line)
            .map_err(|_| "input read failed")?;
        if read == 0 {
            break;
        }
        if read > 8192 || ordinal >= 5000 || !line.ends_with(b"\n") {
            return Err("input bound or incomplete line");
        }
        let input: Input = serde_json::from_slice(&line).map_err(|_| "invalid input record")?;
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(input.path)
            .map_err(|_| "image open failed")?;
        let meta = file.metadata().map_err(|_| "image metadata failed")?;
        if !meta.is_file() || meta.len() > MOST_FRAME_BYTES as u64 {
            return Err("image is not a bounded regular file");
        }
        let mut jpeg = Vec::new();
        file.take(MOST_FRAME_BYTES as u64 + 1)
            .read_to_end(&mut jpeg)
            .map_err(|_| "image read failed")?;
        if jpeg.len() > MOST_FRAME_BYTES {
            return Err("image grew past bound");
        }
        let began = Instant::now();
        let features = reader.read(&jpeg);
        println!(
            "{}",
            serde_json::json!({"schema":"lamp-blink-features/1", "ordinal":ordinal,
            "elapsed_us":began.elapsed().as_micros(), "features":features})
        );
        ordinal += 1;
    }
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
