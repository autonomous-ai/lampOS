//! Private, best-effort numeric observer evidence; never conversation authority.
//!
//! Only the explicitly Record-gated owner calls `Recorder::start(session_output)`.
//! It creates session_output/asker-first exclusively. The caller owns the audited,
//! fixed-size numeric Row schema: Serialize + Copy alone cannot enforce privacy.
//! No row is serialized, allocated, logged or written by `submit`.
use rtrb::{Consumer, Producer, RingBuffer};
use serde::Serialize;
use std::{
    fs::File,
    io::{self, Seek, SeekFrom, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread::{self, Thread},
    time::{Duration, Instant},
};

const QUEUE_CAPACITY: usize = 64;
const ROWS_PER_SECOND: usize = 200;
const SECOND_US: u64 = 1_000_000;
const SEGMENTS: usize = 4;
const SEGMENT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_RECORD_BYTES: usize = 4096;
pub(crate) const FINISH_WAIT: Duration = Duration::from_millis(500);

/// Content-free counters. Live snapshots can straddle a producer/writer update;
/// neither an acknowledgement nor consecutive sequences assert complete history.
/// Counters saturate; sequence exhaustion closes admission rather than wrapping.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub(crate) struct Report {
    pub attempted_rows: u64,
    pub accepted_rows: u64,
    pub written_rows: u64,
    pub dropped_rows: u64,
    pub rate_limited_rows: u64,
    pub queue_full_rows: u64,
    pub unavailable_rows: u64,
    pub serialization_failed_rows: u64,
    pub unwritten_rows: u64,
    pub rotations: u64,
    pub counter_exhausted: bool,
    pub writer_failed: bool,
    pub writer_finished: bool,
    pub finish_attempted: bool,
    pub acknowledged: bool,
    pub degraded: bool,
    pub complete_evidence: bool,
    pub history_is_rolling: bool,
}

#[derive(Default)]
struct Health {
    attempted: AtomicU64,
    accepted: AtomicU64,
    rejected: AtomicU64,
    rate_limited: AtomicU64,
    queue_full: AtomicU64,
    unavailable: AtomicU64,
    serialization_failed: AtomicU64,
    written: AtomicU64,
    rotations: AtomicU64,
    exhausted: AtomicBool,
    failed: AtomicBool,
    finished: AtomicBool,
    closed: AtomicBool,
}
impl Health {
    fn report(&self, finish_attempted: bool, acknowledged: bool) -> Report {
        let written_rows = self.written.load(Ordering::Acquire);
        let accepted_rows = self.accepted.load(Ordering::Acquire);
        let serialization_failed_rows = self.serialization_failed.load(Ordering::Acquire);
        let writer_failed = self.failed.load(Ordering::Acquire);
        let unwritten_rows = accepted_rows.saturating_sub(written_rows);
        let dropped_rows = self
            .rejected
            .load(Ordering::Acquire)
            .saturating_add(if writer_failed {
                // Includes accepted rows abandoned when the worker fails.
                unwritten_rows
            } else {
                serialization_failed_rows
            });
        Report {
            attempted_rows: self.attempted.load(Ordering::Acquire),
            accepted_rows,
            written_rows,
            dropped_rows,
            rate_limited_rows: self.rate_limited.load(Ordering::Acquire),
            queue_full_rows: self.queue_full.load(Ordering::Acquire),
            unavailable_rows: self.unavailable.load(Ordering::Acquire),
            serialization_failed_rows,
            unwritten_rows,
            rotations: self.rotations.load(Ordering::Acquire),
            counter_exhausted: self.exhausted.load(Ordering::Acquire),
            writer_failed,
            writer_finished: self.finished.load(Ordering::Acquire),
            finish_attempted,
            acknowledged,
            degraded: writer_failed || dropped_rows != 0 || (finish_attempted && !acknowledged),
            complete_evidence: false,
            history_is_rolling: true,
        }
    }
}

