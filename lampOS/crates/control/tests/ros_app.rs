//! The ROS-style session on the APP socket (docs/ros-door.md, "On the app
//! socket"): an installed app says hello with its manifest's grants, sends
//! `ros`, and then speaks Foxglove frames, seeing only what the allow-list
//! lists for those grants and publishing only under its own namespace.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt as _, StreamExt as _};
use lamp_control::{app_socket, cert, pairing, server, session};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

type Socket = tokio_tungstenite::WebSocketStream<tokio::net::UnixStream>;

struct Lamp {
    dir: std::path::PathBuf,
    _shared: Arc<server::Shared>,
    bus: lamp_bus::Bus,
}

impl Drop for Lamp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn install_app(apps: &std::path::Path, name: &str, grants: Value) {
    let dir = apps.join(name).join("current");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = json!({
        "format": 2, "kind": "app", "name": name, "title": "T", "version": "1.0.0",
        "min_build": 1, "runtime": {"name": "python", "entry": "src/main.py"},
        "grants": grants, "triggers": [], "settings": [], "files": []
    });
    std::fs::write(dir.join("lamp-skill.json"), manifest.to_string()).unwrap();
}

fn is_bus_app(_: Option<i32>, _: u32) -> Option<(String, bool)> {
    Some(("busy".to_owned(), false))
}

fn is_plain_app(_: Option<i32>, _: u32) -> Option<(String, bool)> {
    Some(("plain".to_owned(), false))
}

fn apps_on() -> bool {
    true
}

/// A lamp with the ROS-style layer on, its bus in a folder of its own, not
/// private, and an app socket for `who`: the app socket's path.
async fn lamp(
    name: &str,
    who: fn(Option<i32>, u32) -> Option<(String, bool)>,
) -> (Lamp, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "lamp-control-ros-app-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let identity = cert::load_or_make(&dir, "lamp-test").unwrap();
    let door = session::Door::new(
        "lamp-test",
        "Lamp",
        identity.pin_bytes(),
        pairing::Clients::default(),
        Some(dir.join("clients.json")),
    )
    .with_ros(true);
    let shared =
        server::Shared::new_with(door, identity.pin.clone(), |_| Box::new(session::Unrouted));
    let bus = lamp_bus::Bus::new(dir.join("bus")).unwrap();
    shared.set_private(Arc::new(|| false));
    shared.set_ros_layer(Some(bus.clone()), Arc::new(lamp_control::ros_door::NotYet));
    shared.set_task_yes_folder(dir.clone());
    let apps = dir.join("apps");
    install_app(&apps, "busy", json!(["bus", "look"]));
    install_app(&apps, "plain", json!(["look"]));
    let path = dir.join("apps.sock");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    tokio::spawn(server::serve_app_as(
        listener,
        apps,
        shared.clone(),
        who,
        apps_on,
    ));
    (
        Lamp {
            dir,
            _shared: shared,
            bus,
        },
        path,
    )
}

async fn connect(path: &std::path::Path) -> Socket {
    let stream = tokio::net::UnixStream::connect(path).await.unwrap();
    tokio_tungstenite::client_async("ws://lamp.local/v1", stream)
        .await
        .unwrap()
        .0
}

async fn next(socket: &mut Socket) -> Option<Value> {
    loop {
        match tokio::time::timeout(Duration::from_secs(3), socket.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => return Some(serde_json::from_str(&text).unwrap()),
            Ok(Some(Ok(Message::Ping(_) | Message::Pong(_)))) => continue,
            _ => return None,
        }
    }
}

async fn ask(socket: &mut Socket, frame: Value) -> Value {
    socket.send(Message::text(frame.to_string())).await.unwrap();
    next(socket).await.expect("an answer")
}

/// A connected app that has said hello: its welcome read, its hello answered.
async fn hello(path: &std::path::Path) -> Socket {
    let mut socket = connect(path).await;
    assert_eq!(next(&mut socket).await.unwrap()["ev"], "welcome");
    let said = ask(
        &mut socket,
        json!({"id": 1, "op": "hello", "client": "c_0", "sig": STANDARD.encode([0u8; 64])}),
    )
    .await;
    assert_eq!(said["ok"], true, "{said}");
    socket
}

/// What the session lists for the app in its first second: each channel's
/// topic and each service's name.
async fn listed(socket: &mut Socket) -> (Vec<String>, Vec<String>) {
    let (mut topics, mut services) = (Vec::new(), Vec::new());
    let until = tokio::time::Instant::now() + Duration::from_millis(1_500);
    while let Ok(Some(frame)) = tokio::time::timeout_at(until, async { next(socket).await }).await {
        match frame["op"].as_str() {
            Some("advertise") => {
                for channel in frame["channels"].as_array().into_iter().flatten() {
                    topics.push(channel["topic"].as_str().unwrap().to_owned());
                }
            }
            Some("advertiseServices") => {
                for service in frame["services"].as_array().into_iter().flatten() {
                    services.push(service["name"].as_str().unwrap().to_owned());
                }
            }
            _ => {}
        }
    }
    (topics, services)
}

