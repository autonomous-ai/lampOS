//! The sending side: each message goes once to every subscriber's socket,
//! and the publisher never waits for any of them.
//!
//! A subscriber is somebody else's process. It may be slow, stopped in a
//! debugger or dead, and the publisher is the microphone or the servo loop,
//! which must not notice. So every send is non-blocking and has three ends:
//! taken, dropped because that subscriber's queue is full, or refused
//! because nobody holds the socket any more, in which case its file is
//! removed.
//!
//! Each subscriber gets a sending socket of its own. Linux charges a queued
//! datagram to the socket that sent it until the receiver reads it
//! (`unix(7)`, `SO_SNDBUF`), so with one sending socket for all, a single
//! subscriber that stopped reading would use the whole allowance up and
//! every send to the others would fail with it.
//!
//! A publisher also shows that it is there: an entry in the topic's `pubs/`
//! from its first message, or from the start if it declared the topic, given
//! a new time at most once a second while it publishes (`live.rs`). That is
//! one file touched a second and nothing a subscriber could hold up.
//!
//! A subscriber whose queue is full loses messages without a sound to
//! itself, so the publisher says it: a line on standard error at the first
//! drop, then at most one a minute for that subscriber, with the count since
//! its last line and never a payload. The entry in `pubs/` carries each
//! subscriber's total since the publisher began, rewritten only at a refresh
//! after a drop, for `pai-bus drops` (`Bus::drops`) to read.
use crate::{
    Bus, FILE_MODE,
    declare::{self, Declaration},
    live, name, wire,
};
use serde::Serialize;
#[cfg(test)]
use std::fs;
use std::{
    io::{self, Write},
    os::unix::net::UnixDatagram,
    path::PathBuf,
    process,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// The longest a publisher goes between two refreshes of its entry while it
/// publishes, whatever the lease: a third of the lease if that is less.
const SHOW_EVERY: Duration = Duration::from_secs(1);

/// A subscriber's drops are said at most this often.
const SAY_DROPS_EVERY: Duration = Duration::from_secs(60);

/// The most subscribers one publisher sends to on a topic. A subscriber
/// that binds socket after socket would otherwise cost every publisher a
/// descriptor and a send for each.
pub const MOST_SUBSCRIBERS: usize = 64;

/// The kept value's file in the topic's folder.
const LATEST: &str = "latest";

/// `EMSGSIZE`, which has no stable `ErrorKind`.
const MESSAGE_TOO_LONG: i32 = if cfg!(target_os = "linux") { 90 } else { 40 };

/// What became of one message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Published {
    /// Subscribers whose queue took it.
    pub delivered: usize,
    /// Subscribers who did not get it: their queue was full, or the send
    /// failed in some other way that is theirs and not the publisher's.
    pub dropped: usize,
    /// Subscribers found gone on this send, and forgotten.
    pub removed: usize,
}

/// What a publisher has done since it was made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Messages accepted, whether or not anyone was there to take them.
    pub published: u64,
    /// Sends taken, over all subscribers.
    pub delivered: u64,
    /// Sends not taken, over all subscribers.
    pub dropped: u64,
}

/// The same for one subscriber, while the publisher knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscriberTotals {
    /// The subscriber's socket without `.sock`: its name, process and count.
    pub socket: String,
    pub delivered: u64,
    pub dropped: u64,
}

struct Link {
    name: String,
    /// The subscriber's socket's identity when it was connected, so it is
    /// removed only while its name is still that socket.
    id: (u64, u64),
    /// Connected to the subscriber's socket through `subs/`'s handle
    /// ([`crate::files::Held::connect`]): every datagram goes to that socket,
    /// never to whatever its name holds later.
    socket: UnixDatagram,
    delivered: u64,
    dropped: u64,
    guarded_dead: bool,
    /// When this subscriber's drops were last said, and its count then.
    said_at: Option<Instant>,
    dropped_said: u64,
}

enum Sent {
    Delivered,
    Dropped,
    Dead,
    TooLong,
}

/// Whether a send to a link's connected socket says nobody holds it any more:
/// refused on Linux; on macOS reset, then no destination.
pub(crate) fn gone(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ConnectionRefused
            | io::ErrorKind::NotFound
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::NotConnected
    ) || error.raw_os_error() == Some(rustix::io::Errno::DESTADDRREQ.raw_os_error())
}

impl Link {
    fn send(&self, datagram: &[u8]) -> Sent {
        loop {
            let error = match self.socket.send(datagram) {
                Ok(_) => return Sent::Delivered,
                Err(error) => error,
            };
            return match error.kind() {
                io::ErrorKind::Interrupted => continue,
                // Nobody holds the socket, or its file has gone.
                _ if gone(&error) => Sent::Dead,
                _ if error.raw_os_error() == Some(MESSAGE_TOO_LONG) => Sent::TooLong,
                // A full queue is `WouldBlock` on Linux and `ENOBUFS` on
                // macOS. Whatever else it is, it is not ours to wait for.
                _ => Sent::Dropped,
            };
        }
    }
}

