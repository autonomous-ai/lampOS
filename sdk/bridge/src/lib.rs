//! `pai-bridge`: the lamp's bus and service sockets, opened to a laptop
//! over Foxglove's WebSocket protocol (`foxglove.websocket.v1`, JSON
//! encoding), and Mirror, the kit's viewer, on one port (8765, loopback
//! and directly connected physical networks).
//! The contract is the developer kit's design (lamp-sdk `DESIGN.md`, 2 Dec
//! 2026): fully open ("this is sdk. fully open"): no pairing, grant,
//! consent step or content filter. The product unit starts the bridge by
//! default after setup. The owner can close it with Connect SDK in the app.
//!
//! - **Channels** are the bus's topics (`Bus::topics`), read again every 2 s,
//!   each `json`, its schema name the topic's declared type or `json`, its
//!   payload as the bus has it; and the bridge's own: `camera/jpeg`
//!   (`foxglove.CompressedImage`, base64 JPEG), the eyes' newest
//!   `camera/image` frame at most 5 times a second, as the camera made it
//!   (1280 by 960 on the product, [`camera_topic`]), read only while the kit
//!   is on, the lamp is not private and the ring shows the camera's mark
//!   (the PM's conditions, c7719145864 ruling 2: [`KitGate`],
//!   `feeds::private`, `feeds::Mark`), and `think/slow/events` ([`slow`]).
//! - **Subscribing** binds one bus subscriber for a topic, shared by every
//!   client, and sends the topic's kept value first. Sound (`json+pcm`) goes
//!   as `{"audio": <its header>, "pcm_b64": …}`.
//! - **Publishing**: a client's channel is published on the bus as source
//!   `bridge`, kind `latest` where the topic is declared so, else `event`.
//! - **Services** are the lamp's sockets ([`services`]); a skill folder put on
//!   the lamp goes through the skills' manage helper ([`skills`]).
//! - **HTTP**: a plain GET is Mirror's page ([`http`], built in from
//!   `sdk/apps/mirror/dist/`); a WebSocket upgrade is the protocol, its
//!   subprotocol said back as browsers require. Browser connections are
//!   taken only from the bridge's own pages and local tools ([`origin`]).
//! - **Versions**: the bridge's version and build commit and the built-in
//!   library's, in `serverInfo`'s `metadata` and on `GET /version`
//!   ([`version`]).
mod apps;
pub mod camera_topic;
mod channels;
mod client;
mod feeds;
mod http;
pub mod origin;
pub mod services;
pub mod skills;
pub mod slow;
pub mod version;
mod wire;

#[doc(hidden)]
pub use apps::test_stick_group;
pub use apps::{
    AppsConfig, DEFAULT_ROOT as DEFAULT_APPS, NAMESPACE_FLAGS as APP_NAMESPACE_FLAGS,
    ROOT_ENVIRONMENT as APPS_ENVIRONMENT,
};
pub use feeds::{KitGate, MARK_SOURCE};
pub use services::{Service, Sockets};

use pai_bus::Bus;
use std::{
    future::Future,
    io,
    net::SocketAddr,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::watch,
};
use tokio_tungstenite::tungstenite::{
    handshake::server::{ErrorResponse, Request, Response},
    http::{
        HeaderValue, StatusCode,
        header::{ORIGIN, SEC_WEBSOCKET_PROTOCOL},
    },
    protocol::WebSocketConfig,
};

/// The port the design names.
pub const PORT: u16 = 8765;
/// The most connections at once, page loads and clients together.
const MOST_CONNECTIONS: usize = 64;
/// How long a connection may take to send its request head, and to finish
/// a WebSocket handshake.
const HANDSHAKE_WITHIN: Duration = Duration::from_secs(10);
/// The largest WebSocket message a client may send: `apps/deploy` carries
/// up to [`apps::MOST_BYTES`] (5 MiB) of files in base64, about 6.7 MiB, in
/// one.
const MOST_MESSAGE: usize = 8 * 1024 * 1024;

