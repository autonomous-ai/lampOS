//! The ROS-style door's writer: what waits for one client, written to it in
//! order, and the three limits that keep a client that doesn't read from
//! holding anything up (adapted from the kit's `bridge/src/client.rs`, the
//! writer and its budget, with what the kit lacks added).
//!
//! * **The budget** ([`Budget`]): the bytes of a client's topic messages and
//!   call replies that may wait for it, [`MOST_QUEUED_BYTES`]; past them a
//!   message is dropped (and the client told once), a reply becomes a
//!   failure. A client that stops reading costs the lamp at most that.
//! * **A write timeout**: one message the socket does not take within
//!   [`Limits::write_timeout`] ends the connection ([`Ended::WriteTimedOut`]);
//!   the kit waits for it without end.
//! * **An idle timeout**: a client that has sent nothing (not even a pong to
//!   the ping) for [`Limits::idle_timeout`] is gone ([`Ended::Idle`]).
//! * **A cap per pairing** ([`Seats`]): [`MOST_PER_PAIRING`] connections at
//!   once for one pairing, the door's own `PER_PEER_MAX` (one number, so a change
//!   to the door's follows); the next is refused.
//!
//! The writer is generic over its sink, so the tests need no socket.
use futures_util::{Sink, SinkExt};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{
    Notify, OwnedSemaphorePermit,
    mpsc::{self, error::TrySendError},
};
use tokio_tungstenite::tungstenite::Message;

/// Messages waiting to be written to the client.
pub const QUEUED: usize = 1024;
/// The bytes of its topics' messages and its calls' replies that may wait
/// to be written to one client; past them a message is dropped and a call
/// fails, never waited for.
pub const MOST_QUEUED_BYTES: usize = 8 * 1024 * 1024;
/// A ping this often, so a client that went away without a word is found.
pub const PING_EVERY: Duration = Duration::from_secs(20);
/// How long one message may take to be written before the client is let go.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a client may say nothing at all (a pong to the ping counts, so
/// a client that is merely listening is not idle) before it is let go: six
/// pings, 2 minutes (docs/ros-door.md, Limits).
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(120);
/// Connections of one pairing at once; the next is refused. The door's own
/// per-peer number ([`crate::server::PER_PEER_MAX`]), not a second one.
pub const MOST_PER_PAIRING: usize = crate::server::PER_PEER_MAX;

/// The timings of one writer; [`Limits::default`] is the door's, the tests
/// shorten them.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub ping_every: Duration,
    pub write_timeout: Duration,
    pub idle_timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            ping_every: PING_EVERY,
            write_timeout: WRITE_TIMEOUT,
            idle_timeout: IDLE_TIMEOUT,
        }
    }
}

/// A message for the client, the bytes of its budget it holds (none for the
/// protocol's own), and for a call's reply the call's place, let go once it
/// is written.
pub struct Out {
    pub message: Message,
    pub bytes: usize,
    pub call: Option<OwnedSemaphorePermit>,
}

impl Out {
    /// One of the protocol's own: outside the budget, no call's.
    pub fn protocol(message: Message) -> Self {
        Self {
            message,
            bytes: 0,
            call: None,
        }
    }
}

/// The client is gone: nothing reads its queue any more.
#[derive(Debug, PartialEq, Eq)]
pub struct Gone;

/// What one client's topics' messages and calls' replies may take while
/// they wait for it.
#[derive(Default)]
pub struct Budget {
    pub queued: AtomicUsize,
    pub dropped: AtomicU64,
    /// Told it once: the warning is never set again.
    told: AtomicBool,
    /// The warning waits for the writer, which sends it as soon as the
    /// socket takes it, ahead of what waits in the queue: a full queue
    /// never loses it.
    warning: AtomicBool,
    /// Wakes the writer for it.
    wake: Notify,
}

