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
        fd::{AsFd, BorrowedFd, OwnedFd},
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
    /// The attachment's size, when a memory file comes with the request
    /// (`crate::attach`).
    #[serde(default)]
    attached: Option<u64>,
}

#[derive(Serialize, Deserialize)]
struct Reply {
    to: Address,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    body: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    /// The attachment's size, when a memory file comes with the reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attached: Option<u64>,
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

/// How often [`Client::call_while`] reads whether its call is still wanted.
pub const KEEP_EVERY: Duration = Duration::from_millis(20);

/// One synchronous caller. Each instance has its own publisher boot and reply socket.
pub struct Client {
    bus: Bus,
    requests: Publisher,
    replies: Subscriber,
    private: bool,
    answer_type: String,
    /// With servers named, the uids whose service socket alone is sent to.
    owners: Option<Vec<u32>>,
}

/// A reply's body and the bytes of its attachment, if one came
/// ([`Client::call_attached`]).
pub type Attached = (Value, Option<Vec<u8>>);

impl Client {
    pub fn new(bus: &Bus, name: &str, type_name: &str, source: &str) -> io::Result<Self> {
        Self::open(bus, name, type_name, source, false, None)
    }
    pub fn new_private(bus: &Bus, name: &str, type_name: &str, source: &str) -> io::Result<Self> {
        Self::open(bus, name, type_name, source, true, None)
    }
    /// A private caller that takes replies only from `servers`, as the
    /// kernel names each reply's sender (`docs/bus.md`, "Writers checked"):
    /// a reply from anyone else is passed over before it is parsed, counted
    /// and said once. Linux only: elsewhere no reply is taken. It sends only
    /// to a service socket one of `servers`' users owns; any other is
    /// `PermissionDenied`, nothing sent.
    pub fn new_private_from(
        bus: &Bus,
        name: &str,
        type_name: &str,
        source: &str,
        servers: &'static [Writer],
    ) -> io::Result<Self> {
        let servers = crate::writers::Writers::new(servers, None);
        Self::open(bus, name, type_name, source, true, Some(servers))
    }
    /// [`Self::new_private_from`], each reply's sender named by `namer` in
    /// the kernel's place (a test's seam, as `Bus::subscribe_from_naming`).
    #[cfg(any(test, feature = "test-seam"))]
    pub fn new_private_from_naming(
        bus: &Bus,
        name: &str,
        type_name: &str,
        source: &str,
        servers: &'static [Writer],
        namer: crate::Namer,
    ) -> io::Result<Self> {
        let servers = crate::writers::Writers::new(servers, Some(namer));
        Self::open(bus, name, type_name, source, true, Some(servers))
    }
    fn open(
        bus: &Bus,
        name: &str,
        ty: &str,
        source: &str,
        private: bool,
        servers: Option<crate::writers::Writers>,
    ) -> io::Result<Self> {
        let p = Protocol::new(name, ty)?;
        let bus = bus.clone().rescan_every(Duration::ZERO);
        let mut requests = bus.publisher_declared(&p.request, &p.question, source)?;
        requests.stamp_monotonic_clock();
        let endpoint =
            private.then(|| Endpoint::Reply(reply_name(std::process::id(), requests.boot())));
        let owners = servers.as_ref().map(crate::writers::Writers::owners);
        let replies = Subscriber::bind(
            &bus,
            &p.reply,
            "rpc",
            Some(&p.answer.type_name),
            servers,
            endpoint,
        )?;
        Ok(Self {
            bus,
            requests,
            replies,
            private,
            answer_type: p.answer.type_name.clone(),
            owners,
        })
    }

    /// Replies passed over because their sender was not one of the servers
    /// named ([`Self::new_private_from`]).
    pub fn refused(&self) -> u64 {
        self.replies.refused()
    }

    /// The deadline includes serialization, queue retries and unrelated replies.
    pub fn call(&mut self, call_id: &str, body: &Value, limit: Duration) -> io::Result<Value> {
        self.exchange(call_id, body, None, None, limit, None)
            .map(|(body, _)| body)
    }

