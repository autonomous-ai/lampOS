//! The frames: the camera's end as this part takes it, `camera/image`
//! ([`crate::image_topic`], #10152), kept to the camera's rules (#6543):
//!
//! - **One request at a time**, and only while the gate ([`crate::gate`])
//!   is open in this same step; a frame that arrives is used only under it.
//! - **Copy first**: the source copies the frame into this part's one
//!   buffer before anything else happens to it, and nothing here borrows
//!   the camera's bytes.
//! - **The lineage kept and checked**: the first frame's [`Lineage`] is
//!   kept; a frame under another lineage means the camera's privacy
//!   changed, and it is dropped with everything else.
//! - **On a privacy close, drop everything**: the gate closed for any
//!   reason, the camera closed (the source says so), or an error: the
//!   source lets go of what it holds, the request in flight is forgotten,
//!   the copy is wiped and the lineage let go.
//!
//! Each copy is handed to a [`Sink`]: the one place a frame would go to
//! the server. In phase 1 that is [`Discard`], and the copy is wiped right
//! after. Nothing is kept, on disk or in memory, past the step it came in.
//!
//! The sink is asked before each request ([`Sink::ready`]) and told when
//! sending stops ([`Sink::stopped`]): the ring's mark
//! ([`crate::mark::Marked`]) wraps the sink there, so no frame is asked for
//! or passed, to `Discard` too, unless the ring said it drew the mark.
use crate::gate::Closed;
use std::io;
use zeroize::Zeroize;

/// The newest frame asked for may be at most this old when the camera
/// copies it.
pub const MAX_AGE_US: u32 = 500_000;
/// One frame asked for at most this often, unless a taker is made with
/// its own rate ([`Taker::with_every`]: activity's bursts).
pub const EVERY_US: u64 = 5_000_000;

/// A frame's privacy lineage: `camera/image`'s publisher (its topic boot,
/// which the eyes begin again with each start), and this reader's session,
/// one more after each close of the camera it saw ([`crate::image_topic`]).
/// A frame under another lineage than the last one's means the camera's
/// privacy changed: everything is dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lineage {
    pub boot: String,
    pub session: u64,
}

/// A frame as this part uses it ([`crate::image_topic::TopicImage`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub request: u64,
    pub lineage: Lineage,
    pub format: [u8; 4],
    pub width: u32,
    pub height: u32,
    /// When the frame was captured, on this part's clock (the boot clock's
    /// microseconds, as the ring's mark is).
    pub dequeue_completed_at_us: u64,
}

/// The camera's end, as this part uses it: `camera/image`
/// ([`crate::image_topic::TopicImage`]) in the product, a stand-in in tests.
pub trait Source {
    fn connected(&self) -> bool;
    /// One nonblocking step of connecting: `Ok(true)` once connected.
    fn connect(&mut self) -> io::Result<bool>;
    fn outstanding(&self) -> Option<u64>;
    fn request(&mut self, max_age_us: u32) -> io::Result<u64>;
    /// A complete frame copied into `jpeg`, if one has come.
    fn poll(&mut self, jpeg: &mut Vec<u8>) -> io::Result<Option<Frame>>;
    /// Drop the connection, its partial frame and the request in flight.
    fn disconnect(&mut self);
}

/// Where a copied frame goes. Its bytes are lent for the call only and
/// wiped after it.
pub trait Sink {
    /// Whether a frame may be asked for at `now_us`: what must come first
    /// (the ring's mark) is in place. Asked each step a request is due; no
    /// means no request this step.
    fn ready(&mut self, _now_us: u64) -> bool {
        true
    }
    /// The oldest a frame asked for at `now_us` may be when the camera
    /// copies it, once [`Sink::ready`] said yes: [`MAX_AGE_US`] at most,
    /// and at least 1.
    fn max_age_us(&mut self, _now_us: u64) -> u32 {
        MAX_AGE_US
    }
    /// A frame copied at `now_us`, lent for the call only.
    fn frame(&mut self, now_us: u64, meta: &Frame, jpeg: &[u8]);
    /// Sending stopped: the gate closed, the camera was lost, the lineage
    /// changed or the process stops. Called again harmlessly.
    fn stopped(&mut self) {}
}

/// Phase 1's sink: the frame goes nowhere. Phase 2's sender (encrypted,
/// [`crate::crypto`], under [`crate::backoff`]) takes its place here.
#[derive(Clone, Copy, Debug, Default)]
pub struct Discard;

