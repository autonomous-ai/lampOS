//! One `ros` connection after the ok (docs/ros-door.md): serverInfo, the
//! channels and services its grants list, subscriptions fed by ten's feeds,
//! calls routed to door ops, and a client's own namespace (T6). The door
//! hands the socket over ([`run`]) once `hello` is proven and the `ros` op
//! is answered; no door op is read from it again.
//!
//! The writer ([`super::writer`]) owns the sink: every frame to the client
//! goes through its queue and budget, so a client that does not read costs
//! the lamp at most the budget, a stalled write ends the connection, and a
//! silent one is let go.
use super::allow::Allow;
use super::channels::{self, Channels};
use super::feeds::{Feeds, Private, Subscription, Update};
use super::publish;
use super::shared;
use super::wire::{self, Binary, ClientChannel, ClientOp};
use super::writer::{self, Budget, Heard, Limits, Out};
use crate::protocol::Grant;
use futures_util::StreamExt;
use lamp_bus::Bus;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinSet;
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

/// Calls one connection may have under way at once.
pub const CALLS_AT_ONCE: usize = 16;
/// How long the writer may drain after the connection ends.
const DRAIN_WITHIN: Duration = Duration::from_secs(2);
const DROPPING: &str = "this client reads more slowly than its topics come: their messages are dropped while 8 MiB wait for it, each late message dropped";

/// A door request run as the connection's client, through the same gates as
/// its own door connection (grants, rates, leases, quiet hours, safety).
/// Built by the door for one connection; the request carries no `id`, the
/// reply no `re`: `{"ok":true,..}` or `{"ok":false,"error":{"code","why",..}}`.
pub trait DoorOps: Send + Sync {
    fn op(&self, request: Value) -> Pin<Box<dyn Future<Output = Value> + Send + '_>>;
    /// The client's own door events (`task.progress`, `task.done`, lease
    /// events), for a service that reports later.
    fn events(&self) -> mpsc::Receiver<Value>;
}

/// Service calls by name, in the kit's shapes, as door ops. `Err` is a
/// `serviceCallFailure`'s message.
pub trait Router: Send + Sync {
    fn call<'a>(
        &'a self,
        ops: &'a dyn DoorOps,
        service: &'a str,
        request: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>>;

    /// The news of `think/slow` tasks for `think/slow/events`, from the
    /// connection's door events (a topic the door makes, not the bus's); none
    /// when the router has no such news.
    fn slow_events(&self, _ops: &dyn DoorOps) -> Option<mpsc::Receiver<Value>> {
        None
    }

    /// A client's publish on a command topic (`Allow::command`), as the call
    /// it is, fire and forget: `now_us` is the lamp's clock (the clock a
    /// claim's `until_us` is in). `Err` is the text of a status frame.
    fn command<'a>(
        &'a self,
        _ops: &'a dyn DoorOps,
        topic: &'a str,
        _message: Value,
        _now_us: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move { Err(format!("{topic}: no such command")) })
    }
}

/// What a session needs from the door.
pub struct Ctx {
    /// The pairing's id (a client id, a plain token).
    pub client: String,
    pub grants: BTreeSet<Grant>,
    /// The lamp's name, `serverInfo`'s.
    pub lamp: String,
    /// How long a client may say nothing before it is let go.
    pub quiet: Duration,
    /// Whether the lamp is private now.
    pub private: Private,
    pub ops: Arc<dyn DoorOps>,
    pub router: Arc<dyn Router>,
    pub feeds: Arc<Feeds>,
    /// The bus a client's own topics are published on; none: refused.
    pub bus: Option<Bus>,
    /// How often the channel list is read again.
    pub reread: Duration,
}

struct Session {
    ctx: Ctx,
    allow: &'static Allow,
    wire_grants: Vec<String>,
    out: mpsc::Sender<Out>,
    budget: Arc<Budget>,
    channels: Channels,
    services: Vec<(u32, String)>,
    tasks: JoinSet<()>,
    /// Each subscription by the client's id: its channel and its task.
    subscriptions: HashMap<u32, (u32, tokio::task::AbortHandle)>,
    /// The client's own topics (`publish.rs`: its namespace, 20 messages a
    /// second for the pairing, its caps), one place for every rule.
    own: publish::Client,
    /// Every connection's advertised topics, `own`'s among them.
    publish: Arc<publish::Publish>,
    /// The channel of each client-namespace topic listed so far: it keeps
    /// its id for as long as the connection lasts.
    shared_ids: HashMap<String, u32>,
    /// The command channels a client advertised: channel id and topic.
    commands: HashMap<u32, String>,
    calls: Arc<Semaphore>,
}

