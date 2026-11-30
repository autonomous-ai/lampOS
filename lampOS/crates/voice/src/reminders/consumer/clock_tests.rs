//! Wall and boot time are deliberately independent, including across reopen.
use super::*;
use crate::reminders::Availability;
use std::sync::{Arc, Mutex};

const WALL: u64 = 1_791_964_800_000;
const CLOCK: &str = "clock-proof-test";

#[derive(Clone, Default)]
struct Memory(Arc<Mutex<Option<Vec<u8>>>>);
impl Persistence for Memory {
    fn load(&self) -> io::Result<Option<Vec<u8>>> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn commit(&mut self, bytes: &[u8]) -> io::Result<()> {
        *self.0.lock().unwrap() = Some(bytes.into());
        Ok(())
    }
}

fn journal() -> (Missed, Memory) {
    let disk = Memory::default();
    let missed = Missed::open(Box::new(disk.clone()), CLOCK.into()).unwrap();
    (missed, disk)
}

fn sample(missed: &mut Missed, boot_ms: u64, wall_ms: u64) {
    missed
        .calibrate(WALL + wall_ms, boot_ms * 1_000, boot_ms * 1_000)
        .unwrap();
}

fn observe(missed: &mut Missed, since_ms: u64, at_ms: u64, presence: Availability) {
    missed
        .observe(Observation {
            closed_output: false,
            sequence: missed
                .observation
                .as_ref()
                .map_or(1, |last| last.sequence + 1),
            since_us: since_ms * 1_000,
            at_us: at_ms * 1_000,
            presence,
            muted: None,
        })
        .unwrap();
}

fn proven_open(missed: &mut Missed) {
    sample(missed, 0, 0);
    observe(missed, 100, 900, Availability::Away);
    sample(missed, 1_000, 1_000);
    assert!(missed.state.windows[0].wall.is_some());
}

fn snapshot(missed: &mut Missed) {
    missed.scanning = missed
        .state
        .windows
        .iter()
        .filter_map(|window| {
            Some(Scanned {
                id: window.id,
                through_us: if missed.open == Some(window.id) {
                    window.retire_through_us?
                } else {
                    window.proven_through_us?
                },
                wall_through: window.wall?.1,
            })
        })
        .collect();
}

#[test]
fn closed_proven_span_is_never_remapped_by_forward_or_backward_samples_or_reopen() {
    for reopen in [false, true] {
        for later_wall in [62_000, 100] {
            let (mut missed, disk) = journal();
            proven_open(&mut missed);
            observe(&mut missed, 1_100, 1_100, Availability::Available);
            sample(&mut missed, 1_200, 1_200);
            let sealed = missed.state.windows[0].wall.unwrap();
            let end = missed.state.windows[0].proven_through_us;
            if reopen {
                missed = Missed::open(Box::new(disk.clone()), CLOCK.into()).unwrap();
            }
            sample(&mut missed, 2_000, later_wall);
            assert_eq!(missed.state.windows[0].wall, Some(sealed));
            assert_eq!(missed.state.windows[0].proven_through_us, end);
            assert!(missed.state.quarantined);
            assert!(!missed.state.windows[0].eligible);
            let reopened = Missed::open(Box::new(disk), CLOCK.into()).unwrap();
            assert_eq!(reopened.state.windows[0].wall, Some(sealed));
            assert!(!reopened.state.windows[0].eligible);
        }
    }
}

#[test]
fn another_boot_keeps_sealed_history_but_revokes_new_planning_authority() {
    let (mut missed, disk) = journal();
    proven_open(&mut missed);
    observe(&mut missed, 1_100, 1_100, Availability::Available);
    sample(&mut missed, 1_200, 1_200);
    let sealed = missed.state.windows[0].wall;
    let mut reopened = Missed::open(Box::new(disk.clone()), "another-boot".into()).unwrap();
    assert_eq!(reopened.state.windows[0].wall, sealed);
    assert!(!reopened.state.windows[0].eligible);
    sample(&mut reopened, 100, 100);
    assert_eq!(reopened.state.windows[0].wall, sealed);
    assert!(!reopened.state.windows[0].eligible);
    let reopened = Missed::open(Box::new(disk), "another-boot".into()).unwrap();
    assert!(!reopened.state.windows[0].eligible);
}

