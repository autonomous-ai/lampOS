//! Streaming, cancellable journalctl ownership. Adapted from Cloud's bounded
//! report query reader: retain an unreaped group leader until pipe EOF.
use crate::{
    journal::{Reducer, Reduction, Window},
    schedule::{CHECK_MS, NIGHT_BYTES, NIGHT_MS},
};
use std::{
    io::{self, Read},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

pub struct Budget {
    until: Instant,
    remaining: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self::new(Duration::from_millis(NIGHT_MS), NIGHT_BYTES)
    }
}

impl Budget {
    pub fn new(time: Duration, bytes: u64) -> Self {
        Self {
            until: Instant::now() + time,
            remaining: bytes.min(NIGHT_BYTES),
        }
    }

    pub fn available(&self) -> bool {
        Instant::now() < self.until && self.remaining > 0
    }
}

struct Owned {
    child: Child,
    reaped: bool,
}

impl Owned {
    fn kill(&mut self) {
        if self.reaped {
            return;
        }
        let group = rustix::process::Pid::from_child(&self.child);
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        let _ = self.child.kill();
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.reaped {
            self.kill();
            let _ = self.child.wait();
        }
    }
}

pub fn collect(
    command: &mut Command,
    window: Window,
    budget: &mut Budget,
    allowed: impl FnMut() -> bool,
) -> Result<Reduction, &'static str> {
    collect_with_implicit(command, window, budget, false, allowed)
}

/// The extra diagnostic methods require a separately accepted consumer.
/// Keeping this opt-in preserves the original two-row producer by default.
pub fn collect_with_implicit(
    command: &mut Command,
    window: Window,
    budget: &mut Budget,
    implicit: bool,
    mut allowed: impl FnMut() -> bool,
) -> Result<Reduction, &'static str> {
    if !budget.available() || !allowed() {
        return Err("scorecard collection cancelled");
    }
    let mut reducer =
        Reducer::with_implicit(window, implicit).map_err(|_| "invalid journal window")?;
    // First-use grammar initialization is outside the interaction path, but
    // may outlast a permit or the remaining allowance.
    if !budget.available() || !allowed() {
        return Err("scorecard collection cancelled");
    }
    let mut owned = Owned {
        child: command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|_| "cannot start journal reader")?,
        reaped: false,
    };
    let mut output = owned
        .child
        .stdout
        .take()
        .ok_or("journal reader has no pipe")?;
    let flags = rustix::fs::fcntl_getfl(&output).map_err(|_| "cannot inspect journal pipe")?;
    rustix::fs::fcntl_setfl(&output, flags | rustix::fs::OFlags::NONBLOCK)
        .map_err(|_| "cannot make journal pipe nonblocking")?;
    let mut buffer = [0; 8192];
    loop {
        if !budget.available() {
            return Err("nightly journal allowance exhausted");
        }
        if !allowed() {
            return Err("scorecard collection cancelled");
        }
        let eof = match output.read(&mut buffer) {
            Ok(0) => true,
            Ok(count) => {
                if count as u64 > budget.remaining {
                    return Err("nightly journal byte allowance exhausted");
                }
                budget.remaining -= count as u64;
                reducer
                    .feed(&buffer[..count])
                    .map_err(|_| "journal input refused")?;
                continue;
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => false,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err("journal pipe read failed"),
        };
        if eof {
            let exited = match rustix::process::waitid(
                rustix::process::WaitId::Pid(rustix::process::Pid::from_child(&owned.child)),
                rustix::process::WaitIdOptions::EXITED
                    | rustix::process::WaitIdOptions::NOHANG
                    | rustix::process::WaitIdOptions::NOWAIT,
            ) {
                Ok(exited) => exited,
                Err(rustix::io::Errno::INTR) => continue,
                Err(rustix::io::Errno::CHILD) => {
                    // Another reaper consumed the ownership proof. Never
                    // signal a process group whose identity may be reused.
                    owned.reaped = true;
                    return Err("journal child ownership lost");
                }
                Err(_) => return Err("journal child status unavailable"),
            };
            if let Some(exited) = exited {
                owned.kill();
                match owned.child.wait() {
                    Ok(_) => owned.reaped = true,
                    Err(error) => {
                        if error.raw_os_error() == Some(rustix::io::Errno::CHILD.raw_os_error()) {
                            owned.reaped = true;
                        }
                        return Err("journal child reap failed");
                    }
                }
                if exited.exit_status() != Some(0) {
                    return Err("journal reader failed");
                }
                if !budget.available() || !allowed() {
                    return Err("scorecard collection cancelled");
                }
                return reducer.finish().map_err(|_| "journal input refused");
            }
        }
        std::thread::sleep(Duration::from_millis(CHECK_MS));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn window() -> Window {
        Window {
            start_us: 1_795_910_400_000_000,
            end_us: 1_795_996_800_000_000,
        }
    }
    fn shell(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn a_slow_child_is_cancelled_and_reaped_without_waiting_for_output() {
        let began = Instant::now();
        let stop_at = began + Duration::from_millis(80);
        let result = collect(
            &mut shell("sleep 30"),
            window(),
            &mut Budget::default(),
            || Instant::now() < stop_at,
        );
        assert_eq!(result.unwrap_err(), "scorecard collection cancelled");
        // A broad leak/deadlock bound, not the 100 ms device latency target.
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
    }

    #[test]
    fn a_descendant_holding_stdout_cannot_hide_behind_its_exited_leader() {
        let began = Instant::now();
        let result = collect(
            &mut shell("sleep 30 & exit 0"),
            window(),
            &mut Budget::new(Duration::from_millis(100), 4096),
            || true,
        );
        assert!(result.is_err());
        assert!(began.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn nonzero_exit_and_oversized_input_never_make_a_partial_measurement() {
        assert!(
            collect(
                &mut shell("printf '{bad}'; exit 2"),
                window(),
                &mut Budget::default(),
                || true
            )
            .is_err()
        );
        assert!(
            collect(
                &mut shell("printf '12345678901234567890'"),
                window(),
                &mut Budget::new(Duration::from_secs(1), 10),
                || true
            )
            .is_err()
        );
    }

    #[test]
    fn budget_is_shared_by_days_not_recreated_per_subprocess() {
        let mut budget = Budget::new(Duration::from_secs(2), 4096);
        assert!(collect(&mut shell("exit 0"), window(), &mut budget, || true).is_ok());
        budget.until = Instant::now();
        assert!(collect(&mut shell("exit 0"), window(), &mut budget, || true).is_err());
    }
}
