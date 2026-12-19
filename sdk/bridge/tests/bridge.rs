//! The bridge end to end, in this process: a temporary bus root, fake
//! sockets where the lamp's programs would be, and a WebSocket client that
//! speaks `foxglove.websocket.v1` as Foxglove and Mirror do.
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use lamp_bridge::{Config, Sockets};
use pai_bus::{Bus, Declaration, Kind};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::SocketAddr,
    os::unix::net::{UnixDatagram, UnixListener},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};

const WAIT: Duration = Duration::from_secs(10);
/// The boot's clock id the bridge's camera mark is asked on here.
const CLOCK: &str = "lbr-it-boot";

/// The ring's stand-in while it is held: says on `light/mark_drawn`, as the
/// ring's own source, every 100 ms, that it drew each camera mark asked on
/// `light/mark` and still held, as the voice's ring worker does; without it
/// `camera/jpeg` sends nothing.
struct Ring {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Ring {
    fn start(bus: &Bus) -> Self {
        use pai_msgs::{RingMark, RingMarkDrawn};
        let mut asked = bus
            .subscribe_typed(RingMark::TOPIC, "ring", RingMark::TYPE)
            .unwrap();
        let mut said = bus
            .publisher_declared(
                RingMarkDrawn::TOPIC,
                &RingMarkDrawn::declaration(),
                RingMarkDrawn::SOURCE,
            )
            .unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let thread = thread::spawn({
            let stop = stop.clone();
            move || {
                let mut held = std::collections::HashMap::new();
                while !stop.load(Ordering::Acquire) {
                    while let Ok(Some(message)) = asked.recv(Duration::from_millis(100)) {
                        if let Ok(mark) = message.parse::<RingMark>() {
                            held.insert(mark.claim.source, mark.claim.until_us);
                        }
                    }
                    let now_us = pai_bus::monotonic_us();
                    held.retain(|_, until| *until > now_us);
                    for source in held.keys() {
                        let word = RingMarkDrawn {
                            source: source.clone(),
                            clock_id: CLOCK.to_owned(),
                            at_us: now_us,
                        };
                        let _ = said.publish_json(now_us, &word);
                    }
                }
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Ring {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A bridge on a port of its own, its bus and its lamp's runtime folder in a
/// scratch folder of its own.
struct Lamp {
    root: PathBuf,
    bus: Bus,
    run: PathBuf,
    address: SocketAddr,
}

impl Lamp {
    async fn start(before: impl FnOnce(&Bus, &Path)) -> Self {
        Self::start_with(before, None).await
    }

    /// With `library` as the lamp library deployed apps get (the one built
    /// in unless given).
    async fn start_with(
        before: impl FnOnce(&Bus, &Path),
        library: Option<Vec<(String, Vec<u8>)>>,
    ) -> Self {
        Self::start_configured(before, |config| {
            if let Some(library) = library {
                config.apps.library = library;
            }
        })
        .await
    }

    /// With its configuration as `configure` leaves it.
    async fn start_configured(
        before: impl FnOnce(&Bus, &Path),
        configure: impl FnOnce(&mut Config),
    ) -> Self {
        Self::start_until(before, configure, std::future::pending())
            .await
            .0
    }

    /// The same, a bridge that stops when `stop` completes: the handle ends
    /// once its `serve` has returned.
    async fn start_until(
        before: impl FnOnce(&Bus, &Path),
        configure: impl FnOnce(&mut Config),
        stop: impl std::future::Future<Output = ()> + Send + 'static,
    ) -> (Self, tokio::task::JoinHandle<std::io::Result<()>>) {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let root = PathBuf::from(format!(
            "/tmp/lbr-it-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bus")).unwrap();
        std::fs::create_dir_all(root.join("run")).unwrap();
        let bus = Bus::new(root.join("bus")).unwrap();
        let run = root.join("run");
        before(&bus, &run);
        let mut config = Config::new(bus.clone(), Sockets::under(&run));
        config.rescan = Duration::from_millis(100);
        config.camera_every = Duration::from_millis(20);
        // The kit on, and the ring's mark on this test's clock (a camera
        // test starts the ring's stand-in, `Ring`).
        config.kit = lamp_bridge::KitGate::new(|| true);
        config.clock_id = CLOCK.to_owned();
        config.apps.root = root.join("apps");
        config.unpublished_for = Duration::from_millis(300);
        configure(&mut config);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let served = tokio::spawn(lamp_bridge::serve(listener, config, stop));
        (
            Self {
                root,
                bus,
                run,
                address,
            },
            served,
        )
    }
}

impl Drop for Lamp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// What the bridge sends, read.
#[derive(Debug)]
enum Event {
    Json(Value),
    Data { subscription: u32, payload: Value },
    Response { call: u32, payload: Value },
}

struct Client {
    socket: WebSocketStream<TcpStream>,
    channels: Vec<Value>,
    services: Vec<Value>,
    info: Value,
    calls: u32,
}

impl Client {
    async fn connect(lamp: &Lamp) -> Self {
        Self::connect_to(lamp.address).await
    }

    /// A client of the bridge at `address`, once it listens.
    async fn connect_to(address: SocketAddr) -> Self {
        Self::with_names(address, pai_bus::compat::native_robot()).await
    }

    async fn with_names(address: SocketAddr, robot: bool) -> Self {
        let mut request = format!("ws://{address}/").into_client_request().unwrap();
        request.headers_mut().insert(
            "Sec-WebSocket-Protocol",
            "foxglove.websocket.v1".parse().unwrap(),
        );
        if robot {
            request
                .headers_mut()
                .insert("X-PAI-Names", "robot".parse().unwrap());
        }
        let until = Instant::now() + WAIT;
        let stream = loop {
            match TcpStream::connect(address).await {
                Ok(stream) => break stream,
                Err(error) => {
                    assert!(Instant::now() < until, "no bridge at {address}: {error}");
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        };
        let (socket, response) = tokio_tungstenite::client_async(request, stream)
            .await
            .unwrap();
        // Said back, as a browser requires.
        assert_eq!(
            response.headers()["sec-websocket-protocol"],
            "foxglove.websocket.v1"
        );
        let mut client = Self {
            socket,
            channels: Vec::new(),
            services: Vec::new(),
            info: Value::Null,
            calls: 0,
        };
        while client.info.is_null() || client.services.is_empty() {
            client.next().await;
        }
        client
    }

    /// The next thing the bridge sends; the channels and services it tells
    /// of are kept as they come.
    async fn next(&mut self) -> Event {
        loop {
            let message = tokio::time::timeout(WAIT, self.socket.next())
                .await
                .expect("the bridge says something in time")
                .expect("the connection is open")
                .unwrap();
            let event = match message {
                Message::Text(text) => Event::Json(serde_json::from_str(text.as_str()).unwrap()),
                Message::Binary(data) => match data[0] {
                    1 => Event::Data {
                        subscription: u32::from_le_bytes(data[1..5].try_into().unwrap()),
                        payload: serde_json::from_slice(&data[13..]).unwrap(),
                    },
                    3 => {
                        let length = u32::from_le_bytes(data[9..13].try_into().unwrap()) as usize;
                        assert_eq!(&data[13..13 + length], b"json");
                        Event::Response {
                            call: u32::from_le_bytes(data[5..9].try_into().unwrap()),
                            payload: serde_json::from_slice(&data[13 + length..]).unwrap(),
                        }
                    }
                    other => panic!("opcode {other}"),
                },
                _ => continue,
            };
            if let Event::Json(json) = &event {
                match json["op"].as_str() {
                    Some("serverInfo") => self.info = json.clone(),
                    Some("advertise") => {
                        self.channels
                            .extend(json["channels"].as_array().unwrap().clone());
                    }
                    Some("unadvertise") => {
                        let gone = json["channelIds"].as_array().unwrap().clone();
                        self.channels
                            .retain(|channel| !gone.contains(&channel["id"]));
                    }
                    Some("advertiseServices") => {
                        self.services
                            .extend(json["services"].as_array().unwrap().clone());
                    }
                    _ => {}
                }
            }
            return event;
        }
    }

    async fn send(&mut self, value: Value) {
        self.socket
            .send(Message::text(value.to_string()))
            .await
            .unwrap();
    }

    /// What the bridge says for `time`, taken in (its channels kept).
    async fn hear_for(&mut self, time: Duration) {
        let until = Instant::now() + time;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            if tokio::time::timeout(left, self.next()).await.is_err() {
                break;
            }
        }
    }

    fn has_channel(&self, topic: &str) -> bool {
        self.channels
            .iter()
            .any(|channel| channel["topic"] == topic)
    }

    /// Once the bridge has taken `topic`'s channel back.
    async fn without_channel(&mut self, topic: &str) {
        let until = Instant::now() + WAIT;
        while self.has_channel(topic) {
            assert!(Instant::now() < until, "{topic} is still a channel");
            let _ = tokio::time::timeout(Duration::from_millis(100), self.next()).await;
        }
    }

    /// One JSON message on the client's own channel `channel`.
    async fn publish(&mut self, channel: u32, value: Value) {
        let mut data = vec![1];
        data.extend_from_slice(&channel.to_le_bytes());
        data.extend_from_slice(value.to_string().as_bytes());
        self.socket.send(Message::binary(data)).await.unwrap();
    }

    /// The channel of `topic`, once the bridge has told of it.
    async fn channel(&mut self, topic: &str) -> Value {
        let until = Instant::now() + WAIT;
        loop {
            if let Some(channel) = self
                .channels
                .iter()
                .find(|channel| channel["topic"] == topic)
            {
                return channel.clone();
            }
            assert!(Instant::now() < until, "no channel {topic}");
            self.next().await;
        }
    }

    /// The channel of `topic` once the bridge tells it as `kind`
    /// (`lamp_kind`).
    async fn channel_of_kind(&mut self, topic: &str, kind: &str) -> Value {
        let until = Instant::now() + WAIT;
        loop {
            if let Some(channel) = self
                .channels
                .iter()
                .find(|channel| channel["topic"] == topic && channel["lamp_kind"] == kind)
            {
                return channel.clone();
            }
            let told: Vec<&Value> = self
                .channels
                .iter()
                .filter(|channel| channel["topic"] == topic)
                .collect();
            assert!(
                Instant::now() < until,
                "{topic} is not told as {kind}: {told:?}"
            );
            let _ = tokio::time::timeout(Duration::from_millis(100), self.next()).await;
        }
    }

    async fn subscribe(&mut self, subscription: u32, topic: &str) {
        let channel = self.channel(topic).await;
        self.send(json!({"op": "subscribe", "subscriptions": [{"id": subscription, "channelId": channel["id"]}]}))
            .await;
    }

    /// The next message of `subscription`.
    async fn data(&mut self, subscription: u32) -> Value {
        loop {
            if let Event::Data {
                subscription: of,
                payload,
            } = self.next().await
                && of == subscription
            {
                return payload;
            }
        }
    }

    /// `count` calls of `name` sent at once, then each one's answer, in the
    /// order sent.
    async fn call_many(
        &mut self,
        name: &str,
        request: Value,
        count: u32,
    ) -> Vec<Result<Value, String>> {
        let service = self
            .services
            .iter()
            .find(|service| service["name"] == name)
            .unwrap_or_else(|| panic!("no service {name}"))["id"]
            .as_u64()
            .unwrap() as u32;
        let first = self.calls + 1;
        for _ in 0..count {
            self.calls += 1;
            let mut data = vec![2];
            data.extend_from_slice(&service.to_le_bytes());
            data.extend_from_slice(&self.calls.to_le_bytes());
            data.extend_from_slice(&4u32.to_le_bytes());
            data.extend_from_slice(b"json");
            data.extend_from_slice(request.to_string().as_bytes());
            self.socket.send(Message::binary(data)).await.unwrap();
        }
        let mut answers = std::collections::BTreeMap::new();
        while answers.len() < count as usize {
            match self.next().await {
                Event::Response { call, payload } if call >= first => {
                    answers.insert(call, Ok(payload));
                }
                Event::Json(json) if json["op"] == "serviceCallFailure" => {
                    let call = json["callId"].as_u64().unwrap() as u32;
                    if call >= first {
                        answers.insert(call, Err(json["message"].as_str().unwrap().to_owned()));
                    }
                }
                _ => {}
            }
        }
        answers.into_values().collect()
    }

    /// A call of the service `name` sent, its answer not waited for: its
    /// service's id and its own.
    async fn send_call(&mut self, name: &str, request: Value) -> (u32, u32) {
        let service = self
            .services
            .iter()
            .find(|service| service["name"] == name)
            .unwrap_or_else(|| panic!("no service {name}"))["id"]
            .as_u64()
            .unwrap() as u32;
        self.calls += 1;
        let call = self.calls;
        let mut data = vec![2];
        data.extend_from_slice(&service.to_le_bytes());
        data.extend_from_slice(&call.to_le_bytes());
        data.extend_from_slice(&4u32.to_le_bytes());
        data.extend_from_slice(b"json");
        data.extend_from_slice(request.to_string().as_bytes());
        self.socket.send(Message::binary(data)).await.unwrap();
        (service, call)
    }

    /// A service call: `Ok` its response, `Err` the message of a
    /// `serviceCallFailure`.
    async fn call(&mut self, name: &str, request: Value) -> Result<Value, String> {
        let (service, call) = self.send_call(name, request).await;
        loop {
            match self.next().await {
                Event::Response { call: of, payload } if of == call => return Ok(payload),
                Event::Json(json)
                    if json["op"] == "serviceCallFailure" && json["callId"] == call =>
                {
                    assert_eq!(json["serviceId"], service);
                    return Err(json["message"].as_str().unwrap().to_owned());
                }
                _ => {}
            }
        }
    }
}

#[tokio::test]
async fn a_client_lists_the_topics_subscribes_and_gets_the_kept_value_then_new_ones() {
    let declared = Declaration::new("test_msgs/State", 1, Kind::Latest);
    let lamp = Lamp::start(|bus, _| {
        let mut state = bus
            .publisher_declared("test/state", &declared, "fixture")
            .unwrap();
        state.publish_json(1, &json!({"n": 1})).unwrap();
    })
    .await;
    let mut client = Client::connect(&lamp).await;
    assert_eq!(
        client.info["capabilities"],
        json!(["clientPublish", "services"])
    );
    assert_eq!(client.info["supportedEncodings"], json!(["json"]));
    let channel = client.channel("test/state").await;
    assert_eq!(channel["encoding"], "json");
    assert_eq!(channel["schemaName"], "test_msgs/State");
    assert_eq!(channel["schemaEncoding"], "jsonschema");
    assert_eq!(channel["schema"], r#"{"type":"object"}"#);
    assert_eq!(channel["lamp_kind"], "latest");
    let camera = client.channel("camera/jpeg").await;
    assert_eq!(camera["schemaName"], "foxglove.CompressedImage");
    assert_eq!(camera["lamp_kind"], "event");
    assert_eq!(
        client.channel("think/slow/events").await["lamp_kind"],
        "event"
    );
    let names: Vec<&str> = client
        .services
        .iter()
        .map(|service| service["name"].as_str().unwrap())
        .collect();
    for name in [
        "voice/say",
        "body/mood",
        "think/fast",
        "think/slow",
        "robot/socket",
    ] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }

    client.subscribe(1, "test/state").await;
    assert_eq!(
        client.data(1).await,
        json!({"n": 1}),
        "the kept value first"
    );
    // A new value, published until it comes: the bus's publisher finds a new
    // subscriber at its next look, at most 200 ms on.
    let mut state = lamp
        .bus
        .publisher_declared("test/state", &declared, "fixture")
        .unwrap();
    let until = Instant::now() + WAIT;
    let mut seen = json!(null);
    while seen != json!({"n": 2}) && Instant::now() < until {
        state.publish_json(2, &json!({"n": 2})).unwrap();
        if let Ok(Event::Data { payload, .. }) =
            tokio::time::timeout(Duration::from_millis(100), client.next()).await
        {
            seen = payload;
        }
    }
    assert_eq!(seen, json!({"n": 2}));

    // A topic that comes later is told of at the next look.
    let mut later = lamp
        .bus
        .publisher("test/later", Kind::Event, "fixture")
        .unwrap();
    later.publish_json(1, &json!(true)).unwrap();
    let later = client.channel("test/later").await;
    assert_eq!(later["schemaName"], "json");
    assert_eq!(later["lamp_kind"], "unknown", "undeclared");
}

/// A client's own channel on `topic`, its id `id`, of `lamp_kind` if given.
fn advertise(id: u32, topic: &str, kind: Option<&str>) -> Value {
    let mut channel = json!({"id": id, "topic": topic, "encoding": "json", "schemaName": "json"});
    if let Some(kind) = kind {
        channel["lamp_kind"] = json!(kind);
    }
    json!({"op": "advertise", "channels": [channel]})
}

/// Tutorial 04 as a program runs it (`sdk/guide/tutorials/04-publish.md`): a
/// connection of its own, "ready" published at once on a new topic,
/// `listen` as soon as its channel is advertised, then `wanted` published
/// and read back within 5 s. How long from the first publish to the
/// channel, and whether `wanted` came back.
async fn tutorial_04(lamp: &Lamp, run: u32) -> (Duration, bool) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    let topic = format!("tutorial/hello/run_{:08x}{run:04x}", nanos);
    let mut program = Client::connect(lamp).await;
    program.send(advertise(1, &topic, None)).await;
    let began = Instant::now();
    program.publish(1, json!({"stage": "ready"})).await;
    program.subscribe(2, &topic).await;
    let waited = began.elapsed();
    let wanted = json!({"stage": "wanted", "run": run});
    program.publish(1, wanted.clone()).await;
    let until = Instant::now() + Duration::from_secs(5);
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match tokio::time::timeout(left, program.next()).await {
            Ok(Event::Data {
                subscription: 2,
                payload,
            }) if payload == wanted => return (waited, true),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    (waited, false)
}

/// Rc2 on a lamp (bridge `984ca4e500`): one run of tutorial 04 in twenty
/// waited 5 s for `wanted` and got nothing. Its `listen` came 149 ms after
/// "ready", within the 200 ms its publisher went on with the subscribers it
/// had read then, before the bridge's reader for the `listen` was there.
/// Each message of a client now reads them again; 200 runs, none lost, the
/// bus read every 100 ms as in the other tests.
#[tokio::test]
async fn a_message_after_a_listen_always_reaches_it() {
    let lamp = Lamp::start(|_, _| {}).await;
    let mut lost = Vec::new();
    for run in 0..200 {
        // Each loss waits its 5 s: three say enough.
        if !tutorial_04(&lamp, run).await.1 {
            lost.push(run);
            if lost.len() == 3 {
                break;
            }
        }
    }
    assert!(lost.is_empty(), "runs that lost wanted: {lost:?}");
}

/// The same 200 runs with the bridge's own read of the bus 10 s away: a
/// topic a client publishes on is advertised to every client at once, so
/// `listen` begins within 100 ms of the first publish (0.8 to 1.8 s on the
/// lamp before, a rescan's), and nothing is lost.
#[tokio::test]
async fn tutorial_04_is_advertised_at_once_and_never_loses_its_message() {
    let lamp =
        Lamp::start_configured(|_, _| {}, |config| config.rescan = Duration::from_secs(10)).await;
    let (mut waits, mut lost) = (Vec::new(), Vec::new());
    for run in 0..200 {
        let (waited, heard) = tutorial_04(&lamp, run).await;
        // Never a read of the bus away (10 s here).
        assert!(
            waited < Duration::from_secs(2),
            "run {run}: listen began {waited:?} after the first publish"
        );
        waits.push(waited);
        if !heard {
            lost.push(run);
            if lost.len() == 3 {
                break;
            }
        }
    }
    assert!(lost.is_empty(), "runs that lost wanted: {lost:?}");
    waits.sort();
    let (median, worst) = (waits[100], waits[199]);
    eprintln!("tutorial 04: first publish to listen, median {median:?}, worst {worst:?}");
    assert!(
        median < Duration::from_millis(100),
        "median {median:?}, worst {worst:?}"
    );
}

/// The rc1 developer run (a lamp went from 118 to 145 topics in an hour of
/// tutorials): a topic a client brings onto the bus goes from the channels
/// once no client publishes on it (here 300 ms after, 10 s on a lamp),
/// though one client going leaves it while another publishes; advertised
/// again, it is a channel again.
#[tokio::test]
async fn a_topic_a_client_made_goes_once_no_client_publishes_on_it() {
    let lamp = Lamp::start(|_, _| {}).await;
    let mut watcher = Client::connect(&lamp).await;
    let mut maker = Client::connect(&lamp).await;
    maker.send(advertise(1, "kit/made", None)).await;
    maker.publish(1, json!({"n": 1})).await;
    watcher.channel("kit/made").await;
    let mut other = Client::connect(&lamp).await;
    other.send(advertise(4, "kit/made", None)).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    drop(maker);
    watcher.hear_for(Duration::from_millis(1_000)).await;
    assert!(
        watcher.has_channel("kit/made"),
        "another client publishes on it"
    );
    // Unadvertised by its last client: gone.
    other
        .send(json!({"op": "unadvertise", "channelIds": [4]}))
        .await;
    watcher.without_channel("kit/made").await;
    // Advertised again, a channel again; its client gone, gone again.
    let mut again = Client::connect(&lamp).await;
    again.send(advertise(7, "kit/made", None)).await;
    watcher.channel("kit/made").await;
    drop(again);
    watcher.without_channel("kit/made").await;
    drop(other);
}

/// A topic that was on the bus before a client published on it is never
/// taken from the channels for that client's going.
#[tokio::test]
async fn a_topic_on_the_bus_before_stays_when_its_client_goes() {
    let lamp = Lamp::start(|bus, _| {
        let state = Declaration::new("test_msgs/State", 1, Kind::Latest);
        let mut kept = bus
            .publisher_declared("test/state", &state, "fixture")
            .unwrap();
        kept.publish_json(1, &json!({"n": 1})).unwrap();
    })
    .await;
    let mut watcher = Client::connect(&lamp).await;
    watcher.channel("test/state").await;
    let mut client = Client::connect(&lamp).await;
    client.send(advertise(1, "test/state", None)).await;
    client.publish(1, json!({"n": 2})).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    drop(client);
    watcher.hear_for(Duration::from_millis(1_000)).await;
    assert!(watcher.has_channel("test/state"));
}

/// A topic a program made and declared `latest` is its state: its channel
/// and kept value stay once its last publisher goes (a tester's `pai pub
/// --latest` value was gone 12 s after). One declared `event` still goes,
/// as an undeclared one does.
#[tokio::test]
async fn a_latest_topic_a_client_made_stays_once_its_publisher_goes() {
    let lamp = Lamp::start(|_, _| {}).await;
    let mut watcher = Client::connect(&lamp).await;
    let mut program = Client::connect(&lamp).await;
    program.send(advertise(1, "kit/kept", Some("latest"))).await;
    program.send(advertise(2, "kit/said", Some("event"))).await;
    program.publish(1, json!({"n": 1})).await;
    program.publish(2, json!({"n": 2})).await;
    watcher.channel_of_kind("kit/kept", "latest").await;
    watcher.channel_of_kind("kit/said", "event").await;
    drop(program);
    // The event topic goes 300 ms after here (10 s on a lamp); the latest
    // one stays well past that.
    watcher.without_channel("kit/said").await;
    watcher.hear_for(Duration::from_millis(1_000)).await;
    assert!(watcher.has_channel("kit/kept"), "the latest topic stays");
    // And its value is given to a new listener.
    let mut later = Client::connect(&lamp).await;
    later.subscribe(1, "kit/kept").await;
    assert_eq!(later.data(1).await, json!({"n": 1}));
}

/// Programs share a state: a client may advertise its own topic as
/// `latest`, and a client that subscribes later gets its newest value at
/// once. A topic declared otherwise, or a kind that isn't one, is refused.
#[tokio::test]
async fn a_client_may_advertise_a_topic_that_keeps_its_newest_value() {
    let lamp = Lamp::start(|bus, _| {
        let said = Declaration::new("test_msgs/Said", 1, Kind::Event);
        drop(
            bus.publisher_declared("test/said", &said, "fixture")
                .unwrap(),
        );
        let state = Declaration::new("test_msgs/State", 1, Kind::Latest);
        drop(
            bus.publisher_declared("test/state", &state, "fixture")
                .unwrap(),
        );
    })
    .await;
    let mut maker = Client::connect(&lamp).await;
    maker.send(advertise(1, "kit/mode", Some("latest"))).await;
    maker.publish(1, json!({"mode": "focus"})).await;
    maker.publish(1, json!({"mode": "break"})).await;
    let mut reader = Client::connect(&lamp).await;
    reader.channel("kit/mode").await;
    reader.subscribe(5, "kit/mode").await;
    assert_eq!(reader.data(5).await, json!({"mode": "break"}));
    for (channel, why) in [
        (
            advertise(2, "test/said", Some("latest")),
            "test/said is declared event: it keeps no value",
        ),
        (
            advertise(3, "test/state", Some("event")),
            "test/state is declared latest: it keeps its value",
        ),
        (
            advertise(4, "kit/other", Some("sometimes")),
            "channel 4: lamp_kind is latest or event, not sometimes",
        ),
    ] {
        maker.send(channel).await;
        assert_eq!(status(&mut maker).await, why);
    }
}

/// The pre-read of rc2 (#9491), as a program on one connection runs it: a
/// state published as `latest` on a topic it makes, a first listener kept
/// open, `latest()`, then a second listener. A library holds one
/// subscription to a topic on a connection, and gives `latest()` and a
/// second listener the newest message it had only from a topic told as
/// `latest` (rc2 told `unknown`: None, and nothing). So the topic is
/// declared as asked, and told so to this connection and every other. And
/// a second subscription to it, or one again, is given the kept value
/// first, as a fresh one is.
#[tokio::test]
async fn a_programs_latest_topic_is_told_as_latest_and_every_listener_gets_its_value() {
    let lamp = Lamp::start(|_, _| {}).await;
    let mut program = Client::connect(&lamp).await;
    program
        .send(advertise(1, "kit/state", Some("latest")))
        .await;
    program.publish(1, json!({"n": 7})).await;
    // The first listener, kept open.
    let channel = program.channel_of_kind("kit/state", "latest").await;
    assert_eq!(channel["schemaName"], "kit/Json", "{channel}");
    let subscribe = |id: u32| json!({"op": "subscribe", "subscriptions": [{"id": id, "channelId": channel["id"]}]});
    program.send(subscribe(1)).await;
    assert_eq!(program.data(1).await, json!({"n": 7}));
    // `latest()`, and a second listener on the same connection.
    program.send(subscribe(2)).await;
    assert_eq!(program.data(2).await, json!({"n": 7}));
    // A listener again, once both let go.
    program
        .send(json!({"op": "unsubscribe", "subscriptionIds": [1, 2]}))
        .await;
    program.send(subscribe(3)).await;
    assert_eq!(program.data(3).await, json!({"n": 7}));
    // Another connection: the same kind and value; the other kind is
    // refused, as on any declared topic.
    let mut other = Client::connect(&lamp).await;
    other.channel_of_kind("kit/state", "latest").await;
    other.send(subscribe(1)).await;
    assert_eq!(other.data(1).await, json!({"n": 7}));
    other.send(advertise(1, "kit/state", Some("event"))).await;
    assert_eq!(
        status(&mut other).await,
        "kit/state is declared latest: it keeps its value"
    );
}

/// Only a topic clients made is declared for a client's ask: one the lamp
/// had before is left as its programs leave it, so none of them is ever
/// refused over a client's kind. A topic a client made without asking is
/// declared when a client asks later.
#[tokio::test]
async fn only_a_topic_clients_made_is_declared_as_they_ask() {
    let lamp = Lamp::start(|_, _| {}).await;
    // A lamp program listens on a topic nobody has declared yet.
    let _listening = lamp.bus.subscribe("test/cmd", "fixture").unwrap();
    let mut client = Client::connect(&lamp).await;
    client.send(advertise(1, "test/cmd", Some("latest"))).await;
    client.publish(1, json!({"go": true})).await;
    client.send(advertise(2, "kit/again", None)).await;
    client.publish(2, json!({"n": 1})).await;
    client.channel_of_kind("test/cmd", "unknown").await;
    client.channel_of_kind("kit/again", "unknown").await;
    assert_eq!(lamp.bus.declaration("test/cmd").unwrap(), None);
    // Asked for as `latest` later, by another program.
    let mut later = Client::connect(&lamp).await;
    later.send(advertise(1, "kit/again", Some("latest"))).await;
    later.publish(1, json!({"n": 2})).await;
    later.channel_of_kind("kit/again", "latest").await;
    let declared = lamp.bus.declaration("kit/again").unwrap().unwrap();
    assert_eq!(
        (declared.type_name.as_str(), declared.kind),
        ("kit/Json", Kind::Latest)
    );
}

/// What stays on the lamp never leaves it through the bridge (#7685, #7757):
/// each topic of `pai_msgs::STAYS_ON_THE_LAMP`, published on the bus with a
/// kept value, is never a channel, so no client can subscribe to it, while
/// the topic beside it is one.
#[tokio::test]
async fn what_stays_on_the_lamp_is_never_a_channel() {
    let lamp = Lamp::start(|bus, _| {
        for topic in pai_msgs::STAYS_ON_THE_LAMP {
            let mut kept = bus.publisher(topic, Kind::Latest, "fixture").unwrap();
            kept.publish_json(1, &json!({"kept": "on the lamp"}))
                .unwrap();
        }
        let mut beside = bus
            .publisher("test/beside", Kind::Latest, "fixture")
            .unwrap();
        beside.publish_json(1, &json!({"n": 1})).unwrap();
    })
    .await;
    let mut client = Client::connect(&lamp).await;
    client.channel("test/beside").await;
    // Past a few of the bridge's reads of the bus.
    client.hear_for(Duration::from_millis(500)).await;
    for topic in pai_msgs::STAYS_ON_THE_LAMP {
        assert!(!client.has_channel(topic), "{topic} is a channel");
    }
}

/// Nor does a client publish on what stays on the lamp: the lamp's own parts
/// alone tell it, and one a client wrote would be taken as theirs (the
/// voice's "why did you do that?" reads what the lamp did).
#[tokio::test]
async fn no_client_publishes_on_what_stays_on_the_lamp() {
    let lamp = Lamp::start(|_, _| {}).await;
    let mut client = Client::connect(&lamp).await;
    for (id, topic) in (1..).zip(pai_msgs::STAYS_ON_THE_LAMP) {
        client.send(advertise(id, topic, Some("event"))).await;
        assert_eq!(
            status(&mut client).await,
            format!("{topic} stays on the lamp: no client publishes on it")
        );
        assert_eq!(lamp.bus.declaration(topic).unwrap(), None);
    }
}

/// What Mood felt stays on the lamp though its state leaves it (#1671,
/// `pai_msgs::FIELDS_STAY_ON_THE_LAMP`): a client subscribed to
/// `mood/state` gets the kept value and a new one with every other field,
/// and never `felt`.
#[tokio::test]
async fn what_mood_felt_never_reaches_a_client() {
    let felt = |n: u64| json!({"energy": 0.4, "warmth": 0.6, "n": n, "felt": {"kind": "low", "until_us": 9}});
    let lamp = Lamp::start(|bus, _| {
        let mut state = bus
            .publisher(pai_msgs::MoodState::TOPIC, Kind::Latest, "mood")
            .unwrap();
        state.publish_json(1, &felt(1)).unwrap();
    })
    .await;
    let mut client = Client::connect(&lamp).await;
    client.channel(pai_msgs::MoodState::TOPIC).await;
    client.subscribe(1, pai_msgs::MoodState::TOPIC).await;
    assert_eq!(
        client.data(1).await,
        json!({"energy": 0.4, "warmth": 0.6, "n": 1}),
        "the kept value, without felt"
    );
    let mut state = lamp
        .bus
        .publisher(pai_msgs::MoodState::TOPIC, Kind::Latest, "mood")
        .unwrap();
    let until = Instant::now() + WAIT;
    let mut seen = json!(null);
    while seen["n"] != json!(2) && Instant::now() < until {
        state.publish_json(2, &felt(2)).unwrap();
        if let Ok(Event::Data { payload, .. }) =
            tokio::time::timeout(Duration::from_millis(100), client.next()).await
        {
            seen = payload;
        }
    }
    assert_eq!(seen, json!({"energy": 0.4, "warmth": 0.6, "n": 2}));
}

/// A topic of the lamp's own catalogue that isn't on the bus yet (after a
/// boot, or a part that is off) is never declared for a client's ask:
/// pai-bus has no undeclare, so the part's own publisher would be refused
/// until a reboot. The client still publishes on it, undeclared.
#[tokio::test]
async fn a_lamp_topic_not_yet_on_the_bus_is_never_declared_for_a_client() {
    let topic = pai_msgs::JointState::TOPIC;
    assert!(pai_msgs::declaration_of(topic).is_some());
    let lamp = Lamp::start(|_, _| {}).await;
    assert!(
        lamp.bus
            .topics()
            .unwrap()
            .iter()
            .all(|found| found.name != topic)
    );
    let mut client = Client::connect(&lamp).await;
    client.send(advertise(1, topic, Some("latest"))).await;
    client.publish(1, json!({"name": []})).await;
    client.channel_of_kind(topic, "unknown").await;
    assert_eq!(lamp.bus.declaration(topic).unwrap(), None);
}

#[tokio::test]
async fn body_targets_have_the_product_type_and_age_even_on_first_advertisement() {
    use pai_msgs::body_command::{GAZE_TOPIC, MOOD_TOPIC};
    let lamp = Lamp::start(|_, _| {}).await;
    let mut client = Client::connect(&lamp).await;
    for (id, topic, payload) in [
        (1, GAZE_TOPIC, json!({"face":null})),
        (2, MOOD_TOPIC, json!({"mood":"reading","level":0})),
    ] {
        let mut heard = lamp.bus.subscribe(topic, "fixture").unwrap();
        client.send(advertise(id, topic, None)).await;
        client.publish(id, payload.clone()).await;
        let msg = tokio::task::spawn_blocking(move || heard.recv(WAIT).unwrap().unwrap())
            .await
            .unwrap();
        assert_eq!(msg.header.kind, Kind::Latest);
        assert_eq!(msg.header.expires_ms, Some(250));
        assert_eq!(
            msg.header.type_name,
            Some(pai_msgs::declaration_of(topic).unwrap().type_name)
        );
        assert_eq!(msg.json().unwrap(), payload);
    }
}

#[tokio::test]
async fn a_client_publish_goes_on_the_bus_as_the_bridge() {
    let lamp = Lamp::start(|bus, _| {
        // Declared latest: what the client sends there is kept.
        let kept = Declaration::new("test_msgs/Kept", 1, Kind::Latest);
        drop(
            bus.publisher_declared("test/kept", &kept, "fixture")
                .unwrap(),
        );
    })
    .await;
    let mut heard = lamp.bus.subscribe("test/cmd", "fixture").unwrap();
    let mut client = Client::connect(&lamp).await;
    client
        .send(json!({"op": "advertise", "channels": [
            {"id": 1, "topic": "test/cmd", "encoding": "json", "schemaName": "json"},
            {"id": 2, "topic": "test/kept", "encoding": "json", "schemaName": "json"},
        ]}))
        .await;
    let publish = |channel: u32, value: Value| {
        let mut data = vec![1];
        data.extend_from_slice(&channel.to_le_bytes());
        data.extend_from_slice(value.to_string().as_bytes());
        Message::binary(data)
    };
    client
        .socket
        .send(publish(1, json!({"x": 1})))
        .await
        .unwrap();
    client
        .socket
        .send(publish(2, json!({"y": 2})))
        .await
        .unwrap();
    let message = tokio::task::spawn_blocking(move || heard.recv(WAIT).unwrap().unwrap())
        .await
        .unwrap();
    assert_eq!(message.header.source, "bridge");
    assert_eq!(message.header.kind, Kind::Event);
    assert_eq!(message.json().unwrap(), json!({"x": 1}));
    let until = Instant::now() + WAIT;
    let kept = loop {
        if let Some(kept) = lamp.bus.latest("test/kept").unwrap() {
            break kept;
        }
        assert!(Instant::now() < until, "nothing kept");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(kept.header.source, "bridge");
    assert_eq!(kept.header.kind, Kind::Latest);
    assert_eq!(kept.json().unwrap(), json!({"y": 2}));
}

/// Fill the datagram queue at `path` until a fresh sender, too, is refused
/// at once. On Linux a sender's own send buffer can run out long before the
/// receiver's queue (the ARM64 runner: 278 from one sender, then a fresh
/// socket still sent), so one sender's refusal says nothing of the bridge's
/// own new socket. Every sender is kept, with what it queued.
fn fill_queue(path: &Path) -> Vec<UnixDatagram> {
    let mut senders = Vec::new();
    for _ in 0..1_000 {
        let fresh = UnixDatagram::unbound().unwrap();
        fresh.set_nonblocking(true).unwrap();
        if fresh.send_to(b"{}", path).is_err() {
            return senders;
        }
        while fresh.send_to(b"{}", path).is_ok() {}
        senders.push(fresh);
    }
    panic!("a fresh sender was never refused");
}

/// A stream socket at `path` that answers each connection with what
/// `answer` makes of the line it read, then closes; each line read goes to
/// the test.
fn fake_stream(
    path: &Path,
    answer: impl Fn(&str) -> String + Send + 'static,
) -> std::sync::mpsc::Receiver<String> {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let listener = UnixListener::bind(path).unwrap();
    let (tell, told) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let _ = stream.write_all(answer(line.trim_end()).as_bytes());
            let _ = tell.send(line.trim_end().to_owned());
        }
    });
    told
}

#[tokio::test]
async fn the_services_reach_the_lamps_sockets() {
    let lamp = Lamp::start(|_, _| {}).await;
    let sockets = Sockets::under(&lamp.run);
    let said = fake_stream(&sockets.say, |line| {
        if line.contains("refuse me") {
            "{\"outcome\":\"refused\",\"why\":\"priority is 0 to 9\"}\n".into()
        } else {
            "{\"event\":\"begun\",\"at_us\":42}\n{\"outcome\":\"spoken\"}\n".into()
        }
    });
    std::fs::create_dir_all(sockets.mood.parent().unwrap()).unwrap();
    let mood = UnixDatagram::bind(&sockets.mood).unwrap();
    // One of the kit's sockets (`Sockets::streams`), the skills' calls.
    let echo = sockets.skills.join("call.sock");
    let echoed = fake_stream(&echo, |line| format!("{line}\nplain words\n"));
    let thought = fake_stream(&sockets.think_fast, |_| {
        "{\"text\":\"Hello there.\"}\n".into()
    });
    let mut client = Client::connect(&lamp).await;

    // voice/say: the bridge's skill, the voice's required expiry and the
    // words as written added, the begun line passed over, the outcome
    // returned.
    assert_eq!(
        client.call("voice/say", json!({"text": "Hello"})).await,
        Ok(json!({"outcome": "spoken"}))
    );
    let line: Value = serde_json::from_str(&said.recv_timeout(WAIT).unwrap()).unwrap();
    assert_eq!(
        line,
        json!({"skill": "bridge", "text": "Hello", "expires_in_ms": 30000, "exact": true})
    );
    // The caller's own `exact` stands, and a say with no text gets none.
    client
        .call("voice/say", json!({"text": "Your way", "exact": false}))
        .await
        .unwrap();
    let line: Value = serde_json::from_str(&said.recv_timeout(WAIT).unwrap()).unwrap();
    assert_eq!(line["exact"], json!(false));
    client
        .call("voice/say", json!({"cue": "hum"}))
        .await
        .unwrap();
    let line: Value = serde_json::from_str(&said.recv_timeout(WAIT).unwrap()).unwrap();
    assert_eq!(
        line,
        json!({"skill": "bridge", "cue": "hum", "expires_in_ms": 30000})
    );
    // The voice's own refusal is its answer: a response, not a failure.
    assert_eq!(
        client.call("voice/say", json!({"text": "refuse me"})).await,
        Ok(json!({"outcome": "refused", "why": "priority is 0 to 9"}))
    );
    said.recv_timeout(WAIT).unwrap();

    // body/mood: one datagram, as given.
    assert_eq!(
        client.call("body/mood", json!({"gesture": "nod"})).await,
        Ok(json!({"sent": true}))
    );
    let mut datagram = [0; 256];
    let read = mood.recv(&mut datagram).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&datagram[..read]).unwrap(),
        json!({"gesture": "nod"})
    );
    // No body running: no socket, and the call fails saying so.
    assert_eq!(
        client.call("body/gaze", json!({"face": null})).await,
        Err("no such socket".to_owned())
    );

    // robot/socket: one of the kit's stream sockets, every reply line.
    assert_eq!(
        client
            .call(
                "robot/socket",
                json!({"path": echo, "line": {"op": "status"}})
            )
            .await,
        Ok(json!({"lines": [{"op": "status"}, "plain words"]}))
    );
    assert_eq!(echoed.recv_timeout(WAIT).unwrap(), r#"{"op":"status"}"#);
    assert_eq!(
        client
            .call(
                "robot/socket",
                json!({"path": sockets.actions.join("call.sock"), "line": {}})
            )
            .await,
        Err("no such socket".to_owned())
    );
    assert_eq!(
        client.call("schedule/call", json!({"op": "status"})).await,
        Err("no such socket".to_owned())
    );
    // Memory is not open to the kit in this cut, whatever its socket.
    assert_eq!(
        client.call("memory/call", json!({"op": "status"})).await,
        Err("memory isn't open to the kit yet".to_owned())
    );

    // think/fast: one line to the think socket, its answer back.
    assert_eq!(
        client
            .call(
                "think/fast",
                json!({"prompt": "A warm hello", "system": "Be brief."})
            )
            .await,
        Ok(json!({"text": "Hello there."}))
    );
    let line: Value = serde_json::from_str(&thought.recv_timeout(WAIT).unwrap()).unwrap();
    assert_eq!(
        line,
        json!({"prompt": "A warm hello", "system": "Be brief."})
    );
    // The explicit bare/persona choices pass through without being defaulted
    // in the bridge; Tasks owns the default and strict boolean validation.
    for persona in [false, true] {
        let asked = json!({"prompt":"A warm hello", "system":"Be brief.", "persona":persona});
        assert_eq!(
            client.call("think/fast", asked.clone()).await,
            Ok(json!({"text":"Hello there."}))
        );
        let line: Value = serde_json::from_str(&thought.recv_timeout(WAIT).unwrap()).unwrap();
        assert_eq!(line, asked);
    }
    // think/slow: unavailable Tasks fails the call, never admitting a job.
    assert_eq!(
        client
            .call("think/slow", json!({"task": "Check the weather"}))
            .await,
        Err("tasks refused or did not answer: unavailable".to_owned())
    );
}

#[tokio::test]
async fn the_bridge_fails_a_call_it_cannot_carry() {
    let lamp = Lamp::start(|_, _| {}).await;
    // A socket that takes the line and never answers.
    let silent = lamp.run.join("pai-schedule/call.sock");
    std::fs::create_dir_all(silent.parent().unwrap()).unwrap();
    let listener = UnixListener::bind(&silent).unwrap();
    thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            held.push(stream);
        }
    });
    let mut client = Client::connect(&lamp).await;
    assert_eq!(
        client
            .call(
                "robot/socket",
                json!({"path": silent, "line": {}, "timeout_ms": 200})
            )
            .await,
        Err("no reply line within 200 ms".to_owned())
    );
    assert_eq!(
        client.call("robot/socket", json!({"line": {}})).await,
        Err("path is the socket's absolute path".to_owned())
    );
    assert_eq!(
        client
            .call("voice/say", json!(["not", "an", "object"]))
            .await,
        Err("the request is not a JSON object".to_owned())
    );
    assert_eq!(
        client.call("actions/tools", json!({})).await,
        Err("no such file".to_owned())
    );
}

/// `camera/image` said now as `publisher` says it, for `path` of `size`,
/// captured 5 ms before: its stamp.
fn say_image(publisher: &mut pai_bus::Publisher, path: &Path, size: (u32, u32)) -> f64 {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
        - 0.005;
    publisher
        .publish_json(
            pai_bus::monotonic_us(),
            &json!({"path": path, "width": size.0, "height": size.1, "encoding": "jpeg", "stamp": stamp}),
        )
        .unwrap();
    stamp
}

fn image_publisher(bus: &Bus, source: &str) -> pai_bus::Publisher {
    bus.publisher_declared(
        pai_msgs::ImageRef::TOPIC,
        &pai_msgs::ImageRef::declaration(),
        source,
    )
    .unwrap()
}

/// A JPEG `width` by `height` of a smooth pattern, baseline, as pai-control's
/// tests make one: the camera's frame, for a test that has no camera.
fn camera_frame(width: u32, height: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            pixels.extend([
                ((x + y) % 256) as u8,
                64 + (x % 128) as u8,
                64 + (y % 128) as u8,
            ]);
        }
    }
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 77)
        .encode(
            &pixels,
            width as u16,
            height as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .unwrap();
    out
}

