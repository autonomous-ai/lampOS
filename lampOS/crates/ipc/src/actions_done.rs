//! Optional receipts for direct calls. Reply paths only try a bounded queue;
//! discovery, serialization and bus I/O belong to one independent worker.
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{ActionCaller, ActionDone, ActionOutcome, ActionReason, ActionServer};
use std::{
    io,
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    time::{Duration, Instant},
};

pub const ENVIRONMENT: &str = "LAMP_ACTIONS_DONE";
pub const QUEUE_CAPACITY: usize = 64;
const ALIVE_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub submitted: u64,
    pub dropped: u64,
    pub published: u64,
    pub failed: u64,
}

#[derive(Default)]
struct Counts {
    next: AtomicU64,
    submitted: AtomicU64,
    dropped: AtomicU64,
    published: AtomicU64,
    failed: AtomicU64,
}

struct Pending {
    event: ActionDone,
    at_us: u64,
    peer: Option<(u32, u32)>,
}

struct Queue {
    server: ActionServer,
    send: SyncSender<Pending>,
    counts: Arc<Counts>,
}

/// One queue per server, shared by its existing bounded client workers.
/// Dropping this handle never joins or waits for publication.
#[derive(Clone, Default)]
pub struct Reporter(Option<Arc<Queue>>);

impl Reporter {
    /// Environment is read once when the command server starts. Optional
    /// publication failure cannot prevent a healthy command server starting.
    pub fn from_environment(server: ActionServer) -> Self {
        if std::env::var(ENVIRONMENT).ok().as_deref() != Some("on") {
            return Self::default();
        }
        let Ok(bus) = Bus::from_environment() else {
            eprintln!("actions/done: unavailable bus configuration");
            return Self::default();
        };
        // Even publisher registration stays off the server's startup path.
        Self::spawn(server, move || {
            bus.publisher_declared(
                ActionDone::TOPIC,
                &ActionDone::declaration(),
                server.source(),
            )
        })
        .unwrap_or_else(|_| {
            eprintln!("actions/done: publisher worker unavailable");
            Self::default()
        })
    }

    /// Explicit opt-in for isolated tests and configured embedding. Creating
    /// the publisher here is a startup operation, never a per-call operation.
    pub fn new(bus: &Bus, server: ActionServer) -> io::Result<Self> {
        let publisher = bus.publisher_declared(
            ActionDone::TOPIC,
            &ActionDone::declaration(),
            server.source(),
        )?;
        Self::spawn(server, move || Ok(publisher))
    }

    fn spawn(
        server: ActionServer,
        publisher: impl FnOnce() -> io::Result<Publisher> + Send + 'static,
    ) -> io::Result<Self> {
        let (send, receive) = mpsc::sync_channel(QUEUE_CAPACITY);
        let counts = Arc::new(Counts::default());
        let reporter = Self(Some(Arc::new(Queue {
            server,
            send,
            counts: counts.clone(),
        })));
        crate::spawn_without_signals("actions-done", move || {
            let Ok(mut publisher) = publisher() else {
                counts.failed.fetch_add(1, Ordering::Relaxed);
                eprintln!("actions/done: publisher unavailable; receipts dropped until restart");
                return;
            };
            publish_loop(&mut publisher, receive, &counts);
        })?;
        Ok(reporter)
    }

    pub fn enabled(&self) -> bool {
        self.0.is_some()
    }

    /// Operation must be selected from fixed server branches. A caller's
    /// unrecognized operation is reported as `unknown`, never copied.
    pub fn begin(&self, caller: ActionCaller, operation: &'static str) -> Call {
        let pending = self.0.as_ref().and_then(|queue| {
            let id = queue
                .counts
                .next
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .ok()?
                + 1;
            Some((
                queue.clone(),
                Pending {
                    event: ActionDone {
                        server: queue.server,
                        caller,
                        operation: operation.into(),
                        outcome: ActionOutcome::Failed,
                        reason: Some(ActionReason::Interrupted),
                        elapsed_us: 0,
                        request_id: id,
                    },
                    at_us: 0,
                    peer: None,
                },
                Instant::now(),
            ))
        });
        Call { pending }
    }

