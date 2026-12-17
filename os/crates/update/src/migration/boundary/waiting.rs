//! 21233 and 21434 publish diagnostics instead of voice/state while
//! waiting for the microphones to open. Only the service's live datagrams
//! count. Aggregated health, a retained message and silence cannot qualify.

use pai_bus::{Bus, Message, caller::Caller, monotonic_us};
use pai_msgs::{Diagnostic, Level, MICROPHONES_OFF};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

const GAP: u64 = 2_000_000;
const REASONS: &[(Level, &str)] = &[
    (Level::Ok, "(the privacy switch)"),
    (Level::Ok, "(muted)"),
    (Level::Ok, "(asleep: a hand held on the head)"),
    (
        Level::Warn,
        "(muted by the restart guard after a fault, not by choice)",
    ),
    (Level::Warn, "until the privacy switch can be read"),
    (Level::Ok, "(reading the privacy switch)"),
    // This mid-session wait lasts at most 10 s. It cannot borrow
    // another reason's time to complete the 45 s window.
    (
        Level::Warn,
        "(an audio device went mid-run; waiting up to 10 s for it to come back)",
    ),
];
const OWED: &str = "; a reminder is owed, to be said when they open";

fn waiting(d: &Diagnostic) -> bool {
    let Some(text) = d
        .message
        .strip_prefix(MICROPHONES_OFF)
        .and_then(|s| s.strip_prefix(' '))
    else {
        return false;
    };
    let mut expected = Diagnostic::new(d.level, "voice", &d.message);
    let reason = if let Some(reason) = text.strip_suffix(OWED) {
        expected = expected.with("reminder", "owed");
        reason
    } else {
        text
    };
    REASONS.contains(&(d.level, reason)) && *d == expected.with("link", "closed")
}

struct Run {
    pid: u32,
    boot: String,
    report: Diagnostic,
    first: u64,
    last: u64,
    seq: u64,
}

#[derive(Default)]
struct History(Option<Run>);

impl History {
    fn hear(&mut self, msg: &Message, caller: Option<&Caller>, now: u64) {
        let h = &msg.header;
        // Other services share diagnostics. The renamed bus library
        // doesn't recognize lampos.slice, so check the kernel PID against
        // systemd's MainPID for lamp-voice.service at both decisions.
        if h.source != "voice" {
            return;
        }
        let prior = self.0.take();
        let Some(sender) = caller.filter(|c| c.uid == 0 && c.pid > 1) else {
            return;
        };
        if msg.expired
            || h.topic != Diagnostic::TOPIC
            || h.kind != pai_bus::Kind::Event
            || h.type_name.as_deref() != Some(Diagnostic::TYPE)
            || h.at_us > now
            || now - h.at_us > GAP
            || h.boot.is_empty()
            || h.seq == 0
        {
            return;
        }
        let Ok(report) = msg.parse::<Diagnostic>() else {
            return;
        };
        if !waiting(&report) {
            return;
        }
        let first = prior
            .filter(|p| {
                p.pid == sender.pid
                    && p.boot == h.boot
                    && p.report == report
                    && p.seq.checked_add(1) == Some(h.seq)
                    && msg.gap == 0
                    && !msg.publisher_restarted
                    && h.at_us > p.last
                    && h.at_us - p.last <= GAP
            })
            .map_or(h.at_us, |p| p.first);
        self.0 = Some(Run {
            pid: sender.pid,
            boot: h.boot.clone(),
            report,
            first,
            last: h.at_us,
            seq: h.seq,
        });
    }

    fn ready(&self, pid: u32, now: u64, after: u64) -> Option<u64> {
        let r = self.0.as_ref()?;
        (r.pid == pid
            && r.last > after
            && r.last <= now
            && now - r.last <= GAP
            && r.last - r.first >= super::QUIET.as_micros() as u64)
            .then_some(r.first)
    }
}

// Drain this shared event stream even during the grant check and reload.
// Keep only one run. A failed subscriber leaves ordinary quiet unchanged.
#[derive(Default)]
pub(super) struct Watch {
    history: Arc<Mutex<History>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        // Release the legacy bus before the job changes its runtime paths.
        if let Some(worker) = self.worker.take() {
            drop(std::mem::take(&mut self.history));
            let _ = worker.join();
        }
    }
}

impl Watch {
    pub(super) fn open(root: &Path) -> std::io::Result<Self> {
        let mut input =
            Bus::new(root)?.subscribe_passing_callers(Diagnostic::TOPIC, "migration")?;
        let mut watch = Self::default();
        let weak = Arc::downgrade(&watch.history);
        watch.worker = Some(
            std::thread::Builder::new()
                .name("voice-wait".into())
                .spawn(move || {
                    while weak.strong_count() != 0 {
                        let event = input.recv_from(Duration::from_millis(50));
                        let Some(shared) = weak.upgrade() else { break };
                        let Ok(mut history) = shared.lock() else {
                            break;
                        };
                        match event {
                            Ok(Some((msg, sender))) => {
                                history.hear(&msg, sender.as_ref(), monotonic_us())
                            }
                            Ok(None) => {}
                            Err(_) => {
                                history.0 = None;
                                break;
                            }
                        }
                    }
                })?,
        );
        Ok(watch)
    }

    pub(super) fn reset(&self) {
        if let Ok(mut history) = self.history.lock() {
            history.0 = None;
        }
    }

    pub(super) fn ready(&self, pid: u32, after: u64) -> Option<u64> {
        self.history.lock().ok()?.ready(pid, monotonic_us(), after)
    }
}

#[cfg(test)]
mod tests;
