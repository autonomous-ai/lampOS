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

/// Until the session of `crate::ros` is in place: the connection is the
/// ROS-style session's from here, so this says `serverInfo` and holds it
/// open, reading nothing it understands, until the client closes or says
/// nothing for `quiet` (a ping or pong counts). No door op is read on it.
pub async fn hand_over<S>(
    socket: &mut tokio_tungstenite::WebSocketStream<S>,
    lamp: &str,
    quiet: std::time::Duration,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;
    if socket
        .send(Message::text(server_info(lamp).to_string()))
        .await
        .is_err()
    {
        return;
    }
    loop {
        match tokio::time::timeout(quiet, socket.next()).await {
            Ok(Some(Ok(Message::Text(_) | Message::Ping(_) | Message::Pong(_)))) => {}
            _ => return,
        }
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
}