/// Sensitive events use separate, bounded storage, never Publisher.datagram.
/// Clearing is best effort in ordinary process memory, not a hard retention
/// deadline and not revocation of bytes copied by the kernel or a receiver.
struct SensitiveDatagram {
    bytes: Box<[u8]>,
    len: usize,
    #[cfg(test)]
    scrubbed: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl SensitiveDatagram {
    fn new() -> Self {
        Self {
            bytes: vec![0; wire::MOST_BYTES].into_boxed_slice(),
            len: 0,
            #[cfg(test)]
            scrubbed: None,
        }
    }

    fn encode(&mut self, header: &wire::Header, payload: &[u8]) -> io::Result<()> {
        let mut output = io::Cursor::new(self.bytes.as_mut());
        serde_json::to_writer(&mut output, header)?;
        output.write_all(b"\n")?;
        output.write_all(payload)?;
        self.len = output.position() as usize;
        Ok(())
    }

    fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    fn scrub(&mut self) {
        // Clear the whole allocation, including partially encoded errors.
        self.bytes.fill(0);
        std::hint::black_box(self.bytes.as_mut());
        self.len = 0;
    }
}

impl Drop for SensitiveDatagram {
    fn drop(&mut self) {
        self.scrub();
        #[cfg(test)]
        if let Some(observed) = &self.scrubbed {
            observed.store(self.bytes.iter().all(|byte| *byte == 0), Ordering::SeqCst);
        }
    }
}

fn authority_lost() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "sensitive event authority revoked",
    )
}

/// At most two syscall attempts per destination, each with a fresh check.
/// An arbitrary callback can itself block: callers must provide a pure,
/// bounded check. A syscall/preemption after the check is not revocable.
fn guarded_attempt(
    authorized: &mut impl FnMut() -> bool,
    mut send: impl FnMut() -> io::Result<usize>,
) -> io::Result<Sent> {
    for _ in 0..2 {
        if !authorized() {
            return Err(authority_lost());
        }
        match send() {
            Ok(_) => return Ok(Sent::Delivered),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Ok(match error.kind() {
                    io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound => Sent::Dead,
                    _ if error.raw_os_error() == Some(MESSAGE_TOO_LONG) => Sent::TooLong,
                    _ => Sent::Dropped,
                });
            }
        }
    }
    Ok(Sent::Dropped)
}

/// Shared by the real nonblocking sockets and deterministic adversarial tests.
fn guarded_fanout(
    destinations: usize,
    authorized: &mut impl FnMut() -> bool,
    mut send: impl FnMut(usize) -> io::Result<usize>,
) -> (Published, Option<io::Error>) {
    let mut outcome = Published::default();
    for index in 0..destinations {
        let sent = match guarded_attempt(authorized, || send(index)) {
            Ok(sent) => sent,
            Err(error) => return (outcome, Some(error)),
        };
        match sent {
            Sent::Delivered => outcome.delivered += 1,
            Sent::Dropped => outcome.dropped += 1,
            Sent::Dead => outcome.removed += 1,
            Sent::TooLong => {
                return (
                    outcome,
                    Some(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "sensitive event exceeds socket datagram limit",
                    )),
                );
            }
        }
    }
    (outcome, None)
}

pub struct Publisher {
    header: wire::Header,
    seq: u64,
    directory: PathBuf,
    writing: PathBuf,
    /// The name of `writing` in the topic's folder.
    writing_name: String,
    /// The bus's root: every file this publisher writes is reached from it
    /// through each folder's handle (`files`).
    root: PathBuf,
    /// The topic's folder, held by its handle once found, for a topic whose
    /// value is kept: each value is written and renamed into `latest`
    /// through it, so a publish opens no folder (each folder from the root
    /// had been opened twice for every message). It is let go, and looked
    /// for again by its name from the root, when a value can't be made in it
    /// because it was removed (the bus emptied), and at every fresh look at
    /// `subs/` (`scan`): another folder found at its name is held in its
    /// place, and none, or something that is no folder, lets it go. So a
    /// link put at its name is never gone through.
    folder: Option<crate::files::Held>,
    /// `subs/`, held by its handle once found: each subscriber is sent to,
    /// tried and removed through it, so a folder put in its place later is
    /// never gone through. Taken again, and every link dropped, only when a
    /// fresh look finds another folder there (the bus emptied and made
    /// again).
    subs_held: Option<crate::files::Held>,
    directory_mode: u32,
    rescan_every: Duration,
    scanned: Option<Instant>,
    links: Vec<Link>,
    /// Files nobody was bound to that looks removed since the last publish
    /// said them, as `Published::removed`.
    cleared: usize,
    datagram: Vec<u8>,
    totals: Totals,
    /// The first thing that went wrong with the root during this publish.
    trouble: Option<io::Error>,
    /// The last publish ended in such trouble, and it has been said.
    failing: bool,
    /// What this publisher declared the topic to be, if it did.
    declaration: Option<Declaration>,
    pubs: PathBuf,
    /// Where this publisher shows that it is alive.
    entry: PathBuf,
    show_every: Duration,
    /// When the entry was last given a new time, or that was last tried.
    shown: Option<Instant>,
    /// The entry has been there, so there may be one to remove at the end.
    listed: bool,
    /// The last try to show it failed.
    unlisted: bool,
    /// Pure cadence reads; the caller owns any fixture-time advancement.
    cadence_now: Box<dyn Fn() -> Instant + Send + Sync>,
    /// The bus's clocks: the wall clock for `at_unix_ms`, and the boot a
    /// monotonic stamp names.
    clocks: crate::clock::Clocks,
    /// Where a line about a subscriber's drops goes: standard error.
    say_drop: Box<dyn Fn(&str) + Send + Sync>,
    /// A subscriber has drops that no line has said yet.
    drops_unsaid: bool,
    /// The total dropped that the entry says.
    drops_shown: u64,
    /// Where the entry is written before it is put in place.
    entry_writing: PathBuf,
}

