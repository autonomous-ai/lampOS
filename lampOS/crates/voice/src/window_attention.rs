//! Conservative visual overlap for `LAMP_WINDOW_NEEDS_ATTENTION`.
//!
//! Mouth motion in a captured look is not acoustic identity or proof of
//! address. Retain only a verdict and transport watermarks, never face IDs,
//! names, words, or the decoded payload. Only the newest observation counts.
use lamp_bus::{Bus, Kind, Message, StampClock, Subscriber};
use lamp_msgs::HumanAttention;
use rustix::net::{RecvFlags, recv};
use std::{fs, io};

pub(crate) const ENVIRONMENT: &str = "LAMP_WINDOW_NEEDS_ATTENTION";
const MAX_MESSAGES: usize = 64;
const MAX_PAYLOAD: usize = 4096;
const FRESH_US: u64 = 2_000_000;

type Boot = [u8; 16];

/// Construct only with the caller's default-off switch on. No worker, wait,
/// inference, or periodic poll: `holds` reads at the verdict. Local filesystem
/// operations can still stall; the synchronous CPU target is under 1 ms, not
/// a realtime I/O guarantee.
pub(crate) struct Reader {
    bus: Bus,
    socket: Subscriber,
    evidence: Evidence,
    resync: bool,
    // Transport scratch, cleared before returning; never retained evidence.
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Evidence {
    boot: Option<Boot>,
    sequence: u64,
    capture_us: u64,
    positive: bool,
}

impl Reader {
    pub(crate) fn new(bus: &Bus) -> io::Result<Self> {
        Ok(Self {
            bus: bus.clone(),
            // Subscriber owns registration and socket cleanup. Do not call its
            // recv: it skips malformed packets in an internally unbounded loop.
            socket: bus.subscribe(HumanAttention::TOPIC, "window_attention")?,
            evidence: Evidence::default(),
            resync: false,
            bytes: vec![0; lamp_bus::MOST_BYTES + 1],
        })
    }

    pub(crate) fn holds(&mut self, began_us: u64, ended_us: u64, now_us: u64) -> bool {
        let valid = self.read(now_us);
        self.bytes.fill(0);
        // Filesystem work may have stalled after the caller sampled now_us.
        // Recheck this boot's monotonic clock with no expiry grace, while the
        // caller's timestamp remains a separate bound in Evidence::holds.
        let finished_us = self.bus.now().monotonic_us;
        if !valid
            || self.evidence.capture_us > finished_us
            || finished_us - self.evidence.capture_us >= FRESH_US
        {
            self.evidence.positive = false;
        }
        self.evidence.holds(began_us, ended_us, now_us)
    }

    fn read(&mut self, now_us: u64) -> bool {
        let drained = drain(|| {
            recv(&self.socket, &mut self.bytes[..], RecvFlags::DONTWAIT).map(|(_, length)| length)
        });
        let Ok(last_length) = drained else {
            // Retire the retained value on the next successful read too: an
            // invalid packet hidden by the cap must not resurrect it later.
            self.resync = true;
            return false;
        };
        if !self
            .bus
            .declaration(HumanAttention::TOPIC)
            .is_ok_and(|value| value == Some(HumanAttention::declaration()))
        {
            return false;
        }
        // The bus owns wire parsing, boot/sequence syntax and expiry checks.
        // It bounds file reads to MOST_BYTES + 1. No bespoke wire decoder.
        let Ok(Some(message)) = self.bus.latest(HumanAttention::TOPIC) else {
            return false;
        };
        // Latest repairs socket loss, but a trailing malformed/foreign packet
        // must not resurrect an older retained positive. Bus publishers use
        // this exact header encoding. A racing newer file also fails closed;
        // it can be reconsidered once the socket and file agree.
        let agrees = last_length.is_none_or(|length| {
            let Ok(mut wire) = serde_json::to_vec(&message.header) else {
                return false;
            };
            wire.push(b'\n');
            wire.extend_from_slice(&message.payload);
            self.bytes[..length] == wire
        });
        if !self.live_source(&message) {
            return false;
        }
        if last_length.is_some()
            && self.evidence.boot.as_ref().is_some_and(|boot| {
                message.header.boot.as_bytes() == boot
                    && (message.header.seq <= self.evidence.sequence
                        || message.header.at_us <= self.evidence.capture_us)
            })
        {
            // A repeated file is normal; a newly received nonadvancing
            // datagram is not a fresh observation.
            return false;
        }
        let valid = self.evidence.accept(&message, &self.bus.now(), now_us);
        let resync = std::mem::take(&mut self.resync);
        agrees && valid && !resync
    }

