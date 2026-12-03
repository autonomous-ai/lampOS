//! The ROS-style layer end to end on localhost, as `door.rs` does the door:
//! TLS pinned to the lamp's own certificate, a code from the owner's admin
//! socket, pair, hello, the `ros` op, and then Foxglove frames over the same
//! socket, on a real bus in a temporary folder, with the real router
//! (`Services`), the real feeds, the writer and the client's own topics
//! (docs/ros-door.md). The lamp's parts are a double that finishes a `say` at
//! once, as a voice with nothing to wait for does.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt as _, StreamExt as _};
use lamp_bus::{Bus, Declaration, Kind};
use lamp_control::protocol::Grant;
use lamp_control::ros::allow::Allow;
use lamp_control::ros::shared;
use lamp_control::{cert, pairing, server, session};
use ring::signature::{Ed25519KeyPair, KeyPair as _};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};
use tokio_tungstenite::tungstenite::Message;

struct Lamp {
    address: std::net::SocketAddr,
    admin: std::path::PathBuf,
    identity: cert::Identity,
    dir: std::path::PathBuf,
    bus: Bus,
    /// Whether the lamp is private, which a test turns on and off.
    private: Arc<AtomicBool>,
    /// Each op the parts were given, as the protocol says it.
    log: Arc<std::sync::Mutex<Vec<Value>>>,
    /// The clients the parts were told had gone.
    gone: Arc<std::sync::Mutex<Vec<String>>>,
}

/// Parts whose `say` is taken and finishes at once, whose `light` is refused
/// while the lamp is private, and that note each op they were given; every
/// other op is taken.
struct SaysAtOnce {
    events: lamp_control::parts::Events,
    log: Arc<std::sync::Mutex<Vec<Value>>>,
    private: Arc<AtomicBool>,
    /// Each client the door said had gone (its last connection ended).
    gone: Arc<std::sync::Mutex<Vec<String>>>,
}

impl session::Parts for SaysAtOnce {
    fn act(
        &mut self,
        client: &str,
        re: u64,
        op: &lamp_control::protocol::Op,
        _: u64,
    ) -> Result<Value, lamp_control::protocol::Error> {
        self.log
            .lock()
            .unwrap()
            .push(serde_json::to_value(op).unwrap());
        match op {
            lamp_control::protocol::Op::Say { .. } => {
                (self.events)(client, json!({"ev": "done", "re": re, "how": "finished"}));
            }
            lamp_control::protocol::Op::Light { .. } if self.private.load(Ordering::SeqCst) => {
                return Err(lamp_control::protocol::Error::new(
                    lamp_control::protocol::ErrorCode::Private,
                    "the lamp is private",
                ));
            }
            _ => {}
        }
        Ok(json!({"to": "voice"}))
    }
    fn state(&self, _: lamp_control::protocol::StateKind) -> Value {
        Value::Null
    }
    fn stop(&mut self, _: &str, _: u64) {}
    fn gone(&mut self, client: &str, _: u64) {
        self.gone.lock().unwrap().push(client.to_owned());
    }
}

/// A lamp with the ROS layer on, a bus of its own and the real router.
async fn lamp(name: &str, layer: bool) -> Lamp {
    let log: Arc<std::sync::Mutex<Vec<Value>>> = Arc::default();
    let private = Arc::new(AtomicBool::new(false));
    let (kept, flag) = (log.clone(), private.clone());
    let gone: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
    let heard = gone.clone();
    let mut lamp = lamp_made(name, layer, log, private, move |events| {
        Box::new(SaysAtOnce {
            events,
            log: kept,
            private: flag,
            gone: heard,
        })
    })
    .await;
    lamp.gone = gone;
    lamp
}

