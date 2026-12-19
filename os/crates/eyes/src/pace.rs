//! The main loop's pace while the camera is open (#8964's CPU goal; 15 Dec
//! 2026).
//!
//! The loop turned every 5 ms whatever came, 150 to 170 times a second on
//! lamp-6baf. Each turn asks the camera for a frame (with its real-time
//! raise), reads the bus and the who socket, renews the eyes' entries and
//! the like. On the looptimers diagnostic (15 Dec 19:32) those turns took
//! about 4 points of a core with or without a face: the reads 1.36, the
//! upkeep 0.88, the who socket 0.73, the rest about 1.3. A frame comes only
//! every 40 ms (25 a second), and a look only follows one.
//!
//! So the loop sleeps between the moments something is due:
//!
//! - **The next frame:** its capture is the last frame's capture plus the
//!   frames' interval: the smallest gap between the captures of the last
//!   [`DELAYS`] frames, the opened mode's until [`GAPS_KNOWN`] are known
//!   ([`Pace::interval_us`]), so a camera slower than its mode (a dim room)
//!   is not polled for frames that are not coming. It can be read the
//!   smallest read delay seen lately after that. The loop wakes then
//!   ([`EARLY`], none before), but [`POLL`] early for one frame in each
//!   [`DELAYS`] (the first after an opening among them), and again for the
//!   next while such a look finds a frame sooner than the delay learned
//!   ([`Pace::framed`]): otherwise a slow first read would stay the delay it
//!   learns. Counting from the capture, not from
//!   when the last frame was read, keeps a long turn (a look takes 50 to
//!   90 ms on the lamp) from making every later frame late as well.
//! - **A look:** while a frame is held, the loop wakes when the look is due
//!   (`LOOK_EVERY` or `GLANCE_EVERY` after the last), so the looks keep
//!   their cadence and take the newest frame, as on the old pace; one begun
//!   within [`POLL`] of its due time counts from that time ([`look_start`]),
//!   so a turn's own work never pushes the next one later.
//! - **At most [`MOST`] apart**, so the who socket and the bus wait at most
//!   that long for a turn. Once something is due or late, every turn is
//!   [`POLL`] apart, as before; with no frame read yet, the same.
//!
//! The sleep is the permission's wait (`permit::Permit::wait`): any grant
//! the voice gives (a yes, a no, a receipt's ask), on `voice/camera_permit`
//! or the `eyes/permit` service, wakes the loop at once, so the camera still
//! closes the moment it is taken back; and it never outlasts the permission
//! (`main.rs`), so one that runs out closes the camera on time too.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// How long before the next frame can be read the loop wakes for it: none,
/// it wakes when the frame can be read, so a frame on time is read at that
/// turn, with no empty turn before it (the review).
pub const EARLY: Duration = Duration::ZERO;
/// A turn's sleep while something is due or late: the loop's old pace.
pub const POLL: Duration = Duration::from_millis(5);
/// The longest sleep between turns while the camera is open.
pub const MOST: Duration = Duration::from_millis(40);
/// Frames whose read delay (read less capture), and whose capture gaps, the
/// smallest is taken of.
pub const DELAYS: usize = 50;
/// Capture gaps known before the frames' own interval stands for the mode's.
pub const GAPS_KNOWN: usize = 5;

/// When a look that begins at `now` counts from, the last one having
/// counted from `last` and looks being due `every`: its due time, if it
/// begins within [`POLL`] of it, so the looks keep their cadence whatever
/// the turn's own work; else `now`.
pub fn look_start(last: Instant, every: Duration, now: Instant) -> Instant {
    let due = last + every;
    match now.checked_duration_since(due) {
        Some(late) if late <= POLL => due,
        _ => now,
    }
}

/// The look grid after a look whose `faces` ask waited out pai-npu's pace
/// (`npu::PACE_WAIT_MOST`): `looked_at` moved by `moved`, the time from its
/// refused ask's start to its answered one's (`npu::Paced::take_last`), so
/// the next look reaches pai-npu a whole step after the ask it took.
/// pai-npu paces from the ask it took last: on the grid as it was, the next
/// look would come that much early, wait again, and longer each time, up to
/// the CPU (#11357's review).
pub fn look_moved(looked_at: Instant, moved: Duration) -> Instant {
    looked_at + moved
}

