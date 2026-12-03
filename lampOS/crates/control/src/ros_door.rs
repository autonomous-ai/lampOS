//! The door's side of the ROS-style session (`ros`, docs/ros-door.md, T5):
//! the op's gate, the numbers `hello` tells, how many such connections one
//! pairing may hold, and the seam where the connection is handed over to the
//! session that speaks `foxglove.websocket.v1`.
//!
//! The gate is the door's own, never the session's: `ros` before `hello` is
//! `no_hello`, without the `bus` grant `no_grant` (the grant check every op
//! has), with the layer off `off`, past [`PER_PAIRING`] connections `rate`;
//! only then is the ok sent, and only after it does the connection stop
//! reading door ops and read Foxglove frames. Both listeners take it: the
//! TLS door and the app socket (an app's grants are its manifest's).
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Mutex;

/// The protocol the connection speaks after the ok.
pub const PROTOCOL: &str = "foxglove.websocket.v1";
/// The most `ros` connections one pairing holds at once: the door's one
/// number for connections of a peer (`server::PER_PEER_MAX`), never a second.
pub const PER_PAIRING: usize = crate::server::PER_PEER_MAX;
/// The most subscriptions one pairing holds (the bus holds 64 a topic).
pub const SUBSCRIPTIONS_MAX: usize = 64;
/// The frames queued for one connection, in bytes: a slower reader is dropped.
pub const QUEUED_MAX_BYTES: usize = 8 * 1024 * 1024;
/// How often the lamp pings, in seconds.
pub const PING_EVERY_S: u64 = 20;
/// A connection with no frame (a ping counts) this long is closed, in seconds.
pub const QUIET_MAX_S: u64 = 120;
/// A write that stalls this long closes the connection, in seconds.
pub const WRITE_STALL_S: u64 = 10;
/// What a refused `ros` over [`PER_PAIRING`] tells to wait, in ms.
pub const RETRY_MS: u64 = 1_000;
/// What `ros` is refused with while the layer is off.
pub const OFF: &str = "the ROS-style session is off on this lamp";

/// The numbers `hello` tells under `limits.ros`, so an SDK keeps under them.
pub fn limits() -> Value {
    json!({
        "protocol": PROTOCOL,
        "connections": PER_PAIRING,
        "subscriptions": SUBSCRIPTIONS_MAX,
        "queued_max_bytes": QUEUED_MAX_BYTES,
        "ping_every_s": PING_EVERY_S,
        "quiet_max_s": QUIET_MAX_S,
        "write_stall_s": WRITE_STALL_S,
    })
}

/// The ok a `ros` is answered with: what the session will speak.
pub fn ok(grants: &[String]) -> Value {
    json!({
        "protocol": PROTOCOL,
        "grants": grants,
        "caps": limits(),
    })
}

/// How many `ros` connections each pairing holds now.
#[derive(Default)]
pub struct Counts(Mutex<HashMap<String, usize>>);

/// A place held while a `ros` connection lasts; the place is given back when
/// it is dropped, however the connection ended.
pub struct Place<'a> {
    counts: &'a Counts,
    client: String,
}

impl Counts {
    /// A place for `client`, if it holds fewer than [`PER_PAIRING`].
    pub fn take(&self, client: &str) -> Option<Place<'_>> {
        let mut held = self.0.lock().expect("ros counts");
        let count = held.entry(client.to_owned()).or_default();
        if *count >= PER_PAIRING {
            return None;
        }
        *count += 1;
        Some(Place {
            counts: self,
            client: client.to_owned(),
        })
    }

    /// How many `client` holds, for tests.
    pub fn held(&self, client: &str) -> usize {
        self.0
            .lock()
            .expect("ros counts")
            .get(client)
            .copied()
            .unwrap_or(0)
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut held = self.counts.0.lock().expect("ros counts");
        if let Some(count) = held.get_mut(&self.client) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                held.remove(&self.client);
            }
        }
    }
}

/// What a session needs from the connection it was handed: nothing of the
/// door's own state, only who it is.
pub struct Who {
    pub client: String,
    pub grants: Vec<String>,
}

/// The lamp's `serverInfo`, the first frame of the session: what it speaks.
pub fn server_info(lamp: &str) -> Value {
    json!({
        "op": "serverInfo",
        "name": lamp,
        "capabilities": ["clientPublish", "services"],
        "supportedEncodings": ["json"],
        "metadata": {},
    })
}

pub use crate::ros::session::DoorOps;