#[test]
fn a_basis_break_does_not_rewrite_or_deauthorize_an_already_bound_intent() {
    let (mut missed, disk) = journal();
    proven_open(&mut missed);
    observe(&mut missed, 1_100, 1_100, Availability::Available);
    sample(&mut missed, 1_200, 1_200);
    let mut next = missed.state.clone();
    next.intents.push(Intent {
        key: DeliveryKey {
            store_id: "0123456789abcdef0123456789abcdef".into(),
            id: 1,
            delivery: 1,
        },
        set_request: "original-set".into(),
        request: Request::SkipRepeat {
            guard: Guard {
                store_id: "0123456789abcdef0123456789abcdef".into(),
                revision: 1,
                request_id: "original-skip".into(),
            },
            id: 1,
            delivery: 1,
            through_unix_ms: next.windows[0].wall.unwrap().1,
        },
        authorized: true,
        requested_safe: false,
    });
    missed.save(next).unwrap();
    let exact = serde_json::to_value(&missed.state.intents[0]).unwrap();
    sample(&mut missed, 2_000, 100);
    assert!(!missed.state.windows[0].eligible);
    assert_eq!(
        serde_json::to_value(&missed.state.intents[0]).unwrap(),
        exact
    );
    let reopened = Missed::open(Box::new(disk), "another-boot".into()).unwrap();
    assert_eq!(
        serde_json::to_value(&reopened.state.intents[0]).unwrap(),
        exact
    );
}

#[test]
fn first_sample_after_correction_cannot_backfill_history() {
    let (mut missed, disk) = journal();
    observe(&mut missed, 100, 1_000, Availability::Away);
    observe(&mut missed, 1_100, 1_100, Availability::Available);
    sample(&mut missed, 2_000, 62_000);
    assert!(missed.state.quarantined);
    assert!(missed.state.windows.is_empty());
    let mut reopened = Missed::open(Box::new(disk), CLOCK.into()).unwrap();
    sample(&mut reopened, 3_000, 63_000);
    assert!(reopened.state.quarantined);
    assert!(reopened.state.windows.is_empty());
}

#[test]
fn open_renewal_and_return_do_not_extrapolate_wall_coverage_before_failed_refresh() {
    let (mut missed, disk) = journal();
    proven_open(&mut missed);
    let sealed = missed.state.windows[0].wall;
    observe(&mut missed, 900, 2_000, Availability::Away);
    observe(&mut missed, 2_100, 2_100, Availability::Available);
    assert_eq!(missed.state.windows[0].wall, sealed);
    assert!(missed.state.windows[0].unproven());
    // No calibration models a failed page. Reopen cannot confer more authority.
    let mut reopened = Missed::open(Box::new(disk.clone()), CLOCK.into()).unwrap();
    assert_eq!(reopened.state.windows[0].wall, sealed);
    assert!(reopened.state.windows[0].unproven());
    sample(&mut reopened, 3_000, 100);
    assert_eq!(reopened.state.windows[0].wall, sealed);
    assert!(reopened.state.quarantined);
    assert!(!reopened.state.windows[0].unproven());
    let reopened = Missed::open(Box::new(disk), CLOCK.into()).unwrap();
    assert!(reopened.state.quarantined);
    assert_eq!(reopened.state.windows[0].wall, sealed);
}

#[test]
fn slow_slew_uses_bounded_rolling_anchors_without_moving_the_sealed_start() {
    let (mut missed, _) = journal();
    proven_open(&mut missed);
    let from = missed.state.windows[0].wall.unwrap().0;
    let mut end = missed.state.windows[0].wall.unwrap().1;
    for second in 2..=120 {
        let boot_ms = second * 1_000;
        observe(
            &mut missed,
            boot_ms - 1_100,
            boot_ms - 100,
            Availability::Away,
        );
        // A 250 us/s slew eventually differs by much more than one RPC's
        // uncertainty. Boot time continues increasing by exactly one second.
        sample(&mut missed, boot_ms, boot_ms + second / 4);
        assert!(!missed.state.quarantined, "slew at second {second}");
        let window = &missed.state.windows[0];
        let wall = window.wall.unwrap();
        assert_eq!(wall.0, from);
        assert!(wall.1 >= end);
        assert!(window.anchor.as_ref().unwrap().after_us >= (boot_ms - 1_000) * 1_000);
        end = wall.1;
    }
}