impl Sink for Discard {
    fn frame(&mut self, _: u64, _: &Frame, _: &[u8]) {}
}

/// What one step did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing to do: the gate closed with nothing held, connecting, or
    /// waiting for a frame or the next request's time.
    Idle,
    /// The gate closed: everything held was dropped.
    Dropped(Closed),
    /// A frame was due, but the sink is not ready for one (the ring's mark
    /// not drawn yet): none asked for.
    NotReady,
    /// A frame was asked for.
    Requested,
    /// A frame was copied and handed to the sink, then wiped.
    Handed,
    /// A frame came under another lineage: dropped, with everything else
    /// (`grant_changed` on `diagnostics`, its name kept).
    GrantChanged,
    /// The camera closed or failed (the camera's privacy close among the
    /// causes): everything dropped.
    Lost,
}

/// Saturating counts, for `diagnostics`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub requested: u64,
    pub handed: u64,
    pub grant_changed: u64,
    pub lost: u64,
    pub dropped: u64,
}

/// The camera's end and the one buffer a copy lives in.
pub struct Taker<S> {
    source: S,
    jpeg: Vec<u8>,
    lineage: Option<Lineage>,
    next_request_us: u64,
    every_us: u64,
    counts: Counts,
}

impl<S: Source> Taker<S> {
    pub fn new(source: S) -> Self {
        Self::with_every(source, EVERY_US)
    }

    /// One frame asked for at most every `every_us` (activity's burst
    /// spacing, `crate::activity::SPACING_US`); the sink's
    /// [`Sink::ready`] says when a frame is wanted at all.
    pub fn with_every(source: S, every_us: u64) -> Self {
        Self {
            source,
            jpeg: Vec::new(),
            lineage: None,
            next_request_us: 0,
            every_us,
            counts: Counts::default(),
        }
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }

    /// Whether anything is held: a connection, a request in flight, a lineage
    /// or bytes.
    pub fn holds_anything(&self) -> bool {
        self.source.connected()
            || self.source.outstanding().is_some()
            || self.lineage.is_some()
            || !self.jpeg.is_empty()
    }

    /// Drop everything: the connection with its partial frame, the request
    /// in flight, the lineage and the copy, wiped.
    pub fn drop_everything(&mut self) {
        self.source.disconnect();
        self.jpeg.zeroize();
        self.lineage = None;
    }

    /// One step at `now_us` under the gate's word for this step.
    pub fn step(&mut self, gate: Result<(), Closed>, now_us: u64, sink: &mut impl Sink) -> Step {
        if let Err(closed) = gate {
            sink.stopped();
            if !self.holds_anything() {
                return Step::Idle;
            }
            self.drop_everything();
            self.counts.dropped = self.counts.dropped.saturating_add(1);
            return Step::Dropped(closed);
        }
        match self.open_step(now_us, sink) {
            Ok(step) => step,
            Err(_) => {
                self.drop_everything();
                sink.stopped();
                self.counts.lost = self.counts.lost.saturating_add(1);
                Step::Lost
            }
        }
    }

    fn open_step(&mut self, now_us: u64, sink: &mut impl Sink) -> io::Result<Step> {
        if !self.source.connected() && !self.source.connect()? {
            return Ok(Step::Idle);
        }
        // A frame is copied into this part's buffer by the source itself.
        if let Some(meta) = self.source.poll(&mut self.jpeg)? {
            if self
                .lineage
                .as_ref()
                .is_some_and(|kept| *kept != meta.lineage)
            {
                self.drop_everything();
                sink.stopped();
                self.counts.grant_changed = self.counts.grant_changed.saturating_add(1);
                return Ok(Step::GrantChanged);
            }
            self.lineage = Some(meta.lineage.clone());
            sink.frame(now_us, &meta, &self.jpeg);
            self.jpeg.zeroize();
            self.next_request_us = now_us.saturating_add(self.every_us);
            self.counts.handed = self.counts.handed.saturating_add(1);
            return Ok(Step::Handed);
        }
        if self.source.outstanding().is_none() && now_us >= self.next_request_us {
            if !sink.ready(now_us) {
                return Ok(Step::NotReady);
            }
            let max_age_us = sink.max_age_us(now_us).clamp(1, MAX_AGE_US);
            self.source.request(max_age_us)?;
            self.counts.requested = self.counts.requested.saturating_add(1);
            return Ok(Step::Requested);
        }
        Ok(Step::Idle)
    }
}

#[cfg(test)]
pub(crate) mod tests;