/// The connection's whole life, from `serverInfo` to its end.
pub async fn run<S>(socket: &mut WebSocketStream<S>, ctx: Ctx)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    let allow = Allow::built_in();
    let (sink, mut stream) = socket.split();
    let (out, queue) = mpsc::channel::<Out>(writer::QUEUED);
    let budget = Arc::new(Budget::default());
    let heard = Arc::new(Heard::default());
    let mut limits = Limits::default();
    if !ctx.quiet.is_zero() {
        limits.idle_timeout = ctx.quiet;
    }
    let warning = Message::text(wire::status(wire::WARNING, DROPPING).to_string());
    let write = writer::write(sink, queue, budget.clone(), warning, heard.clone(), limits);
    tokio::pin!(write);
    let publish = publish::Publish::shared(ctx.bus.clone());
    let reread = ctx.reread;
    let mut session = Session {
        wire_grants: ctx.grants.iter().map(|grant| grant.wire()).collect(),
        channels: Channels::default(),
        services: channels::services(allow, &ctx.grants).0,
        allow,
        out: out.clone(),
        budget,
        tasks: JoinSet::new(),
        subscriptions: HashMap::new(),
        own: publish.client(&ctx.client, &ctx.client),
        publish,
        shared_ids: HashMap::new(),
        commands: HashMap::new(),
        calls: Arc::new(Semaphore::new(CALLS_AT_ONCE)),
        ctx,
    };
    // The writer is polled beside the reading, never only between two of its
    // steps: a step that waits for room in the queue (a status for each of
    // thousands of entries) is waiting on the writer.
    let written = {
        let read = session.serve(&mut stream, &heard, reread);
        tokio::pin!(read);
        tokio::select! {
            _ = &mut write => true,
            () = &mut read => false,
        }
    };
    // Every subscription, call and publisher ends with the connection.
    session.tasks.abort_all();
    drop(session);
    drop(out);
    // A writer that has ended is never polled again; one that has not is
    // given a moment to write what waits. Past it, it is dropped with the
    // sink: the socket closes.
    if !written {
        let _ = tokio::time::timeout(DRAIN_WITHIN, &mut write).await;
    }
}

/// The queue is gone: the connection has ended.
struct Ended;

impl Session {
    async fn protocol(&self, value: Value) -> Result<(), Ended> {
        self.out
            .send(Out::protocol(Message::text(value.to_string())))
            .await
            .map_err(|_| Ended)
    }

    async fn status(&self, level: u8, message: &str) -> Result<(), Ended> {
        self.protocol(wire::status(level, message)).await
    }

    /// `hello`, then what the client says and the list read again, until the
    /// client or the queue is gone.
    async fn serve<R>(&mut self, stream: &mut R, heard: &Heard, reread: Duration)
    where
        R: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
            + Unpin,
    {
        self.channels = self.list();
        let mut again = tokio::time::interval(reread);
        again.tick().await;
        if self.hello().await.is_err() {
            return;
        }
        loop {
            tokio::select! {
                incoming = stream.next() => {
                    heard.touch();
                    let sent = match incoming {
                        Some(Ok(Message::Text(text))) => self.text(text.as_str()).await,
                        Some(Ok(Message::Binary(data))) => self.binary(&data).await,
                        Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                        Some(Ok(_)) => Ok(()),
                    };
                    if sent.is_err() {
                        return;
                    }
                }
                _ = again.tick() => {
                    if self.read_again().await.is_err() {
                        return;
                    }
                }
            }
            while self.tasks.try_join_next().is_some() {}
        }
    }

    /// `serverInfo`, then every channel and service this client's grants list.
    async fn hello(&self) -> Result<(), Ended> {
        self.protocol(json!({
            "op": "serverInfo",
            "name": self.ctx.lamp,
            "capabilities": wire::CAPABILITIES,
            "supportedEncodings": [wire::JSON],
            "metadata": {},
            "sessionId": format!("{}-{}", self.ctx.client, wire_now()),
        }))
        .await?;
        // Both lists even when empty: a client is ready once it has them.
        let topics = self.channels.advertise();
        self.protocol(topics.unwrap_or_else(|| wire::advertise(&[])))
            .await?;
        self.protocol(channels::services(self.allow, &self.ctx.grants).1)
            .await
    }

