//! The browser as the lamp's microphone and speaker (`lamp-sim run --page-audio`): a team on a Mac, or in a container,
//! has no host microphone for the lamp, so the virtual lamp's page captures it (getUserMedia) and plays the lamp's sound
//! (WebAudio). This is lamp-sim's half: ONE private Unix socket, `DIR/page-audio.sock` (the folder is 0700, the socket is
//! made 0600), that the twin's server holds for the page. Nothing else may connect: the page's own websocket answers only
//! with its token.
//!
//! Frames, both ways: one byte of kind, four bytes of length (little endian), the payload. At most [`MOST_PAYLOAD`] bytes.
//! - kind 1, page to lamp: microphone sound, S16LE mono at 16 kHz, any whole number of samples. lamp-sim cuts it into the
//!   20 ms blocks of `mic1/audio` (`lamp_msgs::Audio`, as the host's microphone makes them, `mic.rs`). A page that sends
//!   faster than real time is not waited for: sound past 200 ms ahead of the clock is dropped and counted, so a stuck
//!   page cannot flood the bus.
//! - kind 2, lamp to page: the voice's sound from `speaker1/play`, S16LE mono at 24 kHz, as the voice writes it (10 ms
//!   blocks, `bus_speaker.rs`). Blocks of only zeros (the voice's clock between answers) are not sent.
//!
//! One page at a time: a new connection replaces the old one. When no page is connected the microphone is silent (the feed's silence, `mic_feed.rs`) and the speaker's sound goes nowhere, as a lamp with its microphone off and its speaker unplugged.
use crate::keys::wipe_bytes;
use crate::mic_feed::Feed;
use lamp_bus::Bus;
use lamp_msgs::Audio;
use std::{
    io::{self, Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixListener, net::UnixStream},
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

/// Kinds of frame.
pub const MIC: u8 = 1;
pub const SPEAKER: u8 = 2;
/// The largest payload of a frame: 64 KiB, about 2 s of the microphone's sound.
pub const MOST_PAYLOAD: usize = 64 * 1024;
/// Bytes of a 20 ms block at 16 kHz, S16LE, mono.
pub const BLOCK_BYTES: usize = 320 * 2;
/// The most sound taken ahead of the clock.
pub const AHEAD: Duration = Duration::from_millis(200);
/// How long the speaker's receive waits.
const WAIT: Duration = Duration::from_millis(100);
const RETRY_WAIT: Duration = Duration::from_millis(500);

/// A frame's bytes: kind, length, payload.
pub fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + payload.len());
    out.push(kind);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// The next frame from `reader`: `None` at a clean end, an error for a frame cut short or over [`MOST_PAYLOAD`].
pub fn read_frame(reader: &mut dyn Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0u8; 5];
    match reader.read_exact(&mut head) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let length = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if length > MOST_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("a frame of {length} bytes is over {MOST_PAYLOAD}"),
        ));
    }
    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload)?;
    Ok(Some((head[0], payload)))
}

/// Cuts what the page sends into 20 ms blocks and keeps it near real time.
#[derive(Debug, Default)]
pub struct Blocks {
    pending: Vec<u8>,
    /// When the first block of this stream was due, and how many have been given since.
    started: Option<Instant>,
    given: u64,
    pub dropped: u64,
}

impl Blocks {
    /// Whole blocks from `bytes` (a trailing odd byte is kept for the next call, so a sample is never split), those that
    /// are due by `now` plus [`AHEAD`]; the rest are dropped and counted. A stream quiet for over a second starts again.
    pub fn push(&mut self, bytes: &[u8], now: Instant) -> Vec<Vec<u8>> {
        self.pending.extend_from_slice(bytes);
        let mut out = Vec::new();
        while self.pending.len() >= BLOCK_BYTES {
            let block: Vec<u8> = self.pending.drain(..BLOCK_BYTES).collect();
            let started = *self.started.get_or_insert(now);
            let due = started + Duration::from_millis(20 * self.given);
            if now > due + Duration::from_secs(1) {
                // The page paused (a tab in the background): the clock starts from this block.
                self.started = Some(now);
                self.given = 0;
            }
            let started = self.started.unwrap_or(now);
            let due = started + Duration::from_millis(20 * self.given);
            if due > now + AHEAD {
                self.dropped += 1;
                continue;
            }
            self.given += 1;
            out.push(block);
        }
        out
    }

    /// A page that went away: what it half sent is forgotten, and the clock starts again with the next.
    pub fn reset(&mut self) {
        wipe_bytes(&mut self.pending);
        self.pending.clear();
        self.started = None;
        self.given = 0;
    }
}

type Page = Arc<Mutex<Option<UnixStream>>>;

