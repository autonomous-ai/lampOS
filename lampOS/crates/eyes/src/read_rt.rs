//! Each camera read at real-time priority (`LAMP_EYES_CAMERA_READ_RT`,
//! development, #9157).
//!
//! A read (`try_frame`: dequeue, copy, queue again) has
//! `lamp_camera::READ_BUDGET_US` (10 ms) from its ask, and one that runs past
//! it fails the camera, which is closed and opened again after
//! `reopen::RETRY`: about 5 s with no looks. The eyes run at `Nice=10`, and
//! lamp-voice's threads at real-time round-robin priority 20 (its unit's
//! `CPUSchedulingPolicy=rr`). On lamp-6baf on 9 Dec the reads that failed ran
//! 19 to 156 ms, failing in whichever step they had reached (dequeue, copy
//! or queue): the eyes' main thread held off its CPU or waiting in the
//! kernel, not a slow camera.
//!
//! With the switch set to a priority (1 to [`MOST`]), [`ReadRt::around`]
//! runs each read with the main thread at `SCHED_FIFO` at it, from before the
//! read's budget begins to its return, and the thread's own policy and
//! priority again as the read returns or unwinds ([`Raised`]'s drop; the
//! niceness is kept). A read
//! is well under a millisecond, 25 a second. A failed read is slower raised:
//! the camera crate clears the 16 MiB frame buffer twice before it returns
//! the error (its read's and its port's error paths), some milliseconds at
//! that priority, once per failure, which closes the camera anyway. The unit
//! must allow the priority (`LimitRTPRIO=` at least it); if it does not, the
//! journal says so once and the reads go on at the thread's own policy. If
//! the thread cannot go back to its own policy, the eyes abort rather than
//! run their loop at real-time priority. Unset or anything else: off.
//!
//! On lamp-6baf on 9 Dec, 8 minutes of the monitor clip each, the lamp
//! speaking a test line every minute: 2 stalls with the switch off, 0 at 21,
//! the voice's playback no worse (gaps follow its answers, 1.5 an answer at
//! 21 against 2.0 off; no underrun or xrun either way).
//!
//! The other way tried, the eyes' main thread kept on lamp-6baf's two fast
//! cores (6 and 7) by CPU affinity, gave 19 stalls in the same 8 minutes:
//! they are the cores lamp-name is kept on at Nice=5
//! (`deploy/units/lamp-name.service`, `CPUAffinity=@FAST_CPUS@`). It is not
//! kept.

use std::io;

/// The switch: the real-time priority each read takes.
pub const ENVIRONMENT: &str = "LAMP_EYES_CAMERA_READ_RT";

/// The highest priority the switch takes: under the kernel's interrupt
/// threads (`SCHED_FIFO` 50), so a read never holds off an interrupt.
pub const MOST: i32 = 49;

/// The switch's priority, if it is a number from 1 to [`MOST`].
pub fn priority_of(value: Option<&str>) -> Option<i32> {
    value
        .and_then(|value| value.trim().parse::<i32>().ok())
        .filter(|priority| (1..=MOST).contains(priority))
}

/// The calls that read and change the calling thread's policy, and what a
/// failure to go back does: the system's in the eyes, fakes in the tests.
#[derive(Clone, Copy)]
pub struct Ops {
    /// The calling thread's policy and priority now.
    pub current: fn() -> io::Result<(i32, i32)>,
    pub fifo: fn(i32) -> io::Result<()>,
    /// The calling thread at a policy and priority again.
    pub restore: fn(i32, i32) -> io::Result<()>,
    pub lower_failed: fn(&io::Error),
}

impl Ops {
    /// The system's calls; a failure to go back aborts.
    pub const SYSTEM: Ops = Ops {
        current: current_policy,
        fifo: set_fifo,
        restore: set_policy,
        lower_failed: abort_still_raised,
    };
}

/// Runs reads raised, if the switch is on.
pub struct ReadRt {
    priority: Option<i32>,
    ops: Ops,
}

impl ReadRt {
    /// From [`ENVIRONMENT`], with the system's calls.
    pub fn from_environment() -> Self {
        Self::new(
            priority_of(std::env::var(ENVIRONMENT).ok().as_deref()),
            Ops::SYSTEM,
        )
    }

    pub fn new(priority: Option<i32>, ops: Ops) -> Self {
        Self { priority, ops }
    }

    /// The priority reads take, while the switch is on.
    pub fn priority(&self) -> Option<i32> {
        self.priority
    }