    /// Read peer credentials with a syscall only; the publisher worker reads
    /// the unit from /proc after the command answers. No /proc I/O in a call.
    pub fn begin_stream(&self, stream: &UnixStream, operation: &'static str) -> Call {
        let mut call = self.begin(ActionCaller::Unknown, operation);
        #[cfg(target_os = "linux")]
        if let Some((_, pending, _)) = call.pending.as_mut()
            && let Ok(peer) = rustix::net::sockopt::socket_peercred(stream)
        {
            pending.peer = Some((peer.pid.as_raw_nonzero().get() as u32, peer.uid.as_raw()));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (&mut call, stream);
        call
    }

    /// This uses existing credential evidence; it never accepts a source
    /// claimed inside a command. Unknown system services remain unknown.
    pub fn caller(caller: Option<&crate::caller::Caller>) -> ActionCaller {
        let Some(caller) = caller else {
            return ActionCaller::Unknown;
        };
        match caller.unit.as_deref() {
            Some("lamp-voice.service") => ActionCaller::Voice,
            Some("lamp-skills.service") => ActionCaller::Skills,
            Some("lamp-control.service") => ActionCaller::Control,
            Some("lamp-tasks.service") => ActionCaller::Tasks,
            Some("lamp-expression.service") => ActionCaller::Expression,
            Some("lamp-eyes.service") => ActionCaller::Eyes,
            Some("lamp-cloud.service") => ActionCaller::Cloud,
            Some("lamp-actions.service") => ActionCaller::Actions,
            Some("lamp-addons.service") => ActionCaller::Addons,
            Some("lamp-policy.service") => ActionCaller::Policy,
            Some("lamp-setup.service") => ActionCaller::Setup,
            Some("lamp-body.service") => ActionCaller::Body,
            None if caller.uid == 0 => ActionCaller::RootHelper,
            _ => ActionCaller::Unknown,
        }
    }

    pub fn totals(&self) -> Totals {
        self.0.as_ref().map_or_else(Totals::default, |queue| {
            let n = &queue.counts;
            Totals {
                submitted: n.submitted.load(Ordering::Relaxed),
                dropped: n.dropped.load(Ordering::Relaxed),
                published: n.published.load(Ordering::Relaxed),
                failed: n.failed.load(Ordering::Relaxed),
            }
        })
    }
}

/// A non-cloneable receipt. Finish after the final reply attempt; a forgotten
/// early return becomes a failed/interrupted receipt, never a guessed success.
pub struct Call {
    pending: Option<(Arc<Queue>, Pending, Instant)>,
}

impl Call {
    pub fn operation(&mut self, operation: &'static str) {
        if let Some((_, pending, _)) = self.pending.as_mut() {
            pending.event.operation = operation.into();
        }
    }

    pub fn caller(&mut self, caller: ActionCaller) {
        if let Some((_, pending, _)) = self.pending.as_mut() {
            pending.event.caller = caller;
            pending.peer = None;
        }
    }

    pub fn finish(mut self, outcome: ActionOutcome, reason: Option<ActionReason>) {
        if let Some((_, pending, _)) = self.pending.as_mut() {
            pending.event.outcome = outcome;
            pending.event.reason = reason;
        }
        self.submit();
    }

