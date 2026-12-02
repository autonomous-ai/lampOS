//! One client's connection: the protocol's text and binary messages, its
//! subscriptions, the channels it publishes on and its service calls. A
//! slow client loses its own oldest messages (each subscription's queue),
//! never anyone else's, and holds nothing up.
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
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::{Semaphore, broadcast, mpsc},
    task::{AbortHandle, JoinSet},
};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

/// Messages waiting to be written to the client.
const QUEUED: usize = 1024;
/// Service calls under way at once for one client; one more is refused.
const CALLS_AT_ONCE: usize = 16;
/// Subscriptions one client may hold at once: every topic, as Mirror
/// subscribes, and the bridge's own; the topics behind them are shared, one
/// bus subscriber each ([`feeds::MOST_FEEDS`] in all).
const MOST_SUBSCRIPTIONS: usize = feeds::MOST_FEEDS;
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
    let (out, mut queue) = mpsc::channel::<Message>(QUEUED);
    let mut writer = tokio::spawn(async move {
        let mut ping = tokio::time::interval(PING_EVERY);
        ping.tick().await;
        loop {
            let message = tokio::select! {
                next = queue.recv() => match next {
                    Some(message) => message,
                    None => break,
                },
                _ = ping.tick() => Message::Ping(Default::default()),
            };
            if sink.send(message).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });
    let mut client = Client {
        shared: shared.clone(),
        out: out.clone(),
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
    out: mpsc::Sender<Message>,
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
        let _ = self.out.send(Message::text(value.to_string())).await;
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
        let task = self
            .tasks
            .spawn(forward(id, feed, receiver, kept, self.out.clone()));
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
                services::call(service, &shared, request).await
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
            let _ = out.send(told).await;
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

/// One subscription's messages, the kept value first, to the client.
async fn forward(
    id: u32,
    feed: Option<Arc<Feed>>,
    mut receiver: broadcast::Receiver<Arc<Frame>>,
    kept: Option<Arc<Frame>>,
    out: mpsc::Sender<Message>,
) {
    // Held while the subscription lasts: the last one let go stops the feed.
    let _feed = feed;
    let kept_key = kept.as_ref().and_then(|frame| frame.key.clone());
    if let Some(frame) = kept
        && out.send(data(id, &frame)).await.is_err()
    {
        return;
    }
    loop {
        match receiver.recv().await {
            Ok(frame) => {
                // Never the kept value again, nor one older than it.
                if !frame.is_after(kept_key.as_ref()) {
                    continue;
                }
                if out.send(data(id, &frame)).await.is_err() {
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