    /// `read` with the calling thread raised for it, if the switch is on and
    /// the raise is allowed, and put back as `read` returns or unwinds. A
    /// refused raise is said once and turns the switch off.
    pub fn around<T>(&mut self, read: impl FnOnce() -> T) -> T {
        let _raised = self.raise();
        read()
    }

    /// The calling thread at the switch's priority, held by the guard, which
    /// puts back the policy and priority it had; none with the switch off or
    /// the raise refused.
    pub fn raise(&mut self) -> Option<Raised> {
        let priority = self.priority?;
        let raised = (self.ops.current)().and_then(|previous| {
            (self.ops.fifo)(priority).map(|()| Raised {
                ops: self.ops,
                previous,
            })
        });
        match raised {
            Ok(raised) => Some(raised),
            Err(error) => {
                self.priority = None;
                eprintln!(
                    "lamp-eyes: {ENVIRONMENT}={priority}: the reads stay at the thread's own policy: {error} (the unit's LimitRTPRIO)"
                );
                None
            }
        }
    }
}

/// The calling thread raised: back to the policy and priority it had when
/// dropped, also while unwinding.
#[must_use = "the thread goes back to its own policy when this is dropped"]
pub struct Raised {
    ops: Ops,
    previous: (i32, i32),
}

impl Drop for Raised {
    fn drop(&mut self) {
        let (policy, priority) = self.previous;
        if let Err(error) = (self.ops.restore)(policy, priority) {
            (self.ops.lower_failed)(&error);
        }
    }
}