    fn live_source(&self, message: &Message) -> bool {
        // Bound normal directory work before asking the bus for its canonical
        // lease semantics. A concurrently growing directory is not an atomic
        // snapshot; this shares the bus's local-filesystem race boundary.
        let path = self.bus.root().join(HumanAttention::TOPIC).join("pubs");
        let Ok(entries) = fs::read_dir(path) else {
            return false;
        };
        if entries.take(MAX_MESSAGES).count() == MAX_MESSAGES {
            return false;
        }
        self.socket.sources().is_ok_and(|sources| {
            matches!(sources.as_slice(), [source]
                if source.name == HumanAttention::SOURCE && source.boot == message.header.boot)
        })
    }
}

impl Evidence {
    fn accept(&mut self, message: &Message, now: &lamp_bus::Now<'_>, now_us: u64) -> bool {
        let header = &message.header;
        let Ok(boot): Result<Boot, _> = header.boot.as_bytes().try_into() else {
            return false;
        };
        if message.expired
            || header.topic != HumanAttention::TOPIC
            || header.source != HumanAttention::SOURCE
            || header.kind != Kind::Latest
            || header.type_name.as_deref() != Some(HumanAttention::TYPE)
            || header.stamp_clock(now) != StampClock::Monotonic
            || header.expires_ms != Some(2000)
            || header.at_us == 0
            || header.at_us > now_us
            || now_us - header.at_us >= FRESH_US
            || message.payload.len() > MAX_PAYLOAD
        {
            return false;
        }
        let Ok(value) = message.parse::<HumanAttention>() else {
            return false;
        };
        if value.check().is_err() {
            return false;
        }
        // Trust watermarks only after validating the complete value. A bad
        // packet may claim this boot and an arbitrarily large sequence.
        let restarted = self.boot.is_some_and(|previous| previous != boot);
        if self.boot != Some(boot) {
            self.boot = Some(boot);
            self.sequence = 0;
            self.positive = false;
        }
        let previous_sequence = self.sequence;
        // An unchanged retained file is not a new observation, and cannot
        // restore a positive cleared by source loss or invalid traffic.
        if header.seq == previous_sequence && header.at_us == self.capture_us {
            return !restarted && self.positive == visual_overlap(&value);
        }
        if header.seq <= previous_sequence || header.at_us <= self.capture_us {
            return false;
        }
        self.sequence = header.seq;
        self.capture_us = header.at_us;
        self.positive = visual_overlap(&value) && !restarted;
        !restarted
    }

    fn holds(&self, began_us: u64, ended_us: u64, now_us: u64) -> bool {
        self.positive
            && began_us > 0
            && began_us <= self.capture_us
            && self.capture_us <= ended_us
            && ended_us <= now_us
            && now_us - self.capture_us < FRESH_US
    }
}

/// Count every datagram, including malformed/repeated ones. Reaching the
/// cap is unknown; no 65th receive, blocking wait or interrupted retry.
fn drain(mut read: impl FnMut() -> rustix::io::Result<usize>) -> Result<Option<usize>, ()> {
    let mut last = None;
    for _ in 0..MAX_MESSAGES {
        match read() {
            Ok(length) => last = Some(length),
            Err(rustix::io::Errno::AGAIN) => return Ok(last),
            Err(_) => return Err(()),
        }
    }
    Err(())
}

fn visual_overlap(value: &HumanAttention) -> bool {
    if !value.observed || value.faces.len() < 2 {
        return false;
    }
    let mut moving = 0;
    for face in &value.faces {
        match face.mouth_moving {
            Some(true) if face.facing_lamp == Some(false) => moving += 1,
            Some(false) => {}
            _ => return false,
        }
    }
    moving == 1
}

#[cfg(test)]
mod tests;
