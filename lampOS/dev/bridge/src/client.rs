//! One client's connection: the protocol's text and binary messages, its
//! subscriptions, the channels it publishes on and its service calls. A
//! slow client loses its own messages, never anyone else's, and holds
//! nothing up: its topics' messages wait for it up to [`MOST_QUEUED_BYTES`]
//! and past that are dropped, each `latest` topic's newest kept back for it
//! until there is room, and it is told once.
use crate::{
    Shared,
    channels::{Channel, Source},
    feeds::{self, Feed, Frame},
    services::{self, Service},
    wire::{self, Binary, ClientChannel, ClientOp},
};
use futures_util::{SinkExt, StreamExt};
use lamp_bus::{Kind, Publisher};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::{
        Semaphore, broadcast,
        mpsc::{self, error::TrySendError},
    },
    task::{AbortHandle, JoinSet},
};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

/// Messages waiting to be written to the client.
const QUEUED: usize = 1024;
/// The bytes of its topics' messages that may wait to be written to one
/// client; past them its messages are dropped, never waited for.
pub const MOST_QUEUED_BYTES: usize = 8 * 1024 * 1024;
/// How soon a `latest` topic's newest message, kept back for a client with
/// no room, is offered again.
const OFFER_AGAIN: Duration = Duration::from_millis(50);
/// Service calls under way at once for one client; one more is refused.
const CALLS_AT_ONCE: usize = 16;
/// Subscriptions one client may hold at once: every topic, as Mirror
/// subscribes (about 141 a lamp may have), and the bridge's own; the topics
/// behind them are shared, one bus subscriber each, and this leaves some of
/// the [`feeds::MOST_FEEDS`] for the other clients' topics.
const MOST_SUBSCRIPTIONS: usize = 192;
/// Channels one client may publish on at once.
const MOST_PUBLISHING: usize = 128;
/// What a client is told, once, when its messages start to be dropped.
const DROPPING: &str = "this client reads more slowly than its topics come: their messages are dropped while 8 MiB wait for it, each latest topic's newest kept back for it";

/// A message for the client, and the bytes of its budget it holds (none for
/// the protocol's own).
struct Out {
    message: Message,
    bytes: usize,
}

/// What one client's topics' messages may take while they wait for it.
#[derive(Default)]
struct Budget {
    queued: AtomicUsize,
    dropped: AtomicU64,
    told: AtomicBool,
}

impl Budget {
    /// Room for `bytes` more: taken, or none.
    fn take(&self, bytes: usize) -> bool {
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

    fn give(&self, bytes: usize) {
        self.queued.fetch_sub(bytes, Ordering::AcqRel);
    }
}

/// The client is gone.
struct Gone;

/// `frame` offered to the client on subscription `id`, never waited for:
/// whether it went (false: no room, it is dropped and counted, and the
/// client told so once).
fn offer(out: &mpsc::Sender<Out>, budget: &Budget, id: u32, frame: &Frame) -> Result<bool, Gone> {
    let message = data(id, frame);
    let bytes = message.len();
    if budget.take(bytes) {
        match out.try_send(Out { message, bytes }) {
            Ok(()) => return Ok(true),
            Err(TrySendError::Closed(_)) => {
                budget.give(bytes);
                return Err(Gone);
            }
            Err(TrySendError::Full(_)) => budget.give(bytes),
        }
    }
    budget.dropped.fetch_add(1, Ordering::Relaxed);
    if !budget.told.swap(true, Ordering::AcqRel) {
        let _ = out.try_send(Out {
            message: Message::text(wire::status(wire::WARNING, DROPPING).to_string()),
            bytes: 0,
        });
    }
    Ok(false)
}
/// A ping this often, so a client that went away without a word is found.
const PING_EVERY: Duration = Duration::from_secs(20);
/// At most one warning this often about what a client sent wrong.
const WARN_EVERY: Duration = Duration::from_secs(2);
/// How long the last messages may take to be written once the client goes.
const DRAIN_WITHIN: Duration = Duration::from_secs(2);

pub async fn run<S>(socket: WebSocketStream<S>, shared: Arc<Shared>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sink, mut stream) = socket.split();
    let (out, mut queue) = mpsc::channel::<Out>(QUEUED);
    let budget = Arc::new(Budget::default());
    let mut writer = {
        let budget = budget.clone();
        tokio::spawn(async move {
            let mut ping = tokio::time::interval(PING_EVERY);
            ping.tick().await;
            loop {
                let next = tokio::select! {
                    next = queue.recv() => match next {
                        Some(next) => next,
                        None => break,
                    },
                    _ = ping.tick() => Out { message: Message::Ping(Default::default()), bytes: 0 },
                };
                let written = sink.send(next.message).await;
                budget.give(next.bytes);
                if written.is_err() {
                    break;
                }
            }
            let _ = sink.close().await;
        })
    };
    let mut client = Client {
        shared: shared.clone(),
        out: out.clone(),
        budget,
        tasks: JoinSet::new(),
        subscriptions: HashMap::new(),
        advertised: BTreeSet::new(),
        publishing: HashMap::new(),
        calls: Arc::new(Semaphore::new(CALLS_AT_ONCE)),
        warned: None,
    };
    // Watched before the first telling, so no change falls between.
    let mut changed = shared.changed.subscribe();
    client.hello().await;
    loop {
        tokio::select! {
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Text(text))) => client.text(text.as_str()).await,
                Some(Ok(Message::Binary(data))) => client.binary(&data).await,
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            seen = changed.changed() => {
                if seen.is_err() {
                    break;
                }
                client.catch_up().await;
            },
            () = out.closed() => break,
        }
        client.reap();
    }
    client.end();
    drop(client);
    drop(out);
    if tokio::time::timeout(DRAIN_WITHIN, &mut writer)
        .await
        .is_err()
    {
        writer.abort();
    }
}