/// A `camera/jpeg` message's JPEG.
fn jpeg_of(image: &Value) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(image["data"].as_str().unwrap())
        .unwrap()
}

#[tokio::test]
async fn the_camera_channel_carries_the_eyes_newest_frame_as_the_camera_made_it_as_base64_jpeg() {
    let lamp = Lamp::start(|_, _| {}).await;
    let _ring = Ring::start(&lamp.bus);
    let folder = Sockets::under(&lamp.run).camera_image;
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(lamp_bridge::camera_topic::FILE);
    let frame = camera_frame(1_280, 960);
    std::fs::write(&file, &frame).unwrap();
    let mut eyes = image_publisher(&lamp.bus, "eyes");
    let stamp = say_image(&mut eyes, &file, (1_280, 960));
    let mut client = Client::connect(&lamp).await;
    client.subscribe(7, "camera/jpeg").await;
    let image = client.data(7).await;
    assert_eq!(image["format"], "jpeg");
    assert_eq!(image["frame_id"], "camera");
    // When the camera took it.
    let at = image["timestamp"]["sec"].as_f64().unwrap()
        + image["timestamp"]["nsec"].as_f64().unwrap() / 1e9;
    assert!((at - stamp).abs() < 2e-6, "{at} {stamp}");
    // The camera's own bytes, at its own 1280 by 960.
    let data = jpeg_of(&image);
    assert_eq!(data, frame);
    assert_eq!(
        lamp_bridge::camera_topic::jpeg_size(&data),
        Some((1_280, 960))
    );
}