#[derive(Serialize)]
struct Packet<T> {
    attempt_sequence: u64,
    at_us: u64,
    submission_dropped_before: u64,
    rate_limited_before: u64,
    queue_full_before: u64,
    row: T,
}

/// One producer and one detached writer. Storage is independent of service trace.
pub(crate) struct Recorder<T: Serialize + Copy + Send + 'static> {
    queue: Option<Producer<Packet<T>>>,
    shared: Arc<Health>,
    writer: Thread,
    done: mpsc::Receiver<()>,
    // A strict sliding window in caller-supplied monotonic microseconds, not a
    // fixed bucket which could admit 400 rows across a second boundary.
    admitted_at: [u64; ROWS_PER_SECOND],
    admitted_count: usize,
    oldest: usize,
    clock_us: u64,
    attempted: u64,
    accepted: u64,
    rejected: u64,
    rate_limited: u64,
    queue_full: u64,
    unavailable: u64,
    finish_attempted: bool,
    acknowledged: bool,
}
impl<T: Serialize + Copy + Send + 'static> Recorder<T> {
    /// Creates output/asker-first (0700), four segments and health.json (0600).
    /// Existing directories/files and final-component symlinks are rejected.
    /// Startup I/O is control-path work and is not subject to the finish budget.
    pub(crate) fn start(output: &Path) -> io::Result<Self> {
        Self::spawn(Files::open(output)?)
    }

    fn spawn(store: impl Store + Send + 'static) -> io::Result<Self> {
        let (queue, consumer) = RingBuffer::new(QUEUE_CAPACITY);
        let shared = Arc::new(Health::default());
        let worker_health = Arc::clone(&shared);
        let (done_tx, done) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("asker-observer".into())
            .spawn(move || {
                // Marks panic exits as failed too; no caller waits on a join.
                struct Completion(Arc<Health>);
                impl Drop for Completion {
                    fn drop(&mut self) {
                        if thread::panicking() {
                            self.0.failed.store(true, Ordering::Release);
                        }
                        self.0.finished.store(true, Ordering::Release);
                    }
                }
                let completion = Completion(worker_health);
                writer_loop(consumer, store, &completion.0);
                drop(completion); // Queue/store destructors have returned.
                let _ = done_tx.send(());
            })?;
        let writer = worker.thread().clone();
        drop(worker); // Detached from birth, including a permanently stuck disk.
        Ok(Self {
            queue: Some(queue),
            shared,
            writer,
            done,
            admitted_at: [0; ROWS_PER_SECOND],
            admitted_count: 0,
            oldest: 0,
            clock_us: 0,
            attempted: 0,
            accepted: 0,
            rejected: 0,
            rate_limited: 0,
            queue_full: 0,
            unavailable: 0,
            finish_attempted: false,
            acknowledged: false,
        })
    }

    /// Constant bounded work: copies, arithmetic, atomics, one rtrb push. No
    /// wake syscall, serialization, allocation, lock, filesystem or stderr I/O.
    /// Backward timestamps freeze admission time until the clock catches up.
    pub(crate) fn submit(&mut self, row: T, at_us: u64) {
        if self.attempted == u64::MAX {
            self.shared.exhausted.store(true, Ordering::Release);
            self.reject_unavailable();
            return;
        }
        self.attempted += 1;
        self.shared
            .attempted
            .store(self.attempted, Ordering::Release);
        if self.queue.is_none()
            || self.shared.failed.load(Ordering::Acquire)
            || self.shared.finished.load(Ordering::Acquire)
        {
            self.reject_unavailable();
            return;
        }
        self.clock_us = self.clock_us.max(at_us);
        if self.admitted_count == ROWS_PER_SECOND
            && self.clock_us.saturating_sub(self.admitted_at[self.oldest]) < SECOND_US
        {
            self.rate_limited = self.rate_limited.saturating_add(1);
            self.shared
                .rate_limited
                .store(self.rate_limited, Ordering::Release);
            self.reject();
            return;
        }
        let packet = Packet {
            attempt_sequence: self.attempted,
            at_us,
            submission_dropped_before: self.rejected,
            rate_limited_before: self.rate_limited,
            queue_full_before: self.queue_full,
            row,
        };
        if self
            .queue
            .as_mut()
            .expect("checked producer")
            .push(packet)
            .is_err()
        {
            self.queue_full = self.queue_full.saturating_add(1);
            self.shared
                .queue_full
                .store(self.queue_full, Ordering::Release);
            self.reject();
            return;
        }
        self.accepted += 1;
        self.shared.accepted.store(self.accepted, Ordering::Release);
        self.admitted_at[self.oldest] = self.clock_us;
        self.oldest = (self.oldest + 1) % ROWS_PER_SECOND;
        self.admitted_count = (self.admitted_count + 1).min(ROWS_PER_SECOND);
    }

    fn reject(&mut self) {
        self.rejected = self.rejected.saturating_add(1);
        self.shared.rejected.store(self.rejected, Ordering::Release);
    }
    fn reject_unavailable(&mut self) {
        self.unavailable = self.unavailable.saturating_add(1);
        self.shared
            .unavailable
            .store(self.unavailable, Ordering::Release);
        self.reject();
    }
    pub(crate) fn health(&self) -> Report {
        self.shared.report(self.finish_attempted, self.acknowledged)
    }
    /// Closes admission, drains if possible, and waits at most 500 ms. A timed
    /// out worker remains detached; the returned snapshot never changes later.
    pub(crate) fn finish(&mut self) -> Report {
        self.finish_with_budget(FINISH_WAIT)
    }
    fn finish_with_budget(&mut self, wait: Duration) -> Report {
        self.finish_attempted = true;
        self.close();
        if !self.acknowledged {
            self.acknowledged = self.done.recv_timeout(wait.min(FINISH_WAIT)).is_ok();
        }
        self.health()
    }
    fn close(&mut self) {
        self.queue.take();
        self.shared.closed.store(true, Ordering::Release);
        self.writer.unpark();
    }
}
impl<T: Serialize + Copy + Send + 'static> Drop for Recorder<T> {
    fn drop(&mut self) {
        self.close(); // Never joins or waits, even after a timed-out finish.
    }
}

