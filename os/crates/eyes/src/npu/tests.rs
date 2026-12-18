//! `PAI_EYES_NPU` with stand-ins for the NPU: the switch, the socket's
//! contract as pai-npu's `faces` speaks it, the decode (the same as the
//! CPU's), the shadow agreement's sums, the fallback and a private lamp.
use super::*;
use std::{
    os::unix::net::UnixListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

/// Twelve outputs as the ONNX model gives them (`(cell, c)`), all zero.
fn nothing() -> Vec<Vec<f32>> {
    CHANNELS
        .iter()
        .enumerate()
        .map(|(index, channels)| {
            let stride = STRIDES[index % 3];
            vec![0.0; (WIDTH / stride) * (HEIGHT / stride) * channels]
        })
        .collect()
}

/// One detection at a cell of a level, in values int16 fixed point keeps
/// exactly (fl 15 for the scores, 12 for the box and marks).
fn put(outputs: &mut [Vec<f32>], level: usize, column: usize, row: usize, score: f32, size: f32) {
    let cell = row * (WIDTH / STRIDES[level]) + column;
    outputs[level][cell] = score;
    outputs[3 + level][cell] = score;
    outputs[6 + level][cell * 4..cell * 4 + 4].copy_from_slice(&[0.5, 0.5, size, size]);
    outputs[9 + level][cell * 10..cell * 10 + 10].copy_from_slice(&[
        0.25, 0.375, 0.75, 0.375, 0.5, 0.625, 0.3125, 0.875, 0.6875, 0.875,
    ]);
}

/// The ONNX order's outputs as pai-npu sends the int16 model's: each
/// `[1, C, H, W]`, its channels apart, int16 fixed point; the tensors'
/// descriptions and their bytes.
fn as_npu_sends(outputs: &[Vec<f32>]) -> (Vec<Value>, Vec<u8>) {
    let mut described = Vec::new();
    let mut bytes = Vec::new();
    for (index, cell_major) in outputs.iter().enumerate() {
        let stride = STRIDES[index % 3];
        let (channels, rows, columns) = (CHANNELS[index], HEIGHT / stride, WIDTH / stride);
        let cells = rows * columns;
        let fl = if index < 6 { 15 } else { 12 };
        for channel in 0..channels {
            for cell in 0..cells {
                let real = cell_major[cell * channels + channel];
                let q = (real * 2f32.powi(fl)).round().clamp(-32768.0, 32767.0) as i16;
                bytes.extend_from_slice(&q.to_le_bytes());
            }
        }
        described.push(
            json!({"dims": [1, channels, rows, columns], "format": "i16", "quant": {"dfp": fl}}),
        );
    }
    (described, bytes)
}

fn one_face() -> Vec<Vec<f32>> {
    let mut outputs = nothing();
    // Stride 16, column 10, row 5: 0.75 and every box and mark value are
    // kept exactly by int16 fixed point at fl 15 and 12.
    put(&mut outputs, 1, 10, 5, 0.75, 2.0);
    outputs
}

fn picture() -> Picture {
    let rgb: Vec<u8> = (0..320 * 240 * 3)
        .map(|index| (index % 253) as u8)
        .collect();
    Picture::from_rgb(&rgb, 320, 240).unwrap()
}

#[test]
fn the_switch_is_off_unless_shadow_or_on_exactly() {
    assert_eq!(Mode::parse(None), Ok(Mode::Off));
    assert_eq!(Mode::parse(Some("")), Ok(Mode::Off));
    assert_eq!(Mode::parse(Some("off")), Ok(Mode::Off));
    assert_eq!(Mode::parse(Some("shadow")), Ok(Mode::Shadow));
    assert_eq!(Mode::parse(Some("on")), Ok(Mode::On));
    assert!(Mode::parse(Some("ON")).is_err());
    assert!(Mode::parse(Some("1")).is_err());
}

#[test]
fn off_never_asks_the_npu_and_the_look_is_the_cpus() {
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    let mut npu = Npu::new(
        Mode::Off,
        Box::new(move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
            Err(Failure::Failed("never".to_owned()))
        }),
        Instant::now(),
    );
    let cpu = faces::decode(&one_face(), LEAST_SCORE).unwrap();
    let found: Result<Vec<Face>, ()> = npu.find(&picture(), |_| Ok(cpu.clone()));
    assert_eq!(found, Ok(cpu));
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    assert_eq!(npu.agreement, Agreement::default());
    assert_eq!(npu.report(Instant::now() + REPORT_EVERY), None);
}

#[test]
fn the_npus_tensors_decode_exactly_as_the_cpus_outputs_do() {
    let outputs = one_face();
    let (described, bytes) = as_npu_sends(&outputs);
    let read = outputs_of(&described, &bytes).unwrap();
    assert_eq!(
        read, outputs,
        "the reorder and the fixed point give back the ONNX order"
    );
    let npu = faces::decode(&read, LEAST_SCORE).unwrap();
    let cpu = faces::decode(&outputs, LEAST_SCORE).unwrap();
    assert_eq!(npu, cpu);
    assert_eq!(npu.len(), 1);
    assert_eq!(npu[0].score, 0.75);
}

#[test]
fn affine_bytes_read_through_their_scale_and_zero() {
    let described = json!({"format": "u8", "quant": {"affine": {"scale": 0.5, "zero": 100}}});
    assert_eq!(
        dequantise(&described, &[100, 102, 0]).unwrap(),
        [0.0, 1.0, -50.0]
    );
    let described = json!({"format": "i16", "quant": {"dfp": 13}});
    assert_eq!(
        dequantise(&described, &8192i16.to_le_bytes()).unwrap(),
        [1.0]
    );
    assert!(dequantise(&json!({"format": "f64", "quant": null}), &[0; 8]).is_err());
}

#[test]
fn tensors_of_another_shape_or_size_are_refused() {
    let (mut described, bytes) = as_npu_sends(&one_face());
    assert!(outputs_of(&described[..11], &bytes).is_err());
    assert!(outputs_of(&described, &bytes[..bytes.len() - 2]).is_err());
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(outputs_of(&described, &longer).is_err());
    described[6]["dims"] = json!([1, 4, 40, 32]);
    assert!(outputs_of(&described, &bytes).is_err());
}

/// A stand-in for pai-npu's `faces` socket: checks each ask as the real
/// one does and answers with `answer`; the frames it was sent.
fn stand_in(
    dir: &Path,
    answer: impl Fn() -> (Value, Vec<u8>) + Send + 'static,
) -> (PathBuf, Arc<Mutex<Vec<Vec<u8>>>>) {
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let frames = Arc::new(Mutex::new(Vec::new()));
    let kept = frames.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let asked: Value = serde_json::from_str(line.trim_end()).unwrap();
            assert_eq!(asked, ask_line());
            assert_eq!(
                asked,
                json!({"op": "faces", "width": 320, "height": 256, "layout": "bgr_planar", "bytes": 245_760})
            );
            let mut frame = vec![0u8; 245_760];
            reader.read_exact(&mut frame).unwrap();
            kept.lock().unwrap().push(frame);
            let (line, bytes) = answer();
            let mut writer = &stream;
            writeln!(writer, "{line}").unwrap();
            writer.write_all(&bytes).unwrap();
        }
    });
    (socket, frames)
}

#[test]
fn the_faces_line_says_when_the_next_look_is_due_only_when_told() {
    // `next_ms` (legacy scheduling, #9157): a field the line had not,
    // which any pai-npu reads past (`check_ask` names the fields it
    // checks); unsaid, the line is exactly as before.
    assert_eq!(ask_line_next(None), ask_line());
    let mut said = ask_line_next(Some(240));
    assert_eq!(said[NEXT_MS], 240);
    assert_eq!(said[SHARES], true);
    said.as_object_mut().unwrap().remove(NEXT_MS);
    said.as_object_mut().unwrap().remove(SHARES);
    assert_eq!(said, ask_line());
    // Through the socket: the line as it is read.
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let lines = Arc::new(Mutex::new(Vec::new()));
    let kept = lines.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut frame = vec![0u8; 245_760];
            reader.read_exact(&mut frame).unwrap();
            kept.lock()
                .unwrap()
                .push(serde_json::from_str::<Value>(line.trim_end()).unwrap());
            let (tensors, bytes) = as_npu_sends(&nothing());
            let mut writer = &stream;
            writeln!(
                writer,
                "{}",
                json!({"ok": true, "op": "faces", "model": "b51681db39c6", "ms": {"input": 0.2, "npu": 1.8}, "tensors": tensors, "bytes": bytes.len()})
            )
            .unwrap();
            writer.write_all(&bytes).unwrap();
        }
    });
    let picture = picture();
    assert!(ask_next(&socket, &picture, Duration::from_secs(5), Some(240)).is_ok());
    assert!(ask(&socket, &picture, Duration::from_secs(5)).is_ok());
    let lines = lines.lock().unwrap();
    assert_eq!(lines[0], ask_line_next(Some(240)));
    assert_eq!(lines[1], ask_line());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_next_look_is_due_where_the_loop_said_and_no_look_comes_before_it() {
    let next = NextLook::default();
    let t0 = Instant::now();
    // None said yet: a look may come, and the line says nothing.
    assert!(next.reached(t0));
    assert_eq!(next.next_ms(t0), None);
    next.looking(t0, Duration::from_millis(500));
    // Said 5 ms into the look: due 495 ms after the ask.
    assert_eq!(next.next_ms(t0 + Duration::from_millis(5)), Some(495));
    // pai-npu without looks first: the loop is as without `,asd`.
    assert!(next.reached(t0 + Duration::from_millis(250)));
    // With it: a quicker cadence after this look (a face moved at 250 ms)
    // waits for the due said; past it, 0.
    next.answered(true);
    assert!(!next.reached(t0 + Duration::from_millis(250)));
    assert!(!next.reached(t0 + Duration::from_millis(499)));
    assert!(next.reached(t0 + Duration::from_millis(500)));
    assert_eq!(next.next_ms(t0 + Duration::from_millis(600)), Some(0));
    // The asker's copy is the loop's.
    let asker = next.clone();
    next.looking(t0 + Duration::from_millis(500), Duration::from_millis(250));
    assert_eq!(asker.next_ms(t0 + Duration::from_millis(500)), Some(250));
    asker.answered(false);
    assert!(next.reached(t0 + Duration::from_millis(501)));
    // Without `,asd` there is none, and the look loop is as before.
    let npu = Npu::new(Mode::On, Box::new(|_| unreachable!()), t0);
    assert!(npu.next_look.is_none());
}

#[test]
fn look_waits_stands_aside_only_while_lamp_npu_says_looks_first() {
    // Not asked: never; asked, without `,asd` or before an answer: as asked.
    assert!(!asd_look_waits(false, None));
    assert!(asd_look_waits(true, None));
    let next = NextLook::default();
    assert!(asd_look_waits(true, Some(&next)));
    // pai-npu says looks first: it holds Light-ASD for the look, so the
    // look no longer waits for Light-ASD.
    next.answered(true);
    assert!(next.kept());
    assert!(!asd_look_waits(true, Some(&next)));
    assert!(!asd_look_waits(false, Some(&next)));
    // It stops saying so (looks first off, or a pai-npu without it): as asked.
    next.answered(false);
    assert!(asd_look_waits(true, Some(&next)));
}

#[test]
fn the_look_loop_keeps_the_due_only_with_asd_and_while_lamp_npu_says_looks_first() {
    let t0 = Instant::now();
    let ms = Duration::from_millis;
    // The loop's gate: always without `,asd`.
    assert!(may_look(None, t0));
    let next = NextLook::default();
    next.looking(t0, ms(500));
    assert!(may_look(Some(&next), t0 + ms(100)));
    next.answered(true);
    assert!(!may_look(Some(&next), t0 + ms(100)));
    assert!(may_look(Some(&next), t0 + ms(500)));
    // A slower look must not delay tracking when a person arrives.
    assert_eq!(next_due_in(ms(250), ms(250)), ms(250));
    assert_eq!(next_due_in(ms(600), ms(250)), ms(250));
    // Through the socket: the asker says the due, and keeps it as the
    // answer says.
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let lines = Arc::new(Mutex::new(Vec::new()));
    let kept = lines.clone();
    let says = Arc::new(Mutex::new(true));
    let saying = says.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut frame = vec![0u8; 245_760];
            reader.read_exact(&mut frame).unwrap();
            kept.lock()
                .unwrap()
                .push(serde_json::from_str::<Value>(line.trim_end()).unwrap());
            let (tensors, bytes) = as_npu_sends(&nothing());
            let mut answer = json!({"ok": true, "op": "faces", "model": "b51681db39c6", "ms": {"input": 0.2, "npu": 1.8}, "tensors": tensors, "bytes": bytes.len()});
            if *saying.lock().unwrap() {
                answer[LOOKS_FIRST] = json!(true);
                // A share: the next look no sooner than 520 ms on.
                answer[NEXT_AFTER_MS] = json!(520);
            }
            let mut writer = &stream;
            writeln!(writer, "{answer}").unwrap();
            writer.write_all(&bytes).unwrap();
        }
    });
    let next = NextLook::default();
    let mut asker = faces_asker(socket, Some(next.clone()), None, WAIT);
    let picture = picture();
    let now = Instant::now();
    next.looking(now, ms(250));
    assert!(asker(&picture).is_ok());
    // The share puts the next look past its 250 ms, 520 ms after the
    // answer.
    let answered = Instant::now();
    assert!(!next.reached(now + ms(300)));
    assert!(!next.reached(answered + ms(500)));
    assert!(next.reached(answered + ms(530)));
    *says.lock().unwrap() = false;
    assert!(asker(&picture).is_ok());
    assert!(next.reached(Instant::now()));
    let lines = lines.lock().unwrap();
    let said = lines[0][NEXT_MS].as_u64().unwrap();
    assert!((150..=250).contains(&said), "{said}");
    assert_eq!(lines[0][SHARES], true);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_socket_takes_the_pictures_planes_as_bytes_and_its_answer_is_decoded() {
    let dir = tempfile_dir();
    let (socket, frames) = stand_in(&dir, || {
        let (tensors, bytes) = as_npu_sends(&one_face());
        (
            json!({"ok": true, "op": "faces", "model": "b51681db39c6", "ms": {"input": 0.2, "npu": 1.8}, "tensors": tensors, "bytes": bytes.len()}),
            bytes,
        )
    });
    let picture = picture();
    let answer = ask(&socket, &picture, Duration::from_secs(5)).unwrap();
    assert_eq!(
        answer.faces,
        faces::decode(&one_face(), LEAST_SCORE).unwrap()
    );
    let sent = frames.lock().unwrap();
    assert_eq!(sent.len(), 1);
    // Blue, green, red planes, the frame's rows then 16 black ones.
    assert_eq!(sent[0], frame_bytes(&picture));
    let plane = 320 * 256;
    assert_eq!(sent[0][0], picture.planes[0] as u8);
    assert_eq!(sent[0][2 * plane + 5], picture.planes[2 * plane + 5] as u8);
    assert!(sent[0][240 * 320..plane].iter().all(|value| *value == 0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_refusal_a_missing_socket_and_a_silent_one_each_fail_the_ask() {
    let dir = tempfile_dir();
    let (socket, _) = stand_in(&dir, || {
        (
            json!({"ok": false, "code": "private", "why": "the lamp is private"}),
            Vec::new(),
        )
    });
    assert_eq!(
        ask(&socket, &picture(), Duration::from_secs(5)),
        Err(Failure::Refused("private".to_owned()))
    );
    assert!(matches!(
        ask(&dir.join("none.sock"), &picture(), Duration::from_secs(5)),
        Err(Failure::Failed(_))
    ));
    // A socket that reads the ask and never answers: let go at the wait.
    let silent = dir.join("silent.sock");
    let listener = UnixListener::bind(&silent).unwrap();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut sink = vec![0u8; 300_000];
            let _ = stream.read(&mut sink);
            held.push(stream);
        }
    });
    let began = Instant::now();
    assert!(matches!(
        ask(&silent, &picture(), Duration::from_millis(150)),
        Err(Failure::Failed(_))
    ));
    assert!(began.elapsed() < Duration::from_secs(2));
    let _ = std::fs::remove_dir_all(&dir);
}

