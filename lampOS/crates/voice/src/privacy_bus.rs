//! Opt-in replacement for the exclusive GPIO worker. Controls reports the
//! switch; this Voice child combines it with its controller's fresh permission.
//! On a lamp with no slide (`no-slide`) Controls says so instead, and the
//! controller (the software mute) alone decides.
//! Bus/disk work stays in this process, outside the interaction owner's loop.
use crate::{
    privacy::{PRIVACY_FRESH_US, PrivacyGate},
    privacy_gap::RIDE_US,
    process::boot_text,
    transport::WorkerChannels,
    wire::{Control, WorkerEvent},
};
use lamp_bus::{Bus, Kind, Message, Notice, Subscriber};
use lamp_msgs::{ClockStamp, ControlsState, MicrophonePrivacy, PrivacySwitch};
use lamp_turn_owner::{BootId, BoundaryGuard, MonoTime, Permission, Snapshot};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const ENVIRONMENT: &str = "LAMP_PRIVACY_CONTROLS";
pub const ROOT_FLAG: &str = "--controls-root";
/// The privacy worker's argument for a lamp with no slide. Its environment
/// is cleared (`worker_command`), so the route reaches it only this way.
pub const NO_SLIDE_FLAG: &str = "--no-slide";
/// Only the conversation worker rides expiry; the muted wait keeps its
/// existing restart behavior. The child's environment is cleared.
pub const GAP_RIDE_FLAG: &str = "--gap-ride";
const DRAIN_LIMIT: usize = 32;
#[cfg(any(target_os = "linux", test))]
pub(crate) const INDICATOR_SUBSCRIBER: &str = "privacy_ring";

fn switch_subscriber(bus: &Bus) -> io::Result<Subscriber> {
    bus.subscribe_typed(ControlsState::TOPIC, "voice_privacy", ControlsState::TYPE)
}

/// What a Controls state the switch fence refuses as out of order begins
/// with; the check that refused it follows after `: ` (#9674).
pub(crate) const ORDER_CHANGED: &str = "privacy Controls publisher/clock/order changed";

fn invalid(why: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.into())
}

/// Which privacy route `LAMP_PRIVACY_CONTROLS` selects. Controls, Voice and
/// Ears read the same value; any other is off, as builds before `no-slide`
/// read that value, so a rollback is the route off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// `on`: Controls reads the slide; a lease needs it read open and the
    /// controller's permission.
    Slide,
    /// `no-slide`: the lamp has no slide and Controls says so in each
    /// `controls/state`; a lease needs that publication fresh and the
    /// controller's permission, so the software mute alone closes it.
    NoSlide,
}

impl Route {
    pub fn from_value(switch: Option<&str>) -> Option<Self> {
        match switch {
            Some("on") => Some(Self::Slide),
            Some("no-slide") => Some(Self::NoSlide),
            _ => None,
        }
    }
}

/// The selected route and its Bus root, or None with the route off.
pub fn selected(switch: Option<&str>, root: Option<&str>) -> io::Result<Option<(PathBuf, Route)>> {
    let Some(route) = Route::from_value(switch) else {
        return Ok(None);
    };
    let root = PathBuf::from(root.unwrap_or("/run/lampos-bus"));
    if !root.is_absolute() {
        return Err(invalid("privacy Bus root must be absolute"));
    }
    Ok(Some((root, route)))
}

pub fn selected_root(switch: Option<&str>, root: Option<&str>) -> io::Result<Option<PathBuf>> {
    Ok(selected(switch, root)?.map(|(root, _)| root))
}

pub fn from_environment() -> io::Result<Option<(PathBuf, Route)>> {
    selected(
        std::env::var(ENVIRONMENT).ok().as_deref(),
        std::env::var("LAMP_BUS_ROOT").ok().as_deref(),
    )
}

/// On a lamp with no slide the software mute is the only thing that closes
/// the microphones, so the voice needs its persisted record
/// (`--controls-mute`): without it a restart would forget a mute. Refused
/// before anything starts.
pub fn refuse_no_slide_without_mute(route: Option<Route>, mute_record: bool) -> io::Result<()> {
    if route == Some(Route::NoSlide) && !mute_record {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "LAMP_PRIVACY_CONTROLS=no-slide needs --controls-mute: with no slide the software mute alone closes the microphones, and without its record a restart would forget it",
        ));
    }
    Ok(())
}

/// The privacy worker's arguments after its role. Its environment is
/// cleared, so the route goes as [`NO_SLIDE_FLAG`].
pub fn worker_arguments(selected: Option<(&Path, Route)>) -> io::Result<Vec<String>> {
    match selected {
        None => Ok(Vec::new()),
        Some((root, route)) if root.is_absolute() => {
            let mut arguments = vec![
                ROOT_FLAG.into(),
                root.to_str()
                    .ok_or_else(|| invalid("privacy root must be UTF-8"))?
                    .into(),
            ];
            if route == Route::NoSlide {
                arguments.push(NO_SLIDE_FLAG.into());
            }
            Ok(arguments)
        }
        Some(_) => Err(invalid("privacy root must be absolute")),
    }
}

/// The conversation's selected worker, with its explicitly passed ride setting.
/// The direct GPIO route and the muted wait never receive this flag.
pub fn conversation_arguments(
    selected: Option<(&Path, Route)>,
    ride: bool,
) -> io::Result<Vec<String>> {
    let mut arguments = worker_arguments(selected)?;
    if ride && !arguments.is_empty() {
        arguments.push(GAP_RIDE_FLAG.into());
    }
    Ok(arguments)
}

/// What the privacy worker reads back from [`worker_arguments`]: exactly
/// `--controls-root ROOT`, then `--no-slide` on a lamp with no slide, then
/// the conversation's optional `--gap-ride`.
pub fn worker_route(arguments: &[String]) -> io::Result<(PathBuf, Route, bool)> {
    let (arguments, ride) = match arguments.split_last() {
        Some((flag, arguments)) if flag == GAP_RIDE_FLAG => (arguments, true),
        _ => (arguments, false),
    };
    let (root, route) = match arguments {
        [flag, root] if flag == ROOT_FLAG => (root, Route::Slide),
        [flag, root, mode] if flag == ROOT_FLAG && mode == NO_SLIDE_FLAG => (root, Route::NoSlide),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "privacy worker takes --controls-root ROOT [--no-slide] [--gap-ride]",
            ));
        }
    };
    let root = PathBuf::from(root);
    if !root.is_absolute() {
        return Err(io::Error::other("privacy root must be absolute"));
    }
    Ok((root, route, ride))
}

pub fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().min(u128::from(u64::MAX)) as u64)
}

/// One accepted observation for the gates and the lease.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Observation {
    /// The slide's acquisition, with its level.
    Slide(PrivacySwitch),
    /// On a lamp with no slide, the Controls publication saying so: its own
    /// stamp, read as not muted, with no physical level. Only the
    /// controller (the software mute) closes the lease then.
    NoSlide(ClockStamp),
}

impl Observation {
    /// The acquisition's sequence and time, or the publication's.
    pub fn stamp(&self) -> &ClockStamp {
        match self {
            Self::Slide(value) => &value.stamp,
            Self::NoSlide(stamp) => stamp,
        }
    }

    /// What the gates take as muted: the slide's level, which an accepted
    /// slide observation always has, or not muted with no slide.
    pub fn muted(&self) -> io::Result<bool> {
        match self {
            Self::Slide(value) => value.muted.ok_or_else(|| invalid("missing switch level")),
            Self::NoSlide(_) => Ok(false),
        }
    }

    /// The physical level for the lease: never inferred with no slide.
    pub fn physical_muted(&self) -> Option<bool> {
        match self {
            Self::Slide(value) => value.muted,
            Self::NoSlide(_) => None,
        }
    }
}

/// The fence's refusal of an acquisition it cannot use: stale, without its
/// level, faulted, of another clock or ahead of now.
const UNAVAILABLE_ACQUISITION: &str = "physical privacy acquisition unavailable";
/// Why a ridden worker ends on a closed reading it read too late.
pub const AGED_CLOSED: &str =
    "privacy Controls: a closed reading went past 50 ms while the worker was behind";

/// A slide's state read by [`SwitchFence::accept_riding`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Acquired {
    /// A fresh acquisition: the new one, or None if it is the last again.
    Fresh(Option<PrivacySwitch>),
    /// The state held, but its acquisition is stale or has no level: its
    /// envelope is kept, the last acquisition is not replaced.
    Stale,
}

/// A state read by [`SwitchFence::observe_riding`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading {
    /// As [`SwitchFence::observe`] gives it.
    Observed(Option<Observation>),
    /// [`Acquired::Stale`]: ridden as a missing reading.
    Stale,
}

/// A restart or discontinuity ends this worker, so the supervisor must close
/// and verify cleanup before a fresh worker can learn another producer. Its
/// kind (a slide, or none) is set when it is made and never changes.
pub struct SwitchFence {
    clock: String,
    no_slide: bool,
    session: Option<String>,
    header_sequence: u64,
    publication: Option<ClockStamp>,
    last: Option<PrivacySwitch>,
    /// The next message resyncs the order rather than continues it
    /// ([`SwitchFence::resync`]).
    resync: bool,
    /// What was said when a state without a header `clock` was first
    /// accepted ([`unclocked_line`]): once a fence, not with every state.
    unclocked: Option<String>,
    /// `LAMP_PRIVACY_LATE_TOLD=on` (#9142): with no slide, a ridden read
    /// takes a state aged by its age alone as [`Reading::Stale`], as the
    /// slide's ([`SwitchFence::telling_late`]).
    late: bool,
}

/// The journal's line for a Controls state whose header says no `clock`:
/// a Controls from before it stamped one, which an update round that mixes
/// builds can leave running. It is read by the wall clock, as before, and
/// so is open to a step of the wall clock again; it is said, not refused.
pub fn unclocked_line(boot: &str) -> String {
    format!(
        "lamp-voice: privacy: the Controls state of publisher {boot} says no clock; \
         it is judged by the wall clock, as before Controls stamped its monotonic one"
    )
}

impl SwitchFence {
    /// For `on`: each state must carry the slide's evidence.
    pub fn new(clock: String) -> Self {
        Self {
            clock,
            no_slide: false,
            session: None,
            header_sequence: 0,
            publication: None,
            last: None,
            resync: false,
            unclocked: None,
            late: false,
        }
    }

    /// With `LAMP_PRIVACY_LATE_TOLD=on` (#9142): on the no-slide route a
    /// ridden read ([`SwitchFence::observe_riding`]) rides a state whose
    /// only fault is its age, as the slide's aged state is ridden (#8466):
    /// its envelope kept so the order goes on, the publication not taken as
    /// an observation, capture's gate closed by the caller. Off, a no-slide
    /// fence never rides, as before.
    pub fn telling_late(mut self, on: bool) -> Self {
        self.late = on;
        self
    }

    /// What this fence said of a state without a header `clock`, if it
    /// accepted one ([`unclocked_line`]).
    pub fn unclocked(&self) -> Option<&str> {
        self.unclocked.as_deref()
    }

    /// An accepted state whose header says no clock is said once.
    fn note_clock(&mut self, header: &lamp_bus::Header) {
        if header.clock.is_none() && self.unclocked.is_none() {
            let line = unclocked_line(&header.boot);
            eprintln!("{line}");
            self.unclocked = Some(line);
        }
    }

    /// Takes the next message as a resync, not a continuation: a gap before it,
    /// or since the last message taken, is not a discontinuity. For what the
    /// worker reads before its first datagram, that one included, in its first
    /// second ([`resyncs`]). Until Controls' publisher finds the worker's new
    /// socket (every 5 ms, `selected_bus`), the worker reads the topic's kept
    /// value, and a state published in between reaches only that file. Controls
    /// sends the switch's whole state each time, so the newest is the truth (the
    /// first builder on #1722, 20 Oct 14:42; #1569 row 45: `gap 1 at seq 5` in 4
    /// of a probing build's 5 failures under load). The publisher, its clock and
    /// the order going forward are checked as ever, and from the second datagram
    /// on a gap fails closed.
    pub fn resync(&mut self) {
        self.resync = true;
    }

    /// For `no-slide`: each state must say no slide is wired and carry no
    /// slide evidence.
    pub fn no_slide(clock: String) -> Self {
        Self {
            no_slide: true,
            ..Self::new(clock)
        }
    }

    pub fn for_route(clock: String, route: Route) -> Self {
        match route {
            Route::Slide => Self::new(clock),
            Route::NoSlide => Self::no_slide(clock),
        }
    }

    /// The next accepted observation of this fence's kind, if new.
    pub fn observe(
        &mut self,
        message: &Message,
        now_us: u64,
        unix_ms: u64,
    ) -> io::Result<Option<Observation>> {
        if self.no_slide {
            self.accept_no_slide(message, now_us, unix_ms)
                .map(|stamp| Some(Observation::NoSlide(stamp)))
        } else {
            Ok(self
                .accept(message, now_us, unix_ms)?
                .map(Observation::Slide))
        }
    }

    /// The next observation as [`SwitchFence::observe`] takes it, except
    /// that with a slide an acquisition the state carries stale or without
    /// its level is [`Reading::Stale`], not an error
    /// ([`SwitchFence::accept_riding`]). Only the ridden privacy worker
    /// reads this way (`LAMP_PRIVACY_GAP_RIDE`, #7224).
    pub fn observe_riding(
        &mut self,
        message: &Message,
        now_us: u64,
        unix_ms: u64,
    ) -> io::Result<Reading> {
        if self.no_slide && self.late {
            let (stamp, aged) = self.take_no_slide(message, now_us, unix_ms, true)?;
            return Ok(if aged {
                Reading::Stale
            } else {
                Reading::Observed(Some(Observation::NoSlide(stamp)))
            });
        }
        if self.no_slide {
            return self
                .observe(message, now_us, unix_ms)
                .map(Reading::Observed);
        }
        Ok(match self.accept_riding(message, now_us, unix_ms)? {
            Acquired::Fresh(value) => Reading::Observed(value.map(Observation::Slide)),
            Acquired::Stale => Reading::Stale,
        })
    }

    /// A slide fence's next new acquisition. A state saying no slide is
    /// wired has none, and is refused.
    pub fn accept(
        &mut self,
        message: &Message,
        now_us: u64,
        unix_ms: u64,
    ) -> io::Result<Option<PrivacySwitch>> {
        match self.acquire(message, now_us, unix_ms, false)? {
            Acquired::Fresh(value) => Ok(value),
            Acquired::Stale => Err(invalid(UNAVAILABLE_ACQUISITION)),
        }
    }

    /// [`SwitchFence::accept`], except that a state whose envelope, publisher,
    /// clock and order all hold but whose acquisition is 50 ms old or more,
    /// or has no level or a fault, is [`Acquired::Stale`]: its envelope is
    /// kept, so the next state continues the order, and the last acquisition
    /// is not (#7224, Twelve's forced gap on lamp-c0a4: Controls kept
    /// publishing while its reading lapsed, and the worker ended).
    pub fn accept_riding(
        &mut self,
        message: &Message,
        now_us: u64,
        unix_ms: u64,
    ) -> io::Result<Acquired> {
        self.acquire(message, now_us, unix_ms, true)
    }

    fn acquire(
        &mut self,
        message: &Message,
        now_us: u64,
        unix_ms: u64,
        ride: bool,
    ) -> io::Result<Acquired> {
        if self.no_slide {
            return Err(invalid("a no-slide privacy fence reads no slide"));
        }
        let (h, state, aged) = self.publication(message, now_us, unix_ms, ride)?;
        if state.no_privacy_slide {
            return Err(invalid(
                "Controls says no slide is wired, but LAMP_PRIVACY_CONTROLS=on reads one",
            ));
        }
        // Ridden, a state stale by its age alone (#8466) is a lapsed
        // reading: its envelope kept so the order goes on, its reading
        // never taken, capture's gate closed by the caller.
        if aged {
            // A closed reading is never passed over: a slide closed and
            // opened again within one stall would otherwise never set the
            // lease's mute (the first builder's P2 on #8489). The worker
            // ends, as before #8466, and the voice's session with it.
            if state
                .privacy
                .as_ref()
                .is_some_and(|value| value.muted == Some(true))
            {
                return Err(invalid(AGED_CLOSED));
            }
            self.note_clock(&message.header);
            self.session = Some(state.session_id);
            self.header_sequence = h;
            self.publication = Some(state.stamp);
            self.resync = false;
            return Ok(Acquired::Stale);
        }
        let value = state
            .privacy
            .ok_or_else(|| invalid("Controls has no selected privacy source"))?;
        value.check().map_err(io::Error::other)?;
        // Another clock, or a time ahead of now, is never ridden.
        if value.stamp.clock_id != self.clock || value.stamp.at_us > now_us {
            return Err(invalid(UNAVAILABLE_ACQUISITION));
        }
        if now_us - value.stamp.at_us >= PRIVACY_FRESH_US
            || value.muted.is_none()
            || value.fault.is_some()
        {
            if !ride {
                return Err(invalid(UNAVAILABLE_ACQUISITION));
            }
            self.note_clock(&message.header);
            self.session = Some(state.session_id);
            self.header_sequence = h;
            self.publication = Some(state.stamp);
            self.resync = false;
            return Ok(Acquired::Stale);
        }
        let changed = match &self.last {
            Some(old)
                if old.reader_session_id != value.reader_session_id
                    || value.stamp.at_us < old.stamp.at_us
                    || value.stamp.sequence < old.stamp.sequence =>
            {
                return Err(invalid("privacy reader restarted or acquisition regressed"));
            }
            Some(old) if value.stamp.sequence == old.stamp.sequence => {
                if old != &value {
                    return Err(invalid("privacy acquisition identity changed"));
                }
                false
            }
            _ => true,
        };
        self.note_clock(&message.header);
        self.session = Some(state.session_id);
        self.header_sequence = h;
        self.publication = Some(state.stamp);
        self.last = Some(value.clone());
        self.resync = false;
        Ok(Acquired::Fresh(changed.then_some(value)))
    }

    /// A no-slide fence's next publication: it must say no slide is wired
    /// and carry no slide evidence. With every envelope, session, order and
    /// freshness check a slide's state has, the publication itself is the
    /// observation, and each accepted one is new.
    pub fn accept_no_slide(
        &mut self,
        message: &Message,
        now_us: u64,
        unix_ms: u64,
    ) -> io::Result<ClockStamp> {
        self.take_no_slide(message, now_us, unix_ms, false)
            .map(|(stamp, _)| stamp)
    }

    /// [`SwitchFence::accept_no_slide`], and with `ride` a state whose only
    /// fault is its age comes back with `true` ([`SwitchFence::publication`]),
    /// its envelope kept all the same.
    fn take_no_slide(
        &mut self,
        message: &Message,
        now_us: u64,
        unix_ms: u64,
        ride: bool,
    ) -> io::Result<(ClockStamp, bool)> {
        if !self.no_slide {
            return Err(invalid("a slide privacy fence reads the slide"));
        }
        let (h, state, aged) = self.publication(message, now_us, unix_ms, ride)?;
        if !state.no_privacy_slide || state.privacy.is_some() {
            return Err(invalid(
                "Controls does not say this lamp has no slide (LAMP_PRIVACY_CONTROLS=no-slide)",
            ));
        }
        self.note_clock(&message.header);
        self.session = Some(state.session_id);
        self.header_sequence = h;
        self.publication = Some(state.stamp.clone());
        self.resync = false;
        Ok((state.stamp, aged))
    }

    /// A Controls state whose envelope, publisher, clock, order and freshness
    /// all hold, with its Bus sequence; nothing is kept until the caller's
    /// own checks pass.
    ///
    /// With `ride` (`LAMP_PRIVACY_GAP_RIDE`, #8466), a state whose only
    /// fault is its age, [`PRIVACY_FRESH_US`] or more by now, is not fatal:
    /// it comes back with `true`, for the caller to take as a lapsed
    /// reading. A worker starved past 50 ms while Controls kept publishing
    /// finds its queue's states that old (train 1198: 230 ms with no event,
    /// then the worker ended and with it the voice's session); a lamp
    /// under load does the same. Every other check stays fatal, and so does
    /// age without the ride.
    fn publication(
        &self,
        message: &Message,
        now_us: u64,
        unix_ms: u64,
        ride: bool,
    ) -> io::Result<(u64, ControlsState, bool)> {
        let h = &message.header;
        // The bus's own rule: a header whose `clock` is the one Controls'
        // stamp names is judged by `at_us`, which a wall clock stepped by a
        // time server does not move; one of another clock has expired; and
        // one that says none, by the wall clock as before.
        let read_at = lamp_bus::Now {
            unix_ms,
            monotonic_us: now_us,
            boot_id: Some(&self.clock),
        };
        if h.topic != ControlsState::TOPIC
            || h.source != "controls"
            || h.kind != Kind::Latest
            || h.type_name.as_deref() != Some(ControlsState::TYPE)
            || h.enc != lamp_bus::JSON
            || h.seq == 0
            || h.expires_ms != Some(300)
            || h.boot.len() != 16
            || !h.boot.bytes().all(|b| b.is_ascii_hexdigit())
            || message.expired
            || h.expired_by(&read_at)
            || h.ahead_of(&read_at)
            || (message.gap != 0 && !self.resync)
            || message.publisher_restarted
        {
            return Err(invalid(
                "invalid or discontinuous privacy Controls envelope",
            ));
        }
        let state: ControlsState = message.parse()?;
        state.check().map_err(io::Error::other)?;
        let aged = state.stamp.at_us <= now_us && now_us - state.stamp.at_us >= PRIVACY_FRESH_US;
        // The same checks as before, in the same order, each naming itself
        // after the fault's unchanged words: ARM64 CI ended real-worker
        // tests on this fault with nothing to say which check it was (#9674).
        let changed = if state.session_id != h.boot {
            Some("the state's session is not its header's boot")
        } else if state.stamp.clock_id != self.clock {
            Some("another clock")
        } else if state.stamp.at_us != h.at_us {
            Some("the stamp's time is not its header's")
        } else if state.stamp.at_us > now_us {
            Some("stamped after it was read")
        } else if aged && !ride {
            Some("already aged when read")
        } else if self
            .session
            .as_ref()
            .is_some_and(|session| *session != state.session_id)
        {
            Some("another session")
        } else if h.seq <= self.header_sequence {
            Some("a header sequence not after the last")
        } else if !self.resync
            && self.header_sequence != 0
            && self.header_sequence.checked_add(1) != Some(h.seq)
        {
            Some("a header sequence skipped")
        } else if self.publication.as_ref().is_some_and(|old| {
            state.stamp.sequence <= old.sequence || state.stamp.at_us < old.at_us
        }) {
            Some("a publication not after the last")
        } else {
            None
        };
        if let Some(which) = changed {
            return Err(invalid(format!("{ORDER_CHANGED}: {which}")));
        }
        Ok((h.seq, state, aged))
    }
}