impl Budget {
    /// Room for `bytes` more: taken, or none.
    pub fn take(&self, bytes: usize) -> bool {
        let mut now = self.queued.load(Ordering::Acquire);
        loop {
            if now + bytes > MOST_QUEUED_BYTES {
                return false;
            }
            match self.queued.compare_exchange_weak(
                now,
                now + bytes,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return true,
                Err(seen) => now = seen,
            }
        }
    }

    pub fn give(&self, bytes: usize) {
        self.queued.fetch_sub(bytes, Ordering::AcqRel);
    }

    /// `message` offered to the client, never waited for: whether it went
    /// (false: no room, it is dropped and counted, and the client told so
    /// once).
    pub fn offer(&self, out: &mpsc::Sender<Out>, message: Message) -> Result<bool, Gone> {
        let bytes = message.len();
        if self.take(bytes) {
            let next = Out {
                message,
                bytes,
                call: None,
            };
            match out.try_send(next) {
                Ok(()) => return Ok(true),
                Err(TrySendError::Closed(_)) => {
                    self.give(bytes);
                    return Err(Gone);
                }
                Err(TrySendError::Full(_)) => self.give(bytes),
            }
        } else if out.is_closed() {
            return Err(Gone);
        }
        self.dropped.fetch_add(1, Ordering::Relaxed);
        if !self.told.swap(true, Ordering::AcqRel) {
            self.warning.store(true, Ordering::Release);
            self.wake.notify_one();
        }
        Ok(false)
    }

    /// A call's reply to the client, counted against the budget as a
    /// topic's messages are and holding the call's place until it is
    /// written, so a client that doesn't read can't have replies pile up
    /// for it. One past the budget is not queued: `failure` goes in its
    /// place (outside the budget, still holding the place).
    pub async fn reply(
        &self,
        out: &mpsc::Sender<Out>,
        call: OwnedSemaphorePermit,
        answer: Message,
        failure: Message,
    ) -> Result<(), Gone> {
        let bytes = answer.len();
        let next = if self.take(bytes) {
            Out {
                message: answer,
                bytes,
                call: Some(call),
            }
        } else {
            Out {
                message: failure,
                bytes: 0,
                call: Some(call),
            }
        };
        match out.send(next).await {
            Ok(()) => Ok(()),
            Err(unsent) => {
                self.give(unsent.0.bytes);
                Err(Gone)
            }
        }
    }
}

/// When the client last said anything: the reader touches it for every
/// frame (a pong included), the writer reads it at each ping.
pub struct Heard {
    since: Instant,
    last_ms: AtomicU64,
}

impl Default for Heard {
    fn default() -> Self {
        Self {
            since: Instant::now(),
            last_ms: AtomicU64::new(0),
        }
    }
}

impl Heard {
    pub fn touch(&self) {
        let ms = u64::try_from(self.since.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.last_ms.store(ms, Ordering::Release);
    }

    /// How long since the client was last heard (since the connection
    /// began, if it never said anything).
    pub fn quiet_for(&self) -> Duration {
        let last = Duration::from_millis(self.last_ms.load(Ordering::Acquire));
        self.since.elapsed().saturating_sub(last)
    }
}

/// Why the writer ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    /// Every sender was dropped: the connection is closing, and what waited
    /// was written first.
    Closed,
    /// The socket refused a message.
    SinkFailed,
    /// The socket did not take a message within [`Limits::write_timeout`].
    WriteTimedOut,
    /// The client said nothing for [`Limits::idle_timeout`].
    Idle,
}

/// One message to the sink, within the write timeout.
async fn put<K>(sink: &mut K, message: Message, limit: Duration) -> Result<(), Ended>
where
    K: Sink<Message> + Unpin,
{
    match tokio::time::timeout(limit, sink.send(message)).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_)) => Err(Ended::SinkFailed),
        Err(_) => Err(Ended::WriteTimedOut),
    }
}