fn face(x: f32, y: f32, size: f32, score: f32) -> Face {
    Face {
        score,
        x,
        y,
        width: size,
        height: size,
        marks: std::array::from_fn(|k| (x + 10.0 + k as f32, y + 20.0 + k as f32)),
    }
}

#[test]
fn the_shadow_agreement_sums_pairs_misses_extras_iou_and_drift() {
    let mut agreement = Agreement::default();
    // Look 1: the same face, one pixel to the right; a face the NPU missed;
    // one only the NPU found.
    let cpu = [face(100.0, 50.0, 40.0, 0.9), face(10.0, 10.0, 30.0, 0.8)];
    let npu = [face(101.0, 50.0, 40.0, 0.9), face(250.0, 150.0, 30.0, 0.7)];
    agreement.compare(&cpu, &npu);
    // Look 2: nobody, both agree.
    agreement.compare(&[], &[]);
    assert_eq!(
        (
            agreement.looks,
            agreement.cpu_faces,
            agreement.npu_faces,
            agreement.found,
            agreement.missed,
            agreement.extra
        ),
        (2, 2, 2, 1, 1, 1)
    );
    // 39 x 40 shared of 40 x 40 twice less it: 1560 / 1640.
    let iou = 1560.0 / 1640.0;
    assert!((agreement.iou_sum - iou).abs() < 1e-6);
    assert!((agreement.iou_min.unwrap() - iou as f32).abs() < 1e-6);
    // Every mark one pixel off.
    assert_eq!(agreement.drift_marks, 5);
    assert!((agreement.drift_sum - 5.0).abs() < 1e-6);
    assert!((agreement.drift_max - 1.0).abs() < 1e-6);
    // Two boxes under half overlapping are not one face.
    assert!(pairs(&[face(0.0, 0.0, 40.0, 0.9)], &[face(25.0, 0.0, 40.0, 0.9)]).is_empty());
    let line = agreement.line(Mode::Shadow);
    assert!(
        line.contains("2 looks compared, faces CPU 2 NPU 2, both 1, missed by the NPU 1, extra 1"),
        "{line}"
    );
    assert!(line.contains("IoU mean 0.951 min 0.951"), "{line}");
    assert!(
        line.contains("landmark drift mean 1.00 max 1.00 px"),
        "{line}"
    );
}

#[test]
fn the_times_p50_and_p95_are_by_nearest_rank() {
    let times: Vec<Duration> = (1..=20).map(Duration::from_millis).collect();
    assert_eq!(percentile(&times, 0.5), Some(10.0));
    assert_eq!(percentile(&times, 0.95), Some(19.0));
    assert_eq!(percentile(&[], 0.5), None);
    assert_eq!(percentile(&[Duration::from_millis(3)], 0.95), Some(3.0));
}

#[test]
fn shadow_keeps_the_cpus_faces_and_reports_every_ten_seconds() {
    let start = Instant::now();
    let npu_faces = vec![face(101.0, 50.0, 40.0, 0.9)];
    let answered = npu_faces.clone();
    let mut npu = Npu::new(
        Mode::Shadow,
        Box::new(move |_| {
            Ok(Answer {
                faces: answered.clone(),
                took: Duration::from_millis(3),
            })
        }),
        start,
    );
    let cpu = vec![face(100.0, 50.0, 40.0, 0.9)];
    let found: Result<Vec<Face>, ()> = npu.find(&picture(), |_| Ok(cpu.clone()));
    assert_eq!(found, Ok(cpu));
    assert_eq!((npu.agreement.looks, npu.agreement.found), (1, 1));
    assert_eq!(npu.report(start + Duration::from_secs(9)), None);
    let line = npu.report(start + REPORT_EVERY).unwrap();
    assert!(
        line.starts_with("PAI_EYES_NPU=shadow, last 10 s: 1 looks compared"),
        "{line}"
    );
    assert!(line.contains("NPU p50 3.0 p95 3.0 ms"), "{line}");
    // The counts begin again; a quiet 10 s says nothing.
    assert_eq!(npu.agreement, Agreement::default());
    assert_eq!(npu.report(start + REPORT_EVERY * 2), None);
}

#[test]
fn on_uses_the_npus_faces_and_falls_back_to_the_cpu_on_any_failure() {
    let start = Instant::now();
    let replies = Arc::new(Mutex::new(vec![
        Err(Failure::Failed("socket gone".to_owned())),
        Err(Failure::Refused("busy".to_owned())),
        Ok(Answer {
            faces: vec![face(101.0, 50.0, 40.0, 0.9)],
            took: Duration::from_millis(2),
        }),
    ]));
    let next = replies.clone();
    let mut npu = Npu::new(
        Mode::On,
        Box::new(move |_| next.lock().unwrap().pop().unwrap()),
        start,
    );
    let cpu = vec![face(100.0, 50.0, 40.0, 0.9)];
    let cpu_runs = AtomicUsize::new(0);
    let mut look = || -> Result<Vec<Face>, ()> {
        npu.find(&picture(), |_| {
            cpu_runs.fetch_add(1, Ordering::SeqCst);
            Ok(cpu.clone())
        })
    };
    assert_eq!(look().unwrap()[0].x, 101.0, "the NPU's");
    assert_eq!(
        cpu_runs.load(Ordering::SeqCst),
        0,
        "no CPU run when the NPU answers"
    );
    assert_eq!(look().unwrap()[0].x, 100.0, "busy: the CPU's");
    assert_eq!(look().unwrap()[0].x, 100.0, "no socket: the CPU's");
    assert_eq!(cpu_runs.load(Ordering::SeqCst), 2);
    assert_eq!((npu.agreement.npu_looks, npu.agreement.fallbacks), (1, 2));
    let line = npu.report(start + REPORT_EVERY).unwrap();
    assert!(
        line.contains("1 looks by the NPU, 2 fell back to the CPU (NPU failed: busy 1, failed 1)"),
        "{line}"
    );
}

#[test]
fn a_private_lamp_gives_no_npu_faces_and_the_look_is_the_cpus() {
    // The camera closes while private, so no look is made; one under way
    // as the lamp turns private gets pai-npu's refusal.
    let mut on = Npu::new(
        Mode::On,
        Box::new(|_| Err(Failure::Refused("private".to_owned()))),
        Instant::now(),
    );
    let cpu = vec![face(100.0, 50.0, 40.0, 0.9)];
    let found: Result<Vec<Face>, ()> = on.find(&picture(), |_| Ok(cpu.clone()));
    assert_eq!(found, Ok(cpu.clone()));
    assert_eq!(on.agreement.failures.get("private"), Some(&1));
    let mut shadow = Npu::new(
        Mode::Shadow,
        Box::new(|_| Err(Failure::Refused("private".to_owned()))),
        Instant::now(),
    );
    let found: Result<Vec<Face>, ()> = shadow.find(&picture(), |_| Ok(cpu.clone()));
    assert_eq!(found, Ok(cpu));
    assert_eq!(shadow.agreement.looks, 0, "nothing compared");
    assert_eq!(shadow.agreement.failures.get("private"), Some(&1));
}

/// A fresh private folder for one test's sockets.
fn tempfile_dir() -> PathBuf {
    // A count beside the time: tests in parallel can read the same clock
    // (macOS gives microseconds), and two stand-ins at one socket answer
    // each other's asks. Short, as a socket's path is at most 103 bytes on
    // macOS and its TMPDIR is long already.
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "en{}-{}-{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::SeqCst),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_micros()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_switch_takes_mesh_only_after_shadow_or_on() {
    let parse = |value: Option<&str>| Switch::parse(value);
    let off = Switch::OFF;
    assert_eq!(parse(None), Ok(off));
    assert_eq!(parse(Some("off")), Ok(off));
    assert_eq!(
        parse(Some("shadow")),
        Ok(Switch {
            mode: Mode::Shadow,
            mesh: false,
            print: None,
            asd: false,
            gaze: false,
            expression: false,
            activity: false,
        })
    );
    assert_eq!(
        parse(Some("shadow,mesh")),
        Ok(Switch {
            mode: Mode::Shadow,
            mesh: true,
            print: None,
            asd: false,
            gaze: false,
            expression: false,
            activity: false,
        })
    );
    assert_eq!(
        parse(Some("on,mesh")),
        Ok(Switch {
            mode: Mode::On,
            mesh: true,
            print: None,
            asd: false,
            gaze: false,
            expression: false,
            activity: false,
        })
    );
    for refused in [
        "mesh",
        "off,mesh",
        "on,mesh,mesh",
        "on,MESH",
        "on,",
        "shadow,faces",
        "asd",
        "off,asd",
        "on,asd,asd",
    ] {
        assert!(parse(Some(refused)).is_err(), "{refused}");
    }
}

#[test]
fn the_switch_takes_asd_once_in_any_place_after_shadow_or_on() {
    let on = Switch::parse(Some("on,mesh,print,asd")).unwrap();
    assert!(on.asd && on.mesh && on.print == Some(Mode::On));
    let first = Switch::parse(Some("on,asd,mesh")).unwrap();
    assert!(first.asd && first.mesh && first.print.is_none());
    assert!(!Switch::parse(Some("on,mesh,print")).unwrap().asd);
    assert!(Switch::parse(Some("shadow,asd")).unwrap().asd);
}

/// 478 points' x, y and z, the lips 13 and 14 `gap` apart, the face from
/// 10 to 152 100 px tall: a `mouth_open` of `gap / 100`.
fn landmarks(gap: f32, shift: f32) -> Vec<f32> {
    let mut points = vec![0.0f32; 478 * 3];
    for (index, point) in points.chunks_exact_mut(3).enumerate() {
        point[0] = 50.0 + (index % 40) as f32 + shift;
        point[1] = 60.0 + (index / 40) as f32;
    }
    let mut set = |at: usize, x: f32, y: f32| {
        points[at * 3] = x + shift;
        points[at * 3 + 1] = y;
    };
    set(10, 128.0, 40.0);
    set(152, 128.0, 140.0);
    set(13, 128.0, 110.0);
    set(14, 128.0, 110.0 + gap);
    points
}

fn crop() -> Vec<f32> {
    (0..256 * 256 * 3)
        .map(|index| (index % 256) as f32 / 255.0)
        .collect()
}

#[test]
fn a_face_under_the_eye_floor_stays_on_the_cpus_mesh_counted() {
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    let mut npu = Npu::new(Mode::On, Box::new(|_| unreachable!()), Instant::now()).with_mesh(
        Box::new(move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(MeshAnswer {
                landmarks: landmarks(9.0, 0.0),
                took: Duration::from_millis(5),
            })
        }),
    );
    let cpu = landmarks(2.0, 0.0);
    let small: Result<Vec<f32>, ()> =
        npu.mesh_landmarks(MESH_LEAST_EYES_PX - 0.1, crop(), |_| Ok(cpu.clone()));
    assert_eq!(small, Ok(cpu.clone()));
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    assert_eq!(npu.mesh_agreement.gated, 1);
    // At the floor, the NPU's.
    let at: Result<Vec<f32>, ()> =
        npu.mesh_landmarks(MESH_LEAST_EYES_PX, crop(), |_| Ok(cpu.clone()));
    assert_eq!(at, Ok(landmarks(9.0, 0.0)));
    assert_eq!(
        (asked.load(Ordering::SeqCst), npu.mesh_agreement.npu_faces),
        (1, 1)
    );
    assert_eq!(MESH_LEAST_EYES_PX, 12.0);
}

#[test]
fn with_the_small_skip_a_face_under_the_eye_floor_is_not_meshed_and_is_counted() {
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    let start = Instant::now();
    let mut npu = Npu::new(Mode::On, Box::new(|_| unreachable!()), start)
        .with_mesh(Box::new(move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(MeshAnswer {
                landmarks: landmarks(9.0, 0.0),
                took: Duration::from_millis(5),
            })
        }))
        .skipping_small(true);
    // Under the floor, or no distance: not meshed, neither path asked.
    assert!(npu.skips_mesh(MESH_LEAST_EYES_PX - 0.1, 1.0));
    assert!(npu.skips_mesh(f32::NAN, 1.0));
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    // From the floor up: meshed by the NPU as before.
    assert!(!npu.skips_mesh(MESH_LEAST_EYES_PX, 1.0));
    let at: Result<Vec<f32>, ()> =
        npu.mesh_landmarks(MESH_LEAST_EYES_PX, crop(), |_| Ok(landmarks(2.0, 0.0)));
    assert_eq!(at, Ok(landmarks(9.0, 0.0)));
    assert_eq!(
        (npu.mesh_agreement.skipped, npu.mesh_agreement.gated),
        (2, 0)
    );
    // The minute's line keeps its words, and says the faces left unmeshed.
    let line = npu.mesh_report(start + MESH_REPORT_EVERY).unwrap();
    assert!(line.contains("1 faces meshed by the NPU"), "{line}");
    assert!(
        line.contains("0 faces under MESH_LEAST_EYES_PX (12 px between the eyes) on the CPU"),
        "{line}"
    );
    assert!(
        line.ends_with("; 2 faces under MESH_LEAST_EYES_PX not meshed (PAI_EYES_MESH_SMALL_SKIP)"),
        "{line}"
    );
    // A minute with only faces left unmeshed is not a quiet one.
    assert!(npu.skips_mesh(3.0, 1.0));
    let line = npu.mesh_report(start + MESH_REPORT_EVERY * 2).unwrap();
    assert!(
        line.ends_with("; 1 faces under MESH_LEAST_EYES_PX not meshed (PAI_EYES_MESH_SMALL_SKIP)"),
        "{line}"
    );
    assert_eq!(MESH_SMALL_SKIP_ENVIRONMENT, "PAI_EYES_MESH_SMALL_SKIP");
}

#[test]
fn with_full_look_mouths_the_skip_never_hides_a_face_the_speaking_read_could_judge() {
    let start = Instant::now();
    let mut npu = Npu::new(Mode::On, Box::new(|_| unreachable!()), start)
        .with_mesh(Box::new(|_| {
            Ok(MeshAnswer {
                landmarks: landmarks(9.0, 0.0),
                took: Duration::from_millis(5),
            })
        }))
        .skipping_small(true);
    // Mouths cut from a frame 4 times the detector's: a face 5 to 11 px
    // apart in the picture is 20 to 44 px in the mesh's pixels, over the
    // speaking read's 16 px floor, so it is meshed (on the CPU, under 12).
    for eyes in [5.0, 8.0, 11.9] {
        assert!(!npu.skips_mesh(eyes, 4.0), "{eyes}");
    }
    // Under 16 px in the mesh's pixels too: skipped as at scale 1.
    assert!(npu.skips_mesh(3.9, 4.0));
    assert!(npu.skips_mesh(f32::NAN, 4.0));
    // At scale 1 nothing changes: under 12 px is skipped.
    assert!(npu.skips_mesh(11.9, 1.0));
    assert_eq!(npu.mesh_agreement.skipped, 3);
}

#[test]
fn the_small_skips_start_note_is_said_only_when_the_npu_is_asked_without_mesh() {
    let switch = |value: &str| Switch::parse(Some(value)).unwrap();
    // The NPU off (the skip's line without #9746's): nothing is said.
    assert_eq!(small_skip_note(Switch::OFF, true), None);
    // The NPU asked without `,mesh`: said, since the switch does nothing.
    for value in ["on", "shadow", "on,print"] {
        let note = small_skip_note(switch(value), true).unwrap();
        assert!(note.contains(MESH_SMALL_SKIP_ENVIRONMENT), "{note}");
        assert!(note.contains("every face is meshed as before"), "{note}");
    }
    // With `,mesh` it acts, and unset it is not said at all.
    assert_eq!(small_skip_note(switch("on,mesh,print"), true), None);
    assert_eq!(small_skip_note(switch("on"), false), None);
}

