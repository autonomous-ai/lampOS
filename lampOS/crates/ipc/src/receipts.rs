//! Receipts on one bus topic, off the caller's path (#10724): a call only
//! tries a bounded queue ([`QUEUE`], `try_send`) once it answered, and one
//! worker thread owns the topic's publisher and does every write. A full
//! queue, a slow bus or a gone worker drops the receipt, counted, and never
//! waits; the worker says the counts in the journal when they change. The
//! `brain/turn` mirrors' shape (`lamp_tasks::brain_bus`), for the parts that
//! publish one topic: lamp-cloud's forwarder (`cloud/model_calls`) and
//! lamp-skills' call socket (`brain/calls`).
use lamp_bus::Publisher;
use serde::Serialize;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::Duration;

/// The most receipts waiting for the worker; one more is dropped.
pub const QUEUE: usize = 64;

/// The queue's sending end. Cloned freely; dropping the last one ends the
/// worker.
pub struct Receipts<T> {
    send: SyncSender<T>,
    dropped: Arc<AtomicU64>,
}

impl<T> Clone for Receipts<T> {
    fn clone(&self) -> Self {
        Self {
            send: self.send.clone(),
            dropped: self.dropped.clone(),
        }
    }
}

impl<T: Serialize + Send + 'static> Receipts<T> {
    /// The worker started on `publisher` (declared by the caller, at its
    /// start): each receipt `valid` passes is published, the rest counted.
    pub fn start(name: &str, publisher: Publisher, valid: fn(&T) -> bool) -> io::Result<Self> {
        let (send, receive) = mpsc::sync_channel(QUEUE);
        let dropped = Arc::new(AtomicU64::new(0));
        let counted = dropped.clone();
        let named = name.to_owned();
        crate::spawn_without_signals(name, move || {
            publish_loop(&named, receive, publisher, valid, &counted)
        })?;
        Ok(Self { send, dropped })
    }
}

impl<T> Receipts<T> {
    /// A queue with no worker: the caller's own receiving end (a test's
    /// stalled bus).
    pub fn unstarted(send: SyncSender<T>) -> Self {
        Self {
            send,
            dropped: Arc::default(),
        }
    }

    /// Queues `receipt`, never waiting: full, or its worker gone, it is
    /// dropped.
    pub fn tell(&self, receipt: T) {
        if self.send.try_send(receipt).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

fn publish_loop<T: Serialize>(
    name: &str,
    receive: Receiver<T>,
    mut publisher: Publisher,
    valid: fn(&T) -> bool,
    dropped: &AtomicU64,
) {
    let mut errors = 0u64;
    let mut said = (0u64, 0u64);
    loop {
        match receive.recv_timeout(Duration::from_secs(1)) {
            Ok(receipt) if valid(&receipt) => {
                if publisher
                    .publish_json(lamp_bus::monotonic_us(), &receipt)
                    .is_err()
                {
                    errors = errors.saturating_add(1);
                }
            }
            Ok(_) => errors = errors.saturating_add(1),
            Err(RecvTimeoutError::Timeout) => {
                let _ = publisher.alive();
                let now = (dropped.load(Ordering::Relaxed), errors);
                if now != said {
                    said = now;
                    eprintln!(
                        "{name}: {} dropped (queue full), {} not published",
                        now.0, now.1
                    );
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A queue nobody reads (a stalled bus) or whose worker is gone never
    /// holds the caller: the receipts past [`QUEUE`] are dropped, counted.
    #[test]
    fn a_stalled_or_gone_worker_never_blocks_a_call() {
        let (send, receive) = mpsc::sync_channel(QUEUE);
        let receipts = Receipts::unstarted(send);
        let began = Instant::now();
        for n in 0..QUEUE + 10 {
            receipts.tell(n);
        }
        assert_eq!(receipts.dropped(), 10);
        drop(receive);
        receipts.tell(0);
        assert_eq!(receipts.dropped(), 11);
        assert!(began.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn the_worker_publishes_each_valid_receipt() {
        let root = std::env::temp_dir().join(format!("receipts-{}", std::process::id()));
        let bus = lamp_bus::Bus::new(&root).unwrap();
        let mut seen = bus.subscribe("test/receipts", "check").unwrap();
        let publisher = bus
            .publisher("test/receipts", lamp_bus::Kind::Event, "test")
            .unwrap();
        let receipts = Receipts::start("test-receipts", publisher, |n: &u32| *n > 0).unwrap();
        receipts.tell(0);
        receipts.tell(7);
        let message = seen.recv(Duration::from_secs(2)).unwrap().unwrap();
        assert_eq!(message.json().unwrap(), serde_json::json!(7));
        drop(receipts);
        drop(seen);
        std::fs::remove_dir_all(root).unwrap();
    }
}
