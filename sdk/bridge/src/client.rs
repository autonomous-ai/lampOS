//! One client's connection: the protocol's text and binary messages, its
//! subscriptions, the channels it publishes on and its service calls. A
//! slow client loses its own messages, never anyone else's, and holds
//! nothing up: its topics' messages and its calls' replies wait for it up
//! to [`MOST_QUEUED_BYTES`]; past that a topic's message is dropped, each
//! `latest` topic's newest kept back for it until there is room, and it is
//! told once, and a call fails. A call's place is held until its reply is
//! written.
use crate::{
    Shared,
    channels::{Channel, Source},
    feeds::{self, Feed, Frame},
    services::{self, Service},
    wire::{self, Binary, ClientChannel, ClientOp},
};
use futures_util::{Sink, SinkExt, StreamExt};
use pai_bus::{Declaration, Kind, Publisher};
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
        Notify, OwnedSemaphorePermit, Semaphore, broadcast,
        mpsc::{self, error::TrySendError},
    },
    task::{AbortHandle, JoinSet},
};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

/// Messages waiting to be written to the client.
const QUEUED: usize = 1024;
/// The bytes of its topics' messages and its calls' replies that may wait
/// to be written to one client; past them a message is dropped and a call
/// fails, never waited for.
pub const MOST_QUEUED_BYTES: usize = 8 * 1024 * 1024;
/// How soon a `latest` topic's newest message, kept back for a client with
/// no room, is offered again.
const OFFER_AGAIN: Duration = Duration::from_millis(50);
/// Service calls under way at once for one client, each until its reply is
/// written; one more is refused.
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
/// Why a call fails whose reply would take its client past its budget.
const NOT_READING: &str =
    "the client isn't reading: the reply would pass the 8 MiB that may wait for it";

/// A message for the client, the bytes of its budget it holds (none for the
/// protocol's own), and for a call's reply the call's place, let go once it
/// is written.
struct Out {
    message: Message,
    bytes: usize,
    call: Option<OwnedSemaphorePermit>,
}

impl Out {
    /// One of the protocol's own: outside the budget, no call's.
    fn protocol(message: Message) -> Self {
        Self {
            message,
            bytes: 0,
            call: None,
        }
    }
}

/// What one client's topics' messages and calls' replies may take while
/// they wait for it.
#[derive(Default)]
struct Budget {
    queued: AtomicUsize,
    dropped: AtomicU64,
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
        let next = Out {
            message,
            bytes,
            call: None,
        };
        match out.try_send(next) {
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
        budget.warning.store(true, Ordering::Release);
        budget.wake.notify_one();
    }
    Ok(false)
}

/// A call's reply to the client, counted against its budget as its topics'
/// messages are and holding the call's place until it is written, so a
/// client that doesn't read can't have replies pile up for it. One past
/// the budget is not queued: the call fails ([`NOT_READING`]).
async fn reply(
    out: &mpsc::Sender<Out>,
    budget: &Budget,
    call: OwnedSemaphorePermit,
    (service_id, call_id): (u32, u32),
    answered: Result<Value, String>,
) {
    let fail =
        |why: &str| Message::text(wire::service_call_failure(service_id, call_id, why).to_string());
    let message = match answered {
        Ok(answer) => Message::binary(wire::service_call_response(
            service_id,
            call_id,
            answer.to_string().as_bytes(),
        )),
        Err(why) => fail(&why),
    };
    let bytes = message.len();
    let next = if budget.take(bytes) {
        Out {
            message,
            bytes,
            call: Some(call),
        }
    } else {
        Out {
            message: fail(NOT_READING),
            bytes: 0,
            call: Some(call),
        }
    };
    if let Err(unsent) = out.send(next).await {
        budget.give(unsent.0.bytes);
    }
}

