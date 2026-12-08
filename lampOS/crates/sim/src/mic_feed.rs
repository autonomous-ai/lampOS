//! The lamp's microphone on the bus, as a real lamp has it: `mic1/audio` streams from the moment lamp-sim starts, one 20 ms block of
//! 16 kHz mono S16LE every 20 ms, whatever is feeding it. The host's microphone (`mic.rs`) and the page's (`page_audio.rs`) only
//! GIVE blocks to this feed; the feed's own clock publishes them, and a block of silence where no source has one yet. A source that
//! is late to start (ffmpeg opening a device), stutters under load, or is not connected (no page yet) therefore never leaves a hole in
//! the stream: the real voice's capture worker must deliver a block within about 80 ms of its speaker's clock starting (its
//! reference faults `ReferenceBacklog` past 8 blocks ahead, crates/voice/src/reference.rs), and it reads this topic.
//!
//! Bounds: a block waits at most [`MOST_AGE`] (200 ms) and a source that goes takes its waiting blocks with it; at most [`QUEUED`] blocks wait (200 ms): a source ahead of the clock loses its OLDEST blocks, so sound is never heard late;
//! a clock held up by the host (more than 100 ms behind) does not burst to catch up, it starts again from now.
use lamp_bus::{Bus, Published, Publisher};
use lamp_msgs::Audio;
use std::{
    collections::VecDeque,
    io,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

/// Bytes of a 20 ms block at 16 kHz, S16LE, mono.
pub const BLOCK_BYTES: usize = 320 * 2;
/// How often the microphone's publisher looks for a new subscriber (the bus's own default is 200 ms).
const NEW_SUBSCRIBER_LOOK: Duration = Duration::from_millis(2);
/// The period of the stream.
pub const PERIOD: Duration = Duration::from_millis(20);
/// Blocks waiting for the clock at most.
pub const QUEUED: usize = 10;
/// A queued block older than this is thrown away, not played as fresh sound (a stalled clock, a page that was held up).
pub const MOST_AGE: Duration = Duration::from_millis(200);
/// A clock this far behind starts again from now instead of bursting.
const MOST_BEHIND: Duration = Duration::from_millis(100);

/// A block waiting for the clock: which source gave it, when, and the sound.
struct Waiting {
    source: u64,
    at: Instant,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Queue {
    blocks: VecDeque<Waiting>,
    sources: u64,
}

/// What a source gives blocks to. Cheap to clone.
#[derive(Clone, Default)]
pub struct Feed {
    queue: Arc<Mutex<Queue>>,
}

impl Feed {
    /// A new source's identity (a page connection): its blocks are given with it, and go when it does ([`Feed::release`]).
    pub fn source(&self) -> u64 {
        self.queue.lock().map_or(0, |mut queue| {
            queue.sources += 1;
            queue.sources
        })
    }

    /// A block of sound from the anonymous source 0 (the host's microphone), as of now.
    pub fn give(&self, block: Vec<u8>) {
        self.give_from(0, block, Instant::now());
    }

    /// A block of sound (exactly [`BLOCK_BYTES`]; anything else is passed over) from `source`, captured at `at`. Past [`QUEUED`] the
    /// oldest goes.
    pub fn give_from(&self, source: u64, block: Vec<u8>, at: Instant) {
        if block.len() != BLOCK_BYTES {
            return;
        }
        if let Ok(mut queue) = self.queue.lock() {
            queue.blocks.push_back(Waiting {
                source,
                at,
                bytes: block,
            });
            while queue.blocks.len() > QUEUED {
                queue.blocks.pop_front();
            }
        }
    }

    /// A source that went (a page's connection ended or was replaced): what it gave and the clock has not taken is dropped, so
    /// the microphone is silent after it, not the last words of a page that is no longer there. Other sources' blocks stay.
    pub fn release(&self, source: u64) {
        if let Ok(mut queue) = self.queue.lock() {
            queue.blocks.retain(|waiting| waiting.source != source);
        }
    }

    /// The next block for the clock: the oldest waiting that is not older than [`MOST_AGE`], else silence. A block that waited longer
    /// (a clock held up by the host) is not heard late as if fresh: it is thrown away.
    pub fn next(&self) -> Vec<u8> {
        self.next_at(Instant::now())
    }

    /// [`Feed::next`] as of `now`.
    pub fn next_at(&self, now: Instant) -> Vec<u8> {
        if let Ok(mut queue) = self.queue.lock() {
            while let Some(waiting) = queue.blocks.pop_front() {
                if now.saturating_duration_since(waiting.at) <= MOST_AGE {
                    return waiting.bytes;
                }
            }
        }
        vec![0; BLOCK_BYTES]
    }

    /// How many blocks wait.
    pub fn waiting(&self) -> usize {
        self.queue.lock().map_or(0, |queue| queue.blocks.len())
    }
}

/// When the clock's next tick is due after one at `due`, given it is `now`: a steady 20 ms, or from now when held up too long.
pub fn after(due: Instant, now: Instant) -> Instant {
    let next = due + PERIOD;
    if now > next + MOST_BEHIND {
        now + PERIOD
    } else {
        next
    }
}

// Production and fixtures use the same declaration and subscriber discovery interval.
// The bus default is 200 ms, but the voice judges a new capture subscriber on
// its first block within about 80 ms. The folder read is cheap.
pub(crate) fn publisher(
    bus: &Bus,
    now: impl Fn() -> Instant + Send + Sync + 'static,
) -> io::Result<Publisher> {
    let bus = bus.clone().rescan_every(NEW_SUBSCRIBER_LOOK);
    bus.publisher_declared_with_cadence_clock(Audio::TOPICS[0], &Audio::declaration(), "ears", now)
}

// One actual clock iteration. Sample freshness before taking the block, then
// sample again after publication when scheduling the next iteration.
pub(crate) fn tick(
    feed: &Feed,
    publisher: &mut Publisher,
    sequence: &mut u64,
    due: Instant,
    mut now: impl FnMut() -> Instant,
) -> (Instant, io::Result<Published>) {
    let header = Audio {
        sample_rate: 16_000,
        channels: 1,
        sample_format: Audio::S16LE.to_owned(),
        sequence: *sequence,
    };
    *sequence += 1;
    let sent = header
        .block(&feed.next_at(now()))
        .map_err(io::Error::other)
        .and_then(|bytes| {
            publisher
                .publish_bytes(lamp_ipc::monotonic_us(), Audio::ENCODING, &bytes)
                .map_err(io::Error::other)
        });
    if let Err(error) = &sent {
        eprintln!("lamp-sim: the microphone's block could not be published: {error}");
    }
    (after(due, now()), sent)
}

/// Starts the stream: declares `mic1/audio` and publishes a block every 20 ms for the life of the process. The returned feed is what
/// sources give blocks to.
pub fn start(bus: &Bus) -> io::Result<Feed> {
    let mut publisher = publisher(bus, Instant::now)?;
    let feed = Feed::default();
    let source = feed.clone();
    thread::Builder::new()
        .name("microphone clock".into())
        .spawn(move || {
            let mut sequence = 0u64;
            let mut due = Instant::now();
            loop {
                let now = Instant::now();
                if due > now {
                    thread::sleep(due - now);
                }
                let (next, _) = tick(&source, &mut publisher, &mut sequence, due, Instant::now);
                due = next;
            }
        })?;
    Ok(feed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_gives_blocks_in_order_a_wrong_size_is_passed_over_and_the_oldest_goes_past_the_bound()
     {
        let feed = Feed::default();
        feed.give(vec![1; 10]);
        assert_eq!(feed.waiting(), 0);
        for n in 0..(QUEUED as u8 + 3) {
            feed.give(vec![n + 1; BLOCK_BYTES]);
        }
        assert_eq!(feed.waiting(), QUEUED);
        assert_eq!(
            feed.next()[0],
            4,
            "the first three were the oldest and went"
        );
        assert_eq!(feed.next()[0], 5);
    }

    #[test]
    fn with_no_source_the_clock_gets_silence() {
        let feed = Feed::default();
        let block = feed.next();
        assert_eq!(block.len(), BLOCK_BYTES);
        assert!(block.iter().all(|b| *b == 0));
    }

    #[test]
    fn the_clock_is_steady_and_does_not_burst_after_a_stall() {
        let start = Instant::now();
        assert_eq!(after(start, start), start + PERIOD);
        assert_eq!(
            after(start, start + Duration::from_millis(60)),
            start + PERIOD
        );
        let late = start + Duration::from_millis(500);
        assert_eq!(
            after(start, late),
            late + PERIOD,
            "a held-up clock starts again from now"
        );
    }

    #[test]
    fn a_reader_that_subscribes_after_the_start_has_a_block_within_80_ms() {
        let dir = crate::test_root().join(format!("lsm-mic-late-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bus = Bus::new(dir.join("bus")).unwrap();
        let _feed = start(&bus).unwrap();
        // The real voice's capture worker subscribes some time after the lamp is up, and is judged on its first block.
        thread::sleep(Duration::from_millis(300));
        let mut late = bus
            .subscribe_typed(Audio::TOPICS[0], "late_ears", Audio::TYPE)
            .unwrap();
        let subscribed = Instant::now();
        let got = late.recv(Duration::from_millis(80)).unwrap();
        assert!(
            got.is_some(),
            "no block within 80 ms of subscribing ({:?})",
            subscribed.elapsed()
        );
    }

    #[test]
    fn the_stream_runs_from_the_start_at_20_ms_with_silence_then_a_sources_sound() {
        let dir = crate::test_root().join(format!("lsm-mic-feed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bus = Bus::new(dir.join("bus")).unwrap();
        let mut ears = bus
            .subscribe_typed(Audio::TOPICS[0], "test_ears", Audio::TYPE)
            .unwrap();
        let feed = start(&bus).unwrap();
        let mut seen: Vec<(u64, bool)> = Vec::new();
        let began = Instant::now();
        while seen.len() < 12 && began.elapsed() < Duration::from_secs(5) {
            if seen.len() == 5 {
                feed.give(vec![7; BLOCK_BYTES]);
            }
            if let Ok(Some(message)) = ears.recv(Duration::from_millis(100)) {
                let (header, bytes) = Audio::split(&message.payload).unwrap();
                assert_eq!(
                    (header.sample_rate, header.channels, bytes.len()),
                    (16_000, 1, BLOCK_BYTES)
                );
                seen.push((header.sequence, bytes.iter().any(|b| *b != 0)));
            }
        }
        assert_eq!(seen.len(), 12, "a block every 20 ms with no source at all");
        assert!(
            seen.windows(2).all(|w| w[1].0 == w[0].0 + 1),
            "in sequence: {seen:?}"
        );
        assert!(!seen[0].1, "silence before any source");
        assert!(
            seen.iter().any(|(_, sound)| *sound),
            "the source's block came through"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_block_that_waited_past_the_age_bound_is_thrown_away_not_played_as_fresh() {
        let feed = Feed::default();
        let then = Instant::now();
        feed.give_from(0, vec![7; BLOCK_BYTES], then);
        feed.give_from(0, vec![8; BLOCK_BYTES], then + Duration::from_millis(280));
        // The clock was held up 300 ms: the first block is too old, the second is fresh.
        let now = then + Duration::from_millis(300);
        assert_eq!(feed.next_at(now)[0], 8);
        assert_eq!(feed.next_at(now), vec![0; BLOCK_BYTES], "then silence");
    }

    #[test]
    fn a_source_that_goes_takes_its_waiting_blocks_with_it_and_only_its_own() {
        let feed = Feed::default();
        let first = feed.source();
        let second = feed.source();
        let now = Instant::now();
        feed.give_from(first, vec![1; BLOCK_BYTES], now);
        feed.give_from(second, vec![2; BLOCK_BYTES], now);
        feed.release(first);
        assert_eq!(feed.waiting(), 1);
        assert_eq!(feed.next_at(now)[0], 2, "the other source's sound stays");
        assert_eq!(feed.next_at(now)[0], 0);
    }

    #[test]
    fn logical_late_subscriber_is_found_on_the_next_20_ms_tick() {
        let dir = crate::test_root().join(format!("lsm-logical-late-{}", std::process::id()));
        let bus = Bus::new(dir.join("bus")).unwrap();
        let origin = Instant::now();
        let clock = Arc::new(Mutex::new(origin));
        let discovery = Arc::clone(&clock);
        let mut publisher = publisher(&bus, move || *discovery.lock().unwrap()).unwrap();
        let feed = Feed::default();
        let mut sequence = 0;
        let (due, sent) = tick(&feed, &mut publisher, &mut sequence, origin, || origin);
        assert_eq!(sent.unwrap().delivered, 0); // Establish the first real scan.
        let mut late = bus
            .subscribe_typed(Audio::TOPICS[0], "late", Audio::TYPE)
            .unwrap();
        *clock.lock().unwrap() = due;
        let (next, sent) = tick(&feed, &mut publisher, &mut sequence, due, || due);
        assert_eq!(due - origin, PERIOD);
        assert_eq!(next - due, PERIOD);
        let sent = sent.unwrap();
        assert_eq!((sent.delivered, sent.dropped, sent.removed), (1, 0, 0));
        let message = late.recv(Duration::ZERO).unwrap().unwrap();
        let (header, bytes) = Audio::split(&message.payload).unwrap();
        assert_eq!(header.sequence, 1);
        assert_eq!(bytes, vec![0; BLOCK_BYTES]);
        assert!(late.recv(Duration::ZERO).unwrap().is_none());
        drop((late, publisher, bus));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn exact_freshness_and_cadence_thresholds_remain_strict() {
        let origin = Instant::now();
        let feed = Feed::default();
        feed.give_from(0, vec![3; BLOCK_BYTES], origin);
        feed.give_from(0, vec![4; BLOCK_BYTES], origin);
        assert_eq!(feed.next_at(origin + MOST_AGE), vec![3; BLOCK_BYTES]);
        assert_eq!(
            feed.next_at(origin + MOST_AGE + Duration::from_nanos(1)),
            vec![0; BLOCK_BYTES]
        );
        let edge = origin + PERIOD + MOST_BEHIND;
        assert_eq!(after(origin, edge), origin + PERIOD);
        assert_eq!(
            after(origin, edge + Duration::from_nanos(1)),
            edge + Duration::from_nanos(1) + PERIOD
        );
    }

    #[test]
    fn tick_samples_again_after_publication_before_resetting_due() {
        let dir = crate::test_root().join(format!("lsm-tick-samples-{}", std::process::id()));
        let bus = Bus::new(dir.join("bus")).unwrap();
        let mut ears = bus
            .subscribe_typed(Audio::TOPICS[0], "ears", Audio::TYPE)
            .unwrap();
        let origin = Instant::now();
        let mut publisher = publisher(&bus, move || origin).unwrap();
        let feed = Feed::default();
        feed.give_from(0, vec![9; BLOCK_BYTES], origin);
        let mut samples = [origin, origin + Duration::from_millis(190)].into_iter();
        let mut sequence = 0;
        let (next, sent) = tick(&feed, &mut publisher, &mut sequence, origin, || {
            samples.next().unwrap()
        });
        assert_eq!(sent.unwrap().delivered, 1);
        assert_eq!(sequence, 1);
        assert!(samples.next().is_none());
        assert_eq!(next, origin + Duration::from_millis(210));
        let message = ears.recv(Duration::ZERO).unwrap().unwrap();
        assert_eq!(
            Audio::split(&message.payload).unwrap().1,
            vec![9; BLOCK_BYTES]
        );
        drop((publisher, ears, bus));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