struct Client {
    shared: Arc<Shared>,
    out: mpsc::Sender<Out>,
    budget: Arc<Budget>,
    /// Its subscriptions' and calls' tasks: all end with the connection.
    tasks: JoinSet<()>,
    /// Each subscription, by the client's id: its channel and its task.
    subscriptions: HashMap<u32, (u32, AbortHandle)>,
    /// The channels this client has been told of.
    advertised: BTreeSet<u32>,
    /// The channels it advertised, by its id: each a bus publisher.
    publishing: HashMap<u32, Publisher>,
    calls: Arc<Semaphore>,
    warned: Option<Instant>,
}

impl Client {
    async fn send(&mut self, value: &Value) {
        let _ = self
            .out
            .send(Out {
                message: Message::text(value.to_string()),
                bytes: 0,
            })
            .await;
    }

    async fn status(&mut self, level: u8, message: &str) {
        self.send(&wire::status(level, message)).await;
    }

    /// A warning about what the client sent, at most one in [`WARN_EVERY`]:
    /// one sent with every bad message would be a flood of its own.
    async fn warn(&mut self, message: &str) {
        if self.warned.is_none_or(|at| at.elapsed() >= WARN_EVERY) {
            self.warned = Some(Instant::now());
            self.status(wire::WARNING, message).await;
        }
    }

    /// `serverInfo`, every channel and every service.
    async fn hello(&mut self) {
        let root = self.shared.config.bus.root().display().to_string();
        let info = wire::server_info(&self.shared.session, &root);
        self.send(&info).await;
        self.catch_up().await;
        let services: Vec<wire::OfferedService<'_>> = Service::ALL
            .iter()
            .map(|service| wire::OfferedService {
                id: service.id(),
                name: service.name(),
            })
            .collect();
        let offered = wire::advertise_services(&services);
        self.send(&offered).await;
    }

    /// Tell the client the channels that came and went since it was last
    /// told. A subscription to a channel that went ends with it.
    async fn catch_up(&mut self) {
        let now: Vec<Arc<Channel>> = self.shared.channels().all();
        let ids: BTreeSet<u32> = now.iter().map(|channel| channel.id).collect();
        let gone: Vec<u32> = self.advertised.difference(&ids).copied().collect();
        if !gone.is_empty() {
            self.subscriptions.retain(|_, (channel, task)| {
                let ended = gone.contains(channel);
                if ended {
                    task.abort();
                }
                !ended
            });
            for id in &gone {
                self.advertised.remove(id);
            }
            self.send(&wire::unadvertise(&gone)).await;
        }
        let new: Vec<&Arc<Channel>> = now
            .iter()
            .filter(|channel| !self.advertised.contains(&channel.id))
            .collect();
        if !new.is_empty() {
            let told: Vec<wire::Advertised<'_>> = new
                .iter()
                .map(|channel| wire::Advertised {
                    id: channel.id,
                    topic: &channel.topic,
                    schema_name: &channel.schema_name,
                    schema: channel.schema,
                    kind: channel.kind,
                })
                .collect();
            let message = wire::advertise(&told);
            self.advertised.extend(new.iter().map(|channel| channel.id));
            self.send(&message).await;
        }
    }

