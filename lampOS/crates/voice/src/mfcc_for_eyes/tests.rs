use super::*;
use std::io::Read;

/// The reference's signal, bit for bit (`tests/fixtures/mfcc/make_reference.py`): two triangle
/// waves and a linear congruential noise, its level stepping every 0.1 s. Never a voice.
fn signal(n: usize) -> Vec<i16> {
    let mut x: u64 = 12345;
    (0..n as i64)
        .map(|i| {
            let t1 = i % 61;
            let v1 = (if t1 < 31 { t1 } else { 61 - t1 }) * 400 - 6000;
            let t2 = i % 23;
            let v2 = (if t2 < 12 { t2 } else { 23 - t2 }) * 150 - 900;
            x = (1_103_515_245 * x + 12345) % (1 << 31);
            let v3 = ((x >> 16) % 2001) as i64 - 1000;
            let level = 1 + (i / 1600) % 4;
            let v = ((v1 + v2) * level).div_euclid(4) + v3;
            v.clamp(-32768, 32767) as i16
        })
        .collect()
}

#[derive(serde::Deserialize)]
struct Reference {
    samples: usize,
    first: Vec<i16>,
    frames: Vec<[f64; NUMCEP]>,
}

fn reference() -> Reference {
    serde_json::from_str(include_str!("../../tests/fixtures/mfcc/reference.json")).unwrap()
}

/// A record's parts back from its bytes.
pub(crate) fn parse(bytes: &[u8]) -> (u64, u32, Vec<[f32; NUMCEP]>) {
    let at = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
    let line = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    let n = u16::from_le_bytes(bytes[12..14].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 14 + n * NUMCEP * 4);
    let frames = (0..n)
        .map(|f| {
            let mut frame = [0.0f32; NUMCEP];
            for (c, slot) in frame.iter_mut().enumerate() {
                let at = 14 + (f * NUMCEP + c) * 4;
                *slot = f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            }
            frame
        })
        .collect();
    (at, line, frames)
}

pub(crate) fn records(outs: &[Out]) -> Vec<(u64, u32, Vec<[f32; NUMCEP]>)> {
    outs.iter()
        .filter_map(|out| match out {
            Out::Record(bytes) => Some(parse(bytes)),
            Out::Close => None,
        })
        .collect()
}

/// `samples` as 10 ms blocks from `start_us` on: each block read when its last sample came.
fn blocks(samples: &[i16], start_us: u64) -> Vec<(Vec<i16>, u64)> {
    samples
        .chunks(160)
        .enumerate()
        .map(|(i, chunk)| (chunk.to_vec(), start_us + (i as u64 + 1) * 10_000))
        .collect()
}

/// A line begun on `all[..k]`, admitted as `request`.
fn admitted(feed: &mut Feed, all: &[(Vec<i16>, u64)], k: usize, request: u64, outs: &mut Vec<Out>) {
    feed.line_began(all[..k].iter().map(|(s, at)| (s.as_slice(), *at)), outs);
    feed.line_admitted(request, all[0].1, outs);
}

#[test]
fn the_switch_is_on_only_for_on() {
    assert!(on(Some("on")));
    for value in [
        None,
        Some(""),
        Some("off"),
        Some("ON"),
        Some("1"),
        Some("true"),
    ] {
        assert!(!on(value), "{value:?}");
    }
}

#[test]
fn the_mfccs_match_python_speech_features_to_a_ten_thousandth() {
    let reference = reference();
    let sound = signal(reference.samples);
    assert_eq!(
        &sound[..8],
        &reference.first[..],
        "the made-up signal is the reference's"
    );
    // Straight through the transform, in f64.
    let mut mfcc = Mfcc::new();
    let mut emphasised = vec![f64::from(sound[0])];
    emphasised.extend(
        sound
            .windows(2)
            .map(|pair| f64::from(pair[1]) - PREEMPH * f64::from(pair[0])),
    );
    for (index, expected) in reference.frames.iter().enumerate() {
        let mut window = [0.0; WINDOW];
        window.copy_from_slice(&emphasised[index * STEP..index * STEP + WINDOW]);
        let got = mfcc.frame(&window);
        for (c, (g, e)) in got.iter().zip(expected).enumerate() {
            assert!(
                (g - e).abs() < 1e-4,
                "frame {index} coefficient {c}: {g} against {e}"
            );
        }
    }
    // And through the line machine in 10 ms blocks, as the detector takes them, sent as f32.
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    let all = blocks(&sound, 1_000_000);
    admitted(&mut feed, &all, 3, 41, &mut outs);
    for (samples, at) in &all[3..] {
        feed.heard(samples, *at, &mut outs);
    }
    let end = all.last().unwrap().1;
    feed.line_ended(end);
    feed.heard(&[0; 160], end + TAIL_US + 20_000, &mut outs);
    let sent: Vec<[f32; NUMCEP]> = records(&outs).into_iter().flat_map(|(_, _, f)| f).collect();
    assert!(sent.len() >= reference.frames.len());
    for (index, expected) in reference.frames.iter().enumerate() {
        for (c, (g, e)) in sent[index].iter().zip(expected).enumerate() {
            assert!(
                (f64::from(*g) - e).abs() < 1e-4 * e.abs().max(1.0),
                "streamed frame {index} coefficient {c}: {g} against {e}"
            );
        }
    }
}