    /// [`Self::call`], given up as soon as `keep` is false, read every
    /// [`KEEP_EVERY`] while the answer is waited for: `Interrupted`, and the
    /// client free for its next call at once. The server is not told (a
    /// call has no connection to close); its late answer is passed over by
    /// the next call, as any reply to another call is.
    pub fn call_while(
        &mut self,
        call_id: &str,
        body: &Value,
        limit: Duration,
        keep: &dyn Fn() -> bool,
    ) -> io::Result<Value> {
        self.exchange(call_id, body, None, None, limit, Some(keep))
            .map(|(body, _)| body)
    }

    /// [`Self::call`] with `attachment`'s bytes sent beside the request as a
    /// sealed memory file (`docs/bus.md`, "Attachments"), and the reply's
    /// attachment read back, at most `most` bytes. Private calls only: a
    /// public request is seen by observers, which an attachment never
    /// reaches. A reply's attachment over `most`, unsealed or not the size it
    /// says is an error (`InvalidData`).
    pub fn call_attached(
        &mut self,
        call_id: &str,
        body: &Value,
        attachment: Option<&[u8]>,
        most: usize,
        limit: Duration,
    ) -> io::Result<Attached> {
        if !self.private {
            return Err(io::Error::new(
                E::InvalidInput,
                "an attachment goes only with a private call",
            ));
        }
        self.exchange(call_id, body, attachment, Some(most), limit, None)
    }

