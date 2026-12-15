//! The main loop's pace while the camera is open (#8964's CPU goal; 15 Dec
//! 2026).
//!
//! The loop turned every 5 ms whatever came, 150 to 170 times a second on
//! lamp-6baf. Each turn asks the camera for a frame (with its real-time
//! raise), reads the bus and the who socket, renews the eyes' entries and
//! the like, and on the looptimers diagnostic (15 Dec 19:32) those turns
//! took about 4 points of a core with or without a face: the reads 1.36,
//! the upkeep 0.88, the who socket 0.73 and the rest about 1.3. A frame
//! comes only every 40 ms (25 a second), and a look only follows one.
//!
//! So after each frame read the loop sleeps until [`EARLY`] before the
//! next is due (the camera's interval after the last frame was read), at
//! most [`MOST`], then turns every [`POLL`] as before until it comes. With
//! no frame for an interval (the camera late or stalled) every turn is
//! [`POLL`] apart, as before. The sleep is the permission's wait
//! (`permit::Permit::wait`): a permission heard, given or taken back, wakes
//! the loop at once, so the camera still closes the moment it is taken
//! back.
//!
//! What it costs: a frame is read up to [`EARLY`] plus [`POLL`] after it
//! came if it came early, and the who socket and the bus are read at each
//! turn, at most [`MOST`] apart instead of 5 ms (eyes.md, "The loop's
//! pace").

use std::time::{Duration, Instant};

/// How long before the next frame is due the loop wakes for it.
/// Under [`POLL`], so a frame on time is read at the turn after the wake.
pub const EARLY: Duration = Duration::from_millis(4);
/// A turn's sleep while a frame is due or late: the loop's old pace.
pub const POLL: Duration = Duration::from_millis(5);
/// The longest sleep between turns while the camera is open.
pub const MOST: Duration = Duration::from_millis(40);

/// When the loop turns next, from when its last frame was read.
#[derive(Debug)]
pub struct Pace {
    interval: Duration,
    last: Option<Instant>,
}

impl Pace {
    /// For a camera giving a frame every `interval`.
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last: None,
        }
    }

    /// A frame was read at `at`.
    pub fn framed(&mut self, at: Instant) {
        self.last = Some(at);
    }

    /// The camera closed: the next frame is not expected at any time.
    pub fn closed(&mut self) {
        self.last = None;
    }

    /// How long to sleep from `now` before the next turn: until [`EARLY`]
    /// before the next frame is due, at most [`MOST`]; [`POLL`] once it is
    /// due or late, or with no frame read yet.
    pub fn wait(&self, now: Instant) -> Duration {
        let Some(last) = self.last else {
            return POLL;
        };
        match (last + self.interval).checked_sub(EARLY) {
            Some(wake) if wake > now => (wake - now).clamp(POLL, MOST),
            _ => POLL,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_millis(40);

    #[test]
    fn after_a_frame_the_loop_sleeps_until_just_before_the_next() {
        let t0 = Instant::now();
        let mut pace = Pace::new(FRAME);
        // No frame yet: the old pace.
        assert_eq!(pace.wait(t0), POLL);
        pace.framed(t0);
        // Just read: 40 ms less 4.
        assert_eq!(pace.wait(t0), Duration::from_millis(36));
        assert_eq!(
            pace.wait(t0 + Duration::from_millis(20)),
            Duration::from_millis(16)
        );
        // Within the old pace of the wake: one old turn, no shorter.
        assert_eq!(pace.wait(t0 + Duration::from_millis(34)), POLL);
        // Due, then late: every 5 ms as before, until a frame comes.
        assert_eq!(pace.wait(t0 + Duration::from_millis(36)), POLL);
        assert_eq!(pace.wait(t0 + Duration::from_millis(200)), POLL);
    }

    #[test]
    fn a_slow_camera_never_sleeps_the_loop_past_the_most() {
        let t0 = Instant::now();
        let mut pace = Pace::new(Duration::from_millis(200));
        pace.framed(t0);
        assert_eq!(pace.wait(t0), MOST);
    }

    #[test]
    fn a_closed_camera_takes_the_old_pace_until_its_first_frame() {
        let t0 = Instant::now();
        let mut pace = Pace::new(FRAME);
        pace.framed(t0);
        pace.closed();
        assert_eq!(pace.wait(t0), POLL);
    }

    /// At 25 frames a second, each on time, the loop turns at most twice a
    /// frame: the wake just before it, then the turn that reads it (or the
    /// wake reads it, when the last frame was read late): 40 to 50 a second
    /// against the 150 to 200 of the old pace.
    #[test]
    fn at_25_a_second_the_loop_turns_at_most_twice_a_frame() {
        let t0 = Instant::now();
        let mut pace = Pace::new(FRAME);
        let (mut now, mut turns, mut next_frame) = (t0, 0u32, t0);
        while now < t0 + Duration::from_secs(1) {
            turns += 1;
            if now >= next_frame {
                pace.framed(now);
                next_frame += FRAME;
            }
            now += pace.wait(now);
        }
        assert!((40..=50).contains(&turns), "{turns} turns a second");
    }
}
