//! Short, deadline-bound calls on two declared event topics.
//!
//! Use the same nonempty call_id for retries of one write. The last 128
//! outcomes live in this server process, keyed by caller unit, uid and id.
//! A restart or eviction ends that guarantee. Keep the Request for deferred
//! work and pass it back to the same server. Poll the server via AsFd.
//!
//! Pair bind_private with new_private for personal data. Only a receipt on
//! `<name>/done` is broadcast. As with other bus files the service owner,
//! administrators and processes sharing the owner's uid must be trusted.
use crate::{
    Bus, Declaration, Header, Kind, Publisher, StampClock, Subscriber, caller, files::Held,
};
pub use crate::{Writer, caller::Caller};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    io::{self, ErrorKind as E},
    os::{
        fd::{AsFd, BorrowedFd},
        unix::net::UnixDatagram,
    },
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

#[cfg(test)]
mod tests;

pub(crate) enum Endpoint {
    Server { private: bool },
    Reply(String),
}

fn reply_name(pid: u32, boot: &str) -> String {
    format!("rpc.{pid}.{boot}.sock")
}

fn socket() -> io::Result<UnixDatagram> {
    let socket = UnixDatagram::unbound()?;
    socket.set_nonblocking(true)?;
    crate::room::to_send(&socket)?;
    Ok(socket)
}

fn timeout() -> io::Error {
    E::TimedOut.into()
}

fn retry(deadline: Instant, mut send: impl FnMut() -> io::Result<usize>) -> io::Result<()> {
    for delay in [0, 1, 2, 4] {
        if delay > 0 {
            std::thread::sleep(
                Duration::from_millis(delay)
                    .min(deadline.saturating_duration_since(Instant::now())),
            )
        }
        if Instant::now() >= deadline {
            return Err(timeout());
        }
        match send() {
            Ok(_) => return Ok(()),
            Err(e) if crate::publish::gone(&e) => return Err(E::NotConnected.into()),
            Err(e)
                if e.kind() == E::WouldBlock
                    || e.raw_os_error() == Some(rustix::io::Errno::NOBUFS.raw_os_error()) => {}
            Err(e) => return Err(e),
        }
    }
    Err(E::WouldBlock.into())
}

#[derive(Serialize, Deserialize, PartialEq)]
struct Address {
    source: String,
    boot: String,
    seq: u64,
}
impl From<&Header> for Address {
    fn from(h: &Header) -> Self {
        Self {
            source: h.source.clone(),
            boot: h.boot.clone(),
            seq: h.seq,
        }
    }
}

#[derive(Deserialize)]
struct Call {
    call_id: String,
    body: Value,
}

#[derive(Serialize, Deserialize)]
struct Reply {
    to: Address,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

struct Protocol {
    request: String,
    reply: String,
    question: Declaration,
    answer: Declaration,
}
impl Protocol {
    fn new(name: &str, ty: &str) -> io::Result<Self> {
        let ty = crate::compat::schema_for(ty, crate::compat::native_robot());
        // Match the service pairs that pai-bus lists, including nested action endpoints.
        if !name.contains('/') || !matches!(ty.rsplit_once('/'), Some(("pai_msgs", _))) {
            return Err(io::Error::new(
                E::InvalidInput,
                "expected part/verb and pai_msgs/Type",
            ));
        }
        let request = format!("{name}/request");
        let reply = format!("{name}/reply");
        crate::name::topic(&request)?;
        crate::name::type_name(&ty)?;
        let question = Declaration::new(&format!("{ty}Request"), 1, Kind::Event);
        let answer = Declaration::new(&format!("{ty}Reply"), 1, Kind::Event);
        question.check()?;
        answer.check()?;
        Ok(Self {
            request,
            reply,
            question,
            answer,
        })
    }
}

/// One synchronous caller. Each instance has its own publisher boot and reply socket.
pub struct Client {
    bus: Bus,
    requests: Publisher,
    replies: Subscriber,
    private: bool,
}
impl Client {
    pub fn new(bus: &Bus, name: &str, type_name: &str, source: &str) -> io::Result<Self> {
        Self::open(bus, name, type_name, source, false)
    }
    pub fn new_private(bus: &Bus, name: &str, type_name: &str, source: &str) -> io::Result<Self> {
        Self::open(bus, name, type_name, source, true)
    }
    fn open(bus: &Bus, name: &str, ty: &str, source: &str, private: bool) -> io::Result<Self> {
        let p = Protocol::new(name, ty)?;
        let bus = bus.clone().rescan_every(Duration::ZERO);
        let mut requests = bus.publisher_declared(&p.request, &p.question, source)?;
        requests.stamp_monotonic_clock();
        let endpoint =
            private.then(|| Endpoint::Reply(reply_name(std::process::id(), requests.boot())));
        let replies = Subscriber::bind(
            &bus,
            &p.reply,
            "rpc",
            Some(&p.answer.type_name),
            None,
            endpoint,
        )?;
        Ok(Self {
            bus,
            requests,
            replies,
            private,
        })
    }

