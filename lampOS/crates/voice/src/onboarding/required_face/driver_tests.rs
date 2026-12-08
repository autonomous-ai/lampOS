use super::*;
use sha2::{Digest as _, Sha256};

const OPEN: Context = Context { eligible: true };
const CLOSED: Context = Context { eligible: false };

#[derive(Default)]
struct Fake {
    pending: Option<Job>,
    result: Option<Completion>,
    submitted: Vec<Task>,
    generations: Vec<u64>,
    stopped: bool,
}

impl Executor for Fake {
    fn revoke_before(&mut self, generation: u64) {
        self.generations.push(generation);
    }
    fn try_submit(&mut self, job: Job) -> Result<(), SubmitError> {
        if self.stopped {
            return Err(SubmitError::Stopped);
        }
        if self.pending.is_some() || self.result.is_some() {
            return Err(SubmitError::Busy);
        }
        self.submitted.push(job.task.clone());
        self.pending = Some(job);
        Ok(())
    }
    fn try_result(&mut self) -> Result<Option<Completion>, SubmitError> {
        if self.stopped {
            return Err(SubmitError::Stopped);
        }
        Ok(self.result.take())
    }
}

fn boot(n: u8) -> BootId {
    BootId::new([n; 16]).unwrap()
}
fn authority() -> Authority {
    Authority {
        privacy_epoch: 3,
        reset_generation: 4,
    }
}
fn binding() -> Binding {
    Binding {
        attempt: Attempt {
            boot: boot(1),
            number: 1,
        },
        authority: authority(),
        target: [5; 32],
        gallery_revision: 6,
        identity_revision: 7,
        verification_bank: None,
        recipe: wire::RECIPE_VERSION,
    }
}
fn ticket(cue: Cue) -> CueTicket {
    CueTicket {
        binding: binding(),
        cue,
        sequence: cue.sequence(),
    }
}
fn digest(bytes: &[u8]) -> store::Digest {
    Sha256::digest(bytes).into()
}
fn snapshot(bytes: Vec<u8>) -> store::Snapshot {
    store::Snapshot {
        digest: digest(&bytes),
        bytes,
    }
}
fn task(d: &Driver<Fake>) -> Task {
    d.executor
        .pending
        .as_ref()
        .expect("one pending job")
        .task
        .clone()
}
fn answer(d: &mut Driver<Fake>, result: ResultValue, now: u64) -> Option<Output> {
    let job = d.executor.pending.take().expect("one pending job");
    assert!(d.executor.result.is_none());
    d.executor.result = Some(Completion { job, result });
    d.poll(now, OPEN)
}
fn reply(d: &mut Driver<Fake>, value: Reply, now: u64) -> Option<Output> {
    answer(d, ResultValue::Reply(Ok(value)), now)
}
fn durable(d: &mut Driver<Fake>, now: u64) -> (Vec<u8>, Option<Output>) {
    let Task::Save(p) = task(d) else {
        panic!("expected checkpoint save");
    };
    let bytes = p.bytes;
    let output = answer(
        d,
        ResultValue::Saved(store::WriteOutcome::Durable(digest(&bytes))),
        now,
    );
    (bytes, output)
}
fn driver() -> Driver<Fake> {
    Driver::new(Config { enabled: true }, boot(1), Fake::default())
}
fn loaded(mut d: Driver<Fake>, saved: Option<store::Snapshot>) -> Driver<Fake> {
    assert!(d.poll(1, OPEN).is_none());
    assert!(matches!(task(&d), Task::Load));
    assert!(answer(&mut d, ResultValue::Loaded(Ok(saved)), 2).is_none());
    assert!(matches!(task(&d), Task::Rpc(Request::State)));
    assert!(
        reply(
            &mut d,
            Reply::Authority {
                authority: authority()
            },
            3
        )
        .is_none()
    );
    d
}
fn notice() -> (Driver<Fake>, Output) {
    let mut d = loaded(driver(), None);
    d.start(1, Target::New { display_name: None }, 4).unwrap();
    assert!(d.poll(4, OPEN).is_none());
    assert!(matches!(
        task(&d),
        Task::Rpc(Request::Reserve {
            target: Target::New { display_name: None },
            ..
        })
    ));
    assert!(reply(&mut d, Reply::Reserved { binding: binding() }, 5).is_none());
    let (_, output) = durable(&mut d, 6);
    assert!(output.is_none());
    assert!(matches!(task(&d), Task::Rpc(Request::Query { .. })));
    let output = reply(
        &mut d,
        Reply::CueNeeded {
            ticket: ticket(Cue::Notice),
        },
        7,
    )
    .unwrap();
    assert_eq!(output.intent, Intent::Notice);
    (d, output)
}
fn begin_pending() -> Driver<Fake> {
    let (mut d, output) = notice();
    let token = d.playback_started(output.token, 11).unwrap();
    d.playback_finished(token, Playback::Whole, 20).unwrap();
    d.poll(20, OPEN);
    durable(&mut d, 21);
    let Task::Rpc(Request::CueFinished { ticket, playback }) = task(&d) else {
        panic!("notice ack required");
    };
    assert_eq!(ticket.cue, Cue::Notice);
    reply(&mut d, Reply::CueAccepted { ticket, playback }, 22);
    assert!(matches!(task(&d), Task::Rpc(Request::Begin { binding: b }) if b == binding()));
    d
}
fn collecting() -> Driver<Fake> {
    let mut d = begin_pending();
    reply(
        &mut d,
        Reply::Progress {
            binding: binding(),
            phase: wire::Progress::Collecting,
            anchors: 0,
            verified: 0,
        },
        23,
    );
    durable(&mut d, 24);
    d
}
fn request_cue(d: &mut Driver<Fake>, cue: Cue, now: u64) -> Output {
    d.poll(now, OPEN);
    assert!(matches!(task(d), Task::Rpc(Request::Query { .. })));
    assert!(
        reply(
            d,
            Reply::CueNeeded {
                ticket: ticket(cue)
            },
            now + 1
        )
        .is_none()
    );
    let (owed, output) = durable(d, now + 2);
    assert!(output.is_none());
    assert_eq!(
        super::super::Checkpoint::decode(&owed)
            .unwrap()
            .cue(cue)
            .unwrap()
            .state,
        CueState::Owed
    );
    let (_, output) = durable(d, now + 3);
    output.unwrap()
}