#[test]
fn without_the_small_skip_or_the_npus_mesh_every_face_is_meshed() {
    let start = Instant::now();
    let mesh = || -> MeshAsker {
        Box::new(|_| {
            Ok(MeshAnswer {
                landmarks: landmarks(9.0, 0.0),
                took: Duration::from_millis(5),
            })
        })
    };
    // Off: a small face goes to the CPU's mesh, counted as before, and the
    // line says nothing of the skip.
    let mut off = Npu::new(Mode::On, Box::new(|_| unreachable!()), start).with_mesh(mesh());
    assert!(!off.skips_mesh(3.0, 1.0));
    let cpu = landmarks(2.0, 0.0);
    let small: Result<Vec<f32>, ()> = off.mesh_landmarks(3.0, crop(), |_| Ok(cpu.clone()));
    assert_eq!(small, Ok(cpu));
    assert_eq!(
        (off.mesh_agreement.gated, off.mesh_agreement.skipped),
        (1, 0)
    );
    let line = off.mesh_report(start + MESH_REPORT_EVERY).unwrap();
    assert!(!line.contains(MESH_SMALL_SKIP_ENVIRONMENT), "{line}");
    // On without `,mesh`: the CPU meshes every face, nothing is skipped.
    let mut bare = Npu::new(Mode::On, Box::new(|_| unreachable!()), start).skipping_small(true);
    assert!(!bare.skips_mesh(3.0, 1.0));
    assert_eq!(bare.mesh_agreement.skipped, 0);
}

#[test]
fn without_mesh_the_cpus_mesh_is_used_and_nothing_is_counted() {
    let mut npu = Npu::new(Mode::On, Box::new(|_| unreachable!()), Instant::now());
    assert!(!npu.meshes());
    let cpu = landmarks(2.0, 0.0);
    let found: Result<Vec<f32>, ()> = npu.mesh_landmarks(30.0, crop(), |_| Ok(cpu.clone()));
    assert_eq!(found, Ok(cpu));
    assert_eq!(npu.mesh_agreement, MeshAgreement::default());
    assert_eq!(
        npu.mesh_report(Instant::now() + MESH_REPORT_EVERY * 2),
        None
    );
}

#[test]
fn shadow_mesh_keeps_the_cpus_landmarks_and_reports_drift_and_mouth_each_minute() {
    let start = Instant::now();
    let mut npu =
        Npu::new(Mode::Shadow, Box::new(|_| unreachable!()), start).with_mesh(Box::new(|_| {
            Ok(MeshAnswer {
                landmarks: landmarks(3.0, 1.0),
                took: Duration::from_millis(5),
            })
        }));
    let cpu = landmarks(2.0, 0.0);
    let found: Result<Vec<f32>, ()> = npu.mesh_landmarks(20.0, crop(), |_| Ok(cpu.clone()));
    assert_eq!(found, Ok(cpu.clone()));
    let _: Result<Vec<f32>, ()> = npu.mesh_landmarks(5.0, crop(), |_| Ok(cpu.clone()));
    let agreement = &npu.mesh_agreement;
    assert_eq!((agreement.compared, agreement.gated), (1, 1));
    // Every point one px across, but the lower lip one px lower too.
    assert!((agreement.drift_max - 2f32.sqrt()).abs() < 1e-5);
    assert!((agreement.mouth_max - 0.01).abs() < 1e-6);
    assert_eq!(agreement.mouth_over_half_bar, 1);
    assert_eq!(npu.mesh_report(start + Duration::from_secs(59)), None);
    let line = npu.mesh_report(start + MESH_REPORT_EVERY).unwrap();
    assert!(
        line.starts_with("PAI_EYES_NPU=shadow,mesh, last minute: 1 faces compared"),
        "{line}"
    );
    assert!(
        line.contains(
            "mouth_open difference mean 0.0100 max 0.0100 (1 at half the speaking bar or more)"
        ),
        "{line}"
    );
    assert!(
        line.contains("1 faces under MESH_LEAST_EYES_PX (12 px between the eyes) on the CPU"),
        "{line}"
    );
    assert!(line.contains("NPU p50 5.0 p95 5.0 ms"), "{line}");
    assert_eq!(npu.mesh_agreement, MeshAgreement::default());
    assert_eq!(npu.mesh_report(start + MESH_REPORT_EVERY * 2), None);
}

#[test]
fn on_mesh_falls_back_to_the_cpu_per_face_on_any_failure() {
    let start = Instant::now();
    let replies = Arc::new(Mutex::new(vec![
        Err(Failure::Failed("late".to_owned())),
        Err(Failure::Refused("private".to_owned())),
        Ok(MeshAnswer {
            landmarks: landmarks(4.0, 0.0),
            took: Duration::from_millis(4),
        }),
    ]));
    let next = replies.clone();
    let mut npu = Npu::new(Mode::On, Box::new(|_| unreachable!()), start)
        .with_mesh(Box::new(move |_| next.lock().unwrap().pop().unwrap()));
    let cpu = landmarks(2.0, 0.0);
    let mut face =
        || -> Result<Vec<f32>, ()> { npu.mesh_landmarks(20.0, crop(), |_| Ok(cpu.clone())) };
    assert_eq!(face(), Ok(landmarks(4.0, 0.0)), "the NPU's");
    assert_eq!(face(), Ok(cpu.clone()), "private: the CPU's");
    assert_eq!(face(), Ok(cpu.clone()), "late: the CPU's");
    assert_eq!(
        (npu.mesh_agreement.npu_faces, npu.mesh_agreement.fallbacks),
        (1, 2)
    );
    let line = npu.mesh_report(start + MESH_REPORT_EVERY).unwrap();
    assert!(
        line.contains(
            "1 faces meshed by the NPU, 2 fell back to the CPU (NPU failed: failed 1, private 1)"
        ),
        "{line}"
    );
}