/// The next status message the bridge sends this client, its words.
async fn status(client: &mut Client) -> String {
    loop {
        if let Event::Json(json) = client.next().await
            && json["op"] == "status"
        {
            return json["message"].as_str().unwrap().to_owned();
        }
    }
}

#[tokio::test]
async fn a_client_that_never_reads_stays_within_its_budget_while_others_receive() {
    const LAST: u64 = 699;
    let declared = Declaration::new("test_msgs/Big", 1, Kind::Latest);
    let lamp = Lamp::start(|_, _| {}).await;
    let mut publisher = lamp
        .bus
        .publisher_declared("test/big", &declared, "fixture")
        .unwrap();
    publisher
        .publish_json(1, &json!({"seq": 0, "pad": ""}))
        .unwrap();
    let mut stalled = Client::connect(&lamp).await;
    stalled.subscribe(1, "test/big").await;
    let mut reader = Client::connect(&lamp).await;
    reader.subscribe(1, "test/big").await;
    // The reader reads all along; the stalled client reads nothing yet.
    let reading = tokio::spawn(async move { while reader.data(1).await["seq"] != LAST {} });
    tokio::time::sleep(Duration::from_millis(300)).await;
    // About 38 MB, as fast as the bus takes it.
    tokio::task::spawn_blocking(move || {
        let pad = "x".repeat(55_000);
        for seq in 1..=LAST {
            let message = json!({"seq": seq, "pad": pad});
            while publisher.publish_json(seq, &message).is_err() {
                thread::sleep(Duration::from_millis(2));
            }
        }
    })
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(30), reading)
        .await
        .expect("the reading client got every topic's newest")
        .unwrap();
    // What waited for the stalled client: within its budget and the
    // sockets' own buffers, then the newest, and a word that some went.
    let (mut bytes, mut newest, mut told) = (0usize, 0, false);
    while let Ok(event) = tokio::time::timeout(Duration::from_secs(1), stalled.next()).await {
        match event {
            Event::Data { payload, .. } => {
                bytes += payload["pad"].as_str().unwrap().len();
                newest = payload["seq"].as_u64().unwrap();
            }
            Event::Json(json) if json["op"] == "status" => {
                told |= json["message"]
                    .as_str()
                    .unwrap()
                    .contains("dropped while 8 MiB wait for it");
            }
            _ => {}
        }
    }
    assert!(
        bytes < 24 * 1024 * 1024,
        "{bytes} bytes waited for a client that read nothing"
    );
    assert_eq!(newest, LAST, "the newest came last");
    assert!(told, "told once that messages were dropped");
}