#[test]
fn disabled_construct_poll_and_restart_do_not_touch_executor() {
    let mut d = Driver::new(Config::default(), boot(1), Fake::default());
    for now in [0, 1, u64::MAX] {
        assert!(d.poll(now, OPEN).is_none());
    }
    d.restart_for_voice(boot(2), 1).unwrap();
    assert_eq!(d.state(), DriverState::Disabled);
    assert!(d.executor.submitted.is_empty());
}

#[test]
fn bootstrap_never_invents_authority_or_requires_a_name() {
    let mut d = driver();
    assert_eq!(d.authority(), None);
    assert_eq!(
        d.start(1, Target::New { display_name: None }, 0),
        Err(Error::Ineligible)
    );
    d.poll(1, OPEN);
    assert_eq!(
        d.start(1, Target::New { display_name: None }, 1),
        Err(Error::NotReady)
    );
    answer(&mut d, ResultValue::Loaded(Ok(None)), 2);
    assert_eq!(d.authority(), None);
    reply(
        &mut d,
        Reply::Authority {
            authority: authority(),
        },
        3,
    );
    assert_eq!(d.authority(), Some(authority()));
    d.start(1, Target::New { display_name: None }, 4).unwrap();
}

#[test]
fn notice_requires_durable_journal_whole_playback_and_exact_server_ack() {
    let mut d = begin_pending();
    assert_eq!(
        d.executor
            .submitted
            .iter()
            .filter(|t| matches!(t, Task::Rpc(Request::Begin { .. })))
            .count(),
        1
    );
    assert!(d.executor.submitted.iter().all(|t| !matches!(
        t,
        Task::Rpc(Request::Reserve {
            target: Target::Existing { .. },
            ..
        })
    )));
    let output = reply(
        &mut d,
        Reply::Progress {
            binding: binding(),
            phase: wire::Progress::AdmissionPending,
            anchors: 0,
            verified: 0,
        },
        23,
    );
    assert!(output.is_none());
    assert_eq!(
        d.controller.as_ref().unwrap().state(),
        State::Active(Phase::DispatchPending)
    );
    d.poll(23 + QUERY_INTERVAL_US, OPEN);
    assert!(matches!(task(&d), Task::Rpc(Request::Query { .. })));
}

#[test]
fn cut_notice_never_admits_capture_and_has_a_finite_replacement_budget() {
    let (mut d, mut output) = notice();
    for round in 0..2 {
        let token = d.playback_started(output.token, 11 + round).unwrap();
        d.playback_finished(token, Playback::Cut, 30 + round)
            .unwrap();
        d.poll(30 + round, OPEN);
        output = durable(&mut d, 40 + round).1.unwrap();
    }
    assert_eq!(output.intent, Intent::Stall(Stall::IncompletePlayback));
    assert!(d.executor.submitted.iter().all(|t| !matches!(
        t,
        Task::Rpc(Request::Begin { .. } | Request::CueFinished { .. })
    )));
    d.dismiss(output.token).unwrap();
    assert!(d.offered.is_none());
}