/// An app whose manifest names `bus` and `look` is taken by `ros`, hears the
/// lamp's `serverInfo`, and is listed `room/presence` (its `look`) and the
/// free topics, but nothing that needs `body`: not `body/joint_states`, and
/// not the `body/mood` service.
#[tokio::test]
async fn an_app_with_bus_and_look_is_listed_what_those_grants_allow_and_no_body() {
    let (lamp, path) = lamp("listed", is_bus_app).await;
    let mut socket = hello(&path).await;
    let ok = ask(&mut socket, json!({"id": 2, "op": "ros"})).await;
    assert_eq!(ok["ok"], true, "{ok}");
    let mut grants: Vec<String> = serde_json::from_value(ok["ros"]["grants"].clone()).unwrap();
    grants.sort();
    assert_eq!(grants, ["bus", "look"], "{ok}");
    assert_eq!(next(&mut socket).await.unwrap()["op"], "serverInfo");
    let (topics, services) = listed(&mut socket).await;
    assert!(
        topics.iter().any(|topic| topic == "room/presence"),
        "{topics:?}"
    );
    assert!(
        topics.iter().any(|topic| topic == "light/state"),
        "{topics:?}"
    );
    for body in ["body/joint_states", "body/limits"] {
        assert!(
            !topics.iter().any(|topic| topic == body),
            "{body} listed: {topics:?}"
        );
    }
    assert!(
        !services.iter().any(|name| name == "body/mood"),
        "{services:?}"
    );
    drop(lamp);
}

/// An app whose manifest has no `bus` is refused `no_grant`, naming it, and
/// stays an ordinary app connection.
#[tokio::test]
async fn an_app_without_bus_in_its_manifest_is_refused_no_grant() {
    let (_lamp, path) = lamp("nobus", is_plain_app).await;
    let mut socket = hello(&path).await;
    let refused = ask(&mut socket, json!({"id": 2, "op": "ros"})).await;
    assert_eq!(refused["error"]["code"], "no_grant", "{refused}");
    assert!(
        refused["error"]["why"].as_str().unwrap().contains("bus"),
        "{refused}"
    );
    // Still an app connection: its own ops answer.
    let settings = ask(&mut socket, json!({"id": 3, "op": "app.settings.get"})).await;
    assert_eq!(settings["ok"], true, "{settings}");
}

/// Before its hello an app's `ros` is `no_hello`.
#[tokio::test]
async fn ros_before_an_apps_hello_is_no_hello() {
    let (_lamp, path) = lamp("early", is_bus_app).await;
    let mut socket = connect(&path).await;
    assert_eq!(next(&mut socket).await.unwrap()["ev"], "welcome");
    let early = ask(&mut socket, json!({"id": 2, "op": "ros"})).await;
    assert_eq!(early["error"]["code"], "no_hello", "{early}");
}

/// An app publishes under `app/<its client id>/...` (kept on the bus), and
/// is told, by a `status` error, that it may not advertise under another
/// app's id or a topic the lamp has; nothing of the refused is declared.
#[tokio::test]
async fn an_app_publishes_under_its_own_id_and_not_another_apps() {
    let (lamp, path) = lamp("publish", is_bus_app).await;
    let mut socket = hello(&path).await;
    assert_eq!(
        ask(&mut socket, json!({"id": 2, "op": "ros"})).await["ok"],
        true
    );
    let _ = listed(&mut socket).await;
    let mine = format!("app/{}/note", app_socket::app_client("busy"));
    let advertise = |id: u32, topic: &str| {
        json!({"op": "advertise", "channels": [
            {"id": id, "topic": topic, "encoding": "json", "lamp_kind": "latest"}]})
    };
    socket
        .send(Message::text(advertise(1, &mine).to_string()))
        .await
        .unwrap();
    let mut frame = vec![0x01u8];
    frame.extend_from_slice(&1u32.to_le_bytes());
    frame.extend_from_slice(br#"{"n": 7}"#);
    socket.send(Message::Binary(frame.into())).await.unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(5);
    let kept = loop {
        if let Some(kept) = lamp.bus.latest(&mine).unwrap() {
            break kept;
        }
        assert!(
            std::time::Instant::now() < until,
            "nothing was kept under {mine}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(
        serde_json::from_slice::<Value>(&kept.payload).unwrap(),
        json!({"n": 7})
    );
    // The app was told of its own topic.
    let told = next(&mut socket).await.expect("its own topic");
    assert_eq!(told["channels"][0]["topic"], mine.as_str(), "{told}");
    // Another app's namespace, and a topic the lamp has: refused with a status error.
    for (id, topic) in [
        (2, format!("app/{}/x", app_socket::app_client("plain"))),
        (3, "body/mood".to_owned()),
        (4, "room/presence".to_owned()),
    ] {
        socket
            .send(Message::text(advertise(id, &topic).to_string()))
            .await
            .unwrap();
        let status = next(&mut socket).await.expect("a status");
        assert_eq!(status["op"], "status", "{topic}: {status}");
        assert_eq!(status["level"], 2, "{topic}: {status}");
        assert!(
            lamp.bus.declaration(&topic).unwrap().is_none() || topic == "room/presence",
            "{topic}"
        );
    }
}