    async fn text(&mut self, text: &str) {
        match wire::client_op(text) {
            Ok(ClientOp::Subscribe(subscriptions)) => {
                for (id, channel) in subscriptions {
                    self.subscribe(id, channel).await;
                }
            }
            Ok(ClientOp::Unsubscribe(ids)) => {
                for id in ids {
                    if let Some((_, task)) = self.subscriptions.remove(&id) {
                        task.abort();
                    }
                }
            }
            Ok(ClientOp::Advertise(channels)) => {
                for channel in channels {
                    self.advertise(channel).await;
                }
            }
            Ok(ClientOp::Unadvertise(ids)) => {
                for id in ids {
                    self.publishing.remove(&id);
                }
            }
            Ok(ClientOp::Other(op)) => {
                self.status(wire::WARNING, &format!("lamp-bridge does not serve {op}"))
                    .await;
            }
            Err(why) => self.status(wire::ERROR, &why).await,
        }
    }

    /// A subscription: the topic's kept value first, then each message.
    async fn subscribe(&mut self, id: u32, channel: u32) {
        if self.subscriptions.contains_key(&id) {
            self.status(wire::ERROR, &format!("subscription {id} is in use already"))
                .await;
            return;
        }
        if self.subscriptions.len() >= MOST_SUBSCRIPTIONS {
            let why = format!("{MOST_SUBSCRIPTIONS} subscriptions are held already, the most");
            self.status(wire::ERROR, &why).await;
            return;
        }
        let Some(channel) = self.shared.channels().get(channel) else {
            self.status(wire::ERROR, &format!("there is no channel {channel}"))
                .await;
            return;
        };
        let held = match channel.source {
            Source::Bus => self
                .shared
                .feeds
                .topic(&self.shared.config.bus, &channel.topic)
                .map(Some),
            Source::Camera => self.shared.feeds.camera(self.shared.camera()).map(Some),
            Source::Made(_) | Source::AppLog => Ok(None),
        };
        let feed = match held {
            Ok(feed) => feed,
            Err(error) => {
                self.status(wire::ERROR, &format!("{}: {error}", channel.topic))
                    .await;
                return;
            }
        };
        // The kept value and every later one, joined under the feed's lock:
        // nothing falls between, nothing comes twice (`Feed::join`).
        let (receiver, kept) = match (&feed, channel.source) {
            (Some(feed), _) => feed.join(&self.shared.config.bus.now()),
            (None, Source::Made(made)) => (made.sender().subscribe(), None),
            (None, Source::AppLog) => {
                let log = crate::apps::name_of_log(&channel.topic)
                    .and_then(|name| self.shared.apps.log(name));
                match log {
                    Some(receiver) => (receiver, None),
                    None => {
                        let why = format!("{}: the app is gone", channel.topic);
                        self.status(wire::ERROR, &why).await;
                        return;
                    }
                }
            }
            (None, _) => return,
        };
        // A kept value is only ever a `latest` message (`Told::tell`); and a
        // topic declared an event's keeps none, whatever an undeclared
        // publisher left in its file.
        let kept = kept.filter(|_| channel.kind != crate::channels::EVENT);
        let latest = channel.kind == crate::channels::LATEST;
        let task = self.tasks.spawn(forward(
            Subscription {
                id,
                latest,
                out: self.out.clone(),
                budget: self.budget.clone(),
            },
            feed,
            receiver,
            kept,
        ));
        self.subscriptions.insert(id, (channel.id, task));
    }