#[test]
fn wrong_whole_ack_does_not_authorize_begin() {
    let (mut d, output) = notice();
    let token = d.playback_started(output.token, 11).unwrap();
    d.playback_finished(token, Playback::Whole, 20).unwrap();
    d.poll(20, OPEN);
    durable(&mut d, 21);
    let Task::Rpc(Request::CueFinished {
        ticket,
        mut playback,
    }) = task(&d)
    else {
        panic!();
    };
    playback.turn += 1;
    let fault = reply(&mut d, Reply::CueAccepted { ticket, playback }, 22).unwrap();
    assert!(matches!(
        fault.intent,
        Intent::Fault(Fault::Transport(TransportFault::Protocol))
    ));
    assert!(
        d.executor
            .submitted
            .iter()
            .all(|t| !matches!(t, Task::Rpc(Request::Begin { .. })))
    );
}

#[test]
fn lost_begin_reply_reconciles_same_attempt_after_bounded_backoff() {
    let mut d = begin_pending();
    answer(&mut d, ResultValue::Reply(Err(TransportFault::Timeout)), 23);
    durable(&mut d, 24);
    let submitted = d.executor.submitted.len();
    d.poll(250_022, OPEN);
    assert_eq!(d.executor.submitted.len(), submitted);
    d.poll(250_023, OPEN);
    assert!(matches!(task(&d), Task::Rpc(Request::Query { binding: b }) if b == binding()));
    reply(&mut d, Reply::Absent { binding: binding() }, 250_024);
    durable(&mut d, 250_025);
    assert!(
        matches!(task(&d), Task::Rpc(Request::CueFinished { ticket: t, .. }) if t.binding == binding())
    );
    assert_eq!(
        d.executor
            .submitted
            .iter()
            .filter(|t| matches!(t, Task::Rpc(Request::Reserve { .. })))
            .count(),
        1
    );
}

#[test]
fn once_only_cue_is_started_durably_and_whole_is_acknowledged_before_rpc() {
    let mut d = collecting();
    let output = request_cue(&mut d, Cue::Closer, 600_000);
    assert_eq!(output.intent, Intent::Closer);
    let before = d.executor.submitted.len();
    let playback = d.playback_started(output.token, 31).unwrap();
    d.playback_finished(playback, Playback::Whole, 600_100)
        .unwrap();
    assert_eq!(d.executor.submitted.len(), before);
    d.poll(600_100, OPEN);
    assert!(matches!(task(&d), Task::Save(_)));
    durable(&mut d, 600_101);
    assert!(
        matches!(task(&d), Task::Rpc(Request::CueFinished { ticket: t, playback: p }) if t.cue == Cue::Closer && p.turn == 31)
    );
}

#[test]
fn cut_once_only_cue_stays_incomplete_and_dismiss_does_not_invent_whole() {
    let mut d = collecting();
    let output = request_cue(&mut d, Cue::Closer, 600_000);
    assert_eq!(d.dismiss(output.token), Err(Error::Stale));
    let playback = d.playback_started(output.token, 31).unwrap();
    d.playback_finished(playback, Playback::Unsaid, 600_100)
        .unwrap();
    d.poll(600_100, OPEN);
    let (_, output) = durable(&mut d, 600_101);
    let output = output.unwrap();
    assert_eq!(output.intent, Intent::Stall(Stall::IncompletePlayback));
    d.dismiss(output.token).unwrap();
    assert!(
        d.controller
            .as_ref()
            .unwrap()
            .checkpoint()
            .unwrap()
            .cue(Cue::Closer)
            .unwrap()
            .whole
            .is_none()
    );
    d.poll(5_000_000, OPEN);
    assert!(d.executor.pending.is_none());
}

#[test]
fn privacy_fences_queued_notice_before_consuming_a_late_result() {
    let (mut d, output) = notice();
    assert!(d.permits(&output, OPEN));
    assert!(d.poll(10, CLOSED).is_none());
    assert!(!d.permits(&output, OPEN));
    assert_eq!(d.playback_started(output.token, 11), Err(Error::Stale));
    let Task::Save(p) = task(&d) else {
        panic!();
    };
    assert_eq!(
        super::super::Checkpoint::decode(&p.bytes)
            .unwrap()
            .cancel_binding(),
        Some(&binding())
    );
}

#[test]
fn privacy_during_reservation_cancels_only_the_late_exact_binding() {
    let mut d = loaded(driver(), None);
    d.start(1, Target::New { display_name: None }, 4).unwrap();
    d.poll(4, OPEN);
    d.poll(5, CLOSED);
    let job = d.executor.pending.take().unwrap();
    d.executor.result = Some(Completion {
        job,
        result: ResultValue::Reply(Ok(Reply::Reserved { binding: binding() })),
    });
    assert!(d.poll(6, CLOSED).is_none());
    assert!(matches!(task(&d), Task::Rpc(Request::Cancel { binding: b }) if b == binding()));
    assert!(
        d.executor
            .submitted
            .iter()
            .all(|t| !matches!(t, Task::Rpc(Request::Begin { .. }) | Task::Save(_)))
    );
}