/// What a ROS-style session runs on besides its own connection, made once
/// by `Shared::set_ros_layer`.
pub struct Layer {
    pub feeds: std::sync::Arc<crate::ros::feeds::Feeds>,
    pub private: crate::ros::feeds::Private,
    pub bus: Option<lamp_bus::Bus>,
    pub router: std::sync::Arc<dyn crate::ros::session::Router>,
}

/// The router until the service router lands: every call fails, as the kit's
/// service that is not there does.
pub struct NotYet;

impl crate::ros::session::Router for NotYet {
    fn call<'a>(
        &'a self,
        _: &'a dyn DoorOps,
        service: &'a str,
        _: Value,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, String>> + Send + 'a>>
    {
        let said = format!("{service}: not yet");
        Box::pin(async move { Err(said) })
    }
}

/// The grants a ROS-style session lists by for a connection that is `remote`
/// (from beyond the lamp's own network): without the camera, the microphone
/// and the speaker, which never go beyond it, as the door's own ops
/// (`session::LOCAL_ONLY`): such a connection is listed nothing that needs one.
pub fn reachable(
    held: &std::collections::BTreeSet<crate::protocol::Grant>,
    remote: bool,
) -> std::collections::BTreeSet<crate::protocol::Grant> {
    use crate::protocol::Grant;
    let mut grants = held.clone();
    if remote {
        grants.retain(|grant| !matches!(grant, Grant::Camera | Grant::Microphone | Grant::Speaker));
    }
    grants
}

/// The longest an op's `done` is waited for after its reply, in seconds.
const DONE_WITHIN_S: u64 = 120;
/// The events a session holds for its reader before dropping the oldest news.
const EVENTS_QUEUED: usize = 256;
/// How often the in-process connection pings, so it never goes quiet.
const KEEPALIVE_S: u64 = 15;
/// The ops whose `done` is their outcome.
const WAIT_FOR_DONE: [&str; 3] = ["say", "sound", "look"];

type Writer = tokio::sync::Mutex<
    futures_util::stream::SplitSink<
        tokio_tungstenite::WebSocketStream<tokio::io::DuplexStream>,
        tokio_tungstenite::tungstenite::Message,
    >,
>;
type Waiting = std::sync::Arc<Mutex<HashMap<u64, tokio::sync::mpsc::UnboundedSender<Value>>>>;

/// A door connection made inside the lamp for one ROS-style session
/// (`Shared::conn_ops`): it speaks the door's JSON over an in-memory socket
/// and is the door's own `connection()` on the other end, so nothing is
/// judged twice and nothing is skipped. Dropped with the session, it closes.
pub struct ConnOps {
    writer: std::sync::Arc<Writer>,
    waiting: Waiting,
    next: std::sync::atomic::AtomicU64,
    events: Mutex<Option<tokio::sync::mpsc::Receiver<Value>>>,
    /// The readers of the in-process socket and its keepalive.
    tasks: Vec<tokio::task::JoinHandle<()>>,
    /// The door's own connection on the other end: it is let end (below),
    /// never aborted, so the tail that gives back what the client held runs.
    door: Option<tokio::task::JoinHandle<()>>,
}

