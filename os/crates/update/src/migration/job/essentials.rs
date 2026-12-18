//! A held job has a stronger availability requirement than normal replay.
//! The ring reports even when the person has chosen to leave the light off.
use crate::{
    migration::host::health::Before,
    round::BODY_UNIT,
    world::{Systemd, output_within},
};
use pai_bus::Bus;
use pai_msgs::Light;
use std::{
    collections::BTreeSet,
    path::Path,
    time::{Duration, Instant},
};

pub(super) const UNITS: [&str; 3] = ["lamp-voice.service", "lamp-expression.service", BODY_UNIT];

// Missing hardware alone never identifies a guest. A lamp with an unplugged
// controller and a guest that previously ran Body both require a live worker.
pub(super) fn require_body(before: Option<&Before>) -> bool {
    body_required(before, || {
        super::absent(Path::new("/dev/ttyACM0"))
            && output_within(
                std::process::Command::new("/usr/bin/systemd-detect-virt")
                    .args(["--vm", "--quiet"]),
                Duration::from_secs(3),
            )
            .is_some()
    })
}

fn body_required(before: Option<&Before>, motorless_vm: impl FnOnce() -> bool) -> bool {
    !before.is_some_and(|b| {
        b.live.contains("lamp-health.service") && !b.live.contains(BODY_UNIT) && motorless_vm()
    })
}

// A physical lamp's Body must be in the activation plan. The proof waits
// for it only when the baseline cannot show it was down: without a live
// Health, the receipt is incomplete. A complete baseline with Body down
// (an unplugged controller, a dead board, a held Body) queues it, as the
// return does: the switch cannot raise a Body the old product could not,
// and a forced wait only reversed the switch. Preserve the actual
// baseline in the receipt for reversal.
pub(super) fn candidate(before: &Before, running: &BTreeSet<String>) -> Result<Before, String> {
    proof(before, running, require_body(Some(before)))
}

fn proof(before: &Before, running: &BTreeSet<String>, physical: bool) -> Result<Before, String> {
    let mut proof = before.clone();
    if physical {
        if !running.contains(BODY_UNIT) {
            return Err("required Body missing from activation plan".into());
        }
        if !before.live.contains("lamp-health.service") {
            proof.live.insert(BODY_UNIT.into());
        }
    }
    Ok(proof)
}

// A return gives back the lamp as it was. A Body that was not live before
// the switch is queued, never waited for: a dead controller must not hold
// the return and with it Voice and every later update.
pub(super) fn return_requires_body(before: Option<&Before>) -> bool {
    before.is_none_or(|b| b.live.contains(BODY_UNIT))
}

pub(super) fn required(require_body: bool) -> impl Iterator<Item = &'static str> {
    UNITS
        .into_iter()
        .filter(move |&name| require_body || name != BODY_UNIT)
}

fn workers(manager: &mut dyn Systemd, require_body: bool) -> Result<Vec<u32>, String> {
    let units: Vec<_> = required(require_body).map(String::from).collect();
    let rows = manager.states(&units)?;
    let mut pids = Vec::with_capacity(units.len());
    for name in &units {
        let mut found = rows.iter().filter(|s| &s.unit == name);
        let s = found.next().ok_or("essential legacy service missing")?;
        if found.next().is_some()
            || s.active != "active"
            || s.sub != "running"
            || s.pid <= 1
            || s.held().is_some()
        {
            return Err(format!("essential service not running: {name}"));
        }
        pids.push(s.pid);
    }
    Ok(pids)
}

#[derive(Debug)]
struct Sample {
    publisher: String,
    sequence: u64,
    at: u64,
}

fn sample(bus: &Bus) -> Option<Sample> {
    let msg = bus.latest(Light::TOPICS[1]).ok()??;
    if msg.expired
        || msg.header.source != "ring"
        || msg.header.type_name.as_deref() != Some(Light::TYPE)
        || msg.header.expires_ms != Some(3000)
    {
        return None;
    }
    msg.parse::<Light>().ok()?.check().ok()?;
    Some(Sample {
        publisher: msg.header.boot,
        sequence: msg.header.seq,
        at: msg.header.at_us,
    })
}

fn advancing(first: &Sample, next: &Sample) -> bool {
    first.publisher == next.publisher && first.sequence < next.sequence && first.at < next.at
}