#[test]
fn indeterminate_write_is_loaded_then_rewritten_without_duplicate_old_token() {
    let mut d = loaded(driver(), None);
    d.start(1, Target::New { display_name: None }, 4).unwrap();
    d.poll(4, OPEN);
    reply(&mut d, Reply::Reserved { binding: binding() }, 5);
    let Task::Save(old) = task(&d) else {
        panic!();
    };
    answer(
        &mut d,
        ResultValue::Saved(store::WriteOutcome::Indeterminate(
            store::Fault::DirectorySync,
        )),
        6,
    );
    assert!(matches!(task(&d), Task::Load));
    answer(
        &mut d,
        ResultValue::Loaded(Ok(Some(snapshot(old.bytes)))),
        7,
    );
    let Task::Save(new) = task(&d) else {
        panic!();
    };
    assert_ne!(old.token, new.token);
}

#[test]
fn a_stopped_executor_never_causes_a_duplicate_write_or_a_new_worker() {
    let (mut d, _) = notice();
    d.executor.stopped = true;
    let output = d.poll(10, OPEN).unwrap();
    assert_eq!(output.intent, Intent::Fault(Fault::Executor));
    let count = d.executor.submitted.len();
    d.poll(u64::MAX, OPEN);
    assert_eq!(d.executor.submitted.len(), count);
    assert_eq!(d.restart_for_voice(boot(2), 20), Err(Error::NotReady));
}

#[test]
fn worker_ack_is_retained_and_main_poll_consumes_at_most_one() {
    let mut d = driver();
    d.poll(1, OPEN);
    let job = d.executor.pending.take().unwrap();
    d.executor.result = Some(Completion {
        job: job.clone(),
        result: ResultValue::Loaded(Ok(None)),
    });
    assert_eq!(d.executor.try_submit(job), Err(SubmitError::Busy));
    assert_eq!(d.executor.submitted.len(), 1);
    d.poll(2, OPEN);
    assert_eq!(d.executor.submitted.len(), 2);
}

#[test]
fn retry_budget_is_finite_without_new_attempt_or_hidden_reset() {
    let mut d = loaded(driver(), None);
    d.start(1, Target::New { display_name: None }, 4).unwrap();
    d.poll(4, OPEN);
    for round in 0..=MAX_TRANSPORT_RETRIES {
        let now = 10 + u64::from(round) * 2_000_000;
        if round > 0 {
            d.poll(now, OPEN);
        }
        assert!(
            matches!(task(&d), Task::Rpc(Request::Reserve { attempt, .. }) if attempt == binding().attempt)
        );
        answer(
            &mut d,
            ResultValue::Reply(Err(TransportFault::Timeout)),
            now + 1,
        );
    }
    let count = d.executor.submitted.len();
    d.poll(u64::MAX, OPEN);
    assert_eq!(d.executor.submitted.len(), count);
    assert_eq!(d.state(), DriverState::Unavailable);
}

#[test]
fn healthy_repeated_progress_has_bounded_polling_and_never_times_into_success() {
    let mut d = collecting();
    let causes = d
        .controller
        .as_ref()
        .unwrap()
        .checkpoint()
        .unwrap()
        .causes()
        .len();
    let count = d.executor.submitted.len();
    for now in 25..100 {
        d.poll(now, OPEN);
    }
    assert_eq!(d.executor.submitted.len(), count);
    for now in [600_000, 1_200_000, 180_000_000] {
        d.poll(now, OPEN);
        let output = reply(
            &mut d,
            Reply::Progress {
                binding: binding(),
                phase: wire::Progress::Collecting,
                anchors: 0,
                verified: 0,
            },
            now + 1,
        );
        assert!(
            !output.is_some_and(|o| matches!(o.intent, Intent::Success { .. } | Intent::Fault(_)))
        );
    }
    assert_eq!(
        d.controller
            .as_ref()
            .unwrap()
            .checkpoint()
            .unwrap()
            .causes()
            .len(),
        causes
    );
    assert_ne!(d.controller.as_ref().unwrap().state(), State::Complete);
}

#[test]
fn restart_reuses_executor_drains_save_and_holds_restored_attempt() {
    let (mut d, output) = notice();
    let token = d.playback_started(output.token, 11).unwrap();
    d.playback_finished(token, Playback::Whole, 20).unwrap();
    d.poll(20, OPEN);
    let Task::Save(p) = task(&d) else {
        panic!();
    };
    d.restart_for_voice(boot(2), 21).unwrap();
    assert!(!d.permits(&output, OPEN));
    assert_eq!(d.state(), DriverState::Bootstrapping);
    durable(&mut d, 22);
    assert!(matches!(task(&d), Task::Load));
    answer(&mut d, ResultValue::Loaded(Ok(Some(snapshot(p.bytes)))), 23);
    reply(
        &mut d,
        Reply::Authority {
            authority: authority(),
        },
        24,
    );
    assert_eq!(d.state(), DriverState::Ready(State::RecoveryHold));
    assert_eq!(
        d.controller
            .as_ref()
            .unwrap()
            .checkpoint()
            .unwrap()
            .binding(),
        &binding()
    );
    assert!(d.executor.pending.is_none());
    d.resume(25).unwrap();
    d.poll(25, OPEN);
    durable(&mut d, 26);
    assert!(matches!(task(&d), Task::Rpc(Request::Query { binding: b }) if b == binding()));
}