impl ConnOps {
    /// Takes the client end of the in-memory socket: the door's `welcome` is
    /// read and dropped, the news of tasks asked for (a refusal means the
    /// grant is not held: nothing to hear).
    pub async fn attach(
        socket: tokio_tungstenite::WebSocketStream<tokio::io::DuplexStream>,
        door: tokio::task::JoinHandle<()>,
    ) -> Option<Self> {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::Message;
        let (mut writer, mut reader) = socket.split();
        let welcome = reader.next().await?.ok()?;
        if !matches!(welcome, Message::Text(_)) {
            return None;
        }
        let waiting: Waiting = Waiting::default();
        let (told, events) = tokio::sync::mpsc::channel::<Value>(EVENTS_QUEUED);
        let routed = waiting.clone();
        let reading = tokio::spawn(async move {
            while let Some(Ok(message)) = reader.next().await {
                let Message::Text(text) = message else {
                    continue;
                };
                let Ok(frame) = serde_json::from_str::<Value>(text.as_str()) else {
                    continue;
                };
                // A reply (has `ok`) or the `done` of an op goes to the op
                // that waits for it; anything else is news of the session.
                let re = frame["re"].as_u64();
                let mine = re.filter(|_| frame.get("ok").is_some() || frame["ev"] == "done");
                match mine.and_then(|re| routed.lock().expect("waiting").get(&re).cloned()) {
                    Some(op) => {
                        let _ = op.send(frame);
                    }
                    None if mine.is_some() => {}
                    None => {
                        let _ = told.try_send(frame);
                    }
                }
            }
            // The door's end of the socket is gone (its refused-actions guard
            // closed it, a revoke, the lamp stopping): an op still waiting
            // would wait for ever, its sender held in this map. Dropping the
            // senders ends each wait, answered `unavailable`.
            routed.lock().expect("waiting").clear();
        });
        let tasks_asked =
            json!({"id": 0, "op": "subscribe", "events": ["task.progress", "task.done"]});
        writer
            .send(Message::text(tasks_asked.to_string()))
            .await
            .ok()?;
        let writer = std::sync::Arc::new(tokio::sync::Mutex::new(writer));
        let pinging = writer.clone();
        let keepalive = tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(KEEPALIVE_S)).await;
                if pinging
                    .lock()
                    .await
                    .send(Message::Ping(Vec::new().into()))
                    .await
                    .is_err()
                {
                    return;
                }
            }
        });
        Some(Self {
            writer,
            waiting,
            next: std::sync::atomic::AtomicU64::new(1),
            events: Mutex::new(Some(events)),
            tasks: vec![reading, keepalive],
            door: Some(door),
        })
    }

    async fn run(&self, mut request: Value) -> Value {
        use futures_util::SinkExt;
        use tokio_tungstenite::tungstenite::Message;
        let gone = || {
            json!({"ok": false, "error": {"code": "unavailable",
                "why": "the door's session for this connection has ended"}})
        };
        let op = request["op"].as_str().unwrap_or_default().to_owned();
        let id = self.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        request["id"] = json!(id);
        let (mine, mut heard) = tokio::sync::mpsc::unbounded_channel::<Value>();
        self.waiting.lock().expect("waiting").insert(id, mine);
        let waiting = self.waiting.clone();
        let _forget = Forget(move || {
            waiting.lock().expect("waiting").remove(&id);
        });
        if self
            .writer
            .lock()
            .await
            .send(Message::text(request.to_string()))
            .await
            .is_err()
        {
            return gone();
        }
        // The reply (it has `ok`) and the `done` of the op may arrive in either
        // order: a part that finishes at once tells the done first.
        let mut done = None;
        let mut reply = loop {
            let Some(frame) = heard.recv().await else {
                return gone();
            };
            if frame.get("ok").is_some() {
                break frame;
            }
            done = Some(frame);
        };
        if let Some(fields) = reply.as_object_mut() {
            fields.remove("re");
        }
        if reply["ok"] != json!(true) || !WAIT_FOR_DONE.contains(&op.as_str()) {
            return reply;
        }
        if done.is_none() {
            done = tokio::time::timeout(std::time::Duration::from_secs(DONE_WITHIN_S), async {
                while let Some(frame) = heard.recv().await {
                    if frame["ev"] == "done" {
                        return Some(frame);
                    }
                }
                None
            })
            .await
            .ok()
            .flatten();
        }
        if let Some(mut done) = done
            && let Some(fields) = done.as_object_mut()
        {
            fields.remove("ev");
            fields.remove("re");
            reply["done"] = done;
        }
        reply
    }
}

/// Runs a closure when dropped, so a waiting op is forgotten however it ends.
struct Forget<F: FnMut()>(F);
impl<F: FnMut()> Drop for Forget<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// How long the door's own connection is given to end after its client's close.
const CLOSE_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);

impl Drop for ConnOps {
    /// The in-process connection is closed as any client closes, and the
    /// door's own `connection()` is let run its tail: its entry in `open`
    /// removed, its count in the door's, what its client still held (leases,
    /// a mute, a say waiting) given back once it was the last. Aborting it
    /// would skip that tail, and the client would be held as connected for
    /// as long as the lamp runs.
    fn drop(&mut self) {
        use futures_util::SinkExt;
        let tasks = std::mem::take(&mut self.tasks);
        let door = self.door.take();
        let writer = self.writer.clone();
        let end = async move {
            let _ = tokio::time::timeout(CLOSE_WITHIN, async {
                let _ = writer.lock().await.close().await;
            })
            .await;
            if let Some(door) = door {
                let stop = door.abort_handle();
                if tokio::time::timeout(CLOSE_WITHIN, door).await.is_err() {
                    stop.abort();
                }
            }
            for task in tasks {
                task.abort();
            }
        };
        // With no runtime to close it on, nothing runs the door's end either.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(end);
        }
    }
}

impl DoorOps for ConnOps {
    fn op(
        &self,
        request: Value,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Value> + Send + '_>> {
        Box::pin(self.run(request))
    }