#[test]
fn nothing_is_taken_or_sent_between_lines() {
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    for (samples, at) in blocks(&signal(3200), 0) {
        feed.heard(&samples, at, &mut outs);
    }
    assert!(outs.is_empty());
    assert!(!feed.in_line());
    assert!(!feed.in_tail());
    assert_eq!(feed.sent, 0);
}

#[test]
fn a_line_waits_for_its_admission_then_goes_as_records_of_ten_frames_with_their_times() {
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    let all = blocks(&signal(16_000), 5_000_000);
    feed.line_began(
        all[..20].iter().map(|(s, at)| (s.as_slice(), *at)),
        &mut outs,
    );
    assert!(records(&outs).is_empty(), "held until the line is admitted");
    feed.line_admitted(7, all[0].1, &mut outs);
    for (samples, at) in &all[20..60] {
        feed.heard(samples, *at, &mut outs);
    }
    let got = records(&outs);
    assert!(!got.is_empty());
    for (at, line, frames) in &got {
        assert_eq!(*line, 7);
        assert_eq!(frames.len(), BLOCK_FRAMES);
        assert_eq!((at - 5_000_000) % 10_000, 0, "{at}");
    }
    assert_eq!(
        got[0].0, 5_000_000,
        "the first window starts with the line's first sample, its read less its length"
    );
    assert_eq!(got[1].0, got[0].0 + 100_000);
}

#[test]
fn only_its_own_admission_names_a_line() {
    let all = blocks(&signal(16_000), 10_000_000);
    // A start of another kind, or an admission of a line before this one, names nothing.
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    feed.line_began(
        all[..20].iter().map(|(s, at)| (s.as_slice(), *at)),
        &mut outs,
    );
    feed.line_admitted(3, all[0].1 - 4_000_000, &mut outs);
    feed.line_admitted(4, all[60].1, &mut outs);
    for (samples, at) in &all[20..80] {
        feed.heard(samples, *at, &mut outs);
    }
    assert!(records(&outs).is_empty());
    // Its own admission does; a later one keeps the first name.
    feed.line_admitted(5, all[0].1, &mut outs);
    feed.line_admitted(6, all[0].1, &mut outs);
    let got = records(&outs);
    assert!(!got.is_empty());
    assert!(got.iter().all(|(_, line, _)| *line == 5));
}

#[test]
fn a_line_with_no_admission_sends_nothing_and_goes_after_its_tail() {
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    let all = blocks(&signal(8000), 0);
    feed.line_began(
        all[..10].iter().map(|(s, at)| (s.as_slice(), *at)),
        &mut outs,
    );
    for (samples, at) in &all[10..] {
        feed.heard(samples, *at, &mut outs);
    }
    let end = all.last().unwrap().1;
    feed.line_ended(end);
    feed.heard(&[0; 160], end + TAIL_US + 10_000, &mut outs);
    assert!(records(&outs).is_empty());
    assert!(!feed.in_line());
}

#[test]
fn a_dropped_line_goes_unsent_and_nothing_after_it_is_taken() {
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    let all = blocks(&signal(8000), 0);
    feed.line_began(
        all[..10].iter().map(|(s, at)| (s.as_slice(), *at)),
        &mut outs,
    );
    feed.line_dropped();
    assert!(!feed.in_line());
    feed.line_admitted(9, all[0].1, &mut outs);
    for (samples, at) in &all[10..] {
        feed.heard(samples, *at, &mut outs);
    }
    assert!(outs.is_empty());
    // A drop after the line's end keeps its tail.
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    admitted(&mut feed, &all, 10, 2, &mut outs);
    feed.line_ended(all[9].1);
    feed.line_dropped();
    assert!(feed.in_tail());
}