#[test]
fn restarted_started_cue_is_unknown_and_never_spoken_again() {
    let mut d = collecting();
    let output = request_cue(&mut d, Cue::Closer, 600_000);
    let saved = d
        .controller
        .as_ref()
        .unwrap()
        .checkpoint()
        .unwrap()
        .encode()
        .unwrap();
    d.restart_for_voice(boot(2), 600_010).unwrap();
    d.poll(600_010, OPEN);
    answer(
        &mut d,
        ResultValue::Loaded(Ok(Some(snapshot(saved)))),
        600_011,
    );
    reply(
        &mut d,
        Reply::Authority {
            authority: authority(),
        },
        600_012,
    );
    d.resume(600_013).unwrap();
    let stall = d.poll(600_013, OPEN).unwrap();
    assert_eq!(stall.intent, Intent::Stall(Stall::IncompletePlayback));
    assert!(!d.permits(&output, OPEN));
    assert!(matches!(task(&d), Task::Rpc(Request::Cancel { binding: b }) if b == binding()));
    reply(&mut d, Reply::Cancelled { binding: binding() }, 600_014);
    assert!(d.executor.pending.is_none());
}

#[test]
fn authority_change_invalidates_without_transparent_rebinding() {
    let (mut d, old) = notice();
    d.retry_after_fault(20).unwrap();
    d.poll(20, OPEN);
    durable(&mut d, 21);
    assert!(matches!(task(&d), Task::Rpc(Request::Cancel { .. })));
    reply(&mut d, Reply::Cancelled { binding: binding() }, 22);
    let mut next = authority();
    next.privacy_epoch += 1;
    reply(&mut d, Reply::Authority { authority: next }, 23);
    assert!(!d.permits(&old, OPEN));
    let cp = d.controller.as_ref().unwrap().checkpoint().unwrap();
    assert_eq!(cp.binding().attempt, binding().attempt);
    assert_eq!(cp.cancel_binding(), Some(&binding()));
    assert_eq!(cp.phase, Phase::Invalidated);
    assert_eq!(d.authority(), Some(next));
}

struct Oversized;
impl Transport for Oversized {
    fn exchange(
        &mut self,
        request: &[u8],
        reply: &mut [u8],
        deadline: Duration,
    ) -> Result<usize, TransportFault> {
        assert!(request.len() <= wire::MAX_REQUEST_BYTES);
        assert_eq!(reply.len(), wire::MAX_REPLY_BYTES + 1);
        assert_eq!(deadline, RPC_DEADLINE);
        Ok(reply.len())
    }
}

#[test]
fn transport_frame_and_deadline_are_bounded_before_decoding() {
    assert_eq!(
        exchange(&mut Oversized, &Request::State),
        Err(TransportFault::Protocol)
    );
}

fn receipt() -> wire::Receipt {
    use wire::{Anchor, Capture, Competitor, Distance, Gate, Proof, Verification, Yaw};
    let b = binding();
    wire::Receipt {
        binding: b,
        receipt_id: boot(9),
        committed_revision: b.gallery_revision + 1,
        committed_identity_revision: b.identity_revision + 1,
        durably_committed: true,
        proof: Proof {
            binding: b,
            camera_boot: boot(2),
            camera_epoch: 10,
            anchor_set: [8; 32],
            anchors: (0..9)
                .map(|i| Anchor {
                    capture: Capture {
                        sequence: i + 1,
                        at_us: i * 500_000,
                    },
                    yaw: match i % 3 {
                        0 => Yaw::Front,
                        1 => Yaw::Left,
                        _ => Yaw::Right,
                    },
                    distance: if i < 5 {
                        Distance::Seat
                    } else {
                        Distance::Closer
                    },
                    gate: Gate::ConfirmedFitAlone,
                })
                .collect(),
            look_away: Capture {
                sequence: 10,
                at_us: 4_250_000,
            },
            look_back: Capture {
                sequence: 11,
                at_us: 4_500_000,
            },
            verification: std::array::from_fn(|i| Verification {
                capture: Capture {
                    sequence: 12 + i as u64,
                    at_us: 5_000_000 + i as u64 * 500_000,
                },
                score: 0.8,
                competitor: Competitor::Best(0.2),
                gate: Gate::ConfirmedFitAlone,
            }),
        },
    }
}