    fn events(&self) -> tokio::sync::mpsc::Receiver<Value> {
        self.events
            .lock()
            .expect("events")
            .take()
            .unwrap_or_else(|| tokio::sync::mpsc::channel(1).1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pairing holds at most [`PER_PAIRING`] places; one given back is
    /// taken again; another pairing has its own.
    #[test]
    fn a_pairing_holds_its_places_and_gives_one_back_when_it_is_dropped() {
        let counts = Counts::default();
        let mut held: Vec<_> = (0..PER_PAIRING)
            .map(|_| counts.take("c_aa").expect("a place"))
            .collect();
        assert!(counts.take("c_aa").is_none(), "the 5th");
        assert!(counts.take("c_bb").is_some(), "another pairing's own");
        held.pop();
        assert_eq!(counts.held("c_aa"), PER_PAIRING - 1);
        let again = counts.take("c_aa");
        assert!(again.is_some());
        drop(held);
        drop(again);
        assert_eq!(counts.held("c_aa"), 0);
    }

    /// From beyond the lamp's own network a session is listed no camera
    /// stream, no microphone stream and no speaker service, whatever the
    /// pairing holds (the door refuses those ops to it too); on the lamp's
    /// own network it is.
    #[test]
    fn a_remote_session_is_listed_nothing_that_needs_the_camera_the_microphone_or_the_speaker() {
        use crate::protocol::Grant;
        use crate::ros::allow::Allow;
        use crate::ros::channels::{self, Channels};
        let held: std::collections::BTreeSet<Grant> = [
            Grant::Bus,
            Grant::Look,
            Grant::Camera,
            Grant::Microphone,
            Grant::Speaker,
        ]
        .into_iter()
        .collect();
        let allow = Allow::built_in();
        let topics = |grants: &std::collections::BTreeSet<Grant>| -> Vec<String> {
            let told = Channels::read(allow, grants, false).advertise().unwrap();
            told["channels"]
                .as_array()
                .unwrap()
                .iter()
                .map(|channel| channel["topic"].as_str().unwrap().to_owned())
                .collect()
        };
        assert!(topics(&reachable(&held, false)).contains(&"camera/jpeg".to_owned()));
        let remote = reachable(&held, true);
        assert!(!topics(&remote).contains(&"camera/jpeg".to_owned()));
        assert!(
            topics(&remote).contains(&"room/presence".to_owned()),
            "look stays"
        );
        for service in channels::services(allow, &remote).0 {
            assert!(
                allow.service(&service.1).is_some_and(|listed| !matches!(
                    listed.grant,
                    Grant::Camera | Grant::Microphone | Grant::Speaker
                )),
                "{}",
                service.1
            );
        }
    }

    /// The numbers `hello` tells are the module's constants, in one place.
    #[test]
    fn the_limits_hello_tells_are_the_constants() {
        let told = limits();
        assert_eq!(told["protocol"], PROTOCOL);
        assert_eq!(told["connections"], crate::server::PER_PEER_MAX);
        assert_eq!(told["subscriptions"], 64);
        assert_eq!(told["queued_max_bytes"], 8 * 1024 * 1024);
        assert_eq!(told["ping_every_s"], 20);
        assert_eq!(told["quiet_max_s"], 120);
        assert_eq!(told["write_stall_s"], 10);
        assert_eq!(ok(&["bus".to_owned()])["caps"], told);
    }

    /// A door whose end of the socket goes while an op waits: the wait ends,
    /// answered `unavailable`, and the next op is told so at once. (Held in
    /// the map, the sender of the waiting op would keep it waiting for ever.)
    #[tokio::test]
    async fn an_op_waiting_when_the_doors_end_goes_is_answered_not_left_waiting() {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::Message;
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let door = tokio::spawn(async move {
            let mut socket = tokio_tungstenite::accept_async(ours).await.unwrap();
            socket
                .send(Message::text("{\"op\":\"welcome\"}"))
                .await
                .unwrap();
            // The tasks' subscribe, then the op: read, answered by nothing.
            let _ = socket.next().await;
            let _ = socket.next().await;
            drop(socket);
        });
        let (client, _) = tokio_tungstenite::client_async("ws://door/v1", theirs)
            .await
            .unwrap();
        let ops = ConnOps::attach(client, tokio::spawn(async {}))
            .await
            .unwrap();
        let answer = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            ops.op(json!({"op": "gesture", "name": "nod"})),
        )
        .await
        .expect("the op was left waiting");
        assert_eq!(answer["ok"], false, "{answer}");
        assert_eq!(answer["error"]["code"], "unavailable", "{answer}");
        let again = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            ops.op(json!({"op": "gesture", "name": "nod"})),
        )
        .await
        .expect("the next op was left waiting");
        assert_eq!(again["error"]["code"], "unavailable", "{again}");
        door.await.unwrap();
    }
}