#[test]
fn a_cancel_in_the_tail_drops_the_tail_unsent() {
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    let all = blocks(&signal(16_000), 0);
    admitted(&mut feed, &all, 1, 3, &mut outs);
    for (samples, at) in &all[1..50] {
        feed.heard(samples, *at, &mut outs);
    }
    feed.line_ended(all[49].1);
    for (samples, at) in &all[50..60] {
        feed.heard(samples, *at, &mut outs);
    }
    assert!(feed.in_tail());
    let before = records(&outs).len();
    // A hand Stop or the shutdown's last words in the tail: the tail goes, unsent.
    feed.line_cancelled();
    assert!(!feed.in_line());
    for (samples, at) in &all[60..] {
        feed.heard(samples, *at, &mut outs);
    }
    assert_eq!(records(&outs).len(), before, "nothing of the tail is sent");
    let last = records(&outs)
        .iter()
        .map(|(at, _, f)| at + (f.len() as u64 - 1) * 10_000)
        .max()
        .unwrap_or(0);
    assert!(last <= all[49].1, "nothing past the line's end: {last}");
    // With no line, a cancel changes nothing.
    feed.line_cancelled();
    assert!(!feed.in_line());
}

#[test]
fn a_line_longer_than_the_most_is_cut() {
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    let all = blocks(&signal(160 * 3), 0);
    admitted(&mut feed, &all, 3, 1, &mut outs);
    let mut at = all[2].1;
    while at < MOST_LINE_US + 20_000 {
        at += 10_000;
        feed.heard(&[100; 160], at, &mut outs);
    }
    assert!(!feed.in_line());
    assert_eq!(outs.last(), Some(&Out::Close));
}

#[test]
fn the_tail_goes_on_half_a_second_after_the_line_ends_and_no_further() {
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    let all = blocks(&signal(16_000 * 2), 0);
    admitted(&mut feed, &all, 1, 3, &mut outs);
    for (samples, at) in &all[1..100] {
        feed.heard(samples, *at, &mut outs);
    }
    feed.line_ended(all[99].1);
    assert!(feed.in_tail());
    let before = records(&outs).len();
    for (samples, at) in &all[100..140] {
        feed.heard(samples, *at, &mut outs);
    }
    assert_eq!(
        records(&outs).len(),
        before,
        "the tail is held until it ends"
    );
    for (samples, at) in &all[140..] {
        feed.heard(samples, *at, &mut outs);
    }
    assert!(!feed.in_line());
    let last = records(&outs)
        .iter()
        .map(|(at, _, f)| at + (f.len() as u64 - 1) * 10_000)
        .max()
        .unwrap();
    assert!(last <= all[99].1 + TAIL_US, "{last}");
    assert!(last >= all[99].1 + TAIL_US - 40_000, "{last}");
}

#[test]
fn the_lamps_own_sound_ends_the_tail_before_it() {
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    let all = blocks(&signal(16_000), 0);
    admitted(&mut feed, &all, 1, 3, &mut outs);
    for (samples, at) in &all[1..50] {
        feed.heard(samples, *at, &mut outs);
    }
    feed.line_ended(all[49].1);
    feed.heard(&all[50].0, all[50].1, &mut outs);
    feed.own_sound(&mut outs);
    assert!(!feed.in_line());
    let last = records(&outs)
        .iter()
        .map(|(at, _, f)| at + (f.len() as u64 - 1) * 10_000)
        .max()
        .unwrap();
    assert!(last < all[50].1, "nothing of the lamp's own sound");
    // With no tail, its own sound changes nothing.
    feed.own_sound(&mut outs);
    assert!(!feed.in_line());
}