#[test]
fn success_waits_for_durable_receipt_and_can_reowe_only_its_own_sentence() {
    let mut d = collecting();
    d.poll(600_000, OPEN);
    assert!(
        reply(
            &mut d,
            Reply::Verified {
                receipt: Box::new(receipt())
            },
            600_001
        )
        .is_none()
    );
    assert_ne!(d.controller.as_ref().unwrap().state(), State::Complete);
    let (_, output) = durable(&mut d, 600_002);
    let output = output.unwrap();
    assert_eq!(output.intent, Intent::Success { receipt: boot(9) });
    let token = d.playback_started(output.token, 50).unwrap();
    d.playback_finished(token, Playback::Cut, 600_100).unwrap();
    let submitted = d.executor.submitted.len();
    d.reoffer_success().unwrap();
    let again = d.poll(600_101, OPEN).unwrap();
    assert_eq!(again.intent, output.intent);
    assert_ne!(again.token, output.token);
    assert_eq!(d.executor.submitted.len(), submitted);
    assert_eq!(d.retry_after_fault(600_102), Err(Error::NotReady));
}

#[test]
fn local_pause_retains_committed_receipt_and_discovers_before_success_reoffer() {
    let mut d = collecting();
    d.poll(600_000, OPEN);
    reply(
        &mut d,
        Reply::Verified {
            receipt: Box::new(receipt()),
        },
        600_001,
    );
    let (_, output) = durable(&mut d, 600_002);
    let old = output.unwrap();
    d.fence(600_003);
    assert_eq!(d.controller.as_ref().unwrap().state(), State::Complete);
    assert!(!d.permits(&old, OPEN));
    d.poll(600_004, OPEN);
    assert!(matches!(task(&d), Task::Rpc(Request::State)));
    assert_eq!(d.reoffer_success(), Err(Error::NotReady));
    reply(
        &mut d,
        Reply::Authority {
            authority: authority(),
        },
        600_005,
    );
    d.reoffer_success().unwrap();
    let again = d.poll(600_006, OPEN).unwrap();
    assert_eq!(again.intent, old.intent);
    assert_eq!(
        d.executor
            .submitted
            .iter()
            .filter(|t| matches!(t, Task::Rpc(Request::Reserve { .. })))
            .count(),
        1
    );
}

#[test]
fn explicit_redo_release_is_durable_and_lost_reply_retries_the_same_receipt() {
    let mut d = collecting();
    d.poll(600_000, OPEN);
    reply(
        &mut d,
        Reply::Verified {
            receipt: Box::new(receipt()),
        },
        600_001,
    );
    let (_, old) = durable(&mut d, 600_002);
    d.prepare_redo(600_003).unwrap();
    assert!(!d.permits(&old.unwrap(), OPEN));
    assert!(!d.redo_ready());
    d.poll(600_003, OPEN);
    let (saved, _) = durable(&mut d, 600_004);
    let Task::Rpc(original @ Request::Release { .. }) = task(&d) else {
        panic!()
    };
    answer(
        &mut d,
        ResultValue::Reply(Err(TransportFault::Timeout)),
        600_005,
    );
    assert_eq!(d.prepare_redo(600_006), Err(Error::Busy));
    assert!(d.executor.pending.is_none());
    d.poll(850_005, OPEN);
    assert!(matches!(task(&d), Task::Rpc(request) if request == original));
    reply(
        &mut d,
        Reply::Released {
            binding: binding(),
            receipt: boot(9),
        },
        850_006,
    );
    assert!(!d.redo_ready());
    durable(&mut d, 850_007);
    assert!(d.redo_ready());
    assert!(d.reoffer_success().is_err());

    let mut restored = loaded(
        Driver::new(Config { enabled: true }, boot(2), Fake::default()),
        Some(snapshot(saved)),
    );
    restored.prepare_redo(4).unwrap();
    restored.poll(4, OPEN);
    durable(&mut restored, 5);
    assert!(matches!(task(&restored), Task::Rpc(request) if request == original));
}

#[test]
fn old_authority_cannot_rebind_a_pending_release_after_restart() {
    let mut d = collecting();
    d.poll(600_000, OPEN);
    reply(
        &mut d,
        Reply::Verified {
            receipt: Box::new(receipt()),
        },
        600_001,
    );
    durable(&mut d, 600_002);
    d.prepare_redo(600_003).unwrap();
    d.poll(600_003, OPEN);
    let (saved, _) = durable(&mut d, 600_004);
    let mut restored = Driver::new(Config { enabled: true }, boot(2), Fake::default());
    restored.poll(1, OPEN);
    answer(
        &mut restored,
        ResultValue::Loaded(Ok(Some(snapshot(saved)))),
        2,
    );
    let mut changed = authority();
    changed.reset_generation += 1;
    let out = reply(&mut restored, Reply::Authority { authority: changed }, 3).unwrap();
    assert_eq!(out.intent, Intent::Fault(Fault::Conflict));
    assert_eq!(restored.state(), DriverState::Unavailable);
    assert!(restored.executor.pending.is_none());
    assert!(restored.start_visible(2, None, true, 4).is_err());
}

