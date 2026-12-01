//! Optional owner observations. One bounded queue moves serialization and bus
//! I/O away from actuators. A closed prefix accounts for every reserved ticket,
//! including lost and rejected observations; open tickets cannot close a tail.
use lamp_bus::{Bus, Publisher};
use lamp_msgs::{
    ActionCapability, ActionCoverage, ActionDone, ActionDoneV2, ActionEffect, ActionEffectKind,
    ActionEvidence, ActionObservation, ActionOrigin, ActionRecordKind, ActionServer,
};
use std::{
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    time::{Duration, Instant},
};

pub const ENVIRONMENT: &str = crate::actions_done::ENVIRONMENT;
pub const QUEUE_CAPACITY: usize = 64;
const CHECKPOINT_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub reserved: u64,
    pub published: u64,
    pub queue_dropped: u64,
    pub publish_failed: u64,
    pub rejected: u64,
    pub coverage_failed: u64,
    pub unknown_intervals: u64,
}

#[derive(Default)]
struct Counts {
    next: AtomicU64,
    published: AtomicU64,
    queue_dropped: AtomicU64,
    publish_failed: AtomicU64,
    rejected: AtomicU64,
    coverage_failed: AtomicU64,
    unknown_intervals: AtomicU64,
    source_known: AtomicBool,
    exhausted: AtomicBool,
}

impl Counts {
    fn add(&self, count: &AtomicU64) {
        if count
            .fetch_update(SeqCst, SeqCst, |n| n.checked_add(1))
            .is_err()
        {
            self.exhausted.store(true, SeqCst);
        }
    }

    fn totals(&self) -> Totals {
        Totals {
            reserved: self.next.load(SeqCst),
            published: self.published.load(SeqCst),
            queue_dropped: self.queue_dropped.load(SeqCst),
            publish_failed: self.publish_failed.load(SeqCst),
            rejected: self.rejected.load(SeqCst),
            coverage_failed: self.coverage_failed.load(SeqCst),
            unknown_intervals: self.unknown_intervals.load(SeqCst),
        }
    }
}

struct Queue {
    server: ActionServer,
    capabilities: Vec<ActionCapability>,
    start_us: u64,
    send: SyncSender<ActionObservation>,
    counts: Arc<Counts>,
}

/// Off is empty: no queue, clock read, publisher, worker or diagnostic probe.
#[derive(Clone, Default)]
pub struct Reporter(Option<Arc<Queue>>);

impl Reporter {
    pub fn from_environment(server: ActionServer, capabilities: &[ActionCapability]) -> Self {
        Self::from_environment_at(server, capabilities, None)
    }

    pub fn from_environment_at(
        server: ActionServer,
        capabilities: &[ActionCapability],
        root: Option<&Path>,
    ) -> Self {
        if std::env::var(ENVIRONMENT).ok().as_deref() != Some("on") {
            return Self::default();
        }
        let root = root.map(Path::to_path_buf);
        Self::spawn(server, capabilities, move || {
            let bus = match root {
                Some(root) => Bus::new(root)?,
                None => Bus::from_environment()?,
            };
            publishers(&bus, server)
        })
        .unwrap_or_else(|_| {
            eprintln!("actions/done: observation worker unavailable");
            Self::default()
        })
    }

    pub fn new(
        bus: &Bus,
        server: ActionServer,
        capabilities: &[ActionCapability],
    ) -> io::Result<Self> {
        let publishers = publishers(bus, server)?;
        Self::spawn(server, capabilities, move || Ok(publishers))
    }

    fn spawn(
        server: ActionServer,
        capabilities: &[ActionCapability],
        publishers: impl FnOnce() -> io::Result<(Publisher, Publisher)> + Send + 'static,
    ) -> io::Result<Self> {
        if capabilities.is_empty()
            || capabilities.len() > 8
            || capabilities
                .iter()
                .any(|capability| capability.owner() != server)
            || capabilities
                .iter()
                .enumerate()
                .any(|(i, value)| capabilities[..i].contains(value))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid action capabilities",
            ));
        }
        let (send, receive) = mpsc::sync_channel(QUEUE_CAPACITY);
        let counts = Arc::new(Counts::default());
        let queue = Arc::new(Queue {
            server,
            capabilities: capabilities.to_vec(),
            start_us: crate::monotonic_us(),
            send,
            counts: counts.clone(),
        });
        let start_us = queue.start_us;
        let capabilities = queue.capabilities.clone();
        crate::spawn_without_signals("action-evidence", move || {
            let Ok((mut observations, mut coverage)) = publishers() else {
                eprintln!("actions/done: observation publisher unavailable until restart");
                return;
            };
            publish_loop(
                &mut observations,
                &mut coverage,
                receive,
                server,
                &capabilities,
                start_us,
                &counts,
            );
        })?;
        Ok(Self(Some(queue)))
    }

    pub fn enabled(&self) -> bool {
        self.0.is_some()
    }

    /// Call before work which can change the observed owner state. Reserving
    /// this sequence prevents a heartbeat from closing across unfinished work.
    pub fn begin(&self, kind: ActionEffectKind, origin: ActionOrigin) -> Ticket {
        let pending = self.0.as_ref().and_then(|queue| {
            let sequence = match queue
                .counts
                .next
                .fetch_update(SeqCst, SeqCst, |n| n.checked_add(1))
            {
                Ok(previous) => previous + 1,
                Err(_) => {
                    queue.counts.exhausted.store(true, SeqCst);
                    return None;
                }
            };
            Some(Pending {
                queue: queue.clone(),
                sequence,
                began_us: crate::monotonic_us(),
                kind,
                origin,
            })
        });
        Ticket { pending }
    }

    pub fn observe(&self, effect: ActionEffect) {
        self.begin(effect.effect_kind, effect.origin).finish(effect);
    }

    /// A source fault is distinct from a reporting queue loss. A reader must
    /// keep intervals crossing a change to unknown unqualified.
    pub fn source_known(&self, known: bool) {
        let Some(queue) = &self.0 else {
            return;
        };
        if queue.counts.source_known.swap(known, SeqCst) && !known {
            queue.counts.add(&queue.counts.unknown_intervals);
        }
    }

    pub fn totals(&self) -> Totals {
        self.0
            .as_ref()
            .map_or_else(Totals::default, |queue| queue.counts.totals())
    }
}