/// When the loop turns next, all times in microseconds of the monotonic
/// clock (`pai_ipc::monotonic_us`).
#[derive(Debug)]
pub struct Pace {
    /// The opened mode's interval: the frames' until their own gaps are known.
    mode_us: u64,
    /// The newest frame read: its capture, or when it was read if the
    /// driver gave no capture time.
    last_us: Option<u64>,
    /// The read delays of the last [`DELAYS`] frames with a capture time.
    delays: VecDeque<u64>,
    /// The last frame's capture time, if it had one, and the gaps between
    /// the captures of the last [`DELAYS`] frames.
    last_capture_us: Option<u64>,
    gaps: VecDeque<u64>,
    /// Frames read with a capture time since the opening.
    reads: u64,
    /// Whether the next frame is looked for [`POLL`] early.
    probe: bool,
}

impl Pace {
    /// For a camera giving a frame every `interval`.
    pub fn new(interval: Duration) -> Self {
        Self {
            mode_us: micros(interval),
            last_us: None,
            delays: VecDeque::with_capacity(DELAYS),
            last_capture_us: None,
            gaps: VecDeque::with_capacity(DELAYS),
            reads: 0,
            probe: false,
        }
    }

    /// The camera opened in a mode giving a frame every `interval` (its
    /// negotiated frame interval; none: as before). The last frame and the
    /// delays are the last opening's: forgotten.
    pub fn opened(&mut self, interval: Option<Duration>) {
        if let Some(interval) = interval.filter(|interval| !interval.is_zero()) {
            self.mode_us = micros(interval);
        }
        self.last_us = None;
        self.delays.clear();
        self.last_capture_us = None;
        self.gaps.clear();
        self.reads = 0;
        self.probe = false;
    }

    /// The frames' interval: the smallest gap between the captures of the
    /// last [`DELAYS`] frames once [`GAPS_KNOWN`] are known, else the opened
    /// mode's. The camera's own pace, not its mode's: a camera slower than
    /// its mode (a dim room, 15 a second in a 25-a-second mode) is not polled
    /// for frames that are not coming, and one faster than its mode says is
    /// read on time.
    pub fn interval_us(&self) -> u64 {
        if self.gaps.len() >= GAPS_KNOWN {
            self.gaps.iter().min().copied().unwrap_or(self.mode_us)
        } else {
            self.mode_us
        }
    }

    /// A frame captured at `captured_us` (0: the driver gave no time) was
    /// read at `read_us`.
    pub fn framed(&mut self, captured_us: u64, read_us: u64) {
        if captured_us == 0 || captured_us > read_us {
            self.last_us = Some(read_us);
            self.last_capture_us = None;
            return;
        }
        let learned = self.delays.iter().min().copied();
        let delay = read_us - captured_us;
        if self.delays.len() == DELAYS {
            self.delays.pop_front();
        }
        self.delays.push_back(delay);
        // The next frame is looked for [`POLL`] early after the first of
        // each [`DELAYS`] frames, and after an early look found this one
        // sooner than the delay learned, until one finds none: the delay
        // learned comes down to the camera's own, whatever the first read.
        self.reads += 1;
        self.probe =
            self.reads % DELAYS as u64 == 1 || learned.is_some_and(|learned| delay < learned);
        // The gap from the last frame's capture, when it had one.
        if let Some(last) = self.last_capture_us.filter(|last| *last < captured_us) {
            if self.gaps.len() == DELAYS {
                self.gaps.pop_front();
            }
            self.gaps.push_back(captured_us - last);
        }
        self.last_capture_us = Some(captured_us);
        self.last_us = Some(captured_us);
    }

    /// When the next frame can be read: the last capture plus the interval
    /// plus the smallest read delay of late (none: the last frame was timed
    /// by its read).
    pub fn next_frame_us(&self) -> Option<u64> {
        let last = self.last_us?;
        let delay = self.delays.iter().min().copied().unwrap_or(0);
        Some(last + self.interval_us() + delay)
    }

    /// How long to sleep from `now_us` before the next turn: until
    /// [`EARLY`] before the next frame can be read ([`POLL`] for a frame
    /// looked for early, [`Pace::framed`]) and no later than
    /// `look_due_us` (a look due on a frame already held), at least
    /// [`POLL`] and at most [`MOST`]; [`POLL`] once either is due or late,
    /// or with no frame read yet.
    pub fn wait(&self, now_us: u64, look_due_us: Option<u64>) -> Duration {
        let frame = match self.next_frame_us() {
            Some(next) => {
                let early = if self.probe { POLL } else { EARLY };
                next.saturating_sub(micros(early)).saturating_sub(now_us)
            }
            None => 0,
        };
        let look = look_due_us.map_or(u64::MAX, |due| due.saturating_sub(now_us));
        Duration::from_micros(frame.min(look)).clamp(POLL, MOST)
    }
}

fn micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;