#[test]
fn missing_visible_identity_waits_on_same_attempt_and_never_uses_new_fallback() {
    let mut d = loaded(driver(), None);
    d.start_visible(1, None, true, 4).unwrap();
    d.poll(4, OPEN);
    assert!(matches!(
        task(&d),
        Task::ReserveVisible {
            require_existing: true,
            ..
        }
    ));
    let out = answer(
        &mut d,
        ResultValue::ReservedVisible {
            request: None,
            result: Err(TransportFault::Unavailable),
        },
        5,
    )
    .unwrap();
    assert_eq!(out.intent, Intent::Stall(Stall::Waiting));
    d.poll(500_005, OPEN);
    let Task::ReserveVisible {
        request,
        require_existing: true,
    } = task(&d)
    else {
        panic!()
    };
    assert!(matches!(request, Request::Reserve { attempt, .. } if attempt == binding().attempt));
    assert_eq!(d.failures, 0);
}

#[test]
fn resolved_existing_target_is_pinned_across_a_lost_reserve_reply() {
    let mut d = loaded(driver(), None);
    d.start_visible(1, None, false, 4).unwrap();
    d.poll(4, OPEN);
    let selected = Request::Reserve {
        attempt: binding().attempt,
        authority: authority(),
        recipe: wire::RECIPE_VERSION,
        target: Target::Existing {
            person: wire::PersonId::new("p-0123456789abcdef").unwrap(),
        },
    };
    answer(
        &mut d,
        ResultValue::ReservedVisible {
            request: Some(selected.clone()),
            result: Err(TransportFault::Timeout),
        },
        5,
    );
    d.poll(250_005, OPEN);
    assert!(matches!(task(&d), Task::Rpc(request) if request == selected));
}

#[test]
fn existing_reservation_without_matching_bank_is_cancelled_before_notice_or_checkpoint() {
    for (visible, wrong_target) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut d = loaded(driver(), None);
        let person = wire::PersonId::new("p-0123456789abcdef").unwrap();
        let target = Target::Existing {
            person: person.clone(),
        };
        if visible {
            d.start_visible(1, None, true, 4).unwrap();
        } else {
            d.start(1, target.clone(), 4).unwrap();
        }
        d.poll(4, OPEN);
        let selected = Request::Reserve {
            attempt: binding().attempt,
            authority: authority(),
            recipe: wire::RECIPE_VERSION,
            target,
        };
        let mut old = binding();
        old.target = person.target_digest();
        old.identity_revision = 0;
        if wrong_target {
            old.target = [24; 32];
            old.verification_bank = Some([23; 32]);
        }
        let result = Ok(Reply::Reserved { binding: old });
        let completion = if visible {
            ResultValue::ReservedVisible {
                request: Some(selected),
                result,
            }
        } else {
            ResultValue::Reply(result)
        };
        let output = answer(&mut d, completion, 5).unwrap();
        assert_eq!(output.intent, Intent::Fault(Fault::Protocol));
        assert!(matches!(task(&d), Task::Rpc(Request::Cancel { binding }) if binding == old));
        assert!(d.controller.as_ref().unwrap().checkpoint().is_none());
        assert!(d.needs_light_hold());
        assert_eq!(d.state(), DriverState::Unavailable);
        answer(&mut d, ResultValue::Reply(Err(TransportFault::Timeout)), 6);
        assert!(d.needs_light_hold());
        assert_eq!(d.cancel, Some(old));
        d.poll(250_006, OPEN);
        assert!(matches!(task(&d), Task::Rpc(Request::Cancel { binding }) if binding == old));
        reply(&mut d, Reply::Cancelled { binding: old }, 250_007);
        assert!(!d.needs_light_hold());
        assert!(d.controller.as_ref().unwrap().checkpoint().is_none());
        assert!(d.executor.submitted.iter().all(|task| !matches!(
            task,
            Task::Save(_) | Task::Rpc(Request::Begin { .. } | Request::CueFinished { .. })
        )));
    }
}

#[test]
fn imported_existing_bank_at_revision_zero_is_journaled_before_notice() {
    let mut d = loaded(driver(), None);
    let person = wire::PersonId::new("p-0123456789abcdef").unwrap();
    d.start(
        1,
        Target::Existing {
            person: person.clone(),
        },
        4,
    )
    .unwrap();
    d.poll(4, OPEN);
    let mut imported = binding();
    imported.target = person.target_digest();
    imported.identity_revision = 0;
    imported.verification_bank = Some([23; 32]);
    assert!(reply(&mut d, Reply::Reserved { binding: imported }, 5).is_none());
    assert!(matches!(task(&d), Task::Save(_)));
    let (saved, _) = durable(&mut d, 6);
    let checkpoint = super::super::Checkpoint::decode(&saved).unwrap();
    assert_eq!(checkpoint.binding, imported);
    assert_eq!(checkpoint.phase(), Phase::NoticeOwed);
    assert!(matches!(task(&d), Task::Rpc(Request::Query { binding }) if binding == imported));
}