#[test]
fn a_clock_gap_beyond_the_bounded_proof_holds_only_unproven_history() {
    let (mut missed, _) = journal();
    proven_open(&mut missed);
    let sealed = missed.state.windows[0].wall;
    observe(&mut missed, 900, 10_000, Availability::Away);
    sample(&mut missed, 10_100, 10_100);
    assert!(missed.state.quarantined);
    assert_eq!(missed.state.windows[0].wall, sealed);
    assert_eq!(missed.state.windows[0].through_us, 900_000);
}

#[test]
fn finishing_a_scan_retires_its_prefix_and_preserves_unscanned_raw_or_proven_tail() {
    for prove_tail in [false, true] {
        let (mut missed, disk) = journal();
        proven_open(&mut missed);
        snapshot(&mut missed);
        let scanned_wall = missed.scanning[0].wall_through;
        let scanned_boot = missed.scanning[0].through_us;
        observe(&mut missed, 900, 1_900, Availability::Away);
        if prove_tail {
            sample(&mut missed, 2_000, 2_000);
        }
        let end = missed.state.windows[0].wall.map(|wall| wall.1);
        missed.finish_scan().unwrap();
        let tail = &missed.state.windows[0];
        assert_eq!(tail.from_us, scanned_boot + 1);
        assert_eq!(tail.through_us, 1_900_000);
        if prove_tail {
            assert_eq!(tail.wall.unwrap().1, end.unwrap());
            assert!(tail.wall.unwrap().0 > scanned_wall);
        } else {
            assert!(tail.unproven());
            assert!(tail.wall.is_none());
        }
        let reopened = Missed::open(Box::new(disk), CLOCK.into()).unwrap();
        assert_eq!(reopened.state.windows[0].from_us, scanned_boot + 1);
        assert_eq!(reopened.state.windows[0].through_us, 1_900_000);
    }
}

#[test]
fn a_scanned_open_prefix_retains_its_uncertainty_margin_for_the_next_tail() {
    let (mut missed, _) = journal();
    proven_open(&mut missed);
    snapshot(&mut missed);
    let scanned_boot = missed.scanning[0].through_us;
    let scanned_wall = missed.scanning[0].wall_through;
    missed.finish_scan().unwrap();
    assert_eq!(missed.state.windows[0].from_us, scanned_boot + 1);
    assert!(missed.state.windows[0].from_us < 900_000);
    assert_eq!(missed.state.windows[0].through_us, 900_000);
    observe(&mut missed, 900, 1_900, Availability::Away);
    sample(&mut missed, 2_000, 2_000);
    assert!(missed.state.windows[0].wall.unwrap().0 > scanned_wall);
    assert!(missed.state.windows[0].wall.unwrap().0 <= WALL + 900);
    assert!(!missed.state.quarantined);
}

#[test]
fn retired_tail_covers_the_next_millisecond_at_the_rpc_and_slew_bounds_after_reopen() {
    for rpc_us in [0, 20_000] {
        for reopen in [false, true] {
            let (mut missed, disk) = journal();
            // The first and last RPCs sample at their right edges. The narrow
            // middle RPC must not determine how much raw history survives.
            missed.calibrate(WALL + rpc_us / 1_000, 0, rpc_us).unwrap();
            observe(&mut missed, 100, 900, Availability::Away);
            sample(&mut missed, 1_000, 1_000);
            snapshot(&mut missed);
            let scanned_wall = missed.scanning[0].wall_through;
            missed.finish_scan().unwrap();
            observe(&mut missed, 900, 4_900, Availability::Away);
            if reopen {
                missed = Missed::open(Box::new(disk), CLOCK.into()).unwrap();
            }
            assert_eq!(
                missed.state.windows[0].scanned_wall_through,
                Some(scanned_wall)
            );
            missed
                .calibrate(WALL + 5_000, 5_000_000 - rpc_us, 5_000_000)
                .unwrap();
            let (from, through) = missed.state.windows[0].wall.unwrap();
            assert_eq!(from, scanned_wall + 1);
            assert_eq!(from, WALL + 900);
            assert!(through > from);
            assert!(!missed.state.quarantined);
        }
    }
}

#[test]
fn scanned_tails_stay_contiguous_as_anchors_roll_under_positive_and_negative_slew() {
    for forward in [false, true] {
        let (mut missed, _) = journal();
        proven_open(&mut missed);
        for second in 2..=120 {
            snapshot(&mut missed);
            let scanned_wall = missed.scanning[0].wall_through;
            missed.finish_scan().unwrap();
            let boot_ms = second * 1_000;
            observe(
                &mut missed,
                boot_ms - 1_100,
                boot_ms - 100,
                Availability::Away,
            );
            let wall_ms = if forward {
                boot_ms + second / 2
            } else {
                boot_ms - second / 2
            };
            sample(&mut missed, boot_ms, wall_ms);
            assert_eq!(
                missed.state.windows[0].wall.unwrap().0,
                scanned_wall + 1,
                "tail at second {second}, forward slew: {forward}"
            );
            assert!(!missed.state.quarantined);
        }
    }
}