fn counters(subscriber: &Subscriber) -> (u64, u64, u64, u64) {
    (
        subscriber.malformed(),
        subscriber.expired(),
        subscriber.wrong_type(),
        subscriber.repeated(),
    )
}

/// A LOW observation retires this child's permission to Ears. A slow Bus drain
/// cannot combine LOW, later stable HIGH and an old Allowed controller into a
/// new grant. The main owner still receives every HIGH for its quiet wait;
/// reopening capture requires verified cleanup and a fresh worker.
#[derive(Default)]
pub struct CaptureLeaseGate {
    physical: PrivacyGate,
    mute_seen: bool,
}

impl CaptureLeaseGate {
    pub fn observe(&mut self, sequence: u64, acquired_us: u64, now_us: u64, muted: bool) {
        self.mute_seen |= muted;
        self.physical.observe(
            sequence,
            MonoTime::from_micros(acquired_us),
            MonoTime::from_micros(now_us),
            muted,
        );
    }

    pub fn permitted(&self, state: lamp_turn_owner::Snapshot, now_us: u64) -> bool {
        !self.mute_seen
            && self.physical.allowed(MonoTime::from_micros(now_us))
            && state.issued_at().as_micros() <= now_us
            && now_us < state.expires_at().as_micros()
            && state.microphone_permission() == Permission::Allowed
    }
}

fn authority(
    channels: &mut WorkerChannels,
    guard: &mut BoundaryGuard,
    lapse: &mut DeniedLapse,
) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
    drain_authority(channels, guard, lapse, AUTHORITY_DRAIN_MOST)
}

/// [`authority`] with its bound as `most`: a test cannot queue
/// [`AUTHORITY_DRAIN_MOST`] on the control socket, which holds about 118
/// authorities on the Mac (64 KiB), so it tests the overflow at a smaller one.
fn drain_authority(
    channels: &mut WorkerChannels,
    guard: &mut BoundaryGuard,
    lapse: &mut DeniedLapse,
    most: usize,
) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
    // The whole queue is read before any lease, in order (#8466): a worker
    // stalled alone finds one renewal per AUTHORITY_RENEW_US queued, and a
    // mute or a Stop behind them must land before anything is published.
    // Each is installed, so the guard checks every one, or ridden if it
    // lapsed in the queue. Past the bound the switch is unreadable: the
    // microphones closed and a fresh worker, never an exit.
    let mut read = 0;
    loop {
        match channels.control.receive()? {
            Some(Control::Stop) => return Ok(false),
            None => return Ok(true),
            Some(_) if read == most => {
                return Err(unreadable("privacy authority drain overflow"));
            }
            Some(Control::Authority { snapshot }) => {
                read += 1;
                match guard.install(MonoTime::from_micros(lamp_ipc::monotonic_us()), snapshot) {
                    Ok(()) => {}
                    // Queued while the board was held up, it lapsed in the
                    // queue (#4332): a Denied-only one is skipped, as the
                    // provider workers skip theirs; with
                    // `LAMP_PRIVACY_RIDES_STALL=on` a granting one too
                    // (#5611); any other still ends. The lease held, older
                    // still, lapsed first.
                    Err(lamp_turn_owner::Error::ExpiredState)
                        if denied_only(snapshot) || lapse.granting =>
                    {
                        // Only the switch rides a granting lapse, so only
                        // it says the switch's line: off, the journal is
                        // #4332's, byte for byte.
                        lapse.began(snapshot.expires_at().as_micros());
                        lapse.granted_lapse |= lapse.granting && !denied_only(snapshot);
                        if let Some(held) = guard.state() {
                            lapse.began(held.expires_at().as_micros());
                            lapse.granted_lapse |= lapse.granting && !denied_only(held);
                        }
                    }
                    // With `LAMP_PRIVACY_LATE_TOLD=on` (#9142) a granting one
                    // the rides leave is only late: told so, the microphones
                    // closed and a fresh worker, not a crashed one.
                    Err(error @ lamp_turn_owner::Error::ExpiredState) if lapse.late => {
                        return Err(told_late(error));
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            Some(_) => return Err(invalid("invalid Controls privacy worker command").into()),
        }
    }
}

/// The most authorities one drain installs or rides before the queue is the
/// switch unreadable (#8466). Derived, not picked: twice the renewals queued
/// for a worker stalled alone through a lease and the whole lapse ride, for
/// the voice's event publishes on top,
/// 4 × (`DENIED_LAPSE_MOST_US` + `MAX_AUTHORITY_LEASE_US`) /
/// [`crate::coordinator::AUTHORITY_RENEW_US`] = 4 × 1.75 s / 20 ms = 352.
/// A named backstop: unreachable while the control socket holds about 118
/// authorities (117-119 on the Mac, 64 KiB), since past that the voice skips
/// renewals (#8204).
pub(crate) const AUTHORITY_DRAIN_MOST: usize = 352;

/// The longest a lapsed Denied-only authority is ridden (#4332): capture's
/// own bound on a closed microphone, as the speaker's lapse.
pub(crate) const DENIED_LAPSE_MOST_US: u64 = 1_500_000;
/// With no authority yet, how long after its start the worker waits for its
/// first before that wait is ridden as a Denied-only lapse (#4332).
const FIRST_AUTHORITY_US: u64 = 250_000;

/// Whether `snapshot` grants nothing: the microphones and the camera both
/// Denied, and no turn. Only such a lease's lapse is ridden (#4332).
pub fn denied_only(snapshot: Snapshot) -> bool {
    snapshot.microphone_permission() == Permission::Denied
        && snapshot.camera_permission() == Permission::Denied
        && snapshot.owner().is_none()
}

/// What the worker's authority is at a look ([`DeniedLapse::look`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// A current authority: the worker publishes from it.
    Current,
    /// None current, and none owed yet, or a Denied-only one lapsed and is
    /// ridden: nothing is published, so the microphones stay closed.
    Waiting,
    /// A current authority again after a ridden lapse of this many ms.
    Rearmed(u64),
}

/// A lapse of the worker's Denied-only authority, ridden (#4332). On
/// lamp-06c1's cold boot the whole board stalled ~0.9 s on memory; the
/// wait's Denied authority lapsed in the worker's queue and the worker
/// ended on "authority snapshot has expired", and the voice with it, muted
/// by the restart guard. Such a lease grants nothing, so its lapse only
/// waits for the next with nothing published, at most
/// [`DENIED_LAPSE_MOST_US`] from its expiry. No authority yet is ridden the
/// same way from [`FIRST_AUTHORITY_US`] after the start (boot 6: the voice
/// stalled ~0.67 s before the first reached the worker). A lapse of a lease
/// that grants anything, or one past that bound, still ends the
/// worker as before; the switch's own reading (`SourceGap`, the publisher's
/// notices) is checked on every look as before, ride or not.
#[derive(Debug, Default)]
pub(crate) struct DeniedLapse {
    since_us: Option<u64>,
    /// `LAMP_PRIVACY_RIDES_STALL=on` (#5611): a lapse of a lease that
    /// grants is ridden too, the same way, under the same bound.
    granting: bool,
    /// The lapse ridden now is of a lease that granted, for its line.
    granted_lapse: bool,
    /// `LAMP_PRIVACY_LATE_TOLD=on` (#9142): a lapse this does not ride, or
    /// past its bound, is told late ([`DeniedLapse::telling_late`]).
    late: bool,
}

impl DeniedLapse {
    /// A lapse ridden as above, and with `granting` (#5611) a lapse of a
    /// lease that grants the microphones or the camera as well.
    pub(crate) fn riding_granting(granting: bool) -> Self {
        Self {
            since_us: None,
            granting,
            granted_lapse: false,
            late: false,
        }
    }

    /// With `LAMP_PRIVACY_LATE_TOLD=on` (#9142,
    /// [`crate::privacy_gap::LATE_TOLD_SWITCH`]) a lapse that ends the
    /// worker, one not ridden or one past [`DENIED_LAPSE_MOST_US`], is only
    /// late: the controller's next authority not yet in. It is told as the
    /// switch unreadable with why [`PRIVACY_LATE`], so the voice closes the
    /// microphones and reads the switch again with a fresh worker rather
    /// than taking it as a crashed one. Nothing is published from the lapsed
    /// lease either way. Off, the same plain error as before.
    pub(crate) fn telling_late(mut self, on: bool) -> Self {
        self.late = on;
        self
    }

    /// A lease lapsed at `expired_us`: the lapse began then, unless an
    /// earlier one did. For a Denied-only authority that came already
    /// lapsed, and the lease held before it.
    pub(crate) fn began(&mut self, expired_us: u64) {
        self.since_us = Some(
            self.since_us
                .map_or(expired_us, |since| since.min(expired_us)),
        );
    }

    /// The authority the worker holds, `state`, at `now_us`, the worker
    /// having begun at `began_us`.
    pub(crate) fn look(
        &mut self,
        state: Option<Snapshot>,
        began_us: u64,
        now_us: u64,
    ) -> Result<Held, Box<dyn std::error::Error + Send + Sync>> {
        let late = self.late;
        let expired = move || -> Box<dyn std::error::Error + Send + Sync> {
            let why = "privacy controller lease expired";
            if late {
                told_late(why)
            } else {
                invalid(why).into()
            }
        };
        match state {
            Some(state) if now_us < state.expires_at().as_micros() => {
                Ok(match self.since_us.take() {
                    Some(since) => Held::Rearmed(now_us.saturating_sub(since) / 1_000),
                    None => Held::Current,
                })
            }
            Some(state) if !denied_only(state) && !self.granting => Err(expired()),
            // A Denied-only lease's lapse (#4332), or with the switch any
            // (#5611): nothing is published from it, so Ears and capture
            // expire what they hold on their own clocks, and the bound and
            // the switch's own reading are as for a Denied one.
            Some(state) => {
                self.began(state.expires_at().as_micros());
                self.granted_lapse |= self.granting && !denied_only(state);
                self.riding(now_us).map_err(|()| expired())
            }
            None if self.since_us.is_some() => self.riding(now_us).map_err(|()| expired()),
            // No authority yet grants nothing either (#4332, lamp-06c1 boot
            // 6): its lapse at FIRST_AUTHORITY_US is ridden as a Denied-only
            // one, nothing published, under the same bound.
            None if now_us.saturating_sub(began_us) >= FIRST_AUTHORITY_US => {
                self.began(began_us.saturating_add(FIRST_AUTHORITY_US));
                self.riding(now_us).map_err(|()| expired())
            }
            None => Ok(Held::Waiting),
        }
    }

    /// The journal's line for a re-arm after `lapsed_ms`: #4332's own,
    /// unless the lapse ridden was of a granting lease, which only the
    /// switch rides (#5611). Said once: it clears what it read.
    pub(crate) fn rearmed(&mut self, lapsed_ms: u64) -> String {
        if std::mem::take(&mut self.granted_lapse) {
            rearmed_granting_line(lapsed_ms)
        } else {
            rearmed_line(lapsed_ms)
        }
    }

    fn riding(&self, now_us: u64) -> Result<Held, ()> {
        match self.since_us {
            Some(since) if now_us.saturating_sub(since) < DENIED_LAPSE_MOST_US => Ok(Held::Waiting),
            _ => Err(()),
        }
    }
}

/// One look at the authority the worker holds ([`DeniedLapse::look`]),
/// saying a re-arm once, at whichever look finds it.
fn look(
    lapse: &mut DeniedLapse,
    state: Option<Snapshot>,
    began_us: u64,
    now_us: u64,
) -> Result<Held, Box<dyn std::error::Error + Send + Sync>> {
    let first = state.is_none() && lapse.since_us.is_none();
    let held = lapse.look(state, began_us, now_us)?;
    if first && lapse.since_us.is_some() {
        eprintln!("{}", first_authority_line());
    }
    if let Held::Rearmed(lapsed_ms) = held {
        eprintln!("{}", lapse.rearmed(lapsed_ms));
    }
    Ok(held)
}

/// The authority a pass publishes from, looked at after its Bus I/O at
/// `now_us`, the lease's own stamp. The pass's first look came before that
/// I/O, and a board stalled in it may have lapsed the lease since (#4332):
/// a Denied-only one is then ridden, nothing published, under the same
/// bound; one that grants anything ends the worker, as at the first look.
/// Published from the first look, the lease would carry the lapsed expiry
/// and fail its own check, ending the voice.
fn publishing(
    lapse: &mut DeniedLapse,
    state: Option<Snapshot>,
    began_us: u64,
    now_us: u64,
) -> Result<Option<Snapshot>, Box<dyn std::error::Error + Send + Sync>> {
    Ok(match look(lapse, state, began_us, now_us)? {
        Held::Waiting => None,
        Held::Current | Held::Rearmed(_) => state,
    })
}

/// The journal's line when no authority yet, at [`FIRST_AUTHORITY_US`],
/// starts being ridden (#4332).
pub(crate) fn first_authority_line() -> String {
    format!(
        "lamp-voice: privacy worker has had no authority {} ms after its start, riding it up to {} ms (microphones and camera stay closed)",
        FIRST_AUTHORITY_US / 1_000,
        DENIED_LAPSE_MOST_US / 1_000
    )
}

/// The journal's line for a ridden lapse of a lease that granted (#5611).
pub(crate) fn rearmed_granting_line(lapsed_ms: u64) -> String {
    format!(
        "lamp-voice: privacy worker re-armed its lease after {lapsed_ms} ms lapsed in a stall (nothing was published meanwhile; microphones and camera stayed closed)"
    )
}

/// The journal's line for a ridden lapse, once a fresh authority came.
pub(crate) fn rearmed_line(lapsed_ms: u64) -> String {
    format!(
        "lamp-voice: privacy worker re-armed its denied lease after {lapsed_ms} ms lapsed (microphones and camera stayed closed)"
    )
}

fn notices(subscriber: &mut Subscriber) -> io::Result<()> {
    if subscriber
        .notices()
        .iter()
        .any(|notice| matches!(notice, Notice::SourceGone | Notice::Late))
    {
        return Err(invalid("privacy publisher unavailable"));
    }
    Ok(())
}

/// Reader for the isolated muted-ring worker. It never learns a replacement
/// publisher in place; an invalid stream removes its indication and exits.
pub struct LeaseReader {
    subscriber: Subscriber,
    clock: String,
    current: Option<MicrophonePrivacy>,
    last_now: Option<u64>,
    /// When it was opened: its reads before the first datagram, in its first
    /// second, may follow a gap ([`resyncs`]), as the privacy worker's.
    opened_us: u64,
}

impl LeaseReader {
    pub fn open(root: &Path, name: &str) -> io::Result<Self> {
        Self::with_clock(root, name, lamp_controls::runtime::clock_id(None)?)
    }

    pub fn with_clock(root: &Path, name: &str, clock: String) -> io::Result<Self> {
        let bus = lamp_controls::privacy::selected_bus(Bus::new(root)?);
        Ok(Self {
            subscriber: bus.subscribe_typed(
                MicrophonePrivacy::TOPIC,
                name,
                MicrophonePrivacy::TYPE,
            )?,
            clock,
            current: None,
            last_now: None,
            opened_us: lamp_ipc::monotonic_us(),
        })
    }

    /// Until the first datagram, in its first second, a value read may follow
    /// a gap and skip sequence numbers, as the privacy worker's fence does
    /// (#1569 row 45, Third's note on #2244): before the voice's publisher
    /// finds this reader's socket it reads the topic's kept value, and a
    /// lease published in between reaches only that file. Each lease is
    /// whole, so the newest is the truth. Its session, controller, order,
    /// time and generation are checked as ever. Before, the first datagram's
    /// gap ended the reader, and the muted ring lost its red at the start.
    pub fn poll(&mut self) -> io::Result<Option<MicrophonePrivacy>> {
        let now_us = lamp_ipc::monotonic_us();
        if self.last_now.is_some_and(|last| now_us < last) {
            return Err(invalid("privacy reader clock regressed"));
        }
        self.last_now = Some(now_us);
        for count in 0..DRAIN_LIMIT {
            let before = counters(&self.subscriber);
            let resync = resyncs(
                self.subscriber.statistics().datagrams,
                self.opened_us,
                lamp_ipc::monotonic_us(),
            );
            let message = self.subscriber.recv(Duration::ZERO)?;
            let now_us = lamp_ipc::monotonic_us();
            if before != counters(&self.subscriber) {
                return Err(invalid("invalid privacy message discarded"));
            }
            let Some(message) = message else {
                notices(&mut self.subscriber)?;
                return Ok(self
                    .current
                    .as_ref()
                    .filter(|value| value.fresh_at(&self.clock, now_us))
                    .cloned());
            };
            let value = MicrophonePrivacy::from_message(&message, &self.clock, now_us, wall_ms())
                .map_err(io::Error::other)?;
            if (message.gap != 0 && !resync)
                || message.publisher_restarted
                || self.current.as_ref().is_some_and(|old| {
                    old.session_id != value.session_id
                        || old.controller_boot != value.controller_boot
                        // A backstop: `from_message` already ties it to the
                        // bus's own sequence.
                        || value.stamp.sequence <= old.stamp.sequence
                        || (!resync && value.stamp.sequence != old.stamp.sequence.saturating_add(1))
                        || value.stamp.at_us < old.stamp.at_us
                        || value.microphone_generation < old.microphone_generation
                })
            {
                return Err(invalid("privacy lease stream changed or lost a value"));
            }
            self.current = Some(value);
            if count == DRAIN_LIMIT - 1 {
                return Err(invalid("privacy lease drain overflow"));
            }
        }
        unreachable!()
    }
}

/// How often the lease watch reads the bus.
const WATCH_EVERY: Duration = Duration::from_millis(2);

/// A [`LeaseReader`] on a thread of its own (#795 review): one receive from
/// the bus passes over any number of messages it refuses, so the muted
/// ring's writer never reads the bus itself, between its Stop and expiry
/// checks. It takes what this last found, still fresh at that moment, and
/// a reader's failure once and for good. The thread is told to stop when
/// this is dropped and is not waited for.
pub struct LeaseWatch {
    found: Arc<Mutex<Result<Option<MicrophonePrivacy>, String>>>,
    stop: Arc<AtomicBool>,
    clock: String,
}

impl LeaseWatch {
    pub fn open(root: &Path, name: &str) -> io::Result<Self> {
        Self::start(LeaseReader::open(root, name)?)
    }

    pub fn start(mut reader: LeaseReader) -> io::Result<Self> {
        let found = Arc::new(Mutex::new(Ok(None)));
        let stop = Arc::new(AtomicBool::new(false));
        let clock = reader.clock.clone();
        let (writing, stopping) = (Arc::clone(&found), Arc::clone(&stop));
        thread::Builder::new()
            .name("voice-privacy-lease".into())
            .spawn(move || {
                while !stopping.load(Ordering::Acquire) {
                    let polled = reader.poll().map_err(|error| error.to_string());
                    let failed = polled.is_err();
                    if let Ok(mut slot) = writing.lock() {
                        *slot = polled;
                    }
                    if failed {
                        return;
                    }
                    thread::sleep(WATCH_EVERY);
                }
            })?;
        Ok(Self { found, stop, clock })
    }

    /// The lease the reader last found, if it is still fresh now, or the
    /// reader's failure. It reads no bus and never waits on one.
    pub fn latest(&self) -> io::Result<Option<MicrophonePrivacy>> {
        let now_us = lamp_ipc::monotonic_us();
        let found = self
            .found
            .lock()
            .map_err(|_| invalid("privacy lease watch failed"))?;
        match &*found {
            Err(why) => Err(invalid(why.clone())),
            Ok(lease) => Ok(lease
                .as_ref()
                .filter(|value| value.fresh_at(&self.clock, now_us))
                .cloned()),
        }
    }
}

impl Drop for LeaseWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// The switch's evidence could not be had or used: none, a fault, stale,
/// broken or discontinuous. Not a crash: the worker says so to the voice
/// (`WorkerEvent::Fault`, [`UNREADABLE`]) and ends cleanly, so the voice
/// keeps the microphones closed and reads again with a fresh worker (#795).
#[derive(Debug)]
struct Unreadable(String);
impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Unreadable {}

/// How the worker's fault code begins when the switch could not be read.
pub const UNREADABLE: &str = "privacy switch unreadable: ";

fn unreadable(why: impl std::fmt::Display) -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(Unreadable(why.to_string()))
}