struct Pending {
    queue: Arc<Queue>,
    sequence: u64,
    began_us: u64,
    kind: ActionEffectKind,
    origin: ActionOrigin,
}

#[must_use]
pub struct Ticket {
    pending: Option<Pending>,
}

impl Ticket {
    pub fn at_us(&self) -> u64 {
        self.pending.as_ref().map_or(0, |pending| pending.began_us)
    }

    pub fn finish(self, effect: ActionEffect) {
        if self.pending.is_some() {
            self.finish_at(effect, crate::monotonic_us());
        }
    }

    pub fn finish_at(mut self, effect: ActionEffect, observed_us: u64) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let queue = pending.queue;
        if observed_us < pending.began_us
            || observed_us < queue.start_us
            || effect.effect_kind != pending.kind
            || effect.origin != pending.origin
            || effect.check(queue.server).is_err()
            || !queue
                .capabilities
                .iter()
                .any(|capability| capability.covers(effect.effect_kind))
        {
            queue.counts.add(&queue.counts.rejected);
            return;
        }
        let observation = ActionObservation {
            record: ActionRecordKind::Observation,
            server: queue.server,
            v2: ActionEvidence {
                observation_seq: pending.sequence,
                observed_us,
                effect,
            },
        };
        if queue.send.try_send(observation).is_err() {
            queue.counts.add(&queue.counts.queue_dropped);
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.queue.counts.add(&pending.queue.counts.rejected);
        }
    }
}

fn publishers(bus: &Bus, server: ActionServer) -> io::Result<(Publisher, Publisher)> {
    let mut observations = bus.publisher_declared(
        ActionDone::TOPIC,
        &ActionDone::declaration(),
        server.source(),
    )?;
    let mut coverage = bus.publisher_declared(
        ActionCoverage::TOPIC,
        &ActionCoverage::declaration(),
        server.source(),
    )?;
    if !observations.stamp_monotonic_clock() || !coverage.stamp_monotonic_clock() {
        return Err(io::Error::other(
            "action observations require a host clock identity",
        ));
    }
    Ok((observations, coverage))
}

fn closure(
    counts: &Counts,
    server: ActionServer,
    capabilities: &[ActionCapability],
    boot: &str,
    start_us: u64,
) -> Option<ActionCoverage> {
    if counts.exhausted.load(SeqCst) {
        return None;
    }
    let before = counts.next.load(SeqCst);
    let totals = counts.totals();
    let known = counts.source_known.load(SeqCst);
    let end_us = crate::monotonic_us();
    if counts.next.load(SeqCst) != before
        || counts.unknown_intervals.load(SeqCst) != totals.unknown_intervals
        || counts.source_known.load(SeqCst) != known
    {
        return None;
    }
    let value = ActionCoverage {
        version: ActionDoneV2::EVIDENCE_VERSION,
        server,
        producer_boot: boot.into(),
        capabilities: capabilities.to_vec(),
        start_us,
        end_us,
        terminal_sequence: before,
        published: totals.published,
        queue_dropped: totals.queue_dropped,
        publish_failed: totals.publish_failed,
        rejected: totals.rejected,
        coverage_failed: totals.coverage_failed,
        source_known: known,
        unknown_intervals: totals.unknown_intervals,
    };
    // Unequal totals mean an open ticket or an undrained queue. No false tail.
    value.check().ok().map(|()| value)
}

fn publish_loop(
    observations: &mut Publisher,
    coverage: &mut Publisher,
    receive: Receiver<ActionObservation>,
    server: ActionServer,
    capabilities: &[ActionCapability],
    start_us: u64,
    counts: &Counts,
) {
    let mut last = Instant::now();
    loop {
        let disconnected = match receive.recv_timeout(CHECKPOINT_EVERY) {
            Ok(observation) => {
                if observations
                    .publish_json(observation.v2.observed_us, &observation)
                    .is_ok()
                {
                    counts.add(&counts.published);
                } else {
                    counts.add(&counts.publish_failed);
                }
                false
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => true,
        };
        if disconnected || last.elapsed() >= CHECKPOINT_EVERY {
            if let Some(closed) =
                closure(counts, server, capabilities, observations.boot(), start_us)
                && coverage.publish_json(closed.end_us, &closed).is_err()
            {
                counts.add(&counts.coverage_failed);
            }
            let _ = observations.alive();
            let _ = coverage.alive();
            last = Instant::now();
        }
        if disconnected {
            break;
        }
    }
}

#[cfg(test)]
#[path = "action_evidence_tests.rs"]
mod tests;