    /// The deadline includes serialization, queue retries and unrelated replies.
    pub fn call(&mut self, call_id: &str, body: &Value, limit: Duration) -> io::Result<Value> {
        let deadline = Instant::now().checked_add(limit).ok_or(E::InvalidInput)?;
        if call_id.is_empty() {
            return Err(E::InvalidInput.into());
        }
        let payload = serde_json::to_vec(&json!({"call_id":call_id,"body":body}))?;
        let path = self.bus.root().join(self.requests.topic()).join("subs");
        let server = Held::open(self.bus.root(), &path)
            .and_then(|dir| {
                let server = socket()?;
                let id = dir.connect(&server, "service.sock")?;
                dir.check_service(id, self.private)?;
                Ok(server)
            })
            .map_err(|e| {
                if crate::publish::gone(&e) {
                    io::Error::from(E::NotConnected)
                } else {
                    e
                }
            })?;
        let now = self.bus.now();
        let left = deadline.saturating_duration_since(Instant::now());
        if left.as_millis() == 0 {
            return Err(timeout());
        }
        self.requests.expires_after(Some(left));
        let header =
            self.requests
                .directed(now.monotonic_us, &payload, !self.private, |bytes| {
                    retry(deadline, || server.send(bytes))
                })?;
        let address = Address::from(&header);
        while Instant::now() < deadline {
            let Some(msg) = self
                .replies
                .recv_with_deadline(deadline.saturating_duration_since(Instant::now()), deadline)?
            else {
                break;
            };
            if msg.header.kind != Kind::Event || msg.header.enc != crate::JSON {
                continue;
            }
            let Ok(reply) = msg.parse::<Reply>() else {
                continue;
            };
            if reply.to != address {
                continue;
            }
            if Instant::now() >= deadline {
                break;
            }
            if reply.ok {
                return Ok(reply.body.unwrap_or(Value::Null));
            }
            let error = reply.error.ok_or(E::InvalidData)?;
            return Err(io::Error::new(
                if error == "not allowed" {
                    E::PermissionDenied
                } else {
                    E::Other
                },
                error,
            ));
        }
        Err(timeout())
    }
}

/// The authenticated sender and request. Only the token links a reply to
/// its saved destination, even if a handler changes the public fields.
#[derive(Debug)]
pub struct Request {
    /// Last instant before which queued work may start. A handler that
    /// already started must still reply so a retry can recover its outcome.
    pub deadline: Instant,
    pub header: Header,
    pub caller: Caller,
    pub call_id: String,
    pub body: Value,
    token: Arc<()>,
}
#[derive(PartialEq)]
struct Key {
    uid: u32,
    unit: String,
    id: String,
}
struct Destination {
    to: Address,
    socket: Option<UnixDatagram>,
    unit: Option<String>,
    started: Instant,
    bytes: usize,
}
struct Pending {
    key: Key,
    token: Weak<()>,
    destinations: VecDeque<Destination>,
}
type Outcome = Result<Value, String>;

/// A single server per service name. Up to 64 requests can be deferred.
pub struct Server {
    bus: Bus,
    requests: Subscriber,
    replies: Publisher,
    done: Option<Publisher>,
    allowed: Vec<(&'static str, Option<u32>)>,
    #[cfg(any(test, feature = "test-seam"))]
    fixture: Option<Caller>,
    pending: Vec<Pending>,
    kept: VecDeque<(Key, Outcome)>,
}

impl AsFd for Server {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.requests.as_fd()
    }
}

fn remaining(header: &Header, now: &crate::Now<'_>) -> Option<Duration> {
    let limit = Duration::from_millis(header.expires_ms?);
    let age = match header.stamp_clock(now) {
        StampClock::OtherBoot => return None,
        StampClock::Monotonic => Duration::from_micros(now.monotonic_us.checked_sub(header.at_us)?),
        StampClock::Wall => Duration::from_millis(now.unix_ms.checked_sub(header.at_unix_ms)?),
    };
    limit.checked_sub(age).filter(|left| !left.is_zero())
}

impl Server {
    pub fn bind(
        bus: &Bus,
        name: &str,
        type_name: &str,
        source: &str,
        allowed: &[Writer],
    ) -> io::Result<Self> {
        Self::open(bus, name, type_name, source, allowed, false)
    }
    pub fn bind_private(
        bus: &Bus,
        name: &str,
        type_name: &str,
        source: &str,
        allowed: &[Writer],
    ) -> io::Result<Self> {
        Self::open(bus, name, type_name, source, allowed, true)
    }
    #[cfg(any(test, feature = "test-seam"))]
    pub fn bind_for_test(
        bus: &Bus,
        name: &str,
        type_name: &str,
        source: &str,
        allowed: &[Writer],
        caller: Caller,
    ) -> io::Result<Self> {
        let mut server = Self::bind(bus, name, type_name, source, allowed)?;
        server.fixture = Some(caller);
        Ok(server)
    }
    #[cfg(any(test, feature = "test-seam"))]
    pub fn bind_private_for_test(
        bus: &Bus,
        name: &str,
        type_name: &str,
        source: &str,
        allowed: &[Writer],
        caller: Caller,
    ) -> io::Result<Self> {
        let mut server = Self::bind_private(bus, name, type_name, source, allowed)?;
        server.fixture = Some(caller);
        Ok(server)
    }
    fn open(
        bus: &Bus,
        name: &str,
        ty: &str,
        source: &str,
        allowed: &[Writer],
        private: bool,
    ) -> io::Result<Self> {
        let p = Protocol::new(name, ty)?;
        let bus = bus.clone().rescan_every(Duration::ZERO);
        let replies = bus.publisher_declared(&p.reply, &p.answer, source)?;
        crate::declare::write(
            bus.root(),
            &bus.root().join(&p.request),
            &p.request,
            &p.question,
            replies.boot(),
            bus.directory_mode,
        )?;
        let done = if private {
            Some(bus.publisher_declared(
                &format!("{name}/done"),
                &Declaration::new("pai_msgs/ServiceDone", 1, Kind::Event),
                source,
            )?)
        } else {
            None
        };
        let allowed = allowed
            .iter()
            .map(|w| (w.unit, crate::writers::uid_of(w.user)))
            .collect();
        let requests = Subscriber::bind(
            &bus,
            &p.request,
            "service",
            Some(&p.question.type_name),
            None,
            Some(Endpoint::Server { private }),
        )?;
        Ok(Self {
            bus,
            requests,
            replies,
            done,
            allowed,
            #[cfg(any(test, feature = "test-seam"))]
            fixture: None,
            pending: Vec::new(),
            kept: VecDeque::new(),
        })
    }