    /// What this connection is listed now: the allow-list's topics for its
    /// grants, then the client-namespace topics it may read.
    fn list(&mut self) -> Channels {
        let mut channels = Channels::read(self.allow, &self.ctx.grants, (self.ctx.private)());
        let Some(bus) = &self.ctx.bus else {
            return channels;
        };
        for topic in shared::read(self.allow, bus, &self.publish, &self.ctx.client) {
            let next = shared::FIRST_ID + self.shared_ids.len() as u32;
            let id = *self.shared_ids.entry(topic.name.clone()).or_insert(next);
            channels.add(id, topic);
        }
        channels
    }

    /// The list read again: a sensor out while private, back when not; a
    /// client's topic as it comes and goes.
    async fn read_again(&mut self) -> Result<(), Ended> {
        let newer = self.list();
        for told in self.channels.changes(&newer) {
            self.protocol(told).await?;
        }
        // A subscription to a channel that is gone ends with it.
        let gone: Vec<u32> = self
            .subscriptions
            .iter()
            .filter(|(_, (channel, _))| newer.topic(*channel).is_none())
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            if let Some((_, task)) = self.subscriptions.remove(&id) {
                task.abort();
            }
        }
        self.channels = newer;
        Ok(())
    }

    async fn text(&mut self, text: &str) -> Result<(), Ended> {
        match wire::client_op(text) {
            Ok(ClientOp::Subscribe(subscriptions)) => {
                for (id, channel) in subscriptions {
                    self.subscribe(id, channel).await?;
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
                    self.advertise(channel).await?;
                }
            }
            Ok(ClientOp::Unadvertise(ids)) => {
                for id in ids {
                    if self.commands.remove(&id).is_some() {
                        continue;
                    }
                    match self.own.unadvertise(id) {
                        Ok(()) => self.read_again().await?,
                        Err(refused) => self.status(wire::ERROR, &refused.to_string()).await?,
                    }
                }
            }
            Ok(ClientOp::Other(op)) => {
                self.status(wire::WARNING, &format!("the lamp does not serve {op}"))
                    .await?;
            }
            Err(why) => self.status(wire::ERROR, &why).await?,
        }
        Ok(())
    }

    async fn subscribe(&mut self, id: u32, channel: u32) -> Result<(), Ended> {
        if self.subscriptions.contains_key(&id) {
            return self
                .status(wire::ERROR, &format!("subscription {id} is held already"))
                .await;
        }
        let Some(listed) = self.channels.topic(channel).cloned() else {
            return self
                .status(wire::ERROR, &format!("there is no channel {channel}"))
                .await;
        };
        let topic = listed.name.clone();
        if topic == super::services::EVENTS_TOPIC {
            return self.subscribe_news(id, channel).await;
        }
        let Some(bus) = self.ctx.bus.clone() else {
            return self
                .status(wire::ERROR, &format!("{topic}: the bus is not open"))
                .await;
        };
        let (feeds, client) = (&self.ctx.feeds, &self.ctx.client);
        let subscribed = if self.allow.topic(&topic).is_some() {
            feeds.subscribe(&bus, client, &self.wire_grants, &topic)
        } else {
            let rule = shared::rule(&listed);
            feeds.subscribe_by(&bus, client, &self.wire_grants, rule)
        };
        match subscribed {
            Ok(subscription) => {
                let (out, budget) = (self.out.clone(), self.budget.clone());
                let task = self.tasks.spawn(forward(id, subscription, out, budget));
                self.subscriptions.insert(id, (channel, task));
                Ok(())
            }
            Err(refused) => {
                self.status(wire::ERROR, &format!("{topic}: {refused}"))
                    .await
            }
        }
    }

    /// `think/slow/events` is the door's own news, not a bus topic: its
    /// events, taken once, go to the first subscription to it.
    async fn subscribe_news(&mut self, id: u32, channel: u32) -> Result<(), Ended> {
        let Some(mut news) = self.ctx.router.slow_events(&*self.ctx.ops) else {
            return self
                .status(
                    wire::ERROR,
                    "think/slow/events: its news is held by a subscription already",
                )
                .await;
        };
        let (out, budget) = (self.out.clone(), self.budget.clone());
        let task = self.tasks.spawn(async move {
            while let Some(event) = news.recv().await {
                let at_ns = u64::try_from(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |since| since.as_nanos()),
                )
                .unwrap_or(0);
                let message =
                    Message::binary(wire::message_data(id, at_ns, event.to_string().as_bytes()));
                if budget.offer(&out, message).is_err() {
                    return;
                }
            }
        });
        self.subscriptions.insert(id, (channel, task));
        Ok(())
    }

    /// A client's own topic: only under its own namespace, never one the
    /// allow-list lists, and only as the bus's rule allows (`publish.rs`).
    async fn advertise(&mut self, channel: ClientChannel) -> Result<(), Ended> {
        if channel.encoding != wire::JSON {
            let why = format!("channel {}: only json is taken", channel.id);
            return self.status(wire::ERROR, &why).await;
        }
        // A command topic (the kit's `light/request`): its messages are the
        // call of a service, never the bus's; the grant the service needs is
        // the one it takes.
        if let Some(command) = self.allow.command(&channel.topic) {
            if !command.grant.held_in(&self.ctx.grants) {
                let why = format!(
                    "{}: needs the {} grant",
                    channel.topic,
                    command.grant.wire()
                );
                return self.status(wire::ERROR, &why).await;
            }
            if self.commands.contains_key(&channel.id) {
                let why = format!("channel {} is advertised already", channel.id);
                return self.status(wire::ERROR, &why).await;
            }
            if self.commands.len() >= publish::MOST_CHANNELS {
                let why = format!(
                    "{} command channels for a connection, the most at once",
                    publish::MOST_CHANNELS
                );
                return self.status(wire::ERROR, &why).await;
            }
            self.commands.insert(channel.id, channel.topic);
            return Ok(());
        }
        let wanted = match channel.lamp_kind.as_deref() {
            None => None,
            Some("event") => Some(publish::Wanted::Event),
            Some("latest") => Some(publish::Wanted::Latest),
            Some(other) => {
                let why = format!(
                    "channel {}: lamp_kind is latest or event, not {other}",
                    channel.id
                );
                return self.status(wire::ERROR, &why).await;
            }
        };
        match self.own.advertise(channel.id, &channel.topic, wanted) {
            // Its advertiser is told of it at once, the others at their
            // next reading.
            Ok(()) => self.read_again().await,
            Err(refused) => self.status(wire::ERROR, &refused.to_string()).await,
        }
    }

    async fn binary(&mut self, data: &[u8]) -> Result<(), Ended> {
        match wire::binary(data) {
            Ok(Binary::Publish { channel, payload }) => self.publish(channel, payload).await,
            Ok(Binary::Call {
                service,
                call,
                encoding,
                payload,
            }) => self.call(service, call, encoding, payload).await,
            Err(why) => self.status(wire::WARNING, &why).await,
        }
    }

    async fn publish(&mut self, channel: u32, payload: &[u8]) -> Result<(), Ended> {
        if let Some(topic) = self.commands.get(&channel).cloned() {
            let Ok(message) = serde_json::from_slice::<Value>(payload) else {
                let why = format!("a message on {topic} is not JSON");
                return self.status(wire::WARNING, &why).await;
            };
            let now_us = lamp_bus::monotonic_us();
            let sent = self
                .ctx
                .router
                .command(&*self.ctx.ops, &topic, message, now_us)
                .await;
            return match sent {
                Ok(()) => Ok(()),
                Err(why) => self.status(wire::WARNING, &format!("{topic}: {why}")).await,
            };
        }
        match self.own.publish(channel, payload) {
            Ok(()) => Ok(()),
            Err(refused) => {
                let level = match refused {
                    publish::Refused::TooBig(_) => wire::ERROR,
                    _ => wire::WARNING,
                };
                self.status(level, &refused.to_string()).await
            }
        }
    }

    /// A service call, answered on its own task so a slow one holds up
    /// nothing; one past [`CALLS_AT_ONCE`] fails at once.
    async fn call(
        &mut self,
        service_id: u32,
        call_id: u32,
        encoding: &str,
        payload: &[u8],
    ) -> Result<(), Ended> {
        let failure = move |why: &str| {
            Message::text(wire::service_call_failure(service_id, call_id, why).to_string())
        };
        let offer = |session: &Session, why: &str| {
            session
                .budget
                .offer(&session.out, failure(why))
                .map(|_| ())
                .map_err(|_| Ended)
        };
        let Some(name) = self
            .services
            .iter()
            .find(|(id, _)| *id == service_id)
            .map(|(_, name)| name.clone())
        else {
            return offer(self, "there is no such service");
        };
        if encoding != wire::JSON {
            return offer(self, "only json is taken");
        }
        let request = if payload.iter().all(u8::is_ascii_whitespace) {
            Some(json!({}))
        } else {
            serde_json::from_slice::<Value>(payload)
                .ok()
                .filter(Value::is_object)
        };
        let Some(request) = request else {
            return offer(self, "the request is not a JSON object");
        };
        let Ok(place) = self.calls.clone().try_acquire_owned() else {
            let why = format!("{CALLS_AT_ONCE} calls are under way already");
            return offer(self, &why);
        };
        let (out, budget) = (self.out.clone(), self.budget.clone());
        let (router, ops) = (self.ctx.router.clone(), self.ctx.ops.clone());
        self.tasks.spawn(async move {
            let answered = router.call(&*ops, &name, request).await;
            let (answer, failure_message) = match answered {
                Ok(value) => (
                    Message::binary(wire::service_call_response(
                        service_id,
                        call_id,
                        value.to_string().as_bytes(),
                    )),
                    failure("the answer is over the budget"),
                ),
                Err(why) => (failure(&why), failure(&why)),
            };
            let _ = budget.reply(&out, place, answer, failure_message).await;
        });
        Ok(())
    }
}