/// Why the switch is said unreadable when its reading is only late, its
/// publisher, clock, session and order intact (#9142,
/// `LAMP_PRIVACY_LATE_TOLD=on`): the worker's fault code then begins
/// [`UNREADABLE`] and this, and the service records it as its reason.
pub const PRIVACY_LATE: &str = "privacy_late";

/// The switch unreadable because a reading is only late ([`PRIVACY_LATE`]).
fn told_late(why: impl std::fmt::Display) -> Box<dyn std::error::Error + Send + Sync> {
    unreadable(format!("{PRIVACY_LATE}: {why}"))
}

/// The worker's bounded expiry episode. A delayed observation never extends
/// it: the bound begins when the last acquisition actually expired, and only
/// a stable open gate (or a physical mute) finishes it. Used by the real bus
/// loop and by the coordinator's stepped worker fixture.
pub(crate) struct SourceGap {
    on: bool,
    since: Option<u64>,
}

impl SourceGap {
    pub(crate) fn new(on: bool) -> Self {
        Self { on, since: None }
    }

    pub(crate) fn active(&self) -> bool {
        self.since.is_some()
    }

    pub(crate) fn check(
        &self,
        now_us: u64,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if self
            .since
            .is_some_and(|since| now_us.saturating_sub(since) >= RIDE_US)
        {
            return Err(unreadable("physical privacy source expired"));
        }
        Ok(())
    }

    /// Recovery may already be queued when the worker next runs. Report
    /// the old acquisition's expiry before replacing it with that reading.
    pub(crate) fn before_observation(
        &mut self,
        last_us: Option<u64>,
        permitted: bool,
        now_us: u64,
    ) -> Result<Option<WorkerEvent>, Box<dyn std::error::Error + Send + Sync>> {
        self.check(now_us)?;
        if self.on
            && permitted
            && let Some(last_us) = last_us
            && now_us.saturating_sub(last_us) >= PRIVACY_FRESH_US
        {
            return self.missing(last_us.saturating_add(PRIVACY_FRESH_US), permitted, now_us);
        }
        Ok(None)
    }

    pub(crate) fn missing(
        &mut self,
        since_us: u64,
        permitted: bool,
        now_us: u64,
    ) -> Result<Option<WorkerEvent>, Box<dyn std::error::Error + Send + Sync>> {
        if !self.active() {
            if !self.on || !permitted {
                return Err(unreadable("physical privacy source expired"));
            }
            self.since = Some(since_us);
            self.check(now_us)?;
            return Ok(Some(WorkerEvent::PrivacyUnavailable { since_us }));
        }
        self.check(now_us)?;
        Ok(None)
    }

    /// A state that held but whose acquisition is stale or has no level
    /// ([`Reading::Stale`]), with the ride on and capture granted: ridden as
    /// a missing reading, the bound counted from when the last fresh one,
    /// at `last_us`, expired (#7224). Otherwise it ends the worker as the
    /// fence's refusal did.
    pub(crate) fn stale(
        &mut self,
        last_us: Option<u64>,
        permitted: bool,
        now_us: u64,
    ) -> Result<Option<WorkerEvent>, Box<dyn std::error::Error + Send + Sync>> {
        if !self.on || !permitted {
            return Err(unreadable(UNAVAILABLE_ACQUISITION));
        }
        let since = last_us
            .map_or(now_us, |last| last.saturating_add(PRIVACY_FRESH_US))
            .min(now_us);
        self.missing(since, permitted, now_us)
    }

    pub(crate) fn recovered(&mut self) {
        self.since = None;
    }
}

/// The only publisher of `voice/privacy`. A bus stall cannot renew its lease;
/// Voice and Ears independently expire their final-boundary permissions.
/// Source expiry can ride one bounded episode after a grant. Otherwise,
/// evidence that cannot be had ends it cleanly, said as [`UNREADABLE`];
/// anything else ends it as an error.
pub fn run(
    mut channels: WorkerChannels,
    controller: BootId,
    root: &Path,
    route: Route,
    ride: bool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    match serve(&mut channels, controller, root, route, ride) {
        Err(error) if error.is::<Unreadable>() => {
            channels.control.send(WorkerEvent::Fault {
                code: format!("{UNREADABLE}{error}"),
            })?;
            Ok(())
        }
        other => other,
    }
}

/// The last accepted observation if it is still fresh at `now_us`: younger
/// than 50 ms, a slide's acquisition or, with no slide, the publication.
pub fn fresh(last: Option<&Observation>, now_us: u64) -> Option<&Observation> {
    last.filter(|observed| {
        now_us
            .checked_sub(observed.stamp().at_us)
            .is_some_and(|age| age < PRIVACY_FRESH_US)
    })
}

/// Whether the worker grants capture now: its queue fully drained, a fresh
/// observation, and the capture gate with the controller's permission. The
/// same with a slide or with none; with none, only the controller (the
/// software mute) can deny it.
pub fn grants(
    gate: &CaptureLeaseGate,
    state: Snapshot,
    observed: Option<&Observation>,
    drained: bool,
    now_us: u64,
) -> bool {
    drained && observed.is_some() && gate.permitted(state, now_us)
}

/// The lease published at `stamp`, from the controller's state and the last
/// observation still fresh. It expires by the controller's deadline, 50 ms
/// after `stamp`, and 50 ms after that observation. On a lamp with no slide
/// the observation is the Controls publication saying so: the lease says
/// `no_slide`, and its physical level stays unknown.
pub fn lease(
    stamp: ClockStamp,
    session_id: &str,
    controller: BootId,
    state: Snapshot,
    observed: Option<&Observation>,
    permitted: bool,
) -> MicrophonePrivacy {
    let observed_us = observed.map_or(0, |value| value.stamp().at_us);
    let mut expires_at_us = state
        .expires_at()
        .as_micros()
        .min(stamp.at_us.saturating_add(PRIVACY_FRESH_US));
    // An accepted slide observation always has its level, so this is the
    // slide's own bound, and with no slide the publication's.
    if observed.is_some() {
        expires_at_us = expires_at_us.min(observed_us.saturating_add(PRIVACY_FRESH_US));
    }
    MicrophonePrivacy {
        stamp,
        session_id: session_id.to_owned(),
        controller_boot: boot_text(controller),
        microphone_generation: state.microphone_generation(),
        observed_us,
        expires_at_us,
        permitted,
        physical_muted: observed.and_then(Observation::physical_muted),
        no_slide: matches!(observed, Some(Observation::NoSlide(_))),
    }
}

/// The receipt onboarding's privacy step takes: proof of the physical switch,
/// so only a slide's observation gives one. A lamp with no slide has no
/// reading to give (#1802's step is then not available; #2086's no-slide).
fn receipt(
    observation: &Observation,
    controls_session: &str,
) -> Option<crate::wire::PrivacyReceipt> {
    match observation {
        Observation::Slide(physical) => Some(crate::wire::PrivacyReceipt {
            controls_session: controls_session.to_owned(),
            physical: physical.clone(),
        }),
        Observation::NoSlide(_) => None,
    }
}

/// How long after the worker starts its reads may still resync the fence's
/// order: its first second (the first builder on #2244). Controls'
/// publisher finds a new subscriber within 5 ms (`selected_bus`), and with
/// no datagram for twice `controls/state`'s declared 100 ms the bus says
/// its publisher is late and the worker ends, except during an enabled
/// source-expiry ride bounded independently by [`RIDE_US`].
const RESYNC_FOR_US: u64 = 1_000_000;

/// Whether the next message read resyncs the fence's order
/// ([`SwitchFence::resync`]): none has come as a datagram yet, and the
/// worker started under [`RESYNC_FOR_US`] ago. After either, a gap fails
/// closed as before, datagrams or not.
fn resyncs(datagrams: u64, began_us: u64, now_us: u64) -> bool {
    datagrams == 0 && now_us.saturating_sub(began_us) < RESYNC_FOR_US
}