#[test]
fn the_mesh_socket_takes_the_crops_bytes_and_its_landmarks_come_back_as_numbers() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let kept = sent.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let asked: Value = serde_json::from_str(line.trim_end()).unwrap();
            assert_eq!(
                asked,
                json!({"op": "mesh", "width": 256, "height": 256, "layout": "rgb_interleaved", "bytes": 196_608})
            );
            let mut crop = vec![0u8; 196_608];
            reader.read_exact(&mut crop).unwrap();
            kept.lock().unwrap().push(crop);
            // Each number an eighth of a pixel times its index, at fl 7.
            let bytes: Vec<u8> = (0..1434i16).flat_map(|n| (n * 16).to_le_bytes()).collect();
            let mut writer = &stream;
            writeln!(
                writer,
                "{}",
                json!({"ok": true, "op": "mesh", "tensors": [{"dims": [1, 1434, 1, 1], "format": "i16", "quant": {"dfp": 7}}], "bytes": bytes.len()})
            )
            .unwrap();
            writer.write_all(&bytes).unwrap();
        }
    });
    let crop = crop();
    let answer = ask_mesh(&socket, &crop, Duration::from_secs(5)).unwrap();
    assert_eq!(answer.landmarks.len(), 1434);
    assert_eq!((answer.landmarks[0], answer.landmarks[3]), (0.0, 0.375));
    assert_eq!(sent.lock().unwrap()[0], crop_bytes(&crop));
    assert_eq!(crop_bytes(&[0.0, 0.5, 1.0, 1.2]), [0, 128, 255, 255]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn landmarks_of_another_shape_are_refused() {
    let described = json!([{"dims": [1, 1434, 1, 1], "format": "i16", "quant": {"dfp": 7}}]);
    let bytes = vec![0u8; 1434 * 2];
    assert!(landmarks_of(described.as_array().unwrap(), &bytes).is_ok());
    let wrong = json!([{"dims": [1, 1, 1, 1434], "format": "i16", "quant": {"dfp": 7}}]);
    assert!(landmarks_of(wrong.as_array().unwrap(), &bytes).is_err());
    assert!(landmarks_of(described.as_array().unwrap(), &bytes[..100]).is_err());
    let two = json!([described[0], described[0]]);
    assert!(landmarks_of(two.as_array().unwrap(), &bytes).is_err());
    assert!(
        ask_mesh(
            Path::new("/nonexistent/faces.sock"),
            &[0.0; 10],
            Duration::from_millis(10)
        )
        .is_err()
    );
}

#[test]
fn the_switch_takes_print_after_shadow_or_on_in_either_order_with_its_own_mode() {
    let parse = |value: &str| Switch::parse(Some(value));
    let switch = |mode, mesh, print| Switch {
        mode,
        mesh,
        print,
        asd: false,
        gaze: false,
        expression: false,
        activity: false,
    };
    assert_eq!(
        parse("on,print"),
        Ok(switch(Mode::On, false, Some(Mode::On)))
    );
    assert_eq!(
        parse("shadow,print"),
        Ok(switch(Mode::Shadow, false, Some(Mode::Shadow)))
    );
    assert_eq!(
        parse("on,mesh,print"),
        Ok(switch(Mode::On, true, Some(Mode::On)))
    );
    assert_eq!(
        parse("on,print=shadow,mesh"),
        Ok(switch(Mode::On, true, Some(Mode::Shadow)))
    );
    assert_eq!(
        parse("on,mesh,print=shadow"),
        Ok(switch(Mode::On, true, Some(Mode::Shadow)))
    );
    for refused in [
        "print",
        "off,print",
        "on,print,print",
        "on,print,print=shadow",
        "on,print=on",
        "on,print=",
        "on,mesh,mesh,print",
    ] {
        assert!(parse(refused).is_err(), "{refused}");
    }
}

#[test]
fn the_switch_takes_asd_for_lamp_npu_and_changes_nothing_else_the_eyes_read() {
    // `,asd` is pai-npu's (Light-ASD's encoders, #9157): the same line in
    // both units, so the eyes take it and read the rest as before.
    let parse = |value: &str| Switch::parse(Some(value));
    assert_eq!(
        parse("on,mesh,print,asd"),
        Ok(Switch {
            mode: Mode::On,
            mesh: true,
            print: Some(Mode::On),
            asd: true,
            gaze: false,
            expression: false,
            activity: false,
        })
    );
    assert_eq!(
        parse("shadow,asd"),
        Ok(Switch {
            mode: Mode::Shadow,
            mesh: false,
            print: None,
            asd: true,
            gaze: false,
            expression: false,
            activity: false,
        })
    );
    // `,expression` (#1671): the seems read asks the expression model.
    assert_eq!(
        parse("on,mesh,print,asd,expression"),
        Ok(Switch {
            mode: Mode::On,
            mesh: true,
            print: Some(Mode::On),
            asd: true,
            gaze: false,
            expression: true,
            activity: false,
        })
    );
    for refused in ["expression", "off,expression", "on,expression,expression"] {
        assert!(parse(refused).is_err(), "{refused}");
    }
    // `,activity` (#10529): the look's picture goes to Perception Encoder, and
    // the product's whole line reads so.
    assert_eq!(
        parse("on,mesh,print,asd,gaze,expression,activity"),
        Ok(Switch {
            mode: Mode::On,
            mesh: true,
            print: Some(Mode::On),
            asd: true,
            gaze: true,
            expression: true,
            activity: true,
        })
    );
    assert_eq!(
        parse("shadow,activity"),
        Ok(Switch {
            activity: true,
            ..Switch {
                mode: Mode::Shadow,
                ..Switch::OFF
            }
        })
    );
    for refused in [
        "activity",
        "off,activity",
        "on,activity,activity",
        "on,activity=on",
    ] {
        assert!(parse(refused).is_err(), "{refused}");
    }
    for refused in ["asd", "off,asd", "on,asd,asd", "on,asd=on"] {
        assert!(parse(refused).is_err(), "{refused}");
    }
}

#[test]
fn the_switch_takes_gaze_once_after_shadow_or_on() {
    // `,gaze`: the gaze model on pai-npu, which the eyes ask with `,mesh`
    // `on` for the largest face's gaze.
    let parse = |value: &str| Switch::parse(Some(value));
    assert_eq!(
        parse("on,mesh,print,asd,gaze"),
        Ok(Switch {
            mode: Mode::On,
            mesh: true,
            print: Some(Mode::On),
            asd: true,
            gaze: true,
            expression: false,
            activity: false,
        })
    );
    assert_eq!(parse("on,gaze,mesh").map(|switch| switch.gaze), Ok(true));
    for refused in ["gaze", "off,gaze", "on,gaze,gaze", "on,gaze=on"] {
        assert!(parse(refused).is_err(), "{refused}");
    }
}

/// A unit print pointing mostly along `axis`, a little along `lean`.
fn unit_print(axis: usize, lean: f32) -> Vec<f32> {
    let mut values = vec![0.0f32; 128];
    values[axis] = 1.0;
    values[(axis + 1) % 128] = lean;
    print::unit(&values).unwrap()
}

/// Likeness to two people: a print's first two numbers.
fn two_people(print: &[f32]) -> Vec<f32> {
    vec![print[0], print[1]]
}

fn aligned_face() -> Vec<f32> {
    (0..print::VALUES)
        .map(|index| (index % 2551) as f32 / 10.0)
        .collect()
}

#[test]
fn print_shadow_keeps_the_cpus_print_and_reports_each_minute_naming_nobody() {
    let start = Instant::now();
    // The NPU's print a little off the CPU's.
    let mut prints = print::Prints::new(
        Mode::Shadow,
        Box::new(|_| {
            Ok(print::PrintAnswer {
                print: unit_print(0, 0.79),
                took: Duration::from_millis(7),
            })
        }),
        start,
    );
    let cpu = unit_print(0, 0.80);
    let found: Result<Vec<f32>, ()> = prints.print(&aligned_face(), two_people, || Ok(cpu.clone()));
    assert_eq!(found, Ok(cpu.clone()));
    let agreement = &prints.agreement;
    assert_eq!(agreement.compared, 1);
    assert!(agreement.same[0] > 0.9999);
    // Person 2's likeness: 0.6247 on the CPU, 0.6199 on the NPU.
    assert!(
        (agreement.difference_max - 0.0048).abs() < 1e-4,
        "{}",
        agreement.difference_max
    );
    assert!(agreement.flips.is_empty());
    assert_eq!(prints.report(start + Duration::from_secs(59)), None);
    let line = prints.report(start + print::REPORT_EVERY).unwrap();
    assert!(
        line.starts_with("PAI_EYES_NPU print=shadow, last minute: 1 faces compared"),
        "{line}"
    );
    assert!(line.contains("NPU p50 7.0 p95 7.0 ms"), "{line}");
    assert!(
        line.contains("other side of a bar than the CPU: none"),
        "{line}"
    );
    assert_eq!(prints.agreement, print::PrintAgreement::default());
    assert_eq!(prints.report(start + print::REPORT_EVERY * 2), None);
    // A print on the other side of a bar is counted with its margin.
    let mut agreement = print::PrintAgreement::default();
    agreement.compare(&cpu, &cpu, &[0.362, 0.1], &[0.364, 0.1]);
    assert_eq!(agreement.flips.get("0.363").map(|f| f.0), Some(1));
    assert_eq!(agreement.flips.get("0.36"), None);
    assert_eq!(agreement.near_bar, 1);
}

#[test]
fn print_on_uses_the_npus_print_clear_of_the_bars_and_the_cpus_at_a_bar() {
    let start = Instant::now();
    let npu_print = Arc::new(Mutex::new(unit_print(2, 0.0)));
    let next = npu_print.clone();
    let mut prints = print::Prints::new(
        Mode::On,
        Box::new(move |_| {
            Ok(print::PrintAnswer {
                print: next.lock().unwrap().clone(),
                took: Duration::from_millis(6),
            })
        }),
        start,
    );
    let cpu_runs = AtomicUsize::new(0);
    let cpu = || {
        cpu_runs.fetch_add(1, Ordering::SeqCst);
        Ok::<_, ()>(unit_print(3, 0.0))
    };
    // Likeness 0 to both: clear of every bar, the NPU's print decides.
    assert_eq!(
        prints.print(&aligned_face(), two_people, cpu),
        Ok(unit_print(2, 0.0))
    );
    assert_eq!(cpu_runs.load(Ordering::SeqCst), 0);
    // Person 1 at 0.3618, within 0.005 of 0.363 (and of 0.36): the CPU's.
    let mut at_bar = vec![0.0f32; 128];
    at_bar[0] = 0.3618;
    at_bar[5] = (1.0f32 - 0.3618 * 0.3618).sqrt();
    *npu_print.lock().unwrap() = at_bar;
    let cpu = || {
        cpu_runs.fetch_add(1, Ordering::SeqCst);
        Ok::<_, ()>(unit_print(3, 0.0))
    };
    assert_eq!(
        prints.print(&aligned_face(), two_people, cpu),
        Ok(unit_print(3, 0.0))
    );
    assert_eq!(cpu_runs.load(Ordering::SeqCst), 1);
    // 0.30 + 0.006: past the border, the NPU's again.
    let mut past = vec![0.0f32; 128];
    past[1] = 0.306;
    past[6] = (1.0f32 - 0.306 * 0.306).sqrt();
    *npu_print.lock().unwrap() = past.clone();
    let found: Result<Vec<f32>, ()> = prints.print(&aligned_face(), two_people, || unreachable!());
    assert_eq!(found, Ok(past));
    assert_eq!(
        (prints.agreement.npu_prints, prints.agreement.guarded),
        (2, 1)
    );
    let line = prints.report(start + print::REPORT_EVERY).unwrap();
    assert!(
        line.contains("2 faces printed by the NPU, 1 by the CPU within PRINT_BORDER (0.005) of a bar, 0 by the CPU as the NPU failed"),
        "{line}"
    );
    assert_eq!(print::PRINT_BORDER, 0.005);
}

#[test]
fn print_on_falls_back_to_the_cpu_for_a_check_on_any_failure() {
    let start = Instant::now();
    let replies = Arc::new(Mutex::new(vec![
        Err(Failure::Failed("late".to_owned())),
        Err(Failure::Refused("private".to_owned())),
        Err(Failure::Refused("rate".to_owned())),
    ]));
    let next = replies.clone();
    let mut prints = print::Prints::new(
        Mode::On,
        Box::new(move |_| next.lock().unwrap().pop().unwrap()),
        start,
    );
    for _ in 0..3 {
        let found: Result<Vec<f32>, ()> =
            prints.print(&aligned_face(), two_people, || Ok(unit_print(9, 0.0)));
        assert_eq!(found, Ok(unit_print(9, 0.0)));
    }
    assert_eq!(
        (prints.agreement.npu_prints, prints.agreement.fallbacks),
        (0, 3)
    );
    let line = prints.report(start + print::REPORT_EVERY).unwrap();
    assert!(
        line.contains("3 by the CPU as the NPU failed (NPU failed: failed 1, private 1, rate 1)"),
        "{line}"
    );
    // The CPU's own failure is the check's, as without the NPU.
    let mut prints = print::Prints::new(
        Mode::On,
        Box::new(|_| Err(Failure::Failed("x".to_owned()))),
        start,
    );
    let found: Result<Vec<f32>, &str> =
        prints.print(&aligned_face(), two_people, || Err("no print"));
    assert_eq!(found, Err("no print"));
}

#[test]
fn a_print_that_may_be_kept_is_never_asked_of_the_npu() {
    assert!(print::may_ask(false, false));
    assert!(!print::may_ask(true, false), "a face being remembered");
    // The Reviewer-lead's P2 on #9622: a check's print that matches a face
    // from a photo is kept with it on its person's yes.
    assert!(
        !print::may_ask(false, true),
        "a face from a photo waiting for its yes"
    );
    let mut npu = Npu::new(Mode::On, Box::new(|_| unreachable!()), Instant::now());
    assert!(npu.print.is_none());
    assert_eq!(
        npu.print_report(Instant::now() + print::REPORT_EVERY * 2),
        None
    );
}

#[test]
fn the_print_socket_takes_the_aligned_faces_f32_and_its_print_comes_back_of_length_one() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let kept = sent.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let asked: Value = serde_json::from_str(line.trim_end()).unwrap();
            assert_eq!(
                asked,
                json!({"op": "print", "width": 112, "height": 112, "layout": "rgb_planar_f32", "bytes": 150_528})
            );
            let mut face = vec![0u8; 150_528];
            reader.read_exact(&mut face).unwrap();
            kept.lock().unwrap().push(face);
            // 3 and 4 at fl 12 in the first two numbers, the rest 0.
            let mut values = vec![0i16; 128];
            values[0] = 3 * 4096 / 8;
            values[1] = 4 * 4096 / 8;
            let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
            let mut writer = &stream;
            writeln!(
                writer,
                "{}",
                json!({"ok": true, "op": "print", "tensors": [{"dims": [1, 128], "format": "i16", "quant": {"dfp": 12}}], "bytes": bytes.len()})
            )
            .unwrap();
            writer.write_all(&bytes).unwrap();
        }
    });
    let face = aligned_face();
    let answer = print::ask(&socket, &face, Duration::from_secs(5)).unwrap();
    assert_eq!(answer.print.len(), 128);
    assert!((answer.print[0] - 0.6).abs() < 1e-6 && (answer.print[1] - 0.8).abs() < 1e-6);
    assert_eq!(
        sent.lock().unwrap()[0],
        print::aligned_bytes(&face).unwrap()
    );
    // Float error past 255 or under 0 is clamped before it is sent; a value
    // not a number is never sent.
    let sent_values = |values: &[f32]| -> Vec<f32> {
        print::aligned_bytes(values)
            .unwrap()
            .chunks_exact(4)
            .map(|v| f32::from_le_bytes([v[0], v[1], v[2], v[3]]))
            .collect()
    };
    assert_eq!(
        sent_values(&[255.00002, -0.00001, 12.5]),
        [255.0, 0.0, 12.5]
    );
    assert!(print::aligned_bytes(&[1.0, f32::NAN]).is_err());
    assert!(print::ask(&socket, &face[..10], Duration::from_secs(1)).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_print_of_another_shape_or_no_length_is_refused() {
    let described = json!([{"dims": [1, 128], "format": "i16", "quant": {"dfp": 12}}]);
    let mut bytes = vec![0u8; 256];
    assert!(
        print::print_of(described.as_array().unwrap(), &bytes).is_err(),
        "no length"
    );
    bytes[0] = 1;
    assert!(print::print_of(described.as_array().unwrap(), &bytes).is_ok());
    let wrong = json!([{"dims": [1, 1, 128], "format": "i16", "quant": {"dfp": 12}}]);
    assert!(print::print_of(wrong.as_array().unwrap(), &bytes).is_err());
    assert!(print::print_of(described.as_array().unwrap(), &bytes[..100]).is_err());
    assert_eq!(print::unit(&[1.0; 127]), None);
    assert_eq!(print::unit(&[f32::NAN; 128]), None);
}

/// What the stand-in pai-npu does with each ask, whichever op.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lamp {
    Answers,
    Refuses(&'static str),
    /// Takes the ask and never answers: a hung pai-npu.
    Silent,
    /// Answers with a line that is not JSON.
    Garbage,
    /// Answers with tensors of the right shapes, every value NaN.
    NotNumbers,
}

/// Each op's answer, as pai-npu's `faces`, `mesh` and `print` give it, or
/// the same shapes in f32 all NaN.
fn answer_for(op: &str, nan: bool) -> (Value, Vec<u8>) {
    let f32_nan = |dims: Value, count: usize| {
        (
            json!({"dims": dims, "format": "f32", "quant": null}),
            (0..count)
                .flat_map(|_| f32::NAN.to_le_bytes())
                .collect::<Vec<u8>>(),
        )
    };
    let (tensors, bytes): (Vec<Value>, Vec<u8>) = match (op, nan) {
        ("faces", false) => as_npu_sends(&one_face()),
        ("faces", true) => {
            let mut described = Vec::new();
            let mut bytes = Vec::new();
            for (index, channels) in CHANNELS.iter().enumerate() {
                let stride = STRIDES[index % 3];
                let (rows, columns) = (HEIGHT / stride, WIDTH / stride);
                let (tensor, data) = f32_nan(
                    json!([1, channels, rows, columns]),
                    channels * rows * columns,
                );
                described.push(tensor);
                bytes.extend(data);
            }
            (described, bytes)
        }
        ("mesh", false) => (
            vec![json!({"dims": [1, 1434, 1, 1], "format": "i16", "quant": {"dfp": 7}})],
            (0..1434i16).flat_map(|n| (n * 16).to_le_bytes()).collect(),
        ),
        ("mesh", true) => {
            let (tensor, data) = f32_nan(json!([1, 1434, 1, 1]), 1434);
            (vec![tensor], data)
        }
        ("print", false) => {
            let mut values = vec![0i16; 128];
            values[0] = 3 * 512;
            values[1] = 4 * 512;
            (
                vec![json!({"dims": [1, 128], "format": "i16", "quant": {"dfp": 12}})],
                values.iter().flat_map(|v| v.to_le_bytes()).collect(),
            )
        }
        (_, true) => {
            let (tensor, data) = f32_nan(json!([1, 128]), 128);
            (vec![tensor], data)
        }
        _ => unreachable!(),
    };
    (
        json!({"ok": true, "op": op, "tensors": tensors, "bytes": bytes.len()}),
        bytes,
    )
}

/// A stand-in pai-npu at `socket` for all three ops, doing what `lamp`
/// says at each ask; how many asks reached it.
fn fake_lamp(socket: &Path, lamp: Arc<Mutex<Lamp>>) -> Arc<AtomicUsize> {
    let listener = UnixListener::bind(socket).unwrap();
    let asks = Arc::new(AtomicUsize::new(0));
    let counted = asks.clone();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            counted.fetch_add(1, Ordering::SeqCst);
            let asked = {
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let asked: Value = serde_json::from_str(line.trim_end()).unwrap_or(Value::Null);
                let mut body = vec![0u8; asked["bytes"].as_u64().unwrap_or(0) as usize];
                let _ = reader.read_exact(&mut body);
                asked
            };
            let op = asked["op"].as_str().unwrap_or("").to_owned();
            let mut writer = &stream;
            match *lamp.lock().unwrap() {
                Lamp::Silent => {
                    held.push(stream);
                    continue;
                }
                Lamp::Garbage => {
                    let _ = writeln!(writer, "{{not an answer");
                }
                Lamp::Refuses(code) => {
                    let _ = writeln!(
                        writer,
                        "{}",
                        json!({"ok": false, "code": code, "why": "stand-in"})
                    );
                }
                answers => {
                    let (line, bytes) = answer_for(&op, answers == Lamp::NotNumbers);
                    let _ = writeln!(writer, "{line}").and_then(|()| writer.write_all(&bytes));
                }
            }
        }
    });
    asks
}

/// An ask's wait for a stand-in that answers: long, as a loaded test
/// machine may answer late, and an answer ends the wait at once.
const TEST_WAIT: Duration = Duration::from_secs(2);
/// The hung stand-in's wait, short as its test pays it nine times.
const HUNG_WAIT: Duration = Duration::from_millis(150);
/// Well under an ask's wait: a look that took less paid none.
const NO_WAIT: Duration = Duration::from_millis(500);
const TEST_COOL_OFF: Duration = Duration::from_secs(1);

/// `on` for all three ops against `socket`, with the tests' wait and
/// cool-off.
fn npu_at(socket: &Path) -> Npu {
    npu_waiting(socket, TEST_WAIT)
}

/// As `npu_at`, with each ask's `wait`.
fn npu_waiting(socket: &Path, wait: Duration) -> Npu {
    let (a, b, c) = (
        socket.to_path_buf(),
        socket.to_path_buf(),
        socket.to_path_buf(),
    );
    Npu::new(
        Mode::On,
        Box::new(move |p| ask(&a, p, wait)),
        Instant::now(),
    )
    .with_mesh(Box::new(move |crop| ask_mesh(&b, crop, wait)))
    .with_print(
        Mode::On,
        Box::new(move |aligned| print::ask(&c, aligned, wait)),
    )
    .cool_off(TEST_COOL_OFF)
}

fn cpu_face() -> Face {
    face(40.0, 40.0, 60.0, 0.9)
}

/// One look's three ops, as the eyes run them: whose each result was (true:
/// the NPU's), and how long the look took.
fn look(npu: &mut Npu) -> ([bool; 3], Duration) {
    let began = Instant::now();
    let faces = npu
        .find(&picture(), |_| Ok::<_, ()>(vec![cpu_face()]))
        .unwrap();
    let marks = npu
        .mesh_landmarks(20.0, crop(), |_| Ok::<_, ()>(landmarks(2.0, 0.0)))
        .unwrap();
    let print = npu
        .print
        .as_mut()
        .unwrap()
        .print(&aligned_face(), two_people, || {
            Ok::<_, ()>(unit_print(9, 0.0))
        })
        .unwrap();
    (
        [
            faces != vec![cpu_face()],
            marks != landmarks(2.0, 0.0),
            print != unit_print(9, 0.0),
        ],
        began.elapsed(),
    )
}

fn breakers(npu: &Npu) -> [(u64, u64); 3] {
    let print = &npu.print.as_ref().unwrap().breaker;
    [
        (npu.breaker.opened, npu.breaker.closed),
        (npu.mesh_breaker.opened, npu.mesh_breaker.closed),
        (print.opened, print.closed),
    ]
}