/// What waits for the client written to it in order, with a ping every
/// [`PING_EVERY`] and the warning that its messages are dropped as soon as
/// the socket takes it; each message's bytes given back to the budget, and
/// a call's place let go, once it is written.
async fn write<K>(mut sink: K, mut queue: mpsc::Receiver<Out>, budget: Arc<Budget>)
where
    K: Sink<Message> + Unpin,
{
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    loop {
        if budget.warning.swap(false, Ordering::AcqRel) {
            let warning = Message::text(wire::status(wire::WARNING, DROPPING).to_string());
            if sink.send(warning).await.is_err() {
                break;
            }
        }
        let next = tokio::select! {
            next = queue.recv() => match next {
                Some(next) => next,
                None => break,
            },
            _ = ping.tick() => Out::protocol(Message::Ping(Default::default())),
            () = budget.wake.notified() => continue,
        };
        let Out {
            message,
            bytes,
            call,
        } = next;
        let written = sink.send(message).await;
        budget.give(bytes);
        drop(call);
        if written.is_err() {
            break;
        }
    }
    let _ = sink.close().await;
}
/// A ping this often, so a client that went away without a word is found.
const PING_EVERY: Duration = Duration::from_secs(20);
/// At most one warning this often about what a client sent wrong.
const WARN_EVERY: Duration = Duration::from_secs(2);
/// How long the last messages may take to be written once the client goes.
const DRAIN_WITHIN: Duration = Duration::from_secs(2);

pub async fn run<S>(socket: WebSocketStream<S>, shared: Arc<Shared>, robot_names: bool)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (sink, mut stream) = socket.split();
    let (out, queue) = mpsc::channel::<Out>(QUEUED);
    let budget = Arc::new(Budget::default());
    let mut writer = tokio::spawn(write(sink, queue, budget.clone()));
    let mut client = Client::new(shared.clone(), out.clone(), budget);
    client.robot_names = robot_names;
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
    robot_names: bool,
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
    /// Of them, those whose topic was no channel when advertised, or that
    /// declared their topic: the first message on one asks for the bus to
    /// be read at once ([`Shared::scan_soon`]), so every client is told of
    /// it, and its kind, then, not at the next read.
    unlisted: BTreeSet<u32>,
    calls: Arc<Semaphore>,
    warned: Option<Instant>,
}

impl Client {
    fn new(shared: Arc<Shared>, out: mpsc::Sender<Out>, budget: Arc<Budget>) -> Self {
        Self {
            shared,
            out,
            budget,
            tasks: JoinSet::new(),
            subscriptions: HashMap::new(),
            advertised: BTreeSet::new(),
            robot_names: false,
            publishing: HashMap::new(),
            unlisted: BTreeSet::new(),
            calls: Arc::new(Semaphore::new(CALLS_AT_ONCE)),
            warned: None,
        }
    }