#[test]
fn rolling_an_anchor_cannot_discard_the_next_tails_required_raw_overlap() {
    let (mut missed, _) = journal();
    proven_open(&mut missed);
    observe(&mut missed, 900, 1_003, Availability::Away);
    sample(&mut missed, 2_000, 2_000);
    // The 1 s anchor overlaps today's proof but starts too late for the
    // largest still-compatible future proof's uncertainty margin.
    assert_eq!(missed.state.windows[0].anchor.as_ref().unwrap().after_us, 0);
    snapshot(&mut missed);
    let scanned_wall = missed.scanning[0].wall_through;
    missed.finish_scan().unwrap();
    observe(&mut missed, 1_003, 4_900, Availability::Away);
    sample(&mut missed, 5_000, 5_000);
    assert_eq!(missed.state.windows[0].wall.unwrap().0, scanned_wall + 1);
    assert!(!missed.state.quarantined);
}

#[test]
fn old_boot_uncertainty_compacts_and_more_than_64_cycles_remain_bounded() {
    let (mut missed, disk) = journal();
    sample(&mut missed, 0, 0);
    observe(&mut missed, 100, 200, Availability::Away);
    let mut reopened = Missed::open(Box::new(disk.clone()), "new-boot".into()).unwrap();
    assert!(reopened.state.quarantined);
    for cycle in 1..=80 {
        observe(&mut reopened, cycle * 100, cycle * 100, Availability::Away);
        observe(
            &mut reopened,
            cycle * 100 + 1,
            cycle * 100 + 1,
            Availability::Available,
        );
    }
    assert!(reopened.state.windows.is_empty());
    assert!(disk.load().unwrap().unwrap().len() < 1_024);
    assert!(
        Missed::open(Box::new(disk), "new-boot".into())
            .unwrap()
            .state
            .quarantined
    );
}

#[test]
fn sixty_five_unfinished_intervals_compact_instead_of_failing_observation() {
    let (mut missed, disk) = journal();
    sample(&mut missed, 0, 0);
    for cycle in 1..=80 {
        observe(&mut missed, cycle * 100, cycle * 100, Availability::Away);
        observe(
            &mut missed,
            cycle * 100 + 1,
            cycle * 100 + 1,
            Availability::Available,
        );
    }
    assert!(missed.state.quarantined);
    assert!(missed.state.windows.len() <= WINDOWS);
    assert!(disk.load().unwrap().unwrap().len() < BYTES);
}

#[test]
fn submillisecond_return_never_rounds_forward_into_a_due_boundary() {
    let (mut missed, _) = journal();
    sample(&mut missed, 0, 0);
    missed
        .observe(Observation {
            closed_output: false,
            sequence: 1,
            since_us: 1_001,
            at_us: 2_999,
            presence: Availability::Away,
            muted: None,
        })
        .unwrap();
    missed
        .observe(Observation {
            closed_output: false,
            sequence: 2,
            since_us: 3_000,
            at_us: 3_000,
            presence: Availability::Available,
            muted: None,
        })
        .unwrap();
    sample(&mut missed, 4, 4);
    assert!(
        missed
            .state
            .windows
            .iter()
            .all(|window| { window.wall.is_none_or(|(_, through)| through < WALL + 3) })
    );
}