    /// Consume at most one datagram. Expiry, refusal, replay or a malformed
    /// message can return None even when the socket was readable.
    pub fn recv(&mut self, wait: Duration) -> io::Result<Option<Request>> {
        let Some((header, payload, kernel)) = self.requests.request(wait)? else {
            return Ok(None);
        };
        let started = Instant::now();
        if remaining(&header, &self.bus.now()).is_none() {
            return Ok(None);
        }
        let bytes = payload.len();
        let identity = kernel.as_ref().map(|c| (c.pid, c.uid));
        #[cfg(any(test, feature = "test-seam"))]
        let identity = identity.or_else(|| {
            self.fixture
                .as_ref()
                .map(|_| (std::process::id(), rustix::process::geteuid().as_raw()))
        });
        #[cfg(any(test, feature = "test-seam"))]
        let kernel = self.fixture.clone().or(kernel);
        let allowed = self
            .allowed
            .iter()
            .any(|(unit, uid)| caller::is_unit_as(kernel.as_ref(), *uid, unit));
        let target = if self.done.is_some() {
            let Some((pid, uid)) = identity else {
                return Ok(None);
            };
            let path = self.bus.root().join(self.replies.topic()).join("subs");
            let dir = Held::open(self.bus.root(), &path)?;
            let name = reply_name(pid, &header.boot);
            let target = socket()?;
            let Ok(id) = dir.connect(&target, &name) else {
                return Ok(None);
            };
            if !dir.owned_by(&name, id, uid)? {
                return Ok(None);
            };
            Some(target)
        } else {
            None
        };
        let dest = Destination {
            to: Address::from(&header),
            socket: target,
            unit: kernel.as_ref().and_then(|c| c.unit.clone()),
            started,
            bytes,
        };
        let Some(caller) = kernel.filter(|_| allowed) else {
            self.send(dest, &Err("not allowed".into()))?;
            return Ok(None);
        };
        let Ok(Call { call_id, body }) = serde_json::from_slice(payload) else {
            return Ok(None);
        };
        let sampled = Instant::now();
        let Some(deadline) =
            remaining(&header, &self.bus.now()).and_then(|left| sampled.checked_add(left))
        else {
            return Ok(None);
        };
        if call_id.is_empty() {
            return Ok(None);
        }
        let key = Key {
            uid: caller.uid,
            unit: caller.unit.clone().expect("allowed unit"),
            id: call_id.clone(),
        };
        // Dropping a request loses the handler's outcome. Don't start a
        // second write just because the handler never returned an answer.
        while let Some(i) = self
            .pending
            .iter()
            .position(|p| p.token.strong_count() == 0)
        {
            let abandoned = self.pending.swap_remove(i);
            self.keep(abandoned.key, Err("abandoned".into()));
        }
        if let Some((_, answer)) = self.kept.iter().find(|(k, _)| k == &key) {
            self.send(dest, &answer.clone())?;
            return Ok(None);
        }
        if let Some(p) = self.pending.iter_mut().find(|p| p.key == key) {
            if p.destinations.len() == 4 {
                p.destinations.pop_front();
            }
            p.destinations.push_back(dest);
            return Ok(None);
        }
        if self.pending.len() >= 64 {
            self.send(dest, &Err("busy".into()))?;
            return Ok(None);
        }
        let token = Arc::new(());
        self.pending.push(Pending {
            key,
            token: Arc::downgrade(&token),
            destinations: VecDeque::from([dest]),
        });
        Ok(Some(Request {
            deadline,
            header,
            caller,
            call_id,
            body,
            token,
        }))
    }