/// `robot/socket` reaches only the kit's own sockets (`Sockets::streams`):
/// root's helpers, which restart the lamp or change its Wi-Fi, keys,
/// settings, apps or skills, are refused before anything connects to them,
/// as is a kit socket's path that climbs out with `..` (the laptop team's
/// read of #9438, 3 Dec). A kit socket still answers.
#[tokio::test]
async fn lamp_socket_reaches_only_the_kits_sockets() {
    let lamp = Lamp::start(|_, _| {}).await;
    let helpers = [
        "lampos-keeper-restart/restart.sock",
        "lampos-setup-wifi/wifi.sock",
        "lampos-setup-keys/keys.sock",
        "lampos-setup-change/change.sock",
        "lampos-apps-manage/manage.sock",
        "pai-skills-manage/manage.sock",
    ];
    let told: Vec<_> = helpers
        .iter()
        .map(|helper| fake_stream(&lamp.run.join(helper), |_| "{\"ok\":true}\n".into()))
        .collect();
    let schedule = fake_stream(&lamp.run.join("pai-schedule/call.sock"), |_| {
        "{\"ok\":true}\n".into()
    });
    let mut client = Client::connect(&lamp).await;
    let climbing = format!(
        "{}/pai-schedule/../lampos-setup-keys/keys.sock",
        lamp.run.display()
    );
    for path in helpers
        .iter()
        .map(|helper| lamp.run.join(helper).display().to_string())
        .chain([climbing])
    {
        let refused = client
            .call(
                "robot/socket",
                json!({"path": path, "line": {"restart": true}}),
            )
            .await
            .unwrap_err();
        assert!(
            refused.contains("robot/socket reaches only the kit's sockets"),
            "{path}: {refused}"
        );
    }
    for (helper, told) in helpers.iter().zip(&told) {
        assert!(
            told.recv_timeout(Duration::from_millis(100)).is_err(),
            "{helper} was reached"
        );
    }
    assert_eq!(
        client
            .call(
                "robot/socket",
                json!({"path": lamp.run.join("pai-schedule/call.sock"), "line": {"op": "status"}})
            )
            .await,
        Ok(json!({"lines": [{"ok": true}]}))
    );
    assert_eq!(schedule.recv_timeout(WAIT).unwrap(), r#"{"op":"status"}"#);
}

/// The same for replies (the reviewers on #9431 at `1e77fb21b7`): a client
/// that calls, one call at a time, for replies of 1 MiB and reads nothing
/// has no more of them wait than its budget and its calls' 16 places allow,
/// each place held until its reply is written; and once it reads, every
/// call is answered, a reply or a failure saying why.
#[tokio::test]
async fn a_client_that_never_reads_has_its_replies_held_to_its_budget() {
    const CALLS: usize = 40;
    let lamp = Lamp::start(|_, _| {}).await;
    let big = lamp.run.join("pai-schedule/call.sock");
    let _asked = fake_stream(&big, |_| format!("{}\n", "a".repeat(1024 * 1024 - 1)));
    let mut client = Client::connect(&lamp).await;
    for _ in 0..CALLS {
        client
            .send_call("robot/socket", json!({"path": big, "line": "x"}))
            .await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (mut bytes, mut answered, mut failed) = (0usize, 0, Vec::new());
    while answered + failed.len() < CALLS {
        match client.next().await {
            Event::Response { payload, .. } => {
                bytes += payload["lines"][0].as_str().unwrap().len();
                answered += 1;
            }
            Event::Json(json) if json["op"] == "serviceCallFailure" => {
                failed.push(json["message"].as_str().unwrap().to_owned());
            }
            _ => {}
        }
    }
    assert!(
        answered < CALLS && bytes < 24 * 1024 * 1024,
        "{answered} replies, {bytes} bytes, waited for a client that read nothing"
    );
    assert!(
        failed
            .iter()
            .all(|why| why == "16 calls are under way already"
                || why.starts_with("the client isn't reading")),
        "{failed:?}"
    );
}

/// The next message of `subscription` within `time`, if one comes.
async fn data_within(client: &mut Client, subscription: u32, time: Duration) -> Option<Value> {
    tokio::time::timeout(time, client.data(subscription))
        .await
        .ok()
}

#[tokio::test]
async fn the_camera_sends_only_the_eyes_own_frame_and_no_client_names_one() {
    // The lamp's folder for camera/image a link to the eyes' own, as a
    // virtual lamp's kit-run has it: the same folder.
    let lamp = Lamp::start(|_, run| {
        let real = run.parent().unwrap().join("eyes-image");
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, run.join("pai-eyes-image")).unwrap();
    })
    .await;
    let _ring = Ring::start(&lamp.bus);
    let folder = lamp.root.join("eyes-image");
    let file = folder.join("camera.jpg");
    let frame = camera_frame(640, 480);
    let outside = lamp.root.join("camera.jpg");
    std::fs::write(&outside, &frame).unwrap();
    let mut eyes = image_publisher(&lamp.bus, "eyes");
    let mut fixture = image_publisher(&lamp.bus, "fixture");
    let mut client = Client::connect(&lamp).await;
    client.subscribe(7, "camera/jpeg").await;
    // No message: nothing, though the file is there.
    std::fs::write(&file, &frame).unwrap();
    let quiet = Duration::from_millis(300);
    assert!(data_within(&mut client, 7, quiet).await.is_none());
    // Another publisher's message for the eyes' own file; the eyes' for a
    // file outside their folder; for their file's place holding a link to
    // it; for a frame of another size; for a file written after the
    // message (a frame replaced). Each looked at for 15 looks, and none sent.
    say_image(&mut fixture, &file, (640, 480));
    assert!(
        data_within(&mut client, 7, quiet).await.is_none(),
        "another's"
    );
    say_image(&mut eyes, &outside, (640, 480));
    assert!(
        data_within(&mut client, 7, quiet).await.is_none(),
        "outside"
    );
    std::fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(&outside, &file).unwrap();
    say_image(&mut eyes, &file, (640, 480));
    assert!(data_within(&mut client, 7, quiet).await.is_none(), "a link");
    std::fs::remove_file(&file).unwrap();
    std::fs::write(&file, &frame).unwrap();
    say_image(&mut eyes, &file, (1_280, 960));
    assert!(
        data_within(&mut client, 7, quiet).await.is_none(),
        "the size"
    );
    // Gone as it is said (no file), then a new one in its place.
    std::fs::remove_file(&file).unwrap();
    say_image(&mut eyes, &file, (640, 480));
    tokio::time::sleep(Duration::from_millis(30)).await;
    std::fs::write(&file, &frame).unwrap();
    assert!(
        data_within(&mut client, 7, quiet).await.is_none(),
        "replaced"
    );
    // A single publication can age out while the reader is descheduled.
    // Keep supplying captures at the eyes' promised cadence until the
    // newest one arrives. Each capture must still be sent at most once.
    let period = pai_msgs::ImageRef::declaration().period().unwrap();
    tokio::time::timeout(WAIT, async {
        let mut sent = vec![say_image(&mut eyes, &file, (640, 480))];
        let mut next = tokio::time::Instant::now() + period;
        loop {
            let Ok(image) = tokio::time::timeout_at(next, client.data(7)).await else {
                sent.push(say_image(&mut eyes, &file, (640, 480)));
                next = tokio::time::Instant::now() + period;
                continue;
            };
            assert_eq!(jpeg_of(&image), frame);
            let at = image["timestamp"]["sec"].as_f64().unwrap()
                + image["timestamp"]["nsec"].as_f64().unwrap() / 1e9;
            let index = sent
                .iter()
                .position(|stamp| (at - stamp).abs() < 2e-6)
                .expect("a new capture from the eyes, never a duplicate");
            sent.drain(..=index);
            if sent.is_empty() {
                break;
            }
        }
    })
    .await
    .expect("the eyes' frame");
    assert!(data_within(&mut client, 7, quiet).await.is_none(), "once");
    // A client may not publish on the eyes' topic.
    client
        .send(json!({"op": "advertise", "channels": [{"id": 1, "topic": "camera/image", "encoding": "json", "schemaName": "pai_msgs/ImageRef"}]}))
        .await;
    let said = status(&mut client).await;
    assert!(said.contains("is the eyes' own topic"), "{said}");
}

#[tokio::test]
async fn a_client_publishes_on_at_most_128_channels() {
    let lamp = Lamp::start(|_, _| {}).await;
    let mut client = Client::connect(&lamp).await;
    let channels: Vec<Value> = (1..=129)
        .map(|id| json!({"id": id, "topic": format!("test/many_{id}"), "encoding": "json", "schemaName": "json"}))
        .collect();
    client
        .send(json!({"op": "advertise", "channels": channels}))
        .await;
    let said = status(&mut client).await;
    assert_eq!(said, "128 channels are advertised already, the most");
}

/// A WebSocket handshake from a page of `origin` (none: a native client):
/// the status the bridge answers it with, 101 when it upgrades.
async fn handshake(lamp: &Lamp, origin: Option<&str>) -> u16 {
    let mut request = format!("ws://{}/", lamp.address)
        .into_client_request()
        .unwrap();
    request.headers_mut().insert(
        "Sec-WebSocket-Protocol",
        "foxglove.websocket.v1".parse().unwrap(),
    );
    if let Some(origin) = origin {
        request
            .headers_mut()
            .insert("Origin", origin.parse().unwrap());
    }
    let stream = TcpStream::connect(lamp.address).await.unwrap();
    match tokio_tungstenite::client_async(request, stream).await {
        Ok((_, response)) => response.status().as_u16(),
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => response.status().as_u16(),
        Err(error) => panic!("{error}"),
    }
}

#[tokio::test]
async fn browser_connections_come_only_from_the_bridges_own_pages_and_local_tools() {
    let lamp = Lamp::start(|_, _| {}).await;
    let port = lamp.address.port();
    assert_eq!(handshake(&lamp, None).await, 101, "a native client");
    let mut own = vec![
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
        "http://localhost:5173".to_owned(),
        format!("http://[::1]:{port}"),
    ];
    // Mirror served by the lamp, by the machine's own names.
    own.extend(
        lamp_bridge::origin::own_names()
            .iter()
            .map(|name| format!("http://{name}:{port}")),
    );
    for origin in &own {
        assert_eq!(handshake(&lamp, Some(origin)).await, 101, "{origin}");
    }
    for origin in [
        "https://evil.example".to_owned(),
        format!("http://evil.example:{port}"),
        format!("http://192.0.2.1:{port}"),
        "null".to_owned(),
    ] {
        assert_eq!(handshake(&lamp, Some(&origin)).await, 403, "{origin}");
    }
    // Refused before the upgrade, saying why; and no CORS header on a page.
    let mut stream = TcpStream::connect(lamp.address).await.unwrap();
    stream
        .write_all(
            b"GET / HTTP/1.1\r\nHost: lamp\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
              Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\
              Origin: https://evil.example\r\n\r\n",
        )
        .await
        .unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(WAIT, stream.read_to_end(&mut answer))
        .await
        .unwrap()
        .unwrap();
    let answer = String::from_utf8_lossy(&answer);
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    assert!(
        answer.contains("only from its own pages and local tools"),
        "{answer}"
    );
    let mut stream = TcpStream::connect(lamp.address).await.unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: lamp\r\nOrigin: https://evil.example\r\n\r\n")
        .await
        .unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(WAIT, stream.read_to_end(&mut answer))
        .await
        .unwrap()
        .unwrap();
    let answer = String::from_utf8_lossy(&answer);
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(
        !answer
            .to_ascii_lowercase()
            .contains("access-control-allow-origin"),
        "{answer}"
    );
}

#[tokio::test]
async fn a_plain_get_on_the_same_port_is_mirrors_page() {
    let lamp = Lamp::start(|_, _| {}).await;
    let mut stream = TcpStream::connect(lamp.address).await.unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: lamp\r\n\r\n")
        .await
        .unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(WAIT, stream.read_to_end(&mut answer))
        .await
        .unwrap()
        .unwrap();
    let answer = String::from_utf8_lossy(&answer);
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    assert!(
        answer.contains("Content-Type: text/html; charset=utf-8\r\n"),
        "{answer}"
    );
    let mut stream = TcpStream::connect(lamp.address).await.unwrap();
    stream
        .write_all(b"GET /no-such-file.js HTTP/1.1\r\n\r\n")
        .await
        .unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(WAIT, stream.read_to_end(&mut answer))
        .await
        .unwrap()
        .unwrap();
    let answer = String::from_utf8_lossy(&answer);
    assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
}

/// The whole answer to a request of `head` on the port, read to its close.
async fn http(lamp: &Lamp, head: &str) -> (String, Vec<u8>) {
    let mut stream = TcpStream::connect(lamp.address).await.unwrap();
    stream.write_all(head.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(WAIT, stream.read_to_end(&mut answer))
        .await
        .unwrap()
        .unwrap();
    let end = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap();
    let body = answer.split_off(end + 4);
    (String::from_utf8(answer).unwrap(), body)
}

#[tokio::test]
async fn the_bridge_says_what_it_is_in_server_info_and_on_get_version() {
    let lamp = Lamp::start_configured(
        |_, _| {},
        |config| {
            config.apps.library = vec![("pai/__init__.py".into(), Vec::new())];
            config.apps.pyproject =
                Some(b"[project]\nname = \"physical-ai-sdk\"\nversion = \"0.1.0\"\n".to_vec());
        },
    )
    .await;
    let (version, commit) = (lamp_bridge::version::VERSION, lamp_bridge::version::COMMIT);
    let fields = json!({
        "bridge_version": version,
        "bridge_commit": commit,
        "library": "physical-ai-sdk",
        "library_version": "0.1.0",
    });
    // In serverInfo's metadata, beside the bus's root, every value a string.
    let client = Client::connect(&lamp).await;
    let mut metadata = client.info["metadata"].as_object().unwrap().clone();
    assert!(metadata.remove("bus_root").unwrap().is_string());
    assert_eq!(Value::Object(metadata), fields);
    assert!(!commit.is_empty());
    // And on GET /version.
    let (head, body) = http(&lamp, "GET /version HTTP/1.1\r\n\r\n").await;
    assert!(head.starts_with("HTTP/1.1 200 OK\r\n"), "{head}");
    assert!(
        head.contains("Content-Type: application/json\r\n"),
        "{head}"
    );
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), fields);
}

#[tokio::test]
async fn think_slows_events_reach_a_client_on_the_bridges_own_channel() {
    let lamp = Lamp::start(|_, _| {}).await;
    let mut client = Client::connect(&lamp).await;
    assert_eq!(
        client.channel("think/slow/events").await["schemaName"],
        "json"
    );
    client.subscribe(3, "think/slow/events").await;
    // This channel is shared across bridge instances. Match both identifiers,
    // just as a client must, so parallel jobs cannot satisfy this assertion.
    let expected = json!({"store":"77777777777777777777777777777777",
        "task_id":"7","state":"starting","completion":"unverified"});
    // Sent until it comes: the subscription is taken a moment after it is asked.
    let until = Instant::now() + WAIT;
    loop {
        lamp_bridge::slow::publish_event(&expected);
        if let Ok(Event::Data {
            subscription: 3,
            payload,
        }) = tokio::time::timeout(Duration::from_millis(100), client.next()).await
            && payload["store"] == expected["store"]
            && payload["task_id"] == expected["task_id"]
        {
            assert_eq!(payload, expected);
            break;
        }
        assert!(Instant::now() < until, "no event");
    }
}

#[tokio::test]
async fn a_reply_over_a_mebibyte_fails_and_one_of_exactly_that_comes_whole() {
    const MOST: usize = 1024 * 1024;
    let lamp = Lamp::start(|_, _| {}).await;
    let big = lamp.run.join("pai-schedule/call.sock");
    let _asked = fake_stream(&big, |line| {
        if line.contains("exactly") {
            // One line, its line end the last of the 1,048,576 bytes.
            format!("{}\n", "a".repeat(MOST - 1))
        } else if line.contains("json") {
            format!("\"{}\"\n", "b".repeat(MOST + 10))
        } else {
            format!("{}\n", "a".repeat(MOST + 63))
        }
    });
    let mut client = Client::connect(&lamp).await;
    let whole = client
        .call("robot/socket", json!({"path": big, "line": "exactly"}))
        .await
        .unwrap();
    assert_eq!(whole["lines"][0].as_str().unwrap().len(), MOST - 1);
    assert_eq!(whole.get("timed_out"), None);
    for line in ["over", "json"] {
        assert_eq!(
            client
                .call("robot/socket", json!({"path": big, "line": line}))
                .await,
            Err("reading the reply: the reply is over 1048576 bytes".to_owned()),
            "{line}"
        );
    }
}

#[tokio::test]
async fn a_body_that_stopped_reading_fails_the_call_in_time_and_others_still_answer() {
    let lamp = Lamp::start(|_, _| {}).await;
    let sockets = Sockets::under(&lamp.run);
    std::fs::create_dir_all(sockets.mood.parent().unwrap()).unwrap();
    // Bound and never read, its queue full even to a fresh sender.
    let _mood = UnixDatagram::bind(&sockets.mood).unwrap();
    let _senders = fill_queue(&sockets.mood);
    let echo = lamp.run.join("pai-skills/call.sock");
    let _echoed = fake_stream(&echo, |line| format!("{line}\n"));
    let mut client = Client::connect(&lamp).await;
    let asked = Instant::now();
    let answer = client.call("body/mood", json!({"gesture": "nod"})).await;
    assert!(answer.is_err(), "{answer:?}");
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "{:?}",
        asked.elapsed()
    );
    // Each further call fails in time too, and gives its place back.
    for _ in 0..2 {
        assert!(client.call("body/mood", json!({})).await.is_err());
    }
    // Seventeen at once: every one fails, all within the deadline, and
    // their places come back.
    let asked = Instant::now();
    let answers = client.call_many("body/mood", json!({}), 17).await;
    assert!(answers.iter().all(Result::is_err), "{answers:?}");
    assert!(
        asked.elapsed() < Duration::from_secs(5),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(
        client
            .call(
                "robot/socket",
                json!({"path": echo, "line": {"still": true}})
            )
            .await,
        Ok(json!({"lines": [{"still": true}]}))
    );
}

