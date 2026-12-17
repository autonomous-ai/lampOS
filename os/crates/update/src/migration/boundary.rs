//! Ordinary Voice quiet policy for the first product switch. Recovery
//! must still be able to put a stopped or broken product back.
mod waiting;
use crate::{
    quiet::{Heard, QUIET, Quiet},
    world::{Clock, Ears, Systemd},
};
use std::time::Duration;

pub(super) const VOICE: &str = "lamp-voice.service";

pub(super) struct Boundary<'a> {
    ears: &'a mut dyn Ears,
    clock: &'a dyn Clock,
    quiet: Quiet,
    reports: waiting::Watch,
    admitted: Option<u64>,
}

fn running(manager: &mut dyn Systemd) -> Result<Option<u32>, String> {
    let states = manager.states(&[VOICE.into()])?;
    match states.as_slice() {
        [s] if s.unit == VOICE
            && s.pid == 0
            && matches!(s.active.as_str(), "inactive" | "failed")
            && s.sub != "auto-restart" =>
        {
            Ok(None)
        }
        [s] if s.unit == VOICE && s.active == "active" && s.sub == "running" => Ok(Some(s.pid)),
        [s] if s.unit == VOICE => Ok(Some(0)),
        _ => Err("cannot confirm legacy Voice state".into()),
    }
}

impl<'a> Boundary<'a> {
    pub(super) fn wait(
        ears: &'a mut dyn Ears,
        clock: &'a dyn Clock,
        manager: &mut dyn Systemd,
        within: Duration,
        bus: Option<&std::path::Path>,
    ) -> Result<Self, String> {
        let reports = match bus.map(waiting::Watch::open) {
            Some(Ok(reports)) => reports,
            Some(Err(_)) => {
                eprintln!(
                    "lamp-update: legacy Voice diagnostics unavailable, using ordinary quiet"
                );
                waiting::Watch::default()
            }
            None => waiting::Watch::default(),
        };
        Self::observe(ears, clock, manager, within, reports)
    }

    fn observe(
        ears: &'a mut dyn Ears,
        clock: &'a dyn Clock,
        manager: &mut dyn Systemd,
        within: Duration,
        reports: waiting::Watch,
    ) -> Result<Self, String> {
        let start = clock.now_ms();
        let mut watch = Self {
            ears,
            clock,
            quiet: Quiet::new(start),
            reports,
            admitted: None,
        };
        let mut told = false;
        loop {
            let Some(pid) = running(manager)? else {
                return Ok(watch);
            };
            let remaining =
                within.saturating_sub(Duration::from_millis(clock.now_ms().saturating_sub(start)));
            match watch.listen(remaining.min(Duration::from_secs(1))) {
                Ok(()) => return Ok(watch),
                Err(_) if let Some(first) = watch.reports.ready(pid, 0) => {
                    watch.admitted = Some(first);
                    return Ok(watch);
                }
                Err(why)
                    if Duration::from_millis(clock.now_ms().saturating_sub(start)) >= within =>
                {
                    return Err(format!("no quiet moment in {} s: {why}", within.as_secs()));
                }
                Err(why) if !told => {
                    eprintln!("lamp-update: waiting for a quiet moment: {why}");
                    told = true;
                }
                Err(_) => {}
            }
        }
    }

    fn listen(&mut self, wait: Duration) -> Result<(), String> {
        for event in self.ears.listen(wait) {
            if matches!(event, Heard::Speech | Heard::State(_)) {
                self.reports.reset();
            }
            self.quiet.hear(event, self.clock.now_ms());
        }
        self.quiet.for_at_least(QUIET, self.clock.now_ms())
    }

    // Approval, staging and daemon-reload may all block. Read queued
    // events again, but never wait out a new turn with the barrier armed.
    pub(super) fn confirm(&mut self, manager: &mut dyn Systemd) -> Result<(), String> {
        let start = self.clock.now_ms();
        let after = pai_bus::monotonic_us();
        let Some(pid) = running(manager)? else {
            // A dormant service can stay dormant. Losing a publisher
            // cannot confirm the diagnostic run that admitted the job.
            if self.admitted.is_some() {
                return Err("legacy Voice disappeared after microphone wait".into());
            }
            return Ok(());
        };
        let Some(first) = self.admitted else {
            return self.listen(Duration::from_millis(250));
        };
        // A report queued during staging cannot stand for the present.
        // Keep draining speech while waiting for one new report, never
        // wait out a change of session under the fence.
        let clock = self.clock;
        let elapsed = || clock.now_ms().saturating_sub(start);
        while elapsed() < 2000 {
            let _ = self.listen(Duration::from_millis(
                50.min(2000u64.saturating_sub(elapsed())),
            ));
            if self.reports.ready(pid, after) == Some(first) {
                if running(manager)? != Some(pid) {
                    break;
                }
                let _ = self.listen(Duration::ZERO);
                if elapsed() <= 2000 && self.reports.ready(pid, after) == Some(first) {
                    return Ok(());
                }
                break;
            }
        }
        Err("legacy Voice did not confirm its microphone wait after reload".into())
    }
}