/// What waits for the client written to it in order, with a ping every
/// [`Limits::ping_every`] and `warning` (that its messages are dropped) as
/// soon as the socket takes it; each message's bytes given back to the
/// budget, and a call's place let go, once it is written or has failed. A
/// message the socket will not take within the write timeout, or a client
/// quiet past the idle timeout, ends it: the queue is then closed, so every
/// offer after it is [`Gone`].
pub async fn write<K>(
    mut sink: K,
    mut queue: mpsc::Receiver<Out>,
    budget: Arc<Budget>,
    warning: Message,
    heard: Arc<Heard>,
    limits: Limits,
) -> Ended
where
    K: Sink<Message> + Unpin,
{
    let mut ping = tokio::time::interval(limits.ping_every);
    ping.tick().await;
    let ended = loop {
        if budget.warning.swap(false, Ordering::AcqRel)
            && let Err(ended) = put(&mut sink, warning.clone(), limits.write_timeout).await
        {
            break ended;
        }
        let next = tokio::select! {
            next = queue.recv() => match next {
                Some(next) => next,
                None => break Ended::Closed,
            },
            _ = ping.tick() => {
                if heard.quiet_for() >= limits.idle_timeout {
                    break Ended::Idle;
                }
                Out::protocol(Message::Ping(Default::default()))
            }
            () = budget.wake.notified() => continue,
        };
        let Out {
            message,
            bytes,
            call,
        } = next;
        let written = put(&mut sink, message, limits.write_timeout).await;
        budget.give(bytes);
        drop(call);
        if let Err(ended) = written {
            break ended;
        }
    };
    // Close the queue first: what the writer will not write is given back,
    // and the offers behind it learn the client is gone.
    queue.close();
    while let Ok(unsent) = queue.try_recv() {
        budget.give(unsent.bytes);
    }
    if ended == Ended::Closed {
        let _ = tokio::time::timeout(limits.write_timeout, sink.close()).await;
    }
    ended
}

/// The connections each pairing holds right now.
#[derive(Default)]
pub struct Seats {
    held: Mutex<HashMap<String, usize>>,
}

/// One connection's place under its pairing's cap, let go when dropped.
pub struct Seat {
    seats: Arc<Seats>,
    pairing: String,
}

