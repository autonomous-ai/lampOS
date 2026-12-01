use super::*;
use lamp_msgs::{ActionEffectResult, SpeakerMuteChange, VolumeDirection};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    BeforeSourceCas,
    SourceLost,
    BeforeEnd,
    SourceChecked,
}

type Hook = Box<dyn Fn(Step)>;
thread_local! {
    static HOOK: std::cell::RefCell<Option<Hook>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn at(step: Step) {
    HOOK.with_borrow(|hook| {
        if let Some(hook) = hook {
            hook(step);
        }
    });
}

fn with_hook(hook: impl Fn(Step) + 'static, run: impl FnOnce()) {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            HOOK.with_borrow_mut(|hook| *hook = None);
        }
    }
    HOOK.with_borrow_mut(|slot| *slot = Some(Box::new(hook)));
    let _reset = Reset;
    run();
}

fn effect() -> ActionEffect {
    ActionEffect {
        effect_result: ActionEffectResult::NoChange,
        volume_direction: VolumeDirection::Unchanged,
        speaker_mute: SpeakerMuteChange::Unchanged,
        ..ActionEffect::unknown(ActionEffectKind::Volume, ActionOrigin::Automatic)
    }
}

fn paused() -> (Reporter, Receiver<ActionObservation>) {
    let (send, receive) = mpsc::sync_channel(QUEUE_CAPACITY);
    let counts = Arc::new(Counts::default());
    (
        Reporter(Some(Arc::new(Queue {
            server: ActionServer::Actions,
            capabilities: vec![ActionCapability::Volume],
            start_us: crate::monotonic_us(),
            send,
            counts,
        }))),
        receive,
    )
}

fn checkpoint(reporter: &Reporter) -> Option<ActionCoverage> {
    let queue = reporter.0.as_ref().unwrap();
    closure(
        &queue.counts,
        queue.server,
        &queue.capabilities,
        "0123456789abcdef",
        queue.start_us,
    )
}

fn published(reporter: &Reporter, receive: &Receiver<ActionObservation>) {
    let queue = reporter.0.as_ref().unwrap();
    for _ in receive.try_iter() {
        queue.counts.add(&queue.counts.published);
    }
}

#[test]
fn an_open_ticket_and_an_undrained_queue_cannot_close_the_tail() {
    let (reporter, receive) = paused();
    reporter.source_known(true);
    let ticket = reporter.begin(ActionEffectKind::Volume, ActionOrigin::Automatic);
    assert!(checkpoint(&reporter).is_none());
    let observed = ticket.at_us();
    ticket.finish_at(effect(), observed);
    assert!(checkpoint(&reporter).is_none());
    let event = receive.try_recv().unwrap();
    assert_eq!(event.v2.observation_seq, 1);
    assert_eq!(event.v2.observed_us, observed);
    reporter
        .0
        .as_ref()
        .unwrap()
        .counts
        .add(&reporter.0.as_ref().unwrap().counts.published);
    let end = checkpoint(&reporter).unwrap();
    assert_eq!(end.terminal_sequence, 1);
    assert_eq!(end.published, 1);
    assert!(end.source_known);
}

#[test]
fn reservation_before_enqueue_preserves_loss_and_out_of_order_completion() {
    let (reporter, receive) = paused();
    let first = reporter.begin(ActionEffectKind::Volume, ActionOrigin::Automatic);
    reporter.observe(effect());
    let second = receive.try_recv().unwrap();
    assert_eq!(second.v2.observation_seq, 2);
    reporter
        .0
        .as_ref()
        .unwrap()
        .counts
        .add(&reporter.0.as_ref().unwrap().counts.published);
    assert!(checkpoint(&reporter).is_none(), "first is still in flight");
    drop(first);
    let end = checkpoint(&reporter).unwrap();
    assert_eq!(end.terminal_sequence, 2);
    assert_eq!(end.rejected, 1);
}

#[test]
fn saturation_and_disconnection_are_accounted_and_never_block_the_owner() {
    let (reporter, receive) = paused();
    for _ in 0..QUEUE_CAPACITY + 9 {
        reporter.observe(effect());
    }
    assert_eq!(reporter.totals().queue_dropped, 9);
    assert!(checkpoint(&reporter).is_none());
    published(&reporter, &receive);
    let end = checkpoint(&reporter).unwrap();
    assert_eq!(end.terminal_sequence, (QUEUE_CAPACITY + 9) as u64);
    assert_eq!(end.published, QUEUE_CAPACITY as u64);
    assert_eq!(end.queue_dropped, 9);
    drop(receive);
    reporter.observe(effect());
    assert_eq!(checkpoint(&reporter).unwrap().queue_dropped, 10);
}