/// What the bridge serves, and how often it looks again.
#[derive(Clone, Debug)]
pub struct Config {
    pub bus: Bus,
    pub sockets: Sockets,
    /// How often the bus's topics are read again: 2 s.
    pub rescan: Duration,
    /// How often the camera's frame is looked at: 200 ms.
    pub camera_every: Duration,
    /// A frame captured longer ago than this when it is looked at is stale:
    /// 1 s ([`camera_topic::FRESH`]).
    pub camera_fresh: Duration,
    /// Where deployed apps live and how they run.
    pub apps: AppsConfig,
    /// How long a topic a client brought onto the bus stays a channel once
    /// no client publishes on it: 10 s, past a deployed app's first
    /// restarts. One declared `latest` stays.
    pub unpublished_for: Duration,
    /// The lamp's `pai-skills` and the stage for skills pushed from the
    /// kit ([`skills`]).
    pub skills: skills::SkillsConfig,
    /// Whether the kit is on, asked at every look of the camera: the lamp's
    /// own switch ([`KitGate::lamp`]), or the file `--kit-flag` names.
    pub kit: KitGate,
    /// The boot's monotonic clock the ring's camera mark is asked on:
    /// `/proc/sys/kernel/random/boot_id` (`pai_bus::kernel_boot_id`), or
    /// `--boot-id`. None to read: empty, and the ring never draws a mark on
    /// it, so `camera/jpeg` sends nothing.
    pub clock_id: String,
}

impl Config {
    pub fn new(bus: Bus, sockets: Sockets) -> Self {
        Self {
            bus,
            sockets,
            rescan: Duration::from_secs(2),
            camera_every: Duration::from_millis(200),
            camera_fresh: camera_topic::FRESH,
            apps: AppsConfig::default(),
            unpublished_for: Duration::from_secs(10),
            skills: skills::SkillsConfig::default(),
            kit: KitGate::lamp(),
            clock_id: pai_bus::kernel_boot_id().unwrap_or_default().to_owned(),
        }
    }
}

/// What every connection shares.
pub(crate) struct Shared {
    pub config: Config,
    pub channels: Mutex<channels::Table>,
    /// Who publishes the topics clients made ([`channels::ClientTopics`]).
    pub client_topics: Mutex<channels::ClientTopics>,
    /// Held through each read of the bus's topics and its change of the
    /// channels: reads apply in the order they began, so an older one never
    /// takes back a channel a newer one found.
    pub rescanning: tokio::sync::Mutex<()>,
    /// A read of the bus asked for ([`Shared::scan_soon`]): one waits at
    /// most, however often it is asked, for the bridge's one scanner
    /// ([`scanning`]).
    pub scan_asked: tokio::sync::Notify,
    /// Counts each change of the channels, for every client to catch up.
    pub changed: watch::Sender<u64>,
    pub feeds: feeds::Feeds,
    pub slow: slow::Jobs,
    /// This run's id, `sessionId` in `serverInfo`.
    pub session: String,
    /// The deployed apps.
    pub apps: apps::Apps,
    /// `127.0.0.1:<port>`: where a deployed app finds the bridge (`ROBOT`).
    lamp: String,
    connections: AtomicUsize,
}

impl Shared {
    /// The bridge's state for `config`, before its first read of the bus:
    /// this run's `session` and where its deployed apps find it, `lamp`.
    pub(crate) fn new(config: Config, session: String, lamp: String) -> Self {
        Self {
            channels: Mutex::new(channels::Table::new()),
            client_topics: Mutex::default(),
            rescanning: tokio::sync::Mutex::default(),
            scan_asked: tokio::sync::Notify::new(),
            changed: watch::Sender::new(0),
            feeds: feeds::Feeds::default(),
            slow: slow::Jobs::default(),
            session,
            apps: apps::Apps::default(),
            lamp,
            connections: AtomicUsize::new(0),
            config,
        }
    }

    /// Have the bus read again soon: at once if the scanner waits, else as
    /// soon as the read it is running ends. However often it is asked, one
    /// read waits at most, and the asker owns nothing: nothing it asked for
    /// outlives it (a review's probe: 64 first messages while a read was
    /// slow left 64 reads behind their client).
    pub fn scan_soon(&self) {
        self.scan_asked.notify_one();
    }

    pub fn channels(&self) -> std::sync::MutexGuard<'_, channels::Table> {
        self.channels.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn client_topics(&self) -> std::sync::MutexGuard<'_, channels::ClientTopics> {
        self.client_topics
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn lamp_address(&self) -> &str {
        &self.lamp
    }

    /// A deployed app's log channel, told to every client.
    pub fn add_log_channel(&self, topic: &str) {
        if self.channels().add_made(topic, channels::Source::AppLog) {
            self.changed.send_modify(|count| *count += 1);
        }
    }