    /// A channel the client will publish on: a bus publisher named
    /// `bridge`, of kind `latest` where the topic is declared so.
    async fn advertise(&mut self, channel: ClientChannel) {
        if channel.encoding != wire::JSON {
            let why = format!(
                "channel {}: only json is taken, not {}",
                channel.id, channel.encoding
            );
            self.status(wire::ERROR, &why).await;
            return;
        }
        if self.publishing.contains_key(&channel.id) {
            let why = format!("channel {} is advertised already", channel.id);
            self.status(wire::ERROR, &why).await;
            return;
        }
        if self.publishing.len() >= MOST_PUBLISHING {
            let why = format!("{MOST_PUBLISHING} channels are advertised already, the most");
            self.status(wire::ERROR, &why).await;
            return;
        }
        // The eyes' own: what it names is a file the bridge reads and sends.
        if channel.topic == lamp_msgs::ImageRef::TOPIC {
            let why = format!(
                "{} is the eyes' own topic: no client publishes on it",
                channel.topic
            );
            self.status(wire::ERROR, &why).await;
            return;
        }
        let bus = &self.shared.config.bus;
        let kind = match bus.declaration(&channel.topic) {
            Ok(Some(declared)) if declared.kind == Kind::Latest => Kind::Latest,
            _ => Kind::Event,
        };
        match bus.publisher(&channel.topic, kind, feeds::NAME) {
            Ok(mut publisher) => {
                publisher.stamp_monotonic_clock();
                self.publishing.insert(channel.id, publisher);
            }
            Err(error) => {
                let why = format!("{}: {error}", channel.topic);
                self.status(wire::ERROR, &why).await;
            }
        }
    }

    async fn binary(&mut self, data: &[u8]) {
        match wire::binary(data) {
            Ok(Binary::Publish { channel, payload }) => self.publish(channel, payload).await,
            Ok(Binary::Call {
                service,
                call,
                encoding,
                payload,
            }) => self.call(service, call, encoding, payload).await,
            Err(why) => self.warn(&why).await,
        }
    }

    /// One message on a channel the client advertised, published on the bus.
    async fn publish(&mut self, channel: u32, payload: &[u8]) {
        let fault = match self.publishing.get_mut(&channel) {
            None => Some(format!("channel {channel} was not advertised")),
            Some(publisher) => match serde_json::from_slice::<Value>(payload) {
                Err(_) => Some(format!("a message on {} is not JSON", publisher.topic())),
                Ok(value) => publisher
                    .publish_json(lamp_bus::monotonic_us(), &value)
                    .err()
                    .map(|error| format!("{}: {error}", publisher.topic())),
            },
        };
        if let Some(fault) = fault {
            self.warn(&fault).await;
        }
    }

    /// A service call, answered on its own task, so a slow one holds up
    /// nothing else. A request the bridge cannot take fails at once.
    async fn call(&mut self, service_id: u32, call_id: u32, encoding: &str, payload: &[u8]) {
        let fail = |why: &str| wire::service_call_failure(service_id, call_id, why);
        let Some(service) = Service::of_id(service_id) else {
            self.send(&fail("there is no such service")).await;
            return;
        };
        if encoding != wire::JSON {
            self.send(&fail("only json is taken")).await;
            return;
        }
        let request = if payload.iter().all(u8::is_ascii_whitespace) {
            Some(Map::new())
        } else {
            match serde_json::from_slice(payload) {
                Ok(Value::Object(request)) => Some(request),
                _ => None,
            }
        };
        let Some(request) = request else {
            self.send(&fail("the request is not a JSON object")).await;
            return;
        };
        let Ok(permit) = self.calls.clone().try_acquire_owned() else {
            let why = format!("{CALLS_AT_ONCE} calls are under way already");
            self.send(&fail(&why)).await;
            return;
        };
        let shared = self.shared.clone();
        let out = self.out.clone();
        self.tasks.spawn(async move {
            let _permit = permit;
            // The program's answer is the response; the bridge's own failure
            // to get one is a failed call.
            let answered = if service.is_app() {
                // An apps call runs to its end on a task of its own, its
                // caller there or gone: a redeploy cut part way would leave
                // the old version stopped and the new one not started.
                let (shared, name) = (shared.clone(), service.name());
                tokio::spawn(async move { crate::apps::Apps::call(&shared, name, request).await })
                    .await
                    .unwrap_or_else(|_| Err("the apps call ended unfinished".into()))
            } else {
                services::call(service, &shared.config.sockets, request).await
            };
            let told = match answered {
                Ok(answer) => Message::binary(wire::service_call_response(
                    service_id,
                    call_id,
                    answer.to_string().as_bytes(),
                )),
                Err(why) => {
                    Message::text(wire::service_call_failure(service_id, call_id, &why).to_string())
                }
            };
            let _ = out
                .send(Out {
                    message: told,
                    bytes: 0,
                })
                .await;
        });
    }

    /// Let go of finished tasks.
    fn reap(&mut self) {
        while self.tasks.try_join_next().is_some() {}
    }