#[test]
fn local_pause_preserves_started_cue_until_an_explicit_fresh_attempt_retry() {
    let mut d = collecting();
    let output = request_cue(&mut d, Cue::Closer, 600_000);
    d.fence(600_010);
    assert!(!d.permits(&output, OPEN));
    assert_eq!(
        d.controller
            .as_ref()
            .unwrap()
            .checkpoint()
            .unwrap()
            .cue(Cue::Closer)
            .unwrap()
            .state,
        CueState::Started
    );
    d.poll(600_011, OPEN);
    reply(&mut d, Reply::Cancelled { binding: binding() }, 600_012);
    let output = reply(
        &mut d,
        Reply::Authority {
            authority: authority(),
        },
        600_013,
    )
    .unwrap();
    assert_eq!(output.intent, Intent::Stall(Stall::IncompletePlayback));
    assert!(d.requires_explicit_retry());
    d.retry_after_fault(600_014).unwrap();
    assert_eq!(
        d.controller.as_ref().unwrap().checkpoint().unwrap().phase,
        Phase::Invalidated
    );
}

#[test]
fn lost_cue_reply_queries_then_replays_exact_durable_whole() {
    let mut d = collecting();
    let output = request_cue(&mut d, Cue::Closer, 600_000);
    let token = d.playback_started(output.token, 31).unwrap();
    d.playback_finished(token, Playback::Whole, 600_100)
        .unwrap();
    d.poll(600_100, OPEN);
    let (saved, _) = durable(&mut d, 600_101);
    let Task::Rpc(original @ Request::CueFinished { .. }) = task(&d) else {
        panic!();
    };
    answer(
        &mut d,
        ResultValue::Reply(Err(TransportFault::Timeout)),
        600_102,
    );
    durable(&mut d, 600_103);
    d.poll(850_102, OPEN);
    assert!(matches!(task(&d), Task::Rpc(Request::Query { .. })));
    reply(
        &mut d,
        Reply::CueNeeded {
            ticket: ticket(Cue::Closer),
        },
        850_103,
    );
    assert!(matches!(task(&d), Task::Rpc(request) if request == original));

    // The local durable Whole is sufficient to replay the identical receipt
    // after process restart; no new speech or synthetic playback is required.
    let mut restored = loaded(
        Driver::new(Config { enabled: true }, boot(2), Fake::default()),
        Some(snapshot(saved)),
    );
    restored.resume(4).unwrap();
    restored.poll(4, OPEN);
    durable(&mut restored, 5);
    assert!(
        reply(
            &mut restored,
            Reply::CueNeeded {
                ticket: ticket(Cue::Closer)
            },
            6
        )
        .is_none()
    );
    assert!(matches!(task(&restored), Task::Rpc(request) if request == original));
}

#[test]
fn inspection_reply_binds_query_target_and_strict_frame_without_legacy_fallback() {
    struct Inspect(Vec<u8>);
    impl Transport for Inspect {
        fn exchange(
            &mut self,
            _: &[u8],
            _: &mut [u8],
            _: Duration,
        ) -> Result<usize, TransportFault> {
            panic!("inspection fell back to unauthenticated transport")
        }
        fn inspect(
            &mut self,
            _: &[u8],
            reply: &mut [u8],
            deadline: Duration,
        ) -> Result<usize, TransportFault> {
            assert_eq!(deadline, RPC_DEADLINE);
            let n = self.0.len().min(reply.len());
            reply[..n].copy_from_slice(&self.0[..n]);
            Ok(self.0.len())
        }
    }
    let query = BootId::new([81; 16]).unwrap();
    let target = [82; 32];
    for (q, t, ok) in [
        (query, target, true),
        (BootId::new([83; 16]).unwrap(), target, false),
        (query, [84; 32], false),
    ] {
        let reply = Reply::TargetState {
            query: q,
            target: t,
            authority: Authority {
                privacy_epoch: 1,
                reset_generation: 1,
            },
            revision: 0,
            present: false,
        };
        let mut transport = Inspect(wire::encode_reply(&reply).unwrap());
        assert_eq!(inspect(&mut transport, query, target).is_ok(), ok);
    }
    for bytes in [
        b"{}".to_vec(),
        b"{\"required_face_v1\":".to_vec(),
        vec![b'x'; wire::MAX_REPLY_BYTES + 1],
    ] {
        assert_eq!(
            inspect(&mut Inspect(bytes), query, target),
            Err(TransportFault::Protocol)
        );
    }
}