    /// A removed app's log channel, taken back from every client.
    pub fn remove_log_channel(&self, topic: &str) {
        if self.channels().remove_made(topic) {
            self.changed.send_modify(|count| *count += 1);
        }
    }

    pub fn camera(&self) -> feeds::Camera {
        feeds::Camera {
            bus: self.config.bus.clone(),
            folder: self.config.sockets.camera_image.clone(),
            every: self.config.camera_every,
            fresh: self.config.camera_fresh,
            wanted: feeds::wanted_file(|name| pai_env::var_os(name)),
            kit: self.config.kit.clone(),
            clock_id: self.config.clock_id.clone(),
            reads: Arc::default(),
        }
    }
}

/// Serve on `listener` until `shutdown` completes; then let every bus
/// socket go (waiting at most a second) and return.
pub async fn serve(
    listener: TcpListener,
    config: Config,
    shutdown: impl Future<Output = ()>,
) -> io::Result<()> {
    let session = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis())
        .to_string();
    let port = listener.local_addr()?.port();
    let shared = Arc::new(Shared::new(config, session, format!("127.0.0.1:{port}")));
    // The first read before the first client, so it sees every topic.
    rescan_once(&shared).await;
    // Every deployed app that was running runs again.
    apps::Apps::start_all(&shared);
    let scanner = tokio::spawn(scanning(shared.clone()));
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, peer)) => {
                    let Some(slot) = Slot::take(&shared) else {
                        continue;
                    };
                    tokio::spawn(async move {
                        connection(stream, peer, &slot.0).await;
                    });
                }
                // Out of descriptors, say: a moment, then on.
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            },
            () = &mut shutdown => break,
        }
    }
    // The scanner ends with the bridge, a read it was running too.
    scanner.abort();
    let _ = scanner.await;
    shared.slow.stop().await;
    shared.apps.stop_all().await;
    shared.feeds.stop_all(Duration::from_secs(1)).await;
    Ok(())
}

/// One of the [`MOST_CONNECTIONS`], held while its connection lasts,
/// however it ends.
struct Slot(Arc<Shared>);