    /// Invalidate outstanding handles as well as saved replies. Use on a
    /// read service when access changes, e.g. after forgetting a memory.
    pub fn clear_replies(&mut self) {
        self.kept.clear();
        self.pending.clear();
    }

    fn keep(&mut self, key: Key, result: Outcome) {
        if self.kept.len() == 128 {
            self.kept.pop_front();
        }
        self.kept.push_back((key, result));
    }

    /// Save even a lost reply. A retry receives the same outcome with its
    /// own address. A stale handle cannot populate a cleared cache.
    pub fn reply(&mut self, request: Request, result: Outcome) -> io::Result<()> {
        let token = Arc::downgrade(&request.token);
        let index = self
            .pending
            .iter()
            .position(|p| p.token.ptr_eq(&token))
            .ok_or(E::InvalidInput)?;
        let pending = self.pending.swap_remove(index);
        let mut failure = None;
        for dest in pending.destinations {
            if let Err(e) = self.send(dest, &result) {
                failure = Some(e);
            }
        }
        if failure
            .as_ref()
            .is_some_and(|e| e.kind() == E::InvalidInput)
        {
            self.keep(pending.key, Err("reply too large".into()));
        } else {
            self.keep(pending.key, result);
        }
        failure.map_or(Ok(()), Err)
    }

    fn send(&mut self, dest: Destination, result: &Outcome) -> io::Result<()> {
        let at = self.bus.now().monotonic_us;
        let reply = Reply {
            to: dest.to,
            ok: result.is_ok(),
            body: result.as_ref().ok().cloned(),
            error: result.as_ref().err().cloned(),
        };
        if let Some(done) = &mut self.done {
            let payload = serde_json::to_vec(&reply)?;
            let target = dest.socket.ok_or(E::PermissionDenied)?;
            let sent = self
                .replies
                .directed(at, &payload, false, |bytes| target.send(bytes).map(|_| ()));
            // Never copy error text, ids or application data into receipts.
            let status = match (&sent, result) {
                (Err(_), _) => "dropped",
                (_, Ok(_)) => "ok",
                (_, Err(e)) if e == "not allowed" => "refused",
                _ => "error",
            };
            let receipt = json!({"service":self.replies.topic().trim_end_matches("/reply"),
                "unit":dest.unit,"status":status,"request_bytes":dest.bytes,"reply_bytes":payload.len(),
                "elapsed_us":dest.started.elapsed().as_micros() as u64});
            let _ = done.publish_json(at, &receipt);
            sent.map(|_| ())
        } else {
            self.replies.publish_json(at, &reply).map(|_| ())
        }
    }
}
