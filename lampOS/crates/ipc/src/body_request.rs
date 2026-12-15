//! A request to the body (a mood, a gesture, a move) sent on the bus topic
//! `body/request`, where the body is told who sent it by the kernel
//! (`lamp_bus::Bus::subscribe_passing_senders`), and on the body's mood
//! socket when the topic does not reach it (a body built before the topic,
//! or no bus). The same bytes either way; each request goes by one of them,
//! never both, so the body hears it once and in the order it was sent.

use lamp_bus::{Bus, Kind, Publisher};
use std::{
    io,
    os::unix::net::UnixDatagram,
    path::Path,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

/// The topic the body reads requests from.
pub const TOPIC: &str = "body/request";

/// After the bus could not be opened, how long before it is tried again.
const RETRY_AFTER: Duration = Duration::from_secs(5);

/// How a request went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// Taken by the body's subscription to the topic.
    Topic,
    /// Sent to the body's socket: nobody took it on the topic.
    Socket,
}

/// A sender's side: its publisher on the topic, opened when first needed.
pub struct Out {
    bus: Option<Bus>,
    source: String,
    publisher: Option<Publisher>,
    tried: Option<Instant>,
    /// Whether a send to the socket never waits for room in the body's
    /// queue (the voice's); by default it waits, as a plain socket does.
    nonblocking: bool,
}

impl Out {
    /// With the bus of the environment, tried when the first request goes.
    pub fn new(source: &str) -> Self {
        Self {
            bus: None,
            source: source.to_owned(),
            publisher: None,
            tried: None,
            nonblocking: false,
        }
    }

    /// A send to the socket that finds its queue full fails at once
    /// instead of waiting.
    pub fn nonblocking(mut self) -> Self {
        self.nonblocking = true;
        self
    }

    /// With this bus (a test's).
    pub fn on(bus: Bus, source: &str) -> Self {
        Self {
            bus: Some(bus),
            ..Self::new(source)
        }
    }

    fn publisher(&mut self) -> Option<&mut Publisher> {
        if self.publisher.is_none() && self.tried.is_none_or(|at| at.elapsed() >= RETRY_AFTER) {
            self.tried = Some(Instant::now());
            let bus = match &self.bus {
                Some(bus) => Some(bus.clone()),
                None => Bus::from_environment().ok(),
            };
            self.publisher =
                bus.and_then(|bus| bus.publisher(TOPIC, Kind::Event, &self.source).ok());
        }
        self.publisher.as_mut()
    }

    /// `bytes` to the body: on the topic if the body's subscription took
    /// it, else on `socket`. An error is the socket's.
    pub fn send(&mut self, bytes: &[u8], socket: &Path) -> io::Result<Via> {
        self.send_with(bytes, socket, self.nonblocking)
    }

    fn send_with(&mut self, bytes: &[u8], socket: &Path, nonblocking: bool) -> io::Result<Via> {
        if let Some(publisher) = self.publisher()
            && publisher
                .publish_bytes(lamp_bus::monotonic_us(), lamp_bus::JSON, bytes)
                .is_ok_and(|published| published.delivered > 0)
        {
            return Ok(Via::Topic);
        }
        let datagram = UnixDatagram::unbound()?;
        datagram.set_nonblocking(nonblocking)?;
        datagram.send_to(bytes, socket)?;
        Ok(Via::Socket)
    }
}

/// [`Out::send`] for a process that sends from many places: one publisher
/// for the process, named for its program. A send to the socket waits for
/// room in the body's queue, as a plain socket does.
pub fn send(bytes: &[u8], socket: &Path) -> io::Result<Via> {
    process_out().send_with(bytes, socket, false)
}

/// As [`send`], and a send to the socket that finds the queue full fails at
/// once (`WouldBlock`), for a caller that must never wait.
pub fn send_without_waiting(bytes: &[u8], socket: &Path) -> io::Result<Via> {
    process_out().send_with(bytes, socket, true)
}

fn process_out() -> std::sync::MutexGuard<'static, Out> {
    static OUT: OnceLock<Mutex<Out>> = OnceLock::new();
    let out = OUT.get_or_init(|| {
        let program = std::env::current_exe()
            .ok()
            .and_then(|path| {
                path.file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
            })
            .map(|stem| {
                stem.chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect::<String>()
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "sender".to_owned());
        Mutex::new(Out::new(&program))
    });
    out.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn scratch() -> std::path::PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "lbr{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn a_request_the_body_takes_on_the_topic_goes_there_and_not_to_the_socket() {
        let root = scratch();
        let bus = Bus::new(root.join("bus")).unwrap();
        let mut body = bus.subscribe_passing_senders(TOPIC, "body").unwrap();
        let socket = root.join("mood.sock");
        let listening = UnixDatagram::bind(&socket).unwrap();
        listening.set_nonblocking(true).unwrap();
        let mut out = Out::on(bus, "voice");
        assert_eq!(
            out.send(br#"{"gesture":"nod"}"#, &socket).unwrap(),
            Via::Topic
        );
        let (message, sender) = body.recv_from(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(message.payload, br#"{"gesture":"nod"}"#);
        assert_eq!(sender.unwrap().pid, std::process::id());
        let mut got = [0u8; 64];
        assert!(listening.recv(&mut got).is_err(), "once, not on both");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn with_nobody_on_the_topic_it_goes_to_the_socket() {
        let root = scratch();
        let bus = Bus::new(root.join("bus")).unwrap();
        let socket = root.join("mood.sock");
        let listening = UnixDatagram::bind(&socket).unwrap();
        let mut out = Out::on(bus, "voice");
        assert_eq!(
            out.send(br#"{"gesture":"nod"}"#, &socket).unwrap(),
            Via::Socket
        );
        let mut got = [0u8; 64];
        let length = listening.recv(&mut got).unwrap();
        assert_eq!(&got[..length], br#"{"gesture":"nod"}"#);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn with_no_bus_at_all_it_goes_to_the_socket_and_a_missing_socket_is_the_error() {
        let root = scratch();
        let socket = root.join("mood.sock");
        let mut out = Out::new("voice");
        // No bus root in this test's environment: the topic is not tried.
        out.tried = Some(Instant::now());
        assert!(out.send(b"{}", &socket).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn requests_keep_their_order_on_the_topic() {
        let root = scratch();
        let bus = Bus::new(root.join("bus")).unwrap();
        let mut body = bus.subscribe_passing_senders(TOPIC, "body").unwrap();
        let mut out = Out::on(bus, "skills");
        let socket = root.join("none.sock");
        for n in 0..5u8 {
            let text = format!(r#"{{"mood":"listening","level":{n}}}"#);
            assert_eq!(out.send(text.as_bytes(), &socket).unwrap(), Via::Topic);
        }
        for n in 0..5u8 {
            let (message, _) = body.recv_from(Duration::from_secs(5)).unwrap().unwrap();
            assert_eq!(
                message.payload,
                format!(r#"{{"mood":"listening","level":{n}}}"#).into_bytes()
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }
}