impl Slot {
    fn take(shared: &Arc<Shared>) -> Option<Self> {
        if shared.connections.fetch_add(1, Ordering::AcqRel) >= MOST_CONNECTIONS {
            shared.connections.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Self(shared.clone()))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Whether something besides this bridge publishes `topic` now.
fn published_elsewhere(bus: &Bus, topic: &str) -> bool {
    bus.publishers(topic).is_ok_and(|sources| {
        sources
            .iter()
            .any(|source| source.name != feeds::NAME || source.pid != std::process::id())
    })
}

/// The bridge's one reader of the bus's topics: every `rescan`, and as soon
/// as a client asks ([`Shared::scan_soon`]). One read at a time, and at most
/// one more waiting however often it is asked; the bridge owns it and ends
/// it when it stops.
pub(crate) async fn scanning(shared: Arc<Shared>) {
    let mut every = tokio::time::interval(shared.config.rescan);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    every.tick().await;
    loop {
        tokio::select! {
            _ = every.tick() => {}
            () = shared.scan_asked.notified() => {}
        }
        rescan_once(&shared).await;
    }
}

/// Read the bus's topics once and bring the channels to them, every client
/// told of a change: before the first client, then by the scanner
/// ([`scanning`]), every `rescan` and at once after a client's first message
/// on a topic the channels don't have yet.
async fn rescan_once(shared: &Arc<Shared>) {
    let _one = shared.rescanning.lock().await;
    let bus = shared.config.bus.clone();
    // The topics clients made that nobody publishes now: left out, unless
    // one is declared `latest`, a program's state, whose channel and kept
    // value stay (a tester's `pai pub --latest` value was gone 12 s after
    // its publisher left), or something besides this bridge publishes one.
    let unpublished = shared
        .client_topics()
        .unpublished(Instant::now(), shared.config.unpublished_for);
    let scanned = tokio::task::spawn_blocking(move || {
        channels::scan(&bus).map(|found| {
            found
                .into_iter()
                .filter(|found| {
                    found.kind == channels::LATEST
                        || !unpublished.contains(&found.topic)
                        || published_elsewhere(&bus, &found.topic)
                })
                .collect::<Vec<_>>()
        })
    });
    let Ok(Some(found)) = scanned.await else {
        return;
    };
    if shared.channels().update(&found) {
        shared.changed.send_modify(|count| *count += 1);
    }
}

// A route table lookup is blocking I/O. It runs once per network client
// under the existing connection limit, never on the bus or camera loop.
async fn own_network(peer: SocketAddr, local: SocketAddr) -> bool {
    use pai_msgs::lan::{OnLink, iface_named, is_local, is_local_peer, is_physical};
    if is_local(peer.ip()) {
        return true;
    }
    tokio::task::spawn_blocking(move || {
        is_local_peer(peer, local, &OnLink::read(), iface_named, is_physical)
    })
    .await
    .unwrap_or(false)
}

#[tokio::test]
async fn bridge_allows_local_apps_and_refuses_remote_peers_on_loopback() {
    let local = "127.0.0.1:8765".parse().unwrap();
    assert!(own_network("127.0.0.1:45000".parse().unwrap(), local).await);
    for peer in ["192.168.1.2:45000", "203.0.113.5:45000"] {
        assert!(!own_network(peer.parse().unwrap(), local).await);
    }
}

async fn connection(stream: TcpStream, peer: SocketAddr, shared: &Arc<Shared>) {
    // Apply the same physical-LAN boundary as Control before either HTTP
    // or WebSocket handling. Origin checks alone cover only browsers.
    let Ok(local) = stream.local_addr() else {
        return;
    };
    if !own_network(peer, local).await {
        return;
    }
    let _ = stream.set_nodelay(true);
    let Ok(Ok(head)) = tokio::time::timeout(HANDSHAKE_WITHIN, http::peek_head(&stream)).await
    else {
        return;
    };
    if !head.websocket {
        http::answer(stream, &head, &shared.config.apps).await;
        return;
    }
    let config = WebSocketConfig::default()
        .max_message_size(Some(MOST_MESSAGE))
        .max_frame_size(Some(MOST_MESSAGE));
    // Browser connections only from the bridge's own pages and local tools
    // (`origin`): any other `Origin` is answered 403, never upgraded.
    let names = origin::own_names();
    let mut robot_names = false;
    // tungstenite's handshake callback, its error type theirs (`subprotocol`).
    #[allow(clippy::result_large_err)]
    let check = |request: &Request, response: Response| {
        robot_names = request
            .headers()
            .get("X-PAI-Names")
            .is_some_and(|v| v == "robot");
        let from = request
            .headers()
            .get(ORIGIN)
            .map(|value| value.to_str().unwrap_or_default());
        if !origin::allowed(from, local, &names) {
            eprintln!(
                "pai-bridge: {peer}: a browser page of {} refused",
                from.unwrap_or_default()
            );
            return Err(forbidden());
        }
        subprotocol(request, response)
    };
    let opened = tokio::time::timeout(
        HANDSHAKE_WITHIN,
        tokio_tungstenite::accept_hdr_async_with_config(stream, check, Some(config)),
    )
    .await;
    if let Ok(Ok(socket)) = opened {
        eprintln!("pai-bridge: {peer} connected");
        client::run(socket, shared.clone(), robot_names).await;
        eprintln!("pai-bridge: {peer} left");
    }
}

/// The answer to a browser page that isn't the bridge's own or a local tool's.
fn forbidden() -> ErrorResponse {
    let mut response = ErrorResponse::new(Some(
        "this bridge takes browser connections only from its own pages and local tools\n".into(),
    ));
    *response.status_mut() = StatusCode::FORBIDDEN;
    response
}

/// Say the subprotocol back when the client asked for it: a browser closes
/// a WebSocket whose server names none of those it offered.
// The signature is tungstenite's handshake callback's, its error type
// theirs: it can't be boxed here (as pai-control's `only_v1`).
#[allow(clippy::result_large_err)]
fn subprotocol(request: &Request, mut response: Response) -> Result<Response, ErrorResponse> {
    let offered = request
        .headers()
        .get_all(SEC_WEBSOCKET_PROTOCOL)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|offered| offered.trim() == wire::SUBPROTOCOL);
    if offered {
        response.headers_mut().insert(
            SEC_WEBSOCKET_PROTOCOL,
            HeaderValue::from_static(wire::SUBPROTOCOL),
        );
    }
    Ok(response)
}