/// Sixteen hex characters no other publisher instance is likely to have:
/// the process, the time and a count, stirred. Not a secret.
pub(crate) fn boot() -> String {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos() as u64);
    let mut stirred = nanos
        ^ u64::from(process::id()).rotate_left(40)
        ^ MADE
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    stirred = (stirred ^ (stirred >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    stirred = (stirred ^ (stirred >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    format!("{:016x}", stirred ^ (stirred >> 31))
}

impl Publisher {
    pub(crate) fn new(bus: &Bus, topic: &str, kind: wire::Kind, source: &str) -> io::Result<Self> {
        Self::new_with_cadence_clock(bus, topic, kind, source, Instant::now)
    }

    pub(crate) fn new_with_cadence_clock(
        bus: &Bus,
        topic: &str,
        kind: wire::Kind,
        source: &str,
        now: impl Fn() -> Instant + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let topic = crate::compat::native(topic);
        name::topic(topic)?;
        name::source(source)?;
        let directory = bus.root.join(topic);
        let boot = boot();
        let pubs = directory.join("pubs");
        // No topic's directory begins with a dot, and no two publishers
        // have one `boot`.
        let writing_name = format!(".latest.{boot}.new");
        Ok(Self {
            writing: directory.join(&writing_name),
            writing_name,
            root: bus.root.clone(),
            folder: None,
            subs_held: None,
            entry: live::entry(&pubs, source, &boot),
            entry_writing: live::writing(&pubs, source, &boot),
            pubs,
            directory,
            header: wire::Header {
                topic: topic.into(),
                kind,
                enc: String::new(),
                type_name: None,
                source: source.into(),
                boot,
                seq: 0,
                at_us: 0,
                at_unix_ms: 0,
                expires_ms: None,
                clock: None,
            },
            seq: 0,
            directory_mode: bus.directory_mode,
            rescan_every: bus.rescan_every,
            scanned: None,
            links: Vec::new(),
            cleared: 0,
            datagram: Vec::new(),
            totals: Totals::default(),
            trouble: None,
            failing: false,
            declaration: None,
            show_every: SHOW_EVERY.min(bus.lease / 3),
            shown: None,
            listed: false,
            unlisted: false,
            cadence_now: Box::new(now),
            clocks: bus.clocks.clone(),
            say_drop: Box::new(|line| eprintln!("{line}")),
            drops_unsaid: false,
            drops_shown: 0,
        })
    }

    /// A publisher that says what its topic carries. The declaration is
    /// written and the publisher listed before this returns, so a topic can
    /// be seen to have a source that has not spoken yet. It fails if the
    /// topic is already declared as another type or kind, and, unlike a
    /// publisher that declares nothing, if the root cannot be used.
    pub(crate) fn declared(
        bus: &Bus,
        topic: &str,
        declaration: &Declaration,
        source: &str,
    ) -> io::Result<Self> {
        Self::declared_with_cadence_clock(bus, topic, declaration, source, Instant::now)
    }

    pub(crate) fn declared_with_cadence_clock(
        bus: &Bus,
        topic: &str,
        declaration: &Declaration,
        source: &str,
        now: impl Fn() -> Instant + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let mut normalized = declaration.clone();
        crate::compat::normalize(&mut normalized.type_name);
        let declaration = &normalized;
        declaration.check()?;
        let mut publisher =
            Self::new_with_cadence_clock(bus, topic, declaration.kind, source, now)?;
        let place = publisher.directory.display().to_string();
        let named = |error: io::Error| match error.kind() {
            // A disagreement names the topic itself.
            io::ErrorKind::InvalidData => error,
            kind => io::Error::new(kind, format!("bus topic {place}: {error}")),
        };
        declare::write(
            &bus.root,
            &publisher.directory,
            topic,
            declaration,
            &publisher.header.boot,
            bus.directory_mode,
        )
        .map_err(named)?;
        publisher.header.type_name = Some(crate::compat::header_type(
            &bus.root,
            &declaration.type_name,
        ));
        publisher.header.expires_ms = declaration.lifespan_ms;
        publisher.declaration = Some(declaration.clone());
        publisher.show((publisher.cadence_now)()).map_err(named)?;
        Ok(publisher)
    }

    pub fn topic(&self) -> &str {
        &self.header.topic
    }

    /// What this publisher declared the topic to be, if it declared it.
    pub fn declaration(&self) -> Option<&Declaration> {
        self.declaration.as_ref()
    }

    pub fn kind(&self) -> wire::Kind {
        self.header.kind
    }

    /// What marks this instance in every header it sends.
    pub fn boot(&self) -> &str {
        &self.header.boot
    }

    /// Say with every message from now on how long it stays meaningful, or
    /// with `None` say nothing. A publisher that declared a lifespan starts
    /// with that one. A subscriber's `recv` passes over a message that
    /// arrives later than this.
    pub fn expires_after(&mut self, lasting: Option<Duration>) {
        self.header.expires_ms = lasting.map(|lasting| lasting.as_millis() as u64);
    }

    /// Say that every `at_us` this publisher is given from now on is the
    /// kernel's CLOCK_MONOTONIC ([`crate::monotonic_us`], as
    /// `pai_ipc::monotonic_us` reads it), by stamping each header's `clock`
    /// with this boot's id. A subscriber of the same boot then judges the
    /// message's age and silence by `at_us`, which a time server setting the
    /// wall clock does not move. Only the caller knows what its `at_us` is,
    /// so nothing is stamped unless it says so. Returns whether it is
    /// stamped: not where the bus knows no boot id (macOS), and then the
    /// wall clock judges as before.
    pub fn stamp_monotonic_clock(&mut self) -> bool {
        self.header.clock = self.clocks.boot_id().map(str::to_owned);
        self.header.clock.is_some()
    }

    /// Show that this publisher is alive though it has nothing to publish.
    /// Publishing does the same, so only a publisher of a topic that can be
    /// silent for longer than the lease needs it: without it, its
    /// subscribers are told after a lease of silence that the source has
    /// gone. Costs nothing when the entry was refreshed a moment ago.
    pub fn alive(&mut self) -> io::Result<()> {
        let now = (self.cadence_now)();
        if !self.unlisted && !self.due(now) {
            return Ok(());
        }
        self.show(now).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("bus topic {}: {error}", self.directory.display()),
            )
        })
    }

    /// Whether the entry is old enough to be given a new time.
    fn due(&self, now: Instant) -> bool {
        self.shown
            .is_none_or(|at| now.saturating_duration_since(at) >= self.show_every)
    }

    /// Give the entry a new time, creating it and `pubs/` if need be.
    fn show(&mut self, now: Instant) -> io::Result<()> {
        self.shown = Some(now);
        let dropped = self.totals.dropped;
        let done = match self.refresh(dropped) {
            // The first publisher of the topic.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                crate::make_directory(&self.root, &self.pubs, self.directory_mode)
                    .and_then(|()| self.refresh(dropped))
            }
            done => done,
        };
        self.unlisted = done.is_err();
        self.listed |= done.is_ok();
        if done.is_ok() {
            self.drops_shown = dropped;
        }
        done
    }

    /// Give the entry a new time: by touching it, or, when something was
    /// dropped since it last said, by writing each subscriber's total in it.
    /// A publisher that never drops keeps an empty entry.
    fn refresh(&self, dropped: u64) -> io::Result<()> {
        if dropped == self.drops_shown {
            return live::touch(&self.root, &self.entry);
        }
        let mut said = String::new();
        for link in self.links.iter().filter(|link| link.dropped > 0) {
            said.push_str(&format!(
                "{} {}\n",
                link.name.trim_end_matches(".sock"),
                link.dropped
            ));
        }
        live::write(
            &self.root,
            &self.entry,
            &self.entry_writing,
            said.as_bytes(),
        )
    }

    /// Say each subscriber that dropped since its last line, unless that
    /// line is less than a minute old: then it waits for a later publish.
    fn say_drops(&mut self, now: Instant) {
        let mut unsaid = false;
        for link in &mut self.links {
            if link.dropped == link.dropped_said {
                continue;
            }
            if link
                .said_at
                .is_some_and(|at| now.saturating_duration_since(at) < SAY_DROPS_EVERY)
            {
                unsaid = true;
                continue;
            }
            (self.say_drop)(&format!(
                "pai-bus: drops topic={} publisher={} subscriber={} dropped={} total={} \
                 (dropped since this subscriber's last line; at most one line a minute)",
                self.header.topic,
                self.header.source,
                link.name.trim_end_matches(".sock"),
                link.dropped - link.dropped_said,
                link.dropped
            ));
            link.said_at = Some(now);
            link.dropped_said = link.dropped;
        }
        self.drops_unsaid = unsaid;
    }

    pub fn totals(&self) -> Totals {
        self.totals
    }

    /// Whether the topic's folder is held by its handle (`folder`).
    #[cfg(test)]
    pub(crate) fn holds_folder(&self) -> bool {
        self.folder.is_some()
    }

    /// The subscribers this publisher knows of, and how each has fared: the
    /// one that drops is the one that is slow.
    pub fn subscribers(&self) -> Vec<SubscriberTotals> {
        self.links
            .iter()
            .map(|link| SubscriberTotals {
                socket: link.name.trim_end_matches(".sock").into(),
                delivered: link.delivered,
                dropped: link.dropped,
            })
            .collect()
    }

    /// Publish `value` as JSON. `at_us` is the caller's monotonic clock.
    pub fn publish_json<T: Serialize + ?Sized>(
        &mut self,
        at_us: u64,
        value: &T,
    ) -> io::Result<Published> {
        self.publish(at_us, wire::JSON, |datagram| {
            serde_json::to_writer(datagram, value).map_err(io::Error::from)
        })
    }

    /// Publish bytes that are read the way `enc` says. With `json` the
    /// caller answers for their being JSON; with `none` there are none.
    pub fn publish_bytes(&mut self, at_us: u64, enc: &str, bytes: &[u8]) -> io::Result<Published> {
        if enc == wire::NONE && !bytes.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a message with enc none has no payload",
            ));
        }
        self.publish(at_us, enc, |datagram| {
            datagram.extend_from_slice(bytes);
            Ok(())
        })
    }

    /// Discover subscribers and refresh presence for guarded event publication.
    /// This can perform blocking filesystem work. Call it before obtaining a
    /// sensitive payload; it grants no authority and handles no payload bytes.
    /// Guarded publication itself never scans or writes presence/latest files.
    pub fn prepare_guarded_event(&mut self) -> io::Result<()> {
        if self.header.kind != wire::Kind::Event {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "guarded publication requires an event topic",
            ));
        }
        self.trouble = None;
        if let Some(held) = self.subs_held.as_ref() {
            for link in &self.links {
                if link.guarded_dead {
                    let _ = held.remove_socket(&link.name, link.id);
                }
            }
        }
        self.links.retain(|link| !link.guarded_dead);
        let now = (self.cadence_now)();
        // Drops of guarded sends are said here, never while sending.
        if self.drops_unsaid {
            self.say_drops(now);
        }
        if self
            .scanned
            .is_none_or(|last| now.saturating_duration_since(last) >= self.rescan_every)
        {
            self.scan(now);
        }
        // A guarded send says only what it sent itself.
        self.cleared = 0;
        if self.due(now) || self.unlisted {
            self.show(now)?;
        }
        self.trouble.take().map_or(Ok(()), Err)
    }

    /// Publish sensitive bytes to the event subscribers already discovered.
    /// Call `prepare_guarded_event` separately, before borrowing the payload.
    /// `authorized` must be a pure bounded check of the original permit and
    /// current revocation fence, not a renewed lease. It is checked before and
    /// after encoding and immediately before each send and bounded retry.
    ///
    /// PermissionDenied may follow partial delivery; totals include sends that
    /// already succeeded. No filesystem work occurs after encoding, no latest
    /// value is written, and encoded bytes never enter the reusable datagram.
    /// Temporary encoded storage is scrubbed on return or unwinding. This is
    /// not hard-deadline erasure: thread suspension, syscall/kernel buffering,
    /// receiver copies and the caller's original buffer are outside this API.
    pub fn publish_bytes_guarded(
        &mut self,
        at_us: u64,
        enc: &str,
        bytes: &[u8],
        mut authorized: impl FnMut() -> bool,
    ) -> io::Result<Published> {
        if self.header.kind != wire::Kind::Event {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "guarded publication requires an event topic",
            ));
        }
        name::encoding(enc)?;
        if bytes.len() > wire::MOST_BYTES || enc == wire::NONE && !bytes.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid sensitive event payload length or encoding",
            ));
        }
        if !authorized() {
            return Err(authority_lost());
        }
        let sequence = self
            .seq
            .checked_add(1)
            .ok_or_else(|| io::Error::other("publisher sequence exhausted"))?;
        let mut header = self.header.clone();
        header.enc = enc.into();
        header.seq = sequence;
        header.at_us = at_us;
        header.at_unix_ms = self.clocks.wall_ms();
        let mut datagram = SensitiveDatagram::new();
        datagram.encode(&header, bytes)?;
        if !authorized() {
            return Err(authority_lost());
        }
        // Accepted before fanout: a later revocation must never reuse a
        // sequence already observed by an earlier destination.
        self.seq = sequence;
        self.totals.published += 1;
        let mut destinations = [0usize; MOST_SUBSCRIBERS];
        let mut count = 0;
        for (index, link) in self.links.iter().enumerate() {
            if !link.guarded_dead {
                destinations[count] = index;
                count += 1;
            }
        }
        let mut attempts = [0u8; MOST_SUBSCRIBERS];
        let (outcome, error) = guarded_fanout(count, &mut authorized, |destination| {
            let index = destinations[destination];
            attempts[index] += 1;
            let link = &mut self.links[index];
            let result = link.socket.send(datagram.as_bytes());
            match &result {
                Ok(_) => link.delivered += 1,
                Err(error) if gone(error) => link.guarded_dead = true,
                Err(error)
                    if error.kind() != io::ErrorKind::Interrupted || attempts[index] == 2 =>
                {
                    link.dropped += 1
                }
                _ => {}
            }
            result
        });
        self.totals.delivered += outcome.delivered as u64;
        self.totals.dropped += outcome.dropped as u64;
        self.drops_unsaid |= outcome.dropped > 0;
        match error {
            Some(error) => Err(error),
            None => Ok(outcome),
        }
    }

    fn publish(
        &mut self,
        at_us: u64,
        enc: &str,
        payload: impl FnOnce(&mut Vec<u8>) -> io::Result<()>,
    ) -> io::Result<Published> {
        name::encoding(enc)?;
        self.header.enc.clear();
        self.header.enc.push_str(enc);
        // The count moves on only once the message has been accepted: a
        // refused one must not look like a lost one.
        self.header.seq = self.seq + 1;
        self.header.at_us = at_us;
        self.header.at_unix_ms = self.clocks.wall_ms();
        let mut datagram = std::mem::take(&mut self.datagram);
        datagram.clear();
        let done = serde_json::to_writer(&mut datagram, &self.header)
            .map_err(io::Error::from)
            .and_then(|()| {
                datagram.push(b'\n');
                payload(&mut datagram)
            })
            .and_then(|()| self.deliver(&datagram, false));
        self.datagram = datagram;
        done
    }

    /// Send one event directly. Only ordinary requests also get a copy
    /// for observers, after the server has actually accepted the datagram.
    pub(crate) fn directed(
        &mut self,
        at_us: u64,
        payload: &[u8],
        observe: bool,
        send: impl FnOnce(&[u8]) -> io::Result<()>,
    ) -> io::Result<wire::Header> {
        let mut header = self.header.clone();
        header.seq = self.seq + 1;
        header.at_us = at_us;
        header.at_unix_ms = self.clocks.wall_ms();
        header.enc = wire::JSON.into();
        let mut datagram = SensitiveDatagram::new();
        datagram.encode(&header, payload).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "service message too large")
        })?;
        send(datagram.as_bytes())?;
        if observe {
            // A failed observer cannot turn an accepted call into a failed send.
            let _ = self.deliver(datagram.as_bytes(), true);
        } else {
            self.seq = header.seq;
            let _ = self.alive();
        }
        Ok(header)
    }

    fn deliver(&mut self, datagram: &[u8], observers: bool) -> io::Result<Published> {
        if datagram.len() > wire::MOST_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "a message of {} bytes with its header is over the bus's {}: \
                     send media in smaller pieces, or keep it in a file and publish where",
                    datagram.len(),
                    wire::MOST_BYTES
                ),
            ));
        }
        self.trouble = None;
        let now = (self.cadence_now)();
        let looked = self
            .scanned
            .is_none_or(|at| now.saturating_duration_since(at) >= self.rescan_every);
        if looked {
            self.scan(now);
        }
        // Once a second, and after a failure with every look at the root, so
        // that a root which stays unusable is said once like any other
        // trouble with it.
        if (self.due(now) || (self.unlisted && looked))
            && let Err(error) = self.show(now)
        {
            self.trouble.get_or_insert(error);
        }
        let mut outcome = Published::default();
        self.send(datagram, 0, &mut outcome, observers)?;
        if outcome.removed > 0 {
            // Whatever replaced the dead one may already be there, and
            // should not wait for the next look to hear this message.
            let found = self.scan(now);
            self.send(datagram, self.links.len() - found, &mut outcome, observers)?;
        }
        outcome.removed += std::mem::take(&mut self.cleared);
        self.seq += 1;
        self.totals.published += 1;
        self.totals.delivered += outcome.delivered as u64;
        self.totals.dropped += outcome.dropped as u64;
        self.drops_unsaid |= outcome.dropped > 0;
        if self.drops_unsaid {
            self.say_drops(now);
        }
        if self.header.kind == wire::Kind::Latest
            && let Err(error) = self.keep(datagram)
        {
            self.trouble.get_or_insert(error);
        }
        // A root that cannot be used is said once, not with every one of
        // fifty messages a second, and again only after a look at it found
        // nothing wrong.
        match self.trouble.take() {
            None => {
                self.failing &= !looked;
                Ok(outcome)
            }
            Some(error) if !self.failing => {
                self.failing = true;
                Err(io::Error::new(
                    error.kind(),
                    format!("bus topic {}: {error}", self.directory.display()),
                ))
            }
            Some(_) => Ok(outcome),
        }
    }

    /// Read `subs/` again: forget whoever's socket file has gone, remove
    /// the files nobody is bound to, and give each live newcomer a socket
    /// to be sent on. Says how many are new; they are the last ones in
    /// `links`.
    fn scan(&mut self, now: Instant) -> usize {
        self.scanned = Some(now);
        let mut present = Vec::new();
        // `subs/` through its handle, from the root one folder at a time:
        // the topic's folder looked at afresh, and `subs/` in it.
        let subs = match crate::files::Held::open(&self.root, &self.directory) {
            Ok(folder) => {
                let subs = folder.below("subs");
                // Held from now on, in place of the one before, where the
                // topic's value is kept (`replace`).
                self.folder = (self.header.kind == wire::Kind::Latest).then_some(folder);
                subs
            }
            Err(error) => {
                // Gone, or no folder now: the one held before is let go.
                self.folder = None;
                Err(error)
            }
        };
        match subs {
            Ok(found) => {
                if !self
                    .subs_held
                    .as_ref()
                    .is_some_and(|held| held.same(&found))
                {
                    // Another folder: every link was into the one before.
                    self.links.clear();
                    self.subs_held = Some(found);
                }
                let held = self.subs_held.as_ref().expect("held just above");
                match held.names() {
                    Ok(names) => {
                        for (name, kind) in names {
                            if name.ends_with(".sock") && kind == rustix::fs::FileType::Socket {
                                present.push(name);
                            }
                        }
                    }
                    Err(error) => {
                        // Half a listing is no reason to forget anyone.
                        self.trouble.get_or_insert(error);
                        return 0;
                    }
                }
            }
            // Nobody has subscribed yet.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                self.trouble.get_or_insert(error);
                return 0;
            }
        }
        present.sort_unstable();
        self.links
            .retain(|link| present.binary_search(&link.name).is_ok());
        let newcomers: Vec<String> = present
            .into_iter()
            .filter(|name| !self.links.iter().any(|link| &link.name == name))
            .collect();
        // A subscriber killed or exec'd before its Drop leaves its socket,
        // one more under a new pid with every restart (#7439), and a topic
        // published seldom finds them only here. Nobody is bound to such a
        // file, so it is removed and takes no place under the cap (#8272):
        // each newcomer is tried before it is linked, and the linked ones
        // too once the newcomers would not fit.
        if self.links.len() + newcomers.len() > MOST_SUBSCRIBERS {
            let linked = self.links.len();
            if let Some(held) = self.subs_held.as_ref() {
                self.links
                    .retain(|link| !crate::subscribe::cleared_at(held, &link.name));
            }
            self.cleared += linked - self.links.len();
        }
        let mut found = 0;
        let mut left_out = 0;
        let mut tried_past = 0;
        let Some(held) = self.subs_held.as_ref() else {
            return 0;
        };
        for name in newcomers {
            // Through the folder's handle ([`crate::files::Held`]), never a link.
            if self.links.len() == MOST_SUBSCRIBERS {
                // Past the cap a look tries at most as many again, so a
                // flood of live sockets costs it a bounded number of tries.
                if tried_past < MOST_SUBSCRIBERS {
                    tried_past += 1;
                    if crate::subscribe::cleared_at(held, &name) {
                        self.cleared += 1;
                        continue;
                    }
                }
                left_out += 1;
                continue;
            }
            if crate::subscribe::cleared_at(held, &name) {
                self.cleared += 1;
                continue;
            }
            let socket = UnixDatagram::unbound().and_then(|socket| {
                socket.set_nonblocking(true)?;
                crate::room::to_send(&socket)?;
                Ok(socket)
            });
            match socket {
                Ok(socket) => {
                    // Only the socket the scan found, and still that one once
                    // connected; anything else is passed over until the next look.
                    let Ok(id) = held.connect(&socket, &name) else {
                        continue;
                    };
                    self.links.push(Link {
                        id,
                        name,
                        socket,
                        delivered: 0,
                        dropped: 0,
                        guarded_dead: false,
                        said_at: None,
                        dropped_said: 0,
                    });
                    found += 1;
                }
                Err(error) => {
                    self.trouble.get_or_insert(error);
                    break;
                }
            }
        }
        if left_out > 0 {
            self.trouble.get_or_insert(io::Error::other(format!(
                "more than {MOST_SUBSCRIBERS} subscribers ({} found): the rest get nothing",
                self.links.len() + left_out
            )));
        }
        found
    }

    /// Send to every subscriber from `from` on. An error is the message's
    /// own: the operating system takes no datagram this long.
    fn send(
        &mut self,
        datagram: &[u8],
        from: usize,
        outcome: &mut Published,
        observers: bool,
    ) -> io::Result<()> {
        let mut at = from;
        while let Some(link) = self.links.get_mut(at) {
            if observers && link.name == "service.sock" {
                at += 1;
                continue;
            }
            match link.send(datagram) {
                Sent::Delivered => {
                    link.delivered += 1;
                    outcome.delivered += 1;
                }
                Sent::Dead => {
                    if let Some(held) = self.subs_held.as_ref() {
                        let _ = held.remove_socket(&link.name, link.id);
                    }
                    self.links.remove(at);
                    outcome.removed += 1;
                    continue;
                }
                // Every sending socket here is alike, so what is too long
                // for the first is too long for all and nobody has had it.
                Sent::TooLong if outcome.delivered + outcome.dropped == 0 => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!(
                            "the operating system takes no datagram of {} bytes on a local \
                             socket here, less than the bus's {} (macOS: 2048 unless \
                             net.local.dgram.maxdgram is raised)",
                            datagram.len(),
                            wire::MOST_BYTES
                        ),
                    ));
                }
                Sent::Dropped | Sent::TooLong => {
                    link.dropped += 1;
                    outcome.dropped += 1;
                }
            }
            at += 1;
        }
        Ok(())
    }

    /// Put the message in the topic's `latest`. A reader sees the value
    /// before or this one, never part of either.
    fn keep(&mut self, datagram: &[u8]) -> io::Result<()> {
        match self.replace(datagram) {
            // The first value of a topic nobody has subscribed to.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                crate::make_directory(&self.root, &self.directory, self.directory_mode)?;
                self.replace(datagram)
            }
            done => done,
        }
    }

    /// The kept value, written to a file made new each time and renamed
    /// into place, through the topic's folder's handle: the one held, or,
    /// when none is or the one held has been removed, the folder at the
    /// topic's name, opened from the root one folder at a time (`files`)
    /// and held from then on.
    fn replace(&mut self, datagram: &[u8]) -> io::Result<()> {
        // Which step failed, its kind kept (`keep` makes a missing folder).
        self.replace_through_folder(datagram).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("{LATEST}, written through the topic's held folder: {error}"),
            )
        })
    }

    fn replace_through_folder(&mut self, datagram: &[u8]) -> io::Result<()> {
        if let Some(folder) = self.folder.as_ref() {
            match folder.replace(&self.writing_name, LATEST, datagram, FILE_MODE) {
                // Removed since it was found (the bus emptied): the folder
                // at its name now, if there is one, takes the value at once.
                Err(error) if error.kind() == io::ErrorKind::NotFound => self.folder = None,
                done => return done,
            }
        }
        let folder = crate::files::Held::open(&self.root, &self.directory)?;
        let done = folder.replace(&self.writing_name, LATEST, datagram, FILE_MODE);
        self.folder = Some(folder);
        done
    }
}