    fn exchange(
        &mut self,
        call_id: &str,
        body: &Value,
        attachment: Option<&[u8]>,
        most: Option<usize>,
        limit: Duration,
        keep: Option<&dyn Fn() -> bool>,
    ) -> io::Result<Attached> {
        let deadline = Instant::now().checked_add(limit).ok_or(E::InvalidInput)?;
        if call_id.is_empty() {
            return Err(E::InvalidInput.into());
        }
        let attached = attachment.map(crate::attach::sealed).transpose()?;
        let mut call = json!({"call_id":call_id,"body":body});
        if let Some(bytes) = attachment {
            call["attached"] = json!(bytes.len());
        }
        let payload = serde_json::to_vec(&call)?;
        let path = self.bus.root().join(self.requests.topic()).join("subs");
        let server = Held::open(self.bus.root(), &path)
            .and_then(|dir| {
                let server = socket()?;
                let id = dir.connect(&server, "service.sock")?;
                dir.check_service(id, self.private)?;
                // With its servers named, only a socket one of them owns: the
                // request folder is the bus group's to make, so another
                // program of the group could bind first and read what is
                // sent, attachments too.
                if let Some(owners) = &self.owners
                    && !owners
                        .iter()
                        .any(|&uid| dir.owned_by("service.sock", id, uid).unwrap_or(false))
                {
                    return Err(io::Error::new(
                        E::PermissionDenied,
                        format!(
                            "{}: its service.sock is not its server's ({})",
                            self.requests.topic(),
                            crate::writers::listed(self.replies.writers().unwrap_or(&[]))
                        ),
                    ));
                }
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
                    retry(deadline, || {
                        crate::attach::send(
                            &server,
                            bytes,
                            crate::attach::borrowed(attached.as_ref()),
                        )
                    })
                })?;
        drop(attached);
        let address = Address::from(&header);
        while Instant::now() < deadline {
            let until = match keep {
                Some(_) => deadline.min(Instant::now() + KEEP_EVERY),
                None => deadline,
            };
            let got = self.replies.reply(until)?;
            if keep.is_some_and(|keep| !keep()) {
                return Err(E::Interrupted.into());
            }
            let Some((header, payload, _, file)) = got else {
                if until < deadline {
                    continue;
                }
                break;
            };
            if header.kind != Kind::Event
                || header.enc != crate::JSON
                || header.type_name.as_deref() != Some(&self.answer_type)
            {
                continue;
            }
            let Ok(reply) = serde_json::from_slice::<Reply>(payload) else {
                continue;
            };
            if reply.to != address {
                continue;
            }
            if Instant::now() >= deadline {
                break;
            }
            if reply.ok {
                let bytes = match (most, reply.attached, file) {
                    (Some(most), Some(said), Some(file)) => Some(crate::attach::read(
                        &file,
                        usize::try_from(said).map_err(|_| E::InvalidData)?,
                        most,
                    )?),
                    (_, None, None) | (None, _, _) => None,
                    _ => {
                        return Err(io::Error::new(
                            E::InvalidData,
                            "a reply's attachment said but not sent, or sent but not said",
                        ));
                    }
                };
                return Ok((reply.body.unwrap_or(Value::Null), bytes));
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

/// The most idle callers a [`Calls`] keeps for its next calls.
pub const MOST_IDLE_CALLERS: usize = 4;

type MakeNamer = Arc<dyn Fn() -> crate::Namer + Send + Sync>;

/// Private calls to one service from any number of threads, each on a
/// caller of its own: a call takes an idle [`Client`] or makes one, and
/// gives it back after (at most [`MOST_IDLE_CALLERS`] kept). So one
/// thread's call never waits for another's, and a caller made once (its
/// reply socket, its publisher) serves every later call. Replies are taken
/// only from `servers` ([`Client::new_private_from`]). Cloning shares the
/// callers.
#[derive(Clone)]
pub struct Calls {
    bus: Bus,
    name: String,
    type_name: String,
    source: String,
    servers: &'static [Writer],
    namer: Option<MakeNamer>,
    idle: Arc<std::sync::Mutex<Vec<Client>>>,
}

impl Calls {
    /// Calls to the private service `name` of `type_name`, as `source`.
    /// Nothing is made until the first call.
    pub fn new_private_from(
        bus: &Bus,
        name: &str,
        type_name: &str,
        source: &str,
        servers: &'static [Writer],
    ) -> Self {
        Self {
            bus: bus.clone(),
            name: name.to_owned(),
            type_name: type_name.to_owned(),
            source: source.to_owned(),
            servers,
            namer: None,
            idle: Arc::default(),
        }
    }

    /// [`Self::new_private_from`], each caller's replies' sender named by
    /// a namer `namer` makes, in the kernel's place (a test's seam).
    #[cfg(any(test, feature = "test-seam"))]
    pub fn new_private_from_naming(
        bus: &Bus,
        name: &str,
        type_name: &str,
        source: &str,
        servers: &'static [Writer],
        namer: MakeNamer,
    ) -> Self {
        let mut calls = Self::new_private_from(bus, name, type_name, source, servers);
        calls.namer = Some(namer);
        calls
    }

    /// The service's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    fn client(&self) -> io::Result<Client> {
        if let Some(client) = self.idle.lock().map_or(None, |mut idle| idle.pop()) {
            return Ok(client);
        }
        let servers =
            crate::writers::Writers::new(self.servers, self.namer.as_ref().map(|make| make()));
        Client::open(
            &self.bus,
            &self.name,
            &self.type_name,
            &self.source,
            true,
            Some(servers),
        )
    }

    /// [`Client::call_attached`] on a caller of this thread's own.
    pub fn call_attached(
        &self,
        call_id: &str,
        body: &Value,
        attachment: Option<&[u8]>,
        most: usize,
        limit: Duration,
    ) -> io::Result<Attached> {
        let mut client = self.client()?;
        let answer = client.call_attached(call_id, body, attachment, most, limit);
        if let Ok(mut idle) = self.idle.lock()
            && idle.len() < MOST_IDLE_CALLERS
        {
            idle.push(client);
        }
        answer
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
    /// The size the request said its attachment is, and the memory file
    /// that came with it ([`Request::attachment`]).
    attached: (Option<u64>, Option<OwnedFd>),
    token: Arc<()>,
}

impl Request {
    /// The bytes of the request's attachment, at most `most`: none if it
    /// said none and none came; an error (`InvalidData`) if one was said
    /// and none came or the other way round, or it is over `most`, unsealed
    /// or not the size it says. Taken once: a second call gives none.
    pub fn attachment(&mut self, most: usize) -> io::Result<Option<Vec<u8>>> {
        match (self.attached.0.take(), self.attached.1.take()) {
            (None, None) => Ok(None),
            (Some(said), Some(file)) => crate::attach::read(
                &file,
                usize::try_from(said).map_err(|_| E::InvalidData)?,
                most,
            )
            .map(Some),
            _ => Err(io::Error::new(
                E::InvalidData,
                "an attachment said but not sent, or sent but not said",
            )),
        }
    }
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

/// Whether a private service on this build takes, for want of a kernel that
/// names its callers, the caller its reply socket names, when it lists
/// `Writer::same_user`: on a developer's machine off Linux alone, never on
/// Linux (a test build fails to compile if it ever is).
pub const GUESSES_SAME_USER_CALLERS: bool = cfg!(not(target_os = "linux"));

/// A private caller with no kernel to name it (off Linux: a test's, or a
/// developer's own process): the pid its reply socket's name gives for
/// `boot`, if exactly one does. Of the server's bus and replies alone, so a
/// request being read is not borrowed.
#[cfg(any(test, feature = "test-seam", not(target_os = "linux")))]
fn reply_pid(bus: &Bus, replies: &Publisher, boot: &str) -> Option<u32> {
    let subs = bus.root().join(replies.topic()).join("subs");
    let suffix = format!(".{boot}.sock");
    let mut pids = std::fs::read_dir(subs).ok()?.filter_map(|entry| {
        let name = entry.ok()?.file_name().into_string().ok()?;
        name.strip_prefix("rpc.")?
            .strip_suffix(&suffix)?
            .parse::<u32>()
            .ok()
    });
    let pid = pids.next()?;
    pids.next().is_none().then_some(pid)
}

/// Whether a service's callers include its own user's processes
/// (`Writer::same_user`).
#[cfg(not(target_os = "linux"))]
fn takes_same_user(allowed: &[(&'static str, Option<u32>)]) -> bool {
    allowed
        .iter()
        .any(|(unit, _)| *unit == crate::writers::SAME_USER)
}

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

/// Root by hand ([`Writer::by_hand`]), as the kernel names the caller; a
/// test's named caller, when the test says so.
fn by_hand(caller: &Caller) -> bool {
    #[cfg(any(test, feature = "test-seam"))]
    if caller.unit.as_deref() == Some(TEST_BY_HAND) {
        return caller.uid == 0;
    }
    caller::in_login_session(caller)
}

/// The unit a test names its caller to stand for root by hand
/// (`bind_for_test`): a cgroup can't be faked.
#[cfg(any(test, feature = "test-seam"))]
pub const TEST_BY_HAND: &str = "test-login-session";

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
            .map(|w| {
                if w.unit == crate::writers::SAME_USER {
                    (w.unit, Some(rustix::process::geteuid().as_raw()))
                } else {
                    (w.unit, crate::writers::uid_of(w.user))
                }
            })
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
        let Some((header, payload, kernel, file)) = self.requests.request(wait)? else {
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
            self.fixture.as_ref()?;
            // Off Linux no kernel names the caller: a test's caller in
            // another process is found by its reply socket's name, which
            // carries its pid beside the request's boot.
            let pid =
                reply_pid(&self.bus, &self.replies, &header.boot).unwrap_or_else(std::process::id);
            Some((pid, rustix::process::geteuid().as_raw()))
        });
        #[cfg(any(test, feature = "test-seam"))]
        let kernel = self.fixture.clone().or(kernel);
        // Off Linux no kernel names a caller. On a developer's machine alone
        // (the simulator on a Mac, docs/bus.md "On a developer's machine"), a
        // private service that takes its own user's processes
        // (`Writer::same_user`) takes the caller its reply socket names: the
        // one socket for the request's boot, which must be this user's
        // (checked below, as for any private caller). Never built for Linux,
        // where the kernel names every caller and every product runs
        // ([`GUESSES_SAME_USER_CALLERS`]).
        #[cfg(not(target_os = "linux"))]
        let (identity, kernel) = match kernel {
            None if self.done.is_some() && takes_same_user(&self.allowed) => {
                match reply_pid(&self.bus, &self.replies, &header.boot) {
                    Some(pid) => {
                        let uid = rustix::process::geteuid().as_raw();
                        (
                            Some((pid, uid)),
                            Some(Caller {
                                pid,
                                uid,
                                unit: None,
                            }),
                        )
                    }
                    None => (identity, None),
                }
            }
            kernel => (identity, kernel),
        };
        let allowed = self.allowed.iter().any(|(unit, uid)| {
            if *unit == crate::writers::BY_HAND {
                kernel.as_ref().is_some_and(by_hand)
            } else if *unit == crate::writers::SAME_USER {
                kernel
                    .as_ref()
                    .is_some_and(|caller| Some(caller.uid) == *uid)
            } else {
                caller::is_unit_as(kernel.as_ref(), *uid, unit)
            }
        });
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
            self.send(dest, &Err("not allowed".into()), None)?;
            return Ok(None);
        };
        let Ok(Call {
            call_id,
            body,
            attached,
        }) = serde_json::from_slice(payload)
        else {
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
            // Root by hand has no unit; no unit is named so.
            unit: caller
                .unit
                .clone()
                .unwrap_or_else(|| crate::writers::BY_HAND.to_owned()),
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
            self.send(dest, &answer.clone(), None)?;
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
            self.send(dest, &Err("busy".into()), None)?;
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
            attached: (attached, file),
            token,
        }))
    }

    /// Invalidate outstanding handles as well as saved replies. Use on a
    /// read service when access changes, e.g. after forgetting a memory.
    pub fn clear_replies(&mut self) {
        self.kept.clear();
        self.pending.clear();
    }

    /// Drop the saved replies alone: no retry is answered from them, and the
    /// requests kept for a later reply stay valid. For a read service that
    /// answers some calls later (a wait for a change), whose answers a retry
    /// must never repeat once access may have changed.
    pub fn forget_kept(&mut self) {
        self.kept.clear();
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
        self.reply_attached(request, result, None)
    }

    /// [`Self::reply`], an answer's `attachment` sent beside it as a sealed
    /// memory file (`docs/bus.md`, "Attachments"); a refusal carries none.
    /// A private server's only: a public reply is published to every
    /// subscriber. An attachment is never kept for a retry: a retry of the
    /// same call is told `attachment not kept`, never given the body without
    /// its bytes, and the work is never done twice.
    pub fn reply_attached(
        &mut self,
        request: Request,
        result: Outcome,
        attachment: Option<&[u8]>,
    ) -> io::Result<()> {
        let attachment = attachment.filter(|_| result.is_ok());
        if attachment.is_some() && self.done.is_none() {
            return Err(io::Error::new(
                E::InvalidInput,
                "an attachment goes only with a private reply",
            ));
        }
        let file = attachment.map(crate::attach::sealed).transpose()?;
        let attached = attachment.map(<[u8]>::len).zip(file.as_ref());
        let token = Arc::downgrade(&request.token);
        let index = self
            .pending
            .iter()
            .position(|p| p.token.ptr_eq(&token))
            .ok_or(E::InvalidInput)?;
        let pending = self.pending.swap_remove(index);
        let mut failure = None;
        for dest in pending.destinations {
            if let Err(e) = self.send(dest, &result, attached) {
                failure = Some(e);
            }
        }
        if failure
            .as_ref()
            .is_some_and(|e| e.kind() == E::InvalidInput)
        {
            self.keep(pending.key, Err("reply too large".into()));
        } else if attached.is_some() {
            self.keep(pending.key, Err("attachment not kept".into()));
        } else {
            self.keep(pending.key, result);
        }
        failure.map_or(Ok(()), Err)
    }

    fn send(
        &mut self,
        dest: Destination,
        result: &Outcome,
        attached: Option<(usize, &OwnedFd)>,
    ) -> io::Result<()> {
        let at = self.bus.now().monotonic_us;
        let reply = Reply {
            to: dest.to,
            ok: result.is_ok(),
            body: result.as_ref().ok().cloned(),
            error: result.as_ref().err().cloned(),
            attached: attached.map(|(bytes, _)| bytes as u64),
        };
        if let Some(done) = &mut self.done {
            let payload = serde_json::to_vec(&reply)?;
            let target = dest.socket.ok_or(E::PermissionDenied)?;
            let file = attached.map(|(_, file)| file.as_fd());
            let sent = self.replies.directed(at, &payload, false, |bytes| {
                crate::attach::send(&target, bytes, file).map(|_| ())
            });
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