#[test]
fn a_new_line_in_the_last_ones_tail_sends_each_window_time_once() {
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    let all = blocks(&signal(16_000 * 2), 0);
    admitted(&mut feed, &all, 1, 1, &mut outs);
    for (samples, at) in &all[1..60] {
        feed.heard(samples, *at, &mut outs);
    }
    feed.line_ended(all[59].1);
    for (samples, at) in &all[60..70] {
        feed.heard(samples, *at, &mut outs);
    }
    // The next line begins in the tail, its pre-roll from block 64 on.
    feed.line_began(
        all[64..72].iter().map(|(s, at)| (s.as_slice(), *at)),
        &mut outs,
    );
    feed.line_admitted(2, all[64].1, &mut outs);
    for (samples, at) in &all[72..120] {
        feed.heard(samples, *at, &mut outs);
    }
    let got = records(&outs);
    let mut times: Vec<u64> = got
        .iter()
        .flat_map(|(at, _, f)| (0..f.len() as u64).map(move |i| at + i * 10_000))
        .collect();
    let n = times.len();
    times.sort_unstable();
    times.dedup();
    assert_eq!(times.len(), n, "no window time twice");
    assert!(got.iter().any(|(_, line, _)| *line == 1));
    assert!(got.iter().any(|(_, line, _)| *line == 2));
}

#[test]
fn a_window_is_stamped_from_alsas_delay_when_known() {
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    let all = blocks(&signal(4000), 1_000_000);
    for (_, read) in &all {
        feed.stamp(*read, read - 37_000);
    }
    admitted(&mut feed, &all, 3, 1, &mut outs);
    for (samples, at) in &all[3..] {
        feed.heard(samples, *at, &mut outs);
    }
    assert_eq!(records(&outs)[0].0, all[0].1 - 37_000);
}

#[test]
fn a_mute_a_privacy_change_or_a_break_ends_the_stream_at_once_and_drops_what_is_held() {
    let all = blocks(&signal(4800), 0);
    // A mute with no line in hand still closes the reader.
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    feed.close(&mut outs);
    assert_eq!(outs, vec![Out::Close]);
    // A mute in a line.
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    admitted(&mut feed, &all, 5, 9, &mut outs);
    feed.close(&mut outs);
    assert_eq!(outs.last(), Some(&Out::Close));
    assert!(!feed.in_line());
    let sent_before = records(&outs).len();
    feed.heard(&all[6].0, all[6].1, &mut outs);
    assert_eq!(records(&outs).len(), sent_before, "nothing after the close");
    // A privacy change.
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    feed.privacy(1, &mut outs);
    feed.line_began(
        all[..5].iter().map(|(s, at)| (s.as_slice(), *at)),
        &mut outs,
    );
    feed.privacy(1, &mut outs);
    assert!(feed.in_line(), "the same generation goes on");
    feed.privacy(2, &mut outs);
    assert_eq!(outs.last(), Some(&Out::Close));
    assert!(!feed.in_line());
    // A break in the sound.
    let mut feed = Feed::new();
    let mut outs = Vec::new();
    admitted(&mut feed, &all, 5, 4, &mut outs);
    feed.heard(&all[6].0, all[4].1 + GAP_US + 30_000, &mut outs);
    assert_eq!(outs.last(), Some(&Out::Close));
    assert!(!feed.in_line());
}

#[test]
fn a_record_is_its_time_its_line_its_count_and_its_frames_little_endian() {
    let frame = [1.5f32; NUMCEP];
    let bytes = record(0x0102_0304_0506_0708, 0x0A0B_0C0D, &[frame, frame]);
    assert_eq!(&bytes[0..8], &[8, 7, 6, 5, 4, 3, 2, 1]);
    assert_eq!(&bytes[8..12], &[0x0D, 0x0C, 0x0B, 0x0A]);
    assert_eq!(&bytes[12..14], &[2, 0]);
    assert_eq!(bytes.len(), 14 + 2 * NUMCEP * 4);
    assert_eq!(&bytes[14..18], &1.5f32.to_le_bytes());
}

/// A short folder for a test's socket (macOS keeps socket paths under 104 bytes).
fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("mfcc-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path
}

/// Reads what comes until the stream ends, or `within` passes.
fn read_until_end(stream: &mut UnixStream, within: Duration) -> (Vec<u8>, bool) {
    // A closed connection may refuse a timeout on macOS: then it reads its end at once.
    let _ = stream.set_read_timeout(Some(within));
    let mut got = Vec::new();
    let ended = stream.read_to_end(&mut got).is_ok();
    (got, ended)
}