    async fn send(&mut self, value: &Value) {
        let _ = self
            .out
            .send(Out::protocol(Message::text(value.to_string())))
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
        let versions = crate::version::fields(&self.shared.config.apps);
        let info = wire::server_info(&self.shared.session, &root, versions);
        self.send(&info).await;
        self.catch_up().await;
        let services: Vec<wire::OfferedService<'_>> = Service::ALL
            .iter()
            .map(|service| wire::OfferedService {
                id: service.id(),
                name: pai_bus::compat::topic_for(service.name(), self.robot_names),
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
            let message = wire::advertise(&told, self.robot_names);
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
                    self.unlisted.remove(&id);
                    if let Some(publisher) = self.publishing.remove(&id) {
                        self.shared
                            .client_topics()
                            .released(publisher.topic(), Instant::now());
                    }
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
    /// `bridge`, of kind `latest` where the topic is declared so or the
    /// client asks for it (`lamp_kind`), so programs can share a state a new
    /// listener is given at once; else `event`. A topic clients made that
    /// nobody declared is declared with the kind asked for. Counted as one
    /// of the topic's publishers ([`crate::channels::ClientTopics`]).
    async fn advertise(&mut self, mut channel: ClientChannel) {
        // Normalize before visibility checks and client topic accounting.
        channel.topic = pai_bus::compat::native(&channel.topic).to_owned();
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
        if channel.topic == pai_msgs::ImageRef::TOPIC {
            let why = format!(
                "{} is the eyes' own topic: no client publishes on it",
                channel.topic
            );
            self.status(wire::ERROR, &why).await;
            return;
        }
        // What stays on the lamp is told by the lamp's own parts alone: one
        // a client wrote would be taken as theirs (the voice's "why did you
        // do that?" reads what the lamp did).
        if pai_msgs::STAYS_ON_THE_LAMP.contains(&channel.topic.as_str()) {
            let why = format!(
                "{} stays on the lamp: no client publishes on it",
                channel.topic
            );
            self.status(wire::ERROR, &why).await;
            return;
        }
        let bus = self.shared.config.bus.clone();
        // The body takes only typed, short-lived targets. Even a first
        // advertisement must use the product declaration, never ClientJson.
        use pai_msgs::body_command;
        let target = match channel.topic.as_str() {
            body_command::GAZE_TOPIC => Some(body_command::gaze()),
            body_command::MOOD_TOPIC => Some(body_command::mood()),
            _ => None,
        };
        let declared = target
            .clone()
            .or_else(|| bus.declaration(&channel.topic).ok().flatten());
        let undeclared = declared.is_none();
        let kind = match (
            channel.lamp_kind.as_deref(),
            declared.map(|declared| declared.kind),
        ) {
            (None, Some(Kind::Latest)) => Kind::Latest,
            (None, _) => Kind::Event,
            (Some(crate::channels::LATEST), Some(Kind::Event)) => {
                let why = format!("{} is declared event: it keeps no value", channel.topic);
                self.status(wire::ERROR, &why).await;
                return;
            }
            (Some(crate::channels::EVENT), Some(Kind::Latest)) => {
                let why = format!("{} is declared latest: it keeps its value", channel.topic);
                self.status(wire::ERROR, &why).await;
                return;
            }
            (Some(crate::channels::LATEST), _) => Kind::Latest,
            (Some(crate::channels::EVENT), _) => Kind::Event,
            (Some(other), _) => {
                let why = format!(
                    "channel {}: lamp_kind is latest or event, not {other}",
                    channel.id
                );
                self.status(wire::ERROR, &why).await;
                return;
            }
        };
        // Whether the bus had the topic before: one a client makes goes from
        // the channels once no client publishes on it.
        let topic = channel.topic.clone();
        let listed = tokio::task::spawn_blocking(move || {
            bus.topics()
                .map(|topics| topics.iter().any(|found| found.name == topic))
        })
        .await;
        let new = matches!(listed, Ok(Ok(false)));
        // A topic clients made, asked for as `latest` or `event` while
        // nobody declared it, is declared so: every client is then told its
        // kind (`lamp_kind`), and a library gives a second listener on one
        // connection, or `latest()`, the newest value only from a topic told
        // as `latest` (rc2: `unknown`, so None and nothing). A topic that was
        // the lamp's is never declared here: its own programs say what it is,
        // and one declared here would refuse them.
        let declare = channel.lamp_kind.is_some()
            && undeclared
            && (new || self.shared.client_topics().is_made(&channel.topic))
            // Nor one of the lamp's own topics that isn't on the bus yet
            // (after a boot, or a part that is off): lamp-bus has no
            // undeclare, so its own publisher would be refused for good.
            && pai_msgs::declaration_of(&channel.topic).is_none();
        // Each message reads the topic's subscribers again before it goes
        // (lamp-bus otherwise reads them at most every 200 ms): a reader the
        // bridge bound for any client's subscribe before this message hears
        // it. Rc2's tutorial 04 lost one `listen` in twenty to that 200 ms.
        let bus = self.shared.config.bus.clone().rescan_every(Duration::ZERO);
        let made = if let Some(target) = target {
            bus.publisher_declared(&channel.topic, &target, feeds::NAME)
        } else if declare {
            let declaration = Declaration::new(crate::channels::CLIENT_TYPE, 1, kind);
            bus.publisher_declared(&channel.topic, &declaration, feeds::NAME)
        } else {
            bus.publisher(&channel.topic, kind, feeds::NAME)
        };
        match made {
            Ok(mut publisher) => {
                publisher.stamp_monotonic_clock();
                self.publishing.insert(channel.id, publisher);
                self.shared.client_topics().advertised(&channel.topic, new);
                // Listed again at its first message: a topic no channel had,
                // or one whose kind this declaration changes.
                if declare || !self.shared.channels().has(&channel.topic) {
                    self.unlisted.insert(channel.id);
                }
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
                    .publish_json(pai_bus::monotonic_us(), &value)
                    .err()
                    .map(|error| format!("{}: {error}", publisher.topic())),
            },
        };
        if let Some(fault) = fault {
            self.warn(&fault).await;
        } else if self.unlisted.remove(&channel) {
            // On the bus now (its publisher showed itself with this first
            // message): every client is told of the channel at once, by a
            // read the bridge's scanner makes, which this client doesn't own.
            self.shared.scan_soon();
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
        let Ok(place) = self.calls.clone().try_acquire_owned() else {
            let why = format!("{CALLS_AT_ONCE} calls are under way already");
            self.send(&fail(&why)).await;
            return;
        };
        let shared = self.shared.clone();
        let (out, budget) = (self.out.clone(), self.budget.clone());
        self.tasks.spawn(async move {
            // The program's answer is the response; the bridge's own failure
            // to get one is a failed call.
            let answered = if service.is_app() {
                // A change is the bridge's own job (`Apps::call`): it runs to
                // its end though this caller leaves.
                crate::apps::Apps::call(&shared, service.name(), request).await
            } else {
                services::call(service, &shared, request).await
            };
            reply(&out, &budget, place, (service_id, call_id), answered).await;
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
        self.unlisted.clear();
        let now = Instant::now();
        let mut topics = self.shared.client_topics();
        for (_, publisher) in self.publishing.drain() {
            topics.released(publisher.topic(), now);
        }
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

    /// A first message on a topic no channel has asks the bridge's one
    /// scanner for a read of the bus (`Shared::scan_soon`). Asked 64 times
    /// while a read is slow (a review's probe on #9502: 64 same-topic
    /// advertise, publish and unadvertise cycles), one read runs and one
    /// more waits; the client owns none of them, and nothing it asked for
    /// outlives it. Once reads are quick again, a new topic is still told
    /// of at once, and the scanner ends with the bridge, its hold too.
    #[tokio::test]
    async fn first_messages_while_a_read_is_slow_leave_nothing_behind_the_client() {
        let root = std::path::PathBuf::from(format!("/tmp/lbr-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bus")).unwrap();
        let bus = pai_bus::Bus::new(root.join("bus")).unwrap();
        let mut config = crate::Config::new(bus, crate::Sockets::under(&root.join("run")));
        // No read but those asked for, while this runs.
        config.rescan = Duration::from_secs(3600);
        let shared = Arc::new(Shared::new(config, String::new(), String::new()));
        let scanner = tokio::spawn(crate::scanning(shared.clone()));
        let owners = Arc::strong_count(&shared);
        let advertise = |topic: &str| {
            serde_json::json!({"op": "advertise", "channels": [
                {"id": 1, "topic": topic, "encoding": "json", "schemaName": "json"}
            ]})
            .to_string()
        };
        let publish = |n: u32| {
            let mut data = vec![1];
            data.extend_from_slice(&1u32.to_le_bytes());
            data.extend_from_slice(serde_json::json!({"n": n}).to_string().as_bytes());
            data
        };
        // A read lasts as long as this holds the lock.
        let slow = shared.rescanning.lock().await;
        let (out, _queue) = mpsc::channel(QUEUED);
        let mut client = Client::new(shared.clone(), out, Arc::new(Budget::default()));
        for n in 0..64 {
            client.text(&advertise("kit/cycle")).await;
            client.binary(&publish(n)).await;
            client
                .text(r#"{"op": "unadvertise", "channelIds": [1]}"#)
                .await;
        }
        assert_eq!(
            Arc::strong_count(&shared),
            owners + 1,
            "nothing but the client holds the bridge's state beside its scanner"
        );
        assert!(client.tasks.is_empty());
        client.end();
        drop(client);
        assert_eq!(
            Arc::strong_count(&shared),
            owners,
            "nothing the client asked for outlives it"
        );
        // Reads quick again: the waiting read runs, and a new topic is told
        // of at once, an hour before the next read is due.
        drop(slow);
        let (out, _queue) = mpsc::channel(QUEUED);
        let mut later = Client::new(shared.clone(), out, Arc::new(Budget::default()));
        later.text(&advertise("kit/after")).await;
        later.binary(&publish(0)).await;
        let until = Instant::now() + Duration::from_secs(2);
        while !shared.channels().has("kit/after") {
            assert!(Instant::now() < until, "kit/after is not told of");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        later.end();
        drop(later);
        // The bridge stops: its scanner ends, and every hold with it.
        scanner.abort();
        let _ = scanner.await;
        assert_eq!(Arc::strong_count(&shared), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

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
        // Told once, by the writer, ahead of what waits.
        assert_eq!(status, 0);
        assert!(budget.warning.load(Ordering::Acquire));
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

    fn is_warning(message: &Message) -> bool {
        matches!(message, Message::Text(text) if text.as_str().contains(DROPPING))
    }

    /// The reviewers' probe (#9431 at `1e77fb21b7`): 20 calls answered with
    /// a 512 KiB JSON value to a client that never reads. The replies wait
    /// within its 8 MiB, the rest of the calls fail saying why, and each
    /// holds its call's place until written: only 16 are taken.
    #[tokio::test]
    async fn replies_wait_within_the_budget_and_hold_their_places_until_written() {
        let (out, mut queue) = mpsc::channel(QUEUED);
        let budget = Arc::new(Budget::default());
        let calls = Arc::new(Semaphore::new(CALLS_AT_ONCE));
        let answer = Value::String("x".repeat(512 * 1024));
        let (mut taken, mut refused) = (0, 0);
        for call_id in 0..20 {
            let Ok(place) = calls.clone().try_acquire_owned() else {
                refused += 1;
                continue;
            };
            reply(&out, &budget, place, (1, call_id), Ok(answer.clone())).await;
            taken += 1;
        }
        assert_eq!((taken, refused), (CALLS_AT_ONCE, 20 - CALLS_AT_ONCE));
        assert_eq!(
            calls.available_permits(),
            0,
            "each place held until written"
        );
        let mut waiting = Vec::new();
        while let Ok(next) = queue.try_recv() {
            waiting.push(next);
        }
        let queued = budget.queued.load(Ordering::Acquire);
        assert_eq!(waiting.iter().map(|next| next.bytes).sum::<usize>(), queued);
        assert!(queued <= MOST_QUEUED_BYTES, "{queued}");
        let one = wire::service_call_response(1, 1, answer.to_string().as_bytes()).len();
        let answered = waiting.iter().filter(|next| next.bytes > 0).count();
        assert_eq!(answered, MOST_QUEUED_BYTES / one);
        // The rest fail, saying why; none disappears.
        assert_eq!(waiting.len(), CALLS_AT_ONCE);
        for next in waiting.iter().filter(|next| next.bytes == 0) {
            let Message::Text(text) = &next.message else {
                panic!("a serviceCallFailure");
            };
            assert!(text.as_str().contains(NOT_READING), "{text}");
        }
        // Written, each gives its bytes and its place back.
        let (seen, mut written) = mpsc::unbounded_channel();
        for next in waiting {
            out.send(next).await.unwrap();
        }
        drop(out);
        write(socket(seen), queue, budget.clone()).await;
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
        assert!(offer(&out, &budget, 1, &frame(1, 10)).is_ok_and(|went| went));
        // The queue is full: this one and the next are dropped.
        assert!(offer(&out, &budget, 1, &frame(2, 10)).is_ok_and(|went| !went));
        assert!(offer(&out, &budget, 1, &frame(3, 10)).is_ok_and(|went| !went));
        assert_eq!(budget.dropped.load(Ordering::Relaxed), 2);
        let (seen, mut written) = mpsc::unbounded_channel();
        let writer = tokio::spawn(write(socket(seen), queue, budget.clone()));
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
        for n in 4..40 {
            let _ = offer(&out, &budget, 1, &frame(n, 10));
        }
        drop(out);
        writer.await.unwrap();
        while let Ok(message) = written.try_recv() {
            assert!(!is_warning(&message), "told twice");
        }
    }
}