#[test]
fn observation_rejection_and_publisher_failure_have_distinct_loss_totals() {
    let (reporter, receive) = paused();
    let ticket = reporter.begin(ActionEffectKind::Volume, ActionOrigin::Automatic);
    ticket.finish_at(effect(), 0);
    assert_eq!(checkpoint(&reporter).unwrap().rejected, 1);
    reporter.observe(effect());
    receive.try_recv().unwrap();
    let counts = &reporter.0.as_ref().unwrap().counts;
    counts.add(&counts.publish_failed);
    let end = checkpoint(&reporter).unwrap();
    assert_eq!(end.terminal_sequence, 2);
    assert_eq!(end.publish_failed, 1);
    assert_eq!(end.queue_dropped, 0);
    assert_eq!(end.rejected, 1);
}

#[test]
fn source_loss_and_recovery_cannot_look_like_continuous_known_coverage() {
    let (reporter, _receive) = paused();
    assert!(!checkpoint(&reporter).unwrap().source_known);
    reporter.source_known(true);
    let before = checkpoint(&reporter).unwrap();
    reporter.source_known(false);
    reporter.source_known(false);
    assert!(!checkpoint(&reporter).unwrap().source_known);
    reporter.source_known(true);
    let after = checkpoint(&reporter).unwrap();
    assert!(after.source_known);
    assert_eq!(after.unknown_intervals - before.unknown_intervals, 1);
}

#[test]
fn source_loss_paused_across_end_time_then_recovered_cannot_close_lossless() {
    let (reporter, _receive) = paused();
    reporter.source_known(true);
    let before = checkpoint(&reporter).unwrap();
    let (start, started) = mpsc::channel();
    let (lost, loss_seen) = mpsc::channel();
    let (resume, resumed) = mpsc::channel();
    let (recovered, recovery_seen) = mpsc::channel();
    let deadline = Duration::from_secs(5);
    std::thread::scope(|scope| {
        let writer = reporter.clone();
        scope.spawn(move || {
            started.recv_timeout(deadline).unwrap();
            with_hook(
                move |step| {
                    if step == Step::SourceLost {
                        lost.send(()).unwrap();
                        resumed.recv_timeout(deadline).unwrap();
                    }
                },
                || {
                    writer.source_known(false);
                    writer.source_known(true);
                    recovered.send(()).unwrap();
                },
            );
        });
        with_hook(
            move |step| match step {
                Step::BeforeEnd => {
                    // Pause the producer just after it makes the source unknown.
                    start.send(()).unwrap();
                    loss_seen.recv_timeout(deadline).unwrap();
                }
                Step::SourceChecked => {
                    // end_us and the loss recheck precede recovery. In the old
                    // split state the count is still zero here; the final flag
                    // read then sees true again and incorrectly closes lossless.
                    resume.send(()).unwrap();
                    recovery_seen.recv_timeout(deadline).unwrap();
                }
                Step::SourceLost | Step::BeforeSourceCas => unreachable!(),
            },
            || {
                let closed = checkpoint(&reporter);
                eprintln!("end-time pause/recovery checkpoint: {closed:?}");
                assert!(closed.is_none(), "source changed across end_us: {closed:?}");
            },
        );
    });
    let after = checkpoint(&reporter).unwrap();
    assert!(after.source_known);
    assert_eq!(after.unknown_intervals - before.unknown_intervals, 1);
}

#[test]
fn recovery_before_end_recheck_cannot_hide_a_source_generation_change() {
    let (reporter, _receive) = paused();
    reporter.source_known(true);
    let writer = reporter.clone();
    with_hook(
        move |step| {
            if step == Step::BeforeEnd {
                let writer = writer.clone();
                std::thread::spawn(move || {
                    writer.source_known(false);
                    writer.source_known(true);
                })
                .join()
                .unwrap();
            }
        },
        || assert!(checkpoint(&reporter).is_none()),
    );
    let after = checkpoint(&reporter).unwrap();
    assert!(after.source_known);
    assert_eq!(after.unknown_intervals, 1);
}

