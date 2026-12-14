//! A reply the person stopped within [`WITHIN_US`] of its answer's first
//! sound (a wait sound's is not counted: a stop of "hmm…" is another sign),
//! told on the bus (`voice/reply_stopped`, #9697): the stop counts. The
//! sign of a reply nobody wanted that carries no words; `lamp-cloud` counts
//! it by the lamp's local day into the health report's `stops`, only with
//! the person's yes to reports (`docs/cloud.md`, "Stops, counted").
//!
//! On always, with no switch (the PM on #9697, 12 Dec 08:05): a reason
//! and, on the bus, the moment it was told; no words or turn. The report
//! carries the day only. A reminder or a `say` spoken for an app or a
//! computer, or another lamp-owned notice, is never told
//! (`record_cancelled_reply`). Only input replies and requested look answers
//! qualify. A publish never waits for a reader
//! (`lamp_bus`), and a bus that can't be had tells nothing.
use lamp_msgs::{StopReason, VoiceReplyStopped};
use std::sync::{Mutex, OnceLock};

/// From the answer's first sound to the stop, at most.
pub const WITHIN_US: u64 = 3_000_000;

static OUT: OnceLock<Mutex<Option<lamp_bus::Publisher>>> = OnceLock::new();

#[cfg(test)]
thread_local! {
    /// What [`told`] told on this test's thread, so the coordinator's call
    /// can be checked without a bus.
    static TOLD: std::cell::RefCell<Vec<StopReason>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// What [`told`] told on this thread since the last call (tests only).
#[cfg(test)]
pub(crate) fn told_here() -> Vec<StopReason> {
    TOLD.with(|told| std::mem::take(&mut *told.borrow_mut()))
}

/// The publisher, on the lamp's bus, declared once; none when there is no
/// bus or the topic can't be declared.
fn out() -> &'static Mutex<Option<lamp_bus::Publisher>> {
    OUT.get_or_init(|| {
        Mutex::new(
            lamp_bus::Bus::from_environment()
                .ok()
                .and_then(|bus| publisher(&bus)),
        )
    })
}

fn publisher(bus: &lamp_bus::Bus) -> Option<lamp_bus::Publisher> {
    bus.publisher_declared(
        VoiceReplyStopped::TOPIC,
        &VoiceReplyStopped::declaration(),
        crate::bus_out::SOURCE,
    )
    .ok()
}

/// The stop counts' reason for a cancelled reply's reason, as
/// `record_cancelled_reply` is told it; none for a cut that is not the
/// person's (a capture gap, the service stopping, a push, a new turn of the
/// lamp's own). A line admitted over the reply (`user_interrupted`) is not
/// one yet: it may be a cough or another person, so talk over the reply
/// waits for a confirm that the line was the person's words (Builder 4's
/// P2 on #10310).
pub fn reason_of(cancelled: &str) -> Option<StopReason> {
    use crate::receipt_history::{HAND_STOP, HEAD_SLEEP, HEAD_STOP, SOFTWARE_MUTED, SPOKEN_STOP};
    Some(match cancelled {
        HEAD_STOP => StopReason::Touch,
        HAND_STOP => StopReason::Button,
        SPOKEN_STOP => StopReason::StopWord,
        SOFTWARE_MUTED | HEAD_SLEEP | "privacy_muted" => StopReason::Mute,
        _ => return None,
    })
}

/// The stop counts' reason when a reply that first sounded at
/// `first_sound_us` was cancelled for `cancelled` at `cancelled_at_us`:
/// only the person's reasons, and only within [`WITHIN_US`]. A reply that
/// never sounded is no stop of a reply heard.
pub fn stopped(
    cancelled: &str,
    first_sound_us: Option<u64>,
    cancelled_at_us: u64,
) -> Option<StopReason> {
    let first = first_sound_us?;
    if cancelled_at_us.saturating_sub(first) > WITHIN_US {
        return None;
    }
    reason_of(cancelled)
}

/// Declare the publisher now (at the coordinator's start), so the first
/// stop never opens the bus on the coordinator's thread.
pub fn open() {
    let _ = out();
}

/// Tell the bus, when the cut is a stop ([`stopped`]).
pub fn told(cancelled: &str, first_sound_us: Option<u64>, cancelled_at_us: u64) {
    let Some(reason) = stopped(cancelled, first_sound_us, cancelled_at_us) else {
        return;
    };
    #[cfg(test)]
    TOLD.with(|told| told.borrow_mut().push(reason));
    if let Ok(mut out) = out().lock() {
        publish(out.as_mut(), reason);
    }
}

fn publish(out: Option<&mut lamp_bus::Publisher>, reason: StopReason) {
    if let Some(out) = out {
        let _ = out.publish_json(lamp_ipc::monotonic_us(), &VoiceReplyStopped { reason });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_the_persons_stops_within_three_seconds_count() {
        assert_eq!(
            stopped("head_stop", Some(1_000), 1_000 + WITHIN_US),
            Some(StopReason::Touch)
        );
        assert_eq!(stopped("hand_stop", Some(0), 10), Some(StopReason::Button));
        assert_eq!(
            stopped("spoken_stop", Some(0), 10),
            Some(StopReason::StopWord)
        );
        for mute in ["software_muted", "privacy_muted", "head_sleep"] {
            assert_eq!(stopped(mute, Some(0), 10), Some(StopReason::Mute), "{mute}");
        }
        // Later than 3 s: heard enough to be no sign.
        assert_eq!(stopped("head_stop", Some(1_000), 1_001 + WITHIN_US), None);
        // Never sounded: nothing was heard to stop.
        assert_eq!(stopped("head_stop", None, 10), None);
        // Not the person's.
        for other in [
            "capture_gap",
            "service_stopped",
            "body_pushed",
            "privacy_gap",
            "user_interrupted",
        ] {
            assert_eq!(stopped(other, Some(0), 10), None, "{other}");
        }
    }

    #[test]
    fn a_stop_reaches_a_reader_as_its_reason_only() {
        let root = std::env::temp_dir().join(format!("lvrq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let mut taking = bus
            .subscribe_typed(VoiceReplyStopped::TOPIC, "cloud", VoiceReplyStopped::TYPE)
            .unwrap();
        let mut out = publisher(&bus);
        publish(out.as_mut(), StopReason::StopWord);
        let message = taking.recv(Duration::from_secs(1)).unwrap().unwrap();
        assert_eq!(
            message.parse::<VoiceReplyStopped>().unwrap(),
            VoiceReplyStopped {
                reason: StopReason::StopWord
            }
        );
        publish(None, StopReason::Touch);
        assert!(taking.recv(Duration::from_millis(50)).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