/// Serves the socket at `path` until the process ends: the microphone's blocks go on `mic1/audio`, the voice's sound
/// goes to the connected page. Returns an error only when the socket cannot be made.
pub fn serve(bus: &Bus, feed: &Feed, path: &Path) -> io::Result<()> {
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    let page: Page = Arc::new(Mutex::new(None));
    // The speaker: the voice's sound to whichever page is connected.
    {
        let bus = bus.clone();
        let page = Arc::clone(&page);
        thread::Builder::new()
            .name("page speaker".into())
            .spawn(move || speaker(&bus, &page))?;
    }
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        // A new page replaces the old one: its socket is shut so its reader ends.
        if let Ok(mut held) = page.lock() {
            if let Some(old) = held.take() {
                let _ = old.shutdown(std::net::Shutdown::Both);
            }
            match stream.try_clone() {
                Ok(writer) => *held = Some(writer),
                Err(_) => continue,
            }
        }
        eprintln!("lamp-sim: a page is the lamp's microphone and speaker");
        let mut reader = stream;
        let mut blocks = Blocks::default();
        let source = feed.source(); // this connection's sound goes with it
        loop {
            match read_frame(&mut reader) {
                Ok(Some((MIC, payload))) => {
                    let now = Instant::now();
                    for block in blocks.push(&payload, now) {
                        // The microphone feed's clock publishes it (mic_feed.rs).
                        feed.give_from(source, block, now);
                    }
                }
                Ok(Some(_)) => {} // a kind lamp-sim does not know: passed over
                Ok(None) => break,
                Err(error) => {
                    eprintln!("lamp-sim: the page's audio ended: {error}");
                    break;
                }
            }
        }
        if blocks.dropped > 0 {
            eprintln!(
                "lamp-sim: {} blocks of the page's microphone came faster than real time and were dropped",
                blocks.dropped
            );
        }
        blocks.reset();
        feed.release(source); // what the clock has not taken is not the lamp's hearing any more
        if let Ok(mut held) = page.lock() {
            *held = None;
        }
        eprintln!("lamp-sim: the page is gone: the lamp's microphone is silent");
    }
    Ok(())
}