    /// The connection has ended: every subscription, call and publisher
    /// with it.
    fn end(&mut self) {
        self.tasks.abort_all();
        self.subscriptions.clear();
        self.publishing.clear();
    }
}

/// One subscription, as its forwarder sends it.
struct Subscription {
    id: u32,
    /// The topic keeps its newest value: a message with no room waits, the
    /// newest replacing it, until there is room.
    latest: bool,
    out: mpsc::Sender<Out>,
    budget: Arc<Budget>,
}

/// One subscription's messages, the kept value first, to the client, never
/// waiting for it ([`offer`]).
async fn forward(
    sub: Subscription,
    feed: Option<Arc<Feed>>,
    mut receiver: broadcast::Receiver<Arc<Frame>>,
    kept: Option<Arc<Frame>>,
) {
    // Held while the subscription lasts: the last one let go stops the feed.
    let _feed = feed;
    let kept_key = kept.as_ref().and_then(|frame| frame.key.clone());
    // A `latest` topic's newest message with no room yet.
    let mut waiting = kept;
    loop {
        if let Some(frame) = waiting.take() {
            match offer(&sub.out, &sub.budget, sub.id, &frame) {
                Err(Gone) => return,
                Ok(true) => {}
                Ok(false) if sub.latest => waiting = Some(frame),
                Ok(false) => {}
            }
        }
        let received = if waiting.is_some() {
            tokio::select! {
                received = receiver.recv() => received,
                () = tokio::time::sleep(OFFER_AGAIN) => continue,
            }
        } else {
            receiver.recv().await
        };
        match received {
            Ok(frame) => {
                // Never the kept value again, nor one older than it.
                if !frame.is_after(kept_key.as_ref()) {
                    continue;
                }
                if sub.latest {
                    waiting = Some(frame);
                } else if let Err(Gone) = offer(&sub.out, &sub.budget, sub.id, &frame) {
                    return;
                }
            }
            // This client was too slow for some: on with the newest.
            Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

fn data(id: u32, frame: &Frame) -> Message {
    Message::binary(wire::message_data(id, frame.at_ns, &frame.payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of `bytes` bytes, numbered `n` (its time).
    fn frame(n: u64, bytes: usize) -> Arc<Frame> {
        Arc::new(Frame {
            at_ns: n,
            payload: vec![b'x'; bytes],
            key: None,
        })
    }

    /// What a client that never reads has waiting: its data messages' bytes
    /// and how many status messages.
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

    #[tokio::test]
    async fn a_client_that_never_reads_holds_its_budget_and_no_more() {
        let (out, mut queue) = mpsc::channel(QUEUED);
        let budget = Arc::new(Budget::default());
        let (sender, receiver) = broadcast::channel(64);
        let forwarder = tokio::spawn(forward(
            Subscription {
                id: 1,
                latest: false,
                out,
                budget: budget.clone(),
            },
            None,
            receiver,
            None,
        ));
        // 40 messages of 1 MiB: never waited for, so the forwarder keeps up.
        for n in 0..40 {
            sender.send(frame(n, 1024 * 1024)).unwrap();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!forwarder.is_finished());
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
        assert_eq!(status, 1, "told once");
        forwarder.abort();
    }

    #[tokio::test]
    async fn a_latest_topics_newest_waits_for_room_and_goes() {
        let (out, mut queue) = mpsc::channel(QUEUED);
        let budget = Arc::new(Budget::default());
        let (sender, receiver) = broadcast::channel(64);
        let forwarder = tokio::spawn(forward(
            Subscription {
                id: 1,
                latest: true,
                out,
                budget: budget.clone(),
            },
            None,
            receiver,
            None,
        ));
        for n in 0..20 {
            sender.send(frame(n, 1024 * 1024)).unwrap();
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        // The client reads: what waited goes, and then the newest of all.
        let (data, _) = waiting(&mut queue);
        for next in &data {
            budget.give(next.bytes);
        }
        let newest = tokio::time::timeout(Duration::from_secs(2), queue.recv())
            .await
            .unwrap()
            .unwrap();
        // Message Data: opcode, subscription, then the time (the frame's number).
        let Message::Binary(bytes) = &newest.message else {
            panic!("a data message");
        };
        assert_eq!(u64::from_le_bytes(bytes[5..13].try_into().unwrap()), 19);
        forwarder.abort();
    }
}