/// One subscription's task: the kept value first, then each update, offered
/// to the client within its budget.
async fn forward(
    id: u32,
    mut subscription: Subscription,
    out: mpsc::Sender<Out>,
    budget: Arc<Budget>,
) {
    let data = |update: &Update| {
        Message::binary(wire::message_data(
            id,
            update.at_ns,
            &update.message.payload,
        ))
    };
    if let Some(first) = subscription.first()
        && budget.offer(&out, data(&first)).is_err()
    {
        return;
    }
    while let Some(update) = subscription.next().await {
        if budget.offer(&out, data(&update)).is_err() {
            return;
        }
    }
}

fn wire_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ros::rules::AllowRules;
    use futures_util::SinkExt;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio_tungstenite::tungstenite::protocol::Role;

    struct Ops;
    impl DoorOps for Ops {
        fn op(&self, _: Value) -> Pin<Box<dyn Future<Output = Value> + Send + '_>> {
            Box::pin(async { json!({"ok": true}) })
        }
        fn events(&self) -> mpsc::Receiver<Value> {
            mpsc::channel(1).1
        }
    }

    #[derive(Default)]
    struct Says(std::sync::Mutex<Option<mpsc::Receiver<Value>>>);
    impl Router for Says {
        fn command<'a>(
            &'a self,
            _: &'a dyn DoorOps,
            topic: &'a str,
            message: Value,
            _: u64,
        ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
            Box::pin(async move {
                match message["colour"].as_str() {
                    Some("#ff0000") => Ok(()),
                    _ => Err(format!("{topic}: not a colour I know")),
                }
            })
        }
        fn slow_events(&self, _: &dyn DoorOps) -> Option<mpsc::Receiver<Value>> {
            self.0.lock().unwrap().take()
        }

        fn call<'a>(
            &'a self,
            _: &'a dyn DoorOps,
            service: &'a str,
            request: Value,
        ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>> {
            Box::pin(async move {
                match service {
                    "voice/say" => Ok(json!({"outcome": "spoken", "text": request["text"]})),
                    other => Err(format!("{other}: not here")),
                }
            })
        }
    }

    type Client = WebSocketStream<tokio::io::DuplexStream>;

    /// A session over a pipe: the client's end, and the session's task.
    async fn start(
        grants: &[&str],
        private: Arc<AtomicBool>,
    ) -> (Client, tokio::task::JoinHandle<()>) {
        start_with(grants, private, Says::default()).await
    }

    async fn start_with(
        grants: &[&str],
        private: Arc<AtomicBool>,
        router: Says,
    ) -> (Client, tokio::task::JoinHandle<()>) {
        let (near, far) = tokio::io::duplex(1 << 20);
        let mut server = WebSocketStream::from_raw_socket(near, Role::Server, None).await;
        let client = WebSocketStream::from_raw_socket(far, Role::Client, None).await;
        let ctx = ctx(grants, private, router);
        let task = tokio::spawn(async move { run(&mut server, ctx).await });
        (client, task)
    }

    fn ctx(grants: &[&str], private: Arc<AtomicBool>, router: Says) -> Ctx {
        let flag = private.clone();
        Ctx {
            client: "clap".into(),
            grants: grants
                .iter()
                .map(|name| Grant::from_wire(name).unwrap())
                .collect(),
            lamp: "lamp-test".into(),
            quiet: Duration::from_secs(30),
            private: Arc::new(move || flag.load(Ordering::SeqCst)),
            ops: Arc::new(Ops),
            router: Arc::new(router),
            feeds: Arc::new(Feeds::new(
                Arc::new(AllowRules(Allow::built_in())),
                Arc::new(|| false),
            )),
            bus: None,
            reread: Duration::from_millis(40),
        }
    }

    async fn frame(client: &mut Client) -> Message {
        tokio::time::timeout(Duration::from_secs(3), client.next())
            .await
            .expect("a frame in time")
            .expect("the connection is open")
            .expect("a frame")
    }

    async fn json_frame(client: &mut Client) -> Value {
        match frame(client).await {
            Message::Text(text) => serde_json::from_str(text.as_str()).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn topics(told: &Value) -> Vec<String> {
        told["channels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["topic"].as_str().unwrap().to_owned())
            .collect()
    }

    /// One frame asking more than the queue holds (a refusal for each
    /// entry) is answered whole to a client that reads.
    #[tokio::test]
    async fn more_refusals_than_the_queue_holds_all_reach_a_client_that_reads() {
        let (mut client, _task) = start(&[], Arc::default()).await;
        for _ in 0..3 {
            frame(&mut client).await;
        }
        let asked = writer::QUEUED + 76;
        let subscriptions: Vec<Value> = (0..asked)
            .map(|id| json!({"id": id, "channelId": 999_999}))
            .collect();
        let ask = json!({"op": "subscribe", "subscriptions": subscriptions});
        client.send(Message::text(ask.to_string())).await.unwrap();
        for _ in 0..asked {
            assert_eq!(json_frame(&mut client).await["op"], "status");
        }
    }

    /// A client that takes nothing: the writer's timeout ends the session,
    /// which returns without polling the finished writer again. Waits the
    /// door's own [`writer::WRITE_TIMEOUT`].
    #[tokio::test]
    async fn a_writer_that_times_out_ends_the_session_without_a_panic() {
        let (near, far) = tokio::io::duplex(64);
        let mut server = WebSocketStream::from_raw_socket(near, Role::Server, None).await;
        let ctx = ctx(&[], Arc::default(), Says::default());
        let task = tokio::spawn(async move { run(&mut server, ctx).await });
        tokio::time::timeout(writer::WRITE_TIMEOUT + Duration::from_secs(5), task)
            .await
            .expect("the session ends")
            .expect("and does not panic");
        drop(far);
    }

    #[tokio::test]
    async fn both_lists_come_even_when_empty() {
        let (mut client, _task) = start(&[], Arc::default()).await;
        assert_eq!(json_frame(&mut client).await["op"], "serverInfo");
        assert_eq!(json_frame(&mut client).await["op"], "advertise");
        let services = json_frame(&mut client).await;
        assert_eq!(services["op"], "advertiseServices");
        assert_eq!(services["services"], json!([]));
    }

    #[tokio::test]
    async fn lamp_ls_is_server_info_then_what_the_grants_list() {
        let (mut client, _task) = start(&["speak", "look"], Arc::default()).await;
        let info = json_frame(&mut client).await;
        assert_eq!(info["op"], "serverInfo");
        assert_eq!(info["name"], "lamp-test");
        let channels = json_frame(&mut client).await;
        assert_eq!(channels["op"], "advertise");
        let listed = topics(&channels);
        assert!(listed.contains(&"room/presence".to_owned()), "{listed:?}");
        assert!(listed.contains(&"light/state".to_owned()), "{listed:?}");
        assert!(
            !listed.contains(&"body/joint_states".to_owned()),
            "{listed:?}"
        );
        let services = json_frame(&mut client).await;
        assert_eq!(services["op"], "advertiseServices");
        let names: Vec<&str> = services["services"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["voice/say"]);
    }

    #[tokio::test]
    async fn a_call_goes_through_the_router_and_its_answer_comes_back_by_id() {
        let (mut client, _task) = start(&["speak"], Arc::default()).await;
        for _ in 0..3 {
            frame(&mut client).await;
        }
        let services = channels::services(Allow::built_in(), &[Grant::Speak].into()).0;
        let (id, _) = services.iter().find(|(_, n)| n == "voice/say").unwrap();
        let payload = br#"{"text":"hi"}"#;
        let mut call = vec![2u8];
        call.extend_from_slice(&id.to_le_bytes());
        call.extend_from_slice(&7u32.to_le_bytes());
        call.extend_from_slice(&4u32.to_le_bytes());
        call.extend_from_slice(b"json");
        call.extend_from_slice(payload);
        client.send(Message::binary(call)).await.unwrap();
        let Message::Binary(answer) = frame(&mut client).await else {
            panic!("a binary answer");
        };
        assert_eq!(answer[0], 3);
        assert_eq!(u32::from_le_bytes(answer[1..5].try_into().unwrap()), *id);
        assert_eq!(u32::from_le_bytes(answer[5..9].try_into().unwrap()), 7);
        let body: Value = serde_json::from_slice(&answer[17..]).unwrap();
        assert_eq!(body, json!({"outcome": "spoken", "text": "hi"}));
        // A service it holds no grant for is no service at all.
        let mut call = vec![2u8];
        call.extend_from_slice(&99u32.to_le_bytes());
        call.extend_from_slice(&8u32.to_le_bytes());
        call.extend_from_slice(&4u32.to_le_bytes());
        call.extend_from_slice(b"json");
        client.send(Message::binary(call)).await.unwrap();
        let failed = json_frame(&mut client).await;
        assert_eq!(failed["op"], "serviceCallFailure");
        assert_eq!(failed["message"], "there is no such service");
    }

    #[tokio::test]
    async fn a_client_advertises_only_in_its_own_namespace() {
        let (mut client, _task) = start(&["body"], Arc::default()).await;
        for _ in 0..3 {
            frame(&mut client).await;
        }
        for (topic, id) in [("body/mood", 1), ("app/other/x", 2), ("light/state", 3)] {
            let ask = json!({"op": "advertise", "channels": [
                {"id": id, "topic": topic, "encoding": "json"}]});
            client.send(Message::text(ask.to_string())).await.unwrap();
            let told = json_frame(&mut client).await;
            assert_eq!(told["op"], "status", "{topic}");
            assert_eq!(told["level"], 2, "{topic}");
        }
        let ask = json!({"op": "advertise", "channels": [
            {"id": 4, "topic": "app/clap/state", "encoding": "json", "lamp_kind": "latest"}]});
        client.send(Message::text(ask.to_string())).await.unwrap();
        // Nothing is said: the next thing is the answer to a bad op.
        client.send(Message::text("not json")).await.unwrap();
        let told = json_frame(&mut client).await;
        assert!(
            told["message"].as_str().unwrap().contains("not JSON"),
            "{told}"
        );
    }

    #[tokio::test]
    async fn going_private_takes_the_sensor_channels_away_and_leaving_it_brings_them_back() {
        let private = Arc::new(AtomicBool::new(false));
        let (mut client, _task) = start(&["look"], private.clone()).await;
        for _ in 0..3 {
            frame(&mut client).await;
        }
        private.store(true, Ordering::SeqCst);
        let gone = json_frame(&mut client).await;
        assert_eq!(gone["op"], "unadvertise");
        private.store(false, Ordering::SeqCst);
        let back = json_frame(&mut client).await;
        assert_eq!(back["op"], "advertise");
        assert!(topics(&back).contains(&"room/presence".to_owned()));
    }

    #[tokio::test]
    async fn a_subscription_with_no_bus_or_no_channel_is_an_error_not_a_hang() {
        let (mut client, _task) = start(&["look"], Arc::default()).await;
        for _ in 0..3 {
            frame(&mut client).await;
        }
        let ask = json!({"op": "subscribe", "subscriptions": [{"id": 1, "channelId": 999}]});
        client.send(Message::text(ask.to_string())).await.unwrap();
        let told = json_frame(&mut client).await;
        assert!(
            told["message"].as_str().unwrap().contains("no channel 999"),
            "{told}"
        );
    }

    #[tokio::test]
    async fn the_news_of_think_slow_goes_to_the_first_subscription_to_its_channel_only() {
        let (events, news) = mpsc::channel(4);
        let router = Says(std::sync::Mutex::new(Some(news)));
        let (mut client, _task) = start_with(&["agent"], Arc::default(), router).await;
        let channels = json_frame(&mut client).await;
        assert_eq!(channels["op"], "serverInfo");
        let channels = json_frame(&mut client).await;
        let id = channels["channels"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["topic"] == "think/slow/events")
            .expect("listed under agent")["id"]
            .as_u64()
            .unwrap();
        let ask = json!({"op": "subscribe", "subscriptions": [{"id": 5, "channelId": id}]});
        client.send(Message::text(ask.to_string())).await.unwrap();
        events
            .send(json!({"task_id": "7", "state": "done", "answer": "ok"}))
            .await
            .unwrap();
        let Message::Binary(data) = (loop {
            let next = frame(&mut client).await;
            if matches!(next, Message::Binary(_)) {
                break next;
            }
        }) else {
            unreachable!()
        };
        assert_eq!(data[0], 1);
        assert_eq!(u32::from_le_bytes(data[1..5].try_into().unwrap()), 5);
        let body: Value = serde_json::from_slice(&data[13..]).unwrap();
        assert_eq!(body["task_id"], "7");
        // The news is taken once: a second subscription is told so.
        let again = json!({"op": "subscribe", "subscriptions": [{"id": 6, "channelId": id}]});
        client.send(Message::text(again.to_string())).await.unwrap();
        let told = json_frame(&mut client).await;
        assert!(
            told["message"]
                .as_str()
                .unwrap()
                .contains("held by a subscription"),
            "{told}"
        );
    }

    /// A client may hold only [`publish::MOST_CHANNELS`] command channels: one
    /// advertising `light/request` on a new channel number again and again
    /// is told no from the 17th, and is not kept in memory past it.
    #[tokio::test]
    async fn command_channels_are_held_to_the_channel_cap_as_a_clients_own_are() {
        let (mut client, _task) = start(&["light"], Arc::default()).await;
        for _ in 0..3 {
            frame(&mut client).await;
        }
        let ask = |id: u32| {
            json!({"op": "advertise", "channels": [
                {"id": id, "topic": "light/request", "encoding": "json"}]})
        };
        for id in 1..=publish::MOST_CHANNELS as u32 {
            client
                .send(Message::text(ask(id).to_string()))
                .await
                .unwrap();
        }
        client
            .send(Message::text(
                ask(publish::MOST_CHANNELS as u32 + 1).to_string(),
            ))
            .await
            .unwrap();
        let told = json_frame(&mut client).await;
        assert_eq!(told["op"], "status", "{told}");
        assert_eq!(told["level"], 2, "{told}");
        assert!(
            told["message"]
                .as_str()
                .unwrap()
                .contains("command channels"),
            "{told}"
        );
    }

    #[tokio::test]
    async fn light_request_is_a_command_with_the_light_grant_and_never_on_the_bus() {
        let (mut client, _task) = start(&["body"], Arc::default()).await;
        for _ in 0..3 {
            frame(&mut client).await;
        }
        let ask = json!({"op": "advertise", "channels": [
            {"id": 1, "topic": "light/request", "encoding": "json"}]});
        client.send(Message::text(ask.to_string())).await.unwrap();
        let told = json_frame(&mut client).await;
        assert_eq!(told["level"], 2, "{told}");
        assert!(
            told["message"].as_str().unwrap().contains("light grant"),
            "{told}"
        );
        let (mut client, _task) = start(&["light"], Arc::default()).await;
        let frames = [frame(&mut client).await, frame(&mut client).await];
        assert!(
            frames
                .iter()
                .all(|f| !f.to_string().contains("light/request"))
        );
        // The service of that name is told (advertiseServices); the topic is not.
        assert_eq!(json_frame(&mut client).await["op"], "advertiseServices");
        client.send(Message::text(ask.to_string())).await.unwrap();
        let publish = |body: &[u8]| {
            let mut data = vec![1u8];
            data.extend_from_slice(&1u32.to_le_bytes());
            data.extend_from_slice(body);
            Message::binary(data)
        };
        client
            .send(publish(br##"{"colour":"#ff0000"}"##))
            .await
            .unwrap();
        client.send(publish(br#"{"colour":"nope"}"#)).await.unwrap();
        let told = json_frame(&mut client).await;
        assert_eq!(told["level"], 1, "{told}");
        assert!(
            told["message"].as_str().unwrap().contains("light/request"),
            "{told}"
        );
    }
}
