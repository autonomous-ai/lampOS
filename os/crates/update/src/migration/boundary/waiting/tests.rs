use super::*;
use crate::{
    migration::{
        boundary::{Boundary, VOICE},
        fence::tests::Manager,
    },
    quiet::{Heard, QUIET},
    world::{Clock, Ears, Systemd},
};
use pai_msgs::Voice;
use std::cell::Cell;

fn sender() -> Caller {
    Caller {
        uid: 0,
        pid: 42,
        unit: None,
    }
}

fn sample(at: u64, seq: u64) -> Message {
    let d = Diagnostic::new(
        Level::Warn,
        "voice",
        "the microphones are off until the privacy switch can be read",
    )
    .with("link", "closed");
    Message {
        header: pai_bus::Header {
            source: "voice".into(),
            topic: "diagnostics".into(),
            kind: pai_bus::Kind::Event,
            type_name: Some(Diagnostic::TYPE.into()),
            enc: pai_bus::JSON.into(),
            at_us: at,
            seq,
            boot: "0123456789abcdef".into(),
            clock: None,
            at_unix_ms: 0,
            expires_ms: None,
        },
        payload: serde_json::to_vec(&d).unwrap(),
        gap: 0,
        publisher_restarted: false,
        expired: false,
    }
}

#[test]
fn only_the_released_wait_reports_with_exact_facts_count() {
    for &(level, reason) in REASONS {
        for owed in [false, true] {
            let mut d = Diagnostic::new(level, "voice", &format!("{MICROPHONES_OFF} {reason}"));
            if owed {
                d.message.push_str(OWED);
                d = d.with("reminder", "owed");
            }
            assert!(!waiting(&d));
            d = d.with("link", "closed");
            assert!(waiting(&d));
            assert!(!waiting(&d.clone().with("link", "connecting")));
            d.message.push('.');
            assert!(!waiting(&d));
        }
    }
    assert!(!waiting(
        &Diagnostic::ok("voice").with("link", "connecting")
    ));
}

fn run(first: u64) -> History {
    let mut history = History::default();
    for n in 0..=45 {
        let at = first + n * 1_000_000;
        history.hear(&sample(at, n + 1), Some(&sender()), at);
        assert_eq!(history.ready(42, at, 0).is_some(), n == 45);
    }
    history
}

#[test]
fn requires_current_root_voice_and_continuous_reports_without_gaps_or_restarts() {
    let start = 1_000_000;
    let last = start + 45_000_000;
    let mut h = run(start);
    assert!(h.ready(41, last, 0).is_none());
    assert!(h.ready(42, last, last).is_none());
    assert!(h.ready(42, last + GAP + 1, 0).is_none());
    h.hear(&sample(last + GAP, 47), Some(&sender()), last + GAP);
    assert_eq!(h.ready(42, last + GAP, last), Some(start));
    for fault in 0..13 {
        let mut h = run(start);
        let mut who = Some(sender());
        let mut msg = sample(last + 1_000_000, 47);
        let now = msg.header.at_us;
        match fault {
            0 => who = None,
            1 => who.as_mut().unwrap().uid = 1000,
            2 => who.as_mut().unwrap().pid += 1,
            3 => msg.header.boot = "fedcba9876543210".into(),
            4 => msg.header.seq += 1,
            5 => msg.header.at_us = last,
            6 => msg.header.type_name = None,
            7 => msg.header.at_us += 1,
            8 => msg.expired = true,
            9 => msg.payload = serde_json::to_vec(&Diagnostic::ok("voice")).unwrap(),
            10 => {
                msg.payload = serde_json::to_vec(
                    &Diagnostic::new(Level::Ok, "voice", "the microphones are off (muted)")
                        .with("link", "closed"),
                )
                .unwrap()
            }
            11 => msg.gap = 1,
            _ => msg.publisher_restarted = true,
        }
        h.hear(&msg, who.as_ref(), now);
        assert!(h.ready(42, now, 0).is_none(), "fault {fault}");
    }
    let mut h = run(start);
    let late = last + GAP + 1;
    h.hear(&sample(late, 47), Some(&sender()), late);
    assert!(h.ready(42, late, 0).is_none());
}