struct Bytes {
    data: [u8; MAX_RECORD_BYTES],
    len: usize,
}
impl Bytes {
    fn encode(value: &impl Serialize) -> io::Result<Self> {
        let mut bytes = Self {
            data: [0; MAX_RECORD_BYTES],
            len: 0,
        };
        serde_json::to_writer(&mut bytes, value).map_err(io::Error::other)?;
        bytes.write_all(b"\n")?;
        Ok(bytes)
    }
    fn as_slice(&self) -> &[u8] {
        &self.data[..self.len]
    }
}
impl Write for Bytes {
    fn write(&mut self, input: &[u8]) -> io::Result<usize> {
        let end = self
            .len
            .checked_add(input.len())
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| io::Error::other("observer record exceeds bound"))?;
        self.data[self.len..end].copy_from_slice(input);
        self.len = end;
        Ok(input.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

trait Store {
    fn event(&mut self, bytes: &[u8], sequence: u64, health: &Health) -> io::Result<()>;
    fn checkpoint(&mut self, report: Report, drained: bool) -> io::Result<()>;
    fn sync(&mut self) -> io::Result<()>;
}
fn writer_loop<T: Serialize>(
    mut queue: Consumer<Packet<T>>,
    mut store: impl Store,
    health: &Health,
) {
    let result = (|| -> io::Result<()> {
        store.checkpoint(health.report(false, false), false)?;
        let mut checkpoint_at = Instant::now();
        loop {
            let packet = match queue.pop() {
                Ok(packet) => Some(packet),
                Err(_) if health.closed.load(Ordering::Acquire) => {
                    // Recheck after the close acquire: the first empty observation
                    // could precede the producer's final publication.
                    match queue.pop() {
                        Ok(packet) => Some(packet),
                        Err(_) => break,
                    }
                }
                Err(_) => None,
            };
            if let Some(packet) = packet {
                #[derive(Serialize)]
                struct Envelope<'a, T> {
                    observer_store_version: u8,
                    packet: &'a Packet<T>,
                    writer_health: Report,
                }
                match Bytes::encode(&Envelope {
                    observer_store_version: 1,
                    packet: &packet,
                    writer_health: health.report(false, false),
                }) {
                    Ok(bytes) => {
                        store.event(bytes.as_slice(), packet.attempt_sequence, health)?;
                        health.written.fetch_add(1, Ordering::Release);
                    }
                    Err(_) => {
                        health.serialization_failed.fetch_add(1, Ordering::Release);
                    }
                }
            } else {
                thread::park_timeout(Duration::from_millis(5));
            }
            // Includes losses after the last admitted row, even when idle.
            if checkpoint_at.elapsed() >= Duration::from_millis(100) {
                store.checkpoint(health.report(false, false), false)?;
                checkpoint_at = Instant::now();
            }
        }
        store.sync()?;
        store.checkpoint(health.report(true, false), true)?;
        store.sync()
    })();
    if result.is_err() {
        health.failed.store(true, Ordering::Release);
        // One best-effort content-free failure snapshot; never a voice error.
        let _ = store.checkpoint(
            health.report(health.closed.load(Ordering::Acquire), false),
            false,
        );
    }
}

struct Files {
    segments: Vec<File>,
    health_file: File,
    slot: usize,
    generation: u64,
    bytes: u64,
    limit: u64,
}
impl Files {
    fn open(output: &Path) -> io::Result<Self> {
        use rustix::fs::{Mode, OFlags, fchmod, mkdirat, open, openat};
        let directory_flags =
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let parent = open(output, directory_flags, Mode::empty())?;
        mkdirat(&parent, "asker-first", Mode::RWXU)?;
        let directory = openat(&parent, "asker-first", directory_flags, Mode::empty())?;
        fchmod(&directory, Mode::RWXU)?;
        let private_file = |name: &str| -> io::Result<File> {
            let fd = openat(
                &directory,
                name,
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::RUSR | Mode::WUSR,
            )?;
            fchmod(&fd, Mode::RUSR | Mode::WUSR)?;
            Ok(File::from(fd))
        };
        let mut segments = Vec::with_capacity(SEGMENTS);
        for slot in 0..SEGMENTS {
            segments.push(private_file(&format!("events-{slot}.jsonl"))?);
        }
        let health_file = private_file("health.json")?;
        Ok(Self {
            segments,
            health_file,
            slot: 0,
            generation: 0,
            bytes: 0,
            limit: SEGMENT_BYTES,
        })
    }
    fn header(&self, sequence: u64) -> io::Result<Bytes> {
        #[derive(Serialize)]
        struct Header {
            observer_segment_version: u8,
            generation: u64,
            first_attempt_sequence: u64,
            complete_evidence: bool,
            history_is_rolling: bool,
        }
        Bytes::encode(&Header {
            observer_segment_version: 1,
            generation: self.generation,
            first_attempt_sequence: sequence,
            complete_evidence: false,
            history_is_rolling: true,
        })
    }
}
impl Store for Files {
    fn event(&mut self, bytes: &[u8], sequence: u64, health: &Health) -> io::Result<()> {
        if self.bytes != 0 && self.bytes.saturating_add(bytes.len() as u64) > self.limit {
            self.slot = (self.slot + 1) % SEGMENTS;
            self.generation = self
                .generation
                .checked_add(1)
                .ok_or_else(|| io::Error::other("observer generation exhausted"))?;
            self.bytes = 0;
            health.rotations.fetch_add(1, Ordering::Release);
        }
        if self.bytes == 0 {
            let header = self.header(sequence)?;
            if (header.len + bytes.len()) as u64 > self.limit {
                return Err(io::Error::other("observer segment record exceeds bound"));
            }
            let file = &mut self.segments[self.slot];
            file.set_len(0)?;
            file.seek(SeekFrom::Start(0))?;
            file.write_all(header.as_slice())?;
            self.bytes = header.len as u64;
        }
        self.segments[self.slot].write_all(bytes)?;
        self.bytes += bytes.len() as u64;
        Ok(())
    }
    fn checkpoint(&mut self, report: Report, drained: bool) -> io::Result<()> {
        #[derive(Serialize)]
        struct Checkpoint {
            observer_health_version: u8,
            health: Report,
            writer_drained: bool,
            coordinator_ack_required: bool,
            latest_segment: usize,
            generation: u64,
            maximum_segment_bytes: u64,
            maximum_total_segment_bytes: u64,
        }
        let bytes = Bytes::encode(&Checkpoint {
            observer_health_version: 1,
            health: report,
            writer_drained: drained,
            coordinator_ack_required: true,
            latest_segment: self.slot,
            generation: self.generation,
            maximum_segment_bytes: self.limit,
            maximum_total_segment_bytes: self.limit * SEGMENTS as u64,
        })?;
        self.health_file.seek(SeekFrom::Start(0))?;
        self.health_file.set_len(0)?;
        self.health_file.write_all(bytes.as_slice())
    }
    fn sync(&mut self) -> io::Result<()> {
        for file in &self.segments {
            file.sync_all()?;
        }
        self.health_file.sync_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        path::PathBuf,
        sync::Mutex,
    };

