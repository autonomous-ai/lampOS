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
}

/// Parts whose `say` is taken and finishes at once; every other op is taken.
struct SaysAtOnce(lamp_control::parts::Events);

impl session::Parts for SaysAtOnce {
    fn act(
        &mut self,
        client: &str,
        re: u64,
        op: &lamp_control::protocol::Op,
        _: u64,
    ) -> Result<Value, lamp_control::protocol::Error> {
        if let lamp_control::protocol::Op::Say { .. } = op {
            (self.0)(client, json!({"ev": "done", "re": re, "how": "finished"}));
        }
        Ok(json!({"to": "voice"}))
    }
    fn state(&self, _: lamp_control::protocol::StateKind) -> Value {
        Value::Null
    }
    fn stop(&mut self, _: &str, _: u64) {}
}

/// A lamp with the ROS layer on, a bus of its own and the real router.
async fn lamp(name: &str, layer: bool) -> Lamp {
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
    let shared = server::Shared::new_with(door, identity.pin.clone(), |events| {
        Box::new(SaysAtOnce(events))
    });
    shared.set_listening(true);
    let bus = Bus::new(dir.join("bus"))
        .unwrap()
        .rescan_every(Duration::from_millis(10));
    let private = Arc::new(AtomicBool::new(false));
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