impl Drop for Publisher {
    /// The value and the declaration stay for whoever subscribes next: only
    /// a half-written value is cleared away, and this publisher's entry, so
    /// that it is seen to have gone at once and not a lease later.
    fn drop(&mut self) {
        if self.header.kind == wire::Kind::Latest && self.seq > 0 {
            let _ = crate::files::remove(&self.root, &self.writing);
        }
        if self.listed {
            let _ = crate::files::remove(&self.root, &self.entry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_publisher_instance_gets_its_own_sixteen_hex_characters() {
        let made: HashSet<String> = (0..2_000).map(|_| boot()).collect();
        assert_eq!(made.len(), 2_000);
        for boot in made {
            assert_eq!(boot.len(), 16);
            assert!(
                boot.bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            );
        }
    }

    #[test]
    fn on_a_root_shared_with_a_release_old_type_names_go_out_and_new_readers_take_them() {
        let root = std::env::temp_dir().join(format!("pai-release-shared-{}", process::id()));
        let _ = std::fs::remove_dir_all(&root);
        crate::compat::share_with_releases_for_test(&root);
        let bus = Bus::new(&root).unwrap().rescan_every(Duration::ZERO);
        let mut reader = bus
            .subscribe_typed("body/gesture", "new", "pai_msgs/BodyGesture")
            .unwrap();
        let declaration = Declaration::new("pai_msgs/BodyGesture", 1, wire::Kind::Event);
        let mut publisher = bus
            .publisher_declared("body/gesture", &declaration, "test")
            .unwrap();
        assert_eq!(
            publisher.header.type_name.as_deref(),
            Some("lamp_msgs/BodyGesture")
        );
        let disk = std::fs::read_to_string(root.join("body/gesture/declaration")).unwrap();
        assert!(disk.contains("\"lamp_msgs/BodyGesture\""), "{disk}");
        publisher
            .publish_json(1, &serde_json::json!({"name": "stretching"}))
            .unwrap();
        let taken = reader.recv(Duration::from_secs(2)).unwrap().expect("taken");
        assert_eq!(
            taken.header.type_name.as_deref(),
            Some("pai_msgs/BodyGesture")
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
#[path = "publisher_clock_tests.rs"]
mod clock_tests;

#[cfg(test)]
#[path = "guarded_publish_tests.rs"]
mod guarded_tests;

#[cfg(test)]
#[path = "drop_report_tests.rs"]
mod drop_tests;