fn serve(
    channels: &mut WorkerChannels,
    controller: BootId,
    root: &Path,
    route: Route,
    ride: bool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let clock = lamp_controls::runtime::clock_id(None)?;
    let bus = lamp_controls::privacy::selected_bus(Bus::new(root)?);
    let mut publisher = bus.publisher_declared(
        MicrophonePrivacy::TOPIC,
        &MicrophonePrivacy::declaration(),
        "voice",
    )?;
    // A reading only late is told so with the switch (#9142): it reaches
    // this worker in its cleared environment (`worker_command`).
    let late = crate::privacy_gap::late_told_from_environment();
    // A test can turn it on for its own worker ([`tests::LATE_TOLD`]).
    #[cfg(test)]
    let late = late || tests::late_told();
    let mut fence = SwitchFence::for_route(clock.clone(), route).telling_late(late);
    let mut guard = BoundaryGuard::new(controller, MonoTime::from_micros(lamp_ipc::monotonic_us()));
    let mut gate = CaptureLeaseGate::default();
    let mut gap = SourceGap::new(ride);
    let mut last: Option<Observation> = None;
    let mut published_at = None;
    let mut previous_permission = None;
    let mut granted = false;
    let mut sequence = 0u64;
    // A granting lease's lapse is ridden too with the switch (#5611): it
    // reaches this worker in its cleared environment (`worker_command`).
    let mut lapse =
        DeniedLapse::riding_granting(crate::privacy_gap::rides_stall_from_environment())
            .telling_late(late);
    // A test can make the worker's own setup slow ([`tests::SETUP_TAKES`]).
    #[cfg(test)]
    tests::pause_setup();
    // Subscribed last, just before Ready and the first read: from here on
    // Controls' publisher queues each state for this worker (it finds the
    // socket within its 5 ms rescan). Subscribed first, the worker's own
    // setup counted against the first state's 50 ms freshness, and a slow
    // start (a cold lamp's file work, a loaded host) read a state already
    // stale first and ended on it, `publisher/clock/order changed`, before
    // its first reading, with fresh ones queued right behind it.
    let mut subscriber = switch_subscriber(&bus)?;
    let began = lamp_ipc::monotonic_us();
    // A test judges only a run in which the host held neither this worker
    // nor its Controls up ([`tests::worker_seen`]).
    #[cfg(test)]
    tests::worker_seen(began);
    channels.control.send(WorkerEvent::Ready)?;
    // A test can hold this worker up once just after its Ready
    // ([`tests::STALL_AFTER_READY`]).
    #[cfg(test)]
    tests::stall_after_ready();
    loop {
        #[cfg(test)]
        tests::worker_seen(lamp_ipc::monotonic_us());
        if !authority(channels, &mut guard, &mut lapse)? {
            return Ok(());
        }
        let now = lamp_ipc::monotonic_us();
        // Expiry wins even if a fresh reading is queued after the deadline.
        gap.check(now)?;
        // A lapsed Denied-only authority is ridden, nothing published, until
        // a fresh one (#4332); any other lapse ends the worker as before.
        look(&mut lapse, guard.state(), began, now)?;
        let mut empty = false;
        for _ in 0..DRAIN_LIMIT {
            let before = counters(&subscriber);
            // Until the first datagram, in the worker's first second, the
            // order begins again with each message ([`resyncs`]).
            let resync = resyncs(
                subscriber.statistics().datagrams,
                began,
                lamp_ipc::monotonic_us(),
            );
            let message = subscriber.recv(Duration::ZERO).map_err(unreadable)?;
            if before != counters(&subscriber) {
                return Err(unreadable("invalid Controls message discarded"));
            }
            let Some(message) = message else {
                empty = true;
                break;
            };
            let now = lamp_ipc::monotonic_us();
            #[cfg(test)]
            tests::worker_seen(now);
            if resync {
                fence.resync();
            }
            let permitted = granted
                && guard
                    .state()
                    .is_some_and(|state| state.microphone_permission() == Permission::Allowed);
            // With the ride on and capture granted, a state whose reading is
            // stale or has no level is ridden as a missing one (#7224):
            // nothing heard, the last reading kept, the bound unchanged.
            // Otherwise the fence refuses it and the worker ends, as before.
            let reading = if ride && permitted {
                fence.observe_riding(&message, now, wall_ms())
            } else {
                fence
                    .observe(&message, now, wall_ms())
                    .map(Reading::Observed)
            }
            .map_err(unreadable)?;
            let observed = match reading {
                Reading::Observed(observed) => observed,
                Reading::Stale => {
                    let event = gap.stale(
                        last.as_ref().map(|value| value.stamp().at_us),
                        permitted,
                        now,
                    )?;
                    gate.physical.close();
                    if let Some(event) = event {
                        channels.control.send(event)?;
                    }
                    None
                }
            };
            // With no slide each new publication is fed as not muted, so the
            // owner's gate, generation and Denied-while-muted rules run as
            // for a slide read open: only the controller closes it.
            if let Some(value) = observed {
                let muted = value.muted().map_err(unreadable)?;
                let acquired = value.stamp();
                if let Some(event) = gap.before_observation(
                    last.as_ref().map(|value| value.stamp().at_us),
                    permitted,
                    now,
                )? {
                    gate.physical.close();
                    channels.control.send(event)?;
                }
                gate.observe(acquired.sequence, acquired.at_us, now, muted);
                // Revoke the main owner before any Bus publication/disk work.
                channels.control.send(WorkerEvent::Privacy {
                    acquired_at_us: acquired.at_us,
                    muted,
                    receipt: receipt(&value, &message.header.boot),
                })?;
                last = Some(value);
            }
        }
        if !empty {
            return Err(unreadable("Controls privacy drain overflow"));
        }
        if !ride {
            notices(&mut subscriber).map_err(unreadable)?;
        }
        // Revocation arriving during Bus I/O wins before another lease.
        if !authority(channels, &mut guard, &mut lapse)? {
            return Ok(());
        }
        let now = lamp_ipc::monotonic_us();
        gap.check(now)?;
        // Looked at again after the Bus I/O, at the stamp the lease takes: a
        // board stalled since the first look may have lapsed it (#4332).
        let publishing = publishing(&mut lapse, guard.state(), began, now)?;
        let physical = fresh(last.as_ref(), now);
        if physical.is_none() && now.saturating_sub(began) >= PRIVACY_FRESH_US {
            let since = last
                .as_ref()
                .map_or(began, |value| value.stamp().at_us)
                .saturating_add(PRIVACY_FRESH_US);
            let permitted = granted
                && guard
                    .state()
                    .is_some_and(|state| state.microphone_permission() == Permission::Allowed);
            if let Some(event) = gap.missing(since, permitted, now)? {
                gate.physical.close();
                // Say unavailable before publication/disk work. This survives
                // a delayed coordinator reading recovery in the same batch.
                channels.control.send(event)?;
            }
        }
        // Late can also accompany the first recovered datagram. Evaluate it
        // before clearing the episode; a changed publisher remains fatal.
        if ride
            && subscriber.notices().iter().any(|notice| {
                matches!(notice, Notice::SourceGone)
                    || matches!(notice, Notice::Late) && !gap.active()
            })
        {
            return Err(unreadable("privacy publisher unavailable"));
        }
        if physical.is_some()
            && matches!(
                gate.physical.state(MonoTime::from_micros(now)),
                crate::privacy::PrivacyState::Allowed | crate::privacy::PrivacyState::Muted
            )
        {
            gap.recovered();
        }
        if let Some(state) = publishing {
            let permitted = grants(&gate, state, physical, empty, now);
            let level = physical.and_then(Observation::physical_muted);
            let identity = (permitted, level, state.microphone_generation());
            if previous_permission != Some(identity)
                || published_at.is_none_or(|at| now.saturating_sub(at) >= 10_000)
            {
                sequence = sequence
                    .checked_add(1)
                    .ok_or_else(|| invalid("privacy publisher sequence exhausted"))?;
                let value = lease(
                    ClockStamp {
                        clock_id: clock.clone(),
                        at_us: now,
                        sequence,
                    },
                    publisher.boot(),
                    controller,
                    state,
                    physical,
                    permitted,
                );
                value.check()?;
                publisher.publish_json(now, &value)?;
                granted |= permitted;
                previous_permission = Some(identity);
                published_at = Some(now);
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// How often a lease-freshness test tries again when the host stalled
    /// past PRIVACY_FRESH_US (50 ms) before it could look: an attempt like
    /// that says nothing either way. Twenty, with [`after_a_stall`]'s pause
    /// after each, so the attempts span a busy host's stall rather than a
    /// quarter of a second; a whole-lib run on a loaded Mac stalled five back
    /// to back (#1569, Reviewer-three's row, 30 Oct). A reader or watch that
    /// never finds the lease still fails every attempt. The two
    /// first-second resync tests take the same: with ten tries back to back,
    /// a whole-lib run on this Mac failed the kept-lease one in 2 of 2 runs
    /// (#1569, 30 Oct).
    const STALLED_ATTEMPTS: usize = 20;

    /// The pause after a test's `stalls`-th stalled attempt (1 for the
    /// first): 100 ms, doubling to 1.6 s, so twenty attempts span about 25 s.
    /// With a flat 100 ms they spanned about 3 s, and a whole-lib run on a
    /// loaded Mac stalled all twenty, in the lease watch's test and the
    /// kept-lease one (#1569, Reviewer-two's runs, 31 Oct). An attempt that
    /// passes waits for none of it.
    fn after_a_stall(stalls: usize) -> Duration {
        Duration::from_millis(100 << (stalls.clamp(1, 5) - 1))
    }
    use std::sync::atomic::AtomicU64;

    thread_local! {
        /// How long the privacy worker run on this thread takes over its own
        /// setup in [`serve`]: none unless a test says so.
        pub(super) static SETUP_TAKES: std::cell::Cell<Duration> =
            const { std::cell::Cell::new(Duration::ZERO) };
        /// How long the privacy worker run on this thread is held up once,
        /// just after its Ready in [`serve`]: none unless a test says so.
        /// Per thread, so only that test's own worker stalls (#8466).
        pub(super) static STALL_AFTER_READY: std::cell::Cell<Duration> =
            const { std::cell::Cell::new(Duration::ZERO) };
        /// When the worker on this thread was last seen running in [`serve`]'s
        /// loop (a pass begun, a state read), and the longest it was held up
        /// between two such moments.
        static WORKER_SEEN: std::cell::Cell<(Option<u64>, u64)> =
            const { std::cell::Cell::new((None, 0)) };
        /// The route [`ride_once`] runs its worker and its Controls on, for
        /// the test on this thread: the slide unless it says no slide
        /// (#9142, the sim's route).
        static RIDE_ROUTE: std::cell::Cell<Route> = const { std::cell::Cell::new(Route::Slide) };
        /// `LAMP_PRIVACY_LATE_TOLD` for the worker run on this thread, and
        /// for the one [`ride_once`] starts from it: off unless a test says
        /// so. Per thread, as the process's environment is shared by every
        /// test (#9142).
        pub(super) static LATE_TOLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Whether this thread's worker tells a late reading ([`LATE_TOLD`]).
    pub(super) fn late_told() -> bool {
        LATE_TOLD.with(std::cell::Cell::get)
    }

    /// The worker's own setup taking [`SETUP_TAKES`].
    pub(super) fn pause_setup() {
        let takes = SETUP_TAKES.with(std::cell::Cell::get);
        if !takes.is_zero() {
            thread::sleep(takes);
        }
    }

    /// The worker on this thread held up once after its Ready
    /// ([`STALL_AFTER_READY`]).
    pub(super) fn stall_after_ready() {
        let takes = STALL_AFTER_READY.with(|stall| stall.replace(Duration::ZERO));
        if !takes.is_zero() {
            thread::sleep(takes);
        }
    }

    /// The worker on this thread running at `at_us` ([`WORKER_SEEN`]).
    pub(super) fn worker_seen(at_us: u64) {
        WORKER_SEEN.with(|seen| {
            let (last, most) = seen.get();
            let held = last.map_or(0, |last| at_us.saturating_sub(last));
            seen.set((Some(at_us), most.max(held)));
        });
    }

    /// The longest the worker on this thread was held up in its loop.
    fn worker_held_us() -> u64 {
        WORKER_SEEN.with(std::cell::Cell::get).1
    }

    /// A controller of a new boot, its microphones and camera as given at
    /// `at_us`, as the voice's wait sets both Denied.
    fn controller(
        at_us: u64,
        microphone: Permission,
        camera: Permission,
    ) -> (lamp_turn_owner::Controller, BootId) {
        let boot = crate::process::new_boot().unwrap();
        let at = MonoTime::from_micros(at_us);
        let mut controller = lamp_turn_owner::Controller::new(boot, at);
        controller
            .set_microphone_permission(at, microphone)
            .unwrap();
        controller.set_camera_permission(at, camera).unwrap();
        (controller, boot)
    }

    /// lamp-06c1's cold boot, 30 Oct (#4332, fault A): one pass of the
    /// voice's privacy wait held 890.8 ms with the board on memory (5 major
    /// faults, 6 blocked, 1250 dirty pages), its worker's Denied lease
    /// lapsed, and the worker ended, and the voice with it. Now the lapse is
    /// ridden with nothing published and nothing granted, and the next
    /// authority re-arms it, said once, with how long it lapsed.
    #[test]
    fn a_denied_lease_lapsed_by_a_900_ms_stall_is_ridden_and_re_armed_once() {
        let began = 10_000_000;
        let (mut controller, boot) = controller(began, Permission::Denied, Permission::Denied);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(began));
        let mut lapse = DeniedLapse::default();
        let gate = CaptureLeaseGate::default();
        let first = controller.snapshot(MonoTime::from_micros(began)).unwrap();
        assert!(denied_only(first));
        guard.install(MonoTime::from_micros(began), first).unwrap();
        assert_eq!(
            lapse.look(guard.state(), began, began + 1_000).unwrap(),
            Held::Current
        );
        // Nothing renewed for 900 ms: past the lease's 250 ms it is ridden.
        let mut rode = 0;
        for now in (began + 250_000..=began + 900_000).step_by(10_000) {
            let held = lapse.look(guard.state(), began, now).unwrap();
            assert_eq!(held, Held::Waiting, "at {now}");
            assert!(
                !gate.permitted(guard.state().unwrap(), now),
                "the microphones opened"
            );
            rode += 1;
        }
        assert!(rode > 60);
        let after = began + 900_000;
        let fresh = controller.snapshot(MonoTime::from_micros(after)).unwrap();
        assert!(denied_only(fresh));
        guard.install(MonoTime::from_micros(after), fresh).unwrap();
        let mut lines = Vec::new();
        for now in [after + 200, after + 1_000, after + 2_000] {
            match lapse.look(guard.state(), began, now).unwrap() {
                Held::Rearmed(lapsed_ms) => lines.push(rearmed_line(lapsed_ms)),
                held => assert_eq!(held, Held::Current),
            }
        }
        assert_eq!(
            lines,
            [
                "lamp-voice: privacy worker re-armed its denied lease after 650 ms lapsed (microphones and camera stayed closed)"
            ]
        );
        assert!(!gate.permitted(guard.state().unwrap(), after + 2_000));
    }

    /// The 06c1 journal itself (#4332): after the stall the worker's queue
    /// held the wait's Denied authority already lapsed, and its install
    /// ended the worker with "authority snapshot has expired", exit 1. The
    /// drain now skips it, and the lease held before it lapsed first; the
    /// next fresh one re-arms. One that grants anything still ends it.
    #[test]
    fn a_lapsed_denied_authority_in_the_queue_is_skipped_and_a_granting_one_still_ends() {
        let directory = crate::process::SessionDirectory::create().unwrap();
        let (mut coordinator, mut worker, _input) =
            crate::process::Worker::cooperative_fixture(&directory.path, "privacy");
        let stalled = lamp_ipc::monotonic_us().saturating_sub(1_200_000);
        let (mut denied, boot) = controller(stalled, Permission::Denied, Permission::Denied);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(stalled));
        let mut lapse = DeniedLapse::default();
        let held = denied.snapshot(MonoTime::from_micros(stalled)).unwrap();
        guard.install(MonoTime::from_micros(stalled), held).unwrap();
        let queued = denied
            .snapshot(MonoTime::from_micros(stalled + 100_000))
            .unwrap();
        coordinator
            .channels
            .control
            .send(Control::Authority { snapshot: queued })
            .unwrap();
        let now = lamp_ipc::monotonic_us();
        assert!(authority(&mut worker, &mut guard, &mut lapse).unwrap());
        assert_eq!(guard.state(), Some(held), "a lapsed one is never installed");
        assert_eq!(lapse.since_us, Some(held.expires_at().as_micros()));
        assert_eq!(
            lapse.look(guard.state(), stalled, now).unwrap(),
            Held::Waiting
        );
        let fresh = denied
            .snapshot(MonoTime::from_micros(lamp_ipc::monotonic_us()))
            .unwrap();
        coordinator
            .channels
            .control
            .send(Control::Authority { snapshot: fresh })
            .unwrap();
        assert!(authority(&mut worker, &mut guard, &mut lapse).unwrap());
        assert!(matches!(
            lapse
                .look(guard.state(), stalled, lamp_ipc::monotonic_us())
                .unwrap(),
            Held::Rearmed(ms) if ms >= 900
        ));

        let (mut granting, boot) = controller(stalled, Permission::Allowed, Permission::Denied);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(stalled));
        let queued = granting
            .snapshot(MonoTime::from_micros(stalled + 100_000))
            .unwrap();
        coordinator
            .channels
            .control
            .send(Control::Authority { snapshot: queued })
            .unwrap();
        let error = authority(&mut worker, &mut guard, &mut DeniedLapse::default()).unwrap_err();
        assert_eq!(error.to_string(), "authority snapshot has expired");
        let _ = coordinator.channels.control.send(Control::Stop);
        drop(_input);
        let _ = coordinator.shutdown();
        let _ = std::fs::remove_dir(&directory.path);
    }

    /// `count` renewals from `controller`, the first at `from_us + every_us`
    /// and each `every_us` after, as the conversation loop issues one every
    /// [`crate::coordinator::AUTHORITY_RENEW_US`] (#8466).
    fn renewals(
        controller: &mut lamp_turn_owner::Controller,
        from_us: u64,
        every_us: u64,
        count: u64,
    ) -> Vec<Snapshot> {
        (1..=count)
            .map(|k| {
                controller
                    .snapshot(MonoTime::from_micros(from_us + every_us * k))
                    .unwrap()
            })
            .collect()
    }

    /// Queues each of `snapshots` on the worker's control queue, in order,
    /// as the voice does while the worker alone is stalled; a full socket
    /// fails the test, saying how many it took.
    fn queue(coordinator: &mut crate::process::Worker, snapshots: &[Snapshot]) {
        for (sent, snapshot) in snapshots.iter().enumerate() {
            coordinator
                .channels
                .control
                .send(Control::Authority {
                    snapshot: *snapshot,
                })
                .unwrap_or_else(|error| panic!("the queue took only {sent}: {error}"));
        }
    }

    /// The #8608 row on lamp-06c1, 25 Nov (#8466): a 300 ms `SIGSTOP` of
    /// the privacy worker alone, the voice renewing every 20 ms, left more
    /// than 16 renewals queued, and the drain's 16 ended the worker, exit 1,
    /// and the voice with it. The whole queue is read now, in order: the
    /// lapsed ones ridden, the current ones installed, the newest held, and
    /// the next look re-arms.
    #[test]
    fn a_stall_of_renewals_past_sixteen_is_drained_and_the_newest_installed() {
        let directory = crate::process::SessionDirectory::create().unwrap();
        let (mut coordinator, mut worker, _input) =
            crate::process::Worker::cooperative_fixture(&directory.path, "privacy");
        let stalled = lamp_ipc::monotonic_us().saturating_sub(805_000);
        let (mut granting, boot) = controller(stalled, Permission::Allowed, Permission::Allowed);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(stalled));
        let mut lapse = DeniedLapse::riding_granting(true);
        let held = granting.snapshot(MonoTime::from_micros(stalled)).unwrap();
        guard.install(MonoTime::from_micros(stalled), held).unwrap();
        let queued = renewals(&mut granting, stalled, 20_000, 40);
        queue(&mut coordinator, &queued);
        assert!(authority(&mut worker, &mut guard, &mut lapse).unwrap());
        assert_eq!(guard.state(), queued.last().copied(), "the newest is held");
        assert_eq!(lapse.since_us, Some(held.expires_at().as_micros()));
        assert!(matches!(
            lapse
                .look(guard.state(), stalled, lamp_ipc::monotonic_us())
                .unwrap(),
            Held::Rearmed(ms) if ms >= 300
        ));
        let _ = coordinator.channels.control.send(Control::Stop);
        drop(_input);
        let _ = coordinator.shutdown();
        let _ = std::fs::remove_dir(&directory.path);
    }

    /// Past its bound the queue is the switch unreadable (#8466): a clean
    /// fault, the microphones closed and a fresh worker, never the worker's
    /// exit 1 that ended the voice. Exactly that many still drain. Tested
    /// at a bound of 8: the control socket cannot hold
    /// [`AUTHORITY_DRAIN_MOST`] (it took 117-119 on the Mac).
    #[test]
    fn a_drain_past_its_bound_is_the_switch_unreadable_never_a_crash() {
        const MOST: usize = 8;
        let directory = crate::process::SessionDirectory::create().unwrap();
        let (mut coordinator, mut worker, _input) =
            crate::process::Worker::cooperative_fixture(&directory.path, "privacy");
        let began = lamp_ipc::monotonic_us().saturating_sub(5_000);
        let (mut denied, boot) = controller(began, Permission::Denied, Permission::Denied);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(began));
        let mut lapse = DeniedLapse::default();
        let over = MOST as u64 + 1;
        queue(&mut coordinator, &renewals(&mut denied, began, 1, over));
        let error = drain_authority(&mut worker, &mut guard, &mut lapse, MOST).unwrap_err();
        assert!(error.is::<Unreadable>(), "not a clean fault: {error}");
        assert_eq!(error.to_string(), "privacy authority drain overflow");
        let queued = renewals(&mut denied, began + over, 1, MOST as u64);
        queue(&mut coordinator, &queued);
        assert!(drain_authority(&mut worker, &mut guard, &mut lapse, MOST).unwrap());
        assert_eq!(guard.state(), queued.last().copied());
        let _ = coordinator.channels.control.send(Control::Stop);
        drop(_input);
        let _ = coordinator.shutdown();
        let _ = std::fs::remove_dir(&directory.path);
    }

    /// A mute the voice queued behind a stall of renewals is installed
    /// before any lease (#8466): the drain reads to the end, so an older
    /// Allowed is never what the worker publishes from, and it grants
    /// nothing.
    #[test]
    fn a_revocation_queued_behind_a_stall_of_renewals_is_installed_before_any_lease() {
        let directory = crate::process::SessionDirectory::create().unwrap();
        let (mut coordinator, mut worker, _input) =
            crate::process::Worker::cooperative_fixture(&directory.path, "privacy");
        let stalled = lamp_ipc::monotonic_us().saturating_sub(810_000);
        let (mut granting, boot) = controller(stalled, Permission::Allowed, Permission::Denied);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(stalled));
        let mut lapse = DeniedLapse::riding_granting(true);
        let held = granting.snapshot(MonoTime::from_micros(stalled)).unwrap();
        guard.install(MonoTime::from_micros(stalled), held).unwrap();
        let mut queued = renewals(&mut granting, stalled, 20_000, 40);
        let muted_at = MonoTime::from_micros(stalled + 805_000);
        granting
            .set_microphone_permission(muted_at, Permission::Denied)
            .unwrap();
        let mute = granting.snapshot(muted_at).unwrap();
        assert_eq!(mute.microphone_permission(), Permission::Denied);
        queued.push(mute);
        queue(&mut coordinator, &queued);
        assert!(authority(&mut worker, &mut guard, &mut lapse).unwrap());
        let state = guard.state().unwrap();
        assert_eq!(state, mute, "the mute is held, not an Allowed before it");
        assert_eq!(state.microphone_permission(), Permission::Denied);
        let now = lamp_ipc::monotonic_us();
        let mut gate = CaptureLeaseGate::default();
        let observed = Observation::NoSlide(read_open(&mut gate, now - 100_000, now));
        assert!(
            !grants(&gate, state, Some(&observed), true, now),
            "the microphones opened behind a queued mute"
        );
        let _ = coordinator.channels.control.send(Control::Stop);
        drop(_input);
        let _ = coordinator.shutdown();
        let _ = std::fs::remove_dir(&directory.path);
    }

    /// A Stop the voice queued behind a stall of renewals, when it ended the
    /// conversation in the stall, still stops the worker (#8466): read past
    /// the renewals, not an overflow exit.
    #[test]
    fn a_stop_queued_behind_a_stall_of_renewals_still_stops() {
        let directory = crate::process::SessionDirectory::create().unwrap();
        let (mut coordinator, mut worker, _input) =
            crate::process::Worker::cooperative_fixture(&directory.path, "privacy");
        let stalled = lamp_ipc::monotonic_us().saturating_sub(805_000);
        let (mut granting, boot) = controller(stalled, Permission::Allowed, Permission::Allowed);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(stalled));
        let mut lapse = DeniedLapse::riding_granting(true);
        let held = granting.snapshot(MonoTime::from_micros(stalled)).unwrap();
        guard.install(MonoTime::from_micros(stalled), held).unwrap();
        queue(
            &mut coordinator,
            &renewals(&mut granting, stalled, 20_000, 40),
        );
        coordinator.channels.control.send(Control::Stop).unwrap();
        assert!(!authority(&mut worker, &mut guard, &mut lapse).unwrap());
        drop(_input);
        let _ = coordinator.shutdown();
        let _ = std::fs::remove_dir(&directory.path);
    }

    /// Reading the whole queue does not weaken the guard's latch (#8466): a
    /// snapshot that goes back a revision, deep in a drained queue, still
    /// ends the worker, as one near the front always did.
    #[test]
    fn a_regressing_snapshot_deep_in_a_drained_queue_still_ends_the_worker() {
        let directory = crate::process::SessionDirectory::create().unwrap();
        let (mut coordinator, mut worker, _input) =
            crate::process::Worker::cooperative_fixture(&directory.path, "privacy");
        let began = lamp_ipc::monotonic_us().saturating_sub(70_000);
        let (mut granting, boot) = controller(began, Permission::Allowed, Permission::Denied);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(began));
        let mut lapse = DeniedLapse::riding_granting(true);
        let mut queued = renewals(&mut granting, began, 2_000, 30);
        queued[24] = queued[10];
        queue(&mut coordinator, &queued);
        let error = authority(&mut worker, &mut guard, &mut lapse).unwrap_err();
        assert_eq!(
            error.to_string(),
            "authority revision is not newer than the installed revision"
        );
        assert_eq!(guard.state(), Some(queued[23]), "nothing past it installed");
        let _ = coordinator.channels.control.send(Control::Stop);
        drop(_input);
        let _ = coordinator.shutdown();
        let _ = std::fs::remove_dir(&directory.path);
    }

    /// The drain's bound covers the longest ride (#8466): a worker stalled
    /// alone through a lease and the whole lapse ride finds about one
    /// renewal per [`crate::coordinator::AUTHORITY_RENEW_US`] queued, and
    /// the bound holds twice that, room for the event publishes on top.
    #[test]
    fn the_authority_drain_covers_the_longest_ridden_lapse() {
        use crate::coordinator::AUTHORITY_RENEW_US;
        use lamp_turn_owner::MAX_AUTHORITY_LEASE_US;
        assert_eq!(AUTHORITY_RENEW_US, 20_000);
        assert!(
            AUTHORITY_DRAIN_MOST as u64 * AUTHORITY_RENEW_US
                >= 2 * (DENIED_LAPSE_MOST_US + MAX_AUTHORITY_LEASE_US),
            "the drain of {AUTHORITY_DRAIN_MOST} is shorter than the ride"
        );
        assert_eq!(
            AUTHORITY_DRAIN_MOST as u64,
            4 * (DENIED_LAPSE_MOST_US + MAX_AUTHORITY_LEASE_US).div_ceil(AUTHORITY_RENEW_US)
        );
    }

    /// A gate read open, steady past the gate's 60 ms, from `from_us` to
    /// `to_us` every 10 ms, and the last stamp it read.
    fn read_open(gate: &mut CaptureLeaseGate, from_us: u64, to_us: u64) -> ClockStamp {
        let mut sequence = 0;
        let mut at = from_us;
        loop {
            sequence += 1;
            gate.observe(sequence, at, at, false);
            if at >= to_us {
                return ClockStamp {
                    clock_id: "test".into(),
                    at_us: at,
                    sequence,
                };
            }
            at += 10_000;
        }
    }

    /// #5611, lamp-06c1 at 21:30:02 on 6 Nov: the voice's processes stalled
    /// 120-132 ms together during an SD log flush, the worker's lease, which
    /// grants the microphones during playback, lapsed, and the worker ended
    /// on "privacy controller lease expired", exit 1. With
    /// `LAMP_PRIVACY_RIDES_STALL=on` the lapse is ridden as a Denied one is:
    /// nothing published, nothing granted, and the next authority re-arms
    /// it. Off, it still ends the worker at once, as before.
    #[test]
    fn a_granting_lease_lapsed_by_a_300_ms_stall_is_ridden_closed_and_rearms() {
        let began = 10_000_000;
        let (mut controller, boot) = controller(began, Permission::Allowed, Permission::Allowed);
        let held = controller.snapshot(MonoTime::from_micros(began)).unwrap();
        assert!(!denied_only(held));
        let expired = held.expires_at().as_micros();
        let stalled = expired + 300_000;
        // Off: as before the switch.
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(began));
        guard.install(MonoTime::from_micros(began), held).unwrap();
        let mut off = DeniedLapse::riding_granting(false);
        let error = off.look(guard.state(), began, stalled).unwrap_err();
        assert_eq!(error.to_string(), "privacy controller lease expired");
        assert!(publishing(&mut off, guard.state(), began, stalled).is_err());
        // On: ridden, closed.
        let mut gate = CaptureLeaseGate::default();
        read_open(&mut gate, began, began + 100_000);
        assert!(gate.permitted(held, began + 100_000), "granted before");
        let mut lapse = DeniedLapse::riding_granting(true);
        assert_eq!(
            lapse.look(guard.state(), began, began + 100_000).unwrap(),
            Held::Current
        );
        for now in (expired..=stalled).step_by(10_000) {
            assert_eq!(
                lapse.look(guard.state(), began, now).unwrap(),
                Held::Waiting
            );
            assert_eq!(
                publishing(&mut lapse, guard.state(), began, now).unwrap(),
                None,
                "published at {now}"
            );
            assert!(
                !gate.permitted(held, now),
                "the microphones opened at {now}"
            );
        }
        // Ridden up to its bound, 1.5 s from the expiry.
        let mut longest = DeniedLapse::riding_granting(true);
        assert_eq!(
            longest
                .look(guard.state(), began, expired + DENIED_LAPSE_MOST_US - 1)
                .unwrap(),
            Held::Waiting
        );
        let fresh = controller.snapshot(MonoTime::from_micros(stalled)).unwrap();
        guard
            .install(MonoTime::from_micros(stalled), fresh)
            .unwrap();
        assert_eq!(
            lapse.look(guard.state(), began, stalled + 1_000).unwrap(),
            Held::Rearmed(301)
        );
        assert_eq!(
            lapse.look(guard.state(), began, stalled + 2_000).unwrap(),
            Held::Current
        );
        assert_eq!(
            rearmed_granting_line(301),
            "lamp-voice: privacy worker re-armed its lease after 301 ms lapsed in a stall (nothing was published meanwhile; microphones and camera stayed closed)"
        );
    }

    /// The bound holds with the switch on (#5611): a granting lapse ridden
    /// to 1.5 s from its expiry ends the worker there, as it would at once
    /// with the switch off, and so does one the drain finds that old.
    #[test]
    fn a_granting_lapse_past_1_5_s_still_ends_the_worker() {
        let began = 10_000_000;
        let (mut controller, boot) = controller(began, Permission::Allowed, Permission::Denied);
        let held = controller.snapshot(MonoTime::from_micros(began)).unwrap();
        let expired = held.expires_at().as_micros();
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(began));
        guard.install(MonoTime::from_micros(began), held).unwrap();
        let mut lapse = DeniedLapse::riding_granting(true);
        let error = lapse
            .look(guard.state(), began, expired + DENIED_LAPSE_MOST_US)
            .unwrap_err();
        assert_eq!(error.to_string(), "privacy controller lease expired");
        let mut hung = DeniedLapse::riding_granting(true);
        assert!(
            hung.look(guard.state(), began, expired + 1_800_000)
                .is_err()
        );
        assert!(
            publishing(&mut hung, guard.state(), began, expired + 1_800_000).is_err(),
            "the second look ends it too"
        );
    }

    /// The first builder's case 1 on #5611: a stall with a renewal already
    /// queued lands in the drain, not in `look`. The renewal that lapsed in
    /// the queue grants the microphones; off, it ends the worker with
    /// "authority snapshot has expired", as before; on, it is skipped, the
    /// lapse is ridden from the held lease's expiry, and the fresh one after
    /// it re-arms.
    #[test]
    fn a_granting_authority_lapsed_in_the_queue_is_skipped_and_ridden_with_the_switch() {
        let directory = crate::process::SessionDirectory::create().unwrap();
        let (mut coordinator, mut worker, _input) =
            crate::process::Worker::cooperative_fixture(&directory.path, "privacy");
        let stalled = lamp_ipc::monotonic_us().saturating_sub(600_000);
        let (mut granting, boot) = controller(stalled, Permission::Allowed, Permission::Allowed);
        let held = granting.snapshot(MonoTime::from_micros(stalled)).unwrap();
        for on in [false, true] {
            let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(stalled));
            guard.install(MonoTime::from_micros(stalled), held).unwrap();
            let queued = granting
                .snapshot(MonoTime::from_micros(stalled + 100_000))
                .unwrap();
            coordinator
                .channels
                .control
                .send(Control::Authority { snapshot: queued })
                .unwrap();
            let mut lapse = DeniedLapse::riding_granting(on);
            let drained = authority(&mut worker, &mut guard, &mut lapse);
            if !on {
                assert_eq!(
                    drained.unwrap_err().to_string(),
                    "authority snapshot has expired"
                );
                continue;
            }
            assert!(drained.unwrap());
            assert_eq!(guard.state(), Some(held), "a lapsed one is never installed");
            assert_eq!(lapse.since_us, Some(held.expires_at().as_micros()));
            let now = lamp_ipc::monotonic_us();
            assert_eq!(
                lapse.look(guard.state(), stalled, now).unwrap(),
                Held::Waiting
            );
            assert_eq!(
                publishing(&mut lapse, guard.state(), stalled, now).unwrap(),
                None
            );
            let fresh = granting
                .snapshot(MonoTime::from_micros(lamp_ipc::monotonic_us()))
                .unwrap();
            coordinator
                .channels
                .control
                .send(Control::Authority { snapshot: fresh })
                .unwrap();
            assert!(authority(&mut worker, &mut guard, &mut lapse).unwrap());
            assert!(matches!(
                lapse
                    .look(guard.state(), stalled, lamp_ipc::monotonic_us())
                    .unwrap(),
                Held::Rearmed(ms) if ms >= 300
            ));
        }
        let _ = coordinator.channels.control.send(Control::Stop);
        drop(_input);
        let _ = coordinator.shutdown();
        let _ = std::fs::remove_dir(&directory.path);
    }

    /// #5611, Jarvis's P3: with the switch off the journal is #4332's,
    /// byte for byte. A granting lease lapsed, a Denied authority that
    /// lapsed in the queue is skipped, and a fresh one installs in the same
    /// drain: the re-arm says "re-armed its denied lease", never the
    /// switch's line.
    #[test]
    fn with_the_switch_off_a_re_arm_after_a_skipped_denied_authority_says_the_old_line() {
        let directory = crate::process::SessionDirectory::create().unwrap();
        let (mut coordinator, mut worker, _input) =
            crate::process::Worker::cooperative_fixture(&directory.path, "privacy");
        let stalled = lamp_ipc::monotonic_us().saturating_sub(600_000);
        let (mut owner, boot) = controller(stalled, Permission::Allowed, Permission::Allowed);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(stalled));
        let held = owner.snapshot(MonoTime::from_micros(stalled)).unwrap();
        assert!(!denied_only(held));
        guard.install(MonoTime::from_micros(stalled), held).unwrap();
        let at = MonoTime::from_micros(stalled + 100_000);
        owner
            .set_microphone_permission(at, Permission::Denied)
            .unwrap();
        owner.set_camera_permission(at, Permission::Denied).unwrap();
        let queued = owner.snapshot(at).unwrap();
        assert!(denied_only(queued));
        let fresh = owner
            .snapshot(MonoTime::from_micros(lamp_ipc::monotonic_us()))
            .unwrap();
        for snapshot in [queued, fresh] {
            coordinator
                .channels
                .control
                .send(Control::Authority { snapshot })
                .unwrap();
        }
        let mut lapse = DeniedLapse::riding_granting(false);
        assert!(authority(&mut worker, &mut guard, &mut lapse).unwrap());
        assert_eq!(guard.state(), Some(fresh));
        let Held::Rearmed(lapsed_ms) = lapse
            .look(guard.state(), stalled, lamp_ipc::monotonic_us())
            .unwrap()
        else {
            panic!("not re-armed");
        };
        assert_eq!(lapse.rearmed(lapsed_ms), rearmed_line(lapsed_ms));
        let _ = coordinator.channels.control.send(Control::Stop);
        drop(_input);
        let _ = coordinator.shutdown();
        let _ = std::fs::remove_dir(&directory.path);
    }

    /// The first builder's case 3 on #5611: the re-arm reads the switch and
    /// the mute fresh. Granted, then a stall, the slide closed in it, then
    /// the renewal: the re-armed lease grants nothing, from no stale grant.
    /// The same with the software mute set in the stall instead: its fresh
    /// authority denies the microphones and the camera, and the lease says
    /// not permitted. With the switch off the stall ended the worker first.
    #[test]
    fn a_re_arm_after_a_stall_reads_the_slide_and_the_mute_fresh() {
        let began = 10_000_000;
        for software in [false, true] {
            let (mut controller, boot) =
                controller(began, Permission::Allowed, Permission::Allowed);
            let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(began));
            let held = controller.snapshot(MonoTime::from_micros(began)).unwrap();
            guard.install(MonoTime::from_micros(began), held).unwrap();
            let mut gate = CaptureLeaseGate::default();
            let stamp = read_open(&mut gate, began, began + 100_000);
            let observed = Observation::NoSlide(stamp.clone());
            assert!(grants(&gate, held, Some(&observed), true, began + 100_000));
            let stalled = held.expires_at().as_micros() + 300_000;
            let mut off = DeniedLapse::riding_granting(false);
            assert!(off.look(guard.state(), began, stalled).is_err());
            let mut lapse = DeniedLapse::riding_granting(true);
            assert_eq!(
                lapse.look(guard.state(), began, stalled).unwrap(),
                Held::Waiting
            );
            // In the stall: the slide closed, or the software mute.
            if software {
                controller
                    .set_microphone_permission(MonoTime::from_micros(stalled), Permission::Denied)
                    .unwrap();
                controller
                    .set_camera_permission(MonoTime::from_micros(stalled), Permission::Denied)
                    .unwrap();
            } else {
                gate.observe(stamp.sequence + 1, stalled - 50_000, stalled, true);
            }
            let renewal = controller.snapshot(MonoTime::from_micros(stalled)).unwrap();
            guard
                .install(MonoTime::from_micros(stalled), renewal)
                .unwrap();
            let now = stalled + 1_000;
            assert!(matches!(
                lapse.look(guard.state(), began, now).unwrap(),
                Held::Rearmed(_)
            ));
            let state = publishing(&mut lapse, guard.state(), began, now)
                .unwrap()
                .expect("published from the renewal");
            let fresh = ClockStamp {
                clock_id: "test".into(),
                at_us: now - 1_000,
                sequence: stamp.sequence + 2,
            };
            if !software {
                gate.observe(fresh.sequence, fresh.at_us, now, false);
            }
            let observed = Observation::NoSlide(fresh);
            for at in [now, now + 10_000, now + 40_000] {
                let permitted = grants(&gate, state, Some(&observed), true, at);
                assert!(
                    !permitted,
                    "a stale grant at {at} (software mute {software})"
                );
            }
            let value = lease(
                ClockStamp {
                    clock_id: "test".into(),
                    at_us: now,
                    sequence: 9,
                },
                "0123456789abcdef",
                boot,
                state,
                Some(&observed),
                grants(&gate, state, Some(&observed), true, now),
            );
            assert!(!value.permitted);
            if software {
                assert!(!state.camera_allowed(MonoTime::from_micros(now)));
            }
        }
    }

    /// Only a lease that grants nothing is ridden (#4332): a lapse of one
    /// that grants the microphones or the camera, or leaves either unknown,
    /// ends the worker at its expiry as before, so do no authority by the
    /// end of its own ride and a Denied lapse past its bound (a voice gone).
    #[test]
    fn a_lapse_of_a_lease_that_grants_anything_or_past_its_bound_still_ends_the_worker() {
        let began = 10_000_000;
        for (microphone, camera) in [
            (Permission::Allowed, Permission::Denied),
            (Permission::Denied, Permission::Allowed),
            (Permission::Unknown, Permission::Denied),
            (Permission::Denied, Permission::Unknown),
        ] {
            let (mut controller, _) = controller(began, microphone, camera);
            let state = controller.snapshot(MonoTime::from_micros(began)).unwrap();
            assert!(!denied_only(state));
            let mut lapse = DeniedLapse::default();
            assert_eq!(
                lapse.look(Some(state), began, began + 249_999).unwrap(),
                Held::Current
            );
            let error = lapse.look(Some(state), began, began + 250_000).unwrap_err();
            assert_eq!(error.to_string(), "privacy controller lease expired");
        }
        let mut lapse = DeniedLapse::default();
        assert_eq!(
            lapse.look(None, began, began + 249_999).unwrap(),
            Held::Waiting
        );
        assert!(
            lapse
                .look(
                    None,
                    began,
                    began + FIRST_AUTHORITY_US + DENIED_LAPSE_MOST_US
                )
                .is_err()
        );
        let (mut controller, _) = controller(began, Permission::Denied, Permission::Denied);
        let state = controller.snapshot(MonoTime::from_micros(began)).unwrap();
        let expired = state.expires_at().as_micros();
        let mut lapse = DeniedLapse::default();
        assert_eq!(
            lapse
                .look(Some(state), began, expired + DENIED_LAPSE_MOST_US - 1)
                .unwrap(),
            Held::Waiting
        );
        assert!(
            lapse
                .look(Some(state), began, expired + DENIED_LAPSE_MOST_US)
                .is_err()
        );
    }

    /// lamp-06c1's cold boot, boot 6 (#4332): the voice's main thread
    /// stalled ~0.67 s before the worker's first authority reached it, the
    /// worker ended on "privacy controller lease expired" 250 ms after its
    /// start, and the voice's renewal after the gate found it gone. No
    /// authority yet grants nothing, so it is ridden as a Denied-only lapse
    /// from 250 ms after the start, nothing published, up to 1.5 s more.
    #[test]
    fn no_authority_yet_is_ridden_from_the_first_lapse_up_to_its_bound() {
        let began = 10_000_000;
        let lapsed = began + FIRST_AUTHORITY_US;
        let mut lapse = DeniedLapse::default();
        for now in [lapsed - 1, lapsed, lapsed + DENIED_LAPSE_MOST_US - 1] {
            assert_eq!(lapse.look(None, began, now).unwrap(), Held::Waiting);
            assert_eq!(publishing(&mut lapse, None, began, now).unwrap(), None);
        }
        let error = lapse
            .look(None, began, lapsed + DENIED_LAPSE_MOST_US)
            .unwrap_err();
        assert_eq!(error.to_string(), "privacy controller lease expired");
        // A late look starts the ride at the lapse, not at the look.
        let mut lapse = DeniedLapse::default();
        assert!(
            lapse
                .look(None, began, lapsed + DENIED_LAPSE_MOST_US)
                .is_err()
        );
    }

    /// A Denied authority that comes while no authority yet is ridden
    /// re-arms the worker at once, Denied, and is published as it came; one
    /// that came already lapsed keeps it closed under the same bound.
    #[test]
    fn a_denied_authority_during_the_first_ride_re_arms_it_at_once_as_denied() {
        let began = 10_000_000;
        let lapsed = began + FIRST_AUTHORITY_US;
        let at = lapsed + 420_000;
        let (mut controller, boot) = controller(began, Permission::Denied, Permission::Denied);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(began));
        let mut lapse = DeniedLapse::default();
        assert_eq!(
            look(&mut lapse, guard.state(), began, at - 1).unwrap(),
            Held::Waiting
        );
        let stale = controller
            .snapshot(MonoTime::from_micros(began + 1_000))
            .unwrap();
        assert!(stale.expires_at().as_micros() <= at);
        assert_eq!(
            publishing(&mut lapse, Some(stale), began, at).unwrap(),
            None,
            "a lapsed Denied authority opened the ride"
        );
        let fresh = controller.snapshot(MonoTime::from_micros(at)).unwrap();
        guard.install(MonoTime::from_micros(at), fresh).unwrap();
        assert_eq!(
            lapse.look(guard.state(), began, at).unwrap(),
            Held::Rearmed(420)
        );
        assert_eq!(
            publishing(&mut lapse, guard.state(), began, at + 1).unwrap(),
            Some(fresh)
        );
        let state = guard.state().unwrap();
        assert_eq!(state.microphone_permission(), Permission::Denied);
        assert_eq!(state.camera_permission(), Permission::Denied);
    }

    /// A lapsed lease that grants the microphones or the camera, or leaves
    /// either unknown, ends the worker at once even while no authority yet
    /// is ridden (Jarvis on #4992): only a lease that grants nothing joins
    /// the first ride, and the ride's bound is not reached.
    #[test]
    fn a_lapsed_granting_authority_during_the_first_ride_ends_the_worker_at_once() {
        let began = 10_000_000;
        let lapsed = began + FIRST_AUTHORITY_US;
        let at = lapsed + 420_000;
        for (microphone, camera) in [
            (Permission::Allowed, Permission::Denied),
            (Permission::Denied, Permission::Allowed),
            (Permission::Unknown, Permission::Denied),
            (Permission::Denied, Permission::Unknown),
        ] {
            let (mut controller, _) = controller(began, microphone, camera);
            let mut lapse = DeniedLapse::default();
            assert_eq!(
                look(&mut lapse, None, began, at - 1).unwrap(),
                Held::Waiting
            );
            let stale = controller
                .snapshot(MonoTime::from_micros(began + 1_000))
                .unwrap();
            assert!(!denied_only(stale));
            assert!(stale.expires_at().as_micros() <= at);
            assert!(at < lapsed + DENIED_LAPSE_MOST_US);
            let error = lapse.look(Some(stale), began, at).unwrap_err();
            assert_eq!(error.to_string(), "privacy controller lease expired");
            let mut lapse = DeniedLapse::default();
            assert_eq!(
                look(&mut lapse, None, began, at - 1).unwrap(),
                Held::Waiting
            );
            let error = publishing(&mut lapse, Some(stale), began, at).unwrap_err();
            assert_eq!(error.to_string(), "privacy controller lease expired");
        }
    }

    /// The pass's first look comes before its Bus I/O (Reviewer-three on
    /// #4647): a board stalled in that I/O lapses the Denied lease after the
    /// look said Current. Published from that look, the lease carried the
    /// lapsed expiry and failed its own check, "invalid microphone privacy
    /// lease", and the worker ended. The publish now looks again, rides the
    /// lapse with nothing published, and re-arms at the next authority.
    #[test]
    fn a_denied_lease_lapsed_between_the_two_looks_is_ridden_not_published() {
        let began = 10_000_000;
        let (mut controller, boot) = controller(began, Permission::Denied, Permission::Denied);
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(began));
        let mut lapse = DeniedLapse::default();
        let first = controller.snapshot(MonoTime::from_micros(began)).unwrap();
        guard.install(MonoTime::from_micros(began), first).unwrap();
        assert_eq!(
            look(&mut lapse, guard.state(), began, began + 1_000).unwrap(),
            Held::Current
        );
        // What the worker publishes from the pass's decision, checked as
        // the publish checks it.
        let publish = |state, at_us| {
            lease(
                ClockStamp {
                    clock_id: "test-clock".into(),
                    at_us,
                    sequence: 1,
                },
                "0123456789abcdef",
                boot,
                state,
                None,
                false,
            )
            .check()
        };
        // The Bus I/O held 900 ms: the lease lapsed after the first look.
        let now = began + 900_000;
        let published = publishing(&mut lapse, guard.state(), began, now).unwrap();
        if let Some(state) = published {
            publish(state, now).unwrap();
        }
        assert_eq!(published, None, "a lapsed lease was published");
        assert_eq!(
            look(&mut lapse, guard.state(), began, now + 2_000).unwrap(),
            Held::Waiting
        );
        let fresh = controller
            .snapshot(MonoTime::from_micros(now + 3_000))
            .unwrap();
        guard
            .install(MonoTime::from_micros(now + 3_000), fresh)
            .unwrap();
        assert_eq!(
            publishing(&mut lapse, guard.state(), began, now + 4_000).unwrap(),
            Some(fresh)
        );
        publish(fresh, now + 4_000).unwrap();
    }

    /// A lease that grants anything and lapses between the two looks still
    /// ends the worker, at the second look, as at the first.
    #[test]
    fn a_granting_lease_lapsed_between_the_two_looks_still_ends_the_worker() {
        let began = 10_000_000;
        for (microphone, camera) in [
            (Permission::Allowed, Permission::Denied),
            (Permission::Denied, Permission::Allowed),
        ] {
            let (mut controller, boot) = controller(began, microphone, camera);
            let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(began));
            let mut lapse = DeniedLapse::default();
            let state = controller.snapshot(MonoTime::from_micros(began)).unwrap();
            guard.install(MonoTime::from_micros(began), state).unwrap();
            assert_eq!(
                look(&mut lapse, guard.state(), began, began + 1_000).unwrap(),
                Held::Current
            );
            let error = publishing(&mut lapse, guard.state(), began, began + 900_000).unwrap_err();
            assert_eq!(error.to_string(), "privacy controller lease expired");
        }
    }

    #[test]
    fn source_expiry_is_ridden_only_when_enabled_after_permission() {
        for (on, permitted) in [(false, true), (true, false), (false, false)] {
            let error = SourceGap::new(on)
                .missing(100_000, permitted, 100_000)
                .unwrap_err();
            assert!(error.is::<Unreadable>());
        }
        let mut gap = SourceGap::new(true);
        assert!(matches!(
            gap.missing(100_000, true, 102_000).unwrap(),
            Some(WorkerEvent::PrivacyUnavailable { since_us: 100_000 })
        ));
        assert!(gap.missing(120_000, true, 122_000).unwrap().is_none());
        assert!(gap.check(100_000 + RIDE_US - 1).is_ok());
        assert!(gap.check(100_000 + RIDE_US).is_err());
        assert!(gap.check(100_000 + RIDE_US + 1).is_err());
        // A reader first scheduled after the entire budget cannot restart it.
        assert!(
            SourceGap::new(true)
                .missing(100_000, true, 100_000 + RIDE_US)
                .is_err()
        );
    }

    #[test]
    fn only_recovery_finishes_the_source_episode_and_allows_a_new_one() {
        let mut gap = SourceGap::new(true);
        gap.missing(100_000, true, 100_000).unwrap();
        // A fresh but not yet stable reading leaves the original deadline.
        gap.check(900_000).unwrap();
        assert!(gap.missing(950_000, true, 950_000).unwrap().is_none());
        assert!(gap.check(1_100_000).is_err());
        gap.recovered();
        assert!(!gap.active());
        assert!(matches!(
            gap.missing(2_000_000, true, 2_000_000).unwrap(),
            Some(WorkerEvent::PrivacyUnavailable {
                since_us: 2_000_000
            })
        ));
    }

    #[test]
    fn recovery_queued_after_a_source_stall_reports_the_old_expiry_first() {
        let mut gap = SourceGap::new(true);
        assert!(
            gap.before_observation(Some(100_000), true, 149_999)
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            gap.before_observation(Some(100_000), true, 160_000)
                .unwrap(),
            Some(WorkerEvent::PrivacyUnavailable { since_us: 150_000 })
        ));
        assert!(gap.active());
        assert!(
            gap.before_observation(Some(160_000), true, 170_000)
                .unwrap()
                .is_none()
        );
        assert!(gap.check(150_000 + RIDE_US).is_err());
        // Off and a worker that has not granted capture keep their old path.
        assert!(
            SourceGap::new(false)
                .before_observation(Some(100_000), true, 160_000)
                .unwrap()
                .is_none()
        );
        assert!(
            SourceGap::new(true)
                .before_observation(Some(100_000), false, 160_000)
                .unwrap()
                .is_none()
        );
    }

    struct Root(PathBuf);
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A Controls state from session `0123456789abcdef` on clock `boot`, its
    /// publication at `at_us` with Bus and stamp sequence `sequence`, and
    /// its slide's acquisition as given.
    fn slide_message(at_us: u64, sequence: u64, physical: PrivacySwitch) -> Message {
        let state = slide_state("0123456789abcdef", "boot", at_us, sequence, physical);
        Message {
            header: lamp_bus::Header {
                topic: ControlsState::TOPIC.into(),
                kind: Kind::Latest,
                enc: lamp_bus::JSON.into(),
                type_name: Some(ControlsState::TYPE.into()),
                source: "controls".into(),
                boot: state.session_id.clone(),
                seq: sequence,
                at_us,
                at_unix_ms: 1000,
                expires_ms: Some(300),
                clock: None,
            },
            payload: serde_json::to_vec(&state).unwrap(),
            gap: 0,
            publisher_restarted: false,
            expired: false,
        }
    }

    fn slide_state(
        session: &str,
        clock: &str,
        at_us: u64,
        sequence: u64,
        physical: PrivacySwitch,
    ) -> ControlsState {
        ControlsState {
            stamp: ClockStamp {
                clock_id: clock.into(),
                at_us,
                sequence,
            },
            session_id: session.into(),
            enabled: false,
            ready: false,
            fault: Some(lamp_msgs::ControlFault::Missing),
            buttons: vec![],
            head_active: false,
            base_ready: false,
            base_held_us: None,
            base_tier: lamp_msgs::HoldTier::None,
            latest_stop: None,
            latest_mute: None,
            event_sequence: 0,
            rejected_inputs: 0,
            privacy: Some(physical),
            no_privacy_slide: false,
        }
    }

    fn reading(clock: &str, at_us: u64, sequence: u64, muted: Option<bool>) -> PrivacySwitch {
        PrivacySwitch {
            stamp: ClockStamp {
                clock_id: clock.into(),
                at_us,
                sequence,
            },
            reader_session_id: "slide".into(),
            muted,
            // As Controls says a lapsed reading (`Monitor::fault`): no
            // level, and why.
            fault: muted.is_none().then_some(lamp_msgs::ControlFault::Missing),
        }
    }

    /// #7224 (Twelve's forced gap on lamp-c0a4): a fresh state whose reading
    /// is 50 ms old by now is, read riding, `Stale`: its envelope is kept so the
    /// next state continues the order, and the last reading is not
    /// replaced. Read as before, it is refused, and the next state is then a
    /// gap. Another clock or a reading ahead of now is refused either way.
    /// #8466: a state whose only fault is its age (a starved worker's
    /// queue), ridden, is a lapsed reading: its envelope kept, its reading
    /// never taken, the next state taken. Not ridden, it ends the worker as
    /// before; ridden or not, another clock or a state out of order still
    /// does.
    #[test]
    fn a_state_stale_by_age_alone_ridden_keeps_its_envelope_and_never_its_reading() {
        let first = reading("boot", 100_000, 1, Some(false));
        // Queued 60 ms ago: the state and its reading, the switch open.
        let aged = || slide_message(110_000, 2, reading("boot", 110_000, 2, Some(false)));
        let next = || slide_message(175_000, 3, reading("boot", 175_000, 3, Some(true)));
        let mut fence = SwitchFence::new("boot".into());
        fence
            .accept_riding(&slide_message(100_000, 1, first.clone()), 100_001, 1000)
            .unwrap();
        assert_eq!(
            fence.accept_riding(&aged(), 170_000, 1000).unwrap(),
            Acquired::Stale
        );
        assert_eq!(fence.header_sequence, 2);
        assert_eq!(
            fence.last,
            Some(first.clone()),
            "its reading is never taken"
        );
        assert_eq!(
            fence.accept_riding(&next(), 175_001, 1000).unwrap(),
            Acquired::Fresh(Some(reading("boot", 175_000, 3, Some(true))))
        );
        // Not ridden: the end, as before.
        let mut fence = SwitchFence::new("boot".into());
        fence
            .accept(&slide_message(100_000, 1, first.clone()), 100_001, 1000)
            .unwrap();
        assert_eq!(
            fence
                .accept(&aged(), 170_000, 1000)
                .unwrap_err()
                .to_string(),
            format!("{ORDER_CHANGED}: already aged when read")
        );
        // Ridden, an aged closed reading ends it: a slide closed and opened
        // again inside one stall is never passed over (the first builder's
        // P2 on #8489).
        let mut fence = SwitchFence::new("boot".into());
        fence
            .accept_riding(&slide_message(100_000, 1, first.clone()), 100_001, 1000)
            .unwrap();
        let closed = slide_message(110_000, 2, reading("boot", 110_000, 2, Some(true)));
        assert_eq!(
            fence
                .accept_riding(&closed, 170_000, 1000)
                .unwrap_err()
                .to_string(),
            AGED_CLOSED
        );
        // Ridden, an aged state of another clock, or one older than the
        // last, still ends it.
        let mut other = slide_message(110_000, 2, reading("boot", 110_000, 2, Some(true)));
        let mut state: ControlsState = other.parse().unwrap();
        state.stamp.clock_id = "other".into();
        other.payload = serde_json::to_vec(&state).unwrap();
        let backwards = slide_message(90_000, 2, reading("boot", 90_000, 2, Some(true)));
        for message in [other, backwards] {
            let mut fence = SwitchFence::new("boot".into());
            fence
                .accept_riding(&slide_message(100_000, 1, first.clone()), 100_001, 1000)
                .unwrap();
            assert!(fence.accept_riding(&message, 170_000, 1000).is_err());
        }
    }

    #[test]
    fn a_stale_acquisition_ridden_keeps_its_envelope_and_the_next_is_taken() {
        let first = reading("boot", 100_000, 1, Some(false));
        // The state 10 ms old, its reading 40 ms older.
        let stale = || slide_message(140_000, 2, reading("boot", 100_000, 1, Some(false)));
        let next = || slide_message(170_000, 3, reading("boot", 170_000, 2, Some(false)));
        let mut fence = SwitchFence::new("boot".into());
        assert_eq!(
            fence
                .accept_riding(&slide_message(100_000, 1, first.clone()), 100_001, 1000)
                .unwrap(),
            Acquired::Fresh(Some(first.clone()))
        );
        assert_eq!(
            fence.accept_riding(&stale(), 150_001, 1000).unwrap(),
            Acquired::Stale
        );
        assert_eq!(fence.header_sequence, 2);
        assert_eq!(fence.publication.as_ref().map(|p| p.sequence), Some(2));
        assert_eq!(fence.last, Some(first.clone()), "the last reading is kept");
        let fresh = reading("boot", 170_000, 2, Some(false));
        assert_eq!(
            fence.accept_riding(&next(), 170_001, 1000).unwrap(),
            Acquired::Fresh(Some(fresh))
        );
        // No level, as Controls says a lapsed reading, is ridden the same way.
        let mut fence = SwitchFence::new("boot".into());
        fence
            .accept(&slide_message(100_000, 1, first.clone()), 100_001, 1000)
            .unwrap();
        assert_eq!(
            fence
                .accept_riding(
                    &slide_message(110_000, 2, reading("boot", 110_000, 2, None)),
                    110_001,
                    1000
                )
                .unwrap(),
            Acquired::Stale
        );
        // Off: refused as before, nothing kept, and the next is a gap.
        let mut fence = SwitchFence::new("boot".into());
        fence
            .accept(&slide_message(100_000, 1, first.clone()), 100_001, 1000)
            .unwrap();
        assert_eq!(
            fence
                .accept(&stale(), 150_001, 1000)
                .unwrap_err()
                .to_string(),
            "physical privacy acquisition unavailable"
        );
        assert_eq!(fence.header_sequence, 1);
        assert!(fence.accept(&next(), 170_001, 1000).is_err());
        // Another clock, or ahead of now, is never ridden.
        for physical in [
            reading("other", 150_000, 2, Some(false)),
            reading("boot", 160_002, 2, Some(false)),
        ] {
            let mut fence = SwitchFence::new("boot".into());
            fence
                .accept(&slide_message(100_000, 1, first.clone()), 100_001, 1000)
                .unwrap();
            assert!(
                fence
                    .accept_riding(&slide_message(160_000, 2, physical), 160_001, 1000)
                    .is_err()
            );
        }
    }

    /// What [`ride_run`] saw, in order: each worker event with when it came
    /// (the monotonic clock the worker reads, µs), any error reading them,
    /// and whether the worker was still running at the end.
    #[derive(Default)]
    struct Ridden {
        /// When the worker was started, just before its thread.
        started_us: u64,
        events: Vec<(u64, WorkerEvent)>,
        receive_errors: Vec<String>,
        /// Whether `run` had not returned before the fixture sent its Stop.
        running_at_end: bool,
        /// Separate from the real worker: its enclosing test thread may be held.
        thread_running_at_end: bool,
        ended: Option<Result<(), String>>,
        /// Each `voice/privacy` lease the worker published: its stamp's
        /// time, whether it permitted capture, and its physical level.
        leases: Vec<(u64, bool, Option<bool>)>,
        /// When Controls first published a lapsed reading, and then the
        /// first fresh one after it.
        lapsed_us: Option<u64>,
        back_us: Option<u64>,
        /// The longest the host held this Controls up between two states it
        /// stamped, and the worker between two moments of its loop.
        controls_held_us: u64,
        worker_held_us: u64,
        /// A send to the worker refused: it had closed its end, ending.
        refused_send: Option<String>,
        /// States Controls published that were already
        /// [`PRIVACY_FRESH_US`] old, as a starved worker finds its queue
        /// ([`ride_run_aging`], #8466).
        aged_published: usize,
        /// An authority to the worker refused `WouldBlock`: its control
        /// queue was full, the worker held up past it (#8466).
        queue_full: bool,
        /// When `run` returned, on the worker's clock: with the events'
        /// times it tells a return at the ride's bound, whose `Fault` went
        /// unseen, from an early one (#9674: ARM64 job 147747402208, 8 Dec).
        returned_us: u64,
    }

    impl Ridden {
        /// Whether the host held this Controls or the worker up for
        /// [`HELD_UP_US`] or more, the worker past its control queue, or the
        /// worker's last word was lost ([`Self::fault_lost`]): then the run
        /// says nothing either way.
        fn held_up(&self) -> bool {
            self.queue_full
                || self.controls_held_us.max(self.worker_held_us) >= HELD_UP_US
                || self.fault_lost()
        }

        /// The worker ended cleanly, so it said why (`run` sends its `Fault`
        /// before it returns), but a send to it was refused before that was
        /// read: on Linux a connected datagram socket whose peer has closed
        /// drops its own queue when a send to that peer is refused
        /// (`unix_dgram_disconnected`), the `Fault` with it. The worker's end
        /// is then unread, not wrong. 5 in 2,153 rounds of the two ride tests
        /// on GitHub's ARM64 runner, each returning at its ride's bound
        /// (1,000.2 to 1,001.7 ms; #9674, run 48371106308).
        fn fault_lost(&self) -> bool {
            self.refused_send.is_some()
                && self.fault().is_none()
                && matches!(self.ended, Some(Ok(())))
        }

        fn fault(&self) -> Option<(u64, &str)> {
            self.events.iter().find_map(|(at, event)| match event {
                WorkerEvent::Fault { code } => Some((*at, code.as_str())),
                _ => None,
            })
        }

        /// The index of each `PrivacyUnavailable`, and its `since_us`.
        fn unavailable(&self) -> Vec<(usize, u64)> {
            self.events
                .iter()
                .enumerate()
                .filter_map(|(index, (_, event))| match event {
                    WorkerEvent::PrivacyUnavailable { since_us } => Some((index, *since_us)),
                    _ => None,
                })
                .collect()
        }

        /// The switch readings said after the event at `index`, in order:
        /// whether each is muted.
        fn privacy_after(&self, index: usize) -> Vec<bool> {
            self.events[index + 1..]
                .iter()
                .filter_map(|(_, event)| match event {
                    WorkerEvent::Privacy { muted, .. } => Some(*muted),
                    _ => None,
                })
                .collect()
        }

        fn granted_before_lapse(&self) -> bool {
            self.leases.iter().any(|(_, permitted, _)| *permitted)
        }

        fn said(&self) -> String {
            format!(
                "worker running {}, thread running {}, ended {:?} at {} us (started {} us), receive errors {:?}, refused send {:?}, queue full {}, held up {} us (Controls) and {} us (worker), events {:?}",
                self.running_at_end,
                self.thread_running_at_end,
                self.ended,
                self.returned_us,
                self.started_us,
                self.receive_errors,
                self.refused_send,
                self.queue_full,
                self.controls_held_us,
                self.worker_held_us,
                self.events
            )
        }
    }

    /// The longest any one phase of [`ride_run`] waits for what it waits
    /// for: generous, so a slow runner only takes longer.
    const PHASE_MOST_US: u64 = 5_000_000;

    /// How long the host may hold [`ride_run`]'s Controls or its worker up
    /// before the run says nothing either way: half the 50 ms freshness. A
    /// state's age when the worker reads it is the Controls' delay in
    /// stamping and sending it plus the worker's in reading it, so with each
    /// held up less than half no state is 50 ms old at its read, nor does the
    /// worker go 50 ms without one. Held up longer, the worker ends on a
    /// stale state or says the reading missing, as it should, and the run
    /// tests nothing more: on a loaded Mac each was held up 40 to 61 ms in
    /// runs that passed, and twice in 20 runs a worker so ended mid-run.
    const HELD_UP_US: u64 = PRIVACY_FRESH_US / 2;

    /// How a [`ride_once`]'s worker takes its time: its own setup
    /// ([`SETUP_TAKES`]) and a stall once just after its Ready
    /// ([`STALL_AFTER_READY`]), each on that worker's thread alone.
    #[derive(Clone, Copy, Default)]
    struct WorkerTakes {
        setup: Duration,
        after_ready: Duration,
        /// Keep the enclosing thread alive after `run` returns, until sampled.
        hold_after_return: bool,
    }

    /// The real privacy worker, [`run`], on a real Bus, with `ride`, the
    /// controller granting the microphones from the worker's Ready on, and a
    /// Controls publishing `controls/state` at its pace (every 5 ms) from
    /// before the worker starts. Event-driven,
    /// each phase bounded by [`PHASE_MOST_US`]:
    /// 1. the slide read open until a lease permits capture;
    /// 2. the reading lapsed, as Controls says one (`Monitor::fault`: the
    ///    last reading's stamp, no level, a fault), until `lapse_done`;
    /// 3. read `after`, if given, until `done`.
    ///
    /// The run ends early if the worker ends. A run in which the host held
    /// the Controls or the worker up ([`HELD_UP_US`]) is made again on a new
    /// bus, as the lease-freshness tests' attempts are ([`STALLED_ATTEMPTS`]):
    /// only a run that was not is judged.
    fn ride_run(
        ride: bool,
        lapse_done: impl Fn(&Ridden, u64) -> bool,
        after: Option<bool>,
        done: impl Fn(&Ridden, u64) -> bool,
    ) -> Ridden {
        ride_run_set_up_in(Duration::ZERO, ride, lapse_done, after, done)
    }

    /// [`ride_run`] with a worker whose own setup takes `setup`
    /// ([`SETUP_TAKES`]): before its loop, so no hold-up.
    fn ride_run_set_up_in(
        setup: Duration,
        ride: bool,
        lapse_done: impl Fn(&Ridden, u64) -> bool,
        after: Option<bool>,
        done: impl Fn(&Ridden, u64) -> bool,
    ) -> Ridden {
        let takes = WorkerTakes {
            setup,
            ..WorkerTakes::default()
        };
        ride_attempts(takes, ride, false, None, lapse_done, after, done)
    }

    /// [`ride_run`], and with `aging` the lapse's states are stamped as a
    /// starved worker finds them queued (#8466): each a microsecond after
    /// the last, so they keep their order and grow old by now, past
    /// [`PRIVACY_FRESH_US`] within the lapse, their reading lapsed too.
    fn ride_run_aging(
        ride: bool,
        aging: bool,
        lapse_level: Option<bool>,
        lapse_done: impl Fn(&Ridden, u64) -> bool,
        after: Option<bool>,
        done: impl Fn(&Ridden, u64) -> bool,
    ) -> Ridden {
        ride_attempts(
            WorkerTakes::default(),
            ride,
            aging,
            lapse_level,
            lapse_done,
            after,
            done,
        )
    }

    /// The attempts of [`ride_run_set_up_in`] and [`ride_run_aging`]. The
    /// first attempt's worker stalls after its Ready as `takes` says; the
    /// attempts after it do not.
    fn ride_attempts(
        takes: WorkerTakes,
        ride: bool,
        aging: bool,
        lapse_level: Option<bool>,
        lapse_done: impl Fn(&Ridden, u64) -> bool,
        after: Option<bool>,
        done: impl Fn(&Ridden, u64) -> bool,
    ) -> Ridden {
        let mut held = Vec::new();
        for stalls in 1..=STALLED_ATTEMPTS {
            let takes = if stalls == 1 {
                takes
            } else {
                WorkerTakes {
                    after_ready: Duration::ZERO,
                    ..takes
                }
            };
            let ridden = ride_once(takes, ride, aging, lapse_level, &lapse_done, after, &done);
            if !ridden.held_up() {
                return ridden;
            }
            held.push((
                ridden.controls_held_us,
                ridden.worker_held_us,
                ridden.fault_lost(),
            ));
            thread::sleep(after_a_stall(stalls));
        }
        panic!(
            "the host held the Controls or the worker up {HELD_UP_US} us or more, or the worker's last word was lost to a refused send, in {STALLED_ATTEMPTS} of {STALLED_ATTEMPTS} attempts (Controls us, worker us, last word lost): {held:?}"
        );
    }

    /// One attempt of [`ride_attempts`].
    fn ride_once(
        takes: WorkerTakes,
        ride: bool,
        aging: bool,
        lapse_level: Option<bool>,
        lapse_done: &impl Fn(&Ridden, u64) -> bool,
        after: Option<bool>,
        done: &impl Fn(&Ridden, u64) -> bool,
    ) -> Ridden {
        use crate::{
            process::{SessionDirectory, new_boot},
            transport::WorkerChannels,
            wire::Control,
        };
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = Root(PathBuf::from(format!(
            "/tmp/vpr-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        std::fs::create_dir(&root.0).unwrap();
        let clock = lamp_controls::runtime::clock_id(None).unwrap();
        let bus = lamp_controls::privacy::selected_bus(Bus::new(&root.0).unwrap());
        let mut controls = bus
            .publisher_declared(
                ControlsState::TOPIC,
                &ControlsState::declaration(),
                "controls",
            )
            .unwrap();
        if bus.this_boot() == Some(clock.as_str()) {
            controls.stamp_monotonic_clock();
        }
        // The lease, as Ears and the ring read it.
        let mut lease = bus
            .subscribe_typed(
                MicrophonePrivacy::TOPIC,
                "test_lease",
                MicrophonePrivacy::TYPE,
            )
            .unwrap();
        let directory = SessionDirectory::create().unwrap();
        let (parent, worker) = (new_boot().unwrap(), new_boot().unwrap());
        let mut voice =
            WorkerChannels::bind(&directory.path, "privacy", parent, worker, false).unwrap();
        let mut child =
            WorkerChannels::bind(&directory.path, "privacy", parent, worker, true).unwrap();
        voice.connect(&directory.path, "privacy", false).unwrap();
        child.connect(&directory.path, "privacy", true).unwrap();
        let started = lamp_ipc::monotonic_us();
        let (mut controller, boot) = controller(started, Permission::Allowed, Permission::Denied);
        let bus_root = root.0.clone();
        let route = RIDE_ROUTE.with(std::cell::Cell::get);
        let late = late_told();
        let (worker_returned, returned) = std::sync::mpsc::sync_channel(1);
        let (release_exit, exit_released) = std::sync::mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            LATE_TOLD.with(|told| told.set(late));
            SETUP_TAKES.with(|setup| setup.set(takes.setup));
            STALL_AFTER_READY.with(|stall| stall.set(takes.after_ready));
            let ended = run(child, boot, &bus_root, route, ride).map_err(|error| error.to_string());
            let returned_us = lamp_ipc::monotonic_us();
            let held_us = worker_held_us();
            let _ = worker_returned.send(());
            if takes.hold_after_return {
                // The fixture releases this after observing completion. Dropping
                // its sender also releases an enclosing thread during unwinding.
                let _ = exit_released.recv();
            }
            (ended, held_us, returned_us)
        });
        let mut ridden = Ridden {
            started_us: started,
            ..Ridden::default()
        };
        let closed_control = |error: &io::Error| {
            matches!(
                error.kind(),
                io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::NotConnected
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::NotFound
            )
        };
        let take = |voice: &mut WorkerChannels, lease: &mut Subscriber, ridden: &mut Ridden| {
            let mut closed = false;
            // A refused datagram is consumed: read on past it (a bounded
            // number of times), so an event behind it is still seen.
            for _ in 0..256 {
                match voice.control.receive::<WorkerEvent>() {
                    Ok(Some(event)) => ridden.events.push((lamp_ipc::monotonic_us(), event)),
                    Ok(None) => break,
                    Err(error) => {
                        closed |= closed_control(&error);
                        ridden.receive_errors.push(error.to_string());
                    }
                }
            }
            while let Ok(Some(message)) = lease.recv(Duration::ZERO) {
                let value: MicrophonePrivacy = message.parse().unwrap();
                ridden
                    .leases
                    .push((value.stamp.at_us, value.permitted, value.physical_muted));
            }
            closed
        };
        let (mut sequence, mut read) = (0, (started, 0));
        let mut phase = (1, started);
        // When the last state was sent, for the hold-up at Controls' pace,
        // and the time it was stamped, which an aging lapse keeps old.
        let (mut paced, mut stamped) = (started, started);
        // When the last authority was sent: at the product's renewal pace,
        // [`crate::coordinator::AUTHORITY_RENEW_US`], not every 5 ms pass,
        // so the ride drives the worker as the coordinator does (#8466).
        let mut authorised: Option<u64> = None;
        let mut worker_ended = false;
        loop {
            let closed = take(&mut voice, &mut lease, &mut ridden);
            let now = lamp_ipc::monotonic_us();
            // Held up since the last state stamped, at Controls' 5 ms pace.
            ridden.controls_held_us = ridden.controls_held_us.max(now.saturating_sub(paced));
            if returned.try_recv().is_ok() {
                worker_ended = true;
                break;
            }
            if closed {
                // On macOS a receive can consume the peer's one reset; a
                // later send then has no destination. Observe that close at
                // either operation, still requiring the real return signal.
                worker_ended = returned
                    .recv_timeout(Duration::from_micros(PHASE_MOST_US))
                    .is_ok();
                break;
            }
            if worker.is_finished() || now.saturating_sub(phase.1) >= PHASE_MOST_US {
                break;
            }
            let muted = if ridden.fault().is_some() {
                // A terminal fault is not yet the return. Keep renewing the
                // controller and publishing the lapse until the completion
                // signal, so a lost authority cannot end a still-running worker
                // and make the expiry assertion pass for the wrong reason.
                lapse_level
            } else {
                match phase.0 {
                    1 if ridden.granted_before_lapse() => {
                        phase = (2, now);
                        ridden.lapsed_us = Some(now);
                        None
                    }
                    1 => Some(false),
                    2 if lapse_done(&ridden, now) => match after {
                        Some(muted) => {
                            phase = (3, now);
                            ridden.back_us = Some(now);
                            Some(muted)
                        }
                        None => break,
                    },
                    2 => lapse_level,
                    _ if done(&ridden, now) => break,
                    _ => after,
                }
            };
            sequence += 1;
            // No authority before the worker's Ready, as the voice sends none
            // (`process.rs`'s startup wait). Queued from the spawn instead, a
            // start of over 100 ms found the third past its control channel's
            // 100 ms and ended, which the voice never asks of a worker.
            if authorised
                .is_none_or(|at| now.saturating_sub(at) >= crate::coordinator::AUTHORITY_RENEW_US)
                && ridden
                    .events
                    .iter()
                    .any(|(_, event)| matches!(event, WorkerEvent::Ready))
            {
                authorised = Some(now);
                let snapshot = controller.snapshot(MonoTime::from_micros(now)).unwrap();
                match voice.control.send(Control::Authority { snapshot }) {
                    Ok(()) => {}
                    // The worker closed its end as it ended, its thread not
                    // yet seen finished: as the voice reads such a refusal.
                    Err(error) if closed_control(&error) => {
                        ridden.refused_send = Some(error.to_string());
                        // Its control socket is already closed, so no authority
                        // can be renewed. Still require `run` itself to return.
                        worker_ended = returned
                            .recv_timeout(Duration::from_micros(PHASE_MOST_US))
                            .is_ok();
                        break;
                    }
                    // The worker held up past its control queue (about 118
                    // messages): a held-up attempt, made again (#8466).
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        ridden.queue_full = true;
                        break;
                    }
                    Err(error) => panic!("authority to the worker: {error}"),
                }
            }
            let at = if aging && phase.0 == 2 {
                stamped + 1
            } else {
                now
            };
            stamped = at;
            // A lapse's level is published only in a state already past the
            // fresh window, never in one the worker could read fresh: on a
            // slow runner a fresh closed reading took the plain close and
            // never the aged one (El's HOLD on #8489, ARM64). Until then the
            // state carries no level, as the open lapse does.
            let muted = if aging && phase.0 == 2 && now.saturating_sub(at) < PRIVACY_FRESH_US {
                None
            } else {
                muted
            };
            // A lapse's own level is read when its state was queued, so it
            // ages with it.
            if muted.is_some() {
                read = (at, sequence);
            }
            let physical = reading(&clock, read.0, read.1, muted);
            if now.saturating_sub(at) >= PRIVACY_FRESH_US {
                ridden.aged_published += 1;
            }
            let mut state = slide_state(controls.boot(), &clock, at, sequence, physical);
            // With no slide Controls says so in each state and carries no
            // slide evidence (`LAMP_PRIVACY_CONTROLS=no-slide`).
            if route == Route::NoSlide {
                state.privacy = None;
                state.no_privacy_slide = true;
            }
            controls.publish_json(at, &state).unwrap();
            // Held up between stamping this state and sending it.
            ridden.controls_held_us = ridden
                .controls_held_us
                .max(lamp_ipc::monotonic_us().saturating_sub(now));
            paced = now;
            // Controls' own pace, not a wait for the worker.
            thread::sleep(Duration::from_millis(5));
        }
        // Only the real return before cleanup proves it ended. In particular,
        // the Stop below must not make a missing completion count as success.
        ridden.running_at_end = !(worker_ended || returned.try_recv().is_ok());
        ridden.thread_running_at_end = !worker.is_finished();
        let _ = release_exit.send(());
        // Read what the worker said before the Stop: a send to a worker that
        // has already closed is refused, and on Linux that drops this end's
        // queue, the worker's `Fault` with it (8 Dec, ARM64 job
        // 147747402208; see [`Ridden::fault_lost`]).
        take(&mut voice, &mut lease, &mut ridden);
        let _ = voice.control.send(Control::Stop);
        let (ended, worker_held_us, returned_us) = worker.join().unwrap();
        ridden.ended = Some(ended);
        ridden.worker_held_us = worker_held_us;
        ridden.returned_us = returned_us;
        take(&mut voice, &mut lease, &mut ridden);
        drop(directory);
        ridden
    }

    /// Lapsed for 60 ms after the worker said unavailable.
    fn sixty_ms_past_unavailable(ridden: &Ridden, now: u64) -> bool {
        ridden
            .unavailable()
            .first()
            .is_some_and(|(index, _)| now >= ridden.events[*index].0 + 60_000)
    }

    /// A reading `muted` said after the worker's unavailable.
    fn said_after_unavailable(muted: bool) -> impl Fn(&Ridden, u64) -> bool {
        move |ridden, _| {
            ridden
                .unavailable()
                .first()
                .is_some_and(|(index, _)| ridden.privacy_after(*index).contains(&muted))
        }
    }

    /// #8466, the first builder's 16:17 run: five ride tests panicked
    /// `authority to the worker: No buffer space available (os error 55)`. A
    /// worker the host held up past its control queue (about 118 messages)
    /// found the ride's next authority refused `WouldBlock`, which panicked.
    /// Held up 3 s once after its Ready, past 118 authorities even at the
    /// product's 20 ms, the attempt is a held-up one, and the ride's next
    /// attempt, its worker not stalled, is judged as any other.
    #[test]
    fn a_worker_stalled_past_its_control_queue_is_a_held_up_attempt() {
        let takes = WorkerTakes {
            after_ready: Duration::from_millis(3_000),
            ..WorkerTakes::default()
        };
        let stalled = ride_once(
            takes,
            true,
            false,
            None,
            &sixty_ms_past_unavailable,
            Some(false),
            &said_after_unavailable(false),
        );
        assert!(stalled.queue_full, "{}", stalled.said());
        assert!(stalled.held_up(), "{}", stalled.said());
        let ridden = ride_attempts(
            takes,
            true,
            false,
            None,
            sixty_ms_past_unavailable,
            Some(false),
            said_after_unavailable(false),
        );
        assert!(ridden.fault().is_none(), "{}", ridden.said());
        assert!(ridden.running_at_end, "{}", ridden.said());
    }

    /// #7224, Twelve's ROW FAIL on lamp-c0a4: Controls kept publishing while
    /// the slide's reading lapsed, and the worker ended on the lapsed reading
    /// ("privacy worker failed") 4 ms into the ride. With the ride on, 60 ms
    /// of states saying the reading lapsed are ridden as a missing reading:
    /// unavailable, then the fresh reading, and the worker goes on. Off, it
    /// ends as before.
    #[test]
    fn the_real_worker_rides_a_reading_sixty_ms_stale_and_ends_on_it_without_the_ride() {
        let ridden = ride_run(
            true,
            sixty_ms_past_unavailable,
            Some(false),
            said_after_unavailable(false),
        );
        assert!(ridden.fault().is_none(), "{}", ridden.said());
        assert!(ridden.running_at_end, "{}", ridden.said());
        assert_eq!(ridden.ended, Some(Ok(())));
        let unavailable = ridden.unavailable();
        assert_eq!(unavailable.len(), 1, "{}", ridden.said());
        assert!(
            ridden.privacy_after(unavailable[0].0).contains(&false),
            "no fresh reading after the gap: {}",
            ridden.said()
        );
        let ended = ride_run(
            false,
            |ridden, _| ridden.fault().is_some(),
            None,
            |_, _| true,
        );
        let (_, code) = ended
            .fault()
            .unwrap_or_else(|| panic!("off, the stale reading ends it: {}", ended.said()));
        assert_eq!(
            code,
            format!("{UNREADABLE}physical privacy acquisition unavailable")
        );
        assert!(ended.unavailable().is_empty(), "{}", ended.said());
        assert!(!ended.running_at_end);
        assert_eq!(ended.ended, Some(Ok(())));
    }

    /// The ride's bound holds for stale readings: a second from the last
    /// fresh one's expiry (`since_us`, the worker's clock), the worker ends
    /// as it does with none.
    #[test]
    fn stale_readings_past_the_rides_second_still_end_the_real_worker() {
        let ridden = ride_run(
            true,
            |ridden, _| ridden.fault().is_some(),
            None,
            |_, _| true,
        );
        assert_stale_readings_ended_the_real_worker(&ridden);
    }

    /// #9167: delay the enclosing thread's exit until after the observation,
    /// rather than relying on the host to expose the gap after `run` returns.
    #[test]
    fn a_returned_privacy_worker_is_ended_while_its_test_thread_is_held() {
        let ridden = ride_attempts(
            WorkerTakes {
                hold_after_return: true,
                ..WorkerTakes::default()
            },
            true,
            false,
            None,
            |ridden, _| ridden.fault().is_some(),
            None,
            |_, _| true,
        );
        assert_stale_readings_ended_the_real_worker(&ridden);
        assert!(ridden.thread_running_at_end, "{}", ridden.said());
    }

    fn assert_stale_readings_ended_the_real_worker(ridden: &Ridden) {
        let unavailable = ridden.unavailable();
        assert_eq!(unavailable.len(), 1, "{}", ridden.said());
        let (at, code) = ridden
            .fault()
            .unwrap_or_else(|| panic!("the bound ends it: {}", ridden.said()));
        assert_eq!(code, format!("{UNREADABLE}physical privacy source expired"));
        let since = unavailable[0].1;
        assert!(
            at >= since + RIDE_US,
            "ended {} ms into the ride",
            at.saturating_sub(since) / 1_000
        );
        assert!(!ridden.running_at_end, "{}", ridden.said());
        assert_eq!(ridden.ended, Some(Ok(())));
    }

    /// #8466 (train 1198): a worker starved past 50 ms finds Controls'
    /// queued states that old. With the ride on they are a lapsed reading,
    /// never the end: the worker goes on, says unavailable once, and the
    /// switch closed while it was starved reads closed in the first fresh
    /// state, so capture is never granted in between or after. Without
    /// the fix the worker ended on the first ("publisher/clock/order
    /// changed").
    #[test]
    fn states_queued_past_fifty_ms_are_ridden_and_a_switch_closed_meanwhile_reads_closed() {
        let ridden = ride_run_aging(
            true,
            true,
            None,
            |ridden, now| {
                ridden.aged_published >= 3
                    && ridden
                        .lapsed_us
                        .is_some_and(|lapsed| now >= lapsed + 120_000)
            },
            Some(true),
            |ridden, now| {
                ridden
                    .back_us
                    .is_some_and(|back| now >= back + 2 * crate::privacy::REOPEN_STABLE_US)
            },
        );
        assert!(ridden.aged_published >= 3, "{}", ridden.said());
        assert!(ridden.fault().is_none(), "{}", ridden.said());
        assert!(ridden.running_at_end, "{}", ridden.said());
        assert_eq!(ridden.ended, Some(Ok(())));
        assert_eq!(ridden.unavailable().len(), 1, "{}", ridden.said());
        let lapsed = ridden.lapsed_us.unwrap();
        let read_by = lapsed + 15_000;
        let granted: Vec<u64> = ridden
            .leases
            .iter()
            .filter(|(at, permitted, _)| *permitted && *at >= read_by)
            .map(|(at, _, _)| *at)
            .collect();
        assert!(granted.is_empty(), "granted during or after: {granted:?}");
        let back = ridden.back_us.unwrap();
        assert!(
            ridden
                .leases
                .iter()
                .any(|(at, _, physical)| *at >= back && *physical == Some(true)),
            "the first fresh state's closed switch is read: {:?}",
            ridden.leases
        );
    }

    /// The first builder's P2 on #8489: with the ride on, a lapse whose
    /// aged states read the slide closed ends the worker, as before #8466,
    /// rather than passing the close over: a slide closed and opened again
    /// inside one stall would otherwise never be seen. No lease grants
    /// capture after the close, the fresh open reading after it included.
    #[test]
    fn an_aged_closed_reading_ends_the_ridden_worker_and_nothing_is_granted_after() {
        let ridden = ride_run_aging(
            true,
            true,
            Some(true),
            |ridden, now| {
                ridden.aged_published >= 3
                    && ridden
                        .lapsed_us
                        .is_some_and(|lapsed| now >= lapsed + 120_000)
            },
            Some(false),
            |ridden, now| {
                ridden
                    .back_us
                    .is_some_and(|back| now >= back + 2 * crate::privacy::REOPEN_STABLE_US)
            },
        );
        assert!(ridden.aged_published >= 1, "{}", ridden.said());
        assert!(!ridden.running_at_end, "the worker ends: {}", ridden.said());
        let (_, code) = ridden.fault().expect("the worker says why it ends");
        assert_eq!(code, format!("{UNREADABLE}{AGED_CLOSED}"));
        assert_eq!(ridden.ended, Some(Ok(())));
        let lapsed = ridden.lapsed_us.unwrap();
        let read_by = lapsed + 15_000;
        let granted: Vec<u64> = ridden
            .leases
            .iter()
            .filter(|(at, permitted, _)| *permitted && *at >= read_by)
            .map(|(at, _, _)| *at)
            .collect();
        assert!(granted.is_empty(), "granted after the close: {granted:?}");
    }

    /// #9142 P1 (h3's sim on #9075, after `listening_ready`): on the
    /// no-slide route, the sim's, Controls' loop ran late and the worker
    /// found its queued states 60 ms old. Off, `observe_riding` does not
    /// ride on that route, so with the ride on (`LAMP_PRIVACY_GAP_RIDE`, the
    /// product's) the first aged state still ends the worker, "publisher/
    /// clock/order changed", and the session with it. It is lateness alone:
    /// publisher, clock, session and order all hold. With
    /// `LAMP_PRIVACY_LATE_TOLD=on` it is ridden as the slide's aged state
    /// is: the worker goes on and says unavailable once, nothing is granted
    /// once the last fresh publication is 50 ms old, and only a fresh one,
    /// steady for the gate's time, grants again.
    #[test]
    fn states_queued_past_fifty_ms_with_no_slide_are_ridden_and_nothing_is_granted_meanwhile() {
        RIDE_ROUTE.with(|route| route.set(Route::NoSlide));
        LATE_TOLD.with(|told| told.set(true));
        let ridden = ride_run_aging(
            true,
            true,
            None,
            |ridden, now| {
                ridden.aged_published >= 3
                    && ridden
                        .lapsed_us
                        .is_some_and(|lapsed| now >= lapsed + 120_000)
            },
            Some(false),
            |ridden, _| {
                ridden.back_us.is_some_and(|back| {
                    ridden
                        .leases
                        .iter()
                        .any(|(at, permitted, _)| *permitted && *at >= back)
                })
            },
        );
        RIDE_ROUTE.with(|route| route.set(Route::Slide));
        LATE_TOLD.with(|told| told.set(false));
        assert!(ridden.aged_published >= 3, "{}", ridden.said());
        assert!(ridden.fault().is_none(), "{}", ridden.said());
        assert!(ridden.running_at_end, "{}", ridden.said());
        assert_eq!(ridden.ended, Some(Ok(())));
        assert_eq!(ridden.unavailable().len(), 1, "{}", ridden.said());
        // No slide: no physical level is ever said.
        assert!(
            ridden
                .leases
                .iter()
                .all(|(_, _, physical)| physical.is_none()),
            "{:?}",
            ridden.leases
        );
        let (lapsed, back) = (ridden.lapsed_us.unwrap(), ridden.back_us.unwrap());
        // With no slide the publication is the observation: the lapse's
        // states, stamped from the lapse on, are fresh for their first
        // 50 ms and may grant until then, as any lease may.
        let read_by = lapsed + PRIVACY_FRESH_US + 1_000;
        let early: Vec<u64> = ridden
            .leases
            .iter()
            .filter(|(at, permitted, _)| {
                *permitted && *at >= read_by && *at < back + crate::privacy::REOPEN_STABLE_US
            })
            .map(|(at, _, _)| *at)
            .collect();
        assert!(early.is_empty(), "granted while late: {early:?}");
        assert!(
            ridden
                .leases
                .iter()
                .any(|(at, permitted, _)| *permitted && *at >= back),
            "granted again once fresh: {}",
            ridden.said()
        );
    }

    /// #9142 P2, under the product's ride (`LAMP_PRIVACY_RIDES_STALL=on`):
    /// a granting lease's lapse is ridden closed up to 1.5 s, as today.
    /// Past that bound it is still lateness alone, the controller's next
    /// authority not yet in, and today the worker ends on a plain "privacy
    /// controller lease expired", which the voice takes as a crashed worker
    /// and exits. With `LAMP_PRIVACY_LATE_TOLD=on` it is told: the switch
    /// unreadable, why `privacy_late`, so the worker says it and ends
    /// cleanly and the voice closes the microphones and reads the switch
    /// again. Nothing is published from the lapsed lease either way, and
    /// off it is as before.
    #[test]
    fn a_granting_lapse_past_its_ride_is_told_late_with_the_switch() {
        let began = 10_000_000;
        let (mut controller, boot) = controller(began, Permission::Allowed, Permission::Denied);
        let held = controller.snapshot(MonoTime::from_micros(began)).unwrap();
        assert!(!denied_only(held));
        let expired = held.expires_at().as_micros();
        let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(began));
        guard.install(MonoTime::from_micros(began), held).unwrap();
        // Within the ride: ridden, nothing published, as today.
        let mut lapse = DeniedLapse::riding_granting(true).telling_late(true);
        let within = expired + 300_000;
        assert_eq!(
            lapse.look(guard.state(), began, within).unwrap(),
            Held::Waiting
        );
        assert_eq!(
            publishing(&mut lapse, guard.state(), began, within).unwrap(),
            None
        );
        // Past it: told late, at the first look and at the second.
        for at in [expired + DENIED_LAPSE_MOST_US, expired + 1_800_000] {
            let mut lapse = DeniedLapse::riding_granting(true).telling_late(true);
            let error = lapse.look(guard.state(), began, at).unwrap_err();
            assert!(error.is::<Unreadable>(), "a plain fault: {error}");
            assert!(error.to_string().starts_with("privacy_late"), "{error}");
            let mut lapse = DeniedLapse::riding_granting(true).telling_late(true);
            let error = publishing(&mut lapse, guard.state(), began, at).unwrap_err();
            assert!(error.is::<Unreadable>(), "a plain fault: {error}");
            assert!(error.to_string().starts_with("privacy_late"), "{error}");
        }
        // Off: as before.
        let mut off = DeniedLapse::riding_granting(true).telling_late(false);
        let error = off
            .look(guard.state(), began, expired + DENIED_LAPSE_MOST_US)
            .unwrap_err();
        assert!(!error.is::<Unreadable>());
        assert_eq!(error.to_string(), "privacy controller lease expired");
    }

    /// #9142 P2, h3's own line ("authority snapshot has expired"), with the
    /// rides off as the sim runs them: a granting authority that lapsed in
    /// the worker's queue. Today a plain fault, the voice's exit; with
    /// `LAMP_PRIVACY_LATE_TOLD=on`, told late as above, and the lapsed
    /// authority never installed. With the product's ride on it is ridden
    /// (`a_granting_authority_lapsed_in_the_queue_is_skipped_and_ridden_with_the_switch`).
    #[test]
    fn a_granting_authority_lapsed_in_the_queue_is_told_late_with_the_switch() {
        let directory = crate::process::SessionDirectory::create().unwrap();
        let (mut coordinator, mut worker, _input) =
            crate::process::Worker::cooperative_fixture(&directory.path, "privacy");
        let stalled = lamp_ipc::monotonic_us().saturating_sub(600_000);
        let (mut granting, boot) = controller(stalled, Permission::Allowed, Permission::Allowed);
        let held = granting.snapshot(MonoTime::from_micros(stalled)).unwrap();
        for told in [false, true] {
            let mut guard = BoundaryGuard::new(boot, MonoTime::from_micros(stalled));
            guard.install(MonoTime::from_micros(stalled), held).unwrap();
            let queued = granting
                .snapshot(MonoTime::from_micros(stalled + 100_000))
                .unwrap();
            coordinator
                .channels
                .control
                .send(Control::Authority { snapshot: queued })
                .unwrap();
            let mut lapse = DeniedLapse::riding_granting(false).telling_late(told);
            let error = authority(&mut worker, &mut guard, &mut lapse).unwrap_err();
            assert_eq!(guard.state(), Some(held), "a lapsed one is never installed");
            if !told {
                assert!(!error.is::<Unreadable>());
                assert_eq!(error.to_string(), "authority snapshot has expired");
                continue;
            }
            assert!(error.is::<Unreadable>(), "a plain fault: {error}");
            assert!(error.to_string().starts_with("privacy_late"), "{error}");
        }
        let _ = coordinator.channels.control.send(Control::Stop);
        drop(_input);
        let _ = coordinator.shutdown();
        let _ = std::fs::remove_dir(&directory.path);
    }

    /// Heron's P2 on #8013: the lease itself. A lapsed reading carries the
    /// last fresh stamp, so for ~50 ms `last` is still fresh: only the
    /// worker's close keeps capture from being granted on it. From the
    /// first lapsed state read (15 ms for the worker to read it), no lease
    /// permits capture; after a fresh open reading it reopens only once the
    /// gate's steady time has passed; after a fresh mute it stays closed.
    #[test]
    fn the_lease_closes_on_a_stale_reading_and_reopens_only_steady_and_open() {
        for muted_after in [false, true] {
            let reopened = move |ridden: &Ridden, now: u64| {
                let back = ridden.back_us.unwrap_or(u64::MAX);
                if muted_after {
                    // Closed for twice the steady time after the mute.
                    now >= back.saturating_add(2 * crate::privacy::REOPEN_STABLE_US)
                } else {
                    ridden
                        .leases
                        .iter()
                        .any(|(at, permitted, _)| *permitted && *at >= back)
                }
            };
            let ridden = ride_run(true, sixty_ms_past_unavailable, Some(muted_after), reopened);
            let (lapsed, back) = (ridden.lapsed_us.unwrap(), ridden.back_us.unwrap());
            assert!(ridden.fault().is_none(), "{}", ridden.said());
            assert!(
                ridden
                    .leases
                    .iter()
                    .any(|(at, permitted, _)| *permitted && *at < lapsed),
                "never granted before the lapse: {:?}",
                ridden.leases
            );
            let read_by = lapsed + 15_000;
            let granted: Vec<u64> = ridden
                .leases
                .iter()
                .filter(|(at, permitted, _)| *permitted && *at >= read_by)
                .map(|(at, _, _)| *at)
                .collect();
            assert!(
                granted
                    .iter()
                    .all(|at| *at >= back + crate::privacy::REOPEN_STABLE_US),
                "muted after: {muted_after}; granted {:?} ms after the lapse",
                granted
                    .iter()
                    .filter(|at| **at < back + crate::privacy::REOPEN_STABLE_US)
                    .map(|at| (at - lapsed) / 1_000)
                    .collect::<Vec<_>>()
            );
            if muted_after {
                assert!(granted.is_empty(), "granted after a mute: {granted:?}");
                assert!(
                    ridden
                        .leases
                        .iter()
                        .any(|(at, _, level)| *at >= back && *level == Some(true)),
                    "{:?}",
                    ridden.leases
                );
            } else {
                assert!(!granted.is_empty(), "never reopened: {:?}", ridden.leases);
            }
        }
    }

    /// A fresh muted reading after a stale one is the mute, at once: the
    /// first reading the worker says after its unavailable, in order.
    #[test]
    fn a_fresh_mute_after_a_stale_reading_is_said_at_once() {
        let ridden = ride_run(
            true,
            sixty_ms_past_unavailable,
            Some(true),
            said_after_unavailable(true),
        );
        assert!(ridden.fault().is_none(), "{}", ridden.said());
        let unavailable = ridden.unavailable();
        assert_eq!(unavailable.len(), 1, "{}", ridden.said());
        let after = ridden.privacy_after(unavailable[0].0);
        assert_eq!(after.first(), Some(&true), "{}", ridden.said());
    }

    /// A worker slow over its own setup (a cold lamp's file work, a loaded
    /// host) still starts on a fresh state. It used to subscribe to Controls
    /// before that setup, and Controls' publisher, finding the socket within
    /// its 5 ms rescan, queued each state for it meanwhile: a setup of 50 ms
    /// or more left its first read a state already that old, and the fence
    /// ended the worker on it, `publisher/clock/order changed`, before its
    /// first reading, with fresh ones queued right behind it (these tests, 1
    /// or 2 runs in 30 on a loaded Mac). It subscribes last now: with its
    /// setup taking three times that freshness, its first word after Ready
    /// is a reading, and it goes on to grant.
    #[test]
    fn a_worker_slow_over_its_own_setup_still_starts_on_a_fresh_state() {
        let setup = Duration::from_millis(150);
        let ridden = ride_run_set_up_in(setup, true, |_, _| true, None, |_, _| true);
        assert!(ridden.fault().is_none(), "{}", ridden.said());
        let ready = ridden
            .events
            .iter()
            .position(|(_, event)| matches!(event, WorkerEvent::Ready))
            .unwrap_or_else(|| panic!("no Ready: {}", ridden.said()));
        assert!(
            ridden.events[ready].0 >= ridden.started_us + setup.as_micros() as u64,
            "its setup did not take {setup:?}: {}",
            ridden.said()
        );
        assert!(
            matches!(
                ridden.events.get(ready + 1),
                Some((_, WorkerEvent::Privacy { muted: false, .. }))
            ),
            "{}",
            ridden.said()
        );
        assert!(ridden.granted_before_lapse(), "{:?}", ridden.leases);
        assert!(ridden.running_at_end, "{}", ridden.said());
        assert_eq!(ridden.ended, Some(Ok(())));
    }

    /// #1569 row 45: the order begins again only before the worker's first
    /// datagram and within its first second (Third and the first builder on
    /// #2244).
    #[test]
    fn the_order_begins_again_only_before_the_first_datagram_in_the_first_second() {
        assert!(super::resyncs(0, 5_000, 5_000));
        assert!(super::resyncs(0, 5_000, 5_000 + super::RESYNC_FOR_US - 1));
        assert!(!super::resyncs(0, 5_000, 5_000 + super::RESYNC_FOR_US));
        assert!(!super::resyncs(1, 5_000, 5_001));
        // A clock read before the start is the start.
        assert!(super::resyncs(0, 5_000, 4_000));
    }

    #[test]
    fn a_receipt_comes_only_with_a_slides_reading() {
        let stamp = lamp_msgs::ClockStamp {
            clock_id: "test-clock".into(),
            at_us: 100,
            sequence: 7,
        };
        let physical = lamp_msgs::PrivacySwitch {
            stamp: stamp.clone(),
            reader_session_id: "reader".into(),
            muted: Some(false),
            fault: None,
        };
        let given = super::receipt(&Observation::Slide(physical.clone()), "0123456789abcdef")
            .expect("a slide's reading is the receipt");
        assert_eq!(given.controls_session, "0123456789abcdef");
        assert_eq!(given.physical, physical);
        assert!(
            super::receipt(&Observation::NoSlide(stamp), "0123456789abcdef").is_none(),
            "with no slide there is no switch reading to prove"
        );
    }

    #[test]
    fn selected_endpoints_bind_and_read_a_real_bus() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // The lease is fresh for PRIVACY_FRESH_US on the host's clock. An
        // attempt in which the host stalled that long between the publish and
        // the read says nothing either way, so it is made again on a new bus
        // ([`STALLED_ATTEMPTS`], #1569).
        for stalls in 1..=STALLED_ATTEMPTS {
            let root = Root(PathBuf::from(format!(
                "/tmp/vpb-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )));
            std::fs::create_dir(&root.0).unwrap();
            let bus = lamp_controls::privacy::selected_bus(Bus::new(&root.0).unwrap());
            // Use the production endpoint constructors and names. A name rejected
            // by the transport must fail here before a native/device handoff.
            let _switch = switch_subscriber(&bus).unwrap();
            let mut reader =
                LeaseReader::with_clock(&root.0, INDICATOR_SUBSCRIBER, "host_fixture".into())
                    .unwrap();
            let mut publisher = bus
                .publisher_declared(
                    MicrophonePrivacy::TOPIC,
                    &MicrophonePrivacy::declaration(),
                    "voice",
                )
                .unwrap();
            let at = lamp_ipc::monotonic_us();
            let lease = MicrophonePrivacy {
                stamp: ClockStamp {
                    clock_id: "host_fixture".into(),
                    at_us: at,
                    sequence: 1,
                },
                session_id: publisher.boot().to_owned(),
                controller_boot: "1".repeat(32),
                microphone_generation: 1,
                observed_us: at,
                expires_at_us: at + PRIVACY_FRESH_US,
                permitted: false,
                physical_muted: Some(true),
                no_slide: false,
            };
            publisher.publish_json(at, &lease).unwrap();
            let read = reader.poll();
            if lamp_ipc::monotonic_us() - at < PRIVACY_FRESH_US {
                assert_eq!(read.unwrap(), Some(lease));
                return;
            }
            thread::sleep(after_a_stall(stalls));
        }
        panic!(
            "the host stalled past the lease's freshness in {STALLED_ATTEMPTS} of {STALLED_ATTEMPTS} attempts"
        );
    }

    /// Third's note on #2244 (#1569 row 45): the muted ring's reader takes
    /// the kept lease past a gap before its first datagram, in its first
    /// second, as the worker's fence does. This publisher never finds the
    /// reader, so the reader has only the topic's kept value, and two leases
    /// put down at once skip one there. Past its first second the same gap
    /// ends it, as a lost value. (A lease from another session, or going
    /// back, `from_message` refuses before the reader's own checks, as a
    /// lease's session and sequence must be the bus's own.)
    #[test]
    fn the_lease_reader_resyncs_on_kept_leases_only_before_its_first_datagram_in_its_first_second()
    {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        const LOST: &str = "privacy lease stream changed or lost a value";
        let sequence = |reader: &LeaseReader| reader.current.as_ref().map(|l| l.stamp.sequence);
        // The kept file is looked at once a rescan at most: read until the
        // newest lease is taken, or the reader ends, within 500 ms.
        let read_on = |reader: &mut LeaseReader, newest: u64| -> io::Result<()> {
            let until = std::time::Instant::now() + Duration::from_millis(500);
            while sequence(reader) != Some(newest) {
                reader.poll()?;
                assert!(std::time::Instant::now() < until, "never read {newest}");
                thread::sleep(Duration::from_millis(2));
            }
            Ok(())
        };
        // A lease still lives 50 ms. An attempt in which the host stalled
        // past envelope or payload freshness says nothing about resync,
        // so it is made again on a new bus, up to [`STALLED_ATTEMPTS`] times
        // with [`after_a_stall`]'s pause after each (#1569). The
        // fixture's separate publication period does not extend those
        // bounds or turn an expired lease into permission.
        let stalled = |error: &io::Error| {
            let text = error.to_string();
            text.contains("discarded") || text.contains("stale") || text.contains("unavailable")
        };
        let attempt = |past_first_second: bool| -> io::Result<()> {
            let root = Root(PathBuf::from(format!(
                "/tmp/vpl-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )));
            std::fs::create_dir(&root.0).unwrap();
            // Looks for subscribers at its first publication only.
            let never_looks = Bus::new(&root.0)
                .unwrap()
                .rescan_every(Duration::from_secs(3_600));
            // Kept values do not renew the subscriber's datagram heartbeat.
            // Isolate resync from its unrelated 20 ms Late notice: both reads
            // remain bounded at 500 ms, and the actual lease still lasts 50 ms.
            let declaration = MicrophonePrivacy::declaration().every(Duration::from_secs(1));
            let mut publisher = never_looks
                .publisher_declared(MicrophonePrivacy::TOPIC, &declaration, "voice")
                .unwrap();
            let session = publisher.boot().to_owned();
            let mut lease = |sequence: u64| {
                let at = lamp_ipc::monotonic_us();
                let lease = MicrophonePrivacy {
                    stamp: ClockStamp {
                        clock_id: "host_fixture".into(),
                        at_us: at,
                        sequence,
                    },
                    session_id: session.clone(),
                    controller_boot: "1".repeat(32),
                    microphone_generation: 1,
                    observed_us: at,
                    expires_at_us: at + PRIVACY_FRESH_US,
                    permitted: false,
                    physical_muted: Some(true),
                    no_slide: false,
                };
                publisher.publish_json(at, &lease).unwrap();
            };
            // Its one look, before the reader is there.
            lease(1);
            let mut reader =
                LeaseReader::with_clock(&root.0, INDICATOR_SUBSCRIBER, "host_fixture".into())
                    .unwrap();
            // Each lease read just after it is put down, so it is fresh.
            lease(2);
            read_on(&mut reader, 2)?;
            if past_first_second {
                reader.opened_us = lamp_ipc::monotonic_us().saturating_sub(RESYNC_FOR_US);
            }
            lease(3);
            lease(4);
            let read = read_on(&mut reader, 4);
            assert_eq!(reader.subscriber.statistics().datagrams, 0);
            match read {
                Ok(()) => assert!(!past_first_second, "a gap taken past the first second"),
                Err(error) if stalled(&error) => return Err(error),
                Err(error) => {
                    assert!(past_first_second, "{error}");
                    assert!(error.to_string().contains(LOST), "{error}");
                }
            }
            Ok(())
        };
        for past_first_second in [false, true] {
            let mut tries = 0;
            loop {
                match attempt(past_first_second) {
                    Ok(()) => break,
                    Err(error) => {
                        assert!(stalled(&error), "{error}");
                        tries += 1;
                        assert!(
                            tries < STALLED_ATTEMPTS,
                            "the host stalled in {STALLED_ATTEMPTS} of {STALLED_ATTEMPTS} attempts: {error}"
                        );
                        thread::sleep(after_a_stall(tries));
                    }
                }
            }
        }
    }

    /// The reviewer's P3 on #2289: once a lease has come as a datagram, a gap
    /// ends the reader as a lost value, even inside its first second. Here
    /// the voice's publisher finds the reader, so leases flow as datagrams,
    /// and then one comes a sequence ahead: a valid lease written straight to
    /// the reader's socket, as a lost one would leave it.
    #[test]
    fn after_a_datagram_a_gap_ends_the_lease_reader_inside_its_first_second() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        const LOST: &str = "privacy lease stream changed or lost a value";
        // As the kept-lease test: a host stall past a lease's 50 ms, or past
        // the topic's 10 ms beat, says nothing, and is tried again.
        let stalled = |error: &io::Error| {
            let text = error.to_string();
            text.contains("discarded") || text.contains("stale") || text.contains("unavailable")
        };
        let attempt = || -> io::Result<()> {
            let root = Root(PathBuf::from(format!(
                "/tmp/vpd-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )));
            std::fs::create_dir(&root.0).unwrap();
            let mut reader =
                LeaseReader::with_clock(&root.0, INDICATOR_SUBSCRIBER, "host_fixture".into())
                    .unwrap();
            let bus = lamp_controls::privacy::selected_bus(Bus::new(&root.0).unwrap());
            let mut publisher = bus
                .publisher_declared(
                    MicrophonePrivacy::TOPIC,
                    &MicrophonePrivacy::declaration(),
                    "voice",
                )
                .unwrap();
            let session = publisher.boot().to_owned();
            let lease = |sequence: u64| {
                let at = lamp_ipc::monotonic_us();
                MicrophonePrivacy {
                    stamp: ClockStamp {
                        clock_id: "host_fixture".into(),
                        at_us: at,
                        sequence,
                    },
                    session_id: session.clone(),
                    controller_boot: "1".repeat(32),
                    microphone_generation: 1,
                    observed_us: at,
                    expires_at_us: at + PRIVACY_FRESH_US,
                    permitted: false,
                    physical_muted: Some(true),
                    no_slide: false,
                }
            };
            // Leases, each read just after it is put down, until one has
            // come as a datagram.
            let mut sequence = 0;
            let until = std::time::Instant::now() + Duration::from_millis(500);
            while reader.subscriber.statistics().datagrams == 0 {
                sequence += 1;
                let next = lease(sequence);
                publisher.publish_json(next.stamp.at_us, &next).unwrap();
                thread::sleep(Duration::from_millis(2));
                reader.poll()?;
                assert!(std::time::Instant::now() < until, "no datagram came");
            }
            assert!(lamp_ipc::monotonic_us() - reader.opened_us < RESYNC_FOR_US);
            // One a sequence ahead, straight to the reader's socket.
            let ahead = lease(sequence + 2);
            let header = lamp_bus::Header {
                topic: MicrophonePrivacy::TOPIC.into(),
                kind: Kind::Latest,
                enc: lamp_bus::JSON.into(),
                type_name: Some(MicrophonePrivacy::TYPE.into()),
                source: "voice".into(),
                boot: session.clone(),
                seq: sequence + 2,
                at_us: ahead.stamp.at_us,
                at_unix_ms: wall_ms(),
                expires_ms: Some(50),
                clock: None,
            };
            let mut datagram = serde_json::to_vec(&header).unwrap();
            datagram.push(b'\n');
            datagram.extend_from_slice(&serde_json::to_vec(&ahead).unwrap());
            let socket = std::os::unix::net::UnixDatagram::unbound().unwrap();
            for entry in std::fs::read_dir(root.0.join("voice/privacy/subs")).unwrap() {
                socket.send_to(&datagram, entry.unwrap().path()).unwrap();
            }
            let until = std::time::Instant::now() + Duration::from_millis(500);
            loop {
                match reader.poll() {
                    Ok(_) => {
                        assert!(std::time::Instant::now() < until, "the gap was taken");
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(error) if stalled(&error) => return Err(error),
                    Err(error) => {
                        assert!(error.to_string().contains(LOST), "{error}");
                        return Ok(());
                    }
                }
            }
        };
        let mut tries = 0;
        while let Err(error) = attempt() {
            assert!(stalled(&error), "{error}");
            tries += 1;
            assert!(
                tries < STALLED_ATTEMPTS,
                "the host stalled in {STALLED_ATTEMPTS} of {STALLED_ATTEMPTS} attempts: {error}"
            );
            thread::sleep(after_a_stall(tries));
        }
    }

    /// Messages that look right but say another type, written straight to
    /// every subscriber's socket on `voice/privacy` under `root`, each new,
    /// until `going` is false or 3 s pass: what a receive refuses and passes
    /// over within the one call.
    pub(crate) fn refused_flood(
        root: &Path,
        going: Arc<AtomicBool>,
        lease: &MicrophonePrivacy,
    ) -> thread::JoinHandle<u64> {
        let subscribers: Vec<_> = std::fs::read_dir(root.join("voice/privacy/subs"))
            .unwrap()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        assert!(!subscribers.is_empty(), "a subscriber's socket");
        let payload = serde_json::to_vec(lease).unwrap();
        thread::spawn(move || {
            let socket = std::os::unix::net::UnixDatagram::unbound().unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(3);
            let mut header = lamp_bus::Header {
                topic: MicrophonePrivacy::TOPIC.into(),
                kind: Kind::Latest,
                enc: lamp_bus::JSON.into(),
                type_name: Some(ControlsState::TYPE.into()),
                source: "voice".into(),
                boot: "f".repeat(16),
                seq: 0,
                at_us: lamp_ipc::monotonic_us(),
                at_unix_ms: 0,
                expires_ms: None,
                clock: None,
            };
            let mut sent = 0;
            while going.load(Ordering::Acquire) && std::time::Instant::now() < deadline {
                header.seq += 1;
                header.at_unix_ms = wall_ms();
                let mut datagram = serde_json::to_vec(&header).unwrap();
                datagram.push(b'\n');
                datagram.extend_from_slice(&payload);
                for path in &subscribers {
                    if socket.send_to(&datagram, path).is_ok() {
                        sent += 1;
                    }
                }
            }
            sent
        })
    }

    /// #795 review: the muted ring's writer reads the lease from the watch,
    /// whose own thread reads the bus. Through a flood of refused messages
    /// each answer comes at once, a lease is not kept past its freshness,
    /// and the refused input still ends the reader for good.
    #[test]
    fn the_lease_watch_answers_at_once_through_refused_input_and_lets_a_lease_expire() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // The lease is fresh for PRIVACY_FRESH_US on the host's clock. An
        // attempt in which the host stalled that long before the watch found
        // it says nothing either way, so it is made again on a new bus
        // ([`STALLED_ATTEMPTS`], #1569).
        for stalls in 1..=STALLED_ATTEMPTS {
            let root = Root(PathBuf::from(format!(
                "/tmp/vpw-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )));
            std::fs::create_dir(&root.0).unwrap();
            let bus = lamp_controls::privacy::selected_bus(Bus::new(&root.0).unwrap());
            let reader =
                LeaseReader::with_clock(&root.0, INDICATOR_SUBSCRIBER, "host_fixture".into())
                    .unwrap();
            let mut publisher = bus
                .publisher_declared(
                    MicrophonePrivacy::TOPIC,
                    &MicrophonePrivacy::declaration(),
                    "voice",
                )
                .unwrap();
            let at = lamp_ipc::monotonic_us();
            let lease = MicrophonePrivacy {
                stamp: ClockStamp {
                    clock_id: "host_fixture".into(),
                    at_us: at,
                    sequence: 1,
                },
                session_id: publisher.boot().to_owned(),
                controller_boot: "1".repeat(32),
                microphone_generation: 1,
                observed_us: at,
                expires_at_us: at + PRIVACY_FRESH_US,
                permitted: false,
                physical_muted: Some(true),
                no_slide: false,
            };
            publisher.publish_json(at, &lease).unwrap();
            // Watched from once its publisher is there, as the writer starts
            // after Voice's privacy worker.
            let watch = LeaseWatch::start(reader).unwrap();
            // Found while it is fresh. A refusal or a miss within that time fails;
            // past it, the host stalled and the attempt says nothing.
            let found = loop {
                let latest = watch.latest();
                if latest
                    .as_ref()
                    .is_ok_and(|found| found.as_ref() == Some(&lease))
                {
                    break true;
                }
                if lamp_ipc::monotonic_us() - at >= PRIVACY_FRESH_US {
                    break false;
                }
                latest.unwrap();
                thread::sleep(Duration::from_millis(1));
            };
            if !found {
                thread::sleep(after_a_stall(stalls));
                continue;
            }
            let going = Arc::new(AtomicBool::new(true));
            let flood = refused_flood(&root.0, going.clone(), &lease);
            let mut slowest = Duration::ZERO;
            let mut stale = None;
            for _ in 0..200 {
                let asked = std::time::Instant::now();
                let answer = watch.latest();
                slowest = slowest.max(asked.elapsed());
                if lamp_ipc::monotonic_us() > lease.expires_at_us + 1_000 {
                    stale = Some(answer.as_ref().map(Option::is_some).unwrap_or(false));
                }
                thread::sleep(Duration::from_millis(1));
            }
            going.store(false, Ordering::Release);
            let sent = flood.join().unwrap();
            // The first refused message already ends the reader, and its socket
            // with it: the flood stops reaching anything soon after.
            assert!(sent > 0, "{sent}");
            assert!(slowest < Duration::from_millis(5), "{slowest:?}");
            // Past its freshness the lease is gone, whatever the thread found.
            assert_eq!(stale, Some(false));
            let deadline = std::time::Instant::now() + Duration::from_secs(3);
            while watch.latest().is_ok() {
                assert!(
                    std::time::Instant::now() < deadline,
                    "refused input ends it"
                );
                thread::sleep(Duration::from_millis(1));
            }
            thread::sleep(Duration::from_millis(20));
            assert!(watch.latest().is_err(), "for good");
            return;
        }
        panic!(
            "the host stalled past the lease's freshness in {STALLED_ATTEMPTS} of {STALLED_ATTEMPTS} attempts"
        );
    }
}
