//! Independent, default-off validation for the small name lift. Filesystem
//! reads and parsing stay off the servo loop; cancellation survives coalescing.
use lamp_bus::{Bus, Kind, Message};
use lamp_msgs::{ExpressionBody, MicrophonePrivacy, Voice, VoiceEvent, VoiceProgress};
use std::{
    io,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

const POLL_US: u64 = 20_000;
const READ_FRESH_US: u64 = 60_000;
const VOICE_FRESH_US: u64 = 500_000;
const CUE_MAX_US: u64 = 600_000;
// A detached reader still owns this lease until its outstanding I/O returns.
static READER_RUNNING: AtomicBool = AtomicBool::new(false);
struct ReaderLease;
impl Drop for ReaderLease {
    fn drop(&mut self) {
        READER_RUNNING.store(false, Ordering::Release);
    }
}

#[derive(Clone, Copy, Debug)]
struct Plan {
    read_us: u64,
    issued_us: u64,
    until_us: u64,
    amplitude: Option<f32>,
}

#[derive(Clone, Copy, Default)]
struct Snapshot {
    plan: Option<Plan>,
    // Persistent even when an invalid read is followed by a valid read before
    // the servo loop gets the slot. Never cleared by an ordinary plan.
    cancelled_us: u64,
}

#[derive(Default)]
struct Found {
    snapshot: Mutex<Snapshot>,
    stop: AtomicBool,
}

pub(crate) struct NameAckIn {
    found: Arc<Found>,
    gate: Gate,
    thread: Option<thread::JoinHandle<()>>,
}

#[derive(Default)]
struct Cursor {
    last: Option<Seen>,
    poisoned: bool,
}
struct Seen {
    boot: String,
    session: String,
    sequence: u64,
    at_us: u64,
    message: Message,
}
impl Cursor {
    fn take(&mut self, message: &Message, session: &str, sequence: u64, at: u64) -> bool {
        if self.poisoned {
            return false;
        }
        if let Some(old) = &self.last {
            if old.boot != message.header.boot || old.session != session {
                // Pin identities for this worker lifetime, including after a
                // rejected restart. Delayed old epochs cannot become current.
                self.poisoned = true;
                return false;
            }
            if message == &old.message {
                return true;
            }
            if message.header.seq <= old.message.header.seq
                || sequence <= old.sequence
                || at < old.at_us
            {
                return false;
            }
        }
        self.last = Some(Seen {
            boot: message.header.boot.clone(),
            session: session.into(),
            sequence,
            at_us: at,
            message: message.clone(),
        });
        true
    }
}

fn header(
    message: &Message,
    topic: &str,
    ty: &str,
    source: &str,
    clock: &str,
    now: u64,
    fresh: u64,
) -> bool {
    let h = &message.header;
    !message.expired
        && !message.publisher_restarted
        && message.gap == 0
        && h.topic == topic
        && h.kind == Kind::Latest
        && h.enc == lamp_bus::JSON
        && h.type_name.as_deref() == Some(ty)
        && h.source == source
        && h.boot.len() == 16
        && h.boot.bytes().all(|b| b.is_ascii_hexdigit())
        && h.seq > 0
        && h.at_us <= now
        && now - h.at_us < fresh
        && h.clock.as_deref().is_none_or(|id| id == clock)
        && h.expires_ms
            .is_some_and(|ms| ms > 0 && ms <= fresh / 1_000 && now - h.at_us < ms * 1_000)
}

struct Reader {
    started: u64,
    body: Cursor,
    voice: Cursor,
    privacy: Cursor,
    microphone_generation: u64,
    turn: Option<(u64, u64)>,
    generation: u64,
    phase: Option<(Voice, VoiceEvent, bool, bool)>,
    retired: Option<u64>,
    snapshot: Snapshot,
}
impl Reader {
    fn new(started: u64) -> Self {
        Self {
            started,
            body: Cursor::default(),
            voice: Cursor::default(),
            privacy: Cursor::default(),
            microphone_generation: 0,
            turn: None,
            generation: 0,
            phase: None,
            retired: None,
            snapshot: Snapshot {
                cancelled_us: started,
                plan: None,
            },
        }
    }

    fn cancel(&mut self, at: u64) {
        self.snapshot.cancelled_us = self.snapshot.cancelled_us.max(at);
    }

    fn read(
        &mut self,
        body: Option<&Message>,
        voice: Option<&Message>,
        privacy: Option<&Message>,
        clock: &str,
        now: u64,
        unix_ms: u64,
    ) -> Snapshot {
        // A stalled read must not hide an interval in which the previously
        // accepted permit expired, even if it returns a new open permit.
        if let Some(old) = self.snapshot.plan
            && (now >= old.until_us || now.saturating_sub(old.read_us) >= READ_FRESH_US)
        {
            self.cancel(old.until_us.min(old.read_us.saturating_add(READ_FRESH_US)));
        }
        let plan = body
            .zip(voice)
            .zip(privacy)
            .and_then(|((b, v), p)| self.validate(b, v, p, clock, now, unix_ms));
        if plan.is_none() {
            self.cancel(now);
        }
        self.snapshot.plan = plan;
        self.snapshot
    }

    fn validate(
        &mut self,
        body: &Message,
        voice: &Message,
        privacy: &Message,
        clock: &str,
        now: u64,
        unix_ms: u64,
    ) -> Option<Plan> {
        if !header(
            privacy,
            MicrophonePrivacy::TOPIC,
            MicrophonePrivacy::TYPE,
            "voice",
            clock,
            now,
            lamp_msgs::MICROPHONE_PRIVACY_FRESH_US,
        ) {
            return None;
        }
        let permit = MicrophonePrivacy::from_message(privacy, clock, now, unix_ms).ok()?;
        if permit.stamp.at_us < self.started
            || !self.privacy.take(
                privacy,
                &permit.controller_boot,
                permit.stamp.sequence,
                permit.stamp.at_us,
            )
        {
            return None;
        }
        if permit.microphone_generation < self.microphone_generation {
            return None;
        }
        if self.microphone_generation != permit.microphone_generation {
            self.cancel(permit.stamp.at_us);
            self.microphone_generation = permit.microphone_generation;
        }
        if !permit.permitted {
            return None;
        }
        if !header(
            voice,
            VoiceProgress::TOPIC,
            VoiceProgress::TYPE,
            "voice",
            clock,
            now,
            VOICE_FRESH_US,
        ) {
            return None;
        }
        let progress = voice.parse::<VoiceProgress>().ok()?;
        progress.check().ok()?;
        let timing = &progress.timing;
        let stamp = &timing.stamp;
        if timing.session_id != permit.controller_boot
            || stamp.clock_id != clock
            || stamp.at_us < self.started
            || stamp.at_us > now
            || now - stamp.at_us >= VOICE_FRESH_US
            || stamp.at_us > voice.header.at_us
            || !self
                .voice
                .take(voice, &timing.session_id, stamp.sequence, stamp.at_us)
        {
            return None;
        }
        if let Some((turn, request)) = self.turn
            && (timing.turn < turn || (timing.turn == turn && timing.request != request))
        {
            return None;
        }
        if self.turn != Some((timing.turn, timing.request)) {
            self.cancel(stamp.at_us);
            self.turn = Some((timing.turn, timing.request));
            self.generation = 0;
        }
        if progress.audio_generation < self.generation {
            return None;
        }
        if progress.audio_generation != self.generation {
            self.cancel(stamp.at_us);
            self.generation = progress.audio_generation;
        }
        let phase = (
            timing.state,
            timing.event,
            timing.accepting_input,
            progress.held,
        );
        if self.phase != Some(phase) {
            self.cancel(stamp.at_us);
            self.phase = Some(phase);
        }
        if matches!(
            timing.event,
            VoiceEvent::Cancelled | VoiceEvent::Finished | VoiceEvent::Interrupted
        ) {
            self.retired = Some(self.retired.map_or(timing.turn, |old| old.max(timing.turn)));
        }
        // Finished at rest is fresh permission for a NEW call; it does not
        // revive a retired Listening turn. The phase cutoff fences its plans.
        let resting = timing.state == Voice::Resting
            && matches!(timing.event, VoiceEvent::State | VoiceEvent::Finished);
        if (self.retired.is_some_and(|turn| timing.turn <= turn) && !resting)
            || progress.held
            || !timing.accepting_input
            || (timing.event != VoiceEvent::State && !resting)
            || !matches!(timing.state, Voice::Resting | Voice::Listening)
        {
            return None;
        }
        if !header(
            body,
            ExpressionBody::TOPIC,
            ExpressionBody::TYPE,
            "expression",
            clock,
            now,
            lamp_msgs::EXPRESSION_LEASE_US,
        ) {
            return None;
        }
        let value = body.parse::<ExpressionBody>().ok()?;
        value.check().ok()?;
        let lease = &value.lease;
        if value.hold
            || !lease.valid_at(clock, now)
            || lease.issued_us < self.started
            || lease.issued_us > body.header.at_us
            || lease.voice_session_id != timing.session_id
            || (lease.turn, lease.request) != (timing.turn, timing.request)
            || !self
                .body
                .take(body, &lease.session_id, lease.sequence, lease.issued_us)
        {
            return None;
        }
        Some(Plan {
            read_us: now,
            issued_us: lease.issued_us,
            until_us: lease
                .valid_until_us
                .min(permit.expires_at_us)
                .min(stamp.at_us.saturating_add(VOICE_FRESH_US))
                .min(
                    body.header
                        .at_us
                        .saturating_add(body.header.expires_ms? * 1_000),
                )
                .min(
                    voice
                        .header
                        .at_us
                        .saturating_add(voice.header.expires_ms? * 1_000),
                ),
            // Some(0) starts an envelope; it is never an ordinary reset.
            amplitude: value.name_ack,
        })
    }
}

#[derive(Default)]
struct Gate {
    cancelled_us: u64,
    armed_us: Option<u64>,
    began_us: Option<u64>,
}
impl Gate {
    fn cancel(&mut self, now: u64) {
        self.cancelled_us = self.cancelled_us.max(now);
        self.armed_us = None;
        self.began_us = None;
    }
    fn tick(&mut self, snapshot: Option<Snapshot>, now: u64, allowed: bool) -> Option<f32> {
        let Some(snapshot) = snapshot else {
            self.cancel(now);
            return None;
        };
        if snapshot.cancelled_us > self.cancelled_us {
            self.cancel(snapshot.cancelled_us);
        }
        let Some(plan) = snapshot.plan else {
            self.cancel(now);
            return None;
        };
        if !allowed
            || now < plan.read_us
            || now - plan.read_us >= READ_FRESH_US
            || now >= plan.until_us
        {
            self.cancel(now);
            return None;
        }
        if plan.issued_us <= self.cancelled_us {
            return None;
        }
        if plan.amplitude.is_none() {
            self.armed_us = Some(plan.issued_us);
            self.began_us = None;
            return None;
        }
        if self.armed_us.is_none_or(|armed| plan.issued_us <= armed) {
            return None;
        }
        let began = *self.began_us.get_or_insert(now);
        if now.saturating_sub(began) >= CUE_MAX_US {
            self.cancel(now);
            return None;
        }
        plan.amplitude
            .filter(|share| share.is_finite() && (0.0..=1.0).contains(share))
    }
}

impl NameAckIn {
    #[cfg(test)]
    pub(crate) fn test_active(now: u64) -> Self {
        Self {
            found: Arc::new(Found {
                snapshot: Mutex::new(Snapshot {
                    cancelled_us: now - 2,
                    plan: Some(Plan {
                        read_us: now,
                        issued_us: now,
                        until_us: now + 50_000,
                        amplitude: Some(1.0),
                    }),
                }),
                stop: AtomicBool::new(false),
            }),
            gate: Gate {
                cancelled_us: now - 2,
                armed_us: Some(now - 1),
                began_us: None,
            },
            thread: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn test_publish(&mut self, now: u64, amplitude: Option<f32>) {
        *self.found.snapshot.lock().unwrap() = Snapshot {
            cancelled_us: 0,
            plan: Some(Plan {
                read_us: now,
                issued_us: now,
                until_us: now + 50_000,
                amplitude,
            }),
        };
    }

    pub(crate) fn on(root: &Path, clock: &str) -> io::Result<Self> {
        READER_RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "body name acknowledgement reader still running",
                )
            })?;
        let lease = ReaderLease;
        let bus = Bus::new(root)?;
        let clock = clock.to_owned();
        let started = lamp_ipc::monotonic_us();
        let found = Arc::new(Found::default());
        let reading = Arc::clone(&found);
        let worker = thread::Builder::new()
            .name("body-name-ack".into())
            .spawn(move || {
                let _lease = lease;
                let mut reader = Reader::new(started);
                while !reading.stop.load(Ordering::Acquire) {
                    // Three bounded latest reads; no subscription backlog or retries.
                    let body = bus.latest(ExpressionBody::TOPIC).ok().flatten();
                    let voice = bus.latest(VoiceProgress::TOPIC).ok().flatten();
                    let privacy = bus.latest(MicrophonePrivacy::TOPIC).ok().flatten();
                    let now = lamp_ipc::monotonic_us();
                    let snapshot = reader.read(
                        body.as_ref(),
                        voice.as_ref(),
                        privacy.as_ref(),
                        &clock,
                        now,
                        bus.now().unix_ms,
                    );
                    if let Ok(mut slot) = reading.snapshot.lock() {
                        *slot = snapshot;
                    }
                    if !reading.stop.load(Ordering::Acquire) {
                        thread::park_timeout(Duration::from_micros(POLL_US));
                    }
                }
            })?;
        Ok(Self {
            found,
            gate: Gate::default(),
            thread: Some(worker),
        })
    }

    pub(crate) fn cancel(&mut self, now: u64) {
        self.gate.cancel(now);
    }

    /// Adds only pitch after caller arbitration and before the motion clamps.
    /// Suppression consumes the cue even if ordinary expression is still present.
    pub(crate) fn apply(
        &mut self,
        now: u64,
        offsets: Option<[f32; 3]>,
        allowed: bool,
    ) -> Option<[f32; 3]> {
        let snapshot = self.found.snapshot.try_lock().ok().map(|slot| *slot);
        let amplitude = self.gate.tick(snapshot, now, allowed && offsets.is_some());
        offsets.map(|mut offsets| {
            if let Some(share) = amplitude {
                offsets[0] -= (crate::name_ack::LIFT_RADIANS
                    * crate::expression_in::COUNTS_A_RADIAN) as f32
                    * share;
            }
            offsets
        })
    }
}
impl Drop for NameAckIn {
    fn drop(&mut self) {
        self.found.stop.store(true, Ordering::Release);
        if let Some(worker) = self.thread.take() {
            worker.thread().unpark();
            if worker.is_finished() {
                let _ = worker.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lamp_msgs::{BodyOffsets, ClockStamp, ExpressionLease, VoiceTiming};
    const AT: u64 = 10_000_000;
    const SESSION: &str = "07070707070707070707070707070707";
    const PUBLISHER: &str = "0123456789abcdef";

    fn values(at: u64) -> (ExpressionBody, VoiceProgress, MicrophonePrivacy) {
        (
            ExpressionBody {
                name_ack: None,
                lease: ExpressionLease {
                    clock_id: "boot".into(),
                    session_id: "planner".into(),
                    voice_session_id: SESSION.into(),
                    sequence: 1,
                    turn: 0,
                    request: 0,
                    issued_us: at,
                    apply_us: at,
                    valid_until_us: at + 200_000,
                },
                offsets: BodyOffsets::ZERO,
                hold: false,
                gaze: None,
            },
            VoiceProgress {
                timing: VoiceTiming {
                    stamp: ClockStamp {
                        clock_id: "boot".into(),
                        at_us: at,
                        sequence: 1,
                    },
                    session_id: SESSION.into(),
                    turn: 0,
                    request: 0,
                    state: Voice::Resting,
                    accepting_input: true,
                    event: VoiceEvent::State,
                    first_audio_us: None,
                },
                audio_generation: 1,
                held: false,
            },
            MicrophonePrivacy {
                stamp: ClockStamp {
                    clock_id: "boot".into(),
                    at_us: at,
                    sequence: 1,
                },
                session_id: PUBLISHER.into(),
                controller_boot: SESSION.into(),
                microphone_generation: 1,
                observed_us: at,
                expires_at_us: at + 50_000,
                permitted: true,
                physical_muted: Some(false),
                no_slide: false,
            },
        )
    }
    fn message<T: serde::Serialize>(
        value: &T,
        declaration: (&str, &str, &str),
        at: u64,
        sequence: u64,
        ttl: u64,
    ) -> Message {
        Message {
            header: lamp_bus::Header {
                topic: declaration.0.into(),
                type_name: Some(declaration.1.into()),
                source: declaration.2.into(),
                kind: Kind::Latest,
                enc: "json".into(),
                boot: PUBLISHER.into(),
                seq: sequence,
                at_us: at,
                at_unix_ms: 1,
                expires_ms: Some(ttl),
                clock: Some("boot".into()),
            },
            payload: serde_json::to_vec(value).unwrap(),
            gap: 0,
            publisher_restarted: false,
            expired: false,
        }
    }
    fn messages(b: &ExpressionBody, v: &VoiceProgress, p: &MicrophonePrivacy) -> [Message; 3] {
        [
            message(
                b,
                (ExpressionBody::TOPIC, ExpressionBody::TYPE, "expression"),
                b.lease.issued_us,
                b.lease.sequence,
                200,
            ),
            message(
                v,
                (VoiceProgress::TOPIC, VoiceProgress::TYPE, "voice"),
                v.timing.stamp.at_us,
                v.timing.stamp.sequence,
                500,
            ),
            message(
                p,
                (MicrophonePrivacy::TOPIC, MicrophonePrivacy::TYPE, "voice"),
                p.stamp.at_us,
                p.stamp.sequence,
                50,
            ),
        ]
    }
    fn read(
        reader: &mut Reader,
        values: &(ExpressionBody, VoiceProgress, MicrophonePrivacy),
        now: u64,
    ) -> Snapshot {
        let [b, v, p] = messages(&values.0, &values.1, &values.2);
        reader.read(Some(&b), Some(&v), Some(&p), "boot", now, 1)
    }
    fn body_at(body: &mut ExpressionBody, at: u64, amplitude: Option<f32>) {
        body.lease.sequence += 1;
        body.lease.issued_us = at;
        body.lease.apply_us = at;
        body.lease.valid_until_us = at + 200_000;
        body.name_ack = amplitude;
    }
    fn privacy_at(privacy: &mut MicrophonePrivacy, at: u64) {
        privacy.stamp.sequence += 1;
        privacy.stamp.at_us = at;
        privacy.observed_us = at;
        privacy.expires_at_us = at + 50_000;
    }
    fn progress_at(voice: &mut VoiceProgress, at: u64) {
        voice.timing.stamp.sequence += 1;
        voice.timing.stamp.at_us = at;
    }
    fn plan(at: u64, amplitude: Option<f32>) -> Snapshot {
        Snapshot {
            cancelled_us: AT,
            plan: Some(Plan {
                read_us: at,
                issued_us: at,
                until_us: at + 50_000,
                amplitude,
            }),
        }
    }
    fn armed() -> Gate {
        let mut gate = Gate::default();
        assert_eq!(gate.tick(Some(plan(AT + 1, None)), AT + 1, true), None);
        gate
    }
    fn output() -> NameAckIn {
        NameAckIn {
            found: Arc::new(Found::default()),
            gate: armed(),
            thread: None,
        }
    }

    #[test]
    fn denied_software_permission_with_open_slide_or_no_slide_is_not_a_permit() {
        for no_slide in [false, true] {
            let mut values = values(AT);
            values.2.permitted = false;
            values.2.no_slide = no_slide;
            values.2.physical_muted = if no_slide { None } else { Some(false) };
            values.2.check().unwrap();
            assert!(read(&mut Reader::new(AT - 1), &values, AT).plan.is_none());
        }
    }

    #[test]
    fn missing_expired_foreign_and_malformed_privacy_are_refused() {
        let values = values(AT);
        let [b, v, p] = messages(&values.0, &values.1, &values.2);
        assert!(
            Reader::new(AT - 1)
                .read(Some(&b), Some(&v), None, "boot", AT, 1)
                .plan
                .is_none()
        );
        for bad in 0..14 {
            let mut p = p.clone();
            match bad {
                0 => p.expired = true,
                1 => p.publisher_restarted = true,
                2 => p.gap = 1,
                3 => p.header.source = "controls".into(),
                4 => p.header.type_name = None,
                5 => p.header.clock = Some("other".into()),
                6 => p.header.seq += 1,
                7 => p.header.at_us += 1,
                8 => p.header.boot = "fedcba9876543210".into(),
                9 => p.header.expires_ms = Some(500),
                10 => p.header.at_unix_ms = u64::MAX,
                11 => p.header.kind = Kind::Event,
                12 => p.header.enc = "other".into(),
                _ => p.header.topic = "controls/privacy".into(),
            }
            assert!(
                Reader::new(AT - 1)
                    .read(Some(&b), Some(&v), Some(&p), "boot", AT + 1, 1)
                    .plan
                    .is_none(),
                "bad {bad}"
            );
        }
        assert!(
            Reader::new(AT - 1)
                .read(Some(&b), Some(&v), Some(&p), "boot", AT + 50_000, 1)
                .plan
                .is_none()
        );
        assert!(
            Reader::new(AT - 1)
                .read(Some(&b), Some(&v), Some(&p), "boot", AT, 10_000)
                .plan
                .is_none()
        );
    }

    #[test]
    fn controller_turn_and_request_must_match_current_voice_and_body() {
        for bad in 0..8 {
            let mut values = values(AT);
            match bad {
                0 => values.0.lease.voice_session_id = "old".into(),
                1 => values.1.timing.session_id = "old".into(),
                2 => values.2.controller_boot = "08080808080808080808080808080808".into(),
                3 => values.0.lease.turn = 1,
                4 => values.0.lease.request = 1,
                5 => values.1.timing.stamp.clock_id = "other".into(),
                6 => values.0.lease.clock_id = "other".into(),
                _ => values.2.stamp.clock_id = "other".into(),
            }
            assert!(
                read(&mut Reader::new(AT - 1), &values, AT).plan.is_none(),
                "bad {bad}"
            );
        }
    }

    #[test]
    fn held_playback_terminal_and_unready_voice_do_not_grant_a_cue() {
        for bad in 0..7 {
            let mut values = values(AT);
            match bad {
                0 => values.0.hold = true,
                1 => {
                    values.1.held = true;
                    values.1.timing.state = Voice::Listening;
                }
                2 => values.1.timing.state = Voice::Speaking,
                3 => values.1.timing.accepting_input = false,
                4 => values.1.timing.event = VoiceEvent::Cancelled,
                5 => {
                    values.1.timing.event = VoiceEvent::Finished;
                    values.1.timing.state = Voice::Listening;
                }
                _ => values.1.audio_generation = 0,
            }
            assert!(
                read(&mut Reader::new(AT - 1), &values, AT).plan.is_none(),
                "bad {bad}"
            );
        }
    }

    #[test]
    fn restarted_publishers_and_delayed_prior_planners_stay_fenced() {
        for side in 0..3 {
            let values = values(AT);
            let original = messages(&values.0, &values.1, &values.2);
            let mut reader = Reader::new(AT - 1);
            assert!(
                reader
                    .read(
                        Some(&original[0]),
                        Some(&original[1]),
                        Some(&original[2]),
                        "boot",
                        AT,
                        1
                    )
                    .plan
                    .is_some()
            );
            let mut restarted = original.clone();
            restarted[side].header.boot = "fedcba9876543210".into();
            if side == 2 {
                let mut p = values.2.clone();
                p.session_id = restarted[side].header.boot.clone();
                restarted[side].payload = serde_json::to_vec(&p).unwrap();
            }
            assert!(
                reader
                    .read(
                        Some(&restarted[0]),
                        Some(&restarted[1]),
                        Some(&restarted[2]),
                        "boot",
                        AT + 1,
                        1
                    )
                    .plan
                    .is_none()
            );
            assert!(
                reader
                    .read(
                        Some(&original[0]),
                        Some(&original[1]),
                        Some(&original[2]),
                        "boot",
                        AT + 2,
                        1
                    )
                    .plan
                    .is_none()
            );
        }
        let mut values = values(AT);
        let mut reader = Reader::new(AT - 1);
        assert!(read(&mut reader, &values, AT).plan.is_some());
        let old = values.0.clone();
        values.0.lease.session_id = "planner-two".into();
        body_at(&mut values.0, AT + 1, None);
        assert!(read(&mut reader, &values, AT + 1).plan.is_none());
        values.0 = old;
        assert!(read(&mut reader, &values, AT + 2).plan.is_none());
    }

    #[test]
    fn controller_restart_cannot_restore_a_delayed_old_session() {
        let mut values = values(AT);
        let mut reader = Reader::new(AT - 1);
        assert!(read(&mut reader, &values, AT).plan.is_some());
        let old = values.clone();
        values.2.controller_boot = "08080808080808080808080808080808".into();
        values.1.timing.session_id = values.2.controller_boot.clone();
        values.0.lease.voice_session_id = values.2.controller_boot.clone();
        privacy_at(&mut values.2, AT + 1);
        assert!(read(&mut reader, &values, AT + 1).plan.is_none());
        assert!(read(&mut reader, &old, AT + 2).plan.is_none());
    }

    #[test]
    fn final_output_adds_only_bounded_pitch_and_consumes_held_cues() {
        let mut output = output();
        let original = [12.0, -9.0, 3.5];
        *output.found.snapshot.lock().unwrap() = plan(AT + 2, Some(1.0));
        let actual = output.apply(AT + 2, Some(original), true).unwrap();
        assert_eq!(actual[1..], original[1..]);
        assert!(
            (actual[0] - original[0] + (0.035 * crate::expression_in::COUNTS_A_RADIAN) as f32)
                .abs()
                < 0.0001
        );
        assert_eq!(output.apply(AT + 3, None, true), None);
        assert_eq!(output.apply(AT + 4, Some(original), true), Some(original));
        *output.found.snapshot.lock().unwrap() = plan(AT + 5, None);
        assert_eq!(output.apply(AT + 5, Some(original), true), Some(original));
        *output.found.snapshot.lock().unwrap() = plan(AT + 6, Some(0.5));
        assert!(output.apply(AT + 6, Some(original), true).unwrap()[0] < original[0]);
    }

    #[test]
    fn local_motion_denial_requires_an_ordinary_rearm_before_another_cue() {
        let mut output = output();
        let original = [12.0, -9.0, 3.5];
        *output.found.snapshot.lock().unwrap() = plan(AT + 2, Some(1.0));
        assert!(output.apply(AT + 2, Some(original), true).unwrap()[0] < original[0]);
        assert_eq!(output.apply(AT + 3, Some(original), false), Some(original));
        // Releasing a lease, hand or gesture cannot restore the old plan,
        // nor can renewed amplitude frames continue the interrupted episode.
        assert_eq!(output.apply(AT + 4, Some(original), true), Some(original));
        *output.found.snapshot.lock().unwrap() = plan(AT + 5, Some(0.5));
        assert_eq!(output.apply(AT + 5, Some(original), true), Some(original));
        // An ordinary frame while still suppressed cannot arm the output.
        *output.found.snapshot.lock().unwrap() = plan(AT + 6, None);
        assert_eq!(output.apply(AT + 6, Some(original), false), Some(original));
        *output.found.snapshot.lock().unwrap() = plan(AT + 7, Some(1.0));
        assert_eq!(output.apply(AT + 7, Some(original), true), Some(original));
        *output.found.snapshot.lock().unwrap() = plan(AT + 8, None);
        assert_eq!(output.apply(AT + 8, Some(original), true), Some(original));
        *output.found.snapshot.lock().unwrap() = plan(AT + 9, Some(0.5));
        assert!(output.apply(AT + 9, Some(original), true).unwrap()[0] < original[0]);
    }

    #[test]
    fn final_output_checks_permission_expiry_and_never_waits_on_reader_mutex() {
        let mut output = output();
        let original = [12.0, -9.0, 3.5];
        *output.found.snapshot.lock().unwrap() = plan(AT + 2, Some(1.0));
        assert_eq!(
            output.apply(AT + 50_002, Some(original), true),
            Some(original)
        );
        let found = Arc::clone(&output.found);
        let _locked = found.snapshot.lock().unwrap();
        assert_eq!(
            output.apply(AT + 50_003, Some(original), true),
            Some(original)
        );
    }

    #[test]
    fn stale_reader_and_expired_body_lease_cancel_at_the_output_boundary() {
        for bad in 0..2 {
            let mut gate = armed();
            let mut snapshot = plan(AT + 2, Some(1.0));
            let now = if bad == 0 {
                snapshot.plan.as_mut().unwrap().until_us = AT + 200_000;
                AT + 2 + READ_FRESH_US
            } else {
                snapshot.plan.as_mut().unwrap().until_us = AT + 3;
                AT + 3
            };
            assert_eq!(gate.tick(Some(snapshot), now, true), None);
            assert_eq!(
                gate.tick(Some(plan(now + 1, Some(1.0))), now + 1, true),
                None
            );
        }
    }

    #[test]
    fn cached_empty_plan_and_zero_start_cannot_rearm_after_cancellation() {
        let mut gate = armed();
        let cached = plan(AT + 1, None);
        gate.cancel(AT + 2);
        assert_eq!(gate.tick(Some(cached), AT + 3, true), None);
        assert_eq!(gate.tick(Some(plan(AT + 4, Some(1.0))), AT + 4, true), None);
        assert_eq!(gate.tick(Some(plan(AT + 5, Some(0.0))), AT + 5, true), None);
        assert_eq!(gate.tick(Some(plan(AT + 6, Some(1.0))), AT + 6, true), None);
        // A fresh empty plan under ineligible authority cannot rearm either.
        assert_eq!(gate.tick(Some(plan(AT + 7, None)), AT + 7, false), None);
        assert_eq!(gate.tick(Some(plan(AT + 8, Some(1.0))), AT + 8, true), None);
        assert_eq!(gate.tick(Some(plan(AT + 9, None)), AT + 9, true), None);
        assert_eq!(
            gate.tick(Some(plan(AT + 10, Some(1.0))), AT + 10, true),
            Some(1.0)
        );
    }

    #[test]
    fn reader_cancellation_survives_revoke_restore_without_an_output_tick() {
        let mut values = values(AT);
        let mut reader = Reader::new(AT - 1);
        let mut gate = Gate::default();
        read(&mut reader, &values, AT);
        body_at(&mut values.0, AT + 1, None);
        gate.tick(Some(read(&mut reader, &values, AT + 1)), AT + 1, true);
        body_at(&mut values.0, AT + 2, Some(1.0));
        assert_eq!(
            gate.tick(Some(read(&mut reader, &values, AT + 2)), AT + 2, true),
            Some(1.0)
        );
        values.2.permitted = false;
        privacy_at(&mut values.2, AT + 3);
        assert!(read(&mut reader, &values, AT + 3).plan.is_none());
        values.2.permitted = true;
        privacy_at(&mut values.2, AT + 4);
        let restored = read(&mut reader, &values, AT + 4);
        assert!(restored.plan.is_some());
        assert_eq!(gate.tick(Some(restored), AT + 4, true), None);
        body_at(&mut values.0, AT + 5, None);
        gate.tick(Some(read(&mut reader, &values, AT + 5)), AT + 5, true);
        body_at(&mut values.0, AT + 6, Some(1.0));
        assert_eq!(
            gate.tick(Some(read(&mut reader, &values, AT + 6)), AT + 6, true),
            Some(1.0)
        );
    }

    #[test]
    fn coalesced_permission_generation_and_expiry_gaps_fence_cached_cues() {
        for expiry in [false, true] {
            let mut values = values(AT);
            let mut reader = Reader::new(AT - 1);
            let mut gate = Gate::default();
            read(&mut reader, &values, AT);
            body_at(&mut values.0, AT + 1, None);
            gate.tick(Some(read(&mut reader, &values, AT + 1)), AT + 1, true);
            body_at(&mut values.0, AT + 2, Some(1.0));
            assert_eq!(
                gate.tick(Some(read(&mut reader, &values, AT + 2)), AT + 2, true),
                Some(1.0)
            );
            let later = AT + if expiry { 50_001 } else { 3 };
            privacy_at(&mut values.2, later);
            if !expiry {
                values.2.microphone_generation += 1;
            }
            let snapshot = read(&mut reader, &values, later);
            assert!(snapshot.plan.is_some());
            assert_eq!(gate.tick(Some(snapshot), later, true), None);
        }
    }

    #[test]
    fn fresh_rest_after_finished_allows_new_call_but_retired_listening_does_not() {
        let mut values = values(AT);
        values.0.lease.turn = 7;
        values.0.lease.request = 7;
        values.1.timing.turn = 7;
        values.1.timing.request = 7;
        values.1.timing.event = VoiceEvent::Finished;
        let mut reader = Reader::new(AT - 1);
        let mut gate = Gate::default();
        assert!(read(&mut reader, &values, AT).plan.is_some());
        body_at(&mut values.0, AT + 1, None);
        gate.tick(Some(read(&mut reader, &values, AT + 1)), AT + 1, true);
        body_at(&mut values.0, AT + 2, Some(1.0));
        assert_eq!(
            gate.tick(Some(read(&mut reader, &values, AT + 2)), AT + 2, true),
            Some(1.0)
        );
        values.1.timing.event = VoiceEvent::State;
        values.1.timing.state = Voice::Listening;
        progress_at(&mut values.1, AT + 3);
        assert!(read(&mut reader, &values, AT + 3).plan.is_none());
    }

    #[test]
    fn voice_readiness_hold_generation_and_phase_edges_fence_old_plans() {
        for edge in 0..4 {
            let mut values = values(AT);
            let mut reader = Reader::new(AT - 1);
            let mut gate = Gate::default();
            read(&mut reader, &values, AT);
            body_at(&mut values.0, AT + 1, None);
            gate.tick(Some(read(&mut reader, &values, AT + 1)), AT + 1, true);
            body_at(&mut values.0, AT + 2, Some(1.0));
            assert_eq!(
                gate.tick(Some(read(&mut reader, &values, AT + 2)), AT + 2, true),
                Some(1.0)
            );
            match edge {
                0 => values.1.timing.accepting_input = false,
                1 => {
                    values.1.held = true;
                    values.1.timing.state = Voice::Listening;
                }
                2 => values.1.audio_generation += 1,
                _ => values.1.timing.state = Voice::Listening,
            }
            progress_at(&mut values.1, AT + 3);
            read(&mut reader, &values, AT + 3);
            values.1.timing.accepting_input = true;
            values.1.held = false;
            progress_at(&mut values.1, AT + 4);
            assert_eq!(
                gate.tick(Some(read(&mut reader, &values, AT + 4)), AT + 4, true),
                None
            );
        }
    }

    #[test]
    fn startup_replay_and_continuously_renewed_envelopes_are_bounded() {
        let values = values(AT);
        assert!(
            read(&mut Reader::new(AT + 1), &values, AT + 1)
                .plan
                .is_none()
        );
        assert_eq!(
            Gate::default().tick(Some(plan(AT + 2, Some(1.0))), AT + 2, true),
            None
        );
        let mut gate = armed();
        assert_eq!(
            gate.tick(Some(plan(AT + 2, Some(0.0))), AT + 2, true),
            Some(0.0)
        );
        for elapsed in (20_000..CUE_MAX_US).step_by(20_000) {
            let at = AT + 2 + elapsed;
            assert_eq!(gate.tick(Some(plan(at, Some(1.0))), at, true), Some(1.0));
        }
        let at = AT + 2 + CUE_MAX_US;
        assert_eq!(gate.tick(Some(plan(at, Some(1.0))), at, true), None);
        assert_eq!(gate.tick(Some(plan(at + 1, Some(1.0))), at + 1, true), None);
    }

    #[test]
    fn disabled_consumer_has_no_reader_and_does_not_change_ordinary_offsets() {
        let source = include_str!("expression_in.rs");
        let start = source
            .split("let name_ack = if crate::name_ack::enabled()")
            .nth(1)
            .unwrap();
        assert!(start.contains("crate::name_ack_in::NameAckIn::on"));
        let mut requests = crate::expression_in::Requests::new("boot");
        let mut request = values(AT).0;
        request.offsets.head_pitch = 0.1;
        request.offsets.head_roll = -0.2;
        request.offsets.base_yaw = 0.3;
        requests.take(request.clone(), AT).unwrap();
        let expected = requests.offsets(AT);
        body_at(&mut request, AT + 1, Some(1.0));
        requests.take(request, AT + 1).unwrap();
        assert_eq!(requests.offsets(AT + 1), expected);
    }

    #[test]
    fn shutdown_is_bounded_and_stalled_reader_lease_prevents_replacement() {
        READER_RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .unwrap();
        let lease = ReaderLease;
        let (release, stalled) = std::sync::mpsc::channel();
        let (finished, done) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            // Simulate a read that cannot return until after output Drop.
            let _ = stalled.recv_timeout(Duration::from_secs(2));
            drop(lease);
            let _ = finished.send(());
        });
        let mut output = output();
        output.thread = Some(worker);
        let found = Arc::clone(&output.found);
        let before = std::time::Instant::now();
        drop(output);
        assert!(before.elapsed() < Duration::from_millis(500));
        assert!(found.stop.load(Ordering::Acquire));
        assert!(READER_RUNNING.load(Ordering::Acquire));
        assert!(NameAckIn::on(&std::env::temp_dir(), "boot").is_err());
        release.send(()).unwrap();
        done.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(!READER_RUNNING.load(Ordering::Acquire));
    }
}