#[test]
fn only_a_reader_the_check_allows_gets_records_and_a_wrong_peer_is_refused() {
    // Refused: the check says no; the connector is closed and reads nothing.
    let dir = folder("refused");
    let socket = dir.join("m.sock");
    let running = start(&dir, &socket, Arc::new(|_: &UnixStream| false), None).unwrap();
    let mut stranger = UnixStream::connect(&socket).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    pass(&running, vec![Out::Record(record(1, 2, &[[0.0; NUMCEP]]))]);
    let (got, _) = read_until_end(&mut stranger, Duration::from_millis(500));
    assert!(got.is_empty(), "a refused peer reads nothing");
    assert_eq!(running.counts.lock().unwrap().refused, 1);
    let _ = std::fs::remove_dir_all(&dir);

    // Allowed: the reader gets the record, and a second reader at the same time is refused.
    let dir = folder("allowed");
    let socket = dir.join("m.sock");
    let running = start(&dir, &socket, Arc::new(|_: &UnixStream| true), None).unwrap();
    let mut eyes = UnixStream::connect(&socket).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let mut second = UnixStream::connect(&socket).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let sent = record(77, 5, &[[2.0; NUMCEP]]);
    pass(&running, vec![Out::Record(sent.clone())]);
    eyes.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut got = vec![0u8; sent.len()];
    eyes.read_exact(&mut got).unwrap();
    assert_eq!(got, sent);
    let (extra, _) = read_until_end(&mut second, Duration::from_millis(300));
    assert!(extra.is_empty(), "one reader at a time");
    assert_eq!(running.counts.lock().unwrap().second, 1);

    // A close ends the reader's connection in that call.
    pass(&running, vec![Out::Close]);
    let (rest, ended) = read_until_end(&mut eyes, Duration::from_millis(100));
    assert!(rest.is_empty());
    assert!(ended, "the connection ended at the close, not later");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_close_with_a_full_queue_is_never_dropped_and_what_waits_goes_unsent() {
    let dir = folder("full");
    let socket = dir.join("m.sock");
    let running = start(&dir, &socket, Arc::new(|_: &UnixStream| true), None).unwrap();
    let mut eyes = UnixStream::connect(&socket).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    // A reader that reads nothing: the socket fills, then the queue.
    let frames = [[3.0f32; NUMCEP]; BLOCK_FRAMES];
    let one = record(1, 1, &frames).len();
    let many = RECORDS_HELD * 4;
    pass(
        &running,
        (0..many)
            .map(|i| Out::Record(record(i as u64, 1, &frames)))
            .collect(),
    );
    pass(&running, vec![Out::Close]);
    let (got, ended) = read_until_end(&mut eyes, Duration::from_secs(1));
    assert!(ended, "the close came, queue full or not");
    assert!(
        got.len() < (RECORDS_HELD / 2) * one,
        "only what was already in the socket: {} bytes of {}",
        got.len(),
        many * one
    );
    // A record made before the close is never written after it.
    std::thread::sleep(Duration::from_millis(200));
    let mut next = UnixStream::connect(&socket).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let (late, _) = read_until_end(&mut next, Duration::from_millis(300));
    assert!(late.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_reader_that_hangs_up_frees_the_slot_for_the_next() {
    let dir = folder("hangup");
    let socket = dir.join("m.sock");
    let running = start(&dir, &socket, Arc::new(|_: &UnixStream| true), None).unwrap();
    let first = UnixStream::connect(&socket).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    drop(first);
    std::thread::sleep(Duration::from_millis(200));
    let mut next = UnixStream::connect(&socket).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let sent = record(9, 9, &[[4.0; NUMCEP]]);
    pass(&running, vec![Out::Record(sent.clone())]);
    next.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut got = vec![0u8; sent.len()];
    next.read_exact(&mut got).unwrap();
    assert_eq!(
        got, sent,
        "the next reader is served with no write failing first"
    );
    assert_eq!(running.counts.lock().unwrap().second, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_folder_and_socket_are_closed_to_others_and_a_group_that_cannot_be_given_refuses() {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder("modes");
    let socket = dir.join("m.sock");
    let _running = start(&dir, &socket, Arc::new(|_: &UnixStream| false), None).unwrap();
    assert_eq!(
        std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o750
    );
    assert_eq!(
        std::fs::metadata(&socket).unwrap().permissions().mode() & 0o777,
        0o660
    );
    let _ = std::fs::remove_dir_all(&dir);
    // A group this process may not give (not root): refused, no socket left.
    if rustix::process::geteuid().is_root() {
        return;
    }
    let dir = folder("chown");
    let socket = dir.join("m.sock");
    let refused = start(&dir, &socket, Arc::new(|_: &UnixStream| true), Some((1, 1)));
    assert!(refused.is_err());
    assert!(!socket.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lampos_ids_come_from_passwd() {
    let passwd =
        "root:x:0:0:root:/root:/bin/bash\nlampos:x:998:997::/var/lib/lampos:/usr/sbin/nologin\n";
    assert_eq!(ids_in_passwd(passwd, "lampos"), Some((998, 997)));
    assert_eq!(ids_in_passwd(passwd, "nobody"), None);
}

#[test]
fn the_live_detector_drops_the_eyes_line_on_every_clear_reset_and_fault() {
    use crate::activity::{Activity, ObservedAudio, TurnDetector};
    let block = |sequence: u64| ObservedAudio {
        sequence,
        captured_at_us: 1_000_000 + sequence * 10_000,
        samples: [500; 160],
    };
    // Drives a detector into a line, as the coordinator's heard path does.
    let into_line = |detector: &mut TurnDetector, from: u64| -> u64 {
        let mut sequence = from;
        loop {
            sequence += 1;
            if let Activity::Start(blocks) = detector.push(block(sequence), 0.99) {
                line_began(blocks.iter().map(|b| (&b.samples[..], b.captured_at_us)));
                return sequence;
            }
        }
    };
    test_on();
    // A let-go (`clear_prospective`, as the loop calls it).
    let mut detector = TurnDetector::default();
    detector.set_feeds_eyes(true);
    let at = into_line(&mut detector, 0);
    assert!(test_take().1);
    detector.clear_prospective();
    assert!(!test_take().1, "let go: the eyes' line goes");
    // A reset (a capture gap's resume, a run's end).
    let at = into_line(&mut detector, at + 100);
    assert!(test_take().1);
    detector.reset();
    assert!(!test_take().1, "reset: the eyes' line goes");
    // A masked block (`suppress`, the lamp's own sound).
    let at = into_line(&mut detector, at + 100);
    detector.suppress(&block(at + 1), 0.99).unwrap();
    assert!(!test_take().1, "masked: the eyes' line goes");
    // The 120 s fault.
    let mut at = into_line(&mut detector, at + 100);
    loop {
        at += 1;
        if let Activity::Fault(_) = detector.push(block(at), 0.99) {
            break;
        }
    }
    assert!(!test_take().1, "the fault: the eyes' line goes");
    // Another detector never touches the eyes' line.
    let mut other = TurnDetector::default();
    let _ = into_line(&mut other, at + 100);
    assert!(test_take().1);
    other.clear_prospective();
    assert!(test_take().1, "only the live detector speaks for the eyes");
}

#[test]
fn the_detectors_outputs_are_the_same_with_the_eyes_hook_and_the_switch_off() {
    use crate::activity::{ObservedAudio, TurnDetector};
    // No test feed on this thread, and the switch unset: the hook reaches nothing.
    assert!(!on(std::env::var(ENVIRONMENT).ok().as_deref()));
    let mut plain = TurnDetector::default();
    let mut hooked = TurnDetector::default();
    hooked.set_feeds_eyes(true);
    let mut sequence = 0u64;
    let mut step = |plain: &mut TurnDetector, hooked: &mut TurnDetector, score: f32| {
        sequence += 1;
        let block = ObservedAudio {
            sequence,
            captured_at_us: 1_000_000 + sequence * 10_000,
            samples: [(sequence % 300) as i16; 160],
        };
        let a = format!("{:?}", plain.push(block.clone(), score));
        let b = format!("{:?}", hooked.push(block, score));
        assert_eq!(a, b, "block {sequence}");
    };
    // A line a hand Stop abandons mid-line (`abandon_input`, the Stop hook),
    // a line to its end, a line let go, a line reset, and the 120 s fault.
    for _ in 0..30 {
        step(&mut plain, &mut hooked, 0.99);
    }
    plain.abandon_input(1_300_000);
    hooked.abandon_input(1_300_000);
    for _ in 0..30 {
        step(&mut plain, &mut hooked, 0.99);
    }
    for _ in 0..200 {
        step(&mut plain, &mut hooked, 0.0);
    }
    for _ in 0..20 {
        step(&mut plain, &mut hooked, 0.99);
    }
    plain.clear_prospective();
    hooked.clear_prospective();
    for _ in 0..20 {
        step(&mut plain, &mut hooked, 0.99);
    }
    plain.reset();
    hooked.reset();
    for _ in 0..(crate::activity::MAX_UTTERANCE_BLOCKS as usize + 50) {
        step(&mut plain, &mut hooked, 0.99);
    }
    for _ in 0..200 {
        step(&mut plain, &mut hooked, 0.0);
    }
}
