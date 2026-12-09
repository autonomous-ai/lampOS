//! The MFCCs of a heard line, served to lamp-eyes alone (`LAMP_VOICE_MFCC_FOR_EYES`, #9157): the
//! sound half of Light-ASD, the audio-visual speaker model the eyes run on the NPU to tell which
//! face at the desk is the one speaking (lamp-vision-evals `data/attention-climb-20261208/ASD-CONTRACT.md`,
//! §2).
//!
//! - **What:** 13 MFCCs per 10 ms of the microphone's 16 kHz mono, 25 ms windows, exactly as
//!   `python_speech_features.mfcc(audio, 16000, numcep=13, winlen=0.025, winstep=0.010)` with its
//!   defaults (26 filters, a 512-point transform, preemphasis 0.97, lifter 22, the first
//!   coefficient replaced by the frame's log energy, no window): [`Mfcc`]. A line's first sample
//!   starts its preemphasis and its first window, as that library starts a signal's.
//! - **When:** only while the turn detector holds a line ([`line_began`] to [`line_ended`], or
//!   [`line_dropped`] when the detector lets it go, faults or is reset), plus [`TAIL_US`] after its
//!   end, and only blocks the detector takes: a block masked as the lamp's own sound ends the tail
//!   ([`own_sound`]) and is never taken. A line is at most [`MOST_LINE_US`] long. Between lines
//!   nothing is worked out or kept.
//! - **Sent:** only for a line the coordinator admits as a heard request ([`line_admitted`], from
//!   `commit_admitted_input`): never a written turn's, a reminder's or a refused line's. A line
//!   no request is admitted for sends nothing; its frames are dropped at its end. A window's time
//!   is sent once: a new line's first windows replace what the last line's tail held of the same
//!   time.
//! - **To whom:** one reader at a time on [`SOCKET`], a peer the kernel names as
//!   `lamp-eyes.service` run as `lampos` (`SO_PEERCRED` and its cgroup, as lamp-npu's faces
//!   socket checks). Any other connector is refused and counted; a reader that hangs up frees the
//!   slot at once.
//! - **The record** (little-endian): `u64 at_us`, the window's first sample on the machine's
//!   monotonic clock, from ALSA's own delay ([`stamp`]); `u32 line`, the voice's request; `u16 n`;
//!   then `n × 13` f32. Up to [`BLOCK_FRAMES`] frames (100 ms) a record.
//! - **Privacy:** MFCCs are sound (rough speech can be made again from them). They live in memory
//!   only, for the line in hand, and are never written, logged or said on the bus; the journal
//!   says only a count a minute. A privacy change, a mute or sleep, or any break in the
//!   microphone's sound, ends the line's stream **at once**: the reader's connection is shut down
//!   in that call, whatever is queued is dropped unsent, and the socket's send buffer is kept to
//!   [`SEND_BUFFER`] so little can be left unread in it.
//!
//! Off unless `LAMP_VOICE_MFCC_FOR_EYES=on` ([`ENVIRONMENT`]), read once: off, nothing is worked
//! out and no socket is made.