#[test]
fn source_generation_exhaustion_during_closure_is_sticky_and_cannot_wrap() {
    let (reporter, _receive) = paused();
    let counts = &reporter.0.as_ref().unwrap().counts;
    counts.source_state.store(SOURCE_EXHAUSTED - 1, SeqCst);
    let before = checkpoint(&reporter).unwrap();
    assert!(before.source_known);
    let writer = reporter.clone();
    with_hook(
        move |step| {
            if step == Step::BeforeEnd {
                writer.source_known(false);
                writer.source_known(true);
            }
        },
        || assert!(checkpoint(&reporter).is_none()),
    );
    assert_eq!(counts.source_state.load(SeqCst), SOURCE_EXHAUSTED);
    assert_eq!(reporter.totals().unknown_intervals, (1_u64 << 63) - 1);
    for known in [false, true, false, true] {
        reporter.source_known(known);
        assert!(checkpoint(&reporter).is_none());
        assert_eq!(counts.source_state.load(SeqCst), SOURCE_EXHAUSTED);
    }
}

#[test]
fn source_update_contention_has_a_fixed_budget_and_fails_closed() {
    let (reporter, _receive) = paused();
    reporter.source_known(true);
    let attempts = Arc::new(AtomicU64::new(0));
    let tried = attempts.clone();
    let writer = reporter.clone();
    with_hook(
        move |step| {
            if step == Step::BeforeSourceCas {
                tried.fetch_add(1, SeqCst);
                let writer = writer.clone();
                // Force a distinct generation before every compare/exchange,
                // using real competing updates rather than a fake CAS result.
                std::thread::spawn(move || {
                    writer.source_known(false);
                    writer.source_known(true);
                })
                .join()
                .unwrap();
            }
        },
        || reporter.source_known(false),
    );
    assert_eq!(attempts.load(SeqCst), SOURCE_UPDATE_ATTEMPTS as u64);
    reporter.source_known(true);
    assert_eq!(
        reporter
            .0
            .as_ref()
            .unwrap()
            .counts
            .source_state
            .load(SeqCst),
        SOURCE_EXHAUSTED
    );
    assert!(checkpoint(&reporter).is_none());
}

#[test]
fn recovery_already_in_flight_cannot_clear_source_exhaustion() {
    let (reporter, _receive) = paused();
    let counts = &reporter.0.as_ref().unwrap().counts;
    counts.source_state.store(SOURCE_EXHAUSTED - 2, SeqCst);
    let writer = reporter.clone();
    with_hook(
        move |step| {
            if step == Step::BeforeSourceCas {
                let writer = writer.clone();
                std::thread::spawn(move || {
                    writer.source_known(true);
                    writer.source_known(false);
                })
                .join()
                .unwrap();
            }
        },
        || reporter.source_known(true),
    );
    assert_eq!(counts.source_state.load(SeqCst), SOURCE_EXHAUSTED);
    assert!(checkpoint(&reporter).is_none());
}

#[test]
fn off_has_no_ticket_or_clock_and_identity_exhaustion_cannot_close() {
    let off = Reporter::default();
    assert!(!off.enabled());
    assert_eq!(
        off.begin(ActionEffectKind::Volume, ActionOrigin::Automatic)
            .at_us(),
        0
    );
    off.observe(effect());
    off.source_known(true);
    assert_eq!(off.totals(), Totals::default());
    let (reporter, receive) = paused();
    reporter
        .0
        .as_ref()
        .unwrap()
        .counts
        .next
        .store(u64::MAX, SeqCst);
    reporter.observe(effect());
    assert!(receive.try_recv().is_err());
    assert!(checkpoint(&reporter).is_none());
}

struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        Self(PathBuf::from(format!(
            "/tmp/aev-ipc-{}-{}",
            std::process::id(),
            crate::monotonic_us()
        )))
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn real_bus_observation_and_closing_watermark_share_the_owner_epoch() {
    let root = Root::new();
    let bus = Bus::new(&root.0).unwrap();
    let mut events = bus
        .subscribe_typed(ActionDone::TOPIC, "e", ActionDone::TYPE)
        .unwrap();
    let mut checkpoints = bus
        .subscribe_typed(ActionCoverage::TOPIC, "c", ActionCoverage::TYPE)
        .unwrap();
    let reporter = Reporter::new(&bus, ActionServer::Actions, &[ActionCapability::Volume]).unwrap();
    reporter.source_known(true);
    reporter.observe(effect());
    let event = events.recv(Duration::from_secs(2)).unwrap().unwrap();
    let ActionDoneV2::Observation(observed) = ActionDoneV2::from_message(&event).unwrap() else {
        panic!("no command was sent");
    };
    let closed_message = checkpoints.recv(Duration::from_secs(2)).unwrap().unwrap();
    let closed = ActionCoverage::from_message(&closed_message).unwrap();
    assert_eq!(closed.producer_boot, event.header.boot);
    assert_eq!(closed.terminal_sequence, observed.v2.observation_seq);
    assert_eq!(closed.published, 1);
    assert_eq!(closed_message.header.clock, event.header.clock);
    assert!(closed.end_us >= observed.v2.observed_us);
    assert!(
        !closed
            .capabilities
            .contains(&ActionCapability::PlaybackStop)
    );
    // A second quiet checkpoint closes time beyond the last event; no
    // fabricated observation or command is needed to cover the tail.
    let next = checkpoints.recv(Duration::from_secs(2)).unwrap().unwrap();
    let quiet = ActionCoverage::from_message(&next).unwrap();
    assert!(quiet.end_us > closed.end_us);
    assert_eq!(quiet.terminal_sequence, closed.terminal_sequence);
    assert!(events.recv(Duration::from_millis(20)).unwrap().is_none());
}

#[test]
fn real_bus_restart_changes_the_epoch_and_late_subscription_is_no_event_replay() {
    let root = Root::new();
    let bus = Bus::new(&root.0).unwrap();
    let mut events = bus
        .subscribe_typed(ActionDone::TOPIC, "e", ActionDone::TYPE)
        .unwrap();
    let first = Reporter::new(&bus, ActionServer::Actions, &[ActionCapability::Volume]).unwrap();
    first.observe(effect());
    let first_event = events.recv(Duration::from_secs(2)).unwrap().unwrap();
    let mut late = bus
        .subscribe_typed(ActionDone::TOPIC, "late", ActionDone::TYPE)
        .unwrap();
    assert!(late.recv(Duration::from_millis(20)).unwrap().is_none());
    let second = Reporter::new(&bus, ActionServer::Actions, &[ActionCapability::Volume]).unwrap();
    second.observe(effect());
    let second_event = events.recv(Duration::from_secs(2)).unwrap().unwrap();
    assert_ne!(first_event.header.boot, second_event.header.boot);
    let ActionDoneV2::Observation(observed) = ActionDoneV2::from_message(&second_event).unwrap()
    else {
        panic!("observation");
    };
    assert_eq!(observed.v2.observation_seq, 1);
}

#[test]
#[ignore = "explicit host latency measurement, with no competing builds"]
fn source_knowledge_update_latency() {
    let (reporter, _receive) = paused();
    let before = Instant::now();
    reporter.source_known(true);
    let first = before.elapsed().as_nanos();
    let mut times = Vec::with_capacity(10_000);
    for _ in 0..10_000 {
        let before = Instant::now();
        reporter.source_known(false);
        reporter.source_known(true);
        times.push(before.elapsed().as_nanos());
    }
    times.sort_unstable();
    let p99 = times[times.len() * 99 / 100];
    eprintln!(
        "action_evidence source first_known_ns={first} loss_recovery_pair_p99_ns={p99} max_ns={}",
        times.last().unwrap()
    );
    assert!(
        p99 < 100_000,
        "host source update p99 target is 100 microseconds"
    );
    assert_eq!(reporter.totals().unknown_intervals, 10_000);
}

#[test]
#[ignore = "explicit host latency measurement, with no competing builds"]
fn owner_observation_enqueue_latency() {
    for disconnected in [false, true] {
        let (reporter, receive) = paused();
        let mut receiver = Some(receive);
        if disconnected {
            receiver.take();
        }
        let mut times = Vec::with_capacity(10_001);
        for _ in 0..10_001 {
            let before = Instant::now();
            reporter.observe(effect());
            times.push(before.elapsed().as_nanos());
        }
        let first = times.remove(0);
        times.sort_unstable();
        let p99 = times[times.len() * 99 / 100];
        eprintln!(
            "action_evidence enqueue disconnected={disconnected} first_ns={first} p99_ns={p99} max_ns={} dropped={}",
            times.last().unwrap(),
            reporter.totals().queue_dropped
        );
        assert!(
            p99 < 100_000,
            "host owner enqueue p99 target is 100 microseconds"
        );
    }
}
