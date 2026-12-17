//! Ordinary Voice quiet policy for the first product switch. Recovery
//! must still be able to put a stopped or broken product back.
use crate::{
    quiet::{QUIET, Quiet},
    world::{Clock, Ears, Systemd},
};
use std::time::Duration;

pub(super) const VOICE: &str = "lamp-voice.service";

pub(super) struct Boundary<'a> {
    ears: &'a mut dyn Ears,
    clock: &'a dyn Clock,
    quiet: Quiet,
}

fn stopped(manager: &mut dyn Systemd) -> Result<bool, String> {
    let states = manager.states(&[VOICE.into()])?;
    match states.as_slice() {
        [s] if s.unit == VOICE => Ok(s.pid == 0
            && matches!(s.active.as_str(), "inactive" | "failed")
            && s.sub != "auto-restart"),
        _ => Err("cannot confirm legacy Voice state".into()),
    }
}

impl<'a> Boundary<'a> {
    pub(super) fn wait(
        ears: &'a mut dyn Ears,
        clock: &'a dyn Clock,
        manager: &mut dyn Systemd,
        within: Duration,
    ) -> Result<Self, String> {
        let start = clock.now_ms();
        let mut watch = Self {
            ears,
            clock,
            quiet: Quiet::new(start),
        };
        let mut told = false;
        loop {
            if stopped(manager)? {
                return Ok(watch);
            }
            let remaining =
                within.saturating_sub(Duration::from_millis(clock.now_ms().saturating_sub(start)));
            match watch.listen(remaining.min(Duration::from_secs(1))) {
                Ok(()) => return Ok(watch),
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
            self.quiet.hear(event, self.clock.now_ms());
        }
        self.quiet.for_at_least(QUIET, self.clock.now_ms())
    }

    // Approval, staging and daemon-reload may all block. Read queued
    // events again, but never wait out a new turn with the barrier armed.
    pub(super) fn confirm(&mut self, manager: &mut dyn Systemd) -> Result<(), String> {
        if stopped(manager)? {
            return Ok(());
        }
        self.listen(Duration::from_millis(250))
    }
}