#[test]
fn every_op_answers_from_the_npu_when_lamp_npu_does() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    fake_lamp(&socket, Arc::new(Mutex::new(Lamp::Answers)));
    let mut npu = npu_at(&socket);
    let (whose, _) = look(&mut npu);
    assert_eq!(whose, [true, true, true]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn with_no_socket_every_op_falls_back_at_once_and_its_breaker_opens() {
    let dir = tempfile_dir();
    let mut npu = npu_at(&dir.join("none.sock"));
    for _ in 0..5 {
        let (whose, took) = look(&mut npu);
        assert_eq!(whose, [false, false, false], "each op the CPU's");
        assert!(took < NO_WAIT, "no wait: {took:?}");
    }
    assert_eq!(breakers(&npu), [(1, 0); 3]);
    assert!(npu.breaker.is_open(Instant::now()));
    let line = npu.report(Instant::now() + REPORT_EVERY).unwrap();
    assert!(
        line.contains(
            "0 looks by the NPU, 5 fell back to the CPU (NPU failed: breaker open 2, failed 3)"
        ),
        "{line}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rate_busy_and_private_fall_back_without_opening_a_breaker_and_unavailable_opens_it() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let lamp = Arc::new(Mutex::new(Lamp::Refuses("rate")));
    let asks = fake_lamp(&socket, lamp.clone());
    let mut npu = npu_at(&socket);
    for code in ["rate", "busy", "private"] {
        *lamp.lock().unwrap() = Lamp::Refuses(code);
        for _ in 0..4 {
            assert_eq!(look(&mut npu).0, [false, false, false], "{code}");
        }
    }
    assert_eq!(breakers(&npu), [(0, 0); 3]);
    assert_eq!(asks.load(Ordering::SeqCst), 36, "every look asked every op");
    // A model pai-npu could not load (its 30 s retry): the CPU's, and
    // after three the breaker spares the asks.
    *lamp.lock().unwrap() = Lamp::Refuses("unavailable");
    for _ in 0..5 {
        assert_eq!(look(&mut npu).0, [false, false, false]);
    }
    assert_eq!(breakers(&npu), [(1, 0); 3]);
    assert_eq!(asks.load(Ordering::SeqCst), 36 + 9);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_hung_lamp_npu_opens_each_breaker_the_looks_keep_their_pace_and_it_closes_once_answered() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let lamp = Arc::new(Mutex::new(Lamp::Silent));
    let asks = fake_lamp(&socket, lamp.clone());
    let mut npu = npu_waiting(&socket, HUNG_WAIT);
    // Three looks pay the wait on each op, then no more.
    for _ in 0..3 {
        let (whose, took) = look(&mut npu);
        assert_eq!(whose, [false, false, false]);
        assert!(took >= HUNG_WAIT * 3, "{took:?}");
    }
    assert_eq!(breakers(&npu), [(1, 0); 3]);
    let asked = asks.load(Ordering::SeqCst);
    for _ in 0..10 {
        let (whose, took) = look(&mut npu);
        assert_eq!(whose, [false, false, false]);
        assert!(took < HUNG_WAIT, "open: no ask, no wait: {took:?}");
    }
    assert_eq!(
        asks.load(Ordering::SeqCst),
        asked,
        "nothing asked while open"
    );
    // pai-npu answers again; after the cool-off one ask finds it (after
    // another, should a loaded test machine answer past the short wait).
    *lamp.lock().unwrap() = Lamp::Answers;
    let mut whose = [false; 3];
    for _ in 0..5 {
        std::thread::sleep(TEST_COOL_OFF + Duration::from_millis(50));
        whose = look(&mut npu).0;
        if whose == [true; 3] {
            break;
        }
    }
    assert_eq!(whose, [true, true, true]);
    assert_eq!(breakers(&npu), [(1, 1); 3]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_probe_that_fails_keeps_the_breaker_open_for_another_cool_off() {
    let dir = tempfile_dir();
    let mut npu = npu_at(&dir.join("none.sock"));
    for _ in 0..3 {
        look(&mut npu);
    }
    std::thread::sleep(TEST_COOL_OFF + Duration::from_millis(50));
    let (whose, took) = look(&mut npu);
    assert_eq!(whose, [false, false, false]);
    assert!(took < NO_WAIT, "{took:?}");
    assert!(npu.breaker.is_open(Instant::now()));
    assert_eq!(breakers(&npu), [(1, 0); 3], "the same opening, longer");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_malformed_or_not_a_number_answer_falls_back_for_each_op() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let lamp = Arc::new(Mutex::new(Lamp::Garbage));
    fake_lamp(&socket, lamp.clone());
    let mut npu = npu_at(&socket);
    assert_eq!(look(&mut npu).0, [false, false, false]);
    *lamp.lock().unwrap() = Lamp::NotNumbers;
    assert_eq!(look(&mut npu).0, [false, false, false]);
    *lamp.lock().unwrap() = Lamp::Answers;
    assert_eq!(look(&mut npu).0, [true, true, true]);
    assert_eq!(breakers(&npu), [(0, 0); 3], "two in a row, not three");
    assert_eq!(npu.agreement.failures.get("failed"), Some(&2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_lamp_npu_stopped_and_restarted_mid_run_is_used_again_after_the_cool_off() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    fake_lamp(&socket, Arc::new(Mutex::new(Lamp::Answers)));
    let mut npu = npu_at(&socket);
    assert_eq!(look(&mut npu).0, [true, true, true]);
    // Stopped: its socket gone.
    std::fs::remove_file(&socket).unwrap();
    for _ in 0..4 {
        let (whose, took) = look(&mut npu);
        assert_eq!(whose, [false, false, false]);
        assert!(took < NO_WAIT, "{took:?}");
    }
    assert_eq!(breakers(&npu), [(1, 0); 3]);
    // Started again, at the same path.
    fake_lamp(&socket, Arc::new(Mutex::new(Lamp::Answers)));
    assert_eq!(look(&mut npu).0, [false, false, false], "still cooling off");
    std::thread::sleep(TEST_COOL_OFF + Duration::from_millis(50));
    assert_eq!(look(&mut npu).0, [true, true, true]);
    assert_eq!(breakers(&npu), [(1, 1); 3]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_breaker_says_when_it_opens_and_closes() {
    let start = Instant::now();
    let mut breaker = Breaker::new("faces");
    let failed = Failure::Failed("late".to_owned());
    assert_eq!(breaker.answered(Some(&failed), start), None);
    assert_eq!(breaker.answered(Some(&failed), start), None);
    let opened = breaker.answered(Some(&failed), start).unwrap();
    assert_eq!(
        opened,
        "PAI_EYES_NPU faces: 3 failures in a row (failed): the CPU's alone for 30 s (breaker open)"
    );
    assert!(!breaker.allows(start + COOL_OFF - Duration::from_millis(1)));
    assert!(breaker.allows(start + COOL_OFF));
    let closed = breaker.answered(None, start + COOL_OFF).unwrap();
    assert_eq!(
        closed,
        "PAI_EYES_NPU faces: the NPU answered again after 30.0 s: back on the NPU (breaker closed)"
    );
    // A refusal that shows pai-npu alive ends a run of failures.
    breaker.answered(Some(&failed), start);
    breaker.answered(Some(&failed), start);
    breaker.answered(Some(&Failure::Refused("busy".to_owned())), start);
    assert_eq!(breaker.answered(Some(&failed), start), None);
    assert_eq!((BREAK_AFTER, COOL_OFF), (3, Duration::from_secs(30)));
}

/// The expression read's breaker (#1671): Blendshape V2's read stands in,
/// for 5 minutes each time, and a model still `unavailable` at each try is
/// said once, not every 5 minutes; a new word is said, and so is the close.
#[test]
fn the_expression_breaker_names_its_stand_in_and_says_a_kept_refusal_once() {
    let start = Instant::now();
    let mut breaker =
        Breaker::new("expression").standing_in("Blendshape V2's read alone", EXPRESSION_COOL_OFF);
    let missing = Failure::Refused("unavailable".to_owned());
    assert_eq!(breaker.answered(Some(&missing), start), None);
    assert_eq!(breaker.answered(Some(&missing), start), None);
    assert_eq!(
        breaker.answered(Some(&missing), start).unwrap(),
        "PAI_EYES_NPU expression: 3 failures in a row (unavailable): Blendshape V2's read alone for 300 s (breaker open)"
    );
    let mut at = start;
    for _ in 0..3 {
        assert!(!breaker.allows(at + EXPRESSION_COOL_OFF - Duration::from_millis(1)));
        at += EXPRESSION_COOL_OFF;
        assert!(breaker.allows(at));
        assert_eq!(breaker.answered(Some(&missing), at), None, "said once");
    }
    at += EXPRESSION_COOL_OFF;
    assert!(breaker.allows(at));
    // A late answer is said, and keeps it open only the usual 30 s.
    let late = Failure::Failed("late".to_owned());
    assert!(breaker.answered(Some(&late), at).unwrap().ends_with(
        "the NPU failed again (failed): Blendshape V2's read alone for 30 s (breaker open)"
    ));
    assert!(!breaker.allows(at + COOL_OFF - Duration::from_millis(1)));
    at += COOL_OFF;
    assert!(breaker.allows(at));
    assert!(
        breaker
            .answered(None, at)
            .unwrap()
            .ends_with("(breaker closed)")
    );
    assert_eq!((breaker.opened, breaker.closed), (1, 1));
}

#[test]
fn an_ask_withdrawn_before_it_was_sent_leaves_the_breaker_as_it_was() {
    let start = Instant::now();
    let mut breaker = Breaker::new("asd_visual");
    let failed = Failure::Failed("late".to_owned());
    // It neither ends a run of failures nor adds to one.
    breaker.answered(Some(&failed), start);
    breaker.answered(Some(&failed), start);
    for _ in 0..5 {
        assert_eq!(breaker.answered(Some(&Failure::Withdrawn), start), None);
    }
    assert!(!breaker.is_open(start));
    assert!(
        breaker.answered(Some(&failed), start).is_some(),
        "the third failure opens it"
    );
    // A probe withdrawn after the cool-off neither closes it nor opens it again.
    assert!(breaker.allows(start + COOL_OFF));
    assert_eq!(
        breaker.answered(Some(&Failure::Withdrawn), start + COOL_OFF),
        None
    );
    assert_eq!((breaker.opened, breaker.closed), (1, 0));
    assert!(breaker.allows(start + COOL_OFF));
    assert!(
        breaker.answered(None, start + COOL_OFF).is_some(),
        "the next probe's answer closes it"
    );
    assert_eq!(Failure::Withdrawn.word(), "withdrawn");
    assert!(!Failure::Withdrawn.counts());
}

#[test]
fn a_face_off_the_picture_or_not_a_number_is_no_answer() {
    assert!(sane_face(&face(40.0, 40.0, 60.0, 0.9)).is_ok());
    assert!(sane_face(&face(f32::NAN, 40.0, 60.0, 0.9)).is_err());
    assert!(sane_face(&face(40.0, 40.0, 60.0, 1.5)).is_err());
    assert!(
        sane_face(&face(400.0, 40.0, 60.0, 0.9)).is_err(),
        "right of the picture"
    );
    assert!(
        sane_face(&face(-100.0, 40.0, 60.0, 0.9)).is_err(),
        "left of it"
    );
    assert!(sane_face(&face(40.0, 40.0, 0.0, 0.9)).is_err(), "no size");
    let mut far = face(40.0, 40.0, 60.0, 0.9);
    far.marks[2] = (2000.0, 40.0);
    assert!(sane_face(&far).is_err());
    // Landmarks a crop away, and values that are not numbers.
    let described = json!([{"dims": [1, 1434, 1, 1], "format": "f32", "quant": null}]);
    let mut points = vec![100.0f32; 1434];
    let bytes = |points: &[f32]| {
        points
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<u8>>()
    };
    assert!(landmarks_of(described.as_array().unwrap(), &bytes(&points)).is_ok());
    points[30] = 900.0;
    assert!(landmarks_of(described.as_array().unwrap(), &bytes(&points)).is_err());
    points[30] = f32::INFINITY;
    assert!(landmarks_of(described.as_array().unwrap(), &bytes(&points)).is_err());
}

#[test]
fn a_full_queue_at_lamp_npus_socket_is_a_failure_at_once_never_a_blocked_look() {
    // A listener that never takes an ask, as a stopped pai-npu: once its
    // queue is full, a blocking connect would wait for good. Its queue is
    // one long, as the machine's own longest (4096 on today's Linux, where
    // std's bind asks for it) would not fill with 400 asks.
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let _listener = {
        use rustix::net::{AddressFamily, SocketAddrUnix, SocketType};
        let fd = rustix::net::socket(AddressFamily::UNIX, SocketType::STREAM, None).unwrap();
        rustix::net::bind(&fd, &SocketAddrUnix::new(&socket).unwrap()).unwrap();
        rustix::net::listen(&fd, 1).unwrap();
        UnixListener::from(fd)
    };
    let began = Instant::now();
    let mut held = Vec::new();
    let mut refused = 0;
    for _ in 0..400 {
        match connect_now(&socket) {
            Ok(stream) => held.push(stream),
            Err(_) => refused += 1,
        }
    }
    assert!(refused > 0, "the queue never filled ({} held)", held.len());
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "{:?}",
        began.elapsed()
    );
    // An ask then fails at once too.
    let began = Instant::now();
    assert!(matches!(
        ask(&socket, &picture(), Duration::from_secs(5)),
        Err(Failure::Failed(_))
    ));
    assert!(began.elapsed() < Duration::from_secs(1), "not the 5 s wait");
    assert!(connect_now(&dir.join("none.sock")).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saved_faces_are_read_unchanged_with_print_on_and_no_one_reenrols() {
    use crate::who::People;
    let dir = tempfile_dir();
    let path = dir.join("people.json");
    // A people file as today's product writes it: its own `remember`, with
    // prints as the CPU's SFace makes them (of length one).
    {
        let mut people = People::open(path.clone()).unwrap();
        people
            .remember(
                "Lan",
                vec![unit_print(0, 0.20), unit_print(0, 0.30)],
                1_796_000_000,
            )
            .unwrap();
        people
            .remember("Minh", vec![unit_print(7, 0.10)], 1_796_000_100)
            .unwrap();
    }
    let saved = std::fs::read(&path).unwrap();
    let saved_at = std::fs::metadata(&path).unwrap().modified().unwrap();
    let people = People::open(path.clone()).unwrap();
    let likeness = |print: &[f32]| -> Vec<f32> {
        people
            .names()
            .iter()
            .filter_map(|name| people.likeness_to(name, print))
            .collect()
    };
    // `on,print`: the NPU's prints, judged against the saved CPU prints as
    // they are; Lan is known, Minh is not this face.
    let mut prints = print::Prints::new(
        Mode::On,
        Box::new(|_| {
            Ok(print::PrintAnswer {
                print: unit_print(0, 0.21),
                took: Duration::from_millis(6),
            })
        }),
        Instant::now(),
    );
    for _ in 0..20 {
        let print: Result<Vec<f32>, ()> = prints.print(&aligned_face(), likeness, || {
            unreachable!("clear of every bar")
        });
        let print = print.unwrap();
        assert_eq!(
            people.who(&print).map(|(name, _)| name),
            Some("Lan".to_owned())
        );
    }
    assert_eq!(prints.agreement.npu_prints, 20);
    // The file is as the product wrote it: not one byte, nor its time.
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        saved_at
    );
    let again = People::open(path.clone()).unwrap();
    assert_eq!(again.names(), people.names());
    assert_eq!(
        again.likeness_to("Lan", &unit_print(0, 0.20)),
        people.likeness_to("Lan", &unit_print(0, 0.20))
    );
    // Remembering is the CPU's: no print that may be kept is asked of the NPU.
    assert!(!print::may_ask(true, false));
    assert!(!print::may_ask(false, true));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The body's ask on the faces socket (`humans/bodies/tracked`): pai-npu's
/// `pose` line and the 192 by 192 input, its answer read: the person's score
/// and 17 points in the input's pixels, none for `null`, a point off the
/// input refused.
#[test]
fn the_bodys_ask_is_pose_with_its_input_and_its_answer_is_read() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let answers = Arc::new(Mutex::new(vec![
        json!({"ok": true, "op": "pose", "bytes": 0, "model": "m", "pose": {"score": 0.62, "keypoints":
            (0..17).map(|i| json!({"x": 10.0 + f64::from(i), "y": 20.0, "score": 0.5})).collect::<Vec<_>>()}}),
        json!({"ok": true, "op": "pose", "bytes": 0, "model": "m", "pose": null}),
        json!({"ok": true, "op": "pose", "bytes": 0, "model": "m", "pose": {"score": 0.62, "keypoints":
            (0..17).map(|_| json!({"x": 400.0, "y": 20.0, "score": 0.5})).collect::<Vec<_>>()}}),
        json!({"ok": false, "code": "rate", "why": "at most one pose each 66 ms now", "retry_ms": 36}),
        json!({"ok": false, "code": "unavailable", "why": "no model source is set on this lamp"}),
    ]));
    let given = answers.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let asked: Value = serde_json::from_str(line.trim_end()).unwrap();
            assert_eq!(
                asked,
                json!({"op": "pose", "width": 192, "height": 192, "layout": "rgb_interleaved", "bytes": 110_592})
            );
            let mut input = vec![0u8; 110_592];
            reader.read_exact(&mut input).unwrap();
            let answer = given.lock().unwrap().remove(0);
            writeln!(&stream, "{answer}").unwrap();
        }
    });
    let input = vec![0u8; 3 * POSE_SIDE * POSE_SIDE];
    let one = ask_pose(&socket, &input, Duration::from_secs(2)).unwrap();
    let (score, points) = one.person.unwrap();
    assert_eq!(
        (score, points.len(), points[3]),
        (0.62, 17, (13.0, 20.0, 0.5))
    );
    assert_eq!(one.model, "m");
    assert_eq!(
        ask_pose(&socket, &input, Duration::from_secs(2))
            .unwrap()
            .person,
        None
    );
    assert!(matches!(
        ask_pose(&socket, &input, Duration::from_secs(2)),
        Err((Failure::Failed(_), None))
    ));
    // A refusal, with pai-npu's wait when it says one.
    assert_eq!(
        ask_pose(&socket, &input, Duration::from_secs(2)).unwrap_err(),
        (
            Failure::Refused("rate".to_owned()),
            Some(Duration::from_millis(36))
        )
    );
    assert_eq!(
        ask_pose(&socket, &input, Duration::from_secs(2)).unwrap_err(),
        (Failure::Refused("unavailable".to_owned()), None)
    );
    // An input of another size is never sent.
    assert!(ask_pose(&socket, &input[..10], Duration::from_secs(2)).is_err());
}

/// A stand-in pai-npu for one op: checks each ask's line and its bytes'
/// size, keeps the bytes and answers `answer()`.
fn stand_in_for(
    dir: &Path,
    expected: Value,
    size: usize,
    answer: impl Fn() -> (Value, Vec<u8>) + Send + 'static,
) -> (PathBuf, Arc<Mutex<Vec<Vec<u8>>>>) {
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let kept = sent.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let asked: Value = serde_json::from_str(line.trim_end()).unwrap();
            assert_eq!(asked, expected);
            let mut bytes = vec![0u8; size];
            reader.read_exact(&mut bytes).unwrap();
            kept.lock().unwrap().push(bytes);
            let (line, bytes) = answer();
            let mut writer = &stream;
            writeln!(writer, "{line}").unwrap();
            writer.write_all(&bytes).unwrap();
        }
    });
    (socket, sent)
}

/// The gaze's two asks, as pai-npu's `faces::gaze_ask_line` and
/// `faces::gaze_mesh_ask_line` read them (pai-npu's tests send these very
/// lines to its parser): a patch's bytes in, two f32 out; a crop's bytes
/// in, the mesh's points out under the gaze's own op.
#[test]
fn the_gaze_asks_send_their_bytes_and_read_their_answers() {
    assert_eq!(
        gaze_ask_line(),
        json!({"op": "gaze", "width": 224, "height": 224, "layout": "rgb_interleaved", "bytes": 150_528})
    );
    assert_eq!(
        gaze_mesh_ask_line(),
        json!({"op": "gaze_mesh", "width": 256, "height": 256, "layout": "rgb_interleaved", "bytes": 196_608})
    );
    let dir = tempfile_dir();
    let (socket, sent) = stand_in_for(&dir, gaze_ask_line(), crate::gaze::PATCH_BYTES, || {
        let bytes: Vec<u8> = [0.25f32, -0.5]
            .iter()
            .flat_map(|n| n.to_le_bytes())
            .collect();
        (
            json!({"ok": true, "op": "gaze", "shape": [1, 2], "bytes": 8}),
            bytes,
        )
    });
    let patch: Vec<u8> = (0..crate::gaze::PATCH_BYTES)
        .map(|n| (n % 251) as u8)
        .collect();
    let answer = ask_gaze(&socket, &patch, Duration::from_secs(5)).unwrap();
    assert_eq!(answer.angles, [0.25, -0.5]);
    assert_eq!(sent.lock().unwrap()[0], patch);
    // A patch of another size is never sent.
    assert!(ask_gaze(&socket, &patch[1..], Duration::from_secs(5)).is_err());
    assert_eq!(sent.lock().unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
    let dir = tempfile_dir();
    let (socket, sent) = stand_in_for(&dir, gaze_mesh_ask_line(), 196_608, || {
        let bytes: Vec<u8> = (0..1434i16).flat_map(|n| (n * 16).to_le_bytes()).collect();
        (
            json!({"ok": true, "op": "gaze_mesh", "tensors": [{"dims": [1, 1434, 1, 1], "format": "i16", "quant": {"dfp": 7}}], "bytes": bytes.len()}),
            bytes,
        )
    });
    let crop = crop();
    let answer = ask_gaze_mesh(&socket, &crop, Duration::from_secs(5)).unwrap();
    assert_eq!((answer.landmarks[0], answer.landmarks[3]), (0.0, 0.375));
    assert_eq!(sent.lock().unwrap()[0], crop_bytes(&crop));
    // The gaze's thread sends its crop already bytes: the same ask.
    let answer = ask_gaze_mesh_bytes(&socket, &crop_bytes(&crop), Duration::from_secs(5)).unwrap();
    assert_eq!((answer.landmarks[0], answer.landmarks[3]), (0.0, 0.375));
    assert_eq!(sent.lock().unwrap()[1], crop_bytes(&crop));
    // A crop of another size is never sent.
    assert!(ask_gaze_mesh_bytes(&socket, &crop_bytes(&crop)[1..], Duration::from_secs(5)).is_err());
    assert_eq!(sent.lock().unwrap().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A gaze answer is two finite angles within a half turn, in 8 bytes, or
/// it is refused; so is a refusal, a missing socket and a silent one.
#[test]
fn a_gaze_answer_of_another_shape_or_value_is_refused() {
    let two = |a: f32, b: f32| -> Vec<u8> { [a, b].iter().flat_map(|n| n.to_le_bytes()).collect() };
    let shaped = json!({"shape": [1, 2]});
    assert_eq!(gaze_of(&shaped, &two(0.1, -0.2)), Ok([0.1, -0.2]));
    assert!(gaze_of(&json!({"shape": [2]}), &two(0.1, -0.2)).is_err());
    assert!(gaze_of(&shaped, &two(0.1, -0.2)[..4]).is_err());
    assert!(gaze_of(&shaped, &two(f32::NAN, 0.0)).is_err());
    assert!(gaze_of(&shaped, &two(0.0, 4.0)).is_err());
    let patch = vec![0u8; crate::gaze::PATCH_BYTES];
    assert!(matches!(
        ask_gaze(
            Path::new("/nonexistent/faces.sock"),
            &patch,
            Duration::from_millis(10)
        ),
        Err(Failure::Failed(_))
    ));
    let dir = tempfile_dir();
    let (socket, _) = stand_in_for(&dir, gaze_ask_line(), crate::gaze::PATCH_BYTES, || {
        (
            json!({"ok": false, "code": "unavailable", "why": "loading"}),
            Vec::new(),
        )
    });
    let refused = ask_gaze(&socket, &patch, Duration::from_secs(5)).unwrap_err();
    assert!(
        matches!(&refused, Failure::Refused(code) if code == "unavailable"),
        "{refused:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    // Silent: the ask's wait is all it costs.
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let _listener = UnixListener::bind(&socket).unwrap();
    let began = Instant::now();
    assert!(ask_gaze(&socket, &patch, Duration::from_millis(100)).is_err());
    assert!(began.elapsed() < Duration::from_secs(2));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The gaze is read beside the look only with `,gaze`, `on` and the NPU's
/// mesh: never in shadow, never without the mesh.
#[test]
fn the_gaze_is_read_only_with_gaze_on_and_the_npus_mesh() {
    let npu = |mode: Mode, mesh: bool, gaze: bool| {
        let mut npu = Npu::new(
            mode,
            Box::new(|_| Err(Failure::Failed("unused".into()))),
            Instant::now(),
        );
        if mesh {
            npu = npu.with_mesh(Box::new(|_| Err(Failure::Failed("unused".into()))));
        }
        npu.with_gaze(gaze).reads_gaze()
    };
    assert!(npu(Mode::On, true, true));
    assert!(!npu(Mode::On, true, false));
    assert!(!npu(Mode::On, false, true));
    assert!(!npu(Mode::Shadow, true, true));
}

/// A stand-in pai-npu over its pace: each op's ask is refused as `rate` with
/// `retry_ms` while `refuse` says so for it (counted down at each refusal,
/// `usize::MAX` for always), else answered; when each ask reached it.
fn fake_paced(
    socket: &Path,
    retry_ms: u64,
    refuse: Arc<Mutex<BTreeMap<String, usize>>>,
) -> Arc<Mutex<Vec<(String, Instant)>>> {
    fake_paced_holding(socket, retry_ms, refuse, Duration::ZERO)
}

/// [`fake_paced`], each refusal written `hold` after its ask came: as a
/// pai-npu that reads the whole frame before it refuses, a refused round
/// trip that long.
fn fake_paced_holding(
    socket: &Path,
    retry_ms: u64,
    refuse: Arc<Mutex<BTreeMap<String, usize>>>,
    hold: Duration,
) -> Arc<Mutex<Vec<(String, Instant)>>> {
    fake_pace_rule_holding(socket, hold, move |op, _| {
        let mut refuse = refuse.lock().unwrap();
        match refuse.get_mut(op) {
            Some(left) if *left > 0 => {
                *left = left.saturating_sub(usize::from(*left != usize::MAX));
                Some(retry_ms)
            }
            _ => None,
        }
    })
}

/// A stand-in pai-npu whose `rule` says, for each ask (its op, and when it
/// came), whether it is refused as `rate` and its `retry_ms`; else
/// answered, each refusal written `hold` after its ask came. When each ask
/// reached it.
fn fake_pace_rule_holding(
    socket: &Path,
    hold: Duration,
    rule: impl FnMut(&str, Instant) -> Option<u64> + Send + 'static,
) -> Arc<Mutex<Vec<(String, Instant)>>> {
    fake_pace_rule_said(socket, hold, rule).0
}

/// The asks a stand-in took, when, and the times of those it refused.
type Seen = (Arc<Mutex<Vec<(String, Instant)>>>, Arc<Mutex<Vec<Instant>>>);

/// [`fake_pace_rule_holding`], with the times of the asks it refused beside.
fn fake_pace_rule_said(
    socket: &Path,
    hold: Duration,
    mut rule: impl FnMut(&str, Instant) -> Option<u64> + Send + 'static,
) -> Seen {
    let listener = UnixListener::bind(socket).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let refused = Arc::new(Mutex::new(Vec::new()));
    let (seen, said) = (asked.clone(), refused.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let line = {
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let line: Value = serde_json::from_str(line.trim_end()).unwrap_or(Value::Null);
                let mut body = vec![0u8; line["bytes"].as_u64().unwrap_or(0) as usize];
                let _ = reader.read_exact(&mut body);
                line
            };
            let op = line["op"].as_str().unwrap_or("").to_owned();
            let now = Instant::now();
            seen.lock().unwrap().push((op.clone(), now));
            let mut writer = &stream;
            match rule(&op, now) {
                Some(retry_ms) => {
                    said.lock().unwrap().push(now);
                    std::thread::sleep(hold);
                    let _ = writeln!(
                        writer,
                        "{}",
                        json!({"ok": false, "code": "rate", "why": "at most one frame each 250 ms now", "retry_ms": retry_ms})
                    );
                }
                None => {
                    let (line, bytes) = answer_for(&op, false);
                    let _ = writeln!(writer, "{line}").and_then(|()| writer.write_all(&bytes));
                }
            }
        }
    });
    (asked, refused)
}

/// Each refused ask's gap to the ask after it, from the stand-in's own
/// times: its wait, when it was waited out; else a grid step.
fn waits_seen(
    asked: &Mutex<Vec<(String, Instant)>>,
    refused: &Mutex<Vec<Instant>>,
) -> Vec<Duration> {
    let times: Vec<Instant> = asked.lock().unwrap().iter().map(|(_, at)| *at).collect();
    let refused = refused.lock().unwrap();
    times
        .windows(2)
        .filter(|pair| refused.contains(&pair[0]))
        .map(|pair| pair[1].duration_since(pair[0]))
        .collect()
}

/// A copy of pai-npu's rule for an op's pace, for one ask a window: refused
/// `rate` while an ask comes sooner than `each` after the last one it took
/// (`crates/npu/src/faces.rs`, `Faces::run`'s budget: `now < oldest + each`),
/// with what is left as `retry_ms` in whole ms, rounded down, at least 1
/// (`crates/npu/src/service.rs`, `Refused::new`: `as_millis().max(1)`).
fn pai_npus_rule(each: Duration) -> impl FnMut(&str, Instant) -> Option<u64> + Send + 'static {
    let mut took: BTreeMap<String, Instant> = BTreeMap::new();
    move |op, now| match took.get(op) {
        Some(&last) if now < last + each => Some(((last + each - now).as_millis() as u64).max(1)),
        _ => {
            took.insert(op.to_owned(), now);
            None
        }
    }
}

/// `mode` with the `faces` and `mesh` askers the product builds
/// (`look_askers`), each ask's wait `wait`.
fn npu_paced_in(mode: Mode, socket: &Path, wait: Duration) -> Npu {
    let (faces, mesh, paced) = look_askers(mode, socket, None, wait);
    let mut npu = Npu::new(mode, faces, Instant::now())
        .with_mesh(mesh)
        .cool_off(TEST_COOL_OFF);
    npu.paced = paced;
    npu
}

fn npu_paced(socket: &Path, wait: Duration) -> Npu {
    npu_paced_in(Mode::On, socket, wait)
}

/// A look's faces and mouth: whose each was (true: the NPU's), and how long
/// the two took.
fn look_paced(npu: &mut Npu) -> ([bool; 2], Duration) {
    let began = Instant::now();
    let faces = npu
        .find(&picture(), |_| Ok::<_, ()>(vec![cpu_face()]))
        .unwrap();
    let marks = npu
        .mesh_landmarks(20.0, crop(), |_| Ok::<_, ()>(landmarks(2.0, 0.0)))
        .unwrap();
    (
        [faces != vec![cpu_face()], marks != landmarks(2.0, 0.0)],
        began.elapsed(),
    )
}

/// The `faces` and `mesh` breakers' opens and closes.
fn look_breakers(npu: &Npu) -> [(u64, u64); 2] {
    [
        (npu.breaker.opened, npu.breaker.closed),
        (npu.mesh_breaker.opened, npu.mesh_breaker.closed),
    ]
}

fn refusing(faces: usize, mesh: usize) -> Arc<Mutex<BTreeMap<String, usize>>> {
    Arc::new(Mutex::new(BTreeMap::from([
        ("faces".to_owned(), faces),
        ("mesh".to_owned(), mesh),
    ])))
}

/// The waits said in a line: answered, then on the CPU, the longest ms.
fn waits_said(line: &str) -> Option<(u64, u64, f64)> {
    let at = line.find("asks waited out pai-npu's pace (")?;
    let rest = &line[at..];
    let longest: f64 = rest
        .split("the longest ")
        .nth(1)?
        .split(" ms")
        .next()?
        .parse()
        .ok()?;
    let answered: u64 = rest.split("), ").nth(1)?.split(' ').next()?.parse().ok()?;
    let cpu: u64 = rest
        .split("answered by it, ")
        .nth(1)?
        .split(' ')
        .next()?
        .parse()
        .ok()?;
    Some((answered, cpu, longest))
}

/// pai-npu warm: a look a few ms early for its 250 ms is refused as `rate`
/// with that much to wait. The look's faces wait it out and ask again, and
/// are the NPU's, never the CPU's (66.8 to 90.2 ms on lamp-6baf): asked
/// again no sooner than pai-npu said, and not much later; counted in the
/// line as answered; the NPU's own time without the wait; no breaker. The
/// look grid moves (`after_look`) from the refused ask's start to the
/// answered one's, which holds the refused round trip (here held 15 ms by
/// the stand-in) as well as the sleep. The mesh is never waited for: its
/// `rate` is the CPU's, as before.
#[test]
fn a_look_refused_for_the_npus_pace_waits_it_out_and_stays_on_the_npu() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let hold = Duration::from_millis(15);
    let asked = fake_paced_holding(&socket, 12, refusing(1, 1), hold);
    let mut npu = npu_paced(&socket, TEST_WAIT);
    let (whose, took) = look_paced(&mut npu);
    assert_eq!(
        whose,
        [true, false],
        "the faces the NPU's, the mesh the CPU's"
    );
    // The refusal held, a wait of 13 ms, then the answer: well under one
    // CPU detection.
    assert!(took >= hold + Duration::from_millis(13), "{took:?}");
    let asks = asked.lock().unwrap().clone();
    let ops: Vec<&str> = asks.iter().map(|(op, _)| op.as_str()).collect();
    assert_eq!(ops, ["faces", "faces", "mesh"], "the mesh asked once");
    let gap = asks[1].1.duration_since(asks[0].1);
    assert!(
        gap >= hold + Duration::from_millis(13),
        "asked again after {gap:?}"
    );
    assert!(
        gap < hold + Duration::from_millis(13) + NO_WAIT,
        "asked again after {gap:?}"
    );
    // The look grid moves by the refused round trip and the sleep, not the
    // sleep alone, and once.
    let looked_at = Instant::now();
    let moved = after_look(Some(&npu), looked_at).duration_since(looked_at);
    assert!(moved >= hold + Duration::from_millis(13), "{moved:?}");
    assert!(
        moved < hold + Duration::from_millis(13) + NO_WAIT,
        "{moved:?}"
    );
    assert_eq!(after_look(Some(&npu), looked_at), looked_at);
    assert_eq!(after_look(None, looked_at), looked_at);
    let later = Instant::now() + REPORT_EVERY + MESH_REPORT_EVERY;
    let line = npu.report(later).unwrap();
    assert!(
        line.contains("1 looks by the NPU, 0 fell back to the CPU"),
        "{line}"
    );
    let (answered, cpu, longest) = waits_said(&line).unwrap();
    assert_eq!((answered, cpu), (1, 0), "{line}");
    assert!(
        (13.0..13.0 + NO_WAIT.as_millis() as f64).contains(&longest),
        "{line}"
    );
    // The NPU's own time is the answered ask's, not the wait before it:
    // the look's detection holds the held refusal and the 13 ms more.
    let p50 = |label: &str| -> f64 {
        line.split(label)
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .and_then(|ms| ms.parse().ok())
            .unwrap()
    };
    assert!(
        p50("a look's detection p50 ") - p50("NPU p50 ") >= 27.0,
        "{line}"
    );
    let mesh = npu.mesh_report(later).unwrap();
    assert!(
        mesh.contains("0 faces meshed by the NPU, 1 fell back to the CPU (NPU failed: rate 1)"),
        "{mesh}"
    );
    assert!(!mesh.contains("pace"), "{mesh}");
    assert_eq!(look_breakers(&npu), [(0, 0), (0, 0)]);
    // Counted once: the next look's line says nothing of a wait.
    let _ = look_paced(&mut npu);
    let line = npu.report(later + REPORT_EVERY).unwrap();
    assert!(!line.contains("pace"), "{line}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The wait rule itself: `retry_ms` and the 1 ms margin, at most 40 ms in
/// all, and only with `PACE_LEAST_ASK` left after it.
#[test]
fn the_wait_is_the_retry_and_a_ms_bounded_and_with_time_left_for_the_ask() {
    let ms = Duration::from_millis;
    assert_eq!(pace_wait(ms(12), ms(1), WAIT), Some(ms(13)));
    assert_eq!(pace_wait(ms(39), ms(1), WAIT), Some(ms(40)));
    assert_eq!(pace_wait(ms(40), ms(1), WAIT), None);
    assert_eq!(
        pace_wait(ms(10), WAIT - PACE_LEAST_ASK - ms(11), WAIT),
        Some(ms(11))
    );
    assert_eq!(
        pace_wait(ms(10), WAIT - PACE_LEAST_ASK - ms(10), WAIT),
        None
    );
}

/// After the sleep: what is left of the ask's wait goes to the ask again
/// only when it is at least `PACE_LEAST_ASK`; a sleep that ran long leaves
/// the refusal standing, the CPU's.
#[test]
fn after_a_long_sleep_too_little_time_left_is_the_cpus() {
    let ms = Duration::from_millis;
    assert_eq!(pace_left(ms(40), WAIT), Some(ms(110)));
    assert_eq!(pace_left(WAIT - PACE_LEAST_ASK, WAIT), Some(PACE_LEAST_ASK));
    assert_eq!(pace_left(WAIT - PACE_LEAST_ASK + ms(1), WAIT), None);
    assert_eq!(pace_left(WAIT + ms(5), WAIT), None);
}

/// The wait is bounded, and only what pai-npu answers counts as kept on the
/// NPU: a wait over [`PACE_WAIT_MOST`] (pai-npu hot, one look a second) is
/// the CPU's at once; a refusal again after the wait is the CPU's after it,
/// counted as such, with no third ask and no breaker; too little of the
/// ask's own wait left for [`PACE_LEAST_ASK`] after it is the CPU's at once.
#[test]
fn a_longer_pace_a_second_refusal_or_too_little_time_is_the_cpus_and_the_wait_is_bounded() {
    let dir = tempfile_dir();
    // Hot: 300 ms to wait, over the bound: the CPU's at once, no wait.
    let hot = dir.join("hot.sock");
    let asked = fake_paced(&hot, 300, refusing(usize::MAX, usize::MAX));
    let mut npu = npu_paced(&hot, TEST_WAIT);
    let (whose, took) = look_paced(&mut npu);
    assert_eq!(whose, [false, false]);
    assert!(took < NO_WAIT, "{took:?}");
    assert_eq!(asked.lock().unwrap().len(), 2, "each op asked once");
    let line = npu.report(Instant::now() + REPORT_EVERY).unwrap();
    assert!(
        line.contains("0 looks by the NPU, 1 fell back to the CPU (NPU failed: rate 1)"),
        "{line}"
    );
    assert!(!line.contains("pace"), "{line}");
    // Refused again after the wait: one wait each, then the CPU's, counted
    // as waited and then on the CPU; the grid does not move.
    let again = dir.join("again.sock");
    let asked = fake_paced(&again, 20, refusing(usize::MAX, usize::MAX));
    let mut npu = npu_paced(&again, TEST_WAIT);
    let (whose, took) = look_paced(&mut npu);
    assert_eq!(whose, [false, false]);
    assert!(took >= Duration::from_millis(21), "{took:?}");
    assert!(took < Duration::from_millis(21) + NO_WAIT, "{took:?}");
    assert_eq!(
        asked.lock().unwrap().len(),
        3,
        "the faces asked twice, the mesh once"
    );
    assert_eq!(npu.paced.take_last(), Duration::ZERO);
    let line = npu.report(Instant::now() + REPORT_EVERY).unwrap();
    assert!(
        line.contains("1 fell back to the CPU (NPU failed: rate 1)"),
        "{line}"
    );
    assert_eq!(
        waits_said(&line).map(|w| (w.0, w.1)),
        Some((0, 1)),
        "{line}"
    );
    assert_eq!(
        look_breakers(&npu),
        [(0, 0), (0, 0)],
        "rate never opens a breaker"
    );
    // The bound itself: a retry_ms of 39 is waited (40 ms), 40 is not.
    let most = PACE_WAIT_MOST.as_millis() as u64;
    let edge = dir.join("edge.sock");
    let asked = fake_paced(&edge, most - 1, refusing(1, 0));
    let mut npu = npu_paced(&edge, TEST_WAIT);
    assert_eq!(look_paced(&mut npu).0, [true, true]);
    assert_eq!(asked.lock().unwrap().len(), 3);
    let over = dir.join("over.sock");
    let asked = fake_paced(&over, most, refusing(1, 0));
    let mut npu = npu_paced(&over, TEST_WAIT);
    assert_eq!(look_paced(&mut npu).0, [false, true]);
    assert_eq!(asked.lock().unwrap().len(), 2);
    // An ask's own wait too short for the pace and PACE_LEAST_ASK after it:
    // the CPU's at once, with no second ask.
    let short = dir.join("short.sock");
    let asked = fake_paced(&short, 10, refusing(1, 1));
    let mut npu = npu_paced(&short, PACE_LEAST_ASK + Duration::from_millis(10));
    let (whose, took) = look_paced(&mut npu);
    assert_eq!(whose, [false, false]);
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert!(took < NO_WAIT, "{took:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `shadow` keeps the CPU's and never waits: one ask each, whatever
/// pai-npu says.
#[test]
fn shadow_never_waits_out_the_pace() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let asked = fake_paced(&socket, 12, refusing(usize::MAX, usize::MAX));
    let mut npu = npu_paced_in(Mode::Shadow, &socket, TEST_WAIT);
    let (whose, _) = look_paced(&mut npu);
    assert_eq!(whose, [false, false], "shadow: the CPU's");
    assert_eq!(asked.lock().unwrap().len(), 2, "each op asked once");
    assert_eq!(npu.paced.take(), (0, 0, Duration::ZERO, Duration::ZERO));

    let _ = std::fs::remove_dir_all(&dir);
}

/// pai-npu's own time rule (the copy above) over 24 looks on the look
/// loop's grid, each begun a little late by a look's jitter, the grid moved
/// after each look as the loop moves it (`pace::look_moved` with
/// `Paced::take_last`). The waits are read from the stand-in's own times:
/// from each refused ask to the one it took. With the grid moved, no wait
/// grows past the jitter and no look goes to the CPU; on the grid as it was,
/// the waits climb look after look, up to the CPU (#11357's review). The
/// grid is 60 ms here, not 250, to keep the test short; the rule is the
/// same.
#[test]
fn on_the_look_grid_the_waits_stay_within_the_jitter_and_never_ratchet() {
    const GRID: Duration = Duration::from_millis(60);
    const JITTER_MS: [u64; 8] = [6, 0, 4, 1, 5, 0, 3, 6];
    let run = |name: &str, move_grid: bool| {
        let dir = tempfile_dir();
        let socket = dir.join(name);
        let (asked, refused) = fake_pace_rule_said(&socket, Duration::ZERO, pai_npus_rule(GRID));
        let mut npu = npu_paced(&socket, TEST_WAIT);
        let mut looked_at = Instant::now();
        let mut cpu = 0;
        for look in 0..32 {
            // As the loop begins a look: at its due time, counted from it
            // when begun within a turn of it, else from now (`pace::look_start`).
            std::thread::sleep((looked_at + GRID).saturating_duration_since(Instant::now()));
            looked_at = crate::pace::look_start(looked_at, GRID, Instant::now());
            std::thread::sleep(Duration::from_millis(JITTER_MS[look % JITTER_MS.len()]));
            let faces = npu
                .find(&picture(), |_| Ok::<_, ()>(vec![cpu_face()]))
                .unwrap();
            cpu += usize::from(faces == vec![cpu_face()]);
            if move_grid {
                looked_at = after_look(Some(&npu), looked_at);
            } else {
                npu.paced.take_last();
            }
        }
        // From the stand-in's times: each refused ask's gap to the one after
        // it, its wait when waited out (under half a grid step).
        let waits: Vec<Duration> = waits_seen(&asked, &refused)
            .into_iter()
            .filter(|gap| *gap < GRID / 2)
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        (waits, cpu)
    };
    let (waits, cpu) = run("moved.sock", true);
    let (old, old_cpu) = run("old.sock", false);
    let mean = |w: &[Duration]| w.iter().sum::<Duration>() / w.len().max(1) as u32;
    let early = |w: &[Duration]| mean(&w[..w.len().min(8)]);
    let late = |w: &[Duration]| mean(&w[w.len().saturating_sub(8)..]);
    // With the grid moved, the waits stay at the jitter's size (6 ms and
    // the margin, and what a loaded test machine's sleeps add), with no
    // climb from the first looks to the last, and hardly a look goes to the
    // CPU. On the grid as it was, they climb look after look (about a ms and
    // a round trip each), up to the bound and the CPU.
    assert!(cpu <= 2, "moved: {cpu} on the CPU, waits {waits:?}");
    assert!(
        late(&waits) <= early(&waits) + Duration::from_millis(8),
        "moved: the waits climb {waits:?}"
    );
    // On the ratchet the waits average about 20 ms, wrapping at the bound.
    assert!(
        mean(&waits) <= Duration::from_millis(12),
        "moved: the waits average {:?}: {waits:?}",
        mean(&waits)
    );
    assert!(
        old_cpu > 0 || late(&old) >= early(&old) + Duration::from_millis(8),
        "as it was: the waits do not climb {old:?}"
    );
}

/// The look loop against pai-npu's pace in made-up time, so no machine's
/// load moves it: 400 looks 250 ms apart, begun as the loop begins them
/// (`pace::look_start`), each reaching pai-npu its decode (15 ms) and a
/// jitter (0 to 6 ms) later, a refused one asked again after `pace_wait` and
/// one round trip (1 ms), the grid moved by `pace::look_moved` as `main.rs`
/// moves it, against the copy of pai-npu's rule (250 ms, `retry_ms` in
/// whole ms rounded down). Moved, no look goes to the CPU and no wait passes
/// the jitter's swing; as it was, the waits climb to the bound and looks go
/// to the CPU (#11357's reviews).
#[test]
fn in_made_up_time_the_moved_grid_never_ratchets_and_the_old_one_does() {
    const EVERY: Duration = Duration::from_millis(250);
    const ROUND_TRIP: Duration = Duration::from_millis(1);
    const JITTER_MS: [u64; 8] = [6, 0, 4, 1, 5, 0, 3, 6];
    let run = |move_grid: bool| {
        let start = Instant::now();
        let mut looked_at = start;
        let mut took: Option<Instant> = None;
        let (mut cpu, mut waits) = (0, Vec::new());
        let rule = |at: Instant, took: Option<Instant>| -> Option<Duration> {
            let last = took?;
            (at < last + EVERY)
                .then(|| Duration::from_millis(((last + EVERY - at).as_millis() as u64).max(1)))
        };
        for look in 0..400 {
            looked_at = crate::pace::look_start(looked_at, EVERY, looked_at + EVERY);
            let at = looked_at + Duration::from_millis(15 + JITTER_MS[look % JITTER_MS.len()]);
            let Some(retry) = rule(at, took) else {
                took = Some(at);
                continue;
            };
            let Some(pause) = pace_wait(retry, ROUND_TRIP, WAIT) else {
                cpu += 1;
                continue;
            };
            let again = at + ROUND_TRIP + pause;
            if rule(again, took).is_some() {
                cpu += 1;
                continue;
            }
            took = Some(again);
            waits.push(pause);
            if move_grid {
                looked_at = crate::pace::look_moved(looked_at, again.duration_since(at));
            }
        }
        (cpu, waits)
    };
    let (cpu, waits) = run(true);
    assert_eq!(cpu, 0, "{waits:?}");
    // The widest swing of the jitter (6 ms) and the margin (1 ms).
    assert!(
        waits.iter().all(|w| *w <= Duration::from_millis(7)),
        "{waits:?}"
    );
    let (old_cpu, old) = run(false);
    assert!(old_cpu > 0, "as it was, no look on the CPU: {old:?}");
    assert!(
        old.iter().any(|w| *w >= Duration::from_millis(30)),
        "{old:?}"
    );
}

/// An answer that is read but not sane is no answer: a wait before it is
/// counted as on the CPU, and the grid does not move.
#[test]
fn a_waited_ask_whose_answer_is_not_sane_counts_as_on_the_cpu() {
    let dir = tempfile_dir();
    let socket = dir.join("nan.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let asks = Arc::new(AtomicUsize::new(0));
    let counted = asks.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let n = counted.fetch_add(1, Ordering::SeqCst);
            let op = {
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let line: Value = serde_json::from_str(line.trim_end()).unwrap_or(Value::Null);
                let mut body = vec![0u8; line["bytes"].as_u64().unwrap_or(0) as usize];
                let _ = reader.read_exact(&mut body);
                line["op"].as_str().unwrap_or("").to_owned()
            };
            let mut writer = &stream;
            if n.is_multiple_of(2) {
                let _ = writeln!(
                    writer,
                    "{}",
                    json!({"ok": false, "code": "rate", "why": "stand-in", "retry_ms": 5})
                );
            } else {
                let (line, bytes) = answer_for(&op, true);
                let _ = writeln!(writer, "{line}").and_then(|()| writer.write_all(&bytes));
            }
        }
    });
    let mut npu = npu_paced(&socket, TEST_WAIT);
    let (whose, _) = look_paced(&mut npu);
    assert_eq!(
        whose,
        [false, false],
        "the faces not sane, the mesh refused: the CPU's"
    );
    assert_eq!(
        asks.load(Ordering::SeqCst),
        3,
        "the faces waited once and asked again"
    );
    let looked_at = Instant::now();
    assert_eq!(after_look(Some(&npu), looked_at), looked_at);
    let (answered, to_cpu, _, _) = npu.paced.take();
    assert_eq!((answered, to_cpu), (0, 1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The activity read's breaker (#10529): no CPU model stands in, so with it
/// open there is no read; 5 minutes for a model pai-npu doesn't have yet,
/// said once; a heat-budget refusal (`rate`) never counts.
#[test]
fn the_activity_breaker_says_no_read_while_open() {
    let start = Instant::now();
    let mut breaker = Breaker::new("activity").standing_in("no activity read", ACTIVITY_COOL_OFF);
    let rate = Failure::Refused("rate".to_owned());
    for _ in 0..5 {
        assert_eq!(breaker.answered(Some(&rate), start), None);
    }
    assert!(breaker.allows(start));
    let missing = Failure::Refused("unavailable".to_owned());
    assert_eq!(breaker.answered(Some(&missing), start), None);
    assert_eq!(breaker.answered(Some(&missing), start), None);
    assert_eq!(
        breaker.answered(Some(&missing), start).unwrap(),
        "PAI_EYES_NPU activity: 3 failures in a row (unavailable): no activity read for 300 s (breaker open)"
    );
    assert!(!breaker.allows(start + ACTIVITY_COOL_OFF - Duration::from_millis(1)));
    let at = start + ACTIVITY_COOL_OFF;
    assert!(breaker.allows(at));
    assert_eq!(breaker.answered(Some(&missing), at), None, "said once");
    assert_eq!(
        (ACTIVITY_COOL_OFF, ACTIVITY_WAIT),
        (Duration::from_secs(300), Duration::from_millis(900))
    );
}

/// The activity answer's one tensor, `[1, 768]`, read back through its
/// quantisation (fl 12, the model's) as its 768 numbers; any other shape is
/// refused (#10529).
#[test]
fn the_activity_answer_is_its_embedding() {
    let described = json!({"dims": [1, 768], "format": "i16", "quant": {"dfp": 12}});
    let bytes: Vec<u8> = (0..768i32)
        .flat_map(|v| ((v - 192) as i16 * 32).to_le_bytes())
        .collect();
    let embedding = activity_embedding_of(std::slice::from_ref(&described), &bytes).unwrap();
    assert_eq!(embedding.len(), 768);
    assert_eq!(embedding[0], -1.5);
    assert_eq!(embedding[192], 0.0);
    assert_eq!(embedding[288], 0.75);
    let other = json!({"dims": [1, 256], "format": "i16", "quant": {"dfp": 12}});
    assert!(activity_embedding_of(&[other], &bytes[..512]).is_err());
    assert!(activity_embedding_of(&[described.clone(), described], &bytes).is_err());
    assert_eq!(
        activity_ask_line(),
        json!({"op": "activity", "width": 256, "height": 256, "layout": "rgb_interleaved", "bytes": 196_608})
    );
    // A picture of the wrong size is never sent.
    assert!(matches!(
        ask_activity(
            std::path::Path::new("/nonexistent/faces.sock"),
            &[0u8; 10],
            ACTIVITY_WAIT
        ),
        Err(Failure::Failed(_))
    ));
}

/// The expression answer's one tensor, `[1, 8]` at fl 10, read back as its
/// eight scores; any other shape is refused (#1671).
#[test]
fn the_expression_answer_is_its_eight_scores() {
    let described = json!({"dims": [1, 8], "format": "i16", "quant": {"dfp": 10}});
    let bytes: Vec<u8> = (0..8i16).flat_map(|v| (v * 1024).to_le_bytes()).collect();
    assert_eq!(
        expression_scores_of(std::slice::from_ref(&described), &bytes).unwrap(),
        vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]
    );
    let other = json!({"dims": [1, 7], "format": "i16", "quant": {"dfp": 10}});
    assert!(expression_scores_of(&[other], &bytes[..14]).is_err());
    assert!(expression_scores_of(&[described.clone(), described], &bytes).is_err());
    assert_eq!(
        expression_ask_line(),
        json!({"op": "expression", "width": 224, "height": 224, "layout": "rgb_interleaved", "bytes": 150_528})
    );
}

/// A due look, `past_due` past due, with only the activity read's ask in
/// flight for `in_flight` and the looks on the NPU.
fn activity_gate(past_due_ms: u64, in_flight_ms: Option<u64>) -> LookGate {
    LookGate {
        past_due: Duration::from_millis(past_due_ms),
        activity_for: in_flight_ms.map(Duration::from_millis),
        looks_on_npu: true,
        ..LookGate::default()
    }
}

/// The look's gate (#10529): the activity read's run holds a due look only
/// while its ask is in flight within its expected run, the looks go to the
/// NPU and Light-ASD is not asking, up to ACTIVITY_LOOK_WAIT past due;
/// Light-ASD's own hold is as before and comes first.
#[test]
fn a_due_look_is_held_for_the_activity_run_only_while_it_can_get_past_it() {
    // Nothing in flight: the look begins.
    assert_eq!(look_hold(activity_gate(0, None)), Hold::None);
    assert_eq!(look_hold(LookGate::default()), Hold::None);
    // B16's run begun just after the look before: the next look, due 250 ms
    // on, is held until the ask ends or 470 ms after it began.
    assert_eq!(look_hold(activity_gate(0, Some(240))), Hold::Activity);
    assert_eq!(look_hold(activity_gate(225, Some(465))), Hold::Activity);
    assert_eq!(
        look_hold(activity_gate(
            230,
            Some(ACTIVITY_RUN_EXPECTED.as_millis() as u64)
        )),
        Hold::None
    );
    // An ask in flight longer than a run (queued behind other work, or the
    // first ask's load): never held for, as the NPU stays busy past it.
    assert_eq!(look_hold(activity_gate(0, Some(600))), Hold::None);
    // Held only when the run is expected to end within the wait left: an ask
    // begun under 70 ms before the look's due would outlast the 400 ms, and
    // the look would still fall to the CPU.
    assert_eq!(look_hold(activity_gate(0, Some(60))), Hold::None);
    assert_eq!(look_hold(activity_gate(0, Some(69))), Hold::None);
    assert_eq!(look_hold(activity_gate(0, Some(70))), Hold::Activity);
    assert_eq!(look_hold(activity_gate(100, Some(160))), Hold::None);
    assert_eq!(look_hold(activity_gate(100, Some(170))), Hold::Activity);
    // Once held, the run's end and the wait's end draw nearer together: the
    // hold goes on to the run's expected end, inside the wait.
    for step in [0, 50, 100, 200, 229] {
        assert_eq!(
            look_hold(activity_gate(step, Some(240 + step))),
            Hold::Activity,
            "{step}"
        );
    }
    assert_eq!(look_hold(activity_gate(230, Some(470))), Hold::None);
    // Never past ACTIVITY_LOOK_WAIT, whatever the ask.
    assert_eq!(
        look_hold(activity_gate(
            ACTIVITY_LOOK_WAIT.as_millis() as u64,
            Some(10)
        )),
        Hold::None
    );
    // The looks not on the NPU (`shadow`, the faces breaker open, no NPU):
    // never held, as the look is the CPU's anyway.
    let mut gate = activity_gate(0, Some(240));
    gate.looks_on_npu = false;
    assert_eq!(look_hold(gate), Hold::None);
    // Light-ASD asking: the activity run is queued behind its read or ahead
    // of it, so no activity hold; with PAI_EYES_ASD_LOOK_WAITS, Light-ASD's
    // own hold, as before, up to ASD_LOOK_WAIT.
    let mut gate = activity_gate(0, Some(240));
    gate.asd_asking = true;
    assert_eq!(look_hold(gate), Hold::None);
    gate.asd_waits = true;
    assert_eq!(look_hold(gate), Hold::Asd);
    gate.past_due = ASD_LOOK_WAIT;
    assert_eq!(look_hold(gate), Hold::None);
    // Light-ASD's hold without the activity read: exactly as before.
    let asd = LookGate {
        past_due: Duration::from_millis(100),
        asd_waits: true,
        asd_asking: true,
        ..LookGate::default()
    };
    assert_eq!(look_hold(asd), Hold::Asd);
    assert_eq!(
        look_hold(LookGate {
            asd_asking: false,
            ..asd
        }),
        Hold::None
    );
    assert_eq!(
        look_hold(LookGate {
            asd_waits: false,
            ..asd
        }),
        Hold::None
    );
    // B16's p95 run, begun just after a look, ends within the hold of the
    // next.
    assert!(Duration::from_millis(447) < ACTIVITY_RUN_EXPECTED);
    assert!(ACTIVITY_RUN_EXPECTED < Duration::from_millis(250) + ACTIVITY_LOOK_WAIT);
}

/// The minute line's counts: a look held over several turns counts once,
/// with how long the hold kept it past due (not any wait after it); the
/// longest kept; a new minute after; a camera close forgets a held look.
#[test]
fn the_looks_held_are_counted_once_each_with_the_longest_delay() {
    let ms = Duration::from_millis;
    let mut held = HeldLooks::default();
    held.began();
    assert_eq!(held.take(), (0, Duration::ZERO));
    held.held(ms(0));
    held.held(ms(120));
    held.held(ms(228));
    held.began();
    held.began();
    held.held(ms(190));
    held.began();
    assert_eq!(held.take(), (2, ms(228)));
    assert_eq!(held.take(), (0, Duration::ZERO));
    // A look held when the minute turns is counted in the next.
    held.held(ms(100));
    assert_eq!(held.take(), (0, Duration::ZERO));
    held.began();
    assert_eq!(held.take(), (1, ms(100)));
    // The camera closes while a look is held: the first look after the
    // open is not counted, nor its long wait.
    held.held(ms(150));
    held.forget();
    held.began();
    assert_eq!(held.take(), (0, Duration::ZERO));
}

/// The looks go to the NPU only with `on` and the faces breaker closed: a
/// look is held for the activity run only then.
#[test]
fn the_looks_go_to_the_npu_only_on_with_the_breaker_closed() {
    let t0 = Instant::now();
    assert!(Npu::new(Mode::On, Box::new(|_| unreachable!()), t0).looks_on_npu(t0));
    assert!(!Npu::new(Mode::Shadow, Box::new(|_| unreachable!()), t0).looks_on_npu(t0));
    let mut npu = Npu::new(Mode::On, Box::new(|_| unreachable!()), t0);
    for _ in 0..BREAK_AFTER {
        npu.breaker
            .answered(Some(&Failure::Failed("a stand-in failure".to_owned())), t0);
    }
    assert!(npu.breaker.is_open(t0));
    assert!(!npu.looks_on_npu(t0));
    let after = npu.breaker.open_until().unwrap();
    assert!(npu.looks_on_npu(after));
}

/// The activity read's thread through a slow stand-in for pai-npu: its ask
/// is in flight (and a due look held for it) while pai-npu runs, and no
/// longer once the answer is in, or the ask has failed.
#[test]
fn the_activity_ask_is_in_flight_while_pai_npu_runs_it() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    std::thread::spawn(move || {
        for (index, stream) in listener.incoming().enumerate() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let asked: Value = serde_json::from_str(line.trim_end()).unwrap();
            assert_eq!(asked, activity_ask_line());
            let mut picture = vec![0u8; crate::doing_now::BYTES];
            reader.read_exact(&mut picture).unwrap();
            // B16's run, slowed: 300 ms.
            std::thread::sleep(Duration::from_millis(300));
            if index == 0 {
                let bytes: Vec<u8> = (0..768i16).flat_map(|_| 4096i16.to_le_bytes()).collect();
                let line = json!({
                    "ok": true,
                    "bytes": bytes.len(),
                    "tensors": [{"dims": [1, 768], "format": "i16", "quant": {"dfp": 12}}],
                });
                let mut writer = &stream;
                writeln!(writer, "{line}").unwrap();
                writer.write_all(&bytes).unwrap();
            }
            // The second ask: closed with no answer.
        }
    });
    let run = ActivityRun::default();
    let picture = vec![0u8; crate::doing_now::BYTES];
    for answered in [true, false] {
        assert_eq!(run.in_flight_for(Instant::now()), None);
        let asking = run.clone();
        let (socket, picture) = (socket.clone(), picture.clone());
        let ask = std::thread::spawn(move || {
            ask_activity_marked(&asking, &socket, &picture, ACTIVITY_WAIT)
        });
        // In flight, and 80 ms into the 300 ms run: a look then due would see
        // it end within the wait.
        let until = Instant::now() + Duration::from_secs(2);
        let in_flight = loop {
            if let Some(for_now) = run
                .in_flight_for(Instant::now())
                .filter(|for_now| *for_now >= Duration::from_millis(80))
            {
                break for_now;
            }
            assert!(
                Instant::now() < until,
                "the ask never said it was in flight"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(in_flight < Duration::from_millis(300));
        // The look loop at that moment: a due look is held.
        let gate = LookGate {
            activity_for: run.in_flight_for(Instant::now()),
            looks_on_npu: true,
            ..LookGate::default()
        };
        assert_eq!(look_hold(gate), Hold::Activity);
        let answer = ask.join().unwrap();
        assert_eq!(answer.is_ok(), answered, "{answer:?}");
        if let Ok(embedding) = answer {
            assert_eq!(embedding, vec![1.0; 768]);
        }
        // Answered or failed, the ask is no longer in flight: no look held.
        assert_eq!(run.in_flight_for(Instant::now()), None);
        let gate = LookGate {
            activity_for: run.in_flight_for(Instant::now()),
            looks_on_npu: true,
            ..LookGate::default()
        };
        assert_eq!(look_hold(gate), Hold::None);
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// pai-npu never answering (a stand-in that takes the ask and stays silent):
/// the ask fails at its wait, and is in flight until then and not after.
#[test]
fn an_activity_ask_never_answered_is_in_flight_until_its_wait() {
    let dir = tempfile_dir();
    let socket = dir.join("faces.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut picture = vec![0u8; crate::doing_now::BYTES];
            reader.read_exact(&mut picture).unwrap();
            // Silent, the connection held open well past the wait.
            std::thread::sleep(Duration::from_secs(3));
        }
    });
    let run = ActivityRun::default();
    let asking = run.clone();
    let wait = Duration::from_millis(300);
    let began = Instant::now();
    let ask = std::thread::spawn(move || {
        ask_activity_marked(&asking, &socket, &vec![0u8; crate::doing_now::BYTES], wait)
    });
    std::thread::sleep(Duration::from_millis(150));
    assert!(run.in_flight_for(Instant::now()).is_some());
    let answer = ask.join().unwrap();
    let took = began.elapsed();
    assert!(answer.is_err(), "{answer:?}");
    assert!(took >= wait && took < Duration::from_secs(2), "{took:?}");
    assert_eq!(run.in_flight_for(Instant::now()), None);
    let _ = std::fs::remove_dir_all(dir);
}