fn requested_repeat() -> (PendingEvidence, Value) {
    use lamp_schedule::{
        engine::Engine,
        protocol::ExplicitRequest,
        time::{ClockSample, When},
    };
    let at = ClockSample {
        unix_ms: WALL as i64 - 900_000,
        boot_ms: 0,
        boot_id: CLOCK.into(),
        wall_trusted: true,
    };
    let mut engine = Engine::open(
        Memory::default(),
        "Etc/UTC",
        &at,
        "0123456789abcdef0123456789abcdef",
    )
    .unwrap();
    engine.allow_every(true);
    engine
        .answer(
            Request::SetRequested {
                guard: Guard {
                    store_id: engine.store_id().into(),
                    revision: engine.revision(),
                    request_id: "original-set".into(),
                },
                text: "Drink water".into(),
                person: None,
                origin: ExplicitRequest {
                    worker_boot: "07".repeat(16),
                    provider_session: 1,
                    request: 1,
                    call_id: "direct".into(),
                    issued_us: 1,
                },
                when: When::Every {
                    minutes: Some(15),
                    hours: None,
                    from: None,
                    to: None,
                    zone: None,
                },
            },
            &at,
        )
        .unwrap();
    let at = ClockSample {
        unix_ms: WALL as i64,
        boot_ms: 900_000,
        ..at
    };
    let request = Request::Get { id: 1 };
    let value = engine.answer(request.clone(), &at).unwrap();
    assert_eq!(value["item"]["original_due_unix_ms"], WALL);
    (
        PendingEvidence::from_get(&request, &value).unwrap(),
        value["item"].clone(),
    )
}

#[test]
fn requested_repeat_skips_only_reason_proven_software_or_away_intervals() {
    let (pending, item) = requested_repeat();
    for cause in [
        Some(Reason::Slide),
        Some(Reason::Software),
        Some(Reason::Away),
        None,
    ] {
        let (mut missed, _) = journal();
        // Independently bracket the real cadence boundary, without mapping
        // any history from a later clock sample alone.
        missed.calibrate(WALL - 1_000, 0, 0).unwrap();
        observe(&mut missed, 100, 1_900, Availability::Away);
        missed
            .calibrate(WALL + 1_000, 2_000_000, 2_000_000)
            .unwrap();
        missed.state.windows[0].reason = cause;
        let boundary = missed.boundary(&item).unwrap();
        assert_eq!(
            boundary.is_some(),
            matches!(cause, Some(Reason::Software | Reason::Away))
        );
        let plan = missed.plan(&pending, &item, "requested-test");
        match cause {
            Some(Reason::Software | Reason::Away) => {
                assert!(plan.unwrap());
                assert!(missed.state.intents[0].requested_safe);
            }
            Some(Reason::Slide) => assert!(!plan.unwrap()),
            None => assert!(
                plan.is_err(),
                "unknown historical cause is held, never skipped"
            ),
            Some(Reason::Open) => unreachable!(),
        }
        let mut legacy = item.clone();
        legacy.as_object_mut().unwrap().remove("explicit_request");
        assert!(
            missed.boundary(&legacy).unwrap().is_some(),
            "legacy policy remains unchanged"
        );
    }
}

#[test]
fn historical_reasonless_skip_intent_cannot_gain_requested_authority() {
    let (pending, item) = requested_repeat();
    let (mut missed, _) = journal();
    missed.state.intents.push(Intent {
        key: pending.key().clone(),
        set_request: pending.request_id().into(),
        authorized: true,
        requested_safe: false,
        request: Request::SkipRepeat {
            guard: Guard {
                store_id: pending.key().store_id.clone(),
                revision: pending.revision(),
                request_id: "legacy-skip".into(),
            },
            id: pending.key().id,
            delivery: pending.key().delivery,
            through_unix_ms: WALL + 100,
        },
    });
    assert!(missed.plan(&pending, &item, "new-voice").is_err());
    assert!(!missed.state.intents[0].requested_safe);
}

#[test]
fn software_interval_starts_at_its_own_edge_after_slide_interval() {
    use crate::reminders::Muted;
    let (mut missed, _) = journal();
    sample(&mut missed, 0, 0);
    missed
        .observe(Observation {
            sequence: 1,
            since_us: 100_000,
            at_us: 900_000,
            presence: Availability::Unknown,
            muted: Some(Muted::Slide),
            closed_output: true,
        })
        .unwrap();
    sample(&mut missed, 1000, 1000);
    missed
        .observe(Observation {
            sequence: 2,
            since_us: 1_100_000,
            at_us: 1_100_000,
            presence: Availability::Unknown,
            muted: Some(Muted::Software),
            closed_output: false,
        })
        .unwrap();
    assert_eq!(missed.state.windows.len(), 2);
    assert_eq!(missed.state.windows[0].reason, Some(Reason::Slide));
    assert_eq!(missed.state.windows[1].reason, Some(Reason::Software));
    assert_eq!(missed.state.windows[1].from_us, 1_100_000);
    assert!(missed.state.windows[0].through_us < missed.state.windows[1].from_us);
    assert!(!missed.closed_available(1_100_001));
}
