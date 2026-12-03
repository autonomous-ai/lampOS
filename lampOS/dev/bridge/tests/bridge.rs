//! The bridge end to end, in this process: a temporary bus root, fake
//! sockets where the lamp's programs would be, and a WebSocket client that
//! speaks `foxglove.websocket.v1` as Foxglove and Mirror do.
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use lamp_bridge::{Config, Sockets};
use lamp_bus::{Bus, Declaration, Kind};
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
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(lamp_bridge::serve(listener, config, std::future::pending()));
        Self {
            root,
            bus,
            run,
            address,
        }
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
        let mut request = format!("ws://{}/", lamp.address)
            .into_client_request()
            .unwrap();
        request.headers_mut().insert(
            "Sec-WebSocket-Protocol",
            "foxglove.websocket.v1".parse().unwrap(),
        );
        let stream = TcpStream::connect(lamp.address).await.unwrap();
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
        "lamp/socket",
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
    let echo = lamp.run.join("x/echo.sock");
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

    // lamp/socket: any stream socket, every reply line.
    assert_eq!(
        client
            .call(
                "lamp/socket",
                json!({"path": echo, "line": {"op": "status"}})
            )
            .await,
        Ok(json!({"lines": [{"op": "status"}, "plain words"]}))
    );
    assert_eq!(echoed.recv_timeout(WAIT).unwrap(), r#"{"op":"status"}"#);
    assert_eq!(
        client
            .call(
                "lamp/socket",
                json!({"path": lamp.run.join("none.sock"), "line": {}})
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
    let silent = lamp.run.join("x/silent.sock");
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
                "lamp/socket",
                json!({"path": silent, "line": {}, "timeout_ms": 200})
            )
            .await,
        Err("no reply line within 200 ms".to_owned())
    );
    assert_eq!(
        client.call("lamp/socket", json!({"line": {}})).await,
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

#[tokio::test]
async fn the_camera_channel_carries_the_eyes_newest_frame_as_base64_jpeg() {
    let lamp = Lamp::start(|_, _| {}).await;
    let sight = Sockets::under(&lamp.run).sight;
    std::fs::create_dir_all(sight.parent().unwrap()).unwrap();
    let jpeg = [0xff, 0xd8, 0x01, 0x02, 0x03, 0xff, 0xd9];
    std::fs::write(&sight, jpeg).unwrap();
    let mut client = Client::connect(&lamp).await;
    client.subscribe(7, "camera/jpeg").await;
    let image = client.data(7).await;
    assert_eq!(image["format"], "jpeg");
    assert_eq!(image["frame_id"], "camera");
    assert!(image["timestamp"]["sec"].as_u64().unwrap() > 0);
    assert!(image["timestamp"]["nsec"].is_u64());
    let data = base64::engine::general_purpose::STANDARD
        .decode(image["data"].as_str().unwrap())
        .unwrap();
    assert_eq!(data, jpeg);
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

/// The same for replies (the reviewers on #9431 at `1e77fb21b7`): a client
/// that calls, one call at a time, for replies of 1 MiB and reads nothing
/// has no more of them wait than its budget and its calls' 16 places allow,
/// each place held until its reply is written; and once it reads, every
/// call is answered, a reply or a failure saying why.
#[tokio::test]
async fn a_client_that_never_reads_has_its_replies_held_to_its_budget() {
    const CALLS: usize = 40;
    let lamp = Lamp::start(|_, _| {}).await;
    let big = lamp.run.join("x/big.sock");
    let _asked = fake_stream(&big, |_| format!("{}\n", "a".repeat(1024 * 1024 - 1)));
    let mut client = Client::connect(&lamp).await;
    for _ in 0..CALLS {
        client
            .send_call("lamp/socket", json!({"path": big, "line": "x"}))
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

#[tokio::test]
async fn the_camera_reads_only_the_eyes_folder_and_no_client_names_its_frame() {
    use base64::Engine as _;
    let lamp = Lamp::start(|_, _| {}).await;
    let sight = Sockets::under(&lamp.run).sight;
    let eyes = sight.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&eyes).unwrap();
    let jpeg = |n: u8| vec![0xff, 0xd8, n, 0xff, 0xd9];
    std::fs::write(&sight, jpeg(1)).unwrap();
    let outside = lamp.root.join("elsewhere.jpg");
    std::fs::write(&outside, jpeg(2)).unwrap();
    let linked = eyes.join("linked.jpg");
    std::os::unix::fs::symlink(&outside, &linked).unwrap();
    let inside = eyes.join("camera.jpg");
    let mut eyes_publisher = lamp
        .bus
        .publisher_declared(
            lamp_msgs::ImageRef::TOPIC,
            &lamp_msgs::ImageRef::declaration(),
            "fixture",
        )
        .unwrap();
    let mut client = Client::connect(&lamp).await;
    client.subscribe(7, "camera/jpeg").await;
    let mut name = |path: &Path| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64();
        eyes_publisher
            .publish_json(
                1,
                &json!({"path": path, "width": 320, "height": 240, "encoding": "jpeg", "stamp": now}),
            )
            .unwrap();
    };
    let frame = |image: &Value| {
        base64::engine::general_purpose::STANDARD
            .decode(image["data"].as_str().unwrap())
            .unwrap()
    };
    // A frame named outside the eyes' folder, straight or through a link in
    // it, fresh: never read. The sight file is: each case writes a new one
    // and waits until it comes, so each case sees a frame.
    for (named, fallback) in [(&outside, 10), (&linked, 11)] {
        std::fs::write(&outside, jpeg(2)).unwrap();
        name(named);
        tokio::time::sleep(Duration::from_millis(100)).await;
        std::fs::write(&sight, jpeg(fallback)).unwrap();
        let until = Instant::now() + WAIT;
        loop {
            let image = frame(&client.data(7).await);
            assert_ne!(image, jpeg(2), "{} was read", named.display());
            if image == jpeg(fallback) {
                break;
            }
            assert!(
                Instant::now() < until,
                "no sight frame with {}",
                named.display()
            );
        }
    }
    // One in it is.
    std::fs::write(&inside, jpeg(3)).unwrap();
    name(&inside);
    let until = Instant::now() + WAIT;
    while frame(&client.data(7).await) != jpeg(3) {
        assert!(Instant::now() < until, "the eyes' own frame never came");
    }
    // A client may not publish on the eyes' topic.
    client
        .send(json!({"op": "advertise", "channels": [{"id": 1, "topic": "camera/image", "encoding": "json", "schemaName": "lamp_msgs/ImageRef"}]}))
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
    let big = lamp.run.join("x/big.sock");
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
        .call("lamp/socket", json!({"path": big, "line": "exactly"}))
        .await
        .unwrap();
    assert_eq!(whole["lines"][0].as_str().unwrap().len(), MOST - 1);
    assert_eq!(whole.get("timed_out"), None);
    for line in ["over", "json"] {
        assert_eq!(
            client
                .call("lamp/socket", json!({"path": big, "line": line}))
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
    let echo = lamp.run.join("x/echo.sock");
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
                "lamp/socket",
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

/// A service call crosses the real WebSocket and Unix-socket boundaries;
/// only the agent/Tasks endpoint is a local stand-in. No model is called.
#[tokio::test]
async fn slow_admission_is_separate_from_final_words_and_survives_caller_disconnect() {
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
    let trusted = fake_stream(&sockets.tasks.join("voice.sock"), |line| {
        let request: Value = serde_json::from_str(line).unwrap();
        let mut reply = match request["op"].as_str().unwrap() {
            "prepare" => {
                assert_eq!(request["target"], "lamp");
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
    let began = Instant::now();
    let admitted = caller
        .call("think/slow", json!({"task":"Check tomorrow's weather"}))
        .await
        .unwrap();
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
        "slow local-stub admission_ms={admission_ms:.2} answer_observed_ms={:.2}",
        began_final.elapsed().as_secs_f64() * 1000.0
    );
    public_worker.abort();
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
                // lamp-tasks' answer when its store's receipt is late.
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