/// A lamp whose parts are made from the server's own events.
async fn lamp_made(
    name: &str,
    layer: bool,
    log: Arc<std::sync::Mutex<Vec<Value>>>,
    private: Arc<AtomicBool>,
    parts: impl FnOnce(lamp_control::parts::Events) -> Box<dyn session::Parts + Send>,
) -> Lamp {
    let dir = std::env::temp_dir().join(format!("lamp-control-ros-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bus")).unwrap();
    let identity = cert::load_or_make(&dir, "lamp-test").unwrap();
    let door = session::Door::new(
        "lamp-test",
        "Lamp",
        identity.pin_bytes(),
        pairing::Clients::default(),
        Some(dir.join("clients.json")),
    )
    .with_ros(layer);
    let shared = server::Shared::new_with(door, identity.pin.clone(), parts);
    shared.set_listening(true);
    let bus = Bus::new(dir.join("bus"))
        .unwrap()
        .rescan_every(Duration::from_millis(10));
    let flag = private.clone();
    shared.set_private(Arc::new(move || flag.load(Ordering::SeqCst)));
    shared.set_ros_layer(
        Some(bus.clone()),
        Arc::new(lamp_control::ros::services::Services::new()),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let admin = dir.join("admin.sock");
    let owner = tokio::net::UnixListener::bind(&admin).unwrap();
    tokio::spawn(server::admin(owner, shared.clone()));
    tokio::spawn(server::serve(
        listener,
        server::acceptor(&identity).unwrap(),
        shared.clone(),
    ));
    Lamp {
        address,
        admin,
        identity,
        dir,
        bus,
        private,
        log,
        gone: Arc::default(),
    }
}

impl Drop for Lamp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_rustls::client::TlsStream<tokio::net::TcpStream>>;

/// A client trusting only the lamp's own certificate.
async fn connect(lamp: &Lamp) -> Socket {
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(rustls::pki_types::CertificateDer::from(
            lamp.identity.cert.clone(),
        ))
        .unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let tcp = tokio::net::TcpStream::connect(lamp.address).await.unwrap();
    let name = rustls::pki_types::ServerName::try_from("lamp-test.local").unwrap();
    let tls = tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
        .unwrap();
    let url = format!("wss://lamp-test.local:{}/v1", lamp.address.port());
    tokio_tungstenite::client_async(url, tls)
        .await
        .map(|(socket, _)| socket)
        .unwrap()
}

/// The next frame of any kind, waiting up to `within`.
async fn frame_within(socket: &mut Socket, within: Duration) -> Message {
    loop {
        let message = tokio::time::timeout(within, socket.next())
            .await
            .expect("a frame in time")
            .expect("the connection is open")
            .expect("a frame");
        if !matches!(message, Message::Ping(_) | Message::Pong(_)) {
            return message;
        }
    }
}

async fn frame(socket: &mut Socket) -> Message {
    frame_within(socket, Duration::from_secs(5)).await
}

/// The next text frame as JSON (a binary one is a failure).
async fn json_frame(socket: &mut Socket) -> Value {
    match frame(socket).await {
        Message::Text(text) => serde_json::from_str(text.as_str()).unwrap(),
        other => panic!("a text frame, not {other:?}"),
    }
}

async fn send(socket: &mut Socket, frame: Value) -> Value {
    socket.send(Message::text(frame.to_string())).await.unwrap();
    json_frame(socket).await
}

async fn admin(lamp: &Lamp, asked: Value) -> Value {
    let stream = tokio::net::UnixStream::connect(&lamp.admin).await.unwrap();
    let (read, mut write) = stream.into_split();
    write
        .write_all(format!("{asked}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::io::BufReader::new(read)
        .read_line(&mut line)
        .await
        .unwrap();
    serde_json::from_str(&line).unwrap()
}

/// Pair a computer with `grants` and say hello: a door socket, as `door.rs`.
async fn paired(lamp: &Lamp, grants: Value, seed: u8) -> Socket {
    let keys = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
    let key: [u8; 32] = keys.public_key().as_ref().try_into().unwrap();
    let issued = admin(lamp, json!({"code": {"grants": grants}})).await;
    let code = issued["code"].as_str().unwrap().to_owned();
    let mut socket = connect(lamp).await;
    let welcome = json_frame(&mut socket).await;
    let nonce: [u8; 32] = pairing::bytes_of(welcome["nonce"].as_str().unwrap()).unwrap();
    let proof = pairing::pair_proof(&code, &lamp.identity.pin_bytes(), &key, &nonce);
    let pair = json!({"id": 1, "op": "pair", "name": "test", "key": STANDARD.encode(key), "proof": STANDARD.encode(proof)});
    let paired = send(&mut socket, pair).await;
    let client = paired["client"]
        .as_str()
        .unwrap_or_else(|| panic!("{paired}"))
        .to_owned();
    let sig = keys.sign(&[pairing::HELLO_CONTEXT, &nonce].concat());
    let hello = send(
        &mut socket,
        json!({"id": 2, "op": "hello", "client": client, "sig": STANDARD.encode(sig)}),
    )
    .await;
    assert_eq!(hello["ok"], true, "{hello}");
    socket
}

/// A paired computer already speaking the ROS layer: `ros` answered ok, and
/// the lamp's `serverInfo`, its channels and its services read.
struct Ros {
    socket: Socket,
    /// Each channel the lamp listed: its id by topic.
    channels: std::collections::BTreeMap<String, u64>,
    /// Each service the lamp offered: its id by name.
    services: std::collections::BTreeMap<String, u64>,
    info: Value,
}

async fn ros(lamp: &Lamp, grants: &[&str], seed: u8) -> Ros {
    let mut socket = paired(lamp, json!(grants), seed).await;
    let ok = send(&mut socket, json!({"id": 3, "op": "ros"})).await;
    assert_eq!(ok["ok"], true, "{ok}");
    let info = json_frame(&mut socket).await;
    assert_eq!(info["op"], "serverInfo", "{info}");
    let mut channels = std::collections::BTreeMap::new();
    let mut services = std::collections::BTreeMap::new();
    // The lamp's two lists come after serverInfo, in this order.
    let listed = json_frame(&mut socket).await;
    assert_eq!(listed["op"], "advertise", "{listed}");
    for channel in listed["channels"].as_array().unwrap() {
        channels.insert(
            channel["topic"].as_str().unwrap().to_owned(),
            channel["id"].as_u64().unwrap(),
        );
    }
    let offered = json_frame(&mut socket).await;
    assert_eq!(offered["op"], "advertiseServices", "{offered}");
    for service in offered["services"].as_array().unwrap() {
        services.insert(
            service["name"].as_str().unwrap().to_owned(),
            service["id"].as_u64().unwrap(),
        );
    }
    Ros {
        socket,
        channels,
        services,
        info,
    }
}

/// A service call request: opcode 2, the service, the call, the encoding.
fn call_request(service: u64, call: u32, payload: &Value) -> Message {
    let mut bytes = vec![2u8];
    bytes.extend_from_slice(&(service as u32).to_le_bytes());
    bytes.extend_from_slice(&call.to_le_bytes());
    bytes.extend_from_slice(&4u32.to_le_bytes());
    bytes.extend_from_slice(b"json");
    bytes.extend_from_slice(payload.to_string().as_bytes());
    Message::binary(bytes)
}

/// A message on a channel the client advertised: opcode 1, the channel.
fn client_message(channel: u32, payload: &Value) -> Message {
    let mut bytes = vec![1u8];
    bytes.extend_from_slice(&channel.to_le_bytes());
    bytes.extend_from_slice(payload.to_string().as_bytes());
    Message::binary(bytes)
}

/// A binary frame as (opcode, id, JSON payload): a message of a subscription
/// is opcode 1 with its time before the payload, a service answer opcode 3
/// with the call's id and the encoding.
fn binary_frame(message: Message) -> (u8, u32, Value) {
    let Message::Binary(bytes) = message else {
        panic!("a binary frame, not {message:?}");
    };
    let opcode = bytes[0];
    let id = u32::from_le_bytes(bytes[1..5].try_into().unwrap());
    let payload = match opcode {
        1 => &bytes[13..],
        3 => {
            let encoding = u32::from_le_bytes(bytes[9..13].try_into().unwrap()) as usize;
            &bytes[13 + encoding..]
        }
        other => panic!("opcode {other}"),
    };
    (opcode, id, serde_json::from_slice(payload).unwrap())
}

fn grants_of(names: &[&str]) -> BTreeSet<Grant> {
    names
        .iter()
        .map(|name| Grant::from_wire(name).unwrap())
        .collect()
}

const GRANTS: [&str; 5] = ["bus", "look", "body", "light", "speak"];

/// 1. serverInfo, then exactly the topics of the allow-list for these
/// grants, and the services a client may call, never a socket.
#[tokio::test]
async fn the_lamp_lists_what_the_grants_list_and_no_socket_or_app_service() {
    let lamp = lamp("lists", true).await;
    let ros = ros(&lamp, &GRANTS, 61).await;
    assert_eq!(ros.info["name"], "Lamp");
    let grants = grants_of(&GRANTS);
    let expected: BTreeSet<String> = Allow::built_in()
        .listed(&grants, false)
        .map(|topic| topic.name.clone())
        .collect();
    let listed: BTreeSet<String> = ros.channels.keys().cloned().collect();
    assert_eq!(listed, expected);
    for topic in ["room/presence", "light/state", "body/joint_states"] {
        assert!(listed.contains(topic), "{topic}: {listed:?}");
    }
    for never in [
        "voice/heard",
        "camera/jpeg",
        "camera/image",
        "humans/faces/tracked",
    ] {
        assert!(!listed.contains(never), "{never}: {listed:?}");
    }
    let services: Vec<&str> = ros.services.keys().map(String::as_str).collect();
    for name in ["voice/say", "body/mood", "body/gaze", "light/request"] {
        assert!(services.contains(&name), "{name}: {services:?}");
    }
    for never in [
        "lamp/socket",
        "memory/call",
        "actions/call",
        "skills/call",
        "tasks/call",
    ] {
        assert!(!services.contains(&never), "{never}: {services:?}");
    }
    assert!(
        services.iter().all(|name| !name.starts_with("apps/")),
        "{services:?}"
    );
    // The camera needs its own grant: with it the list grows, without it never.
    let with_camera = grants_of(&["bus", "camera"]);
    let more: BTreeSet<String> = Allow::built_in()
        .listed(&with_camera, false)
        .map(|topic| topic.name.clone())
        .collect();
    assert!(
        more.iter().any(|topic| topic.starts_with("camera/")),
        "{more:?}"
    );
}

/// 2. A subscription is given the kept value first, then what is published.
#[tokio::test]
async fn a_subscription_is_given_the_kept_value_first_and_then_what_is_published() {
    let lamp = lamp("subscribe", true).await;
    let mut presence = lamp
        .bus
        .publisher_declared(
            "room/presence",
            &Declaration::new("lamp_msgs/RoomPresence", 1, Kind::Latest),
            "test",
        )
        .unwrap();
    presence
        .publish_json(1, &json!({"someone": true, "nobody_s": 0}))
        .unwrap();
    let mut ros = ros(&lamp, &GRANTS, 62).await;
    let channel = ros.channels["room/presence"];
    ros.socket
        .send(Message::text(
            json!({"op": "subscribe", "subscriptions": [{"id": 7, "channelId": channel}]})
                .to_string(),
        ))
        .await
        .unwrap();
    let (opcode, subscription, kept) = binary_frame(frame(&mut ros.socket).await);
    assert_eq!((opcode, subscription), (1, 7));
    assert_eq!(kept["someone"], true, "{kept}");
    // Published after: it comes next, as the same subscription.
    presence
        .publish_json(2, &json!({"someone": false, "nobody_s": 12}))
        .unwrap();
    loop {
        let (_, subscription, told) = binary_frame(frame(&mut ros.socket).await);
        assert_eq!(subscription, 7);
        if told["someone"] == false {
            assert_eq!(told["nobody_s"], 12);
            break;
        }
    }
}

/// 3. A service call through the real router and the door's own gates: the
/// answer is the kit's.
#[tokio::test]
async fn a_service_call_is_answered_in_the_kits_shape() {
    let lamp = lamp("call", true).await;
    let mut ros = ros(&lamp, &GRANTS, 63).await;
    let say = ros.services["voice/say"];
    ros.socket
        .send(call_request(say, 11, &json!({"text": "hello"})))
        .await
        .unwrap();
    let (opcode, call, answer) = binary_frame(frame(&mut ros.socket).await);
    assert_eq!((opcode, call), (3, say as u32));
    assert_eq!(answer, json!({"outcome": "spoken"}));
    // A gesture is sent: what became of it is on the body's topic.
    let mood = ros.services["body/mood"];
    ros.socket
        .send(call_request(mood, 12, &json!({"gesture": "nod"})))
        .await
        .unwrap();
    let (_, _, answer) = binary_frame(frame(&mut ros.socket).await);
    assert_eq!(answer, json!({"sent": true}));
    // A call that is not an object fails, as a failure, and the connection stays.
    ros.socket
        .send(call_request(say, 13, &json!({})))
        .await
        .unwrap();
    let failed = json_frame(&mut ros.socket).await;
    assert_eq!(failed["op"], "serviceCallFailure", "{failed}");
    ros.socket
        .send(call_request(say, 14, &json!({"text": "again"})))
        .await
        .unwrap();
    let (_, _, answer) = binary_frame(frame(&mut ros.socket).await);
    assert_eq!(answer["outcome"], "spoken");
}

/// 4. A client's own topic is published on the bus; a topic of the lamp's is
/// refused with a status frame and the connection stays.
#[tokio::test]
async fn a_client_publishes_in_its_own_namespace_and_a_lamp_topic_is_refused() {
    let lamp = lamp("publish", true).await;
    let mut ros = ros(&lamp, &GRANTS, 64).await;
    let advertise = |id: u32, topic: &str, kind: &str| {
        Message::text(
            json!({"op": "advertise", "channels": [
                {"id": id, "topic": topic, "encoding": "json", "lamp_kind": kind}]})
            .to_string(),
        )
    };
    // The client's id is its pairing's, the folder it may publish in.
    ros.socket
        .send(advertise(100, "demo/x", "latest"))
        .await
        .unwrap();
    ros.socket
        .send(client_message(100, &json!({"n": 1})))
        .await
        .unwrap();
    ros.socket
        .send(client_message(100, &json!({"n": 2})))
        .await
        .unwrap();
    // Its advertiser is told of its own topic at once.
    let mine = json_frame(&mut ros.socket).await;
    assert_eq!(mine["channels"][0]["topic"], "demo/x", "{mine}");
    // A lamp's own topic: refused, said as an error status.
    ros.socket
        .send(advertise(101, "body/mood", "event"))
        .await
        .unwrap();
    let told = json_frame(&mut ros.socket).await;
    assert_eq!(told["op"], "status", "{told}");
    assert_eq!(told["level"], 2, "{told}");
    assert!(
        told["message"].as_str().unwrap().contains("body/mood"),
        "{told}"
    );
    // And a message on that channel is no message of anyone's.
    ros.socket
        .send(client_message(101, &json!({"gesture": "nod"})))
        .await
        .unwrap();
    let told = json_frame(&mut ros.socket).await;
    assert_eq!(told["level"], 1, "{told}");
    // The connection stays: the next call is answered.
    let say = ros.services["voice/say"];
    ros.socket
        .send(call_request(say, 21, &json!({"text": "still here"})))
        .await
        .unwrap();
    let (_, _, answer) = binary_frame(frame(&mut ros.socket).await);
    assert_eq!(answer["outcome"], "spoken");
    // What was published is on the bus, as the newest value of the topic.
    let kept = lamp.bus.latest("demo/x").unwrap().expect("a kept value");
    assert_eq!(kept.json().unwrap(), json!({"n": 2}));
    assert_eq!(kept.header.source, "ros");
    assert!(lamp.bus.latest("body/mood").unwrap().is_none());
}

/// An `advertise` of one channel of the client's own.
fn offer(id: u32, topic: &str, kind: &str) -> Message {
    Message::text(
        json!({"op": "advertise", "channels": [
            {"id": id, "topic": topic, "encoding": "json", "lamp_kind": kind}]})
        .to_string(),
    )
}

/// The channel `topic` is advertised on, waited for.
async fn listed(socket: &mut Socket, topic: &str) -> Value {
    loop {
        let told = json_frame_within(socket, Duration::from_secs(6)).await;
        let found = told["channels"]
            .as_array()
            .and_then(|channels| channels.iter().find(|c| c["topic"] == topic));
        if let Some(found) = found {
            return found.clone();
        }
    }
}

async fn subscribe(socket: &mut Socket, id: u32, channel: &Value) {
    let ask = json!({"op": "subscribe", "subscriptions": [{"id": id, "channelId": channel}]});
    socket.send(Message::text(ask.to_string())).await.unwrap();
}

const PAIRING_EVERY: Duration = Duration::from_millis(1100);

/// The same computer as `paired` made with `seed`, on a second connection:
/// hello, then `ros`; its two lists are left to be read.
async fn paired_again(lamp: &Lamp, seed: u8) -> Socket {
    let keys = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
    let mut socket = connect(lamp).await;
    let welcome = json_frame(&mut socket).await;
    let nonce: [u8; 32] = pairing::bytes_of(welcome["nonce"].as_str().unwrap()).unwrap();
    let sig = keys.sign(&[pairing::HELLO_CONTEXT, &nonce].concat());
    let hello =
        json!({"id": 2, "op": "hello", "client": client_of(seed), "sig": STANDARD.encode(sig)});
    let hello = send(&mut socket, hello).await;
    assert_eq!(hello["ok"], true, "{hello}");
    let ok = send(&mut socket, json!({"id": 3, "op": "ros"})).await;
    assert_eq!(ok["ok"], true, "{ok}");
    socket
}

/// A client's message of more than 16 KB is refused with an error status
/// naming the cap, and the connection stays.
#[tokio::test]
async fn a_message_over_16_kb_is_refused_and_the_connection_stays() {
    let lamp = lamp("big", true).await;
    let mut ros = ros(&lamp, &["bus"], 76).await;
    ros.socket
        .send(offer(100, "demo/big", "latest"))
        .await
        .unwrap();
    listed(&mut ros.socket, "demo/big").await;
    // A JSON string of 16385 bytes, quotes included.
    ros.socket
        .send(client_message(100, &json!("x".repeat(16383))))
        .await
        .unwrap();
    let told = json_frame(&mut ros.socket).await;
    assert_eq!((&told["op"], &told["level"]), (&json!("status"), &json!(2)));
    assert!(
        told["message"].as_str().unwrap().contains("16384"),
        "{told}"
    );
    assert!(lamp.bus.latest("demo/big").unwrap().is_none());
    // 16384 exactly is taken.
    let most = "x".repeat(16382);
    ros.socket
        .send(client_message(100, &json!(most)))
        .await
        .unwrap();
    let channel = json!(shared::FIRST_ID);
    subscribe(&mut ros.socket, 3, &channel).await;
    let (_, _, kept) = binary_frame(frame(&mut ros.socket).await);
    assert_eq!(kept, json!(most));
}

/// `demo/` is shared: a second pairing is listed a first's topic and reads its
/// kept value back, also after the publisher has let it go; private mode does
/// not hide it.
#[tokio::test]
async fn demo_is_read_back_by_another_pairing_and_private_does_not_hide_it() {
    let lamp = lamp("shared", true).await;
    let mut one = ros(&lamp, &GRANTS, 71).await;
    one.socket
        .send(offer(100, "demo/x", "latest"))
        .await
        .unwrap();
    let own = listed(&mut one.socket, "demo/x").await;
    assert_eq!(own["lamp_kind"], "latest", "{own}");
    one.socket
        .send(client_message(100, &json!({"n": 1})))
        .await
        .unwrap();
    // The lamp takes one pairing a second.
    tokio::time::sleep(PAIRING_EVERY).await;
    let mut two = ros(&lamp, &["bus"], 72).await;
    let channel = match two.channels.get("demo/x") {
        Some(id) => json!(id),
        None => listed(&mut two.socket, "demo/x").await["id"].clone(),
    };
    subscribe(&mut two.socket, 5, &channel).await;
    let (_, subscription, told) = binary_frame(frame(&mut two.socket).await);
    assert_eq!((subscription, told), (5, json!({"n": 1})));
    one.socket
        .send(Message::text(
            json!({"op": "unadvertise", "channelIds": [100]}).to_string(),
        ))
        .await
        .unwrap();
    lamp.private.store(true, Ordering::SeqCst);
    // The lamp takes one pairing a second.
    tokio::time::sleep(PAIRING_EVERY).await;
    let later = ros(&lamp, &["bus"], 73).await;
    assert!(
        later.channels.contains_key("demo/x"),
        "{:?}",
        later.channels
    );
}

/// `app/<id>/` is its pairing's alone: another is neither listed it nor given
/// it by the id; the owner's second connection is.
#[tokio::test]
async fn an_app_topic_is_its_own_pairings_alone() {
    let lamp = lamp("own", true).await;
    let mut one = ros(&lamp, &["bus"], 74).await;
    let name = format!("app/{}/note", client_of(74));
    one.socket.send(offer(100, &name, "latest")).await.unwrap();
    let channel = listed(&mut one.socket, &name).await["id"].clone();
    one.socket
        .send(client_message(100, &json!({"n": 7})))
        .await
        .unwrap();
    // The lamp takes one pairing a second.
    tokio::time::sleep(PAIRING_EVERY).await;
    let mut other = ros(&lamp, &["bus"], 75).await;
    assert!(!other.channels.contains_key(&name), "{:?}", other.channels);
    subscribe(&mut other.socket, 6, &channel).await;
    let told = json_frame(&mut other.socket).await;
    assert_eq!(told["op"], "status", "{told}");
    assert!(
        told["message"].as_str().unwrap().contains("no channel"),
        "{told}"
    );
    // The same pairing again.
    let mut again = paired_again(&lamp, 74).await;
    let theirs = listed(&mut again, &name).await["id"].clone();
    subscribe(&mut again, 7, &theirs).await;
    loop {
        match frame(&mut again).await {
            Message::Text(_) => {}
            message => {
                assert_eq!(binary_frame(message).2, json!({"n": 7}));
                break;
            }
        }
    }
}

/// 5. `ros` before hello is `no_hello`; without the `bus` grant `no_grant`;
/// with the layer off, `off`.
#[tokio::test]
async fn ros_before_hello_without_bus_and_with_the_layer_off_is_refused() {
    let lamp = lamp("refused", true).await;
    let mut early = connect(&lamp).await;
    let _welcome = json_frame(&mut early).await;
    let refused = send(&mut early, json!({"id": 1, "op": "ros"})).await;
    assert_eq!(refused["error"]["code"], "no_hello", "{refused}");
    let mut light = paired(&lamp, json!(["light"]), 65).await;
    let refused = send(&mut light, json!({"id": 3, "op": "ros"})).await;
    assert_eq!(refused["error"]["code"], "no_grant", "{refused}");
    assert!(refused["error"]["why"].as_str().unwrap().contains("bus"));
    // Still an ordinary connection: a door op is answered as one.
    let state = send(&mut light, json!({"id": 4, "op": "get", "state": "light"})).await;
    assert_eq!(state["re"], 4, "{state}");
    let off = self::lamp("refused-off", false).await;
    let mut bus = paired(&off, json!(["bus"]), 66).await;
    let refused = send(&mut bus, json!({"id": 3, "op": "ros"})).await;
    assert_eq!(refused["error"]["code"], "off", "{refused}");
}

/// 6. While the lamp is private the sensor topics are unadvertised, and
/// advertised again when it is not.
#[tokio::test]
async fn going_private_unadvertises_the_sensor_topics_and_leaving_it_brings_them_back() {
    let lamp = lamp("private", true).await;
    let mut ros = ros(&lamp, &GRANTS, 67).await;
    let presence = ros.channels["room/presence"];
    let sensors: BTreeSet<u64> = Allow::built_in()
        .listed(&grants_of(&GRANTS), false)
        .filter(|topic| topic.sensor)
        .map(|topic| ros.channels[&topic.name])
        .collect();
    assert!(sensors.contains(&presence));
    lamp.private.store(true, Ordering::SeqCst);
    let gone = loop {
        let told = json_frame_within(&mut ros.socket, Duration::from_secs(6)).await;
        if told["op"] == "unadvertise" {
            break told;
        }
    };
    let gone: BTreeSet<u64> = gone["channelIds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_u64().unwrap())
        .collect();
    assert_eq!(gone, sensors, "exactly the sensors go");
    // A sensor topic is not subscribable now, and nothing of it is told.
    ros.socket
        .send(Message::text(
            json!({"op": "subscribe", "subscriptions": [{"id": 9, "channelId": presence}]})
                .to_string(),
        ))
        .await
        .unwrap();
    let told = json_frame_within(&mut ros.socket, Duration::from_secs(3)).await;
    assert_eq!(told["op"], "status", "{told}");
    lamp.private.store(false, Ordering::SeqCst);
    let back = loop {
        let told = json_frame_within(&mut ros.socket, Duration::from_secs(6)).await;
        if told["op"] == "advertise" {
            break told;
        }
    };
    let names: Vec<&str> = back["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|channel| channel["topic"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"room/presence"), "{names:?}");
}

async fn json_frame_within(socket: &mut Socket, within: Duration) -> Value {
    match frame_within(socket, within).await {
        Message::Text(text) => serde_json::from_str(text.as_str()).unwrap(),
        other => panic!("a text frame, not {other:?}"),
    }
}

/// The lights the parts were asked for, as ops.
fn lights(lamp: &Lamp) -> Vec<Value> {
    lamp.log
        .lock()
        .unwrap()
        .iter()
        .filter(|op| op["op"] == "light")
        .cloned()
        .collect()
}

/// The kit's light claim, as `lamp.light()` publishes it on `light/request`.
fn claim(source: &str, until_us: u64, light: Value) -> Value {
    json!({
        "claim": {"source": source, "priority": "skill", "clock_id": "c", "until_us": until_us},
        "light": light,
    })
}

async fn until_lights(lamp: &Lamp, count: usize) -> Vec<Value> {
    for _ in 0..200 {
        let seen = lights(lamp);
        if seen.len() >= count {
            return seen;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!(
        "{count} lights were never asked of the parts: {:?}",
        lights(lamp)
    );
}

/// `light/request` is a command topic: never listed, advertised only with the
/// `light` grant, a claim published on it is the door's `light` for what is
/// left of its time, and a claim whose time is up is its owner's release.
#[tokio::test]
async fn a_claim_on_light_request_is_the_light_the_door_runs_and_its_end_the_release() {
    let lamp = lamp("claim", true).await;
    let mut ros = ros(&lamp, &GRANTS, 71).await;
    assert!(
        !ros.channels.contains_key("light/request"),
        "a command topic is never listed: {:?}",
        ros.channels.keys().collect::<Vec<_>>()
    );
    let advertise = |id: u32, topic: &str| {
        Message::text(
            json!({"op": "advertise", "channels": [
                {"id": id, "topic": topic, "encoding": "json"}]})
            .to_string(),
        )
    };
    ros.socket
        .send(advertise(300, "light/request"))
        .await
        .unwrap();
    let now = lamp_bus::monotonic_us();
    ros.socket
        .send(client_message(
            300,
            &claim(
                "skill:test",
                now + 10_000_000,
                json!({"on": true, "colour": "blue", "level": 4}),
            ),
        ))
        .await
        .unwrap();
    let seen = until_lights(&lamp, 1).await;
    assert_eq!(seen[0]["colour"], "blue", "{seen:?}");
    assert_eq!(seen[0]["level"], 4);
    let for_ms = seen[0]["for_ms"].as_u64().unwrap();
    assert!(
        (8_000..=10_000).contains(&for_ms),
        "what is left of its 10 s: {for_ms}"
    );
    // Not on the bus: the claim is a command, never a message of a topic.
    assert!(lamp.bus.latest("light/request").unwrap().is_none());
    // A time that is up is that owner's release: its light lapses at once.
    ros.socket
        .send(client_message(
            300,
            &claim(
                "skill:test",
                1,
                json!({"on": true, "colour": "blue", "level": 4}),
            ),
        ))
        .await
        .unwrap();
    let seen = until_lights(&lamp, 2).await;
    assert_eq!(seen[1]["for_ms"], 1, "{seen:?}");
    // A claim for longer than the door's 30 s is 30 s.
    ros.socket
        .send(client_message(
            300,
            &claim(
                "skill:long",
                now + 900_000_000,
                json!({"on": true, "colour": "red", "level": 2}),
            ),
        ))
        .await
        .unwrap();
    let seen = until_lights(&lamp, 3).await;
    assert_eq!(seen[2]["for_ms"], 30_000, "{seen:?}");
    // The connection stays: the next call is answered.
    let say = ros.services["voice/say"];
    ros.socket
        .send(call_request(say, 31, &json!({"text": "still here"})))
        .await
        .unwrap();
    let (_, _, answer) = binary_frame(frame(&mut ros.socket).await);
    assert_eq!(answer["outcome"], "spoken");
}

/// The command topic needs the `light` grant, `light/command` and the lamp's
/// other topics are refused, and a light the lamp refuses (private) is a
/// status frame and the connection stays.
#[tokio::test]
async fn the_command_topic_needs_the_light_grant_and_a_refused_light_is_a_status_frame() {
    let lamp = lamp("claim-refused", true).await;
    let mut dark = ros(&lamp, &["bus", "body"], 72).await;
    dark.socket
        .send(Message::text(
            json!({"op": "advertise", "channels": [
                {"id": 1, "topic": "light/request", "encoding": "json"}]})
            .to_string(),
        ))
        .await
        .unwrap();
    let told = json_frame(&mut dark.socket).await;
    assert_eq!(told["level"], 2, "{told}");
    assert!(
        told["message"].as_str().unwrap().contains("light grant"),
        "{told}"
    );
    // One pairing try a second.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let mut ros = ros(&lamp, &GRANTS, 73).await;
    ros.socket
        .send(Message::text(
            json!({"op": "advertise", "channels": [
                {"id": 2, "topic": "light/command", "encoding": "json"}]})
            .to_string(),
        ))
        .await
        .unwrap();
    let told = json_frame(&mut ros.socket).await;
    assert_eq!(told["level"], 2, "light/command is the lamp's: {told}");
    // Private: the lamp refuses the light, and says so as a status frame.
    ros.socket
        .send(Message::text(
            json!({"op": "advertise", "channels": [
                {"id": 3, "topic": "light/request", "encoding": "json"}]})
            .to_string(),
        ))
        .await
        .unwrap();
    lamp.private.store(true, Ordering::SeqCst);
    let now = lamp_bus::monotonic_us();
    ros.socket
        .send(client_message(
            3,
            &claim(
                "skill:test",
                now + 10_000_000,
                json!({"on": true, "colour": "green", "level": 3}),
            ),
        ))
        .await
        .unwrap();
    loop {
        let told = json_frame_within(&mut ros.socket, Duration::from_secs(6)).await;
        if told["op"] == "status" {
            assert_eq!(told["level"], 1, "{told}");
            let message = told["message"].as_str().unwrap();
            assert!(
                message.contains("light/request") && message.contains("private"),
                "{told}"
            );
            break;
        }
    }
    lamp.private.store(false, Ordering::SeqCst);
    // And the connection stays and is served.
    let say = ros.services["voice/say"];
    ros.socket
        .send(call_request(say, 41, &json!({"text": "still here"})))
        .await
        .unwrap();
    loop {
        match frame(&mut ros.socket).await {
            message @ Message::Binary(_) => {
                let (_, _, answer) = binary_frame(message);
                assert_eq!(answer["outcome"], "spoken");
                break;
            }
            Message::Text(_) => continue,
            other => panic!("{other:?}"),
        }
    }
}

/// A stand-in lamp-tasks for `agent.task` in `dir`: its public socket says
/// `status` and `targets`, its app socket takes a `prepare` and a confirm.
fn lamp_tasks(dir: &std::path::Path) {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::os::unix::net::UnixListener;
    let public = UnixListener::bind(dir.join("request.sock")).unwrap();
    let app = UnixListener::bind(dir.join("app.sock")).unwrap();
    std::thread::spawn(move || {
        for stream in public.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let asked: Value = serde_json::from_str(&line).unwrap();
            let answer = match asked["op"].as_str() {
                Some("status") => {
                    json!({"ok": true, "store_id": "s", "revision": 1, "summary": {"session_id": "v"}})
                }
                _ => json!({"ok": true, "targets": [{"alias": "lamp", "engine": "openclaw"}]}),
            };
            writeln!(&stream, "{answer}").unwrap();
        }
    });
    std::thread::spawn(move || {
        for stream in app.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let Ok(op) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let answer = if op["op"] == "prepare" {
                json!({"ok": true, "id": 3, "prepared_digest": "d"})
            } else {
                json!({"ok": true, "id": 3, "queued": true})
            };
            let _ = writeln!(&stream, "{answer}");
        }
    });
}

/// `think/slow`: subscribed to `think/slow/events` first, a call hands the
/// task to the lamp's agent (a stand-in lamp-tasks), the answer is the kit's
/// `{task_id, store}`, and the door's own news of the task comes on the
/// subscription as the kit's events.
#[tokio::test]
async fn think_slow_hands_a_task_to_the_agent_and_its_news_comes_on_the_events_channel() {
    let tasks = std::env::temp_dir().join(format!("lamp-control-ros-tasks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tasks);
    std::fs::create_dir_all(&tasks).unwrap();
    lamp_tasks(&tasks);
    let news: Arc<std::sync::Mutex<Option<lamp_control::parts::Events>>> = Arc::default();
    let (kept, dir) = (news.clone(), tasks.clone());
    let lamp = lamp_made(
        "slow",
        true,
        Arc::default(),
        Arc::new(AtomicBool::new(false)),
        move |events| {
            *kept.lock().unwrap() = Some(events.clone());
            Box::new(
                lamp_control::parts::Lamp::new(None, None, None, "boot".into(), events)
                    .telling_tasks(dir, Vec::new()),
            )
        },
    )
    .await;
    let mut grants = GRANTS.to_vec();
    grants.push("agent");
    let mut ros = ros(&lamp, &grants, 74).await;
    let keys = Ed25519KeyPair::from_seed_unchecked(&[74; 32]).unwrap();
    let key: [u8; 32] = keys.public_key().as_ref().try_into().unwrap();
    let client = pairing::client_id(&key);
    // Subscribe to the news before asking, as the kit's library does.
    let channel = ros.channels["think/slow/events"];
    ros.socket
        .send(Message::text(
            json!({"op": "subscribe", "subscriptions": [{"id": 5, "channelId": channel}]})
                .to_string(),
        ))
        .await
        .unwrap();
    let slow = ros.services["think/slow"];
    ros.socket
        .send(call_request(
            slow,
            51,
            &json!({"task": "tidy my downloads"}),
        ))
        .await
        .unwrap();
    let (opcode, call, answer) = binary_frame(frame(&mut ros.socket).await);
    assert_eq!((opcode, call), (3, slow as u32));
    assert_eq!(answer["task_id"], "3", "{answer}");
    assert!(answer["store"].is_string(), "{answer}");
    // The door's news of task 3, as lamp-tasks' would come.
    let events = news.lock().unwrap().clone().unwrap();
    events(
        &client,
        json!({"ev": "task.progress", "at": "2026-12-03T09:12:04Z", "task": 3, "n": 1, "kind": "call", "tool": "files.list"}),
    );
    events(
        &client,
        json!({"ev": "task.done", "at": "2026-12-03T09:12:40Z", "task": 3, "state": "finished", "result": "Moved 14 files."}),
    );
    let (opcode, subscription, working) = binary_frame(frame(&mut ros.socket).await);
    assert_eq!((opcode, subscription), (1, 5));
    assert_eq!(working["state"], "working", "{working}");
    assert_eq!(working["task_id"], "3");
    assert_eq!(working["step"]["tool"], "files.list");
    let (_, _, done) = binary_frame(frame(&mut ros.socket).await);
    assert_eq!(done["state"], "finished", "{done}");
    assert_eq!(done["answer"], "Moved 14 files.");
    assert_eq!(done["completion"], "unverified");
    let _ = std::fs::remove_dir_all(&tasks);
}

/// The id the door gave a computer paired with key seed `seed`.
fn client_of(seed: u8) -> String {
    let keys = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
    let key: [u8; 32] = keys.public_key().as_ref().try_into().unwrap();
    pairing::client_id(&key)
}

/// A ROS connection that ends gives back what it held: the door's own
/// connection made for its service calls ends with it (never aborted, its tail
/// skipped), so the computer is gone from the door when its last connection is
/// and the parts are told so, as for any computer.
#[tokio::test]
async fn a_ros_connection_that_ends_leaves_nothing_of_its_computer_held_by_the_door() {
    let lamp = lamp("gone", true).await;
    let ros = ros(&lamp, &GRANTS, 81).await;
    let client = client_of(81);
    assert!(lamp.gone.lock().unwrap().is_empty());
    drop(ros);
    let mut told = false;
    for _ in 0..200 {
        if lamp.gone.lock().unwrap().contains(&client) {
            told = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        told,
        "the computer's last connection ended and the parts were never told"
    );
}

/// A revoke ends a computer's ROS connection, with the reason in the close
/// frame as for any connection; its feeds do not outlive its pairing.
#[tokio::test]
async fn a_revoke_ends_the_ros_connection_and_says_why() {
    let lamp = lamp("revoke", true).await;
    let mut ros = ros(&lamp, &GRANTS, 82).await;
    let channel = ros.channels["room/presence"];
    ros.socket
        .send(Message::text(
            json!({"op": "subscribe", "subscriptions": [{"id": 1, "channelId": channel}]})
                .to_string(),
        ))
        .await
        .unwrap();
    let revoked = admin(&lamp, json!({"revoke": client_of(82)})).await;
    assert!(revoked.get("error").is_none(), "{revoked}");
    let reason = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match ros.socket.next().await {
                Some(Ok(Message::Close(Some(frame)))) => return Some(frame.reason.to_string()),
                None | Some(Err(_) | Ok(Message::Close(None))) => return None,
                Some(Ok(_)) => continue,
            }
        }
    })
    .await
    .expect("the ROS connection of a revoked computer is still open");
    assert_eq!(reason.as_deref(), Some(server::CLOSED_REVOKED));
}