impl Seats {
    /// A place for one more connection of `pairing`, or none: it already
    /// holds [`MOST_PER_PAIRING`].
    pub fn take(self: &Arc<Self>, pairing: &str) -> Option<Seat> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let count = held.entry(pairing.to_string()).or_insert(0);
        if *count >= MOST_PER_PAIRING {
            return None;
        }
        *count += 1;
        Some(Seat {
            seats: self.clone(),
            pairing: pairing.to_string(),
        })
    }

    /// How many connections `pairing` holds.
    pub fn held_by(&self, pairing: &str) -> usize {
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.get(pairing).copied().unwrap_or(0)
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut held = self
            .seats
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = held.get_mut(&self.pairing) {
            *count -= 1;
            if *count == 0 {
                held.remove(&self.pairing);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::Semaphore;

    /// A message of `bytes` bytes.
    fn blob(bytes: usize) -> Message {
        Message::binary(vec![b'x'; bytes])
    }

    /// A topic's data message with a payload of `payload` bytes: the 13 bytes
    /// of its header (opcode, subscription, time) count against the budget too.
    fn data(payload: usize) -> Message {
        blob(payload + 13)
    }

    fn warning() -> Message {
        Message::text("dropping")
    }

    fn is_warning(message: &Message) -> bool {
        matches!(message, Message::Text(text) if text.as_str() == "dropping")
    }

    /// Short timings for the tests.
    fn quick() -> Limits {
        Limits {
            ping_every: Duration::from_millis(20),
            write_timeout: Duration::from_millis(100),
            idle_timeout: Duration::from_secs(60),
        }
    }

    /// A sink standing for the client's socket: each message written goes
    /// to `seen`.
    fn socket(
        seen: mpsc::UnboundedSender<Message>,
    ) -> std::pin::Pin<Box<impl Sink<Message, Error = std::convert::Infallible>>> {
        Box::pin(futures_util::sink::unfold(
            seen,
            |seen, message| async move {
                let _ = seen.send(message);
                Ok::<_, std::convert::Infallible>(seen)
            },
        ))
    }

    /// A socket that takes nothing, ever: a client that stopped reading.
    fn stalled() -> std::pin::Pin<Box<impl Sink<Message, Error = std::convert::Infallible>>> {
        Box::pin(futures_util::sink::unfold((), |(), _message| async move {
            std::future::pending::<()>().await;
            Ok::<_, std::convert::Infallible>(())
        }))
    }

    /// What a client that never reads has waiting.
    fn waiting(queue: &mut mpsc::Receiver<Out>) -> (Vec<Out>, usize) {
        let (mut data, mut status) = (Vec::new(), 0);
        while let Ok(next) = queue.try_recv() {
            if next.bytes > 0 {
                data.push(next);
            } else {
                status += 1;
            }
        }
        (data, status)
    }

    #[test]
    fn a_budget_holds_no_more_than_it_has() {
        let budget = Budget::default();
        assert!(budget.take(MOST_QUEUED_BYTES - 10));
        assert!(!budget.take(11));
        assert!(budget.take(10));
        budget.give(MOST_QUEUED_BYTES);
        assert_eq!(budget.queued.load(Ordering::Acquire), 0);
    }

    #[test]
    fn a_client_that_never_reads_holds_its_budget_and_no_more() {
        let (out, mut queue) = mpsc::channel(QUEUED);
        let budget = Budget::default();
        // 40 messages of 1 MiB: never waited for.
        for _ in 0..40 {
            budget.offer(&out, data(1024 * 1024)).unwrap();
        }
        let queued = budget.queued.load(Ordering::Acquire);
        assert!(queued <= MOST_QUEUED_BYTES, "{queued}");
        let (data, status) = waiting(&mut queue);
        assert_eq!(data.iter().map(|next| next.bytes).sum::<usize>(), queued);
        assert_eq!(
            data.len(),
            7,
            "8 MiB holds 7 messages of 1 MiB and their headers"
        );
        assert_eq!(budget.dropped.load(Ordering::Relaxed), 33);
        // Told once, by the writer, ahead of what waits.
        assert_eq!(status, 0);
        assert!(budget.warning.load(Ordering::Acquire));
    }

    /// The reviewers' probe of the kit (#9431): 20 calls answered with a
    /// 512 KiB value to a client that never reads. The replies wait within
    /// its 8 MiB, the rest of the calls fail saying why, and each holds its
    /// call's place until written: only 16 are taken.
    #[tokio::test]
    async fn replies_wait_within_the_budget_and_hold_their_places_until_written() {
        const CALLS_AT_ONCE: usize = 16;
        let (out, mut queue) = mpsc::channel(QUEUED);
        let budget = Arc::new(Budget::default());
        let calls = Arc::new(Semaphore::new(CALLS_AT_ONCE));
        let (mut taken, mut refused) = (0, 0);
        for _ in 0..20 {
            let Ok(place) = calls.clone().try_acquire_owned() else {
                refused += 1;
                continue;
            };
            budget
                .reply(&out, place, blob(512 * 1024), Message::text("not reading"))
                .await
                .unwrap();
            taken += 1;
        }
        assert_eq!((taken, refused), (CALLS_AT_ONCE, 20 - CALLS_AT_ONCE));
        assert_eq!(
            calls.available_permits(),
            0,
            "each place held until written"
        );
        let mut held = Vec::new();
        while let Ok(next) = queue.try_recv() {
            held.push(next);
        }
        let queued = budget.queued.load(Ordering::Acquire);
        assert_eq!(held.iter().map(|next| next.bytes).sum::<usize>(), queued);
        assert!(queued <= MOST_QUEUED_BYTES, "{queued}");
        let answered = held.iter().filter(|next| next.bytes > 0).count();
        assert_eq!(answered, MOST_QUEUED_BYTES / (512 * 1024));
        // The rest fail, saying why; none disappears.
        assert_eq!(held.len(), CALLS_AT_ONCE);
        for next in held.iter().filter(|next| next.bytes == 0) {
            assert!(matches!(&next.message, Message::Text(text) if text.as_str() == "not reading"));
        }
        // Written, each gives its bytes and its place back.
        let (seen, mut written) = mpsc::unbounded_channel();
        for next in held {
            out.send(next).await.unwrap();
        }
        drop(out);
        let ended = write(
            socket(seen),
            queue,
            budget.clone(),
            warning(),
            Arc::default(),
            quick(),
        )
        .await;
        assert_eq!(ended, Ended::Closed);
        let mut count = 0;
        while written.try_recv().is_ok() {
            count += 1;
        }
        assert_eq!(count, CALLS_AT_ONCE);
        assert_eq!(budget.queued.load(Ordering::Acquire), 0);
        assert_eq!(calls.available_permits(), CALLS_AT_ONCE);
    }

    /// The warning that a client's messages are dropped is never lost to a
    /// full queue: it waits in its own place and is the first thing written
    /// once the socket takes it, and only once.
    #[tokio::test]
    async fn the_warning_waits_for_room_and_is_said_once() {
        let (out, queue) = mpsc::channel(1);
        let budget = Arc::new(Budget::default());
        assert!(budget.offer(&out, blob(10)).unwrap());
        // The queue is full: this one and the next are dropped.
        assert!(!budget.offer(&out, blob(10)).unwrap());
        assert!(!budget.offer(&out, blob(10)).unwrap());
        assert_eq!(budget.dropped.load(Ordering::Relaxed), 2);
        let (seen, mut written) = mpsc::unbounded_channel();
        let writer = tokio::spawn(write(
            socket(seen),
            queue,
            budget.clone(),
            warning(),
            Arc::default(),
            quick(),
        ));
        let first = tokio::time::timeout(Duration::from_secs(2), written.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(is_warning(&first), "{first:?}");
        // Room again, then full and dropping again: no second warning.
        let second = tokio::time::timeout(Duration::from_secs(2), written.recv())
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(second, Message::Binary(_)));
        for _ in 4..40 {
            let _ = budget.offer(&out, blob(10));
        }
        drop(out);
        assert_eq!(writer.await.unwrap(), Ended::Closed);
        while let Ok(message) = written.try_recv() {
            assert!(!is_warning(&message), "told twice");
        }
    }

    /// A client that stops reading costs the lamp its 8 MiB and no more,
    /// and is dropped once one write has waited the write timeout: the
    /// kit waited for it without end.
    #[tokio::test]
    async fn a_client_that_stops_reading_is_dropped_within_its_budget() {
        let (out, queue) = mpsc::channel(QUEUED);
        let budget = Arc::new(Budget::default());
        let writer = tokio::spawn(write(
            stalled(),
            queue,
            budget.clone(),
            warning(),
            Arc::default(),
            quick(),
        ));
        // 40 messages of 1 MiB, as fast as they come.
        let mut went = 0;
        for _ in 0..40 {
            if budget.offer(&out, data(1024 * 1024)).unwrap() {
                went += 1;
            }
        }
        assert_eq!(went, 7, "no more than 8 MiB wait for it");
        assert!(budget.queued.load(Ordering::Acquire) <= MOST_QUEUED_BYTES);
        assert!(budget.dropped.load(Ordering::Relaxed) >= 33);
        // The stalled write times out, the writer ends, the offers learn it.
        let ended = tokio::time::timeout(Duration::from_secs(2), writer)
            .await
            .expect("the writer ended within the write timeout and some")
            .unwrap();
        assert_eq!(ended, Ended::WriteTimedOut);
        assert_eq!(budget.offer(&out, blob(10)), Err(Gone));
        assert_eq!(
            budget.queued.load(Ordering::Acquire),
            0,
            "what it will not write is given back"
        );
    }

    #[tokio::test]
    async fn a_stalled_write_times_out_at_the_write_timeout() {
        let (out, queue) = mpsc::channel(QUEUED);
        let budget = Arc::new(Budget::default());
        out.send(Out::protocol(blob(10))).await.unwrap();
        let begun = Instant::now();
        let ended = write(stalled(), queue, budget, warning(), Arc::default(), quick()).await;
        assert_eq!(ended, Ended::WriteTimedOut);
        let took = begun.elapsed();
        assert!(
            took >= Duration::from_millis(100) && took < Duration::from_secs(1),
            "{took:?}"
        );
    }

    #[tokio::test]
    async fn a_client_that_says_nothing_is_dropped_idle_and_one_that_answers_is_not() {
        let limits = Limits {
            ping_every: Duration::from_millis(20),
            write_timeout: Duration::from_millis(100),
            idle_timeout: Duration::from_millis(150),
        };
        // Quiet: dropped after the idle timeout (checked at each ping).
        let (_out, queue) = mpsc::channel(QUEUED);
        let (seen, mut written) = mpsc::unbounded_channel();
        let ended = tokio::time::timeout(
            Duration::from_secs(2),
            write(
                socket(seen),
                queue,
                Arc::default(),
                warning(),
                Arc::default(),
                limits,
            ),
        )
        .await
        .unwrap();
        assert_eq!(ended, Ended::Idle);
        assert!(
            matches!(written.try_recv(), Ok(Message::Ping(_))),
            "it was pinged before it was let go"
        );
        // Answering (the reader touches for every frame, a pong too): kept.
        let (out, queue) = mpsc::channel(QUEUED);
        let heard = Arc::new(Heard::default());
        let (seen, _written) = mpsc::unbounded_channel();
        let writer = tokio::spawn(write(
            socket(seen),
            queue,
            Arc::default(),
            warning(),
            heard.clone(),
            limits,
        ));
        for _ in 0..20 {
            heard.touch();
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(!writer.is_finished(), "a client that answers is not idle");
        drop(out);
        assert_eq!(writer.await.unwrap(), Ended::Closed);
    }

    #[tokio::test]
    async fn the_writer_pings_every_ping_interval() {
        let (out, queue) = mpsc::channel(QUEUED);
        let (seen, mut written) = mpsc::unbounded_channel();
        let heard = Arc::new(Heard::default());
        let writer = tokio::spawn(write(
            socket(seen),
            queue,
            Arc::default(),
            warning(),
            heard.clone(),
            quick(),
        ));
        for _ in 0..2 {
            heard.touch();
            let message = tokio::time::timeout(Duration::from_secs(2), written.recv())
                .await
                .unwrap()
                .unwrap();
            assert!(matches!(message, Message::Ping(_)), "{message:?}");
        }
        drop(out);
        assert_eq!(writer.await.unwrap(), Ended::Closed);
    }

    #[test]
    fn one_more_than_the_cap_of_one_pairing_is_refused() {
        let seats = Arc::new(Seats::default());
        let held: Vec<_> = (0..MOST_PER_PAIRING)
            .map(|_| seats.take("pairing-a").expect("a place"))
            .collect();
        assert_eq!(MOST_PER_PAIRING, crate::server::PER_PEER_MAX);
        assert!(
            seats.take("pairing-a").is_none(),
            "one past the cap is refused"
        );
        assert_eq!(seats.held_by("pairing-a"), MOST_PER_PAIRING);
        // Another pairing is not held back by it.
        assert!(seats.take("pairing-b").is_some());
        // One goes, one place is free again.
        drop(held);
        assert_eq!(seats.held_by("pairing-a"), 0);
        let again: Vec<_> = (0..MOST_PER_PAIRING)
            .map(|_| seats.take("pairing-a").expect("a place"))
            .collect();
        assert!(seats.take("pairing-a").is_none());
        drop(again);
    }
}