    fn submit(&mut self) {
        let Some((queue, mut pending, started)) = self.pending.take() else {
            return;
        };
        pending.event.elapsed_us = started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
        pending.at_us = crate::monotonic_us();
        queue.counts.submitted.fetch_add(1, Ordering::Relaxed);
        if pending.event.check().is_err() || queue.send.try_send(pending).is_err() {
            queue.counts.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        self.submit();
    }
}

fn publish_loop(publisher: &mut Publisher, receive: Receiver<Pending>, counts: &Counts) {
    let mut reported_drops = 0;
    let mut last_report = Instant::now();
    loop {
        match receive.recv_timeout(ALIVE_EVERY) {
            Ok(mut pending) => {
                if let Some((pid, uid)) = pending.peer {
                    let unit = std::fs::read_to_string(format!("/proc/{pid}/cgroup"))
                        .ok()
                        .and_then(|text| crate::caller::unit_of(&text));
                    pending.event.caller =
                        Reporter::caller(Some(&crate::caller::Caller { pid, uid, unit }));
                }
                if publisher
                    .publish_json(pending.at_us, &pending.event)
                    .is_ok()
                {
                    counts.published.fetch_add(1, Ordering::Relaxed);
                } else {
                    counts.failed.fetch_add(1, Ordering::Relaxed);
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                let _ = publisher.alive();
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if last_report.elapsed() >= ALIVE_EVERY {
            let lost = counts
                .dropped
                .load(Ordering::Relaxed)
                .saturating_add(counts.failed.load(Ordering::Relaxed));
            if lost != reported_drops {
                eprintln!(
                    "actions/done: {lost} receipts lost (bounded queue or publication failure)"
                );
                reported_drops = lost;
            }
            last_report = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paused() -> (Reporter, Receiver<Pending>) {
        let (send, receive) = mpsc::sync_channel(QUEUE_CAPACITY);
        (
            Reporter(Some(Arc::new(Queue {
                server: ActionServer::Actions,
                send,
                counts: Arc::default(),
            }))),
            receive,
        )
    }

    #[test]
    fn finish_is_once_and_early_exit_is_failure() {
        let (reporter, receive) = paused();
        reporter
            .begin(ActionCaller::Voice, "volume_to")
            .finish(ActionOutcome::Done, None);
        let first = receive.try_recv().unwrap().event;
        assert_eq!(first.request_id, 1);
        assert_eq!(first.outcome, ActionOutcome::Done);
        assert!(receive.try_recv().is_err());
        drop(reporter.begin(ActionCaller::Unknown, "unknown"));
        let second = receive.try_recv().unwrap().event;
        assert_eq!(second.request_id, 2);
        assert_eq!(second.reason, Some(ActionReason::Interrupted));
        assert!(receive.try_recv().is_err());
    }

    #[test]
    fn a_stalled_or_gone_publisher_never_blocks_the_command() {
        let (reporter, receive) = paused();
        for _ in 0..QUEUE_CAPACITY + 10 {
            reporter
                .begin(ActionCaller::Voice, "light_on")
                .finish(ActionOutcome::Done, None);
        }
        assert_eq!(reporter.totals().dropped, 10);
        assert_eq!(receive.try_iter().count(), QUEUE_CAPACITY);
        drop(receive);
        reporter
            .begin(ActionCaller::Voice, "light_on")
            .finish(ActionOutcome::Done, None);
        assert_eq!(reporter.totals().dropped, 11);
    }

    #[test]
    fn disabled_is_empty_and_invalid_metadata_is_dropped() {
        let disabled = Reporter::default();
        assert!(!disabled.enabled());
        disabled
            .begin(ActionCaller::Unknown, "unknown")
            .finish(ActionOutcome::Done, None);
        assert_eq!(disabled.totals(), Totals::default());
        let (reporter, receive) = paused();
        reporter
            .begin(ActionCaller::Unknown, "never copy words")
            .finish(ActionOutcome::Done, None);
        assert!(receive.try_recv().is_err());
        assert_eq!(reporter.totals().dropped, 1);
    }

    #[test]
    fn caller_names_are_fixed_and_unavailable_evidence_is_unknown() {
        assert_eq!(Reporter::caller(None), ActionCaller::Unknown);
        let mut caller = crate::caller::Caller {
            pid: 1,
            uid: 1000,
            unit: Some("lamp-voice.service".into()),
        };
        assert_eq!(Reporter::caller(Some(&caller)), ActionCaller::Voice);
        caller.unit = Some("a-private-name.service".into());
        assert_eq!(Reporter::caller(Some(&caller)), ActionCaller::Unknown);
    }

    #[test]
    fn declared_bus_receipt_is_one_event_and_not_retained() {
        let root = std::path::Path::new("/tmp").join(format!(
            "ad-{}-{}",
            std::process::id(),
            crate::monotonic_us()
        ));
        let bus = Bus::new(&root).unwrap();
        let mut subscriber = bus
            .subscribe_typed(ActionDone::TOPIC, "check", ActionDone::TYPE)
            .unwrap();
        let reporter = Reporter::new(&bus, ActionServer::Actions).unwrap();
        reporter
            .begin(ActionCaller::Voice, "light_on")
            .finish(ActionOutcome::Done, None);
        let message = subscriber.recv(Duration::from_secs(2)).unwrap().unwrap();
        let receipt = ActionDone::from_message(&message).unwrap();
        assert_eq!(receipt.request_id, 1);
        assert!(
            subscriber
                .recv(Duration::from_millis(30))
                .unwrap()
                .is_none()
        );
        assert!(bus.latest(ActionDone::TOPIC).unwrap().is_none());
        drop(reporter);
        drop(subscriber);
        // No raw input or personal data ever enters this test's bus.
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "host timing evidence; run explicitly without competing builds"]
    fn completion_enqueue_latency() {
        let (reporter, _receive) = paused();
        let mut times = Vec::with_capacity(10_001);
        for _ in 0..10_001 {
            let call = reporter.begin(ActionCaller::Voice, "light_on");
            let before = Instant::now();
            call.finish(ActionOutcome::Done, None);
            times.push(before.elapsed().as_nanos());
        }
        let first = times.remove(0);
        times.sort_unstable();
        let p99 = times[times.len() * 99 / 100];
        eprintln!(
            "actions_done enqueue: first_ns={first} p99_ns={p99} max_ns={} samples={} dropped={}",
            times.last().unwrap(),
            times.len(),
            reporter.totals().dropped
        );
        assert!(p99 < 100_000, "host enqueue p99 target is 100 microseconds");
    }
}