use std::{
    collections::VecDeque,
    io::{self, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    time::{Duration, Instant},
};

/// The switch: `on` exactly; off unless set.
pub const ENVIRONMENT: &str = "LAMP_VOICE_MFCC_FOR_EYES";
/// The folder the socket is made in: its own, so the voice's private `/run/lampos-voice` (0700,
/// root) stays closed. Made by the voice when the switch is on, 0750 `root:lampos`.
pub const FOLDER: &str = "/run/lampos-voice-eyes";
/// The socket lamp-eyes reads.
pub const SOCKET: &str = "/run/lampos-voice-eyes/mfcc.sock";
/// The one unit that may read it.
pub const EYES_UNIT: &str = "lamp-eyes.service";
/// The user lamp-eyes runs as.
pub const EYES_USER: &str = "lampos";
/// How long after a line's end its MFCCs still go.
pub const TAIL_US: u64 = 500_000;
/// The longest line whose MFCCs go: past it the line's stream ends.
pub const MOST_LINE_US: u64 = 60_000_000;
/// The most frames in one record: 100 ms.
pub const BLOCK_FRAMES: usize = 10;
/// The most frames held for a line whose request is not admitted yet: 3 s. Past that the line's
/// oldest frames go first.
pub const HELD_FRAMES: usize = 300;
/// A break in the microphone's sound longer than this ends the line's stream.
pub const GAP_US: u64 = 100_000;
/// The most records waiting for the socket's thread: past that, records are dropped, never waited
/// for.
pub const RECORDS_HELD: usize = 64;
/// The reader's socket's send buffer, in bytes, as asked. Linux doubles what is asked and holds
/// it to its floor (about 4.5 KB), and counts each record with its kernel overhead, so about four
/// records (0.4 s of sound) can be in flight to the reader, and remain readable after a close. A
/// whole record (at most 10 frames, 534 bytes) always fits.
pub const SEND_BUFFER: usize = 2048;
/// How long a slow reader may hold one write before it is dropped.
pub const WRITE_WITHIN: Duration = Duration::from_millis(50);

/// The sample rate the MFCCs are of.
pub const RATE: u32 = 16_000;
/// A window: 25 ms.
pub const WINDOW: usize = 400;
/// The step between windows: 10 ms.
pub const STEP: usize = 160;
/// The transform's size.
pub const NFFT: usize = 512;
/// The mel filters.
pub const NFILT: usize = 26;
/// The coefficients kept.
pub const NUMCEP: usize = 13;
/// The preemphasis coefficient.
pub const PREEMPH: f64 = 0.97;
/// The lifter.
pub const LIFTER: f64 = 22.0;
const BINS: usize = NFFT / 2 + 1;
/// How many blocks' acoustic times are kept for [`Feed::first_us`]: 5 s.
const STAMPS: usize = 500;

/// Whether the switch is on: `on` exactly.
pub fn on(value: Option<&str>) -> bool {
    value == Some("on")
}

type Complex = rustfft::num_complex::Complex<f64>;

/// `python_speech_features.mfcc`'s defaults, one window at a time, its buffers reused.
pub struct Mfcc {
    fft: Arc<dyn rustfft::Fft<f64>>,
    buffer: Vec<Complex>,
    scratch: Vec<Complex>,
    bank: Vec<[f64; BINS]>,
    dct: [[f64; NFILT]; NUMCEP],
    lift: [f64; NUMCEP],
}

impl Default for Mfcc {
    fn default() -> Self {
        Self::new()
    }
}

fn hz_to_mel(hz: f64) -> f64 {
    2595.0 * (1.0 + hz / 700.0).log10()
}

fn mel_to_hz(mel: f64) -> f64 {
    700.0 * (10f64.powf(mel / 2595.0) - 1.0)
}

impl Mfcc {
    pub fn new() -> Self {
        // The mel filterbank as `get_filterbanks(26, 512, 16000, 0, 8000)` builds it.
        let (low, high) = (hz_to_mel(0.0), hz_to_mel(f64::from(RATE) / 2.0));
        let points: Vec<f64> = (0..NFILT + 2)
            .map(|i| {
                // numpy.linspace: low + i * step, the last point exactly `high`.
                if i == NFILT + 1 {
                    high
                } else {
                    low + i as f64 * ((high - low) / (NFILT + 1) as f64)
                }
            })
            .map(|mel| ((NFFT + 1) as f64 * mel_to_hz(mel) / f64::from(RATE)).floor())
            .collect();
        let bank = (0..NFILT)
            .map(|j| {
                let mut filter = [0.0; BINS];
                let (a, b, c) = (points[j], points[j + 1], points[j + 2]);
                for (i, weight) in filter
                    .iter_mut()
                    .enumerate()
                    .take(b as usize)
                    .skip(a as usize)
                {
                    *weight = (i as f64 - a) / (b - a);
                }
                for (i, weight) in filter
                    .iter_mut()
                    .enumerate()
                    .take(c as usize)
                    .skip(b as usize)
                {
                    *weight = (c - i as f64) / (c - b);
                }
                filter
            })
            .collect();
        // scipy's DCT-II with norm='ortho', the first 13 rows.
        let mut dct = [[0.0; NFILT]; NUMCEP];
        for (k, row) in dct.iter_mut().enumerate() {
            let scale = if k == 0 {
                (1.0 / NFILT as f64).sqrt()
            } else {
                (2.0 / NFILT as f64).sqrt()
            };
            for (n, cell) in row.iter_mut().enumerate() {
                *cell = scale
                    * (std::f64::consts::PI * k as f64 * (2 * n + 1) as f64 / (2 * NFILT) as f64)
                        .cos();
            }
        }
        let mut lift = [0.0; NUMCEP];
        for (n, value) in lift.iter_mut().enumerate() {
            *value = 1.0 + (LIFTER / 2.0) * (std::f64::consts::PI * n as f64 / LIFTER).sin();
        }
        let fft = rustfft::FftPlanner::new().plan_fft_forward(NFFT);
        let scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
        Self {
            fft,
            buffer: vec![Complex::new(0.0, 0.0); NFFT],
            scratch,
            bank,
            dct,
            lift,
        }
    }

    /// The coefficients of one window of preemphasised sound.
    pub fn frame(&mut self, window: &[f64; WINDOW]) -> [f64; NUMCEP] {
        for (i, slot) in self.buffer.iter_mut().enumerate() {
            *slot = Complex::new(window.get(i).copied().unwrap_or(0.0), 0.0);
        }
        self.fft
            .process_with_scratch(&mut self.buffer, &mut self.scratch);
        let mut power = [0.0; BINS];
        for (slot, value) in power.iter_mut().zip(&self.buffer) {
            *slot = value.norm_sqr() / NFFT as f64;
        }
        let energy = power.iter().sum::<f64>();
        let energy = if energy == 0.0 { f64::EPSILON } else { energy };
        let mut logs = [0.0; NFILT];
        for (slot, filter) in logs.iter_mut().zip(&self.bank) {
            let sum = filter.iter().zip(&power).map(|(w, p)| w * p).sum::<f64>();
            *slot = if sum == 0.0 { f64::EPSILON } else { sum }.ln();
        }
        let mut out = [0.0; NUMCEP];
        for (k, slot) in out.iter_mut().enumerate() {
            *slot = self.dct[k]
                .iter()
                .zip(&logs)
                .map(|(c, l)| c * l)
                .sum::<f64>()
                * self.lift[k];
        }
        out[0] = energy.ln();
        out
    }
}

/// One record's bytes: `u64 at_us`, `u32 line`, `u16 n`, `n × 13` f32, little-endian.
pub fn record(at_us: u64, line: u32, frames: &[[f32; NUMCEP]]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(14 + frames.len() * NUMCEP * 4);
    bytes.extend_from_slice(&at_us.to_le_bytes());
    bytes.extend_from_slice(&line.to_le_bytes());
    bytes.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    for frame in frames {
        for value in frame {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

/// The line in hand: its sound turned into frames as it comes.
struct Line {
    /// The voice's request, once admitted.
    request: Option<u32>,
    /// The line's first block's read time, which an admission's first block is matched to.
    first_read_us: u64,
    /// The last raw sample, for the next one's preemphasis; none before the first.
    last_sample: Option<f64>,
    /// Preemphasised sound not yet past by the windows, from sample `buffer_from`.
    buffer: VecDeque<f64>,
    buffer_from: u64,
    /// Every sample taken in: the next window starts at `next_start`.
    taken: u64,
    next_start: u64,
    /// Each block's first sample index and acoustic time, for a window's `at_us`.
    blocks: VecDeque<(u64, u64)>,
    /// Frames waiting for the request's admission, for a whole record, or, in the tail, for the
    /// tail's end.
    pending: VecDeque<(u64, [f32; NUMCEP])>,
    /// When the line ended, if it has.
    ended_us: Option<u64>,
    /// The last block's read time.
    last_read_us: u64,
}

impl Line {
    fn new(first_read_us: u64) -> Self {
        Self {
            request: None,
            first_read_us,
            last_sample: None,
            buffer: VecDeque::new(),
            buffer_from: 0,
            taken: 0,
            next_start: 0,
            blocks: VecDeque::new(),
            pending: VecDeque::new(),
            ended_us: None,
            last_read_us: 0,
        }
    }

    /// The acoustic time of sample `index`, from the block it is in.
    fn at_us(&self, index: u64) -> u64 {
        let (first, first_us) = self
            .blocks
            .iter()
            .rev()
            .find(|(start, _)| *start <= index)
            .or_else(|| self.blocks.front())
            .copied()
            .unwrap_or((0, 0));
        first_us + (index.saturating_sub(first) * 1_000_000) / u64::from(RATE)
    }
}

/// What the line machine asks of the socket.
#[derive(Debug, PartialEq)]
pub enum Out {
    /// A record to send.
    Record(Vec<u8>),
    /// The stream ends now: a privacy change, a mute or sleep, or a break. The reader is shut
    /// down and whatever waits is dropped.
    Close,
}

/// The line machine: sound in, records out. No socket, no clock of its own.
pub struct Feed {
    mfcc: Mfcc,
    line: Option<Line>,
    privacy: Option<u64>,
    /// Each block's read time and its first sample's acoustic time ([`stamp`]).
    stamps: VecDeque<(u64, u64)>,
    /// The last window time sent: never sent again.
    sent_through_us: Option<u64>,
    /// Frames sent since the minute's count was last taken.
    pub sent: u64,
}

impl Default for Feed {
    fn default() -> Self {
        Self::new()
    }
}

impl Feed {
    pub fn new() -> Self {
        Self {
            mfcc: Mfcc::new(),
            line: None,
            privacy: None,
            stamps: VecDeque::new(),
            sent_through_us: None,
            sent: 0,
        }
    }

    /// Whether a line is in hand, its tail included.
    pub fn in_line(&self) -> bool {
        self.line.is_some()
    }

    /// Whether the line in hand is in its tail: the block after the line's end wants taking.
    pub fn in_tail(&self) -> bool {
        self.line
            .as_ref()
            .is_some_and(|line| line.ended_us.is_some())
    }

    /// A block read at `read_us` began with a sample heard at `first_us`, by ALSA's own delay.
    pub fn stamp(&mut self, read_us: u64, first_us: u64) {
        if self.stamps.len() == STAMPS {
            self.stamps.pop_front();
        }
        self.stamps.push_back((read_us, first_us));
    }

    /// The acoustic time of a block's first sample: its stamp, or its read time less its length.
    fn first_us(&self, samples: usize, read_us: u64) -> u64 {
        self.stamps
            .iter()
            .rev()
            .find(|(read, _)| *read == read_us)
            .map(|(_, first)| *first)
            .unwrap_or_else(|| read_us.saturating_sub(samples as u64 * 1_000_000 / u64::from(RATE)))
    }

    /// A block the detector took for the line in hand (`Continue`, `End`), or, in the line's
    /// tail, a block it heard after the end. Nothing is taken with no line in hand.
    pub fn heard(&mut self, samples: &[i16], read_us: u64, out: &mut Vec<Out>) {
        let Some(line) = self.line.as_ref() else {
            return;
        };
        // The line and its tail are over: what is left goes.
        if line.ended_us.is_some_and(|ended| read_us > ended + TAIL_US) {
            self.finish(out);
            return;
        }
        // A break in the sound (a mute, a close, a gap): the line's stream ends, what it held dropped.
        if line.last_read_us != 0 && read_us > line.last_read_us + GAP_US {
            self.close(out);
            return;
        }
        // Past the longest line: the stream ends.
        if read_us > line.first_read_us + MOST_LINE_US {
            self.close(out);
            return;
        }
        self.take(samples, read_us, out);
    }

    fn take(&mut self, samples: &[i16], read_us: u64, out: &mut Vec<Out>) {
        let first_us = self.first_us(samples.len(), read_us);
        let Some(line) = self.line.as_mut() else {
            return;
        };
        line.blocks.push_back((line.taken, first_us));
        line.last_read_us = read_us;
        for &sample in samples {
            let sample = f64::from(sample);
            let emphasised = match line.last_sample {
                None => sample,
                Some(last) => sample - PREEMPH * last,
            };
            line.last_sample = Some(sample);
            line.buffer.push_back(emphasised);
            line.taken += 1;
        }
        let mut window = [0.0; WINDOW];
        while line.next_start + WINDOW as u64 <= line.taken {
            let offset = (line.next_start - line.buffer_from) as usize;
            for (i, slot) in window.iter_mut().enumerate() {
                *slot = line.buffer[offset + i];
            }
            let coefficients = self.mfcc.frame(&window);
            let mut frame = [0.0f32; NUMCEP];
            for (slot, value) in frame.iter_mut().zip(coefficients) {
                *slot = value as f32;
            }
            let at = line.at_us(line.next_start);
            line.pending.push_back((at, frame));
            if line.request.is_none() && line.pending.len() > HELD_FRAMES {
                line.pending.pop_front();
            }
            line.next_start += STEP as u64;
        }
        // Sound the windows have passed goes at once.
        while line.buffer_from < line.next_start {
            line.buffer.pop_front();
            line.buffer_from += 1;
        }
        while line
            .blocks
            .get(1)
            .is_some_and(|(start, _)| *start <= line.next_start)
        {
            line.blocks.pop_front();
        }
        // In the tail, frames wait for the tail's end: a new line may take their time.
        if line.ended_us.is_none() {
            self.flush(false, out);
        }
    }

    /// Sends what is whole, or everything with `all`, once the request is admitted; never a
    /// window time already sent.
    fn flush(&mut self, all: bool, out: &mut Vec<Out>) {
        let Some(line) = self.line.as_mut() else {
            return;
        };
        let Some(request) = line.request else {
            return;
        };
        if let Some(through) = self.sent_through_us {
            while line.pending.front().is_some_and(|(at, _)| *at <= through) {
                line.pending.pop_front();
            }
        }
        while line.pending.len() >= BLOCK_FRAMES || (all && !line.pending.is_empty()) {
            let n = line.pending.len().min(BLOCK_FRAMES);
            let at = line.pending[0].0;
            let last = line.pending[n - 1].0;
            let frames: Vec<[f32; NUMCEP]> = line.pending.drain(..n).map(|(_, f)| f).collect();
            self.sent += frames.len() as u64;
            self.sent_through_us = Some(last);
            out.push(Out::Record(record(at, request, &frames)));
        }
    }

    /// The detector began a line: its blocks so far, oldest first, each `(sound, read_us)`.
    pub fn line_began<'a>(
        &mut self,
        blocks: impl IntoIterator<Item = (&'a [i16], u64)>,
        out: &mut Vec<Out>,
    ) {
        let blocks: Vec<(&[i16], u64)> = blocks.into_iter().collect();
        let Some(&(first, first_read)) = blocks.first() else {
            return;
        };
        // The last line's tail gives way: what it held from this line's first sound on is this
        // line's to send, under its own request; the rest goes.
        let new_first_us = self.first_us(first.len(), first_read);
        if let Some(line) = self.line.as_mut() {
            line.pending.retain(|(at, _)| *at < new_first_us);
            self.finish(out);
        }
        self.line = Some(Line::new(first_read));
        for (samples, read_us) in blocks {
            self.take(samples, read_us, out);
        }
    }

    /// The coordinator admitted a heard line as `request`, its first block read at
    /// `first_read_us`: the line in hand is named, if that admission is its own, and what it held
    /// goes now. Any other start (a written turn, a reminder, an admission of another line)
    /// names nothing.
    pub fn line_admitted(&mut self, request: u64, first_read_us: u64, out: &mut Vec<Out>) {
        let Some(line) = self.line.as_mut() else {
            return;
        };
        let its_own = line.ended_us.is_none()
            && first_read_us + 3_000_000 >= line.first_read_us
            && first_read_us <= line.last_read_us;
        if line.request.is_none() && its_own {
            line.request = Some(u32::try_from(request).unwrap_or(u32::MAX));
            self.flush(false, out);
        }
    }

    /// The detector ended the line in hand at `ended_us`; its tail goes on [`TAIL_US`] more.
    pub fn line_ended(&mut self, ended_us: u64) {
        if let Some(line) = self.line.as_mut()
            && line.ended_us.is_none()
        {
            line.ended_us = Some(ended_us);
        }
    }

    /// The detector let the line in hand go, faulted or was reset, with no end: the line goes,
    /// unsent. A line already ended keeps its tail.
    pub fn line_dropped(&mut self) {
        if self
            .line
            .as_ref()
            .is_some_and(|line| line.ended_us.is_none())
        {
            self.line = None;
        }
    }

    /// A hand Stop or the shutdown's last words cancelled the line's request: the line goes,
    /// unsent, its tail too, since a tail's frames would go under the cancelled request.
    pub fn line_cancelled(&mut self) {
        self.line = None;
    }

    /// A block masked as the lamp's own sound: the line's tail ends here, before it.
    pub fn own_sound(&mut self, out: &mut Vec<Out>) {
        if self.in_tail() {
            self.finish(out);
        }
    }

    /// The line and its tail are over: what is left goes, or is dropped with no request admitted.
    fn finish(&mut self, out: &mut Vec<Out>) {
        self.flush(true, out);
        self.line = None;
    }

    /// A privacy change, a mute or sleep, or a break: the line goes, unsent, and the reader's
    /// connection is closed, whether or not a line was in hand.
    pub fn close(&mut self, out: &mut Vec<Out>) {
        self.line = None;
        out.push(Out::Close);
    }

    /// The microphone's privacy generation of each frame: a change ends the stream.
    pub fn privacy(&mut self, generation: u64, out: &mut Vec<Out>) {
        if self.privacy.is_some_and(|known| known != generation) {
            self.close(out);
        }
        self.privacy = Some(generation);
    }
}

/// Whether a connection's peer may read, from the kernel's naming of it.
pub type May = Arc<dyn Fn(&UnixStream) -> bool + Send + Sync>;

/// Only `lamp-eyes.service` run as `uid`, as the kernel names the connector by `SO_PEERCRED` and
/// its cgroup; none named (off Linux) is never it.
pub fn eyes_only(uid: Option<u32>) -> May {
    Arc::new(move |stream| {
        lamp_ipc::caller::is_unit_as(lamp_ipc::caller::of_stream(stream).as_ref(), uid, EYES_UNIT)
    })
}

/// What the coordinator's thread and the socket's thread share: the stream's epoch, raised by
/// each close, and the reader's connection, shut down by the close itself.
struct Shared {
    epoch: AtomicU64,
    reader: Mutex<Option<UnixStream>>,
}

impl Shared {
    /// The close, at once: no record of an earlier epoch is written after this, and the reader's
    /// connection is shut down now, not when the socket's thread next looks.
    fn close(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut reader) = self.reader.lock()
            && let Some(stream) = reader.take()
        {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// Whether the reader hung up: a peek that reads the stream's end.
fn hung_up(stream: &UnixStream) -> bool {
    let mut byte = [0u8; 1];
    matches!(
        rustix::net::recv(
            stream,
            &mut byte[..],
            rustix::net::RecvFlags::PEEK | rustix::net::RecvFlags::DONTWAIT
        ),
        Ok((0, _))
    )
}

/// Serves the socket on its own thread: one reader at a time, records written as they come, a
/// slow, gone or closed reader dropped. Refused connectors and frames sent are counted for the
/// minute's line.
fn serve(
    listener: UnixListener,
    records: Receiver<(u64, Vec<u8>)>,
    may: May,
    shared: Arc<Shared>,
    counts: Arc<Mutex<Counts>>,
) {
    if listener.set_nonblocking(true).is_err() {
        eprintln!(
            "lamp-voice: MFCC for the eyes: the socket could not be read without waiting: off ({ENVIRONMENT})"
        );
        return;
    }
    // The reader, and the epoch it was taken in.
    let mut reader: Option<(UnixStream, u64)> = None;
    loop {
        // A close since the reader was taken, or a reader that hung up: its slot is free.
        if let Some((stream, epoch)) = reader.as_ref()
            && (*epoch != shared.epoch.load(Ordering::SeqCst) || hung_up(stream))
        {
            reader = None;
            if let Ok(mut held) = shared.reader.lock() {
                *held = None;
            }
        }
        // New connectors: only the eyes, and only one at a time.
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    if !may(&stream) {
                        if let Ok(mut counts) = counts.lock() {
                            counts.refused += 1;
                        }
                        continue;
                    }
                    if reader.is_some() {
                        if let Ok(mut counts) = counts.lock() {
                            counts.second += 1;
                        }
                        continue;
                    }
                    let ready = stream.set_nonblocking(false).is_ok()
                        && stream.set_write_timeout(Some(WRITE_WITHIN)).is_ok()
                        && rustix::net::sockopt::set_socket_send_buffer_size(&stream, SEND_BUFFER)
                            .is_ok();
                    let Some(shutter) = ready.then(|| stream.try_clone().ok()).flatten() else {
                        continue;
                    };
                    if let Ok(mut held) = shared.reader.lock() {
                        *held = Some(shutter);
                        reader = Some((stream, shared.epoch.load(Ordering::SeqCst)));
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        match records.recv_timeout(Duration::from_millis(50)) {
            Ok((epoch, bytes)) => {
                // Written only in the epoch it was made in: a close drops what waits.
                if let Some((stream, taken)) = reader.as_mut()
                    && epoch == *taken
                    && epoch == shared.epoch.load(Ordering::SeqCst)
                    && stream.write_all(&bytes).is_err()
                {
                    reader = None;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// The minute's counts: numbers only.
#[derive(Default)]
struct Counts {
    refused: u64,
    second: u64,
}

/// The running feed: the line machine, and the socket's thread's queue.
struct Running {
    feed: Mutex<Feed>,
    records: SyncSender<(u64, Vec<u8>)>,
    shared: Arc<Shared>,
    counts: Arc<Mutex<Counts>>,
    minute: Mutex<Instant>,
}

/// `uid:gid` of `name` in `passwd`'s text.
fn ids_in_passwd(passwd: &str, name: &str) -> Option<(u32, u32)> {
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        if fields.next() != Some(name) {
            return None;
        }
        let uid = fields.nth(1)?.parse().ok()?;
        let gid = fields.next()?.parse().ok()?;
        Some((uid, gid))
    })
}

/// Makes the folder and binds the socket: the folder 0750 and the socket 0660, both given to
/// `lampos`'s group (`ids`); a group that can't be given refuses the whole.
fn bind(folder: &Path, socket: &Path, ids: Option<(u32, u32)>) -> io::Result<UnixListener> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(folder)?;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o750))?;
    if let Some((_, gid)) = ids {
        std::os::unix::fs::chown(folder, None, Some(gid))?;
    }
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o660))?;
    if let Some((_, gid)) = ids
        && let Err(error) = std::os::unix::fs::chown(socket, None, Some(gid))
    {
        let _ = std::fs::remove_file(socket);
        return Err(error);
    }
    Ok(listener)
}

/// Starts the feed on `socket`, serving connectors `may` allows.
fn start(folder: &Path, socket: &Path, may: May, ids: Option<(u32, u32)>) -> io::Result<Running> {
    let listener = bind(folder, socket, ids)?;
    let (records, taken) = mpsc::sync_channel(RECORDS_HELD);
    let shared = Arc::new(Shared {
        epoch: AtomicU64::new(0),
        reader: Mutex::new(None),
    });
    let counts = Arc::new(Mutex::new(Counts::default()));
    let (served, serving) = (counts.clone(), shared.clone());
    std::thread::Builder::new()
        .name("mfcc-for-eyes".into())
        .spawn(move || serve(listener, taken, may, serving, served))?;
    Ok(Running {
        feed: Mutex::new(Feed::new()),
        records,
        shared,
        counts,
        minute: Mutex::new(Instant::now()),
    })
}

fn running() -> Option<&'static Running> {
    static RUNNING: OnceLock<Option<Running>> = OnceLock::new();
    RUNNING
        .get_or_init(|| {
            if !on(std::env::var(ENVIRONMENT).ok().as_deref()) {
                return None;
            }
            let Some(ids) = std::fs::read_to_string("/etc/passwd")
                .ok()
                .and_then(|passwd| ids_in_passwd(&passwd, EYES_USER))
            else {
                eprintln!(
                    "lamp-voice: MFCC for the eyes: no user {EYES_USER} to serve: off ({ENVIRONMENT})"
                );
                return None;
            };
            match start(
                &PathBuf::from(FOLDER),
                &PathBuf::from(SOCKET),
                eyes_only(Some(ids.0)),
                Some(ids),
            ) {
                Ok(running) => {
                    eprintln!(
                        "lamp-voice: MFCC for the eyes: the MFCCs of each admitted heard line, numbers only, to {EYES_UNIT} alone at {SOCKET}, never kept ({ENVIRONMENT})"
                    );
                    Some(running)
                }
                Err(error) => {
                    eprintln!(
                        "lamp-voice: MFCC for the eyes: {SOCKET} could not be made for {EYES_USER}'s group: {error}: off ({ENVIRONMENT})"
                    );
                    None
                }
            }
        })
        .as_ref()
}

/// Hands the line machine's outs on: a record to the socket's thread, never waited for; a close
/// done here, at once. Says the minute's count.
fn pass(running: &Running, outs: Vec<Out>) {
    for out in outs {
        match out {
            Out::Close => running.shared.close(),
            Out::Record(bytes) => {
                let epoch = running.shared.epoch.load(Ordering::SeqCst);
                // A full queue: the record is dropped, never waited for.
                let _ = running.records.try_send((epoch, bytes));
            }
        }
    }
    if let Ok(mut minute) = running.minute.lock()
        && minute.elapsed() >= Duration::from_secs(60)
    {
        *minute = Instant::now();
        let sent = running
            .feed
            .lock()
            .map(|mut feed| std::mem::take(&mut feed.sent))
            .unwrap_or(0);
        let (refused, second) = running
            .counts
            .lock()
            .map(|mut counts| {
                (
                    std::mem::take(&mut counts.refused),
                    std::mem::take(&mut counts.second),
                )
            })
            .unwrap_or((0, 0));
        if sent > 0 || refused > 0 || second > 0 {
            eprintln!(
                "lamp-voice: MFCC for the eyes, last minute: {sent} frames sent, {refused} connectors refused, {second} second readers refused ({ENVIRONMENT})"
            );
        }
    }
}

#[cfg(test)]
thread_local! {
    /// A test's own feed on its thread ([`test_on`]): the coordinator's calls reach it instead.
    static TEST: std::cell::RefCell<Option<(Feed, Vec<Out>)>> = const { std::cell::RefCell::new(None) };
}

/// Tests: the coordinator's calls on this thread go to a feed of the test's own.
#[cfg(test)]
pub(crate) fn test_on() {
    TEST.with(|test| *test.borrow_mut() = Some((Feed::new(), Vec::new())));
}

/// Tests: what the test's feed has put out since last asked, and whether it holds a line.
#[cfg(test)]
pub(crate) fn test_take() -> (Vec<Out>, bool) {
    TEST.with(|test| {
        test.borrow_mut()
            .as_mut()
            .map(|(feed, outs)| (std::mem::take(outs), feed.in_line()))
            .unwrap_or_default()
    })
}

fn with_feed(step: impl FnOnce(&mut Feed, &mut Vec<Out>)) {
    #[cfg(test)]
    {
        let mut step = Some(step);
        let done = TEST.with(|test| {
            let mut test = test.borrow_mut();
            let Some((feed, outs)) = test.as_mut() else {
                return false;
            };
            if let Some(step) = step.take() {
                step(feed, outs);
            }
            true
        });
        if done {
            return;
        }
        let Some(step) = step else { return };
        with_running_feed(step);
    }
    #[cfg(not(test))]
    with_running_feed(step);
}

fn with_running_feed(step: impl FnOnce(&mut Feed, &mut Vec<Out>)) {
    let Some(running) = running() else {
        return;
    };
    let mut outs = Vec::new();
    if let Ok(mut feed) = running.feed.lock() {
        step(&mut feed, &mut outs);
    }
    pass(running, outs);
}

/// Whether the feed would take the block after a line's end: only then does the coordinator
/// keep a copy of it for [`heard`].
pub fn wants_tail() -> bool {
    let mut wants = false;
    with_feed(|feed, _| wants = feed.in_tail());
    wants
}

/// Each capture frame: its read time and its first sample's acoustic time ([`Feed::stamp`]).
pub fn stamp(read_us: u64, first_us: u64) {
    with_feed(|feed, _| feed.stamp(read_us, first_us));
}

/// A block the detector took for the line in hand, or one in its tail ([`Feed::heard`]).
pub fn heard(samples: &[i16], read_us: u64) {
    with_feed(|feed, outs| feed.heard(samples, read_us, outs));
}

/// The detector began a line ([`Feed::line_began`]).
pub fn line_began<'a>(blocks: impl IntoIterator<Item = (&'a [i16], u64)>) {
    with_feed(|feed, outs| feed.line_began(blocks, outs));
}

/// The coordinator admitted a heard line as `request` ([`Feed::line_admitted`]).
pub fn line_admitted(request: u64, first_read_us: u64) {
    with_feed(|feed, outs| feed.line_admitted(request, first_read_us, outs));
}

/// The detector ended the line in hand ([`Feed::line_ended`]).
pub fn line_ended(ended_us: u64) {
    with_feed(|feed, _| feed.line_ended(ended_us));
}

/// The detector let the line in hand go, faulted or was reset ([`Feed::line_dropped`]).
pub fn line_dropped() {
    with_feed(|feed, _| feed.line_dropped());
}

/// A hand Stop or the shutdown's last words ([`Feed::line_cancelled`]).
pub fn line_cancelled() {
    with_feed(|feed, _| feed.line_cancelled());
}

/// A block masked as the lamp's own sound ([`Feed::own_sound`]).
pub fn own_sound() {
    with_feed(|feed, outs| feed.own_sound(outs));
}

/// The microphone's privacy generation of each frame taken ([`Feed::privacy`]).
pub fn privacy(generation: u64) {
    with_feed(|feed, outs| feed.privacy(generation, outs));
}

/// The microphones close: a mute, the privacy switch, sleep. The stream ends at once.
pub fn closed() {
    with_feed(|feed, outs| feed.close(outs));
}

#[cfg(test)]
pub(crate) mod tests;