#[tokio::test]
async fn a_client_holds_a_subscription_to_each_of_150_topics() {
    const TOPICS: usize = 150;
    let lamp = Lamp::start(|bus, _| {
        for n in 0..TOPICS {
            let mut kept = bus
                .publisher(&format!("many/t{n:03}"), Kind::Latest, "fixture")
                .unwrap();
            kept.publish_json(1, &json!({"n": n})).unwrap();
        }
    })
    .await;
    let mut client = Client::connect(&lamp).await;
    let mut subscriptions = Vec::new();
    for n in 0..TOPICS {
        let channel = client.channel(&format!("many/t{n:03}")).await;
        subscriptions.push(json!({"id": n + 1, "channelId": channel["id"]}));
    }
    client
        .send(json!({"op": "subscribe", "subscriptions": subscriptions}))
        .await;
    // Each one's kept value, and no refusal.
    let mut given = std::collections::BTreeMap::new();
    while given.len() < TOPICS {
        match client.next().await {
            Event::Data {
                subscription,
                payload,
            } => {
                given.insert(subscription, payload);
            }
            Event::Json(json) if json["op"] == "status" => panic!("{json}"),
            _ => {}
        }
    }
    for n in 0..TOPICS {
        assert_eq!(given[&(n as u32 + 1)], json!({"n": n}));
    }
}

#[tokio::test]
async fn only_a_topic_that_keeps_its_value_gives_one_on_subscribe() {
    let said = Declaration::new("test_msgs/Said", 1, Kind::Event);
    let lamp = Lamp::start(|bus, _| {
        let mut events = bus
            .publisher_declared("test/said", &said, "fixture")
            .unwrap();
        events.publish_json(1, &json!("old event")).unwrap();
        // A file left by an undeclared publisher that said `latest` on the
        // event topic: still no kept value to give.
        let mut stray = bus.publisher("test/said", Kind::Latest, "stray").unwrap();
        stray.publish_json(1, &json!("stray kept")).unwrap();
        let kept = Declaration::new("test_msgs/Kept", 1, Kind::Latest);
        let mut kept = bus
            .publisher_declared("test/kept", &kept, "fixture")
            .unwrap();
        kept.publish_json(1, &json!("kept")).unwrap();
    })
    .await;
    let mut client = Client::connect(&lamp).await;
    assert_eq!(client.channel("test/said").await["lamp_kind"], "event");
    assert_eq!(client.channel("test/kept").await["lamp_kind"], "latest");
    client.subscribe(1, "test/said").await;
    client.subscribe(2, "test/kept").await;
    assert_eq!(client.data(2).await, json!("kept"));
    // Nothing old for the event topic; its next event, as it comes.
    let mut events = lamp
        .bus
        .publisher_declared("test/said", &said, "fixture")
        .unwrap();
    let until = Instant::now() + WAIT;
    loop {
        events.publish_json(2, &json!("new event")).unwrap();
        match tokio::time::timeout(Duration::from_millis(100), client.next()).await {
            Ok(Event::Data {
                subscription: 1,
                payload,
            }) => {
                assert_eq!(payload, json!("new event"), "no old event, no stray value");
                break;
            }
            _ => assert!(Instant::now() < until, "no event came"),
        }
    }
}

/// A lamp library of the standard library alone, for the tests: `connect()`
/// reads `ROBOT`, `publish()` advertises a channel and sends on it, as the
/// real library does (`sdk/python`).
const FAKE_LAMP: &str = r#"
import base64, json, os, socket, struct

class Lamp:
    def __init__(self, address):
        host, port = address.rsplit(":", 1)
        self.sock = socket.create_connection((host, int(port)))
        key = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall(("GET / HTTP/1.1\r\nHost: %s\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                           "Sec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n"
                           "Sec-WebSocket-Protocol: foxglove.websocket.v1\r\n\r\n" % (address, key)).encode())
        head = b""
        while b"\r\n\r\n" not in head:
            head += self.sock.recv(4096)
        self.channels = {}

    def _send(self, opcode, payload):
        mask = os.urandom(4)
        n = len(payload)
        head = bytes([0x80 | opcode])
        if n < 126:
            head += bytes([0x80 | n])
        else:
            head += bytes([0x80 | 126]) + struct.pack(">H", n)
        self.sock.sendall(head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(payload)))

    def publish(self, topic, value):
        if topic not in self.channels:
            self.channels[topic] = len(self.channels) + 1
            self._send(1, json.dumps({"op": "advertise", "channels": [
                {"id": self.channels[topic], "topic": topic, "encoding": "json", "schemaName": "json"}]}).encode())
        self._send(2, struct.pack("<BI", 1, self.channels[topic]) + json.dumps(value).encode())

def connect(address=None):
    return Lamp(address or os.environ["ROBOT"])
"#;

fn fake_library() -> Vec<(String, Vec<u8>)> {
    vec![("pai/__init__.py".into(), FAKE_LAMP.as_bytes().to_vec())]
}

/// `apps/deploy`'s request for `files`, each as base64.
fn deploy_request(name: &str, entry: &str, files: &[(&str, &str)]) -> Value {
    let files: serde_json::Map<String, Value> = files
        .iter()
        .map(|(path, text)| {
            (
                (*path).to_owned(),
                json!(base64::engine::general_purpose::STANDARD.encode(text)),
            )
        })
        .collect();
    json!({"name": name, "entry": entry, "files": files})
}

/// The app's state, as `apps/list` says it.
async fn app_state(client: &mut Client, name: &str) -> Option<Value> {
    let list = client.call("apps/list", json!({})).await.unwrap();
    list.as_array()
        .unwrap()
        .iter()
        .find(|app| app["name"] == name)
        .cloned()
}

/// A program that starts a child which ignores SIGTERM, as a server's worker
/// might, and once it does, writes `<its pid> <the child's pid>` into
/// `pids.txt`; then, as `leader` says, `runs` on, runs on ignoring SIGTERM
/// itself (`ignores`), or `exits`.
fn family(leader: &str) -> String {
    format!(
        r#"
import os, signal, subprocess, sys, time
CHILD = "import os, signal, sys, time\nsignal.signal(signal.SIGTERM, signal.SIG_IGN)\nwith open('pids.txt', 'a') as f:\n    f.write('%s %d\\n' % (sys.argv[1], os.getpid()))\nwhile True:\n    time.sleep(0.1)\n"
if "{leader}" == "ignores":
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
subprocess.Popen([sys.executable, "-c", CHILD, str(os.getpid())])
def ready():
    try:
        return any(line.split()[0] == str(os.getpid()) for line in open("pids.txt"))
    except OSError:
        return False
while not ready():
    time.sleep(0.02)
if "{leader}" == "exits":
    sys.exit(0)
while True:
    time.sleep(0.1)
"#
    )
}

/// Each run of a [`family`] program so far: its pid and its child's.
fn generations(folder: &Path) -> Vec<(i32, i32)> {
    std::fs::read_to_string(folder.join("pids.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut pids = line.split_whitespace().map(str::parse);
            Some((pids.next()?.ok()?, pids.next()?.ok()?))
        })
        .collect()
}

/// Whether the process `pid` is there and not a zombie (one that has ended
/// and waits to be reaped, which can do nothing more).
fn running(pid: i32) -> bool {
    if Path::new("/proc/self/stat").exists() {
        return std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
            stat.rsplit_once(')')
                .and_then(|(_, rest)| rest.split_whitespace().next())
                .is_some_and(|state| !matches!(state, "Z" | "X"))
        });
    }
    std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .is_ok_and(|out| {
            let state = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            out.status.success() && !state.is_empty() && !state.starts_with('Z')
        })
}