/// The eyes never run on at real-time priority: if the thread cannot go
/// back (it needs no privilege, so this should never be), they abort and
/// systemd starts them again.
fn abort_still_raised(error: &io::Error) {
    eprintln!(
        "lamp-eyes: {ENVIRONMENT}: back to the thread's own policy failed: {error}; aborting rather than run on at real-time priority"
    );
    std::process::abort();
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn set_fifo(priority: i32) -> io::Result<()> {
    let param = libc::sched_param {
        sched_priority: priority,
    };
    // SAFETY: the calling thread's own policy, with a valid parameter that
    // outlives the call.
    if unsafe { libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn current_policy() -> io::Result<(i32, i32)> {
    // SAFETY: reads the calling thread's own policy; no memory is passed.
    let policy = unsafe { libc::sched_getscheduler(0) };
    if policy < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut param = libc::sched_param { sched_priority: 0 };
    // SAFETY: the calling thread's own parameter, into a valid struct that
    // outlives the call.
    if unsafe { libc::sched_getparam(0, &mut param) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((policy, param.sched_priority))
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn set_policy(policy: i32, priority: i32) -> io::Result<()> {
    let param = libc::sched_param {
        sched_priority: priority,
    };
    // SAFETY: the calling thread's own policy, with a valid parameter that
    // outlives the call; the niceness is kept.
    if unsafe { libc::sched_setscheduler(0, policy, &param) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Elsewhere there is no camera to read: nothing to raise.
#[cfg(not(target_os = "linux"))]
fn set_fifo(_priority: i32) -> io::Result<()> {
    Err(io::Error::other("real-time reads are Linux only"))
}

#[cfg(not(target_os = "linux"))]
fn current_policy() -> io::Result<(i32, i32)> {
    Ok((0, 0))
}

#[cfg(not(target_os = "linux"))]
fn set_policy(_policy: i32, _priority: i32) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    thread_local! {
        /// What the fakes were asked, in order, on this test's thread.
        static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    fn note(call: &str) {
        CALLS.with(|calls| calls.borrow_mut().push(call.to_owned()));
    }

    fn calls() -> Vec<String> {
        CALLS.with(|calls| calls.borrow_mut().drain(..).collect())
    }

    fn fifo_ok(priority: i32) -> io::Result<()> {
        note(&format!("fifo {priority}"));
        Ok(())
    }

    fn fifo_refused(priority: i32) -> io::Result<()> {
        note(&format!("fifo {priority} refused"));
        Err(io::Error::from_raw_os_error(1))
    }

    fn current_ordinary() -> io::Result<(i32, i32)> {
        note("current");
        Ok((0, 0))
    }

    /// A thread at another policy than the ordinary one (`SCHED_BATCH`, 3).
    fn current_batch() -> io::Result<(i32, i32)> {
        note("current");
        Ok((3, 0))
    }

    fn restore_ok(policy: i32, priority: i32) -> io::Result<()> {
        note(&format!("restore {policy} {priority}"));
        Ok(())
    }

    fn restore_fails(_policy: i32, _priority: i32) -> io::Result<()> {
        note("restore failed");
        Err(io::Error::from_raw_os_error(1))
    }

    fn lower_failed(_: &io::Error) {
        note("abort");
    }

    const FAKE: Ops = Ops {
        current: current_ordinary,
        fifo: fifo_ok,
        restore: restore_ok,
        lower_failed,
    };

    #[test]
    fn the_switch_takes_a_priority_from_1_to_49_and_nothing_else() {
        assert_eq!(priority_of(Some("21")), Some(21));
        assert_eq!(priority_of(Some(" 31 ")), Some(31));
        assert_eq!(priority_of(Some("49")), Some(49));
        for wrong in ["0", "50", "99", "-1", "on", "", "21.5"] {
            assert_eq!(priority_of(Some(wrong)), None, "{wrong}");
        }
        assert_eq!(priority_of(None), None);
    }

    #[test]
    fn a_read_runs_raised_and_the_thread_goes_back_as_it_returns() {
        let mut rt = ReadRt::new(Some(21), FAKE);
        let got = rt.around(|| {
            note("read");
            7
        });
        assert_eq!(got, 7);
        assert_eq!(calls(), ["current", "fifo 21", "read", "restore 0 0"]);
        // And again for the next read: the switch stays on.
        rt.around(|| note("read"));
        assert_eq!(calls(), ["current", "fifo 21", "read", "restore 0 0"]);
    }

    #[test]
    fn a_read_that_panics_still_puts_the_thread_back() {
        let mut rt = ReadRt::new(Some(21), FAKE);
        let unwound = catch_unwind(AssertUnwindSafe(|| {
            rt.around(|| {
                note("read");
                panic!("a read that panics");
            })
        }));
        assert!(unwound.is_err());
        assert_eq!(calls(), ["current", "fifo 21", "read", "restore 0 0"]);
    }

    #[test]
    fn off_raises_nothing() {
        let mut rt = ReadRt::new(None, FAKE);
        rt.around(|| note("read"));
        assert_eq!(calls(), ["read"]);
    }

    #[test]
    fn a_refused_raise_reads_at_its_own_policy_and_turns_the_switch_off() {
        let mut rt = ReadRt::new(
            Some(21),
            Ops {
                fifo: fifo_refused,
                ..FAKE
            },
        );
        rt.around(|| note("read"));
        assert_eq!(calls(), ["current", "fifo 21 refused", "read"]);
        assert_eq!(rt.priority(), None);
        // Never asked again.
        rt.around(|| note("read"));
        assert_eq!(calls(), ["read"]);
    }

    #[test]
    fn a_thread_that_cannot_go_back_aborts() {
        let mut rt = ReadRt::new(
            Some(21),
            Ops {
                restore: restore_fails,
                ..FAKE
            },
        );
        rt.around(|| note("read"));
        assert_eq!(
            calls(),
            ["current", "fifo 21", "read", "restore failed", "abort"]
        );
    }

    /// Back to the policy the thread had, not the ordinary one.
    #[test]
    fn the_thread_goes_back_to_its_own_policy_not_the_ordinary_one() {
        let mut rt = ReadRt::new(
            Some(21),
            Ops {
                current: current_batch,
                ..FAKE
            },
        );
        rt.around(|| note("read"));
        assert_eq!(calls(), ["current", "fifo 21", "read", "restore 3 0"]);
    }

    /// The system's calls on a Linux host: raised inside the read and back
    /// after it, also after a caught panic; or, where the host refuses
    /// real-time priority, the switch off and the read at its own policy.
    #[cfg(target_os = "linux")]
    #[test]
    #[allow(unsafe_code)]
    fn on_linux_the_thread_goes_back_after_a_read_and_a_panic() {
        // SAFETY: reads the calling thread's own policy.
        let policy = || unsafe { libc::sched_getscheduler(0) };
        let before = policy();
        let mut rt = ReadRt::new(Some(1), Ops::SYSTEM);
        let inside = rt.around(policy);
        if rt.priority().is_none() {
            assert_eq!(inside, before);
            return;
        }
        assert_eq!(inside, libc::SCHED_FIFO);
        assert_eq!(policy(), before);
        let unwound = catch_unwind(AssertUnwindSafe(|| {
            rt.around(|| {
                assert_eq!(policy(), libc::SCHED_FIFO);
                panic!("a read that panics");
            })
        }));
        assert!(unwound.is_err());
        assert_eq!(policy(), before);
    }
}