pub(super) fn verify(
    root: &Path,
    manager: &mut dyn Systemd,
    require_body: bool,
) -> Result<(), String> {
    let bus = Bus::new(root.join("run/lampos-bus")).map_err(|_| "legacy light bus unavailable")?;
    let until = Instant::now() + Duration::from_secs(20);
    let mut prior = None;
    loop {
        if let Some(next) = sample(&bus) {
            let live = workers(manager, require_body)?;
            if let Some((pids, first)) = &prior
                && *pids == live
                && advancing(first, &next)
            {
                return Ok(());
            }
            prior = Some((live, next));
        }
        if Instant::now() >= until {
            return Err("no advancing legacy ring evidence".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
pub(super) fn ring(root: &Path) -> std::sync::mpsc::Sender<()> {
    let bus = Bus::new(root.join("run/lampos-bus")).unwrap();
    let mut publisher = bus
        .publisher_declared(Light::TOPICS[1], &Light::declaration(), "ring")
        .unwrap();
    publisher.expires_after(Some(Duration::from_secs(3)));
    let off = Light::new(false, "warm", 1).unwrap();
    publisher.publish_json(1, &off).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut at = 100_001;
        while rx.recv_timeout(Duration::from_millis(100))
            == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        {
            if publisher.publish_json(at, &off).is_err() {
                break;
            }
            at += 100_000;
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_motorless_guest_with_a_valid_degraded_baseline_can_omit_body() {
        let mut before = Before::default();
        assert!(body_required(None, || true));
        assert!(body_required(Some(&before), || true));
        before.live.insert("lamp-health.service".into());
        assert!(body_required(Some(&before), || false));
        assert!(!body_required(Some(&before), || true));
        before.live.insert(BODY_UNIT.into());
        assert!(body_required(Some(&before), || true));
    }

    #[test]
    fn the_return_waits_for_body_only_when_it_was_live_before() {
        let mut before = Before::default();
        assert!(return_requires_body(None));
        assert!(!return_requires_body(Some(&before)));
        before.live.insert("lamp-health.service".into());
        // A physical lamp's Body stays in the plan, but neither direction
        // waits for one a complete baseline saw down.
        assert!(body_required(Some(&before), || false));
        assert!(!return_requires_body(Some(&before)));
        before.live.insert(BODY_UNIT.into());
        assert!(return_requires_body(Some(&before)));
    }

    #[test]
    fn proof_never_downgrades_an_incomplete_receipt_or_rewrites_the_baseline() {
        let before = Before::default();
        let mut running = BTreeSet::new();
        assert!(candidate(&before, &running).is_err());
        running.insert(BODY_UNIT.to_owned());
        assert!(
            candidate(&before, &running)
                .unwrap()
                .live
                .contains(BODY_UNIT)
        );
        assert!(!before.live.contains(BODY_UNIT));
    }

    /// A physical lamp whose Body was down before the switch (Health live,
    /// Body not): the proof queues Body instead of waiting for it, and
    /// still needs it in the plan. Once Body was live it is required.
    /// `proof` takes the physical-lamp answer, so a motorless VM runner
    /// tests the same case.
    #[test]
    fn a_complete_baseline_with_body_down_queues_body_forward() {
        let mut before = Before::default();
        before.live.insert("lamp-health.service".into());
        let mut running = BTreeSet::from([BODY_UNIT.to_owned()]);
        let queued = proof(&before, &running, true).unwrap();
        assert!(!queued.live.contains(BODY_UNIT));
        before.live.insert(BODY_UNIT.into());
        assert!(
            proof(&before, &running, true)
                .unwrap()
                .live
                .contains(BODY_UNIT)
        );
        running.clear();
        assert!(proof(&before, &running, true).is_err());
    }

    /// Case 5, row 1 (R2): a physical lamp whose Body was down before the
    /// switch. The switch starts the other parts and waits for them, puts
    /// Body's start in the queue without waiting, and goes on. Control:
    /// a Body that was live before is waited for, and a dead one fails the
    /// switch.
    #[test]
    fn case5_body_down_before_the_switch_is_queued_and_the_switch_goes_on() {
        use crate::migration::fence::tests::Manager;
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("run/systemd/system")).unwrap();
        let mut units: BTreeSet<String> = UNITS.map(String::from).into();
        units.insert("lamp-health.service".into());
        let mut before = Before::default();
        before.live.extend(
            [
                "lamp-health.service",
                "lamp-voice.service",
                "lamp-expression.service",
            ]
            .map(String::from),
        );
        for body_live_before in [false, true] {
            if body_live_before {
                before.live.insert(BODY_UNIT.into());
            }
            let proof = proof(&before, &units, true).unwrap();
            let mut manager = Manager::default();
            manager.broken.insert("pai-body.service".into());
            manager.queued = Some(vec![]);
            let replayed = super::super::starts::replay(
                root.path(),
                &units,
                &units,
                Some(&proof.live),
                true,
                &mut manager,
            );
            // The owner's rule (#9961): only the voice and the default
            // agent return a move. Body and Expression are queued, live
            // before or not, and a Body that does not come is said.
            replayed.unwrap();
            assert_eq!(
                manager.queued.as_deref(),
                Some(
                    &[
                        "pai-body.service".to_owned(),
                        "pai-expression.service".to_owned()
                    ][..]
                )
            );
            let up = ["pai-voice", "pai-health"]
                .map(|name| format!("{name}.service"))
                .to_vec();
            for row in manager.states(&up).unwrap() {
                assert_eq!(row.active, "active", "{}", row.unit);
            }
        }
    }

    #[test]
    fn motorless_guest_still_needs_both_workers_across_ring_frames() {
        use crate::migration::fence::tests::Manager;
        let root = tempfile::tempdir().unwrap();
        let mut manager = Manager::default();
        let _ring = ring(root.path());
        for name in required(false) {
            assert!(workers(&mut manager, false).is_err());
            manager.start_unit(name).unwrap();
        }
        verify(root.path(), &mut manager, false).unwrap();
        assert!(verify(root.path(), &mut manager, true).is_err());
        manager.start_unit(BODY_UNIT).unwrap();
        verify(root.path(), &mut manager, true).unwrap();
    }

    #[test]
    fn a_cached_frame_or_another_publisher_cannot_prove_progress() {
        let value = |publisher: &str, sequence, at| Sample {
            publisher: publisher.into(),
            sequence,
            at,
        };
        let first = value("a", 4, 42);
        assert!(!advancing(&first, &first));
        assert!(!advancing(&first, &value("b", 5, 43)));
        assert!(!advancing(&first, &value("a", 5, 42)));
        assert!(!advancing(&first, &value("a", 4, 43)));
        assert!(advancing(&first, &value("a", 5, 43)));
    }
}
