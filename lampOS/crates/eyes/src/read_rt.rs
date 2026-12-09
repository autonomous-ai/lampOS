//! Each camera read at real-time priority (`LAMP_EYES_CAMERA_READ_RT`,
//! development, #9157).
//!
//! A read (`try_frame`: dequeue, copy, queue again) has
//! `lamp_camera::READ_BUDGET_US` (10 ms) from its ask, and one that runs past
//! it fails the camera, which is closed and opened again after
//! `reopen::RETRY`: about 5 s with no looks. The eyes run at `Nice=10`, and
//! lamp-voice's threads at real-time round-robin priority 20 (its unit's
//! `CPUSchedulingPolicy=rr`): one of them waking on the read's CPU takes it at
//! once and keeps it for its whole burst. On lamp-6baf on 9 Dec the reads that
//! failed ran 19 to 88 ms, failing in whichever step they had reached
//! (dequeue, copy or queue): the eyes' main thread held off its CPU, not a
//! slow camera.
//!
//! With the switch set to a priority (1 to 49), the main thread takes
//! `SCHED_FIFO` at it for each read only, from before the read's budget
//! begins to right after it returns, and the ordinary policy at once again
//! (its niceness is kept): a read is well under a millisecond, 25 a second.
//! The unit must allow it (`LimitRTPRIO=` at least that priority); if it does
//! not, the journal says so once and the reads go on at the ordinary policy.
//! Unset or anything else: off, as before.
//!
//! [`CPUS_ENVIRONMENT`] (`LAMP_EYES_CAMERA_READ_CPUS`, development, #9157),
//! the other way tried: the eyes' main thread, which reads the camera, kept
//! on the CPUs listed (`6,7`, lamp-6baf's two big cores), set once as the
//! camera loop begins, after the threads started before it (a thread the
//! main thread starts later takes the same CPUs). It needs no privilege and
//! preempts nothing; lamp-voice's real-time threads may run on any CPU, so
//! it is measured, not assumed.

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

/// The other switch: the CPUs the main thread is kept on.
pub const CPUS_ENVIRONMENT: &str = "LAMP_EYES_CAMERA_READ_CPUS";

/// The CPUs a list names (`6,7`): each under 64, at least one, no repeats.
pub fn cpus_of(value: Option<&str>) -> Option<Vec<usize>> {
    let mut cpus = Vec::new();
    for part in value?.split(',') {
        let cpu = part.trim().parse::<usize>().ok().filter(|cpu| *cpu < 64)?;
        if cpus.contains(&cpu) {
            return None;
        }
        cpus.push(cpu);
    }
    (!cpus.is_empty()).then_some(cpus)
}

/// The calling thread kept on `cpus`.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub fn pin_calling_thread(cpus: &[usize]) -> std::io::Result<()> {
    // SAFETY: a zeroed cpu_set_t is the empty set.
    let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
    for cpu in cpus {
        // SAFETY: each CPU is under 64, inside the set's 1024 bits.
        unsafe { libc::CPU_SET(*cpu, &mut set) };
    }
    // SAFETY: the calling thread's own affinity, with a set that outlives
    // the call and its true size.
    if unsafe { libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn pin_calling_thread(_cpus: &[usize]) -> std::io::Result<()> {
    Err(std::io::Error::other("CPU affinity is Linux only"))
}

/// Raises the calling thread for a read and puts it back after.
#[derive(Debug)]
pub struct ReadRt {
    priority: Option<i32>,
    /// Reads raised, and raises refused (the unit's limit), since the last
    /// [`ReadRt::take_counts`].
    raised: u64,
    refused: u64,
}

impl ReadRt {
    /// From [`ENVIRONMENT`].
    pub fn from_environment() -> Self {
        Self::new(priority_of(std::env::var(ENVIRONMENT).ok().as_deref()))
    }

    pub fn new(priority: Option<i32>) -> Self {
        Self {
            priority,
            raised: 0,
            refused: 0,
        }
    }

    pub fn priority(&self) -> Option<i32> {
        self.priority
    }

    /// Before a read: the calling thread at the switch's priority. True if
    /// it was raised (and must be put back with [`ReadRt::lower`]). A refusal
    /// is said once and turns the switch off.
    pub fn raise(&mut self) -> bool {
        let Some(priority) = self.priority else {
            return false;
        };
        match set_fifo(priority) {
            Ok(()) => {
                self.raised += 1;
                true
            }
            Err(error) => {
                self.refused += 1;
                self.priority = None;
                eprintln!(
                    "lamp-eyes: {ENVIRONMENT}={priority}: the read stays at the ordinary policy: {error} (the unit's LimitRTPRIO)"
                );
                false
            }
        }
    }

    /// After a read that [`ReadRt::raise`] raised: the ordinary policy again.
    pub fn lower(&mut self) {
        if let Err(error) = set_ordinary() {
            // Lowering needs no privilege; if it ever fails, stop raising.
            eprintln!("lamp-eyes: {ENVIRONMENT}: back to the ordinary policy failed: {error}");
            self.priority = None;
        }
    }

    /// Reads raised and raises refused since the last call.
    pub fn take_counts(&mut self) -> (u64, u64) {
        (
            std::mem::take(&mut self.raised),
            std::mem::take(&mut self.refused),
        )
    }
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn set_fifo(priority: i32) -> std::io::Result<()> {
    let param = libc::sched_param {
        sched_priority: priority,
    };
    // SAFETY: the calling thread's own policy, with a valid parameter that
    // outlives the call.
    if unsafe { libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn set_ordinary() -> std::io::Result<()> {
    let param = libc::sched_param { sched_priority: 0 };
    // SAFETY: as above; the ordinary policy keeps the thread's niceness.
    if unsafe { libc::sched_setscheduler(0, libc::SCHED_OTHER, &param) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Elsewhere there is no camera to read: nothing to raise.
#[cfg(not(target_os = "linux"))]
fn set_fifo(_priority: i32) -> std::io::Result<()> {
    Err(std::io::Error::other("real-time reads are Linux only"))
}

#[cfg(not(target_os = "linux"))]
fn set_ordinary() -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_cpus_switch_takes_a_list_of_distinct_cpus() {
        assert_eq!(cpus_of(Some("6,7")), Some(vec![6, 7]));
        assert_eq!(cpus_of(Some(" 4 , 5 ")), Some(vec![4, 5]));
        assert_eq!(cpus_of(Some("0")), Some(vec![0]));
        for wrong in ["", "6,,7", "6,6", "64", "a", "6;7", "-1"] {
            assert_eq!(cpus_of(Some(wrong)), None, "{wrong}");
        }
        assert_eq!(cpus_of(None), None);
    }

    #[test]
    fn off_raises_nothing() {
        let mut rt = ReadRt::new(None);
        assert!(!rt.raise());
        assert_eq!(rt.take_counts(), (0, 0));
    }

    /// Off Linux (and on a Linux host without the limit) a raise is refused,
    /// said once, and the switch goes off: the reads go on as before.
    #[test]
    fn a_refused_raise_turns_the_switch_off() {
        let mut rt = ReadRt::new(Some(21));
        if rt.raise() {
            // A host that allows it: put the test thread back.
            rt.lower();
            return;
        }
        assert_eq!(rt.priority(), None);
        assert!(!rt.raise());
        assert_eq!(rt.take_counts(), (0, 1));
    }
}