/// Wait, at most 15 s, until `done`, the bridge running meanwhile.
async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(15);
    while !done() {
        assert!(Instant::now() < until, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_deployed_program_runs_publishes_and_logs() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut heard = lamp.bus.subscribe("kit/hello", "fixture").unwrap();
    let mut client = Client::connect(&lamp).await;
    let main = r#"
import time
import pai
from helper import greeting
me = pai.connect()
n = 0
while True:
    me.publish("kit/hello", {"n": n})
    print(greeting(n), flush=True)
    n += 1
    time.sleep(0.1)
"#;
    let helper = "def greeting(n):\n    return 'hello %d' % n\n";
    let deployed = client
        .call(
            "apps/deploy",
            deploy_request(
                "hello",
                "main.py",
                &[("main.py", main), ("helper.py", helper)],
            ),
        )
        .await
        .unwrap();
    assert_eq!(deployed["name"], "hello");
    assert_eq!(deployed["state"], "running", "{deployed}");
    assert!(deployed["pid"].as_u64().unwrap() > 0);
    // What it publishes reaches the bus, as the bridge.
    let message = tokio::task::spawn_blocking(move || heard.recv(WAIT).unwrap())
        .await
        .unwrap()
        .expect("the app published");
    assert_eq!(message.header.source, "bridge");
    assert!(message.json().unwrap()["n"].is_u64());
    // Its lines on its own channel.
    client.subscribe(1, "apps/hello/log").await;
    let line = client.data(1).await;
    assert_eq!(line["stream"], "stdout");
    assert!(
        line["line"].as_str().unwrap().starts_with("hello "),
        "{line}"
    );
    assert!(line["ts"].as_f64().unwrap() > 1.7e9);
    // Its files where they go, in a folder of its own.
    let folder = lamp.root.join("apps/hello");
    assert!(folder.join("main.py").is_file() && folder.join("helper.py").is_file());
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(lamp.root.join("apps"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700, "the apps folder is made 0700");
    // Its last lines kept, oldest first, the bridge's start note among them.
    let kept = client
        .call("apps/logs", json!({"name": "hello"}))
        .await
        .unwrap();
    let lines = kept["lines"].as_array().unwrap();
    assert!(
        lines.iter().any(|line| line["stream"] == "bridge"
            && line["line"].as_str().unwrap().starts_with("started")),
        "{kept}"
    );
    assert!(lines.iter().any(|line| line["line"] == "hello 0"), "{kept}");
    // Stopped: it stays deployed, and no longer runs.
    let stopped = client
        .call("apps/stop", json!({"name": "hello"}))
        .await
        .unwrap();
    assert_eq!(stopped["state"], "stopped");
    assert_eq!(stopped["pid"], Value::Null);
    assert!(folder.is_dir());
    let started = client
        .call("apps/start", json!({"name": "hello"}))
        .await
        .unwrap();
    assert_eq!(started["state"], "running");
    client
        .call("apps/remove", json!({"name": "hello"}))
        .await
        .unwrap();
}

/// Whether a user here may make a user, mount and PID namespace with its own
/// `/proc`, as the lamp lets `lampos` (its agents run so): Linux only.
fn app_namespaces_here() -> bool {
    cfg!(target_os = "linux")
        && std::process::Command::new("/usr/bin/unshare")
            .args(lamp_bridge::APP_NAMESPACE_FLAGS)
            .args(["--", "true"])
            .status()
            .is_ok_and(|status| status.success())
}

/// In namespaces of its own (the product's `--app-namespaces`), a deployed
/// program's `/proc` lists only its own processes: the bootstrap (1) and
/// itself (2), so no other process's `/proc/<pid>/root` is there to read.
/// It still publishes through the bridge, logs, ends at once on a stop's
/// SIGTERM (told as signal 15, as for an app run plainly) and starts again.
#[tokio::test]
async fn a_program_in_namespaces_of_its_own_sees_only_its_own_processes() {
    if !app_namespaces_here() {
        eprintln!("skipped: no user and PID namespaces for this user here");
        return;
    }
    let lamp = Lamp::start_configured(
        |_, _| {},
        |config| {
            config.apps.library = fake_library();
            config.apps.namespaces = true;
        },
    )
    .await;
    let mut heard = lamp.bus.subscribe("kit/seen", "fixture").unwrap();
    let mut client = Client::connect(&lamp).await;
    // The test's own process, which a plain app could read through /proc.
    let outside = std::process::id();
    let main = format!(
        r#"
import os, signal, time
import pai
# This fixture accepts TERM even when util-linux 2.37's unshare passes on
# SIG_IGN. Keep the stop deadline and namespace assertions exercised there.
signal.signal(signal.SIGTERM, signal.SIG_DFL)
pids = sorted(int(name) for name in os.listdir("/proc") if name.isdigit())
try:
    os.listdir("/proc/{outside}/root")
    reached = True
except OSError:
    reached = False
print("pids", pids, "reached", reached, flush=True)
me = pai.connect()
while True:
    me.publish("kit/seen", {{"pids": pids, "me": os.getpid(), "reached": reached}})
    time.sleep(0.1)
"#
    );
    let deployed = client
        .call(
            "apps/deploy",
            deploy_request("seen", "main.py", &[("main.py", main.as_str())]),
        )
        .await
        .unwrap();
    assert_eq!(deployed["state"], "running", "{deployed}");
    let message = tokio::task::spawn_blocking(move || {
        let message = heard.recv(WAIT).unwrap();
        (message, heard)
    })
    .await
    .unwrap();
    let (message, mut heard) = (message.0.expect("the app published"), message.1);
    let seen = message.json().unwrap();
    assert_eq!(seen["pids"], json!([1, 2]), "{seen}");
    assert_eq!(seen["me"], 2, "{seen}");
    assert_eq!(seen["reached"], false, "{seen}");
    // A stop's SIGTERM ends it at once, not at the SIGKILL 2 s later.
    let asked = Instant::now();
    let stopped = client
        .call("apps/stop", json!({"name": "seen"}))
        .await
        .unwrap();
    assert_eq!(stopped["state"], "stopped", "{stopped}");
    assert!(
        asked.elapsed() < Duration::from_millis(1500),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(stopped["last_exit"]["signal"], 15, "{stopped}");
    let kept = client
        .call("apps/logs", json!({"name": "seen"}))
        .await
        .unwrap();
    let lines = kept["lines"].as_array().unwrap();
    assert!(
        lines
            .iter()
            .any(|line| line["stream"] == "stdout" && line["line"] == "pids [1, 2] reached False"),
        "{kept}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line["line"] == "ended by signal 15"),
        "{kept}"
    );
    // Started again, it runs and publishes again.
    let started = client
        .call("apps/start", json!({"name": "seen"}))
        .await
        .unwrap();
    assert_eq!(started["state"], "running", "{started}");
    let again = tokio::task::spawn_blocking(move || heard.recv(WAIT).unwrap())
        .await
        .unwrap()
        .expect("the app published again");
    assert_eq!(again.json().unwrap()["pids"], json!([1, 2]));
    client
        .call("apps/remove", json!({"name": "seen"}))
        .await
        .unwrap();
}

/// The state of the app `name` once it is `state`, within 15 s.
async fn app_state_once(client: &mut Client, name: &str, state: &str) -> Value {
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        let now = app_state(client, name).await.unwrap_or_default();
        if now["state"] == state {
            return now;
        }
        assert!(Instant::now() < until, "{name} is not {state}: {now}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A one-shot program: each run noted in `runs.txt`, and its name as
/// `PAI_APP` says it.
const ONCE: &str = "import os\nassert os.environ['PAI_APP'] == os.environ['LAMP_APP']\nopen('runs.txt', 'a').write('run\\n')\nprint('I am', os.environ['PAI_APP'], flush=True)\n";

fn runs(folder: &Path) -> usize {
    std::fs::read_to_string(folder.join("runs.txt"))
        .unwrap_or_default()
        .lines()
        .count()
}

/// The hackathon's one-shot program (ask, speak, exit) ran again every 1 to
/// 30 s: one that ends with exit 0 is `finished` and runs again only when
/// asked. Its environment names it (`PAI_APP`).
#[tokio::test]
async fn a_program_that_ends_well_is_finished_and_runs_again_only_when_asked() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut client = Client::connect(&lamp).await;
    let folder = lamp.root.join("apps/once");
    client
        .call(
            "apps/deploy",
            deploy_request("once", "main.py", &[("main.py", ONCE)]),
        )
        .await
        .unwrap();
    let finished = app_state_once(&mut client, "once", "finished").await;
    assert_eq!(finished["last_exit"]["code"], 0, "{finished}");
    assert_eq!(finished["restarts"], 0, "{finished}");
    // A restart would come within its first second: none.
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    let state = app_state(&mut client, "once").await.unwrap();
    assert_eq!(
        (state["state"].clone(), runs(&folder)),
        (json!("finished"), 1)
    );
    let kept = client
        .call("apps/logs", json!({"name": "once"}))
        .await
        .unwrap();
    let lines: Vec<&str> = kept["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["line"].as_str().unwrap())
        .collect();
    assert!(lines.contains(&"I am once"), "{lines:?}");
    assert!(
        lines.contains(&"finished (exit 0): not started again until apps/start"),
        "{lines:?}"
    );
    // Asked, it runs again, once.
    client
        .call("apps/start", json!({"name": "once"}))
        .await
        .unwrap();
    until("a second run", || runs(&folder) == 2).await;
    app_state_once(&mut client, "once", "finished").await;
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    assert_eq!(runs(&folder), 2);
    // Stopped and started, it runs again too.
    client
        .call("apps/stop", json!({"name": "once"}))
        .await
        .unwrap();
    assert_eq!(
        app_state(&mut client, "once").await.unwrap()["state"],
        "stopped"
    );
    client
        .call("apps/start", json!({"name": "once"}))
        .await
        .unwrap();
    until("a third run", || runs(&folder) == 3).await;
}

/// A finished program stays finished when the bridge starts again (the
/// lamp restarted, say), as a stopped one stays stopped.
#[tokio::test]
async fn a_finished_program_stays_finished_over_the_bridges_restart() {
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let (first, served) = Lamp::start_until(
        |_, _| {},
        |config| config.apps.library = fake_library(),
        async move {
            let _ = stopped.await;
        },
    )
    .await;
    let apps = first.root.join("apps");
    let folder = apps.join("once");
    let mut client = Client::connect(&first).await;
    client
        .call(
            "apps/deploy",
            deploy_request("once", "main.py", &[("main.py", ONCE)]),
        )
        .await
        .unwrap();
    app_state_once(&mut client, "once", "finished").await;
    drop(client);
    stop.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(10), served)
        .await
        .expect("serve returns")
        .unwrap()
        .unwrap();
    let second = Lamp::start_configured(
        |_, _| {},
        |config| {
            config.apps.library = fake_library();
            config.apps.root = apps.clone();
        },
    )
    .await;
    let mut client = Client::connect(&second).await;
    let state = app_state_once(&mut client, "once", "finished").await;
    assert_eq!(state["pid"], Value::Null, "{state}");
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    assert_eq!(runs(&folder), 1);
    drop(first);
}

#[tokio::test]
async fn a_program_that_fails_is_started_again_later_each_time() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut client = Client::connect(&lamp).await;
    let crash = "import sys\nprint('going', flush=True)\nsys.exit(3)\n";
    client
        .call(
            "apps/deploy",
            deploy_request("crash", "main.py", &[("main.py", crash)]),
        )
        .await
        .unwrap();
    client.subscribe(1, "apps/crash/log").await;
    // Each start's line, and when it came.
    let mut starts = Vec::new();
    let until = Instant::now() + Duration::from_secs(12);
    while starts.len() < 3 && Instant::now() < until {
        if let Ok(Event::Data {
            subscription: 1,
            payload,
        }) = tokio::time::timeout(Duration::from_millis(200), client.next()).await
            && payload["stream"] == "bridge"
            && payload["line"].as_str().unwrap().starts_with("started")
        {
            starts.push(Instant::now());
        }
    }
    assert!(starts.len() >= 3, "{} starts", starts.len());
    let first = starts[1] - starts[0];
    let second = starts[2] - starts[1];
    assert!(first >= Duration::from_millis(1_800), "{first:?}");
    assert!(
        second >= Duration::from_millis(3_600),
        "the wait doubles: {first:?} then {second:?}"
    );
    let state = app_state(&mut client, "crash").await.unwrap();
    assert!(state["restarts"].as_u64().unwrap() >= 2, "{state}");
    let kept = client
        .call("apps/logs", json!({"name": "crash"}))
        .await
        .unwrap();
    assert!(
        kept["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line["line"] == "restarting in 2 s"),
        "{kept}"
    );
    assert_eq!(state["last_exit"]["code"], 3, "{state}");
}

#[tokio::test]
async fn a_removed_program_is_stopped_and_gone() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut client = Client::connect(&lamp).await;
    let forever = "import time\nwhile True:\n    time.sleep(1)\n";
    let deployed = client
        .call(
            "apps/deploy",
            deploy_request("forever", "main.py", &[("main.py", forever)]),
        )
        .await
        .unwrap();
    let pid = deployed["pid"].as_i64().unwrap() as i32;
    assert!(client.channel("apps/forever/log").await["lamp_kind"] == "event");
    let removed = client
        .call("apps/remove", json!({"name": "forever"}))
        .await
        .unwrap();
    assert_eq!(removed, json!({"name": "forever", "removed": true}));
    assert!(
        !lamp.root.join("apps/forever").exists(),
        "its folder is gone"
    );
    assert_eq!(app_state(&mut client, "forever").await, None);
    let alive = rustix::process::test_kill_process(rustix::process::Pid::from_raw(pid).unwrap());
    assert!(alive.is_err(), "its process is gone");
    // Its log channel is taken back (told while the calls above waited, or
    // after).
    let until = Instant::now() + WAIT;
    while client
        .channels
        .iter()
        .any(|channel| channel["topic"] == "apps/forever/log")
    {
        assert!(Instant::now() < until, "its log channel is still there");
        let _ = tokio::time::timeout(Duration::from_millis(100), client.next()).await;
    }
    assert_eq!(
        client.call("apps/remove", json!({"name": "forever"})).await,
        Err("no app forever is deployed".to_owned())
    );
}

#[tokio::test]
async fn deploy_holds_to_its_limits() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut client = Client::connect(&lamp).await;
    let main = "print('hi')\n";
    for (request, why) in [
        (
            deploy_request("Bad_Name", "main.py", &[("main.py", main)]),
            "name is 1 to 32 of a-z, 0-9 and -",
        ),
        (
            deploy_request(&"x".repeat(33), "main.py", &[("main.py", main)]),
            "name is 1 to 32 of a-z, 0-9 and -",
        ),
        (
            deploy_request(
                "up",
                "main.py",
                &[("main.py", main), ("../escape.py", main)],
            ),
            "\"../escape.py\" is not a relative path of plain parts",
        ),
        (
            deploy_request("abs", "main.py", &[("main.py", main), ("/etc/x", main)]),
            "\"/etc/x\" is not a relative path of plain parts",
        ),
        (
            deploy_request("noentry", "app.py", &[("main.py", main)]),
            "the entry app.py is not among the files",
        ),
        (
            json!({"name": "notb64", "entry": "main.py", "files": {"main.py": "%%%"}}),
            "main.py: not base64",
        ),
        (
            json!({"name": "nofiles", "entry": "main.py"}),
            "files is an object of relative path to base64",
        ),
        (
            json!({"name": "sometimes", "entry": "main.py", "files": {}, "restart": "sometimes"}),
            "restart is \"always\" or \"on-failure\"",
        ),
    ] {
        assert_eq!(
            client.call("apps/deploy", request).await,
            Err(why.to_owned())
        );
    }
    // Over 5 MiB in all, though each file is under it (and the message
    // under 8 MiB).
    let half = "a".repeat(2_700_000);
    assert_eq!(
        client
            .call(
                "apps/deploy",
                deploy_request("big", "main.py", &[("main.py", &half), ("more.py", &half)])
            )
            .await,
        Err("the files are over 5242880 bytes".to_owned())
    );
    // Nothing was made of any of them.
    assert_eq!(client.call("apps/list", json!({})).await, Ok(json!([])));
    assert_eq!(
        client.call("apps/start", json!({"name": "ghost"})).await,
        Err("no app ghost is deployed".to_owned())
    );
}

#[tokio::test]
async fn a_deploy_of_5_mib_the_most_goes_in_one_message() {
    const MOST_BYTES: usize = 5 * 1024 * 1024;
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut client = Client::connect(&lamp).await;
    let main = "print('hi')\n";
    // The most a deploy holds, about 6.7 MiB as base64: one service call.
    let data = "a".repeat(MOST_BYTES - main.len());
    let deployed = client
        .call(
            "apps/deploy",
            deploy_request("big", "main.py", &[("main.py", main), ("data.txt", &data)]),
        )
        .await
        .unwrap();
    assert_eq!(deployed["name"], "big", "{deployed}");
    let folder = lamp.root.join("apps/big");
    assert_eq!(
        std::fs::read_to_string(folder.join("main.py")).unwrap(),
        main
    );
    assert_eq!(
        std::fs::metadata(folder.join("data.txt")).unwrap().len(),
        data.len() as u64
    );
}

#[tokio::test]
async fn without_the_lamp_library_a_deploy_is_refused() {
    let lamp = Lamp::start_with(|_, _| {}, Some(Vec::new())).await;
    let mut client = Client::connect(&lamp).await;
    assert_eq!(
        client
            .call(
                "apps/deploy",
                deploy_request("hello", "main.py", &[("main.py", "print(1)\n")])
            )
            .await,
        Err("the lamp library isn't built into this bridge".to_owned())
    );
}

#[tokio::test]
async fn a_deployed_program_with_the_real_lamp_library_publishes() {
    // The library built into this bridge from sdk/python (first/kit-python),
    // when it is there.
    let library = lamp_bridge::AppsConfig::default().library;
    if library.is_empty() {
        eprintln!("not run: no lamp library is built into this bridge (sdk/python is absent)");
        return;
    }
    let lamp = Lamp::start_with(|_, _| {}, None).await;
    let mut heard = lamp.bus.subscribe("kit/real", "fixture").unwrap();
    let mut client = Client::connect(&lamp).await;
    let main = "import time\nimport pai\npai.connect()\nn = 0\nwhile True:\n    pai.publish('kit/real', {'n': n})\n    n += 1\n    time.sleep(0.1)\n";
    client
        .call(
            "apps/deploy",
            deploy_request("real", "main.py", &[("main.py", main)]),
        )
        .await
        .unwrap();
    let message = tokio::task::spawn_blocking(move || heard.recv(Duration::from_secs(20)).unwrap())
        .await
        .unwrap()
        .expect("the program published through the real library");
    assert_eq!(message.header.source, "bridge");
    assert!(message.json().unwrap()["n"].is_u64());
    client
        .call("apps/remove", json!({"name": "real"}))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_stop_or_removal_ends_the_programs_whole_process_group() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut client = Client::connect(&lamp).await;
    let folder = lamp.root.join("apps/family");
    let deployed = client
        .call(
            "apps/deploy",
            deploy_request("family", "main.py", &[("main.py", &family("runs"))]),
        )
        .await
        .unwrap();
    assert_eq!(deployed["state"], "running", "{deployed}");
    until("its child ignores SIGTERM", || {
        generations(&folder).len() == 1
    })
    .await;
    let (leader, child) = generations(&folder)[0];
    // The program ends at SIGTERM, its child only at SIGKILL 2 s later: the
    // stop answers once both have ended.
    let began = Instant::now();
    let stopped = client
        .call("apps/stop", json!({"name": "family"}))
        .await
        .unwrap();
    assert_eq!(stopped["state"], "stopped", "{stopped}");
    assert_eq!(stopped["pid"], Value::Null, "{stopped}");
    assert!(!running(leader), "the program ended");
    assert!(
        !running(child),
        "its child, which ignored SIGTERM, ended too"
    );
    assert!(
        began.elapsed() >= Duration::from_millis(1_900),
        "the child had its 2 s: {:?}",
        began.elapsed()
    );
    // Started again, then removed: the same.
    client
        .call("apps/start", json!({"name": "family"}))
        .await
        .unwrap();
    until("it started again", || generations(&folder).len() == 2).await;
    let (leader, child) = generations(&folder)[1];
    client
        .call("apps/remove", json!({"name": "family"}))
        .await
        .unwrap();
    assert!(
        !running(leader) && !running(child),
        "removed, nothing of it runs"
    );
}

#[tokio::test]
async fn a_redeploy_finishes_though_its_caller_leaves() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let folder = lamp.root.join("apps/redo");
    let mut first = Client::connect(&lamp).await;
    first
        .call(
            "apps/deploy",
            deploy_request("redo", "main.py", &[("main.py", &family("runs"))]),
        )
        .await
        .unwrap();
    until("its child ignores SIGTERM", || {
        generations(&folder).len() == 1
    })
    .await;
    let (leader, child) = generations(&folder)[0];
    // A redeploy, its caller gone while the old version's child has its 2 s.
    let new = "import time\nopen('ran', 'w').write('new')\nwhile True:\n    time.sleep(0.1)\n";
    first
        .send_call(
            "apps/deploy",
            deploy_request("redo", "main.py", &[("main.py", new)]),
        )
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(first);
    // It goes on to its end: the old version gone, the new one running.
    let ran = folder.join("ran");
    until("the new version runs", || {
        std::fs::read_to_string(&ran).is_ok_and(|said| said == "new")
    })
    .await;
    let mut second = Client::connect(&lamp).await;
    let state = app_state(&mut second, "redo").await.unwrap();
    assert_eq!(state["state"], "running", "{state}");
    assert!(
        !running(leader) && !running(child),
        "the old version is gone"
    );
    second
        .call("apps/remove", json!({"name": "redo"}))
        .await
        .unwrap();
}

#[tokio::test]
async fn apps_calls_are_bounded_across_clients_that_come_and_go() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let folder = lamp.root.join("apps/slow");
    let mut first = Client::connect(&lamp).await;
    first
        .call(
            "apps/deploy",
            deploy_request("slow", "main.py", &[("main.py", &family("ignores"))]),
        )
        .await
        .unwrap();
    until("its child ignores SIGTERM", || {
        generations(&folder).len() == 1
    })
    .await;
    // Its stop takes 2 s (both ignore SIGTERM), and every later call waits.
    first.send_call("apps/stop", json!({"name": "slow"})).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    // Clients come, each asks five times at once, and goes.
    let mut refused = 0;
    for _ in 0..4 {
        let mut client = Client::connect(&lamp).await;
        let calls: Vec<u32> = {
            let mut calls = Vec::new();
            for _ in 0..5 {
                calls.push(
                    client
                        .send_call("apps/stop", json!({"name": "slow"}))
                        .await
                        .1,
                );
            }
            calls
        };
        let until = Instant::now() + Duration::from_millis(300);
        while Instant::now() < until {
            if let Ok(Event::Json(json)) =
                tokio::time::timeout(Duration::from_millis(50), client.next()).await
                && json["op"] == "serviceCallFailure"
                && calls.contains(&(json["callId"].as_u64().unwrap() as u32))
            {
                assert_eq!(
                    json["message"],
                    "8 apps calls are under way already; try again once one has ended"
                );
                refused += 1;
            }
        }
    }
    // The first call and seven more hold the eight places; the other twelve
    // were refused, though their callers went.
    assert_eq!(refused, 20 - 7, "admitted past the bound");
    drop(first);
    // Those taken still run to their end, one at a time.
    let mut client = Client::connect(&lamp).await;
    let until = Instant::now() + WAIT;
    loop {
        let state = app_state(&mut client, "slow").await.unwrap();
        if state["state"] == "stopped" {
            break;
        }
        assert!(Instant::now() < until, "still {state}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Stopped is what the first of them left it: the rest of the queued stops
    // may still hold the eight places, on a busy computer.
    while let Err(why) = client.call("apps/remove", json!({"name": "slow"})).await {
        assert!(
            why.contains("under way already") && Instant::now() < until,
            "{why}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn nothing_of_an_app_starts_after_the_bridge_has_stopped() {
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let (lamp, served) = Lamp::start_until(
        |_, _| {},
        |config| config.apps.library = fake_library(),
        async move {
            let _ = stopped.await;
        },
    )
    .await;
    let folder = lamp.root.join("apps/late");
    let mut client = Client::connect(&lamp).await;
    client
        .call(
            "apps/deploy",
            deploy_request("late", "main.py", &[("main.py", &family("runs"))]),
        )
        .await
        .unwrap();
    until("its child ignores SIGTERM", || {
        generations(&folder).len() == 1
    })
    .await;
    let (leader, child) = generations(&folder)[0];
    // A redeploy waits for the old version's child (2 s), its caller goes,
    // and the bridge is stopped meanwhile.
    let new = "import time\nopen('ran', 'w').write('new')\nwhile True:\n    time.sleep(0.1)\n";
    client
        .send_call(
            "apps/deploy",
            deploy_request("late", "main.py", &[("main.py", new)]),
        )
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(client);
    stop.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(10), served)
        .await
        .expect("serve returns")
        .unwrap()
        .unwrap();
    // Nothing of the app runs, nor starts later: the new version never ran.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(
        !folder.join("ran").exists(),
        "the new version started after the bridge stopped"
    );
    assert!(
        !running(leader) && !running(child),
        "the old version ended with the bridge"
    );
}

#[tokio::test]
async fn a_program_that_exits_takes_what_it_started_with_it() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut client = Client::connect(&lamp).await;
    let folder = lamp.root.join("apps/leaver");
    // Exit 0, deployed to be started again after any exit.
    let mut request = deploy_request("leaver", "main.py", &[("main.py", &family("exits"))]);
    request["restart"] = json!("always");
    client.call("apps/deploy", request).await.unwrap();
    // Each run exits and leaves a child that ignores SIGTERM; the next run
    // starts only after that child has ended, so they never pile up.
    until("three runs", || generations(&folder).len() >= 3).await;
    let runs = generations(&folder);
    for (leader, child) in &runs[..2] {
        assert!(
            !running(*leader) && !running(*child),
            "an earlier run's child is gone: {runs:?}"
        );
    }
    let kept = client
        .call("apps/logs", json!({"name": "leaver"}))
        .await
        .unwrap();
    assert!(
        kept["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line["line"] == "exited with code 0"),
        "{kept}"
    );
    client
        .call("apps/remove", json!({"name": "leaver"}))
        .await
        .unwrap();
    for (leader, child) in generations(&folder) {
        assert!(
            !running(leader) && !running(child),
            "removed, nothing of it runs"
        );
    }
}

#[tokio::test]
async fn a_redeploy_keeps_its_listeners_hearing_the_app() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut client = Client::connect(&lamp).await;
    let talker = |word: &str| {
        format!("import time\nwhile True:\n    print('{word}', flush=True)\n    time.sleep(0.1)\n")
    };
    client
        .call(
            "apps/deploy",
            deploy_request("talker", "main.py", &[("main.py", &talker("OLD"))]),
        )
        .await
        .unwrap();
    let channel = client.channel("apps/talker/log").await;
    client.subscribe(1, "apps/talker/log").await;
    while client.data(1).await["line"] != "OLD" {}
    client
        .call(
            "apps/deploy",
            deploy_request("talker", "main.py", &[("main.py", &talker("NEW"))]),
        )
        .await
        .unwrap();
    // The same subscription hears the new version, on the same channel.
    let until = Instant::now() + WAIT;
    loop {
        let line = client.data(1).await;
        if line["line"] == "NEW" {
            break;
        }
        assert!(Instant::now() < until, "no NEW on the first subscription");
    }
    assert_eq!(client.channel("apps/talker/log").await["id"], channel["id"]);
    let kept = client
        .call("apps/logs", json!({"name": "talker"}))
        .await
        .unwrap();
    // Its kept lines go on too: the old version's, the redeploy, the new's.
    let lines: Vec<&Value> = kept["lines"].as_array().unwrap().iter().collect();
    let first = |said: &str| lines.iter().position(|line| line["line"] == said);
    let last = |said: &str| lines.iter().rposition(|line| line["line"] == said);
    let (old, redeployed, new) = (first("OLD"), last("deployed"), first("NEW"));
    assert!(
        old < redeployed && redeployed < new && old.is_some(),
        "{kept}"
    );
    client
        .call("apps/remove", json!({"name": "talker"}))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_deploy_cut_short_is_finished_when_the_bridge_starts() {
    let lamp = Lamp::start_with(
        |_, run| {
            // As a bridge killed in the middle of a deploy leaves it: the old
            // version put aside, the new one whole beside, nothing in place.
            let apps = run.parent().unwrap().join("apps");
            for (aside, word) in [(".replaced-cut", "old"), (".deploying-cut", "new")] {
                let folder = apps.join(aside);
                std::fs::create_dir_all(&folder).unwrap();
                std::fs::write(
                    folder.join("main.py"),
                    format!("import time\nopen('ran', 'w').write('{word}')\nwhile True:\n    time.sleep(0.1)\n"),
                )
                .unwrap();
                std::fs::write(
                    folder.join(".lamp-app.json"),
                    r#"{"entry":"main.py","stopped":false}"#,
                )
                .unwrap();
            }
        },
        Some(fake_library()),
    )
    .await;
    let mut client = Client::connect(&lamp).await;
    assert!(
        app_state(&mut client, "cut").await.is_some(),
        "the app is deployed"
    );
    let ran = lamp.root.join("apps/cut/ran");
    until("the new version runs", || {
        std::fs::read_to_string(&ran).is_ok_and(|word| word == "new")
    })
    .await;
    for aside in [".replaced-cut", ".deploying-cut"] {
        assert!(!lamp.root.join("apps").join(aside).exists(), "{aside}");
    }
    client
        .call("apps/remove", json!({"name": "cut"}))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_group_that_outlives_sigkill_keeps_its_app_stopping_and_nothing_replaces_it() {
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut client = Client::connect(&lamp).await;
    let forever = "import time\nwhile True:\n    time.sleep(0.1)\n";
    let deployed = client
        .call(
            "apps/deploy",
            deploy_request("held", "main.py", &[("main.py", forever)]),
        )
        .await
        .unwrap();
    let pid = deployed["pid"].as_i64().unwrap() as i32;
    // As if some of its group were stuck in the kernel past SIGKILL (the
    // Reviewer's fault injection on #9447, here a hook of the bridge's).
    lamp_bridge::test_stick_group(pid, true);
    let stop = client.call("apps/stop", json!({"name": "held"})).await;
    assert!(
        stop.as_ref()
            .is_err_and(|why| why.contains("not all ended after SIGKILL")),
        "a stop fails: {stop:?}"
    );
    let stopping = |state: &Value| state["state"] == "stopping" && state["pid"] == pid;
    let state = app_state(&mut client, "held").await.unwrap();
    assert!(stopping(&state), "{state}");
    // Nothing more of it starts, nothing replaces it, nothing removes it.
    let start = client.call("apps/start", json!({"name": "held"})).await;
    assert!(
        start.as_ref().is_err_and(|why| why.contains("not started")),
        "{start:?}"
    );
    let redeploy = client
        .call(
            "apps/deploy",
            deploy_request("held", "main.py", &[("main.py", "print('new')\n")]),
        )
        .await;
    assert!(
        redeploy
            .as_ref()
            .is_err_and(|why| why.starts_with("nothing was replaced")),
        "{redeploy:?}"
    );
    let main = lamp.root.join("apps/held/main.py");
    assert_eq!(
        std::fs::read_to_string(&main).unwrap(),
        forever,
        "the old version stays"
    );
    assert!(!lamp.root.join("apps/.deploying-held").exists());
    let remove = client.call("apps/remove", json!({"name": "held"})).await;
    assert!(
        remove
            .as_ref()
            .is_err_and(|why| why.starts_with("nothing was removed")),
        "{remove:?}"
    );
    assert!(main.is_file());
    let state = app_state(&mut client, "held").await.unwrap();
    assert!(stopping(&state), "{state}");
    assert!(
        lamp.root.join("apps/.run/held.pid").is_file(),
        "its pidfile is kept"
    );
    // Once its group has ended, the app goes on: started, as the start asked.
    lamp_bridge::test_stick_group(pid, false);
    let until = Instant::now() + WAIT;
    loop {
        let state = app_state(&mut client, "held").await.unwrap();
        if state["state"] == "running" {
            assert_ne!(state["pid"], pid, "a new process: {state}");
            break;
        }
        assert!(Instant::now() < until, "still {state}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let kept = client
        .call("apps/logs", json!({"name": "held"}))
        .await
        .unwrap();
    let said = |text: &str| {
        kept["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line["line"].as_str().unwrap().contains(text))
    };
    assert!(
        said("not all ended after SIGKILL") && said("has ended"),
        "{kept}"
    );
    client
        .call("apps/remove", json!({"name": "held"}))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_deploy_never_writes_over_a_version_kept_beside_the_app() {
    use std::os::unix::fs::PermissionsExt;
    if rustix::process::geteuid().is_root() {
        return; // root reads a mode-000 file
    }
    let lamp = Lamp::start_with(|_, _| {}, Some(fake_library())).await;
    let mut client = Client::connect(&lamp).await;
    let forever = "import time\nwhile True:\n    time.sleep(0.1)\n";
    client
        .call(
            "apps/deploy",
            deploy_request("kept", "main.py", &[("main.py", forever)]),
        )
        .await
        .unwrap();
    // A whole version a cut deploy left beside the app, its note unreadable.
    let aside = lamp.root.join("apps/.deploying-kept");
    std::fs::create_dir_all(&aside).unwrap();
    std::fs::write(aside.join("main.py"), "print('kept')\n").unwrap();
    let note = aside.join(".lamp-app.json");
    std::fs::write(&note, r#"{"entry":"main.py","stopped":false}"#).unwrap();
    let mode =
        |mode: u32| std::fs::set_permissions(&note, std::fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    let new = deploy_request("kept", "main.py", &[("main.py", "print('new')\n")]);
    let refused = client.call("apps/deploy", new.clone()).await;
    mode(0o600);
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.contains(".deploying-kept is kept")),
        "{refused:?}"
    );
    assert_eq!(
        std::fs::read_to_string(aside.join("main.py")).unwrap(),
        "print('kept')\n",
        "never written over"
    );
    assert_eq!(
        std::fs::read_to_string(lamp.root.join("apps/kept/main.py")).unwrap(),
        forever,
        "the app as it was"
    );
    assert_eq!(
        app_state(&mut client, "kept").await.unwrap()["state"],
        "running"
    );
    // Readable again, beside a whole version in place, it is let go, and the
    // deploy goes ahead.
    client.call("apps/deploy", new).await.unwrap();
    assert!(!aside.exists());
    client
        .call("apps/remove", json!({"name": "kept"}))
        .await
        .unwrap();
}

/// When the process `pid` started, as the bridge's pidfiles name it.
fn start_time_of(pid: i32) -> String {
    if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        let after = stat.rsplit_once(')').unwrap().1;
        return format!("linux:{}", after.split_whitespace().nth(19).unwrap());
    }
    let out = std::process::Command::new("ps")
        .args(["-o", "lstart=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    format!("ps:{}", String::from_utf8_lossy(&out.stdout).trim())
}

#[tokio::test]
async fn a_leftover_that_outlives_sigkill_keeps_a_stopped_app_stopping() {
    use std::os::unix::process::CommandExt;
    // What a bridge killed outright left of a stopped app: a process leading
    // a group of its own, named by the app's pidfile; some of the group stuck.
    let mut leftover = std::process::Command::new("sleep")
        .arg("30")
        .process_group(0)
        .spawn()
        .unwrap();
    let pid = leftover.id() as i32;
    lamp_bridge::test_stick_group(pid, true);
    let lamp = Lamp::start_with(
        move |_, run| {
            let apps = run.parent().unwrap().join("apps");
            let app = apps.join("quiet");
            std::fs::create_dir_all(&app).unwrap();
            std::fs::create_dir_all(apps.join(".run")).unwrap();
            std::fs::write(app.join("main.py"), "import time\ntime.sleep(30)\n").unwrap();
            std::fs::write(
                app.join(".lamp-app.json"),
                r#"{"entry":"main.py","stopped":true}"#,
            )
            .unwrap();
            std::fs::write(
                apps.join(".run/quiet.pid"),
                json!({"pid": pid, "start": start_time_of(pid), "boot": boot_id()}).to_string(),
            )
            .unwrap();
        },
        Some(fake_library()),
    )
    .await;
    let mut client = Client::connect(&lamp).await;
    // Never `stopped` while some of the leftover outlives SIGKILL: `stopping`
    // with its pid, and a stop or removal fails saying why.
    let state = app_state(&mut client, "quiet").await.unwrap();
    assert_eq!(
        (&state["state"], &state["pid"]),
        (&json!("stopping"), &json!(pid)),
        "{state}"
    );
    let stop = client.call("apps/stop", json!({"name": "quiet"})).await;
    assert!(
        stop.as_ref()
            .is_err_and(|why| why.contains("not all ended after SIGKILL")),
        "{stop:?}"
    );
    let remove = client.call("apps/remove", json!({"name": "quiet"})).await;
    assert!(remove.is_err(), "{remove:?}");
    assert!(lamp.root.join("apps/quiet").is_dir());
    // The leftover itself died at SIGTERM: reaped here, and its group no
    // longer stuck, the app is stopped, and stays so.
    leftover.wait().unwrap();
    lamp_bridge::test_stick_group(pid, false);
    let until = Instant::now() + WAIT;
    loop {
        let state = app_state(&mut client, "quiet").await.unwrap();
        if state["state"] == "stopped" {
            assert_eq!(state["pid"], Value::Null, "{state}");
            break;
        }
        assert_eq!(state["state"], "stopping", "{state}");
        assert!(Instant::now() < until, "still {state}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!lamp.root.join("apps/.run/quiet.pid").exists());
}

/// A port nobody listens on now.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn alive(pid: i32) -> bool {
    rustix::process::test_kill_process(rustix::process::Pid::from_raw(pid).unwrap()).is_ok()
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(15);
    while !done() {
        assert!(Instant::now() < until, "{what}");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_bridge_killed_outright_ends_its_leftover_app_and_all_it_started() {
    let root = PathBuf::from(format!("/tmp/lbr-it-{}-orphan", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let app = root.join("apps/forever");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(root.join("bus")).unwrap();
    // A deployed app, as a deploy leaves it: its files and the bridge's note.
    std::fs::write(app.join("main.py"), family("runs")).unwrap();
    std::fs::write(
        app.join(".lamp-app.json"),
        r#"{"entry":"main.py","stopped":false}"#,
    )
    .unwrap();
    let bridge = || bridge_binary(&root, free_port());
    let mut first = bridge();
    wait_for("the app and its child", || generations(&app).len() == 1);
    let (leader, child) = generations(&app)[0];
    assert!(root.join("apps/.run/forever.pid").is_file(), "its pidfile");
    // Killed outright: nothing of the bridge runs to end its app.
    first.kill().unwrap();
    first.wait().unwrap();
    thread::sleep(Duration::from_millis(300));
    assert!(
        alive(leader) && alive(child),
        "the app outlives a bridge killed outright"
    );
    // The next bridge ends all of it, the program at SIGTERM and its child,
    // which ignores that, at SIGKILL, before the app starts again.
    let mut second = bridge();
    wait_for("the app started again", || generations(&app).len() == 2);
    assert!(
        !running(leader) && !running(child),
        "the leftover had ended before the app started again"
    );
    let (leader, child) = generations(&app)[1];
    // Killed outright again, and the program ended by itself after: its
    // child lives on alone in the program's group.
    second.kill().unwrap();
    second.wait().unwrap();
    rustix::process::kill_process(
        rustix::process::Pid::from_raw(leader).unwrap(),
        rustix::process::Signal::KILL,
    )
    .unwrap();
    wait_for("the program ended", || !alive(leader));
    assert!(alive(child), "its child outlives it");
    let mut third = bridge();
    wait_for("the app started a third time", || {
        generations(&app).len() == 3
    });
    assert!(
        !running(child),
        "a leftover's child is ended though the program that started it is gone"
    );
    // A clean stop ends the app, all of it.
    let (leader, child) = generations(&app)[2];
    rustix::process::kill_process(
        rustix::process::Pid::from_raw(third.id() as i32).unwrap(),
        rustix::process::Signal::TERM,
    )
    .unwrap();
    third.wait().unwrap();
    assert!(
        !running(leader) && !running(child),
        "the app ended with its bridge"
    );
    assert!(
        !root.join("apps/.run/forever.pid").exists(),
        "its pidfile went with it"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_stop_cut_short_by_a_killed_bridge_is_finished_by_the_next() {
    let root = PathBuf::from(format!("/tmp/lbr-it-{}-cutstop", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let app = root.join("apps/stubborn");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(root.join("bus")).unwrap();
    // A program that ignores SIGTERM, and its child that does too: a stop
    // waits 2 s for them before SIGKILL.
    std::fs::write(app.join("main.py"), family("ignores")).unwrap();
    std::fs::write(
        app.join(".lamp-app.json"),
        r#"{"entry":"main.py","stopped":false}"#,
    )
    .unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let port = free_port();
    let mut first = bridge_binary(&root, port);
    wait_for("the app and its child", || generations(&app).len() == 1);
    let (leader, child) = generations(&app)[0];
    // The stop is noted at once, then its 2 s run: the bridge is killed
    // outright in them.
    runtime.block_on(async {
        let mut client = Client::connect_to(SocketAddr::from(([127, 0, 0, 1], port))).await;
        client
            .send_call("apps/stop", json!({"name": "stubborn"}))
            .await;
        until("the stop is noted", || {
            std::fs::read_to_string(app.join(".lamp-app.json"))
                .is_ok_and(|note| note.contains("\"stopped\":true"))
        })
        .await;
    });
    first.kill().unwrap();
    first.wait().unwrap();
    assert!(alive(leader) && alive(child), "the stop was cut short");
    // The next bridge keeps the app stopped and still ends the leftover: it
    // says `stopped` only once none of it is left.
    let port = free_port();
    let mut second = bridge_binary(&root, port);
    runtime.block_on(async {
        let mut client = Client::connect_to(SocketAddr::from(([127, 0, 0, 1], port))).await;
        let until = Instant::now() + WAIT;
        loop {
            let state = app_state(&mut client, "stubborn").await.unwrap();
            if state["state"] == "stopped" {
                assert!(
                    !running(leader) && !running(child),
                    "stopped, and nothing of it runs: {state}"
                );
                assert_eq!(state["pid"], Value::Null);
                break;
            }
            assert_eq!(state["state"], "stopping", "{state}");
            assert_eq!(state["pid"], leader, "{state}");
            assert!(Instant::now() < until, "still {state}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    thread::sleep(Duration::from_millis(500));
    assert_eq!(generations(&app).len(), 1, "it was not started again");
    assert!(!root.join("apps/.run/stubborn.pid").exists());
    second.kill().unwrap();
    second.wait().unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_removed_app_stays_removed_when_the_bridge_starts_again() {
    // The Reviewer's repro on #9447 at 7af93e2fe0: a stopped app, a whole new
    // version beside it (so an earlier bridge's one waits, its place taken),
    // and an earlier bridge's whole new version that is to run.
    let root = PathBuf::from(format!("/tmp/lbr-it-{}-removed", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("bus")).unwrap();
    let ran = root.join("ran.txt");
    for (folder, stopped) in [
        ("ghost", true),
        (".deploying-ghost", false),
        (".deploy-ghost-4242", false),
    ] {
        let app = root.join("apps").join(folder);
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(
            app.join("main.py"),
            format!(
                "import time\nwith open({:?}, 'a') as f:\n    f.write({folder:?} + '\\n')\nwhile True:\n    time.sleep(0.2)\n",
                ran.display().to_string()
            ),
        )
        .unwrap();
        std::fs::write(
            app.join(".lamp-app.json"),
            json!({"entry": "main.py", "stopped": stopped}).to_string(),
        )
        .unwrap();
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let stop = |mut bridge: std::process::Child| {
        rustix::process::kill_process(
            rustix::process::Pid::from_raw(bridge.id() as i32).unwrap(),
            rustix::process::Signal::TERM,
        )
        .unwrap();
        bridge.wait().unwrap();
    };
    let port = free_port();
    let first = bridge_binary(&root, port);
    runtime.block_on(async {
        let mut client = Client::connect_to(SocketAddr::from(([127, 0, 0, 1], port))).await;
        assert_eq!(
            app_state(&mut client, "ghost").await.unwrap()["state"],
            "stopped"
        );
        assert_eq!(
            client.call("apps/remove", json!({"name": "ghost"})).await,
            Ok(json!({"name": "ghost", "removed": true}))
        );
    });
    stop(first);
    // Started again, the bridge finds nothing of it to put back or run.
    let port = free_port();
    let second = bridge_binary(&root, port);
    runtime.block_on(async {
        let mut client = Client::connect_to(SocketAddr::from(([127, 0, 0, 1], port))).await;
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            assert_eq!(
                app_state(&mut client, "ghost").await,
                None,
                "the removed app came back"
            );
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    });
    stop(second);
    assert!(
        !ran.exists(),
        "none of it ran: {:?}",
        std::fs::read_to_string(&ran)
    );
    let left: Vec<String> = std::fs::read_dir(root.join("apps"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().into_string().unwrap())
        .filter(|name| name.contains("ghost"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    std::fs::remove_dir_all(&root).unwrap();
}

/// This boot, as the bridge's pidfiles name it.
fn boot_id() -> String {
    if let Ok(id) = std::fs::read_to_string("/proc/sys/kernel/random/boot_id") {
        return format!("linux:{}", id.trim());
    }
    let out = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "kern.bootsessionuuid"])
        .output()
        .unwrap();
    format!("macos:{}", String::from_utf8_lossy(&out.stdout).trim())
}

#[test]
fn a_pid_given_to_another_process_is_never_ended() {
    // A pidfile of this boot naming a live process of someone else's, which
    // leads a group of its own, started at another time: left alone.
    let root = PathBuf::from(format!("/tmp/lbr-it-{}-reuse", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let app = root.join("apps/other");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(root.join("apps/.run")).unwrap();
    std::fs::create_dir_all(root.join("bus")).unwrap();
    std::fs::write(app.join("main.py"), "import time\ntime.sleep(30)\n").unwrap();
    std::fs::write(
        app.join(".lamp-app.json"),
        r#"{"entry":"main.py","stopped":false}"#,
    )
    .unwrap();
    use std::os::unix::process::CommandExt;
    let mut bystander = std::process::Command::new("sleep")
        .arg("30")
        .process_group(0)
        .spawn()
        .unwrap();
    let pid = bystander.id();
    std::fs::write(
        root.join("apps/.run/other.pid"),
        json!({"pid": pid, "start": "linux:1", "boot": boot_id()}).to_string(),
    )
    .unwrap();
    let mut bridge = bridge_binary(&root, free_port());
    // The app runs with a pidfile of its own, and the bystander still lives.
    let mine = root.join("apps/.run/other.pid");
    let read =
        || -> Option<Value> { serde_json::from_str(&std::fs::read_to_string(&mine).ok()?).ok() };
    wait_for("the app's own pidfile", || {
        read().is_some_and(|note| note["pid"] != pid)
    });
    assert_eq!(
        read().unwrap()["boot"],
        boot_id(),
        "the boot as the bridge names it"
    );
    assert!(
        alive(pid as i32),
        "a process with the pid but another start time is left alone"
    );
    bridge.kill().unwrap();
    bridge.wait().unwrap();
    bystander.kill().unwrap();
    bystander.wait().unwrap();
    // The app the killed bridge left: ended by hand here.
    if let Some(app_pid) = read().and_then(|note| note["pid"].as_i64()) {
        let _ = rustix::process::kill_process_group(
            rustix::process::Pid::from_raw(app_pid as i32).unwrap(),
            rustix::process::Signal::KILL,
        );
    }
    std::fs::remove_dir_all(&root).unwrap();
}

/// The bridge's binary on `port`, its bus, runtime and apps under `root`.
fn bridge_binary(root: &Path, port: u16) -> std::process::Child {
    std::process::Command::new(env!("CARGO_BIN_EXE_pai-bridge"))
        .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
        .arg("--bus-root")
        .arg(root.join("bus"))
        .arg("--run")
        .arg(root.join("run"))
        .arg("--apps")
        .arg(root.join("apps"))
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap()
}

/// A service call crosses the real WebSocket and Unix-socket boundaries;
/// only the agent/Tasks endpoint is a local stand-in. No model is called.
#[tokio::test]
async fn slow_admission_is_separate_from_final_words_and_survives_caller_disconnect() {
    for say in [None, Some(false), Some(true)] {
        const STORE: &str = "55555555555555555555555555555555";
        let lamp = Lamp::start(|_, _| {}).await;
        let sockets = Sockets::under(&lamp.run);
        let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = finished.clone();
        std::fs::create_dir_all(&sockets.tasks).unwrap();
        let public = tokio::net::UnixListener::bind(sockets.tasks.join("request.sock")).unwrap();
        let public_worker = tokio::spawn(async move {
            loop {
                let (stream, _) = public.accept().await.unwrap();
                let seen = seen.clone();
                tokio::spawn(async move {
                    use tokio::io::AsyncBufReadExt;
                    let mut reader = tokio::io::BufReader::new(stream);
                    let mut line = String::new();
                    reader.read_line(&mut line).await.unwrap();
                    let request: Value = serde_json::from_str(&line).unwrap();
                    let mut answer = match request["op"].as_str().unwrap() {
                        "status" => {
                            json!({"summary":{"session_id":"66666666666666666666666666666666"}})
                        }
                        "get_task" => json!({"task":{"id":42,"dispatch":{"state":"accepted"}},
                        "observations":if seen.load(Ordering::Acquire) {
                            json!([{"id":1,"digest":"answer-digest","state":"idle"}])
                        } else {json!([])}}),
                        "get_observation" => {
                            assert_eq!(request["id"], 42);
                            assert_eq!(request["observation_id"], 1);
                            json!({"id":42,"observation":{"id":1,"digest":"answer-digest"},
                            "data":{"state":"idle","answer":"Tomorrow will be sunny."}})
                        }
                        other => panic!("unexpected {other}"),
                    };
                    answer["ok"] = json!(true);
                    answer["store_id"] = json!(STORE);
                    answer["revision"] = json!(0);
                    reader
                        .get_mut()
                        .write_all(format!("{answer}\n").as_bytes())
                        .await
                        .unwrap();
                });
            }
        });
        let trusted = fake_stream(&sockets.tasks.join("voice.sock"), move |line| {
            let request: Value = serde_json::from_str(line).unwrap();
            let mut reply = match request["op"].as_str().unwrap() {
                "prepare" => {
                    assert_eq!(request["target"], "lamp");
                    assert_eq!(request["no_news"], !say.unwrap_or(false));
                    json!({"id":42,"prepared_digest":"prepared-digest"})
                }
                "confirm" => {
                    assert_eq!(request["id"], 42);
                    assert_eq!(request["prepared_digest"], "prepared-digest");
                    json!({"id":42,"queued":true})
                }
                other => panic!("unexpected {other}"),
            };
            reply["ok"] = json!(true);
            reply["store_id"] = json!(STORE);
            reply["revision"] = json!(1);
            format!("{reply}\n")
        });
        let mut observer = Client::connect(&lamp).await;
        observer.subscribe(81, "think/slow/events").await;
        // A response on this connection establishes that subscribe was handled.
        observer
            .call("think/fast", json!({"prompt":"barrier"}))
            .await
            .unwrap_err();
        let mut caller = Client::connect(&lamp).await;
        let mut request = json!({"task":"Check tomorrow's weather"});
        if let Some(say) = say {
            request["say"] = json!(say);
        }
        let began = Instant::now();
        let admitted = caller.call("think/slow", request).await.unwrap();
        let admission_ms = began.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(admitted, json!({"task_id":"42","store":STORE}));
        assert!(!finished.load(Ordering::Acquire));
        // Conservative regression bound on a shared host, separate from the
        // measured <250 ms product target and unmeasured lamp performance.
        assert!(admission_ms < 1000.0, "{admission_ms} ms");
        drop(caller);
        assert!(trusted.recv_timeout(WAIT).unwrap().contains("prepare"));
        assert!(trusted.recv_timeout(WAIT).unwrap().contains("confirm"));
        finished.store(true, Ordering::Release);
        let began_final = Instant::now();
        let event = loop {
            let event = observer.data(81).await;
            if event["store"] == STORE && event["task_id"] == "42" && event["state"] == "finished" {
                break event;
            }
        };
        assert_eq!(event["answer"], "Tomorrow will be sunny.");
        assert_eq!(event["completion"], "unverified");
        assert_eq!(event["untrusted"], true);
        eprintln!(
            "slow local-stub say={say:?} admission_ms={admission_ms:.2} answer_observed_ms={:.2}",
            began_final.elapsed().as_secs_f64() * 1000.0
        );
        public_worker.abort();
    }
}

/// #9433's HOLD: Tasks answers a confirm `uncertain` when its store's
/// receipt is late, and the confirm may have committed. The bridge sends the
/// very same guarded line again, as Voice does (`ASK_AGAIN`), and Tasks gives
/// back what was done; still unsure after three sends, the job keeps its
/// watcher as `unknown`. Either way the job is followed to its final words,
/// never failed so that a second submit could start it twice.
#[tokio::test]
async fn an_uncertain_confirm_is_sent_again_unchanged_and_its_job_followed() {
    // Each store's Tasks answers this many confirms `uncertain` first.
    for (store, unsure) in [
        ("88888888888888888888888888888888", 1),
        ("99999999999999999999999999999999", u32::MAX),
    ] {
        let lamp = Lamp::start(|_, _| {}).await;
        let sockets = Sockets::under(&lamp.run);
        let _read = fake_stream(&sockets.tasks.join("request.sock"), move |line| {
            let request: Value = serde_json::from_str(line).unwrap();
            let mut answer = match request["op"].as_str().unwrap() {
                "status" => json!({"summary":{"session_id":"66666666666666666666666666666666"}}),
                "get_task" => json!({"task":{"id":42,"dispatch":{"state":"accepted"}},
                    "observations":[{"id":1,"digest":"answer-digest","state":"idle"}]}),
                "get_observation" => {
                    json!({"id":42,"observation":{"id":1,"digest":"answer-digest"},
                        "data":{"state":"idle","answer":"Tomorrow will be sunny."}})
                }
                other => panic!("unexpected {other}"),
            };
            answer["ok"] = json!(true);
            answer["store_id"] = json!(store);
            answer["revision"] = json!(0);
            format!("{answer}\n")
        });
        let confirms = AtomicU32::new(0);
        let trusted = fake_stream(&sockets.tasks.join("voice.sock"), move |line| {
            let request: Value = serde_json::from_str(line).unwrap();
            let mut reply = match request["op"].as_str().unwrap() {
                "prepare" => json!({"id":42,"prepared_digest":"prepared-digest"}),
                // pai-tasks' answer when its store's receipt is late.
                "confirm" if confirms.fetch_add(1, Ordering::Relaxed) < unsure => {
                    let late =
                        json!({"ok":false,"error":"uncertain","message":"No receipt arrived."});
                    return format!("{late}\n");
                }
                // The same line again: what was done, as Tasks gives it back.
                "confirm" => json!({"id":42,"queued":true}),
                other => panic!("unexpected {other}"),
            };
            reply["ok"] = json!(true);
            reply["store_id"] = json!(store);
            reply["revision"] = json!(1);
            format!("{reply}\n")
        });
        let mut observer = Client::connect(&lamp).await;
        observer.subscribe(81, "think/slow/events").await;
        // A response on this connection establishes that subscribe was handled.
        observer
            .call("think/fast", json!({"prompt":"barrier"}))
            .await
            .unwrap_err();
        let mut caller = Client::connect(&lamp).await;
        let began = Instant::now();
        let admitted = caller
            .call("think/slow", json!({"task":"Check tomorrow's weather"}))
            .await;
        let admission_ms = began.elapsed().as_secs_f64() * 1000.0;
        assert!(trusted.recv_timeout(WAIT).unwrap().contains("prepare"));
        let first = trusted.recv_timeout(WAIT).unwrap();
        assert!(first.contains(r#""op":"confirm""#), "{first}");
        if unsure == 1 {
            // The committed confirm given back: an ordinary admission.
            assert_eq!(admitted, Ok(json!({"task_id":"42","store":store})));
            assert_eq!(trusted.recv_timeout(WAIT).unwrap(), first);
        } else {
            // Still unsure after three sends: this exact job, still watched.
            let why = admitted.unwrap_err();
            assert!(
                why.contains(&format!("confirmation outcome unknown for {store}:42")),
                "{why}"
            );
            for _ in 1..3 {
                assert_eq!(trusted.recv_timeout(WAIT).unwrap(), first);
            }
        }
        // Never a fourth send, nor a line with a fresh guard.
        assert!(trusted.recv_timeout(Duration::from_millis(200)).is_err());
        let mut states = Vec::new();
        let event = loop {
            let event = observer.data(81).await;
            if event["store"] == store && event["task_id"] == "42" {
                if event["state"] == "finished" {
                    break event;
                }
                states.push(event["state"].clone());
            }
        };
        assert_eq!(states, [if unsure == 1 { "queued" } else { "unknown" }]);
        assert_eq!(event["answer"], "Tomorrow will be sunny.");
        assert_eq!(event["untrusted"], true);
        eprintln!("slow uncertain confirm unsure={unsure} admission_ms={admission_ms:.2}");
    }
}

#[tokio::test]
async fn both_name_generations_share_one_typed_channel_and_private_boundary() {
    use pai_bus::compat::{schema_for, topic_for};
    let private = pai_msgs::STAYS_ON_THE_LAMP
        .iter()
        .copied()
        .find(|topic| topic_for(topic, true) != topic_for(topic, false))
        .expect("a private topic with both names");
    let old = topic_for("robot/health", false);
    let old_type = schema_for("pai_msgs/Health", false);
    let lamp = Lamp::start(|bus, _| {
        let declared = Declaration::new(&old_type, 1, Kind::Latest);
        let mut state = bus.publisher_declared(old, &declared, "fixture").unwrap();
        state.publish_json(1, &json!({"n":1})).unwrap();
        bus.publisher_declared(private, &declared, "fixture")
            .unwrap();
    })
    .await;
    let mut reader = lamp
        .bus
        .subscribe_typed("robot/health", "reader", "pai_msgs/Health")
        .unwrap();
    assert!(
        lamp.bus
            .subscribe_typed(old, "wrong", "pai_msgs/Other")
            .is_err()
    );
    assert!(
        lamp.bus
            .publisher_declared(
                "robot/health",
                &Declaration::new("pai_msgs/Other", 1, Kind::Latest),
                "other"
            )
            .is_err()
    );
    for robot in [false, true] {
        let mut client = Client::with_names(lamp.address, robot).await;
        let topic = topic_for("robot/health", robot);
        assert_eq!(
            client.channel(topic).await["schemaName"],
            schema_for("pai_msgs/Health", robot).as_ref()
        );
        assert!(!client.has_channel(topic_for("robot/health", !robot)));
        assert!(
            client
                .services
                .iter()
                .any(|s| s["name"] == topic_for("robot/socket", robot))
        );
        assert!(
            !client
                .services
                .iter()
                .any(|s| s["name"] == topic_for("robot/socket", !robot))
        );
        assert!(!client.has_channel(topic_for(private, robot)));
        client.send(json!({"op":"advertise","channels":[{"id":4,"topic":topic_for(private, !robot),"encoding":"json"}]})).await;
        assert!(status(&mut client).await.contains("did"));
        client.subscribe(1, topic).await;
        assert_eq!(client.data(1).await, json!({"n":1}));
    }
    let mut state = lamp
        .bus
        .publisher_declared(
            "robot/health",
            &Declaration::new("pai_msgs/Health", 1, Kind::Latest),
            "other",
        )
        .unwrap();
    state.publish_json(2, &json!({"n":2})).unwrap();
    assert!(reader.recv(WAIT).unwrap().is_some());
    assert!(reader.recv(Duration::from_millis(50)).unwrap().is_none());
    assert_eq!(
        lamp.bus.latest(old).unwrap().unwrap().payload,
        lamp.bus.latest("robot/health").unwrap().unwrap().payload
    );
}