/// The voice's blocks (`speaker1/play`, 24 kHz) to the connected page, zeros skipped.
fn speaker(bus: &Bus, page: &Page) {
    // A silent lamp sends the page no sound (voice.rs `silent`): the page's microphone still works.
    if crate::voice::silent() {
        return;
    }
    loop {
        let mut blocks =
            match bus.subscribe_typed(crate::bus_speaker::TOPIC, "sim_page_speaker", Audio::TYPE) {
                Ok(blocks) => blocks,
                Err(error) => {
                    eprintln!(
                        "lamp-sim: the page's speaker cannot subscribe ({error}); trying again"
                    );
                    thread::sleep(RETRY_WAIT);
                    continue;
                }
            };
        loop {
            match blocks.recv(WAIT) {
                Ok(Some(message)) => {
                    let Ok((header, bytes)) = Audio::split(&message.payload) else {
                        continue;
                    };
                    if header.sample_rate != Audio::SPEAKER_SAMPLE_RATE
                        || header.channels != 1
                        || header.sample_format != Audio::S16LE
                        || bytes.len() % 2 != 0
                        || bytes.iter().all(|byte| *byte == 0)
                    {
                        continue;
                    }
                    let bytes = frame(SPEAKER, bytes);
                    if let Ok(mut held) = page.lock()
                        && let Some(stream) = held.as_mut()
                    {
                        // A page that cannot take it now is not waited for (a short write timeout): a stuck page must not
                        // hold the voice's blocks.
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(50)));
                        if stream.write_all(&bytes).is_err() {
                            *held = None;
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    eprintln!("lamp-sim: the page's speaker lost the bus ({error}); looking again");
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    fn silence(ms: usize) -> Vec<u8> {
        vec![1u8; 32 * ms]
    }

    #[test]
    fn a_frame_round_trips_and_a_cut_or_oversize_one_is_an_error() {
        let bytes = frame(MIC, &[1, 2, 3, 4]);
        assert_eq!(bytes, [1, 4, 0, 0, 0, 1, 2, 3, 4]);
        assert_eq!(
            read_frame(&mut &bytes[..]).unwrap(),
            Some((MIC, vec![1, 2, 3, 4]))
        );
        assert_eq!(read_frame(&mut &b""[..]).unwrap(), None);
        assert!(read_frame(&mut &bytes[..7]).is_err(), "a frame cut short");
        let mut huge = vec![MIC];
        huge.extend_from_slice(&((MOST_PAYLOAD as u32) + 1).to_le_bytes());
        assert!(read_frame(&mut &huge[..]).is_err());
    }

    #[test]
    fn sound_is_cut_into_20_ms_blocks_and_an_odd_remainder_waits() {
        let mut blocks = Blocks::default();
        let now = Instant::now();
        assert!(blocks.push(&silence(10), now).is_empty());
        let out = blocks.push(&silence(10), now);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].len(), BLOCK_BYTES);
        // 7 bytes over a block: the block comes, the 7 wait, and no sample is split by the cut.
        let mut more = silence(20);
        more.extend_from_slice(&[9; 7]);
        assert_eq!(blocks.push(&more, now).len(), 1);
        assert_eq!(blocks.pending.len(), 7);
    }

    #[test]
    fn a_page_faster_than_real_time_is_dropped_past_200_ms_and_counted() {
        let mut blocks = Blocks::default();
        let now = Instant::now();
        // 2 s of sound at once: only what is due within 200 ms (10 blocks plus the first) comes.
        let out = blocks.push(&silence(2000), now);
        assert!((10..=12).contains(&out.len()), "{}", out.len());
        assert_eq!(out.len() as u64 + blocks.dropped, 100);
        // Real time later the clock has caught up, and more is taken.
        assert!(
            !blocks
                .push(&silence(200), now + Duration::from_secs(2))
                .is_empty()
        );
    }

    #[test]
    fn a_page_that_paused_starts_the_clock_again_and_a_gone_page_is_forgotten() {
        let mut blocks = Blocks::default();
        let now = Instant::now();
        blocks.push(&silence(100), now);
        let later = now + Duration::from_secs(30);
        assert_eq!(
            blocks.push(&silence(100), later).len(),
            5,
            "no block of a pause is dropped"
        );
        assert_eq!(blocks.dropped, 0);
        blocks.push(&[1u8; 5], later);
        blocks.reset();
        assert!(blocks.pending.is_empty());
    }

    #[test]
    fn the_socket_takes_the_microphone_in_and_gives_the_voices_sound_out() {
        // A developer's silent shell: the lamp rightly gives the page no sound.
        if crate::voice::silent() {
            return;
        }
        let dir = crate::test_root().join(format!("lsm-page-audio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bus = Bus::new(dir.join("bus")).unwrap();
        let mut ears = bus
            .subscribe_typed(Audio::TOPICS[0], "test_ears", Audio::TYPE)
            .unwrap();
        let feed = crate::mic_feed::start(&bus).unwrap();
        let path = dir.join("page-audio.sock");
        {
            let (bus, path) = (bus.clone(), path.clone());
            thread::spawn(move || {
                let _ = serve(&bus, &feed, &path);
            });
        }
        let until = Instant::now() + Duration::from_secs(3);
        while !path.exists() && Instant::now() < until {
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let mut page = UnixStream::connect(&path).unwrap();
        // Microphone in, as a page sends it, again and again until the stream carries it: the feed may rightly drop a
        // block (one that waited over 200 ms on a held-up host, or fell on a reader's full queue), and a macOS runner
        // once and again heard only one of two sent once.
        let until = Instant::now() + Duration::from_secs(20);
        let mut sounds = 0;
        while sounds < 2 && Instant::now() < until {
            page.write_all(&frame(MIC, &vec![3u8; BLOCK_BYTES * 2]))
                .unwrap();
            let sent = Instant::now();
            while sounds < 2 && sent.elapsed() < Duration::from_millis(200) {
                if let Ok(Some(message)) = ears.recv(Duration::from_millis(100)) {
                    let (header, bytes) = Audio::split(&message.payload).unwrap();
                    assert_eq!(
                        (header.sample_rate, header.channels, bytes.len()),
                        (16_000, 1, BLOCK_BYTES)
                    );
                    if bytes.iter().all(|b| *b == 3) {
                        sounds += 1;
                    }
                }
            }
        }
        assert!(sounds >= 2, "the page's blocks reached mic1/audio");
        // The voice's sound out: a block of sound reaches the page, a block of zeros does not.
        let mut voice = bus
            .publisher_declared(
                crate::bus_speaker::TOPIC,
                &Audio::speaker_declaration(),
                "voice",
            )
            .unwrap();
        let speaker_block = |sequence: u64, fill: u8| {
            Audio {
                sample_rate: Audio::SPEAKER_SAMPLE_RATE,
                channels: 1,
                sample_format: Audio::S16LE.to_owned(),
                sequence,
            }
            .block(&vec![fill; 480])
            .unwrap()
        };
        page.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut got = None;
        while got.is_none() && Instant::now() < until + Duration::from_secs(3) {
            voice
                .publish_bytes(
                    lamp_ipc::monotonic_us(),
                    Audio::ENCODING,
                    &speaker_block(0, 0),
                )
                .unwrap();
            voice
                .publish_bytes(
                    lamp_ipc::monotonic_us(),
                    Audio::ENCODING,
                    &speaker_block(1, 5),
                )
                .unwrap();
            thread::sleep(Duration::from_millis(100));
            page.set_read_timeout(Some(Duration::from_millis(200)))
                .unwrap();
            if let Ok(Some(found)) = read_frame(&mut page) {
                got = Some(found);
            }
        }
        let (kind, payload) = got.expect("the voice's sound reached the page");
        assert_eq!(
            (kind, payload.len(), payload.iter().all(|b| *b == 5)),
            (SPEAKER, 480, true),
            "zeros are not sent"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