#[derive(Default)]
struct Time(Cell<u64>);
impl Clock for Time {
    fn now_ms(&self) -> u64 {
        self.0.get()
    }
}
struct Feed<'a> {
    clock: &'a Time,
    history: Arc<Mutex<History>>,
    next: Option<Heard>,
    renew: bool,
}
impl Ears for Feed<'_> {
    fn health(&mut self) -> Option<pai_msgs::Health> {
        unreachable!()
    }
    fn listen(&mut self, wait: Duration) -> Vec<Heard> {
        self.clock
            .0
            .set(self.clock.now_ms() + wait.as_millis() as u64);
        if self.clock.now_ms() == 45_000 {
            *self.history.lock().unwrap() = run(monotonic_us() - 45_100_000);
        } else if self.clock.now_ms() > 45_000 && self.renew {
            self.renew = false;
            // confirm sampled its cutoff before calling listen. Advancing
            // Time alone cannot advance the real bus timestamp.
            let tick = monotonic_us();
            let now = (0..100)
                .find_map(|_| {
                    std::thread::sleep(Duration::from_micros(1));
                    let now = monotonic_us();
                    (now > tick).then_some(now)
                })
                .expect("bus clock did not advance");
            self.history
                .lock()
                .unwrap()
                .hear(&sample(now, 47), Some(&sender()), now);
            return self.next.take().into_iter().collect();
        }
        vec![]
    }
}

#[test]
fn reload_needs_a_new_report_and_no_intervening_turn_or_speech() {
    for (renew, event) in [
        (true, None),
        (false, None),
        (true, Some(Heard::Speech)),
        (true, Some(Heard::State(Voice::Listening))),
        (true, Some(Heard::State(Voice::Speaking))),
        (true, Some(Heard::State(Voice::Thinking))),
    ] {
        let mut manager = Manager::default();
        manager.start_unit(VOICE).unwrap();
        let clock = Time::default();
        let reports = Watch::default();
        let mut ears = Feed {
            clock: &clock,
            history: reports.history.clone(),
            next: event,
            renew,
        };
        let mut watch = Boundary::observe(&mut ears, &clock, &mut manager, QUIET, reports).unwrap();
        assert_eq!(clock.now_ms(), 45_000);
        assert_eq!(
            watch.confirm(&mut manager).is_ok(),
            renew && event.is_none()
        );
        assert!(clock.now_ms() <= 47_000);
    }
}

#[test]
fn diagnostic_admission_cannot_become_a_dormant_exemption_on_reload() {
    for failed in [true, false] {
        let mut manager = Manager::default();
        manager.start_unit(VOICE).unwrap();
        let clock = Time::default();
        let reports = Watch::default();
        let mut ears = Feed {
            clock: &clock,
            history: reports.history.clone(),
            next: None,
            renew: false,
        };
        let mut watch = Boundary::observe(&mut ears, &clock, &mut manager, QUIET, reports).unwrap();
        assert!(watch.admitted.is_some());
        crate::migration::fence::tests::assert_no_stop_after_voice_loss(
            &mut manager,
            &mut watch,
            failed,
        );
    }
}

#[test]
fn initially_dormant_voice_may_still_be_dormant_after_reload() {
    let mut manager = Manager::default();
    let clock = Time::default();
    let reports = Watch::default();
    let mut ears = Feed {
        clock: &clock,
        history: reports.history.clone(),
        next: None,
        renew: false,
    };
    let mut watch = Boundary::observe(&mut ears, &clock, &mut manager, QUIET, reports).unwrap();
    watch.confirm(&mut manager).unwrap();
    assert_eq!(clock.now_ms(), 0);
}