    #[derive(Clone, Copy, Serialize)]
    struct Row {
        value: u64,
    }
    #[derive(Default)]
    struct Memory {
        rows: Arc<Mutex<Vec<serde_json::Value>>>,
        reports: Arc<Mutex<Vec<Report>>>,
        fail: bool,
    }
    impl Store for Memory {
        fn event(&mut self, bytes: &[u8], _: u64, _: &Health) -> io::Result<()> {
            if self.fail {
                return Err(io::Error::other("injected disk failure"));
            }
            self.rows
                .lock()
                .unwrap()
                .push(serde_json::from_slice(bytes).unwrap());
            Ok(())
        }
        fn checkpoint(&mut self, report: Report, _: bool) -> io::Result<()> {
            self.reports.lock().unwrap().push(report);
            Ok(())
        }
        fn sync(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    struct Stall {
        entered: mpsc::SyncSender<()>,
        release: mpsc::Receiver<()>,
        first: bool,
    }
    impl Store for Stall {
        fn event(&mut self, _: &[u8], _: u64, _: &Health) -> io::Result<()> {
            if self.first {
                self.first = false;
                self.entered.send(()).unwrap();
                self.release.recv().unwrap();
            }
            Ok(())
        }
        fn checkpoint(&mut self, _: Report, _: bool) -> io::Result<()> {
            Ok(())
        }
        fn sync(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn stalled() -> (Recorder<Row>, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (entered_tx, entered) = mpsc::sync_channel(1);
        let (release, release_rx) = mpsc::channel();
        let recorder = Recorder::spawn(Stall {
            entered: entered_tx,
            release: release_rx,
            first: true,
        })
        .unwrap();
        (recorder, entered, release)
    }
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "asker-store-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn stalled_queue_is_64_and_finish_and_drop_do_not_join() {
        let (mut recorder, entered, release) = stalled();
        recorder.submit(Row { value: 1 }, 0);
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        for value in 0..QUEUE_CAPACITY + 11 {
            recorder.submit(
                Row {
                    value: value as u64,
                },
                0,
            );
        }
        let before = recorder.health();
        assert_eq!(
            (
                before.accepted_rows,
                before.queue_full_rows,
                before.dropped_rows
            ),
            (65, 11, 11)
        );
        let now = Instant::now();
        let report = recorder.finish_with_budget(Duration::from_millis(10));
        assert!(now.elapsed() < FINISH_WAIT);
        assert!(!report.acknowledged && report.degraded && !report.complete_evidence);
        let now = Instant::now();
        let done = Arc::clone(&recorder.shared);
        drop(recorder);
        assert!(now.elapsed() < FINISH_WAIT);
        release.send(()).unwrap();
        // Release all worker resources before the test returns.
        let deadline = Instant::now() + Duration::from_secs(2);
        while !done.finished.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        assert!(!report.acknowledged); // Later completion cannot rewrite this snapshot.
    }

    #[test]
    fn sliding_rate_cap_clock_regression_and_attempt_gaps_survive_envelopes() {
        let memory = Memory::default();
        let rows = Arc::clone(&memory.rows);
        let reports = Arc::clone(&memory.reports);
        let mut recorder = Recorder::spawn(memory).unwrap();
        // Drain between rows to test the rate cap independently of the queue.
        for value in 0..200 {
            recorder.submit(Row { value }, 999_999);
            let deadline = Instant::now() + Duration::from_secs(2);
            while recorder.health().written_rows != value + 1 {
                assert!(Instant::now() < deadline);
                thread::yield_now();
            }
        }
        for at_us in [1_000_000, 0, 1_999_998] {
            recorder.submit(Row { value: 900 }, at_us);
        }
        recorder.submit(Row { value: 201 }, 1_999_999);
        let report = recorder.finish();
        assert!(report.acknowledged);
        assert_eq!(
            (
                report.attempted_rows,
                report.accepted_rows,
                report.rate_limited_rows
            ),
            (204, 201, 3)
        );
        let rows = rows.lock().unwrap();
        assert_eq!(rows.last().unwrap()["packet"]["attempt_sequence"], 204);
        assert_eq!(
            rows.last().unwrap()["packet"]["submission_dropped_before"],
            3
        );
        assert_eq!(rows.last().unwrap()["packet"]["rate_limited_before"], 3);
        assert_eq!(reports.lock().unwrap().last().unwrap().rate_limited_rows, 3);
        assert!(!report.complete_evidence);
    }

    #[test]
    fn io_failure_stops_writer_and_only_changes_health() {
        let mut recorder = Recorder::spawn(Memory {
            fail: true,
            ..Memory::default()
        })
        .unwrap();
        recorder.submit(Row { value: 1 }, 0);
        let report = recorder.finish();
        assert!(report.acknowledged && report.writer_failed && report.writer_finished);
        assert_eq!((report.written_rows, report.dropped_rows), (0, 1));
        recorder.submit(Row { value: 2 }, SECOND_US);
        assert_eq!(
            (
                recorder.health().attempted_rows,
                recorder.health().dropped_rows
            ),
            (2, 2)
        );
        assert_eq!(recorder.health().unavailable_rows, 1);
    }

    #[test]
    fn serialization_runs_only_on_writer_and_oversize_drops_whole_row() {
        #[derive(Clone, Copy)]
        struct Checked;
        impl Serialize for Checked {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                assert_eq!(thread::current().name(), Some("asker-observer"));
                serializer.serialize_str(&"x".repeat(MAX_RECORD_BYTES))
            }
        }
        let memory = Memory::default();
        let rows = Arc::clone(&memory.rows);
        let mut recorder = Recorder::spawn(memory).unwrap();
        recorder.submit(Checked, 0);
        let report = recorder.finish();
        assert!(report.acknowledged && !report.writer_failed);
        assert_eq!(
            (
                report.serialization_failed_rows,
                report.dropped_rows,
                report.written_rows
            ),
            (1, 1, 0)
        );
        assert!(rows.lock().unwrap().is_empty());
    }

    #[test]
    fn private_modes_exclusive_start_and_symlinks() {
        let temp = Temp::new();
        let mut recorder = Recorder::<Row>::start(&temp.0).unwrap();
        recorder.submit(Row { value: 7 }, 0);
        assert!(recorder.finish().acknowledged);
        let directory = temp.0.join("asker-first");
        assert_eq!(
            fs::metadata(&directory).unwrap().permissions().mode() & 0o7777,
            0o700
        );
        assert!(Recorder::<Row>::start(&temp.0).is_err());
        assert_eq!(fs::read_dir(&directory).unwrap().count(), SEGMENTS + 1);
        for entry in fs::read_dir(&directory).unwrap() {
            assert_eq!(
                entry.unwrap().metadata().unwrap().permissions().mode() & 0o7777,
                0o600
            );
        }
        let health: serde_json::Value =
            serde_json::from_slice(&fs::read(directory.join("health.json")).unwrap()).unwrap();
        assert_eq!(health["health"]["written_rows"], 1);
        assert_eq!(health["health"]["complete_evidence"], false);
        assert_eq!(health["writer_drained"], true);
        assert_eq!(health["health"]["acknowledged"], false);
        let other = Temp::new();
        symlink(&directory, other.0.join("asker-first")).unwrap();
        assert!(Recorder::<Row>::start(&other.0).is_err());
        let alias = other.0.join("alias");
        symlink(&temp.0, &alias).unwrap();
        assert!(Recorder::<Row>::start(&alias).is_err());
    }

    #[test]
    fn rolling_bound_includes_headers_and_never_reopens_replaced_paths() {
        let temp = Temp::new();
        let mut files = Files::open(&temp.0).unwrap();
        files.limit = 1024;
        let health = Health::default();
        let bytes = Bytes::encode(&serde_json::json!({"n":7,"padding":vec![0; 32]})).unwrap();
        for sequence in 1..=200 {
            files.event(bytes.as_slice(), sequence, &health).unwrap();
        }
        assert!(health.rotations.load(Ordering::Acquire) > SEGMENTS as u64);
        files
            .checkpoint(health.report(false, false), false)
            .unwrap();
        files.sync().unwrap();
        for slot in 0..SEGMENTS {
            let path = temp.0.join(format!("asker-first/events-{slot}.jsonl"));
            let contents = fs::read_to_string(&path).unwrap();
            assert!(contents.len() as u64 <= files.limit);
            let lines: Vec<serde_json::Value> = contents
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            assert_eq!(lines[0]["complete_evidence"], false);
            assert!(lines[0]["first_attempt_sequence"].as_u64().unwrap() > 1);
        }
        let victim = temp.0.join("victim");
        fs::write(&victim, b"unchanged").unwrap();
        for slot in 0..SEGMENTS {
            let path = temp.0.join(format!("asker-first/events-{slot}.jsonl"));
            fs::remove_file(&path).unwrap();
            symlink(&victim, &path).unwrap();
        }
        for sequence in 201..=400 {
            files.event(bytes.as_slice(), sequence, &health).unwrap();
        }
        assert_eq!(fs::read(&victim).unwrap(), b"unchanged");
        for file in &files.segments {
            assert!(file.metadata().unwrap().len() <= files.limit);
        }
    }

    #[test]
    fn sequence_exhaustion_never_wraps() {
        let mut recorder = Recorder::spawn(Memory::default()).unwrap();
        recorder.attempted = u64::MAX;
        recorder.shared.attempted.store(u64::MAX, Ordering::Release);
        recorder.submit(Row { value: 1 }, 0);
        let report = recorder.finish();
        assert!(report.counter_exhausted && report.acknowledged);
        assert_eq!((report.attempted_rows, report.accepted_rows), (u64::MAX, 0));
    }
}
